// 代码风格鸿蒙化
// USD 未涉及：控件目录的右侧内容区与组件块（纯 UI 声明）
//! 是什么：21_ui_components 右侧内容区：纵向逐项列出组件（名称 20pt + 可交互展示 + 代码一键复制），
//!   含组件块、使用/悬停接线与复选类切换接线。
//! 参数和返回：见各 `pub fn`；只声明控件，不持有状态。
//! 边界：只依赖引擎声明层与主题 token；不碰窗口与像素。

use super::*;

/// 右侧内容区：纵向逐项列出组件（名称 20pt + 可交互展示 + 代码一键复制）。
pub fn content(s: &Catalog) {
  let mode = s.mode;
  Column(|| {
    Scroll(|| {
      Column(|| {
        if let Some(name) = s.focus.clone() {
          let label = OWN_COMPONENTS
            .iter()
            .chain(COMPONENT_CATALOG.iter())
            .find(|(_, n, _)| *n == name)
            .map(|(_, _, c)| *c)
            .unwrap_or("组件");
          Text(format!("状态 · {}", s.last))
            .fontSize(FONT_SIZES[0])
            .fontColor(fontSecondary(mode));
          Button("← 返回列表")
            .width(BACK_BUTTON_W)
            .textAlign(TextAlign::Start)
            .onClick(|s: &mut Catalog| s.focus = None);
          componentBlock(s, &name, label);
        } else {
          Text(format!("状态 · {}", s.last))
            .fontSize(FONT_SIZES[0])
            .fontColor(fontSecondary(mode));
          for (name, label) in itemsOf(s.category) {
            componentBlock(s, name, label);
          }
        }
      })
      .space(BLOCK_SPACE);
    })
    .flexGrow(1.0);
  })
  // 占满 Row 里侧栏剩下的宽度，否则 Row 的等分规则只给一半宽度、右侧留一大片空白。
  .flexGrow(1.0);
}

/// 单个组件的三段式详情：名称（20pt）→ 可交互展示 → 代码（一键复制）。
pub fn componentBlock(s: &Catalog, name: &str, label: &str) {
  let mode = s.mode;
  let code = codeOf(s, name, label);
  let codeButton = code.clone();
  let codeForCopy = code.clone();
  let nameCopy = name.to_owned();
  let nameDemo = name.to_owned();

  Column(|| {
    // ① 组件名称：20pt（字号阶梯第 5 档）
    Text(format!("{name} · {label}"))
      .fontSize(FONT_SIZES[3])
      .fontColor(fontPrimary(mode));

    // ② 组件展示：可交互（点击 / 悬停 / 状态变化）
    demo(s, &nameDemo, label);

    // ③ 代码展示 + 一键复制到系统剪贴板
    Code(code);
    Row(|| {
      CopyButton(codeButton, "复制代码")
        .width(COPY_BUTTON_W)
        .fontSize(FONT_SIZES[0])
        .onClick(move |s: &mut Catalog| {
          s.copied = copy_text(&codeForCopy);
          s.last = if s.copied {
            format!("已复制 {nameCopy} 代码到剪贴板")
          } else {
            "复制失败：剪贴板不可用".into()
          };
        });
      Text(if s.copied {
        "✓ 已复制"
      } else {
        "点击按钮复制上方 ArkUI 代码"
      })
      .flexGrow(1.0)
      .fontSize(FONT_SIZES[0])
      .fontColor(fontSecondary(mode))
      .textAlign(TextAlign::Start);
    });
  })
  .padding(BLOCK_PADDING)
  .backgroundColor(backgroundSecondary(mode));
}

/// 给基础组件挂上「使用」与悬停状态，保持目录交互一致。
pub fn wire(node: NodeHandle, name: &str) -> NodeHandle {
  let nClick = name.to_owned();
  let nHover = name.to_owned();
  node
    .onClick(move |s: &mut Catalog| s.useComponent(&nClick))
    .onHover(move |s: &mut Catalog, entered| {
      if entered {
        s.last = format!("悬停：{nHover}");
      }
    })
}

/// 复选 / 单选 / 开关类基础组件：点击切换自身选中态并记一次使用。
pub fn wireToggle(node: NodeHandle, name: &str, on: bool) -> NodeHandle {
  let nClick = name.to_owned();
  let nHover = name.to_owned();
  node
    .onClick(move |s: &mut Catalog| {
      s.toggles.insert(nClick.clone(), !on);
      s.useComponent(&nClick);
    })
    .onHover(move |s: &mut Catalog, entered| {
      if entered {
        s.last = format!("悬停：{nHover}");
      }
    })
}