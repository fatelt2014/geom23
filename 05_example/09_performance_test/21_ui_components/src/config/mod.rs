// 代码风格鸿蒙化
// USD 未涉及：数据与交互配置——状态、组件树数据、组件代码模板（只引用引擎能力并做配置）
//! 是什么：`config/` 入口：状态 [`Catalog`]（`01_state.rs`）、组件树数据 [`TREE`]（`02_tree.rs`，
//! 直接引用引擎 `geom23_studio::ui::TREE`）、ArkUI 用法代码模板 [`codeOf`]（`03_code.rs`）。
//! 参数和返回：见各子模块。
//! 边界：只放数据与交互配置，不声明控件、不碰尺寸与颜色。

#![allow(non_snake_case)]

#[path = "01_state.rs"]
mod state;
#[path = "02_tree.rs"]
mod tree;
#[path = "03_code.rs"]
mod code;

pub use code::*;
pub use state::*;
pub use tree::*;