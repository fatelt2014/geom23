# l2_geom23_scene2d API

模块 21 个 / 函数 180 个 / 类型 29 个 / 常量 9 个 / 再导出 0 个；✅️完成 218 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l2_geom23_scene2d::error`](#l2_geom23_scene2derror) | 3 | 3 | 0 | 2 | 1 | 0 | 0 |
| [`l2_geom23_scene2d::id`](#l2_geom23_scene2did) | 2 | 2 | 0 | 1 | 0 | 1 | 0 |
| [`l2_geom23_scene2d::transform`](#l2_geom23_scene2dtransform) | 11 | 11 | 0 | 0 | 11 | 0 | 0 |
| [`l2_geom23_scene2d::node`](#l2_geom23_scene2dnode) | 14 | 14 | 0 | 2 | 12 | 0 | 0 |
| [`l2_geom23_scene2d::scene`](#l2_geom23_scene2dscene) | 16 | 16 | 0 | 1 | 15 | 0 | 0 |
| [`l2_geom23_scene2d::stroke`](#l2_geom23_scene2dstroke) | 12 | 12 | 0 | 2 | 9 | 1 | 0 |
| [`l2_geom23_scene2d::boolean`](#l2_geom23_scene2dboolean) | 6 | 6 | 0 | 1 | 4 | 1 | 0 |
| [`l2_geom23_scene2d::simplify`](#l2_geom23_scene2dsimplify) | 14 | 14 | 0 | 0 | 13 | 1 | 0 |
| [`l2_geom23_scene2d::extent`](#l2_geom23_scene2dextent) | 6 | 6 | 0 | 0 | 6 | 0 | 0 |
| [`l2_geom23_scene2d::rings`](#l2_geom23_scene2drings) | 11 | 11 | 0 | 0 | 10 | 1 | 0 |
| [`l2_geom23_scene2d::raster`](#l2_geom23_scene2draster) | 7 | 7 | 0 | 1 | 3 | 3 | 0 |
| [`l2_geom23_scene2d::text_raster`](#l2_geom23_scene2dtext_raster) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l2_geom23_scene2d::glyph`](#l2_geom23_scene2dglyph) | 13 | 13 | 0 | 2 | 11 | 0 | 0 |
| [`l2_geom23_scene2d::paint`](#l2_geom23_scene2dpaint) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l2_geom23_scene2d::hit`](#l2_geom23_scene2dhit) | 3 | 3 | 0 | 0 | 2 | 1 | 0 |
| [`l2_geom23_scene2d::content`](#l2_geom23_scene2dcontent) | 22 | 22 | 0 | 7 | 15 | 0 | 0 |
| [`l2_geom23_scene2d::resources`](#l2_geom23_scene2dresources) | 25 | 25 | 0 | 2 | 23 | 0 | 0 |
| [`l2_geom23_scene2d::composite`](#l2_geom23_scene2dcomposite) | 15 | 15 | 0 | 1 | 14 | 0 | 0 |
| [`l2_geom23_scene2d::cache`](#l2_geom23_scene2dcache) | 13 | 13 | 0 | 2 | 11 | 0 | 0 |
| [`l2_geom23_scene2d::draw_list`](#l2_geom23_scene2ddraw_list) | 13 | 13 | 0 | 4 | 9 | 0 | 0 |
| [`l2_geom23_scene2d::export`](#l2_geom23_scene2dexport) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |

## `l2_geom23_scene2d::error`

文件：`src/00_base/01_error.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 2 / 函数 1 / 常量 0 / 再导出 0）

```rust
type Scene2dResult<T> = core::result::Result<T, SceneError>
```
✅️完成 · 本层结果别名（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

```rust
enum SceneError
```
成员：`Unsupported`, `MissingNode`, `RootOperation`, `Invalid`, `MissingResource`, `Lower`
✅️完成 · 本层错误。

```rust
SceneError::invalid(what: &'static str) -> Self
```
✅️完成 · 构造 [`SceneError::Invalid`]。

## `l2_geom23_scene2d::id`

文件：`src/01_node/01_id.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 0 / 常量 1 / 再导出 0）

```rust
struct NodeId(pub u32)
```
✅️完成 · 显示树里的一个节点号。

```rust
const ROOT: Self = Self(0)
```
✅️完成 · 场景根节点号；`Scene::new` 建出来的第一号恒为它。

## `l2_geom23_scene2d::transform`

文件：`src/01_node/02_transform.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 11 / 常量 0 / 再导出 0）

```rust
multiply(a: &AffineTransform, b: &AffineTransform) -> AffineTransform
```
✅️完成 · 矩阵乘法：先 `a` 后 `b`（行向量口径 `p · a · b`）；转发契约 `AffineTransform::multiply`。

```rust
apply(transform: &AffineTransform, point: Point2D) -> Point2D
```
✅️完成 · 平面点映射：`p' = (x, y, 0, 1) · M`；转发契约 `AffineTransform::apply`。

```rust
inverse(transform: &AffineTransform) -> Option<AffineTransform>
```
✅️完成 · 二维仿射求逆（`p = p' · M⁻¹`）；行列式接近 0 时返回 `None`。  转发契约 `AffineTransform::inverse`（同一口径：只解左上 2×2 子块 + 平移两格）， 额外把「非有限分量」判掉，免得 product 侧再各判一次。

```rust
translation(dx: f64, dy: f64) -> AffineTransform
```
✅️完成 · 平移矩阵；转发 `geom23_math::affine2d::translation`（矩阵构造的唯一真值在数学库）。

```rust
rotation(radians: f64) -> AffineTransform
```
✅️完成 · 旋转矩阵（弧度；2D 口径 Y 向下，正角在屏幕上视觉顺时针）。  转发 `geom23_math::affine2d::rotation`，本层不留第二份三角展开。

```rust
skewing(kx: f64, ky: f64) -> AffineTransform
```
✅️完成 · 错切矩阵：`kx` 是水平错切斜率（`x' = x + kx·y`），`ky` 是垂直错切斜率 （`y' = y + ky·x`）；转发 `geom23_math::affine2d::skewing`。

```rust
rotate_about(center: Point2D, radians: f64) -> AffineTransform
```
✅️完成 · 绕点旋转矩阵（弧度）：`绕 center 旋转 = 平移到原点 → 旋转 → 平移回来`。  组合顺序与数字口径和调用方手拼 `multiply(translation(-c), rotation, translation(c))` 完全一致。

```rust
scale_about(center: Point2D, sx: f64, sy: f64) -> AffineTransform
```
✅️完成 · 绕点缩放矩阵：`p' = center + (p − center) · (sx, sy)`。

```rust
scaling(sx: f64, sy: f64) -> AffineTransform
```
✅️完成 · 缩放矩阵；转发 `geom23_math::affine2d::scaling`。

```rust
transformed_bounds(rect: Rect2D, transform: &AffineTransform) -> Rect2D
```
✅️完成 · 轴对齐矩形经仿射后的轴对齐外接盒：四角分别 [`apply`] 后取 `min` / `max`。  用于把局部包围盒换算到世界 / 屏幕空间；旋转后包围盒会变大，这是外接盒的正常语义。

```rust
uniform_scale(transform: &AffineTransform) -> f64
```
✅️完成 · 2D 仿射的统一缩放因子：`sqrt(|det 2×2|)`（均匀缩放精确，非均匀是近似；退化矩阵返回 0）。  线宽换算到世界坐标、笔触与描边宽度缩放都用这一个出口，调用方不再自算行列式。

## `l2_geom23_scene2d::node`

文件：`src/01_node/03_node.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 2 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct LayerStyleRef(pub u64)
```
✅️完成 · 图层样式引用（样式本身的实现归 `geom23_image::style`，本层只存引用）。

```rust
LayerStyleRef::new(index: u64) -> Self
```
✅️完成 · 按序号建引用。

```rust
struct Node
```
成员：`parent`, `children`, `transform`, `opacity`, `visible`, `locked`, `blend`, `mask`, `clipping`, `content`, `style`
✅️完成 · 显示树节点。

```rust
Node::new(content: Content) -> Self
```
✅️完成 · 用内容建节点，其余取默认：单位变换、不透明、可见、不锁定、正常混合、无蒙版 / 剪贴 / 样式。

```rust
Node::group(pass_through: bool) -> Self
```
✅️完成 · 编组节点。

```rust
Node::with_transform(mut self, transform: AffineTransform) -> Self
```
✅️完成 · 改局部变换。

```rust
Node::with_opacity(mut self, opacity: f32) -> Self
```
✅️完成 · 改不透明度。

```rust
Node::with_visible(mut self, visible: bool) -> Self
```
✅️完成 · 改可见性。

```rust
Node::with_blend(mut self, blend: geom23_image::blend_mode::PixelBlendMode) -> Self
```
✅️完成 · 改混合模式。

```rust
Node::with_mask(mut self, mask: MaskRef) -> Self
```
✅️完成 · 挂蒙版。

```rust
Node::with_clipping(mut self, base: NodeId) -> Self
```
✅️完成 · 挂剪贴基底。

```rust
Node::with_style(mut self, style: LayerStyleRef) -> Self
```
✅️完成 · 挂图层样式。

```rust
Node::is_group(&self) -> bool
```
✅️完成 · 是否是编组（只有编组能挂子节点）。

```rust
Node::validate(&self) -> Result<()>
```
✅️完成 · 参数自检：不透明度在 0..=1，变换元素有限。

## `l2_geom23_scene2d::scene`

文件：`src/01_node/04_scene.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 1 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct Scene
```
✅️完成 · 一棵 2D 场景：一个根节点 + 节点表 + 修订号 + 每节点版本（`2d场景.md` §9「依赖版本」）。

```rust
Scene::new() -> Self
```
✅️完成 · 建一棵只有根编组的空场景。

```rust
Scene::root(&self) -> NodeId
```
✅️完成 · 根节点号。

```rust
Scene::node_count(&self) -> usize
```
✅️完成 · 节点数（含根）。

```rust
Scene::revision(&self) -> u64
```
✅️完成 · 修订号：任何结构 / 内容 / 参数变化都会 +1，缓存按它对版本。

```rust
Scene::touch(&mut self)
```
✅️完成 · 手动推进修订号（内容句柄内部变化时由调用方声明）。  会同时把所有节点的版本推进——「内容换了像素」这种事本层看不见， 只能由调用方声明「这棵树变了」，宁可多失效不要给错图。

```rust
Scene::version(&self, id: NodeId) -> u64
```
✅️完成 · 节点的依赖版本（`2d场景.md` §9）：本节点或其后代改动都会让它变，缓存按它对版本。

```rust
Scene::node(&self, id: NodeId) -> Result<&Node>
```
✅️完成 · 读节点。

```rust
Scene::node_mut(&mut self, id: NodeId) -> Result<&mut Node>
```
✅️完成 · 改节点（改完修订号 +1，本节点与祖先版本一起推进）。

```rust
Scene::children(&self, id: NodeId) -> Result<&[NodeId]>
```
✅️完成 · 读子节点（顺序即叠加顺序）。

```rust
Scene::insert(&mut self, parent: NodeId, mut node: Node) -> Result<NodeId>
```
✅️完成 · 往编组里挂一个节点，返回新节点号。

```rust
Scene::remove(&mut self, id: NodeId) -> Result<()>
```
✅️完成 · 删除节点及其整棵子树；根节点不能删。

```rust
Scene::reparent(&mut self, id: NodeId, new_parent: NodeId) -> Result<()>
```
✅️完成 · 换父节点（保持整棵子树）。不允许挂进自己的后代，也不允许移动根。

```rust
Scene::world_transform(&self, id: NodeId) -> Result<AffineTransform>
```
✅️完成 · 世界变换：本节点 → 根逐级相乘（§6，行向量口径 `p · M_本节点 · M_父 · … · M_根`）。  点先过自己的局部变换、再逐级过父变换（与 3D `world_transform` 同口径： `multiply(子, 父)` 即「先子后父」）。父在前会把子节点的旋转 / 缩放放到父空间里做， 只有纯平移时才看不出来。  变化只应影响本节点与后代（调用方按 [`Self::descendants`] 失效缓存）。

```rust
Scene::walk_preorder(&self, from: NodeId) -> Result<Vec<NodeId>>
```
✅️完成 · 先序遍历（自己在前，子按叠加顺序）。

```rust
Scene::descendants(&self, id: NodeId) -> Result<Vec<NodeId>>
```
✅️完成 · 所有后代（不含自己）。

## `l2_geom23_scene2d::stroke`

文件：`src/02_path/01_stroke.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 9 / 常量 1 / 再导出 0）

```rust
enum StrokeAlign
```
成员：`Inside`, `Center`, `Outside`
✅️完成 · 描边对齐方式（`2d场景.md` §7「描边选项」）。

```rust
struct StrokeOptions
```
成员：`style`, `align`, `dash`, `dash_offset`
✅️完成 · 一次描边的完整参数：契约线型 + 对齐 + 虚线段 + 虚线相位。

```rust
StrokeOptions::solid(width: f32) -> Self
```
✅️完成 · 居中实线描边（契约 `StrokeStyle` 没有 `Default`，这里显式给齐四项）。

```rust
StrokeOptions::with_align(mut self, align: StrokeAlign) -> Self
```
✅️完成 · 改对齐。

```rust
StrokeOptions::with_dash(mut self, dash: Vec<f32>) -> Self
```
✅️完成 · 改虚线。

```rust
StrokeOptions::with_dash_offset(mut self, dash_offset: f32) -> Self
```
✅️完成 · 改虚线相位（单位与坐标一致；按周期取模，负值等价左移）。

```rust
StrokeOptions::is_dashed(&self) -> bool
```
✅️完成 · 是否是虚线。

```rust
StrokeOptions::offset(&self) -> f32
```
✅️完成 · 一侧让出的宽度：内 / 外描边要整条宽，居中只让一半（§7「描边对齐」）。

```rust
StrokeOptions::dash_period(&self) -> f32
```
✅️完成 · 虚线一个循环的总长；实线返回 0。

```rust
StrokeOptions::validate(&self) -> Result<()>
```
✅️完成 · 参数自检：线宽、角限制、虚线段都不能为负或全零。

```rust
const STROKE_STEPS: usize = 16
```
✅️完成 · 曲线展平与圆弧采样的段数。

```rust
outline(path: &PathDesc, options: &StrokeOptions) -> Result<PathDesc>
```
✅️完成 · 描边转填充轮廓（§7「描边需要时转填充」）。  做法：先把路径展平成折线，再按「一侧偏移 + 连接 + 端点 + 虚线切段」生成带环 （闭合路径给外 / 内两条环，开放路径给一条绕过两端的环），最后输出 `NonZero` 多环路径。  三个已知边界，都写进返回值语义里而不静默降级： - 内 / 外描边只对闭合路径成立，开放路径返回 `Invalid`（Photoshop 同样要求闭合路径）； - 锐角内侧的自交不做布尔清理（会留少量重叠，`NonZero` 填充下影响很小）； - 圆弧按 [`STROKE_STEPS`] 采样，半径越大误差越大。

## `l2_geom23_scene2d::boolean`

文件：`src/02_path/02_boolean.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 4 / 常量 1 / 再导出 0）

```rust
const BOOLEAN_STEPS: usize = 24
```
✅️完成 · 布尔前展平曲线的采样段数（每条曲线段）。

```rust
enum BooleanOp
```
成员：`Union`, `Subtract`, `Intersect`, `Xor`, `Exclude`
✅️完成 · 布尔运算种类（§7）。

```rust
BooleanOp::tag(self) -> &'static str
```
✅️完成 · 标签，与文档表格同名。

```rust
BooleanOp::is_commutative(self) -> bool
```
✅️完成 · 是否可交换（并 / 交 / 异或与顺序无关，差与排除有关）。

```rust
combine(a: &PathDesc, b: &PathDesc, op: BooleanOp) -> Result<PathDesc>
```
✅️完成 · 对两条路径做布尔运算，返回一条多环路径（`NonZero` 填充）。

```rust
combine_paths(a: &[PathDesc], b: &[PathDesc], op: BooleanOp) -> Result<PathDesc>
```
✅️完成 · 对两个**路径集**做布尔运算，返回一条多环路径（`NonZero` 填充）。  「一个形状 = 若干 `PathDesc`」：调用方不必自己按环归属拼洞——本函数把每个形状的 全部 `PathDesc` 展平成环集，按该形状的填充规则统一判「实心边界 / 洞边界」（规则取形状内 第一条的 `fill`，同形状内混用填充规则显式 `Invalid`），再做平面多边形布尔。 于是「带洞图形做布尔」「多条子路径的图形做布尔」不再需要调用方先拆环。

## `l2_geom23_scene2d::simplify`

文件：`src/02_path/03_simplify.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 0 / 函数 13 / 常量 1 / 再导出 0）

```rust
const DEFAULT_STEPS: usize = 16
```
✅️完成 · 展平曲线时的默认采样段数（每段）。

```rust
segment_start(segment: &Segment) -> Point2D
```
✅️完成 · 取一个段的起点。

```rust
segment_end(segment: &Segment) -> Point2D
```
✅️完成 · 取一个段的终点。

```rust
segment_point(segment: &Segment, t: f64) -> Point2D
```
✅️完成 · 段在参数 `t ∈ [0,1]` 上的点。

```rust
flatten(path: &PathDesc, steps: usize) -> Vec<Point2D>
```
✅️完成 · 把路径展平成**首条环**的折线点序列（单环路径的便捷入口；多环用 [`rings`]）。

```rust
distance_to_segment(point: Point2D, a: Point2D, b: Point2D) -> f64
```
✅️完成 · 点到线段（`a`–`b`）的距离。

```rust
reduce(points: &[Point2D], tolerance: f64) -> Vec<Point2D>
```
✅️完成 · Ramer–Douglas–Peucker：保留首末点与偏离超阈值的点，用显式栈避免深递归。

```rust
reduce_ring(ring: &[Point2D], tolerance: f64, closed: bool) -> Vec<Point2D>
```
✅️完成 · 闭环的 RDP：把环首接到环尾，简化后再去掉重复尾点（接缝不再被拉直）。

```rust
chaikin(ring: &[Point2D]) -> Vec<Point2D>
```
✅️完成 · Chaikin 切角一轮：每条边按 3:1 切成两个新点。

```rust
simplify(path: &PathDesc, tolerance: f64) -> Result<PathDesc>
```
✅️完成 · 按误差阈值简化路径（多环各自简化）。

```rust
smooth(path: &PathDesc, iterations: usize) -> Result<PathDesc>
```
✅️完成 · 平滑路径：每个环跑 `iterations` 轮 Chaikin；`iterations = 0` 原样返回。

```rust
steps_or_one(steps: usize) -> usize
```
✅️完成 · 展平曲线时的采样步数是否合法（`0` 视为 1）。

```rust
distance(a: Point2D, b: Point2D) -> f64
```
✅️完成 · 两点距离。

```rust
is_degenerate(ring: &[Point2D]) -> bool
```
✅️完成 · 容差是否足够小而不会把整条环丢光。

## `l2_geom23_scene2d::extent`

文件：`src/02_path/04_extent.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 6 / 常量 0 / 再导出 0）

```rust
of_path(path: &PathDesc) -> Rect2D
```
✅️完成 · 一条路径的精确包围盒；空路径返回零矩形。

```rust
segment_bounds(segment: &Segment) -> Rect2D
```
✅️完成 · 单段紧包围盒（直线取两端点，曲线取 `geom23_math::curve` 的极值口径）。

```rust
quad_at(a: Point2D, c: Point2D, b: Point2D, t: f64) -> Point2D
```
✅️完成 · 二次贝塞尔在参数 `t` 处的点（转发 `geom23_math::curve::bezier_quad_2d`）。

```rust
cubic_at(a: Point2D, c1: Point2D, c2: Point2D, b: Point2D, t: f64) -> Point2D
```
✅️完成 · 三次贝塞尔在参数 `t` 处的点（转发 `geom23_math::curve::bezier_cubic_2d`）。

```rust
union(a: Option<Rect2D>, b: Rect2D) -> Rect2D
```
✅️完成 · 两个矩形的并（`None` 视为空）；转发 `geom23_math::vec2::union_rect`。

```rust
intersect(a: Rect2D, b: Rect2D) -> Option<Rect2D>
```
✅️完成 · 两个矩形的交；不相交返回 `None`；转发 `geom23_math::vec2::intersect_rect`。

## `l2_geom23_scene2d::rings`

文件：`src/02_path/05_rings.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 10 / 常量 1 / 再导出 0）

```rust
const EPSILON: f64 = 1e-7
```
✅️完成 · 判等容差（文档像素）。

```rust
nearly_equal(a: Point2D, b: Point2D) -> bool
```
✅️完成 · 两点是否重合（容差 [`EPSILON`]）。

```rust
rings_adaptive(path: &PathDesc, tolerance: f64) -> Vec<Vec<Point2D>>
```
✅️完成 · 按设备像素弦高容差把路径展平成闭合环（V2 `05_flatten` 同口径：de Casteljau 自适应细分）。  `tolerance` 是像素单位：曲线中点到弦的偏差 ≤ 容差就停止细分（V2 默认 `0.1px`）。 调用方应先把路径变换到像素坐标再调用，误差才与屏幕空间一致。

```rust
rings(path: &PathDesc, steps: usize) -> Vec<Vec<Point2D>>
```
✅️完成 · 把路径展平成闭合环；不足两点的碎片丢掉。

```rust
edges(rings: &[Vec<Point2D>]) -> Vec<(Point2D, Point2D)>
```
✅️完成 · 环的有向边（含环绕边）。

```rust
inside(point: Point2D, rings: &[Vec<Point2D>], rule: FillRule) -> bool
```
✅️完成 · 点是否在环集内（按填充规则）。

```rust
winding_number(point: Point2D, rings: &[Vec<Point2D>]) -> i32
```
✅️完成 · 非零绕数：从左到右穿过的边按方向累加（Y 向下，故向上穿过 +1、向下穿过 −1）。

```rust
from_rings( rings: &[Vec<Point2D>], closed: bool, fill: FillRule, stroke: Option<geom23_contracts::curve::StrokeStyle>, ) -> PathDesc
```
✅️完成 · 用环集重建成路径：环之间以坐标跳变分隔，`closed` 沿用入参。

```rust
signed_area(ring: &[Point2D]) -> f64
```
✅️完成 · 环面积（鞋带公式，带符号：Y 向下时顺时针为正）。

```rust
total_area(rings: &[Vec<Point2D>]) -> f64
```
✅️完成 · 无向面积总和（用来核对布尔结果的规模）。

```rust
normalize(rings: Vec<Vec<Point2D>>) -> Vec<Vec<Point2D>>
```
✅️完成 · 把每个环统一成正向（面积为正）。  布尔运算需要「所有环的内部都在边的同一侧」才能判断重合边归属； 代价是**作洞的反向环也会被翻正**——多环且带洞的路径做布尔暂按「每环都是实体区」处理， 与偶奇填充的洞语义不一致，这条限制写在布尔模块注释里。

## `l2_geom23_scene2d::raster`

文件：`src/02_path/06_raster.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 3 / 常量 3 / 再导出 0）

```rust
const FLATTEN_TOLERANCE_PX: f64 = 0.1
```
✅️完成 · 曲线自适应细分容差（设备像素，V2 `05_flatten` 同口径 `0.1px`）。

```rust
const FLATTEN_STEPS: usize = 16
```
✅️完成 · 兼容旧导出：固定段数口径已由 [`FLATTEN_TOLERANCE_PX`] 自适应细分替代。

```rust
const DEFAULT_SAMPLES: u32 = 4
```
✅️完成 · 每像素默认超采样档位（`4` = 每像素 16 个采样点）。

```rust
struct StyledPath
```
成员：`path`, `color`
✅️完成 · 一次光栅化里的一个同色形状（路径 + 颜色，填充规则取路径自己的 `fill`）。  文字层就是这样进来的：一个字形的每条轮廓一个 [`StyledPath`]，彼此按「后压前」叠加 （同色叠加只抬 alpha，不会出洞，见 [`crate::text_raster`]）。

```rust
StyledPath::new(path: PathDesc, color: Color4) -> Self
```
✅️完成 · 建一个同色形状。

```rust
rasterize_paths( paths: &[StyledPath], size: Extent2D, transform: &AffineTransform, samples: u32, ) -> Result<ImageBuffer>
```
✅️完成 · 把一串同色形状按顺序光栅化到一块 `size` 的缓冲。  与 [`rasterize`] 同样的超采样口径；形状之间按「源覆盖目标」合成， 每个像素最后反预乘回线性非预乘 RGBA。

```rust
rasterize( path: &PathDesc, fill: Fill, stroke: Option<&StrokeOptions>, stroke_color: Option<Color4>, size: Extent2D, transform: &AffineTransform, samples: u32, ) -> Result<ImageBuffer>
```
✅️完成 · 把矢量内容（填充 + 可选描边）光栅化到一块 `size` 的缓冲。  `transform` 是「路径坐标 → 像素坐标」的仿射（含节点世界变换与区域原点平移）， 奇异矩阵直接报错（画不出来比画错好）。 填充色取 `fill`，描边色取 `stroke_color`（`None` 时沿用填充色）；两者都没有时，描边也无线可画，结果全透明。

## `l2_geom23_scene2d::text_raster`

文件：`src/02_path/07_text.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
text_paths(layout: &Layout, fonts: &FontStore) -> Result<Vec<PathDesc>>
```
✅️完成 · 把一份排版结果里的所有字形轮廓取出来，落在文字块坐标。  行内段的原点已经是「本段起点的基线位置」，逐字形再加上推进量与 `offset`。

```rust
text_extent( layout: &Layout, fonts: &FontStore, ) -> Result<Option<geom23_contracts::base::Rect2D>>
```
✅️完成 · 排版结果的像素包围盒（文字块坐标，Y 向下）；没有字形时返回 `None`。  供绘制列表与导出收紧区域用，不算像素。

```rust
rasterize_text( layout: &Layout, fonts: &FontStore, color: Color4, size: Extent2D, transform: &AffineTransform, samples: u32, ) -> Result<ImageBuffer>
```
✅️完成 · 文字层出像素：取轮廓 → 上色 → 光栅化。

## `l2_geom23_scene2d::glyph`

文件：`src/02_path/08_glyph.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 2 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct GlyphBitmap
```
成员：`advance`, `width`, `height`, `offset_x`, `offset_y`, `coverage`
✅️完成 · 一个字的覆盖率位图（图集里一项）。

```rust
GlyphBitmap::is_empty(&self) -> bool
```
✅️完成 · 是否为空位图（空白字 / 轮廓失败）。

```rust
struct GlyphAtlas
```
✅️完成 · 字形图集：一份字体 + 一档字号 + 一档超采样，按字形编号缓存覆盖率位图。

```rust
GlyphAtlas::new(font: FontData, size: f64, samples: u32) -> Self
```
✅️完成 · 建图集：字号非正 / 非有限时按 12 pt 兜底，采样档位至少 1。  `ascent_px` = 向上取整到整像素的 ascent（位图里基线的 y），`descent_px` = 向下取整的 descent。

```rust
GlyphAtlas::font(&self) -> &FontData
```
✅️完成 · 字体字节。

```rust
GlyphAtlas::size(&self) -> f64
```
✅️完成 · 字号（pt）。

```rust
GlyphAtlas::ascent_px(&self) -> f32
```
✅️完成 · 基线之上的整像素高度（位图里基线的 y）。

```rust
GlyphAtlas::descent_px(&self) -> f32
```
✅️完成 · 基线之下的整像素深度。

```rust
GlyphAtlas::glyph(&mut self, glyph_id: u32) -> &GlyphBitmap
```
✅️完成 · 取某字形的位图；缓存里没有就现建（轮廓 → 一条 NonZero 路径 → 覆盖率位图）。

```rust
GlyphAtlas::draw_glyph( &mut self, target: &mut ImageBuffer, glyph_id: u32, pen_x: f32, baseline: f32, color: Color4, clip: Option<Rect2D>, ) -> bool
```
✅️完成 · 把某字形按覆盖率混到 `target`（非预乘源压目标）：位图左上角对齐 `(pen_x + offset_x, baseline + offset_y)`，只改 `clip` 内的像素（`None` = 整幅）。  返回是否真的写入了至少一个像素（空位图 / 完全落在裁剪区外 / `alpha <= 0` 为 `false`）。

```rust
GlyphAtlas::draw_glyph_opaque( &mut self, target: &mut ImageBuffer, glyph_id: u32, pen_x: f32, baseline: f32, color: Color4, clip: Option<Rect2D>, ) -> bool
```
✅️完成 · 把字形按覆盖率混到**不透明**目标（目标 alpha 恒为 1）。  与 [`GlyphAtlas::draw_glyph`] 的像素公式相同，但省去每像素的 alpha 除法、越界检查和 目标 alpha 回算；面板 / UI 画布先铺不透明底色，文字落笔时满足该前提。

```rust
GlyphAtlas::draw_line( &mut self, target: &mut ImageBuffer, line: &Line, origin_x: f64, baseline: f64, color: Color4, clip: Option<Rect2D>, ) -> bool
```
✅️完成 · 把 `geom23_text` 排好的一行（[`Line`] 的各 run / 字形）按基线混到 `target`： 行原点 `(origin_x, baseline)` 加上每个 run / 字形的偏移与推进量，逐字转调 [`draw_glyph`](Self::draw_glyph)。  一行内 `run.origin` / 字形 `offset` 与 `advance` 全在此处统一累加，调用方（UI 表面、性能面板等） 不再各自复制「行 → run → 字形」循环；返回该行是否至少写入了一个像素。

```rust
GlyphAtlas::draw_line_opaque( &mut self, target: &mut ImageBuffer, line: &Line, origin_x: f64, baseline: f64, color: Color4, clip: Option<Rect2D>, ) -> bool
```
✅️完成 · 同 [`GlyphAtlas::draw_line`]，但目标画布的 alpha 已为 1（面板 / UI 不透明底色）。

## `l2_geom23_scene2d::paint`

文件：`src/02_path/09_paint.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
fill_path( target: &mut ImageBuffer, path: &PathDesc, fill: Color4, samples: u32, ) -> Result<()>
```
✅️完成 · 抗锯齿填一条闭合路径到 `target`（`fill` 为线性未预乘 RGBA，`samples` 为每像素子采样数）。  - 只填充：`path.stroke` 会被忽略（描边走显示树 / 光栅化的既有口径）； - 按 [`crate::extent::of_path`] 的包围盒外扩 1 px 建小缓冲，坐标平移进去再光栅化贴回； - 包围盒为空（退化路径）或目标为空直接返回 `Ok(())`；包围盒非法 / 栅格化 / 贴回失败上抛错误。

## `l2_geom23_scene2d::hit`

文件：`src/02_path/10_hit.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 1 / 再导出 0）

```rust
const HIT_STEPS: usize = 12
```
✅️完成 · 命中测试时每段贝塞尔的展平采样段数。

```rust
hit_surface(path: &PathDesc, point: Point2D, stroke_reach: f64, filled: bool) -> bool
```
✅️完成 · 指针是否命中路径表面：描边带 ∪（闭合路径且 `filled` 时）内部。  - `stroke_reach` 是命中半宽（通常 = 描边半宽 + 容差，负值按 0 处理）； - 开放路径只按描边带判定；闭合路径先判描边带，再判非零绕数内部； - 空路径恒为 `false`。

```rust
hit_interior(path: &PathDesc, point: Point2D) -> bool
```
✅️完成 · 指针是否在路径任一闭合子路径内部（不看是否填充，也不看描边宽度）。

## `l2_geom23_scene2d::content`

文件：`src/03_content/01_content.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 7 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct PixelSource
```
✅️完成 · 像素内容的来源：图像层交给本层的一块已解好的缓冲（行主序、线性、非预乘）。

```rust
PixelSource::new(buffer: ImageBuffer) -> Self
```
✅️完成 · 用一块像素缓冲建来源。

```rust
PixelSource::shared(buffer: Arc<ImageBuffer>) -> Self
```
✅️完成 · 复用已有缓冲（多节点共享同一份像素时省一次拷贝）。

```rust
PixelSource::buffer(&self) -> &ImageBuffer
```
✅️完成 · 读缓冲。

```rust
PixelSource::handle(&self) -> Arc<ImageBuffer>
```
✅️完成 · 共享句柄（缓存与绘制列表都用引用计数传递，不拷像素）。

```rust
struct PathRef
```
✅️完成 · 矢量内容的路径来源（`PathDesc` 由 svg / 用户侧构造后交进来）。

```rust
PathRef::new(path: PathDesc) -> Self
```
✅️完成 · 用一条路径建来源。

```rust
PathRef::path(&self) -> &PathDesc
```
✅️完成 · 读路径。

```rust
PathRef::handle(&self) -> Arc<PathDesc>
```
✅️完成 · 共享句柄。

```rust
struct TextLayoutRef
```
✅️完成 · 文字内容的排版结果（排版本身归 `geom23_text`，本层只要结果）。

```rust
TextLayoutRef::new(layout: Layout) -> Self
```
✅️完成 · 用一份排版结果建来源。

```rust
TextLayoutRef::layout(&self) -> &Layout
```
✅️完成 · 读排版结果。

```rust
TextLayoutRef::handle(&self) -> Arc<Layout>
```
✅️完成 · 共享句柄。

```rust
struct SceneRef
```
成员：`root`
✅️完成 · 智能对象引用的嵌套场景根。

```rust
enum AdjustmentKind
```
成员：`Curves`, `Levels`, `HueSaturation`, `Threshold`, `ColorBalance`, `BlackAndWhite`, `GradientMap`
✅️完成 · 调整图层的种类（像素运算归 `geom23_image::adjust`）。

```rust
enum Fill
```
成员：`None`, `Color`
✅️完成 · 填充方式。  交接提醒：契约层没有 `paint` 契约（渐变 / 图案无统一类型），本期只留纯色； 需要渐变时先补 `l0_geom23_contracts` 的 paint 模块，或复用 `geom23_svg::paint`。

```rust
enum Content
```
成员：`Pixels`, `Vector`, `Text`, `Group`, `SmartObject`, `Adjustment`
✅️完成 · 图层内容（§5 `Content`）。

```rust
Content::tag(&self) -> &'static str
```
✅️完成 · 种类标签，用于分派与性能面板记账（对齐契约 `LayerContent::tag`）。

```rust
Content::is_group(&self) -> bool
```
✅️完成 · 是否是编组（只有子节点、没有自身像素）。

```rust
Content::filled(path: PathRef, color: Color4) -> Self
```
✅️完成 · 矢量层：只填充（不描边）。

```rust
Content::stroked(path: PathRef, stroke: StrokeOptions, color: Color4) -> Self
```
✅️完成 · 矢量层：只描边（不填充，描边色单独给）。

```rust
Content::filled_stroked( path: PathRef, fill: Color4, stroke: StrokeOptions, stroke_color: Option<Color4>, ) -> Self
```
✅️完成 · 矢量层：填充 + 描边；`stroke_color == None` 时描边与填充同色。

## `l2_geom23_scene2d::resources`

文件：`src/03_content/02_resources.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 2 / 函数 23 / 常量 0 / 再导出 0）

```rust
enum AdjustmentParams
```
成员：`Curves`, `Levels`, `HueSaturation`, `Threshold`, `ColorBalance`, `BlackAndWhite`, `GradientMap`
✅️完成 · 调整图层的参数（`2d场景.md` §5 `Content::Adjustment` 的具体参数）。  种类由节点的 [`AdjustmentKind`] 决定，参数在这里；两者不一致时按种类报错， 免得「曲线参数套到色阶上」这种错配被悄悄画出来。

```rust
AdjustmentParams::kind(&self) -> AdjustmentKind
```
✅️完成 · 该参数对应的种类。

```rust
AdjustmentParams::apply(&self, buffer: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 对一块缓冲就地求值（alpha 由 `image::adjust` 自己保证不动）。

```rust
struct SceneResources
```
✅️完成 · 组合期的资源表：蒙版、图层样式、调整参数、文字层要的字体与颜色。

```rust
SceneResources::new() -> Self
```
✅️完成 · 空资源表。

```rust
SceneResources::insert_mask(&mut self, reference: MaskRef, mask: LayerMask)
```
✅️完成 · 放一块蒙版。

```rust
SceneResources::insert_style(&mut self, reference: LayerStyleRef, effects: Vec<LayerEffect>)
```
✅️完成 · 放一份图层样式（列表顺序即叠加顺序）。

```rust
SceneResources::insert_adjustment(&mut self, node: NodeId, params: AdjustmentParams)
```
✅️完成 · 放一份调整参数（按节点号，一个节点一份）。

```rust
SceneResources::set_fonts(&mut self, fonts: Arc<FontStore>)
```
✅️完成 · 放字体仓库（文字层取字形轮廓要用；多节点共享一份）。

```rust
SceneResources::insert_text_color(&mut self, node: NodeId, color: Color4)
```
✅️完成 · 放文字层颜色（一层一种纯色；契约无 `paint`，见 `lib.rs` 交接提醒第 2 条）。

```rust
SceneResources::fonts(&self) -> Option<&FontStore>
```
✅️完成 · 查字体仓库。

```rust
SceneResources::text_color(&self, node: NodeId) -> Option<Color4>
```
✅️完成 · 查文字层颜色。

```rust
SceneResources::require_fonts(&self) -> Result<&FontStore>
```
✅️完成 · 必需字体仓库：缺了报错（不画空白）。

```rust
SceneResources::require_text_color(&self, node: NodeId) -> Result<Color4>
```
✅️完成 · 必需文字层颜色：缺了报错（不猜黑白）。

```rust
SceneResources::mask(&self, reference: MaskRef) -> Option<&LayerMask>
```
✅️完成 · 查蒙版。

```rust
SceneResources::style(&self, reference: LayerStyleRef) -> Option<&[LayerEffect]>
```
✅️完成 · 查样式。

```rust
SceneResources::adjustment(&self, node: NodeId) -> Option<&AdjustmentParams>
```
✅️完成 · 查调整参数。

```rust
SceneResources::require_mask(&self, reference: MaskRef) -> Result<&LayerMask>
```
✅️完成 · 必需蒙版：缺了报错（不当作「无蒙版」）。

```rust
SceneResources::require_style(&self, reference: LayerStyleRef) -> Result<&[LayerEffect]>
```
✅️完成 · 必需样式：缺了报错。

```rust
SceneResources::require_adjustment( &self, node: NodeId, kind: AdjustmentKind, ) -> Result<&AdjustmentParams>
```
✅️完成 · 必需调整参数：缺了或种类对不上都报错。

```rust
SceneResources::mask_count(&self) -> usize
```
✅️完成 · 蒙版数量。

```rust
SceneResources::style_count(&self) -> usize
```
✅️完成 · 样式数量。

```rust
SceneResources::adjustment_count(&self) -> usize
```
✅️完成 · 调整参数数量。

```rust
SceneResources::text_color_count(&self) -> usize
```
✅️完成 · 文字层颜色数量。

```rust
SceneResources::has_fonts(&self) -> bool
```
✅️完成 · 是否已有字体仓库。

## `l2_geom23_scene2d::composite`

文件：`src/04_composite/01_composite.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 14 / 常量 0 / 再导出 0）

```rust
struct CompositeOptions
```
成员：`size`, `background`, `region`, `samples`
✅️完成 · 组合参数：画板尺寸 + 背景色 + 可选区域 + 超采样档位。

```rust
CompositeOptions::new(width: u32, height: u32) -> Self
```
✅️完成 · 指定尺寸，背景全透明、整幅、默认超采样。

```rust
CompositeOptions::with_background(mut self, background: Color4) -> Self
```
✅️完成 · 改背景色。

```rust
CompositeOptions::with_region(mut self, region: Rect2D) -> Self
```
✅️完成 · 只组合某块区域。

```rust
CompositeOptions::with_samples(mut self, samples: u32) -> Self
```
✅️完成 · 改超采样档位。

```rust
CompositeOptions::output_size(&self) -> Result<Extent2D>
```
✅️完成 · 实际输出的像素尺寸：区域内为区域取整尺寸，整幅为画板尺寸。

```rust
composite(scene: &Scene, options: &CompositeOptions) -> Result<ImageBuffer>
```
✅️完成 · 把整棵场景组合成一块像素缓冲（线性、`f32`、非预乘、RGBA）。  根节点当画板用：直接把子节点叠到画板，不额外做一次「整组隔离再叠」——那次多余的 叠加在 `alpha < 1` 时会按 [`geom23_image::blend`] 的直通公式再衰减一次颜色 （见 `lib.rs` 交接提醒第 8 条）。根的 `opacity` / `blend` 因此不参与，根的 `visible` 仍然生效。

```rust
composite_with( scene: &Scene, options: &CompositeOptions, resources: Option<&SceneResources>, ) -> Result<ImageBuffer>
```
✅️完成 · 带资源表（蒙版 / 样式 / 调整参数）的组合，见 [`SceneResources`]。

```rust
composite_node(scene: &Scene, id: NodeId, dst: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 组合一个节点及其子树，结果直接叠进 `dst`（`dst` 当前内容即 backdrop）。

```rust
composite_node_with( scene: &Scene, id: NodeId, dst: &mut ImageBuffer, resources: Option<&SceneResources>, ) -> Result<()>
```
✅️完成 · 带资源表（蒙版 / 样式 / 调整参数）的单节点组合。

```rust
composite_node_into_with_options( scene: &Scene, id: NodeId, dst: &mut ImageBuffer, options: &CompositeOptions, resources: Option<&SceneResources>, ) -> Result<()>
```
✅️完成 · 用显式合成参数把单个节点及其子树叠进调用方画布。  与 [`composite_cached_into`] 的区别是不经过隔离组缓存；调用方可以先复制静态底图， 再只重绘当前帧真正变化的动态叶子，减少每帧的全树遍历、组缓冲分配与背景重写。

```rust
composite_cached( scene: &Scene, options: &CompositeOptions, resources: Option<&SceneResources>, cache: &mut CompositionCache, ) -> Result<ImageBuffer>
```
✅️完成 · 用缓存组合整棵场景：每个隔离组的结果按「节点版本 + 输出尺寸」缓存， 只改一层时其余组直接命中（`2d场景.md` §9 / §15 第 3 条）。

```rust
composite_cached_into( scene: &Scene, options: &CompositeOptions, resources: Option<&SceneResources>, cache: &mut CompositionCache, canvas: &mut ImageBuffer, ) -> Result<()>
```
✅️完成 · 用缓存把整棵场景组合进调用方给的 `canvas`（跨帧复用同一块缓冲：省掉每帧新分配 + 清零）。  `canvas` 必须是 `options.output_size()` 大小的线性 RGBA `f32` 缓冲；背景整幅重写（上一帧的 内容不会残留），其余语义与 [`composite_cached`] 完全一致。

```rust
place_pixels( source: &Arc<ImageBuffer>, content_to_buffer: &AffineTransform, output: Extent2D, ) -> Result<ImageBuffer>
```
✅️完成 · 第 1 步的像素子步：把源像素按 `content_to_buffer` 重采样到输出缓冲尺寸。  反向映射 + 双线性 + 边界外取透明（不是夹边）：夹边会把图层外的颜色拖出去。

```rust
blank(size: Extent2D, background: Color4) -> ImageBuffer
```
✅️完成 · 建一块指定背景的线性 RGBA `f32` 画板（`ImageDesc::new` 默认线性、非预乘）。  全透明背景直接走 `ImageBuffer::new`（零初始化，未写到的页不落盘）；其余背景按像素填充。

## `l2_geom23_scene2d::cache`

文件：`src/05_cache/01_cache.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 2 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct CacheStats
```
成员：`hits`, `misses`
✅️完成 · 命中统计，供验收「只改一层其余缓存全复用」用（`2d场景.md` §15 第 3 条）。

```rust
CacheStats::hit_rate(&self) -> f64
```
✅️完成 · 命中率；没有查询时按 0。

```rust
struct CompositionCache
```
✅️完成 · 按节点缓存组合结果。

```rust
CompositionCache::new(capacity: usize) -> Self
```
✅️完成 · 建缓存；`capacity` 为 0 表示不缓存（全部走重算）。

```rust
CompositionCache::capacity(&self) -> usize
```
✅️完成 · 容量。

```rust
CompositionCache::len(&self) -> usize
```
✅️完成 · 当前条目数。

```rust
CompositionCache::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
CompositionCache::stats(&self) -> CacheStats
```
✅️完成 · 命中统计。

```rust
CompositionCache::reset_stats(&mut self)
```
✅️完成 · 清统计（不动缓存内容，用于分段验收）。

```rust
CompositionCache::get( &mut self, node: NodeId, generation: u64, size: Extent2D, ) -> Option<Arc<ImageBuffer>>
```
✅️完成 · 取缓存：节点 + 版本 + 输出尺寸三者一致才命中；否则记一次未命中 （旧条目留到下次写入时被替换，或由调用方 [`Self::invalidate`] 显式清掉）。

```rust
CompositionCache::insert( &mut self, node: NodeId, generation: u64, size: Extent2D, buffer: ImageBuffer, ) -> Arc<ImageBuffer>
```
✅️完成 · 写入缓存；超过容量淘汰最久未用的条目。返回共享句柄，便于调用方直接用。

```rust
CompositionCache::invalidate(&mut self, node: NodeId)
```
✅️完成 · 显式失效某个节点的所有版本（节点被删或内容整体换掉时用）。

```rust
CompositionCache::clear(&mut self)
```
✅️完成 · 清空。

## `l2_geom23_scene2d::draw_list`

文件：`src/06_output/01_draw_list.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 4 / 函数 9 / 常量 0 / 再导出 0）

```rust
enum DrawSource
```
成员：`Pixels`, `Path`
✅️完成 · 绘制项的来源。

```rust
DrawSource::tag(&self) -> &'static str
```
✅️完成 · 种类标签（性能面板与 step_log 记账用）。

```rust
struct DrawItem
```
成员：`transform`, `source`, `opacity`, `clip`
✅️完成 · 一个绘制项。

```rust
struct DrawList
```
成员：`items`, `bounds`
✅️完成 · 绘制列表。

```rust
DrawList::len(&self) -> usize
```
✅️完成 · 项数。

```rust
DrawList::is_empty(&self) -> bool
```
✅️完成 · 是否没有可画内容。

```rust
struct DrawListOptions<'a>
```
成员：`plate`, `region`, `resources`, `samples`
✅️完成 · 绘制列表参数。

```rust
DrawListOptions::new(width: u32, height: u32) -> Self
```
✅️完成 · 指定画板尺寸，整幅、无资源、默认超采样。

```rust
DrawListOptions::with_region(mut self, region: Rect2D) -> Self
```
✅️完成 · 只下发某块区域。

```rust
DrawListOptions::with_resources(mut self, resources: &'a SceneResources) -> Self
```
✅️完成 · 带资源表。

```rust
DrawListOptions::with_samples(mut self, samples: u32) -> Self
```
✅️完成 · 改超采样档位。

```rust
build(scene: &Scene, region: Option<Rect2D>) -> Result<DrawList>
```
✅️完成 · 从场景生成绘制列表，画板尺寸取场景包围盒（至少 1 像素）。  元素等比 / 定稿流程里画板尺寸由 document 给，那种场合用 [`build_with`]。

```rust
build_with(scene: &Scene, options: &DrawListOptions<'_>) -> Result<DrawList>
```
✅️完成 · 按显式参数生成绘制列表。

## `l2_geom23_scene2d::export`

文件：`src/06_output/02_export.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct CanvasExport
```
成员：`plate`, `scale`, `background`, `region`, `samples`
✅️完成 · 导出参数。

```rust
CanvasExport::new(width: u32, height: u32) -> Self
```
✅️完成 · 原尺寸、透明底、整幅。

```rust
CanvasExport::with_scale(mut self, scale: f32) -> Self
```
✅️完成 · 改缩放。

```rust
CanvasExport::with_background(mut self, background: Color4) -> Self
```
✅️完成 · 改背景色。

```rust
CanvasExport::with_region(mut self, region: Rect2D) -> Self
```
✅️完成 · 只导出某块区域（画板坐标）。

```rust
CanvasExport::with_samples(mut self, samples: u32) -> Self
```
✅️完成 · 改超采样档位。

```rust
export(scene: &Scene, options: &CanvasExport) -> Result<ImageBuffer>
```
✅️完成 · 组合整幅（或指定区域）场景并按 `scale` 缩放，返回可交给 `io` 编码的像素缓冲。  输出尺寸 = 组合尺寸 × `scale`（区域导出就是「区域尺寸 × scale」）。 交接提醒：只接通最近邻 / 双线性（`image::kernel` 的双三次、Lanczos 仍是 `Unsupported`）；要更高质量的重采样，等 image 三期把核函数补齐，本层不改口径。

```rust
export_with( scene: &Scene, options: &CanvasExport, resources: Option<&SceneResources>, ) -> Result<ImageBuffer>
```
✅️完成 · 带资源表（蒙版 / 样式 / 调整参数）的导出。

