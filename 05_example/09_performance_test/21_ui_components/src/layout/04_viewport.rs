// 代码风格鸿蒙化
// USD 未涉及：视口组件的交互展示与摆放短名（纯 UI 声明 + 配置条）
//! 是什么：`Viewport3D` / `Viewport2D` 的交互展示：维度 2D↔3D、摆放自适应↔固定、动画开关 + 视口槽位。
//! 参数和返回：见各 `pub fn`；`placementLabel` 输出摆放方式中文短名。
//! 边界：UI 覆盖层只声明槽位矩形与配置；槽位内画面由引擎展示层（`showcase::Showcase`）按槽位渲染并贴入，
//!   两层互不依赖。

use super::*;

/// 摆放方式的中文短名（配置条 / 代码模板共用）。
pub fn placementLabel(placement: ViewportPlacement) -> String {
  match placement {
    ViewportPlacement::Adaptive => "自适应视窗".into(),
    ViewportPlacement::Fixed { x, y, width, height } => format!("固定 ({x:.0}, {y:.0}) {width:.0}×{height:.0}"),
  }
}

/// 视口组件展示：配置条（维度 2D↔3D、摆放 自适应↔固定、动画开关）+ 视口槽位。
pub fn viewportDemo(s: &Catalog, name: &str, label: &str) {
  let mode = s.mode;
  let is3d = name == "Viewport3D";
  let cfg = s.vpOf(name);
  let running = s.vpRunning.get(name).copied().unwrap_or(true);
  let dimLabel = cfg.dimension.label();
  let placeLabel = placementLabel(cfg.placement);
  let modeHint = if cfg.placement == ViewportPlacement::Adaptive {
    "宽度随窗口自适应"
  } else {
    "窗口逻辑点 pt 固定，不随窗口变化"
  };

  let nDim = name.to_owned();
  let nPlace = name.to_owned();
  let nRun = name.to_owned();
  let nHover = name.to_owned();
  // 画幅必须在声明阶段取：`viewport()` 只在 build 闭包内有效，点击回调运行时早已出作用域。
  let frameSize = viewport();

  Row(|| {
    Button(format!("维度：{dimLabel}（点击切换 2D/3D）"))
      .width(VP_BAR_DIM_W)
      .fontSize(FONT_SIZES[0])
      .onClick(move |s: &mut Catalog| {
        let cfg = s.vpMut(&nDim);
        cfg.dimension = match cfg.dimension {
          ViewportDimension::Scene3D => ViewportDimension::Scene2D,
          ViewportDimension::Scene2D => ViewportDimension::Scene3D,
        };
        let next = cfg.dimension.label();
        s.last = format!("{nDim} · 维度 → {next}");
      })
      .onHover(move |s: &mut Catalog, entered| {
        if entered {
          s.last = format!("悬停：{nHover}");
        }
      });
    Button(format!("摆放：{placeLabel}（点击切换）"))
      .flexGrow(1.0)
      .textAlign(TextAlign::Start)
      .fontSize(FONT_SIZES[0])
      .onClick(move |s: &mut Catalog| {
        let vp = frameSize;
        let cfg = s.vpMut(&nPlace);
        cfg.placement = match cfg.placement {
          ViewportPlacement::Adaptive => {
            // 固定大小和位置：落在当前窗口右下角附近（固定后不再随窗口尺寸变化）。
            let (width, height) = (VP_FIXED_W, VP_FIXED_H);
            let x = (vp.w - width - VP_FIXED_INSET).max(VP_FIXED_MIN);
            let y = (vp.h - height - VP_FIXED_INSET).max(VP_FIXED_MIN);
            ViewportPlacement::Fixed { x, y, width, height }
          }
          ViewportPlacement::Fixed { .. } => ViewportPlacement::Adaptive,
        };
        let next = placementLabel(cfg.placement);
        s.last = format!("{nPlace} · 摆放 → {next}");
      });
    Button(format!(
      "动画：{}（点击切换）",
      if running { "运行中" } else { "已暂停" }
    ))
    .width(VP_BAR_RUN_W)
    .fontSize(FONT_SIZES[0])
    .onClick(move |s: &mut Catalog| {
      let next = !s.vpRunning.get(&nRun).copied().unwrap_or(true);
      s.vpRunning.insert(nRun.clone(), next);
      s.last = format!("{nRun} · 动画 → {}", if next { "运行中" } else { "已暂停" });
    });
  });

  // 视口槽位：自适应时占满详情列宽（高度 VIEWPORT_H），固定时锚在窗口逻辑点矩形；
  // 这里只声明配置与槽位，不画一个视口像素。
  let slot = if is3d {
    Viewport3D().dimension(cfg.dimension)
  } else {
    Viewport2D().dimension(cfg.dimension)
  };
  match cfg.placement {
    ViewportPlacement::Adaptive => {
      slot.adaptive().widthPercent(100.0).height(VIEWPORT_H);
    }
    ViewportPlacement::Fixed { x, y, width, height } => {
      slot.fixed(x, y, width, height);
    }
  }

  Text(format!(
    "{label} · {dimLabel} 视口 · {placeLabel}（{modeHint}）—— 槽位上方是 UI 覆盖层，槽位内露出下方独立视口层的画面"
  ))
  .fontSize(FONT_SIZES[0])
  .fontColor(fontSecondary(mode));
}