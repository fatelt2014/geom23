// USD 符合性待核：未过契约 §21 三闸
//! # geom23
//!
//! 唯一对外入口。内部 crate 有 13 个（core / platform / gpu / render / ui / 2d / 3d /
//! audio / video / engine …），但开发者只需要记住这一个：
//!
//! ```no_run
//! use geom23::prelude::*;
//!
//! fn main() -> Result<()> {
//!     geom23::app("我的编辑器", 1280, 720)
//!         .background(Color::from_hex(0x12141A))
//!         .on_frame(|frame| {
//!             frame.text_centered("hello, sdk", 40.0, Color::WHITE);
//!             Ok(())
//!         })
//!         .run()
//! }
//! ```
//!
//! ## 三层 API，同一份能力
//!
//! | 层 | 入口 | 什么时候用 |
//! |---|---|---|
//! | 入门层 | [`app`] + [`AppBuilder`] | 90% 的场景：开窗、每帧画、关闭 |
//! | 专业层 | [`engine`]（`App` trait + `EngineConfig`） | 需要自己组织状态、接自己的主循环 |
//! | 底层 | [`core`] / `geom23_platform` / `geom23_gpu` / `geom23_render` | 写渲染器、写插件、做引擎集成 |
//!
//! 三层不是三个 API，是同一套能力的三个高度：入门层调用的就是专业层，专业层拿到的是
//! 底层对象。**上层不复制下层逻辑**，只负责默认值与顺序。
//!
//! ## feature 分层
//!
//! 默认只带 `2d` + `3d`（纯计算，不拉 UI 依赖）。需要窗口内的 egui 面板时打开 `ui`，
//! 做剪辑再加 `audio` / `video`，一次带齐用 `full`。无头场景（MCP 服务、批量导出、
//! 协作服务端）**不要**打开 `ui`，否则 Windows 上会白白编进 80 余个 egui 依赖。
//!
//! ## 当前能力（M1 子集）
//!
//! 已经能用：开窗、每帧回调、纯色填充、矩形、文字（CPU 画布）、
//! 每帧性能数字（`frame.telemetry()`：帧率与帧耗时分布、CPU、GPU）。
//! 还不可用：GPU 绘制、纹理、路径、UI 面板——`gpu` / `render` 落地后替换 `Frame` 的实现，
//! 上面的代码不用改。

pub use geom23_core as core;
pub use geom23_engine as engine;

pub use geom23_core::error::{Error, Result};
pub use geom23_core::math::color::Color;
// 视图状态（`2D`/`3D`、`CPU`/`GPU`）的定义在 `core::view`，全仓只此一份；门面把这两个名字
// 提到顶层，是为了 `EngineConfig::with_view(Path::Viewport3d)` 不必再从 `engine::config`
// 次级路径导入。`Path` 是视图维度，不是 `2d` 的矢量路径——后者尚未进 M1 子集。
pub use geom23_core::view::{Driver, Path};
pub use geom23_engine::app::{App, Frame};
pub use geom23_engine::config::{EngineConfig, PresentMode};

/// 常用导入。`use geom23::prelude::*;` 就够了，不要逐个 import。
pub mod prelude {
    pub use crate::{app, AppBuilder, Color, Error, Frame, Result};
}

/// 开一个应用。这是最短的入口，等价于 `AppBuilder::new(EngineConfig::new(...))`。
///
/// 尺寸单位是**物理像素**；字号用 pt。
pub fn app(title: impl Into<String>, width: u32, height: u32) -> AppBuilder {
    AppBuilder::new(EngineConfig::new(title, width, height))
}

type StartFn = Box<dyn FnMut() -> Result<()>>;
/// 帧回调。这里的 `for<'a, 'b>` 是因为 `Frame` 借了引擎的遥测快照，
/// 生命周期由引擎每次回调临时给出，闭包必须对任意生命周期成立。
type FrameFn = Box<dyn for<'a, 'b> FnMut(&'a mut Frame<'b>) -> Result<()>>;
type ExitFn = Box<dyn FnMut()>;

/// 入门层的链式构造器。
///
/// 所有回调都可选：不写 `on_frame` 就是一个纯色窗口，不写 `on_start` 就直接开始画。
pub struct AppBuilder {
    config: EngineConfig,
    background: Option<Color>,
    on_start: Option<StartFn>,
    on_frame: Option<FrameFn>,
    on_exit: Option<ExitFn>,
}

impl AppBuilder {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            background: None,
            on_start: None,
            on_frame: None,
            on_exit: None,
        }
    }

    /// 每帧先铺一层底色，省掉每个应用都要写的第一行 `frame.fill(...)`。
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// 跑到第 `frames` 帧后自动退出；`0` 表示不限（手动关窗）。
    ///
    /// 引擎开发工程师：这是 `EngineConfig::max_frames` 的门面写法，执行者是
    /// `engine::runner`（画满 N 帧才停，不会半路切断）。案例不要自己数帧调
    /// `frame.request_close()`——那会让每个案例都复制一份计数代码。
    /// 用法：`geom23::app(..).max_frames(std::env::var("GEOM23_FRAMES")...)`，
    /// 冒烟测试/CI 用它代替「外部计时器杀进程」。
    pub fn max_frames(mut self, frames: u32) -> Self {
        self.config.max_frames = frames;
        self
    }

    /// 设定呈现节奏（`Vsync` / `Uncapped` / `Off`），默认 `Vsync`。
    ///
    /// 引擎开发工程师：`EngineConfig::with_present_mode` 的门面写法，最终落到
    /// `WindowDesc::present_mode`，由平台消息循环执行——门面这里不加任何逻辑。
    /// 类型经 `geom23_engine::config` 重导出，调用方无需依赖 `geom23_platform`。
    /// 来源：02_geom23_toolkit/engine/src/config.rs
    /// 用法：`geom23::app(..).present_mode(PresentMode::Off)`（`use geom23::PresentMode;`）。
    pub fn present_mode(mut self, mode: PresentMode) -> Self {
        self.config = self.config.with_present_mode(mode);
        self
    }

    /// 设定帧率上限；`None` = 交给 `present_mode`。
    ///
    /// 引擎开发工程师：`EngineConfig::with_target_fps` 的门面写法。平台用
    /// `timeBeginPeriod(1)` + sleep 补齐预算，误差 ~1ms；`Some(0)` 视同 `None`。
    /// 来源：02_geom23_toolkit/engine/src/config.rs
    /// 用法：`geom23::app(..).target_fps(Some(30))` 让后台窗口省电。
    pub fn target_fps(mut self, fps: Option<u32>) -> Self {
        self.config = self.config.with_target_fps(fps);
        self
    }

    /// 窗口创建后、进入消息循环前调用一次。
    pub fn on_start(mut self, f: impl FnMut() -> Result<()> + 'static) -> Self {
        self.on_start = Some(Box::new(f));
        self
    }

    /// 每帧一次。返回 `Err` 会关窗退出，并把错误原样交给 [`run`](Self::run) 的调用方。
    pub fn on_frame(
        mut self,
        f: impl for<'a, 'b> FnMut(&'a mut Frame<'b>) -> Result<()> + 'static,
    ) -> Self {
        self.on_frame = Some(Box::new(f));
        self
    }

    /// 消息循环结束后调用一次（成功、出错、用户关窗都会走到）。
    pub fn on_exit(mut self, f: impl FnMut() + 'static) -> Self {
        self.on_exit = Some(Box::new(f));
        self
    }

    /// 需要改窗口标题、尺寸等高级选项时用；改完继续链式调用。
    pub fn config_mut(&mut self) -> &mut EngineConfig {
        &mut self.config
    }

    /// 启动并阻塞到窗口关闭。
    pub fn run(self) -> Result<()> {
        struct ClosureApp {
            background: Option<Color>,
            on_start: Option<StartFn>,
            on_frame: Option<FrameFn>,
            on_exit: Option<ExitFn>,
        }

        impl App for ClosureApp {
            fn start(&mut self) -> Result<()> {
                match self.on_start.as_mut() {
                    Some(f) => f(),
                    None => Ok(()),
                }
            }

            fn frame(&mut self, frame: &mut Frame) -> Result<()> {
                if let Some(color) = self.background {
                    frame.fill(color);
                }
                match self.on_frame.as_mut() {
                    Some(f) => f(frame),
                    None => Ok(()),
                }
            }

            fn exit(&mut self) {
                if let Some(f) = self.on_exit.as_mut() {
                    f();
                }
            }
        }

        engine::runner::run(
            self.config,
            ClosureApp {
                background: self.background,
                on_start: self.on_start,
                on_frame: self.on_frame,
                on_exit: self.on_exit,
            },
        )
    }
}