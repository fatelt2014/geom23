# l1_geom23_geom2d API

模块 16 个 / 函数 85 个 / 类型 11 个 / 常量 4 个 / 再导出 7 个；✅️完成 107 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_geom2d`](#l1_geom23_geom2d) | 6 | 6 | 0 | 0 | 0 | 1 | 5 |
| [`l1_geom23_geom2d::error`](#l1_geom23_geom2derror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_geom2d::vec2`](#l1_geom23_geom2dvec2) | 18 | 18 | 0 | 0 | 18 | 0 | 0 |
| [`l1_geom23_geom2d::fit`](#l1_geom23_geom2dfit) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_geom2d::path`](#l1_geom23_geom2dpath) | 22 | 22 | 0 | 2 | 20 | 0 | 0 |
| [`l1_geom23_geom2d::arc`](#l1_geom23_geom2darc) | 10 | 10 | 0 | 2 | 8 | 0 | 0 |
| [`l1_geom23_geom2d::spline`](#l1_geom23_geom2dspline) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_geom2d::bezier`](#l1_geom23_geom2dbezier) | 6 | 6 | 0 | 1 | 4 | 0 | 1 |
| [`l1_geom23_geom2d::basic`](#l1_geom23_geom2dbasic) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_geom2d::conic`](#l1_geom23_geom2dconic) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_geom2d::poly`](#l1_geom23_geom2dpoly) | 8 | 8 | 0 | 0 | 6 | 2 | 0 |
| [`l1_geom23_geom2d::arc_shape`](#l1_geom23_geom2darc_shape) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_geom2d::grid`](#l1_geom23_geom2dgrid) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_geom2d::handle`](#l1_geom23_geom2dhandle) | 8 | 8 | 0 | 2 | 5 | 1 | 0 |
| [`l1_geom23_geom2d::spatial`](#l1_geom23_geom2dspatial) | 10 | 10 | 0 | 2 | 8 | 0 | 0 |
| [`l1_geom23_geom2d::gradient`](#l1_geom23_geom2dgradient) | 4 | 4 | 0 | 0 | 3 | 0 | 1 |

## `l1_geom23_geom2d`

文件：`src/lib.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 1 / 再导出 5）

```rust
pub use arc::{Arc, Cubic};
```
✅️完成

```rust
pub use arc_shape::{chord_shape, donut, sector};
```
✅️完成

```rust
pub use error::{Geom2dError, Geom2dResult};
```
✅️完成

```rust
pub use gradient::{check_stops, normalize_stops, sample_stops, GradientStop};
```
✅️完成

```rust
pub use path::{Path, SubPath};
```
✅️完成

```rust
const KAPPA: f64 = 0.552_284_749_830_793_4
```
✅️完成 · 三次贝塞尔逼近四分之一圆的控制点系数：`4/3 · tan(π/8)`。  全仓只在这里定义一次（product 侧不再自留常量）。

## `l1_geom23_geom2d::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
type Geom2dResult<T> = std::result::Result<T, Geom2dError>
```
✅️完成 · 本库结果类型（对外独立命名，不占用 `Result`——`00_doc/00_契约.md` §10-14： `Result` 只在契约 `error` 定义一次，实现库不得 `pub type Result`）。

```rust
enum Geom2dError
```
成员：`Invalid`, `Unsupported`, `Upstream`
✅️完成 · 2D 几何内核错误。

## `l1_geom23_geom2d::vec2`

文件：`src/01_math/01_vec.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 0 / 函数 18 / 常量 0 / 再导出 0）

```rust
add(a: Point2D, b: Point2D) -> Point2D
```
✅️完成 · 加法。

```rust
sub(a: Point2D, b: Point2D) -> Point2D
```
✅️完成 · 减法（`a - b`）。

```rust
scale(p: Point2D, k: f64) -> Point2D
```
✅️完成 · 数乘。

```rust
mul(p: Point2D, k: Point2D) -> Point2D
```
✅️完成 · 分量乘。

```rust
lerp(a: Point2D, b: Point2D, t: f64) -> Point2D
```
✅️完成 · 线性插值：`t = 0` 得 `a`，`t = 1` 得 `b`。

```rust
mid(a: Point2D, b: Point2D) -> Point2D
```
✅️完成 · 中点。

```rust
dot(a: Point2D, b: Point2D) -> f64
```
✅️完成 · 点积。

```rust
cross(a: Point2D, b: Point2D) -> f64
```
✅️完成 · 叉积（z 分量）；符号给出转向。

```rust
length(p: Point2D) -> f64
```
✅️完成 · 长度。

```rust
distance(a: Point2D, b: Point2D) -> f64
```
✅️完成 · 距离。

```rust
normalize(p: Point2D) -> Option<Point2D>
```
✅️完成 · 单位化；零向量返回 `None`（不编造方向）。

```rust
perp(p: Point2D) -> Point2D
```
✅️完成 · 逆时针旋转 90°。

```rust
rotate_about(p: Point2D, center: Point2D, angle: f64) -> Point2D
```
✅️完成 · 绕 `center` 旋转 `angle`（**弧度**，Y 向下时正角为顺时针）。

```rust
polar(center: Point2D, radius: f64, angle: f64) -> Point2D
```
✅️完成 · 极坐标取点：`angle` **弧度**、`radius` 沿该方向。

```rust
rect_of(a: Point2D, b: Point2D) -> Rect2D
```
✅️完成 · 由两点做轴对齐盒（宽高非负）。

```rust
is_finite(p: Point2D) -> bool
```
✅️完成 · 点是否有限（NaN / 无穷都不收）。

```rust
union_rect(accumulated: Option<Rect2D>, rect: Rect2D) -> Rect2D
```
✅️完成 · 矩形并：转发 `geom23_math::vec2::union_rect`（矩形集合运算唯一真值，调用方不再手写 min/max）。

```rust
intersect_rect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D>
```
✅️完成 · 矩形交：转发 `geom23_math::vec2::intersect_rect`；不相交返回 `None`。

## `l1_geom23_geom2d::fit`

文件：`src/01_math/02_fit.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
fit_view(bounds: &Rect2D, viewport: Extent2D, padding: f64) -> AffineTransform
```
✅️完成 · 把 `bounds` 等比适配进 `viewport` 画幅（四周留 `padding` 像素，短边方向居中）。  - `padding` 取非负有限数（负数按 0，非有限按 0）； - 外接盒宽高为 0 时按 `1e-6` 兜底（不除零）； - 可用区域至少留 1 像素（`padding` 超过半幅时不至于出负缩放）。

## `l1_geom23_geom2d::path`

文件：`src/02_path/01_path.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 2 / 函数 20 / 常量 0 / 再导出 0）

```rust
struct SubPath
```
成员：`start`, `segments`, `closed`
✅️完成 · 一条子路径。

```rust
SubPath::new(start: Point2D) -> Self
```
✅️完成 · 空子路径。

```rust
SubPath::end(&self) -> Point2D
```
✅️完成 · 末点（没有段时就是起笔点）。

```rust
SubPath::points(&self) -> Vec<Point2D>
```
✅️完成 · 段序列里的全部点（含起笔点与控制点）——只用于「点是否有限」的校验； **不要拿它算包围盒**（控点包络会把曲线没走到的区域算进去），包围盒走 [`Path::bounds`]（转发 SDK 的导数零点口径）。

```rust
SubPath::transformed(&self, matrix: &AffineTransform) -> Self
```
✅️完成 · 逐点做仿射映射。

```rust
struct Path
```
成员：`subpaths`, `fill`
✅️完成 · 一条路径（若干子路径 + 填充规则）。

```rust
Path::new() -> Self
```
✅️完成 · 空路径（非零绕数）。

```rust
Path::with_fill(fill: FillRule) -> Self
```
✅️完成 · 指定填充规则的空路径（环形 / 自交图形用 `EvenOdd`）。

```rust
Path::move_to(&mut self, p: Point2D) -> &mut Self
```
✅️完成 · 起一条新子路径（`M`）。

```rust
Path::line_to(&mut self, p: Point2D) -> &mut Self
```
✅️完成 · 直线（`L`）；没有子路径时先以本点起笔。

```rust
Path::quad_to(&mut self, control: Point2D, p: Point2D) -> &mut Self
```
✅️完成 · 二次贝塞尔（`Q`）。

```rust
Path::cubic_to(&mut self, c1: Point2D, c2: Point2D, p: Point2D) -> &mut Self
```
✅️完成 · 三次贝塞尔（`C`）。

```rust
Path::close(&mut self) -> &mut Self
```
✅️完成 · 闭合当前子路径（`Z`）。

```rust
Path::current_point(&self) -> Option<Point2D>
```
✅️完成 · 当前笔位（没有子路径给 `None`）。

```rust
Path::is_empty(&self) -> bool
```
✅️完成 · 是否没有任何段。

```rust
Path::to_descs(&self, stroke: Option<StrokeStyle>) -> Result<Vec<PathDesc>>
```
✅️完成 · 出契约路径：一条子路径一个 [`PathDesc`]，共用同一个填充规则与描边。

```rust
Path::from_desc(desc: &PathDesc) -> Result<Self>
```
✅️完成 · 从契约路径还原：按「上一段终点 = 下一段起点」切回子路径。  契约 [`PathDesc`] 只有一条段序列，多环靠**坐标跳变**分隔（与 `geom23_scene2d::rings` 同一口径），所以这里也按跳变切：接不上就起新子路径， 环信息不丢。`closed` 是整条路径的属性，对所有切出的子路径生效。

```rust
Path::extend(&mut self, other: &Self) -> Result<&mut Self>
```
✅️完成 · 追加另一条路径的子路径；填充规则必须一致（不一致会改变绕数语义，直接报错）。

```rust
Path::translated(&self, dx: f64, dy: f64) -> Self
```
✅️完成 · 整体平移（平移矩阵取 `geom23_math::affine2d`，点映射转发契约 `AffineTransform::apply`）。

```rust
Path::bounds(&self) -> Option<Rect2D>
```
✅️完成 · 精确包围盒（端点 + 导数零点，不是控制点包络）；没有任何段给 `None`。  单段紧盒取 `geom23_math::curve`（`bezier_*_bounds_2d`），累加用 `vec2::union_rect`， 本库不重写极值与求根。

```rust
Path::transformed(&self, matrix: &AffineTransform) -> Self
```
✅️完成 · 整体仿射映射。

```rust
Path::from_commands(text: &str) -> Result<Self>
```
✅️完成 · 解析指令串 `M L Q C Z`（绝对坐标，空白或逗号分隔，支持指令内隐式重复）。

## `l1_geom23_geom2d::arc`

文件：`src/02_path/02_arc.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 2 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct Cubic
```
成员：`c1`, `c2`, `end`
✅️完成 · 一段三次贝塞尔（起点由路径自己带）。

```rust
struct Arc
```
成员：`center`, `rx`, `ry`, `rotation`, `start`, `sweep`
✅️完成 · 椭圆弧（中心参数化）。

```rust
Arc::circle(center: Point2D, radius: f64, start: f64, sweep: f64) -> Self
```
✅️完成 · 正圆的一段弧。

```rust
Arc::point_at(&self, angle: f64) -> Point2D
```
✅️完成 · 弧上 `angle` 处（相对起始角的绝对角）的点。

```rust
Arc::start_point(&self) -> Point2D
```
✅️完成 · 起始点。

```rust
Arc::end_point(&self) -> Point2D
```
✅️完成 · 终点。

```rust
Arc::cubics(&self) -> Result<Vec<Cubic>>
```
✅️完成 · 拆成若干不超过 90° 的三次贝塞尔段。

```rust
Arc::spans(&self) -> Result<Vec<(Point2D, Cubic)>>
```
✅️完成 · 拆成若干「每段起点 + 该段三次贝塞尔」：给需要绝对端点段（契约 `Segment::Cubic`）的 调用方用，免得下游自己再算一遍每段起点。

```rust
Arc::append_to(&self, path: &mut Path) -> Result<()>
```
✅️完成 · 把本弧接到路径上：先移到起点，再逐段落三次曲线。

```rust
Arc::to_path(&self) -> Result<Path>
```
✅️完成 · 单独成路径（不闭合）。

## `l1_geom23_geom2d::spline`

文件：`src/02_path/03_spline.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
catmull_rom(points: &[Point2D], closed: bool) -> Result<Path>
```
✅️完成 · Catmull-Rom 样条过所有控制点（插值型）。

```rust
b_spline(points: &[Point2D], closed: bool) -> Result<Path>
```
✅️完成 · 均匀三次 B 样条（逼近型，端点按重复控制点夹持）。

## `l1_geom23_geom2d::bezier`

文件：`src/02_path/04_bezier.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 1）

```rust
pub use geom23_math::curve::{bezier_cubic_2d as cubic_at, bezier_quad_2d as quad_at};
```
✅️完成

```rust
quad_to_cubic(p0: Point2D, c: Point2D, p1: Point2D) -> (Point2D, Point2D)
```
✅️完成 · 二次升三次：返回两个三次控制点（起点与终点不变）。  `c1 = p0 + 2/3·(c − p0)`、`c2 = p1 + 2/3·(c − p1)`；升阶不改变曲线本身。

```rust
type CubicPoints = (Point2D, Point2D, Point2D, Point2D)
```
✅️完成 · 一段三次贝塞尔的四个点 `(起点, 控制点1, 控制点2, 终点)`。

```rust
cubic_split( p0: Point2D, c1: Point2D, c2: Point2D, p3: Point2D, t: f64, ) -> (CubicPoints, CubicPoints)
```
✅️完成 · 在 `t` 处把三次贝塞尔拆成两段（de Casteljau），返回 `(左段, 右段)`。

```rust
flatten_cubic( p0: Point2D, c1: Point2D, c2: Point2D, p3: Point2D, steps: usize, ) -> Vec<Point2D>
```
✅️完成 · 按固定步数展平三次贝塞尔（含起点与终点，共 `steps + 1` 个点）。

```rust
flatten_quad(p0: Point2D, c: Point2D, p1: Point2D, steps: usize) -> Vec<Point2D>
```
✅️完成 · 按固定步数展平二次贝塞尔（含起点与终点，共 `steps + 1` 个点）。

## `l1_geom23_geom2d::basic`

文件：`src/03_shape/01_basic.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
point_path(at: Point2D, size: f64) -> Path
```
✅️完成 · 点画成方块的路径（中心在 `at`，边长为 `size`，`size <= 0` 按 1 处理）。

```rust
line_path(from: Point2D, to: Point2D) -> Path
```
✅️完成 · 直线路径（不闭合）。

```rust
rect_path(rect: Rect2D, corner: f64) -> Result<Path>
```
✅️完成 · 矩形路径；`corner > 0` 时出圆角矩形。

## `l1_geom23_geom2d::conic`

文件：`src/03_shape/02_conic.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
circle_path(center: Point2D, radius: f64) -> Result<Path>
```
✅️完成 · 圆路径（闭合）。

```rust
ellipse_path(center: Point2D, rx: f64, ry: f64) -> Result<Path>
```
✅️完成 · 椭圆路径（闭合）。

## `l1_geom23_geom2d::poly`

文件：`src/03_shape/03_poly.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 6 / 常量 2 / 再导出 0）

```rust
const STAR_INNER_RATIO: f64 = 0.381_966_011_250_105_1
```
✅️完成 · 正五角星的内外半径比：`cos 72° / cos 36° = 0.381966…`（五角星隔点连线的交点半径）。  五角星外半径乘本常数即内凹顶点半径，全仓只在这里定义一次。

```rust
const FIRST_VERTEX_UP: f64 = -std::f64::consts::FRAC_PI_2
```
✅️完成 · 正多边形 / 五角星的首顶点朝向：正上方（屏幕坐标 Y 向下，`−90°` 弧度）。

```rust
polygon_path(points: &[Point2D]) -> Result<Path>
```
✅️完成 · 多边形路径（闭合，至少 3 点）。

```rust
polyline_path(points: &[Point2D]) -> Result<Path>
```
✅️完成 · 折线路径（不闭合，至少 2 点）。

```rust
regular_polygon(center: Point2D, radius: f64, sides: usize, rotation: f64) -> Result<Path>
```
✅️完成 · 正多边形（闭合，顶点在半径圆上，`rotation` 为第一个顶点的角）。

```rust
star_path( center: Point2D, outer: f64, inner: f64, tips: usize, rotation: f64, ) -> Result<Path>
```
✅️完成 · 星形（闭合）：`tips` 个尖，尖与外角交替，外角 `rotation` 起。

```rust
rounded_polygon_path(points: &[Point2D], corner_radius: f64) -> Result<Path>
```
✅️完成 · 圆角多边形路径：`points` 按调用方给的顺序围成凸多边形，每个顶点用一段三次贝塞尔圆角 （圆弧与相邻直边相切；圆角半径过大时按各边长度统一收小，保证相邻圆弧不相碰）。  口径（与 `geom23_v2` 的 `roundedPolygonPath` 同一套，V3 迁移 `10_graphic_2d` 反推补齐）： 切点距离 `d = r / tan(θ/2)`，圆弧张角 `Δ = π − θ`，贝塞尔把手 `k = 4/3 · tan(Δ/4) · r`。

```rust
rounded_regular_polygon( center: Point2D, radius: f64, sides: usize, corner_radius: f64, rotation: f64, ) -> Result<Path>
```
✅️完成 · 圆角正多边形：顶点在半径 `radius` 的圆上，第一个顶点在 `rotation` 角 （正上方是 `-std::f64::consts::FRAC_PI_2`，弧度），顺时针依次连线； 各顶点按 `corner_radius` 倒圆（过大时自动收小，见 [`rounded_polygon_path`]）。

## `l1_geom23_geom2d::arc_shape`

文件：`src/03_shape/04_arc_shape.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
donut(center: Point2D, outer: f64, inner: f64) -> Result<Path>
```
✅️完成 · 环形（轴对齐）：外半径 `outer`、内半径 `inner`。

```rust
sector(center: Point2D, radius: f64, start: f64, sweep: f64) -> Result<Path>
```
✅️完成 · 扇形：圆心 → 起弧点 → 弧 → 闭合回圆心。

```rust
chord_shape(center: Point2D, radius: f64, start: f64, sweep: f64) -> Result<Path>
```
✅️完成 · 弓形：弦 + 弧封口（起点 → 弧 → 直线回起点）。

## `l1_geom23_geom2d::grid`

文件：`src/03_shape/05_grid.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
grid_path(area: Rect2D, step: f64) -> PathDesc
```
✅️完成 · 网格线路径：`area` 内对齐 `step` 整数倍的全部横竖线（空 / 非法参数给空路径）。  - `step` 必须是正的有限数；非正、非有限或 `area` 含非有限值时返回空 `PathDesc`（不猜、不 panic）； - 竖线 `x = k·step` 覆盖 `[area.y, area.y + area.height]`，横线 `y = k·step` 覆盖 `[area.x, area.x + area.width]`； - 输出 `closed = false`、`fill = NonZero`、`stroke = None`（描边样式由调用方挂）。

```rust
grid_path_in_view(view: &AffineTransform, step: f64, width: u32, height: u32) -> PathDesc
```
✅️完成 · 视图内可见网格：按 2D 仿射 `view`（设计稿 → 输出像素）把视口 `[0, width] × [0, height]` 反算回设计稿坐标，再调 [`grid_path`] 生成对齐 `step` 整数倍的整张网格。  视图口径与引擎无限画布一致：只看仿射的主缩放 `rows[0][0]` 与平移 `rows[3][0..2]`； 缩放为零 / 非有限或视图 / 步长非法时给空 `PathDesc`（不猜、不 panic）。

## `l1_geom23_geom2d::handle`

文件：`src/03_shape/06_handle.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 2 / 函数 5 / 常量 1 / 再导出 0）

```rust
const MIN_SCALE: f64 = 0.01
```
✅️完成 · 最小缩放比例：拖过对边 / 对角时把倍率钉在这，不把图形压成零或翻面。

```rust
enum Handle
```
成员：`Move`, `Nw`, `N`, `Ne`, `E`, `Se`, `S`, `Sw`, `W`
✅️完成 · 选中把手：8 个拉伸方向 + 框内移动。

```rust
Handle::is_resize(self) -> bool
```
✅️完成 · 是不是拉伸把手（8 个方向之一；`Move` 不算）。

```rust
struct Resize
```
成员：`sx`, `sy`, `anchor`
✅️完成 · 一次拉伸折算的结果：`p' = anchor + (p − anchor) · (sx, sy)`。

```rust
anchors(frame: Rect2D) -> [(Handle, Point2D); 8]
```
✅️完成 · 8 个拉伸把手的中心点（四角：NW / NE / SE / SW；四边：N / E / S / W）。

```rust
inside(frame: Rect2D, pointer: Point2D) -> bool
```
✅️完成 · 指针是否在包围框内（含边界）。

```rust
pick(frame: Rect2D, pointer: Point2D, radius: f64) -> Option<Handle>
```
✅️完成 · 拾取：先看 8 个把手（方形容差 `radius`），再看是不是在框内（`Handle::Move`）。

```rust
resize(handle: Handle, frame: Rect2D, press: Point2D, pointer: Point2D) -> Option<Resize>
```
✅️完成 · 把一次拖动折成缩放：`Move` 返回 `None`（由调用方按平移处理）；8 个拉伸把手绕对边 / 对角缩放。

## `l1_geom23_geom2d::spatial`

文件：`src/03_shape/07_spatial.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 2 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct SpatialGrid
```
✅️完成 · 均匀网格空间索引：`(cx, cy) -> 图形下标表`。

```rust
SpatialGrid::new(cell_size: f64) -> Self
```
✅️完成 · 新建网格（单元格边长，至少 1；非有限值按 32）。

```rust
SpatialGrid::insert(&mut self, index: usize, bounds: Rect2D)
```
✅️完成 · 插入一个图形：按包围盒覆盖的所有格子登记同一 `index`。

```rust
SpatialGrid::query(&self, rect: Rect2D) -> Vec<usize>
```
✅️完成 · 查询与 `rect` 相交的图形下标（去重、按插入顺序稳定升序）。

```rust
SpatialGrid::len(&self) -> usize
```
✅️完成 · 已插入图形数。

```rust
SpatialGrid::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
SpatialGrid::cell_size(&self) -> f64
```
✅️完成 · 单元格边长。

```rust
SpatialGrid::bounds(&self) -> Option<Rect2D>
```
✅️完成 · 全部已插入图形的并集包围盒。

```rust
SpatialGrid::clear(&mut self)
```
✅️完成 · 清空。

```rust
struct DrawBatch
```
成员：`layer`, `count`, `bounds`
✅️完成 · 一组连续同层图形的绘制批次。

## `l1_geom23_geom2d::gradient`

文件：`src/04_gradient/01_stops.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 1）

```rust
pub use geom23_math::color::GradientStop;
```
✅️完成 · 一个渐变档位（唯一类型在 `geom23_math::color::GradientStop`，本库只再导出）。

```rust
normalize_stops(stops: &mut [GradientStop]) -> Result<()>
```
✅️完成 · 档位整理：夹到 `0..=1`、按 `offset` 稳定升序、至少两档。

```rust
check_stops(stops: &[GradientStop]) -> Result<()>
```
✅️完成 · 档位自检：至少两档、每档颜色分量有限。

```rust
sample_stops(stops: &[GradientStop], t: f64) -> Result<Color4>
```
✅️完成 · 在归一化位置 `t` 取颜色：`t` 夹到 `0..=1`，落在档间按线性混色。

