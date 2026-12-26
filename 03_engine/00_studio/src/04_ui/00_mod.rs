// 代码风格鸿蒙化
// USD 未涉及：门控模块只再导出子模块；界面不碰 USD 场景。
//! 引擎界面模块 `ui`（迁自 V2 `02_engine/ui` 的 ArkUI 门面 + 组件目录 + Ant Design 主题）：
//! 声明式控件树 → 排版 → 落笔 → 命中测试，全部在引擎内闭环。
//!
//! | 文件 | 内容 |
//! | --- | --- |
//! | `01_catalog.rs` | ArkUI 组件目录 `COMPONENT_CATALOG` / `CATEGORIES` / `RENDER_CONTROLS` / `OWN_COMPONENTS` + `TreeItem` |
//! | `02_tree_data.rs` | 控件总览案例的左侧组件树 `TREE`（纯数据） |
//! | `03_decl.rs` | 声明层：`Column / Row / Scroll / Text / MultiLineText / Button / Code / CopyButton / Sidebar / TabBar / Viewport3D / Viewport2D`、`NodeHandle` 链式样式与回调、`ViewportConfig` |
//! | `04_surface.rs` | `UiSurface`：声明树排版 / 落笔（圆角矩形 + 折行文字 + 字形图集）/ 点击 / 悬停 / 滚轮 / 视口槽位 |
//! | [`antd`] | Ant Design 深 / 浅两套调色板、`ThemeColorMode`、字号 / 圆角 / 间距 / 控件高度 token（`geom23_ui::antd` 原样再导出） |
//! | [`clipboard`] | 系统剪贴板写入 `copy_text`（`geom23_platform::clipboard` 原样再导出） |
//!
//! 坐标口径：Y 向上是三维舞台的事；二维界面统一 **Y 向下、左上原点、单位为逻辑点（pt）**。

/// Ant Design 主题（SDK `geom23_ui::antd` 原样再导出；`crate::ui::antd::*` 调用面不变）。
pub mod antd {
    pub use geom23_ui::antd::*;
}
#[path = "01_catalog.rs"]
pub mod catalog;
#[path = "03_decl.rs"]
pub mod decl;
#[path = "04_surface.rs"]
pub mod surface;
#[path = "02_tree_data.rs"]
pub mod tree_data;

/// 系统剪贴板写入（SDK `geom23_platform::clipboard::copy_text` 原样再导出）。
pub mod clipboard {
    pub use geom23_platform::clipboard::copy_text;
}

pub use clipboard::copy_text;

pub use antd::{AntColor, ThemeColorMode, DARK, LIGHT};
pub use catalog::{
    TreeItem, CATEGORIES, COMPONENT_CATALOG, OWN_CATEGORY, OWN_COMPONENTS, RENDER_CONTROLS,
};
pub use decl::{
    viewport, Button, Code, Column, CopyButton, MultiLineText, NodeHandle, Row, Scroll, Sidebar,
    Size, TabBar, Text, TextAlign, Viewport2D, Viewport3D, ViewportConfig, ViewportDimension,
    ViewportPlacement,
};
pub use surface::{Rect, Slot, UiMetrics, UiSurface, ViewportImages};
pub use tree_data::TREE;
