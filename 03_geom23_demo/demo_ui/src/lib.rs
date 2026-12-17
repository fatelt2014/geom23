// USD 符合性待核：未过契约 §21 三闸
//! # geom23_demo_ui（demo_ui）
//!
//! `03_geom23_demo` 全部案例的**覆盖层**：可拖动、可拉伸（默认宽 260 pt）、可滚轮、可折叠的面板与读数卡。
//!
//! ## 面板边界 = 系统边界
//!
//! **灯光系统 / 渲染器 / 场景属性 / 性能参数**各是**一扇**面板，不挤在一扇长条里；
//! 但同一系统的行也不许拆成两窗（一个系统一扇，一个 demo 可以有几扇）。
//! 窗口名、默认位置、尺寸、滚动、折叠都由这里管（[`Panels`]），案例只交「这扇里有什么」。
//!
//! ## 分工（一句话）
//!
//! | 谁 | 做什么 | 不做什么 |
//! |---|---|---|
//! | 案例 | 交一份 `PanelSpec`（纯数据）+ 收 `Vec<Action>`（`Slot { panel, spec, actions }`） | 不碰 egui、不写坐标 / 色值 / 行高 |
//! | demo_ui | 窗壳（拖 / 拉 / 关 / 滚 / 折叠）、按数据画控件、像素通路（贴回窗口 / 并进软目标）、读数卡 | 不碰场景、不碰渲染器、不画 3D 视口里的把手 |
//!
//! ## 后端可换
//!
//! 案例看到的只有 [`model`]（纯数据）与 [`panel::Panel`] / [`Panels`]（窗口状态），**没有 egui 类型**。
//! 今天用 egui（`backend::egui`，`egui` feature 默认开）；鸿蒙侧接 ArkUI 时新建一个后端模块，
//! 实现同一组「画 `PanelSpec` → 收 `Action`」的函数，案例一行不改。
//!
//! ```text
//! 案例 ──PanelSpec──▶ 后端（egui | arkui）──▶ 像素
//! 案例 ◀──Vec<Action>── 后端
//! ```
//!
//! ## 一帧的顺序
//!
//! 1. `Overlay::feed(frame)`：事件进后端；
//! 2. `Overlay::run(frame, |root| { draw_panels(root, &mut slots); ... })`：**一次会话画完所有面板**
//!    （一个窗口只能有一份 egui 会话，字体图集是全局的），随后按裁剪矩形切成**层**；
//! 3. 各数据源 `apply(acts)`：案例落地；
//! 4. 先贴 3D 整帧（`Frame::present_bgra` 或 GPU 交换链），**再** `Overlay::present(frame, panels.rects())`
//!    （每层只贴自己那块矩形，没脏的层直接搬上一帧的像素）；
//! 5. GPU 档：`frame.set_present_regions(&overlay.regions(&panels.rects()))`。
//!
//! 规范全文：`00_doc/00_必读/03_geom23 USD 规范.md §四`（接口与边界）、
//! `00_doc/00_必读/03_geom23 USD 规范.md`（长什么样：颜色、字阶、圆角、间距、面板壳）。

pub mod aa;
pub mod composite;
pub mod env;
/// 导入导出面板的**版式与交互**：标题、两列网格的列数与间距、状态行、点了哪颗。
/// 面板里有哪些格式（哪颗是导入 / 哪个是 OBJ）是案例的业务数据，不在这里。
pub mod io;
pub mod layer;
pub mod model;
pub mod overlay;
/// 面板的**通用**交互与样式：窗状态、排格避让、命中、以及 [`panel::style`] 那唯一一份行高 / 列宽。
pub mod panel;
/// 性能参数面板：指标分组、措辞、字号（全库唯一一份，每个案例同一扇）。
pub mod perf;

/// 后端：画控件的那一半。`egui` 是今天的那一个；ArkUI 来时并排加一个。
#[cfg(feature = "egui")]
pub mod backend {
    pub mod egui;
}

pub use model::{Action, Choice, Line, PanelSpec, Rect, Row, Section};
pub use overlay::{Hud, Overlay};
pub use panel::{arrange_auto, grid_cells, Panel, PanelRect, Panels, DEFAULT_H, DEFAULT_W, MIN_H, MIN_W};
pub use perf::{Metrics, Perf};

#[cfg(feature = "egui")]
pub use backend::egui::{draw_hud, draw_panel, draw_panels, Slot};
