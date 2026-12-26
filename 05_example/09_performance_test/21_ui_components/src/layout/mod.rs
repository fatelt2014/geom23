// 代码风格鸿蒙化
// USD 未涉及：UI 布局入口——纯声明式页面，只引用配置与样式并声明控件树
//! 是什么：21_ui_components 的页面布局：顶部页签 + 组件树 + 纵向逐项详情。
//!   每个组件自上而下依次呈现：组件名称（20pt）→ 可交互展示（点击 / 悬停 / 使用）→
//!   用法代码（一键复制到系统剪贴板）。列宽、画幅与 DPI 全部随当前窗口自适应。
//! 参数和返回：`build(&Catalog)` 声明界面；`.onClick` / `.onHover` 回调拿到 `&mut Catalog` 改状态。
//! 文件分工：
//!   - `layout/`：UI 布局（本文件 + 01 顶栏 / 02 侧栏 / 03 内容 / 04 视口 / 05 演示）
//!   - `style/`：样式文件（尺寸 / 间距 / 字号 / 圆角 / 取色；颜色引用引擎 Ant Design token）
//!   - `config/`：数据与交互配置（状态 / 组件树数据 / 组件代码模板）
//!
//! 边界：案例侧只引用引擎声明层（`geom23_studio::ui`）与配置数据；主题、排版、落笔、展示层都在引擎里。

#![allow(non_snake_case)]
// 声明层链式样式方法返回 `NodeHandle`（`#[must_use]`）：案例侧以语句形式 `Text(..).fontSize(..);` 声明，
// 节点已挂进构建栈，返回值无须接住——与 V2 声明写法逐字同形。
#![allow(unused_must_use)]

use crate::config::*;
use crate::style::style::*;
use geom23_studio::ui::copy_text;
use geom23_studio::ui::*;

#[path = "01_header.rs"]
mod header_view;
#[path = "02_sidebar.rs"]
mod sidebar_view;
#[path = "03_content.rs"]
mod content_view;
#[path = "04_viewport.rs"]
mod viewport;
#[path = "05_demo.rs"]
mod demo_view;

pub use content_view::*;
pub use demo_view::*;
pub use header_view::*;
pub use sidebar_view::*;
pub use viewport::*;

/// 声明式 `build()`：标题 → 性能统计行 → 一级页签（UI库 / 3D / 2D）→ 当前页签的内容。
///
/// - `UI库`：左侧组件树 + 右侧逐项详情；
/// - `3D`：挂 `01_animation` 案例的场景，整块内容区给 3D 视口；
/// - `2D`：挂 `10_graphic_2d` 案例的画面，整块内容区给 2D 视口。
pub fn build(s: &Catalog) {
  Column(|| {
    header(s);
    sectionTabs(s);
    match s.section {
      SECTION_3D => case3d(s),
      SECTION_2D => case2d(s),
      _ => {
        Row(|| {
          sidebar(s);
          content(s);
        })
        .flexGrow(1.0);
      }
    }
  })
  .padding(PANEL_PADDING)
  // 外层列间距 16pt：性能统计行 → 一级页签 的间隔（各段之间同档）。
  .space(TABS_GAP);
}