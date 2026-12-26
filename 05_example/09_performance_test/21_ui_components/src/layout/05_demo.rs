// 代码风格鸿蒙化
// USD 未涉及：组件交互演示（纯 UI 声明 + 状态回调）
//! 是什么：`componentBlock` 第 ② 段的「可交互展示」——按组件名分发到对应演示：
//!   - `Viewport3D` / `Viewport2D`：真实视口槽位（配置条 + 槽位，由引擎展示层渲染画面并贴入）；
//!   - `Button` / `Text` / `Slider` / `Image` / `Checkbox` / `Toggle` / `Radio` / `Switch`：
//!     V3 自研 UI 层核心控件，用按钮 + 文本组成可点击 / 可悬停 / 可切换的演示；
//!   - 其余 ArkUI 目录项：通用演示（「使用 / 切换」按钮 + 使用次数与开关态 + 说明），保留目录条目与用法代码模板。
//!
//! 参数和返回：`demo(&Catalog, name, label)`；只声明控件。
//! 边界：不碰窗口与像素；V2 `layout/05_demo.rs` 的 100+ 专属控件形态未逐一搬来（缺口登记在协作看板）。

use super::*;

/// 单个组件的可交互演示（按组件名分发）。
pub fn demo(s: &Catalog, name: &str, label: &str) {
  match name {
    "Viewport3D" | "Viewport2D" => viewportDemo(s, name, label),
    "Button" => buttonDemo(s),
    "Text" => textDemo(s),
    "Slider" => sliderDemo(s),
    "Image" => imageDemo(s),
    "Checkbox" | "Toggle" | "Radio" | "Switch" => checkDemo(s, name),
    _ => genericDemo(s, name, label),
  }
}

/// `Button`：点击 +1，并把点击次数与最近状态写在右侧。
fn buttonDemo(s: &Catalog) {
  let mode = s.mode;
  Row(|| {
    Button(format!("点我 +1（已点 {} 次）", s.clicks))
      .width(DEMO_ACTION_W)
      .fontSize(FONT_SIZES[0])
      .onClick(|s: &mut Catalog| {
        s.clicks += 1;
        s.useComponent("Button");
      })
      .onHover(|s: &mut Catalog, entered| {
        if entered {
          s.last = "悬停：Button".into();
        }
      });
    Text(format!("Button 被点击 {} 次 · 最近：{}", s.clicks, s.last))
      .flexGrow(1.0)
      .fontSize(FONT_SIZES[0])
      .fontColor(fontSecondary(mode));
  })
  .space(DEMO_GAP);
}

/// `Text`：多行自动折行文本演示（含当前状态行）。
fn textDemo(s: &Catalog) {
  let mode = s.mode;
  MultiLineText(format!(
    "Text 文本控件：按盒宽自动折行，字号 14pt，一级 / 二级文本色随 Ant Design 深 / 浅模式切换。当前状态：{}",
    s.last
  ))
  .fontSize(FONT_SIZES[1])
  .fontColor(fontPrimary(mode));
}

/// `Slider`：用「− / ＋」两颗按钮改值（V3 自研 UI 层暂无拖动条控件），右侧显示当前值。
fn sliderDemo(s: &Catalog) {
  let mode = s.mode;
  Row(|| {
    Button("− 5")
      .width(DEMO_STEP_W * 1.4)
      .fontSize(FONT_SIZES[0])
      .onClick(|s: &mut Catalog| {
        s.slider = (s.slider - 5.0).clamp(0.0, 100.0);
        s.useComponent("Slider");
      })
      .onHover(|s: &mut Catalog, entered| {
        if entered {
          s.last = "悬停：Slider".into();
        }
      });
    Button("＋ 5")
      .width(DEMO_STEP_W * 1.4)
      .fontSize(FONT_SIZES[0])
      .onClick(|s: &mut Catalog| {
        s.slider = (s.slider + 5.0).clamp(0.0, 100.0);
        s.useComponent("Slider");
      });
    Text(format!(
      "Slider 当前值：{:.0} / 100（点 − / ＋ 调值）",
      s.slider
    ))
    .flexGrow(1.0)
    .fontSize(FONT_SIZES[0])
    .fontColor(fontSecondary(mode));
  })
  .space(DEMO_GAP);
}

/// `Image`：图片占位演示（V3 自研 UI 层暂无图片绘制控件），点击记一次使用。
fn imageDemo(s: &Catalog) {
  let mode = s.mode;
  Row(|| {
    Button("使用 Image")
      .width(DEMO_ACTION_W)
      .fontSize(FONT_SIZES[0])
      .onClick(|s: &mut Catalog| s.useComponent("Image"))
      .onHover(|s: &mut Catalog, entered| {
        if entered {
          s.last = "悬停：Image".into();
        }
      });
    Text("Image 图片控件：ArkUI 里由媒体资源渲染（V3 自研 UI 层暂以占位演示，不画图片像素）")
      .flexGrow(1.0)
      .fontSize(FONT_SIZES[0])
      .fontColor(fontSecondary(mode));
  })
  .space(DEMO_GAP);
}

/// `Checkbox` / `Toggle` / `Radio` / `Switch`：点击切换自身开关态。
fn checkDemo(s: &Catalog, name: &str) {
  let mode = s.mode;
  let on = s.toggleOf(name);
  let nClick = name.to_owned();
  let nHover = name.to_owned();
  Row(|| {
    Button(if on { "✓ 已开启（点击关闭）" } else { "未开启（点击打开）" })
      .width(DEMO_ACTION_W)
      .fontSize(FONT_SIZES[0])
      .onClick(move |s: &mut Catalog| {
        s.toggles.insert(nClick.clone(), !on);
        s.useComponent(&nClick);
      })
      .onHover(move |s: &mut Catalog, entered| {
        if entered {
          s.last = format!("悬停：{nHover}");
        }
      });
    Text(format!("{name} 当前状态：{}", if on { "开" } else { "关" }))
      .flexGrow(1.0)
      .fontSize(FONT_SIZES[0])
      .fontColor(fontSecondary(mode));
  })
  .space(DEMO_GAP);
}

/// 其余 ArkUI 目录项的通用演示：「使用 / 切换」按钮 + 使用次数与开关态 + 说明。
fn genericDemo(s: &Catalog, name: &str, label: &str) {
  let mode = s.mode;
  let on = s.toggleOf(name);
  let used = s.used.get(name).copied().unwrap_or(0);
  let nClick = name.to_owned();
  let nHover = name.to_owned();
  Row(|| {
    Button(format!("使用 / 切换 {label}"))
      .width(DEMO_ACTION_W * 1.4)
      .fontSize(FONT_SIZES[0])
      .onClick(move |s: &mut Catalog| {
        let now = !s.toggleOf(&nClick);
        s.toggles.insert(nClick.clone(), now);
        s.useComponent(&nClick);
      })
      .onHover(move |s: &mut Catalog, entered| {
        if entered {
          s.last = format!("悬停：{nHover}");
        }
      });
    Text(format!(
      "{name} · 已使用 {used} 次 · 状态：{}（V3 自研 UI 层核心控件演示；专属控件形态暂以通用演示占位，用法代码见下方）",
      if on { "已开启" } else { "未开启" }
    ))
    .flexGrow(1.0)
    .fontSize(FONT_SIZES[0])
    .fontColor(fontSecondary(mode));
  })
  .space(DEMO_GAP);
}