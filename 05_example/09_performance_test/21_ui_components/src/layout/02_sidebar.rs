// 代码风格鸿蒙化
// USD 未涉及：控件目录的左侧组件树声明——只引用配置树数据并摆进引擎 Sidebar
//! 是什么：21_ui_components 左侧组件树：树顶标题 + `config::TREE`（引擎 `ui::TREE`）数组。
//!   展开 / 收起：一级、二级的分组标题都可点，点一下翻转 `Catalog::collapsed` 里的那条原文；
//!   默认不收起 = 全部展开。行高、缩进、选中底、展开标记由引擎 `Sidebar` 节点负责排版与落笔。
//! 参数和返回：`sidebar(&Catalog)` 声明左侧栏。
//! 边界：不碰窗口与像素；树的画法不在这里。

use super::*;

/// 左侧组件树：`Sidebar(标题, 文案数组, 选中行, 收起的分组, 点一行, 点分组标题).width(宽度)`。
pub fn sidebar(s: &Catalog) {
  let width = (viewport().w * SIDEBAR_RATIO).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
  let collapsed: Vec<&str> = s.collapsed.iter().map(String::as_str).collect();
  Sidebar("geom23-UI组件库", TREE, s.treeSel.as_deref().unwrap_or(""), &collapsed, pick, toggle)
    .width(width)
    .padding(SIDEBAR_PADDING)
    .backgroundColor(treeBg(s.mode));
}

/// 点一行：树顶单行回到全部组件；写成 `组件名 · 中文名` 的行进该组件详情。
fn pick(s: &mut Catalog, label: &str) {
  s.treeSel = Some(label.to_owned());
  // ① 快捷行：`TREE` 第一项且没有下级。
  if let Some(first) = TREE.first() {
    if first.children.is_empty() && first.text == label {
      s.category = TAB_ALL;
      s.focus = None;
      s.last = format!("分类：{label}");
      return;
    }
  }
  // ② 组件行：` · ` 前那段就是组件名（与 `COMPONENT_CATALOG` 同名）。
  if let Some((name, _)) = label.split_once(" · ") {
    s.focus = Some(name.to_owned());
    s.last = format!("跳转到 {name}");
  }
}

/// 点分组标题（一级 / 二级都算）：在收起集合里翻转这一条。
fn toggle(s: &mut Catalog, title: &str) {
  if !s.collapsed.remove(title) {
    s.collapsed.insert(title.to_owned());
  }
}