//! 鸿蒙后端：XComponent · NativeWindow · Choreographer · napi（`平台适配.md` §3 / §6）。
//!
//! 本目录只放最薄的系统调用；平台类型（napi_value / OHNativeWindow / XComponent）只在这里出现，
//! 不出 crate 边界（§10）。
//!
//! # 结构
//!
//! - `ndk` 手写 NDK 绑定（`libace_ndk.z` / `libnative_window` / `libnative_vsync` / libc）；
//! - [`surface`] / [`window`] / [`input`] / [`ime`] / [`job`] / [`vsync`] 六个能力位；
//! - [`OhosHost`] 收系统回调、把原始事件灌进公共层，并实现契约的 `SurfaceProvider` /
//!   `InputSource` / `ImeHost`；
//! - [`OhosBackend`] 是 §5 的注册项，六个能力各给一份共享同一份状态。
//!
//! # 鸿蒙的接线边界（§6「napi」这一列）
//!
//! 鸿蒙把「窗口」和「设备/系统配置」分给了两层 API：
//!
//! | 数据 | 来源 | 进入本后端的通道 |
//! | --- | --- | --- |
//! | Surface / 尺寸 / 触摸 / 鼠标 | XComponent 回调（C ABI） | 本文件注册的原生回调，直接进队列 |
//! | 帧节拍 | `OH_NativeVSync`（C ABI） | [`vsync`] |
//! | 显示器、DPI、安全区、暗色模式 | 只在 ArkTS（`@ohos.display` / `window` / `configuration`） | [`OhosHost::push_metrics`] |
//! | 按键、滚轮、输入法组词/上屏 | ArkUI 事件与输入法框架（无稳定 C ABI） | [`OhosHost::push_key`] / [`push_wheel`] / `ime_*` |
//!
//! 后两类由 napi 胶水（产品侧 ArkTS 模块）调一行即可，平台层不猜 ArkTS 结构，也不伪造 C ABI。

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
#[path = "07_ndk.rs"]
mod ndk;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};

use core::ffi::c_void;

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::error::ContractError;
use geom23_contracts::ime::{ImeEvent, ImeHost};
use geom23_contracts::input::{InputSink, InputSource};
use geom23_contracts::surface::{SurfaceCaps, SurfaceLease, SurfaceProvider};
use geom23_contracts::window::{DisplayInfo, FoldState, WindowEvents, WindowState};

use crate::backend::{
    Backend, ImeBackend, InputBackend, JobBackend, PumpStatus, RawInput, RawSurface,
    SurfaceBackend, VsyncBackend, WindowBackend,
};
use crate::event_queue::InputEventQueue;
use crate::normalize::{Insets, NormalizeContext, ScreenMetrics};
use crate::surface_core::SurfaceCore;

use ndk::{
    OHNativeWindow, OH_NativeXComponent, OH_NativeXComponent_Callback,
    OH_NativeXComponent_MouseEvent_Callback, OH_NativeXComponent_RegisterCallback,
    OH_NativeXComponent_RegisterMouseEventCallback,
};

/// 候选窗锚点回调：napi 胶水把逻辑坐标交给 ArkUI 的输入法候选框。
pub type AnchorSink = Box<dyn Fn(Point2D) + Send + Sync>;

/// 与宿主共享的鸿蒙状态。
///
/// 原生句柄都以 `usize` 存（`*mut c_void` 不是 `Send`），系统调用发生在系统回调线程；
/// 契约要求的非 `Send` 包装（`NativeSurface`）只在取事件时构造。
pub(crate) struct OhosState {
    /// XComponent 实例指针。
    pub(crate) component_raw: usize,
    /// `OHNativeWindow *` 当前值；`0` 表示 Surface 已销毁。
    pub(crate) window_raw: usize,
    /// 客户区像素尺寸。
    pub(crate) extent: Extent2D,
    /// vp → 像素缩放。
    pub(crate) scale: f32,
    /// 是否暗色模式。
    pub(crate) dark: bool,
    /// 是否全屏（由胶水按窗口模式填）。
    pub(crate) fullscreen: bool,
    /// 折叠态（由胶水按窗口折叠形态填）。
    pub(crate) fold: FoldState,
    /// 安全区，vp。
    pub(crate) safe_area: Insets,
    /// 最近一次显示器枚举结果。
    pub(crate) displays: Vec<DisplayInfo>,
    /// 待上报的 Surface 事件。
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
    /// 候选窗锚点，vp。
    pub(crate) anchor: Point2D,
    /// 锚点回调（napi 胶水注册）。
    pub(crate) anchor_sink: Option<AnchorSink>,
    /// 是否已收到 Surface 销毁。
    pub(crate) quit: bool,
}

impl OhosState {
    /// 空状态。
    fn new() -> Self {
        Self {
            component_raw: 0,
            window_raw: 0,
            extent: Extent2D::default(),
            scale: 1.0,
            dark: false,
            fullscreen: false,
            fold: FoldState::Unknown,
            safe_area: Insets::ZERO,
            displays: Vec::new(),
            surface_events: VecDeque::new(),
            raw_input: VecDeque::new(),
            ime_events: VecDeque::new(),
            wheel_delta: 0.0,
            pending_state: None,
            pending_displays: None,
            anchor: Point2D::default(),
            anchor_sink: None,
            quit: false,
        }
    }

    /// `OHNativeWindow *`。
    pub(crate) fn window(&self) -> *mut OHNativeWindow {
        self.window_raw as *mut OHNativeWindow
    }

    /// 像素密度（契约 `dpi` 字段的口径：`display.densityPixels`，96 DPI 时为 1.0）。
    pub(crate) fn density(&self) -> f32 {
        self.scale
    }

    /// 状态快照。
    pub(crate) fn snapshot(&self) -> WindowState {
        WindowState {
            scale_factor: self.scale,
            dark_mode: self.dark,
            fullscreen: self.fullscreen,
            fold: self.fold,
            safe_area: self.safe_area,
            density: self.density(),
        }
    }
}

/// 把一份共享状态挂到 XComponent 上：登记注册表 + 注册原生回调。
///
/// [`OhosHost`] 与 [`OhosBackend`] 都走这一条，保证两条入口拿到的是同一套回调。
///
/// # Safety
///
/// `component` 必须是 ArkUI 交下来的、在状态持有者存活期间有效的 `OH_NativeXComponent *`。
unsafe fn attach(
    shared: &Arc<Mutex<OhosState>>,
    component: *mut OH_NativeXComponent,
) -> Result<(), ContractError> {
    if component.is_null() {
        return Err(ContractError::Backend(String::from(
            "attach_xcomponent：XComponent 指针为空",
        )));
    }
    let address = component as usize;
    {
        let mut guard = lock(shared);
        guard.component_raw = address;
    }
    register(address, shared);
    let status = OH_NativeXComponent_RegisterCallback(component, &CALLBACKS);
    if status != 0 {
        return Err(ContractError::Backend(format!(
            "OH_NativeXComponent_RegisterCallback 失败，返回 {status}"
        )));
    }
    // 鼠标回调在部分设备上不可用（只支持触摸），失败不影响主流程。
    OH_NativeXComponent_RegisterMouseEventCallback(component, &MOUSE_CALLBACKS);
    Ok(())
}

/// 取锁；被 panic 污染时继续用。
pub(crate) fn lock(state: &Mutex<OhosState>) -> MutexGuard<'_, OhosState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 注册表里的一条：XComponent 指针 + 宿主状态的弱引用。
type RegistryEntry = (usize, Weak<Mutex<OhosState>>);
/// 注册表本体。
type Registry = Mutex<Vec<RegistryEntry>>;

/// XComponent 注册表：回调结构没有 `userData`，只能按 `component` 指针找宿主状态。
///
/// 用 `Weak`：宿主销毁后自动失联，回调拿到 `None` 就什么都不做。
fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// 登记一个 XComponent。
fn register(component: usize, state: &Arc<Mutex<OhosState>>) {
    let mut guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.retain(|(key, weak)| *key != component && weak.strong_count() > 0);
    guard.push((component, Arc::downgrade(state)));
}

/// 按 XComponent 找回状态。
fn lookup(component: usize) -> Option<Arc<Mutex<OhosState>>> {
    let guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .iter()
        .find(|(key, _)| *key == component)
        .and_then(|(_, weak)| weak.upgrade())
}

/// 生命周期与触摸回调（静态表，NDK 只读它）。
static CALLBACKS: OH_NativeXComponent_Callback = OH_NativeXComponent_Callback {
    on_surface_created: Some(on_surface_created),
    on_surface_changed: Some(on_surface_changed),
    on_surface_destroyed: Some(on_surface_destroyed),
    dispatch_touch_event: Some(dispatch_touch_event),
};

/// 鼠标回调（静态表）。
static MOUSE_CALLBACKS: OH_NativeXComponent_MouseEvent_Callback =
    OH_NativeXComponent_MouseEvent_Callback {
        mouse_event: Some(on_mouse_event),
    };

/// `onSurfaceCreated`：Surface 就绪。
unsafe extern "C" fn on_surface_created(component: *mut OH_NativeXComponent, window: *mut c_void) {
    if let Some(state) = lookup(component as usize) {
        surface::on_created(&state, component, window);
    }
}

/// `onSurfaceChanged`：尺寸变化。
unsafe extern "C" fn on_surface_changed(component: *mut OH_NativeXComponent, window: *mut c_void) {
    if let Some(state) = lookup(component as usize) {
        surface::on_changed(&state, component, window);
    }
}

/// `onSurfaceDestroyed`：Surface 销毁。
unsafe extern "C" fn on_surface_destroyed(
    component: *mut OH_NativeXComponent,
    _window: *mut c_void,
) {
    if let Some(state) = lookup(component as usize) {
        surface::on_destroyed(&state);
    }
}

/// `DispatchTouchEvent`：触摸流。
unsafe extern "C" fn dispatch_touch_event(
    component: *mut OH_NativeXComponent,
    window: *mut c_void,
) {
    if let Some(state) = lookup(component as usize) {
        input::on_touch(&state, component, window);
    }
}

/// 鼠标回调。
unsafe extern "C" fn on_mouse_event(component: *mut OH_NativeXComponent, window: *mut c_void) {
    if let Some(state) = lookup(component as usize) {
        input::on_mouse(&state, component, window);
    }
}

/// 胶水喂上来的系统配置（显示器 / DPI / 安全区 / 暗色模式）。
///
/// 这些量在鸿蒙只有 ArkTS API，native 侧拿不到也不该猜，所以由 napi 胶水填进来。
#[derive(Clone, Debug, PartialEq)]
pub struct OhosMetrics {
    /// vp → 像素缩放（`display.densityPixels`）。
    pub scale_factor: f32,
    /// 是否暗色模式（`configuration.colorMode`）。
    pub dark_mode: bool,
    /// 是否全屏（窗口模式）。
    pub fullscreen: bool,
    /// 折叠态（窗口折叠形态：折叠 / 展开 / 半折叠）。
    pub fold: FoldState,
    /// 安全区，vp（`window.getWindowAvoidArea`）。
    pub safe_area: Insets,
    /// 显示器集合；空表示沿用上一次。
    pub displays: Vec<DisplayInfo>,
}

impl Default for OhosMetrics {
    fn default() -> Self {
        Self {
            scale_factor: 1.0,
            dark_mode: false,
            fullscreen: false,
            fold: FoldState::Unknown,
            safe_area: Insets::ZERO,
            displays: Vec::new(),
        }
    }
}

/// 真正持有鸿蒙状态的宿主。
#[allow(missing_debug_implementations)]
pub struct OhosHost {
    /// 与后端句柄共享的状态。
    shared: Arc<Mutex<OhosState>>,
    /// Surface 状态机（公共层）。
    surface: SurfaceCore,
    /// 输入队列（公共层）。
    input: InputEventQueue,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池，与后端句柄共享。
    job: job::OhosJob,
}

impl OhosHost {
    /// 新建（不需要原生句柄；Surface 由 XComponent 回调送进来）。
    pub fn new() -> Self {
        let caps = surface::probe_caps();
        Self {
            shared: Arc::new(Mutex::new(OhosState::new())),
            surface: SurfaceCore::new(),
            input: InputEventQueue::new(NormalizeContext::default()),
            caps,
            job: job::OhosJob::default(),
        }
    }

    /// 绑定 XComponent 并注册原生回调。
    ///
    /// napi 胶水里的一行：`OH_NativeXComponent_GetXComponentId` 拿到 component 指针后转调这里。
    ///
    /// # Safety
    ///
    /// `component` 必须是 ArkUI 交下来的、在宿主存活期间有效的 `OH_NativeXComponent *`。
    pub unsafe fn attach_xcomponent(
        &self,
        component: *mut OH_NativeXComponent,
    ) -> Result<(), ContractError> {
        attach(&self.shared, component)
    }

    /// 胶水喂一条系统配置；只有真变化才派发一次 `WindowState`。
    pub fn push_metrics(&self, metrics: OhosMetrics) {
        let mut guard = lock(&self.shared);
        let before = guard.snapshot();
        guard.scale = if metrics.scale_factor > 0.0 {
            metrics.scale_factor
        } else {
            1.0
        };
        guard.dark = metrics.dark_mode;
        guard.fullscreen = metrics.fullscreen;
        guard.fold = metrics.fold;
        guard.safe_area = metrics.safe_area;
        if !metrics.displays.is_empty() {
            guard.displays = metrics.displays.clone();
            guard.pending_displays = Some(metrics.displays);
        }
        let after = guard.snapshot();
        if after != before {
            guard.pending_state = Some(after);
        }
    }

    /// 胶水喂一条按键。
    pub fn push_key(
        &self,
        key: geom23_contracts::input::KeyCode,
        state: geom23_contracts::input::KeyState,
    ) {
        input::push_key(
            &mut lock(&self.shared),
            key,
            state,
            ndk::monotonic_seconds(),
        );
    }

    /// 胶水喂一条指针事件（组件像素坐标，归一化交给 [`normalize`](crate::normalize)）。
    pub fn push_pointer(
        &self,
        kind: geom23_contracts::input::PointerKind,
        pointer: i32,
        pos_px: Point2D,
        force: f32,
    ) {
        input::push_pointer(
            &mut lock(&self.shared),
            kind,
            pointer,
            pos_px,
            force,
            ndk::monotonic_seconds(),
        );
    }

    /// 胶水喂滚轮增量（单位「行」，正为向上）。
    pub fn push_wheel(&self, pointer: i32, pos_px: Point2D, delta: f32) {
        input::push_wheel(&mut lock(&self.shared), pointer, pos_px, delta);
    }

    /// 输入法：开始组词。
    pub fn ime_start(&self) {
        ime::on_start(&mut lock(&self.shared));
    }

    /// 输入法：组词内容更新（字节偏移为光标）。
    pub fn ime_update(&self, text: String, cursor_bytes: u32) {
        ime::on_update(&mut lock(&self.shared), text, cursor_bytes);
    }

    /// 输入法：上屏。
    pub fn ime_commit(&self, text: String) {
        ime::on_commit(&mut lock(&self.shared), text);
    }

    /// 输入法：结束组词。
    pub fn ime_end(&self) {
        ime::on_end(&mut lock(&self.shared));
    }

    /// 注册候选窗锚点回调（胶水把坐标交给 ArkUI）。
    pub fn set_anchor_sink(&self, sink: AnchorSink) {
        lock(&self.shared).anchor_sink = Some(sink);
    }

    /// 泵一轮：鸿蒙没有消息循环，这里只是把系统回调攒下的事件送进公共层并派发。
    pub fn pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus {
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
        if outcome.absorbed {
            PumpStatus::Processed
        } else {
            PumpStatus::Idle
        }
    }

    /// 请求结束帧循环（应用退出时由胶水调；Surface 销毁**不算**退出，见 [`surface::on_destroyed`]）。
    pub fn request_quit(&self) {
        lock(&self.shared).quit = true;
    }

    /// 当前窗口状态。
    pub fn window_state(&self) -> WindowState {
        lock(&self.shared).snapshot()
    }

    /// 安全区（vp）。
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

    /// 取走累计滚轮增量。
    pub fn take_wheel_delta(&self) -> f32 {
        core::mem::take(&mut lock(&self.shared).wheel_delta)
    }

    /// 候选窗锚点（vp），最近一次 `ImeHost::set_candidate_anchor` 的值。
    pub fn candidate_anchor(&self) -> Point2D {
        lock(&self.shared).anchor
    }

    /// 当前原生窗口句柄（`OHNativeWindow *`），交给 render 建 swapchain 用。
    pub fn native_window(&self) -> *mut OHNativeWindow {
        lock(&self.shared).window()
    }

    /// 当前 surfaceId（Vulkan / GLES WSI 用）。
    pub fn surface_id(&self) -> Option<u64> {
        let window = self.native_window();
        if window.is_null() {
            return None;
        }
        let mut id = 0u64;
        // SAFETY: window 来自系统回调且尚未销毁。
        let status = unsafe { ndk::OH_NativeWindow_GetSurfaceId(window, &mut id) };
        (status == 0).then_some(id)
    }

    /// 组装契约 §5 的注册项。
    pub fn backend(&self) -> OhosBackend {
        OhosBackend {
            shared: Arc::clone(&self.shared),
            caps: self.caps,
            job: self.job.clone(),
        }
    }

    /// 任务池句柄。
    pub fn jobs(&self) -> job::OhosJob {
        self.job.clone()
    }

    /// 把共享队列灌进公共层。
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

    /// 归一化上下文跟随缩放 / 安全区 / 暗色模式；鸿蒙时间戳是开机纳秒，基准为 0。
    fn sync_metrics(&mut self) {
        let (scale, dark, safe_area) = {
            let guard = lock(&self.shared);
            (guard.scale, guard.dark, guard.safe_area)
        };
        self.input.ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: if scale > 0.0 { scale } else { 1.0 },
                size_px: self.surface.extent,
                safe_area,
                dark_mode: dark,
            },
            time_origin: 0.0,
        };
    }
}

impl Default for OhosHost {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfaceProvider for OhosHost {
    fn acquire(&self) -> SurfaceLease {
        self.surface.acquire()
    }

    fn current_generation(&self) -> geom23_contracts::surface::Generation {
        self.surface.current_generation()
    }
}

impl InputSource for OhosHost {
    fn drain(&mut self, sink: &mut dyn InputSink) {
        self.input.drain(sink);
    }
}

impl ImeHost for OhosHost {
    fn set_candidate_anchor(&mut self, p: Point2D) {
        let mut guard = lock(&self.shared);
        guard.anchor = p;
        if let Some(sink) = guard.anchor_sink.as_ref() {
            sink(p);
        }
    }
}

/// [`OhosHost::absorb`] 的返回值。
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

/// 鸿蒙后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。
#[derive(Clone)]
pub struct OhosBackend {
    /// 与宿主共享的状态。
    shared: Arc<Mutex<OhosState>>,
    /// 能力快照。
    caps: SurfaceCaps,
    /// 线程池。
    job: job::OhosJob,
}

impl OhosBackend {
    /// 新建不持有 XComponent 的注册项：能力探测与任务池可用，Surface / 输入要等
    /// [`OhosBackend::attach_xcomponent`] 之后才有事件。
    ///
    /// 需要窗口状态、输入法、任务进度这些「宿主才有」的能力时，走
    /// [`OhosHost::backend`]，那是同一份状态的权威实例。
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(OhosState::new())),
            caps: surface::probe_caps(),
            job: job::OhosJob::default(),
        }
    }

    /// 绑定 XComponent 到本注册项的共享状态。
    ///
    /// # Safety
    ///
    /// `component` 必须是 ArkUI 交下来的、在本注册项存活期间有效的 `OH_NativeXComponent *`。
    pub unsafe fn attach_xcomponent(
        &self,
        component: *mut OH_NativeXComponent,
    ) -> Result<(), ContractError> {
        attach(&self.shared, component)
    }
}

impl Default for OhosBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for OhosBackend {
    fn name(&self) -> &'static str {
        "ohos"
    }

    fn surface(&self) -> Box<dyn SurfaceBackend> {
        Box::new(surface::OhosSurface {
            state: Arc::clone(&self.shared),
            caps: self.caps,
        })
    }

    fn window(&self) -> Box<dyn WindowBackend> {
        Box::new(window::OhosWindow {
            state: Arc::clone(&self.shared),
        })
    }

    fn input(&self) -> Box<dyn InputBackend> {
        Box::new(input::OhosInput {
            state: Arc::clone(&self.shared),
        })
    }

    fn ime(&self) -> Option<Box<dyn ImeBackend>> {
        Some(Box::new(ime::OhosIme {
            state: Arc::clone(&self.shared),
        }))
    }

    fn job(&self) -> Box<dyn JobBackend> {
        Box::new(self.job.clone())
    }

    fn vsync(&self) -> Box<dyn VsyncBackend> {
        Box::new(vsync::OhosVsync::default())
    }
}
