# l4_geom23_plot API

模块 12 个 / 函数 83 个 / 类型 25 个 / 常量 2 个 / 再导出 15 个；✅️完成 125 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l4_geom23_plot`](#l4_geom23_plot) | 13 | 13 | 0 | 0 | 0 | 0 | 13 |
| [`l4_geom23_plot::error`](#l4_geom23_ploterror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l4_geom23_plot::theme`](#l4_geom23_plottheme) | 11 | 11 | 0 | 3 | 8 | 0 | 0 |
| [`l4_geom23_plot::scale`](#l4_geom23_plotscale) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l4_geom23_plot::ticks`](#l4_geom23_plotticks) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l4_geom23_plot::axis`](#l4_geom23_plotaxis) | 17 | 17 | 0 | 2 | 15 | 0 | 0 |
| [`l4_geom23_plot::series`](#l4_geom23_plotseries) | 18 | 18 | 0 | 4 | 12 | 2 | 0 |
| [`l4_geom23_plot::data`](#l4_geom23_plotdata) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l4_geom23_plot::chart`](#l4_geom23_plotchart) | 20 | 20 | 0 | 3 | 17 | 0 | 0 |
| [`l4_geom23_plot::scene`](#l4_geom23_plotscene) | 9 | 9 | 0 | 4 | 4 | 0 | 1 |
| [`l4_geom23_plot::figure`](#l4_geom23_plotfigure) | 10 | 10 | 0 | 3 | 7 | 0 | 0 |
| [`l4_geom23_plot::svg`](#l4_geom23_plotsvg) | 2 | 2 | 0 | 0 | 1 | 0 | 1 |

## `l4_geom23_plot`

文件：`src/lib.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 13）

```rust
pub use axis::{Axis, AxisSpec};
```
✅️完成

```rust
pub use chart::{Annotation, Chart, DataReadout};
```
✅️完成

```rust
pub use data::{SeriesBinding, SeriesData};
```
✅️完成

```rust
pub use error::{PlotError, PlotResult};
```
✅️完成

```rust
pub use figure::{Figure, FigureOptions, FigureScene};
```
✅️完成

```rust
pub use geom23_contracts::base::{Color4, Point2D, Rect2D};
```
✅️完成

```rust
pub use geom23_contracts::viz::ScaleKind;
```
✅️完成

```rust
pub use scale::ScaleEvaluator;
```
✅️完成

```rust
pub use scene::{ChartScene, DataAnchor, LegendEntry, LineStyle, Shape, TextAnchor, TextBaseline};
```
✅️完成

```rust
pub use series::{AxisSide, Marker, SeriesKind, SeriesSpec};
```
✅️完成

```rust
pub use svg::to_svg;
```
✅️完成

```rust
pub use theme::{srgb_hex, ChartOptions, Margin, Theme};
```
✅️完成

```rust
pub use ticks::{format_tick, log_ticks, nice_ticks, nice_ticks_within, TickSet};
```
✅️完成

## `l4_geom23_plot::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum PlotError
```
成员：`BadDomain`, `BadTickCount`, `NoSeries`, `BadData`, `BadLayout`, `Unsupported`
✅️完成 · plot 层错误。

```rust
type PlotResult<T> = std::result::Result<T, PlotError>
```
✅️完成 · 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

## `l4_geom23_plot::theme`

文件：`src/00_base/02_theme.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 3 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct Margin
```
成员：`left`, `right`, `top`, `bottom`
✅️完成 · 画布四周边距（像素）。

```rust
struct Theme
```
成员：`background`, `text_color`, `title_color`, `axis_color`, `grid_color`, `border_color`, `palette`, `title_size`, `axis_title_size`, `tick_label_size`, `legend_size`, `tick_length`, `label_gap`, `padding`, `legend_marker_size`, `legend_marker_gap`, `legend_item_gap`, `area_opacity`
✅️完成 · 主题：颜色与排版尺寸。

```rust
Theme::matlab() -> Self
```
✅️完成 · MATLAB 对照主题：白底、深灰文字 / 轴线，系列色序换成 MATLAB（R2014b+）默认七色 `#0072BD #D95319 #EDB120 #7E2F8E #77AC30 #4DBEEE #A2142F`，其余尺寸同默认主题。  用于与 MATLAB 的 `plot` / `scatter` / `bar` / `semilogy` 导出图逐色对照；库默认主题仍是 ECharts 口径。

```rust
Theme::series_color(&self, index: usize) -> Color4
```
✅️完成 · 按系列序号从调色板取色（循环取模；调色板为空时退回白色，装配阶段会先拒绝空调色板）。

```rust
srgb_hex(hex: u32) -> Color4
```
✅️完成 · 把 sRGB 十六进制色（`0xRRGGBB`）转成线性 RGBA（`a = 1`）。  契约 `base::Color4` 存的是线性值（sRGB 只在 io / Present 边界出现），换算走 `geom23_math::transfer::srgb_to_linear`，本层不自留传递函数。

```rust
struct ChartOptions
```
成员：`width`, `height`, `title`, `legend`, `margin`, `theme`
✅️完成 · 画布与装配选项。

```rust
ChartOptions::new(width: f64, height: f64) -> Self
```
✅️完成 · 指定画布宽高，其余取默认（无标题、显示图例、自动边距、默认主题）。

```rust
ChartOptions::title(mut self, text: impl Into<String>) -> Self
```
✅️完成 · 设标题。

```rust
ChartOptions::legend(mut self, show: bool) -> Self
```
✅️完成 · 开关图例。

```rust
ChartOptions::margin(mut self, margin: Margin) -> Self
```
✅️完成 · 指定显式边距（不再自动留白）。

```rust
ChartOptions::theme(mut self, theme: Theme) -> Self
```
✅️完成 · 替换主题。

## `l4_geom23_plot::scale`

文件：`src/00_base/03_scale.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct ScaleEvaluator
```
✅️完成 · 比例尺求值器。

```rust
ScaleEvaluator::new(scale: Scale) -> Result<Self>
```
✅️完成 · 构造并按种类校验域。

```rust
ScaleEvaluator::scale(&self) -> Scale
```
✅️完成 · 原始比例尺描述。

```rust
ScaleEvaluator::band_width(&self) -> Option<f64>
```
✅️完成 · 分带的带宽（像素）；点标尺与连续标尺返回 `None`。

## `l4_geom23_plot::ticks`

文件：`src/01_axis/01_ticks.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct TickSet
```
成员：`values`, `step`, `labels`
✅️完成 · 一组刻度。

```rust
TickSet::len(&self) -> usize
```
✅️完成 · 刻度条数。

```rust
TickSet::is_empty(&self) -> bool
```
✅️完成 · 没有刻度。

```rust
nice_ticks(domain: (f64, f64), count: usize) -> Result<TickSet>
```
✅️完成 · 生成线性 / 时间轴刻度：`domain` 为数据域，`count` 为目标条数（`2..=100`）。  返回的刻度升序，首尾是步长的整数倍并覆盖 `domain`。

```rust
nice_ticks_within(domain: (f64, f64), count: usize) -> Result<TickSet>
```
✅️完成 · 生成「固定数据域内」的线性 / 时间轴刻度：刻度不越出 `domain`，步长取 `1 / 2 / 5 × 10ⁿ` 中让刻度条数最接近 `count` 的一档（显式指定数据域时用；自动数据域用 [`nice_ticks`]，它会把域对齐到刻度端点）。

```rust
log_ticks(domain: (f64, f64), count: usize) -> Result<TickSet>
```
✅️完成 · 生成对数轴刻度：`domain` 必须全正（`0 < min < max`），`count` 为目标条数（`2..=100`）。  候选都要求落在 `domain` 内，按以下顺序挑第一档合适的： 十进位 `10ⁿ`（条数在 `3..=count`）→ `1 / 2 / 5 × 10ⁿ`（`2..=count`）→ `1..9 × 10ⁿ`（`2..=count`）→ 十进位（`2..=count`）；十进位多于 `count` 时按等间隔抽取十进位； 都不合适时退回线性好看刻度并只留域内值，仍不足两条则取两端点。

```rust
format_tick(value: f64, decimals: usize) -> String
```
✅️完成 · 格式化一个刻度值：固定小数位，整数部分加千分位分隔。

## `l4_geom23_plot::axis`

文件：`src/01_axis/02_axis.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 2 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct AxisSpec
```
成员：`kind`, `domain`, `title`, `target_ticks`, `include_zero`, `categories`
✅️完成 · 轴声明：调用方对一根轴的描述（种类、数据域、标题、目标刻度数、分类标签）。

```rust
AxisSpec::new(kind: ScaleKind) -> Self
```
✅️完成 · 按比例尺种类起一份轴声明（自动数据域、无标题、目标 6 条刻度）。

```rust
AxisSpec::linear() -> Self
```
✅️完成 · 线性轴。

```rust
AxisSpec::log() -> Self
```
✅️完成 · 对数轴（数据域必须全正）。

```rust
AxisSpec::time() -> Self
```
✅️完成 · 时间轴（值为秒）。

```rust
AxisSpec::band() -> Self
```
✅️完成 · 分带轴（离散格子，值映射到带宽中心）。

```rust
AxisSpec::point() -> Self
```
✅️完成 · 点轴（离散取值映射到单点，带宽为 0）。

```rust
AxisSpec::domain(mut self, min: f64, max: f64) -> Self
```
✅️完成 · 指定数据域（不再自动求并）。

```rust
AxisSpec::title(mut self, text: impl Into<String>) -> Self
```
✅️完成 · 设轴标题。

```rust
AxisSpec::target_ticks(mut self, count: usize) -> Self
```
✅️完成 · 设目标刻度条数（`2..=100`）。

```rust
AxisSpec::include_zero(mut self, include: bool) -> Self
```
✅️完成 · 自动数据域是否包含 0（只对线性 / 时间轴生效）。

```rust
AxisSpec::categories(mut self, labels: Vec<String>) -> Self
```
✅️完成 · 设分带 / 点轴的分类标签（个数必须等于轴格子数）。

```rust
struct Axis
```
成员：`kind`, `domain`, `range`, `scale`, `ticks`, `title`
✅️完成 · 解析后的轴：种类、数据域、像素域、比例尺求值体、刻度与标题。

```rust
Axis::new( kind: ScaleKind, domain: (f64, f64), range: (f64, f64), target_ticks: usize, ) -> Result<Self>
```
✅️完成 · 直接建一根轴：`domain` 为数据域，`range` 为像素域，`target_ticks` 为目标刻度条数。  等价于 `AxisSpec::new(kind).domain(min, max).target_ticks(n)` 的 [`Axis::resolve`]。

```rust
Axis::resolve( spec: &AxisSpec, auto_domain: Option<(f64, f64)>, range: (f64, f64), ) -> Result<Self>
```
✅️完成 · 解析轴：按声明与自动数据域定下最终域、刻度与比例尺求值体。  - `spec.domain` 有值用指定域（`auto_domain` 忽略）；否则用 `auto_domain`，也为空报 `BadDomain`； - 自动域退化（`min == max`）时向两侧撑开：分带 / 点 ±0.5 格，对数乘除半个十进位，线性 / 时间加 ±10% 余量（0 加 ±1）； - 线性 / 时间：**自动域**对齐到刻度首尾端点（覆盖数据域）；**显式域保持原样**，刻度取域内、不越界 （步长取最接近目标条数的 `1/2/5 × 10ⁿ` 档，见 [`nice_ticks_within`]）； - 对数轴保留原域，刻度全在域内；分带 / 点轴按整数格子出刻度（`ceil(min)..=floor(max)`）， 分类标签个数必须与格子数一致。

```rust
Axis::map(&self, value: f64) -> f64
```
✅️完成 · 数据值 → 像素（一律走 `ScaleEvaluator` 的 `ScaleMap` 实现，本模块不重算）。

```rust
Axis::invert(&self, pixel: f64) -> f64
```
✅️完成 · 像素 → 数据值（`ScaleMap::invert` 的转发；鼠标读数 / 十字光标用）。  与 [`Axis::map`] 不同，这里不做夹取：绘图区外的像素会得到域外的数据值。

## `l4_geom23_plot::series`

文件：`src/02_series/01_series.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 4 / 函数 12 / 常量 2 / 再导出 0）

```rust
const DEFAULT_LINE_WIDTH: f64 = 2.0
```
✅️完成 · 默认线宽（折线 / 面积上边界，像素）。

```rust
const DEFAULT_POINT_RADIUS: f64 = 3.5
```
✅️完成 · 默认散点半径（像素）。

```rust
enum SeriesKind
```
成员：`Line`, `Step`, `Scatter`, `Bar`, `Area`
✅️完成 · 系列形状。

```rust
SeriesKind::label(&self) -> &'static str
```
✅️完成 · 中文名（写进图例与错误信息）。

```rust
SeriesKind::is_connected(&self) -> bool
```
✅️完成 · 是否按 X 顺序连成路径。

```rust
enum Marker
```
成员：`Circle`, `Square`, `Triangle`, `Diamond`
✅️完成 · 数据点标记形状（散点 / 折线 / 阶梯 / 面积系列可带；按系列序号做 [`Marker::cycle`] 循环）。

```rust
Marker::cycle(index: usize) -> Self
```
✅️完成 · 循环顺序：圆 → 方 → 三角 → 菱形（按序号取模）。

```rust
Marker::label(self) -> &'static str
```
✅️完成 · 中文名。

```rust
enum AxisSide
```
成员：`Left`, `Right`
✅️完成 · 系列挂在哪一根纵轴上（双纵轴图用；单纵轴图全是 [`AxisSide::Left`]）。

```rust
struct SeriesSpec
```
成员：`name`, `kind`, `x_field`, `y_field`, `axis`, `legend`, `color`, `line_width`, `point_radius`, `marker`
✅️完成 · 一条系列声明。

```rust
SeriesSpec::new( name: impl Into<String>, kind: SeriesKind, x_field: u32, y_field: u32, ) -> Result<Self>
```
✅️完成 · 起一条声明；X / Y 不能是同一列，名字去空白后不能为空。  默认：进图例、颜色跟主题调色板、线宽 [`DEFAULT_LINE_WIDTH`]、点半径 [`DEFAULT_POINT_RADIUS`]。

```rust
SeriesSpec::without_legend(mut self) -> Self
```
✅️完成 · 不进图例。

```rust
SeriesSpec::with_axis(mut self, axis: AxisSide) -> Self
```
✅️完成 · 指定系列挂哪根纵轴（双纵轴图用；右轴需配合 [`crate::Chart::build_dual`]）。

```rust
SeriesSpec::on_right_axis(mut self) -> Self
```
✅️完成 · 挂到右纵轴（等价于 `with_axis(AxisSide::Right)`）。

```rust
SeriesSpec::with_color(mut self, color: Color4) -> Self
```
✅️完成 · 指定系列颜色（不指定则用主题调色板按系列序号取色）。

```rust
SeriesSpec::with_line_width(mut self, width: f64) -> Self
```
✅️完成 · 设折线 / 面积上边界的线宽（像素）。

```rust
SeriesSpec::with_point_radius(mut self, radius: f64) -> Self
```
✅️完成 · 设散点半径（像素）。

```rust
SeriesSpec::with_marker(mut self, marker: Marker) -> Self
```
✅️完成 · 指定数据点标记形状（散点 / 折线 / 阶梯 / 面积系列生效）。

## `l4_geom23_plot::data`

文件：`src/02_series/02_data.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct SeriesData
```
✅️完成 · 一条系列的数据点集（数据空间坐标，`(x, y)` 成对，全部有限且至少一个点）。

```rust
SeriesData::new(points: Vec<Point2D>) -> Result<Self>
```
✅️完成 · 由点集建立；空点集或含非有限值（NaN / ±∞）拒绝。

```rust
SeriesData::from_xy(xs: &[f64], ys: &[f64]) -> Result<Self>
```
✅️完成 · 由 X、Y 两列等长切片建立。

```rust
SeriesData::from_table(table: &dyn DataTable, x_field: u32, y_field: u32) -> Result<Self>
```
✅️完成 · 从契约 `data_table` 的 `x_field` / `y_field` 两列读出点集（数值列：Float / Int / Time / Bool）。

```rust
SeriesData::points(&self) -> &[Point2D]
```
✅️完成 · 点集（数据空间）。

```rust
SeriesData::len(&self) -> usize
```
✅️完成 · 点数。

```rust
SeriesData::is_empty(&self) -> bool
```
✅️完成 · 是否没有点（合法的 [`SeriesData`] 至少一个点，故恒为 `false`；保留以配对 `len`）。

```rust
SeriesData::x_range(&self) -> (f64, f64)
```
✅️完成 · X 的 `(最小值, 最大值)`。

```rust
SeriesData::y_range(&self) -> (f64, f64)
```
✅️完成 · Y 的 `(最小值, 最大值)`。

```rust
struct SeriesBinding
```
成员：`spec`, `data`
✅️完成 · 系列绑定：一条声明（[`SeriesSpec`]）+ 它要画的数据（[`SeriesData`]）。

```rust
SeriesBinding::new(spec: SeriesSpec, data: SeriesData) -> Self
```
✅️完成 · 声明与数据直接配对。

```rust
SeriesBinding::from_table(spec: SeriesSpec, table: &dyn DataTable) -> Result<Self>
```
✅️完成 · 按声明的 `x_field` / `y_field` 从 `data_table` 取列，配成绑定。

## `l4_geom23_plot::chart`

文件：`src/03_chart/01_chart.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 3 / 函数 17 / 常量 0 / 再导出 0）

```rust
struct DataReadout
```
成员：`series_index`, `series_name`, `point_index`, `data`, `position`, `distance`
✅️完成 · 一次鼠标读数的命中结果：离指针最近的系列数据点。

```rust
struct Annotation
```
成员：`target`, `text_at`, `text`
✅️完成 · 数据标注：从文字位置画箭头指向数据点（坐标都是数据空间，按 X 轴与左纵轴映射）。  渲染为：文字 + 浅色底板（放在 `text_at` 处，`TextAnchor::Start` / 基线居中）+ 指向 `target` 的 细箭头（线段 + 实心三角箭头），见 [`Chart::annotate`]。

```rust
Annotation::new(target: Point2D, text_at: Point2D, text: impl Into<String>) -> Self
```
✅️完成 · 起一条标注：`target` 是箭头指向的数据点，`text_at` 是文字锚点（都是数据坐标）。

```rust
struct Chart
```
✅️完成 · 一张图表：画布选项 + 两条轴声明 + 至少一条「声明 + 数据」系列（可选右纵轴与数据标注）。

```rust
Chart::build( options: ChartOptions, x: AxisSpec, y: AxisSpec, series: Vec<SeriesBinding>, ) -> Result<Self>
```
✅️完成 · 装配一张图表：至少一条系列；校验选项、系列与轴，并试跑一次布局（不生成图元）。  系列按传入顺序绘制、按序号从主题调色板取色；柱系列在类目槽内按柱系列顺序并排。

```rust
Chart::build_dual( options: ChartOptions, x: AxisSpec, left: AxisSpec, right: AxisSpec, series: Vec<SeriesBinding>, ) -> Result<Self>
```
✅️完成 · 装配双纵轴图：`left` 是左纵轴、`right` 是右纵轴；系列用 [`SeriesSpec::on_right_axis`] 声明挂哪根轴（左右各至少一条；右轴的数据域只按右轴系列自动求并）。

```rust
Chart::annotate(mut self, annotation: Annotation) -> Self
```
✅️完成 · 追加一条数据标注（文字 + 指向数据点的箭头）；可链式追加多条。

```rust
Chart::from_table( options: ChartOptions, x: AxisSpec, y: AxisSpec, table: &dyn DataTable, specs: Vec<SeriesSpec>, ) -> Result<Self>
```
✅️完成 · 从契约 `data_table` 取列装配：每条系列按其声明的 `x_field` / `y_field` 读出点集。

```rust
Chart::render(&self) -> Result<ChartScene>
```
✅️完成 · 出图：返回像素坐标的图元描述（不栅格化；像素绘制归 `l4_geom23_2d`）。

```rust
Chart::render_sized(&self, width: f64, height: f64) -> Result<ChartScene>
```
✅️完成 · 按指定画布宽高重新布局出图（子图拼接 / 指定尺寸导出用；不修改图表自身的选项）。  宽高非法或格子排不下标题 / 图例 / 边距时返回 `BadLayout`。

```rust
Chart::to_svg(&self) -> Result<String>
```
✅️完成 · 导出为 SVG 文本（先 [`Chart::render`] 再序列化；矢量图，文字用 `<text>`，颜色写回 sRGB）。

```rust
Chart::read_at( &self, scene: &ChartScene, pointer: (f64, f64), tolerance: f64, ) -> Option<DataReadout>
```
✅️完成 · 鼠标读数：在 `tolerance` 像素内找离 `pointer` 最近的系列数据点（按 [`ChartScene::anchors`] 搜索）。  返回的 `data` 是该点在系列数据里的原始 `(x, y)`（与数据表一致），`position` 是它的像素锚点； 容差外、非有限指针 / 容差、或场景与图表不匹配时返回 `None`。

```rust
Chart::options(&self) -> &ChartOptions
```
✅️完成 · 画布与主题选项。

```rust
Chart::x_spec(&self) -> &AxisSpec
```
✅️完成 · 横轴声明。

```rust
Chart::y_spec(&self) -> &AxisSpec
```
✅️完成 · 纵轴声明（左纵轴 / 单纵轴）。

```rust
Chart::y_right_spec(&self) -> Option<&AxisSpec>
```
✅️完成 · 右纵轴声明（双纵轴图；单纵轴图为 `None`）。

```rust
Chart::annotations(&self) -> &[Annotation]
```
✅️完成 · 数据标注列表（按追加顺序）。

```rust
Chart::series(&self) -> &[SeriesBinding]
```
✅️完成 · 系列（声明 + 数据），按绘制顺序。

```rust
Chart::series_count(&self) -> usize
```
✅️完成 · 系列数。

```rust
Chart::legend_entries(&self) -> Vec<&str>
```
✅️完成 · 需要进图例的系列名（`options.legend == false` 时为空）。

## `l4_geom23_plot::scene`

文件：`src/03_chart/02_scene.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 4 / 常量 0 / 再导出 1）

```rust
pub use geom23_svg::write::{Stroke as LineStyle, TextAnchor, TextBaseline};
```
✅️完成 · 线样式、文本水平 / 垂直锚点直接复用 `geom23_svg::write` 的唯一写出模型（本层只改名再导出）。

```rust
enum Shape
```
成员：`Rect`, `Line`, `Polyline`, `Polygon`, `Circle`, `Text`
✅️完成 · 一个图元（画布像素坐标，Y 向下）。

```rust
struct DataAnchor
```
成员：`series_index`, `point_index`, `data`, `position`
✅️完成 · 一个数据点的像素锚点（鼠标读数 / 高亮用）：柱为柱顶（值端）中心、散点为圆心、折线 / 面积为顶点。

```rust
struct LegendEntry
```
成员：`series_index`, `name`, `color`, `swatch`
✅️完成 · 图例条目（含色块在画布上的位置）。

```rust
struct ChartScene
```
成员：`width`, `height`, `plot_area`, `x_axis`, `y_axis`, `y_right_axis`, `legend`, `anchors`, `shapes`
✅️完成 · 图表场景：一张图表出图后的完整描述（像素坐标，可直接交给绘制方或导出 SVG）。

```rust
ChartScene::shape_count(&self) -> usize
```
✅️完成 · 图元条数。

```rust
ChartScene::value_at(&self, pointer: (f64, f64)) -> Option<Point2D>
```
✅️完成 · 像素 → 数据值：指针落在绘图区内时返回 `(x, y)` 数据坐标（十字光标 / 连续读数用）； 绘图区外或非有限指针返回 `None`。精确到某个数据点用 [`crate::Chart::read_at`]。

```rust
ChartScene::translated(&self, dx: f64, dy: f64) -> Self
```
✅️完成 · 平移整张场景：画布尺寸不变，绘图区、轴像素域、图例色块、锚点与全部图元坐标加 `(dx, dy)`。  用于把多张子图拼到一张大画布上（见 [`crate::figure`]）；`dx` / `dy` 应为有限值。

```rust
ChartScene::to_svg(&self) -> String
```
✅️完成 · 导出为 SVG 文本（矢量图；`width × height` 像素视口，文字用 `<text>`，颜色写回 sRGB）。

## `l4_geom23_plot::figure`

文件：`src/04_figure/01_figure.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 3 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct FigureOptions
```
成员：`width`, `height`, `columns`, `gap`, `background`
✅️完成 · 多子图排版选项。

```rust
FigureOptions::new(width: f64, height: f64, columns: usize) -> Self
```
✅️完成 · 指定总宽高与每行列数：默认子图间距 16 像素、白色总背景。

```rust
FigureOptions::gap(mut self, gap: f64) -> Self
```
✅️完成 · 设子图间距（像素）。

```rust
FigureOptions::background(mut self, background: Color4) -> Self
```
✅️完成 · 设总背景色。

```rust
struct FigureScene
```
成员：`width`, `height`, `background`, `panels`, `shapes`
✅️完成 · 多子图场景：各子图 [`ChartScene`] 已平移到各自格子位置并合并成一张画布。

```rust
FigureScene::panel_count(&self) -> usize
```
✅️完成 · 子图数。

```rust
FigureScene::shape_count(&self) -> usize
```
✅️完成 · 图元条数。

```rust
FigureScene::to_svg(&self) -> String
```
✅️完成 · 导出为 SVG 文本（整张多子图，像素坐标与 `ChartScene::to_svg` 同口径）。

```rust
struct Figure
```
✅️完成 · 多子图排版入口（无状态；只用关联函数）。

```rust
Figure::grid(options: FigureOptions, charts: Vec<Chart>) -> Result<FigureScene>
```
✅️完成 · 把 `charts` 按每行 `options.columns` 个排成网格；最后一个不满的行从左排起，右侧留空。  错误：选项非法 / 无子图 / 格子被间距挤成非正宽高 → `BadLayout`；某个子图自己的布局出错原样上抛。

## `l4_geom23_plot::svg`

文件：`src/05_export/01_svg.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 1）

```rust
pub use geom23_svg::write::color_to_hex;
```
✅️完成

```rust
to_svg(width: f64, height: f64, shapes: &[Shape]) -> String
```
✅️完成 · 把图表图元写成 SVG 文本（经 `geom23_svg::write::to_svg`）。

