# l5_geom23_io API

模块 11 个 / 函数 53 个 / 类型 12 个 / 常量 2 个 / 再导出 4 个；✅️完成 71 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l5_geom23_io`](#l5_geom23_io) | 2 | 2 | 0 | 0 | 0 | 0 | 2 |
| [`l5_geom23_io::format`](#l5_geom23_ioformat) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |
| [`l5_geom23_io::asset`](#l5_geom23_ioasset) | 11 | 11 | 0 | 3 | 7 | 1 | 0 |
| [`l5_geom23_io::image_io`](#l5_geom23_ioimage_io) | 15 | 15 | 0 | 1 | 14 | 0 | 0 |
| [`l5_geom23_io::usd_io`](#l5_geom23_iousd_io) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l5_geom23_io::mesh_io`](#l5_geom23_iomesh_io) | 3 | 3 | 0 | 0 | 2 | 0 | 1 |
| [`l5_geom23_io::sdr_io`](#l5_geom23_iosdr_io) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l5_geom23_io::svg_io`](#l5_geom23_iosvg_io) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l5_geom23_io::gltf`](#l5_geom23_iogltf) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`l5_geom23_io::gltf::json`](#l5_geom23_iogltfjson) | 11 | 11 | 0 | 1 | 9 | 1 | 0 |
| [`l5_geom23_io::gltf::gltf`](#l5_geom23_iogltfgltf) | 8 | 8 | 0 | 5 | 3 | 0 | 0 |

## `l5_geom23_io`

文件：`src/lib.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 2）

```rust
pub use asset::FsAssetStore;
```
✅️完成

```rust
pub use format::{default_descriptors, FormatTable};
```
✅️完成

## `l5_geom23_io::format`

文件：`src/01_format/01_registry.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
default_descriptors() -> Vec<FormatDescriptor>
```
✅️完成 · 标准格式清单（16 种 `FormatId` 全在，顺序即 `ids()` 的返回顺序）。  方向口径：家族格式（`geom23/*`）与 `.usda/.usdc/.usdz` 读写双向；图片能读能写 （JPG / PSD 的编解码实现还卡在 `geom23_image`，但方向上是双向）；导出专用格式 （FIGMA / SVG）只写；FBX 只读不写（`00_契约.md` §8：FBX 导入可行，导出不承诺）。

```rust
struct FormatTable
```
✅️完成 · 格式注册表（按登记顺序保存描述）。

```rust
FormatTable::new() -> Self
```
✅️完成 · 空表。

```rust
FormatTable::with_defaults() -> Self
```
✅️完成 · 带标准格式清单的表。

```rust
FormatTable::by_extension(&self, extension: &str) -> Option<FormatId>
```
✅️完成 · 按扩展名找格式（大小写不敏感，点可有可无）。

```rust
FormatTable::by_path(&self, path: &str) -> Option<FormatId>
```
✅️完成 · 从文件路径里取扩展名再查（路径不带扩展名时返回 `None`）。

```rust
FormatTable::direction(&self, id: FormatId) -> Option<FormatDirection>
```
✅️完成 · 这个格式允许的方向。

```rust
FormatTable::can_export(&self, id: FormatId) -> bool
```
✅️完成 · 这个格式能不能写。

```rust
FormatTable::can_import(&self, id: FormatId) -> bool
```
✅️完成 · 这个格式能不能读。

```rust
FormatTable::probe_magic(&self, bytes: &[u8]) -> Option<FormatId>
```
✅️完成 · 魔数探测：返回第一个魔数匹配且非空的格式。

## `l5_geom23_io::asset`

文件：`src/02_asset/01_store.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 3 / 函数 7 / 常量 1 / 再导出 0）

```rust
type FsRef = Rc<RefCell<dyn FileSystem>>
```
✅️完成 · 共享文件系统句柄（与 `geom23_usd` 的 `Stage::open` 同一口径）。

```rust
const PARSER_VERSION: u32 = 1
```
✅️完成 · 解析器版本：改了定位解释或路径规范化规则就加一，保证旧键不复用。

```rust
struct AssetEntry
```
成员：`locator`, `path`, `state`
✅️完成 · 一条资源记录。

```rust
AssetEntry::is_ready(&self) -> bool
```
✅️完成 · 已经读到字节。

```rust
struct FsAssetStore
```
✅️完成 · 走契约 `FileSystem` 的资源库。

```rust
FsAssetStore::new(fs: FsRef) -> Self
```
✅️完成 · 挂到一个文件系统上。

```rust
FsAssetStore::len(&self) -> usize
```
✅️完成 · 已登记的资源数。

```rust
FsAssetStore::is_empty(&self) -> bool
```
✅️完成 · 没有登记任何资源。

```rust
FsAssetStore::entry(&self, key: AssetKey) -> Option<&AssetEntry>
```
✅️完成 · 取记录。

```rust
FsAssetStore::bytes(&self, key: AssetKey) -> Option<&[u8]>
```
✅️完成 · 取已加载的字节（未就绪返回 `None`）。

```rust
FsAssetStore::read_once(&self, path: &str) -> Result<Vec<u8>>
```
✅️完成 · 直接按定位读一次（不登记、不发变更）：给「打开文件」这种一次性场景用。

## `l5_geom23_io::image_io`

文件：`src/03_io/01_image_io.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 14 / 常量 0 / 再导出 0）

```rust
encode_png_buffer(image: &ImageBuffer) -> Result<Vec<u8>>
```
✅️完成 · 把线性 `ImageBuffer` 编码成 PNG 字节（无损、默认选项）。  编码器归 `geom23_image::png::PngCodec`，本函数只做「线性缓冲 → PNG 字节」这一层适配， 错误折成契约错误；引擎截图 / 案例快照落盘共用这一入口。

```rust
write_png<F: FileSystem + ?Sized>( fs: &mut F, path: &str, image: &ImageBuffer, ) -> Result<usize>
```
✅️完成 · 把 `ImageBuffer` 编成 PNG 并经契约 [`FileSystem::write`] 落盘，返回写入字节数。  上层不直接碰 `std::fs`、也不自己拼 `PngCodec` 选项；`fs` 可用平台 `SandboxFs` 或内存文件系统。

```rust
encode_png_8bit_buffer(image: &ImageBuffer) -> Result<Vec<u8>>
```
✅️完成 · 把 `ImageBuffer`（线性 f32 底图或 sRGB 描述均可）**单遍**编成 8 位 PNG 字节（不经 8 位中间缓冲）。  编解码实现在 `geom23_image::png::encode_png_u8_buffer`，本函数只做 io 层适配； 图表导出这类「线性帧缓冲直接出 8 位 PNG」的路径用它。

```rust
write_png_8bit<F: FileSystem + ?Sized>( fs: &mut F, path: &str, image: &ImageBuffer, ) -> Result<usize>
```
✅️完成 · 把 `ImageBuffer` 编成 8 位 PNG 并经契约 [`FileSystem::write`] 落盘，返回写入字节数。  与 [`write_png`] 同口径，只是固定 8 位/通道（RGBA8 文件是 16 位的一半，编码也不再走 `Vec<u16>` 中转）。

```rust
load_png_texture(fs: &dyn FileSystem, path: &str) -> Result<ImageBuffer>
```
✅️完成 · 读一张 PNG 贴图文件成线性、非预乘的 [`ImageBuffer`]（纹理采样器通用入口）。  - 只收 `Gray / Rgb / Rgba` 通道布局，其余如实报错； - 解码后经 `geom23_image::png::to_buffer` 线性化（位图已线性，采样方按 `Linear` 绑定）。

```rust
load_png_texture_raw(fs: &dyn FileSystem, path: &str) -> Result<ImageBuffer>
```
✅️完成 · 读一张 PNG 数据贴图成 raw、非预乘的 [`ImageBuffer`]（法线 / 金属粗糙度 / 遮蔽等数据图， 不做 sRGB 解码；采样方按 `Raw` 或 `Linear` 绑定）。  文件字节经契约 [`FileSystem::read`] 读取（本层不直接碰 `std::fs`）。

```rust
png_dimensions(bytes: &[u8]) -> Option<(u32, u32)>
```
✅️完成 · 只读 PNG 文件头 24 字节的宽高（不整图解码）；不是合法 PNG 返回 `None`。

```rust
png_file_dimensions(fs: &dyn FileSystem, path: &str) -> Option<(u32, u32)>
```
✅️完成 · 经契约 [`FileSystem`] 读 PNG 文件并取宽高；读不到或不是 PNG 返回 `None`。

```rust
struct ImageIo
```
✅️完成 · 图片进出口。

```rust
ImageIo::new() -> Self
```
✅️完成 · 新建。

```rust
ImageIo::probe(&self, bytes: &[u8]) -> Option<FormatId>
```
✅️完成 · 按文件头探测格式（不解析像素）；判定统一走 [`FormatTable`]（`FormatRegistry` 实现）。

```rust
ImageIo::decode( &mut self, format: FormatId, bytes: &[u8], options: &CodecOptions, ) -> Result<DecodedImage>
```
✅️完成 · 解码：PNG / 基线 JPEG 走 `geom23_image`，其余如实报未实现。  调用方给的 `format` 必须与文件头经注册表探测出的格式一致；不一致按 `Unsupported` 拒绝，不猜。

```rust
ImageIo::decode_probed(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<DecodedImage>
```
✅️完成 · 先探测再解码（探测不出就报 `Unsupported`，不猜）。

```rust
ImageIo::encode( &mut self, image: &DecodedImage, format: FormatId, options: &CodecOptions, ) -> Result<Vec<u8>>
```
✅️完成 · 编码：只有 PNG 通了。

```rust
ImageIo::encodable(&self) -> Vec<FormatId>
```
✅️完成 · 能写的图片格式（由实现方声明，不在这里另立一份）。

## `l5_geom23_io::usd_io`

文件：`src/03_io/02_usd_io.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
open_usda(bytes: &[u8]) -> Result<StageData>
```
✅️完成 · 读：`.usda` 文本字节 → stage 数据。  先校验格式（`FormatId::USDA` 或缺省按路径判），再按 UTF-8 解码，最后交给解析器。

```rust
save_usda(data: &StageData, version: &str) -> Result<Vec<u8>>
```
✅️完成 · 写：stage 数据 → `.usda` 文本字节。

```rust
save_usda_default(data: &StageData) -> Result<Vec<u8>>
```
✅️完成 · 写：用默认版本标签。

```rust
open(format: FormatId, bytes: &[u8]) -> Result<StageData>
```
✅️完成 · 按格式分派读：只有 `.usda` 通了。

```rust
format_of_path(path: &str) -> Option<FormatId>
```
✅️完成 · 按路径后缀判格式（只认 USD 家族，其余返回 `None`）；判定统一走 [`FormatTable::by_path`]。

## `l5_geom23_io::mesh_io`

文件：`src/03_io/03_mesh_io.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 1）

```rust
pub use geom23_mesh::io::NamedMesh;
```
✅️完成 · 一份待导出的网格（名字用于 OBJ 的 `o` 行）。

```rust
export_obj(meshes: &[NamedMesh]) -> Result<Vec<u8>>
```
✅️完成 · OBJ 写出：`v` 行在前、`o`/`f` 按对象分段，索引整体 1 基（OBJ 规范要求）。

```rust
export(format: FormatId, meshes: &[NamedMesh]) -> Result<Vec<u8>>
```
✅️完成 · 按格式分派导出：OBJ 已通，其余格式保持明确的未实现错误。

## `l5_geom23_io::sdr_io`

文件：`src/03_io/04_sdr_io.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct ShaderDef
```
成员：`id`, `source_asset`, `base_color`, `emissive`, `opacity`, `metallic`, `roughness`, `base_color_map`, `emissive_map`, `metallic_map`, `roughness_map`, `metal_rough_map`, `occlusion_map`, `normal_map`, `clearcoat_map`, `clearcoat_roughness_map`, `opacity_map`, `opacity_threshold_map`, `occlusion`, `clearcoat`, `clearcoat_roughness`, `opacity_threshold`, `specular_color`, `use_specular_workflow`, `ior`, `displacement`, `normal`, `specular_color_map`, `ior_map`, `displacement_map`
✅️完成 · 一份着色器定义折出来的材质参数（缺省值取 USD `UsdPreviewSurface` 默认）。

```rust
parse(text: &str) -> Result<ShaderDef>
```
✅️完成 · 解析一份 Sdr-lite 文本。

```rust
load_files(fs: &dyn FileSystem, files: &[PathBuf]) -> Result<Vec<ShaderDef>>
```
✅️完成 · 读一批 `*.sdr` 文件（经契约 [`FileSystem::read`]）：按路径排序，同名 id 先到先得 （解析错误带上文件名）。

```rust
find_def<'a>(defs: &'a [ShaderDef], target: &str) -> Option<&'a ShaderDef>
```
✅️完成 · 在定义表里找一份：先按 id 精确对，再按 `sourceAsset` 全串 / 后缀对，再按产物文件名对， 最后按「文件名去扩展名 = id」对。

## `l5_geom23_io::svg_io`

文件：`src/03_io/05_svg_io.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
write_svg<F: FileSystem + ?Sized>( fs: &mut F, path: &str, svg: &str, ) -> Result<usize>
```
✅️完成 · 把上层生成的 SVG 文本经 [`FileSystem::write`] 落盘，返回写入字节数。  文本必须被 [`FormatTable`] 认成 [`FormatId::SVG`]（魔数 `<svg` 或 `.svg` 扩展名兜底）； 认不出按 `Unsupported` 拒绝，不静默写出。空文本允许写出 0 字节但不推荐。

## `l5_geom23_io::gltf`

文件：`src/04_gltf/00_mod.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use gltf::{load, GltfImage, GltfMaterial, GltfModel, GltfPart, GltfTextures};
```
✅️完成

## `l5_geom23_io::gltf::json`

文件：`src/04_gltf/01_json.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 9 / 常量 1 / 再导出 0）

```rust
const MAX_DEPTH: usize = 128
```
✅️完成 · 最小 JSON 解析（零第三方依赖）：给 glTF 2.0 导入读 `.gltf` / GLB 的 JSON 块用。  只读不写：对象保持插入顺序（`Vec<(String, Json)>`，字段数十个以内线性查找更快、输出稳定）， 数字统一折成 `f64`；带 `\uXXXX`（含代理对）转义的字符串、科学计数法、嵌套数组 / 对象都支持。 递归深度上限 [`MAX_DEPTH`]（128）：恶意深嵌套输入如实报错，不爆栈。  口径：解析失败返回 `Err(原因串)`（带字节偏移）；口径与 V2 `l0_geom23_core/core/src/json` 一致 （本文件只覆盖 glTF 需要的读入面，`query` / `write` 未迁）。 最大嵌套深度（数组 / 对象层数）。

```rust
enum Json
```
成员：`Null`, `Bool`, `Number`, `String`, `Array`, `Object`
✅️完成 · 一个 JSON 值。

```rust
Json::get(&self, key: &str) -> Option<&Json>
```
✅️完成 · 对象取字段（非对象 / 没有该键 → `None`）。

```rust
Json::as_array(&self) -> Option<&[Json]>
```
✅️完成 · 数组视图（非数组 → `None`）。

```rust
Json::as_str(&self) -> Option<&str>
```
✅️完成 · 字符串视图（非字符串 → `None`）。

```rust
Json::as_f64(&self) -> Option<f64>
```
✅️完成 · 数字转 `f64`（非数字 → `None`）。

```rust
Json::as_u64(&self) -> Option<u64>
```
✅️完成 · 非负整数（整数值的数字 → `Some`；负数 / 小数 / 非数字 → `None`）。

```rust
Json::as_usize(&self) -> Option<usize>
```
✅️完成 · 非负整数转 `usize`（glTF 的下标 / 计数用）。

```rust
Json::as_bool(&self) -> Option<bool>
```
✅️完成 · 布尔视图（`true` / `false` → `Some`）。

```rust
Json::as_f64_vec(&self) -> Option<Vec<f64>>
```
✅️完成 · 数字数组 → `Vec<f64>`（任一元素不是数字 → `None`）。

```rust
parse(text: &str) -> Result<Json, String>
```
✅️完成 · 解析 JSON 文本。  # Errors  语法非法 / 字符串未闭合 / 数字非法 / 嵌套超过 [`MAX_DEPTH`] 时返回带字节偏移的原因串。

## `l5_geom23_io::gltf::gltf`

文件：`src/04_gltf/02_gltf.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 5 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct GltfImage
```
成员：`width`, `height`, `rgba`
✅️完成 · 一张解出来的贴图：RGBA8（sRGB 编码、未预乘）。

```rust
struct GltfTextures
```
成员：`base_color`, `normal`, `metal_rough`, `occlusion`, `emissive`, `clearcoat`, `clearcoat_roughness`, `clearcoat_normal`, `specular`
✅️完成 · 一份材质的整条贴图链（`None` = 该路没有贴图）。

```rust
struct GltfMaterial
```
成员：`name`, `base_color`, `metallic`, `roughness`, `normal_scale`, `occlusion_strength`, `emissive_color`, `emissive_strength`, `clearcoat`, `clearcoat_roughness`, `specular_color_factor`, `specular_strength`, `textures`
✅️完成 · 一份材质（按 USD `UsdPreviewSurface` 输入命名，颜色为线性值）。

```rust
struct GltfPart
```
成员：`name`, `mesh`, `material`
✅️完成 · 一件导入网格：一个三角形 primitive 的几何 + 它的材质下标。

```rust
struct GltfModel
```
成员：`parts`, `materials`
✅️完成 · 一份导入模型：按材质切好的若干件网格 + 材质表。

```rust
GltfModel::triangle_count(&self) -> usize
```
✅️完成 · 三角形总数。

```rust
GltfModel::is_empty(&self) -> bool
```
✅️完成 · 没有任何可画的件。

```rust
load(fs: &dyn FileSystem, path: &str) -> Result<GltfModel, String>
```
✅️完成 · 读一个 glTF 2.0 文件（`.gltf` 或 `.glb`）。  # Errors  读盘失败 / JSON 非法 / 容器损坏 / accessor 越界 / 没有三角形 primitive 时返回原因串。

