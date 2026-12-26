//! macOS 后端：`NSWindow` / `NSView` · `CAMetalLayer` · `NSEvent` · `CVDisplayLink`（§3 / §6）。
//!
//! 平台类型（`NSView` / `CAMetalLayer` / `CVDisplayLink`）只在本目录出现，出 crate 只交契约类型（§10）。
//!
//! # 六个能力位与原生 API
//!
//! | 能力位 | 接的原生 API |
//! | --- | --- |
//! | surface | `NSView`（原生 Surface）→ `CAMetalLayer`；`viewDidChangeBackingProperties` 报 `Changed` |
//! | window | `NSScreen` 枚举、`backingScaleFactor`、`NSUserDefaults.AppleInterfaceStyle`、`safeAreaInsets` |
//! | input | `NSView` 子类覆写 `mouseDown:` / `keyDown:` / `scrollWheel:` / `flagsChanged:`，笔走 tablet 子类型 |
//! | ime | 视图声明 `NSTextInputClient`，`setMarkedText:` 组词、`insertText:` 上屏、`firstRect…` 定位候选窗 |
//! | job | 公共 `ThreadPool`（GCD 语义，工作线程不碰 AppKit） |
//! | vsync | `CVDisplayLink` 回调 + `Condvar` 转阻塞 |
//!
//! 线程：AppKit 只能在主线程（§9），`MacosHost` 的方法都应在主线程调用；任务池是唯一的跨线程出口。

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
#[path = "07_objc.rs"]
mod objc;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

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

use objc::{
    class, selector, send_id, send_unit, send_unit_bool, send_unit_id, send_unit_u64,
    send_window_init, NSRange, NSRect, ObjcId,
};

/// 后端内部共享状态：句柄与宿主共用一份。
pub(crate) struct MacosState {
    /// `NSView *`（原生 Surface）。
    pub(crate) view_raw: usize,
    /// `NSWindow *`。
    pub(crate) window_raw: usize,
    /// `CAMetalLayer *`。
    pub(crate) layer_raw: usize,
    /// 绘制区尺寸（物理像素）。
    pub(crate) extent: Extent2D,
    /// 像素密度。
    pub(crate) density: f32,
    /// 是否暗色。
    pub(crate) dark: bool,
    /// 安全区（逻辑单位）。
    pub(crate) safe_area: Insets,
    /// 显示器集合。
    pub(crate) displays: Vec<DisplayInfo>,
    /// 待上报的 Surface 事件。
    pub(crate) surface_events: VecDeque<RawSurface>,
    /// 待上报的输入事件。
    pub(crate) raw_input: VecDeque<RawInput>,
    /// 待上报的输入法事件。
    pub(crate) ime_events: VecDeque<ImeEvent>,
    /// 组词范围（UTF-16 单元）。
    pub(crate) marked_range: NSRange,
    /// 组词内的选区。
    pub(crate) selected_range: NSRange,
    /// 待派发的窗口状态。
    pub(crate) pending_state: Option<WindowState>,
    /// 待派发的显示器集合。
    pub(crate) pending_displays: Option<Vec<DisplayInfo>>,
    /// 候选窗锚点（逻辑单位，Y 向下）。
    pub(crate) anchor: Point2D,
    /// 是否已退出。
    pub(crate) quit: bool,
}

impl MacosState {
    /// 空状态（还没建窗）。
    fn new() -> Self {
        Self {
            view_raw: 0,
            window_raw: 0,
            layer_raw: 0,
            extent: Extent2D::default(),
            density: 1.0,
            dark: false,
            safe_area: Insets::ZERO,
            displays: Vec::new(),
            surface_events: VecDeque::new(),
            raw_input: VecDeque::new(),
            ime_events: VecDeque::new(),
            marked_range: NSRange::NOT_FOUND,
            selected_range: NSRange::NOT_FOUND,
            pending_state: None,
            pending_displays: None,
            anchor: Point2D::default(),
            quit: false,
        }
    }

    /// `NSView *`。
    pub(crate) fn view(&self) -> ObjcId {
        self.view_raw as ObjcId
    }

    /// `NSWindow *`。
    pub(crate) fn window(&self) -> ObjcId {
        self.window_raw as ObjcId
    }

    /// 状态快照。
    pub(crate) fn snapshot(&self) -> WindowState {
        WindowState {
            scale_factor: self.density,
            dark_mode: self.dark,
            fullscreen: window::is_fullscreen(self.window()),
            fold: FoldState::Unknown,
            safe_area: self.safe_area,
            density: self.density,
        }
    }
}

/// 取锁；被 panic 污染时继续用。
pub(crate) fn lock(state: &Mutex<MacosState>) -> MutexGuard<'_, MacosState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 注册表里的一条：视图指针 + 宿主状态弱引用。
type RegistryEntry = (usize, Weak<Mutex<MacosState>>);
/// 注册表本体。
type Registry = Mutex<Vec<RegistryEntry>>;

/// 视图 → 宿主状态的注册表。
///
/// AppKit 的 IMP 只拿到 `self`，没有 `userData`，所以按视图指针反查。
fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// 当前视图指针（AppKit 只有一个视图时，IMP 里用它反查状态）。
static CURRENT_VIEW: AtomicUsize = AtomicUsize::new(0);

/// 取当前视图指针；没有视图时为空指针。
pub(crate) fn current_view() -> ObjcId {
    CURRENT_VIEW.load(Ordering::Acquire) as ObjcId
}

/// 按视图指针找回宿主状态。
pub(crate) fn lookup(view: ObjcId) -> Option<Arc<Mutex<MacosState>>> {
    let key = view as usize;
    if key == 0 {
        return None;
    }
    let guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .iter()
        .find(|(view, _)| *view == key)
        .and_then(|(_, weak)| weak.upgrade())
}

/// 登记一个视图。
fn register(view: ObjcId, state: &Arc<Mutex<MacosState>>) {
    let key = view as usize;
    let mut guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.retain(|(view, weak)| *view != key && weak.strong_count() > 0);
    guard.push((key, Arc::downgrade(state)));
    CURRENT_VIEW.store(key, Ordering::Release);
}

/// 视图缩放 / 换屏：同步层并上报 `Changed`。
pub(crate) fn surface_changed(view: ObjcId) {
    let Some(state) = lookup(view) else {
        return;
    };
    let (extent, density) = surface::sync_layer(view);
    let mut guard = lock(&state);
    guard.extent = extent;
    guard.density = density;
    guard
        .surface_events
        .push_back(RawSurface::changed(extent, density));
    let dark = guard.dark;
    let window = guard.window();
    guard.pending_state = Some(window::window_state(window, view, dark));
}

/// `windowWillClose:`：窗口关闭 → 撤销租约并结束帧循环。
unsafe extern "C" fn on_window_close(this: ObjcId, _cmd: objc::Sel, _note: ObjcId) {
    if let Some(state) = lookup(this) {
        let mut guard = lock(&state);
        guard.surface_events.push_back(RawSurface::destroyed());
        guard.quit = true;
    }
}

/// 视图类名（进程内唯一）。
const VIEW_CLASS: &core::ffi::CStr = c"Geom23MacView";

/// 取（必要时创建）视图子类。
fn view_class() -> Option<objc::Class> {
    static CLASS: OnceLock<usize> = OnceLock::new();
    let cached = *CLASS.get_or_init(|| {
        // SAFETY: 建类 + 挂方法 + 注册，全是 objc runtime 的标准序列；类名进程内唯一。
        unsafe {
            let Some(cls) = objc::allocate_class(c"NSView", VIEW_CLASS) else {
                return class(VIEW_CLASS) as usize;
            };
            input::register_view_methods(cls);
            ime::register_view_methods(cls);
            objc::add_method(
                cls,
                selector(c"geom23WindowWillClose:"),
                on_window_close as *const core::ffi::c_void,
                c"v@:@",
            );
            objc::register_class(cls);
            cls as usize
        }
    });
    (cached != 0).then_some(cached as objc::Class)
}

/// 真正持有 macOS 状态的宿主。
#[allow(missing_debug_implementations)]
pub struct MacosHost {
    /// 与后端句柄共享的状态。
    shared: Arc<Mutex<MacosState>>,
    /// Surface 状态机（公共层）。
    surface: SurfaceCore,
    /// 输入队列（公共层）。
    input: InputEventQueue,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池，与后端句柄共享。
    job: job::MacosJob,
    /// `NSApplication *`。
    app: ObjcId,
}

impl MacosHost {
    /// 建窗并进入可泵状态。必须在主线程调用。
    pub fn open(options: WindowOptions) -> Result<Self, ContractError> {
        let Some(view_class) = view_class() else {
            return Err(ContractError::Backend(String::from(
                "Geom23MacView 类创建失败（objc runtime 不可用）",
            )));
        };
        // SAFETY: 全部是标准 AppKit 初始化序列；对象生命周期由本宿主持有。
        unsafe {
            let app = send_id(class(c"NSApplication"), selector(c"sharedApplication"));
            if app.is_null() {
                return Err(ContractError::Backend(String::from(
                    "NSApplication 不可用（非 GUI 会话）",
                )));
            }
            // `NSApplicationActivationPolicyRegular` = 0：有 Dock 图标的普通应用。
            send_unit_u64(app, selector(c"setActivationPolicy:"), 0);
            send_unit(app, selector(c"finishLaunching"));

            let style: u64 = if options.resizable {
                // Titled(1) | Closable(2) | Miniaturizable(4) | Resizable(8)
                0b1111
            } else {
                // Titled | Closable | Miniaturizable
                0b0111
            };
            // `WindowOptions` 是逻辑单位，macOS 的 contentRect 也是点，二者同一口径。
            let rect = NSRect::new(f64::from(options.width), f64::from(options.height));
            let window = send_window_init(
                send_id(class(c"NSWindow"), selector(c"alloc")),
                selector(c"initWithContentRect:styleMask:backing:defer:"),
                rect,
                style,
                // NSBackingStoreBuffered = 2
                2,
                0,
            );
            if window.is_null() {
                return Err(ContractError::Backend(String::from("NSWindow 创建失败")));
            }
            send_unit_id(
                window,
                selector(c"setTitle:"),
                objc::nsstring(&options.title),
            );
            send_unit_bool(window, selector(c"setReleasedWhenClosed:"), 0);
            send_unit_bool(window, selector(c"setAcceptsMouseMovedEvents:"), 1);

            let view = objc::send_id_rect(
                send_id(view_class, selector(c"alloc")),
                selector(c"initWithFrame:"),
                rect,
            );
            if view.is_null() {
                return Err(ContractError::Backend(String::from("NSView 创建失败")));
            }
            send_unit_id(window, selector(c"setContentView:"), view);

            let shared = Arc::new(Mutex::new(MacosState::new()));
            let caps = surface::probe_caps();
            let density = surface::view_density(view);
            let layer = surface::attach_metal_layer(view, density);
            let extent = surface::client_extent(view);

            {
                let mut guard = lock(&shared);
                guard.view_raw = view as usize;
                guard.window_raw = window as usize;
                guard.layer_raw = layer as usize;
                guard.extent = extent;
                guard.density = density;
                guard.dark = window::dark_mode();
                guard.safe_area = window::safe_area_of(window);
                guard.displays = window::enumerate_displays();
                let dark = guard.dark;
                guard.pending_state = Some(window::window_state(window, view, dark));
                guard.pending_displays = Some(guard.displays.clone());
                guard
                    .surface_events
                    .push_back(RawSurface::created(view as usize, extent, density));
            }
            register(view, &shared);

            // 窗口关闭通知：把 `geom23WindowWillClose:` 挂到本视图上，关闭时收尾租约。
            let center = send_id(
                class(c"NSNotificationCenter"),
                selector(c"defaultNotificationCenter"),
            );
            objc::send_add_observer(
                center,
                selector(c"addObserver:selector:name:object:"),
                view,
                selector(c"geom23WindowWillClose:"),
                objc::window_will_close_notification(),
                window,
            );

            send_unit(window, selector(c"center"));
            send_unit_id(
                window,
                selector(c"makeKeyAndOrderFront:"),
                core::ptr::null_mut(),
            );
            send_unit_bool(app, selector(c"activateIgnoringOtherApps:"), 1);
            input::make_first_responder(window, view);
            ime::activate_input_context(view);

            Ok(Self {
                shared,
                surface: SurfaceCore::new(),
                input: InputEventQueue::new(NormalizeContext::default()),
                caps,
                job: job::MacosJob::default(),
                app,
            })
        }
    }

    /// 泵一轮：抽干 `NSApp` 事件队列，再把窗口状态 / 显示器变化补报。
    pub fn pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus {
        let mut processed = false;
        // SAFETY: app / 事件对象都活着；`distantPast` 表示不阻塞。
        unsafe {
            let distant_past = send_id(class(c"NSDate"), selector(c"distantPast"));
            loop {
                let event = objc::send_next_event(
                    self.app,
                    selector(c"nextEventMatchingMask:untilDate:inMode:dequeue:"),
                    u64::MAX,
                    distant_past,
                    objc::default_run_loop_mode(),
                    1,
                );
                if event.is_null() {
                    break;
                }
                send_unit_id(self.app, selector(c"sendEvent:"), event);
                processed = true;
            }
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

    /// 阻塞跑帧循环，直到窗口关闭。
    pub fn run(&mut self, events: &mut dyn WindowEvents) {
        loop {
            if matches!(self.pump(events), PumpStatus::Quit) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// 请求关闭窗口（走 AppKit 的正常关闭路径）。
    pub fn request_close(&self) {
        let window = lock(&self.shared).window();
        if window.is_null() {
            return;
        }
        // 先收尾组词，避免关闭时留下孤儿 marked text。
        ime::resign_first_responder(window);
        // SAFETY: window 活着；`close` 无参数。
        unsafe {
            send_unit(window, selector(c"close"));
        }
    }

    /// 当前窗口状态。
    pub fn window_state(&self) -> WindowState {
        lock(&self.shared).snapshot()
    }

    /// 安全区（逻辑单位）。
    pub fn safe_area(&self) -> Insets {
        lock(&self.shared).safe_area
    }

    /// 最近一次显示器枚举结果。
    pub fn displays(&self) -> Vec<DisplayInfo> {
        lock(&self.shared).displays.clone()
    }

    /// 取走输入法事件。
    pub fn take_ime_events(&self) -> Vec<ImeEvent> {
        lock(&self.shared).ime_events.drain(..).collect()
    }

    /// 候选窗锚点（逻辑单位）。
    pub fn candidate_anchor(&self) -> Point2D {
        lock(&self.shared).anchor
    }

    /// 原生视图句柄（`NSView *`）：render 的 swapchain 落在它的 `CAMetalLayer` 上。
    pub fn native_view(&self) -> ObjcId {
        lock(&self.shared).view()
    }

    /// 原生层句柄（`CAMetalLayer *`）。
    pub fn native_layer(&self) -> ObjcId {
        lock(&self.shared).layer_raw as ObjcId
    }

    /// 原生窗口句柄（`NSWindow *`）。
    pub fn native_window(&self) -> ObjcId {
        lock(&self.shared).window()
    }

    /// 设备快照（诊断面板 / 日志头用）：后端名 + 能力 + 显示器。
    pub fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            backend: "macos",
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            caps: self.caps,
            displays: self.displays(),
        }
    }

    /// 窗口与屏幕的逻辑几何 `(窗口宽, 窗口高, 屏幕宽, 屏幕高)`，点为单位（诊断用）。
    pub fn window_geometry(&self) -> (f64, f64, f64, f64) {
        let (view, window) = {
            let guard = lock(&self.shared);
            (guard.view(), guard.window())
        };
        if view.is_null() || window.is_null() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        // SAFETY: view / window 都活着。
        unsafe {
            let bounds = objc::send_rect(view, selector(c"bounds"));
            let screen = window::screen_frame(window);
            (
                bounds.size.width,
                bounds.size.height,
                screen.size.width,
                screen.size.height,
            )
        }
    }

    /// 输入法诊断 `(组词单元数, 光标单元数, 是否组词中, 协议是否可用)`。
    pub fn ime_diagnostics(&self) -> (u64, u64, bool, bool) {
        let guard = lock(&self.shared);
        (
            ime::marked_length(&guard),
            ime::caret(&guard),
            ime::composing(&guard),
            ime::protocol_present(),
        )
    }

    /// 窗口诊断 `(层级, 是否 key window, 标题, 能否成为第一响应者)`。
    pub fn window_diagnostics(&self) -> (i64, bool, String, bool) {
        let (view, window) = {
            let guard = lock(&self.shared);
            (guard.view(), guard.window())
        };
        if view.is_null() || window.is_null() {
            return (0, false, String::new(), false);
        }
        (
            window::window_level(window),
            window::is_key_window(window),
            window::window_title(window),
            input::accepts_key(view),
        )
    }

    /// 组装契约 §5 的注册项。
    pub fn backend(&self) -> MacosBackend {
        MacosBackend {
            shared: Arc::clone(&self.shared),
            caps: self.caps,
            job: self.job.clone(),
        }
    }

    /// 任务池句柄。
    pub fn jobs(&self) -> job::MacosJob {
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

    /// 每轮对比一次真实状态，变化就补报（缩放 / 全屏 / 暗色 / 安全区 / 显示器插拔）。
    fn refresh(&mut self) {
        let (view, window) = {
            let guard = lock(&self.shared);
            (guard.view(), guard.window())
        };
        if window.is_null() {
            self.sync_metrics();
            return;
        }
        let current = window::window_state(window, view, window::dark_mode());
        let displays = window::enumerate_displays();
        let mut guard = lock(&self.shared);
        if guard.snapshot() != current {
            guard.dark = current.dark_mode;
            guard.safe_area = current.safe_area;
            guard.pending_state = Some(current);
        }
        if guard.displays != displays {
            guard.displays.clone_from(&displays);
            guard.pending_displays = Some(displays);
        }
        drop(guard);
        self.sync_metrics();
    }

    /// 归一化上下文跟随密度与安全区；macOS 时间戳是开机秒，基准为 0。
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

impl Default for MacosHost {
    fn default() -> Self {
        Self::open(WindowOptions::default()).expect("macOS 建窗失败")
    }
}

impl SurfaceProvider for MacosHost {
    fn acquire(&self) -> SurfaceLease {
        self.surface.acquire()
    }

    fn current_generation(&self) -> geom23_contracts::surface::Generation {
        self.surface.current_generation()
    }
}

impl InputSource for MacosHost {
    fn drain(&mut self, sink: &mut dyn InputSink) {
        self.input.drain(sink);
    }
}

impl ImeHost for MacosHost {
    fn set_candidate_anchor(&mut self, p: Point2D) {
        lock(&self.shared).anchor = p;
    }
}

/// [`MacosHost::absorb`] 的返回值。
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

/// macOS 后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。
#[derive(Clone)]
pub struct MacosBackend {
    /// 与宿主共享的状态。
    shared: Arc<Mutex<MacosState>>,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池。
    job: job::MacosJob,
}

impl MacosBackend {
    /// 新建不持有窗口的注册项：能力探测与任务池可用，Surface / 输入要等
    /// [`MacosHost::open`] 之后才有事件。
    ///
    /// 需要窗口状态、输入法这些「宿主才有」的能力时走 [`MacosHost::backend`]。
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(MacosState::new())),
            caps: surface::probe_caps(),
            job: job::MacosJob::default(),
        }
    }
}

impl Default for MacosBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for MacosBackend {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn surface(&self) -> Box<dyn SurfaceBackend> {
        Box::new(surface::MacosSurface {
            state: Arc::clone(&self.shared),
            caps: self.caps,
        })
    }

    fn window(&self) -> Box<dyn WindowBackend> {
        Box::new(window::MacosWindow {
            state: Arc::clone(&self.shared),
        })
    }

    fn input(&self) -> Box<dyn InputBackend> {
        Box::new(input::MacosInput {
            state: Arc::clone(&self.shared),
        })
    }

    fn ime(&self) -> Option<Box<dyn ImeBackend>> {
        Some(Box::new(ime::MacosIme {
            state: Arc::clone(&self.shared),
        }))
    }

    fn job(&self) -> Box<dyn JobBackend> {
        Box::new(self.job.clone())
    }

    fn vsync(&self) -> Box<dyn VsyncBackend> {
        Box::new(vsync::MacosVsync::default())
    }
}
