// USD 符合性待核：未过契约 §21 三闸
//! 是什么：引擎配置：窗口尺寸、标题、呈现方式与帧率上限。
//! 参数和返回：EngineConfig 字段与默认值。
//! 一般用法：案例构造一份配置交给 runner，不要自己开窗。
//! 用在案例：全部案例

/// 呈现节奏。**在这里重导出**，调用方不必为了一个枚举去依赖 `geom23_platform`。
///
/// 引擎开发工程师：`PresentMode` 的权威定义在 platform（它才知道 Win32 / 鸿蒙各自怎么实现），
/// engine 只做透传 + 重导出，不复制一份 enum——复制必然漂移。
/// 用法：`use geom23_engine::config::{EngineConfig, PresentMode};`
pub use geom23_platform::window::PresentMode;

/// 视图维度（2D 画布 / 3D 视口）。**在这里重导出**，调用方不必依赖 `geom23_core`。
///
/// 引擎开发工程师：定义只有 `core::view` 一处（`render` 也只是 `pub use`），
/// 别为了「engine 自己的枚举」再写一份——它会和面板、抗锯齿选路各说一套。
/// 用法：`use geom23_engine::config::{EngineConfig, Path};`
pub use geom23_core::view::Path;

/// 引擎启动配置。
#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
    /// 允许缩到的最小客户区宽高（物理像素）。拖四角时由平台层挡住。
    pub min_width: u32,
    pub min_height: u32,
    /// 画满这么多帧后自动退出，`0` 表示不限（手动关窗）。
    ///
    /// 引擎开发工程师：这是给 CI / 冒烟测试用的**循环级**开关，由 `runner` 执行。
    /// 案例不要自己数帧调 `Frame::request_close`——那会让每个案例都带一份
    /// 同样的计数代码，而且「最后一帧画没画完」各写各的。
    /// 用法：`EngineConfig::new(..).with_max_frames(120)`；
    /// 想让案例按环境变量跑几帧，在案例里读环境变量再传进来
    /// （本结构仍只由调用方构造，不从环境隐式读取，见本文件头部约定）。
    pub max_frames: u32,
    /// 呈现节奏：谁决定帧率。默认 [`PresentMode::Vsync`]。
    ///
    /// 引擎开发工程师：这个值会原样进 `WindowDesc::present_mode`，由平台消息循环执行
    /// （`Vsync` = 每帧后 `DwmFlush` 等合成器；`Uncapped` = 不等待、全速出帧；
    /// `Off` = 只在 `WM_PAINT` 等系统事件上出帧）。engine 不在这里 sleep——
    /// 节拍归 platform，统计归 engine，两者混在一起就没法判断「这一帧是等太久还是画太久」。
    /// 用法：`EngineConfig::new(..).with_present_mode(PresentMode::Uncapped)`（压测 / 导出）。
    pub present_mode: PresentMode,
    /// 固定帧率上限。`None` = 由 [`EngineConfig::present_mode`] 决定。
    ///
    /// 引擎开发工程师：平台的做法是「先等 `present_mode`（如 `DwmFlush`），再把这一轮
    /// 补齐到预算」——预算内 sleep 靠 `timeBeginPeriod(1)` 压到 ~1ms 粒度，
    /// 最后 1ms 自旋。所以 `target_fps` 是**上限**而不是保证：合成器比预算慢时以它为准。
    /// 用法：`with_target_fps(Some(30))` 让后台窗口省电；`None` 交回 `present_mode`。
    pub target_fps: Option<u32>,
    /// 每帧是否由平台层 `BitBlt` 上屏。默认 `true`。
    ///
    /// 引擎开发工程师：GPU 交换链自己呈现时置 `false`，否则平台层的 GDI 位块拷贝
    /// 会把 GPU 的帧盖掉。这不是「降级开关」，是「谁负责上屏」的归属声明。
    pub cpu_present: bool,
    /// 本应用画的是 2D 画布还是 3D 视口。默认 [`Path::Canvas2d`]。
    ///
    /// 引擎开发工程师：这是**声明**，不是探测——一个应用本来就该知道自己在画什么。
    /// 它进 `Telemetry::render.path`，面板第一行据此写 `2D` / `3D`；
    /// 「这一帧实际由 CPU 还是 GPU 执行」不由这里决定（那是 `platform` 的事实），
    /// 两者别混成一个开关。
    /// 用法：`EngineConfig::new(..).with_view(Path::Viewport3d)`（3D 编辑器）。
    pub view: Path,
}

impl EngineConfig {
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            resizable: true,
            // 320×240 是「还能画出一块面板 + 一行标题」的下限；
            // 再小就只能靠布局自己躲，而布局不该为此写死一堆 if。
            min_width: 320,
            min_height: 240,
            max_frames: 0,
            // 默认跟垂直同步：不等同步的软件呈现会撕裂，帧耗时统计也没有参考价值。
            present_mode: PresentMode::Vsync,
            target_fps: None,
            cpu_present: true,
            view: Path::Canvas2d,
        }
    }

    /// 关掉平台层的 `BitBlt`：本应用的画面由 GPU 交换链自己上屏。
    ///
    /// 用法：`EngineConfig::new(..).without_cpu_present()`
    pub const fn without_cpu_present(mut self) -> Self {
        self.cpu_present = false;
        self
    }

    /// 设定最小客户区。`0` 表示用平台默认下限。
    pub fn with_min_size(mut self, width: u32, height: u32) -> Self {
        self.min_width = width;
        self.min_height = height;
        self
    }

    /// 设定「跑够多少帧就退出」。`0` 表示不限。
    ///
    /// 引擎开发工程师：冒烟测试用这个，不要用外部计时器去杀进程。
    /// 用法：`EngineConfig::default().with_max_frames(120)`，
    /// 计数与退出由 `runner` 在每帧回调返回后判断，画满 N 帧才停。
    pub fn with_max_frames(mut self, frames: u32) -> Self {
        self.max_frames = frames;
        self
    }

    /// 设定呈现节奏（谁决定帧率）。默认 `Vsync`。
    ///
    /// 引擎开发工程师：交互式应用保持默认；`Uncapped` 只给压测 / 离线出帧，
    /// 它会让一个核跑满。这个开关最终落到 `WindowDesc::present_mode`。
    /// 用法：`EngineConfig::default().with_present_mode(PresentMode::Off)`（省电 / 后台）。
    pub fn with_present_mode(mut self, mode: PresentMode) -> Self {
        self.present_mode = mode;
        self
    }

    /// 设定固定帧率上限；`None` = 交回 [`EngineConfig::present_mode`] 决定。
    ///
    /// 引擎开发工程师：`present_mode` 之后再过一道预算补齐，两者叠加；实际帧率不会超过
    /// 平台能达到的粒度（约 1ms）。传 `Some(0)` 按不限处理（等价 `None`），
    /// 免得调用方要为 0 单独写分支。
    /// 用法：`with_target_fps(Some(30))`。
    pub fn with_target_fps(mut self, fps: Option<u32>) -> Self {
        self.target_fps = match fps {
            Some(0) | None => None,
            Some(fps) => Some(fps),
        };
        self
    }

    /// 声明本应用画的是 2D 画布还是 3D 视口。默认 `2D`。
    ///
    /// 引擎开发工程师：只影响**报告**（面板 / 日志的 `2D`、`3D` 前缀）与将来的抗锯齿
    /// 选路（`render::aa::plan(level, path, caps)`），不改变这一帧怎么画。
    /// 宣称 3D 而实际走 CPU 光栅是合法的组合，不要为了「看起来一致」把两者绑一起。
    /// 用法：`EngineConfig::new(..).with_view(Path::Viewport3d)`。
    pub fn with_view(mut self, view: Path) -> Self {
        self.view = view;
        self
    }
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self::new("geom23", 1280, 720)
    }
}