//! 后端 trait 与注册（公共层，`平台适配.md` §5）。
//!
//! 后端只有两件事：**上报原生事件**、**提供原生句柄与能力快照**。策略、状态机、归一化全在公共层
//! （§3 的原则：逻辑下沉公共层，后端只留最薄的系统调用）。

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::clock::WakeSource;
use geom23_contracts::ime::ImeEvent;
use geom23_contracts::input::{DeviceId, KeyCode, KeyState, Modifiers, PointerButton, PointerId, PointerKind};
use geom23_contracts::job::{CancelToken, Job, Progress};
use geom23_contracts::surface::{NativeSurface, SurfaceCaps};
use geom23_contracts::window::{DisplayInfo, WindowEvents, WindowState};

use crate::normalize::Insets;

/// Surface 的四种原始事件（§7）。后端只上报，代次与失效判定全在
/// [`surface_core`](crate::surface_core)。
///
/// - `Created`：原生 Surface 就绪（鸿蒙 `onSurfaceCreated`、Windows 首帧 swapchain）。
/// - `Changed`：尺寸 / DPI 变化（`WM_SIZE`、`viewDidChangeBackingProperties`、`configure`）。
/// - `Destroyed`：原生 Surface 销毁，租约撤销，`acquire` 挂起。
/// - `Lost`：设备丢失（Windows/Linux 驱动重置），按 `Changed` 处理。
///
/// 不派生 `PartialEq`：[`NativeSurface`] 是不透明指针包装，指针相等没有语义。
#[derive(Clone, Copy, Debug)]
pub enum SurfaceEvent {
    /// 新建：原生句柄 + 初始绘制区。
    Created {
        /// 平台原生 Surface 指针的不透明包装。
        native: NativeSurface,
        /// 初始绘制区尺寸（像素）。
        extent: Extent2D,
        /// 像素密度。
        dpi: f32,
    },
    /// 变化：只带新的尺寸与密度。
    Changed {
        /// 新的绘制区尺寸（像素）。
        extent: Extent2D,
        /// 新的像素密度。
        dpi: f32,
    },
    /// 销毁：租约撤销，等待重建。
    Destroyed,
    /// 丢失：设备重置，处理同 `Changed`。
    Lost,
}

/// 待上报的 Surface 事件，句柄以 `usize` 存。
///
/// [`SurfaceEvent`] 带着 [`NativeSurface`]，而它刻意不是 `Send`；可后端句柄与宿主之间要靠
/// 共享队列传递事件，所以队列里放这个 `Send` 版本，真正包装成 [`SurfaceEvent`] 的动作放到
/// 取事件的一方（平台主线程）去做。两个后端共用同一份。
#[derive(Clone, Copy, Debug)]
pub struct RawSurface {
    /// 事件本体。
    kind: RawSurfaceKind,
}

/// [`RawSurface`] 的事件种类。
#[derive(Clone, Copy, Debug)]
enum RawSurfaceKind {
    /// 新建：原生句柄原值 + 尺寸 + 密度。
    Created {
        /// 原生 Surface 句柄原值。
        native: usize,
        /// 初始绘制区尺寸（像素）。
        extent: Extent2D,
        /// 像素密度。
        dpi: f32,
    },
    /// 尺寸 / 密度变化。
    Changed {
        /// 新的绘制区尺寸（像素）。
        extent: Extent2D,
        /// 新的像素密度。
        dpi: f32,
    },
    /// 销毁。
    Destroyed,
    /// 丢失。
    Lost,
}

impl RawSurface {
    /// 新建：原生句柄原值 + 尺寸 + 密度。
    pub fn created(native: usize, extent: Extent2D, dpi: f32) -> Self {
        Self {
            kind: RawSurfaceKind::Created {
                native,
                extent,
                dpi,
            },
        }
    }

    /// 尺寸 / 密度变化。
    pub fn changed(extent: Extent2D, dpi: f32) -> Self {
        Self {
            kind: RawSurfaceKind::Changed { extent, dpi },
        }
    }

    /// 销毁。
    pub const fn destroyed() -> Self {
        Self {
            kind: RawSurfaceKind::Destroyed,
        }
    }

    /// 丢失。
    pub const fn lost() -> Self {
        Self {
            kind: RawSurfaceKind::Lost,
        }
    }

    /// 还原成契约的原始事件（只能在持有真实句柄语义的主线程调用）。
    pub fn into_event(self) -> SurfaceEvent {
        match self.kind {
            RawSurfaceKind::Created {
                native,
                extent,
                dpi,
            } => SurfaceEvent::Created {
                native: NativeSurface::from_ptr(native as *mut core::ffi::c_void),
                extent,
                dpi,
            },
            RawSurfaceKind::Changed { extent, dpi } => SurfaceEvent::Changed { extent, dpi },
            RawSurfaceKind::Destroyed => SurfaceEvent::Destroyed,
            RawSurfaceKind::Lost => SurfaceEvent::Lost,
        }
    }
}

/// 一条未归一化的指针事件：坐标为物理像素，时间为平台基准。
///
/// 归一化（→ vp、→ 秒）在 [`normalize`](crate::normalize) 做，后端不做算术（§8）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawPointer {
    /// 输入设备。
    pub device: DeviceId,
    /// 指针（多指 / 多笔的内部分配号）。
    pub pointer: PointerId,
    /// 事件类型。
    pub kind: PointerKind,
    /// 位置，物理像素。
    pub pos_px: Point2D,
    /// 压感，无压感设备给 0.5。
    pub pressure: f32,
    /// 倾角，无支持设备给零。
    pub tilt: Point2D,
    /// 按键（Down / Up 标明哪颗键；Move / Wheel 为 None）。
    pub button: PointerButton,
    /// 滚轮增量（仅滚轮事件有值；x 水平、y 垂直，正为向右 / 向上）；非滚轮恒为零。
    pub wheel_delta: Point2D,
    /// 平台时间戳（时钟基准由后端声明，`normalize` 扣掉 `time_origin`）。
    pub stamp: f64,
}

/// 一条未归一化的按键事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawKey {
    /// 键码（实现方扫描码 / 虚拟键码，契约层不解释语义）。
    pub key: KeyCode,
    /// 修饰键。
    pub modifiers: Modifiers,
    /// 状态。
    pub state: KeyState,
    /// 平台时间戳。
    pub stamp: f64,
}

/// 未归一化的输入事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RawInput {
    /// 指针类（触摸、鼠标、触控笔、滚轮）。
    Pointer(RawPointer),
    /// 按键类。
    Key(RawKey),
}

/// Surface 后端：原生窗口句柄、能力、代次来源（§2 `surface`）。
pub trait SurfaceBackend: Send {
    /// 取一条待处理的原生 Surface 事件；无事件返回 `None`。
    fn poll_event(&mut self) -> Option<SurfaceEvent>;

    /// 能力快照（设备探测后缓存，[`surface_core`](crate::surface_core) 负责持有）。
    fn caps(&self) -> SurfaceCaps;
}

/// 窗口后端：窗口状态、显示器、安全区（§2 `window`）。
pub trait WindowBackend: Send {
    /// 取窗口状态变化；无变化返回 `None`。
    fn poll_state(&mut self) -> Option<WindowState>;

    /// 取显示器集合；无变化返回 `None`。
    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>>;

    /// 安全区（避让区），逻辑单位；无安全区平台四值全零（§6）。
    fn safe_area(&self) -> Insets;
}

/// 把窗口后端的变化交付给契约 [`WindowEvents`]（`平台适配.md` §12-6：暗色模式切换要能经
/// `WindowEvents` 收到；§13 四期「diagnostics 四端对齐」也走这条口）。
///
/// 后端只提供 `poll_state` / `poll_displays`（§5 内部接口、拉模式），把「拉」翻成契约的「推」
/// 只在这里写一次：上层每帧传一个 sink 进来，四个后端共用同一段，不必各写一遍。
/// 返回本次是否真的交付了内容（供「有没有变化」的一次判断）。
pub fn deliver_window_events(window: &mut dyn WindowBackend, sink: &mut dyn WindowEvents) -> bool {
    let mut delivered = false;
    if let Some(state) = window.poll_state() {
        sink.on_state(state);
        delivered = true;
    }
    if let Some(displays) = window.poll_displays() {
        sink.on_displays(&displays);
        delivered = true;
    }
    delivered
}

/// 输入后端：把原生输入翻成 [`RawInput`]（§2 `input`）。
pub trait InputBackend: Send {
    /// 取一条原始输入；无输入返回 `None`。
    fn poll_input(&mut self) -> Option<RawInput>;
}

/// 输入法后端（§2 `ime`）。
pub trait ImeBackend: Send {
    /// 取一条输入法事件；无事件返回 `None`。
    fn poll_event(&mut self) -> Option<ImeEvent>;

    /// 设置候选窗锚点，逻辑单位、Y 向下。
    fn set_anchor(&mut self, p: Point2D);
}

/// 任务句柄；与 [`job_core::JobHandle`](crate::job_core::JobHandle) 是同一个类型，避免两套账。
pub use crate::job_core::JobHandle;

/// 任务后端：后台任务、取消、进度（§2 `job`）。
pub trait JobBackend: Send + Sync {
    /// 提交任务；`label` 只用于诊断面板。
    fn spawn(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> JobHandle;

    /// 取进度读数。
    fn progress(&self, handle: JobHandle) -> Progress;

    /// 请求取消。
    fn cancel(&self, handle: JobHandle);
}

/// 一次帧节拍读数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VsyncTick {
    /// 平台单调时间戳，秒。
    pub stamp: f64,
    /// 与上一个节拍的间隔，秒。
    pub interval: f64,
    /// 本次唤醒原因，交给契约 `clock::Clock::wake`。
    pub source: WakeSource,
}

/// 帧节拍后端（§2 `vsync`、§6 帧节拍一行）。
pub trait VsyncBackend: Send {
    /// 阻塞到下一个节拍。
    fn wait(&mut self) -> VsyncTick;

    /// 声明期望帧间隔，秒；`0` 表示不按固定间隔唤醒。
    fn set_interval(&mut self, seconds: f64);
}

/// 开窗选项：后端唯一的建窗输入，平台无关。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    /// 窗口标题。
    pub title: String,
    /// 客户区宽度，逻辑单位（vp）。
    pub width: u32,
    /// 客户区高度，逻辑单位（vp）。
    pub height: u32,
    /// 是否允许缩放。
    pub resizable: bool,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: String::from("geom23"),
            width: 1280,
            height: 720,
            resizable: true,
        }
    }
}

/// 一次消息泵的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PumpStatus {
    /// 本轮没有消息。
    Idle,
    /// 处理了至少一条消息。
    Processed,
    /// 收到退出消息，宿主应结束帧循环。
    Quit,
}

/// 后端注册：一个平台一份，六个能力各返回独立句柄。
pub trait Backend: Send + Sync {
    /// 后端名：`ohos` / `windows` / `macos` / `linux` / `null`。
    fn name(&self) -> &'static str;

    /// Surface 能力。
    fn surface(&self) -> Box<dyn SurfaceBackend>;

    /// 窗口能力。
    fn window(&self) -> Box<dyn WindowBackend>;

    /// 输入能力。
    fn input(&self) -> Box<dyn InputBackend>;

    /// 输入法能力；无输入法的目标返回 `None`。
    fn ime(&self) -> Option<Box<dyn ImeBackend>>;

    /// 任务能力。
    fn job(&self) -> Box<dyn JobBackend>;

    /// 帧节拍能力。
    fn vsync(&self) -> Box<dyn VsyncBackend>;
}

/// 空后端：没有可用平台后端时的兜底，保证 crate 在任何目标都能编译。
///
/// 所有 `poll_*` 恒返回 `None`，`ime` 返回 `None`，任务与节拍是未接线状态。
/// 它让上层在「后端缺失」时拿到明确的空实现，而不是 `cfg` 掉整棵调用链。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullBackend;

impl NullBackend {
    /// 新建空后端。
    pub const fn new() -> Self {
        Self
    }
}

impl Backend for NullBackend {
    fn name(&self) -> &'static str {
        "null"
    }

    fn surface(&self) -> Box<dyn SurfaceBackend> {
        Box::new(NullSurface)
    }

    fn window(&self) -> Box<dyn WindowBackend> {
        Box::new(NullWindow)
    }

    fn input(&self) -> Box<dyn InputBackend> {
        Box::new(NullInput)
    }

    fn ime(&self) -> Option<Box<dyn ImeBackend>> {
        None
    }

    fn job(&self) -> Box<dyn JobBackend> {
        Box::new(NullJob)
    }

    fn vsync(&self) -> Box<dyn VsyncBackend> {
        Box::new(NullVsync)
    }
}

/// 空 Surface 后端。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullSurface;

impl SurfaceBackend for NullSurface {
    fn poll_event(&mut self) -> Option<SurfaceEvent> {
        None
    }

    fn caps(&self) -> SurfaceCaps {
        SurfaceCaps::default()
    }
}

/// 空窗口后端。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullWindow;

impl WindowBackend for NullWindow {
    fn poll_state(&mut self) -> Option<WindowState> {
        None
    }

    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
        None
    }

    fn safe_area(&self) -> Insets {
        Insets::default()
    }
}

/// 空输入后端。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullInput;

impl InputBackend for NullInput {
    fn poll_input(&mut self) -> Option<RawInput> {
        None
    }
}

/// 空任务后端。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullJob;

impl JobBackend for NullJob {
    fn spawn(&self, _label: &str, _job: Box<dyn Job>, _cancel: CancelToken) -> JobHandle {
        todo!("NullBackend 没有任务线程：请先接上目标平台后端")
    }

    fn progress(&self, _handle: JobHandle) -> Progress {
        Progress::default()
    }

    fn cancel(&self, _handle: JobHandle) {}
}

/// 空节拍后端。
#[derive(Clone, Copy, Debug, Default)]
pub struct NullVsync;

impl VsyncBackend for NullVsync {
    fn wait(&mut self) -> VsyncTick {
        todo!("NullBackend 没有帧节拍源：请先接上目标平台后端")
    }

    fn set_interval(&mut self, _seconds: f64) {}
}

/// 按编译目标选后端；交叉编译时可用 Cargo 特性强制指定（§10）。
///
/// 顺序即优先级：鸿蒙 → Windows → macOS → Linux → [`NullBackend`]。
/// 用 `cfg!` 而不是 `#[cfg]` 分支，是为了让判据与 `lib.rs` 的 `#[path]` 声明保持同一份写法。
pub fn platform_backend() -> Box<dyn Backend> {
    #[cfg(any(target_env = "ohos", feature = "ohos"))]
    if cfg!(any(target_env = "ohos", feature = "ohos")) {
        return Box::new(crate::ohos::OhosBackend::new());
    }

    #[cfg(any(target_os = "windows", feature = "windows"))]
    if cfg!(any(target_os = "windows", feature = "windows")) {
        return Box::new(crate::windows::WindowsBackend::new());
    }

    #[cfg(any(target_os = "macos", feature = "macos"))]
    if cfg!(any(target_os = "macos", feature = "macos")) {
        return Box::new(crate::macos::MacosBackend::new());
    }

    #[cfg(any(all(target_os = "linux", not(target_env = "ohos")), feature = "linux"))]
    if cfg!(any(
        all(target_os = "linux", not(target_env = "ohos")),
        feature = "linux"
    )) {
        return Box::new(crate::linux::LinuxBackend::new());
    }

    Box::new(NullBackend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_backend_is_complete() {
        let backend = NullBackend::new();
        assert_eq!(backend.name(), "null");
        assert!(backend.ime().is_none());
        assert_eq!(backend.surface().caps(), SurfaceCaps::default());
    }

    #[test]
    fn platform_backend_names_itself() {
        let backend = platform_backend();
        assert!(!backend.name().is_empty());
    }

    /// 假窗口后端：按脚本吐状态与显示器集合，`None` 表示「没有变化」。
    struct ScriptedWindow {
        states: std::collections::VecDeque<WindowState>,
        displays: Option<Vec<DisplayInfo>>,
    }

    impl WindowBackend for ScriptedWindow {
        fn poll_state(&mut self) -> Option<WindowState> {
            self.states.pop_front()
        }

        fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
            self.displays.take()
        }

        fn safe_area(&self) -> Insets {
            Insets::ZERO
        }
    }

    /// 记流水的契约 sink。
    #[derive(Default)]
    struct RecordingSink {
        states: Vec<WindowState>,
        displays: Vec<Vec<DisplayInfo>>,
    }

    impl WindowEvents for RecordingSink {
        fn on_state(&mut self, state: WindowState) {
            self.states.push(state);
        }

        fn on_displays(&mut self, displays: &[DisplayInfo]) {
            self.displays.push(displays.to_vec());
        }
    }

    fn window_state(dark_mode: bool) -> WindowState {
        WindowState {
            scale_factor: 1.0,
            dark_mode,
            fullscreen: false,
            fold: geom23_contracts::window::FoldState::Unknown,
            safe_area: Insets::ZERO,
            density: 1.0,
        }
    }

    #[test]
    fn window_events_carry_state_and_displays() {
        let display = DisplayInfo {
            id: geom23_contracts::window::DisplayId(1),
            scale_factor: 2.0,
            size_px: Extent2D {
                width: 2560,
                height: 1600,
            },
            hdr: false,
        };
        let mut window = ScriptedWindow {
            states: std::collections::VecDeque::from([window_state(false), window_state(true)]),
            displays: Some(vec![display]),
        };
        let mut sink = RecordingSink::default();

        // 一次调用只取走一批：两个状态分两次到 sink，显示器集合只交付一次。
        assert!(deliver_window_events(&mut window, &mut sink));
        assert_eq!(sink.states.len(), 1);
        assert!(!sink.states[0].dark_mode);
        assert_eq!(sink.displays.len(), 1);

        assert!(deliver_window_events(&mut window, &mut sink));
        assert_eq!(sink.states.len(), 2);
        assert!(sink.states[1].dark_mode, "暗色切换要能经 WindowEvents 收到");
        assert_eq!(sink.displays.len(), 1, "同一份显示器集合不重复推送");

        // 没有新变化时不回调、返回 false。
        assert!(!deliver_window_events(&mut window, &mut sink));
        assert_eq!(sink.states.len(), 2);
        assert_eq!(sink.displays.len(), 1);
    }
}
