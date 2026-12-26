# l4_geom23_viz API

模块 9 个 / 函数 95 个 / 类型 22 个 / 常量 2 个 / 再导出 8 个；✅️完成 127 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l4_geom23_viz`](#l4_geom23_viz) | 8 | 8 | 0 | 0 | 0 | 0 | 8 |
| [`l4_geom23_viz::error`](#l4_geom23_vizerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l4_geom23_viz::dataset`](#l4_geom23_vizdataset) | 34 | 34 | 0 | 6 | 28 | 0 | 0 |
| [`l4_geom23_viz::filter`](#l4_geom23_vizfilter) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l4_geom23_viz::lut`](#l4_geom23_vizlut) | 19 | 19 | 0 | 3 | 16 | 0 | 0 |
| [`l4_geom23_viz::mapper`](#l4_geom23_vizmapper) | 20 | 20 | 0 | 3 | 15 | 2 | 0 |
| [`l4_geom23_viz::actor`](#l4_geom23_vizactor) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`l4_geom23_viz::pipeline`](#l4_geom23_vizpipeline) | 28 | 28 | 0 | 4 | 24 | 0 | 0 |
| [`l4_geom23_viz::scene`](#l4_geom23_vizscene) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |

## `l4_geom23_viz`

文件：`src/lib.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 8）

```rust
pub use actor::{Actor, Representation};
```
✅️完成

```rust
pub use dataset::{Array, AttributeData, Cell, CellRecord, DataSet, Values};
```
✅️完成

```rust
pub use error::{VizError, VizResult};
```
✅️完成

```rust
pub use filter::FilterSpec;
```
✅️完成

```rust
pub use lut::{ColorBar, LookupTable, TableId};
```
✅️完成

```rust
pub use mapper::{DisplayMesh, PolyDataMapper, ScalarSource};
```
✅️完成

```rust
pub use pipeline::{NodeId, NodeRole, Pipeline, UpdateReport};
```
✅️完成

```rust
pub use scene::{add_actor, remove_actor, ActorNodes};
```
✅️完成

## `l4_geom23_viz::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum VizError
```
成员：`BadDomain`, `EmptyRange`, `Unsupported`
✅️完成 · viz 层错误。

```rust
type VizResult<T> = std::result::Result<T, VizError>
```
✅️完成 · 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

## `l4_geom23_viz::dataset`

文件：`src/02_dataset/01_dataset.rs` · 共 34 条（✅️完成 34 / ❌️骨架 0；类型 6 / 函数 28 / 常量 0 / 再导出 0）

```rust
enum Values
```
成员：`Scalars`, `Vectors`, `Normals`, `Indices`
✅️完成 · 属性数组的值域。

```rust
Values::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
Values::is_empty(&self) -> bool
```
✅️完成 · 没有元素。

```rust
Values::as_scalars(&self) -> Vec<f64>
```
✅️完成 · 逐元素数值：标量原样，向量 / 法线取欧氏长度（`科学数据可视化.md` §9「向量默认按长度着色」）， 下标按 `f64` 展开。

```rust
struct Array
```
成员：`name`, `values`
✅️完成 · 一条属性数组：名字 + 值域。

```rust
Array::scalars(name: impl Into<String>, values: Vec<f64>) -> Self
```
✅️完成 · 标量数组。

```rust
Array::vectors(name: impl Into<String>, values: Vec<[f64; 3]>) -> Self
```
✅️完成 · 向量数组。

```rust
Array::normals(name: impl Into<String>, values: Vec<[f64; 3]>) -> Self
```
✅️完成 · 法线数组。

```rust
Array::indices(name: impl Into<String>, values: Vec<u64>) -> Self
```
✅️完成 · 下标数组。

```rust
Array::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
Array::is_empty(&self) -> bool
```
✅️完成 · 没有元素。

```rust
Array::range(&self) -> Option<[f64; 2]>
```
✅️完成 · 数值范围 `[min, max]`：按 [`Values::as_scalars`] 取数，非有限值不参与； 没有有限值返回 `None`。

```rust
struct AttributeData
```
成员：`point`, `cell`
✅️完成 · 属性数据：点属性 + 单元属性。

```rust
AttributeData::point_array(&self, name: &str) -> Option<&Array>
```
✅️完成 · 按名字取点属性。

```rust
AttributeData::cell_array(&self, name: &str) -> Option<&Array>
```
✅️完成 · 按名字取单元属性。

```rust
enum Cell
```
成员：`Line`, `Triangle`, `Quad`, `Polygon`, `Tetra`, `Hexahedron`, `Wedge`, `Pyramid`, `Vertex`
✅️完成 · 单元类型（VTK 口径）。

```rust
Cell::point_count(self) -> Option<usize>
```
✅️完成 · 一个单元的点数；`Polygon` 不固定返回 `None`。

```rust
Cell::vtk_name(self) -> &'static str
```
✅️完成 · VTK 类名（错误信息与文档用）。

```rust
Cell::accepts(self, count: usize) -> bool
```
✅️完成 · 点下标个数是否合法（`Polygon` 至少 3 个）。

```rust
struct CellRecord
```
成员：`kind`, `points`
✅️完成 · 非结构网格的一个单元：类型 + 组成点的下标（顺序按 VTK 单元顶点约定）。

```rust
CellRecord::new(kind: Cell, points: Vec<u32>) -> Result<Self>
```
✅️完成 · 构造并校验点数与类型匹配。

```rust
enum DataSet
```
成员：`Image`, `Structured`, `Unstructured`, `PolyData`
✅️完成 · 数据集（VTK 四类，`科学数据可视化.md` §5）。

```rust
DataSet::image( dims: [usize; 3], origin: [f64; 3], spacing: [f64; 3], data: AttributeData, ) -> Result<Self>
```
✅️完成 · 规则体数据构造：`dims` 每个 ≥ 1、`origin` 有限、`spacing` 有限且非零。

```rust
DataSet::poly_data( points: Vec<[f64; 3]>, polys: Vec<Vec<u32>>, lines: Vec<Vec<u32>>, verts: Vec<Vec<u32>>, data: AttributeData, ) -> Self
```
✅️完成 · 多边形表面数据构造（表面数据的点 / 面 / 线 / 点单元直接给）。

```rust
DataSet::kind_name(&self) -> &'static str
```
✅️完成 · 数据集类型名（VTK 口径）。

```rust
DataSet::data(&self) -> &AttributeData
```
✅️完成 · 属性数据（只读）。

```rust
DataSet::data_mut(&mut self) -> &mut AttributeData
```
✅️完成 · 属性数据（可写）。

```rust
DataSet::point_count(&self) -> usize
```
✅️完成 · 点数（`Image` / `Structured` 为 `dims` 乘积）。

```rust
DataSet::cell_count(&self) -> usize
```
✅️完成 · 单元数（`Image` / `Structured` 为体素数；`PolyData` 为点单元 + 线单元 + 多边形单元）。

```rust
DataSet::grid_index(dims: [usize; 3], i: usize, j: usize, k: usize) -> usize
```
✅️完成 · 规则网格下标 `(i, j, k)` 对应的一维下标（`i` 最快）。

```rust
DataSet::point_at(&self, index: usize) -> Option<[f64; 3]>
```
✅️完成 · 第 `index` 个点的坐标；越界返回 `None`。`Image` 由规则现算。

```rust
DataSet::points(&self) -> Vec<[f64; 3]>
```
✅️完成 · 全部点的坐标（`Image` 按规则展开）。

```rust
DataSet::bounds(&self) -> Option<([f64; 3], [f64; 3])>
```
✅️完成 · 包围盒 `(min, max)`；没有点（或全为非有限坐标）返回 `None`。

```rust
DataSet::validate(&self) -> Result<()>
```
✅️完成 · 校验：属性数组长度与点数 / 单元数一致，全部单元下标落在点表内，非结构单元点数与类型匹配。

## `l4_geom23_viz::filter`

文件：`src/03_filter/01_filter.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
enum FilterSpec
```
成员：`ImageDataToUniformGrid`, `ImageReslice`, `BoxClipDataSet`, `ClipPolyData`, `ExtractGrid`, `ExtractEdges`, `GeometryFilter`, `Contour`, `MarchingCubes`, `DecimatePro`, `QuadricDecimation`, `SmoothPolyData`, `PolyDataNormals`, `Gradient`, `StreamTracer`
✅️完成 · 过滤器配置（变体名即 VTK 过滤器名，参数随种类给）。

```rust
FilterSpec::vtk_name(&self) -> &'static str
```
✅️完成 · VTK 过滤器名。

```rust
FilterSpec::is_wired(&self) -> bool
```
✅️完成 · 是否已接通（`false` = 执行时返回 `Unsupported`）。

```rust
apply(spec: &FilterSpec, input: &DataSet) -> Result<DataSet>
```
✅️完成 · 执行一条过滤器：输入数据集 → 输出新数据集。未接通的种类明确返回 `Unsupported`。

## `l4_geom23_viz::lut`

文件：`src/04_lut/01_lut.rs` · 共 19 条（✅️完成 19 / ❌️骨架 0；类型 3 / 函数 16 / 常量 0 / 再导出 0）

```rust
enum TableId
```
成员：`Hue`, `Grayscale`
✅️完成 · 颜色表编号。

```rust
TableId::default_table() -> Self
```
✅️完成 · 默认（VTK 色相表）。

```rust
TableId::name(self) -> &'static str
```
✅️完成 · 表名。

```rust
TableId::color_at(self, t: f64) -> [f32; 4]
```
✅️完成 · 表在归一化位置 `t`（`0..=1`）处的颜色（线性 RGBA，非预乘）。

```rust
struct LookupTable
```
成员：`table`, `range`, `invert`, `nan_color`
✅️完成 · 查找表（`科学数据可视化.md` §9 的数据模型）。

```rust
LookupTable::hue() -> Self
```
✅️完成 · 默认查找表（色相表、范围取数据）。

```rust
LookupTable::new(table: TableId) -> Self
```
✅️完成 · 指定颜色表的查找表。

```rust
LookupTable::with_range(mut self, range: [f64; 2]) -> Self
```
✅️完成 · 显式指定数值范围（链式写法）。

```rust
LookupTable::inverted(mut self) -> Self
```
✅️完成 · 翻转颜色顺序（链式写法）。

```rust
LookupTable::effective_range(&self, data_range: [f64; 2]) -> Result<[f64; 2]>
```
✅️完成 · 生效范围：显式 `range` 优先；否则取传入的数据范围。两端必须有限且 `min <= max`。

```rust
LookupTable::map(&self, value: f64, data_range: [f64; 2]) -> Result<[f32; 4]>
```
✅️完成 · 单值映射：`data_range` 是当前数据的范围（`range` 为 `None` 时用它）。  `NaN` → `nan_color`；小于最小值取第一个颜色；大于最大值取最后一个颜色； `invert` 翻转颜色顺序。

```rust
LookupTable::map_values(&self, values: &[f64], data_range: [f64; 2]) -> Result<Vec<[f32; 4]>>
```
✅️完成 · 一组数值的映射（保持顺序）。

```rust
LookupTable::map_index(&self, index: u64) -> [f32; 4]
```
✅️完成 · 分类编号取色：按编号直接查表（不参与数值范围）：`256` 档色表上第 `index % 256` 档。

```rust
LookupTable::color_bar( &self, title: impl Into<String>, data_range: [f64; 2], steps: usize, ) -> Result<ColorBar>
```
✅️完成 · 图例（颜色条）：数据名称 + 生效数值范围 + `steps` 个等间隔刻度值与颜色。  `steps` 必须在 `2..=256`，否则 `BadDomain`；刻度值升序（含两端）， 颜色按当前 `invert` 取样，与图上颜色一致。

```rust
LookupTable::nan_color4(&self) -> Color4
```
✅️完成 · `nan_color` 的契约色形式。

```rust
struct ColorBar
```
成员：`title`, `range`, `values`, `colors`, `invert`
✅️完成 · 颜色条图例：数据名称、数值范围、等间隔刻度值与颜色（只描述，不排字）。

```rust
ColorBar::len(&self) -> usize
```
✅️完成 · 刻度条数。

```rust
ColorBar::is_empty(&self) -> bool
```
✅️完成 · 是否没有刻度（正常构造不会出现）。

```rust
to_color4(color: [f32; 4]) -> Color4
```
✅️完成 · `[f32; 4]` → 契约 `Color4`（线性、非预乘）。

## `l4_geom23_viz::mapper`

文件：`src/05_mapper/01_mapper.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 3 / 函数 15 / 常量 2 / 再导出 0）

```rust
const DEFAULT_COLOR: [f32; 4] = [0.9, 0.9, 0.9, 1.0]
```
✅️完成 · 不着色时的统一颜色（线性 RGBA，非预乘）。

```rust
const DISPLAY_COLOR_PRIMVAR: &str = "primvars:displayColor"
```
✅️完成 · 显示网格上的 primvar 名（逐顶点颜色，对齐 USD 口径）。

```rust
enum ScalarSource
```
成员：`Point`, `Cell`
✅️完成 · 着色属性取自点属性还是单元属性。

```rust
struct PolyDataMapper
```
✅️完成 · 多边形映射配置：取哪个属性、按点还是按单元、用哪张查找表。

```rust
PolyDataMapper::new() -> Self
```
✅️完成 · 不着色的映射（统一 [`DEFAULT_COLOR`]）。

```rust
PolyDataMapper::with_scalar(name: impl Into<String>) -> Self
```
✅️完成 · 按点属性 `name` 着色。

```rust
PolyDataMapper::with_cell_scalar(name: impl Into<String>) -> Self
```
✅️完成 · 按单元属性 `name` 着色。

```rust
PolyDataMapper::scalar(&self) -> Option<&str>
```
✅️完成 · 着色属性名（`None` = 不着色）。

```rust
PolyDataMapper::scalar_source(&self) -> ScalarSource
```
✅️完成 · 着色属性取自点还是单元。

```rust
PolyDataMapper::lookup_table(&self) -> &LookupTable
```
✅️完成 · 查找表。

```rust
PolyDataMapper::set_scalar(&mut self, name: Option<String>)
```
✅️完成 · 更换着色属性（`None` 关闭着色；来源与查找表保持不变）。

```rust
PolyDataMapper::set_scalar_source(&mut self, source: ScalarSource)
```
✅️完成 · 更换着色来源（点 / 单元）。

```rust
PolyDataMapper::set_lookup_table(&mut self, lut: LookupTable)
```
✅️完成 · 更换查找表（颜色表 / 数值范围 / 翻转）。

```rust
PolyDataMapper::map(&self, data: &DataSet) -> Result<DisplayMesh>
```
✅️完成 · 映射：数据集 → 显示网格（多边形 + 逐点颜色）。

```rust
struct DisplayMesh
```
成员：`points`, `polys`, `lines`, `verts`, `colors`, `scalar_name`, `scalar_range`
✅️完成 · 显示网格：映射的产物（点 + 单元 + 逐点颜色），可被多个角色共享。

```rust
DisplayMesh::point_count(&self) -> usize
```
✅️完成 · 点数。

```rust
DisplayMesh::poly_count(&self) -> usize
```
✅️完成 · 多边形数。

```rust
DisplayMesh::is_empty(&self) -> bool
```
✅️完成 · 没有点也没有单元。

```rust
DisplayMesh::bounds(&self) -> Option<([f64; 3], [f64; 3])>
```
✅️完成 · 包围盒 `(min, max)`；没有有限点返回 `None`。

```rust
DisplayMesh::to_mesh(&self, representation: Representation) -> Mesh
```
✅️完成 · 按角色的表示方式折成契约 `Mesh`（`points` + 单元 + `primvars:displayColor` 逐顶点颜色）。  - `Surface`：多边形；没有多边形时退到线，再退到点； - `Wireframe`：多边形与折线的边（去重后的两点单元）； - `Points`：被单元引用到的每个点一个单点单元（没有任何单元时取全部点）。

## `l4_geom23_viz::actor`

文件：`src/06_actor/01_actor.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
enum Representation
```
成员：`Surface`, `Wireframe`, `Points`
✅️完成 · 表示方式（VTK `SetRepresentation`）。

```rust
Representation::label(self) -> &'static str
```
✅️完成 · 名称（界面提示与错误信息用）。

```rust
struct Actor
```
成员：`position`, `scale`, `visible`, `representation`
✅️完成 · 角色：位置、缩放、可见性与表示方式（`科学数据可视化.md` §4「actor」）。

```rust
Actor::new() -> Self
```
✅️完成 · 默认角色（原点、无缩放、可见、画面）。

```rust
Actor::with_position(mut self, position: [f64; 3]) -> Self
```
✅️完成 · 设位置（链式）。

```rust
Actor::with_scale(mut self, scale: [f64; 3]) -> Self
```
✅️完成 · 设缩放（链式）。

```rust
Actor::with_representation(mut self, representation: Representation) -> Self
```
✅️完成 · 设表示方式（链式）。

```rust
Actor::hidden(mut self) -> Self
```
✅️完成 · 设为不可见（链式）。

```rust
Actor::validate(&self) -> Result<()>
```
✅️完成 · 校验：位置 / 缩放必须有限，缩放分量不得为 0。

## `l4_geom23_viz::pipeline`

文件：`src/07_pipeline/01_pipeline.rs` · 共 28 条（✅️完成 28 / ❌️骨架 0；类型 4 / 函数 24 / 常量 0 / 再导出 0）

```rust
struct NodeId( /// 节点在流程内的下标。 pub u32, )
```
✅️完成 · 流程节点编号（按创建顺序递增）。

```rust
enum NodeRole
```
成员：`Source`, `Filter`, `Mapper`, `Actor`
✅️完成 · 节点种类。

```rust
struct UpdateReport
```
成员：`recomputed`
✅️完成 · `update` 的结果：本次实际重算的节点（按计算顺序）。

```rust
UpdateReport::count(&self) -> usize
```
✅️完成 · 本次重算的节点数。

```rust
UpdateReport::is_empty(&self) -> bool
```
✅️完成 · 本次没有任何节点需要重算。

```rust
UpdateReport::contains(&self, node: NodeId) -> bool
```
✅️完成 · 某节点本次是否被重算。

```rust
struct Pipeline
```
✅️完成 · 可视化处理流程（数据源 → 过滤器 → 映射 → 角色）。

```rust
Pipeline::new() -> Self
```
✅️完成 · 空流程。

```rust
Pipeline::node_count(&self) -> usize
```
✅️完成 · 节点数。

```rust
Pipeline::add_source(&mut self, data: DataSet) -> NodeId
```
✅️完成 · 加一个数据源节点。

```rust
Pipeline::add_filter(&mut self, input: NodeId, spec: FilterSpec) -> Result<NodeId>
```
✅️完成 · 在数据集节点（数据源 / 过滤器）后加一个过滤器节点。

```rust
Pipeline::add_mapper(&mut self, input: NodeId, mapper: PolyDataMapper) -> Result<NodeId>
```
✅️完成 · 在数据集节点（数据源 / 过滤器）后加一个映射节点。

```rust
Pipeline::add_actor(&mut self, mapper: NodeId, actor: Actor) -> Result<NodeId>
```
✅️完成 · 在映射节点后加一个角色节点（同一映射可接多个角色）。

```rust
Pipeline::set_source_data(&mut self, node: NodeId, data: DataSet) -> Result<()>
```
✅️完成 · 替换数据源的数据（把该节点标脏；下游在下次 `update` 按版本号重算）。

```rust
Pipeline::set_filter(&mut self, node: NodeId, spec: FilterSpec) -> Result<()>
```
✅️完成 · 替换过滤器的配置。

```rust
Pipeline::mapper(&self, node: NodeId) -> Result<&PolyDataMapper>
```
✅️完成 · 映射节点的配置（只读）。

```rust
Pipeline::set_mapper(&mut self, node: NodeId, mapper: PolyDataMapper) -> Result<()>
```
✅️完成 · 替换映射的配置（着色属性 / 来源 / 查找表都经这里）。

```rust
Pipeline::set_lookup_table(&mut self, mapper: NodeId, lut: LookupTable) -> Result<()>
```
✅️完成 · 只换映射的查找表（保持「改颜色只动映射」这条路径；下游按版本号重算）。

```rust
Pipeline::actor(&self, node: NodeId) -> Result<&Actor>
```
✅️完成 · 角色节点的配置（只读）。

```rust
Pipeline::set_actor(&mut self, node: NodeId, actor: Actor) -> Result<()>
```
✅️完成 · 替换角色的配置。

```rust
Pipeline::update(&mut self) -> Result<UpdateReport>
```
✅️完成 · 按需重算：只算「配置版本变了」或「输入输出版本变了」的节点，返回本次重算清单。

```rust
Pipeline::dataset(&self, node: NodeId) -> Result<&DataSet>
```
✅️完成 · 节点的输出数据集（数据源 / 过滤器的结果；需先 `update`）。

```rust
Pipeline::display_mesh(&self, node: NodeId) -> Result<&DisplayMesh>
```
✅️完成 · 映射节点的输出显示网格（需先 `update`）。

```rust
Pipeline::actor_mesh(&self, actor: NodeId) -> Result<(&DisplayMesh, &Actor)>
```
✅️完成 · 角色节点的（上游映射的显示网格, 角色配置）——`scene` 装配时一步取齐。

```rust
Pipeline::role(&self, node: NodeId) -> Result<NodeRole>
```
✅️完成 · 节点种类。

```rust
Pipeline::inputs(&self, node: NodeId) -> Result<&[NodeId]>
```
✅️完成 · 节点的输入编号。

```rust
Pipeline::recompute_count(&self, node: NodeId) -> Result<u32>
```
✅️完成 · 节点累计重算次数（验收口径：数据改变后只有下游加一）。

```rust
Pipeline::output_version(&self, node: NodeId) -> Result<u64>
```
✅️完成 · 节点当前的输出版本号（每成功算一次加一；没算过为 0）。

## `l4_geom23_viz::scene`

文件：`src/08_scene/01_scene.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct ActorNodes
```
成员：`root`, `mesh`
✅️完成 · 一个角色在 3D 场景里的两个节点。

```rust
add_actor(scene: &mut Scene3d, mesh: &DisplayMesh, actor: &Actor) -> Result<ActorNodes>
```
✅️完成 · 把一个角色放进场景（挂到场景根节点下）：建 Xform 节点 + 网格子节点。

```rust
remove_actor(scene: &mut Scene3d, nodes: ActorNodes) -> Result<()>
```
✅️完成 · 从场景移除一个角色（删根节点，连带网格子节点）。

