# l1_geom23_mesh API

模块 50 个 / 函数 144 个 / 类型 72 个 / 常量 0 个 / 再导出 3 个；✅️完成 218 条 / ❌️骨架 1 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_mesh::error`](#l1_geom23_mesherror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::mesh`](#l1_geom23_meshmesh) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`l1_geom23_mesh::primvar`](#l1_geom23_meshprimvar) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`l1_geom23_mesh::validate`](#l1_geom23_meshvalidate) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_mesh::topology`](#l1_geom23_meshtopology) | 22 | 22 | 0 | 1 | 21 | 0 | 0 |
| [`l1_geom23_mesh::adjacency`](#l1_geom23_meshadjacency) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_mesh::manifold`](#l1_geom23_meshmanifold) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_mesh::triangulate`](#l1_geom23_meshtriangulate) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_mesh::select`](#l1_geom23_meshselect) | 22 | 22 | 0 | 4 | 18 | 0 | 0 |
| [`l1_geom23_mesh::grow`](#l1_geom23_meshgrow) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_mesh::selection_history`](#l1_geom23_meshselection_history) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_mesh::transform_op`](#l1_geom23_meshtransform_op) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l1_geom23_mesh::transform`](#l1_geom23_meshtransform) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_mesh::tool`](#l1_geom23_meshtool) | 11 | 10 | 1 | 6 | 5 | 0 | 0 |
| [`l1_geom23_mesh::extrude`](#l1_geom23_meshextrude) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |
| [`l1_geom23_mesh::inset`](#l1_geom23_meshinset) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::bevel`](#l1_geom23_meshbevel) | 4 | 4 | 0 | 4 | 0 | 0 | 0 |
| [`l1_geom23_mesh::knife`](#l1_geom23_meshknife) | 4 | 4 | 0 | 4 | 0 | 0 | 0 |
| [`l1_geom23_mesh::bridge`](#l1_geom23_meshbridge) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::connect`](#l1_geom23_meshconnect) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |
| [`l1_geom23_mesh::split`](#l1_geom23_meshsplit) | 4 | 4 | 0 | 3 | 1 | 0 | 0 |
| [`l1_geom23_mesh::merge`](#l1_geom23_meshmerge) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::fill`](#l1_geom23_meshfill) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::delete`](#l1_geom23_meshdelete) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::flip`](#l1_geom23_meshflip) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::smooth`](#l1_geom23_meshsmooth) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_mesh::sculpt`](#l1_geom23_meshsculpt) | 12 | 12 | 0 | 3 | 9 | 0 | 0 |
| [`l1_geom23_mesh::brush`](#l1_geom23_meshbrush) | 4 | 4 | 0 | 3 | 1 | 0 | 0 |
| [`l1_geom23_mesh::spatial`](#l1_geom23_meshspatial) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_mesh::multires`](#l1_geom23_meshmultires) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_mesh::cube`](#l1_geom23_meshcube) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::plane`](#l1_geom23_meshplane) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::sphere`](#l1_geom23_meshsphere) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l1_geom23_mesh::cylinder`](#l1_geom23_meshcylinder) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::cone`](#l1_geom23_meshcone) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::textured_cube`](#l1_geom23_meshtextured_cube) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_mesh::normal`](#l1_geom23_meshnormal) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_mesh::shading`](#l1_geom23_meshshading) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::uv`](#l1_geom23_meshuv) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_mesh::unwrap`](#l1_geom23_meshunwrap) | 3 | 3 | 0 | 2 | 1 | 0 | 0 |
| [`l1_geom23_mesh::tangent`](#l1_geom23_meshtangent) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_mesh::subdiv`](#l1_geom23_meshsubdiv) | 2 | 2 | 0 | 0 | 1 | 0 | 1 |
| [`l1_geom23_mesh::catmull_clark`](#l1_geom23_meshcatmull_clark) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_mesh::loop_subdiv`](#l1_geom23_meshloop_subdiv) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_mesh::grid`](#l1_geom23_meshgrid) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_mesh::quadric`](#l1_geom23_meshquadric) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_mesh::decimate`](#l1_geom23_meshdecimate) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_mesh::measure`](#l1_geom23_meshmeasure) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_mesh::bbox`](#l1_geom23_meshbbox) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_mesh::io`](#l1_geom23_meshio) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |

## `l1_geom23_mesh::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum MeshError
```
成员：`Unsupported`, `IndexOutOfBounds`, `CountMismatch`, `DegenerateFace`, `NonManifold`, `NotFinite`, `EmptySelection`, `InvalidParam`, `Backend`
✅️完成 · `geom23_mesh` 的错误。

```rust
type MeshResult<T> = core::result::Result<T, MeshError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<MeshError> for ContractError` 折叠）。

## `l1_geom23_mesh::mesh`

文件：`src/01_data/01_mesh.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::mesh::{ Interpolation, Mesh, Normals, Orientation, Primvar, PrimvarData, PrimvarValues, SubdivisionScheme, TriangleAttributes, UvSet, };
```
✅️完成 · 网格数据模型（`网格.md` §5）：**类型定义在契约层**，这里只做再导出。  网格数据类型（`Mesh` / `Orientation` / primvar / 细分方案）放在 `geom23_contracts::mesh`，因为 `geom23_mesh`（本 crate）与 `l1_geom23_usd` 都要用它， 两边都只依赖契约层就互不依赖（`l1_geom23_usd/usd.md` §11）。  只存数据：几何运算在 [`crate::normal`] / [`crate::measure`]，拓扑在 [`crate::topology`]， 编辑在 [`crate::transform`] 与 [`crate::tool`]。

## `l1_geom23_mesh::primvar`

文件：`src/01_data/02_primvar.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::mesh::{ Interpolation, Normals, Primvar, PrimvarData, PrimvarValues, UvSet, };
```
✅️完成 · primvar 属性（`网格.md` §5 的 `Primvar` 口径）：**类型定义在契约层**，这里只做再导出。  插值口径对齐 USD 的 `interpolation` token：`constant` / `uniform` / `vertex` / `faceVarying` / `faceVaryingLinear`。长度规则由 [`crate::validate::validate_primvar`] 校验。

## `l1_geom23_mesh::validate`

文件：`src/01_data/03_validate.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
validate(mesh: &Mesh) -> Result<()>
```
✅️完成 · 校验一份网格，返回首个问题；通过则 `Ok(())`。  检查项：面顶点数 ≥ 3 且面内无重复顶点、`face_vertex_counts` 之和与 `face_vertex_indices` 长度一致、所有索引落在 `points` 内、坐标有限、 法线与 UV 的长度符合各自插值口径。

```rust
validate_primvar( mesh: &Mesh, name: &str, interpolation: Interpolation, len: usize, ) -> Result<()>
```
✅️完成 · 按插值口径校验一份属性的元素个数。  `constant` 为 1、`uniform` 为面数、`vertex` 为顶点数、`faceVarying` 为面角数； `faceVaryingLinear` 需要细分基网格，本期返回 `Unsupported`。

## `l1_geom23_mesh::topology`

文件：`src/02_topology/01_halfedge.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 1 / 函数 21 / 常量 0 / 再导出 0）

```rust
struct HalfedgeMesh
```
✅️完成 · 半边结构。

```rust
HalfedgeMesh::build(mesh: &Mesh) -> Result<Self>
```
✅️完成 · 从扁平数组建半边结构（含邻接表、边界半边、边号映射）。

```rust
HalfedgeMesh::vertex_count(&self) -> usize
```
✅️完成 · 顶点数。

```rust
HalfedgeMesh::face_count(&self) -> usize
```
✅️完成 · 面数。

```rust
HalfedgeMesh::edge_count(&self) -> usize
```
✅️完成 · 边数。

```rust
HalfedgeMesh::halfedge_count(&self) -> usize
```
✅️完成 · 半边数。

```rust
HalfedgeMesh::vertex_of(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 半边指向的终点顶点。

```rust
HalfedgeMesh::origin_of(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 半边的起点顶点。

```rust
HalfedgeMesh::next(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 同一环上的下一条半边。

```rust
HalfedgeMesh::prev(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 同一环上的上一条半边。

```rust
HalfedgeMesh::twin(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 对偶半边。  面内半边一定有对偶（对面或边界半边）；边界半边本身没有对偶（`None`）， 与 USD 里「没有对面」的语义一致。

```rust
HalfedgeMesh::face_of(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 半边所属的面；`None` 表示边界半边。

```rust
HalfedgeMesh::halfedge_from(&self, vertex: u32) -> Option<u32>
```
✅️完成 · 顶点出发的一条半边（绕一圈的入口）。

```rust
HalfedgeMesh::halfedge_of_face(&self, face: u32) -> Option<u32>
```
✅️完成 · 面的首条半边。

```rust
HalfedgeMesh::halfedge_of_edge(&self, edge: u32) -> Option<u32>
```
✅️完成 · 边号 → 代表半边（建结构时定的那条；邻接查询的入口）。

```rust
HalfedgeMesh::edge_of(&self, halfedge: u32) -> Option<u32>
```
✅️完成 · 半边所属的边号。

```rust
HalfedgeMesh::edge_vertices(&self, edge: u32) -> Option<(u32, u32)>
```
✅️完成 · 边号 → 两个顶点（升序）。

```rust
HalfedgeMesh::face_vertices(&self, face: u32) -> Vec<u32>
```
✅️完成 · 面的顶点环（按环顺序）。

```rust
HalfedgeMesh::one_ring(&self, vertex: u32) -> Vec<u32>
```
✅️完成 · 顶点的一环邻点（去重、升序）。

```rust
HalfedgeMesh::is_boundary_vertex(&self, vertex: u32) -> bool
```
✅️完成 · 顶点是否在边界上（有一条出边落在边界半边环里）。

```rust
HalfedgeMesh::points(&self) -> &[[f64; 3]]
```
✅️完成 · 从结构读回顶点坐标（[`Self::build`] 时的快照）。

```rust
HalfedgeMesh::to_mesh(&self) -> Result<Mesh>
```
✅️完成 · 转回 USD 扁平数组（面内顶点按环顺序排列，绕序朝向保持）。

## `l1_geom23_mesh::adjacency`

文件：`src/02_topology/02_adjacency.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
vertex_ring(hmesh: &HalfedgeMesh, vertex: u32) -> Result<Vec<u32>>
```
✅️完成 · 顶点的一环相邻顶点（绕顶点一圈的顺序，去重）。  `vertex` 越界返回 [`MeshError::IndexOutOfBounds`]；孤立顶点（没有出边）返回空表。

```rust
face_ring(hmesh: &HalfedgeMesh, vertex: u32) -> Result<Vec<u32>>
```
✅️完成 · 顶点的面环（共用该顶点的面，按绕顶点一圈的顺序，去重）。  `vertex` 越界返回 [`MeshError::IndexOutOfBounds`]；孤立顶点返回空表。 边界顶点只列面内半边所属的面，挂在顶点上的边界半边（`face = None`）不占位。

```rust
edge_faces(hmesh: &HalfedgeMesh, edge: u32) -> Result<[Option<u32>; 2]>
```
✅️完成 · 边的两个面；边界边第二个位置为 `None`。  `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。

```rust
face_neighbors(hmesh: &HalfedgeMesh, face: u32) -> Result<Vec<u32>>
```
✅️完成 · 面的一环相邻面（共边的面，去重）。  `face` 越界返回 [`MeshError::IndexOutOfBounds`]；全边界面的邻居表为空。

```rust
edge_ring(hmesh: &HalfedgeMesh, edge: u32) -> Result<Vec<u32>>
```
✅️完成 · 边环：沿一组边连续推进时不拐弯的那串边（倒角 / 循环切割的选择基础）。  从 `edge` 出发，在它两侧的四边面里各沿「对边」一路推进，回到起点边或遇边界 / 非四边面即止；返回值第一个元素恒为 `edge` 本身。 `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。

## `l1_geom23_mesh::manifold`

文件：`src/02_topology/03_manifold.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct ManifoldReport
```
成员：`boundary_edges`, `non_manifold_edges`, `non_manifold_vertices`
✅️完成 · 流形检查结果。

```rust
ManifoldReport::is_closed(&self) -> bool
```
✅️完成 · 没有边界边（闭合实体）。

```rust
ManifoldReport::is_manifold(&self) -> bool
```
✅️完成 · 既无非流形边也无非流形顶点。

```rust
ManifoldReport::is_solid(&self) -> bool
```
✅️完成 · 闭合且流形（可做体积、布尔、雕刻保护）。

```rust
check(hmesh: &HalfedgeMesh) -> Result<ManifoldReport>
```
✅️完成 · 检查整份网格的流形性。

```rust
check_edge(hmesh: &HalfedgeMesh, edge: u32) -> Result<bool>
```
✅️完成 · 检查一条边是否非流形（面数 > 2）。  `edge` 越界返回 [`MeshError::IndexOutOfBounds`]。

## `l1_geom23_mesh::triangulate`

文件：`src/02_topology/04_triangulate.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
fan_triangles(mesh: &Mesh) -> Result<Vec<[u32; 3]>>
```
✅️完成 · 扇形三角化网格的全部面，返回三角形顶点下标 `[a, b, c]`（保持原面绕序）。  - 顶点数 `< 3` 的退化面跳过（不产三角形）； - `face_vertex_indices` 比 `face_vertex_counts` 之和短 → [`MeshError::CountMismatch`]； - 面引用了不存在的顶点 → [`MeshError::IndexOutOfBounds`]（上下文 `fan_triangles`）。

## `l1_geom23_mesh::select`

文件：`src/03_select/01_set.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 4 / 函数 18 / 常量 0 / 再导出 0）

```rust
enum SelectMode
```
成员：`Vertex`, `Edge`, `Face`
✅️完成 · 元素选择模式。

```rust
enum SelectOp
```
成员：`Set`, `Add`, `Remove`, `Toggle`
✅️完成 · 选择集的一次修改动作。

```rust
struct IdSet
```
✅️完成 · 一组元素编号：升序、去重、可二分查找。

```rust
IdSet::new() -> Self
```
✅️完成 · 空集合。

```rust
IdSet::from_slice(ids: &[u32]) -> Self
```
✅️完成 · 由任意顺序的编号构造（自动去重排序）。

```rust
IdSet::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
IdSet::is_empty(&self) -> bool
```
✅️完成 · 空集合。

```rust
IdSet::contains(&self, id: u32) -> bool
```
✅️完成 · 是否包含某个编号。

```rust
IdSet::insert(&mut self, id: u32) -> bool
```
✅️完成 · 写入一个编号，返回是否新增。

```rust
IdSet::remove(&mut self, id: u32) -> bool
```
✅️完成 · 移出一个编号，返回是否存在。

```rust
IdSet::clear(&mut self)
```
✅️完成 · 清空。

```rust
IdSet::iter(&self) -> core::slice::Iter<'_, u32>
```
✅️完成 · 按升序迭代编号。

```rust
IdSet::as_slice(&self) -> &[u32]
```
✅️完成 · 升序编号切片。

```rust
struct Selection
```
成员：`vertices`, `edges`, `faces`
✅️完成 · 点、边、面三个选择集（`网格.md` §6.1）。

```rust
Selection::new() -> Self
```
✅️完成 · 空选择。

```rust
Selection::is_empty(&self) -> bool
```
✅️完成 · 三个集合都空。

```rust
Selection::ids(&self, mode: SelectMode) -> &IdSet
```
✅️完成 · 按模式取集合。

```rust
Selection::ids_mut(&mut self, mode: SelectMode) -> &mut IdSet
```
✅️完成 · 按模式取集合（可写）。

```rust
Selection::clear(&mut self)
```
✅️完成 · 清空三个集合。

```rust
Selection::apply(&mut self, mode: SelectMode, op: SelectOp, ids: &[u32])
```
✅️完成 · 按 [`SelectOp`] 改一个模式的集合。

```rust
Selection::total(&self) -> usize
```
✅️完成 · 元素总数（三个集合之和）。

```rust
Selection::require(&self, mode: SelectMode) -> Result<()>
```
✅️完成 · 某个模式是否为空，空集合上的编辑操作应返回 [`MeshError::EmptySelection`]。

## `l1_geom23_mesh::grow`

文件：`src/03_select/02_grow.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
grow(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection>
```
✅️完成 · 门外扩一环（Ctrl + 加选相连元素）。  所选模式之外的集合原样保留；空选择集返回空扩展（不报错）。 选择集含越界编号返回 [`MeshError::IndexOutOfBounds`]。

```rust
shrink(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection>
```
✅️完成 · 向内收一环（扩展的逆操作）。  只保留「自己的全部邻居都在选择集里」的元素：点看一环邻点，边看两个端点上挂的全部边， 面看共边的相邻面。空选择集返回空（不报错）；越界编号返回 [`MeshError::IndexOutOfBounds`]。

```rust
edge_loop(hmesh: &HalfedgeMesh, seed: u32) -> Result<Vec<u32>>
```
✅️完成 · 由当前元素求边环（循环边选择的基础）。

```rust
face_loop(hmesh: &HalfedgeMesh, seed: u32) -> Result<Vec<u32>>
```
✅️完成 · 由当前元素求面环（循环面选择的基础）。  口径：以种子面首条半边 `h0` 为进入边，沿 `h0` 所在的那一对对边（`h0` 与它的对边） 向两侧展开——跨对边进入相邻四边面后，在相邻面里接着跨「进入边的对边」。 三角面、多边形面（>4 边）以及边界都止步；返回第一个元素恒为 `seed`。 `seed` 越界返回 [`MeshError::IndexOutOfBounds`]。

```rust
linked(hmesh: &HalfedgeMesh, selection: &Selection, mode: SelectMode) -> Result<Selection>
```
✅️完成 · 选到相连的整块（连通分量）。  结果只填所选模式的集合（其余两个集合为空）；空选择集返回空结果。 越界编号返回 [`MeshError::IndexOutOfBounds`]。

## `l1_geom23_mesh::selection_history`

文件：`src/03_select/03_history.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct SelectionHistory
```
✅️完成 · 选择历史：一条线性记录 + 游标，`push` 会截断游标之后的分支。

```rust
SelectionHistory::new(initial: Option<Selection>) -> Self
```
✅️完成 · 建一份只含 `initial` 的历史；`None` 时历史为空。

```rust
SelectionHistory::len(&self) -> usize
```
✅️完成 · 记录条数。

```rust
SelectionHistory::is_empty(&self) -> bool
```
✅️完成 · 没有记录。

```rust
SelectionHistory::current(&self) -> Option<&Selection>
```
✅️完成 · 当前选择集。

```rust
SelectionHistory::push(&mut self, selection: Selection) -> bool
```
✅️完成 · 记一笔新选择；游标之后的分支被丢弃。  与当前条相同则不重复记录，返回 `false`。

```rust
SelectionHistory::undo(&mut self) -> Option<&Selection>
```
✅️完成 · 回到上一条。

```rust
SelectionHistory::redo(&mut self) -> Option<&Selection>
```
✅️完成 · 前进到下一条。

## `l1_geom23_mesh::transform_op`

文件：`src/04_transform/01_op.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum TransformSpace
```
成员：`Global`, `Normal`, `Local`
✅️完成 · 变换操作与参考系（`网格.md` §6.2）。  一个 [`TransformOp`] 就是一次「拖拽中的一帧」；结束时由调用方把整段拖拽合成一条撤销记录 （`网格.md` §6.2 末条）。 变换参考系。

```rust
enum TransformOp
```
成员：`Translate`, `Rotate`, `Scale`
✅️完成 · 一次变换：移动 / 旋转 / 缩放。

```rust
TransformOp::pivot(self) -> Option<[f64; 3]>
```
✅️完成 · 轴心点：平移没有轴心，返回 `None`。

```rust
struct TransformResult
```
成员：`vertices`, `revision`
✅️完成 · 一次变换的结果：被改动的顶点（升序去重）+ 新修订号。

```rust
TransformResult::is_empty(&self) -> bool
```
✅️完成 · 没有顶点被改动（空选择时不改网格）。

## `l1_geom23_mesh::transform`

文件：`src/04_transform/02_transform.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
transform( mesh: &mut Mesh, selection: &Selection, space: TransformSpace, op: &TransformOp, ) -> Result<TransformResult>
```
✅️完成 · 对选中元素做一次变换，返回被改动的顶点。  空选择返回 [`MeshError::EmptySelection`]；改完必须通过 [`crate::validate::validate`]，否则不改网格。

```rust
affected_vertices(mesh: &Mesh, selection: &Selection) -> Result<Vec<u32>>
```
✅️完成 · 选择集覆盖到的全部顶点（边 / 面带到其顶点，升序去重）。

```rust
selection_center(mesh: &Mesh, selection: &Selection) -> Result<[f64; 3]>
```
✅️完成 · 选择中心（轴心候选）：所有被选顶点的平均坐标。

## `l1_geom23_mesh::tool`

文件：`src/05_tool/01_tool.rs` · 共 11 条（✅️完成 10 / ❌️骨架 1；类型 6 / 函数 5 / 常量 0 / 再导出 0）

```rust
trait ToolPreview
```
✅️完成 · 预览结果：只描述「确认后会变成什么」，不持有可变网格。

```rust
ToolPreview::is_empty(&self) -> bool
```
✅️完成 · 预览没有任何变化（工具在当前选择上不适用）。

```rust
struct EmptyPreview
```
❌️骨架 · 骨架期的空预览。

```rust
struct ToolResult
```
成员：`created_vertices`, `created_edges`, `created_faces`, `removed_vertices`, `removed_edges`, `removed_faces`, `revision`
✅️完成 · 一次工具确认后的产物：新建与被删的元素编号 + 新修订号。  切刀一类工具靠 `created_edges` / `created_vertices` 把新元素交给编辑器加进选择集 （`网格.md` §7 末条）。

```rust
ToolResult::new(revision: u64) -> Self
```
✅️完成 · 只有修订号的空产物。

```rust
ToolResult::is_empty(&self) -> bool
```
✅️完成 · 没动任何元素。

```rust
trait MeshTool
```
✅️完成 · 建模工具：预览不改网格，确认才写。

```rust
Params
```
✅️完成 · 工具参数（宽度、分段数、吸附方式等）。

```rust
Preview: ToolPreview
```
✅️完成 · 预览类型。

```rust
MeshTool::preview( &self, mesh: &Mesh, selection: &Selection, params: &Self::Params, ) -> Result<Self::Preview>
```
✅️完成 · 只计算预览，不改 `mesh`。

```rust
MeshTool::apply( &self, mesh: &mut Mesh, selection: &Selection, params: &Self::Params, ) -> Result<ToolResult>
```
✅️完成 · 真正修改网格；失败时必须保持 `mesh` 原样（`网格.md` §9 第一条）。

## `l1_geom23_mesh::extrude`

文件：`src/05_tool/02_extrude.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Extrude
```
✅️完成 · 挤出工具。

```rust
struct ExtrudeParams
```
成员：`distance`, `along_normal`, `direction`
✅️完成 · 挤出参数。

```rust
struct VertexExtrusionEdge
```
成员：`source`, `copy`
✅️完成 · 点挤出产生的一条连接边：被挤出的原顶点到偏移副本。

```rust
struct VertexExtrudeResult
```
成员：`created_vertices`, `edges`, `skipped_vertices`, `revision`
✅️完成 · 点挤出的产物。  新顶点只追加在网格点表末尾，面表不变；连接边不是面的角，无法存入 USD 扁平数组， 故以顶点对形式随结果返回（编辑器可据此画辅助线 / 加入边选择集）。

```rust
VertexExtrudeResult::is_empty(&self) -> bool
```
✅️完成 · 没有生成任何副本（距离为零或全部被跳过）。

```rust
Extrude::apply_vertices( &self, mesh: &mut Mesh, selection: &Selection, params: &ExtrudeParams, ) -> Result<VertexExtrudeResult>
```
✅️完成 · 点挤出：复制选中顶点并沿邻接平均法线（或指定方向）偏移。  只追加顶点、**不改变任何面**；每条原顶点到副本的连接边作为 [`VertexExtrusionEdge`] 返回（契约没有独立边表，连接边不写入 `Mesh`）。 零法线 / 孤立点在 [`VertexExtrudeResult::skipped_vertices`] 中显式列出； 没有任何副本时网格与修订号都不变。  与通用 [`MeshTool::apply`] 的区别：后者的 [`ToolResult`] 无法携带顶点对， 纯点选且距离非零时会返回 [`MeshError::InvalidParam`] 引导到本方法。

## `l1_geom23_mesh::inset`

文件：`src/05_tool/03_inset.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Inset
```
✅️完成 · 内插面工具。

```rust
struct InsetParams
```
成员：`thickness`, `depth`, `individual`
✅️完成 · 内插参数。

## `l1_geom23_mesh::bevel`

文件：`src/05_tool/04_bevel.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 4 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Bevel
```
✅️完成 · 倒角工具。

```rust
enum BevelWidthMode
```
成员：`Offset`, `Percent`
✅️完成 · 宽度方式（对齐 Blender 的 offset / percent）。

```rust
enum BevelTarget
```
成员：`Vertices`, `Edges`
✅️完成 · 倒角作用对象。

```rust
struct BevelParams
```
成员：`width`, `segments`, `profile`, `width_mode`, `target`
✅️完成 · 倒角参数。

## `l1_geom23_mesh::knife`

文件：`src/05_tool/05_knife.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 4 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Knife
```
✅️完成 · 切刀工具。

```rust
enum KnifeSnap
```
成员：`None`, `Vertex`, `Edge`, `Midpoint`
✅️完成 · 吸附目标。

```rust
struct KnifeParams
```
成员：`snap`, `segments`, `cut_through`, `cut_path`
✅️完成 · 切刀参数。  路径点使用网格局部坐标；`Vec` 使该类型不再是 `Copy`。

```rust
struct KnifePreview
```
成员：`result`
✅️完成 · 切刀预览结果。

## `l1_geom23_mesh::bridge`

文件：`src/05_tool/06_bridge.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Bridge
```
✅️完成 · 桥接工具。

```rust
struct BridgeParams
```
成员：`segments`, `twist`, `merge`
✅️完成 · 桥接参数。

## `l1_geom23_mesh::connect`

文件：`src/05_tool/07_connect.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Connect
```
✅️完成 · 连接工具。

```rust
struct ConnectParams
```
成员：`cut_faces`, `shortest_path`
✅️完成 · 连接参数。

```rust
struct ConnectEdge
```
成员：`a`, `b`
✅️完成 · 仅连接模式产出的一条连接边（弦），用两端顶点号表示。  它是编辑期产物：不写入 `Mesh`（契约没有独立边表），由调用方用于画辅助线、加入选择集或后续桥接。

```rust
struct ConnectEdges
```
成员：`edges`
✅️完成 · [`Connect::connect_edges`] 的结果：不修改网格，只给出新生成的连接边。

```rust
ConnectEdges::is_empty(&self) -> bool
```
✅️完成 · 没有新的连接边（选择为空以外的情形下，可能是所有配对都已相邻）。

```rust
Connect::connect_edges( &self, mesh: &Mesh, selection: &Selection, params: &ConnectParams, ) -> Result<ConnectEdges>
```
✅️完成 · 只在成对选中顶点之间生成连接边（弦），**不切分面、不修改网格**。  每对顶点必须共面（与切面模式同一作用域）；若它们在任意共面中已经相邻（本身就是一条 面边），则不重复产出。返回的 [`ConnectEdge`] 是顶点对，因为契约 `Mesh` 没有独立边表， 这条弦在不切面时没有任何面角承载。  本入口只依赖顶点配对与共面判定，[`ConnectParams::cut_faces`] 与 [`ConnectParams::shortest_path`] 不影响结果（不切面就没有“切哪一面 / 走哪条弧”的选择）； 需要真正切开面时请用 [`MeshTool::apply`] 且令 `cut_faces = true`。

## `l1_geom23_mesh::split`

文件：`src/05_tool/08_split.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 3 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct Split
```
✅️完成 · 切分工具。

```rust
struct SplitParams
```
成员：`detach`, `fill`
✅️完成 · 切分参数。

```rust
struct DetachedSplit
```
成员：`source`, `detached`, `removed_faces`, `source_cap_faces`, `detached_cap_faces`, `revision`
✅️完成 · [`Split::apply_detached`] 的结果：源网格（未选面）与分离网格（选中面）两张独立网格。

```rust
Split::apply_detached( &self, mesh: &mut Mesh, selection: &Selection, params: &SplitParams, ) -> Result<DetachedSplit>
```
✅️完成 · 把选中面移出成一张独立网格，源网格只保留未选面。  两张网格的顶点都按各自实际引用紧凑重排；接缝顶点在两侧各保留一份（坐标相同）。 `params.fill = true` 时，源网格与分离网格的接缝边界环各自补盖；`detach` 字段本身 不影响本方法（入口语义就是分离），是否补盖只看 [`SplitParams::fill`]。  成功后源网格写入 `mesh`（修订号递增），分离网格随 [`DetachedSplit::detached`] 返回。

## `l1_geom23_mesh::merge`

文件：`src/05_tool/09_merge.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Merge
```
✅️完成 · 合并工具。

```rust
struct MergeParams
```
成员：`threshold`, `selected_only`
✅️完成 · 合并参数。

## `l1_geom23_mesh::fill`

文件：`src/05_tool/10_fill.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Fill
```
✅️完成 · 填充工具。

```rust
struct FillParams
```
成员：`beauty`, `quad`, `selected_only`
✅️完成 · 填充参数。

## `l1_geom23_mesh::delete`

文件：`src/05_tool/11_delete.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Delete
```
✅️完成 · 删除工具。

```rust
struct DeleteParams
```
成员：`target`, `cleanup`
✅️完成 · 删除参数。

## `l1_geom23_mesh::flip`

文件：`src/05_tool/12_flip.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Flip
```
✅️完成 · 翻转工具。

```rust
struct FlipParams
```
成员：`selected_only`, `recalc_outward`
✅️完成 · 翻转参数。

## `l1_geom23_mesh::smooth`

文件：`src/05_tool/13_smooth.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct Smooth
```
✅️完成 · 平滑工具。

```rust
struct SmoothParams
```
成员：`iterations`, `factor`, `preserve_boundary`
✅️完成 · 平滑参数。

## `l1_geom23_mesh::sculpt`

文件：`src/06_sculpt/01_session.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 3 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct SurfaceHit
```
成员：`point`, `normal`, `face`
✅️完成 · 一次笔刷落点（由拾取层给，`网格.md` §11 拾取不归本 crate）。

```rust
struct StrokeDelta
```
成员：`delta`, `scale`, `angle_deg`
✅️完成 · 一笔之内相邻两次采样的增量。

```rust
struct SculptSession
```
✅️完成 · 雕刻会话：基础网格 + 当前网格 + 空间索引 + 对称轴。

```rust
SculptSession::new(mesh: Mesh) -> Self
```
✅️完成 · 开一个会话：记下基础网格，当前网格从它复制；空间索引在第一次落笔前建。

```rust
SculptSession::base(&self) -> &Mesh
```
✅️完成 · 开笔时的网格（整笔回退的依据，也用于多分辨率回低级别改大形）。

```rust
SculptSession::current(&self) -> &Mesh
```
✅️完成 · 当前（正在被雕刻的）网格。

```rust
SculptSession::spatial(&self) -> Option<&SpatialIndex>
```
✅️完成 · 已建的顶点空间索引；`stroke` 之前为 `None`。

```rust
SculptSession::symmetry(&self) -> [bool; 3]
```
✅️完成 · 对称轴（X / Y / Z），`true` 表示该轴镜像雕刻。

```rust
SculptSession::set_symmetry(&mut self, axes: [bool; 3])
```
✅️完成 · 设置对称轴。

```rust
SculptSession::stroke( &mut self, brush: &SculptBrush, hit: &SurfaceHit, delta: &StrokeDelta, ) -> Result<()>
```
✅️完成 · 一笔中的一次采样：只改笔刷范围内的顶点，不改拓扑。  笔刷参数不可用（半径非正 / 非有限）报 `InvalidParam`；命中点 / 法线 / 增量含非有限数报 `NotFinite`。 空网格不落笔、直接返回 `Ok(())`。

```rust
SculptSession::finish_stroke(&self) -> Mesh
```
✅️完成 · 结束这一笔，交出结果网格。

```rust
SculptSession::cancel_stroke(&mut self)
```
✅️完成 · 取消这一整笔：当前网格回到开笔时的基础网格。

## `l1_geom23_mesh::brush`

文件：`src/06_sculpt/02_brush.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 3 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum Falloff
```
成员：`Smooth`, `Linear`, `Constant`, `Sharp`, `Sphere`
✅️完成 · 笔刷（`网格.md` §8）：半径、力度、衰减、八种类别。  笔刷本身只描述参数；落点求值在 [`crate::sculpt::SculptSession::stroke`]。 笔刷衰减曲线。

```rust
enum SculptKind
```
成员：`Draw`, `Inflate`, `Smooth`, `Grab`, `Pinch`, `Flatten`, `Crease`, `Twist`
✅️完成 · 雕刻操作类别（`网格.md` §8 表）。  注意与契约 `experimental::brush::BrushKind` 区分：后者是 2D 绘画笔刷类别 （Paint/Erase/Smudge/Sculpt 四态），本枚举是三维雕刻的八种操作。二者语义不同， 按 `00_契约.md` §10-12「一个名词一处定义」改名为 [`SculptKind`]，不做 `pub use`。

```rust
struct SculptBrush
```
成员：`radius`, `strength`, `falloff`, `kind`
✅️完成 · 一笔的笔刷参数。

```rust
SculptBrush::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（半径与力度有限、半径为正）。

## `l1_geom23_mesh::spatial`

文件：`src/06_sculpt/03_spatial.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct SpatialIndex
```
✅️完成 · 顶点空间索引。

```rust
SpatialIndex::build(mesh: &Mesh, cell_size: f64) -> Result<Self>
```
✅️完成 · 按给定格子尺寸建索引（`cell_size` 非正时自动取包围盒对角线的千分之一）。  `cell_size` 为 NaN / 负数 / 无穷返回 [`MeshError::InvalidParam`]。

```rust
SpatialIndex::cell_size(&self) -> f64
```
✅️完成 · 格子尺寸，单位米。

```rust
SpatialIndex::vertex_count(&self) -> usize
```
✅️完成 · 建索引时的顶点数。

```rust
SpatialIndex::query_sphere(&self, center: [f64; 3], radius: f64, out: &mut Vec<u32>) -> usize
```
✅️完成 · 查询落在球内的顶点，写入 `out` 并返回个数（复用缓冲，不每帧分配）。  结果先清空 `out` 再写入，按顶点号升序（确定性，同输入同顺序）。 `radius` 非有限或为负、索引为空时返回 0（`out` 被清空）。

## `l1_geom23_mesh::multires`

文件：`src/06_sculpt/04_multires.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct Multires
```
✅️完成 · 多分辨率层级栈：第 0 级是基础网格。

```rust
Multires::new(base: Mesh) -> Self
```
✅️完成 · 以给定网格为第 0 级。

```rust
Multires::level_count(&self) -> usize
```
✅️完成 · 层数（含第 0 级）。

```rust
Multires::active_level(&self) -> usize
```
✅️完成 · 当前编辑层号。

```rust
Multires::level(&self, level: usize) -> Option<&Mesh>
```
✅️完成 · 取某一级网格。

```rust
Multires::active_mesh_mut(&mut self) -> Option<&mut Mesh>
```
✅️完成 · 取当前编辑层的网格（可改点做雕刻，拓扑不变）。

```rust
Multires::set_active_level(&mut self, level: usize) -> Result<()>
```
✅️完成 · 切换当前编辑层；高层保留细节，回低层改大形后需重新细分（高层会按新低层重建）。

```rust
Multires::subdivide_once(&mut self) -> Result<()>
```
✅️完成 · 在当前层之上细分一级（细分方案由网格自己的 [`crate::subdiv::SubdivisionScheme`] 给）。  当前层已经是栈顶：直接把新细分结果压栈并切到新层； 当前层不是栈顶：丢弃高层，从当前层重新细分一级（低层已改形，旧高层不再匹配）。

## `l1_geom23_mesh::cube`

文件：`src/07_build/01_cube.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct CubeSpec
```
成员：`size`, `segments`
✅️完成 · 立方体参数。

```rust
CubeSpec::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（边长有限且为正、分段数不为 0）。

```rust
build(spec: &CubeSpec) -> Result<Mesh>
```
✅️完成 · 造一个以原点为中心的立方体（面内逆时针为正面，`00_doc/00_契约.md` §2.1）。

## `l1_geom23_mesh::plane`

文件：`src/07_build/02_plane.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct PlaneSpec
```
成员：`width`, `depth`, `segments`
✅️完成 · 平面参数。

```rust
PlaneSpec::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（尺寸为正且有限、分段数不为 0）。

```rust
build(spec: &PlaneSpec) -> Result<Mesh>
```
✅️完成 · 造一个躺在 XZ 平面、以原点为中心的矩形（法线 +Y，面内逆时针为正面）。

## `l1_geom23_mesh::sphere`

文件：`src/07_build/03_sphere.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum SphereKind
```
成员：`Uv`, `Icosphere`
✅️完成 · 球的生成方式。

```rust
struct SphereSpec
```
成员：`radius`, `segments`, `rings`, `subdivisions`, `kind`
✅️完成 · 球参数。

```rust
SphereSpec::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（半径为正且有限、分段与次数满足生成方式）。

```rust
build(spec: &SphereSpec) -> Result<Mesh>
```
✅️完成 · 造一个以原点为球心、Y 为极轴的球。

## `l1_geom23_mesh::cylinder`

文件：`src/07_build/04_cylinder.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct CylinderSpec
```
成员：`radius`, `height`, `segments`, `cap`
✅️完成 · 圆柱参数。

```rust
CylinderSpec::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（半径与高为正且有限、分段数 ≥ 3）。

```rust
build(spec: &CylinderSpec) -> Result<Mesh>
```
✅️完成 · 造一个以原点为中心、Y 为轴的圆柱。

## `l1_geom23_mesh::cone`

文件：`src/07_build/05_cone.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct ConeSpec
```
成员：`radius`, `height`, `segments`, `cap`
✅️完成 · 圆锥参数。

```rust
ConeSpec::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（半径与高为正且有限、分段数 ≥ 3）。

```rust
build(spec: &ConeSpec) -> Result<Mesh>
```
✅️完成 · 造一个底面在 −Y、顶点在 +Y 的圆锥。

## `l1_geom23_mesh::textured_cube`

文件：`src/07_build/06_textured_cube.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
build(size: f64) -> Result<Mesh>
```
✅️完成 · 硬边 UV 立方体：边长 `size`（米，正数）；24 顶点 / 6 四边形面，带逐顶点法线与 UV。  # 错误  `size` 非有限或非正 → [`MeshError::InvalidParam`]。

## `l1_geom23_mesh::normal`

文件：`src/08_normal/01_compute.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum NormalWeight
```
成员：`Uniform`, `Area`, `Angle`
✅️完成 · 顶点法线的合成权重。

```rust
face_normals(mesh: &Mesh) -> Result<Vec<[f64; 3]>>
```
✅️完成 · 每个面的几何法线，长度 = 面数。

```rust
vertex_normals(mesh: &Mesh, weight: NormalWeight) -> Result<Vec<[f64; 3]>>
```
✅️完成 · 每个顶点的法线，长度 = 顶点数。

```rust
shading_normals(mesh: &Mesh, weight: NormalWeight) -> Option<Vec<[f64; 3]>>
```
✅️完成 · 供平滑着色使用的顶点法线（全仓统一取舍口径）：网格自带 `Vertex` 插值法线用自带的， 没有法线通道时按 `weight` 现算；自带其它插值口径或长度对不上返回 `None`（尊重作者，不覆盖）。

```rust
recompute(mesh: &mut Mesh, weight: NormalWeight) -> Result<()>
```
✅️完成 · 就地重算法线并写入 [`Mesh::normals`]（vertex 插值口径），修订号加一。  空网格（没有面）如实报错：没有面就谈不上朝向，写一份空法线只会让上游误判「已算过」。

## `l1_geom23_mesh::shading`

文件：`src/08_normal/02_shading.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum ShadingMode
```
成员：`Flat`, `Smooth`
✅️完成 · 着色模式。

```rust
has_custom_normals(mesh: &Mesh) -> bool
```
✅️完成 · 是否存在不应被自动覆盖的法线通道。  现状口径：`Mesh::normals` 一旦存在，就视为作者数据；这与 [`crate::normal::recompute`] 不覆盖既有法线的保护保持一致。

```rust
apply_shading(mesh: &mut Mesh, mode: ShadingMode) -> Result<()>
```
✅️完成 · 按模式写入 [`Mesh::normals`]。  已有法线通道时直接返回 `Ok(())`，保持法线值、插值方式和 `revision` 不变。 空网格没有可计算的面法线，返回 [`MeshError::InvalidParam`]，而不是写入长度为零的通道。

## `l1_geom23_mesh::uv`

文件：`src/09_uv/01_uv.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
uv(mesh: &Mesh) -> Option<&UvSet>
```
✅️完成 · 取 UV；没有 UV 时为 `None`。

```rust
set_uv(mesh: &mut Mesh, uvs: UvSet) -> Result<()>
```
✅️完成 · 写入 UV，先按插值口径校验长度，失败时不改网格（`网格.md` §9）。

```rust
uv_at(mesh: &Mesh, face: u32, corner: usize) -> Result<[f64; 2]>
```
✅️完成 · 取某个面第 `corner` 个面角上的 UV（按插值口径换算）。  四种插值口径各自的取法（长度口径见 [`crate::validate::validate_primvar`]）： - `Constant`：整份属性只有 1 个值，所有面角都取它； - `Uniform`：一面一值，取第 `face` 个； - `Vertex`：一顶点一值，先用 `face_vertex_indices` 把面角折成顶点号； - `FaceVarying`：一面角一值，直接用面角在扁平数组里的下标； - `FaceVaryingLinear`：需要细分基网格，如实 `Unsupported`。

## `l1_geom23_mesh::unwrap`

文件：`src/09_uv/02_unwrap.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 2 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum PlanarAxis
```
成员：`X`, `Y`, `Z`
✅️完成 · 平面投影的投影轴。

```rust
enum UnwrapKind
```
成员：`Planar`, `Box`, `Cylindrical`
✅️完成 · 展开方式。

```rust
unwrap(mesh: &mut Mesh, kind: UnwrapKind) -> Result<()>
```
✅️完成 · 展开成 faceVarying UV，写进 [`Mesh::uvs`]。  展开失败（例如面索引坏）时不改 `mesh.uvs`；成功时走 [`crate::uv::set_uv`] 顺带 `revision + 1`。

## `l1_geom23_mesh::tangent`

文件：`src/09_uv/03_tangent.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
triangle_basis( p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], uv0: [f64; 2], uv1: [f64; 2], uv2: [f64; 2], ) -> Option<([f64; 3], [f64; 3])>
```
✅️完成 · 单个三角形的 UV 切线 / 副切线（Lengyel 口径，未归一化）；UV 退化返回 `None`。  `T = (dv2·e1 − dv1·e2) / denom`、`B = (du1·e2 − du2·e1) / denom`， `denom = du1·dv2 − du2·dv1`；与 [`per_vertex`] 累加用的是同一条公式。

```rust
unit_tangent( p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], uv0: [f64; 2], uv1: [f64; 2], uv2: [f64; 2], ) -> Option<[f64; 3]>
```
✅️完成 · 单个三角形的单位切线；UV 退化或切线长度近零返回 `None`。  给不需要逐顶点累加的消费方（如光追打包）直接取单位切线。

```rust
per_vertex(mesh: &Mesh) -> Result<Vec<[f32; 4]>>
```
✅️完成 · 按 UV 算出每顶点切线 `[x, y, z, w]`（不写回网格）。  面角 UV 一律经 [`crate::uv::uv_at`] 取，四种插值口径都由它负责； 法线取 `primvars:normals`（`Vertex` 插值时）或现算面积加权顶点法线。

```rust
compute(mesh: &mut Mesh) -> Result<()>
```
✅️完成 · 按 UV 算切线并写回 `mesh.tangents`，成功才改网格（失败不改）。

```rust
triangle_attributes(mesh: &Mesh) -> Result<TriangleAttributes>
```
✅️完成 · 交出契约的逐三角形属性（能力层唯一消费形状）。  - `positions`：扇形三角化后的三角形顶点； - `uvs`：网格有 UV 时按面角展开成 `f32`，没有则 `None`； - `tangents`：优先用 `mesh.tangents`（已产出时按顶点号取），否则按 UV 现算； 两条路都拿不到（没 UV）时为 `None`。

## `l1_geom23_mesh::subdiv`

文件：`src/10_subdiv/01_scheme.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::mesh::SubdivisionScheme;
```
✅️完成

```rust
subdivide(mesh: &Mesh, scheme: SubdivisionScheme, levels: u32) -> Result<Mesh>
```
✅️完成 · 按方案细分 `levels` 次，返回新网格（不改入参）。  `None` 或 `levels == 0` 原样返回副本（拷贝，不是引用）。 细分后的面数估算超过 100 万面时返回 [`MeshError::InvalidParam`]，不硬吃内存。

## `l1_geom23_mesh::catmull_clark`

文件：`src/10_subdiv/02_catmull_clark.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
subdivide_once(mesh: &Mesh) -> Result<Mesh>
```
✅️完成 · 细分一次：面点 + 边点 + 顶点更新，输出全四边面网格。  空网格原样返回；非流形（同向边）由 [`HalfedgeMesh::build`] 如实报 `Unsupported`。

## `l1_geom23_mesh::loop_subdiv`

文件：`src/10_subdiv/03_loop.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
subdivide_once(mesh: &Mesh) -> Result<Mesh>
```
✅️完成 · 细分一次（输入必须全三角面，否则返回 `Unsupported`）。

## `l1_geom23_mesh::grid`

文件：`src/10_subdiv/04_grid.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
subdivide_grid(mesh: &Mesh, cells: u32) -> Result<Mesh>
```
✅️完成 · 面内网格细分：每面切成 `cells × cells` 格（`cells ≤ 1` 原样返回）；只收全四边形网格。  逐顶点属性（法线 / UV）要求是 `Vertex` 插值且值数 = 顶点数，否则原样保留为 `None` 或忽略属性（位置照常细分）。  # 错误  存在非四边形面 → [`MeshError::InvalidParam`]。

## `l1_geom23_mesh::quadric`

文件：`src/11_decimate/01_quadric.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Quadric
```
成员：`m`
✅️完成 · 一个顶点的二次型：4×4 对称阵，存全阵便于相加。

```rust
Quadric::zero() -> Self
```
✅️完成 · 零二次型。

```rust
Quadric::from_plane(normal: [f64; 3], offset: f64) -> Result<Self>
```
✅️完成 · 平面二次型：`(n·p + d)²` 展开成 4×4（`n` 需归一）。  `n` 非有限或 `d` 非有限返回 [`MeshError::NotFinite`]； `n` 长度偏离 1（超过 1e-6）返回 [`MeshError::InvalidParam`]，不替调用方悄悄归一。

```rust
Quadric::add(&mut self, other: &Self)
```
✅️完成 · 累加另一个二次型（同一顶点周围所有面的和）。

```rust
Quadric::error(&self, point: [f64; 3]) -> Result<f64>
```
✅️完成 · 某点上的误差取值 `pᵀQp`（`p = [x, y, z, 1]`）。  点的坐标非有限返回 [`MeshError::NotFinite`]。

## `l1_geom23_mesh::decimate`

文件：`src/11_decimate/02_collapse.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct DecimateOptions
```
成员：`ratio`, `preserve_boundary`
✅️完成 · 减面参数。

```rust
DecimateOptions::is_valid(&self) -> bool
```
✅️完成 · 参数是否可用（占比在 0..=1 内且有限）。

```rust
decimate(mesh: &Mesh, options: &DecimateOptions) -> Result<Mesh>
```
✅️完成 · 减面，返回新网格（不改入参）。

## `l1_geom23_mesh::measure`

文件：`src/12_measure/01_area.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
face_area(mesh: &Mesh, face: u32) -> Result<f64>
```
✅️完成 · 单个面的面积（面内三角扇累加）。

```rust
surface_area(mesh: &Mesh) -> Result<f64>
```
✅️完成 · 整份网格的表面积。

```rust
volume(mesh: &Mesh) -> Result<f64>
```
✅️完成 · 闭合网格的体积（散度定理）；未闭合或非流形时返回 `Unsupported`。  口径：先建半边结构做流形体检（[`crate::manifold::check`]），要求闭合且流形； 再按面内三角扇累加带符号体积 `Σ (a × b) · c / 6`，取绝对值（绕序朝内也给出正体积， 朝向对不对是 `flip::recalc_outward` 的事）。空网格体积为 0。

## `l1_geom23_mesh::bbox`

文件：`src/12_measure/02_bbox.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
bounds(mesh: &Mesh) -> Option<BBox3D>
```
✅️完成 · 顶点包围盒；空网格返回 `None`。

```rust
diagonal(mesh: &Mesh) -> Option<f64>
```
✅️完成 · 包围盒对角线长度（空网格为 `None`），可作雕刻格子尺寸的缺省值。

## `l1_geom23_mesh::io`

文件：`src/13_io/01_mesh_export.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct NamedMesh
```
成员：`name`, `mesh`
✅️完成 · 一份待导出的网格（名字用于 OBJ 的 `o` 行）。

```rust
NamedMesh::new(name: impl Into<String>, mesh: Mesh) -> Self
```
✅️完成 · 起一份待导出网格。

```rust
export_obj(meshes: &[NamedMesh]) -> MeshResult<Vec<u8>>
```
✅️完成 · OBJ 写出：`v` 行在前、`o`/`f` 按对象分段，索引整体 1 基（OBJ 规范要求）。  面索引越界、`face_vertex_counts` 与 `face_vertex_indices` 不一致、面顶点数不足 或索引尾部有剩余数据时返回错误；错误发生在写出前的几何校验阶段，调用方不会 拿到半份可当作成功结果的字节。

```rust
export(format: FormatId, meshes: &[NamedMesh]) -> MeshResult<Vec<u8>>
```
✅️完成 · 按格式分派网格写出。  当前仅 `FormatId::OBJ` 真正写出。glTF/GLB/FBX 依赖 V2 的材质、贴图、JSON/二进制 编码与文件输出模型，尚未按 V3 的 `Mesh`/契约迁移；这里保留明确的未支持错误。

