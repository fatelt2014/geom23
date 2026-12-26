# l3_geom23_ui_scene API

模块 15 个 / 函数 158 个 / 类型 25 个 / 常量 10 个 / 再导出 1 个；✅️完成 194 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l3_geom23_ui_scene::error`](#l3_geom23_ui_sceneerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l3_geom23_ui_scene::rect`](#l3_geom23_ui_scenerect) | 13 | 13 | 0 | 0 | 13 | 0 | 0 |
| [`l3_geom23_ui_scene::region`](#l3_geom23_ui_sceneregion) | 12 | 12 | 0 | 2 | 7 | 2 | 1 |
| [`l3_geom23_ui_scene::view`](#l3_geom23_ui_sceneview) | 22 | 22 | 0 | 6 | 16 | 0 | 0 |
| [`l3_geom23_ui_scene::canvas2d`](#l3_geom23_ui_scenecanvas2d) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l3_geom23_ui_scene::viewport3d`](#l3_geom23_ui_sceneviewport3d) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l3_geom23_ui_scene::registry`](#l3_geom23_ui_sceneregistry) | 16 | 16 | 0 | 1 | 15 | 0 | 0 |
| [`l3_geom23_ui_scene::priority`](#l3_geom23_ui_scenepriority) | 11 | 11 | 0 | 1 | 6 | 4 | 0 |
| [`l3_geom23_ui_scene::arbiter`](#l3_geom23_ui_scenearbiter) | 11 | 11 | 0 | 1 | 10 | 0 | 0 |
| [`l3_geom23_ui_scene::route`](#l3_geom23_ui_sceneroute) | 6 | 6 | 0 | 2 | 3 | 1 | 0 |
| [`l3_geom23_ui_scene::host`](#l3_geom23_ui_scenehost) | 35 | 35 | 0 | 3 | 32 | 0 | 0 |
| [`l3_geom23_ui_scene::order`](#l3_geom23_ui_sceneorder) | 8 | 8 | 0 | 3 | 5 | 0 | 0 |
| [`l3_geom23_ui_scene::hit`](#l3_geom23_ui_scenehit) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l3_geom23_ui_scene::ui_scene`](#l3_geom23_ui_sceneui_scene) | 32 | 32 | 0 | 1 | 31 | 0 | 0 |
| [`l3_geom23_ui_scene::dirty`](#l3_geom23_ui_scenedirty) | 5 | 5 | 0 | 0 | 2 | 3 | 0 |

## `l3_geom23_ui_scene::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum UiSceneError
```
成员：`UnknownView`, `UnknownLayer`, `ParentIsLeaf`, `Unsupported`
✅️完成 · 界面场景层内部错误。

```rust
type UiSceneResult<T> = core::result::Result<T, UiSceneError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 实现库对外用独立别名，crate 内才简写成 `Result`）。

## `l3_geom23_ui_scene::rect`

文件：`src/00_base/02_rect.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 0 / 函数 13 / 常量 0 / 再导出 0）

```rust
origin(rect: Rect2D) -> Point2D
```
✅️完成 · 左上角。

```rust
corner(rect: Rect2D) -> Point2D
```
✅️完成 · 右下角。

```rust
is_empty(rect: Rect2D) -> bool
```
✅️完成 · 宽或高不为正即视为空（NaN 也算空，避免脏数据把命中判断带偏）。

```rust
contains(rect: Rect2D, point: Point2D) -> bool
```
✅️完成 · 是否包含该点（左闭右开，与命中测试一致）。

```rust
inset(rect: Rect2D, dx: f64, dy: f64) -> Rect2D
```
✅️完成 · 内缩；负值外扩。内缩超过一半时返回空矩形（宽高不小于 0）。

```rust
intersect(a: Rect2D, b: Rect2D) -> Option<Rect2D>
```
✅️完成 · 求交；不相交或任一为空时返回 `None`。

```rust
union(a: Rect2D, b: Rect2D) -> Rect2D
```
✅️完成 · 求并；一方为空则返回另一方（非空情形转发 `geom23_math::vec2::union_rect`）。

```rust
union_all(rects: impl IntoIterator<Item = Rect2D>) -> Rect2D
```
✅️完成 · 多个矩形求并；全空时返回零矩形。

```rust
clamp_into(rect: Rect2D, outer: Rect2D) -> Rect2D
```
✅️完成 · 夹进外层矩形：返回交集；无交集时给一个贴着外层的零矩形（不越界）。

```rust
to_local(rect: Rect2D, point: Point2D) -> Point2D
```
✅️完成 · 客户区坐标 → 矩形内局部坐标（只平移，不缩放）。

```rust
to_client(rect: Rect2D, local: Point2D) -> Point2D
```
✅️完成 · 矩形内局部坐标 → 客户区坐标。

```rust
local_area(rect: Rect2D) -> Rect2D
```
✅️完成 · 原点在左上角的局部矩形 `(0, 0, w, h)`，用作图层的裁剪矩形。

```rust
normalized(rect: Rect2D, point: Point2D) -> Option<Point2D>
```
✅️完成 · 归一化到 0..1（左上为原点，Y 向下）；空矩形返回 `None`。  点先被裁剪进矩形，因此结果必然落在 `[0, 1)`，不做二次判断。

## `l3_geom23_ui_scene::region`

文件：`src/00_base/03_region.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 7 / 常量 2 / 再导出 1）

```rust
pub use geom23_contracts::window::Insets;
```
✅️完成 · 四边内缩量，逻辑单位；负值外扩。  一名词一处定义（2026-12-25 裁定）：直接再导出契约 [`geom23_contracts::window::Insets`] （f32），本层不再私写一份。视图区域的几何矩形 [`Rect2D`] 是 f64， f32 内缩量在 [`InsetsGeomExt::apply`] 中精确拓宽后参与运算。

```rust
trait InsetsGeomExt
```
✅️完成 · 视图区域专用的构造与矩形运算。  契约 `window::Insets` 目前只提供 `ZERO` 常量；契约类型不允许在本层加固有方法， 故把 `new` / `uniform` / `apply` 收在本扩展 trait 里，调用面与旧实现一致。

```rust
InsetsGeomExt::new(left: f32, top: f32, right: f32, bottom: f32) -> Self
```
✅️完成 · 显式四边（f32 逻辑单位）。

```rust
InsetsGeomExt::uniform(value: f32) -> Self
```
✅️完成 · 四边同值。

```rust
InsetsGeomExt::apply(&self, rect: Rect2D) -> Rect2D
```
✅️完成 · 作用到 f64 矩形上：宽高不小于 0，内缩过头就退化成空矩形。

```rust
enum RegionSource
```
成员：`Viewport`, `Parent`, `ParentInset`, `Fixed`
✅️完成 · 视图区域的来源。

```rust
const VIEWPORT: Self = Self::Viewport
```
✅️完成 · 铺满客户区。

```rust
const PARENT: Self = Self::Parent
```
✅️完成 · 跟随父区域。

```rust
RegionSource::fixed(rect: Rect2D) -> Self
```
✅️完成 · 固定矩形。

```rust
RegionSource::inset(insets: Insets) -> Self
```
✅️完成 · 父区域内缩。

```rust
RegionSource::is_fixed(&self) -> bool
```
✅️完成 · 是否写死了矩形（固定区域的视口不随窗口改尺寸）。

```rust
RegionSource::resolve(&self, viewport: Rect2D, parent: Rect2D) -> Rect2D
```
✅️完成 · 按当帧的客户区与父区域算出实际矩形。

## `l3_geom23_ui_scene::view`

文件：`src/01_view/01_view.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 6 / 函数 16 / 常量 0 / 再导出 0）

```rust
struct ViewId(pub u64)
```
✅️完成 · 视图号：由 [`Views`](crate::registry::Views) 单调分配、**不复用**。

```rust
ViewId::raw(self) -> u64
```
✅️完成 · 取原始值（写日志、做映射用）。

```rust
enum ViewKind
```
成员：`Canvas2D`, `Viewport3D`
✅️完成 · 视图种类：设计方案里的 Canvas2D 与 Viewport3D。

```rust
ViewKind::tag(self) -> &'static str
```
✅️完成 · 标签，用于日志与 `LayerContent::tag` 对齐。

```rust
ViewKind::is_3d(self) -> bool
```
✅️完成 · 是否三维（拾取要射线、命中深度是沿射线距离）。

```rust
struct ViewDesc
```
成员：`kind`, `region`, `z`, `clip`, `interactive`
✅️完成 · 视图描述：不含内容，可在挂载前先算好。

```rust
ViewDesc::new(kind: ViewKind, region: RegionSource) -> Self
```
✅️完成 · 默认：`z = 0`、裁剪、可交互。

```rust
ViewDesc::with_z(mut self, z: i32) -> Self
```
✅️完成 · 改叠放次序。

```rust
ViewDesc::with_clip(mut self, clip: bool) -> Self
```
✅️完成 · 改裁剪。

```rust
ViewDesc::with_interactive(mut self, interactive: bool) -> Self
```
✅️完成 · 改是否可交互。

```rust
ViewDesc::region_rect(&self, viewport: Rect2D, parent: Rect2D) -> Rect2D
```
✅️完成 · 按当帧的客户区与父区域算出矩形。

```rust
trait SceneView
```
✅️完成 · 「这个视图长什么样」的统一接口：两个视图种类都实现它， 上层只按 [`SceneView`] 装配，不关心具体类是哪一个。

```rust
SceneView::kind(&self) -> ViewKind
```
✅️完成 · 种类。

```rust
SceneView::desc(&self) -> ViewDesc
```
✅️完成 · 描述（区域、z、裁剪、可交互）。

```rust
enum Sample
```
成员：`Point`, `Uv`
✅️完成 · 指针位置在一个视图里的采样结果。

```rust
struct ViewNode
```
成员：`id`, `desc`, `rect`, `owner`, `layer`, `camera`
✅️完成 · 视图节点：描述 + 当帧矩形 + 图层次序 + 内容所在层号。

```rust
ViewNode::layout(&mut self, viewport: Rect2D, parent: Rect2D) -> Rect2D
```
✅️完成 · 按区域来源算出当帧矩形。

```rust
ViewNode::contains(&self, point: Point2D) -> bool
```
✅️完成 · 矩形是否包含该客户区点（空矩形不含）。

```rust
ViewNode::sample(&self, point: Point2D) -> Option<Sample>
```
✅️完成 · 把客户区点折成视图自己坐标系里的位置；矩形为空或点越界返回 `None`。  2D 给局部坐标，3D 给 0..1 的 uv —— 两者都只是「落在视口的哪儿」， 真正的内容命中仍由 `LayerContent::hit` 判。

```rust
ViewNode::local_clip(&self) -> Option<Rect2D>
```
✅️完成 · 图层裁剪矩形（内容自己的局部坐标，原点在左上）。  视图不做变换，所以「客户区矩形」与「内容局部矩形」只差一个平移： 裁剪写成本地矩形后，图层命中与内容命中共用同一套坐标。

```rust
ViewNode::aspect(&self) -> Option<f64>
```
✅️完成 · 宽高比（3D 视锥用）；矩形为空返回 `None`。

```rust
ViewNode::set_camera(&mut self, camera: Option<CameraParams>)
```
✅️完成 · 记下 3D 拾取要用的投影参数。

## `l3_geom23_ui_scene::canvas2d`

文件：`src/01_view/02_canvas2d.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Canvas2D
```
成员：`region`, `z`, `clip`
✅️完成 · 二维画布视口。

```rust
Canvas2D::new(region: RegionSource) -> Self
```
✅️完成 · 默认裁剪、`z = 0`。

```rust
Canvas2D::with_z(mut self, z: i32) -> Self
```
✅️完成 · 改叠放次序。

```rust
Canvas2D::with_clip(mut self, clip: bool) -> Self
```
✅️完成 · 改裁剪。

```rust
Canvas2D::to_local(rect_area: Rect2D, point: Point2D) -> Option<Point2D>
```
✅️完成 · 客户区点 → 画布局部坐标；点在矩形外返回 `None`。

```rust
Canvas2D::to_client(rect_area: Rect2D, local: Point2D) -> Point2D
```
✅️完成 · 画布局部坐标 → 客户区点。

## `l3_geom23_ui_scene::viewport3d`

文件：`src/01_view/03_viewport3d.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct Viewport3D
```
成员：`region`, `z`, `camera`, `clip`
✅️完成 · 三维视口。

```rust
Viewport3D::new(region: RegionSource) -> Self
```
✅️完成 · 默认 `z = 0`、裁剪、相机号 0。

```rust
Viewport3D::with_z(mut self, z: i32) -> Self
```
✅️完成 · 改叠放次序。

```rust
Viewport3D::with_camera(mut self, camera: u64) -> Self
```
✅️完成 · 指定相机。

```rust
Viewport3D::with_clip(mut self, clip: bool) -> Self
```
✅️完成 · 改裁剪。

```rust
Viewport3D::uv(rect_area: Rect2D, point: Point2D) -> Option<Point2D>
```
✅️完成 · 客户区点 → 视口 uv（0..1）；点在矩形外返回 `None`。

```rust
Viewport3D::to_client(rect_area: Rect2D, uv: Point2D) -> Point2D
```
✅️完成 · 视口 uv → 客户区点。

```rust
Viewport3D::ray(rect_area: Rect2D, point: Point2D, camera: &CameraParams) -> Option<Ray3D>
```
✅️完成 · 视口 uv → 视图空间射线；参数非法（视场角越界、矩形为空）返回 `None`。  透视：视点在原点，方向 `(nx, ny, -1)` 归一化， `nx = (2u-1) * tan(fov/2) * aspect`、`ny = (1-2v) * tan(fov/2)` （uv 的 Y 向下、视图的 Y 向上，故取反）。 正交：方向恒 `(0, 0, -1)`，视点落在近裁剪面的对应位置。

## `l3_geom23_ui_scene::registry`

文件：`src/01_view/04_registry.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 1 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct Views
```
✅️完成 · 视图表。

```rust
Views::new() -> Self
```
✅️完成 · 空表。

```rust
Views::len(&self) -> usize
```
✅️完成 · 视图个数。

```rust
Views::is_empty(&self) -> bool
```
✅️完成 · 是否没有视图。

```rust
Views::add(&mut self, desc: ViewDesc, owner: OwnerId, layer: u64) -> ViewId
```
✅️完成 · 挂一个视图（只登记区域与归属，内容在图层树上），返回分配到的视图号。  矩形要等 [`Views::layout`] 才算；调用方通常立刻 `layout` 一次。

```rust
Views::get(&self, id: ViewId) -> Option<&ViewNode>
```
✅️完成 · 按号取。

```rust
Views::get_mut(&mut self, id: ViewId) -> Option<&mut ViewNode>
```
✅️完成 · 按号取（可改）。

```rust
Views::contains(&self, id: ViewId) -> bool
```
✅️完成 · 是否挂着该视图。

```rust
Views::remove(&mut self, id: ViewId) -> Result<()>
```
✅️完成 · 卸载；号不存在报 [`UiSceneError::UnknownView`]。

```rust
Views::iter(&self) -> impl Iterator<Item = &ViewNode>
```
✅️完成 · 按挂载顺序遍历。

```rust
Views::z_order(&self) -> Vec<ViewId>
```
✅️完成 · 合成与命中的顺序：按 `z` 升序，同 `z` 保持挂载顺序（稳定排序）。  返回的序列里**后者在上**，命中与出图都从后往前用。

```rust
Views::set_z(&mut self, id: ViewId, z: i32) -> Result<()>
```
✅️完成 · 改一个视图的叠放次序。

```rust
Views::stack_at(&self, point: Point2D) -> Vec<ViewId>
```
✅️完成 · 该点上是**所有**可交互视图（`z` 升序，后者在上），供优先级选择。

```rust
Views::topmost(&self, point: Point2D) -> Option<ViewId>
```
✅️完成 · 该点上最上层的可交互视图。

```rust
Views::layout(&mut self, viewport: Rect2D)
```
✅️完成 · 重新算所有视图的矩形。  父区域骨架期一律取客户区：嵌入层级（视口放进 UI 覆盖层的某个盒子里）还没接， 见 `工作进度.md` 的缺口表。

```rust
Views::count_owner(&self, owner: OwnerId) -> usize
```
✅️完成 · 某个归属方还挂着几个视图（删视图时用它决定要不要清仲裁状态）。

## `l3_geom23_ui_scene::priority`

文件：`src/02_arbitrate/01_priority.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 6 / 常量 4 / 再导出 0）

```rust
const TOOL: InputPriority = InputPriority(100)
```
✅️完成 · 工具层：gizmo、笔刷、Overlay 手柄。最先生效。

```rust
const SCENE: InputPriority = InputPriority(200)
```
✅️完成 · 场景层：Canvas2D 与 Viewport3D 的内容。

```rust
const UI: InputPriority = InputPriority(300)
```
✅️完成 · UI 覆盖层：面板、按钮、输入框。

```rust
const MODAL: InputPriority = InputPriority(400)
```
✅️完成 · 模态：非空时只有栈顶收输入（契约 `ModalLayer`）。

```rust
of_kind(kind: ViewKind) -> InputPriority
```
✅️完成 · 视图种类所在的分层。两种视图的内容都在场景层，UI 覆盖层由上层自己声明。

```rust
struct Claim
```
成员：`priority`, `owner`
✅️完成 · 一条候选归属：谁、在哪一层。

```rust
Claim::new(priority: InputPriority, owner: OwnerId) -> Self
```
✅️完成 · 显式声明。

```rust
Claim::of_kind(kind: ViewKind, owner: OwnerId) -> Self
```
✅️完成 · 按视图种类声明：两种视图都落在场景层。

```rust
pick(candidates: &[(InputPriority, OwnerId)]) -> Option<OwnerId>
```
✅️完成 · 从候选里挑先拿的一方：**优先级数值最小者**；同优先级按给定顺序取先出现的那个。

```rust
pick_claim(candidates: &[Claim]) -> Option<Claim>
```
✅️完成 · 从候选里挑先拿的一方（带层信息的版本），返回整条候选。

```rust
name(priority: InputPriority) -> &'static str
```
✅️完成 · 分层的可读名字，写日志用。

## `l3_geom23_ui_scene::arbiter`

文件：`src/02_arbitrate/02_arbiter.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct Arbiter
```
✅️完成 · 输入仲裁器。

```rust
Arbiter::new() -> Self
```
✅️完成 · 空仲裁器：无捕获、无焦点、无模态。

```rust
Arbiter::capture_count(&self) -> usize
```
✅️完成 · 当前捕获条数。

```rust
Arbiter::modal_depth(&self) -> usize
```
✅️完成 · 模态栈深度。

```rust
Arbiter::top_modal(&self) -> Option<ModalLayer>
```
✅️完成 · 栈顶模态层。

```rust
Arbiter::dismiss_on_escape(&self) -> Option<OwnerId>
```
✅️完成 · 栈顶模态层声明了「Esc 等同取消」时，返回它的归属方。

```rust
Arbiter::clear(&mut self)
```
✅️完成 · 清空全部状态（窗口重建、应用切后台时用）。

```rust
Arbiter::is_engaged(&self, owner: OwnerId) -> bool
```
✅️完成 · 某个归属方是否正被捕获、或持有焦点、或在模态栈里。

```rust
Arbiter::captures(&self) -> &[PointerCapture]
```
✅️完成 · 当前所有捕获（按建立顺序）。

```rust
Arbiter::release_owner(&mut self, owner: OwnerId) -> bool
```
✅️完成 · 某个归属方消失时（视图卸载、面板关闭）清掉它留下的状态： 释放它的捕获、清掉它的焦点、从模态栈里摘掉它的层。  不清的话，指针会被一个已经不存在的方一直捕获 —— 拖动就再也点不到别处。

```rust
Arbiter::route_claims(&self, pointer: PointerId, claims: &[Claim]) -> InputRoute
```
✅️完成 · 按「候选分层」定指针去向：没有捕获、也没有模态时，谁在更靠前的层谁拿。  候选由调用方按命中顺序给出（本层按 `z` 升序），同层先给者胜（契约「小的先拿」）。

## `l3_geom23_ui_scene::route`

文件：`src/02_arbitrate/03_route.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 3 / 常量 1 / 再导出 0）

```rust
const KEY_ESCAPE: KeyCode = KeyCode(27)
```
✅️完成 · Esc 的键码（契约 `input::KeyCode` 是裸 `u32`，这里沿用 DOM 键盘值）。

```rust
struct Routed
```
成员：`pointer`, `route`, `released`
✅️完成 · 指针事件的去向 + 这一次是否顺带释放了捕获。

```rust
struct KeyRoute
```
成员：`route`, `dismissed`
✅️完成 · 键盘事件的去向 + 这一次是否顺带关掉了模态。

```rust
pointer(arbiter: &mut Arbiter, event: &PointerEvent, hit: Option<OwnerId>) -> Routed
```
✅️完成 · 给一次指针事件定去向，并按需释放捕获。  只有一条候选时用这个（调用方已经知道谁该拿）；多条候选走 [`pointer_claims`]，由分层决定先后。

```rust
pointer_claims(arbiter: &mut Arbiter, event: &PointerEvent, claims: &[Claim]) -> Routed
```
✅️完成 · 同上，候选带分层：没有捕获、也没有模态时，交给最早的那一层。

```rust
key(arbiter: &mut Arbiter, event: &KeyEvent) -> KeyRoute
```
✅️完成 · 给一次键盘事件定去向：模态栈顶优先，其次焦点，最后无人接收。  Esc 按下且栈顶声明了 `dismiss_on_escape` 时，这一下**交给栈顶**并弹栈 —— 弹栈放这里而不是上层，是因为「谁收到了这一下」和「弹了哪一层」必须由同一个人说， 否则上层容易漏掉栈顶的那次 `Hit`。

## `l3_geom23_ui_scene::host`

文件：`src/03_compose/01_host.rs` · 共 35 条（✅️完成 35 / ❌️骨架 0；类型 3 / 函数 32 / 常量 0 / 再导出 0）

```rust
enum LayerSlot
```
成员：`Group`, `Leaf`
✅️完成 · 一个槽位：组或叶。

```rust
LayerSlot::style(&self) -> LayerStyle
```
✅️完成 · 样式（组与叶都有）。

```rust
LayerSlot::set_style(&mut self, next: LayerStyle)
```
✅️完成 · 改样式。

```rust
LayerSlot::children(&self) -> &[u64]
```
✅️完成 · 子节点号；叶返回空切片。

```rust
LayerSlot::is_group(&self) -> bool
```
✅️完成 · 是否组。

```rust
LayerSlot::tag(&self) -> &'static str
```
✅️完成 · 内容标签：组为 `"group"`，叶交给内容自己。

```rust
LayerSlot::content(&self) -> Option<&dyn LayerContent>
```
✅️完成 · 内容；组没有内容。

```rust
LayerSlot::content_mut(&mut self) -> Option<&mut Box<dyn LayerContent>>
```
✅️完成 · 内容（可改）。

```rust
struct LayerHit
```
成员：`node`, `hit`
✅️完成 · 一次图层命中：命中的节点 + 内容自己的命中结果。

```rust
struct LayerTree
```
✅️完成 · 图层树宿主。

```rust
LayerTree::new() -> Self
```
✅️完成 · 空树。

```rust
LayerTree::default_style() -> LayerStyle
```
✅️完成 · 默认样式：可见、完全不透明、常规混合、单位变换、不裁不蒙、不隔离。

```rust
LayerTree::len(&self) -> usize
```
✅️完成 · 现存节点数（卸载后不算）。

```rust
LayerTree::is_empty(&self) -> bool
```
✅️完成 · 是否没有节点。

```rust
LayerTree::roots(&self) -> &[u64]
```
✅️完成 · 根列表。

```rust
LayerTree::get(&self, node: u64) -> Option<&LayerSlot>
```
✅️完成 · 按号取。

```rust
LayerTree::get_mut(&mut self, node: u64) -> Option<&mut LayerSlot>
```
✅️完成 · 按号取（可改）。

```rust
LayerTree::style(&self, node: u64) -> Option<LayerStyle>
```
✅️完成 · 样式；号不存在返回 `None`。

```rust
LayerTree::children(&self, node: u64) -> &[u64]
```
✅️完成 · 子节点号；叶或号不存在返回空切片。

```rust
LayerTree::is_group(&self, node: u64) -> bool
```
✅️完成 · 是否组。

```rust
LayerTree::parent_of(&self, node: u64) -> Option<u64>
```
✅️完成 · 父节点号（根返回 `None`）。

```rust
LayerTree::take_problems(&mut self) -> Vec<UiSceneError>
```
✅️完成 · 取走累积的问题（父节点是叶等），取完即清。

```rust
LayerTree::walk(&self, node: u64, visit: &mut impl FnMut(u64, &LayerSlot))
```
✅️完成 · 前序遍历（先父后子，子按声明顺序）。合成顺序就按它。

```rust
LayerTree::content(&self, node: u64) -> Option<&dyn LayerContent>
```
✅️完成 · 按号取内容。

```rust
LayerTree::content_mut(&mut self, node: u64) -> Option<&mut Box<dyn LayerContent>>
```
✅️完成 · 按号取内容（可改）。借出后就别再用 `self` 做别的查询，改完再放手。

```rust
LayerTree::set_clip(&mut self, node: u64, clip: Option<Rect2D>)
```
✅️完成 · 改裁剪矩形；号不存在时忽略。`None` 表示去掉裁剪。  裁剪矩形写的是**这一层的局部坐标**（原点左上，与本层 `transform` 同空间，契约 `LayerStyle::clip` 注释）：图层级命中与 `LayerContent::hit` 的入参用同一套坐标， 不必两处各换算一次。

```rust
LayerTree::set_transform(&mut self, node: u64, transform: AffineTransform)
```
✅️完成 · 改图层变换；号不存在时忽略。  `LayerStyle::transform` 是**这一层局部 → 父层**的映射（行向量左乘，契约 §2.2）， 合成端按它摆放这一层；命中端要反着走——进子节点前用逆矩阵把点变到子层空间。 组上的 `clip` 在这一层自己的空间里判（`ui场景.md` §4.6）。

```rust
LayerTree::preorder(&self, node: u64) -> Vec<u64>
```
✅️完成 · 子树的有序节点号（先父后子，子按声明顺序）。

```rust
LayerTree::poll(&mut self, root: u64) -> LayerPoll
```
✅️完成 · 整棵子树里最坏的那个脏状态：`Relayout` 压过 `Repaint`，`Repaint` 压过 `Clean`。

```rust
LayerTree::poll_all(&mut self) -> LayerPoll
```
✅️完成 · 所有根合起来的最坏脏状态（一帧一次的入口）。

```rust
LayerTree::render_visible(&mut self, frame: &mut FrameCtx, root: u64) -> (usize, usize)
```
✅️完成 · 出图：按合成顺序（先父后子的前序）把可见叶画进 `frame`。  可见性沿继承：任一祖先 `visible == false`、或累计 `opacity` 不为正， 整棵子树都不画 —— 这与图层的「隔离组」语义一致，也免得把半透明 0 的层交给后端。  返回 `(画了几个叶, 被跳过的子树数)`。跳过的只按子树计一次，不逐个后代重复计。

```rust
LayerTree::hit_point(&mut self, node: u64, local: Point2D) -> Option<LayerHit>
```
✅️完成 · 二维命中：`local` 是**这一层自己的局部坐标**（原点在本层左上，Y 向下）。  顺序与出图相反：后声明的兄弟盖在先声明的上面，所以从后往前问，先命中的就是最上层。 叶的命中先过三道门 —— `visible`、`bounds`、`clip`（都在叶的局部坐标里）， 都过了才问 `LayerContent::hit`。  组上的 `clip` 按裁定（`ui场景.md` §4.6、契约 `LayerStyle::clip`）当作组局部坐标下的 硬裁剪：整棵子树的合成结果一起被裁，命中点出框就整组不中。  进子节点前先按子层 `LayerStyle::transform` 的**逆**把点变到子层空间（`transform` 是 「子层局部 → 本层」，命中要反着走）；逆不存在（奇异变换）的子树当作命中不到， 不猜一个假坐标。

```rust
LayerTree::hit_ray(&self, root: u64, ray: Ray3D) -> Option<LayerHit>
```
✅️完成 · 三维命中：射线已经是视图空间，直接交给内容（内容自己接 scene3d 的场景）。  与二维一样从后往前问，跳过不可见的叶。

```rust
LayerTree::bounds(&self, root: u64) -> Rect2D
```
✅️完成 · 子树内容的外接矩形（各叶 `bounds` 求并；空子树给零矩形）。

```rust
worse(a: LayerPoll, b: LayerPoll) -> LayerPoll
```
✅️完成 · 两个脏状态取更坏的那个：`Relayout` > `Repaint` > `Clean`。

## `l3_geom23_ui_scene::order`

文件：`src/03_compose/02_order.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct ComposeEntry
```
成员：`layer`, `z`, `root`
✅️完成 · 一条合成条目：哪个图层、叠放次序、属于哪棵根。

```rust
enum Passes
```
成员：`Single`, `PerRoot`
✅️完成 · 合成遍数。

```rust
passes(policy: RootPolicy, roots: usize) -> Passes
```
✅️完成 · 该策略下要几遍。

```rust
order(entries: &[ComposeEntry]) -> Vec<u64>
```
✅️完成 · 按 `z` 升序排（稳定：同 `z` 保持给定顺序，即挂载顺序）。

```rust
plan(policy: RootPolicy, entries: &[ComposeEntry]) -> Vec<Vec<u64>>
```
✅️完成 · 生成合成计划：一遍或多遍，每遍都是按 `z` 升序的图层号。

```rust
struct ComposeStats
```
成员：`passes`, `entries`, `rendered`, `skipped`
✅️完成 · 一遍合成的记账：跑了几遍、问了几条、画了几个叶、跳了几棵子树。

```rust
ComposeStats::painted(&self) -> bool
```
✅️完成 · 是否真的画出了东西。

```rust
run( frame: &mut FrameCtx, tree: &mut LayerTree, policy: RootPolicy, entries: &[ComposeEntry], ) -> ComposeStats
```
✅️完成 · 按计划出图：一遍或多遍，每遍按 `z` 升序调各图层的 `render`。  遍内的先后顺序就是 [`plan`] 给的顺序；遍与遍之间由策略决定（`Isolated` 时 每棵根自成一遍，叠加交给后端）。本函数不混合像素，只负责「按什么次序调谁」。

## `l3_geom23_ui_scene::hit`

文件：`src/03_compose/03_hit.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct OwnerHit
```
成员：`view`, `layer`, `owner`, `hit`
✅️完成 · 带归属的命中。

```rust
OwnerHit::owner(&self) -> OwnerId
```
✅️完成 · 折成「谁拿事件」这一点：仲裁器只认归属方。

```rust
OwnerHit::depth(&self) -> f64
```
✅️完成 · 命中的深度（2D 层内 z / 3D 沿射线距离）。

```rust
owner_of(view: ViewId, owner: OwnerId, hit: Option<Hit>) -> Option<OwnerHit>
```
✅️完成 · 命中存在时折成带归属的结果；未命中返回 `None`。

```rust
owner_of_layer( view: ViewId, layer: u64, owner: OwnerId, hit: Option<Hit>, ) -> Option<OwnerHit>
```
✅️完成 · 同上，同时记下命中所在的图层号。

```rust
topmost(candidates: Vec<OwnerHit>) -> Option<OwnerHit>
```
✅️完成 · 取最上层的一条：调用方按 `z` 升序推入，故取末位。

```rust
sort_by_depth(mut hits: Vec<Hit>) -> Vec<Hit>
```
✅️完成 · 命中列表按深度升序（契约 `HitTest` 的返回口径：2D 是层内 z，3D 是沿射线距离）。

## `l3_geom23_ui_scene::ui_scene`

文件：`src/04_scene/01_ui_scene.rs` · 共 32 条（✅️完成 32 / ❌️骨架 0；类型 1 / 函数 31 / 常量 0 / 再导出 0）

```rust
struct UiScene
```
✅️完成 · 界面场景：客户区里的视图、输入与图层。  一个窗口一个 `UiScene`；两个窗口就两个，互不共享状态。

```rust
UiScene::new(policy: RootPolicy) -> Self
```
✅️完成 · 空场景：没有视图、没有图层，客户区为零矩形。

```rust
UiScene::viewport(&self) -> Rect2D
```
✅️完成 · 当前客户区。

```rust
UiScene::set_viewport(&mut self, viewport: Rect2D)
```
✅️完成 · 改客户区并顺手重排（窗口 resize 走这里）。

```rust
UiScene::policy(&self) -> RootPolicy
```
✅️完成 · 当前根策略。

```rust
UiScene::set_policy(&mut self, policy: RootPolicy)
```
✅️完成 · 换根策略（不改已有图层树，只影响合成遍数）。

```rust
UiScene::views(&self) -> &Views
```
✅️完成 · 视图表。

```rust
UiScene::views_mut(&mut self) -> &mut Views
```
✅️完成 · 视图表（可改）。

```rust
UiScene::arbiter(&self) -> &Arbiter
```
✅️完成 · 仲裁器。

```rust
UiScene::arbiter_mut(&mut self) -> &mut Arbiter
```
✅️完成 · 仲裁器（可改）。

```rust
UiScene::layers(&self) -> &LayerTree
```
✅️完成 · 图层树。

```rust
UiScene::layers_mut(&mut self) -> &mut LayerTree
```
✅️完成 · 图层树（可改）。

```rust
UiScene::add(&mut self, desc: ViewDesc, owner: OwnerId, layer: u64) -> ViewId
```
✅️完成 · 挂一个视图，指向图层树上已经存在的层；返回视图号。  内容不在这里 —— 先用 [`LayerTree::mount`] 挂好， 再把节点号交给这里。视图只记层号，出图与命中都问那棵树。

```rust
UiScene::add_with_content( &mut self, desc: ViewDesc, owner: OwnerId, content: Box<dyn LayerContent>, ) -> (ViewId, u64)
```
✅️完成 · 挂一个视图并顺手把内容挂成根图层（一次性用例、案例与测试走这条）。  返回 `(视图号, 图层号)`。

```rust
UiScene::remove_view(&mut self, id: ViewId) -> Result<()>
```
✅️完成 · 卸一个视图。  该归属方不再有任何视图时，顺带清掉它在仲裁器里的捕获 / 焦点 / 模态层 —— 不清的话指针会被一个已经不存在的方一直捕获。图层树不动（层可能还有别的东西要看）。

```rust
UiScene::set_z(&mut self, id: ViewId, z: i32) -> Result<()>
```
✅️完成 · 改一个视图的叠放次序。

```rust
UiScene::set_camera(&mut self, id: ViewId, camera: Option<CameraParams>) -> Result<()>
```
✅️完成 · 给三维视图设一份相机快照（投影参数；相机位姿在 `scene3d`）。

```rust
UiScene::layout(&mut self)
```
✅️完成 · 重排所有视图（`StageKind::Layout`）。

```rust
UiScene::poll(&mut self) -> LayerPoll
```
✅️完成 · 汇合本帧刷新诉求（`StageKind::Composite` 之前取）：整棵图层树里最坏的那个。

```rust
UiScene::record_dirty(&mut self, bits: &mut DirtySet) -> LayerPoll
```
✅️完成 · 把本帧的脏状态折成脏位写进 `dirty`，返回采样到的图层脏状态。  位表在 [`dirty`]：`LAYOUT = 8 / PAINT = 9 / COMPOSITE = 10`。

```rust
UiScene::render(&mut self, frame: &mut FrameCtx) -> ComposeStats
```
✅️完成 · 出图（`StageKind::Render` 之前调）：按 `z` 升序、按根策略分遍调各图层的 `render`。

```rust
UiScene::compose_entries(&self) -> Vec<ComposeEntry>
```
✅️完成 · 当前合成计划（视图 → 合成条目），供上层查「这一帧打算按什么次序画」。

```rust
UiScene::sample(&self, point: Point2D) -> Option<(ViewId, Sample)>
```
✅️完成 · 该点上最上层视图的采样结果。

```rust
UiScene::hit(&mut self, point: Point2D) -> Option<OwnerHit>
```
✅️完成 · 命中：折成「谁拿事件」。最上层的可交互视图先答。  * 2D 视图：客户区点换成内容局部坐标，交给图层树问内容； * 3D 视图：有相机快照就给视图空间射线（[`Viewport3D::ray`]），没有就 **记一条 `Unsupported` 并返回 `None`** —— 不静默当成「没点到」。

```rust
UiScene::hit_view(&mut self, id: ViewId, point: Point2D) -> Option<OwnerHit>
```
✅️完成 · 单个视图的命中测试。

```rust
UiScene::claims_at(&mut self, point: Point2D) -> Vec<Claim>
```
✅️完成 · 该点上所有真的命中内容、且可交互的视图，按 `z` 升序给成仲裁候选。

```rust
UiScene::route(&mut self, event: &PointerEvent) -> Routed
```
✅️完成 · 给一次指针事件定去向（`StageKind::DrainInput`）。  候选来自真的命中的那些视图（[`UiScene::claims_at`]），再由仲裁器按 「捕获 → 模态 → 分层」定；`Up` / `Cancel` 时先定去向再释放捕获。

```rust
UiScene::key(&mut self, event: &KeyEvent) -> KeyRoute
```
✅️完成 · 给一次键盘事件定去向；Esc 且栈顶声明 `dismiss_on_escape` 时顺带弹栈。

```rust
UiScene::ends_pointer(event: &PointerEvent) -> bool
```
✅️完成 · 指针这一下是否「抬起类」事件（`Up` / `Cancel`），窗口失焦时上层据此收尾。

```rust
UiScene::take_problems(&mut self) -> Vec<UiSceneError>
```
✅️完成 · 取走累积的问题（含图层树里的、本层自己记的），取完即清。

```rust
UiScene::hit_depth(&mut self, id: ViewId, point: Point2D) -> Option<f64>
```
✅️完成 · 仅供参考：某个视图当前命中结果的深度（没有命中给 `None`）。

```rust
UiScene::node(&self, id: ViewId) -> Option<&ViewNode>
```
✅️完成 · 视图节点（诊断用）。

## `l3_geom23_ui_scene::dirty`

文件：`src/04_scene/02_dirty.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 2 / 常量 3 / 再导出 0）

```rust
const LAYOUT: u8 = 8
```
✅️完成 · 视图 / 图层需要重新布局。

```rust
const PAINT: u8 = 9
```
✅️完成 · 视图 / 图层需要重绘。

```rust
const COMPOSITE: u8 = 10
```
✅️完成 · 合成需要重走。

```rust
bit_of(poll: LayerPoll) -> Option<u8>
```
✅️完成 · 刷新诉求对应的位；`Clean` 不占位。

```rust
record(set: &mut DirtySet, poll: LayerPoll) -> bool
```
✅️完成 · 把一次刷新诉求记进脏集，返回是否真的置了位。  `Relayout` 同时置布局、重绘、合成三位 —— 布局变了必然要重画、要重新合成。

