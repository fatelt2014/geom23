// 代码风格鸿蒙化
// USD 未涉及：控件目录的顶部区——标题、性能统计行、当前执行链信息、一级页签（纯 UI 声明）
//! 是什么：21_ui_components 顶部区：一级页签（UI库 / 3D / 2D）、标题 + 性能统计行 + 当前执行链信息、
//!   以及 3D / 2D 案例页的视口槽位。
//! 参数和返回：见各 `pub fn`；只声明控件，不持有状态。
//! 边界：只依赖引擎声明层与主题 token；不碰窗口与像素。

use super::*;

/// 顶部一级页签：`UI库` / `3D` / `2D`，案例侧只配置页签文案与跳转链接，样式和排布由引擎 `TabBar` 负责。
pub fn sectionTabs(s: &Catalog) {
  TabBar(&SECTIONS, s.section, |s: &mut Catalog, i| {
    s.section = i;
    s.focus = None;
  });
}

/// 「3D」页签：挂 `01_animation` 案例（程序化 USD 贴图立方体），整块内容区给 3D 视口。
/// 视口用 `flexGrow(1.0)` 吃掉页签下沿到窗口底（减去外层内边距）的全部高度，不写死高度常量。
pub fn case3d(s: &Catalog) {
  let _ = s;
  Column(|| {
    Viewport3D().adaptive().widthPercent(100.0).flexGrow(1.0);
  })
  .flexGrow(1.0);
}

/// 「2D」页签：挂 `10_graphic_2d` 案例（二维图形集），整块内容区给 2D 视口。
pub fn case2d(s: &Catalog) {
  let _ = s;
  Column(|| {
    Viewport2D().adaptive().widthPercent(100.0).flexGrow(1.0);
  })
  .flexGrow(1.0);
}

/// 开头标题区：`geom23库`（20pt）→ 间隔 24pt → 性能统计行 + UI 各步骤耗时读数。
pub fn header(s: &Catalog) {
  let mode = s.mode;
  Column(|| {
    Text("geom23库").fontSize(TITLE_SIZE).fontColor(fontPrimary(mode));
    Column(|| {
      // 性能读数用多行文本控件，顶到头自动换行；每帧由展示层回填（`config::syncReadout`）。
      MultiLineText(s.stats.clone())
        .fontSize(STAGE_READOUT_SIZE)
        .fontColor(fontSecondary(mode));
      if !s.stageReadout.is_empty() {
        MultiLineText(s.stageReadout.clone())
          .fontSize(STAGE_READOUT_SIZE)
          .fontColor(fontSecondary(mode));
      }
    })
    .space(CHAIN_GAP);
  })
  .space(HEADER_GAP);
}