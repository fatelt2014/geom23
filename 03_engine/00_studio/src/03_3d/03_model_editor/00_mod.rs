// 代码风格鸿蒙化
// USD 未涉及：三维模型编辑器只认舞台 Model 的实体网格与视口相机，不碰 USD 文件。
//! 是什么：**三维模型编辑器**（`05_example/02_3D/01_model_editor` 的引擎实现，仿 Blender 的简单版）——
//!   - **物体模式**（[`EditorMode::Object`]）：沿用 [`Selection3d`] 点选实体 + Blender 口径把手
//!     （轴箭头 / 平面块 / 视向把手）移动 / 旋转 / 缩放，支持全局 / 局部坐标系；
//!   - **编辑模式**（[`EditorMode::Edit`]）：在选中实体的网格上做点 / 线 / 面选择（[`ElementMode`]），
//!     工具（[`EditTool`]：选择 / 移动 / 旋转 / 缩放）与一键操作（[`EditOperator`]：挤出 / 内插 / 倒角 / 细分 / 删除）；
//!     移动 / 旋转 / 缩放复用同一套 Blender 把手，基于初始网格快照按射线绝对增量改选中顶点；
//!     支持 `Ctrl+Z` / `Ctrl+Shift+Z` 撤销重做、`1/2/3` 切元素、`A` 全选、`X` / `Delete` 删除；
//!   - **左侧 240 pt 面板**（[`panel`]）：全是按钮，点按钮切换 模式 / 元素 / 工具 / 坐标系，或直接执行操作。
//!
//! # 文件
//!
//! | 文件 | 是什么 |
//! | --- | --- |
//! | `01_state.rs` | 模式 / 元素 / 工具 / 操作枚举与中文标签 [`EditorMode`] [`ElementMode`] [`EditTool`] [`EditOperator`] |
//! | `02_panel.rs` | 左侧 240 pt 按钮面板：声明式版面（逻辑 pt）、按钮命中、落笔（字形走 `geom23_text` / `geom23_scene2d::glyph`） |
//! | `03_edit.rs` | 编辑模式网格操作：点 / 线 / 面选取、选中顶点变换（转调 `geom23_mesh`）、五类工具（转调 `geom23_mesh::*`） |
//! | `04_editor.rs` | [`ModelEditor`]：状态机 + 编辑模式叠加层落笔 + 指针交互 |
//!
//! # 分工边界
//!
//! - 引擎仍只依赖 `01_geom23` SDK：几何编辑走 `geom23_mesh`（`transform` / `extrude` / `inset` / `bevel` /
//!   `subdiv` / `delete` / `topology` / `select`），落笔走 `geom23_image`，字形走 `geom23_text` + `geom23_scene2d`；
//! - 案例侧（`05_example/02_3D/01_model_editor`）只写声明（`main.rs` / `shell.rs` / `stage.rs`），
//!   由 `Studio::model_editor()` 打开本模块；
//! - 物体模式的选中态与 Blender 把手归 [`Selection3d`]（`03_3d/02_interaction3d/03_gizmo.rs`），
//!   编辑模式复用 [`crate::interaction3d::blender_gizmo`] 的 [`pick_handle`](crate::interaction3d::blender_gizmo::pick_handle) /
//!   [`XformDrag`](crate::interaction3d::blender_gizmo::XformDrag) / [`draw_gizmo`](crate::interaction3d::blender_gizmo::draw_gizmo)。

#[path = "01_state.rs"]
pub mod state;
#[path = "02_panel.rs"]
pub mod panel;
#[path = "03_edit.rs"]
pub mod edit;
#[path = "04_editor.rs"]
pub mod editor;

pub use editor::ModelEditor;
pub use state::{EditOperator, EditTool, EditorMode, ElementMode};
