# l1_geom23_image API

模块 44 个 / 函数 299 个 / 类型 83 个 / 常量 2 个 / 再导出 2 个；✅️完成 385 条 / ❌️骨架 1 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_image::error`](#l1_geom23_imageerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_image::layout`](#l1_geom23_imagelayout) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_image::mode`](#l1_geom23_imagemode) | 8 | 8 | 0 | 2 | 6 | 0 | 0 |
| [`l1_geom23_image::buffer`](#l1_geom23_imagebuffer) | 33 | 33 | 0 | 3 | 29 | 1 | 0 |
| [`l1_geom23_image::premultiply`](#l1_geom23_imagepremultiply) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_image::transfer`](#l1_geom23_imagetransfer) | 3 | 3 | 0 | 0 | 2 | 0 | 1 |
| [`l1_geom23_image::depth`](#l1_geom23_imagedepth) | 7 | 7 | 0 | 0 | 7 | 0 | 0 |
| [`l1_geom23_image::convert`](#l1_geom23_imageconvert) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l1_geom23_image::lab`](#l1_geom23_imagelab) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_image::profile`](#l1_geom23_imageprofile) | 15 | 15 | 0 | 5 | 10 | 0 | 0 |
| [`l1_geom23_image::transform`](#l1_geom23_imagetransform) | 14 | 14 | 0 | 2 | 12 | 0 | 0 |
| [`l1_geom23_image::tags`](#l1_geom23_imagetags) | 6 | 6 | 0 | 2 | 4 | 0 | 0 |
| [`l1_geom23_image::blend_mode`](#l1_geom23_imageblend_mode) | 9 | 9 | 0 | 2 | 6 | 1 | 0 |
| [`l1_geom23_image::blend_context`](#l1_geom23_imageblend_context) | 6 | 6 | 0 | 2 | 4 | 0 | 0 |
| [`l1_geom23_image::blend`](#l1_geom23_imageblend) | 8 | 8 | 0 | 0 | 8 | 0 | 0 |
| [`l1_geom23_image::effect`](#l1_geom23_imageeffect) | 24 | 24 | 0 | 12 | 11 | 0 | 1 |
| [`l1_geom23_image::style`](#l1_geom23_imagestyle) | 4 | 4 | 0 | 0 | 4 | 0 | 0 |
| [`l1_geom23_image::tone`](#l1_geom23_imagetone) | 11 | 11 | 0 | 3 | 8 | 0 | 0 |
| [`l1_geom23_image::adjust`](#l1_geom23_imageadjust) | 24 | 24 | 0 | 6 | 18 | 0 | 0 |
| [`l1_geom23_image::blur`](#l1_geom23_imageblur) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l1_geom23_image::sharpen`](#l1_geom23_imagesharpen) | 5 | 5 | 0 | 2 | 3 | 0 | 0 |
| [`l1_geom23_image::noise`](#l1_geom23_imagenoise) | 7 | 7 | 0 | 3 | 4 | 0 | 0 |
| [`l1_geom23_image::distort`](#l1_geom23_imagedistort) | 10 | 9 | 1 | 5 | 5 | 0 | 0 |
| [`l1_geom23_image::stylize`](#l1_geom23_imagestylize) | 7 | 7 | 0 | 3 | 4 | 0 | 0 |
| [`l1_geom23_image::morphology`](#l1_geom23_imagemorphology) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_image::filter_graph`](#l1_geom23_imagefilter_graph) | 17 | 17 | 0 | 5 | 12 | 0 | 0 |
| [`l1_geom23_image::kernel`](#l1_geom23_imagekernel) | 11 | 11 | 0 | 2 | 9 | 0 | 0 |
| [`l1_geom23_image::resample`](#l1_geom23_imageresample) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_image::warp`](#l1_geom23_imagewarp) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_image::sampler`](#l1_geom23_imagesampler) | 25 | 25 | 0 | 2 | 23 | 0 | 0 |
| [`l1_geom23_image::texture_sampler`](#l1_geom23_imagetexture_sampler) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_image::mask`](#l1_geom23_imagemask) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_image::composite`](#l1_geom23_imagecomposite) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_image::porter_duff`](#l1_geom23_imageporter_duff) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_image::channel`](#l1_geom23_imagechannel) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_image::alpha`](#l1_geom23_imagealpha) | 4 | 4 | 0 | 0 | 4 | 0 | 0 |
| [`l1_geom23_image::zlib`](#l1_geom23_imagezlib) | 5 | 5 | 0 | 0 | 5 | 0 | 0 |
| [`l1_geom23_image::png`](#l1_geom23_imagepng) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l1_geom23_image::diff`](#l1_geom23_imagediff) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_image::psd`](#l1_geom23_imagepsd) | 10 | 10 | 0 | 2 | 8 | 0 | 0 |
| [`l1_geom23_image::jpeg`](#l1_geom23_imagejpeg) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_image::overlay`](#l1_geom23_imageoverlay) | 13 | 13 | 0 | 2 | 11 | 0 | 0 |
| [`l1_geom23_image::taa`](#l1_geom23_imagetaa) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |
| [`l1_geom23_image::fxaa`](#l1_geom23_imagefxaa) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |

## `l1_geom23_image::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum ImageError
```
成员：`Unsupported`, `ShapeMismatch`, `OutOfBounds`, `BufferTooSmall`, `MissingProfile`
✅️完成 · `geom23_image` 的错误。

```rust
type ImageResult<T> = core::result::Result<T, ImageError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<ImageError> for ContractError` 折叠）。

## `l1_geom23_image::layout`

文件：`src/01_pixel/01_layout.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
enum ChannelLayout
```
成员：`Gray`, `GrayAlpha`, `Rgb`, `Rgba`, `Cmyk`, `Cmyka`, `Lab`, `LabAlpha`
✅️完成 · 一块像素的通道排布。

```rust
ChannelLayout::channels(self) -> u8
```
✅️完成 · 通道总数（含 alpha）。

```rust
ChannelLayout::color_channels(self) -> u8
```
✅️完成 · 颜色通道数（不含 alpha）。

```rust
ChannelLayout::alpha_index(self) -> Option<usize>
```
✅️完成 · alpha 所在下标；无 alpha 返回 `None`。

```rust
ChannelLayout::has_alpha(self) -> bool
```
✅️完成 · 是否带 alpha 通道。

```rust
ChannelLayout::mode(self) -> ColorMode
```
✅️完成 · 对应文档模式；`Bitmap` 按灰度存，所以 `Gray` 归到 `Grayscale`。

## `l1_geom23_image::mode`

文件：`src/01_pixel/02_mode.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 2 / 函数 6 / 常量 0 / 再导出 0）

```rust
enum ColorMode
```
成员：`Bitmap`, `Grayscale`, `Rgb`, `Cmyk`, `Lab`
✅️完成 · 文档颜色模式。

```rust
ColorMode::layout(self, alpha: bool) -> ChannelLayout
```
✅️完成 · 该模式配 `alpha` 时使用的通道布局。

```rust
ColorMode::color_channels(self) -> u8
```
✅️完成 · 颜色通道数（不含 alpha）。

```rust
ColorMode::is_wired(self) -> bool
```
✅️完成 · 本期是否已接通像素运算。五种模式（含 `Lab`，走 [`crate::lab`] 的 D50 互换）都已接通， 保留这个谓词是给调用方「按模式分流」用的稳定入口。

```rust
enum BitDepth
```
成员：`U8`, `U16`, `F32`
✅️完成 · 每个颜色通道的量化位深。

```rust
BitDepth::bytes(self) -> u8
```
✅️完成 · 每通道字节数。

```rust
BitDepth::is_float(self) -> bool
```
✅️完成 · 是否浮点（不量化）。

```rust
BitDepth::quant_max(self) -> f32
```
✅️完成 · 量化上限：`U8` → 255、`U16` → 65535、`F32` → 1.0。

## `l1_geom23_image::buffer`

文件：`src/01_pixel/03_buffer.rs` · 共 33 条（✅️完成 33 / ❌️骨架 0；类型 3 / 函数 29 / 常量 1 / 再导出 0）

```rust
const LINEAR: PixelColor = PixelColor { space: ColorSpace::Linear, premultiplied: false, }
```
✅️完成 · 家族默认的像素色彩描述：线性、非预乘（`00_doc/00_契约.md` §2.3）。

```rust
struct ImageDesc
```
成员：`size`, `layout`, `depth`, `color`
✅️完成 · 一块像素的完整描述。

```rust
ImageDesc::new(size: Extent2D, layout: ChannelLayout, depth: BitDepth) -> Self
```
✅️完成 · 新建：色彩默认 [`LINEAR`]（线性、非预乘）。

```rust
ImageDesc::with_space(mut self, space: ColorSpace) -> Self
```
✅️完成 · 改色彩空间（builder 风格，预乘位保持）。

```rust
ImageDesc::with_premultiplied(mut self, premultiplied: bool) -> Self
```
✅️完成 · 改预乘位（builder 风格；真正乘/除走 [`crate::premultiply`]）。

```rust
ImageDesc::channels(&self) -> u8
```
✅️完成 · 通道总数（含 alpha）。

```rust
ImageDesc::samples(&self) -> usize
```
✅️完成 · 样本总数 `宽 × 高 × 通道数`。

```rust
ImageDesc::stride_bytes(&self) -> u32
```
✅️完成 · 每行字节数（紧排）。

```rust
ImageDesc::to_contract(&self) -> PixelBufferDesc
```
✅️完成 · 转成契约层的 `PixelBufferDesc`（`stride = 0` 表示紧排，§5 `pixel`）。

```rust
struct ImageBuffer
```
✅️完成 · 行主序交错的像素缓冲，`data.len() == 宽 × 高 × 通道数`。  值域 `0..=1`（`BitDepth::F32` 允许越界）；遍历按行连续，Y 向下（§2.6）。

```rust
ImageBuffer::new(desc: ImageDesc) -> Self
```
✅️完成 · 新建全 0 缓冲（黑、alpha = 0）。

```rust
ImageBuffer::filled(desc: ImageDesc, value: f32) -> Self
```
✅️完成 · 新建填充同一个值的缓冲；`value` 越界会被夹到 `0..=1`。

```rust
ImageBuffer::from_pixels(desc: ImageDesc, data: Vec<f32>) -> Result<Self>
```
✅️完成 · 用已有像素构造；长度必须等于 `desc.samples()`。

```rust
ImageBuffer::from_texels(size: Extent2D, channels: u32, texels: &[f32]) -> Result<Self>
```
✅️完成 · 从外部裸 texels 构造（跨层适配入口，协作看板 2026-12-25 裁定 ①）。  只吃「尺寸 + 通道数 + 值」，**不引入**任何输出侧类型（如软光栅的 `ColorTarget`）： 调用方把它的 texels 切片交进来即可，本 crate 不反向依赖上层的缓冲类型。 通道数按 1 / 2 / 3 / 4 映射到 [`ChannelLayout`]，其余（如 5）报 `Unsupported`—— CMYK 的 4 通道与 `Rgba` 同数，故只认 `Rgba` 语义，要 CMYK 请走 [`ImageBuffer::from_pixels`] 自己给描述。  值按位复制、**不做**位深量化与色彩空间假设：描述固定是线性、非预乘、`F32` （`00_doc/00_契约.md` §2.3 家族计算口径）。

```rust
ImageBuffer::from_vec(size: Extent2D, channels: u32, data: Vec<f32>) -> Result<Self>
```
✅️完成 · 同 [`Self::from_texels`]，但直接搬入调用方的 `Vec<f32>`（零拷贝，供上屏缓冲乒乓复用）。

```rust
ImageBuffer::into_data(self) -> Vec<f32>
```
✅️完成 · 取出底层像素 `Vec<f32>`（零拷贝，移到别处再经 [`Self::from_vec`] 换回来）。

```rust
ImageBuffer::desc(&self) -> &ImageDesc
```
✅️完成 · 描述。

```rust
ImageBuffer::desc_mut(&mut self) -> &mut ImageDesc
```
✅️完成 · 描述的可变引用：**只用来改元信息**（色彩空间、预乘位、位深标签）。  改通道布局或尺寸要重排数据，请走 [`crate::convert::convert_mode`] / [`crate::resample::resample`]，不要直接改这里。

```rust
ImageBuffer::size(&self) -> Extent2D
```
✅️完成 · 尺寸。

```rust
ImageBuffer::width(&self) -> u32
```
✅️完成 · 宽。

```rust
ImageBuffer::height(&self) -> u32
```
✅️完成 · 高。

```rust
ImageBuffer::channels(&self) -> u8
```
✅️完成 · 通道数（含 alpha）。

```rust
ImageBuffer::data(&self) -> &[f32]
```
✅️完成 · 全部像素数据。

```rust
ImageBuffer::data_mut(&mut self) -> &mut [f32]
```
✅️完成 · 全部像素数据的可变引用。

```rust
ImageBuffer::pixel(&self, x: u32, y: u32) -> Option<&[f32]>
```
✅️完成 · 取一个像素的通道切片；越界返回 `None`。

```rust
ImageBuffer::pixel_mut(&mut self, x: u32, y: u32) -> Option<&mut [f32]>
```
✅️完成 · 取一个像素的可变通道切片；越界返回 `None`。

```rust
ImageBuffer::row(&self, y: u32) -> Option<&[f32]>
```
✅️完成 · 取一整行（`len == 宽 × 通道数`）；越界返回 `None`。

```rust
ImageBuffer::row_mut(&mut self, y: u32) -> Option<&mut [f32]>
```
✅️完成 · 一行的可变切片。

```rust
ImageBuffer::to_array(&self) -> Array
```
✅️完成 · 转成 `geom23_math` 的 `H × W × C` 数组（f64），供统计 / 线代 / 重采样核使用。

```rust
ImageBuffer::from_array(desc: ImageDesc, array: &Array) -> Result<Self>
```
✅️完成 · 从 `H × W × C` 数组灌回缓冲；形状必须与 `desc` 相符。

```rust
struct ImageInfo
```
成员：`width`, `height`, `mode`, `depth`, `resolution_ppi`, `icc`
✅️完成 · 「一张图」的元信息快照：文档层与 io 侧交换用，不含像素。

```rust
ImageInfo::from_desc(desc: &ImageDesc, resolution_ppi: f32) -> Self
```
✅️完成 · 从缓冲描述推导（ICC 留空，由 io 侧补）。

```rust
copy_region( source: &ImageBuffer, source_origin: [u32; 2], target: &mut ImageBuffer, target_origin: [u32; 2], width: u32, height: u32, ) -> Result<u32>
```
✅️完成 · 原样拷贝一块像素区域（不做缩放 / 混合 / 色彩换算）。  从 `source` 的 `source_origin = [x, y]` 取 `width × height`，写到 `target` 的 `target_origin`；越界部分自动裁掉（以两侧剩余宽高与目标画幅的最小值为准）。 要求两侧通道数一致；返回实际拷贝的像素行数（宽或高裁成 0 时为 0）。  # Errors  两侧通道数不同返回 `Unsupported`（不允许静默错位拷字节）。

## `l1_geom23_image::premultiply`

文件：`src/01_pixel/04_premultiply.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
premultiply(buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 原地预乘：`C *= A`，alpha 通道不动。  无 alpha 的布局是空操作（幂等）；已经预乘过的缓冲重复调用会重复相乘， 所以先看 `desc().color.premultiplied`。

```rust
unpremultiply(buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 原地反预乘：`C /= A`（`A == 0` 时颜色归 0，避免产生 NaN）。

## `l1_geom23_image::transfer`

文件：`src/02_color/01_transfer.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 1）

```rust
pub use geom23_math::transfer::{linear_to_srgb, srgb_to_linear};
```
✅️完成 · sRGB 编码值 → 线性值（转发 `geom23_math::transfer::srgb_to_linear`）。

```rust
to_linear(buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 原地把缓冲迁到线性空间；已经是线性则空操作。  `Auto` 按 sRGB 处理并打上 `Linear` 标签（§2.3 的「缺省 auto → sRGB 并标注」）； `Raw`（遮罩、深度、法线）没有色彩语义，直接拒绝。

```rust
to_srgb(buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 原地把缓冲编码成 sRGB（预览 / 快照用；上屏编码归 render 的 Present）。

## `l1_geom23_image::depth`

文件：`src/02_color/02_depth.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 0 / 函数 7 / 常量 0 / 再导出 0）

```rust
quantize(buf: &ImageBuffer, depth: BitDepth) -> ImageBuffer
```
✅️完成 · 把缓冲量化到目标位深的网格；`F32` 只换标签、不动值。

```rust
encode(buf: &ImageBuffer) -> Result<Vec<u8>>
```
✅️完成 · 按 `desc().depth` 把缓冲编成字节（小端）。

```rust
decode(desc: &ImageDesc, bytes: &[u8]) -> Result<ImageBuffer>
```
✅️完成 · 把字节解成缓冲；长度必须够 `desc.samples() × 每通道字节数`，多了忽略。

```rust
unit_to_u8(v: f32) -> u8
```
✅️完成 · 0..=1 → 8 位。

```rust
unit_to_u16(v: f32) -> u16
```
✅️完成 · 0..=1 → 16 位。

```rust
u8_to_unit(v: u8) -> f32
```
✅️完成 · 8 位 → 0..=1。

```rust
u16_to_unit(v: u16) -> f32
```
✅️完成 · 16 位 → 0..=1。

## `l1_geom23_image::convert`

文件：`src/02_color/03_convert.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct Converter
```
✅️完成 · `ColorConvert` 的实现方：`src → dst` 的登记表，句柄可缓存、可比较。

```rust
Converter::new() -> Self
```
✅️完成 · 空登记表。

```rust
Converter::len(&self) -> usize
```
✅️完成 · 已登记条数。

```rust
Converter::is_empty(&self) -> bool
```
✅️完成 · 是否还没登记过任何转换。

```rust
Converter::lookup(&self, src: PixelColor, dst: PixelColor) -> Option<ConversionId>
```
✅️完成 · 查已登记句柄；没登记返回 `None`。

```rust
convert_color(buf: &mut ImageBuffer, dst: PixelColor) -> Result<()>
```
✅️完成 · 原地把缓冲迁到目标色彩描述：**先空间、后预乘**（预乘只在线性空间做，否则拒绝）。

```rust
convert_mode(src: &ImageBuffer, mode: ColorMode) -> Result<ImageBuffer>
```
✅️完成 · 模式互转，保留 alpha 通道与位深。  `Rgb ↔ Grayscale`：按 Rec.709 线性亮度；`Rgb ↔ Cmyk`：无 ICC 时的解析式后备 （真正印刷口径仍以 [`crate::transform::IccTransform`] 为准）；`Rgb ↔ Lab`：走 [`crate::lab`] 的 D50 互换，存储口径见该模块文档；目标是 `Bitmap` 时按 0.5 阈值二值化。

## `l1_geom23_image::lab`

文件：`src/02_color/04_lab.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
rgb_to_lab(rgb: [f32; 3]) -> [f32; 3]
```
✅️完成 · 线性 RGB → 归一化 Lab（`0..=1` 三通道）。

```rust
lab_to_rgb(lab: [f32; 3]) -> [f32; 3]
```
✅️完成 · 归一化 Lab → 线性 RGB（越界分量夹在 `0..=1`）。

## `l1_geom23_image::profile`

文件：`src/03_icc/01_profile.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 5 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum RenderingIntent
```
成员：`Perceptual`, `RelativeColorimetric`, `Saturation`, `AbsoluteColorimetric`
✅️完成 · 渲染意图，对齐 ICC 的 `renderingIntent` 0..=3（`图像.md` §5.2「四种渲染意图」）。

```rust
RenderingIntent::code(self) -> u32
```
✅️完成 · ICC 头里的编号。

```rust
RenderingIntent::from_code(code: u32) -> Option<Self>
```
✅️完成 · 从编号还原；越界返回 `None`（不猜）。

```rust
enum IccDeviceClass
```
成员：`Input`, `Display`, `Output`, `Link`, `Abstract`, `NamedColor`, `ColorSpace`, `Other`
✅️完成 · ICC 设备类（头偏移 12 的 4 字节签名）。

```rust
IccDeviceClass::from_signature(sig: [u8; 4]) -> Self
```
✅️完成 · 由 4 字节签名判定。

```rust
enum IccColorSpace
```
成员：`Rgb`, `Cmyk`, `Gray`, `Lab`, `Xyz`, `NChannel`, `Other`
✅️完成 · ICC 色彩空间（既用于头的 data colour space，也用于 PCS）。

```rust
IccColorSpace::from_signature(sig: [u8; 4]) -> Self
```
✅️完成 · 由 4 字节签名判定。

```rust
IccColorSpace::signature(self) -> [u8; 4]
```
✅️完成 · 回写签名。

```rust
struct IccHeader
```
成员：`size`, `major`, `minor`, `device_class`, `data_color_space`, `pcs`
✅️完成 · 特性文件头里本层关心的字段。

```rust
struct IccProfile
```
✅️完成 · 一份 ICC 特性文件（不透明字节 + 头解析）。

```rust
IccProfile::from_bytes(bytes: Vec<u8>) -> Result<Self>
```
✅️完成 · 从字节构造：至少 128 字节且偏移 36 处必须是 `acsp`。

```rust
IccProfile::as_bytes(&self) -> &[u8]
```
✅️完成 · 原始字节（io 侧原样写回 PSD / PNG 的 ICC 块）。

```rust
IccProfile::len(&self) -> usize
```
✅️完成 · 字节数。

```rust
IccProfile::is_empty(&self) -> bool
```
✅️完成 · 是否空（构造时已挡住，留着让 clippy 与调用方都安心）。

```rust
IccProfile::header(&self) -> Result<IccHeader>
```
✅️完成 · 解析头。

## `l1_geom23_image::transform`

文件：`src/03_icc/02_transform.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 2 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct IccTransform
```
✅️完成 · 一次已登记的 ICC 变换。

```rust
IccTransform::new( id: ConversionId, source: IccProfile, destination: IccProfile, intent: RenderingIntent, ) -> Self
```
✅️完成 · 直接构造；一般不手写，走 [`IccManager::register`] 让句柄连续。

```rust
IccTransform::id(&self) -> ConversionId
```
✅️完成 · 变换句柄。

```rust
IccTransform::source(&self) -> &IccProfile
```
✅️完成 · 源特性文件。

```rust
IccTransform::destination(&self) -> &IccProfile
```
✅️完成 · 目标特性文件。

```rust
IccTransform::intent(&self) -> RenderingIntent
```
✅️完成 · 渲染意图。

```rust
IccTransform::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 把缓冲从源特性文件搬到目标特性文件。  只接受 `Rgb` / `Rgba` 缓冲（矩阵 / TRC 型特性文件）；值按**设备值**解释， 出栈后仍是设备值，色彩描述被改成「已在目标空间」。

```rust
IccTransform::profiles(&self) -> Result<(MatrixTrcProfile, MatrixTrcProfile)>
```
✅️完成 · 源 / 目标的矩阵曲线版解析结果（给调用方做缓存或诊断用）。

```rust
struct IccManager
```
✅️完成 · 变换登记表：按 `(源, 目标, 意图)` 去重，句柄从 1 开始递增。

```rust
IccManager::new() -> Self
```
✅️完成 · 空登记表。

```rust
IccManager::register( &mut self, source: IccProfile, destination: IccProfile, intent: RenderingIntent, ) -> ConversionId
```
✅️完成 · 登记一次变换；同一组参数返回同一个句柄。

```rust
IccManager::get(&self, id: ConversionId) -> Option<&IccTransform>
```
✅️完成 · 按句柄取变换。

```rust
IccManager::len(&self) -> usize
```
✅️完成 · 已登记条数。

```rust
IccManager::is_empty(&self) -> bool
```
✅️完成 · 是否还没登记过。

## `l1_geom23_image::tags`

文件：`src/03_icc/03_tags.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct MatrixTrcProfile
```
成员：`matrix`, `curves`, `white`, `data_space`
✅️完成 · 一份特性文件里本模块要用的标签。

```rust
enum ToneCurve
```
成员：`Identity`, `Gamma`, `Parametric`, `Table`
✅️完成 · 色调曲线：恒等、纯 gamma、参数式、表格四种形态统一成一个求值入口。

```rust
ToneCurve::eval(&self, t: f64) -> f64
```
✅️完成 · 求值：输入 `0..=1`（越界夹住），输出 `0..=1`（para 类型允许略越界的会夹住）。

```rust
read_matrix_trc(profile: &IccProfile) -> Result<MatrixTrcProfile>
```
✅️完成 · 解析一份特性文件的矩阵 / TRC 标签。

```rust
MatrixTrcProfile::to_pcs(&self, device: [f64; 3]) -> [f64; 3]
```
✅️完成 · 设备值 → PCS（XYZ，D50）。

```rust
MatrixTrcProfile::from_pcs(&self, xyz: [f64; 3]) -> Result<[f64; 3]>
```
✅️完成 · PCS（XYZ，D50）→ 设备值（矩阵求逆 + 曲线反解）。

## `l1_geom23_image::blend_mode`

文件：`src/04_blend/01_mode.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 6 / 常量 1 / 再导出 0）

```rust
enum BlendGroup
```
成员：`Normal`, `Darken`, `Lighten`, `Contrast`, `Comparative`, `Component`
✅️完成 · 混合模式分组，对齐 Photoshop 菜单里的分隔线。

```rust
enum PixelBlendMode
```
成员：`Normal`, `Dissolve`, `Darken`, `Multiply`, `ColorBurn`, `LinearBurn`, `DarkerColor`, `Lighten`, `Screen`, `ColorDodge`, `LinearDodgeAdd`, `LighterColor`, `Overlay`, `SoftLight`, `HardLight`, `VividLight`, `LinearLight`, `PinLight`, `HardMix`, `Difference`, `Exclusion`, `Subtract`, `Divide`, `Hue`, `Saturation`, `Color`, `Luminosity`
✅️完成 · 27 种混合模式。

```rust
const ALL: [Self; 27] = …
```
✅️完成 · 全部 27 种，顺序与 `图像.md` §6 的分组一致。

```rust
PixelBlendMode::group(self) -> BlendGroup
```
✅️完成 · 分组。

```rust
PixelBlendMode::is_non_separable(self) -> bool
```
✅️完成 · 是否非分离模式（要看三个通道的亮度 / 饱和度，不能逐通道独立算）。

```rust
PixelBlendMode::tag(self) -> &'static str
```
✅️完成 · 契约层用的稳定名字（跨 crate 只交换名字，不交换枚举）。

```rust
PixelBlendMode::from_tag(tag: &str) -> Option<Self>
```
✅️完成 · 从名字还原；未知名字返回 `None`（不猜）。

```rust
PixelBlendMode::to_contract(self) -> ContractBlendMode
```
✅️完成 · 转成契约层的 `layer::PixelBlendMode`（`LayerStyle.blend` 用）。

```rust
PixelBlendMode::from_contract(mode: ContractBlendMode) -> Option<Self>
```
✅️完成 · 从契约层还原；未知名字返回 `None`。

## `l1_geom23_image::blend_context`

文件：`src/04_blend/02_context.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum BlendScope
```
成员：`PassThrough`, `Isolated`
✅️完成 · 组合范围：图层组是隔离出自己的板子再合成，还是直接穿透到下层板子。  `PassThrough` 需要 [`crate::composite`] 先把下层展平当作 backdrop 传进来； [`crate::blend::blend`] 只实现隔离语义（backdrop = 目标缓冲当前内容）。

```rust
struct BlendContext
```
成员：`opacity`, `fill_opacity`, `blend`, `scope`, `seed`
✅️完成 · 一次混合的参数：不透明度 × 填充不透明度 × 模式。

```rust
BlendContext::normal() -> Self
```
✅️完成 · 正常模式、全不透明、隔离。

```rust
BlendContext::isolated(opacity: f32, blend: PixelBlendMode) -> Self
```
✅️完成 · 隔离组内、指定不透明度与模式。

```rust
BlendContext::with_seed(mut self, seed: u64) -> Self
```
✅️完成 · 换一个随机种子（builder 风格），只影响 `Dissolve`。

```rust
BlendContext::effective_opacity(&self) -> f32
```
✅️完成 · 实际生效的源不透明度 = `opacity × fill_opacity`，夹到 `0..=1`（PSD 口径）。

## `l1_geom23_image::blend`

文件：`src/04_blend/03_blend.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 8 / 常量 0 / 再导出 0）

```rust
blend(dst: &mut ImageBuffer, src: &ImageBuffer, ctx: &BlendContext) -> Result<()>
```
✅️完成 · 缓冲级混合：`src` 按 `ctx` 混到 `dst` 上（`dst` 当前内容即 backdrop）。  前置条件（不满足一律显式报错，不静默降级）： - 尺寸与通道布局一致； - 布局是 `Gray / GrayAlpha / Rgb / Rgba / Cmyk / Cmyka / Lab / LabAlpha`： CMYK / Lab 先经 [`read_rgb`] / [`write_rgb`] 与线性 RGB 互换（混合公式统一在 RGB 上算， 算完写回原布局，所以印刷与 Lab 文档也能直接用）； - 两侧都在**线性**空间（先经 [`crate::convert::convert_color`] 迁过来）； - `Dissolve` 按 `ctx.seed` 的确定性随机源逐像素量化 alpha。

```rust
blend_rect( dst: &mut ImageBuffer, src: &ImageBuffer, ctx: &BlendContext, rect: PixelRect, ) -> Result<()>
```
✅️完成 · 缓冲级混合的区域版：只把 `rect` 覆盖的像素混到 `dst` 上，区域外原样不动。  语义、校验与 [`blend`] 完全一致（`blend` 就是整幅区域的 [`blend_rect`]）；多出来的只是 「只算这块像素」——隔离组整层里常常只有一小块有内容，按包围盒混合能省掉全幅的读写。 `rect` 按像素格解释（`x` / `y` 是列号 / 行号，`width` / `height` 是列数 / 行数）， 越出缓冲的部分自动裁掉；裁完为空直接返回成功。  `Dissolve` 的确定性随机源按「区域内的像素、行优先」逐个推进，所以只混某块区域的 结果只由这块区域决定，与整幅混合后再裁出来不是同一串随机数。

```rust
blend_pixel( mode: PixelBlendMode, backdrop: [f32; 3], source: [f32; 3], backdrop_alpha: f32, source_alpha: f32, ) -> [f32; 3]
```
✅️完成 · 单个像素的混合结果（非预乘线性值），不含 alpha 输出。

```rust
over_pixel(dst: &mut ImageBuffer, x: u32, y: u32, color: [f32; 3], alpha: f32) -> bool
```
✅️完成 · 单像素「源压目标」（Normal、非预乘、线性）：把 `color`（RGB 线性）按 `alpha` 覆盖度原地叠进 `dst` 的 `(x, y)`。  写法与 [`blend_pixel`] 的 `Normal` 档同义，差别是直接把 alpha 一起按非预乘源压目标写回缓冲： `A = α + A_dst·(1−α)`，`C = (C_src·α + C_dst·A_dst·(1−α)) / A`。 越界、`alpha <= 0`、非 4 通道或非有限值时不做任何修改并返回 `false`；写回返回 `true`。

```rust
fill_rect_px( dst: &mut ImageBuffer, x0: f64, y0: f64, x1: f64, y1: f64, color: [f32; 3], alpha: f32, )
```
✅️完成 · 以 `color`（线性 RGB）按 `alpha` 实心填充浮点像素矩形 `[x0, x1) × [y0, y1)`。  像素覆盖率按矩形与像素格 `[x, x+1) × [y, y+1)` 的重叠面积算（连续边缘抗锯齿，不再 floor/ceil 到整像素硬边）；越界像素夹到画幅内，逐像素走 [`over_pixel`]。 参数非有限、`alpha <= 0` 或矩形为空时不动缓冲。用于选中框、把手方块、屏幕叠加层等小面积落笔。

```rust
stroke_line_px( dst: &mut ImageBuffer, a: [f64; 2], b: [f64; 2], color: [f32; 3], thickness: f64, )
```
✅️完成 · 线段像素笔刷：按线段到像素中心的距离做解析覆盖率（半宽 `thickness / 2`，至少 0.5px）， 颜色线性 RGB、`over_pixel` 混色。连续抗锯齿，不会出现阶梯状锯齿；参数非有限时不动缓冲。

```rust
fill_rect_opaque_integer( dst: &mut ImageBuffer, x0: f64, y0: f64, x1: f64, y1: f64, color: [f32; 3], alpha: f32, ) -> bool
```
✅️完成 · 不透明整数像素矩形的覆盖写快路。  仅当 `dst` 是四通道 RGBA、`alpha == 1.0` 且 `[x0, x1] × [y0, y1]` 都落在整数像素边界时生效： 直接把目标区域覆盖成 `[r, g, b, 1]`，返回 `true`；任一条件不满足返回 `false`， 由调用方回落到 [`fill_rect_px`] 的解析面积混合（保留亚像素抗锯齿与半透明）。

```rust
blit_premultiplied_rgba( dst: &mut ImageBuffer, x0: u32, y0: u32, width: u32, height: u32, source: &[f32], ) -> bool
```
✅️完成 · 把预乘 RGBA 像素块按 `dst = src + dst · (1 − α)` 叠到不透明目标矩形 `[x0, x0+w) × [y0, y0+h)`。  `source` 是紧排行主序的 `width × height × 4` 预乘像素（`rgb` 已乘过 alpha），目标 alpha 保持原值； `α <= 0` 的像素跳过。目标不是 RGBA、源切片长度不足或矩形为空时返回 `false`（不动缓冲）， 正常叠完返回 `true`。越出目标画幅的部分自动裁掉。

## `l1_geom23_image::effect`

文件：`src/05_style/01_effect.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 12 / 函数 11 / 常量 0 / 再导出 1）

```rust
pub use geom23_math::color::GradientStop;
```
✅️完成 · 渐变的一个色标（唯一类型在 `geom23_math::color::GradientStop`，本层只再导出）。

```rust
gradient_at(stops: &[GradientStop], t: f32) -> Color4
```
✅️完成 · 按位置 `t`（0..=1）在一串色标上求值（公式唯一真值在 `geom23_math::color::sample_gradient`）。  图层样式的渐变叠加（[`GradientOverlay`]）与调整层的渐变映射 （[`crate::adjust::GradientMap`]）共用这一份求值；空色标返回透明黑，单色标返回该色。

```rust
struct DropShadow
```
成员：`color`, `opacity`, `angle_deg`, `distance`, `size`, `spread`, `blend`, `knockout`
✅️完成 · 投影。

```rust
DropShadow::new() -> Self
```
✅️完成 · Photoshop 缺省：75% 黑、120°、5px。

```rust
struct InnerShadow
```
成员：`color`, `opacity`, `angle_deg`, `distance`, `size`, `blend`
✅️完成 · 内阴影。

```rust
InnerShadow::new() -> Self
```
✅️完成 · Photoshop 缺省。

```rust
struct Glow
```
成员：`color`, `opacity`, `size`, `spread`, `blend`
✅️完成 · 发光（外发光与内发光共用一套参数，靠 [`LayerEffect`] 的变体区分内外）。

```rust
Glow::new() -> Self
```
✅️完成 · Photoshop 缺省：黄色、滤色。

```rust
enum BevelStyle
```
成员：`Inner`, `Outer`, `Emboss`, `PillowEmboss`, `StrokeEmboss`
✅️完成 · 斜面的样式。

```rust
struct Bevel
```
成员：`style`, `depth`, `size`, `soften`, `angle_deg`, `altitude_deg`, `highlight`, `shadow`, `opacity`
✅️完成 · 斜面和浮雕。

```rust
Bevel::new() -> Self
```
✅️完成 · Photoshop 缺省：内斜面、120°/30°。

```rust
struct Satin
```
成员：`color`, `opacity`, `angle_deg`, `distance`, `size`, `invert`, `blend`
✅️完成 · 光泽。

```rust
Satin::new() -> Self
```
✅️完成 · Photoshop 缺省。

```rust
struct ColorOverlay
```
成员：`color`, `opacity`, `blend`
✅️完成 · 颜色叠加。

```rust
ColorOverlay::new() -> Self
```
✅️完成 · Photoshop 缺省：红色、正常。

```rust
struct GradientOverlay
```
成员：`stops`, `angle_deg`, `scale`, `opacity`, `blend`
✅️完成 · 渐变叠加。

```rust
GradientOverlay::new() -> Self
```
✅️完成 · 黑白渐变、正常模式。

```rust
enum StrokePosition
```
成员：`Outside`, `Inside`, `Center`
✅️完成 · 描边位置。

```rust
struct Stroke
```
成员：`size`, `position`, `color`, `opacity`, `blend`
✅️完成 · 描边。

```rust
Stroke::new() -> Self
```
✅️完成 · Photoshop 缺省：3px 外部红描边。

```rust
struct PatternOverlay
```
成员：`opacity`, `scale`, `angle_deg`, `blend`
✅️完成 · 图案叠加（图案源由 asset 侧给，本层只存参数）。

```rust
PatternOverlay::new() -> Self
```
✅️完成 · Photoshop 缺省。

```rust
enum LayerEffect
```
成员：`DropShadow`, `InnerShadow`, `OuterGlow`, `InnerGlow`, `Bevel`, `Satin`, `ColorOverlay`, `GradientOverlay`, `PatternOverlay`, `Stroke`
✅️完成 · 一条图层样式；顺序即叠加顺序（Photoshop 面板里从下往上）。

```rust
LayerEffect::tag(&self) -> &'static str
```
✅️完成 · 稳定名字（诊断、样式清单、PSD 映射都用它）。

## `l1_geom23_image::style`

文件：`src/05_style/02_apply.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 4 / 常量 0 / 再导出 0）

```rust
apply_effects(buf: &mut ImageBuffer, effects: &[LayerEffect]) -> Result<()>
```
✅️完成 · 按顺序套用图层样式（列表顺序即叠加顺序，Photoshop 面板从下往上）。  没有图案像素，所以 `PatternOverlay` 会报错；需要它就走 [`apply_effects_with_pattern`]。

```rust
apply_effects_with_pattern( buf: &mut ImageBuffer, effects: &[LayerEffect], pattern: Option<&ImageBuffer>, ) -> Result<()>
```
✅️完成 · 按顺序套用图层样式，图案叠加用给定的图案像素（调用方从 asset 铺好、可平铺）。

```rust
is_supported(_effect: &LayerEffect) -> bool
```
✅️完成 · 供调用方自查：某个效果是否只靠本层就能画（十种全部可以；图案叠加要外部图案像素）。

```rust
style_space() -> AffineTransform
```
✅️完成 · 图层世界里这份样式的等效仿射（目前所有效果都在像素空间，一律单位阵）。  保留这个签名是给 layers 侧做「样式跟随图层缩放」时用的占位：PS 的样式不随图层变换， 所以恒为单位阵，不是没实现。

## `l1_geom23_image::tone`

文件：`src/06_adjust/01_tone.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 3 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct CurvePoint
```
成员：`input`, `output`
✅️完成 · 曲线上的一个控制点。

```rust
CurvePoint::new(input: f32, output: f32) -> Self
```
✅️完成 · 新建控制点。

```rust
struct ToneCurve
```
✅️完成 · 输入 → 输出的分段线性映射。

```rust
ToneCurve::identity() -> Self
```
✅️完成 · 恒等曲线（两点：`0→0`、`1→1`）。

```rust
ToneCurve::from_points(points: Vec<CurvePoint>) -> Result<Self>
```
✅️完成 · 从控制点构造：至少两点、`input` 严格递增且落在 `0..=1`。

```rust
ToneCurve::points(&self) -> &[CurvePoint]
```
✅️完成 · 控制点（给 UI 画曲线用）。

```rust
ToneCurve::evaluate(&self, x: f32) -> f32
```
✅️完成 · 求值：段内线性插值，两端夹住。

```rust
ToneCurve::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲。

```rust
struct Levels
```
成员：`in_black`, `in_white`, `gamma`, `out_black`, `out_white`
✅️完成 · 色阶。

```rust
Levels::new() -> Self
```
✅️完成 · 恒等色阶。

```rust
Levels::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲。

## `l1_geom23_image::adjust`

文件：`src/06_adjust/02_color_adjust.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 6 / 函数 18 / 常量 0 / 再导出 0）

```rust
struct HslAdjust
```
成员：`hue_deg`, `saturation`, `lightness`
✅️完成 · 色相 / 饱和度 / 明度。

```rust
HslAdjust::new() -> Self
```
✅️完成 · 恒等。

```rust
HslAdjust::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲（逐像素转 HSL → 调整 → 回 RGB）。

```rust
struct Threshold
```
成员：`level`
✅️完成 · 阈值：亮度达到 `level` 的像素变白，否则变黑。

```rust
Threshold::new() -> Self
```
✅️完成 · Photoshop 缺省 0.5。

```rust
Threshold::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲；alpha 不动。

```rust
struct ColorBalance
```
成员：`shadows`, `midtones`, `highlights`, `preserve_luminosity`
✅️完成 · 色彩平衡（阴影 / 中间调 / 高光三段，每段 RGB 三轴偏移 `-1..=1`）。

```rust
ColorBalance::new() -> Self
```
✅️完成 · 恒等。

```rust
ColorBalance::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲。  三段权重（`l` 为 Rec.709 线性亮度）：阴影 `(1-l)²`、中间调 `1-|2l-1|`（三角峰在 0.5）、 高光 `l²`；每段的三轴偏移按 `±0.5` 的幅度加到通道上（滑杆满格相当于半档通道偏移， 与 PS 的手感一致）。`preserve_luminosity` 为真时，调整后按原亮度等比回调。

```rust
struct BlackWhite
```
成员：`red`, `yellow`, `green`, `cyan`, `blue`, `magenta`
✅️完成 · 黑白（六个通道的混合权重）。

```rust
BlackWhite::new() -> Self
```
✅️完成 · Photoshop 缺省权重。

```rust
BlackWhite::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲。  六轴按「像素色在色环上的位置」加权，映射到灰度（PS 的六个滑杆语义）： 把 RGB 拆成 `min·(1,1,1) + (mid−min)·(次级色) + (max−mid)·(主色)`， 灰度只取各段的权重——纯红用「红」滑杆、纯黄用「黄」滑杆、中性灰恒等于自身值。 缺省权重（40/60/40/60/20/80）下：纯红 → 0.4、纯黄 → 0.6、50% 灰 → 50%。

```rust
BlackWhite::gray_of(&self, rgb: [f32; 3]) -> f32
```
✅️完成 · 一个 RGB 像素按六轴权重得到的灰度。

```rust
struct GradientMap
```
成员：`stops`
✅️完成 · 渐变映射。

```rust
GradientMap::new() -> Self
```
✅️完成 · 黑白映射。

```rust
GradientMap::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲：按 Rec.709 线性亮度在色标上取色。  色标求值与图层样式的渐变叠加共用 [`crate::effect::gradient_at`]（`图像.md` §10-12）， alpha 通道不动。

```rust
struct ColorMatrix
```
成员：`values`
✅️完成 · 颜色矩阵（SVG `feColorMatrix` 的同一套：4 行 × 5 列，行主序，第 5 列是偏移）。  与 [`HslAdjust`] 的分工：色相饱和度按可感知的 HSL 走（PS 行为），颜色矩阵按 **线性 RGB 上的仿射变换**走（W3C Filter Effects 1 §10.10 的定义），两者不互相替代。 矩阵作用在**非预乘**通道上，`A'` 由第四行给出（可以「亮度转 alpha」）。

```rust
ColorMatrix::new(values: [f32; 20]) -> Result<Self>
```
✅️完成 · 直接给 20 个数（行主序）。非有限数会被拒绝。

```rust
ColorMatrix::identity() -> Self
```
✅️完成 · 恒等。

```rust
ColorMatrix::saturate(s: f32) -> Self
```
✅️完成 · 饱和度（W3C `type="saturate"` 的公式，`s = 0` 变灰、`s = 1` 不变）。

```rust
ColorMatrix::hue_rotate(degrees: f32) -> Self
```
✅️完成 · 色相旋转（W3C `type="hueRotate"` 的公式，角度制）。

```rust
ColorMatrix::luminance_to_alpha() -> Self
```
✅️完成 · 亮度转 alpha（W3C `type="luminanceToAlpha"`：RGB 全 0，A = 亮度）。

```rust
ColorMatrix::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用整块缓冲：逐像素 `M · (r, g, b, a, 1)`，结果不夹（`BitDepth::F32` 允许越界）。

```rust
apply_color_matrix(buf: &mut ImageBuffer, matrix: &[f32; 20]) -> Result<()>
```
✅️完成 · 直接按 20 元矩阵作用（[`ColorMatrix::apply`] 的底层；`graph` 的滤镜图共用这一份）。

## `l1_geom23_image::blur`

文件：`src/07_filter/01_blur.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct GaussianBlur
```
成员：`radius`, `sigma`
✅️完成 · 高斯模糊。

```rust
GaussianBlur::new(radius: f32) -> Self
```
✅️完成 · 按半径构造，`sigma = radius / 3`。

```rust
GaussianBlur::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用（含 alpha 通道一起模糊，图层边缘才会有柔化）。

```rust
gaussian_blur_sigma(buf: &mut ImageBuffer, sigma_x: f32, sigma_y: f32) -> Result<()>
```
✅️完成 · 各向异性高斯：两轴标准差可不同（SVG `feGaussianBlur stdDeviation="σx σy"` 的直译）。  与 [`GaussianBlur::apply`] 是同一套一维核与卷积，只是两趟用各自的核； `σ <= 0` 的轴按另一轴的值兜底（SVG 的规则：单值时两轴相同）。

```rust
struct MotionBlur
```
成员：`distance`, `angle_deg`
✅️完成 · 动感模糊。

```rust
MotionBlur::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：沿 `angle_deg` 方向按 `distance` 取 `2·ceil(distance)+1` 个样本平均。  角度口径与图层样式一致：0° 向右、90° 向下（Y 向下）。采样走 [`crate::resample::remap`] 的双线性核，越界留透明后按有效权重归一。

```rust
enum RadialMethod
```
成员：`Zoom`, `Spin`
✅️完成 · 径向模糊的方式。

```rust
struct RadialBlur
```
成员：`amount`, `method`, `center`
✅️完成 · 径向模糊。

```rust
RadialBlur::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：以 `center` 为中心，`Zoom` 沿半径取若干档缩放样本，`Spin` 沿角度取若干档旋转样本。  采样走 [`bilinear_read`]，档数按 `amount` 放大（强度越大越糊），并在有效样本上归一。

## `l1_geom23_image::sharpen`

文件：`src/07_filter/02_sharpen.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct UnsharpMask
```
成员：`radius`, `amount`, `threshold`
✅️完成 · 非锐化蒙版（USM）。

```rust
UnsharpMask::new() -> Self
```
✅️完成 · Photoshop 缺省：1px / 100% / 0。

```rust
UnsharpMask::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用。

```rust
struct SmartSharpen
```
成员：`radius`, `amount_percent`, `reduce_noise`, `fade_amount`
✅️完成 · 智能锐化。

```rust
SmartSharpen::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：USM 的加强版——差值先按 `reduce_noise` 做软阈值收缩（压掉小差值 = 噪点）， 再按 `fade_amount` 限制过冲（把白边 / 黑边押回一个比例），最后按 `amount_percent` 加回。

## `l1_geom23_image::noise`

文件：`src/07_filter/03_noise.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 3 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct AddNoise
```
成员：`amount`, `gaussian`, `monochromatic`, `seed`
✅️完成 · 添加杂色。

```rust
AddNoise::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：逐像素加噪（同 seed 同结果）。

```rust
struct Median
```
成员：`radius`
✅️完成 · 中间值（中位数）。

```rust
Median::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：窗口内逐通道取中位数。

```rust
struct DustScratches
```
成员：`radius`, `threshold`
✅️完成 · 蒙尘与划痕。

```rust
DustScratches::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：只把「偏离窗口中位数超过阈值」的像素换成中位数（保留正常细节）。

```rust
noise_scaled_by_alpha(noise: &AddNoise, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 灰度板按 `layer` 的 alpha 一起处理（杂色不该染到透明像素上时由调用方先剔除）。  保留这个入口是给 layers 侧「只对不透明区域加噪」用的薄封装：它不改 alpha， 只按 alpha 缩放噪声幅度。

## `l1_geom23_image::distort`

文件：`src/07_filter/04_distort.rs` · 共 10 条（✅️完成 9 / ❌️骨架 1；类型 5 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct LensDistortion
```
成员：`amount`, `center`
✅️完成 · 镜头校正（桶形 / 枕形）。

```rust
LensDistortion::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：径向映射 `r' = r · (1 + amount · r²)`（`r` 按半高归一）。  `amount > 0` 从更外圈取源像素，画面边缘向内收（枕形的逆）；`amount < 0` 反过来（桶形）。

```rust
enum PolarMode
```
成员：`RectToPolar`, `PolarToRect`
✅️完成 · 极坐标方向。

```rust
struct PolarCoordinates
```
成员：`mode`
✅️完成 · 极坐标变换。

```rust
PolarCoordinates::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：`RectToPolar` 把 x 轴当角度、y 轴当半径（上边 = 圆心）； `PolarToRect` 是它的逆映射（左上角 = 圆心、向右角度增大、向下半径增大）。

```rust
struct Spherize
```
成员：`amount`, `mode`
✅️完成 · 球面化。

```rust
Spherize::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：圆盘内按 `factor = 1 + amount · (1 - (r/R)²)` 径向缩放（`>0` 中心鼓起）。  `mode` 控制是否只在一个方向生效；圆盘外原样返回，避免整幅图被拖软。

```rust
struct Displace
```
成员：`scale_x`, `scale_y`
✅️完成 · 置换（按置换图的 R / G 通道偏移采样坐标）。

```rust
Displace::apply(&self, _buf: &mut ImageBuffer) -> Result<()>
```
❌️骨架 · 应用：没有置换图时显式报错（置换图归 asset，见 `图像.md` §4）， 实现体是 [`Self::apply_with_map`]。

```rust
Displace::apply_with_map(&self, buf: &mut ImageBuffer, map: &ImageBuffer) -> Result<()>
```
✅️完成 · 应用：`(R - 0.5) · scale_x` / `(G - 0.5) · scale_y` 作为源偏移。  置换图可以比目标小，采样时按归一化坐标放大到目标尺寸（PS 的「伸展以适合」口径）； 只吃单通道时 R = G = 该通道。

## `l1_geom23_image::stylize`

文件：`src/07_filter/05_stylize.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 3 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Emboss
```
成员：`angle_deg`, `height`, `amount`
✅️完成 · 浮雕效果。

```rust
Emboss::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：`0.5 + amount · (沿光线方向的灰度差分)`，逐通道等比保留色相。

```rust
struct FindEdges
```
成员：`amount`
✅️完成 · 查找边缘。

```rust
FindEdges::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：`1 - amount · |∇luma|`（Sobel 幅值，白底黑边）。

```rust
struct OilPaint
```
成员：`brush_size`, `angle_deg`, `shine`
✅️完成 · 油画。

```rust
OilPaint::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 应用：邻域亮度分桶取最满桶的均值 + 沿光向的高光。

```rust
pre_blur(buf: &mut ImageBuffer, radius: f32) -> Result<()>
```
✅️完成 · 预留：重滤镜前置降噪（PS 的「浮雕」在高强度下会先轻微模糊）。  现在三个滤镜都直接吃原图（保持可预测），这个入口给后续「高 radius 先模糊」用。

## `l1_geom23_image::morphology`

文件：`src/07_filter/06_morphology.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
dilate(mask: &ImageBuffer, radius: f32) -> Result<ImageBuffer>
```
✅️完成 · 膨胀：窗口内取最大值（蒙版变胖）。

```rust
erode(mask: &ImageBuffer, radius: f32) -> Result<ImageBuffer>
```
✅️完成 · 腐蚀：窗口内取最小值（蒙版变瘦）。

## `l1_geom23_image::filter_graph`

文件：`src/07_filter/07_graph.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 5 / 函数 12 / 常量 0 / 再导出 0）

```rust
enum ColorMatrixKind
```
成员：`Matrix`, `Saturate`, `HueRotate`, `LuminanceToAlpha`
✅️完成 · 颜色的仿射变换预设（与 SVG `feColorMatrix type` 一一对应）。

```rust
ColorMatrixKind::to_matrix(self) -> [f32; 20]
```
✅️完成 · 展开成 4×5 矩阵（公式照 W3C Filter Effects 1 §10.10）。

```rust
enum FilterPrimitive
```
成员：`GaussianBlur`, `ColorMatrix`, `Blend`, `Offset`, `Flood`, `Composite`, `Merge`
✅️完成 · 图中的一个原语。

```rust
enum FilterInput
```
成员：`Source`, `Previous`, `Step`
✅️完成 · 一路输入。

```rust
struct FilterStep
```
成员：`primitive`, `input`, `backdrop`
✅️完成 · 一个图步骤：原语 + 主输入 + 可选第二输入。

```rust
FilterStep::new(primitive: FilterPrimitive) -> Self
```
✅️完成 · 建一步：输入默认是上一步，无第二输入。

```rust
FilterStep::with_input(mut self, input: FilterInput) -> Self
```
✅️完成 · 改主输入。

```rust
FilterStep::with_backdrop(mut self, input: FilterInput) -> Self
```
✅️完成 · 改第二输入。

```rust
struct FilterGraph
```
✅️完成 · 滤镜图：一串步骤，执行到哪一步就取哪一步的结果。

```rust
FilterGraph::new() -> Self
```
✅️完成 · 空图（`run` 原样返回源）。

```rust
FilterGraph::push(&mut self, primitive: FilterPrimitive) -> &mut Self
```
✅️完成 · 追加一步（链式风格）：输入是上一步。

```rust
FilterGraph::push_step(&mut self, step: FilterStep) -> &mut Self
```
✅️完成 · 追加一整步（要指定输入或第二输入时用）。

```rust
FilterGraph::len(&self) -> usize
```
✅️完成 · 步骤数。

```rust
FilterGraph::is_empty(&self) -> bool
```
✅️完成 · 是否空图。

```rust
FilterGraph::steps(&self) -> &[FilterStep]
```
✅️完成 · 步骤只读视图。

```rust
FilterGraph::run(&self, source: &ImageBuffer) -> Result<ImageBuffer>
```
✅️完成 · 执行整张图，返回最后一步的位图（空图返回源的副本）。  每步都检查输入下标合法与尺寸/布局一致：图写错是**调用方的错**，一律 `Unsupported` 报出来，不静默取源。

```rust
FilterGraph::run_until(&self, source: &ImageBuffer, index: usize) -> Result<ImageBuffer>
```
✅️完成 · 执行到第 `index` 步（含）的中间结果——给调用方逐段检查用。

## `l1_geom23_image::kernel`

文件：`src/08_resample/01_kernel.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 2 / 函数 9 / 常量 0 / 再导出 0）

```rust
enum ResampleMethod
```
成员：`NearestNeighbor`, `Bilinear`, `Bicubic`, `BicubicSmoother`, `BicubicSharper`, `Lanczos`
✅️完成 · 重采样核（`图像.md` §7）。  六种方法全部给出一维核 `k(x)` 与支撑半径；缩小时核按缩放比展宽（`图像.md` §7 「缩小时核半径随比例放大，避免走样」），展开在 [`crate::resample`] 里做。  # 口径  - 双三次用 **Keys 三次卷积**（参数 `a` 决定锐度）：`a = -0.5` 是常见标准， 越接近 `-1` 越锐、越接近 `0` 越平滑。Photoshop 的「两次立方（较平滑 / 较锐利）」是 自家曲线，本层按同一方向取 `a = -0.25 / -0.75` 近似，**不是 PS 的逐位复刻**； - Lanczos 取 `a = 3`（`sinc(x) · sinc(x / 3)`）。 缩放 / 变换的重采样方法，命名照抄 Photoshop「图像大小」的下拉框。

```rust
ResampleMethod::tag(self) -> &'static str
```
✅️完成 · 稳定名字（配置、日志、PSD 映射用）。

```rust
ResampleMethod::from_tag(tag: &str) -> Option<Self>
```
✅️完成 · 从名字还原。

```rust
ResampleMethod::support(self) -> f32
```
✅️完成 · 核支撑半径（`k(x) == 0` 的边界，以输入像素为单位）。

```rust
ResampleMethod::cubic_a(self) -> Option<f32>
```
✅️完成 · 双三次的 Keys 参数 `a`；非双三次返回 `None`。

```rust
ResampleMethod::weight(self, x: f32) -> f32
```
✅️完成 · 一维核函数 `k(x)`（未归一化；缩放时由调用方按权重和归一）。

```rust
ResampleMethod::is_wired(self) -> bool
```
✅️完成 · 本期是否已接通（六种全通）。

```rust
enum EdgeWrap
```
成员：`Clamp`, `Repeat`, `Mirror`
✅️完成 · 采样越界时的边缘策略（Photoshop「边缘」下拉的三种，`图像.md` §7 相邻口径）。  重采样与图案铺贴共用一套：重采样历来是「边缘像素延伸」（[`EdgeWrap::Clamp`]）， 图案铺贴默认「重复」（[`EdgeWrap::Repeat`]）。

```rust
EdgeWrap::tag(self) -> &'static str
```
✅️完成 · 稳定名字（配置、日志）。

```rust
EdgeWrap::from_tag(tag: &str) -> Option<Self>
```
✅️完成 · 从名字还原。

```rust
EdgeWrap::fold(self, index: i64, size: i64) -> i64
```
✅️完成 · 把可能越界的整数下标折回 `0..size`。  `size == 0` 时返回 0（调用方应先拒绝空缓冲；这里只为不 panic）。

## `l1_geom23_image::resample`

文件：`src/08_resample/02_resample.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
resample( src: &ImageBuffer, size: (u32, u32), method: ResampleMethod, ) -> Result<ImageBuffer>
```
✅️完成 · 把 `src` 缩放到 `size`（六种方法全通）。

```rust
remap( src: &ImageBuffer, method: ResampleMethod, map: impl Fn(f32, f32) -> (f32, f32), ) -> Result<ImageBuffer>
```
✅️完成 · 通用重映射：`map(x, y)` 把**目标像素中心**映到**源坐标**（连续坐标，像素中心在 `+0.5`）。  扭曲类滤镜（镜头校正 / 极坐标 / 球面化 / 置换）都走这一条路，不各写一套插值 （`图像.md` §10-12）。映到源范围外的目标像素留透明。

## `l1_geom23_image::warp`

文件：`src/08_resample/03_warp.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
warp(src: &ImageBuffer, m: &AffineTransform, method: ResampleMethod) -> Result<ImageBuffer>
```
✅️完成 · 按仿射矩阵重采样，输出尺寸与源一致（变换后超出画布的部分留透明）。

## `l1_geom23_image::sampler`

文件：`src/08_resample/04_sampler.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 2 / 函数 23 / 常量 0 / 再导出 0）

```rust
struct Sampler
```
✅️完成 · 采样器：一种核 + 一种边缘策略。

```rust
Sampler::new(method: ResampleMethod, wrap: EdgeWrap) -> Self
```
✅️完成 · 指定核与边缘策略。

```rust
Sampler::tiled() -> Self
```
✅️完成 · 图案铺贴的默认档：双线性 + 环绕（接缝无断带）。

```rust
Sampler::clamped() -> Self
```
✅️完成 · 纹理读取的默认档：双线性 + 夹边（不重复，防止边缘串色）。

```rust
Sampler::method(self) -> ResampleMethod
```
✅️完成 · 当前核。

```rust
Sampler::wrap(self) -> EdgeWrap
```
✅️完成 · 当前边缘策略。

```rust
Sampler::with_method(mut self, method: ResampleMethod) -> Self
```
✅️完成 · 换核（builder 风格）。

```rust
Sampler::with_wrap(mut self, wrap: EdgeWrap) -> Self
```
✅️完成 · 换边缘策略（builder 风格）。

```rust
Sampler::sample(&self, src: &ImageBuffer, x: f32, y: f32) -> Result<Vec<f32>>
```
✅️完成 · 在连续像素坐标 `(x, y)` 处取一个像素（通道数 = 源通道数，`0..=1`，可能越界）。  边缘行为由 [`Sampler::wrap`] 决定；源为空时报 `Unsupported`（不返回全 0 冒充）。

```rust
Sampler::sample_uv(&self, src: &ImageBuffer, u: f32, v: f32) -> Result<Vec<f32>>
```
✅️完成 · 在归一化坐标 `(u, v)` 处取样（`0..=1` 覆盖整幅，Y 向下）。

```rust
Sampler::sample_color(&self, src: &ImageBuffer, x: f32, y: f32) -> Result<Color4>
```
✅️完成 · 取一个颜色：通道 0–2 → RGB，通道 3 → alpha；不足 4 通道按布局补齐。  - 1 / 2 通道（灰度）：`rgb = 灰度值`，alpha 取通道 1 或 1.0； - 3 通道：alpha = 1.0； - 4 通道及以上：前 4 个通道。  返回值是**非预乘线性**（与 `00_doc/00_契约.md` §2.3 一致）。

```rust
struct TilePattern
```
✅️完成 · 瓦片图案：一块位图按矩形重复铺贴（填充 / 图案叠加 / 纹理读取的共同件）。  字段口径： - `tile`：瓦片像素，通道数决定输出通道数； - `origin`：瓦片左上角在画布上的位置（像素，Y 向下）； - `rotation`：**弧度**，绕 `origin` 逆时针（画布 Y 向下时视觉上是顺时针，与 `scene2d` / `generator_2d` 的正角方向一致，不另立一套）； - `sampler`：瓦片内如何取样（默认双线性 + 环绕）。

```rust
TilePattern::new(tile: ImageBuffer) -> Result<Self>
```
✅️完成 · 新建：锚点 `(0, 0)`、无旋转、双线性 + 环绕。  瓦片为空（宽或高为 0）时报 `Unsupported`——空图案铺出来是黑块，属于静默降级。

```rust
TilePattern::with_origin(mut self, x: f32, y: f32) -> Result<Self>
```
✅️完成 · 改锚点（builder 风格）。

```rust
TilePattern::with_rotation(mut self, radians: f32) -> Result<Self>
```
✅️完成 · 改旋转（弧度，builder 风格）。

```rust
TilePattern::with_sampler(mut self, sampler: Sampler) -> Self
```
✅️完成 · 换采样器（builder 风格）。

```rust
TilePattern::tile(&self) -> &ImageBuffer
```
✅️完成 · 瓦片像素。

```rust
TilePattern::origin(&self) -> [f32; 2]
```
✅️完成 · 锚点。

```rust
TilePattern::rotation(&self) -> f32
```
✅️完成 · 旋转（弧度）。

```rust
TilePattern::sampler(&self) -> Sampler
```
✅️完成 · 采样器。

```rust
TilePattern::to_tile_space(&self, x: f32, y: f32) -> [f32; 2]
```
✅️完成 · 把画布坐标 `(x, y)` 变到瓦片坐标（逆旋转 + 逆平移）。

```rust
TilePattern::sample_at(&self, x: f32, y: f32) -> Result<Vec<f32>>
```
✅️完成 · 在画布坐标 `(x, y)` 处取一个像素（通道数 = 瓦片通道数）。

```rust
TilePattern::color_at(&self, x: f32, y: f32) -> Result<Color4>
```
✅️完成 · 在画布坐标 `(x, y)` 处取一个颜色（非预乘线性）。

```rust
TilePattern::fill_into(&self, target: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 把图案铺满 `target`（按目标每个像素中心取样，覆盖写入）。  通道数必须与瓦片一致，否则报 `ShapeMismatch`（不截断、不补通道）。

```rust
TilePattern::render(&self, width: u32, height: u32) -> Result<ImageBuffer>
```
✅️完成 · 生成一块铺满的位图（`size` 为新图尺寸，通道 = 瓦片通道）。

## `l1_geom23_image::texture_sampler`

文件：`src/08_resample/05_texture_sampler.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct ImageTextureSampler
```
✅️完成 · 句柄表 + 采样核的 [`TextureSampler`] 实现。

```rust
ImageTextureSampler::new() -> Self
```
✅️完成 · 空句柄表 + 默认采样核（双线性、边缘 clamp：纹理坐标越界取边界像素，不循环铺贴）。

```rust
ImageTextureSampler::with_sampler(mut self, sampler: Sampler) -> Self
```
✅️完成 · 换采样核（最近邻 / 双线性 / 边缘策略由调用方定）。

```rust
ImageTextureSampler::insert(&mut self, handle: TextureHandle, image: ImageBuffer) -> Option<ImageBuffer>
```
✅️完成 · 登记一张位图（线性、非预乘）；返回同句柄旧值（若存在）。

```rust
ImageTextureSampler::remove(&mut self, handle: TextureHandle) -> Option<ImageBuffer>
```
✅️完成 · 驱逐一个句柄（GPU 侧释放后同步调这里；此后采样该句柄返回 `None`）。

```rust
ImageTextureSampler::len(&self) -> usize
```
✅️完成 · 已登记的句柄数。

```rust
ImageTextureSampler::is_empty(&self) -> bool
```
✅️完成 · 句柄表是否为空。

```rust
ImageTextureSampler::contains(&self, handle: TextureHandle) -> bool
```
✅️完成 · 某句柄当前是否在表内。

## `l1_geom23_image::mask`

文件：`src/09_composite/01_mask.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct LayerMask
```
成员：`buffer`, `density`, `feather`, `invert`
✅️完成 · 一块图层蒙版 + 密度 / 羽化 / 反相。

```rust
LayerMask::new(buffer: ImageBuffer) -> Self
```
✅️完成 · 用一块灰度板构造（密度 1、不羽化、不反相）。

```rust
LayerMask::with_feather(mut self, feather: f32) -> Self
```
✅️完成 · 改羽化半径。

```rust
LayerMask::with_density(mut self, density: f32) -> Self
```
✅️完成 · 改密度。

```rust
LayerMask::inverted(mut self) -> Self
```
✅️完成 · 反相。

```rust
LayerMask::apply(&self, buf: &mut ImageBuffer) -> Result<()>
```
✅️完成 · 把蒙版乘到目标缓冲的 alpha 上。

```rust
LayerMask::coverage(&self) -> Result<ImageBuffer>
```
✅️完成 · 算出逐像素覆盖度（灰度板，尺寸与蒙版一致）：密度 → 反相 → 羽化。  剪贴（[`crate::composite::composite_clipped`]）也用它把基底 alpha 变成蒙版。

```rust
apply_mask(buf: &mut ImageBuffer, mask: &LayerMask) -> Result<()>
```
✅️完成 · 把蒙版乘到目标缓冲的 alpha 上（目标必须自带 alpha 通道）。

## `l1_geom23_image::composite`

文件：`src/09_composite/02_pass.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct CompositeLayer<'a>
```
成员：`image`, `context`
✅️完成 · 一层待合成的图层：像素 + 混合参数。

```rust
CompositeLayer::new(image: &'a ImageBuffer, context: BlendContext) -> Self
```
✅️完成 · 新建一层。

```rust
composite(dst: &mut ImageBuffer, layers: &[CompositeLayer<'_>]) -> Result<()>
```
✅️完成 · 从下往上依次合成到 `dst`（`PassThrough` 的组由调用方先展平）。

```rust
composite_over_at( dst: &mut ImageBuffer, src: &ImageBuffer, at_x: i32, at_y: i32, ) -> Result<()>
```
✅️完成 · 把 `src`（与 `dst` 同布局、线性非预乘 RGBA）按「源压目标」叠到 `dst` 的 `(at_x, at_y)`（可越界裁剪）。  与 [`composite`] 的区别：不要求两侧同尺寸，`src` 左上角对齐目标像素 `(at_x, at_y)`（可为负）； 只做 Normal、非预乘的 `over`，逐像素走 [`over_pixel`]，用于把局部小图（面板底板 / 字形位图）贴进最终帧。

```rust
composite_clipped( dst: &mut ImageBuffer, base: &ImageBuffer, layers: &[CompositeLayer<'_>], ) -> Result<()>
```
✅️完成 · 剪贴蒙版：`layers` 只出现在 `base` 的不透明区域内。  口径照 PS：基底先按自己的混合参数画到底板上（它本来就是底板的下一层，调用方通常已经画过， 这里**不重复画**），随后的每个剪贴层按「基底 alpha」裁一遍再混合。 基底的 alpha 与图层的 alpha 相乘，所以半透明基底会让剪贴层一起变淡。

## `l1_geom23_image::porter_duff`

文件：`src/09_composite/03_porter_duff.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
enum PorterDuff
```
成员：`Over`, `In`, `Out`, `Atop`, `Xor`
✅️完成 · Porter-Duff 合成算子（名字与 SVG `feComposite operator` 一致）。

```rust
PorterDuff::tag(self) -> &'static str
```
✅️完成 · 稳定名字（SVG / PDF 的算子名）。

```rust
PorterDuff::from_tag(tag: &str) -> Option<Self>
```
✅️完成 · 从名字还原（SVG `feComposite` 的 `operator` 取 `over` / `in` / `out` / `atop` / `xor`）。  `arithmetic` 不在本枚举里：它要额外的 `k1..k4`，由调用方按 §9 的公式自己合成， 本层不提供（返回 `None`，避免把 `arithmetic` 当成 `over` 静默降级）。

```rust
composite_porter_duff( backdrop: &ImageBuffer, source: &ImageBuffer, op: PorterDuff, ) -> Result<ImageBuffer>
```
✅️完成 · 把 `source` 按 `op` 合成到一块新板上（`backdrop` 在底，`source` 在上）。  要求同尺寸、同布局、都有 alpha 通道；返回非预乘线性像素。

## `l1_geom23_image::channel`

文件：`src/10_channel/01_split.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
split(buf: &ImageBuffer) -> Result<Vec<ImageBuffer>>
```
✅️完成 · 拆成逐通道的灰度板，顺序即内存顺序（`R, G, B, A`）。

```rust
merge(channels: &[ImageBuffer], layout: ChannelLayout) -> Result<ImageBuffer>
```
✅️完成 · 把若干张灰度板合并成目标布局；通道数必须与布局一致。

## `l1_geom23_image::alpha`

文件：`src/10_channel/02_alpha.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 4 / 常量 0 / 再导出 0）

```rust
extract_alpha(buf: &ImageBuffer) -> Result<ImageBuffer>
```
✅️完成 · 取 alpha 板；没有 alpha 的布局返回全 1 的灰板（等价于「完全保留」）。

```rust
apply_alpha(buf: &mut ImageBuffer, alpha: &ImageBuffer) -> Result<()>
```
✅️完成 · 用一张灰度板替换/写入 alpha；目标必须自带 alpha 通道。

```rust
alpha_gain(buf: &mut ImageBuffer, gain: f32) -> Result<()>
```
✅️完成 · alpha 增益：`A = A^gain`，`gain > 1` 收边、`gain < 1` 扩边。

```rust
flatten(src: &ImageBuffer, background: Color4) -> Result<ImageBuffer>
```
✅️完成 · 与背景压平成不带 alpha 的缓冲（导出 / 打样前用）。

## `l1_geom23_image::zlib`

文件：`src/11_codec/01_zlib.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 0）

```rust
crc32(bytes: &[u8]) -> u32
```
✅️完成 · CRC-32（PNG 块校验，多项式 `0xEDB88320`）。

```rust
adler32(bytes: &[u8]) -> u32
```
✅️完成 · Adler-32（zlib 尾部校验）。

```rust
inflate(data: &[u8]) -> Result<Vec<u8>>
```
✅️完成 · 解压裸 DEFLATE 流。

```rust
zlib_store(data: &[u8]) -> Vec<u8>
```
✅️完成 · 以存储块形式压缩（合法 DEFLATE，不做熵编码），并包上 zlib 头尾。

```rust
zlib_open(data: &[u8]) -> Result<Vec<u8>>
```
✅️完成 · 解 zlib 流（两字节头 + DEFLATE + Adler-32）。

## `l1_geom23_image::png`

文件：`src/11_codec/02_png.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct PngImage
```
成员：`width`, `height`, `layout`, `bit_depth`, `samples`
✅️完成 · 解出来的 PNG 像素：整数样本（8/16 位统一放 `u16`），按行主序交错。

```rust
PngImage::channels(&self) -> u8
```
✅️完成 · 通道数。

```rust
PngImage::max_sample(&self) -> u16
```
✅️完成 · 每通道满值（8 位 255，16 位 65535）。

```rust
decode_png(bytes: &[u8]) -> Result<PngImage>
```
✅️完成 · 解码 PNG。

```rust
encode_png(image: &PngImage) -> Result<Vec<u8>>
```
✅️完成 · 编码 PNG（非隔行、滤波 0）。

```rust
encode_png_u8_buffer(buffer: &ImageBuffer) -> Result<Vec<u8>>
```
✅️完成 · 把任意 `ImageBuffer`（线性或 sRGB 描述、f32 存储）**单遍**量化为 8 位 PNG 字节：  - 样本经 sRGB 传递函数（`ColorSpace::Srgb` 描述则跳过；4096 段 LUT，误差 < 1e-6）后直接量化成 「每行滤波字节 0 + 像素字节」的原始流；不先造 `Vec<u16>` 的 `PngImage`，也不需要调用方先造一份 8 位中间 `ImageBuffer`（图表导出直接从线性底图出 8 位 PNG）； - IDAT 的 zlib 存储块直接写进输出缓冲（边写边查表算 CRC，不先 `zlib_store` 拷一份再 `write_chunk` 拷一份），文件体积与 8 位存储块 PNG 口径一致； - `PngCodec::encode_buffer` 对 U8 缓冲走同一函数；图表导出 / 快照的 8 位 PNG 都走这里。

```rust
from_buffer(buffer: &ImageBuffer) -> Result<PngImage>
```
✅️完成 · 线性 `ImageBuffer` → PNG 整数样本（sRGB 编码）。

```rust
to_buffer(image: &PngImage) -> Result<ImageBuffer>
```
✅️完成 · PNG 整数样本 → 线性、非预乘 `ImageBuffer`。

```rust
to_buffer_raw(image: &PngImage) -> Result<ImageBuffer>
```
✅️完成 · 解码 PNG 为 **raw、非预乘** `ImageBuffer`（数据图用：法线 / 金属粗糙度 / 遮蔽等不做 sRGB 解码）。

```rust
struct PngCodec
```
✅️完成 · 图像编解码器：PNG 读写全走本文件；JPG 解码转发 `crate::jpeg`（基线哈夫曼）；PSD 解码转发 `crate::psd`， 未落地的形态如实报 `Unsupported`。

```rust
PngCodec::decode_buffer(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<ImageBuffer>
```
✅️完成 · 解码成线性、非预乘的 `ImageBuffer`（`max_dim` 超限时按最近邻缩小）。

```rust
PngCodec::encode_buffer( &mut self, buffer: &ImageBuffer, _options: &CodecOptions, ) -> Result<Vec<u8>>
```
✅️完成 · 从线性 `ImageBuffer` 编码 PNG；`quality` 对无损格式无意义。

## `l1_geom23_image::diff`

文件：`src/11_codec/03_diff.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct SnapshotStore
```
✅️完成 · 快照仓库：句柄 → 像素缓冲。

```rust
SnapshotStore::new() -> Self
```
✅️完成 · 空仓库。

```rust
SnapshotStore::insert(&mut self, buffer: ImageBuffer) -> PixelBufferHandle
```
✅️完成 · 存一份快照，返回句柄。

```rust
SnapshotStore::get(&self, handle: PixelBufferHandle) -> Option<&ImageBuffer>
```
✅️完成 · 按句柄取缓冲。

```rust
SnapshotStore::remove(&mut self, handle: PixelBufferHandle) -> Option<ImageBuffer>
```
✅️完成 · 移除并取回缓冲。

```rust
SnapshotStore::len(&self) -> usize
```
✅️完成 · 当前快照数。

```rust
SnapshotStore::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
SnapshotStore::digest_of(buffer: &ImageBuffer) -> ImageDigest
```
✅️完成 · 一份缓冲的摘要（尺寸 + 布局 + 位深 + 全部样本位模式）。

## `l1_geom23_image::psd`

文件：`src/11_codec/04_psd.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 2 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct PsdImage
```
成员：`width`, `height`, `layout`, `bit_depth`, `samples`
✅️完成 · 解出来的 PSD 像素：整数样本（8/16 位统一放 `u16`），按行主序交错。

```rust
PsdImage::channels(&self) -> u8
```
✅️完成 · 通道数。

```rust
PsdImage::max_sample(&self) -> u16
```
✅️完成 · 每通道满值。

```rust
decode_psd(bytes: &[u8]) -> Result<PsdImage>
```
✅️完成 · 解析 PSD 文件头与合成图。

```rust
encode_psd(image: &PsdImage) -> Result<Vec<u8>>
```
✅️完成 · 编码 PSD（8 位、原始压缩）：只写文件头 + 三段空段 + 合成图数据。

```rust
psd_from_buffer(buffer: &ImageBuffer) -> Result<PsdImage>
```
✅️完成 · `ImageBuffer` → `PsdImage`（线性 → sRGB 编码整数，与 PNG 同一套）。

```rust
psd_to_buffer(image: &PsdImage) -> Result<ImageBuffer>
```
✅️完成 · `PsdImage` → 线性 `ImageBuffer`。

```rust
struct PsdCodec
```
✅️完成 · PSD 编解码器。

```rust
PsdCodec::decode_buffer(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<ImageBuffer>
```
✅️完成 · 解码成线性、非预乘的 `ImageBuffer`（`max_dim` 超限时按最近邻缩小）。

```rust
PsdCodec::encode_buffer( &mut self, buffer: &ImageBuffer, _options: &CodecOptions, ) -> Result<Vec<u8>>
```
✅️完成 · 从线性 `ImageBuffer` 编码 PSD（8 位、原始压缩）。

## `l1_geom23_image::jpeg`

文件：`src/11_codec/05_jpeg.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct JpegImage
```
成员：`width`, `height`, `rgba`
✅️完成 · 解出来的 JPEG 像素：8 位 RGBA（sRGB 编码、未预乘）。

```rust
is_jpeg(bytes: &[u8]) -> bool
```
✅️完成 · 是否为 JPEG（SOI 魔数 `FF D8 FF`）。

```rust
decode_jpeg(bytes: &[u8]) -> Result<JpegImage>
```
✅️完成 · 解码基线 JPEG：返回 RGBA8（sRGB，未预乘）。

```rust
jpeg_to_buffer_linear(image: &JpegImage) -> Result<ImageBuffer>
```
✅️完成 · JPEG 解出的 sRGB RGBA8 → 线性、非预乘 `ImageBuffer`（颜色贴图口径）。

```rust
jpeg_to_buffer_raw(image: &JpegImage) -> Result<ImageBuffer>
```
✅️完成 · JPEG 解出的 RGBA8 → raw、非预乘 `ImageBuffer`（数据贴图口径，不做 sRGB 解码）。

## `l1_geom23_image::overlay`

文件：`src/12_overlay/01_painter.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 2 / 函数 11 / 常量 0 / 再导出 0）

```rust
enum Stroke
```
成员：`Line`, `Rect`
✅️完成 · 一个屏幕像素绘制命令。

```rust
struct Painter
```
✅️完成 · 屏幕叠加绘制器：先攒原语、再统一落笔进像素目标。

```rust
Painter::new() -> Self
```
✅️完成 · 空绘制器。

```rust
Painter::line(&mut self, from: [f64; 2], to: [f64; 2], rgb: [f32; 3])
```
✅️完成 · 攒一条像素线。

```rust
Painter::rect(&mut self, min: [f64; 2], max: [f64; 2], rgb: [f32; 3])
```
✅️完成 · 攒一个实心矩形。

```rust
Painter::square(&mut self, center: [f64; 2], size: f64, rgb: [f32; 3])
```
✅️完成 · 攒一个以 `center` 为中心、边长为 `size` 像素的实心方块。

```rust
Painter::ring(&mut self, center: [f64; 2], radius: f64, rgb: [f32; 3])
```
✅️完成 · 攒一个以 `center` 为圆心、半径 `radius` 的像素圆环（采样点取整后逐点落笔，半径 ≤ 0 忽略）。

```rust
Painter::frame(&mut self, frame: [f64; 4], thickness: f64, rgb: [f32; 3])
```
✅️完成 · 攒一个四边像素框（`frame = [x0, y0, x1, y1]` 的四条边，线宽 `thickness` 像素至少 1）。

```rust
Painter::len(&self) -> usize
```
✅️完成 · 已攒原语数。

```rust
Painter::is_empty(&self) -> bool
```
✅️完成 · 是否没有原语。

```rust
Painter::clear(&mut self)
```
✅️完成 · 清空已攒原语。

```rust
Painter::flush(&self, target: &mut ImageBuffer)
```
✅️完成 · 把已攒原语逐像素混进目标（线性非预乘，α = 1；越界像素忽略）。  线段走 [`crate::blend::stroke_line_px`] 解析距离覆盖率、矩形走 [`crate::blend::fill_rect_px`] 像素重叠面积覆盖率，叠加层边缘同样是连续抗锯齿。

```rust
blit_scaled( target: &mut ImageBuffer, source: &ImageBuffer, dst: [f32; 4], clip: [f32; 4], )
```
✅️完成 · 把 `source` 按目标像素覆盖面积做盒式重采样贴到 `target` 的矩形 `dst = [x, y, w, h]`， 只写 `clip` 与画幅之内的像素。  每个目标像素映射回源图得到一个连续足迹 `[u0, u1] × [v0, v1]`，按与源像素格的重叠面积 对源像素做加权平均（缩小时等价面积平均，放大时等效双线性过滤），再按平均 alpha 线性混合叠到 目标（`dst = dst·(1−α) + src·α`，目标 alpha 写 1）。不再用最近邻点采样，避免 UI 槽位缩放把 下游画面边缘重新采样成锯齿。空矩形 / 空源图 / 无非空交集不动缓冲。

## `l1_geom23_image::taa`

文件：`src/13_aa/01_taa.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct TaaState
```
✅️完成 · TAA 历史状态（`clamp` 是邻域夹紧强度，`1.0` 为 V2 默认口径）。

```rust
TaaState::new(clamp: f32) -> Self
```
✅️完成 · 新建历史状态；`clamp` 每档按 `8/255` 颜色级向 3×3 当前帧邻域外扩（`0` = 不夹紧）。

```rust
TaaState::reset(&mut self)
```
✅️完成 · 清空历史（画幅变化、切换场景、重置渲染器时调用）。

```rust
TaaState::has_history(&self) -> bool
```
✅️完成 · 当前是否已有可用的历史帧。

```rust
TaaState::frame_count(&self) -> u32
```
✅️完成 · 已累计帧数。

```rust
TaaState::accumulate(&mut self, current: ImageBuffer, history_length: u32) -> ImageBuffer
```
✅️完成 · 把新帧与历史帧混合并更新历史；`history_length` 为计划历史长度（8 / 16）。

```rust
TaaState::commit(&mut self, image: &ImageBuffer)
```
✅️完成 · 用最新帧覆盖历史（当前帧被外部修改时同步）。

```rust
halton_jitter(frame: u32) -> Point2D
```
✅️完成 · Halton(2, 3) 抖动偏移，返回 `[-0.5, 0.5]` 范围内的像素偏移。

```rust
halton(index: u32, base: u32) -> f64
```
✅️完成 · 通用 Halton 序列项（转发 `geom23_math::rng::halton`，全仓唯一实现）。

```rust
history_mismatch(state: &TaaState, extent: Extent2D) -> bool
```
✅️完成 · 画幅尺寸是否与当前历史不一致（外部可用于判断是否需要 reset）。

## `l1_geom23_image::fxaa`

文件：`src/13_aa/02_fxaa.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct FxaaParams
```
成员：`threshold`, `subpixel`
✅️完成 · FXAA 参数（默认口径：`threshold = 0.06`、`subpixel = 0.75`）。

```rust
apply(image: &mut ImageBuffer)
```
✅️完成 · 用默认参数对图像原地做 FXAA（显示空间检测 + 混合，结果转回线性缓冲）。

```rust
apply_with_params(image: &mut ImageBuffer, params: &FxaaParams)
```
✅️完成 · 用显式参数做 FXAA（单测 / 诊断用）。

```rust
apply_linear(source: &[f32], output: &mut [f32], width: u32, height: u32)
```
✅️完成 · 从独立线性源缓冲直接生成 FXAA 后的线性输出。  与先把颜色目标复制到 `ImageBuffer`、再原地执行 [`apply`] 的结果一致（逐字节相同）， 但单趟完成读源 + 边缘检测 + 混合 + 写输出，非边缘像素直接由源行写回。

```rust
apply_linear_with_params( source: &[f32], output: &mut [f32], width: u32, height: u32, params: &FxaaParams, )
```
✅️完成 · 同 [`apply_linear`]，但可显式指定 FXAA 参数。

