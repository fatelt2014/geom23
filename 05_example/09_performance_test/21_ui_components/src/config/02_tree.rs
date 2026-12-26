// 代码风格鸿蒙化
// USD 未涉及：控件目录的左侧树数据（纯数据，案例侧直接引用引擎的 TreeItem 配置文案）
//! 是什么：左侧组件树的全部文案——直接再导出引擎 `geom23_studio::ui::TREE`（`10_ui/02_tree_data.rs`，
//!   迁自 V2 `02_engine/ui` 的组件树数据），不另抄一份。
//! 参数和返回：`TREE` 为树数据；`TreeItem::row` 单行、`TreeItem::group` 分组、`TreeItem::groupPlain` 分组不补条数。
//! 边界：只放数据配置，不声明控件、不碰样式 / 窗口 / 像素。

pub use geom23_studio::ui::TREE;