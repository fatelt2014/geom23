// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Win32 窗口与消息循环。
//! 参数和返回：run_window(&WindowDesc, 回调) -> Result；回调每帧拿到 Canvas。
//! 一般用法：案例只实现 App::frame，用它把画布交回来画。
//! 用在案例：3D 案例 的开窗与逐帧回调

// Win32 的类型名（`HBRUSH`、`PAINTSTRUCT`、`MINMAXINFO`…）照抄系统头文件，
// 改名会让所有 FFI 对照阅读失效，因此连同 clippy 的缩略词规则一起放行。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr;
use std::sync::Once;
use std::time::{Duration, Instant};

use geom23_core::error::{Error, Result};

use super::event_loop::Translator;
use super::gdi::{Canvas, CanvasEnv};
use crate::event::EventQueue;
use crate::time::now_ns;
use crate::window::{
    Extent2D, FRAME_STAGES, PresentMode, STAGE_LOGIC, STAGE_PAINT, STAGE_WAIT, WindowDesc,
};
use geom23_core::time::probe::{FrameSample, StageProbe};

type HINSTANCE = *mut c_void;
type HWND = *mut c_void;
type HBRUSH = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HMENU = *mut c_void;
type HDC = *mut c_void;
type HBITMAP = *mut c_void;
type HGDIOBJ = *mut c_void;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
/// `WS_THICKFRAME | WS_MAXIMIZEBOX`：可拖动四角缩放的那两位。
const WS_RESIZE_BITS: u32 = 0x0004_0000 | 0x0001_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_QUIT: u32 = 0x0012;
/// 分辨率 / 刷新率 / 色深变化（换屏、改显示设置）。
const WM_DISPLAYCHANGE: u32 = 0x007E;

/// `PeekMessageW` 的标志：取到就从队列里摘掉。
const PM_REMOVE: u32 = 0x0001;
/// `BitBlt` 的光栅操作：直接拷贝。
const SRCCOPY: u32 = 0x00CC_0020;

const CS_HREDRAW_VREDRAW: u32 = 0x0003;
/// 没有这一位，系统根本不发 `WM_LBUTTONDBLCLK`，双击就只能靠「自己数时间」——
/// 那会和用户的系统双击速度设置打架。
const CS_DBLCLKS: u32 = 0x0008;
const GWLP_USERDATA: i32 = -21;

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
struct CREATESTRUCTW {
    lpCreateParams: *mut c_void,
    hInstance: HINSTANCE,
    hMenu: HMENU,
    hwndParent: HWND,
    cy: i32,
    cx: i32,
    y: i32,
    x: i32,
    style: i32,
    lpszName: *const u16,
    lpszClass: *const u16,
    dwExStyle: u32,
}

#[repr(C)]
#[derive(Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct MINMAXINFO {
    ptReserved: POINT,
    ptMaxSize: POINT,
    ptMaxPosition: POINT,
    /// 用户拖动边框能缩到的最小**外框**尺寸。
    ptMinTrackSize: POINT,
    ptMaxTrackSize: POINT,
}

#[repr(C)]
#[derive(Default)]
struct PAINTSTRUCT {
    hdc: *mut c_void,
    fErase: i32,
    rcPaint: RECT,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> isize;
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    fn PeekMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: u32,
        wMsgFilterMax: u32,
        wRemoveMsg: u32,
    ) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    fn PostQuitMessage(nExitCode: i32);
    fn PostMessageW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> i32;
    fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: i32) -> i32;
    fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> *mut c_void;
    fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> i32;
    fn GetDC(hWnd: HWND) -> HDC;
    fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> i32;
    fn GetDpiForWindow(hWnd: HWND) -> u32;
    fn SetProcessDPIAware() -> i32;
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
    /// 最小化判定：客户区为 0×0 之外，`IsIconic` 还能区分「隐藏但保留尺寸」。
    fn IsIconic(hWnd: HWND) -> i32;
    /// `SW_HIDE` 后窗口仍然存在、消息照收，但用户看不见。
    fn IsWindowVisible(hWnd: HWND) -> i32;
    /// 分层窗口的 alpha：只为「临时切成分层窗口，强制 DWM 重建合成表面」服务。
    fn SetLayeredWindowAttributes(hWnd: HWND, crKey: u32, bAlpha: u8, dwFlags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    /// 建一张「像素内存直接可写」的位图（DIB section），返回的指针就是行起始地址。
    /// 后缓冲只用这一种；`CreateCompatibleBitmap` 不用了（像素在 GDI 内部，写不进去）。
    fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BitmapInfo,
        usage: u32,
        ppvBits: *mut *mut c_void,
        hSection: HGDIOBJ,
        offset: u32,
    ) -> HBITMAP;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn BitBlt(
        hdcDest: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: HDC,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn DeleteObject(ho: HGDIOBJ) -> i32;
    fn DeleteDC(hdc: HDC) -> i32;
}

// `DwmFlush`：等到下一次桌面合成完成，等价于「等垂直同步」。
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmFlush() -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
}

// `timeBeginPeriod`：把系统定时器分辨率从默认 ~15.6ms 提到 1ms。
//
// 平台开发工程师：`target_fps` 靠 `sleep` 补齐帧预算，而 Windows 默认的 sleep 粒度是
// 15.6ms——不先提精度，`target_fps=60` 会退化成 ~31ms（32fps），比不设上限还糟。
// 只在循环期间提，退出前恢复（`timeEndPeriod`），否则会拖累整机省电。
#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(uPeriod: u32) -> u32;
    fn timeEndPeriod(uPeriod: u32) -> u32;
}

/// 回调对消息循环的意图。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    /// 继续跑。
    Continue,
    /// 画完这一帧后关闭窗口，并退出消息循环。
    Exit,
}

type FrameFn = Box<dyn FnMut(&mut EventQueue, Canvas) -> Flow>;

/// 兼容位图后缓冲：一整帧画在内存 DC 上，最后一次 `BitBlt` 贴到窗口。
///
/// 直接画窗口 DC 时，`fill` 与逐行 `text` 之间会露出中间状态：拖动窗口、遮挡恢复时
/// 用户能看见闪烁和半成品行。后缓冲把「画」与「呈现」分开。
///
/// 位图是 **DIB section**，不是 `CreateCompatibleBitmap`：后者的像素在 GDI 内部，
/// 只有 `SetDIBitsToDevice`/`BitBlt` 这类调用能把数据送进去，GDI 要按屏幕格式逐像素
/// 转换一遍（2560×1600 实测 1.5–1.8 ms）。DIB section 的 `bits` 就是一块普通内存，
/// 案例的 BGRA 缓冲可以逐行 `memcpy` 直接落进后缓冲（同一尺寸实测 0.5–0.7 ms），
/// 少了转换这一趟。
struct BackBuffer {
    mem_dc: HDC,
    bitmap: HBITMAP,
    /// 位图像素内存的首地址（top-down 32bpp BGRA，行宽 = `extent.width`）。
    /// 句柄被释放后即失效，所以生命周期与 `bitmap` 绑定。
    bits: *mut u32,
    /// 创建内存 DC 时被替换进去的原始位图（1×1 单色），释放前要换回去。
    old_bitmap: HGDIOBJ,
    extent: Extent2D,
}

/// `BITMAPINFOHEADER`（40 字节）+ 一个调色板项，凑成 `BITMAPINFO`。
/// DIB section 只要 32bpp `BI_RGB`，调色板用不上，但结构体必须带那一项。
#[repr(C)]
#[derive(Clone, Copy)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

/// `BITMAPINFO` = 头 + 1 个 `RGBQUAD`（4 字节）。
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

impl BackBuffer {
    /// 按客户区尺寸建一张，替换 `slot` 里已有的那张。
    ///
    /// # Safety
    ///
    /// `hwnd` 必须是有效窗口句柄，且在当前线程上。
    unsafe fn create(hwnd: HWND, extent: Extent2D) -> Option<Self> {
        if extent.is_empty() {
            return None;
        }
        // SAFETY: hwnd 有效；成对释放由下面的失败分支与本函数的 Drop 负责。
        unsafe {
            let screen = GetDC(hwnd);
            if screen.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen);
            if mem_dc.is_null() {
                ReleaseDC(hwnd, screen);
                return None;
            }
            // 屏幕 DC 只为「建一个同屏幕格式的内存 DC」用，用完立刻还。
            ReleaseDC(hwnd, screen);
            // 负高度 = top-down：DIB 默认自下而上，正高度会让整幅画面上下颠倒。
            let info = BitmapInfo {
                header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: extent.width as i32,
                    bi_height: -(extent.height as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: 0, // BI_RGB
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                colors: [0],
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap = CreateDIBSection(
                mem_dc,
                &info,
                0, // DIB_RGB_COLORS
                &mut bits,
                ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(mem_dc);
                return None;
            }
            let old_bitmap = SelectObject(mem_dc, bitmap);
            Some(Self {
                mem_dc,
                bitmap,
                bits: bits as *mut u32,
                old_bitmap,
                extent,
            })
        }
    }

    /// 把后缓冲贴到目标 DC 的左上角。
    ///
    /// # Safety
    ///
    /// `dest` 必须是当前线程上有效的设备上下文。
    unsafe fn blit_to(&self, dest: HDC) {
        // SAFETY: 源 DC 由本结构持有，尺寸由 `extent` 决定；目标 DC 由调用方保证。
        unsafe {
            BitBlt(
                dest,
                0,
                0,
                self.extent.width as i32,
                self.extent.height as i32,
                self.mem_dc,
                0,
                0,
                SRCCOPY,
            );
        }
    }
}

/// 一块客户区矩形（物理 px，左上角原点）。平台内部只用来描述「要贴哪几块」。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IntRect {
    /// 左边。
    pub x: i32,
    /// 上边。
    pub y: i32,
    /// 宽。
    pub w: i32,
    /// 高。
    pub h: i32,
}

impl IntRect {
    /// 空矩形（宽或高 <= 0）不产生绘制。
    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

/// 一块 UI 区域一次排队最多记几块。四个够用：性能面板、业务面板、色板、`< BACK`。
pub const PRESENT_REGION_CAP: usize = 4;

impl Drop for BackBuffer {
    fn drop(&mut self) {
        // SAFETY: 三个句柄都由本结构创建，且此刻没有任何 DC 还在使用这块位图。
        unsafe {
            SelectObject(self.mem_dc, self.old_bitmap);
            DeleteObject(self.bitmap);
            DeleteDC(self.mem_dc);
        }
    }
}

/// 挂在窗口上的状态。**刻意不带泛型**：`WndProc` 只拿得到 `*mut c_void`，
/// 用泛型还要再造一层类型擦除，不如在入口处就 box 成 trait object。
pub(super) struct HostState {
    on_frame: FrameFn,
    /// 本帧累积的输入事件。出一帧时交给回调，回调返回后清空。
    events: EventQueue,
    /// 消息 → 事件的翻译器（跨消息保留鼠标位置、离开跟踪、代理对）。
    translator: Translator,
    /// 后缓冲。惰性创建，客户区尺寸变化时重建。
    back: Option<BackBuffer>,
    /// 呈现节奏，决定泵每轮画完怎么等。
    ///
    /// 帧率上限（`WindowDesc::target_fps`）没有存在这里：它在循环开始前就算成了
    /// 一个固定的 `budget`，运行期不会变，多存一份只会让人以为能热改。
    present_mode: PresentMode,
    /// 是否由平台层把后缓冲 `BitBlt` 上屏（`WindowDesc::cpu_present`）。
    /// `false` = 画面由 GPU 交换链自己呈现，这里不许再盖一层 GDI。
    /// 运行期可由 `Canvas::set_cpu_present` 改写：执行者能切的案例按帧切换。
    pub(super) cpu_present: bool,
    /// 本帧「什么都不用上屏」（`Canvas::set_skip_present`）：贴后缓冲与弹层都跳过。
    /// 与 `events` 同一生命周期——出一帧就清，下一帧由案例重新声明。
    pub(super) skip_present: bool,
    /// GPU 档下**只补 UI** 的那几块（`Canvas::set_present_regions`）。
    /// 非空时即使 `cpu_present == false`，帧末也用分层弹层把这几块贴到主窗口之上。
    pub(super) present_regions: [Option<IntRect>; PRESENT_REGION_CAP],
    /// UI 补层的弹层窗口（`overlay.rs`）。GPU 档的 `BitBlt` 到窗口 DC 不会显示，
    /// 所以 UI 只能走独立窗口。
    overlays: super::overlay::Overlays,
    /// 已经出过多少帧。**只由泵驱动的逻辑帧累加**，`WM_PAINT` 兜底不算。
    frames: u64,
    /// 帧分段计时。段名与语义由 `crate::window::FRAME_STAGES` 定，记账与报表在 `core`。
    probe: StageProbe<4>,
    /// 上一帧的明细，带 1 帧延迟交给 `Canvas::timing()`。
    last_timing: Option<FrameSample<4>>,
    /// 窗口所在显示器的刷新率（Hz），`None` = 量不到。
    ///
    /// 缓冲在这里而不是每帧查询：它只在换屏（`WM_DPICHANGED`）、显示设置变化
    /// （`WM_DISPLAYCHANGE`）时变，每次查询是一次跨进程调用。
    refresh_hz: Option<f32>,
    /// 上次算刷新率时用的 DPI。DPI 变了说明窗口换了屏，刷新率要重取。
    refresh_dpi: u32,
    /// 允许缩到的最小客户区（由 `WindowDesc::min_extent` 决定）。
    min_client: Extent2D,
    /// 外框 - 客户区的差值。`WM_GETMINMAXINFO` 要的是外框尺寸，得把这两项补回去。
    frame_dw: i32,
    frame_dh: i32,
}

const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_FRAMECHANGED: u32 = 0x0020;

/// 把窗口外框调整到「客户区正好是 `want`」，返回「外框 - 客户区」的差值。
///
/// 不用 `AdjustWindowRectEx`：它按**系统 DPI** 算边框，在 200% 缩放的高分屏上会算小，
/// 用户要 900×560 实际拿到 890×528。先建窗、量一次客户区与外框的差值，再补回去，
/// 与 DPI、主题、窗口样式都无关。代价是多一次 `SetWindowPos`（用户看不到闪烁）。
fn fix_client_size(hwnd: HWND, want: Extent2D) -> (i32, i32) {
    // SAFETY: hwnd 刚创建且有效。
    unsafe {
        let mut client = RECT::default();
        let mut window = RECT::default();
        GetClientRect(hwnd, &mut client);
        GetWindowRect(hwnd, &mut window);

        let dw = want.width as i32 - (client.right - client.left);
        let dh = want.height as i32 - (client.bottom - client.top);
        if dw == 0 && dh == 0 {
            return (0, 0);
        }

        let w = (window.right - window.left) + dw;
        let h = (window.bottom - window.top) + dh;
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            0,
            0,
            w,
            h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );

        // 改完再量一次：外框 - 客户区就是边框厚度，`WM_GETMINMAXINFO` 要用它把
        // 「客户区下限」换算成「外框下限」。
        let mut client = RECT::default();
        let mut window = RECT::default();
        GetClientRect(hwnd, &mut client);
        GetWindowRect(hwnd, &mut window);
        (
            (window.right - window.left) - (client.right - client.left),
            (window.bottom - window.top) - (client.bottom - client.top),
        )
    }
}

static REGISTER_CLASS: Once = Once::new();

/// 开窗并进入消息循环，阻塞到窗口关闭或回调要求退出。**不看输入事件**。
///
/// `engine::runner` 现在用的是这个；需要交互的应用用
/// [`run_window_with_events`]。二者共用同一条消息循环，区别只在回调签名。
pub fn run_window<F>(desc: &WindowDesc<'_>, mut on_paint: F) -> Result<()>
where
    F: FnMut(Canvas) -> Flow + 'static,
{
    run_window_with_events(desc, move |_events, canvas| on_paint(canvas))
}

/// 开窗并进入消息循环，每帧把「这一帧的事件」和画布一起交给回调。
///
/// 事件在回调**返回后清空**：一帧就是事件的生命周期。要跨帧查「现在按着吗」，
/// 请把事件喂给 [`crate::input::InputState`]，它专门负责这件事。
pub fn run_window_with_events<F>(desc: &WindowDesc<'_>, on_frame: F) -> Result<()>
where
    F: FnMut(&mut EventQueue, Canvas) -> Flow + 'static,
{
    if desc.extent.is_empty() {
        return Err(Error::InvalidArgument);
    }

    let class = super::wide_str("Geom23Window");

    let mut register_err: Option<&'static str> = None;
    REGISTER_CLASS.call_once(|| {
        // SAFETY: GetModuleHandleW(null) 返回本进程模块句柄，恒有效。
        let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
        let wc = WNDCLASSW {
            style: CS_HREDRAW_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: 4 as HBRUSH, // BLACK_BRUSH 的 stock 索引
            lpszMenuName: ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        // SAFETY: wc 在调用期间存活，类名字符串以 NUL 结尾。
        if unsafe { RegisterClassW(&wc) } == 0 {
            register_err = Some("RegisterClassW 失败");
        }
    });
    if let Some(msg) = register_err {
        return Err(Error::Init(msg));
    }

    let state = Box::new(HostState {
        on_frame: Box::new(on_frame),
        events: EventQueue::new(),
        translator: Translator::new(),
        back: None,
        present_mode: desc.present_mode,
        cpu_present: desc.cpu_present,
        skip_present: false,
        present_regions: [None; PRESENT_REGION_CAP],
        overlays: super::overlay::Overlays::new(),
        frames: 0,
        probe: StageProbe::new(FRAME_STAGES),
        last_timing: None,
        refresh_hz: None,
        refresh_dpi: 0,
        min_client: desc.min_extent,
        frame_dw: 0,
        frame_dh: 0,
    });
    let state_ptr = Box::into_raw(state) as *mut c_void;

    let title = super::wide_str(desc.title);
    // SAFETY: 类名与标题以 NUL 结尾且在本函数内存活；state_ptr 由本函数持有，
    // 生命周期覆盖整个窗口。
    //
    // DPI 必须用 per-monitor v2（-4），不能用 `SetProcessDPIAware`（system aware）：
    // system aware 的应用在 200% 缩放的屏幕上会被系统整体虚拟化，结果是
    // 「要 900×560 客户区，实际得到 890×528」，连字号都会差一截。
    // -4 不可用时（Win10 之前）退回旧接口，此时至少能跑。
    // 与 `dpi::system_scale` 共用同一条感知设置：建窗前先问系统 DPI 时，进程若还是
    // unaware，`GetDpiForSystem` 只会给 96，1280 逻辑单位就被建成 1280 物理像素。
    ensure_dpi_aware();
    // 不可缩放时去掉 `WS_THICKFRAME` / `WS_MAXIMIZEBOX`，否则用户仍能拖四角，
    // 拖完画面却按另一种逻辑重排，看起来就像「面板坏了」。
    let style = if desc.resizable {
        WS_OVERLAPPEDWINDOW
    } else {
        WS_OVERLAPPEDWINDOW & !WS_RESIZE_BITS
    };

    // SAFETY: 同上。
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            desc.extent.width as i32,
            desc.extent.height as i32,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            state_ptr,
        )
    };

    if hwnd.is_null() {
        // SAFETY: 状态未被任何窗口接管，收回所有权避免泄漏。
        unsafe { drop(Box::from_raw(state_ptr as *mut HostState)) };
        return Err(Error::Init("CreateWindowExW 失败"));
    }

    // 建窗时 `desc.extent` 是**逻辑单位（pt）**，先当 px 建一个临时客户区；
    // 拿到 hwnd 后用**窗口自己的 DPI** 才算得准。
    // 不能用 `GetDpiForSystem`：建窗那一刻进程刚设感知，它可能仍返回 96
    // （实测踩过：客户区停在 1280×800，而窗口自己的 DPI 已经是 192）。
    // sdk · dpi::scale_from_dpi(dpi: u32) -> f32｜来源 01_geom23_sdk/platform/src/dpi.rs
    // SAFETY: hwnd 已创建且有效。
    let scale_now = crate::dpi::scale_from_dpi(unsafe { GetDpiForWindow(hwnd) });
    let want_px = Extent2D::new(
        (desc.extent.width as f32 * scale_now).round() as u32,
        (desc.extent.height as f32 * scale_now).round() as u32,
    );
    // 窗口不超过屏幕：屏幕尺寸本身就是物理像素，这里只比大小，不掺单位换算。
    // sdk · win::ffi::GetSystemMetrics(index: i32) -> i32｜来源 01_geom23_sdk/platform/src/win/ffi.rs
    // SAFETY: 无参数、无指针；0 = SM_CXSCREEN、1 = SM_CYSCREEN。
    let (screen_w, screen_h) = unsafe {
        (
            crate::win::ffi::GetSystemMetrics(0),
            crate::win::ffi::GetSystemMetrics(1),
        )
    };
    let want_px = if screen_w > 0 && screen_h > 0 {
        Extent2D::new(
            want_px.width.min(screen_w as u32),
            want_px.height.min(screen_h as u32),
        )
    } else {
        want_px
    };
    let (frame_dw, frame_dh) = fix_client_size(hwnd, want_px);
    // SAFETY: state_ptr 由本函数持有、窗口已接管；这里只是补两个创建后才知道的值，
    // 消息循环尚未开始，不存在并发访问。
    unsafe {
        let state = &mut *(state_ptr as *mut HostState);
        state.frame_dw = frame_dw;
        state.frame_dh = frame_dh;
    }

    let mut msg = MSG::default();
    // 先出一帧垫底：`PresentMode::Off` 时不主动出帧，`WM_PAINT` 兜底贴的就是这张；
    // `Vsync`/`Uncapped` 下也避免了窗口第一次可见时的一下白闪。
    // SAFETY: hwnd 已创建，状态指针有效，消息循环尚未开始。
    unsafe {
        present_frame(hwnd);
    }

    // 泵：排空消息 → 出一帧 → 按呈现节奏等。`WM_PAINT` 只是兜底，不推进逻辑帧。
    //
    // 平台开发工程师：新后端照这个结构写，别用定时器。定时器精度（Windows 默认
    // ~15.6ms）会把帧率钉在 30~64 之间抖，而且「遮挡/拖动 → WM_PAINT」会额外多算
    // 一帧，帧统计直接失真。判断「该退出」只看 WM_QUIT 与回调的 Flow::Exit。
    let mut running = true;
    // 帧预算：`target_fps` 换算成「一轮至少花多久」。`None` 时不补。
    //
    // 平台开发工程师：这里是**唯一的节拍**来源。上层要把 `EngineConfig::target_fps`
    // 传下来，只需 `WindowDesc::with_target_fps`，不要在 engine 里再 sleep 一遍——
    // 两处各自补时间会让实际帧率对不上任何一边设的值。
    let budget = pacing_budget(desc.target_fps);
    if budget.is_some() {
        // SAFETY: 只是调系统的定时器精度，失败也不影响正确性（只是补时会粗一点）。
        unsafe {
            timeBeginPeriod(1);
        }
    }

    while running {
        let frame_start = Instant::now();
        // 帧边界 = 「上一帧已经呈现完、开始排消息」这一刻，所以 `wait`（上一帧末尾
        // 等垂直同步 / 补预算）落在**上一帧**的账上，`total` 才等于相邻两帧起点之差。
        // SAFETY: 只读状态指针，同线程。
        unsafe {
            if let Some(state) = state_ptr.cast::<HostState>().as_mut() {
                state.probe.begin_frame(now_ns());
            }
        }
        // 1) 排空队列。PeekMessageW 不阻塞，队列空了立刻出帧。
        loop {
            // SAFETY: msg 由本函数持有，PM_REMOVE 表示取到就摘掉。
            let got = unsafe { PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) };
            if got == 0 {
                break;
            }
            if msg.message == WM_QUIT {
                running = false;
                break;
            }
            // SAFETY: msg 已由 PeekMessageW 填充。
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !running {
            break;
        }

        // 2) 出一帧。窗口已销毁（WM_QUIT 之外的另一条路径）时 present_frame 返回 false。
        //
        // 两种情况不出逻辑帧、改为**阻塞等消息**：
        // - `PresentMode::Off`：只在系统要求重绘时画（`WM_PAINT` 兜底）；
        // - 窗口不可见（最小化 / `SW_HIDE`）：没人看得见，推 60fps 纯烧电。恢复显示时
        //   系统会发 `WM_SIZE` / `WM_PAINT` 把我们叫醒，下一轮自然接着画。
        // 不阻塞的话这两种状态都会在 `DwmFlush` 上以 60Hz 空转。
        if state_present_mode(state_ptr) == PresentMode::Off || !window_visible(hwnd) {
            // SAFETY: hwnd 有效；msg 由本函数持有。
            if !unsafe { pump_one_blocking(&mut msg) } {
                break;
            }
            // 这一轮没出帧，把开了的帧收掉，否则下一轮 `begin_frame` 会把两段并成一帧。
            // SAFETY: 同线程访问泵持有的状态。
            unsafe {
                if let Some(state) = state_ptr.cast::<HostState>().as_mut() {
                    state.probe.end_frame(now_ns());
                }
            }
            continue;
        }

        // SAFETY: hwnd 在 WM_DESTROY 之前一直有效；present_frame 内部自取状态并校验。
        if !unsafe { present_frame(hwnd) } {
            break;
        }

        // 3) 等。这一段（合成器 + 补预算）记在 `wait` 段上——它就是「上一帧呈现完
        //    到下一帧开始」的全部时间，展示层看到的 WAIT 就是它。
        // SAFETY: 同线程访问泵持有的状态。
        let waited_to = unsafe {
            let t0 = now_ns();
            if let Some(state) = state_ptr.cast::<HostState>().as_mut() {
                state.probe.begin(STAGE_WAIT, t0);
            }
            match state_present_mode(state_ptr) {
                // 等下一次桌面合成：帧率锁在显示器刷新率，且不与合成器撕裂。
                PresentMode::Vsync => {
                    // SAFETY: DwmFlush 无参数、无副作用（不成功也不影响正确性）。
                    DwmFlush();
                }
                // 全速：不等待。会把一个核跑满，只用于压测。
                PresentMode::Uncapped => {}
                // 上面已单独处理。
                PresentMode::Off => {}
            }
            // 帧率上限：把这一轮补齐到预算。放在 present_mode 的等待**之后**，
            // 两者叠加（先等合成器，再补剩余）。
            if let Some(budget) = budget {
                wait_until(frame_start, budget);
            }
            now_ns()
        };

        // SAFETY: 同线程访问泵持有的状态。
        unsafe {
            if let Some(state) = state_ptr.cast::<HostState>().as_mut() {
                state.probe.end(STAGE_WAIT, waited_to);
                // 落这一帧的账，并把明细留给下一帧的 `Canvas::timing()`。
                if let Some(sample) = state.probe.end_frame(now_ns()) {
                    state.last_timing = Some(sample);
                }
            }
        }
    }

    if budget.is_some() {
        // SAFETY: 与上面的 timeBeginPeriod(1) 配对，恢复系统默认粒度。
        unsafe {
            timeEndPeriod(1);
        }
    }

    // SAFETY: 消息循环已结束，窗口不再访问该指针，收回所有权（后缓冲随 Drop 释放）。
    unsafe { drop(Box::from_raw(state_ptr as *mut HostState)) };

    Ok(())
}

/// `target_fps` → 每轮最短耗时。`None` / `Some(0)` → 不限。
///
/// 平台开发工程师：上限按 1ms 预算截断——`Some(2000)` 这种值没有意义，
/// 而且会让自旋把 CPU 吃满，不如当成「尽可能快」。
fn pacing_budget(target_fps: Option<u32>) -> Option<Duration> {
    match target_fps {
        None | Some(0) => None,
        Some(fps) => {
            let micros = (1_000_000u64 / fps as u64).max(1_000);
            Some(Duration::from_micros(micros))
        }
    }
}

/// 窗口此刻是否「值得画」：没最小化、也没被 `SW_HIDE`。
///
/// 平台开发工程师：这是 `Canvas::is_visible()` 的唯一来源，泵用它决定要不要阻塞省电，
/// 案例用它决定要不要跳过重活——两处必须是同一个判定，否则会出现「案例以为在省电、
/// 泵还在 60fps 空转」。
/// 用法：`if !window_visible(hwnd) { /* 阻塞等消息 */ }`；**不含**「被别的应用完全盖住」。
fn window_visible(hwnd: HWND) -> bool {
    // SAFETY: hwnd 由调用方保证在窗口销毁前有效；两个查询都只读、不改窗口状态。
    unsafe { IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 }
}

/// 阻塞等一条消息并派发，返回 `false` 表示该退出循环（`WM_QUIT` / 错误）。
///
/// # Safety
///
/// 必须在窗口过程所在线程调用，`msg` 指向调用方持有的 `MSG`。
unsafe fn pump_one_blocking(msg: &mut MSG) -> bool {
    // SAFETY: msg 由调用方持有；返回值 <= 0 表示 WM_QUIT 或错误。
    let got = unsafe { GetMessageW(msg, ptr::null_mut(), 0, 0) };
    if got <= 0 {
        return false;
    }
    if msg.message == WM_QUIT {
        return false;
    }
    // SAFETY: msg 已由 GetMessageW 填充。
    unsafe {
        TranslateMessage(msg);
        DispatchMessageW(msg);
    }
    true
}

/// 等这一轮把 `budget` 用满。已经超了就立刻返回。
///
/// 平台开发工程师：这里用「剩多少睡多少」，靠 `timeBeginPeriod(1)` 把 sleep 粒度压到
/// ~1ms；不要再退回 `SetTimer`——定时器的 WM_TIMER 与 WM_PAINT 会把「等」和「画」
/// 混成一条路径，帧统计就量不出真实的 wait。
/// 用法：`wait_until(frame_start, Duration::from_micros(16_666))`，循环里每轮调用一次。
fn wait_until(started: Instant, budget: Duration) {
    loop {
        let elapsed = started.elapsed();
        if elapsed >= budget {
            return;
        }
        // 留 1ms 余量：sleep 只会睡过头、不会睡不足，卡着剩下的时间睡必然帧率偏低。
        let remain = budget - elapsed;
        if remain <= Duration::from_millis(1) {
            // 最后一毫秒自旋：sleep(1ms) 实际可能睡 2~3ms，抖动比自旋更贵。
            std::hint::spin_loop();
        } else {
            std::thread::sleep(remain - Duration::from_millis(1));
        }
    }
}

/// 读一下当前窗口的呈现节奏；还没建状态时按默认值。
fn state_present_mode(state_ptr: *mut c_void) -> PresentMode {
    let state = state_ptr as *mut HostState;
    if state.is_null() {
        return PresentMode::default();
    }
    // SAFETY: 指针由 run_window_with_events 创建，循环期间一直有效；同线程访问。
    unsafe { (*state).present_mode }
}

/// 取挂在窗口上的状态指针；空指针表示还没建立（`WM_CREATE` 之前）或已经销毁。
///
/// # Safety
///
/// 必须在窗口过程所在线程调用，且 `hwnd` 是有效窗口句柄。
///
/// 用法：`win::gdi::Canvas::set_cpu_present` 借它改写 `cpu_present`（同线程、同一帧内）。
pub(super) unsafe fn state_ptr_of(hwnd: HWND) -> *mut HostState {
    // SAFETY: 见函数文档。
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostState }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    // 所有消息先过一遍翻译器：它在队列里攒事件，等到 `WM_PAINT` 时随画布一起交给回调。
    // 放在 match 之前而不是各分支里，是因为「哪些消息算输入」是平台知识，
    // 应该只在一处（`event_loop`）判断，窗口过程只管窗口生命周期。
    //
    // SAFETY: hwnd 是窗口过程收到的有效句柄，消息在创建它的线程上处理。
    let handled = unsafe {
        let ptr = state_ptr_of(hwnd);
        if ptr.is_null() {
            // 创建早期（`WM_CREATE` 之前）与销毁之后拿不到状态，直接交给系统。
            false
        } else {
            let HostState {
                events, translator, ..
            } = &mut *ptr;
            translator.translate(hwnd, msg, wparam, lparam, events)
        }
    };

    match msg {
        WM_CREATE => {
            // SAFETY: WM_CREATE 的 lparam 指向 CREATESTRUCTW，lpCreateParams 是入口传入的 state。
            unsafe {
                let cs = lparam as *const CREATESTRUCTW;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            }
            0
        }
        WM_ERASEBKGND => 1, // 背景由绘制覆盖，自己处理避免闪白
        WM_SIZE => {
            // 客户区变了：后缓冲尺寸对不上，下一次出帧会自动重建。
            // 这里只标记失效，让系统在我们「不出帧」的阶段（PresentMode::Off）
            // 也能重画；正常出帧时不依赖它。
            // SAFETY: hwnd 有效；整窗失效，等系统发 WM_PAINT。
            unsafe { InvalidateRect(hwnd, ptr::null(), 0) };
            0
        }
        WM_DISPLAYCHANGE => {
            // 分辨率 / 刷新率变了（改显示设置、外接屏上线），DPI 可能没变——
            // 把「上次算刷新率用的 DPI」清成 0，下一次出帧就会重取。
            // SAFETY: hwnd 有效，state 由本线程持有。
            unsafe {
                let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostState;
                if !state_ptr.is_null() {
                    (*state_ptr).refresh_dpi = 0;
                }
            }
            0
        }
        WM_GETMINMAXINFO => {
            // 限制「用户能把窗口缩到多小」：客户区不小于 `WindowDesc::min_extent`。
            // 没有这条，窗口能被拖成 1×1，任何布局都会退化成重叠的碎片。
            // SAFETY: lParam 指向系统提供的 MINMAXINFO，只在本次消息内有效。
            unsafe {
                let mmi = lparam as *mut MINMAXINFO;
                if !mmi.is_null() {
                    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HostState;
                    let (min_w, min_h) = if state_ptr.is_null() {
                        // 创建早期（GWLP_USERDATA 还没写入）用保守下限。
                        (240, 160)
                    } else {
                        let state = &*state_ptr;
                        // `min_client` 是 pt（对外单位）：按**此刻窗口的 DPI** 换算，
                        // 不存建窗时那一份——跨屏拖动后 DPI 会变，存旧的会让下限失真。
                        let s = crate::dpi::scale_from_dpi(GetDpiForWindow(hwnd));
                        (
                            (state.min_client.width as f32 * s).round() as i32
                                + state.frame_dw.max(0),
                            (state.min_client.height as f32 * s).round() as i32
                                + state.frame_dh.max(0),
                        )
                    };
                    (*mmi).ptMinTrackSize.x = min_w;
                    (*mmi).ptMinTrackSize.y = min_h;
                }
            }
            0
        }
        WM_PAINT => {
            // 系统强制重绘（首次显示、遮挡恢复、拖动、PrintWindow）。
            // 这里**只把已有画面贴回去**，不调回调、不推进逻辑帧——
            // 否则遮挡/拖动会被算成「白画了一帧」，帧统计跟着失真。
            // SAFETY: paint_fallback 要求 hwnd 有效且处于 WM_PAINT 中，这里两者都满足。
            unsafe {
                paint_fallback(hwnd);
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: 让 GetMessageW 返回 0，退出消息循环。
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            if handled {
                // 已经翻成事件并投进队列，不再交给系统：`WM_KEYDOWN` 若被
                // `DefWindowProc` 再处理一遍，未处理的键会触发系统提示音。
                0
            } else {
                // SAFETY: 交给系统默认处理。
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }
}

/// 出**一帧**：画进后缓冲 → 贴到窗口 → 交给回调（回调在画的同时跑）。
///
/// 返回 `false` 表示窗口已经不能画了（销毁、最小化到 0 面积之外的异常），
/// 消息循环应退出。
///
/// # Safety
///
/// 必须在窗口过程所在线程调用，`hwnd` 有效且窗口尚未销毁。
unsafe fn present_frame(hwnd: HWND) -> bool {
    // SAFETY: 见函数文档。
    let state_ptr = unsafe { state_ptr_of(hwnd) };
    if state_ptr.is_null() {
        return false;
    }

    let mut rc = RECT::default();
    // SAFETY: rc 由本函数持有。
    unsafe { GetClientRect(hwnd, &mut rc) };
    let extent = Extent2D::new(
        (rc.right - rc.left).max(0) as u32,
        (rc.bottom - rc.top).max(0) as u32,
    );
    // 最小化时客户区是 0×0：不出帧，但也不算退出，等恢复。
    if extent.is_empty() {
        return true;
    }
    // SAFETY: hwnd 有效。
    let dpi = match unsafe { GetDpiForWindow(hwnd) } {
        0 => 96,
        d => d,
    };

    // SAFETY: 状态由本函数上的循环持有，同线程访问。
    let state = unsafe { &mut *state_ptr };

    // 换屏才需要重取刷新率：DPI 相同说明还是同一块屏（多屏同 DPI 的少数情况下
    // 靠 `WM_DISPLAYCHANGE` 兜，见窗口过程）。
    if state.refresh_dpi != dpi || state.refresh_hz.is_none() {
        state.refresh_dpi = dpi;
        // SAFETY: hwnd 有效且属于本线程。
        state.refresh_hz = super::display::refresh_hz_of(hwnd);
    }
    // 可见性交给 `Canvas::is_visible()`：最小化时客户区已是 0×0（上面就返回了），
    // 这里覆盖的是 `SW_HIDE`。**不判「被别的应用盖住」**——那要逐窗口算遮挡，
    // 每分钟几十万次 `BitBlt` 省下来不值得（规范里明确不做遮挡判定）。
    let visible = window_visible(hwnd);

    // 后缓冲尺寸与客户区不一致就重建（首帧、改尺寸、跨 DPI 迁移都在这里）。
    let need_rebuild = match state.back.as_ref() {
        Some(back) => back.extent != extent,
        None => true,
    };
    if need_rebuild {
        state.back = None;
        // SAFETY: hwnd 有效，同线程。
        state.back = unsafe { BackBuffer::create(hwnd, extent) };
    }

    // 后缓冲建不出来（显存/句柄紧张）就退回直接画窗口 DC：慢一点，但还能跑。
    // SAFETY: hwnd 有效。
    let screen_dc = if state.back.is_some() {
        ptr::null_mut()
    } else {
        unsafe { GetDC(hwnd) }
    };
    // SAFETY: 二选一，见上。
    let target = match state.back.as_ref() {
        Some(back) => back.mem_dc,
        None => screen_dc,
    };
    if target.is_null() {
        return true;
    }

    let canvas = Canvas::new(
        hwnd,
        target,
        CanvasEnv {
            extent,
            dpi,
            refresh_hz: state.refresh_hz,
            visible,
            // SAFETY: GetModuleHandleW(null) 返回本进程模块句柄，恒有效；与建窗口时用的是同一个。
            hinstance: unsafe { GetModuleHandleW(ptr::null()) },
            // 后缓冲的像素内存：有它时 `present_bgra*` 直接逐行拷贝，不再走 GDI 转换。
            bits: state.back.as_ref().map_or(ptr::null_mut(), |b| b.bits),
            stride: state.back.as_ref().map_or(0, |b| b.extent.width),
        },
        state.last_timing,
    );

    // 字段分离借用：回调要 `&mut EventQueue`，同时 state 本体不能整体借出去。
    let HostState {
        on_frame,
        events,
        back,
        frames,
        probe,
        cpu_present,
        present_regions,
        skip_present,
        overlays,
        ..
    } = state;
    // 段 1 `logic`：回调进出之间。GDI 阶段用户代码就是直接调 `fill`/`text` 画，
    // 逻辑与光栅化发生在同一段里，物理上分不开——这正是 `paint` 段在 GDI 下接近 0 的原因。
    probe.begin(STAGE_LOGIC, now_ns());
    *frames += 1;
    let flow = on_frame(events, canvas);
    probe.end(STAGE_LOGIC, now_ns());
    // 事件的生命周期就是一帧：回调消费完就清掉，下一帧从干净的队列开始。
    events.clear();

    // 段 2 `paint`：把后缓冲贴到窗口（一次 `BitBlt`），这是 GDI 阶段真正的「提交」。
    probe.begin(STAGE_PAINT, now_ns());
    // 「这一帧没有新东西」由案例声明（`Canvas::set_skip_present`）：两张整屏拷贝都跳过。
    // 生命周期与 `events` 一样——读完就清，下一帧重新声明。
    let skip = std::mem::replace(skip_present, false);
    // 后缓冲 → 屏幕，一次整块拷贝，不会露出中间状态。
    if !skip
        && *cpu_present
        && screen_dc.is_null()
        && let Some(back) = back.as_ref()
    {
        // SAFETY: hwnd 有效；dst 只在本帧内使用，用完立即释放。
        unsafe {
            let dst = GetDC(hwnd);
            if !dst.is_null() {
                back.blit_to(dst);
                ReleaseDC(hwnd, dst);
            }
        }
    }
    // GPU 档的补丁层：交换链占着窗口的合成表面，GDI 贴到窗口 DC 的像素不显示，
    // 所以 UI 那几块改走分层弹层（`overlay.rs`），其余像素留给 GPU。
    //
    // CPU 档**也走弹层**（整窗一块）：DXGI flip 交换链一旦呈现过，DWM 就把窗口内容
    // 锁在那一帧上，拆链之后 `BitBlt` 到窗口 DC 的像素仍然不显示——用户看到的就是
    // 「切回 CPU 后画面冻在 GPU 那一帧、面板消失」。改走弹层之后两条通路共用同一个
    // 呈现面，切档不需要任何窗口表面交接，这类卡死从机制上就不存在了。
    if !skip
        && screen_dc.is_null()
        && let Some(back) = back.as_ref()
    {
        // 弹层贴多大，看**谁是这一帧的呈现者**：
        //
        // - `cpu_present == true`（CPU 出图）：**整窗一块**。交换链一旦呈现过，窗口的合成
        //   表面就归 DWM 的 flip 队列，`BitBlt` 到窗口 DC 的像素不显示（这一段见上）。此时
        //   若只贴案例报的那几块 UI 矩形，3D 那半边就冻在上一帧 GPU 画面上——用户看到的是
        //   「一点选中，整个画面不动了，把手也不出来」。
        //   案例报的矩形语义是「GPU 档要补的 UI」（`Canvas::set_present_regions` 的文档），
        //   CPU 档本来就不该由它决定贴多大：这一档整幅画面都在后缓冲里。
        // - `cpu_present == false`（GPU 出图）：只贴案例报的那几块，其余像素归交换链。
        //
        // 以前这里不看 `cpu_present`，一律按 `present_regions` 贴。凡是「GPU 档只报了卡片
        // 一块」的案例（`demo_mini` 正是），CPU 帧就只有卡片能上屏，3D 冻住。
        let full;
        let regions: &[Option<IntRect>; PRESENT_REGION_CAP] = if *cpu_present {
            let (w, h) = (back.extent.width as i32, back.extent.height as i32);
            full = {
                let mut list = [None; PRESENT_REGION_CAP];
                if w > 0 && h > 0 {
                    list[0] = Some(IntRect {
                        x: 0,
                        y: 0,
                        w,
                        h,
                    });
                }
                list
            };
            &full
        } else {
            present_regions
        };
        // SAFETY: 后缓冲本帧有效，弹层归本窗口。
        let _ = unsafe { overlays.apply(hwnd, back.mem_dc, regions) };
    }
    probe.end(STAGE_PAINT, now_ns());

    if !screen_dc.is_null() {
        // SAFETY: 与上面的 GetDC 成对。
        unsafe { ReleaseDC(hwnd, screen_dc) };
    }

    if flow == Flow::Exit {
        // SAFETY: hwnd 有效；关闭请求排在本次绘制之后处理，下一轮排消息时会走
        // WM_CLOSE → WM_DESTROY → WM_QUIT。
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    }
    true
}

/// `WM_PAINT` 兜底：把后缓冲里已有的画面贴回窗口，**不推进逻辑帧**。
///
/// 只在 `cpu_present = true`（GDI 上屏）时贴：GPU 交换链自己呈现时后缓冲根本没有画面，
/// 贴上去就是把一块未初始化的位图盖在 `vkQueuePresentKHR` 刚翻上去的帧上——
/// 遮挡恢复 / 拖动 / 首次显示各来一次，用户看到的就是「一闪一闪的黑块」。
///
/// # Safety
///
/// 必须在 `WM_PAINT` 处理中调用，且 `hwnd` 是有效窗口句柄。
unsafe fn paint_fallback(hwnd: HWND) {
    // SDK已补: `WM_PAINT` 兜底只贴 `cpu_present = true` 的后缓冲（window.rs:1112）——
    // 以后 GPU 上屏的窗口（`WindowDesc::without_cpu_present`）不得在 WM_PAINT 里贴 CPU 位图，
    // 否则一块没画过的后缓冲会盖掉 `vkQueuePresentKHR` 刚翻上去的帧。
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint/EndPaint 必须成对，且只在 WM_PAINT 内调用。
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };

    // SAFETY: hwnd 有效。
    let state_ptr = unsafe { state_ptr_of(hwnd) };
    if !state_ptr.is_null() {
        // SAFETY: 同线程访问由泵持有的状态。
        let state = unsafe { &*state_ptr };
        if state.cpu_present
            && let Some(back) = state.back.as_ref()
        {
            // SAFETY: hdc 由 BeginPaint 给出，本消息内有效。
            unsafe { back.blit_to(hdc) };
        }
    }

    // SAFETY: 与 BeginPaint 配对。
    unsafe { EndPaint(hwnd, &ps) };
}

/// 整窗失效，让系统下一轮发 `WM_PAINT`（走 [`paint_fallback`] 把后缓冲贴回去）。
///
/// 用在哪：呈现者从 GPU 交换链切回 GDI 的那一帧——交换链刚呈现的那帧还留在窗口的
/// 合成表面上，不整窗重贴一次，用户看到的就是「切回 CPU 后画面冻住」。
///
/// # Safety
///
/// `hwnd` 必须属于本线程且未销毁。
pub(crate) unsafe fn invalidate_all(hwnd: HWND) {
    // SAFETY: 调用方保证 hwnd 有效；整窗（null rect）+ 不擦背景。
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    // 只发 `WM_PAINT` 不够：GPU 交换链（DXGI flip）把窗口的合成表面借走过，拆链之后
    // DWM 仍按「交换链那一帧」合成，GDI 贴上去的像素不可见。`SWP_FRAMECHANGED`
    // 让窗口重建一次非客户区/合成表面，回到 redirection bitmap，GDI 才重新算数。
    // SAFETY: 尺寸/位置/层序都不动，只请求重算框架。
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    // SAFETY: 无参数；等到下一次桌面合成，避免用户看到「拆链前的那一帧」当成最终画面。
    unsafe { DwmFlush() };
    if std::env::var("GEOM23_PAINT_DEBUG").is_ok() {
        eprintln!("invalidate_all: 整窗重算框架已请求");
    }
}

/// 是什么：把窗口的**合成表面**整块重建一次，再同步贴一帧。
/// 参数：`hwnd` 有效窗口。
/// 返回：无。
/// 用在哪：GPU 交换链 → CPU 的交接点（[`invalidate_all`] 里那套 `InvalidateRect` +
/// `SWP_FRAMECHANGED` 在 DXGI flip 拆链后**不够**：DWM 仍拿着交换链那一张表面，
/// GDI 贴到窗口 DC 的像素看不见，表现就是「切回 CPU 后画面冻住、面板不出现」）。
///
/// 为什么要 `SW_HIDE` → `SW_SHOWNA`：只有隐藏再显示，DWM 才会真正丢掉为交换链建的
/// 那张表面、改回窗口的 redirection bitmap；`SWP_FRAMECHANGED` 只重算非客户区。
/// 用 `SW_SHOWNA` 而不是 `SW_SHOW`：不抢焦点、不激活，用户在别的窗口打字不被打断。
///
/// # Safety
///
/// `hwnd` 必须属于本线程且未销毁。
pub(crate) unsafe fn reset_surface(hwnd: HWND) {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const LWA_ALPHA: u32 = 0x2;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    // SAFETY: 全部只碰 hwnd 自身；只临时改扩展样式，随手改回去。
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex != 0 {
            // 「变成分层窗口 → 立刻变回来」会让 DWM 丢掉为交换链建的那张合成表面。
            // 这一对 `SetWindowLongPtrW` 是唯一不用最小化窗口、也不抢焦点的复位手段：
            // `SWP_FRAMECHANGED` / `SW_HIDE` / `SW_MINIMIZE` 在 DXGI flip 之后都试过，不生效。
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        DwmFlush();
    }
    if std::env::var("GEOM23_PAINT_DEBUG").is_ok() {
        eprintln!("reset_surface: 合成表面已重建");
    }
}

/// 设 per-monitor v2 的 DPI 感知（**幂等**；Win10 之前退回 system aware）。
///
/// 建窗**之前**问系统 DPI（`dpi::system_scale`）也必须先过这一步：进程还 unaware 时
/// `GetDpiForSystem` 只返回 96，1280 逻辑单位会被建成 1280 物理像素，高分屏上窗口只有一半大。
pub(crate) fn ensure_dpi_aware() {
    // SAFETY: 无参数、无指针；-4 = PER_MONITOR_AWARE_V2。
    unsafe {
        if SetProcessDpiAwarenessContext(-4) == 0 {
            SetProcessDPIAware();
        }
    }
}
