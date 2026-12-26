# l4_geom23_2d API

模块 6 个 / 函数 48 个 / 类型 19 个 / 常量 0 个 / 再导出 5 个；✅️完成 72 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l4_geom23_2d`](#l4_geom23_2d) | 5 | 5 | 0 | 0 | 0 | 0 | 5 |
| [`l4_geom23_2d::error`](#l4_geom23_2derror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l4_geom23_2d::document`](#l4_geom23_2ddocument) | 13 | 13 | 0 | 3 | 10 | 0 | 0 |
| [`l4_geom23_2d::layer`](#l4_geom23_2dlayer) | 30 | 30 | 0 | 5 | 25 | 0 | 0 |
| [`l4_geom23_2d::tool`](#l4_geom23_2dtool) | 15 | 15 | 0 | 6 | 9 | 0 | 0 |
| [`l4_geom23_2d::pipeline`](#l4_geom23_2dpipeline) | 7 | 7 | 0 | 3 | 4 | 0 | 0 |

## `l4_geom23_2d`

文件：`src/lib.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 5）

```rust
pub use document::{ColorMode, Document2d, DocumentInfo};
```
✅️完成

```rust
pub use error::{Doc2dResult, Error2d};
```
✅️完成

```rust
pub use layer::{Layer, LayerId, LayerKind, LayerProps, LayerTree};
```
✅️完成

```rust
pub use pipeline::{apply_outcome, flow_for, Operation, RunOutput, Step};
```
✅️完成

```rust
pub use tool::{SelectKind, ToolGroup, ToolKind, ToolPhase, ToolResult, ToolSession};
```
✅️完成

## `l4_geom23_2d::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum Error2d
```
成员：`Unsupported`, `NotFound`, `InvalidParam`, `Backend`
✅️完成 · `geom23_2d` 的错误。

```rust
type Doc2dResult<T> = core::result::Result<T, Error2d>
```
✅️完成 · 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

## `l4_geom23_2d::document`

文件：`src/01_document/01_document.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 3 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum ColorMode
```
成员：`Rgb8`, `Rgba8`, `Gray8`, `Cmyk8`
✅️完成 · 色彩模式（`2d.md` §4.5 建档参数）。

```rust
struct DocumentInfo
```
成员：`width`, `height`, `dpi`, `mode`
✅️完成 · 画布参数：建文档时定下，后续改动走属性命令（十行提醒 6）。

```rust
DocumentInfo::new(width: u32, height: u32, dpi: f32, mode: ColorMode) -> Result<Self>
```
✅️完成 · 按宽、高、分辨率、色彩模式建画布参数；非正尺寸 / 分辨率返回 `InvalidParam`。

```rust
struct Document2d
```
成员：`info`, `layers`, `scene`
✅️完成 · 一份 2D 文档。

```rust
Document2d::new(info: DocumentInfo) -> Result<Self>
```
✅️完成 · 新建：按画布参数建立空文档（`2d.md` §4.5「新建」）。

```rust
Document2d::path(&self) -> Option<&str>
```
✅️完成 · 来源路径（新建的文档为 `None`）。

```rust
Document2d::open_svg(text: &str, path: &str) -> Result<Self>
```
✅️完成 · 打开 SVG：解析路径与属性 → 每个元素对应一个矢量图层（`2d.md` §4.5）。  图层名取元素标签；画布尺寸优先取 `viewBox`，没有就用 1024×1024 兜底。

```rust
Document2d::open_psd(bytes: &[u8], path: &str) -> Result<Self>
```
✅️完成 · 打开 PSD：解码合成图并建立单层像素文档（`2d.md` §4.5）。  **图层结构不读、只取合成图**：`PsdCodec` 会跳过 PSD 的图层与蒙版信息段，因此这里 只创建一个名为「PSD 合成图」的栅格层并把像素挂到 `scene`。原文件中的图层树、图层 名、蒙版、混合模式、矢量 / 文字对象、ICC 与 DPI 元数据不会进入 `Document2d`，不能 声称完成了 Photoshop 分层文档还原。  PSD 的 16 位样本会被归一化到线性 `f32` 工作缓冲；当前保存路径只写 8 位 PSD。 无法解码的 PSD 版本、压缩方式、颜色模式或损坏字节统一返回错误，不返回半份文档。

```rust
Document2d::save_psd(&self) -> Result<Vec<u8>>
```
✅️完成 · 保存 PSD：把当前场景合成成位图，再由 `PsdCodec` 写成 8 位原始压缩 PSD。  当前编码器只写整幅合成图，不写 PSD 图层记录、蒙版、图层样式、剪贴关系、混合参数、 图层名、ICC、DPI 或其他图像资源。为避免把「图层结构丢失」伪装成完整 PSD 保存， 以下情况明确返回 `Unsupported`：  - 图层树含多个图层； - 唯一图层不是栅格层，或带有蒙版、样式、剪贴、非默认不透明度 / 混合模式等属性； - 场景根下存在多个像素节点（当前单层 PSD 写出器无法建立对应图层记录）； - 文档色彩模式为 CMYK：合成工作流是 RGBA，且当前写出器不保留 ICC 与印刷分色。  空白文档或打开 PSD 后未改变图层结构 / 属性的单层栅格文档可以保存。若需要保留多层、 矢量、文字或印刷元数据，应由上层先显式展平并导出 PNG，或等待 `geom23_image` 的 PSD 图层 / 资源编码器与 `geom23_2d` 图层—场景绑定接通。

```rust
Document2d::export_buffer(&self, region: Option<[f64; 4]>, scale: f32) -> Result<ImageBuffer>
```
✅️完成 · 合成出一张位图：按区域 / 分辨率由 `geom23_scene2d` 组合（`2d.md` §4.5）。  `region` 为 `[x, y, width, height]`（像素，原点左上），`None` 表示整幅。

```rust
Document2d::export( &self, region: Option<[f64; 4]>, format: FormatId, scale: f32, ) -> Result<Vec<u8>>
```
✅️完成 · 导出：先按区域 / 缩放合成，再按格式交给 `geom23_image` 编码（`2d.md` §4.5）。  当前接通 PNG 与 PSD： - PNG 使用 [`PngCodec`]，无损编码； - PSD 使用 [`PsdCodec`]，仅写 8 位原始压缩的合成图，限制与 [`Self::save_psd`] 相同。  JPG 等格式在 `geom23_image` 中尚无编码器；格式分发与文件系统访问若未来放到 `l5_geom23_io`，也应由上层调用，`geom23_2d` 不反向依赖 L5。

```rust
Document2d::layer_count(&self) -> usize
```
✅️完成 · 文档里的图层数（不含根组）。

```rust
Document2d::root_layer(&self) -> LayerId
```
✅️完成 · 根图层。

## `l4_geom23_2d::layer`

文件：`src/02_layer/01_layer.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 5 / 函数 25 / 常量 0 / 再导出 0）

```rust
struct LayerId(u32)
```
✅️完成 · 图层编号（槽位下标，删掉的编号不复用）。

```rust
LayerId::from_index(index: u32) -> Self
```
✅️完成 · 从槽位下标构造。

```rust
LayerId::index(self) -> u32
```
✅️完成 · 槽位下标。

```rust
enum LayerKind
```
成员：`Raster`, `Vector`, `Text`, `Group`
✅️完成 · 图层种类（`2d.md` §4.3 §4.5：像素、矢量、文字、组）。

```rust
LayerKind::is_group(self) -> bool
```
✅️完成 · 是否是「组」：只有组能挂子图层。

```rust
struct LayerProps
```
成员：`opacity`, `blend`, `mask`, `clip`, `style`, `visible`
✅️完成 · 图层属性（`2d.md` §4.3「属性」一行）。

```rust
LayerProps::validate(&self) -> Result<()>
```
✅️完成 · 校验：不透明度必须落在 0..=1。

```rust
struct Layer
```
成员：`id`, `name`, `kind`, `props`, `parent`, `children`
✅️完成 · 一个图层。

```rust
struct LayerTree
```
✅️完成 · 图层树：根是隐式的组，文档持有一棵。

```rust
LayerTree::new() -> Self
```
✅️完成 · 建一棵只有根组的空树。

```rust
LayerTree::root(&self) -> LayerId
```
✅️完成 · 根图层。

```rust
LayerTree::get(&self, id: LayerId) -> Result<&Layer>
```
✅️完成 · 取图层。

```rust
LayerTree::get_mut(&mut self, id: LayerId) -> Result<&mut Layer>
```
✅️完成 · 取可写图层。

```rust
LayerTree::len(&self) -> usize
```
✅️完成 · 活着的图层数（不含根）。

```rust
LayerTree::is_empty(&self) -> bool
```
✅️完成 · 只有根组。

```rust
LayerTree::children_of(&self, id: LayerId) -> Result<&[LayerId]>
```
✅️完成 · 某图层的子图层。

```rust
LayerTree::insert(&mut self, parent: LayerId, kind: LayerKind, name: &str) -> Result<LayerId>
```
✅️完成 · 在组下追加一个子图层（`2d.md` §4.3「新建图层」：文档加图层）。

```rust
LayerTree::insert_sibling( &mut self, sibling: LayerId, kind: LayerKind, name: &str, ) -> Result<LayerId>
```
✅️完成 · 把新图层插到 `sibling` 后面（`2d.md` §4.3「复制」：放在原图层上一级）。

```rust
LayerTree::remove(&mut self, id: LayerId) -> Result<()>
```
✅️完成 · 删除图层及其子树（`2d.md` §4.3「删除」）。

```rust
LayerTree::reorder(&mut self, id: LayerId, index: usize) -> Result<()>
```
✅️完成 · 在同一父级内改顺序（`2d.md` §4.3「排序」）。

```rust
LayerTree::group(&mut self, ids: &[LayerId]) -> Result<LayerId>
```
✅️完成 · 所选图层放入新组，组占据原先最靠前那一层的位置（`2d.md` §4.3「编组」）。

```rust
LayerTree::ungroup(&mut self, group: LayerId) -> Result<Vec<LayerId>>
```
✅️完成 · 解组：子图层放回原位置（`2d.md` §4.3「解组」）。

```rust
LayerTree::set_props(&mut self, id: LayerId, props: LayerProps) -> Result<()>
```
✅️完成 · 改属性（`2d.md` §4.3「属性」）。

```rust
add( doc: &mut crate::document::Document2d, parent: LayerId, kind: LayerKind, ) -> Result<LayerId>
```
✅️完成 · 文档加图层 → 选中新图层（`2d.md` §4.3「新建图层」；选择集在 `geom23_editor`）。

```rust
duplicate(doc: &mut crate::document::Document2d, layer: LayerId) -> Result<LayerId>
```
✅️完成 · 复制图层内容与属性 → 放在原图层上一级（`2d.md` §4.3「复制」）。

```rust
remove(doc: &mut crate::document::Document2d, layer: LayerId) -> Result<()>
```
✅️完成 · 从文档移除（`2d.md` §4.3「删除」）。

```rust
reorder(doc: &mut crate::document::Document2d, layer: LayerId, index: usize) -> Result<()>
```
✅️完成 · 修改图层顺序（`2d.md` §4.3「排序」）。

```rust
group(doc: &mut crate::document::Document2d, layers: &[LayerId]) -> Result<LayerId>
```
✅️完成 · 所选图层放入新组（`2d.md` §4.3「编组」）。

```rust
ungroup(doc: &mut crate::document::Document2d, group: LayerId) -> Result<Vec<LayerId>>
```
✅️完成 · 解组后放回原位置（`2d.md` §4.3「解组」）。

```rust
set_props( doc: &mut crate::document::Document2d, layer: LayerId, props: &LayerProps, ) -> Result<()>
```
✅️完成 · 改不透明度、混合模式、蒙版、剪贴关系、图层样式（`2d.md` §4.3「属性」）。

## `l4_geom23_2d::tool`

文件：`src/03_tool/01_tool.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 6 / 函数 9 / 常量 0 / 再导出 0）

```rust
enum ToolGroup
```
成员：`Selection`, `Paint`, `Vector`, `Text`, `Transform`, `Crop`, `Auxiliary`
✅️完成 · 工具大类（`2d.md` §4.4 的七行）。

```rust
enum SelectKind
```
成员：`Rect`, `Ellipse`, `Lasso`, `MagicWand`, `QuickSelect`
✅️完成 · 选区形状（`2d.md` §4.4「选区」一行）。

```rust
enum ToolKind
```
成员：`RectSelect`, `EllipseSelect`, `Lasso`, `MagicWand`, `QuickSelect`, `Brush`, `Pencil`, `Eraser`, `CloneStamp`, `Gradient`, `Fill`, `Pen`, `ShapeRect`, `ShapeEllipse`, `ShapePolygon`, `ShapeLine`, `TextHorizontal`, `TextVertical`, `Move`, `Rotate`, `Scale`, `Skew`, `Distort`, `Perspective`, `Crop`, `Slice`, `Eyedropper`, `Zoom`, `Hand`
✅️完成 · 2D 工具（逐项对应 `2d.md` §4.4 的工具表）。

```rust
ToolKind::group(self) -> ToolGroup
```
✅️完成 · 所属大类。

```rust
ToolKind::select_kind(self) -> Option<SelectKind>
```
✅️完成 · 选区类工具对应的选区形状；非选区工具返回 `None`。

```rust
ToolKind::is_view_only(self) -> bool
```
✅️完成 · 该工具是否只影响视图（缩放 / 抓手 / 吸管不写文档）。

```rust
enum ToolPhase
```
成员：`Idle`, `Preview`, `Finished`, `Cancelled`
✅️完成 · 操作阶段（`2d.md` §3 六步在本层可见的四态）。

```rust
struct ToolSession
```
成员：`tool`, `phase`
✅️完成 · 一次工具会话：阶段迁移只走这里，会话本身不碰文档。

```rust
ToolSession::begin(tool: ToolKind) -> Result<Self>
```
✅️完成 · 操作开始（`2d.md` §3 第 1–2 步）：进入预览态，尚无落点。

```rust
ToolSession::drag(&mut self, point: [f64; 2]) -> Result<()>
```
✅️完成 · 拖动过程：只累积预览落点，不写文档（`2d.md` §3 第 3 步）。

```rust
ToolSession::finish(&mut self) -> Result<ToolResult>
```
✅️完成 · 松开鼠标生成最终结果（`2d.md` §3 第 4 步）。

```rust
ToolSession::cancel(&mut self) -> Result<()>
```
✅️完成 · Esc：清预览，文档不变（`2d.md` §3）。

```rust
ToolSession::points(&self) -> &[[f64; 2]]
```
✅️完成 · 已经累积的落点（套索 / 钢笔需要原始点列）。

```rust
ToolSession::bounds(&self) -> Option<[f64; 4]>
```
✅️完成 · 预览态的落点包围盒 `[x, y, width, height]`（像素，左上原点）。

```rust
struct ToolResult
```
成员：`tool`, `bounds`
✅️完成 · 工具的最终结果：交给 `geom23_editor::commit` 落盘。

## `l4_geom23_2d::pipeline`

文件：`src/04_pipeline/01_pipeline.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 3 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum Step
```
成员：`Document2d`, `Layer`, `Tool`, `Scene2d`, `Image`, `Text`, `Svg`, `UiScene`, `Editor`, `Kernel`
✅️完成 · 流程里可出现的模块调用点。

```rust
enum Operation
```
成员：`NewDocument`, `OpenPsd`, `OpenSvg`, `SavePsd`, `Export`, `NewLayer`, `DuplicateLayer`, `DeleteLayer`, `ReorderLayer`, `GroupLayers`, `UngroupLayers`, `EditLayerProps`
✅️完成 · 一次 2D 编辑操作（带参数，`pipeline` 是唯一入口）。

```rust
Operation::kind_name(&self) -> &'static str
```
✅️完成 · 这条操作的名字（供流程表与日志复用）。

```rust
flow_for(op: &Operation) -> &'static [Step]
```
✅️完成 · 某条操作的模块调用顺序。

```rust
struct RunOutput
```
成员：`bytes`
✅️完成 · 操作产物：只有导出 / 保存类操作带字节。

```rust
run(doc: &mut Document2d, op: Operation) -> Result<RunOutput>
```
✅️完成 · 按 [`flow_for`] 的顺序执行一条操作。

```rust
apply_outcome(_doc: &mut Document2d, outcome: &ToolResult) -> Result<()>
```
✅️完成 · 把工具结果落进文档（`2d.md` §3 第 5 步 `commit`）。  视图类工具直接返回；选区类工具的选择集在 `geom23_editor`（空壳，定位待定）， 绘制 / 矢量 / 文字类要写图层内容，而图层内容模型尚未与 `geom23_scene2d` 节点打通， 这两类如实报 `Unsupported`。

