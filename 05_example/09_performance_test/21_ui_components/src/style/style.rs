// 代码风格鸿蒙化
// USD 未涉及：21_ui_components 案例侧的样式表——只有尺寸 / 间距 / 字号 / 圆角 / 取色，不含任何文案与状态
//! 是什么：案例侧唯一样式来源（`src/style/style.rs`）。`layout/` 下只放数据与声明：组件名与中文名、
//!   展示文案、条目清单、交互状态与回调；凡是「多大、多远、多圆、什么色」都来本文件取名。
//! 参数和返回：全部 `pub const`；取色函数（`brand` / `fontPrimary` / `backgroundSecondary` …）
//!   按 `ThemeColorMode` 返回当前模式的 Ant Design token，定义在引擎 `geom23_studio::ui::antd`。
//! 一般用法：`Button(..).backgroundColor(backgroundSecondary(mode))`。
//! 边界：只写数值与取色，不出现文案、组件名、清单、状态；主题映射实现归引擎，本文件只引用。

// Ant Design 调色板与 token（SDK `geom23_ui::antd`，引擎 `ui::antd` 原样再导出）：`ThemeColorMode` / `AntColor` / `FONT_SIZES` /
// `TABS_HEIGHT` / `TABS_GUTTER` / `CONTROL_HEIGHT` / `RADIUS` … 原样再导出。
pub use geom23_studio::ui::antd::*;

/// 页面最外层内边距（pt）：与 Ant Design 面板内边距 token 同档（V2 `theme_antdesign::PANEL_PADDING`）。
pub const PANEL_PADDING: f32 = 12.0;

// ── V2 主题取色函数名（camelCase）的别名：布局代码与 V2 逐字同形，映射到引擎 `antd` token ──

/// 品牌色（V2 `fontPrimary` 同族的取色命名口径）。
pub const fn brandColor(mode: ThemeColorMode) -> AntColor {
  brand(mode)
}

/// 一级文本色。
pub const fn fontPrimary(mode: ThemeColorMode) -> AntColor {
  font_primary(mode)
}

/// 二级文本色。
pub const fn fontSecondary(mode: ThemeColorMode) -> AntColor {
  font_secondary(mode)
}

/// 三级文本色。
pub const fn fontTertiary(mode: ThemeColorMode) -> AntColor {
  font_tertiary(mode)
}

/// 容器底色。
pub const fn backgroundPrimary(mode: ThemeColorMode) -> AntColor {
  background_primary(mode)
}

/// 次级容器底色（组件块底）。
pub const fn backgroundSecondary(mode: ThemeColorMode) -> AntColor {
  background_secondary(mode)
}

/// 页面底色。
pub const fn backgroundLayout(mode: ThemeColorMode) -> AntColor {
  background_layout(mode)
}

/// 侧栏组件树底色。
pub const fn treeBg(mode: ThemeColorMode) -> AntColor {
  tree_bg(mode)
}

// ── 页面骨架：标题 → 统计行 → 一级页签 → 内容区 ─────────────────────────────

/// 开头标题 `geom23库` 的字号（pt）。
pub const TITLE_SIZE: f32 = 20.0;
/// 标题 → 性能统计行 的间隔（pt）。
pub const HEADER_GAP: f32 = 24.0;
/// 性能统计行 → 当前执行链信息 的间隔（pt）。
pub const CHAIN_GAP: f32 = 12.0;
/// 性能统计行 → 顶部页签 的间隔（pt）。
pub const TABS_GAP: f32 = 16.0;
/// UI 流水线逐步骤耗时读数的字号（pt）：比正文小两档，塞得下 6 步一行。
pub const STAGE_READOUT_SIZE: f32 = 10.5;

// ── 顶部一级页签（UI库 / 3D / 2D）─────────────────────────────────────────
// Ant Design line 型页签：样式取引擎 `antd` token（项高 `TABS_HEIGHT` 46、文字间距
// `TABS_GUTTER` 32、墨条 2、底线 1），排布在引擎 `TabBar`；案例侧只配对内容与跳转回调。

// ── 案例页（3D / 2D 视口铺满内容区）───────────────────────────────────────
// 3D / 2D 页的视口槽位用 `flexGrow(1.0)` 吃满「一级页签下沿 → 窗口底（减去外层内边距）」的剩余高度，
// 不依赖写死的顶部高度常量（头部多一行读数也不会把视口顶出窗口底）。

// ── 左侧组件树（Ant Design Menu inline）───────────────────────────────────

/// 侧栏宽度占窗口的比例。
pub const SIDEBAR_RATIO: f32 = 0.20;
/// 侧栏宽度下限（pt）。
pub const SIDEBAR_MIN_W: f32 = 230.0;
/// 侧栏宽度上限（pt）。
pub const SIDEBAR_MAX_W: f32 = 340.0;
/// 侧栏最外层内边距（pt）：antd Menu 自带左右 4pt，外层不再加。
pub const SIDEBAR_PADDING: f32 = 0.0;

// ── 右侧内容区与组件块 ───────────────────────────────────────────────────

/// 组件与组件之间的视觉间隔（pt）：上一个组件块底到下一个组件块顶。
/// 组件块自带 `BLOCK_PADDING` 上下内边距，所以列表列间距 = 40 - 2 × 12 = 16pt。
pub const COMPONENT_GAP: f32 = 40.0;
/// 组件块内边距（pt）。
pub const BLOCK_PADDING: f32 = 12.0;
/// 组件块之间的列间距（pt）。
pub const BLOCK_SPACE: f32 = COMPONENT_GAP - BLOCK_PADDING * 2.0;
/// 「← 返回列表」按钮宽度（pt）。
pub const BACK_BUTTON_W: f32 = 110.0;
/// 「复制代码」按钮宽度（pt）。
pub const COPY_BUTTON_W: f32 = 100.0;

// ── 组件演示框（pt）───────────────────────────────────────────────────────

/// 演示行里「使用 / 切换」按钮的宽度。
pub const DEMO_ACTION_W: f32 = 200.0;
/// 滑动条演示里「− / ＋」按钮的宽度。
pub const DEMO_STEP_W: f32 = 44.0;
/// 演示区次要说明文字之间的间隔。
pub const DEMO_GAP: f32 = 8.0;

// ── 视口组件：配置条与固定槽位（pt）───────────────────────────────────────

/// 详情流里自适应视口的高度；宽度由 `widthPercent(100)` 随窗口变化。
pub const VIEWPORT_H: f32 = 220.0;
/// 配置条「维度」按钮宽度。
pub const VP_BAR_DIM_W: f32 = 196.0;
/// 配置条「动画」按钮宽度（「摆放」那颗占满剩余宽度）。
pub const VP_BAR_RUN_W: f32 = 160.0;
/// 固定摆放默认槽位宽（pt）。
pub const VP_FIXED_W: f32 = 320.0;
/// 固定摆放默认槽位高（pt）。
pub const VP_FIXED_H: f32 = 188.0;
/// 固定摆放距窗口右下角的间距（pt）。
pub const VP_FIXED_INSET: f32 = 24.0;
/// 固定摆放离窗口边缘的最小间距（pt）。
pub const VP_FIXED_MIN: f32 = 8.0;