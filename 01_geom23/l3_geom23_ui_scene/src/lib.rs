//! `geom23_ui_scene`：调度与粘合层（`01_geom23/l3_geom23_ui_scene`）。
//!
//! # 定位
//!
//! 依据 `00_doc/需求与目标/01_设计方案.md`：
//! 「`l3_geom23_ui_scene` Canvas2D / Viewport3D：输入仲裁/捕获/合成」，
//! 以及 `00_doc/00_契约.md` §5 `input_capture`：
//! 「架构图 `l3_geom23_ui_scene` 的「输入仲裁 / 捕获」就是本模块；`input` 只管事件形状，
//! 谁拿到事件由这里裁决」。
//!
//! 本层只回答三件事：
//! 1. **视图落在哪**：客户区里有哪些 Canvas2D / Viewport3D，各自占哪块矩形（[`region`] [`view`]）；
//! 2. **事件归谁**：指针按捕获 → 模态 → 命中的顺序定去向，键盘只给焦点（[`arbiter`] [`route`]）；
//! 3. **谁先谁后**：图层树怎么挂、按什么顺序合成、命中从哪层开始（[`host`] [`order`] [`hit`]）。
//!
//! **不做**：绘制算法（render）、场景内容（scene2d / scene3d）、组件与布局（ui）、
//! 帧计划与 Present（kernel）、窗口（platform）。
//!
//! > ⚠️ 本 crate 同目录的 `ui场景.md` **目前是 0 字节空文件**。下表模块格是依
//! > `01_设计方案.md` 的那一行定位 + 契约 `input_capture` / `layer` / `hit` / `frame` 推导出来的，
//! > 未擅自增设文档以外的能力。用户补上 `ui场景.md` 后按它的表格逐格校正。
//!
//! # 依据
//!
//! | 内容 | 依据 | 本层落点 |
//! | --- | --- | --- |
//! | 输入仲裁、捕获、焦点、模态 | 契约 `input_capture`（Stable） | [`arbiter`] 实现 [`InputArbiter`](geom23_contracts::input_capture::InputArbiter) |
//! | 「小的先拿」的优先级分层 | 契约 `InputPriority` 注释：工具 < 场景 < UI < 模态 | [`priority`] |
//! | 图层树、挂载、样式 | 契约 `layer`（Provisional） | [`host`] 实现 [`LayerHost`](geom23_contracts::layer::LayerHost) |
//! | 共享根 / 各自隔离 | 契约 `RootPolicy`（注释写明「口径待与 `ui_scene` 一起评审」） | [`order`] |
//! | 命中结果 | 契约 `hit`（Stable） | [`hit`] |
//! | 帧上下文与脏位 | 契约 `frame`（Stable） | [`dirty`] |
//!
//! # 目录
//!
//! `src` 按「`NN_` 序号 + 域」建文件夹，文件夹内按 `NN_` 拆文件；
//! `lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦（与 `l0_geom23_contracts`、
//! `l1_geom23_text`、`l3_geom23_kernel` 一致）。
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误、矩形几何、视图区域来源 | [`error`] [`rect`] [`region`] |
//! | `01_view` | 视图号与种类、Canvas2D、Viewport3D、视图表 | [`view`] [`canvas2d`] [`viewport3d`] [`registry`] |
//! | `02_arbitrate` | 优先级分层、仲裁器（捕获 / 焦点 / 模态）、事件→去向 | [`priority`] [`arbiter`] [`route`] |
//! | `03_compose` | 图层树宿主、合成顺序与根策略、命中折算 | [`host`] [`order`] [`hit`] |
//! | `04_scene` | 总装（视图 + 仲裁 + 图层）与本层脏位 | [`ui_scene`] [`dirty`] |
//!
//! # 实现状态
//!
//! | 期 | 内容 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`rect`] [`region`] [`view`] [`canvas2d`] [`viewport3d`] [`registry`] | 完成：视图落位、z 顺序、最上层可交互视图、3D 视图空间射线 |
//! | 二 | [`priority`] [`arbiter`] [`route`] | 完成：候选分层、捕获链、焦点、模态栈、Esc 弹栈 |
//! | 三 | [`host`] [`order`] [`hit`] | 完成：图层树挂载 / 卸载 / 改样式 / 内容 / 裁剪 / 脏 / 出图 / 命中 / 外接框，共享根与隔离根，命中折算 |
//! | 四 | [`ui_scene`] [`dirty`] | 完成：总装（视图 ↔ 图层接线、候选仲裁、脏位）；混合算子与嵌入层级仍归他人 |
//!
//! # 依赖口径
//!
//! 只依赖 [`geom23_contracts`]。**不依赖** scene2d / scene3d / ui / render / kernel：
//! 三个本层要粘合的东西都是契约类型 —— 视图内容是 `Box<dyn LayerContent>`（挂在图层树上），
//! 事件形状是 `input`，去向是 `input_capture`，帧上下文是 `frame`。
//!
//! # 交接提醒
//!
//! 1. **`ui场景.md` 是 0 字节**。模块格按设计方案那一行推导；文档到位后要逐格校正，
//!    尤其「合成」到底是排序调度还是含混合算子，须以文档口径为准。
//! 2. **内容归图层树，视图只记层号**。契约 `layer` 说「UI 与文档共用一棵合成树」，
//!    视口、文档图层、工具覆盖层都挂在同一棵 [`host::LayerTree`] 上；视图不另存内容。
//! 3. **3D 拾取给到视图空间射线**。[`viewport3d::Viewport3D::ray`] 用
//!    [`ui_scene::UiScene::set_camera`] 存的投影参数把客户区点折成射线；
//!    射线搬到世界空间归 `scene3d`（契约 `space` 没有点变换 API）。未设相机时
//!    [`ui_scene::UiScene::hit`] **记一条 [`error::UiSceneError::Unsupported`]**，不静默返回未命中。
//! 4. **`RootPolicy` 的口径已按裁定落地**（`Shared` 一遍、`Isolated` 每根一遍，只排顺序）。
//!    混合算子（`BlendMode`）在 render / soft 做，本层只决定「先调谁、后调谁」。
//! 5. **组上的 `clip` 参与命中，按同一矩形拒绝**（2026-12-25 裁定，③ 已落地）：语义是
//!    **组局部坐标系下对整棵子树的硬裁剪**（等价 CSS `overflow:hidden` 的 scissor，
//!    不是把同一矩形透传给各子节点）。命中进子节点前先按子层 `transform` 的逆把点变到
//!    子层空间（奇异变换整支不中），到组再按 `rect::contains` 判一次、出框即整组不中，
//!    与渲染侧 `Pipeline2d` 的组 scissor 同口径；叶上的 `clip` 仍按内容局部矩形生效。
//!    ✅ 合成端的「本层变换」通道已接通（2026-12-26）：契约 `LayerContent::render_with` 带上
//!    `LayerPaint { transform, clip }`，[`host::LayerTree::render_visible`] 逐层把
//!    `LayerPaint::from(&LayerStyle)` 交给内容，原那条 `Unsupported` 已删——命中与出图
//!    现在共用同一份视图，实际压栈求交归 `geom23_render` 的 `Pipeline2d`。
//! 6. **[`dirty`] 占了 8 / 9 / 10 三位**。位含义由使用方约定（契约 `DirtySet` 注释），
//!    与 kernel 的 DirtyBus 对齐时以 `00_doc/00_契约.md` §5 `frame` 为准。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;
#[path = "00_base/02_rect.rs"]
pub mod rect;
#[path = "00_base/03_region.rs"]
pub mod region;

#[path = "01_view/01_view.rs"]
pub mod view;
#[path = "01_view/02_canvas2d.rs"]
pub mod canvas2d;
#[path = "01_view/03_viewport3d.rs"]
pub mod viewport3d;
#[path = "01_view/04_registry.rs"]
pub mod registry;

#[path = "02_arbitrate/01_priority.rs"]
pub mod priority;
#[path = "02_arbitrate/02_arbiter.rs"]
pub mod arbiter;
#[path = "02_arbitrate/03_route.rs"]
pub mod route;

#[path = "03_compose/01_host.rs"]
pub mod host;
#[path = "03_compose/02_order.rs"]
pub mod order;
#[path = "03_compose/03_hit.rs"]
pub mod hit;

#[path = "04_scene/01_ui_scene.rs"]
pub mod ui_scene;
#[path = "04_scene/02_dirty.rs"]
pub mod dirty;
