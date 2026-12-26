# l1_geom23_usd API

模块 27 个 / 函数 264 个 / 类型 36 个 / 常量 36 个 / 再导出 2 个；✅️完成 338 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_usd::error`](#l1_geom23_usderror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_usd::stage`](#l1_geom23_usdstage) | 35 | 35 | 0 | 2 | 32 | 1 | 0 |
| [`l1_geom23_usd::metadata`](#l1_geom23_usdmetadata) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_usd::data`](#l1_geom23_usddata) | 30 | 30 | 0 | 9 | 21 | 0 | 0 |
| [`l1_geom23_usd::path`](#l1_geom23_usdpath) | 3 | 3 | 0 | 0 | 2 | 0 | 1 |
| [`l1_geom23_usd::prim`](#l1_geom23_usdprim) | 18 | 18 | 0 | 1 | 17 | 0 | 0 |
| [`l1_geom23_usd::traverse`](#l1_geom23_usdtraverse) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l1_geom23_usd::value`](#l1_geom23_usdvalue) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`l1_geom23_usd::attr`](#l1_geom23_usdattr) | 21 | 21 | 0 | 1 | 20 | 0 | 0 |
| [`l1_geom23_usd::relation`](#l1_geom23_usdrelation) | 9 | 9 | 0 | 1 | 8 | 0 | 0 |
| [`l1_geom23_usd::reference`](#l1_geom23_usdreference) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |
| [`l1_geom23_usd::inherit`](#l1_geom23_usdinherit) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_usd::variant`](#l1_geom23_usdvariant) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_usd::layer`](#l1_geom23_usdlayer) | 11 | 11 | 0 | 1 | 10 | 0 | 0 |
| [`l1_geom23_usd::time_sample`](#l1_geom23_usdtime_sample) | 10 | 10 | 0 | 2 | 8 | 0 | 0 |
| [`l1_geom23_usd::mesh_schema`](#l1_geom23_usdmesh_schema) | 26 | 26 | 0 | 1 | 17 | 8 | 0 |
| [`l1_geom23_usd::xform`](#l1_geom23_usdxform) | 26 | 26 | 0 | 1 | 19 | 6 | 0 |
| [`l1_geom23_usd::camera`](#l1_geom23_usdcamera) | 11 | 11 | 0 | 0 | 4 | 7 | 0 |
| [`l1_geom23_usd::light`](#l1_geom23_usdlight) | 11 | 11 | 0 | 0 | 7 | 4 | 0 |
| [`l1_geom23_usd::material`](#l1_geom23_usdmaterial) | 16 | 16 | 0 | 0 | 11 | 5 | 0 |
| [`l1_geom23_usd::texture`](#l1_geom23_usdtexture) | 25 | 25 | 0 | 6 | 14 | 5 | 0 |
| [`l1_geom23_usd::change`](#l1_geom23_usdchange) | 13 | 13 | 0 | 3 | 10 | 0 | 0 |
| [`l1_geom23_usd::notifier`](#l1_geom23_usdnotifier) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_usd::value_convert`](#l1_geom23_usdvalue_convert) | 12 | 12 | 0 | 0 | 12 | 0 | 0 |
| [`l1_geom23_usd::space_convert`](#l1_geom23_usdspace_convert) | 7 | 7 | 0 | 0 | 7 | 0 | 0 |
| [`l1_geom23_usd::usda_write`](#l1_geom23_usdusda_write) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_usd::usda_parse`](#l1_geom23_usdusda_parse) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |

## `l1_geom23_usd::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum UsdError
```
成员：`Unsupported`, `Io`, `NotFound`, `TypeMismatch`, `InvalidPath`, `Detached`, `Parse`, `InvalidValue`, `Compose`, `Backend`
✅️完成 · `geom23_usd` 的错误。

```rust
type UsdResult<T> = core::result::Result<T, UsdError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<UsdError> for ContractError` 折叠）。

## `l1_geom23_usd::stage`

文件：`src/01_stage/01_stage.rs` · 共 35 条（✅️完成 35 / ❌️骨架 0；类型 2 / 函数 32 / 常量 1 / 再导出 0）

```rust
type FsRef = Rc<RefCell<dyn FileSystem>>
```
✅️完成 · 注入的文件系统句柄（`FileSystem::write` 要 `&mut`，所以套一层 `RefCell`）。

```rust
struct Stage
```
✅️完成 · 一个 USD 场景。  不派生 `Debug`：数据里装着订阅回调（`Box<dyn Fn(Change)>`），调试信息请打 [`Stage::locator`] 与 [`Stage::metadata`]。

```rust
Stage::open(fs: FsRef, locator: &str) -> Result<Self>
```
✅️完成 · 打开一个已有场景；组合强度取 [`ComposeLevel::Full`]（层栈 + 引用 + payload）。  读到的内容落进新数据；`.usda` 以外的扩展名按 [`UsdError::Unsupported`] 报 （二进制 `.usdc` / 包 `.usdz` 属期五）。

```rust
Stage::open_with(fs: FsRef, locator: &str, compose: ComposeLevel) -> Result<Self>
```
✅️完成 · 以显式组合强度打开：调用方必须自己说明要哪一层，不做隐式语义 （`00_doc/00_契约.md` §7 `usd`）。

```rust
Stage::create() -> Result<Self>
```
✅️完成 · 新建一个内存场景，保存时用 [`Stage::save_to`] 指定落点。

```rust
Stage::create_at(fs: FsRef, locator: &str) -> Result<Self>
```
✅️完成 · 新建并直接绑好文件系统与落点（等价于 `create` + [`Stage::attach_fs`] + 设定位串）。

```rust
Stage::attach_fs(&mut self, fs: FsRef)
```
✅️完成 · 之后要保存到文件时补上文件系统。

```rust
Stage::has_fs(&self) -> bool
```
✅️完成 · 当前是否绑了文件系统。

```rust
Stage::data(&self) -> std::cell::Ref<'_, StageData>
```
✅️完成 · 只读借用当前组合后的 stage 数据（交给 `geom23_io::usd_io::save_usda` 等 dumps 入口，不克隆）。

```rust
Stage::to_text(&self, version: &str) -> Result<String>
```
✅️完成 · 把当前数据序列化成文本（不落盘）。

```rust
Stage::from_text(text: &str, locator: &str) -> Result<Self>
```
✅️完成 · 由内存里的 `.usda` 文本起 stage（不经 `FileSystem`，用于「已有字节」的入口： 3D 文档打开、`geom23_io` 的 usda 分派）。  定位串只作记录，不参与读盘；组合强度按 [`ComposeLevel::Full`] 记录。

```rust
Stage::from_data(data: StageData, locator: &str) -> Self
```
✅️完成 · 由已有数据起 stage（合成结果、`usda_parse` 输出都能直接进来）。

```rust
Stage::save(&mut self) -> Result<()>
```
✅️完成 · 保存到打开时的定位串。

```rust
Stage::save_to(&mut self, locator: &str) -> Result<()>
```
✅️完成 · 另存到给定定位串；成功后定位串改为新落点。

```rust
Stage::locator(&self) -> &str
```
✅️完成 · 定位串（路径或匿名层标识）。

```rust
Stage::metadata(&self) -> StageMetadata
```
✅️完成 · stage 元数据（上轴、单位、帧率）。

```rust
Stage::set_metadata(&mut self, metadata: StageMetadata)
```
✅️完成 · 改 stage 元数据（写文件时生效）。

```rust
Stage::compose_level(&self) -> ComposeLevel
```
✅️完成 · 打开时用的组合强度。

```rust
Stage::root(&self) -> Prim
```
✅️完成 · 场景根节点；`/` 恒存在，不需要查 stage。

```rust
Stage::prim_at(&self, path: &str) -> Result<Prim>
```
✅️完成 · 按路径找一个节点句柄（不校验存在性，问 [`Prim::exists`]）。

```rust
Stage::define_prim(&mut self, path: &str, type_name: &str) -> Result<Prim>
```
✅️完成 · 定义（或取已有的）节点；`type_name` 为空表示只建 `def`。

```rust
Stage::remove_prim(&mut self, path: &str) -> Result<()>
```
✅️完成 · 删除一个节点（含子树）。

```rust
Stage::prim_paths(&self) -> Vec<SdfPath>
```
✅️完成 · 全部节点路径（先序，`/` 不含）。

```rust
Stage::time_range(&self) -> Option<(f64, f64)>
```
✅️完成 · 默认时间范围（秒）；`None` 表示场景没有声明范围。

```rust
Stage::set_time_range(&mut self, range: Option<(f64, f64)>)
```
✅️完成 · 声明默认时间范围（起, 止）；同时同步 stage 级 `startTimeCode / endTimeCode`（写文件时落到 `startTimeCode = 起` / `endTimeCode = 止`，数值原样不做帧率换算）；`None` 清掉两者。

```rust
Stage::current_time(&self) -> f64
```
✅️完成 · 当前时间（秒）。

```rust
Stage::set_time(&mut self, seconds: f64)
```
✅️完成 · 把当前时间设到 `seconds`；时间采样求值在期四。

```rust
Stage::subscribe(&mut self, callback: Box<dyn Fn(Change)>) -> ChangeHandle
```
✅️完成 · 订阅变更；回调在 [`Stage::flush_changes`] 时被调用（同一批修改只通知一次，§8）。

```rust
Stage::unsubscribe(&mut self, handle: ChangeHandle) -> bool
```
✅️完成 · 取消订阅，返回是否存在过。

```rust
Stage::flush_changes(&mut self) -> ChangeBatch
```
✅️完成 · 派发累积的变更并交给调用方一份副本（§8：只给路径与变化类型，不带整份数据）。

```rust
Stage::record(&mut self, change: Change)
```
✅️完成 · 记录一条变更。

```rust
Stage::pending_changes(&self) -> usize
```
✅️完成 · 尚未派发的变更条数。

```rust
Stage::boundary_transform(&self) -> Result<AffineTransform>
```
✅️完成 · 场景单位 → 米的边界步进（单位 → 上轴 → 前向 → 手性，§2.1）。

```rust
const DEFAULT_VERSION: &str = "1.0"
```
✅️完成 · 缺省写出版本。

```rust
is_usda(locator: &str) -> bool
```
✅️完成 · 是否 `.usda` 文本层（大小写不敏感）。

## `l1_geom23_usd::metadata`

文件：`src/01_stage/02_metadata.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct StageMetadata
```
成员：`up_axis`, `meters_per_unit`, `kilograms_per_unit`, `time_codes_per_second`, `frames_per_second`
✅️完成 · 一份 stage 声明的元数据。  缺省值取 USD 官方默认（`upAxis = Y`、`metersPerUnit = 0.01`、每秒 24 timecode）， 与家族规范（米、24fps）差一个单位步进，读取时经 [`crate::space_convert`] 归一。

```rust
StageMetadata::space(&self) -> SpaceConvention
```
✅️完成 · 转成契约的空间约定；USD 固定右手、欧拉 XYZ（§2.1）。  前向在 USD 里不独立声明，跟着上轴走：Y 上取 +Z（家族正面）； Z 上取 −Y（与 Blender 同口径，转过上轴后正好落到家族正面 +Z）。

```rust
StageMetadata::unit_scale(&self) -> f64
```
✅️完成 · 场景单位 → 米的等比系数。

```rust
StageMetadata::seconds_to_timecode(&self, seconds: f64) -> f64
```
✅️完成 · 秒 → timecode。

```rust
StageMetadata::timecode_to_seconds(&self, timecode: f64) -> f64
```
✅️完成 · timecode → 秒。

```rust
StageMetadata::from_tokens( up_axis: Option<&str>, meters_per_unit: Option<f64>, kilograms_per_unit: Option<f64>, time_codes_per_second: Option<f64>, frames_per_second: Option<f64>, ) -> Result<Self>
```
✅️完成 · 从 stage 读到的 token / 数值组装元数据；缺省项用 USD 默认，非法值报错。

## `l1_geom23_usd::data`

文件：`src/01_stage/03_data.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 9 / 函数 21 / 常量 0 / 再导出 0）

```rust
type StageRef = Rc<RefCell<StageData>>
```
✅️完成 · 共享的 stage 数据句柄。

```rust
enum PrimKind
```
成员：`Def`, `Over`, `Class`
✅️完成 · 节点的声明种类（对应 `.usda` 的 `def` / `over` / `class`）。

```rust
PrimKind::keyword(self) -> &'static str
```
✅️完成 · `.usda` 里的关键字。

```rust
PrimKind::from_keyword(text: &str) -> Option<Self>
```
✅️完成 · 由关键字还原。

```rust
struct AttrData
```
成员：`type_name`, `value`, `custom`, `uniform`, `connections`, `time_samples`, `interpolation`, `extra_metadata`
✅️完成 · 一个属性的数据。

```rust
AttrData::declared(type_name: impl Into<String>) -> Self
```
✅️完成 · 声明一个属性（只给类型，不给值）。

```rust
struct ReferenceArc
```
成员：`asset`, `prim_path`
✅️完成 · 一条引用 / payload / 外部组合弧的作者项（`usd.md` §5 `compose`）。

```rust
struct VariantContent
```
成员：`owner`, `overrides`
✅️完成 · 一个变体候选里的覆盖内容。

```rust
struct VariantSetData
```
成员：`variants`
✅️完成 · 一个变体集的定义：集名在 [`PrimData::variant_sets`] 的键上，这里只放候选。

```rust
struct SubLayerRef
```
成员：`asset`, `offset`, `scale`
✅️完成 · 层栈里的一条子层声明（`subLayers` 元素）。

```rust
SubLayerRef::new(asset: impl Into<String>) -> Self
```
✅️完成 · 无时间映射的子层。

```rust
SubLayerRef::with_offset(mut self, offset: f64, scale: f64) -> Self
```
✅️完成 · 带 `offset` / `scale` 时间映射的子层。

```rust
struct PrimData
```
成员：`kind`, `type_name`, `active`, `has_active`, `attrs`, `relations`, `references`, `payloads`, `inherits`, `specializes`, `variant_sets`, `variant_selections`, `extra_metadata`
✅️完成 · 一个节点的数据。

```rust
PrimData::new(kind: PrimKind, type_name: impl Into<String>) -> Self
```
✅️完成 · 造一个 `def TYPE "name"` 形态的节点数据。

```rust
struct StageData
```
成员：`identifier`, `sub_layers`, `layer_stack`, `edit_target`, `metadata`, `prims`, `time_range`, `start_time_code`, `end_time_code`, `default_prim`, `extra_metadata`, `notifier`
✅️完成 · 一个 stage 的全部内容。  手写 `Debug`：里面的 [`Notifier`] 装着回调闭包，没有 `Debug`。

```rust
StageData::new() -> Self
```
✅️完成 · 空数据。

```rust
StageData::shared(self) -> StageRef
```
✅️完成 · 包成共享句柄。

```rust
StageData::contains(&self, path: &SdfPath) -> bool
```
✅️完成 · 节点是否存在。

```rust
StageData::prim(&self, path: &SdfPath) -> Option<&PrimData>
```
✅️完成 · 取节点数据。

```rust
StageData::prim_mut(&mut self, path: &SdfPath) -> Result<&mut PrimData>
```
✅️完成 · 取节点数据（可变）；不存在报 [`UsdError::NotFound`]。

```rust
StageData::children(&self, path: &SdfPath) -> Vec<SdfPath>
```
✅️完成 · 直接子节点（按名字排序；只看一层）。

```rust
StageData::subtree(&self, path: &SdfPath) -> Vec<SdfPath>
```
✅️完成 · 子树里的全部节点（含自身，先序）。

```rust
StageData::define(&mut self, path: &SdfPath, type_name: &str) -> bool
```
✅️完成 · 定义节点：缺的祖先按 `def`（无类型）补齐；已存在只更新类型名。  返回 `true` 表示这次真的新建了，方便调用方决定要不要发通知。

```rust
StageData::remove(&mut self, path: &SdfPath) -> usize
```
✅️完成 · 删除节点及其整棵子树，返回删除的节点数。

```rust
StageData::attr(&self, prim: &SdfPath, name: &str) -> Option<&AttrData>
```
✅️完成 · 取属性数据。

```rust
StageData::attr_mut(&mut self, prim: &SdfPath, name: &str) -> Result<&mut AttrData>
```
✅️完成 · 取属性数据（可变）；节点或属性不存在都报 [`UsdError::NotFound`]。

```rust
StageData::set_attr(&mut self, prim: &SdfPath, name: &str, value: &Value) -> Result<()>
```
✅️完成 · 写属性值：不存在就按值的类型名建出来；`type_name` 不一致报 [`UsdError::TypeMismatch`]（不做隐式换类型）。

```rust
StageData::relation(&self, prim: &SdfPath, name: &str) -> Option<&Vec<SdfPath>>
```
✅️完成 · 取关系目标。

```rust
StageData::relation_mut(&mut self, prim: &SdfPath, name: &str) -> Result<&mut Vec<SdfPath>>
```
✅️完成 · 关系目标（可变）；不存在就建一个空列表。

```rust
StageData::prim_count(&self) -> usize
```
✅️完成 · 记录的节点总数。

## `l1_geom23_usd::path`

文件：`src/02_prim/01_path.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::usd::SdfPath;
```
✅️完成 · SdfPath（`usd.md` §5 `prim`）：USD 的绝对路径，`/World/Geom/Cube` 这样。  **类型本体在契约**：`geom23_contracts::usd::SdfPath` 是「一个名词一处定义」的唯一真值 （`00_doc/00_契约.md` §7 usd 行、§10-12），本模块只再导出它，并补两件实作侧的事：  1. [`parse`] / [`append_child`]：把契约的 `ContractError` 折成本层的 [`UsdError::InvalidPath`]（错误分类学留在实作 crate，契约不做）； 2. 讲清本层的调用口径——对外暴露的路径必须绝对（`parse`），相对的 「源层内查子节点」写法只在读侧内部用契约的 `SdfPath::new`。  路径的合法性、父子、属性段、变体选择、祖先判定全在契约实现，本模块零算法。

```rust
parse(text: &str) -> Result<SdfPath>
```
✅️完成 · 解析一条**绝对**路径；非法写法折成 [`UsdError::InvalidPath`] 并带回原文。

```rust
append_child(path: &SdfPath, name: &str) -> Result<SdfPath>
```
✅️完成 · 挂一个子节点；名字不合法折成 [`UsdError::InvalidPath`]。

## `l1_geom23_usd::prim`

文件：`src/02_prim/02_prim.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 1 / 函数 17 / 常量 0 / 再导出 0）

```rust
struct Prim
```
✅️完成 · 一个节点（USD prim）的句柄。  相等与哈希只看路径（同一 stage 上同路径就是同一个节点）。

```rust
Prim::new(path: SdfPath) -> Self
```
✅️完成 · 由路径造一个**游离**句柄（不绑 stage）；要真数据请用 [`crate::stage::Stage::prim_at`]。

```rust
Prim::path(&self) -> &SdfPath
```
✅️完成 · 节点路径。

```rust
Prim::is_bound(&self) -> bool
```
✅️完成 · 是否绑在某个 stage 上。

```rust
Prim::name(&self) -> &str
```
✅️完成 · 节点名（路径最后一段）。

```rust
Prim::parent(&self) -> Option<Self>
```
✅️完成 · 父节点句柄；根没有父。

```rust
Prim::lookup(&self, path: &SdfPath) -> Result<Option<Self>>
```
✅️完成 · 同一 stage 上按路径取任意 prim（跨子树定位：材质 → `outputs:surface` 指向的着色器、 贴图节点 → `st` 指向的 primvar 读取器）。  节点不存在返回 `Ok(None)`；游离句柄恒 `Ok(None)`。

```rust
Prim::type_name(&self) -> Result<String>
```
✅️完成 · 节点类型名（`Xform` / `Mesh` / `Camera` …）；空表示只 `def` 无类型。  游离句柄返回空串，节点不存在报 [`UsdError::NotFound`]。

```rust
Prim::kind(&self) -> Result<PrimKind>
```
✅️完成 · 声明种类（`def` / `over` / `class`）。

```rust
Prim::is_active(&self) -> Result<bool>
```
✅️完成 · 节点是否被激活（`active` 元数据；USD 默认激活）。

```rust
Prim::set_active(&self, active: bool) -> Result<()>
```
✅️完成 · 设激活位。

```rust
Prim::exists(&self) -> Result<bool>
```
✅️完成 · 节点是否真的存在于当前 stage；游离句柄恒 `false`。

```rust
Prim::child(&self, name: &str) -> Result<Option<Self>>
```
✅️完成 · 取子节点；不存在返回 `Ok(None)`。

```rust
Prim::children(&self) -> Result<Vec<Self>>
```
✅️完成 · 全部直接子节点（按名字排序）。

```rust
Prim::attrs(&self) -> Result<Vec<String>>
```
✅️完成 · 全部属性名（已排序）。

```rust
Prim::relations(&self) -> Result<BTreeMap<String, Vec<SdfPath>>>
```
✅️完成 · 全部关系名 → 目标。

```rust
Prim::attr(&self, name: &str) -> Attr
```
✅️完成 · 属性句柄（不校验存在性，读的时候才报错）。

```rust
Prim::relation(&self, name: &str) -> Relationship
```
✅️完成 · 关系句柄。

## `l1_geom23_usd::traverse`

文件：`src/02_prim/03_traverse.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct TraverseOptions
```
成员：`type_name`, `max_depth`, `include_inactive`
✅️完成 · 遍历选项。

```rust
TraverseOptions::all() -> Self
```
✅️完成 · 整棵子树、不过滤。

```rust
TraverseOptions::of_type(type_name: impl Into<String>) -> Self
```
✅️完成 · 只收某个类型。

```rust
traverse(prim: &Prim, options: &TraverseOptions) -> Result<Vec<Prim>>
```
✅️完成 · 遍历 `prim` 及其子树，返回命中的节点（先序）。

```rust
find(prim: &Prim, name: &str) -> Result<Option<Prim>>
```
✅️完成 · 按名字找直接子节点。

```rust
find_by_type(prim: &Prim, type_name: &str) -> Result<Vec<Prim>>
```
✅️完成 · 在子树里按类型找全部节点。

```rust
find_by_name(prim: &Prim, name: &str) -> Result<Vec<Prim>>
```
✅️完成 · 在子树里按名字找全部节点（同层同名不可能重复，跨层可以）。

## `l1_geom23_usd::value`

文件：`src/03_attr/01_value.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::usd::Value;
```
✅️完成 · 属性值域（`usd.md` §5 `attr`：属性的读写、类型、数组值）。  **类型本体在契约**：`geom23_contracts::usd::Value`（`00_doc/00_契约.md` §7 usd 行、 §10-12「一个名词一处定义」），本模块只再导出它。通用量（`Quat` / `Color4`）就是 契约 `base` 里的交换类型，不另写第二份。  未覆盖的 USD 类型读到就返回 [`crate::error::UsdError::Unsupported`]，不做隐式降级。

## `l1_geom23_usd::attr`

文件：`src/03_attr/02_attr.rs` · 共 21 条（✅️完成 21 / ❌️骨架 0；类型 1 / 函数 20 / 常量 0 / 再导出 0）

```rust
struct Attr
```
✅️完成 · 一个属性的句柄。  相等与哈希只看「节点路径 + 属性名」。

```rust
Attr::new(prim: SdfPath, name: impl Into<String>) -> Self
```
✅️完成 · 造一个**游离**句柄（不绑 stage）。

```rust
Attr::prim(&self) -> &SdfPath
```
✅️完成 · 所属节点路径。

```rust
Attr::name(&self) -> &str
```
✅️完成 · 属性名。

```rust
Attr::is_bound(&self) -> bool
```
✅️完成 · 是否绑在某个 stage 上。

```rust
Attr::path(&self) -> Result<SdfPath>
```
✅️完成 · 属性全路径（`/World/Cube.points`）。

```rust
Attr::type_name(&self) -> Result<String>
```
✅️完成 · 属性类型（USD typeName，作者写的原样）。

```rust
Attr::get(&self) -> Result<Value>
```
✅️完成 · 读当前时间的值（默认时间）。

```rust
Attr::get_at(&self, seconds: f64) -> Result<Value>
```
✅️完成 · 读指定时间（秒）的值：有采样时按插值方式求值，没有采样则退回默认值。

```rust
Attr::set(&self, value: &Value) -> Result<()>
```
✅️完成 · 写值（同时成为默认值）；类型不符返回 [`crate::error::UsdError::TypeMismatch`]。

```rust
Attr::set_typed(&self, type_name: &str, value: &Value) -> Result<()>
```
✅️完成 · 按指定 USD 类型名写值。  `set` 只能按值域的存储名落类型（`Vec3Array` → `float3[]`），但 USD 里 `point3f[]` / `normal3f[]` / `texCoord2f[]` 与 `float3[]` / `float2[]` 存储相同、 类型名不同，且网格属性必须写规范类型名，故留这一条显式指定。

```rust
Attr::has_value(&self) -> Result<bool>
```
✅️完成 · 是否已有值。

```rust
Attr::clear(&self) -> Result<()>
```
✅️完成 · 清除值（保留声明与类型）。

```rust
Attr::is_custom(&self) -> Result<bool>
```
✅️完成 · 是否用户自定义属性（`custom` 元数据）。

```rust
Attr::set_custom(&self, custom: bool) -> Result<()>
```
✅️完成 · 设成 / 取消用户自定义属性。

```rust
Attr::declare(&self, type_name: &str) -> Result<()>
```
✅️完成 · 声明属性（只给类型不给值）；已存在则保留原值。

```rust
Attr::connections(&self) -> Result<Vec<SdfPath>>
```
✅️完成 · 该属性的连接来源（shader 输入接线）。

```rust
Attr::connect_to(&self, source: &SdfPath) -> Result<()>
```
✅️完成 · 接到另一个属性的输出上（追加一条连接）。

```rust
Attr::extra_metadata(&self) -> Result<Vec<String>>
```
✅️完成 · 本 crate 不建模、原样保留的元数据行（`interpolation = "faceVarying"` 这类）。

```rust
Attr::set_extra_metadata(&self, line: impl Into<String>) -> Result<()>
```
✅️完成 · 写一条原样保留的元数据行；同名键（`=` 前那段）先删再加，保证只有一条。

```rust
Attr::metadata_token(&self, key: &str) -> Result<Option<String>>
```
✅️完成 · 取一条元数据的字面量文本（`token` / `string` / 数字都按文本给，去引号与空白）。

## `l1_geom23_usd::relation`

文件：`src/03_attr/03_relation.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 1 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct Relationship
```
✅️完成 · 一个关系的句柄。  相等与哈希只看「节点路径 + 关系名」。

```rust
Relationship::new(prim: SdfPath, name: impl Into<String>) -> Self
```
✅️完成 · 造一个**游离**句柄（不绑 stage）。

```rust
Relationship::prim(&self) -> &SdfPath
```
✅️完成 · 所属节点路径。

```rust
Relationship::name(&self) -> &str
```
✅️完成 · 关系名。

```rust
Relationship::is_bound(&self) -> bool
```
✅️完成 · 是否绑在某个 stage 上。

```rust
Relationship::targets(&self) -> Result<Vec<SdfPath>>
```
✅️完成 · 目标节点列表（顺序保持作者顺序）。

```rust
Relationship::set_targets(&self, targets: &[SdfPath]) -> Result<()>
```
✅️完成 · 写入目标列表（替换）。

```rust
Relationship::add_target(&self, target: &SdfPath) -> Result<()>
```
✅️完成 · 追加一个目标。

```rust
Relationship::clear(&self) -> Result<()>
```
✅️完成 · 清空目标。

## `l1_geom23_usd::reference`

文件：`src/04_compose/01_reference.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct Reference
```
成员：`asset`, `prim_path`
✅️完成 · 一条引用 / payload 的作者项。

```rust
Reference::new(asset: impl Into<String>) -> Self
```
✅️完成 · 引用整个文件（默认节点）。

```rust
Reference::with_prim_path(asset: impl Into<String>, prim_path: SdfPath) -> Self
```
✅️完成 · 引用外部文件里的指定节点。

```rust
Reference::target(&self) -> String
```
✅️完成 · 组合后的目标写法（`asset</Path>`）；没有路径时用 `</>` 占位。

```rust
references(prim: &Prim) -> Result<Vec<Reference>>
```
✅️完成 · 现有引用列表（作者顺序）。

```rust
add_reference(prim: &Prim, reference: &Reference) -> Result<()>
```
✅️完成 · 追加一条引用。

```rust
clear_references(prim: &Prim) -> Result<()>
```
✅️完成 · 清空引用。

```rust
payloads(prim: &Prim) -> Result<Vec<Reference>>
```
✅️完成 · 现有 payload 列表。

```rust
add_payload(prim: &Prim, payload: &Reference) -> Result<()>
```
✅️完成 · 追加一条 payload。

```rust
clear_payloads(prim: &Prim) -> Result<()>
```
✅️完成 · 清空 payload。

## `l1_geom23_usd::inherit`

文件：`src/04_compose/02_inherit.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Inheritance
```
成员：`class_path`
✅️完成 · 一条内部继承作者项。

```rust
Inheritance::new(class_path: SdfPath) -> Self
```
✅️完成 · 由类路径构造。

```rust
inherits(prim: &Prim) -> Result<Vec<Inheritance>>
```
✅️完成 · 现有 `inherits` 列表（作者顺序，组合时后者优先）。

```rust
add_inherit(prim: &Prim, class_path: &SdfPath) -> Result<()>
```
✅️完成 · 追加一条 `inherits`。

```rust
specializes(prim: &Prim) -> Result<Vec<SdfPath>>
```
✅️完成 · 现有 `specializes` 列表。

```rust
add_specialize(prim: &Prim, class_path: &SdfPath) -> Result<()>
```
✅️完成 · 追加一条 `specializes`。

## `l1_geom23_usd::variant`

文件：`src/04_compose/03_variant.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct VariantSet
```
成员：`prim`, `name`, `variants`, `selection`
✅️完成 · 一个变体集。

```rust
VariantSet::new(prim: SdfPath, name: impl Into<String>) -> Self
```
✅️完成 · 空集（只给集名）。

```rust
VariantSet::is_selected(&self) -> bool
```
✅️完成 · 是否已经选了某个变体。

```rust
variant_sets(prim: &Prim) -> Result<Vec<VariantSet>>
```
✅️完成 · 节点上的全部变体集（按集名排序）。

```rust
add_variant(prim: &Prim, set: &str, variant: &str) -> Result<()>
```
✅️完成 · 在集里新增一个候选变体（集不存在则新建）。

```rust
select(prim: &Prim, set: &str, variant: &str) -> Result<()>
```
✅️完成 · 选一个变体（切换组合结果）；集或候选未定义报 [`UsdError::Compose`]。

```rust
selection(prim: &Prim, set: &str) -> Result<Option<String>>
```
✅️完成 · 查询当前选择。

```rust
clear_selection(prim: &Prim, set: &str) -> Result<()>
```
✅️完成 · 清空选择（回到无变体状态）。

## `l1_geom23_usd::layer`

文件：`src/04_compose/04_layer.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct Layer
```
✅️完成 · 层句柄：只有标识串。

```rust
Layer::new(identifier: impl Into<String>) -> Self
```
✅️完成 · 由定位串构造。

```rust
Layer::identifier(&self) -> &str
```
✅️完成 · 定位串。

```rust
layers(stage: &Stage) -> Result<Vec<Layer>>
```
✅️完成 · stage 的层栈（根层在前，强 → 弱）。

```rust
edit_target(stage: &Stage) -> Result<Layer>
```
✅️完成 · 当前编辑目标层（未设置时为根层）。

```rust
set_edit_target(stage: &Stage, layer: &Layer) -> Result<()>
```
✅️完成 · 切换编辑目标；目标必须是当前层栈里的层。

```rust
sub_layers(layer: &Layer) -> Result<Vec<Layer>>
```
✅️完成 · 某层的直接子层（未登记的层返回空表）。

```rust
add_sub_layer(stage: &Stage, identifier: &str) -> Result<()>
```
✅️完成 · 给 stage 的根层加一个子层（追加到最弱端；已存在则不重复）。

```rust
save_layer(stage: &Stage, layer: &Layer) -> Result<()>
```
✅️完成 · 单独保存某一层到其定位串（当前只支持根层 / 编辑目标自身的落盘）。

```rust
resolve_asset_path(current_layer: &str, asset: &str) -> String
```
✅️完成 · 解析 `asset` 相对于 `current_layer` 所在目录的路径（去掉 `.` / 折叠 `..`）。

```rust
compose_layers(layers: &[StageData]) -> Result<StageData>
```
✅️完成 · 组合一份根层与它的依赖层（`layers[0]` 是根层，其余按 `identifier` 登记）。  `subLayers` 按声明顺序由强到弱展开；外部 `references` / `payload` 从其余层里按 `identifier`（或唯一的 basename）查找。组合结果是扁平的 [`StageData`]。

## `l1_geom23_usd::time_sample`

文件：`src/05_time/01_sample.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 2 / 函数 8 / 常量 0 / 再导出 0）

```rust
enum TimeInterpolation
```
成员：`Linear`, `Held`, `Bezier`
✅️完成 · 时间采样的插值方式（USD `interpolation`）。`usd.md` 与契约的 primvar 插值不同义，故与契约 `mesh::Interpolation` 分名。

```rust
struct TimeSample
```
成员：`time`, `value`
✅️完成 · 一条时间采样。

```rust
set(prim: &Prim, attr: &str, time: f64, value: &Value) -> Result<()>
```
✅️完成 · 写入一条采样（时间单位秒）；同一时间点重复写是覆盖，节点或属性类型不符按 `UsdError` 报。

```rust
samples(prim: &Prim, attr: &str) -> Result<Vec<f64>>
```
✅️完成 · 列出已有采样的时间点（秒，升序）。

```rust
values(prim: &Prim, attr: &str) -> Result<Vec<TimeSample>>
```
✅️完成 · 读出全部采样（时间 + 值）。

```rust
clear(prim: &Prim, attr: &str) -> Result<()>
```
✅️完成 · 清除某属性的全部采样（默认值 `value` 保留）。

```rust
interpolation(prim: &Prim, attr: &str) -> Result<TimeInterpolation>
```
✅️完成 · 某属性的插值方式（没设过就是 USD 默认的线性）。

```rust
eval(prim: &Prim, attr: &str, time: f64) -> Result<Value>
```
✅️完成 · 在给定时间（秒）取值；没有采样时退回默认值。

```rust
TimeSample::is_before(&self, other: &Self) -> bool
```
✅️完成 · 是否早于另一条采样（便于排序）。

```rust
TimeSample::lerp_value(&self, next: &Self, t: f64) -> Option<Value>
```
✅️完成 · 两条采样之间取线性插值（`float` / `double` / `float3`）。  只有纯数值能这样算；token / 数组 / 布尔要按 [`TimeInterpolation`] 求值， 那部分归 `geom23_anim` 的曲线求值（`usd.md` §9），返回 `None` 交给调用方。

## `l1_geom23_usd::mesh_schema`

文件：`src/06_schema/01_mesh.rs` · 共 26 条（✅️完成 26 / ❌️骨架 0；类型 1 / 函数 17 / 常量 8 / 再导出 0）

```rust
const POINTS: &str = "points"
```
✅️完成 · 顶点坐标属性名。

```rust
const FACE_VERTEX_COUNTS: &str = "faceVertexCounts"
```
✅️完成 · 面顶点数属性名。

```rust
const FACE_VERTEX_INDICES: &str = "faceVertexIndices"
```
✅️完成 · 面顶点下标属性名。

```rust
const NORMALS: &str = "normals"
```
✅️完成 · 法线属性名。

```rust
const UVS: &str = "primvars:st"
```
✅️完成 · UV 属性名。

```rust
const SUBDIVISION_SCHEME: &str = "subdivisionScheme"
```
✅️完成 · 细分方案属性名。

```rust
const ORIENTATION: &str = "orientation"
```
✅️完成 · 绕序朝向属性名。

```rust
const INTERPOLATION_KEY: &str = "interpolation"
```
✅️完成 · 插值元数据键。

```rust
struct UsdMesh<'a>
```
✅️完成 · 一个 `Mesh` 节点的读写句柄。

```rust
UsdMesh::new(prim: &'a Prim) -> Self
```
✅️完成 · 包一个节点（不校验类型，读的时候才核对 `Mesh`）。

```rust
UsdMesh::prim(&self) -> &'a Prim
```
✅️完成 · 底层节点。

```rust
UsdMesh::read(&self) -> Result<Mesh>
```
✅️完成 · 读整份网格（七个 USD 属性一次取齐）。  只装本 crate 建模得住的部分：其它 primvar（颜色、蒙皮权重）不进 [`Mesh::primvars`]，需要时按名字单独读，避免造半份数据。

```rust
UsdMesh::write(&self, mesh: &Mesh) -> Result<()>
```
✅️完成 · 写整份网格。

```rust
UsdMesh::points(&self) -> Result<Vec<[f64; 3]>>
```
✅️完成 · `points`：顶点坐标，家族空间 f64。

```rust
UsdMesh::face_vertex_counts(&self) -> Result<Vec<u32>>
```
✅️完成 · `faceVertexCounts`：每个面的顶点数。

```rust
UsdMesh::face_vertex_indices(&self) -> Result<Vec<u32>>
```
✅️完成 · `faceVertexIndices`：面的顶点下标（逆时针为正面，§2.1）。

```rust
UsdMesh::normals(&self) -> Result<Option<Normals>>
```
✅️完成 · `normals`：法线（契约层 `Normals`，插值口径随 `interpolation`）。

```rust
UsdMesh::uvs(&self) -> Result<Option<UvSet>>
```
✅️完成 · `primvars:st`：UV（契约层 `UvSet`，默认 faceVarying）。

```rust
UsdMesh::subdivision_scheme(&self) -> Result<SubdivisionScheme>
```
✅️完成 · `subdivisionScheme`（契约层 `SubdivisionScheme`，家族默认 `none`）。

```rust
UsdMesh::orientation(&self) -> Result<Orientation>
```
✅️完成 · `orientation`（契约层 `Orientation`）。

```rust
UsdMesh::set_points(&self, points: &[[f64; 3]]) -> Result<()>
```
✅️完成 · 写 `points`（USD 规范类型名 `point3f[]`）。

```rust
UsdMesh::set_face_vertex_counts(&self, counts: &[u32]) -> Result<()>
```
✅️完成 · 写 `faceVertexCounts`。

```rust
UsdMesh::set_face_vertex_indices(&self, indices: &[u32]) -> Result<()>
```
✅️完成 · 写 `faceVertexIndices`。

```rust
UsdMesh::interpolation(&self, name: &str) -> Result<Interpolation>
```
✅️完成 · 某条 primvar 上的插值（元数据缺省按 `faceVarying`）。

```rust
interpolation_from_token(token: &str) -> Result<Interpolation>
```
✅️完成 · 把一条 `interpolation` token 落到契约层的插值枚举；未知 token 报 `Unsupported`。

```rust
uv_set(values: Vec<[f64; 2]>, interpolation: Interpolation) -> UvSet
```
✅️完成 · 组一份 UV 属性（名字固定 `primvars:st`）。

## `l1_geom23_usd::xform`

文件：`src/06_schema/02_xform.rs` · 共 26 条（✅️完成 26 / ❌️骨架 0；类型 1 / 函数 19 / 常量 6 / 再导出 0）

```rust
const OP_TRANSLATE: &str = "xformOp:translate"
```
✅️完成 · 平移 op。

```rust
const OP_ROTATE_XYZ: &str = "xformOp:rotateXYZ"
```
✅️完成 · 绕 X→Y→Z 顺序旋转的 op，角度制。

```rust
const OP_SCALE: &str = "xformOp:scale"
```
✅️完成 · 缩放 op。

```rust
const OP_TRANSFORM: &str = "xformOp:transform"
```
✅️完成 · 整矩阵 op（`matrix4d`，行主序、行向量口径）。

```rust
const OP_PIVOT: &str = "xformOp:translate:pivot"
```
✅️完成 · 轴心平移 op。

```rust
const OP_ORDER: &str = "xformOpOrder"
```
✅️完成 · op 顺序属性。

```rust
struct Xformable<'a>
```
✅️完成 · 一个可变换节点的读写句柄。

```rust
Xformable::new(prim: &'a Prim) -> Self
```
✅️完成 · 包一个节点（不校验类型）。

```rust
Xformable::prim(&self) -> &'a Prim
```
✅️完成 · 底层节点。

```rust
Xformable::op_order(&self) -> Result<Vec<String>>
```
✅️完成 · `xformOpOrder`：op 的名字序列（作者没写就是空）。

```rust
Xformable::local_transform(&self) -> Result<AffineTransform>
```
✅️完成 · 局部变换：把 op 栈按 `xformOpOrder` 的顺序合成一个矩阵。  行向量口径 `p' = p · M`：`xformOpOrder` 里**靠后的 op 先作用**于点， 所以合成是 `M = op_n · … · op_2 · op_1`（与 OpenUSD 的 `xformOpOrder = [translate, rotateXYZ, scale]` ⇒ 先缩放、再转、最后平移一致）。

```rust
Xformable::set_local_transform(&self, transform: &AffineTransform) -> Result<()>
```
✅️完成 · 写入一个整体局部变换：按平移 → 旋转 → 缩放拆成三件套（TRS）。  拆不出三件套的矩阵（含切变、非正交基、退化缩放）如实报错，不写一份近似的 `.usda`。

```rust
Xformable::set_op_order(&self, ops: &[&str]) -> Result<()>
```
✅️完成 · 写 `xformOpOrder`。

```rust
Xformable::reset_xform_stack(&self) -> Result<()>
```
✅️完成 · 清空 op 栈：`xformOpOrder = []`，并清掉三件套的值。  不删属性（`StageData` 只支持删节点），留空声明等价于「没有变换」。

```rust
Xformable::translate(&self) -> Result<Vector3>
```
✅️完成 · `xformOp:translate`（没写就是原点）。

```rust
Xformable::set_translate(&self, translate: Vector3) -> Result<()>
```
✅️完成 · 写 `xformOp:translate`。

```rust
Xformable::rotate_xyz_deg(&self) -> Result<Vector3>
```
✅️完成 · `xformOp:rotateXYZ`，角度制（§2.2）；没写就是不转。

```rust
Xformable::set_rotate_xyz_deg(&self, degrees: Vector3) -> Result<()>
```
✅️完成 · 写 `xformOp:rotateXYZ`，角度制。

```rust
Xformable::scale(&self) -> Result<Vector3>
```
✅️完成 · `xformOp:scale`（没写就是不缩放，给 1）。

```rust
Xformable::set_scale(&self, scale: Vector3) -> Result<()>
```
✅️完成 · 写 `xformOp:scale`。

```rust
Xformable::pivot(&self) -> Result<Vector3>
```
✅️完成 · 轴心点（`xformOp:translate:pivot`）；没有则为原点。

```rust
Xformable::set_pivot(&self, pivot: Vector3) -> Result<()>
```
✅️完成 · 写轴心点。

```rust
Xformable::matrix_transform(&self) -> Result<AffineTransform>
```
✅️完成 · `xformOp:transform`（整矩阵，行主序、行向量口径）；没写就是单位阵。

```rust
Xformable::set_matrix_transform(&self, transform: &AffineTransform) -> Result<()>
```
✅️完成 · 写 `xformOp:transform`（整矩阵）并把 op 栈设成只含这一项。  用于拆不出 TRS 的矩阵（切变、镜像、非正交基）：不假装能拆，也不写近似三件套。

```rust
quat_from_euler_xyz_deg(degrees: Vector3) -> Quat
```
✅️完成 · X→Y→Z 欧拉角（度）→ 四元数；与 [`rotation_xyz`] 同一套约定。

```rust
euler_xyz_deg_from_quat(quat: Quat) -> Vector3
```
✅️完成 · 四元数 → X→Y→Z 欧拉角（度）；[`quat_from_euler_xyz_deg`] 的逆。

## `l1_geom23_usd::camera`

文件：`src/06_schema/03_camera.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 4 / 常量 7 / 再导出 0）

```rust
const PROJECTION: &str = "projection"
```
✅️完成 · 投影类型属性。

```rust
const CLIPPING_RANGE: &str = "clippingRange"
```
✅️完成 · 近 / 远裁剪面。

```rust
const FOCUS_DISTANCE: &str = "focusDistance"
```
✅️完成 · 对焦距离。

```rust
const F_STOP: &str = "fStop"
```
✅️完成 · 光圈 f 值。

```rust
const FOCAL_LENGTH: &str = "focalLength"
```
✅️完成 · 焦距（十个场景单位，USD 惯例）。

```rust
const HORIZONTAL_APERTURE: &str = "horizontalAperture"
```
✅️完成 · 水平感光宽度。

```rust
const VERTICAL_APERTURE: &str = "verticalAperture"
```
✅️完成 · 垂直感光高度。

```rust
read(prim: &Prim) -> Result<CameraParams>
```
✅️完成 · 读相机参数。

```rust
write(prim: &Prim, params: &CameraParams) -> Result<()>
```
✅️完成 · 写相机参数。

```rust
sensor(prim: &Prim) -> Result<(f64, f64)>
```
✅️完成 · 读感光高度与焦距（`(verticalAperture, focalLength)`），两者都是 USD 的十个场景单位。  上层拿它把视场角与像素宽高比换算成真正的焦距和传感器尺寸。

```rust
fov_deg(horizontal_aperture: f64, focal_length: f64) -> f64
```
✅️完成 · 由感光宽度与焦距求水平视场角（度）。

## `l1_geom23_usd::light`

文件：`src/06_schema/04_light.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 7 / 常量 4 / 再导出 0）

```rust
const INPUT_INTENSITY: &str = "inputs:intensity"
```
✅️完成 · 强度输入（`float`）。

```rust
const INPUT_EXPOSURE: &str = "inputs:exposure"
```
✅️完成 · 曝光输入（`float`，2 的幂次）。

```rust
const INPUT_COLOR: &str = "inputs:color"
```
✅️完成 · 颜色输入（`color3f`，线性）。

```rust
const INPUT_CONE_ANGLE: &str = "inputs:coneAngle"
```
✅️完成 · 聚光锥角输入（`float`，角度制）。

```rust
kind(prim: &Prim) -> Result<LightKind>
```
✅️完成 · 读灯光类型（`UsdLuxPointLight` / `SpotLight` / `AreaLight` / `DistantLight` 及其族变体）。

```rust
intensity(prim: &Prim) -> Result<LightIntensity>
```
✅️完成 · 读强度与曝光。

```rust
set_intensity(prim: &Prim, intensity: LightIntensity) -> Result<()>
```
✅️完成 · 写强度与曝光。

```rust
color(prim: &Prim) -> Result<Color4>
```
✅️完成 · 读颜色（线性、非预乘，§2.3）；USD 里只有三通道，alpha 补 1。

```rust
set_color(prim: &Prim, color: Color4) -> Result<()>
```
✅️完成 · 写颜色（`color3f`，丢掉 alpha：USD 的灯光颜色只有三通道）。

```rust
cone_angle_deg(prim: &Prim) -> Result<Option<f64>>
```
✅️完成 · 读聚光的锥角（度）；非聚光返回 `None`。

```rust
set_cone_angle_deg(prim: &Prim, degrees: f64) -> Result<()>
```
✅️完成 · 写聚光锥角（度）；非聚光报 `Unsupported`，不往点光上写一条无害但会误导的属性。

## `l1_geom23_usd::material`

文件：`src/06_schema/05_material.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 0 / 函数 11 / 常量 5 / 再导出 0）

```rust
const SURFACE_OUTPUT: &str = "outputs:surface"
```
✅️完成 · 材质的表面输出（`token outputs:surface`）。

```rust
const DISPLACEMENT_OUTPUT: &str = "outputs:displacement"
```
✅️完成 · 材质的置换输出（`token outputs:displacement`）。

```rust
const SHADER_ID_ATTR: &str = "info:id"
```
✅️完成 · 着色器实现的 id 属性（`uniform token info:id`）。

```rust
const BINDING_RELATION: &str = "material:binding"
```
✅️完成 · 几何体绑材质的关系统名（`MaterialBindingAPI`）。

```rust
const PREVIEW_SURFACE_ID: &str = "UsdPreviewSurface"
```
✅️完成 · `UsdPreviewSurface` 的 `info:id`。

```rust
input_attr(name: &str) -> String
```
✅️完成 · 输入名的属性名（`roughness` → `inputs:roughness`）。

```rust
shader_id(prim: &Prim) -> Result<String>
```
✅️完成 · 材质 / 着色器节点的实现 id（`info:id`）。  没有该属性返回 [`UsdError::NotFound`]；值不是 `token` / `string` 报类型不符。

```rust
is_shader_of(prim: &Prim, id: &str) -> bool
```
✅️完成 · 是否某个实现 id 的着色器节点（`def Shader "…" { uniform token info:id = "…" }`）。

```rust
inputs(prim: &Prim) -> Result<Vec<String>>
```
✅️完成 · 列出着色器节点的全部输入名（`inputs:` 之后的部分，去重排序）。

```rust
input(prim: &Prim, name: &str) -> Result<Value>
```
✅️完成 · 读某个输入**作者写的值**。  该输入已接线（有连接）时返回 [`UsdError::Unsupported`]：USD 的规则是连接优先， 值被忽略，此时要的是 [`input_source`]。

```rust
input_source(prim: &Prim, name: &str) -> Result<Option<SdfPath>>
```
✅️完成 · 输入当前的连接源（输出端属性路径，如 `/World/Looks/Mat/UV.outputs:rgb`）。

```rust
set_input(prim: &Prim, name: &str, value: &Value) -> Result<()>
```
✅️完成 · 写着色器节点的某个输入（不碰已有连接：连接还在就仍然连接优先）。

```rust
surface_shader(prim: &Prim) -> Result<SdfPath>
```
✅️完成 · 材质节点的表面着色器（`outputs:surface` 的连接源，已剥掉属性段）。

```rust
displacement_shader(prim: &Prim) -> Result<SdfPath>
```
✅️完成 · 材质节点的置换着色器（`outputs:displacement` 的连接源，已剥掉属性段）。

```rust
material_binding(gprim: &Prim) -> Result<Option<SdfPath>>
```
✅️完成 · 几何体上绑定的材质（`rel material:binding` 的第一个目标）。

```rust
bind_material(gprim: &Prim, material: &SdfPath) -> Result<()>
```
✅️完成 · 给几何体绑材质（覆盖式写 `rel material:binding`）。

## `l1_geom23_usd::texture`

文件：`src/06_schema/06_texture.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 6 / 函数 14 / 常量 5 / 再导出 0）

```rust
const UV_TEXTURE_ID: &str = "UsdUVTexture"
```
✅️完成 · `UsdUVTexture` 的 `info:id`。

```rust
const PRIMVAR_READER_FLOAT2_ID: &str = "UsdPrimvarReader_float2"
```
✅️完成 · `UsdPrimvarReader_float2` 的 `info:id`。

```rust
const PRIMVAR_READER_PREFIX: &str = "UsdPrimvarReader"
```
✅️完成 · `UsdPrimvarReader` 的公共前缀（`_float` / `_float3` / `_normal` … 同族）。

```rust
const TRANSFORM_2D_ID: &str = "UsdTransform2d"
```
✅️完成 · `UsdTransform2d` 的 `info:id`。

```rust
enum WrapMode
```
成员：`Black`, `Clamp`, `Repeat`, `Mirror`, `UseMetadata`
✅️完成 · 环绕方式（`inputs:wrapS` / `inputs:wrapT`）。

```rust
WrapMode::from_token(text: &str) -> Option<Self>
```
✅️完成 · 由 USD token 解析；未知 token 返回 `None`。

```rust
WrapMode::token(self) -> &'static str
```
✅️完成 · 回到 USD token。

```rust
enum TextureColorSpace
```
成员：`Raw`, `Srgb`, `Auto`
✅️完成 · 源图色彩空间（`inputs:sourceColorSpace`）。

```rust
TextureColorSpace::from_token(text: &str) -> Option<Self>
```
✅️完成 · 由 USD token 解析。

```rust
TextureColorSpace::token(self) -> &'static str
```
✅️完成 · 回到 USD token。

```rust
enum TextureChannel
```
成员：`BaseColor`, `MetalRough`, `Normal`, `Occlusion`, `Emissive`, `Clearcoat`, `Opacity`, `Displacement`
✅️完成 · 本项目侧的材质通道（7 条通道 + 置换）。

```rust
const ALL: [Self; 8] = [ Self::BaseColor, Self::MetalRough, Self::Normal, Self::Occlusion, Self::Emissive, Self::Clearcoat, Self::Opacity, Self::Displacement, ]
```
✅️完成 · 全部通道（固定顺序，便于稳定输出）。

```rust
TextureChannel::surface_inputs(self) -> &'static [&'static str]
```
✅️完成 · 该通道对应的 `UsdPreviewSurface` 输入名。

```rust
TextureChannel::from_surface_input(name: &str) -> Option<Self>
```
✅️完成 · 由 USD 输入名反查通道；不属于任何通道返回 `None`。

```rust
TextureChannel::label(self) -> &'static str
```
✅️完成 · 中文名（报告与面板用）。

```rust
struct TextureNode
```
成员：`path`, `file`, `output`, `uv_set`, `uv_transform`, `wrap_s`, `wrap_t`, `color_space`, `scale`, `bias`, `fallback`
✅️完成 · 一张 `UsdUVTexture` 读出来的东西。

```rust
TextureNode::has_udim(&self) -> bool
```
✅️完成 · 是否需要按 UDIM 分块解析。

```rust
TextureNode::is_tangent_space_normal(&self) -> bool
```
✅️完成 · 法线图的 USD 约定：8 位图必须 `sourceColorSpace=raw` 且 `scale/bias` 归一到 [-1,1]。

```rust
struct ChannelBinding
```
成员：`channel`, `input`, `texture`, `value`
✅️完成 · 一个表面输入上的绑定：通道 + 输入名 + 贴图或常量值。

```rust
struct PreviewSurface
```
成员：`path`, `shader_id`, `bindings`
✅️完成 · 一份 `UsdPreviewSurface` 网络的读入结果。

```rust
PreviewSurface::channel(&self, channel: TextureChannel) -> Option<&ChannelBinding>
```
✅️完成 · 某条通道的绑定（同通道两个输入时取第一个）。

```rust
PreviewSurface::texture(&self, channel: TextureChannel) -> Option<&TextureNode>
```
✅️完成 · 某条通道上的贴图。

```rust
PreviewSurface::textured_channels(&self) -> Vec<TextureChannel>
```
✅️完成 · 接了贴图的通道（按 [`TextureChannel::ALL`] 顺序）。

```rust
PreviewSurface::defaulted_inputs(&self) -> Vec<&str>
```
✅️完成 · 既没贴图也没常量值的输入名（默认值生效的输入）。

```rust
preview_surface(material_prim: &Prim) -> Result<PreviewSurface>
```
✅️完成 · 读一个材质的预览表面网络（`Material.outputs:surface` → `UsdPreviewSurface`）。

## `l1_geom23_usd::change`

文件：`src/07_notify/01_change.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 3 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct ChangeHandle(u64)
```
✅️完成 · 订阅句柄。

```rust
ChangeHandle::value(self) -> u64
```
✅️完成 · 句柄的内部编号。

```rust
ChangeHandle::from_raw(raw: u64) -> Self
```
✅️完成 · 由编号还原（只供本 crate 与测试使用）。

```rust
enum Change
```
成员：`Added`, `Removed`, `AttrChanged`
✅️完成 · 一条变更。

```rust
Change::prim(&self) -> &SdfPath
```
✅️完成 · 受影响的节点路径。

```rust
struct ChangeBatch
```
✅️完成 · 一批变更：同一轮修改里的去重集合。

```rust
ChangeBatch::new() -> Self
```
✅️完成 · 空批次。

```rust
ChangeBatch::len(&self) -> usize
```
✅️完成 · 变更条数。

```rust
ChangeBatch::is_empty(&self) -> bool
```
✅️完成 · 没有变更。

```rust
ChangeBatch::push(&mut self, change: Change) -> bool
```
✅️完成 · 追加一条；与已记录的内容重复时不重复入栈（§8 同一批修改只通知一次）。

```rust
ChangeBatch::iter(&self) -> core::slice::Iter<'_, Change>
```
✅️完成 · 逐条迭代。

```rust
ChangeBatch::into_vec(self) -> Vec<Change>
```
✅️完成 · 取走内部内容。

```rust
ChangeBatch::clear(&mut self)
```
✅️完成 · 清空。

## `l1_geom23_usd::notifier`

文件：`src/07_notify/02_notifier.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct Notifier
```
✅️完成 · 变更通知中心。  不派生 `Debug`：内部装着回调闭包。

```rust
Notifier::new() -> Self
```
✅️完成 · 空的通知中心。

```rust
Notifier::subscribe(&mut self, callback: Callback) -> ChangeHandle
```
✅️完成 · 订阅变更，返回句柄。

```rust
Notifier::unsubscribe(&mut self, handle: ChangeHandle) -> bool
```
✅️完成 · 取消订阅，返回该句柄是否存在。

```rust
Notifier::subscriber_count(&self) -> usize
```
✅️完成 · 当前订阅者数量。

```rust
Notifier::emit(&mut self, change: Change)
```
✅️完成 · 记录一条变更（去重交给 [`ChangeBatch`]）。

```rust
Notifier::pending_len(&self) -> usize
```
✅️完成 · 尚未派发的变更条数。

```rust
Notifier::take_batch(&mut self) -> ChangeBatch
```
✅️完成 · 派发并交出累积的变更：先通知订阅者，再把批次还给调用方。

## `l1_geom23_usd::value_convert`

文件：`src/08_convert/01_value_convert.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 0 / 函数 12 / 常量 0 / 再导出 0）

```rust
value_to_f64(value: &Value) -> Result<f64>
```
✅️完成 · 任意数值型 → `f64`（`float` / `int` 一并收口，§7「对外用 f64」）。

```rust
value_to_point3(value: &Value) -> Result<Point3D>
```
✅️完成 · `float3` / `point3f` / `normal3f` → [`Point3D`]。

```rust
point3_to_value(point: Point3D) -> Value
```
✅️完成 · [`Point3D`] → `float3`。

```rust
value_to_vector3(value: &Value) -> Result<Vector3>
```
✅️完成 · `float3` → [`Vector3`]。

```rust
vector3_to_value(vector: Vector3) -> Value
```
✅️完成 · [`Vector3`] → `float3`。

```rust
value_to_color4(value: &Value) -> Result<Color4>
```
✅️完成 · `color4f` / `color3f` / `float4` → [`Color4`]（线性、非预乘，§2.3；`color3f` 的 alpha 取 1）。

```rust
color4_to_value(color: Color4) -> Value
```
✅️完成 · [`Color4`] → `color4f`。

```rust
value_to_quat(value: &Value) -> Result<Quat>
```
✅️完成 · `quatd` / `quatf` → [`Quat`]（`(w, x, y, z)`，§2.2）。

```rust
quat_to_value(quat: Quat) -> Value
```
✅️完成 · [`Quat`] → `quatd`。

```rust
counts_to_value(counts: &[u32]) -> Value
```
✅️完成 · 每个面的顶点数 → `int[]`（USD 用 `int[]`，这里先收成 `u32` 再交给 `i32`）。

```rust
value_to_indices(value: &Value) -> Result<Vec<u32>>
```
✅️完成 · `int[]` → 顶点数 / 索引数组。

```rust
points_to_value(points: &[[f64; 3]]) -> Value
```
✅️完成 · 顶点坐标 → `float3[]`。

## `l1_geom23_usd::space_convert`

文件：`src/08_convert/02_space_convert.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 0 / 函数 7 / 常量 0 / 再导出 0）

```rust
space_from_metadata(metadata: &StageMetadata) -> SpaceConvention
```
✅️完成 · 元数据 → 契约空间约定。

```rust
metadata_from_space(space: &SpaceConvention) -> StageMetadata
```
✅️完成 · 契约空间约定 → 元数据；USD 只存得下能表达的那几项。

```rust
up_axis_token(metadata: &StageMetadata) -> &'static str
```
✅️完成 · 元数据里的上轴 token（`"Y"` / `"Z"`），写 stage 时用。

```rust
unit_scale(metadata: &StageMetadata) -> f64
```
✅️完成 · 场景单位 → 米的等比系数。

```rust
to_family_transform(metadata: &StageMetadata) -> Result<AffineTransform>
```
✅️完成 · 读入方向的边界步进（单位 → 上轴 → 前向 → 手性）。  USD 固定右手 +Z，所以只有单位与上轴会动；非法组合由契约层返回 `Unsupported`， 这里原样透传，**不猜**（`00_doc/00_契约.md` §2.7）。

```rust
from_family_transform(metadata: &StageMetadata) -> Result<AffineTransform>
```
✅️完成 · 写出方向的边界步进，与 [`to_family_transform`] 互逆。

```rust
handedness() -> Handedness
```
✅️完成 · stage 必须满足的手性（USD 只有右手）。

## `l1_geom23_usd::usda_write`

文件：`src/09_serial/01_usda_write.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
write_stage(data: &StageData, version: &str) -> Result<String>
```
✅️完成 · 把 stage 数据写成 `.usda` 文本。

```rust
format_value(value: &Value) -> String
```
✅️完成 · 一个 USD 值的 `.usda` 文本形态。

```rust
format_f64(value: f64) -> String
```
✅️完成 · 最短往返的浮点文本，且一定带小数点或指数（USD 认浮点字面量）。

```rust
format_f32(value: f32) -> String
```
✅️完成 · 同 [`format_f64`]，但按 `f32` 的最短往返表示。

```rust
quote(text: &str) -> String
```
✅️完成 · 加引号并转义（USD 字符串字面量）。

## `l1_geom23_usd::usda_parse`

文件：`src/09_serial/02_usda_parse.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
parse_stage(text: &str) -> Result<StageData>
```
✅️完成 · 解析一份 `.usda` 文本。

