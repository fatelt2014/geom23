// USD 符合性待核：未过契约 §21 三闸
//! 是什么：窗口的公共契约：创建参数、尺寸类型、原生句柄与窗口 trait。
//! 参数和返回：WindowDesc、Extent2D、NativeHandle；trait Window 提供 extent/request_redraw/native_handle/set_title/set_cursor_visible。
//! 一般用法：引擎构造 WindowDesc 交给后端；绘制代码只拿 Canvas，不碰原生句柄。
//! 用在案例：所有案例（经 engine::runner 建窗）

use core::ffi::c_void;

use geom23_core::time::probe::FrameSample;

/// 窗口尺寸，单位是**物理像素**。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Extent2D {
    pub width: u32,
    pub height: u32,
}

impl Extent2D {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// 宽高比，空窗口返回 `None`（避免除零）。
    pub fn aspect(&self) -> Option<f32> {
        if self.is_empty() {
            None
        } else {
            Some(self.width as f32 / self.height as f32)
        }
    }
}

/// 呈现节奏：消息循环每轮画完一帧之后怎么等。
///
/// 这不是「渲染质量」选项，而是**谁来决定帧率**：系统合成器（`Vsync`）、
/// 应用自己跑满（`Uncapped`）、还是只在系统要求重绘时才画（`Off`）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PresentMode {
    /// 每帧后等下一次垂直同步（Windows 上是 `DwmFlush`），帧率锁在显示器刷新率。
    ///
    /// 默认值。不等垂直同步的软件呈现会撕裂，而且帧耗时统计会低到没有参考价值。
    #[default]
    Vsync,
    /// 不等待，全速出帧。压测、采集最大帧率、离线导出时用——会让一个核跑满。
    Uncapped,
    /// 不自动出帧，只在系统要求重绘（`WM_PAINT` / 等价事件）时画一帧。
    ///
    /// 省电、后台窗口、单步调试时用。注意此时「帧」由系统驱动，帧率没有意义。
    Off,
}

/// 创建窗口需要的描述。
///
/// `title` 用借用而不是 `String`：窗口创建时只需要读一次，没必要为此分配。
#[derive(Clone, Copy, Debug)]
pub struct WindowDesc<'a> {
    pub title: &'a str,
    pub extent: Extent2D,
    pub resizable: bool,
    /// 允许缩到的最小客户区（物理像素）。拖边框时由平台层挡住，布局不会退化成碎片。
    pub min_extent: Extent2D,
    /// 呈现节奏，默认 [`PresentMode::Vsync`]。
    pub present_mode: PresentMode,
    /// 固定帧率上限。`None` = 由 `present_mode` 决定。
    ///
    /// 平台开发工程师：循环里靠「等完合成器再补齐预算」实现，配合
    /// `timeBeginPeriod(1)` 把 sleep 粒度压到 ~1ms；**不是** `SetTimer`。
    /// 用法：`WindowDesc::new(..).with_target_fps(Some(30))`
    pub target_fps: Option<u32>,
    /// 每帧是否由平台层把后缓冲 `BitBlt` 上屏（GDI 的「提交」）。默认 `true`。
    ///
    /// 当画面由 Vulkan 交换链自己 `vkQueuePresentKHR` 上屏时，平台层的
    /// `BitBlt` 会把 GPU 刚翻上去的帧又盖掉——此时必须置 `false`，否则
    /// 窗口里看到的是 GDI 内容（假上屏）。
    pub cpu_present: bool,
}

impl<'a> WindowDesc<'a> {
    pub const fn new(title: &'a str, extent: Extent2D) -> Self {
        Self {
            title,
            extent,
            resizable: true,
            min_extent: Extent2D::new(240, 160),
            present_mode: PresentMode::Vsync,
            target_fps: None,
            cpu_present: true,
        }
    }

    /// 关掉平台层的 `BitBlt`（GPU 自己上屏时必须关，否则 GPU 的帧被 GDI 盖掉）。
    pub const fn without_cpu_present(mut self) -> Self {
        self.cpu_present = false;
        self
    }

    /// 设定最小客户区。传 0 或比 `extent` 还大时按实际需要收口。
    pub const fn with_min_extent(mut self, min: Extent2D) -> Self {
        self.min_extent = min;
        self
    }

    /// 设定呈现节奏。
    // 平台开发工程师：`Uncapped` 只在压测与导出时用，别给交互式应用留默认值——
    // 它会占满一个核并让风扇起飞。上层（engine）要暴露这个开关时，默认必须是 Vsync。
    // 用法：WindowDesc::new("t", Extent2D::new(900, 560)).with_present_mode(PresentMode::Uncapped)
    pub const fn with_present_mode(mut self, mode: PresentMode) -> Self {
        self.present_mode = mode;
        self
    }

    /// 设定固定帧率上限（`None` = 交给 `present_mode`）。
    // 平台开发工程师：这是唯一会在消息循环里「等」的旋钮，上层（engine）的
    // `EngineConfig::target_fps` 原样落到这里。传 0 按不限处理，别让调用方写分支。
    // 用法：WindowDesc::new("t", Extent2D::new(900, 560)).with_target_fps(Some(30))
    pub const fn with_target_fps(mut self, fps: Option<u32>) -> Self {
        self.target_fps = match fps {
            Some(0) => None,
            other => other,
        };
        self
    }
}

/// 一帧的四段名。**顺序固定**，与 [`00_doc/00_必读/03_geom23 USD 规范.md`](00_doc/00_必读/03_geom23 USD 规范.md) 的帧结构口径一致。
///
/// 平台开发工程师：这段名清单是 `core::time::probe::StageProbe` 的构造入参——
/// 记账、分布、报表全在 `core` 里，`platform` 只负责「在哪里打点」，不要再造一份
/// `FrameTiming` 结构体，否则又会出现两套毫秒口径。
/// 使用方法：`Canvas::timing()` 拿到的 `FrameTiming.stages` 按下标取，
///   用 [`STAGE_WAIT`] / [`STAGE_LOGIC`] / [`STAGE_PAINT`] / [`STAGE_PRESENT`]，
///   不要硬编码 `0..3`。
pub const FRAME_STAGES: [&str; 4] = ["wait", "logic", "paint", "present"];

/// 「等」：上一帧呈现完 → 本帧开始。`Vsync` 下是 `DwmFlush`，`target_fps` 下是补预算。
pub const STAGE_WAIT: usize = 0;
/// 「逻辑 + 绘制命令」：回调进出之间。GDI 阶段用户代码就是直接画，两者分不开。
pub const STAGE_LOGIC: usize = 1;
/// 「提交」：把后缓冲贴到窗口（一次 `BitBlt`）。
pub const STAGE_PAINT: usize = 2;
/// 「呈现到屏幕」：GDI 走窗口 DC，几乎为 0；GPU 通路落地后是 `Present`。
pub const STAGE_PRESENT: usize = 3;

/// 一帧的分段明细，直接沿用 `core` 的记账类型（`Duration` 纳秒精度，别换成 f32 毫秒）。
///
/// 提供 [`FrameTimingExt`] 的毫秒取值，是为了让展示层不用自己写 `as_millis() as f32`。
pub type FrameTiming = FrameSample<4>;

/// 展示层的毫秒取值。`platform` 只给单位换算，不做统计——统计在 `core::time::probe`。
pub trait FrameTimingExt {
    /// 按 [`FRAME_STAGES`] 的下标取某一段的毫秒数。
    fn stage_ms(&self, stage: usize) -> f32;
    fn wait_ms(&self) -> f32;
    fn logic_ms(&self) -> f32;
    fn paint_ms(&self) -> f32;
    fn present_ms(&self) -> f32;
    fn total_ms(&self) -> f32;
    fn unaccounted_ms(&self) -> f32;
}

impl FrameTimingExt for FrameTiming {
    fn stage_ms(&self, stage: usize) -> f32 {
        self.stages
            .get(stage)
            .map_or(0.0, |d| d.as_nanos() as f32 / 1.0e6)
    }

    fn wait_ms(&self) -> f32 {
        self.stage_ms(STAGE_WAIT)
    }

    fn logic_ms(&self) -> f32 {
        self.stage_ms(STAGE_LOGIC)
    }

    fn paint_ms(&self) -> f32 {
        self.stage_ms(STAGE_PAINT)
    }

    fn present_ms(&self) -> f32 {
        self.stage_ms(STAGE_PRESENT)
    }

    fn total_ms(&self) -> f32 {
        self.total.as_nanos() as f32 / 1.0e6
    }

    fn unaccounted_ms(&self) -> f32 {
        self.unaccounted.as_nanos() as f32 / 1.0e6
    }
}

/// 是什么：一块绘制面背后的**原生窗口句柄**——只透传，不解引用，不做任何检查。
///
/// 参数：无（枚举）。`Win32` 两个字段都是系统原样句柄：`hwnd` 是客户区窗口，
/// `hinstance` 是进程模块句柄（`RegisterClassW` / `CreateWindowExW` 用的那一个，
/// `vkCreateWin32SurfaceKHR` 要它配对）。`Cocoa` / `Ohos` 先留形状，本轮无实现。
///
/// 返回：值本身。`None` 表示这张画布背后没有可交出去的系统窗口（离屏 / 无窗口后端）。
///
/// 用在哪：`Canvas::native_handle()` → `engine::Frame::native_handle()` →
/// `gpu::surface::Surface::from_handle(..)`；**安全检查在 `gpu` 层的 `unsafe` 块里做**
/// （句柄有效性、线程亲和、窗口存活期都由调用方保证），`platform` 只负责把值搬出去。
///
/// 刻意不实现 `Send`/`Sync`：裸句柄天然是线程亲和的，跨线程传窗口句柄是 bug 而不是需求。
#[derive(Clone, Copy)]
pub enum NativeHandle {
    /// Win32：`hwnd` 为客户区窗口句柄，`hinstance` 为进程模块句柄。
    Win32 {
        hwnd: *mut c_void,
        hinstance: *mut c_void,
    },
    /// macOS：`NSView` 指针（本轮无实现）。
    Cocoa { ns_view: *mut c_void },
    /// OpenHarmony：`OHNativeWindow` 指针（本轮无实现）。
    Ohos { native_window: *mut c_void },
    /// 没有可交出去的系统窗口。
    None,
}

impl NativeHandle {
    /// 是什么：判断「这张画布背后有没有系统窗口」。
    /// 参数：无。
    /// 返回：`true` = [`NativeHandle::None`]（GPU 层遇到它只能降级，不许拿空句柄去建 surface）。
    /// 用在哪：`gpu` 建 surface 前的第一道判断；案例面板写降级原因时也用这条。
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// 是什么：取出 Win32 的两个句柄。
    /// 参数：无。
    /// 返回：`Some((hwnd, hinstance))`；非 Win32 变体返回 `None`。
    /// 用在哪：`gpu::surface` 里填 `VkWin32SurfaceCreateInfoKHR { hwnd, hinstance }`。
    pub fn win32(&self) -> Option<(*mut c_void, *mut c_void)> {
        match *self {
            Self::Win32 { hwnd, hinstance } => Some((hwnd, hinstance)),
            _ => None,
        }
    }
}

impl core::fmt::Debug for NativeHandle {
    /// 只打句柄值（十六进制），不打内部结构——日志里要能一眼对上 Spy++ 的窗口句柄。
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Self::Win32 { hwnd, hinstance } => write!(
                f,
                "NativeHandle::Win32 {{ hwnd: {hwnd:p}, hinstance: {hinstance:p} }}"
            ),
            Self::Cocoa { ns_view } => write!(f, "NativeHandle::Cocoa {{ ns_view: {ns_view:p} }}"),
            Self::Ohos { native_window } => write!(
                f,
                "NativeHandle::Ohos {{ native_window: {native_window:p} }}"
            ),
            Self::None => f.write_str("NativeHandle::None"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `None` 是「没有系统窗口」的唯一表示，GPU 层靠它决定降级。
    #[test]
    fn none_handle_reports_no_window() {
        let none = NativeHandle::None;
        assert!(none.is_none());
        assert_eq!(none.win32(), None);
        assert_eq!(format!("{none:?}"), "NativeHandle::None");
    }

    /// Win32 变体要能原样取出两个句柄（这是 P2 建 surface 的唯一输入）。
    #[test]
    fn win32_handle_exposes_both_handles() {
        let fake_hwnd = 0x1234_usize as *mut c_void;
        let fake_hinstance = 0x400000_usize as *mut c_void;
        let handle = NativeHandle::Win32 {
            hwnd: fake_hwnd,
            hinstance: fake_hinstance,
        };
        assert!(!handle.is_none());
        let (hwnd, hinstance) = handle.win32().expect("Win32 变体必须取得出两个句柄");
        assert_eq!(hwnd, fake_hwnd, "hwnd 要原样透传，不许改指");
        assert_eq!(hinstance, fake_hinstance, "hinstance 要原样透传");
        // 别的平台的变体取不出 Win32 句柄——不许把 NSView 当成 hwnd 递下去。
        assert_eq!(NativeHandle::Cocoa { ns_view: fake_hwnd }.win32(), None);
        assert_eq!(
            NativeHandle::Ohos {
                native_window: fake_hwnd
            }
            .win32(),
            None
        );
    }
}
