// 代码风格鸿蒙化
// USD 未涉及：控件目录的状态与观测值（纯数据，不认控件树 / 窗口 / 像素）
//! 是什么：21_ui_components 控件目录的展示状态 [`Catalog`]、页签下标常量、当前页签的条目清单，
//!   以及展示层读取的四个观测值（`moodOf` / `tabOf` / `focusOf` / `runOf`）与读数回填 `syncReadout`。
//! 参数和返回：见各 `pub fn`；`Catalog::new()` 建默认状态。
//! 边界：只放**数据与交互配置**（状态 / 清单 / 下标 / 读数回填）。尺寸、间距、字号、取色一律在 `src/style/style.rs`；
//!   本文件不出现任何样式数值。

use std::collections::{BTreeMap, BTreeSet};

use crate::style::style::ThemeColorMode;
use geom23_studio::ui::*;

/// 页签：0 = 全部组件（默认），1 = 常用交互，2..=8 对应 `CATEGORIES`，
/// 9 = geom23 自研（3D视口 / 2D视口），10 = 渲染控制。
pub const TAB_ALL: usize = 0;
/// 常用交互页签下标。
pub const TAB_COMMON: usize = 1;
/// geom23 自研页签下标（3D 视口 / 2D 视口）。
pub const TAB_OWN: usize = CATEGORIES.len() + 2;
/// 渲染控制语句页签下标。
pub const TAB_CONTROL: usize = CATEGORIES.len() + 3;

/// 顶部一级页签：0 = UI库（控件目录），1 = 3D（挂 `01_animation` 案例），
/// 2 = 2D（挂 `10_graphic_2d` 案例）。
pub const SECTION_UI: usize = 0;
/// 一级页签「3D」下标（挂 `01_animation` 舞台）。
pub const SECTION_3D: usize = 1;
/// 一级页签「2D」下标（挂 `10_graphic_2d` 画面）。
pub const SECTION_2D: usize = 2;
/// 一级页签文案（下标即 `Catalog::section`）。
pub const SECTIONS: [&str; 3] = ["UI库", "3D", "2D"];

/// 控件目录的展示状态（案例自己的业务数据，不进 SDK）。
#[derive(Clone, Debug)]
pub struct Catalog {
  /// 按钮演示被点击次数。
  pub clicks: u32,
  /// 滑动条演示当前值（0..100）。
  pub slider: f32,
  /// 最近一次交互的状态提示行。
  pub last: String,
  /// 当前 Ant Design 亮暗模式。
  pub mode: ThemeColorMode,
  /// 左侧组件树当前分类页签下标。
  pub category: usize,
  /// 从左侧组件树快速跳转到的单个组件名（`None` = 列表模式）。
  pub focus: Option<String>,
  /// 左侧组件树里选中那一行的文案（与 `TREE` 逐字一致；`None` = 无选中）。
  pub treeSel: Option<String>,
  /// 左侧组件树里被收起的分组标题（空 = 全部展开；一级 / 二级都按原文记）。
  pub collapsed: BTreeSet<String>,
  /// 每个组件被点击 / 使用的次数。
  pub used: BTreeMap<String, u32>,
  /// 开关类组件的当前状态（按组件名存）。
  pub toggles: BTreeMap<String, bool>,
  /// 最近一次复制是否成功。
  pub copied: bool,
  /// 3D视口组件当前配置：维度（2D / 3D）× 摆放（自适应视窗 / 固定大小和位置）。
  pub vp3d: ViewportConfig,
  /// 2D视口组件当前配置。
  pub vp2d: ViewportConfig,
  /// 两条视口动画时钟各自的运行开关（`Viewport3D` / `Viewport2D`）。
  pub vpRunning: BTreeMap<String, bool>,
  /// 顶部一行性能统计（`  |  ` 分隔）：口径对齐「性能参数面板」，每帧由展示层刷新。
  pub stats: String,
  /// UI 各步骤耗时读数（性能展示第二块：`01 界面声明 … · 02 排版 … · 03 落笔 …`）。
  pub stageReadout: String,
  /// 顶部一级页签：0 = UI库，1 = 3D（`01_animation`），2 = 2D（`10_graphic_2d`）。
  pub section: usize,
}

impl Default for Catalog {
  fn default() -> Self {
    Self::new()
  }
}

impl Catalog {
  /// 建默认状态：Ant Design 默认深色（暗黑）模式，默认「全部」组件列表页签。
  pub fn new() -> Self {
    Self {
      clicks: 0,
      slider: 42.0,
      last: "无".into(),
      mode: ThemeColorMode::default(),
      category: TAB_ALL,
      focus: None,
      treeSel: None,
      collapsed: BTreeSet::new(),
      used: BTreeMap::new(),
      toggles: BTreeMap::new(),
      copied: false,
      vp3d: ViewportConfig::scene3d(),
      vp2d: ViewportConfig::scene2d(),
      vpRunning: BTreeMap::from([("Viewport3D".to_owned(), true), ("Viewport2D".to_owned(), true)]),
      stats: "性能数据采集中…".into(),
      stageReadout: String::new(),
      section: SECTION_UI,
    }
  }

  /// 该视口组件名对应的配置（只分发给 `Viewport3D` / `Viewport2D`）。
  pub(crate) fn vpMut(&mut self, name: &str) -> &mut ViewportConfig {
    if name == "Viewport3D" {
      &mut self.vp3d
    } else {
      &mut self.vp2d
    }
  }

  /// 读该视口组件名对应的配置。
  pub(crate) fn vpOf(&self, name: &str) -> ViewportConfig {
    if name == "Viewport3D" { self.vp3d } else { self.vp2d }
  }

  /// 记一次组件使用：计数 +1，并把提示行写成「已使用 名称（N 次）」。
  pub(crate) fn useComponent(&mut self, name: &str) {
    *self.used.entry(name.to_owned()).or_default() += 1;
    self.last = format!("已使用 {name}（{} 次）", self.used[name]);
  }

  /// 读某开关类组件当前状态（未记过 = `false`）。
  pub(crate) fn toggleOf(&self, name: &str) -> bool {
    self.toggles.get(name).copied().unwrap_or(false)
  }
}

/// 当前页签下要展示的组件清单（名称 + 中文名）。
pub fn itemsOf(category: usize) -> Vec<(&'static str, &'static str)> {
  match category {
    TAB_ALL => OWN_COMPONENTS
      .iter()
      .chain(COMPONENT_CATALOG.iter())
      .map(|(_, n, c)| (*n, *c))
      .collect(),
    TAB_COMMON => vec![
      ("Button", "按钮"),
      ("Text", "文本"),
      ("Slider", "滑动条"),
      ("Image", "图片"),
      ("Checkbox", "复选框"),
      ("Toggle", "开关"),
      ("Viewport3D", "3D视口"),
      ("Viewport2D", "2D视口"),
    ],
    TAB_OWN => OWN_COMPONENTS.iter().map(|(_, n, c)| (*n, *c)).collect(),
    TAB_CONTROL => RENDER_CONTROLS.iter().map(|(n, c)| (*n, *c)).collect(),
    i if i >= 2 && i <= CATEGORIES.len() + 1 => COMPONENT_CATALOG
      .iter()
      .filter(|(cat, _, _)| *cat == CATEGORIES[i - 2])
      .map(|(_, n, c)| (*n, *c))
      .collect(),
    _ => Vec::new(),
  }
}

/// 展示层要读的观测值之一：当前亮暗模式。
pub fn moodOf(catalog: &Catalog) -> ThemeColorMode {
  catalog.mode
}

/// 展示层读数回填：每帧把 UI 执行链读数写回 `Catalog`。
pub fn syncReadout(s: &mut Catalog, stats: &str, stages: &str) {
  s.stats = stats.to_owned();
  s.stageReadout = stages.to_owned();
}

/// 当前分类页签：变了说明内容区换了内容，要拉回顶部。
pub fn tabOf(catalog: &Catalog) -> usize {
  catalog.category
}

/// 当前组件详情：变了说明跳到了另一个组件的详情，同样拉回顶部。
pub fn focusOf(catalog: &Catalog) -> String {
  catalog.focus.clone().unwrap_or_default()
}

/// 两条视口动画的启停（`(3D, 2D)`）：目录里的那个开关按钮改的就是这两项。
pub fn runOf(catalog: &Catalog) -> (bool, bool) {
  (
    catalog.vpRunning.get("Viewport3D").copied().unwrap_or(true),
    catalog.vpRunning.get("Viewport2D").copied().unwrap_or(true),
  )
}