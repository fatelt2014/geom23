# l4_geom23_3d API

模块 7 个 / 函数 60 个 / 类型 19 个 / 常量 0 个 / 再导出 6 个；✅️完成 85 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l4_geom23_3d`](#l4_geom23_3d) | 6 | 6 | 0 | 0 | 0 | 0 | 6 |
| [`l4_geom23_3d::error`](#l4_geom23_3derror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l4_geom23_3d::document`](#l4_geom23_3ddocument) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l4_geom23_3d::object`](#l4_geom23_3dobject) | 19 | 19 | 0 | 2 | 17 | 0 | 0 |
| [`l4_geom23_3d::tool`](#l4_geom23_3dtool) | 28 | 28 | 0 | 7 | 21 | 0 | 0 |
| [`l4_geom23_3d::pipeline`](#l4_geom23_3dpipeline) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l4_geom23_3d::hydra`](#l4_geom23_3dhydra) | 13 | 13 | 0 | 3 | 10 | 0 | 0 |

## `l4_geom23_3d`

文件：`src/lib.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 6）

```rust
pub use document::{Document3d, DocumentSource};
```
✅️完成

```rust
pub use error::{Doc3dResult, Error3d};
```
✅️完成

```rust
pub use hydra::{SceneDelegate, SyncRecord, SyncSink};
```
✅️完成

```rust
pub use object::{PrimitiveKind, SceneObject};
```
✅️完成

```rust
pub use pipeline::{flow_for, run, Operation, RunOutput, Step};
```
✅️完成

```rust
pub use tool::{ModelingOp, SelectMode, ToolGroup, ToolKind, ToolPhase, ToolResult, ToolSession};
```
✅️完成

## `l4_geom23_3d::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum Error3d
```
成员：`Unsupported`, `NotFound`, `InvalidParam`, `Backend`
✅️完成 · `geom23_3d` 的错误。

```rust
type Doc3dResult<T> = core::result::Result<T, Error3d>
```
✅️完成 · 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

## `l4_geom23_3d::document`

文件：`src/01_document/01_document.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum DocumentSource
```
成员：`New`, `Usd`
✅️完成 · 文档来源。

```rust
struct Document3d
```
成员：`scene`
✅️完成 · 一份 3D 文档。

```rust
Document3d::new() -> Result<Self>
```
✅️完成 · 新建：建立空的 3D 场景（`2d.md` §5.5「新建」）。

```rust
Document3d::source(&self) -> &DocumentSource
```
✅️完成 · 文档来源。

```rust
Document3d::revision(&self) -> u64
```
✅️完成 · 文档改动计数（任何改动都 +1，`2d.md` §3 的 `mark_changed` 由上层调用）。

```rust
Document3d::mark_changed(&mut self)
```
✅️完成 · 记一次改动。

```rust
Document3d::open_usd(bytes: &[u8], path: &str) -> Result<Self>
```
✅️完成 · 打开 USD：`.usda` 字节 → `geom23_usd::Stage` → prim 描述 → 节点树 （`2d.md` §5.5）。  只认 `.usda` 文本层（二进制 `.usdc` / 包 `.usdz` 由 `geom23_usd` 报 `Unsupported`， 本层不换口径）。

```rust
Document3d::open_usd_specs(specs: &[UsdNodeSpec], path: &str) -> Result<Self>
```
✅️完成 · 把 `geom23_usd` 读出的 prim 描述装成文档（`2d.md` §5.5 第二步）。  描述 → 节点树归 `geom23_scene3d::object::read_from_usd`，本层只起文档、记来源。

```rust
Document3d::save_usd(&self) -> Result<Vec<u8>>
```
✅️完成 · 保存 USD：场景 → prim 描述 → `geom23_usd::Stage` → `.usda` 字节 （`2d.md` §5.5：不支持的内容原样保留）。  变换一律经 `geom23_usd::xform::Xformable` 落盘：translate / rotateXYZ / scale 三件套 与 `xformOp:transform`（整矩阵 `matrix4d`）都写得进去。

```rust
Document3d::save_usd_specs(&self) -> Result<Vec<UsdNodeSpec>>
```
✅️完成 · 场景 → prim 描述列表（`2d.md` §5.5 第一步）。  起点固定为 `/World`；本层不认识的 USD 类型由 `read_from_usd` 侧留成空节点 + 原类型名，写出来照样是原类型名，不丢数据。

```rust
Document3d::export_mesh(&self, objects: &[NodeId], format: FormatId) -> Result<Vec<u8>>
```
✅️完成 · 导出网格：按传入的对象节点取本地网格、组装 [`NamedMesh`]，再交给 `geom23_mesh::io` 按格式写出（`2d.md` §5.5）。  节点不存在、传入网格子节点或其他非对象节点时直接报错，不静默跳过。 导出是只读操作：不写场景、不增加文档 revision。当前 OBJ 可写出； glTF/GLB/FBX 等格式的归属与未完成原因由下层错误明确返回。

```rust
Document3d::prim_count(&self) -> usize
```
✅️完成 · 场景里能写进 USD 的 prim 数（验收用）。

## `l4_geom23_3d::object`

文件：`src/02_object/01_object.rs` · 共 19 条（✅️完成 19 / ❌️骨架 0；类型 2 / 函数 17 / 常量 0 / 再导出 0）

```rust
enum PrimitiveKind
```
成员：`Cube`, `Sphere`, `Cylinder`, `Plane`
✅️完成 · 原始体（`2d.md` §5.4「原始体」一行）。

```rust
PrimitiveKind::name(self) -> &'static str
```
✅️完成 · 建网格时用的名字前缀。

```rust
PrimitiveKind::build_mesh(self) -> Result<Mesh>
```
✅️完成 · 交给 `geom23_mesh` 生成网格（`2d.md` §5.3「新建对象」第一步）。  基本体生成已在下层写实；参数或几何错误经 `Error3d::from` 原样上抛，本层不拼顶点。

```rust
struct SceneObject
```
成员：`node`, `mesh`, `name`
✅️完成 · 对象视图：变换节点 + 网格节点 + 名字。

```rust
create(doc: &mut Document3d, kind: PrimitiveKind, name: &str) -> Result<SceneObject>
```
✅️完成 · 新建对象：`geom23_mesh` 生成网格 → 场景树加节点 → 选中新节点（`2d.md` §5.3）。

```rust
create_with_mesh(doc: &mut Document3d, mesh: Mesh, name: &str) -> Result<SceneObject>
```
✅️完成 · 用现成网格建对象（原始体求值通了之后 `create` 就走这条）。

```rust
duplicate(doc: &mut Document3d, object: NodeId) -> Result<SceneObject>
```
✅️完成 · 复制网格数据与节点 → 落在原对象**同一个父**下（`2d.md` §5.3「复制」，与 Blender 一致： 复制件和原件平级，不挂成子节点，否则原件一删复制件跟着没）。

```rust
delete(doc: &mut Document3d, object: NodeId) -> Result<()>
```
✅️完成 · 从场景树移除节点；USD 节点只做删除标记（`2d.md` §5.3「删除」）。  「删除标记」要落到 Stage 上才算数（`geom23_usd` 的 Stage 还没通）， 所以这里只做场景树侧的移除，标记留给 USD 侧补齐（见协作看板）。

```rust
rename(doc: &mut Document3d, object: NodeId, name: &str) -> Result<()>
```
✅️完成 · 改名（`2d.md` §5.3「改名、改父子」）。

```rust
reparent(doc: &mut Document3d, object: NodeId, parent: NodeId) -> Result<()>
```
✅️完成 · 改父子关系（`2d.md` §5.3「改名、改父子」）。

```rust
set_transform(doc: &mut Document3d, object: NodeId, ops: XformOps) -> Result<()>
```
✅️完成 · 改节点变换：整份 `xformOpOrder` 替换（`2d.md` §5.3「变换」）。

```rust
transform_of(doc: &Document3d, object: NodeId) -> Result<XformOps>
```
✅️完成 · 读回节点变换（[`set_transform`] 的反向）；节点不是对象时如实报错。

```rust
set_visible(doc: &mut Document3d, object: NodeId, visible: bool) -> Result<()>
```
✅️完成 · 显示与隐藏：修改节点的可见性（`2d.md` §5.3）。

```rust
list(doc: &Document3d) -> Result<Vec<SceneObject>>
```
✅️完成 · 列出场景里的对象（先序遍历，一个 `Xform` 节点 + 网格子节点算一个对象）。

```rust
find(doc: &Document3d, name: &str) -> Option<SceneObject>
```
✅️完成 · 按名字找对象。

```rust
view(doc: &Document3d, object: NodeId) -> Result<SceneObject>
```
✅️完成 · 取对象组合（校验它确实是对象）。

```rust
mesh_mut(doc: &mut Document3d, object: NodeId) -> Result<&mut Mesh>
```
✅️完成 · 取对象网格的可写引用。

```rust
mesh_of(doc: &Document3d, object: NodeId) -> Result<&Mesh>
```
✅️完成 · 取对象网格。

```rust
count(doc: &Document3d) -> usize
```
✅️完成 · 场景里的对象数。

## `l4_geom23_3d::tool`

文件：`src/03_tool/01_tool.rs` · 共 28 条（✅️完成 28 / ❌️骨架 0；类型 7 / 函数 21 / 常量 0 / 再导出 0）

```rust
enum SelectMode
```
成员：`Object`, `Vertex`, `Edge`, `Face`
✅️完成 · 选择模式（`2d.md` §5.4：对象 / 点 / 线 / 面四级）。

```rust
enum ToolGroup
```
成员：`Selection`, `Transform`, `Modeling`, `Primitive`, `Sculpt`, `Scene`
✅️完成 · 工具大类（`2d.md` §5.4 的六行）。

```rust
enum ToolKind
```
成员：`PointSelect`, `BoxSelect`, `SelectByType`, `Move`, `Rotate`, `Scale`, `Extrude`, `Bevel`, `Bridge`, `Knife`, `LoopCut`, `Merge`, `Separate`, `Cube`, `Sphere`, `Cylinder`, `Plane`, `Sculpt`, `Camera`, `Light`, `Measure`
✅️完成 · 3D 工具（逐项对应 `2d.md` §5.4 的工具表）。

```rust
ToolKind::group(self) -> ToolGroup
```
✅️完成 · 所属大类。

```rust
ToolKind::primitive(self) -> Option<PrimitiveKind>
```
✅️完成 · 原始体类工具对应的形状；其余工具返回 `None`。

```rust
ToolKind::needs_element_select(self) -> bool
```
✅️完成 · 该工具是否需要点 / 线 / 面级选择（建模与雕刻在网格元素上操作）。

```rust
ToolKind::is_drag(self) -> bool
```
✅️完成 · 是否需要拖动超过一次（点选这类「按一下即完」的工具不需要）。

```rust
enum ToolPhase
```
成员：`Idle`, `Preview`, `Finished`, `Cancelled`
✅️完成 · 操作阶段（`2d.md` §3 六步在本层可见的四态）。

```rust
struct ToolSession
```
成员：`tool`, `select_mode`, `phase`
✅️完成 · 一次工具会话：阶段迁移只走这里，会话本身不碰文档。

```rust
ToolSession::begin(_doc: &Document3d, tool: ToolKind, select_mode: SelectMode) -> Result<Self>
```
✅️完成 · 操作开始（`2d.md` §3 第 1–2 步）。

```rust
ToolSession::press(&mut self, point: [f64; 2]) -> Result<()>
```
✅️完成 · 按下点：一进来就落一个点（`2d.md` §3 第 3 步起点）。

```rust
ToolSession::drag(&mut self, point: [f64; 2]) -> Result<()>
```
✅️完成 · 拖动过程：只累落点（手柄 / 笔刷预览），不写文档（`2d.md` §3 第 3 步）。

```rust
ToolSession::finish(&mut self) -> Result<()>
```
✅️完成 · 松开鼠标生成最终结果（`2d.md` §3 第 4 步）。结果本身由调用方去取。

```rust
ToolSession::cancel(&mut self) -> Result<()>
```
✅️完成 · Esc：清预览，文档不变（`2d.md` §3）。

```rust
ToolSession::points(&self) -> &[[f64; 2]]
```
✅️完成 · 原始落点（屏幕坐标）。

```rust
ToolSession::bounds(&self) -> Option<[[f64; 2]; 2]>
```
✅️完成 · 落点包围盒（`[min, max]`），一个点都没有时为 `None`。

```rust
ToolSession::needs_element_select(&self) -> bool
```
✅️完成 · 是否需要点 / 线 / 面级选择。

```rust
pick_object( doc: &Document3d, camera: &CameraParams, viewport: &Viewport, point: [f64; 2], ) -> Result<Option<SceneObject>>
```
✅️完成 · 屏幕点选命中（`2d.md` §5.4「选择」一行）：网格节点 → 所属对象。  射线与求交归 `geom23_scene3d::pick`，本层只把命中节点翻成对象视图。

```rust
select_by_type(doc: &Document3d, type_name: &str) -> Vec<NodeId>
```
✅️完成 · 按 USD 类型名选（`2d.md` §5.4「按类型选」）：返回命中的节点。

```rust
translate(doc: &mut Document3d, object: NodeId, offset: Vector3) -> Result<()>
```
✅️完成 · 对象级变换：追加一条 `xformOp:translate`（`2d.md` §5.4「移动」）。

```rust
rotate(doc: &mut Document3d, object: NodeId, axis: Vector3, degrees: f64) -> Result<()>
```
✅️完成 · 对象级旋转：追加一条 `xformOp:rotateQuat`（轴须归一，度数制）。

```rust
scale(doc: &mut Document3d, object: NodeId, factor: Vector3) -> Result<()>
```
✅️完成 · 对象级缩放：追加一条 `xformOp:scale`（`2d.md` §5.4「缩放」）。

```rust
enum ModelingOp
```
成员：`Extrude`, `Inset`, `Bevel`, `Knife`, `Bridge`, `Connect`, `Split`, `Merge`, `Fill`, `Delete`, `Flip`, `Smooth`
✅️完成 · 建模工具的一步（参数各自带 `Default`，由调用方给具体值）。

```rust
ModelingOp::tool(&self) -> ToolKind
```
✅️完成 · 对应的工具项（用于分发）。

```rust
apply_modeling( doc: &mut Document3d, object: NodeId, selection: &Selection, op: &ModelingOp, ) -> Result<MeshToolResult>
```
✅️完成 · 在对象网格上跑一步建模（`2d.md` §5.4「建模」）：执行归 `geom23_mesh`， 本层只把结果写回节点并记一次改动。

```rust
apply_sculpt( doc: &mut Document3d, object: NodeId, brush: &SculptBrush, hit: &SurfaceHit, delta: &StrokeDelta, ) -> Result<()>
```
✅️完成 · 雕刻一次采样（`2d.md` §5.4「雕刻」：`geom23_mesh` 修改顶点，松开时提交）。  本函数对应一次落笔/拖动采样：从对象网格建立 `SculptSession`，执行 [`SculptSession::stroke`]，成功后把当前网格写回节点并记一次文档改动；失败时 会话只存在于局部，节点网格和 revision 都不会改变。  连续拖动时，上层可在按下时建立会话、拖动时复用并在松开时统一写回；当前最小 接线按「每次采样都提交」实现，撤销栈与整笔回退仍由后续 editor 命令层负责。

```rust
struct ToolResult
```
成员：`tool`, `bounds`, `points`
✅️完成 · 会话结束后落到文档上的结果（`2d.md` §3 第 4 步结果的载体）。

```rust
ToolResult::from_session(session: &ToolSession) -> Result<Self>
```
✅️完成 · 由已完成的会话取出结果。

## `l4_geom23_3d::pipeline`

文件：`src/04_pipeline/01_pipeline.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum Step
```
成员：`Document3d`, `Object`, `Tool`, `Scene3d`, `Mesh`, `Usd`, `Anim`, `UiScene`, `Editor`, `Kernel`
✅️完成 · 流程里可出现的模块调用点。

```rust
enum Operation
```
成员：`NewDocument`, `OpenUsd`, `SaveUsd`, `ExportMesh`, `CreateObject`, `DuplicateObject`, `DeleteObject`, `RenameObject`, `ReparentObject`, `TransformObject`, `SetVisibility`, `Select`, `SelectByType`, `Model`, `Sculpt`, `AddCamera`, `AddLight`, `Measure`
✅️完成 · 一次 3D 编辑操作（`2d.md` §5.3 对象操作 + §5.4 工具结果 + §5.5 文档操作）。  参数就是用户那一下的输入；不带参数的文档级操作直接作为单元变体。

```rust
flow_for(op: &Operation) -> &'static [Step]
```
✅️完成 · 某条操作的模块调用顺序。

```rust
struct RunOutput
```
成员：`object`, `nodes`, `bytes`, `specs`
✅️完成 · 一条操作跑完能交回的东西（按操作类型只填对应那一项）。

```rust
run(doc: &mut Document3d, op: Operation) -> Result<RunOutput>
```
✅️完成 · 按 [`flow_for`] 的顺序执行一条操作。  每一步只调它那一层：网格由 `geom23_mesh` 生成、节点由 `geom23_scene3d` 组织、 文件由 `geom23_usd` 写入；那一层没通的步骤原样返回它的 `Unsupported`。

## `l4_geom23_3d::hydra`

文件：`src/05_delegate/01_hydra.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 3 / 函数 10 / 常量 0 / 再导出 0）

```rust
type SyncSink = Box<dyn FnMut(&[SdfPath])>
```
✅️完成 · 外部回调：每次同步拿到这一批脏路径。

```rust
struct SyncRecord
```
成员：`prims`
✅️完成 · 一次同步的记录。

```rust
SyncRecord::len(&self) -> usize
```
✅️完成 · 涉及节点数。

```rust
SyncRecord::is_empty(&self) -> bool
```
✅️完成 · 没有节点。

```rust
struct SceneDelegate
```
✅️完成 · 脏节点同步器（契约 `HydraDelegate` 的实现体）。  不派生 `Debug`：里面有回调闭包。

```rust
SceneDelegate::new() -> Self
```
✅️完成 · 空委托。

```rust
SceneDelegate::with_sink(sink: SyncSink) -> Self
```
✅️完成 · 带外部回调的委托：每次 `sync` 把这一批路径交出去（渲染侧在这里拉数据）。

```rust
SceneDelegate::mark(&mut self, path: SdfPath)
```
✅️完成 · 标脏一个节点。

```rust
SceneDelegate::mark_many(&mut self, paths: impl IntoIterator<Item = SdfPath>)
```
✅️完成 · 标脏一批节点。

```rust
SceneDelegate::mark_specs(&mut self, specs: &[UsdNodeSpec])
```
✅️完成 · 按场景描述标脏（`Document3d::save_usd_specs` 的结果直接喂进来）。

```rust
SceneDelegate::pending(&self) -> Vec<SdfPath>
```
✅️完成 · 当前脏集合（排序后）。

```rust
SceneDelegate::is_dirty(&self) -> bool
```
✅️完成 · 是否还有没同步的节点。

```rust
SceneDelegate::history(&self) -> &[SyncRecord]
```
✅️完成 · 历史同步记录。

