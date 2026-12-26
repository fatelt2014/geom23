//! Windows 后端：Win32 · DXGI · DirectWrite 输入法（`平台适配.md` §3 / §6）。
//!
//! 本目录只放最薄的系统调用；平台类型（HWND / IDXGISwapChain / IMM32）只在这里出现，不出 crate 边界（§10）。
//!
//! 结构：
//!
//! - `win32` 手写 FFI 声明（零第三方依赖）；
//! - [`surface`] / [`window`] / [`input`] / [`ime`] / [`job`] / [`vsync`] 六个能力位；
//! - [`WindowsHost`] 真正拥有窗口与消息循环，按 §7 把原始事件灌给公共层；
//! - [`WindowsBackend`] 是 §5 的注册项，六个能力各给一份共享同一窗口状态的句柄。

#[path = "01_surface.rs"]
pub mod surface;
#[path = "02_window.rs"]
pub mod window;
#[path = "03_input.rs"]
pub mod input;
#[path = "04_ime.rs"]
pub mod ime;
#[path = "05_job.rs"]
pub mod job;
#[path = "06_vsync.rs"]
pub mod vsync;
#[path = "07_win32.rs"]
mod win32;
#[path = "08_dialogs.rs"]
pub mod dialogs;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::error::ContractError;
use geom23_contracts::ime::{ImeEvent, ImeHost};
use geom23_contracts::input::{InputSink, InputSource, KeyState, PointerKind};
use geom23_contracts::surface::{SurfaceCaps, SurfaceLease, SurfaceProvider};
use geom23_contracts::window::{DisplayInfo, WindowEvents, WindowState};

use crate::backend::{
    Backend, ImeBackend, InputBackend, JobBackend, PumpStatus, RawInput, RawSurface,
    SurfaceBackend, VsyncBackend, WindowBackend, WindowOptions,
};
use crate::event_queue::InputEventQueue;
use crate::normalize::{Insets, NormalizeContext, ScreenMetrics};
use crate::surface_core::SurfaceCore;

use win32::{
    wm, AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EnableMouseInPointer, GetLastError, GetModuleHandleW, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetProcessDpiAwarenessContext,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, UpdateWindow, CREATESTRUCTW,
    CS_HREDRAW_VREDRAW, CW_USEDEFAULT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GWLP_USERDATA,
    HBRUSH, HICON, HINSTANCE, HMENU, HWND, IDC_ARROW, LPARAM, LRESULT, MSG, RECT, SW_SHOW,
    WNDCLASSEXW, WPARAM, WS_FIXEDWINDOW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

/// 窗口类名（进程内唯一）。
const CLASS_NAME: &str = "geom23_platform_window";

/// 与宿主共享的窗口状态。
///
/// HWND 以 `usize` 保存：`*mut c_void` 不是 `Send`，而本状态要跨线程给任务池与后端句柄使用；
/// 真正的系统调用都发生在主线程的消息泵里。
pub(crate) struct WinState {
    /// HWND 原值。
    pub(crate) hwnd_raw: usize,
    /// 客户区物理像素尺寸。
    pub(crate) extent: Extent2D,
    /// 窗口 DPI（96 为 100%）。
    pub(crate) dpi: u32,
    /// 系统是否暗色模式。
    pub(crate) dark: bool,
    /// 最近一次显示器枚举结果。
    pub(crate) displays: Vec<DisplayInfo>,
    /// 待上报的 Surface 原始事件。
    pub(crate) surface_events: VecDeque<RawSurface>,
    /// 未归一化的输入。
    pub(crate) raw_input: VecDeque<RawInput>,
    /// 待上报的输入法事件。
    pub(crate) ime_events: VecDeque<ImeEvent>,
    /// 累计滚轮增量（契约 `PointerEvent` 没有该字段）。
    pub(crate) wheel_delta: f32,
    /// 待派发的窗口状态。
    pub(crate) pending_state: Option<WindowState>,
    /// 待派发的显示器集合。
    pub(crate) pending_displays: Option<Vec<DisplayInfo>>,
    /// 候选窗锚点，逻辑单位。
    pub(crate) ime_anchor: Point2D,
    /// 最近一帧待呈现的像素（[`WindowsHost::present`] 写入；`WM_PAINT` 取出来重铺）。
    pub(crate) frame: Option<Frame>,
    /// 持久 DIB 的窗口过程视图（[`WindowsHost::prepare_bgra`] 重建时更新；`WM_PAINT` 直接 BitBlt）。
    pub(crate) dib: Option<DibPaint>,
    /// 是否已收到 `WM_DESTROY`。
    pub(crate) quit: bool,
}

/// 最近一帧待呈现的像素：BGRA 8 位、自上而下、行主序（GDI 32bpp DIB 的内存排布）。
pub(crate) struct Frame {
    /// 宽（像素）。
    pub(crate) width: u32,
    /// 高（像素）。
    pub(crate) height: u32,
    /// 像素字节（`width × height × 4`）。
    pub(crate) bgra: Vec<u8>,
}

/// 持久 DIB 的跨线程/窗口过程视图：只放整数句柄与尺寸（HDC/HBITMAP 是裸指针，
/// 不进 `Mutex<WinState>` 的自动 `Send` 约束；真正的位指针只在主线程的 [`DibSurface`] 里）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct DibPaint {
    /// 选入 DIB 的内存 DC 句柄（`usize` 化，等价 HWND 的既有做法）。
    pub(crate) mem_dc: usize,
    /// DIB 宽（像素）。
    pub(crate) width: u32,
    /// DIB 高（像素）。
    pub(crate) height: u32,
}

/// 主线程持有的持久 32bpp 自上而下 DIB：编码可直接写其位内存，省掉换色与整帧拷贝。
struct DibSurface {
    /// DIB 位图句柄。
    hbitmap: win32::HBITMAP,
    /// 与窗口 DC 兼容的内存 DC（DIB 已选入）。
    mem_dc: win32::HDC,
    /// DIB 位指针（GDI 拥有，重建/销毁时失效）。
    bits: *mut u8,
    /// 宽（像素）。
    width: u32,
    /// 高（像素）。
    height: u32,
}

impl DibSurface {
    /// 按尺寸新建 DIB 与内存 DC；失败返回 `None`（调用方回退旧的 `StretchDIBits` 路径）。
    fn new(width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        // SAFETY: 全零 BITMAPINFO 是合法出参初值；32bpp、负高度（自上而下）、无调色板。
        let mut info: win32::BITMAPINFO = unsafe { core::mem::zeroed() };
        info.header = win32::BITMAPINFOHEADER {
            size: core::mem::size_of::<win32::BITMAPINFOHEADER>() as u32,
            width: width as i32,
            height: -(height as i32),
            planes: 1,
            bit_count: 32,
            compression: win32::BI_RGB,
            ..win32::BITMAPINFOHEADER::default()
        };
        let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
        // SAFETY: 传空 DC（BI_RGB 无需颜色表）；`bits_ptr` 由 GDI 写入，DIB 存活期间有效。
        let hbitmap = unsafe {
            win32::CreateDIBSection(
                core::ptr::null_mut(),
                &info,
                win32::DIB_RGB_COLORS,
                &mut bits_ptr,
                core::ptr::null_mut(),
                0,
            )
        };
        if hbitmap.is_null() || bits_ptr.is_null() {
            if !hbitmap.is_null() {
                // SAFETY: hbitmap 有效。
                unsafe {
                    win32::DeleteObject(hbitmap as win32::HGDIOBJ);
                }
            }
            return None;
        }
        // SAFETY: 空 DC 表示与屏幕兼容；返回的内存 DC 仅在主线程使用。
        let mem_dc = unsafe { win32::CreateCompatibleDC(core::ptr::null_mut()) };
        if mem_dc.is_null() {
            // SAFETY: hbitmap 有效；DC 创建失败只需删位图。
            unsafe {
                win32::DeleteObject(hbitmap as win32::HGDIOBJ);
            }
            return None;
        }
        // SAFETY: mem_dc/hbitmap 均有效；选入后返回的旧位图是默认 1×1 单色位图，无需删除。
        let selected = unsafe { win32::SelectObject(mem_dc, hbitmap as win32::HGDIOBJ) };
        if selected.is_null() {
            unsafe {
                win32::DeleteDC(mem_dc);
                win32::DeleteObject(hbitmap as win32::HGDIOBJ);
            }
            return None;
        }
        Some(Self {
            hbitmap,
            mem_dc,
            bits: bits_ptr as *mut u8,
            width,
            height,
        })
    }

    /// 释放 GDI 资源（先删 DC 再删位图）。
    fn dispose(self) {
        // SAFETY: 仅在主线程 drop，且窗口已销毁、不再有 WM_PAINT 使用该 DC/位图。
        unsafe {
            win32::DeleteDC(self.mem_dc);
            win32::DeleteObject(self.hbitmap as win32::HGDIOBJ);
        }
    }
}

impl WinState {
    /// 空状态：尚无窗口。
    fn new() -> Self {
        Self {
            hwnd_raw: 0,
            extent: Extent2D::default(),
            dpi: 96,
            dark: false,
            displays: Vec::new(),
            surface_events: VecDeque::new(),
            raw_input: VecDeque::new(),
            ime_events: VecDeque::new(),
            wheel_delta: 0.0,
            pending_state: None,
            pending_displays: None,
            ime_anchor: Point2D::default(),
            frame: None,
            dib: None,
            quit: false,
        }
    }

    /// 还原 HWND。
    pub(crate) fn hwnd(&self) -> HWND {
        self.hwnd_raw as HWND
    }

    /// 像素密度（DPI / 96）。
    pub(crate) fn scale(&self) -> f32 {
        if self.dpi == 0 {
            1.0
        } else {
            self.dpi as f32 / 96.0
        }
    }
}

/// 取锁；被 panic 污染的锁按「继续用」处理，消息泵不能因为别处崩过一次就停摆。
pub(crate) fn lock(state: &Mutex<WinState>) -> MutexGuard<'_, WinState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 注册窗口类（进程内一次）。
fn ensure_class(instance: HINSTANCE) {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let name = win32::wide(CLASS_NAME);
        let class = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW_VREDRAW,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: core::ptr::null_mut::<core::ffi::c_void>() as HICON,
            // SAFETY: 系统自带光标资源，固定 ID，不会失败。
            cursor: unsafe { LoadCursorW(core::ptr::null_mut(), IDC_ARROW) },
            background: core::ptr::null_mut::<core::ffi::c_void>() as HBRUSH,
            menu_name: core::ptr::null(),
            class_name: name.as_ptr(),
            icon_small: core::ptr::null_mut::<core::ffi::c_void>() as HICON,
        };
        // SAFETY: 类结构与实例、窗口过程匹配，`name` 缓冲在调用期间有效。
        unsafe {
            RegisterClassExW(&class);
        }
    });
}

/// 窗口过程：只做事件翻译，策略与代次全在公共层。
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if message == wm::NCCREATE {
        // 建窗时把 `Mutex<WinState>` 的地址塞进窗口槽，之后每条消息都能找回状态。
        let create = &*(l_param as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.create_params as isize);
    }
    if message == wm::ERASEBKGND {
        // 客户区由 `WM_PAINT` 整幅覆盖；应答 1 表示已处理，不擦背景（防闪烁）。
        return 1;
    }
    let slot = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<WinState>;
    if !slot.is_null() {
        let state = &*slot;
        if handle_message(hwnd, state, message, w_param, l_param) {
            return 0;
        }
    }
    DefWindowProcW(hwnd, message, w_param, l_param)
}

/// 逐条消息翻译；返回 `true` 表示已处理、不再交给 `DefWindowProcW`。
fn handle_message(
    hwnd: HWND,
    state: &Mutex<WinState>,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> bool {
    match message {
        wm::SIZE => {
            let extent = surface::client_extent(hwnd);
            let dpi = surface::window_dpi(hwnd);
            let mut guard = lock(state);
            if guard.extent != extent || guard.dpi != dpi {
                guard.extent = extent;
                guard.dpi = dpi;
                guard
                    .surface_events
                    .push_back(RawSurface::changed(extent, dpi as f32 / 96.0));
                let dark = guard.dark;
                guard.pending_state = Some(window::window_state(hwnd, dark));
            }
            true
        }
        wm::DPICHANGED => {
            // `wParam` 低 16 位是 X 方向 DPI、高 16 位是 Y 方向 DPI，两者相同，取一个即可。
            let dpi = win32::high_word(w_param);
            // `lParam` 是系统建议的窗口矩形：按新 DPI 保持逻辑尺寸（微软推荐做法）。
            // 先搬窗口再读客户区，避免上报到旧尺寸。
            let suggested = l_param as *const RECT;
            if !suggested.is_null() {
                // SAFETY: `WM_DPICHANGED` 的 `lParam` 指向一个有效 `RECT`。
                let rect = unsafe { *suggested };
                // SAFETY: hwnd 有效；只改位置尺寸，不动 Z 序与激活态。
                unsafe {
                    SetWindowPos(
                        hwnd,
                        core::ptr::null_mut(),
                        rect.left,
                        rect.top,
                        rect.width(),
                        rect.height(),
                        win32::swp::NOZORDER | win32::swp::NOACTIVATE,
                    );
                }
            }
            let extent = surface::client_extent(hwnd);
            let mut guard = lock(state);
            if dpi != 0 {
                guard.dpi = dpi;
            }
            guard.extent = extent;
            let density = guard.scale();
            guard
                .surface_events
                .push_back(RawSurface::changed(extent, density));
            let dark = guard.dark;
            guard.pending_state = Some(window::window_state(hwnd, dark));
            true
        }
        wm::SETTINGCHANGE => {
            let dark = window::dark_mode();
            surface::apply_dark_titlebar(hwnd, dark);
            let mut guard = lock(state);
            if guard.dark != dark {
                guard.dark = dark;
                guard.pending_state = Some(window::window_state(hwnd, dark));
            }
            false
        }
        wm::DISPLAYCHANGE => {
            let displays = window::enumerate_displays();
            let mut guard = lock(state);
            guard.displays = displays.clone();
            guard.pending_displays = Some(displays);
            false
        }
        wm::SETCURSOR => {
            // 只接管客户区（`HTCLIENT` = 1），边框 / 标题栏仍交给系统。
            if win32::low_word(l_param) == 1 {
                // SAFETY: 系统自带光标资源。
                unsafe {
                    win32::SetCursor(LoadCursorW(core::ptr::null_mut(), IDC_ARROW));
                }
                true
            } else {
                false
            }
        }
        wm::KEYDOWN | wm::SYSKEYDOWN => {
            input::push_key(
                &mut lock(state),
                w_param as u32,
                KeyState::Pressed,
                win32::qpc_seconds(),
            );
            false
        }
        wm::KEYUP | wm::SYSKEYUP => {
            input::push_key(
                &mut lock(state),
                w_param as u32,
                KeyState::Released,
                win32::qpc_seconds(),
            );
            false
        }
        wm::POINTERDOWN | wm::POINTERUPDATE | wm::POINTERUP => {
            let pointer = win32::pointer_id(w_param);
            let Some(point) = input::WindowsInput::pointer_location(pointer) else {
                return false;
            };
            let kind = match message {
                wm::POINTERDOWN => PointerKind::Down,
                wm::POINTERUP => PointerKind::Up,
                _ => PointerKind::Move,
            };
            input::push_pointer(&mut lock(state), kind, pointer, point, win32::qpc_seconds());
            false
        }
        wm::POINTERLEAVE | wm::POINTERCAPTURECHANGED => {
            let pointer = win32::pointer_id(w_param);
            if let Some(point) = input::WindowsInput::pointer_location(pointer) {
                input::push_pointer(
                    &mut lock(state),
                    PointerKind::Cancel,
                    pointer,
                    point,
                    win32::qpc_seconds(),
                );
            }
            false
        }
        wm::POINTERWHEEL => {
            let pointer = win32::pointer_id(w_param);
            let Some(point) = input::WindowsInput::pointer_location(pointer) else {
                return false;
            };
            // Win32 给 ±120 的倍数（一格 = 120），换成「行」。
            let delta = win32::high_word(w_param) as u16 as i16 as f32 / 120.0;
            input::push_wheel(&mut lock(state), pointer, point, delta);
            false
        }
        wm::IME_STARTCOMPOSITION => {
            ime::on_start(&mut lock(state));
            false
        }
        wm::IME_ENDCOMPOSITION => {
            ime::on_end(&mut lock(state));
            false
        }
        wm::IME_COMPOSITION => {
            ime::on_composition(hwnd, &mut lock(state), l_param as u32);
            // 交给 DefWindowProc 继续画系统组词窗，我们只旁听内容。
            false
        }
        wm::CLOSE => {
            // SAFETY: hwnd 是本进程的窗口；销毁会同步触发 `WM_DESTROY`。
            unsafe {
                DestroyWindow(hwnd);
            }
            true
        }
        wm::PAINT => {
            // 最近一帧铺满客户区；绘制期间不持锁（BeginPaint 可能再进窗口过程）。
            // 持久 DIB 路径只拷贝整数元数据、不移动像素缓冲；旧 RGBA 路径才取走 Frame。
            let (dib, frame) = {
                let mut guard = lock(state);
                let dib = guard.dib;
                let frame = if dib.is_some() {
                    None
                } else {
                    guard.frame.take()
                };
                (dib, frame)
            };
            // SAFETY: `PAINTSTRUCT` 是纯 POD，全零是合法出参初值。
            let mut paint: win32::PAINTSTRUCT = unsafe { core::mem::zeroed() };
            // SAFETY: hwnd 有效；BeginPaint / EndPaint 成对。
            let hdc = unsafe { win32::BeginPaint(hwnd, &mut paint) };
            if !hdc.is_null() {
                if let Some(dib) = dib {
                    blit_dib(hdc, hwnd, dib);
                } else if let Some(frame) = &frame {
                    blit_frame(hdc, hwnd, frame);
                }
                // SAFETY: paint 由 BeginPaint 填好。
                unsafe {
                    win32::EndPaint(hwnd, &paint);
                }
            }
            if frame.is_some() {
                let mut guard = lock(state);
                if guard.frame.is_none() {
                    guard.frame = frame;
                }
            }
            true
        }
        wm::DESTROY => {
            {
                let mut guard = lock(state);
                guard.surface_events.push_back(RawSurface::destroyed());
                guard.quit = true;
            }
            // SAFETY: 在窗口过程里投递退出，属系统约定的用法。
            unsafe {
                PostQuitMessage(0);
            }
            true
        }
        _ => false,
    }
}

/// 真正拥有窗口与消息循环的宿主。
///
/// 这是平台层对外入口：实现 [`SurfaceProvider`] / [`InputSource`] / [`ImeHost`]，
/// 把后端原始事件按 §7 / §8 灌进公共层。
#[allow(missing_debug_implementations)]
pub struct WindowsHost {
    /// 与后端句柄共享的窗口状态。
    shared: Arc<Mutex<WinState>>,
    /// Surface 状态机（公共层）。
    surface: SurfaceCore,
    /// 输入队列（公共层）。
    input: InputEventQueue,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 任务池，与后端句柄共享。
    job: job::WindowsJob,
    /// 备用 BGRA 帧缓冲（与共享状态里的上一帧乒乓复用，避免每帧 malloc/free 2.3 MB）。
    back_bgra: Vec<u8>,
    /// 持久 DIB：编码直接写入其位内存，1:1 时 `BitBlt`；尺寸变化才重建。
    dib: Option<DibSurface>,
}

// SAFETY: `WindowsHost` 只在创建它的主窗口线程上泵消息 / 呈现（Win32 要求消息循环留在创建线程，
// 这是行为约束不是内存安全约束）；跨线程转移的是窗口句柄所有权（HWND 是内核句柄，
// `Arc<Mutex<WinState>>` 已串行化共享状态）。声明 `Send` 是给内核 `FrameDriver` 的调度工作体
// （要求 `Send`）用的：配合 `FrameDriver::serial` 仍在原线程原地执行，不会真的跨线程用。
unsafe impl Send for WindowsHost {}

impl WindowsHost {
    /// 建窗并进入可泵状态。
    pub fn open(options: WindowOptions) -> Result<Self, ContractError> {
        // SAFETY: 两项一次性进程设置；失败都不致命（老系统 / 远程桌面）。
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            EnableMouseInPointer(1);
        }

        // SAFETY: 取本模块的实例句柄，空名字表示当前可执行文件。
        let instance = unsafe { GetModuleHandleW(core::ptr::null()) };
        ensure_class(instance);

        let shared = Arc::new(Mutex::new(WinState::new()));
        let style = if options.resizable {
            WS_OVERLAPPEDWINDOW
        } else {
            WS_FIXEDWINDOW
        };
        // `WindowOptions` 给的是客户区逻辑尺寸（vp），建窗前按系统 DPI 换成像素。
        // SAFETY: 无参数查询，失败返回 0（按 96 DPI 处理）。
        let system_dpi = unsafe { win32::GetDpiForSystem() };
        let scale = if system_dpi == 0 {
            1.0
        } else {
            f64::from(system_dpi) / 96.0
        };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (f64::from(options.width) * scale).round() as i32,
            bottom: (f64::from(options.height) * scale).round() as i32,
        };
        // SAFETY: 纯计算，不碰窗口。
        unsafe {
            AdjustWindowRectEx(&mut rect, style, 0, 0);
        }
        let class_name = win32::wide(CLASS_NAME);
        let title = win32::wide(&options.title);
        // SAFETY: 参数按 Win32 约定；`create_params` 指向的 Arc 由本宿主持有，生命周期覆盖窗口。
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                rect.width(),
                rect.height(),
                core::ptr::null_mut::<core::ffi::c_void>() as HWND,
                core::ptr::null_mut::<core::ffi::c_void>() as HMENU,
                instance,
                Arc::as_ptr(&shared) as *mut core::ffi::c_void,
            )
        };
        if hwnd.is_null() {
            // SAFETY: 只读错误码。
            let code = unsafe { GetLastError() };
            return Err(ContractError::Backend(format!(
                "CreateWindowExW 失败，GetLastError={code}"
            )));
        }

        let extent = surface::client_extent(hwnd);
        let dpi = surface::window_dpi(hwnd);
        let dark = window::dark_mode();
        surface::apply_dark_titlebar(hwnd, dark);
        let displays = window::enumerate_displays();
        let initial_displays = displays.clone();
        let caps = surface::probe_caps();

        {
            let mut guard = lock(&shared);
            guard.hwnd_raw = hwnd as usize;
            guard.extent = extent;
            guard.dpi = dpi;
            guard.dark = dark;
            guard.displays = displays.clone();
            guard.pending_state = Some(window::window_state(hwnd, dark));
            guard.pending_displays = Some(displays);
            let density = guard.scale();
            guard
                .surface_events
                .push_back(RawSurface::created(hwnd as usize, extent, density));
        }
        // SAFETY: hwnd 有效；首帧直接可见，不等下一轮泵。
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }

        let initial_state = window::window_state(hwnd, dark);
        let mut host = Self {
            shared,
            surface: SurfaceCore::new(),
            input: InputEventQueue::new(NormalizeContext::default()),
            caps,
            job: job::WindowsJob::default(),
            back_bgra: Vec::new(),
            dib: None,
        };
        host.surface.caps = caps;
        // 先吃一次：`Created` 进状态机，宿主一交出去就有租约可用。
        host.absorb();
        // 首帧窗口快照留给第一轮 pump 派发，调用方拿到宿主后能收到一次完整状态（§8 `DrainInput` 同理）。
        {
            let mut guard = lock(&host.shared);
            guard.pending_state = Some(initial_state);
            guard.pending_displays = Some(initial_displays);
        }
        Ok(host)
    }

    /// 原生窗口句柄原值（`HWND` 的 `usize`）：给系统对话框（另存为 / 选文件夹）当 owner 用。
    #[must_use]
    pub fn native_handle(&self) -> usize {
        lock(&self.shared).hwnd_raw
    }

    /// 非阻塞泵一轮：抽干消息队列，把结果派发给 `events`。
    pub fn pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus {
        let mut processed = false;
        let mut msg = new_msg();
        while window::peek_message(&mut msg) {
            if msg.message == wm::QUIT {
                processed = true;
                break;
            }
            // SAFETY: msg 由系统填写；翻译与派发都是同步调用。
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            processed = true;
        }
        let outcome = self.absorb();
        if let Some(state) = outcome.state {
            events.on_state(state);
        }
        if let Some(displays) = outcome.displays {
            events.on_displays(&displays);
        }
        if outcome.quit {
            return PumpStatus::Quit;
        }
        if processed || outcome.absorbed {
            PumpStatus::Processed
        } else {
            PumpStatus::Idle
        }
    }

    /// 阻塞消息循环，直到窗口销毁或收到 `WM_QUIT`。
    pub fn run(&mut self, events: &mut dyn WindowEvents) -> Result<(), ContractError> {
        let mut msg = new_msg();
        loop {
            let ret = window::get_message(&mut msg);
            if ret <= 0 {
                return Ok(());
            }
            // SAFETY: msg 由系统填写。
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let outcome = self.absorb();
            if let Some(state) = outcome.state {
                events.on_state(state);
            }
            if let Some(displays) = outcome.displays {
                events.on_displays(&displays);
            }
            if outcome.quit {
                return Ok(());
            }
        }
    }

    /// 请求关窗（等价点右上角 ×）。
    pub fn request_close(&self) {
        let hwnd = lock(&self.shared).hwnd();
        if hwnd.is_null() {
            return;
        }
        // SAFETY: hwnd 有效，只投递一条 `WM_CLOSE`。
        unsafe {
            PostMessageW(hwnd, wm::CLOSE, 0, 0);
        }
    }

    /// 上报一次「设备丢失」。
    ///
    /// DXGI 在驱动重置 / 拔掉外接 GPU 时返回 `DXGI_ERROR_DEVICE_REMOVED`，那是 `geom23_render`
    /// 观测到的，它转调这里；公共层随后按 `Changed` 处理（§7：`Lost` 撤销租约、等重建）。
    pub fn notify_device_lost(&self) {
        lock(&self.shared)
            .surface_events
            .push_back(RawSurface::lost());
    }

    /// 当前窗口状态。
    pub fn window_state(&self) -> WindowState {
        let guard = lock(&self.shared);
        window::window_state(guard.hwnd(), guard.dark)
    }

    /// 最近一次显示器枚举结果。
    pub fn displays(&self) -> Vec<DisplayInfo> {
        lock(&self.shared).displays.clone()
    }

    /// 取走输入法事件。
    pub fn take_ime_events(&self) -> Vec<ImeEvent> {
        lock(&self.shared).ime_events.drain(..).collect()
    }

    /// 取走累计滚轮增量（正为向上，单位「行」）。
    pub fn take_wheel_delta(&self) -> f32 {
        core::mem::take(&mut lock(&self.shared).wheel_delta)
    }

    /// CPU 呈现：把一帧 RGBA 8 位像素（行主序，每像素 4 字节）铺到窗口。
    ///
    /// 内部转成 BGRA 存为最近一帧并立刻画到窗口设备上下文；之后每次 `WM_PAINT` 都用同一帧重铺。
    /// 目标矩形是客户区，帧尺寸与客户区像素尺寸不一致时由 `StretchDIBits` 拉伸。
    ///
    /// # 口径
    ///
    /// - 平台层原本只管窗口 / 事件，这是 Windows 后端的 CPU 像素呈现通道；引擎已把它接到
    ///   `geom23_render` 的 `Presenter` 写入方（`HostDisplayEncoder` → 本函数），Presenter 负责
    ///   代次校验 / 尺寸校验 / sRGB 编码一次，本函数只做拉伸铺窗；原生 Vulkan / GLES 交换链后端仍归渲染层待迁；
    /// - 像素按 sRGB / 线性原样交给 GDI（GDI 不做色彩管理），调用方给的就是屏幕值；
    /// - 返回 `Err` 只约束帧长度；上屏本身失败（`GetDC` 为空）不报错，保留最近一帧等重绘。
    pub fn present(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<(), ContractError> {
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected {
            return Err(ContractError::Backend(format!(
                "present 帧大小不符：{} ≠ {width}×{height}×4",
                rgba.len()
            )));
        }
        // RGBA → BGRA（alpha 强制 255），按字紧循环：逐字节 `extend_from_slice` 在 960×600 上会多花 ~0.8 ms。
        // 输出缓冲与共享状态里的上一帧乒乓复用，省每帧分配 / 释放 2.3 MB。
        let mut next_bgra = core::mem::take(&mut self.back_bgra);
        next_bgra.resize(expected, 0);
        for (source, target) in rgba.chunks_exact(4).zip(next_bgra.chunks_exact_mut(4)) {
            target[0] = source[2];
            target[1] = source[1];
            target[2] = source[0];
            target[3] = 255;
        }
        let frame = Frame {
            width,
            height,
            bgra: next_bgra,
        };
        let old_frame = {
            let mut guard = lock(&self.shared);
            let old = guard.frame.replace(frame);
            let hwnd = guard.hwnd();
            if !hwnd.is_null() {
                if let Some(current) = guard.frame.as_ref() {
                    // SAFETY: hwnd 有效；GetDC 与 ReleaseDC 成对。
                    let hdc = unsafe { win32::GetDC(hwnd) };
                    if !hdc.is_null() {
                        blit_frame(hdc, hwnd, current);
                        // SAFETY: 与上面的 GetDC 配对。
                        unsafe {
                            win32::ReleaseDC(hwnd, hdc);
                        }
                    }
                }
            }
            old
        };
        if let Some(old) = old_frame {
            self.back_bgra = old.bgra;
        }
        Ok(())
    }

    /// 准备一帧 BGRA 直写缓冲：按帧尺寸创建/复用持久 DIB，返回其可写像素切片。
    ///
    /// 调用方把编码后的 BGRA 字节直接写进返回切片（不再做 RGBA→BGRA 二次遍历与整帧拷贝），
    /// 写完后必须调用 [`Self::blit_prepared`] 上屏。尺寸为 0 或 GDI 资源创建失败时返回错误，
    /// 调用方可回退旧的 [`Self::present`] 路径。
    pub fn prepare_bgra_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<&mut [u8], ContractError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|value| value.checked_mul(4))
            .ok_or_else(|| ContractError::Backend("present: 帧尺寸溢出".to_string()))?;
        let need_recreate = match &self.dib {
            Some(dib) => dib.width != width || dib.height != height || dib.bits.is_null(),
            None => true,
        };
        if need_recreate {
            if let Some(old) = self.dib.take() {
                old.dispose();
            }
            let dib = DibSurface::new(width, height).ok_or_else(|| {
                ContractError::Backend("present: 创建 32bpp DIB section 失败".to_string())
            })?;
            {
                let mut guard = lock(&self.shared);
                guard.dib = Some(DibPaint {
                    mem_dc: dib.mem_dc as usize,
                    width,
                    height,
                });
            }
            self.dib = Some(dib);
        }
        let dib = self.dib.as_mut().expect("DIB 刚创建或复用");
        // SAFETY: DIB 位缓冲由 GDI 分配，长度恰为 `width*height*4`；本帧编码在同一主线程进行，
        // 编码期间不会插入窗口过程重绘，切片生命周期内没有其他写入者。
        Ok(unsafe { core::slice::from_raw_parts_mut(dib.bits, expected) })
    }

    /// 把 [`Self::prepare_bgra_frame`] 写好的 DIB 铺到窗口客户区。
    ///
    /// 帧与客户区 1:1 时走 `BitBlt`（避免 `StretchDIBits` 的缩放判定与逐行拷贝开销）；
    /// 尺寸不一致（窗口缩放 / DPI 变化的过渡帧）时用最近邻 `StretchBlt`。
    pub fn blit_prepared(&mut self) -> Result<(), ContractError> {
        let hwnd = lock(&self.shared).hwnd();
        if hwnd.is_null() {
            return Ok(());
        }
        let dib = self.dib.as_ref().ok_or_else(|| {
            ContractError::Backend("present: 尚未准备 DIB 就请求上屏".to_string())
        })?;
        let paint = DibPaint {
            mem_dc: dib.mem_dc as usize,
            width: dib.width,
            height: dib.height,
        };
        // SAFETY: hwnd 有效；GetDC 与 ReleaseDC 成对。
        let hdc = unsafe { win32::GetDC(hwnd) };
        if hdc.is_null() {
            // 取 DC 失败不报错：DIB 已在共享状态，WM_PAINT 会用最近一帧重铺。
            return Ok(());
        }
        blit_dib(hdc, hwnd, paint);
        // SAFETY: 与上面的 GetDC 配对。
        unsafe {
            win32::ReleaseDC(hwnd, hdc);
        }
        Ok(())
    }

    /// 组装契约 §5 的注册项，六个句柄共享本宿主的窗口状态。
    pub fn backend(&self) -> WindowsBackend {
        WindowsBackend {
            shared: Arc::clone(&self.shared),
            caps: self.caps,
            job: self.job.clone(),
        }
    }

    /// 任务池句柄。
    pub fn jobs(&self) -> job::WindowsJob {
        self.job.clone()
    }

    /// 把共享队列里的事件灌进公共层，并同步归一化所需的度量。
    fn absorb(&mut self) -> Absorbed {
        let mut absorbed = false;
        let (state_update, displays, quit) = {
            let mut guard = lock(&self.shared);
            while let Some(event) = guard.surface_events.pop_front() {
                self.surface.on_event(event.into_event());
                absorbed = true;
            }
            while let Some(raw) = guard.raw_input.pop_front() {
                self.input.push(raw);
                absorbed = true;
            }
            let state = guard.pending_state.take();
            let displays = guard.pending_displays.take();
            (state, displays, guard.quit)
        };
        self.sync_metrics();
        Absorbed {
            absorbed: absorbed || state_update.is_some() || displays.is_some(),
            state: state_update,
            displays,
            quit,
        }
    }

    /// 归一化上下文跟随窗口 DPI / 尺寸 / 暗色模式。
    ///
    /// Windows 的时间基准就是 QPC 秒（相对进程起点），所以 `time_origin` 恒为 0。
    fn sync_metrics(&mut self) {
        let (scale, dark) = {
            let guard = lock(&self.shared);
            (guard.scale(), guard.dark)
        };
        self.input.ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: if scale > 0.0 { scale } else { 1.0 },
                size_px: self.surface.extent,
                safe_area: Insets::ZERO,
                dark_mode: dark,
            },
            time_origin: 0.0,
        };
    }
}

impl Drop for WindowsHost {
    fn drop(&mut self) {
        let hwnd = lock(&self.shared).hwnd();
        if !hwnd.is_null() {
            // SAFETY: hwnd 由本宿主创建；销毁会同步触发 `WM_DESTROY`，随后把残留消息抽干。
            unsafe {
                DestroyWindow(hwnd);
                let mut msg = new_msg();
                while window::peek_message(&mut msg) {
                    if msg.message == wm::QUIT {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        // 窗口过程已不再绘制：清掉共享状态里的 DIB 元数据与旧帧，再释放 GDI 资源。
        {
            let mut guard = lock(&self.shared);
            guard.dib = None;
            guard.frame = None;
        }
        if let Some(dib) = self.dib.take() {
            dib.dispose();
        }
    }
}

impl SurfaceProvider for WindowsHost {
    fn acquire(&self) -> SurfaceLease {
        self.surface.acquire()
    }

    fn current_generation(&self) -> geom23_contracts::surface::Generation {
        self.surface.current_generation()
    }
}

impl InputSource for WindowsHost {
    fn drain(&mut self, sink: &mut dyn InputSink) {
        self.input.drain(sink);
    }
}

impl ImeHost for WindowsHost {
    fn set_candidate_anchor(&mut self, p: Point2D) {
        let hwnd = lock(&self.shared).hwnd();
        ime::apply_candidate_anchor(hwnd, p);
    }
}

/// [`WindowsHost::absorb`] 的返回值。
struct Absorbed {
    /// 是否处理过任何事件。
    absorbed: bool,
    /// 待派发的窗口状态。
    state: Option<WindowState>,
    /// 待派发的显示器集合。
    displays: Option<Vec<DisplayInfo>>,
    /// 是否已退出。
    quit: bool,
}

/// W4 探针开关（`GEOM23_W4_PROBE=1`）：仅打印首帧客户区/DIB 尺寸与是否拉伸。
fn w4_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("GEOM23_W4_PROBE").is_ok())
}

/// 把持久 DIB（自上而下 BGRA）铺到设备上下文：目标取客户区；1:1 用 `BitBlt`，否则最近邻缩放。
fn blit_dib(hdc: win32::HDC, hwnd: win32::HWND, dib: DibPaint) {
    let mut rect = win32::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: hwnd 有效；rect 是本地出参。
    if unsafe { win32::GetClientRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return;
    }
    let source_w = dib.width as i32;
    let source_h = dib.height as i32;
    if source_w <= 0 || source_h <= 0 {
        return;
    }
    if w4_probe_enabled() {
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!(
                "w4dim\tclient={width}x{height}\tdib={source_w}x{source_h}\tstretch={}",
                width != source_w || height != source_h
            );
        }
    }
    let mem_dc = dib.mem_dc as win32::HDC;
    // SAFETY: `mem_dc` 与 DIB 由主线程持有且在窗口销毁前释放；客户区尺寸来自刚成功的 GetClientRect。
    unsafe {
        if width == source_w && height == source_h {
            win32::BitBlt(
                hdc,
                0,
                0,
                width,
                height,
                mem_dc,
                0,
                0,
                win32::SRCCOPY,
            );
        } else {
            // 缩放过渡帧用最近邻：避免默认 BLACKONWHITE 在彩色缩小时的布尔混合变暗。
            win32::SetStretchBltMode(hdc, win32::COLORONCOLOR);
            win32::StretchBlt(
                hdc,
                0,
                0,
                width,
                height,
                mem_dc,
                0,
                0,
                source_w,
                source_h,
                win32::SRCCOPY,
            );
        }
    }
}

/// 把一帧 BGRA（自上而下）铺到设备上下文：目标取客户区，源取整帧。
fn blit_frame(hdc: win32::HDC, hwnd: win32::HWND, frame: &Frame) {
    let mut rect = win32::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: hwnd 有效；rect 是本地出参。
    if unsafe { win32::GetClientRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return;
    }
    let header = win32::BITMAPINFOHEADER {
        size: size_of::<win32::BITMAPINFOHEADER>() as u32,
        width: frame.width as i32,
        // 负高度 = 自上而下 DIB，与帧缓冲的行序一致。
        height: -(frame.height as i32),
        planes: 1,
        bit_count: 32,
        compression: win32::BI_RGB,
        ..win32::BITMAPINFOHEADER::default()
    };
    // SAFETY: bits 指向帧缓冲（宽×高×4 字节），调用期间有效；header 是本地值。
    unsafe {
        win32::StretchDIBits(
            hdc,
            0,
            0,
            width,
            height,
            0,
            0,
            frame.width as i32,
            frame.height as i32,
            frame.bgra.as_ptr() as *const core::ffi::c_void,
            &header,
            win32::DIB_RGB_COLORS,
            win32::SRCCOPY,
        );
    }
}

/// 零值消息结构。
fn new_msg() -> MSG {
    // SAFETY: `MSG` 是纯 POD，全零是合法初值（系统随后覆盖全部字段）。
    unsafe { core::mem::zeroed() }
}

/// Windows 后端注册项（§5）：六个能力各返回一份共享窗口状态的句柄。
#[derive(Clone)]
pub struct WindowsBackend {
    /// 与宿主共享的窗口状态。
    shared: Arc<Mutex<WinState>>,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 任务池。
    job: job::WindowsJob,
}

impl WindowsBackend {
    /// 建一个不持有窗口的注册项：注册与能力探测可用，Surface / 输入要等 [`WindowsHost`] 建窗后才有事件。
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(WinState::new())),
            caps: surface::probe_caps(),
            job: job::WindowsJob::default(),
        }
    }
}

impl Default for WindowsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for WindowsBackend {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn surface(&self) -> Box<dyn SurfaceBackend> {
        Box::new(surface::WindowsSurface {
            state: Arc::clone(&self.shared),
            caps: self.caps,
        })
    }

    fn window(&self) -> Box<dyn WindowBackend> {
        Box::new(window::WindowsWindow {
            state: Arc::clone(&self.shared),
        })
    }

    fn input(&self) -> Box<dyn InputBackend> {
        Box::new(input::WindowsInput {
            state: Arc::clone(&self.shared),
        })
    }

    fn ime(&self) -> Option<Box<dyn ImeBackend>> {
        Some(Box::new(ime::WindowsIme {
            state: Arc::clone(&self.shared),
        }))
    }

    fn job(&self) -> Box<dyn JobBackend> {
        Box::new(self.job.clone())
    }

    fn vsync(&self) -> Box<dyn VsyncBackend> {
        Box::new(vsync::WindowsVsync::default())
    }
}

/// 本进程累计 CPU 时间（user + kernel，纳秒）；`GetProcessTimes` 取不到返回 `None`。
///
/// 供公共层 [`crate::process`] 转出（性能面板 CPU 占用 = 两次采样的 CPU 增量 ÷ 墙钟增量）。
pub fn process_cpu_time_ns() -> Option<u64> {
    win32::process_cpu_time_ns()
}

/// 本进程常驻内存（工作集，字节）；`GetProcessMemoryInfo` 取不到返回 `None`。
pub fn process_resident_bytes() -> Option<u64> {
    win32::process_resident_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 收集窗口事件。
    #[derive(Default)]
    struct Sink {
        /// 收到的状态快照。
        states: Vec<WindowState>,
        /// 最近一次显示器条数。
        displays: usize,
    }

    impl WindowEvents for Sink {
        fn on_state(&mut self, state: WindowState) {
            self.states.push(state);
        }

        fn on_displays(&mut self, displays: &[DisplayInfo]) {
            self.displays = displays.len();
        }
    }

    #[test]
    fn window_opens_and_reports_surface() {
        let Ok(mut host) = WindowsHost::open(WindowOptions {
            title: String::from("geom23 平台自检"),
            width: 480,
            height: 320,
            resizable: true,
        }) else {
            panic!("建窗失败：需要交互桌面会话");
        };
        let mut sink = Sink::default();
        let _ = host.pump(&mut sink);

        let lease = host.acquire();
        // 请求的是逻辑尺寸，实际客户区像素 = vp × 当前像素密度（高 DPI 下会大于 480）。
        let density = f64::from(lease.dpi);
        let expected_w = (480.0 * density).round();
        let expected_h = (320.0 * density).round();
        assert!(
            (f64::from(lease.extent.width) - expected_w).abs() <= 2.0,
            "客户区宽 {} 应约等于 {}vp×密度 {}",
            lease.extent.width,
            480,
            lease.dpi
        );
        assert!(
            (f64::from(lease.extent.height) - expected_h).abs() <= 2.0,
            "客户区高 {} 应约等于 {}vp×密度 {}",
            lease.extent.height,
            320,
            lease.dpi
        );
        assert!(!lease.native.is_null(), "Created 之后必须有原生句柄");
        assert!(lease.dpi >= 1.0, "像素密度至少 1.0");
        assert!(!sink.states.is_empty(), "首帧应当派发一次 WindowState");
        assert!(sink.displays >= 1, "至少一台显示器");
        assert!(host.current_generation() > geom23_contracts::surface::Generation::FIRST);
    }

    #[test]
    fn close_quits_and_bumps_generation() {
        let Ok(mut host) = WindowsHost::open(WindowOptions::default()) else {
            panic!("建窗失败：需要交互桌面会话");
        };
        let mut sink = Sink::default();
        let _ = host.pump(&mut sink);
        let before = host.current_generation();
        host.request_close();
        let status = host.pump(&mut sink);
        assert_eq!(status, PumpStatus::Quit, "关窗后应当报告退出");
        assert!(host.current_generation() > before, "销毁必须推进代次");
    }

    #[test]
    fn displays_and_dark_mode_are_readable() {
        let displays = window::enumerate_displays();
        assert!(!displays.is_empty(), "枚举至少一台显示器");
        for display in &displays {
            assert!(display.size_px.width > 0 && display.size_px.height > 0);
            assert!(display.scale_factor >= 1.0);
        }
        let _ = window::dark_mode();
    }

    #[test]
    fn backend_hands_out_six_capabilities() {
        let backend = WindowsBackend::new();
        assert_eq!(backend.name(), "windows");
        assert!(backend.ime().is_some());
        assert_eq!(backend.surface().caps().max_texture_dim, 0);
    }
}
