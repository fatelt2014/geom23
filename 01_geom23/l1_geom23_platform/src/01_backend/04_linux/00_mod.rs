//! Linux 后端：X11 窗口 · `VkSurfaceKHR` 交给 render · XIM 输入法（§3 / §6）。
//!
//! 平台类型（`Display*` / `Window` / `XIM` / `XIC`）只在本目录出现，出 crate 只交契约类型（§10）。
//!
//! # 为什么先落 X11
//!
//! 文档 §13 三期定为「X11 先行；Wayland 用入库的 `wl_interface` 表，构建期不引三方生成器、
//! 不加 `build.rs`」。Wayland 的协议描述若在构建期生成就要引 `wayland-scanner`（破零三方底线），
//! 手抄签名错在真机上又会直接 abort，所以裁定是不落 `build.rs`：Wayland 接入时把 `wl_interface`
//! 表入库再手写协议绑定。这一版把 X11 六格全部接通，Wayland 留到 §13 三期的后续。
//!
//! # 六个能力位与原生 API
//!
//! | 能力位 | 接的原生 API |
//! | --- | --- |
//! | surface | X11 `Window`（原生 Surface）；`ConfigureNotify` 报 `Changed`、`DestroyNotify` 报 `Destroyed` |
//! | window | `XRandR` 枚举输出与刷新率、`_NET_WM_STATE_FULLSCREEN` 判全屏、GTK 配置判暗色 |
//! | input | 核心事件 `ButtonPress/MotionNotify/KeyPress`，键码走 `XLookupKeysym` |
//! | ime | XIM（`XIMPreeditCallbacks`）→ 组词 / 上屏 / 结束；候选窗走 `XNSpotLocation` |
//! | job | 公共 `ThreadPool` |
//! | vsync | XRandR 标称刷新率 + 单调时钟对齐 |
//!
//! 线程：Xlib 的连接只在主线程使用（`XInitThreads` 未调用，跨线程调 Xlib 不安全），
//! 任务池是唯一的跨线程出口（§9）。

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
#[path = "07_x11.rs"]
pub(crate) mod x11;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::error::ContractError;
use geom23_contracts::ime::{ImeEvent, ImeHost};
use geom23_contracts::input::{InputSink, InputSource};
use geom23_contracts::surface::{SurfaceCaps, SurfaceLease, SurfaceProvider};
use geom23_contracts::window::{DisplayInfo, FoldState, Insets, WindowEvents, WindowState};

use crate::backend::{
    Backend, ImeBackend, InputBackend, JobBackend, PumpStatus, RawInput, RawSurface,
    SurfaceBackend, VsyncBackend, WindowBackend, WindowOptions,
};
use crate::diagnostics::DeviceInfo;
use crate::event_queue::InputEventQueue;
use crate::normalize::{NormalizeContext, ScreenMetrics};
use crate::surface_core::SurfaceCore;

use x11::{Atom, Display, Window};

/// 进程单调时钟锚点（Linux 侧所有时间戳都以它为 0）。
fn clock_origin() -> &'static Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now)
}

/// 进程单调时钟（秒）。
///
/// X11 的事件时间是「X 服务器启动以来的毫秒」，与客户端时钟没有公共原点，所以输入与节拍统一用
/// 本进程的单调时钟打点，`normalize` 的 `time_origin` 取 `0`。
pub(crate) fn monotonic_seconds() -> f64 {
    clock_origin().elapsed().as_secs_f64()
}

/// EWMH / WM 协议用到的原子集合。
pub(crate) struct Atoms {
    /// `WM_DELETE_WINDOW`。
    pub wm_delete: Atom,
    /// `_NET_WM_STATE`。
    pub net_wm_state: Atom,
    /// `_NET_WM_STATE_FULLSCREEN`。
    pub net_wm_state_fullscreen: Atom,
}

impl Atoms {
    /// 空集合（还没建窗 / 没有显示）。
    const fn empty() -> Self {
        Self {
            wm_delete: 0,
            net_wm_state: 0,
            net_wm_state_fullscreen: 0,
        }
    }
}

/// 后端内部共享状态：句柄与宿主共用一份。
///
/// 原生指针一律存 `usize`，让 `Arc<Mutex<..>>` 满足 `Send`（Xlib 的线程约束由「只在主线程调」
/// 保证，见模块文档）。
pub(crate) struct LinuxState {
    /// `Display *` 原值。
    pub(crate) display_raw: usize,
    /// 本后端窗口（原生 Surface）。
    pub(crate) window: Window,
    /// 根窗口。
    pub(crate) root: Window,
    /// `XIM` 原值。
    pub(crate) im_raw: usize,
    /// `XIC` 原值。
    pub(crate) ic_raw: usize,
    /// 原子集合。
    pub(crate) atoms: Atoms,
    /// 绘制区尺寸（像素）。
    pub(crate) extent: Extent2D,
    /// 像素密度。
    pub(crate) density: f32,
    /// 是否暗色。
    pub(crate) dark: bool,
    /// 安全区（X11 恒为零）。
    pub(crate) safe_area: Insets,
    /// 显示器集合。
    pub(crate) displays: Vec<DisplayInfo>,
    /// 主屏标称刷新周期（秒）。
    pub(crate) period: f64,
    /// 待上报的 Surface 事件。
    pub(crate) surface_events: VecDeque<RawSurface>,
    /// 待上报的输入事件。
    pub(crate) raw_input: VecDeque<RawInput>,
    /// 待上报的输入法事件。
    pub(crate) ime_events: VecDeque<ImeEvent>,
    /// 是否正在组词。
    pub(crate) composing: bool,
    /// 当前组词串。
    pub(crate) preedit: String,
    /// 组词光标（字符下标）。
    pub(crate) caret: u32,
    /// 待派发的窗口状态。
    pub(crate) pending_state: Option<WindowState>,
    /// 待派发的显示器集合。
    pub(crate) pending_displays: Option<Vec<DisplayInfo>>,
    /// 候选窗锚点（逻辑单位，Y 向下）。
    pub(crate) anchor: Point2D,
    /// 是否已退出。
    pub(crate) quit: bool,
}

impl LinuxState {
    /// 空状态（还没建窗）。
    fn new() -> Self {
        Self {
            display_raw: 0,
            window: 0,
            root: 0,
            im_raw: 0,
            ic_raw: 0,
            atoms: Atoms::empty(),
            extent: Extent2D::default(),
            density: 1.0,
            dark: false,
            safe_area: Insets::ZERO,
            displays: Vec::new(),
            period: 0.0,
            surface_events: VecDeque::new(),
            raw_input: VecDeque::new(),
            ime_events: VecDeque::new(),
            composing: false,
            preedit: String::new(),
            caret: 0,
            pending_state: None,
            pending_displays: None,
            anchor: Point2D::default(),
            quit: false,
        }
    }

    /// `Display *`。
    pub(crate) fn display(&self) -> *mut Display {
        self.display_raw as *mut Display
    }

    /// `XIC`。
    pub(crate) fn ic(&self) -> x11::Xic {
        self.ic_raw as x11::Xic
    }

    /// 状态快照。
    pub(crate) fn snapshot(&self) -> WindowState {
        WindowState {
            scale_factor: self.density,
            dark_mode: self.dark,
            fullscreen: window::is_fullscreen(self.display(), self.window, &self.atoms),
            fold: FoldState::Unknown,
            safe_area: self.safe_area,
            density: self.density,
        }
    }

    /// 上屏：先收尾组词，再发 `Commit`。
    pub(crate) fn commit_text(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if self.composing {
            self.end_composition();
        }
        self.ime_events.push_back(ImeEvent::Commit(text));
    }

    /// 收尾组词：清串并发 `End`。
    pub(crate) fn end_composition(&mut self) {
        if !self.composing {
            return;
        }
        self.composing = false;
        self.preedit.clear();
        self.caret = 0;
        self.ime_events.push_back(ImeEvent::End);
    }
}

/// 取锁；被 panic 污染时继续用。
pub(crate) fn lock(state: &Mutex<LinuxState>) -> MutexGuard<'_, LinuxState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 真正持有 Linux 状态的宿主。
#[allow(missing_debug_implementations)]
pub struct LinuxHost {
    /// 与后端句柄共享的状态。
    shared: Arc<Mutex<LinuxState>>,
    /// Surface 状态机（公共层）。
    surface: SurfaceCore,
    /// 输入队列（公共层）。
    input: InputEventQueue,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池，与后端句柄共享。
    job: job::LinuxJob,
    /// 事件缓冲（`XEvent` 是 192 字节，别每轮在栈上重建）。
    event: Box<x11::XEvent>,
}

impl LinuxHost {
    /// 建窗并进入可泵状态。必须在主线程调用。
    pub fn open(options: WindowOptions) -> Result<Self, ContractError> {
        // SAFETY: Xlib 的初始化序列；句柄在 Drop 里成对释放。
        let display = unsafe { x11::XOpenDisplay(core::ptr::null()) };
        if display.is_null() {
            return Err(ContractError::Backend(String::from(
                "XOpenDisplay 失败（DISPLAY 环境变量或 X 服务器不可用）",
            )));
        }
        let shared = Arc::new(Mutex::new(LinuxState::new()));
        let caps = surface::probe_caps();
        // 先量一次密度，再按 vp→px 建窗（`WindowOptions` 是逻辑单位）。
        let root = unsafe { x11::XRootWindow(display, x11::XDefaultScreen(display)) };
        let density = window::primary_density(display, root);
        let width = (f64::from(options.width) * f64::from(density)).round() as u32;
        let height = (f64::from(options.height) * f64::from(density)).round() as u32;
        // SAFETY: display / root 有效；窗口由本宿主持有到 Drop。
        let window = unsafe {
            x11::XCreateSimpleWindow(display, root, 0, 0, width.max(1), height.max(1), 0, 0, 0)
        };
        if window == 0 {
            // SAFETY: display 是本函数打开的。
            unsafe {
                x11::XCloseDisplay(display);
            }
            return Err(ContractError::Backend(String::from(
                "XCreateSimpleWindow 失败",
            )));
        }
        // SAFETY: window 刚创建；后面所有调用都在同一线程。
        unsafe {
            x11::XStoreName(display, window, c"geom23".as_ptr());
            let atoms = Atoms {
                wm_delete: x11::XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0),
                net_wm_state: x11::XInternAtom(display, c"_NET_WM_STATE".as_ptr(), 0),
                net_wm_state_fullscreen: x11::XInternAtom(
                    display,
                    c"_NET_WM_STATE_FULLSCREEN".as_ptr(),
                    0,
                ),
            };
            let mut protocols = [atoms.wm_delete];
            x11::XSetWMProtocols(display, window, protocols.as_mut_ptr(), 1);
            x11::XSelectInput(
                display,
                window,
                x11::KEY_PRESS_MASK
                    | x11::KEY_RELEASE_MASK
                    | x11::BUTTON_PRESS_MASK
                    | x11::BUTTON_RELEASE_MASK
                    | x11::POINTER_MOTION_MASK
                    | x11::ENTER_WINDOW_MASK
                    | x11::LEAVE_WINDOW_MASK
                    | x11::EXPOSURE_MASK
                    | x11::STRUCTURE_NOTIFY_MASK
                    | x11::FOCUS_CHANGE_MASK
                    | x11::PROPERTY_CHANGE_MASK,
            );
            x11::XMapWindow(display, window);
            x11::XFlush(display);
            let (im, ic) = ime::create(display, window);

            let snapshot = window::screen_snapshot(display, root);
            let dark = window::dark_mode();
            let extent = surface::client_extent(display, window);
            {
                let mut guard = lock(&shared);
                guard.display_raw = display as usize;
                guard.window = window;
                guard.root = root;
                guard.im_raw = im as usize;
                guard.ic_raw = ic as usize;
                guard.atoms = atoms;
                guard.extent = extent;
                guard.density = density;
                guard.dark = dark;
                guard.safe_area = Insets::ZERO;
                guard.displays = snapshot.displays.clone();
                guard.period = snapshot.period;
                let state = window::window_state(display, window, &guard.atoms, density, dark);
                guard.pending_state = Some(state);
                guard.pending_displays = Some(snapshot.displays);
                guard.surface_events.push_back(RawSurface::created(
                    window as usize,
                    extent,
                    density,
                ));
            }
            ime::bind_state(&shared);
            ime::focus(ic);
        }

        Ok(Self {
            shared,
            surface: SurfaceCore::new(),
            input: InputEventQueue::new(NormalizeContext::default()),
            caps,
            job: job::LinuxJob::default(),
            event: Box::new(x11::XEvent::zeroed()),
        })
    }

    /// 泵一轮事件。
    pub fn pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus {
        let display = {
            let guard = lock(&self.shared);
            guard.display()
        };
        if display.is_null() {
            return PumpStatus::Quit;
        }
        let mut processed = false;
        // SAFETY: display 有效且只在主线程使用；event 是本宿主持有的缓冲。
        loop {
            let pending = unsafe { x11::XPending(display) };
            if pending <= 0 {
                break;
            }
            let status = unsafe { x11::XNextEvent(display, self.event.as_mut()) };
            if status == 0 {
                break;
            }
            self.handle_event();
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

    /// 处理一条已经取出的原生事件。
    fn handle_event(&mut self) {
        let (display, window) = {
            let guard = lock(&self.shared);
            (guard.display(), guard.window)
        };
        let kind = self.event.kind();
        match kind {
            x11::KEY_PRESS | x11::KEY_RELEASE => {
                let mut guard = lock(&self.shared);
                input::translate_key(&mut guard, &self.event, display, window);
            }
            x11::BUTTON_PRESS | x11::BUTTON_RELEASE | x11::MOTION_NOTIFY => {
                let mut guard = lock(&self.shared);
                input::translate(&mut guard, &self.event);
            }
            x11::CONFIGURE_NOTIFY => {
                // SAFETY: 事件类型已确认。
                let configure = unsafe { self.event.configure() };
                let _ = configure;
                let extent = surface::client_extent(display, window);
                let mut guard = lock(&self.shared);
                if extent != guard.extent {
                    guard.extent = extent;
                    let density = guard.density;
                    guard
                        .surface_events
                        .push_back(RawSurface::changed(extent, density));
                    let state = guard.snapshot();
                    guard.pending_state = Some(state);
                }
            }
            x11::DESTROY_NOTIFY => {
                let mut guard = lock(&self.shared);
                guard.surface_events.push_back(RawSurface::destroyed());
                guard.quit = true;
            }
            x11::CLIENT_MESSAGE => {
                // SAFETY: 事件类型已确认。
                let message = unsafe { self.event.client_message() };
                let atoms = lock(&self.shared).atoms.wm_delete;
                if message.data[0] as Atom == atoms && atoms != 0 {
                    let mut guard = lock(&self.shared);
                    guard.quit = true;
                }
            }
            x11::FOCUS_IN => {
                let ic = lock(&self.shared).ic();
                ime::focus(ic);
            }
            x11::FOCUS_OUT => {
                let mut guard = lock(&self.shared);
                let ic = guard.ic();
                guard.end_composition();
                drop(guard);
                ime::unfocus(ic);
            }
            _ => {}
        }
    }

    /// 阻塞跑帧循环，直到窗口关闭。
    pub fn run(&mut self, events: &mut dyn WindowEvents) {
        loop {
            if matches!(self.pump(events), PumpStatus::Quit) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// 请求关闭窗口（销毁原生窗口，泵下一轮会报 `Destroyed` 并退出）。
    pub fn request_close(&self) {
        let (display, window) = {
            let guard = lock(&self.shared);
            (guard.display(), guard.window)
        };
        if display.is_null() || window == 0 {
            return;
        }
        // SAFETY: display / window 有效。
        unsafe {
            x11::XDestroyWindow(display, window);
            x11::XFlush(display);
        }
    }

    /// 当前窗口状态。
    pub fn window_state(&self) -> WindowState {
        lock(&self.shared).snapshot()
    }

    /// 安全区（X11 恒为零）。
    pub fn safe_area(&self) -> Insets {
        Insets::ZERO
    }

    /// 最近一次显示器枚举结果。
    pub fn displays(&self) -> Vec<DisplayInfo> {
        lock(&self.shared).displays.clone()
    }

    /// 主屏标称刷新周期（秒）；`0` 表示读不到。
    pub fn refresh_period(&self) -> f64 {
        lock(&self.shared).period
    }

    /// 取走输入法事件。
    pub fn take_ime_events(&self) -> Vec<ImeEvent> {
        lock(&self.shared).ime_events.drain(..).collect()
    }

    /// 候选窗锚点（逻辑单位）。
    pub fn candidate_anchor(&self) -> Point2D {
        lock(&self.shared).anchor
    }

    /// 原生窗口句柄（X11 `Window`）：render 用它 + `Display*` 建 `VkSurfaceKHR`。
    pub fn native_window(&self) -> Window {
        lock(&self.shared).window
    }

    /// 原生显示句柄（`Display *`）。
    pub fn native_display(&self) -> *mut Display {
        lock(&self.shared).display()
    }

    /// 设备快照（诊断面板 / 日志头用）。
    pub fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            backend: "linux",
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            caps: self.caps,
            displays: self.displays(),
        }
    }

    /// 输入法诊断 `(组词字符数, 光标字符数, 是否组词中, 是否有 XIC)`。
    pub fn ime_diagnostics(&self) -> (usize, u32, bool, bool) {
        let guard = lock(&self.shared);
        (
            guard.preedit.chars().count(),
            guard.caret,
            guard.composing,
            !guard.ic().is_null(),
        )
    }

    /// 组装契约 §5 的注册项。
    pub fn backend(&self) -> LinuxBackend {
        LinuxBackend {
            shared: Arc::clone(&self.shared),
            caps: self.caps,
            job: self.job.clone(),
        }
    }

    /// 任务池句柄。
    pub fn jobs(&self) -> job::LinuxJob {
        self.job.clone()
    }

    /// 把共享队列灌进公共层，并刷新窗口状态快照。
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
        self.refresh();
        Absorbed {
            absorbed: absorbed || state_update.is_some() || displays.is_some(),
            state: state_update,
            displays,
            quit,
        }
    }

    /// 每轮对比一次真实状态，变化就补报（缩放 / 全屏 / 暗色 / 显示器插拔）。
    fn refresh(&mut self) {
        let (display, window, root, atoms) = {
            let guard = lock(&self.shared);
            (
                guard.display(),
                guard.window,
                guard.root,
                Atoms {
                    wm_delete: guard.atoms.wm_delete,
                    net_wm_state: guard.atoms.net_wm_state,
                    net_wm_state_fullscreen: guard.atoms.net_wm_state_fullscreen,
                },
            )
        };
        if display.is_null() || window == 0 {
            self.sync_metrics();
            return;
        }
        let dark = window::dark_mode();
        let snapshot = window::screen_snapshot(display, root);
        let density = snapshot
            .displays
            .first()
            .map_or(1.0, |info| info.scale_factor);
        let current = window::window_state(display, window, &atoms, density, dark);
        {
            let mut guard = lock(&self.shared);
            if guard.snapshot() != current {
                guard.dark = dark;
                guard.density = density;
                guard.pending_state = Some(current);
            }
            if guard.displays != snapshot.displays {
                guard.displays.clone_from(&snapshot.displays);
                guard.pending_displays = Some(snapshot.displays);
            }
            guard.period = snapshot.period;
        }
        self.sync_metrics();
    }

    /// 归一化上下文跟随密度与安全区；时间基准是进程单调时钟，原点为 0。
    fn sync_metrics(&mut self) {
        let (density, dark, safe_area) = {
            let guard = lock(&self.shared);
            (guard.density, guard.dark, guard.safe_area)
        };
        self.input.ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: if density > 0.0 { density } else { 1.0 },
                size_px: self.surface.extent,
                safe_area,
                dark_mode: dark,
            },
            time_origin: 0.0,
        };
    }
}

impl Default for LinuxHost {
    fn default() -> Self {
        Self::open(WindowOptions::default()).expect("Linux 建窗失败")
    }
}

impl Drop for LinuxHost {
    fn drop(&mut self) {
        let (display, window, im, ic) = {
            let guard = lock(&self.shared);
            (
                guard.display(),
                guard.window,
                guard.im_raw as x11::Xim,
                guard.ic(),
            )
        };
        if display.is_null() {
            return;
        }
        // SAFETY: 句柄都由本宿主创建；按「先 IC、再 IM、再窗口、最后连接」的顺序收尾。
        unsafe {
            if !ic.is_null() {
                x11::XDestroyIC(ic);
            }
            if !im.is_null() {
                x11::XCloseIM(im);
            }
            if window != 0 {
                x11::XDestroyWindow(display, window);
            }
            x11::XCloseDisplay(display);
        }
        let mut guard = lock(&self.shared);
        guard.display_raw = 0;
        guard.window = 0;
        guard.ic_raw = 0;
        guard.im_raw = 0;
    }
}

impl SurfaceProvider for LinuxHost {
    fn acquire(&self) -> SurfaceLease {
        self.surface.acquire()
    }

    fn current_generation(&self) -> geom23_contracts::surface::Generation {
        self.surface.current_generation()
    }
}

impl InputSource for LinuxHost {
    fn drain(&mut self, sink: &mut dyn InputSink) {
        self.input.drain(sink);
    }
}

impl ImeHost for LinuxHost {
    fn set_candidate_anchor(&mut self, p: Point2D) {
        let (ic, density) = {
            let mut guard = lock(&self.shared);
            guard.anchor = p;
            (guard.ic(), guard.density)
        };
        ime::apply_spot(ic, p, density);
    }
}

/// [`LinuxHost::absorb`] 的返回值。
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

/// Linux 后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。
#[derive(Clone)]
pub struct LinuxBackend {
    /// 与宿主共享的状态。
    shared: Arc<Mutex<LinuxState>>,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池。
    job: job::LinuxJob,
}

impl LinuxBackend {
    /// 新建不持有窗口的注册项：能力探测与任务池可用，Surface / 输入要等 [`LinuxHost::open`]
    /// 之后才有事件。需要窗口状态、输入法这些「宿主才有」的能力时走 [`LinuxHost::backend`]。
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(LinuxState::new())),
            caps: surface::probe_caps(),
            job: job::LinuxJob::default(),
        }
    }
}

impl Default for LinuxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for LinuxBackend {
    fn name(&self) -> &'static str {
        "linux"
    }

    fn surface(&self) -> Box<dyn SurfaceBackend> {
        Box::new(surface::LinuxSurface {
            state: Arc::clone(&self.shared),
            caps: self.caps,
        })
    }

    fn window(&self) -> Box<dyn WindowBackend> {
        Box::new(window::LinuxWindow {
            state: Arc::clone(&self.shared),
        })
    }

    fn input(&self) -> Box<dyn InputBackend> {
        Box::new(input::LinuxInput {
            state: Arc::clone(&self.shared),
        })
    }

    fn ime(&self) -> Option<Box<dyn ImeBackend>> {
        Some(Box::new(ime::LinuxIme {
            state: Arc::clone(&self.shared),
        }))
    }

    fn job(&self) -> Box<dyn JobBackend> {
        Box::new(self.job.clone())
    }

    fn vsync(&self) -> Box<dyn VsyncBackend> {
        let period = lock(&self.shared).period;
        Box::new(vsync::LinuxVsync::new(period))
    }
}
