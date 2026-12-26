# l2_geom23_scene3d API

模块 15 个 / 函数 140 个 / 类型 28 个 / 常量 6 个 / 再导出 3 个；✅️完成 177 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l2_geom23_scene3d`](#l2_geom23_scene3d) | 3 | 3 | 0 | 0 | 0 | 0 | 3 |
| [`l2_geom23_scene3d::error`](#l2_geom23_scene3derror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l2_geom23_scene3d::node`](#l2_geom23_scene3dnode) | 15 | 15 | 0 | 4 | 11 | 0 | 0 |
| [`l2_geom23_scene3d::store`](#l2_geom23_scene3dstore) | 11 | 11 | 0 | 1 | 10 | 0 | 0 |
| [`l2_geom23_scene3d::scene`](#l2_geom23_scene3dscene) | 18 | 18 | 0 | 1 | 17 | 0 | 0 |
| [`l2_geom23_scene3d::xform_op`](#l2_geom23_scene3dxform_op) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l2_geom23_scene3d::world`](#l2_geom23_scene3dworld) | 7 | 7 | 0 | 0 | 7 | 0 | 0 |
| [`l2_geom23_scene3d::binding`](#l2_geom23_scene3dbinding) | 13 | 13 | 0 | 4 | 9 | 0 | 0 |
| [`l2_geom23_scene3d::object`](#l2_geom23_scene3dobject) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |
| [`l2_geom23_scene3d::bounds`](#l2_geom23_scene3dbounds) | 13 | 13 | 0 | 1 | 12 | 0 | 0 |
| [`l2_geom23_scene3d::dirty`](#l2_geom23_scene3ddirty) | 19 | 19 | 0 | 3 | 16 | 0 | 0 |
| [`l2_geom23_scene3d::pick`](#l2_geom23_scene3dpick) | 18 | 18 | 0 | 4 | 14 | 0 | 0 |
| [`l2_geom23_scene3d::view`](#l2_geom23_scene3dview) | 12 | 12 | 0 | 3 | 9 | 0 | 0 |
| [`l2_geom23_scene3d::orbit`](#l2_geom23_scene3dorbit) | 13 | 13 | 0 | 1 | 7 | 5 | 0 |
| [`l2_geom23_scene3d::gizmo`](#l2_geom23_scene3dgizmo) | 11 | 11 | 0 | 1 | 9 | 1 | 0 |

## `l2_geom23_scene3d`

文件：`src/lib.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 3）

```rust
pub use error::{Scene3dResult, SceneError};
```
✅️完成

```rust
pub use node::{Node, NodeId, NodeKind, UsdPrimRef};
```
✅️完成

```rust
pub use scene::Scene3d;
```
✅️完成

## `l2_geom23_scene3d::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum SceneError
```
成员：`Unsupported`, `NotFound`, `InvalidParam`, `Backend`
✅️完成 · `geom23_scene3d` 的错误。

```rust
type Scene3dResult<T> = core::result::Result<T, SceneError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<SceneError> for ContractError` 折叠）。

## `l2_geom23_scene3d::node`

文件：`src/01_node/01_node.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 4 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct NodeId
```
✅️完成 · 节点编号（`NodeStore` 里的槽位，删掉后槽位不复用）。

```rust
NodeId::from_index(index: u32) -> Self
```
✅️完成 · 由槽位下标构造；只给 store 用。

```rust
NodeId::index(self) -> u32
```
✅️完成 · 槽位下标。

```rust
struct UsdPrimRef
```
成员：`path`, `type_name`
✅️完成 · 与 USD 节点的对应关系（`3d场景.md` §11）：路径 + 原类型名。  `type_name` 保留原样，是为了「本层暂不支持的节点类型保存时原样写回」。

```rust
UsdPrimRef::new(path: SdfPath) -> Self
```
✅️完成 · 只要路径。

```rust
UsdPrimRef::with_type(path: SdfPath, type_name: impl Into<String>) -> Self
```
✅️完成 · 带类型名。

```rust
enum NodeKind
```
成员：`Xform`, `Mesh`, `Camera`, `Light`, `Group`
✅️完成 · 节点种类（`3d场景.md` §5）。  网格绑定装箱：一份 `Mesh` 带着几十万个点，直接内联会把每个节点都撑大， 变换 / 相机这类小节点也跟着付内存（clippy `large_enum_variant`）。

```rust
NodeKind::mesh(binding: MeshBinding) -> Self
```
✅️完成 · 造一个网格节点（自动装箱）。

```rust
NodeKind::type_name(&self) -> &'static str
```
✅️完成 · USD 侧的对应类型名（`Group` 对应 `Scope`）。

```rust
NodeKind::affects_bounds(&self) -> bool
```
✅️完成 · 是否参与包围盒（相机与灯光不参与，`3d场景.md` §8）。

```rust
struct Node
```
成员：`parent`, `children`, `kind`, `visible`, `source`
✅️完成 · 一个节点。

```rust
Node::new(kind: NodeKind) -> Self
```
✅️完成 · 新节点（无父、无子、可见、未绑定 USD）。

```rust
Node::is_visible(&self) -> bool
```
✅️完成 · 是否可见且所有祖先都可见（只看自身这一级，祖先由场景走）。

```rust
Node::type_name(&self) -> &'static str
```
✅️完成 · 类型名。

```rust
Node::xform_ops(&self) -> Option<&XformOps>
```
✅️完成 · 变换操作（非变换节点返回 `None`）。

## `l2_geom23_scene3d::store`

文件：`src/01_node/02_store.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct NodeStore
```
✅️完成 · 节点槽位表。

```rust
NodeStore::new() -> Self
```
✅️完成 · 空表。

```rust
NodeStore::insert(&mut self, node: Node) -> NodeId
```
✅️完成 · 放一个节点，返回新编号。

```rust
NodeStore::get(&self, id: NodeId) -> Option<&Node>
```
✅️完成 · 取节点。

```rust
NodeStore::get_mut(&mut self, id: NodeId) -> Option<&mut Node>
```
✅️完成 · 改节点。

```rust
NodeStore::take(&mut self, id: NodeId) -> Option<Node>
```
✅️完成 · 拿走一个节点（槽位置空，编号不复用）。

```rust
NodeStore::contains(&self, id: NodeId) -> bool
```
✅️完成 · 是否存在。

```rust
NodeStore::len(&self) -> usize
```
✅️完成 · 活着的节点数。

```rust
NodeStore::is_empty(&self) -> bool
```
✅️完成 · 一个节点都没有（只剩空槽）。

```rust
NodeStore::iter(&self) -> impl Iterator<Item = (NodeId, &Node)>
```
✅️完成 · 按编号升序遍历活着的节点。

```rust
NodeStore::iter_mut(&mut self) -> impl Iterator<Item = (NodeId, &mut Node)>
```
✅️完成 · 按编号升序改活着的节点。

## `l2_geom23_scene3d::scene`

文件：`src/01_node/03_scene.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 1 / 函数 17 / 常量 0 / 再导出 0）

```rust
struct Scene3d
```
成员：`root`
✅️完成 · 一个 3D 场景。

```rust
Scene3d::new() -> Self
```
✅️完成 · 新场景：只有根节点。

```rust
Scene3d::revision(&self) -> u64
```
✅️完成 · 结构修订号：任何增删改都加一（`3d场景.md` §7 的脏标记依据）。

```rust
Scene3d::node(&self, id: NodeId) -> Result<&Node>
```
✅️完成 · 取节点。

```rust
Scene3d::node_mut(&mut self, id: NodeId) -> Result<&mut Node>
```
✅️完成 · 改节点。

```rust
Scene3d::kind(&self, id: NodeId) -> Result<&NodeKind>
```
✅️完成 · 节点种类。

```rust
Scene3d::add_child(&mut self, parent: NodeId, kind: NodeKind) -> Result<NodeId>
```
✅️完成 · 加一个子节点，返回新编号。

```rust
Scene3d::remove(&mut self, id: NodeId) -> Result<()>
```
✅️完成 · 删除一个节点及其整棵子树；根不能删。

```rust
Scene3d::reparent(&mut self, id: NodeId, new_parent: NodeId) -> Result<()>
```
✅️完成 · 换父节点；会成环时拒绝。

```rust
Scene3d::children(&self, id: NodeId) -> Result<&[NodeId]>
```
✅️完成 · 直接子节点。

```rust
Scene3d::descendants(&self, id: NodeId) -> Result<Vec<NodeId>>
```
✅️完成 · 整棵子树（先序、不含自己）。

```rust
Scene3d::is_ancestor(&self, ancestor: NodeId, node: NodeId) -> bool
```
✅️完成 · `ancestor` 是否 `node` 的严格祖先。

```rust
Scene3d::is_visible_in_hierarchy(&self, id: NodeId) -> bool
```
✅️完成 · 自身与所有祖先都可见。

```rust
Scene3d::set_visible(&mut self, id: NodeId, visible: bool) -> Result<()>
```
✅️完成 · 设可见性。

```rust
Scene3d::iter(&self) -> impl Iterator<Item = (NodeId, &Node)>
```
✅️完成 · 按编号升序遍历全部节点（含根）。

```rust
Scene3d::first_camera(&self) -> Option<NodeId>
```
✅️完成 · 第一台可见的相机节点（先序遍历，跳过不可见子树）。  `view` 与 `pick` 只有相机参数（内参），外参得从场景里的相机节点取（`3d场景.md` §6 §10）。

```rust
Scene3d::node_count(&self) -> usize
```
✅️完成 · 活着的节点数（含根）。

```rust
Scene3d::touch(&mut self)
```
✅️完成 · 结构变了：修订号加一。

## `l2_geom23_scene3d::xform_op`

文件：`src/02_xform/01_op.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum XformOp
```
成员：`Translate`, `Rotate`, `Scale`, `Transform`
✅️完成 · 一个变换操作。

```rust
XformOp::usd_name(&self) -> &'static str
```
✅️完成 · USD 的属性名。

```rust
XformOp::is_identity(&self) -> bool
```
✅️完成 · 是否不起作用（零平移、单位缩放、单位四元数、单位阵）。

```rust
struct XformOps
```
成员：`ops`, `reset_stack`
✅️完成 · 一组有序变换操作。

```rust
XformOps::new() -> Self
```
✅️完成 · 空堆栈。

```rust
XformOps::with_ops(ops: Vec<XformOp>) -> Self
```
✅️完成 · 由一串操作构造。

```rust
XformOps::push(&mut self, op: XformOp)
```
✅️完成 · 追加一个操作。

```rust
XformOps::len(&self) -> usize
```
✅️完成 · 操作个数。

```rust
XformOps::is_empty(&self) -> bool
```
✅️完成 · 没有操作。

```rust
XformOps::clear(&mut self)
```
✅️完成 · 清空操作（`reset_stack` 保持不动）。

```rust
XformOps::identifiers(&self) -> Vec<&'static str>
```
✅️完成 · 全部操作名，写 `xformOpOrder` 时按这个顺序。

```rust
XformOps::is_identity(&self) -> bool
```
✅️完成 · 所有操作都不起作用。

## `l2_geom23_scene3d::world`

文件：`src/02_xform/02_world.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 0 / 函数 7 / 常量 0 / 再导出 0）

```rust
multiply(lhs: AffineTransform, rhs: AffineTransform) -> AffineTransform
```
✅️完成 · 行向量口径的矩阵乘法：`p' = p * lhs * rhs`，即先施加 `lhs` 再施加 `rhs`。

```rust
op_matrix(op: &XformOp) -> AffineTransform
```
✅️完成 · 一个操作对应的矩阵。

```rust
ops_transform(ops: &XformOps) -> AffineTransform
```
✅️完成 · 一组操作合成一个矩阵（`xformOpOrder` 语义：靠后的先作用于点）。

```rust
local_transform(scene: &Scene3d, node: NodeId) -> Result<AffineTransform>
```
✅️完成 · 节点的局部变换（自身 `XformOps` 合成，`3d场景.md` §6）。  非变换节点（分组 / 网格 / 相机 / 灯光）返回单位阵：这些节点自身不改换坐标。

```rust
world_transform(scene: &Scene3d, node: NodeId) -> Result<AffineTransform>
```
✅️完成 · 节点的世界变换（根向下逐级相乘，遇 `!resetXformStack!` 断开）。

```rust
to_euler_deg(quat: Quat) -> Result<Vector3>
```
✅️完成 · 四元数 → 欧拉角（度，USD 的 XYZ 顺序），只用于显示与输入。

```rust
from_euler_deg(degrees: Vector3) -> Result<Quat>
```
✅️完成 · 欧拉角（度，USD 的 XYZ 顺序）→ 四元数；非单位输入会被归一。

## `l2_geom23_scene3d::binding`

文件：`src/03_object/01_binding.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 4 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct MeshRef
```
成员：`mesh`, `path`
✅️完成 · 网格引用：一份网格数据 + 它的 USD 出处（新建场景为 `None`）。

```rust
MeshRef::new(mesh: Mesh) -> Self
```
✅️完成 · 只要数据。

```rust
MeshRef::with_path(mesh: Mesh, path: SdfPath) -> Self
```
✅️完成 · 数据 + USD 路径。

```rust
MeshRef::vertex_count(&self) -> usize
```
✅️完成 · 顶点数。

```rust
MeshRef::is_empty(&self) -> bool
```
✅️完成 · 没有面也没有点。

```rust
struct MaterialRef
```
成员：`name`, `path`
✅️完成 · 材质引用（定义未定，见 `3d场景.md` §15）。

```rust
MaterialRef::new(name: impl Into<String>) -> Self
```
✅️完成 · 只要名字。

```rust
MaterialRef::with_path(name: impl Into<String>, path: SdfPath) -> Self
```
✅️完成 · 名字 + USD 路径。

```rust
struct MeshBinding
```
成员：`mesh`, `material`
✅️完成 · 网格节点上的绑定。

```rust
MeshBinding::new(mesh: Mesh) -> Self
```
✅️完成 · 只绑网格。

```rust
MeshBinding::with_material(mut self, material: MaterialRef) -> Self
```
✅️完成 · 绑上材质。

```rust
struct LightBinding
```
成员：`kind`, `intensity`, `color`
✅️完成 · 灯光节点上的参数（契约层类型，单位随 `LightKind`，§2.4）。

```rust
LightBinding::effective_intensity(&self) -> f64
```
✅️完成 · 有效强度：`value × 2^exposure`。

## `l2_geom23_scene3d::object`

文件：`src/03_object/02_object.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
mesh(scene: &Scene3d, node: NodeId) -> Result<&MeshBinding>
```
✅️完成 · 网格绑定（不是网格节点就报参数错误，不猜）。

```rust
mesh_mut(scene: &mut Scene3d, node: NodeId) -> Result<&mut MeshBinding>
```
✅️完成 · 可改的网格绑定。

```rust
camera(scene: &Scene3d, node: NodeId) -> Result<CameraParams>
```
✅️完成 · 相机参数。

```rust
light(scene: &Scene3d, node: NodeId) -> Result<LightBinding>
```
✅️完成 · 灯光参数。

```rust
set_material( scene: &mut Scene3d, node: NodeId, material: Option<MaterialRef>, ) -> Result<()>
```
✅️完成 · 改材质绑定（`None` 表示回到默认材质）。

```rust
struct UsdNodeSpec
```
成员：`path`, `type_name`, `xform`, `mesh`, `material`, `camera`, `light`, `unsupported`
✅️完成 · 交给 `geom23_usd` 的一份节点描述（`3d场景.md` §11「本层把节点转为 USD 数据」）。  一份描述对应一个 prim：路径 + 类型名 + 负载。负载按类型只填对应那一项， 其余为 `None`；这样 `geom23_usd` 不必认识本层的节点枚举。

```rust
UsdNodeSpec::new(path: SdfPath, type_name: impl Into<String>) -> Self
```
✅️完成 · 由路径与类型名起一份空描述。

```rust
UsdNodeSpec::node_kind(&self) -> NodeKind
```
✅️完成 · 这份描述对应的节点种类。

```rust
write_to_usd(scene: &Scene3d, node: NodeId, path: &SdfPath) -> Result<Vec<UsdNodeSpec>>
```
✅️完成 · 把一棵子树摊平成 USD 描述（先序；`path` 是这个节点自己的 prim 路径）。

```rust
read_from_usd( scene: &mut Scene3d, parent: NodeId, specs: &[UsdNodeSpec], ) -> Result<Vec<NodeId>>
```
✅️完成 · 把一份 USD 描述装回节点树（按 prim 路径还原父子层级，返回按列表顺序的新编号）。  层级判据是路径：`/World/Holder/Mesh1` 挂到本批里路径为 `/World/Holder` 的那一项下面； 父路径不在本批内的，挂到 `parent` 上。

## `l2_geom23_scene3d::bounds`

文件：`src/04_bounds/01_bounds.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 1 / 函数 12 / 常量 0 / 再导出 0）

```rust
mesh_bounds(mesh: &Mesh) -> Option<BBox3D>
```
✅️完成 · 一份网格点集的包围盒；没有点返回 `None`。

```rust
local_bounds(scene: &Scene3d, node: NodeId) -> Result<Option<BBox3D>>
```
✅️完成 · 节点的局部包围盒（`3d场景.md` §8）。  相机 / 灯光返回 `Ok(None)`；空分组也返回 `Ok(None)`（没有可包含的几何）。

```rust
world_bounds(scene: &Scene3d, node: NodeId) -> Result<Option<BBox3D>>
```
✅️完成 · 节点的世界包围盒（`3d场景.md` §8）。  网格节点的局部盒经世界变换后重取轴对齐盒；分组 / 变换节点递归合并子节点的世界盒。 相机 / 灯光返回 `Ok(None)`；没有几何的子树也返回 `Ok(None)`。

```rust
struct BoundsCache
```
✅️完成 · 包围盒缓存：按节点编号存局部 / 世界盒，供 `update` 增量刷新（`3d场景.md` §7）。

```rust
BoundsCache::new() -> Self
```
✅️完成 · 空缓存。

```rust
BoundsCache::local(&self, node: NodeId) -> Option<BBox3D>
```
✅️完成 · 取局部盒。

```rust
BoundsCache::set_local(&mut self, node: NodeId, bounds: BBox3D)
```
✅️完成 · 存局部盒。

```rust
BoundsCache::world(&self, node: NodeId) -> Option<BBox3D>
```
✅️完成 · 取世界盒。

```rust
BoundsCache::set_world(&mut self, node: NodeId, bounds: BBox3D)
```
✅️完成 · 存世界盒。

```rust
BoundsCache::remove(&mut self, node: NodeId)
```
✅️完成 · 丢掉一个节点的两档盒（节点被删时用）。

```rust
BoundsCache::clear(&mut self)
```
✅️完成 · 清空。

```rust
BoundsCache::len(&self) -> usize
```
✅️完成 · 缓存了多少个节点（两档合并计数）。

```rust
BoundsCache::is_empty(&self) -> bool
```
✅️完成 · 一个都没有。

## `l2_geom23_scene3d::dirty`

文件：`src/05_update/01_dirty.rs` · 共 19 条（✅️完成 19 / ❌️骨架 0；类型 3 / 函数 16 / 常量 0 / 再导出 0）

```rust
struct DirtyQueue
```
✅️完成 · 待重算的节点清单（去重、保持首次标记顺序）。

```rust
DirtyQueue::new() -> Self
```
✅️完成 · 空队列。

```rust
DirtyQueue::mark(&mut self, node: NodeId)
```
✅️完成 · 标记一个节点；已在队列里就不重复加。

```rust
DirtyQueue::mark_subtree(&mut self, scene: &Scene3d, node: NodeId) -> Result<()>
```
✅️完成 · 标记一个节点及其整棵子树（变换改了要带上后代，`3d场景.md` §7）。

```rust
DirtyQueue::contains(&self, node: NodeId) -> bool
```
✅️完成 · 是否已标记。

```rust
DirtyQueue::len(&self) -> usize
```
✅️完成 · 待处理个数。

```rust
DirtyQueue::is_empty(&self) -> bool
```
✅️完成 · 没有待处理项。

```rust
DirtyQueue::take(&mut self) -> Vec<NodeId>
```
✅️完成 · 取出全部待处理项（队列清空）。

```rust
DirtyQueue::clear(&mut self)
```
✅️完成 · 清空。

```rust
struct UpdateReport
```
成员：`recomputed`, `recompute_count`
✅️完成 · 一次统一处理的结果。

```rust
struct UpdateCache
```
✅️完成 · 世界变换与世界包围盒的两档缓存（`3d场景.md` §7）。  只存被 [`apply`] 算过的节点；渲染与拾取读不到时按需现算，不影响正确性。

```rust
UpdateCache::new() -> Self
```
✅️完成 · 空缓存。

```rust
UpdateCache::world_of(&self, node: NodeId) -> Option<AffineTransform>
```
✅️完成 · 取某节点的世界变换。

```rust
UpdateCache::bounds_of(&self, node: NodeId) -> Option<BBox3D>
```
✅️完成 · 取某节点的世界包围盒。

```rust
UpdateCache::remove(&mut self, node: NodeId)
```
✅️完成 · 丢掉一个节点的两档缓存（节点被删时用）。

```rust
UpdateCache::clear(&mut self)
```
✅️完成 · 清空。

```rust
UpdateCache::len(&self) -> usize
```
✅️完成 · 缓存了多少个节点（世界变换与世界盒合并计数）。

```rust
UpdateCache::is_empty(&self) -> bool
```
✅️完成 · 一个都没有。

```rust
apply( scene: &Scene3d, queue: &mut DirtyQueue, cache: &mut UpdateCache, ) -> Result<UpdateReport>
```
✅️完成 · 统一处理一次：更新队列里各节点的世界变换与世界包围盒（`3d场景.md` §7）。  队列由 [`DirtyQueue::mark_subtree`] 展开过后代，所以这里只管逐条重算，不再扩散范围。 队列里已删除的节点直接跳过（不进 `recomputed`，也不报错）：删节点后清缓存是编辑器的事， 不该让一次帧前处理整体失败。

## `l2_geom23_scene3d::pick`

文件：`src/06_pick/01_pick.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 4 / 函数 14 / 常量 0 / 再导出 0）

```rust
struct Viewport
```
成员：`width`, `height`
✅️完成 · 视口尺寸（像素，左上角为原点，`00_doc/00_契约.md` §2.6）。

```rust
Viewport::new(width: f64, height: f64) -> Result<Self>
```
✅️完成 · 新建，宽高必须为正。

```rust
Viewport::aspect_ratio(self) -> f64
```
✅️完成 · 宽高比。

```rust
Viewport::contains(self, point: [f64; 2]) -> bool
```
✅️完成 · 屏幕点是否落在视口内（含边界）。

```rust
struct Ray
```
成员：`origin`, `direction`
✅️完成 · 一条世界空间射线。

```rust
Ray::new(origin: Point3D, direction: Vector3) -> Self
```
✅️完成 · 由起点与方向构造。

```rust
Ray::point_at(&self, t: f64) -> Point3D
```
✅️完成 · 射线上参数 `t` 处的点。

```rust
Ray::as_ray3d(&self) -> Ray3D
```
✅️完成 · 换成契约层射线（给 `geom23_math` 的求交用）。

```rust
struct ViewCamera
```
成员：`eye`, `right`, `up`, `forward`, `tan_x`, `tan_y`, `width`, `height`
✅️完成 · 由轨道相机与视口像素画幅建的**针孔视口相机**（Y 上、右手系、水平视场角）。  与 [`screen_to_ray`] 遵循同一屏幕口径（原点左上、像素坐标）：`screen_ray` 给世界射线， `project` 把世界点投回屏幕（相机背后返回 `None`），`depth` 给沿前向的深度。 交互叠加层（把手 / 灯光图标）与点选共用这一份投影，不再各写一套针孔公式。

```rust
ViewCamera::from_orbit(orbit: &Orbit, width: f64, height: f64) -> Option<Self>
```
✅️完成 · 由轨道相机与视口像素画幅建针孔相机基（`fov_deg` 为水平视场角）；尺寸 / 视场非法返回 `None`。

```rust
ViewCamera::screen_ray(&self, x: f64, y: f64) -> ([f64; 3], [f64; 3])
```
✅️完成 · 屏幕像素 `(x, y)`（原点左上）→ 世界射线 `(起点, 单位方向)`。

```rust
ViewCamera::project(&self, point: [f64; 3]) -> Option<[f64; 2]>
```
✅️完成 · 世界点 → 屏幕像素；在相机背后（深度 ≤ 0）返回 `None`。

```rust
ViewCamera::depth(&self, point: [f64; 3]) -> f64
```
✅️完成 · 一点在相机坐标系里的深度（沿相机前方向的距离，单位米）。

```rust
ViewCamera::world_per_pixel(&self, depth: f64) -> Option<f64>
```
✅️完成 · 相机深度 `depth`（米，必须为正的有限数）处，一个屏幕像素覆盖的世界长度： `2·depth·tan_x / width`；非法输入返回 `None`（不猜、不 panic）。

```rust
struct PickHit
```
成员：`node`, `distance`, `point`, `normal`
✅️完成 · 一次拾取命中。

```rust
screen_to_ray( camera: &CameraParams, camera_world: &AffineTransform, viewport: &Viewport, point: [f64; 2], ) -> Result<Ray>
```
✅️完成 · 屏幕坐标 → 世界射线（相机看向 −Z，`00_doc/00_契约.md` §2.1）。  `camera_world` 是相机节点的世界变换；屏幕点允许落在视口外（透视下仍是合法射线）， 视口只用来定比例。

```rust
closest_point_on_ray(origin: Point3D, direction: Vector3, point: Point3D) -> Point3D
```
✅️完成 · 射线 `origin + direction·t` 上离 `point` 最近的点（等价于过 `point`、正对射线的平面交点）。  `direction` 不必单位化（内部按 `dot(dir, dir)` 归一）；退化方向返回 `origin`。

```rust
pick( scene: &Scene3d, camera: &CameraParams, viewport: &Viewport, point: [f64; 2], ) -> Result<Option<PickHit>>
```
✅️完成 · 拾取：返回最近命中的对象与点（`3d场景.md` §9）。

## `l2_geom23_scene3d::view`

文件：`src/07_view/01_view.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 3 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct ViewItem
```
成员：`node`, `mesh`, `world`, `material`
✅️完成 · 一个待绘制的网格对象。

```rust
struct LightItem
```
成员：`node`, `kind`, `intensity`, `color`, `world`
✅️完成 · 一盏待绘制的灯。

```rust
struct RenderView
```
成员：`camera`, `viewport`, `items`, `lights`
✅️完成 · 一帧的渲染数据（交给 `render`）。

```rust
RenderView::is_empty(&self) -> bool
```
✅️完成 · 没有可绘制对象。

```rust
RenderView::item_count(&self) -> usize
```
✅️完成 · 网格对象数。

```rust
RenderView::light_count(&self) -> usize
```
✅️完成 · 灯光数。

```rust
camera_world(scene: &Scene3d) -> Result<Option<AffineTransform>>
```
✅️完成 · 相机节点的世界变换（场景里第一台可见相机，`3d场景.md` §6）。

```rust
view_matrix(camera_world: &AffineTransform) -> Result<Mat4>
```
✅️完成 · 视图矩阵（世界 → 相机）：相机世界变换的逆。

```rust
projection_matrix(camera: &CameraParams, viewport: &Viewport) -> Result<Mat4>
```
✅️完成 · 投影矩阵（相机 → NDC `[-1, 1]`）。  透视直接用 `horizontal_fov_deg`；正交没有单独的宽度字段，按 `horizontal_fov_deg` 在 `focus_distance` 处的视锥宽度换算（口径写在这里，不在调用点各猜一次）。

```rust
build_view( scene: &Scene3d, camera: &CameraParams, viewport: &Viewport, ) -> Result<RenderView>
```
✅️完成 · 整理渲染数据：可见性、世界变换、视锥体裁剪、按材质分组（`3d场景.md` §10）。

```rust
frustum_planes(view_projection: &Mat4) -> [[f64; 4]; 6]
```
✅️完成 · 六平面视锥（行向量口径：`p' = p * VP`，列即系数）。  平面顺序：左、右、下、上、近、远；每平面满足 `dot(p, plane) >= 0` 即在视锥内。

```rust
aabb_visible(planes: &[[f64; 4]; 6], bounds: &BBox3D) -> bool
```
✅️完成 · 轴对齐包围盒是否与视锥相交（`false` = 完全在外，可裁）。

## `l2_geom23_scene3d::orbit`

文件：`src/07_view/02_orbit.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 1 / 函数 7 / 常量 5 / 再导出 0）

```rust
const MIN_DISTANCE: f64 = 1.2
```
✅️完成 · 轨道相机距目标的最小距离（米）。

```rust
const MAX_DISTANCE: f64 = 40.0
```
✅️完成 · 轨道相机距目标的最大距离（米）。

```rust
const ROTATE_DEG_PER_PT: f64 = 0.3
```
✅️完成 · 拖 1 pt 转多少度（俯仰 / 偏航同一刻度）。

```rust
const DOLLY_STEP: f64 = 0.9
```
✅️完成 · 每格滚轮的距离倍率（正向上滚 = 推近）。

```rust
const PITCH_LIMIT_DEG: f64 = 85.0
```
✅️完成 · 俯仰角上限（±度；不让机位翻到头顶正上方导致 up 退化）。

```rust
struct Orbit
```
成员：`target`, `distance`, `yaw_deg`, `pitch_deg`, `fov_deg`
✅️完成 · 轨道相机：绕 `target` 转的机位。

```rust
Orbit::new(target: Point3D, distance: f64, yaw_deg: f64, pitch_deg: f64, fov_deg: f64) -> Self
```
✅️完成 · 直接指定轨道参数（俯仰夹在 ±[`PITCH_LIMIT_DEG`]，距离夹在 [`MIN_DISTANCE`, `MAX_DISTANCE`]，偏航折回 `(-180, 180]`）。

```rust
Orbit::from_eye(eye: Point3D, target: Point3D, fov_deg: f64) -> Self
```
✅️完成 · 由「机位 + 看向点 + 水平视场角」反推轨道参数（看相机所在的观测方向）。

```rust
Orbit::position(&self) -> Point3D
```
✅️完成 · 当前机位（世界坐标，米）。

```rust
Orbit::forward(&self) -> Option<Vector3>
```
✅️完成 · 当前前向（机位指向目标，已归一）；机位与目标重合返回 `None`。

```rust
Orbit::rotate(&mut self, dx_pt: f64, dy_pt: f64)
```
✅️完成 · 左键拖动：`dx_pt` 向右为正、`dy_pt` 向下为正（逻辑像素），拖动 1 pt 转 [`ROTATE_DEG_PER_PT`] 度；俯仰夹在 ±[`PITCH_LIMIT_DEG`]。

```rust
Orbit::dolly(&mut self, notches: f64) -> bool
```
✅️完成 · 滚轮推拉：`notches` 为正向上滚（推近），距离乘 `DOLLY_STEP^notches` 并夹在 `[MIN_DISTANCE, MAX_DISTANCE]`；距离真的变了返回 `true`（到边界返回 `false`）。

```rust
Orbit::pan(&mut self, dx_pt: f64, dy_pt: f64, width: f64, height: f64) -> bool
```
✅️完成 · 轨道相机平移：把屏幕拖动 `(dx_pt, dy_pt)`（逻辑像素，右 / 下为正）折成世界平移量改 [`Orbit::target`]，内容跟手（右拖内容右移、下拖内容下移）。  每像素世界长度 = `2 · distance · tan(fov / 2) / width`，沿相机右 / 上方向反向移目标点 （右方向 `(cos yaw, 0, −sin yaw)`，上方向 `(−sin pitch·sin yaw, cos pitch, −sin pitch·cos yaw)`）。 参数非有限、视口宽高 ≤ 0 或距离 ≤ 0 时不改机位并返回 `false`。

## `l2_geom23_scene3d::gizmo`

文件：`src/08_gizmo/01_gizmo.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 9 / 常量 1 / 再导出 0）

```rust
enum Axis
```
成员：`X`, `Y`, `Z`
✅️完成 · 把手轴。

```rust
const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z]
```
✅️完成 · 全部三轴（画把手顺序：X、Y、Z）。

```rust
Axis::index(self) -> usize
```
✅️完成 · 轴下标（0 = X、1 = Y、2 = Z）。

```rust
Axis::vector(self) -> [f64; 3]
```
✅️完成 · 单位方向向量（世界 / 局部系同向，Y 上）。

```rust
Axis::label(self) -> &'static str
```
✅️完成 · 轴名。

```rust
Axis::color(self) -> [f32; 3]
```
✅️完成 · 线性颜色（X 红 / Y 绿 / Z 蓝）。

```rust
ring_points(center: Point3D, radius: f64, axis: Axis, segments: usize) -> Vec<Point3D>
```
✅️完成 · 绕轴圆环采样点（世界坐标）：`segments` 段至少 3，返回 `segments + 1` 个点（末点与首点重合，直接 `windows(2)` 成闭合折线）。  局部圆平面：X 轴用 YZ 平面、Y 轴用 XZ 平面、Z 轴用 XY 平面；`radius` 取绝对值，非有限返回空表。

```rust
orthonormal_basis(axis: Vector3) -> (Vector3, Vector3)
```
✅️完成 · 与 `axis` 正交的一对单位向量（保证右手系；零轴按 +Y 兜底）。

```rust
ring_segments( center: Point3D, axis: Vector3, radius: f64, segments: usize, on: usize, off: usize, ) -> Vec<(Point3D, Point3D)>
```
✅️完成 · 绕任意 `axis` 的圆环 / 虚线环折线段：每 `on + off` 段里画 `on` 段（`off = 0` 即实线）。

```rust
dashed_segment( a: Point3D, b: Point3D, on: usize, off: usize, ) -> Vec<(Point3D, Point3D)>
```
✅️完成 · 等距虚线：把 `a → b` 切成 `on + off` 段，只留前 `on` 段。

```rust
cone_segments( base: Point3D, dir: Vector3, length: f64, radius: f64, segments: usize, ) -> Vec<(Point3D, Point3D)>
```
✅️完成 · 线锥（底圈 + 母线）：`base` 是底面圆心，`dir` 指向尖端；母线根数 `segments.clamp(3, 4)`。

