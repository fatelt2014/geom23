# l1_geom23_render API

模块 14 个 / 函数 144 个 / 类型 41 个 / 常量 6 个 / 再导出 0 个；✅️完成 191 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_render::error`](#l1_geom23_rendererror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_render::selector`](#l1_geom23_renderselector) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_render::payload`](#l1_geom23_renderpayload) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_render::pass`](#l1_geom23_renderpass) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l1_geom23_render::graph`](#l1_geom23_rendergraph) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`l1_geom23_render::graph_exec`](#l1_geom23_rendergraph_exec) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l1_geom23_render::resource_store`](#l1_geom23_renderresource_store) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l1_geom23_render::upload_layout`](#l1_geom23_renderupload_layout) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_render::pipeline_2d`](#l1_geom23_renderpipeline_2d) | 26 | 26 | 0 | 6 | 20 | 0 | 0 |
| [`l1_geom23_render::pipeline_3d`](#l1_geom23_renderpipeline_3d) | 8 | 8 | 0 | 3 | 5 | 0 | 0 |
| [`l1_geom23_render::material`](#l1_geom23_rendermaterial) | 39 | 39 | 0 | 4 | 32 | 3 | 0 |
| [`l1_geom23_render::raytrace`](#l1_geom23_renderraytrace) | 17 | 17 | 0 | 3 | 14 | 0 | 0 |
| [`l1_geom23_render::presenter`](#l1_geom23_renderpresenter) | 41 | 41 | 0 | 8 | 33 | 0 | 0 |
| [`l1_geom23_render::frame`](#l1_geom23_renderframe) | 10 | 10 | 0 | 3 | 4 | 3 | 0 |

## `l1_geom23_render::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum RenderError
```
成员：`Unsupported`, `StaleGeneration`, `DuplicatePass`, `MissingPass`, `GraphCycle`, `Layout`, `MissingImage`
✅️完成 · `geom23_render` 的错误。

```rust
type RenderResult<T> = core::result::Result<T, RenderError>
```
✅️完成 · 本层对外结果别名：`Result` 这一名词的真值在 `geom23_contracts::error`， 本库不再导出一个自称 `Result` 的公开别名（`00_契约.md` §10-12 一名词一处定义， 看板 `## geom23_contracts` 的 Result 口径裁定）。  对外签名一律写 [`RenderResult`]；crate 内为省字，`lib.rs` 有一条 `pub(crate) use RenderResult as Result;` 的内部简写，不出 crate。

## `l1_geom23_render::selector`

文件：`src/01_backend/01_selector.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct Selector
```
✅️完成 · 后端协商器（无状态）。

```rust
Selector::new() -> Self
```
✅️完成 · 新建协商器。

```rust
Selector::platform_has(kind: BackendKind, caps: &SurfaceCaps) -> bool
```
✅️完成 · 该后端在平台上是否存在通路（与渲染器无关）。  - Vulkan：取 `SurfaceCaps::vulkan_ohos`（缺口：没有通用 Vulkan 位）。 - Metal：取 `SurfaceCaps::metal`。 - GLES：`gles_version >= 20`（即 GLES 2.0 起）。 - CPU：恒有。

```rust
Selector::capability_ready(kind: BackendKind, renderer: RendererKind, caps: &SurfaceCaps) -> bool
```
✅️完成 · 该后端本渲染器所需的额外能力是否具备。  光栅化不需要 compute；路径追踪在 GPU 后端上要求 `raytrace_compute`， CPU 基线（`geom23_soft`）自己就能跑路径追踪，故恒成立。

## `l1_geom23_render::payload`

文件：`src/01_backend/02_payload.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct TagRegistry
```
✅️完成 · tag 登记表：同类载荷共用一个 `'static` tag。

```rust
TagRegistry::new() -> Self
```
✅️完成 · 空表。

```rust
TagRegistry::len(&self) -> usize
```
✅️完成 · 已登记的 tag 数。

```rust
TagRegistry::is_empty(&self) -> bool
```
✅️完成 · 是否未登记任何 tag。

```rust
TagRegistry::tags(&self) -> &[&'static str]
```
✅️完成 · 按登记顺序取 tag 快照（便于诊断面板列出「本帧认识哪些载荷」）。

## `l1_geom23_render::pass`

文件：`src/02_graph/01_pass.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
enum PassKind
```
成员：`Geometry`, `Shading`, `Composite`, `RayTrace`, `Custom`
✅️完成 · RenderGraph 的 pass 描述（`渲染器内核.md` §4「RenderGraph」）。  一张图由若干 pass 组成，pass 之间只有两种关系：**按名字依赖**与**读写同一份资源**。 本层只描述「谁先谁后、碰哪些资源」，不描述「怎么画」——后者的入口由 [`crate::graph_exec::PassExecutor`] 交给各渲染器实现。 pass 种类。  口径说明：设计文档尚未给出 pass 分类表（`渲染器内核.md` 是空文件，缺口已登记看板）， 这里只保留最小集合，避免自造；新增分类必须一次带口径。

```rust
enum PassUse
```
成员：`Read`, `Write`, `Clear`, `ReadWrite`
✅️完成 · 一次资源使用方式。

```rust
struct ResourceId(pub &'static str)
```
✅️完成 · 一份被读写目标的标识（图内的名字，不跨 crate）。

```rust
struct PassDesc
```
成员：`name`, `kind`, `uses`, `depends_on`
✅️完成 · 一个 pass 的描述。

```rust
PassKind::default_kind() -> Self
```
✅️完成 · 默认 pass 种类（`Geometry`），便于 `Default` 派生。

```rust
PassDesc::new(name: &'static str, kind: PassKind) -> Self
```
✅️完成 · 新建一个只带名字与种类的 pass。

```rust
PassDesc::using(mut self, resource: &'static str, use_kind: PassUse) -> Self
```
✅️完成 · 追加一次资源使用。

```rust
PassDesc::after(mut self, pass: &'static str) -> Self
```
✅️完成 · 追加一条「跑在谁之后」。

```rust
PassDesc::uses_resource(&self, resource: &str) -> Option<PassUse>
```
✅️完成 · 本 pass 是否用到该资源。

## `l1_geom23_render::graph`

文件：`src/02_graph/02_graph.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct PassId(pub usize)
```
✅️完成 · pass 在图内的下标。

```rust
struct Graph
```
✅️完成 · 一张未编译的 RenderGraph。

```rust
Graph::new() -> Self
```
✅️完成 · 空图。

```rust
Graph::add(&mut self, desc: PassDesc) -> PassId
```
✅️完成 · 按声明顺序登记一个 pass，返回它的下标。  返回值不强制使用：多数调用方只关心「登记了」，需要引用时也按名字查（[`Graph::find`]）。

```rust
Graph::len(&self) -> usize
```
✅️完成 · pass 数。

```rust
Graph::is_empty(&self) -> bool
```
✅️完成 · 是否空图。

```rust
Graph::pass(&self, id: PassId) -> Option<&PassDesc>
```
✅️完成 · 按下标取 pass。

```rust
Graph::find(&self, name: &str) -> Option<(PassId, &PassDesc)>
```
✅️完成 · 按名字取 pass 与其下标。

```rust
Graph::compile(&self) -> Result<Vec<PassId>>
```
✅️完成 · 编译成执行序。  重名 → [`RenderError::DuplicatePass`]；依赖不存在 → [`RenderError::MissingPass`]； 成环 → [`RenderError::GraphCycle`]。

## `l1_geom23_render::graph_exec`

文件：`src/02_graph/03_exec.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
trait PassExecutor
```
✅️完成 · 单个 pass 的执行体：各渲染器实现，图只管顺序。

```rust
PassExecutor::execute(&mut self, pass: &PassDesc) -> Result<()>
```
✅️完成 · 跑一个 pass；失败立刻中断本帧（不吞错）。

```rust
struct PassTiming
```
成员：`name`, `elapsed_ms`
✅️完成 · 一个 pass 的耗时读数。

```rust
execute( executor: &mut dyn PassExecutor, graph: &Graph, order: &[PassId], ) -> Result<Vec<PassTiming>>
```
✅️完成 · 按 `order` 依次执行，返回逐 pass 耗时。  `order` 必须来自同一个 [`Graph`] 的 [`Graph::compile`]；`PassId` 越界视为 [`RenderError::MissingPass`]（说明图在编译后被改过，属于使用错误）。

## `l1_geom23_render::resource_store`

文件：`src/03_resource/01_store.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct TextureEntry
```
成员：`desc`, `residency`, `byte_len`
✅️完成 · 一条纹理记录的只读视图。

```rust
struct ResourceStore
```
✅️完成 · 资源表：纹理 + 缓冲。

```rust
ResourceStore::new() -> Self
```
✅️完成 · 空表。

```rust
ResourceStore::texture_count(&self) -> usize
```
✅️完成 · 纹理条数（含已驱逐）。

```rust
ResourceStore::buffer_count(&self) -> usize
```
✅️完成 · 缓冲条数。

```rust
ResourceStore::resident_bytes(&self) -> usize
```
✅️完成 · 当前驻留的纹理字节总数（驱逐后归零）。

```rust
ResourceStore::texture(&self, handle: TextureHandle) -> Option<TextureEntry>
```
✅️完成 · 纹理的只读记录。

```rust
ResourceStore::texture_bytes(&self, handle: TextureHandle) -> Option<&[u8]>
```
✅️完成 · 驻留纹理的字节（GPU 后端重建或 CPU 兜底读回的入口）。

```rust
ResourceStore::buffer_bytes(&self, handle: BufferHandle) -> Option<&[u8]>
```
✅️完成 · 缓冲字节。

```rust
ResourceStore::next_handle(&self) -> u64
```
✅️完成 · 下一个将要分配的句柄值（诊断与快照测试用）。

```rust
ResourceStore::rejected_uploads(&self) -> u64
```
✅️完成 · 因字节数与描述对不上而被拒的纹理上传次数。

```rust
ResourceStore::upload_texture_checked( &mut self, desc: PixelBufferDesc, bytes: &[u8], ) -> Result<TextureHandle, RenderError>
```
✅️完成 · 带长度校验的纹理上传：字节数必须等于 [`upload_layout::texture_byte_len`]。  失败**不分配句柄**，调用方拿到错误后自己决定要不要补字节重传。

## `l1_geom23_render::upload_layout`

文件：`src/03_resource/02_layout.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
bytes_per_pixel(desc: &PixelBufferDesc) -> u32
```
✅️完成 · 单像素字节数。

```rust
row_bytes(desc: &PixelBufferDesc) -> u32
```
✅️完成 · 一行字节数（`stride == 0` 时等于「宽 × 单像素字节」）。

```rust
texture_byte_len(desc: &PixelBufferDesc) -> usize
```
✅️完成 · 一张纹理的期望字节数。

```rust
vertex_byte_len(layout: &MeshLayout) -> usize
```
✅️完成 · 顶点缓冲的期望字节数。

```rust
index_byte_len(layout: &MeshLayout) -> usize
```
✅️完成 · 索引缓冲的期望字节数；无索引（顺序顶点）返回 0。

## `l1_geom23_render::pipeline_2d`

文件：`src/04_pipeline_2d/01_pipeline.rs` · 共 26 条（✅️完成 26 / ❌️骨架 0；类型 6 / 函数 20 / 常量 0 / 再导出 0）

```rust
intersect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D>
```
✅️完成 · 两个矩形求交；不相交返回 `None`（转发 `geom23_math::vec2::intersect_rect`）。

```rust
struct BatchRef
```
成员：`z_order`, `blend`, `texture`, `clip`
✅️完成 · 一条绘制批次的「键」：只描述能不能与邻居并入同一批。

```rust
struct GroupRef
```
成员：`clip`, `parent`
✅️完成 · 一个组（图层树的容器节点）的裁剪视图：只暴露裁剪矩形与父组。

```rust
trait DrawFeed
```
✅️完成 · 2D 绘制数据的最小只读面：由 `l2_geom23_scene2d` 实现。  组相关的三个方法带默认实现（无组），老实现方不用改。

```rust
DrawFeed::batch_count(&self) -> usize
```
✅️完成 · 本帧批次条数。

```rust
DrawFeed::batch(&self, index: usize) -> BatchRef
```
✅️完成 · 第 `index` 条的批次键；实现方保证 `index < batch_count()`。

```rust
DrawFeed::batch_group(&self, index: usize) -> Option<usize>
```
✅️完成 · 第 `index` 条挂在哪个组下；`None` 表示直接挂在根上。

```rust
DrawFeed::group_count(&self) -> usize
```
✅️完成 · 组数；`0` 表示这份绘制数据没有组。

```rust
DrawFeed::group(&self, group: usize) -> GroupRef
```
✅️完成 · 第 `group` 个组的裁剪视图；实现方保证 `group < group_count()`。

```rust
struct DrawCall
```
成员：`batches`, `z_order`, `blend`, `texture`, `scissor`
✅️完成 · 一次提交：并好的一批 + 它的裁剪矩形。

```rust
DrawCall::len(&self) -> usize
```
✅️完成 · 本批包含多少条原始批次。

```rust
DrawCall::is_empty(&self) -> bool
```
✅️完成 · 本批是否为空（不会出现，留作断言用）。

```rust
struct Pipeline2d
```
✅️完成 · 2D 管线（无状态）。

```rust
Pipeline2d::passes() -> Vec<PassDesc>
```
✅️完成 · 本管线在图里占的 pass：一条几何 pass。

```rust
Pipeline2d::plan(feed: &dyn DrawFeed) -> Vec<Vec<usize>>
```
✅️完成 · 排批：返回每个提交批包含的原始批次下标（按绘制顺序）。

```rust
Pipeline2d::calls(feed: &dyn DrawFeed, viewport: Rect2D) -> Vec<DrawCall>
```
✅️完成 · 出提交：排批 + 逐批算裁剪矩形，全被裁掉的批直接不出。

```rust
Pipeline2d::calls_in_layer( feed: &dyn DrawFeed, viewport: Rect2D, layer: &LayerStack, ) -> Vec<DrawCall>
```
✅️完成 · 在图层栈里出提交：本层（及其祖先）的累积裁剪先与每条批的有效裁剪求交， 再与视口求交；栈里已被裁空就一条提交都不出。  这是契约 [`LayerContent::render_with`] 落到 2D 管线的入口—— 上层把 [`LayerPaint`] 逐层 [`LayerStack::push`]，本库负责把「本层局部坐标」 折成像素空间的累积裁剪（见 [`LayerStack`] 的口径），不自己去翻图层树。  [`LayerContent::render_with`]: geom23_contracts::layer::LayerContent::render_with

```rust
struct LayerStack
```
✅️完成 · 图层栈：把契约 [`LayerPaint`] 的「本层变换 + 本层裁剪」逐层折成**像素空间** 的累积变换与累积裁剪，供 [`Pipeline2d::calls_in_layer`] 出提交。  # 口径（与契约 `LayerPaint` 一致）  1. `LayerPaint.transform` 把**本层局部坐标**映射到父层坐标，`clip` 是本层局部坐标下的 矩形；合成端已把祖先链折进这份视图，故本层只压栈、不翻图层树。 2. 栈底那层的父坐标系就是像素空间，由 [`LayerStack::new`] 的 `to_pixel` 给出 （通常是「客户区 pt → 像素」的视口映射；没有额外缩放时给 [`AffineTransform::IDENTITY`]）。 3. 累积变换 = `本层 transform * 父级累积`（契约 §2.2 行向量左乘，`A * B` 即先 A 后 B）； 本层 `clip` 的四个角按累积变换落到像素空间取轴对齐外接盒，再与父级累积裁剪求交。 旋转 / 斜切下这是**保守超集**——只可能多画几像素边，不会把该画的裁掉。 4. 变换把矩形压成零面积（奇异矩阵）或映射出非有限值时，本层按「已裁空」处理： [`LayerStack::clipped_away`] 为真、`calls_in_layer` 一条提交都不出。 5. 压栈超过 `MAX_LAYER_DEPTH`（64 层）显式返回 `Unsupported`，不静默丢层。  判据：本模块仍不碰像素——这里只算矩阵与矩形。

```rust
LayerStack::new(to_pixel: AffineTransform) -> Self
```
✅️完成 · 新建空栈；`to_pixel` 是**栈底那层的父坐标系 → 像素空间**的映射。

```rust
LayerStack::depth(&self) -> usize
```
✅️完成 · 当前栈深（0 = 还没压层，等价于「整块视口」）。

```rust
LayerStack::local_to_pixel(&self) -> AffineTransform
```
✅️完成 · 当前层局部坐标 → 像素空间的累积变换；空栈时就是 `to_pixel`。

```rust
LayerStack::clip(&self) -> Option<Rect2D>
```
✅️完成 · 当前累积裁剪（像素空间）；`None` = 不裁（只受视口约束）。  已被祖先裁空时也返回 `None`——要看「是不是彻底看不见」用 [`clipped_away`](Self::clipped_away)。

```rust
LayerStack::clipped_away(&self) -> bool
```
✅️完成 · 是否已被本层或祖先裁空（整层不可见）。

```rust
LayerStack::layers(&self) -> impl Iterator<Item = &LayerPaint>
```
✅️完成 · 已压各层的契约视图（自底向顶），只读。

```rust
LayerStack::push(&mut self, paint: &LayerPaint) -> RenderResult<()>
```
✅️完成 · 压一层：按本层 `transform` / `clip` 折出像素空间视图。  超过 `MAX_LAYER_DEPTH`（64 层）返回 `Unsupported`（指名缺什么），栈不变。

```rust
LayerStack::pop(&mut self) -> Option<LayerPaint>
```
✅️完成 · 弹一层，把该层的契约视图原样还回去；空栈返回 `None`（不 panic）。

## `l1_geom23_render::pipeline_3d`

文件：`src/05_pipeline_3d/01_pipeline.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct ViewDesc
```
成员：`camera`, `z_order`, `viewport`, `wants_raytrace`
✅️完成 · 一个视口的提交描述。

```rust
union(lhs: Rect2D, rhs: Rect2D) -> Rect2D
```
✅️完成 · 两个矩形的并集（最小外接矩形；转发 `geom23_math::vec2::union_rect`）。

```rust
struct ViewGroup
```
成员：`camera`, `views`, `raytrace`, `bounds`
✅️完成 · 一组共享同一相机的视图（可合并为一次视图变换 + 多次提交）。

```rust
struct Pipeline3d
```
✅️完成 · 3D 管线（无状态）。

```rust
Pipeline3d::passes() -> Vec<PassDesc>
```
✅️完成 · 本管线在图里占的 pass：几何 + 着色。

```rust
Pipeline3d::plan(views: &[ViewDesc]) -> Vec<ViewGroup>
```
✅️完成 · 按相机分组：z_order 升序稳定排序后，同相机的相邻视图进同一组。

```rust
Pipeline3d::raytrace_groups(groups: &[ViewGroup]) -> Vec<&ViewGroup>
```
✅️完成 · 需要走路径追踪的组（`RendererKind::PathTrace` 的派发入口）。

```rust
Pipeline3d::frame_bounds(groups: &[ViewGroup]) -> Option<Rect2D>
```
✅️完成 · 整帧所有视口的总包围盒；没有视图时返回 `None`（空帧不该开渲染区）。

## `l1_geom23_render::material`

文件：`src/06_shader/01_material.rs` · 共 39 条（✅️完成 39 / ❌️骨架 0；类型 4 / 函数 32 / 常量 3 / 再导出 0）

```rust
const PREVIEW_SURFACE: &str = "UsdPreviewSurface"
```
✅️完成 · 本期唯一支持的表面着色器（`UsdPreviewSurface`）。

```rust
const REQUIRED_INPUTS: [&str; 1] = ["diffuseColor"]
```
✅️完成 · `UsdPreviewSurface` 的必需输入：缺一个就编译不过。

```rust
enum InputKind
```
成员：`Scalar`, `Color`, `Vector`
✅️完成 · 输入的取值类型。

```rust
InputKind::accepts(self, input: ShaderInput) -> bool
```
✅️完成 · 该类型是否接受这个取值（纹理对任何输入都合法，单独判）。

```rust
InputKind::label(self) -> &'static str
```
✅️完成 · 中文名（报错信息用）。

```rust
struct InputSpec
```
成员：`name`, `kind`, `range`
✅️完成 · 一条 `UsdPreviewSurface` 输入的规格。  只留「名字 / 取值类型 / 值域」三件算法性元数据；**默认值不在这里**——按看板裁定， 规范输入名与默认值的真值在契约 `PreviewSurfaceInputs`，本层从契约投影（见 [`default_input`]）。

```rust
const PREVIEW_INPUTS: [InputSpec; 14] = …
```
✅️完成 · `UsdPreviewSurface` 的全部输入规格（名字、类型、值域）。  值域依据 USD 规范：`metallic` / `roughness` / `clearcoat` / `clearcoatRoughness` / `opacity` / `opacityThreshold` / `occlusion` 都在 `0..=1`，`ior` 从 1 起。 名字集合必须与契约 `PREVIEW_SURFACE_INPUTS` 相同（有锚点测试锁住）。

```rust
default_input(name: &str) -> Option<ShaderInput>
```
✅️完成 · 未绑定时该输入的取值：**从契约默认值投影**，本层不再自存一份 USD 默认表。

```rust
struct PreviewSurface
```
成员：`inputs`
✅️完成 · 解析后的一条 `UsdPreviewSurface` 取值：**直接持契约 `PreviewSurfaceInputs`**。  不再另立 14 个同义字段（§10-12「一个名词一处定义」）：`diffuseColor` 对应 `base_color`、`normal` 对应常量法线 `normal`，法线贴图对应 `normal_texture`。

```rust
PreviewSurface::defaults() -> Self
```
✅️完成 · 按 USD 默认值构造（未绑定任何输入时的取值，真值在契约）。

```rust
PreviewSurface::from_inputs(inputs: PreviewSurfaceInputs) -> Self
```
✅️完成 · 由契约输入直接构造（单向适配：调用方已在契约侧备好数据时走这里）。

```rust
PreviewSurface::base_color(&self) -> Color4
```
✅️完成 · 基础色（线性、非预乘；alpha 也来自这里）。

```rust
PreviewSurface::emissive_color(&self) -> Color4
```
✅️完成 · 自发光色。

```rust
PreviewSurface::specular_color(&self) -> Color4
```
✅️完成 · 镜面反射色（`use_specular_workflow = 1` 时才用）。

```rust
PreviewSurface::use_specular_workflow(&self) -> bool
```
✅️完成 · 是否走「镜面色 + 光泽度」的传统工作流。

```rust
PreviewSurface::metallic(&self) -> f64
```
✅️完成 · 金属度。

```rust
PreviewSurface::roughness(&self) -> f64
```
✅️完成 · 粗糙度。

```rust
PreviewSurface::clearcoat(&self) -> f64
```
✅️完成 · 清漆层强度。

```rust
PreviewSurface::clearcoat_roughness(&self) -> f64
```
✅️完成 · 清漆层粗糙度。

```rust
PreviewSurface::opacity(&self) -> f64
```
✅️完成 · 不透明度。

```rust
PreviewSurface::opacity_threshold(&self) -> f64
```
✅️完成 · alpha 测试阈值（`opacity < 阈值` 的像素整块丢弃）。

```rust
PreviewSurface::ior(&self) -> f64
```
✅️完成 · 折射率。

```rust
PreviewSurface::occlusion(&self) -> f64
```
✅️完成 · 环境光遮蔽系数（1 = 不遮）。

```rust
PreviewSurface::normal(&self) -> [f64; 3]
```
✅️完成 · 常量法线（切线空间，`(0,0,1)` 即不扰动）。

```rust
PreviewSurface::displacement(&self) -> [f64; 3]
```
✅️完成 · 位移量。

```rust
PreviewSurface::is_opaque(&self) -> bool
```
✅️完成 · 该表面是否完全不透明（`opacity >= 1`），后端可据此省掉混合。

```rust
PreviewSurface::is_alpha_tested(&self) -> bool
```
✅️完成 · 该表面是否会触发 alpha 测试。

```rust
PreviewSurface::textured_slots(&self) -> Vec<&'static str>
```
✅️完成 · 这份材质接了哪些贴图通道（USD 规范输入名，按 `PREVIEW_SURFACE_INPUTS` 顺序；空 = 纯常量）。

```rust
PreviewSurface::require_sampler<'a>( &self, sampler: Option<&'a dyn TextureSampler>, ) -> core::result::Result<Option<&'a dyn TextureSampler>, ContractError>
```
✅️完成 · CPU 执行链的采样注入口：`sampler` 是上层（l4 / 产品壳，实现方 `geom23_image`）注入的 [`TextureSampler`]。接了贴图却没注入 → 显式 `Unsupported` 并**指名缺哪条通道**（不静默 回退常量值）；没接贴图时返回 `Ok` 原样。  GPU 后端（Vulkan / GLES）直接对驻留贴图自采，不走这条注入口。

```rust
PreviewSurface::resolve_at( &self, uv: [f32; 2], sampler: &dyn TextureSampler, ) -> core::result::Result<Self, ContractError>
```
✅️完成 · 命中点逐像素采样（CPU 执行链）：把 13 个纹理位里已接的绑定按 `uv` 采样成一份常量取值。  通道取路与色彩空间解码归 [`TextureSampler`]（出参线性、非预乘）；标量通道取 `.r`， 颜色通道取 `.r/.g/.b`；法线贴图按切线空间 `(r,g,b)·2−1` 写进 `normal`；置换贴图取 `(r,g,b)` 三路写进 `displacement`。采样结果写回后所有纹理位清空（已烘焙成常量）。 句柄未登记 / 已驱逐（取样返回 `None`）显式报错并指名通道。

```rust
struct MaterialCache
```
✅️完成 · 材质缓存：描述 → 程序句柄 + 解析后的取值。

```rust
MaterialCache::new() -> Self
```
✅️完成 · 空缓存。

```rust
MaterialCache::len(&self) -> usize
```
✅️完成 · 已编译的程序数。

```rust
MaterialCache::is_empty(&self) -> bool
```
✅️完成 · 是否还没编译过任何材质。

```rust
MaterialCache::program_of(&self, desc: &MaterialDesc) -> Option<ShaderProgram>
```
✅️完成 · 查已编译的程序（不编译）。

```rust
MaterialCache::desc_of(&self, program: ShaderProgram) -> Option<&MaterialDesc>
```
✅️完成 · 查程序对应的描述（诊断面板展示用）。

```rust
MaterialCache::surface_of(&self, program: ShaderProgram) -> Option<&PreviewSurface>
```
✅️完成 · 查程序解析出的取值（缺省已补齐）。

```rust
MaterialCache::textured_of(&self, program: ShaderProgram) -> Option<&[&'static str]>
```
✅️完成 · 查程序里哪几条通道接了纹理（按绑定顺序，后端据此决定采样）。

```rust
MaterialCache::spec(name: &str) -> Option<&'static InputSpec>
```
✅️完成 · 查一条输入的规格。

## `l1_geom23_render::raytrace`

文件：`src/07_raytrace/01_core.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 3 / 函数 14 / 常量 0 / 再导出 0）

```rust
area(tile: PixelRect) -> u64
```
✅️完成 · 瓦片像素数（契约 `PixelRect` 不带算法，面积按 §10-3 留实现侧）。

```rust
contains(tile: PixelRect, x: u32, y: u32) -> bool
```
✅️完成 · 该像素是否落在瓦片内（左闭右开）。

```rust
plan(extent: Extent2D, tile: u32) -> Result<Vec<PixelRect>>
```
✅️完成 · 按 `tile` 边长切瓦片；`extent` 有零边或 `tile == 0` 一律 `Unsupported`。  返回顺序即派发顺序（蛇形），最后一行/列可以是残片。

```rust
struct Dispatch
```
✅️完成 · 一次派发：瓦片表 + 提交上限。

```rust
Dispatch::new(extent: Extent2D, tile: u32) -> Result<Self>
```
✅️完成 · 切瓦片并把并行上限默认成 1（先由调用方按后端能力改）。

```rust
Dispatch::tiles(&self) -> &[PixelRect]
```
✅️完成 · 瓦片表（派发顺序）。

```rust
Dispatch::len(&self) -> usize
```
✅️完成 · 瓦片数。

```rust
Dispatch::is_empty(&self) -> bool
```
✅️完成 · 是否没有瓦片（构造期已排掉空视口，正常恒为 `false`）。

```rust
Dispatch::max_in_flight(&self) -> u32
```
✅️完成 · 同时最多提交几块（GPU 内核的 in-flight 上限）。

```rust
Dispatch::set_max_in_flight(&mut self, value: u32)
```
✅️完成 · 设置 in-flight 上限；0 视为 1。

```rust
Dispatch::covered_pixels(&self) -> u64
```
✅️完成 · 覆盖像素总数（应恒等于视口面积，供快照测试断言不漏不重）。

```rust
Dispatch::waves(&self) -> Vec<core::ops::Range<usize>>
```
✅️完成 · 按 `max_in_flight` 把瓦片切成波次（每波最多这么多个一起飞）。  返回每波在 `tiles()` 里的下标区间，波次顺序即派发顺序。

```rust
Dispatch::execute<E: TileExecutor>(&self, executor: &mut E) -> Result<Vec<TileTiming>>
```
✅️完成 · 逐瓦片跑一遍执行器，按派发顺序返回每块的耗时。  失败立即中断：已经跑完的瓦片计时照样返回不了（`Err` 只带错误本身）， 因为半帧结果不该被当成一帧上屏。

```rust
trait TileExecutor
```
✅️完成 · 一块瓦片的执行方（CPU 基线 / GPU 内核各自实现）。

```rust
TileExecutor::execute(&mut self, tile: PixelRect) -> Result<()>
```
✅️完成 · 把这一块瓦片画出来；失败即整帧失败。

```rust
struct TileTiming
```
成员：`tile`, `elapsed_ms`
✅️完成 · 一块瓦片的耗时（接性能面板）。

```rust
total_ms(timings: &[TileTiming]) -> f64
```
✅️完成 · 一轮派发的总耗时（各瓦片之和）。

## `l1_geom23_render::presenter`

文件：`src/08_present/01_presenter.rs` · 共 41 条（✅️完成 41 / ❌️骨架 0；类型 8 / 函数 33 / 常量 0 / 再导出 0）

```rust
struct FrameView<'a>
```
成员：`extent`, `texels`
✅️完成 · 一帧线性像素的只读取用面（行主序交错 RGBA、f32、线性、非预乘，§2.3）。

```rust
trait PixelSource
```
✅️完成 · 按句柄取像素的通道（由持像素的一方实现）。

```rust
PixelSource::frame(&self, image: PixelBufferHandle) -> Option<FrameView<'_>>
```
✅️完成 · 取一帧只读像素；句柄无效或已释放返回 `None`。

```rust
struct FrameBufferSource
```
✅️完成 · 可直接换像素的 [`PixelSource`] 实现：把整帧 `Vec<f32>` 移进来，换帧时用 [`Self::replace`] **零拷贝**把旧缓冲换回去给调用方复用（上屏与渲染各自持有缓冲乒乓，不每帧复制十几 MB）。

```rust
FrameBufferSource::new(extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>) -> Self
```
✅️完成 · 用现有像素缓冲新建；尺寸与长度不符时不报错，`frame` 会把它当无效帧返回 `None`。

```rust
FrameBufferSource::replace(&mut self, extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>) -> Vec<f32>
```
✅️完成 · 换入一帧像素，返回旧缓冲（容量 / 长度由调用方继续复用）。

```rust
FrameBufferSource::extent(&self) -> Extent2D
```
✅️完成 · 当前像素缓冲尺寸与句柄。

```rust
FrameBufferSource::handle(&self) -> PixelBufferHandle
```
✅️完成 · 当前像素句柄。

```rust
FrameBufferSource::into_parts(self) -> (Extent2D, PixelBufferHandle, Vec<f32>)
```
✅️完成 · 解构出当前像素（供重建上屏器时无损迁移）。

```rust
enum EncodeDepth
```
成员：`Eight`, `Sixteen`
✅️完成 · 编码位深。

```rust
EncodeDepth::bytes_per_channel(self) -> usize
```
✅️完成 · 每通道字节数。

```rust
EncodeDepth::max_value(self) -> u32
```
✅️完成 · 每通道满量程（8 位 255、16 位 65535）。

```rust
enum PixelByteOrder
```
成员：`Rgba`, `Bgra`
✅️完成 · 8 位编码输出的字节通道顺序。  默认 [`PixelByteOrder::Rgba`] 与历史编码口径、`encode_srgb` 单测一致； Windows 32bpp DIB / GDI 直接消费的是 BGRA，引擎的零拷贝上屏路径可在编码阶段 就排成 [`PixelByteOrder::Bgra`]，省掉宿主侧每像素一次的 R/B 交换遍历。

```rust
struct EncodedFrame
```
成员：`extent`, `depth`, `bytes`
✅️完成 · 编码好的一帧：供交换链写入的最终字节。

```rust
EncodedFrame::channels(&self) -> usize
```
✅️完成 · 通道数（固定 RGBA = 4）。

```rust
EncodedFrame::row_bytes(&self) -> usize
```
✅️完成 · 每行字节数。

```rust
EncodedFrame::byte_len(&self) -> usize
```
✅️完成 · 预期字节数。

```rust
trait DisplayEncoder
```
✅️完成 · 交换链写入方（后端实现方注入）。

```rust
DisplayEncoder::encode(&mut self, frame: &EncodedFrame) -> Result<()>
```
✅️完成 · 把一帧编码后的字节交给交换链。

```rust
DisplayEncoder::encode_mut(&mut self, frame: &mut EncodedFrame) -> Result<()>
```
✅️完成 · 与 [`Self::encode`] 相同，但允许编码器把字节缓冲移动走。  调用方在编码成功后会通过 [`PresenterImpl::return_encoded_buffer`] 收回缓冲； 默认实现仍走引用拷贝，自定义交换链可借此避免每帧复制整幅 sRGB 数据。

```rust
linear_to_srgb(value: f32) -> f32
```
✅️完成 · 线性 → sRGB 传递函数（`geom23_math::transfer` 的钳位薄包装，IEC 61966-2-1）。  上屏编码把输入夹到 `0..=1` 后调用共享实现，本层不再自留分段公式。

```rust
encode_srgb(view: &FrameView<'_>, depth: EncodeDepth) -> Result<EncodedFrame>
```
✅️完成 · 把一帧线性像素编码成上屏字节。  rgb 三通道过 sRGB 传递函数；**alpha 是线性不透明度，不做传递函数**（§2.3 非预乘）。 尺寸与样本数不符、或含非有限值，报错而不是静默产出花屏。

```rust
encode_srgb_into( view: &FrameView<'_>, depth: EncodeDepth, out: &mut Vec<u8>, ) -> Result<()>
```
✅️完成 · 同 [`encode_srgb`]，但把编码字节写入调用方复用的 `out`（长度按帧尺寸重设，容量跨帧复用， 省每帧重新分配 / 清零 2 MB 输出缓冲）；失败时 `out` 内容不作保证。

```rust
encode_srgb_into_order( view: &FrameView<'_>, depth: EncodeDepth, order: PixelByteOrder, out: &mut Vec<u8>, ) -> Result<()>
```
✅️完成 · 同 [`encode_srgb_into`]，但可指定输出通道顺序（Windows 上屏用 [`PixelByteOrder::Bgra`]， 编码阶段直接排成 GDI 32bpp DIB 的内存顺序，免宿主二次换色）。  目前 BGRA 仅支持 8 位编码；16 位 HDR 链仍只产出 RGBA。

```rust
encode_srgb_into_slice( view: &FrameView<'_>, depth: EncodeDepth, order: PixelByteOrder, out: &mut [u8], ) -> Result<()>
```
✅️完成 · 把编码结果直接写入调用方给定的**定长**输出切片（例如 Windows DIB section 的位内存）。  与 [`encode_srgb_into_order`] 不同，这里不做 `resize`（DIB 由宿主按帧尺寸创建）， 调用方必须保证 `out.len()` 恰好等于 `width × height × 4 × 每通道字节数`； 长度不符返回 [`RenderError::Layout`]。

```rust
struct PresenterImpl
```
✅️完成 · 上屏器。

```rust
PresenterImpl::new() -> Self
```
✅️完成 · 新建：默认 `Fifo`、8 位编码、没有像素取用面与编码器（上屏会报 `Unsupported`）。

```rust
PresenterImpl::with_encoder(mut self, encoder: Box<dyn DisplayEncoder + Send>) -> Self
```
✅️完成 · 带交换链写入方新建。

```rust
PresenterImpl::with_source(mut self, source: Box<dyn PixelSource + Send>) -> Self
```
✅️完成 · 带像素取用面新建。

```rust
PresenterImpl::with_frame_buffer( mut self, extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>, ) -> Self
```
✅️完成 · 带可换像素缓冲新建（与 [`Self::with_source`] 二选一，内置源优先）。

```rust
PresenterImpl::replace_frame_buffer( &mut self, extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>, ) -> Option<Vec<f32>>
```
✅️完成 · 换入新一帧像素，返回旧缓冲；未内置可换缓冲时返回 `None`。

```rust
PresenterImpl::take_frame_buffer(&mut self) -> Option<(Extent2D, PixelBufferHandle, Vec<f32>)>
```
✅️完成 · 取出内置像素缓冲（重建上屏器 / 释放时用）；未内置时返回 `None`。

```rust
PresenterImpl::return_encoded_buffer(&mut self, bytes: Vec<u8>)
```
✅️完成 · 收回上一次成功编码后被交换链或引擎取走的字节缓冲，供下一帧复用。  只有编码成功且编码器通过 [`DisplayEncoder::encode_mut`] 移走了字节时， 内部 scratch 才是空的；其它路径会在 `present` 内自行保留缓冲。

```rust
PresenterImpl::with_depth(mut self, depth: EncodeDepth) -> Self
```
✅️完成 · 指定位深。

```rust
PresenterImpl::encodings(&self) -> u64
```
✅️完成 · 已完成的显示编码次数（每次成功上屏恰好 +1，供「只做一次」的验收）。

```rust
PresenterImpl::presented(&self) -> u64
```
✅️完成 · 成功上屏的帧数。

```rust
PresenterImpl::dropped(&self) -> u64
```
✅️完成 · 因次优 / 待重建而丢掉的帧数（`Suboptimal` 计数）。

```rust
PresenterImpl::depth(&self) -> EncodeDepth
```
✅️完成 · 当前位深。

```rust
PresenterImpl::generation(&self) -> Option<Generation>
```
✅️完成 · 当前认定的代次。

```rust
PresenterImpl::needs_reconfigure(&self) -> bool
```
✅️完成 · 是否在等 `reconfigure`。

```rust
PresenterImpl::present_into( &mut self, lease: &SurfaceLease, image: PixelBufferHandle, out: &mut [u8], order: PixelByteOrder, ) -> Result<PresentOutcome>
```
✅️完成 · 把当前帧以指定通道顺序**直接编码进调用方给定的定长缓冲**（如 Windows DIB 位内存）， 不经过内部 `scratch_bytes`，也不调用 [`DisplayEncoder`] 槽位。  代次/尺寸/像素校验、计数口径与 [`Presenter::present`] 完全一致：成功时 `encodings` 与 `presented` 各加一；`Skipped`/`Suboptimal` 不编码、不计成功。 调用方负责随后把缓冲上屏，并在帧间复用同一块 DIB/切片。

## `l1_geom23_render::frame`

文件：`src/09_frame/01_stage.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 3 / 函数 4 / 常量 3 / 再导出 0）

```rust
const SUBMIT_WORK: &str = "geom23_render.submit"
```
✅️完成 · 提交阶段的工作名（登记在 `StageKind::Render`）。

```rust
const PRESENT_WORK: &str = "geom23_render.present"
```
✅️完成 · 上屏阶段的工作名（登记在 `StageKind::Present`）。

```rust
struct StageWorkSpec
```
成员：`kind`, `name`, `deps`
✅️完成 · 一件待登记的工作：阶段、全局唯一名字、同阶段依赖。

```rust
const STAGE_WORKS: [StageWorkSpec; 2] = [ StageWorkSpec { kind: StageKind::Render, name: SUBMIT_WORK, deps: &[], }, StageWorkSpec { kind: StageKind::Present, name: PRESENT_WORK, deps: &[], }, ]
```
✅️完成 · 本库要登记的全部工作，数组顺序即登记顺序。

```rust
struct SubmitReport
```
成员：`submitted`, `fence`, `dropped`
✅️完成 · 一次提交阶段的结果。

```rust
SubmitReport::is_dropped(&self) -> bool
```
✅️完成 · 本帧是否被整帧丢掉（票过期或 fence 未就绪）。

```rust
enum DropReason
```
成员：`StaleTicket`, `FencePending`
✅️完成 · 整帧丢弃的原因。

```rust
submit_frame( backend: &mut dyn RenderBackend, lease: &SurfaceLease, ticket: SurfaceTicket, submissions: &[RenderSubmission<'_>], ) -> SubmitReport
```
✅️完成 · 提交阶段入口：先验帧票，再轮询 fence，都合格才按序逐条提交。  参数： - `backend`：本帧使用的渲染后端（由宿主持有，含交换链与 fence 状态）； - `lease`：本帧的 Surface 租约（票的比对基准）； - `ticket`：调度时抓的票（只有代次与尺寸，可跨线程）； - `submissions`：本帧的提交清单，顺序即提交顺序（层序由各条自带 `z_order` 表达）。  返回：投递条数、轮询到的 fence、丢帧原因。

```rust
submit_frame_for_ctx( backend: &mut dyn RenderBackend, lease: &SurfaceLease, ctx: &geom23_contracts::frame::FrameCtx, submissions: &[RenderSubmission<'_>], ) -> SubmitReport
```
✅️完成 · 契约 `FrameCtx` 口径的提交入口：帧票直接读 `ctx.ticket`（看板 `## geom23_contracts`「删 `FrameCtx.lease`」裁定的落地面——`FrameCtx` 上唯一的租约快照口径就是 `ticket`）。  口径： - `ctx.ticket` 为空（本帧没登记 Surface）→ 整帧丢（`StaleTicket`，票记现价），不碰后端； - 有票 → 与 [`submit_frame`] 完全同一套 `SurfaceTicket::matches` 自检（代次 / 尺寸不符、 提交自带代次与票不一致都整帧丢）。

```rust
present_frame( presenter: &mut dyn Presenter, lease: &SurfaceLease, ticket: SurfaceTicket, image: PixelBufferHandle, ) -> Result<PresentOutcome>
```
✅️完成 · 上屏阶段入口：验票通过后把本帧像素交给 `Presenter`。  票与租约不符时**不进** `Presenter`：代次变了返 `StaleGeneration`，只有尺寸变了返 `Layout`（`context` 固定 `"surface ticket extent"`，两个数字是像素总数）。 票合格后 `Presenter` 自己回 `Skipped` / `Suboptimal` 的情况本层一律不改写。

