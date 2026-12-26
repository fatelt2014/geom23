# l1_geom23_soft API

模块 20 个 / 函数 194 个 / 类型 36 个 / 常量 3 个 / 再导出 0 个；✅️完成 233 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_soft::error`](#l1_geom23_softerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_soft::color`](#l1_geom23_softcolor) | 15 | 15 | 0 | 1 | 13 | 1 | 0 |
| [`l1_geom23_soft::depth`](#l1_geom23_softdepth) | 11 | 11 | 0 | 2 | 9 | 0 | 0 |
| [`l1_geom23_soft::tiling`](#l1_geom23_softtiling) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_soft::bin`](#l1_geom23_softbin) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_soft::triangle`](#l1_geom23_softtriangle) | 15 | 15 | 0 | 5 | 10 | 0 | 0 |
| [`l1_geom23_soft::shade`](#l1_geom23_softshade) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_soft::ssaa`](#l1_geom23_softssaa) | 3 | 3 | 0 | 0 | 2 | 1 | 0 |
| [`l1_geom23_soft::bloom`](#l1_geom23_softbloom) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_soft::shaded::pixel_shaded`](#l1_geom23_softshadedpixel_shaded) | 11 | 11 | 0 | 2 | 9 | 0 | 0 |
| [`l1_geom23_soft::shaded::vertex_shaded`](#l1_geom23_softshadedvertex_shaded) | 7 | 7 | 0 | 1 | 5 | 1 | 0 |
| [`l1_geom23_soft::params`](#l1_geom23_softparams) | 32 | 32 | 0 | 1 | 31 | 0 | 0 |
| [`l1_geom23_soft::sampling`](#l1_geom23_softsampling) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_soft::path`](#l1_geom23_softpath) | 59 | 59 | 0 | 8 | 51 | 0 | 0 |
| [`l1_geom23_soft::denoise`](#l1_geom23_softdenoise) | 13 | 13 | 0 | 2 | 11 | 0 | 0 |
| [`l1_geom23_soft::accumulate`](#l1_geom23_softaccumulate) | 18 | 18 | 0 | 1 | 17 | 0 | 0 |
| [`l1_geom23_soft::lights`](#l1_geom23_softlights) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l1_geom23_soft::parallel`](#l1_geom23_softparallel) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_soft::soft_backend`](#l1_geom23_softsoft_backend) | 6 | 6 | 0 | 2 | 4 | 0 | 0 |
| [`l1_geom23_soft::buffers`](#l1_geom23_softbuffers) | 9 | 9 | 0 | 1 | 8 | 0 | 0 |

## `l1_geom23_soft::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum SoftError
```
成员：`Unsupported`, `ZeroExtent`, `OutOfBounds`, `TargetMismatch`, `BehindCamera`, `BadBandRows`, `NoRounds`
✅️完成 · `geom23_soft` 的错误。

```rust
type SoftResult<T> = core::result::Result<T, SoftError>
```
✅️完成 · 本层对外结果别名：`Result` 这一名词的真值在 `geom23_contracts::error`， 本库不再导出一个自称 `Result` 的公开别名（`00_契约.md` §10-12 一名词一处定义， 看板 `## geom23_contracts` 的 Result 口径裁定）。  对外签名一律写 [`SoftResult`]；crate 内为省字，`lib.rs` 有一条 `pub(crate) use SoftResult as Result;` 的内部简写，不出 crate。

## `l1_geom23_soft::color`

文件：`src/01_target/01_color.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 13 / 常量 1 / 再导出 0）

```rust
const CHANNELS: usize = 4
```
✅️完成 · 每像素通道数（RGBA）。

```rust
struct ColorTarget
```
✅️完成 · 线性 RGBA 颜色目标。

```rust
ColorTarget::new(width: u32, height: u32) -> Result<Self>
```
✅️完成 · 新建全零（透明黑）目标；任一边为 0 返回 [`SoftError::ZeroExtent`]。

```rust
ColorTarget::from_extent(extent: Extent2D) -> Result<Self>
```
✅️完成 · 按尺寸描述新建。

```rust
ColorTarget::width(&self) -> u32
```
✅️完成 · 宽（像素）。

```rust
ColorTarget::height(&self) -> u32
```
✅️完成 · 高（像素）。

```rust
ColorTarget::extent(&self) -> Extent2D
```
✅️完成 · 尺寸描述。

```rust
ColorTarget::texels(&self) -> &[f32]
```
✅️完成 · 全部像素（行主序交错）。

```rust
ColorTarget::texels_mut(&mut self) -> &mut [f32]
```
✅️完成 · 全部像素的可写视图。

```rust
ColorTarget::row(&self, y: u32) -> Option<&[f32]>
```
✅️完成 · 第 `y` 行（`width × 4` 个样本）。

```rust
ColorTarget::rows_mut(&mut self) -> core::slice::ChunksMut<'_, f32>
```
✅️完成 · 按行切分的可写视图（并行分带时每带独占自己的行）。

```rust
ColorTarget::clear(&mut self, color: Color4)
```
✅️完成 · 整屏填一个颜色（不透明度按 `a` 原样写，非预乘）。

```rust
ColorTarget::pixel(&self, x: u32, y: u32) -> Option<Color4>
```
✅️完成 · 读一个像素。

```rust
ColorTarget::set_pixel(&mut self, x: u32, y: u32, color: Color4) -> Result<()>
```
✅️完成 · 写一个像素；越界返回 [`SoftError::OutOfBounds`]。

```rust
ColorTarget::replace_rows(&mut self, rows: &[f32]) -> Result<()>
```
✅️完成 · 用一串行数据整体替换（并行分带回填用）：行数必须等于高度。

## `l1_geom23_soft::depth`

文件：`src/01_target/02_depth.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 2 / 函数 9 / 常量 0 / 再导出 0）

```rust
enum DepthTest
```
成员：`Less`, `LessEqual`, `Always`
✅️完成 · 深度测试方式。

```rust
DepthTest::allows(self, current: f32, candidate: f32) -> bool
```
✅️完成 · 是否可以写入该深度。

```rust
struct DepthTarget
```
✅️完成 · 深度目标。

```rust
DepthTarget::new(width: u32, height: u32) -> Result<Self>
```
✅️完成 · 新建并清成 `+∞`；任一边为 0 返回 [`SoftError::ZeroExtent`]。

```rust
DepthTarget::width(&self) -> u32
```
✅️完成 · 宽（像素）。

```rust
DepthTarget::height(&self) -> u32
```
✅️完成 · 高（像素）。

```rust
DepthTarget::values(&self) -> &[f32]
```
✅️完成 · 全部深度值（行主序）。

```rust
DepthTarget::values_mut(&mut self) -> &mut [f32]
```
✅️完成 · 全部深度的可写视图（超采样降采样回填用；长度 `width × height`）。

```rust
DepthTarget::clear(&mut self, depth: f32)
```
✅️完成 · 整屏填同一个深度。

```rust
DepthTarget::get(&self, x: u32, y: u32) -> Option<f32>
```
✅️完成 · 读一个深度值。

```rust
DepthTarget::test_and_write(&mut self, x: u32, y: u32, depth: f32, test: DepthTest) -> bool
```
✅️完成 · 按测试方式尝试写入；写入返回 `true`，被测试挡下返回 `false`。  越界一律返回 `false`（光栅化循环里像素先裁过，走到这里说明裁得不对， 但不能因此 panic 掉一整帧）。

## `l1_geom23_soft::tiling`

文件：`src/02_tile/01_tiling.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
area(tile: PixelRect) -> u64
```
✅️完成 · 瓦片像素数。

```rust
contains(tile: PixelRect, x: u32, y: u32) -> bool
```
✅️完成 · 该像素是否落在瓦片内（左闭右开）。

```rust
tiles(extent: Extent2D, tile: u32) -> Result<Vec<PixelRect>>
```
✅️完成 · 切瓦片；`tile == 0` 或视口有零边返回 [`SoftError::ZeroExtent`] / `Unsupported`。

## `l1_geom23_soft::bin`

文件：`src/02_tile/02_bin.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Bounds2
```
成员：`min_x`, `min_y`, `max_x`, `max_y`
✅️完成 · 三角形在屏幕空间的轴对齐包围盒。

```rust
Bounds2::from_points(points: [[f32; 2]; 3]) -> Self
```
✅️完成 · 由三点屏幕坐标求包围盒。

```rust
Bounds2::overlaps(&self, tile: PixelRect) -> bool
```
✅️完成 · 是否与该瓦片有交集（半开区间，`[x, x+width)`）。

```rust
bin(bounds: &[Bounds2], tiles: &[PixelRect]) -> Vec<Vec<u32>>
```
✅️完成 · 分箱：返回每个瓦片命中的三角形下标（升序）。  `bounds` 与 `tiles` 一一对应顺序无关；输出长度恒等于瓦片数。

```rust
bin_non_empty(bounds: &[Bounds2], tiles: &[PixelRect]) -> Vec<(PixelRect, Vec<u32>)>
```
✅️完成 · 分箱后立刻丢掉空瓦片（跳过整块没有几何的瓦片）。

```rust
validate(bounds: &[Bounds2]) -> Result<()>
```
✅️完成 · 校验分箱输入：包围盒里不许有 NaN（有 NaN 等于「什么都命中不了」，是上游客错）。

## `l1_geom23_soft::triangle`

文件：`src/03_raster/01_triangle.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 5 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct ScreenVertex
```
成员：`position`, `color`
✅️完成 · 屏幕空间顶点。

```rust
ScreenVertex::screen(&self) -> [f32; 2]
```
✅️完成 · 屏幕坐标（像素）。

```rust
ScreenVertex::depth(&self) -> f32
```
✅️完成 · 深度。

```rust
ScreenVertex::w(&self) -> f32
```
✅️完成 · 透视校正用的 `w`（视空间深度，投影后恒正）。

```rust
struct Triangle
```
成员：`vertices`
✅️完成 · 一个待光栅化的三角形。

```rust
Triangle::with_color(points: [[f32; 2]; 3], depth: f32, color: Color4) -> Self
```
✅️完成 · 由三点构造（颜色相同）。

```rust
Triangle::screen_bounds(&self) -> [f32; 4]
```
✅️完成 · 屏幕包围盒（未裁剪）：`[min_x, min_y, max_x, max_y]`。

```rust
Triangle::signed_area(&self) -> f32
```
✅️完成 · 屏幕有向面积的两倍（`顶点 0 → 1 → 2` 的叉积）。  屏幕系 Y 向下，所以**契约的 CCW 正面在这里是负值**（见 [`CullMode`]）。

```rust
enum CullMode
```
成员：`None`, `BackFace`
✅️完成 · 背面剔除模式。  契约的正面是**逆时针（CCW）**；屏幕系 Y 向下会把这个绕序翻成顺时针，所以本模块里 「正面」等价于 [`Triangle::signed_area`] **为负**。这个符号不是笔误，改 Y 轴方向就得改它。

```rust
struct RasterOptions
```
成员：`cull`, `scissor`
✅️完成 · 光栅化选项。

```rust
RasterOptions::with_scissor(scissor: Rect2D) -> Self
```
✅️完成 · 只要裁剪，不剔除。

```rust
RasterOptions::culling(cull: CullMode) -> Self
```
✅️完成 · 剔背面 + 裁剪。

```rust
struct RasterStats
```
成员：`covered`, `shaded`, `culled`
✅️完成 · 一次光栅化的计数（验收与性能面板共用）。

```rust
rasterize( triangle: &Triangle, color: &mut ColorTarget, depth: &mut DepthTarget, test: DepthTest, ) -> Result<RasterStats>
```
✅️完成 · 光栅化一个三角形到颜色目标 + 深度目标（双面、不裁剪）。  目标尺寸不一致返回 [`SoftError::TargetMismatch`]；退化三角形（面积为 0）不报错， 返回全零计数（这一帧就是什么都没画）。

```rust
rasterize_with( triangle: &Triangle, color: &mut ColorTarget, depth: &mut DepthTarget, test: DepthTest, options: RasterOptions, ) -> Result<RasterStats>
```
✅️完成 · 光栅化一个三角形，带剔除与裁剪。

## `l1_geom23_soft::shade`

文件：`src/03_raster/02_shade.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
interpolate(a: Color4, b: Color4, c: Color4, weights: [f32; 3]) -> Color4
```
✅️完成 · 按重心权重把三个顶点颜色插值；权重按 `[w0, w1, w2]` 给，调用方保证和为 1。

```rust
blend_over(dst: Color4, src: Color4) -> Color4
```
✅️完成 · 非预乘 `source-over`：`src` 盖在 `dst` 上。

```rust
struct VertexInput
```
成员：`normal`, `material`
✅️完成 · 一个顶点的着色输入（已定好朝向相机的法线）。

```rust
shade_vertex(input: &VertexInput, lighting: &Lighting) -> Color4
```
✅️完成 · 逐顶点直接光着色（Lambert 漫反射 + 常量环境 + 自发光，无高光 / 无阴影）。  口径：漫反射 `base_color × (1 − metallic) × max(N·L, 0) × light_color`（辐照度 π 口径，不除 π）； 环境 `ambient × base_color × (1 − metallic)`；自发光直接加；alpha 取材质 `opacity`（线性非预乘）。

## `l1_geom23_soft::ssaa`

文件：`src/03_raster/05_ssaa.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 1 / 再导出 0）

```rust
const MAX_SCALE: u32 = 4
```
✅️完成 · 软光栅当前支持的最大 SSAA 倍率。

```rust
render_vertex_shaded( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, factor: u32, apply: bool, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 按 SSAA 倍率走**逐顶点着色**链渲染 3D 场景并降采样写回 `color` / `depth`。

```rust
render_pixel_shaded( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, factor: u32, apply: bool, sampler: &dyn TextureSampler, mask: Option<&mut EmissiveMask>, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 同 [`render_vertex_shaded`]，但走**逐像素着色**链 [`pixel_shaded::draw`]（贴图 + 阴影 + 遮挡剔除），每像素材质与阴影都在降采样前完成，避免顶点色插值丢失贴图细节。

## `l1_geom23_soft::bloom`

文件：`src/03_raster/06_bloom.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct BloomBuffers
```
✅️完成 · Bloom 半分辨率缓冲；尺寸变化时才重新分配。

```rust
BloomBuffers::new() -> Self
```
✅️完成 · 创建空缓冲（首次处理时按画幅分配）。

```rust
over(color: &mut ColorTarget, mask: &EmissiveMask, radius: usize, strength: f32)
```
✅️完成 · 把自发光光晕加性叠回 `color`；`mask.cover() != 0` 的像素不叠（V2 `cover` 同口径）。  `radius` 是主画幅像素半径（引擎默认 16），`strength` 是叠加强度（引擎默认 0.85）。

```rust
over_buffered( color: &mut ColorTarget, mask: &EmissiveMask, radius: usize, strength: f32, buffers: &mut BloomBuffers, )
```
✅️完成 · 同 [`over`]，但复用调用方提供的半幅 / 模糊临时缓冲。  缓冲内容会在每帧完整覆写，因此不需要在帧间清零；尺寸变化时自动扩容。

## `l1_geom23_soft::shaded::pixel_shaded`

文件：`src/03_raster/shaded/pixel_shaded.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 2 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct ShadedOptions
```
成员：`near`, `shadows`
✅️完成 · 逐像素软光栅选项。

```rust
struct EmissiveMask
```
✅️完成 · 自发光掩码（V2 `07_glow.rs` 的 `bloom` / `cover` 同口径）：光栅链每写进一个可见自发光片元， 就在对应像素记下线性自发光色并把该像素标为光晕层覆盖（后处理光晕不叠回这些像素）。

```rust
EmissiveMask::new(extent: Extent2D) -> Self
```
✅️完成 · 按画幅新建全空掩码（`seed` 全 0、`cover` 全 0）。

```rust
EmissiveMask::extent(&self) -> Extent2D
```
✅️完成 · 掩码画幅。

```rust
EmissiveMask::seed(&self) -> &[f32]
```
✅️完成 · 逐像素线性自发光种子（行主序 `w*h*3`，非自发光像素为 0）。

```rust
EmissiveMask::cover(&self) -> &[u8]
```
✅️完成 · 逐像素光晕层覆盖标记（行主序 `w*h`，1 = 该像素被可见自发光片元覆盖）。

```rust
EmissiveMask::clear(&mut self)
```
✅️完成 · 清空（每帧光栅化前调用）。

```rust
EmissiveMask::record(&mut self, x: u32, y: u32, emissive: [f32; 3])
```
✅️完成 · 记录一个可见自发光片元：种子逐通道取最大、覆盖标记置 1（越界忽略）。

```rust
EmissiveMask::downsampled(&self, factor: u32) -> Self
```
✅️完成 · 按倍率 `factor` 盒式降采样（超采样链用）：种子取块均值，覆盖取块内任意子样本。

```rust
draw( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, sampler: Option<&dyn TextureSampler>, options: ShadedOptions, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 逐像素着色光栅化：清屏由调用方负责（[`crate::shaded::vertex_shaded::clear`]），本函数只做投影 / 裁剪 / 着色 / 深度混合。  `sampler` 为 `None` 时只吃常量材质；场景里有带贴图材质会显式报 [`SoftError::Unsupported`]（不静默降级）。返回写回 `color` / `depth` 与统计。

```rust
draw_with_mask( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, sampler: Option<&dyn TextureSampler>, options: ShadedOptions, mask: &mut EmissiveMask, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 同 [`draw`]，同时采集 V2 口径的 [`EmissiveMask`]（线性自发光种子 + 覆盖标记）， 供引擎光晕后处理按自发光掩码扩散光晕（而非按整幅画面的高光阈值猜种子）。

## `l1_geom23_soft::shaded::vertex_shaded`

文件：`src/03_raster/shaded/vertex_shaded.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 5 / 常量 1 / 再导出 0）

```rust
const NEAR_Z: f64 = 1.0e-3
```
✅️完成 · 近平面距离（米）：任一顶点视空间深度不大于它的三角形整块跳过。

```rust
struct RasterOutcome
```
成员：`triangles`, `drawn`, `fragments`, `covered`, `occluded`
✅️完成 · 一次场景光栅化的统计。

```rust
clear_with( background: Color4, extent: Extent2D, ) -> SoftResult<(ColorTarget, DepthTarget)>
```
✅️完成 · 按指定背景色清屏：返回 `(颜色目标, 深度目标)`（颜色铺 `background`，深度清 `1.0`）。

```rust
clear(scene: &TraceScene, extent: Extent2D) -> SoftResult<(ColorTarget, DepthTarget)>
```
✅️完成 · 清屏：返回 `(颜色目标, 深度目标)`，颜色取场景天空色。

```rust
clear_targets( color: &mut ColorTarget, depth: &mut DepthTarget, background: Color4, ) -> SoftResult<()>
```
✅️完成 · 并行清屏已有目标：颜色铺 `background`、深度清 `1.0`（与 [`clear_with`] 逐像素一致）。  按行带切分颜色 / 深度切片，每带独占写区、多线程动态抢带；宽高不一致返回 [`crate::error::SoftError::TargetMismatch`]。  # Errors  颜色与深度目标画幅不一致，或分配行带切片失败。

```rust
draw( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 把场景全部表面投影 + 着色 + 光栅化进 `color` / `depth`（1× 采样，不做抗锯齿）。

```rust
draw_supersampled( scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, color: &mut ColorTarget, depth: &mut DepthTarget, aa_scale: u32, ) -> SoftResult<RasterOutcome>
```
✅️完成 · 把场景全部表面按自适应边缘超采样写回 `color` / `depth`。  口径： - `aa_scale <= 1` 与 [`draw`] 逐像素等价； - `aa_scale > 1` 时先按 1× 画完整场景得到底图，再从相邻像素颜色 / 深度差识别轮廓与面色边界像素， 只对这些边缘像素用 `aa_scale × aa_scale` 子样本重新解析着色（不透明取最近深度，半透明按远→近 叠加并做深度测试），把子样本覆盖颜色按 alpha 加权求平均得到覆盖率与前景色，再用与单分辨率 相同的 [`crate::shade::blend_over`] 叠回备份背景；内部平滑像素保持 1× 结果，避免全画幅超采样 按 `aa_scale²` 放大填充量； - 返回的 `covered` 是输出目标里被覆盖的像素数，`fragments` 是 1× 底图片元数。

## `l1_geom23_soft::params`

文件：`src/04_raytrace/01_params.rs` · 共 32 条（✅️完成 32 / ❌️骨架 0；类型 1 / 函数 31 / 常量 0 / 再导出 0）

```rust
struct PathParams
```
成员：`settings`, `band_rows`, `threads`
✅️完成 · 路径追踪参数：契约采样设置 + CPU 行带调度。

```rust
PathParams::samples_per_pixel(&self) -> u32
```
✅️完成 · 每像素样本数（转出契约字段，调用方不必认识 `settings`）。

```rust
PathParams::max_depth(&self) -> u32
```
✅️完成 · 最大弹射次数；`0` 表示只出背景色。

```rust
PathParams::t_min(&self) -> f64
```
✅️完成 · 射线起点偏移（自交容差）。

```rust
PathParams::russian_roulette_start(&self) -> u32
```
✅️完成 · 从第几次弹射起启用俄罗斯轮盘。

```rust
PathParams::seed(&self) -> u64
```
✅️完成 · 采样序列种子；同种子同结果。

```rust
PathParams::diffuse_max(&self) -> u32
```
✅️完成 · 漫反射弹射上限（`0` = 不走漫反射续径）。

```rust
PathParams::specular_max(&self) -> u32
```
✅️完成 · 镜面弹射上限（`0` = 不走镜面续径）。

```rust
PathParams::light_samples(&self) -> u32
```
✅️完成 · 每个着色点的显式灯光采样数。

```rust
PathParams::shadow_taps(&self) -> u32
```
✅️完成 · 每个灯光采样的软影阴影射线数。

```rust
PathParams::rr_min(&self) -> f32
```
✅️完成 · 轮盘赌存活率下限。

```rust
PathParams::rr_max(&self) -> f32
```
✅️完成 · 轮盘赌存活率上限。

```rust
PathParams::firefly(&self) -> f32
```
✅️完成 · firefly 抑制上限（`0` = 关闭）。

```rust
PathParams::clip(&self) -> f32
```
✅️完成 · 贡献裁剪阈值（诊断留档，不参与终止）。

```rust
PathParams::mis(&self) -> bool
```
✅️完成 · 是否开启 MIS。

```rust
PathParams::nee(&self) -> bool
```
✅️完成 · 是否开启显式光源采样（NEE）。

```rust
PathParams::diffuse_on(&self) -> bool
```
✅️完成 · 是否走漫反射支路。

```rust
PathParams::specular_on(&self) -> bool
```
✅️完成 · 是否走镜面支路。

```rust
PathParams::smooth_normal(&self) -> bool
```
✅️完成 · 是否使用平滑（顶点/材质）法线。

```rust
PathParams::aperture(&self) -> f32
```
✅️完成 · 景深光圈半径（`0` = 针孔）。

```rust
PathParams::focus_dist(&self) -> f32
```
✅️完成 · 景深对焦距离（米）。

```rust
PathParams::shutter(&self) -> f32
```
✅️完成 · 运动模糊快门时间（`0` = 关闭）。

```rust
PathParams::with_settings(mut self, settings: PathTraceSettings) -> Self
```
✅️完成 · 换采样设置。

```rust
PathParams::with_samples(mut self, samples_per_pixel: u32) -> Self
```
✅️完成 · 改样本数（其余设置不动）。

```rust
PathParams::with_max_depth(mut self, max_depth: u32) -> Self
```
✅️完成 · 改最大弹射次数。

```rust
PathParams::with_t_min(mut self, t_min: f64) -> Self
```
✅️完成 · 改射线起点偏移。

```rust
PathParams::with_roulette_start(mut self, bounce: u32) -> Self
```
✅️完成 · 改俄罗斯轮盘起始弹射次数。

```rust
PathParams::with_seed(mut self, seed: u64) -> Self
```
✅️完成 · 改采样种子。

```rust
PathParams::with_band_rows(mut self, band_rows: u32) -> Self
```
✅️完成 · 改分带高度（行）。

```rust
PathParams::with_threads(mut self, threads: usize) -> Self
```
✅️完成 · 改并行线程数。

```rust
PathParams::validate(&self) -> Result<()>
```
✅️完成 · 参数自检：样本数、分带高度必须为正，`t_min` 必须有限且非负。  契约只放数据（§10-3），非零/有限校验按裁定留实现层，故在这里报错。

```rust
PathParams::worker_count(&self) -> usize
```
✅️完成 · 实际使用的线程数（`0` 取运行时核数，至少 1）。

## `l1_geom23_soft::sampling`

文件：`src/04_raytrace/02_sampling.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct SampleStream
```
✅️完成 · 采样序列：确定性 2D 低差异序列（`软光栅.md` §6「路径追踪」）。  零三方底线不许引 `rand`（`00_doc/需求与目标/02_安全性保障.md`），所以自己实现一个 **可复现**的序列：Halton(base 2, 3) + Cranley–Patterson 旋转（旋转量由种子派生）。  口径： - 样本下标从 0 起，同 `(seed, start)` 必得同一串点； - 每个点严格落在 `[0, 1)`，不做抖动分布之外的任何随机化； - 逐像素发送时按 `像素下标 × 每像素样本数 + 样本号` 取起点，保证任意线程切片都一致。 采样流。

```rust
SampleStream::new(seed: u64, start: u64) -> Self
```
✅️完成 · 以 `seed` 为旋转量、从 `start` 号样本开始。

```rust
SampleStream::index(&self) -> u64
```
✅️完成 · 当前样本下标。

```rust
SampleStream::next_2d(&mut self) -> [f64; 2]
```
✅️完成 · 取下一个 2D 样本，落域 `[0, 1)`。

## `l1_geom23_soft::path`

文件：`src/04_raytrace/03_path.rs` · 共 59 条（✅️完成 59 / ❌️骨架 0；类型 8 / 函数 51 / 常量 0 / 再导出 0）

```rust
struct SurfaceMaterial
```
成员：`base_color`, `metallic`, `roughness`, `normal`, `occlusion`, `emissive`, `clearcoat`, `clearcoat_roughness`, `opacity`, `opacity_threshold`, `specular_color`, `use_specular_workflow`, `ior`, `displacement`, `textures`
✅️完成 · 表面材质：与 `geom23_render::material` 的 `PreviewSurface` 同一组通道。  各通道含义照 USD `UsdPreviewSurface`：`base_color` 是反照率（线性、非预乘）， `metallic`/`roughness` 在 0..=1，`occlusion` 是环境光可见度（1 = 完全可见，默认）， `opacity` 与 `opacity_threshold` 决定 alpha 测试穿透。

```rust
SurfaceMaterial::from_preview_inputs(inputs: &PreviewSurfaceInputs) -> Result<Self>
```
✅️完成 · 执行期适配：从契约 [`PreviewSurfaceInputs`] 单向转成着色用材质。  为什么是单向适配而不是共用类型：契约放 USD 规范输入的**数据**（含每通道的可选纹理覆写）， 本库执行期只吃常量色 + 一个着色法线覆盖；两者语义不同，硬合并会把「纹理绑定」塞进着色核。  口径（看板裁定）：本库还没实现的通道**显式报 `Unsupported`，不静默改色**——  - 12 个可着色通道的贴图绑定（基础色 / 自发光 / 金属度 / 粗糙度 / 清漆 / 清漆粗糙度 / 不透明度 / 阈值 / 遮蔽 / 法线 / 镜面色 / 折射率）收进 [`Self::textures`]，由调用方注入 `&dyn TextureSampler` 在命中点逐像素采样（[`Self::resolve_at`]）；未注入时 `render` 入口显式报 `Unsupported`；槽 12 置换贴图同样逐像素采样并解码成位移向量； - `ior` 参与介质 F0：`((ior−1)/(ior+1))²`（默认 1.5 → 0.04）；`use_specular_workflow` 为真时基底 F0 直接取 `specular_color`、基底漫反射取 `base_color`（不再按金属度混）； - `displacement`（置换）逐命中点生效：常量向量 + 槽 12 贴图采样 `(r,g,b)·2−1` 叠加进 [`Self::displacement`]；路径追踪 / 光栅着色把命中点平移后再着色。

```rust
SurfaceMaterial::has_textures(&self) -> bool
```
✅️完成 · 这份材质是否接了任何贴图（`false` = 只吃常量通道，不需要 `TextureSampler`）。

```rust
SurfaceMaterial::resolve_at( &self, shading_normal: Vector3, tangent: Option<Vector3>, uv: [f32; 2], sampler: &dyn TextureSampler, ) -> Result<Self>
```
✅️完成 · 命中点逐像素采样：把 [`Self::textures`] 里已接的绑定按 `uv` 采样成一份执行期材质。  色彩空间解码与通道取路由 [`TextureSampler`] 完成（出参线性、非预乘）；标量通道取 采样值的 `.r`，颜色通道取 `.r/.g/.b`。法线贴图按切线空间 `(r,g,b)·2−1` 解码后 用逐顶点切线基（该面没有切线基 → `Unsupported`，不伪造）转到世界空间写进 `normal`。 句柄未登记 / 已驱逐（采样返回 `None`）显式报 `Unsupported`，不静默回退常量色。

```rust
SurfaceMaterial::resolve_in_place( &mut self, shading_normal: Vector3, tangent: Option<Vector3>, uv: [f32; 2], sampler: &dyn TextureSampler, ) -> Result<()>
```
✅️完成 · 同 [`Self::resolve_at`]，但直接写回 `self`（光栅着色热路径逐像素调用，省掉整份 `SurfaceMaterial`（含 13 个纹理位）的二次复制；语义与 [`Self::resolve_at`] 完全一致）。

```rust
struct LobeProbabilities
```
成员：`coat`, `specular`, `diffuse`
✅️完成 · 三瓣的选择概率：清漆 / 基底镜面 / 基底漫反射（之和恒为 1，逐瓣抽样时权重再除本瓣概率）。

```rust
SurfaceMaterial::diffuse(color: Color4) -> Self
```
✅️完成 · 纯漫反射材质（`color` 当基础色，粗糙度 0.9）。

```rust
SurfaceMaterial::metal(color: Color4, roughness: f32) -> Self
```
✅️完成 · 纯金属材质。

```rust
SurfaceMaterial::emissive(color: Color4) -> Self
```
✅️完成 · 自发光材质（不参与光照）。

```rust
SurfaceMaterial::is_alpha_tested(&self) -> bool
```
✅️完成 · 是否被 alpha 测试穿透（`opacity` 低于阈值即不可见）。

```rust
SurfaceMaterial::lobe_probabilities(&self) -> LobeProbabilities
```
✅️完成 · 三瓣（清漆 / 基底镜面 / 基底漫反射）的选择概率，三者之和恒为 1。

```rust
SurfaceMaterial::coat_transmission(&self, n_dot_v: f64) -> f64
```
✅️完成 · 清漆层的透射率：反射掉 `clearcoat × F(θ)` 之后剩下的能量才归基底层。

```rust
struct Surface
```
成员：`a`, `b`, `c`, `material`, `uvs`, `tangents`, `normals`, `vertex_colors`
✅️完成 · 一个三角形表面（几何 + 逐顶点属性 + 材质）。  逐顶点 UV / 切线按契约 `mesh::TriangleAttributes` 的口径收（A/B/C 顺序、`Option` 表达 「这项数据本来就没有」）；执行期**不得**在没有数据时伪造 UV 或切线基。

```rust
Surface::new(a: Point3D, b: Point3D, c: Point3D, material: SurfaceMaterial) -> Self
```
✅️完成 · 只带几何与材质的表面（没有 UV / 切线 / 顶点法线 / 顶点色）。

```rust
Surface::from_triangle_attributes( attributes: &TriangleAttributes, materials: &[SurfaceMaterial], ) -> Result<Vec<Self>>
```
✅️完成 · 吃契约交接的逐三角形属性（[`TriangleAttributes`]）与逐三角材质，展开成本层表面表。  契约已保证三个数组内部长度一致，但「属性表」与「材质表」是一对调用方给的并列数组， 长度不符时显式报 `Unsupported`（不按较短的那边截断，也不补默认材质）； `uvs` / `tangents` 缺席的三角形对应项保持 `None`，消费方不得伪造。

```rust
Surface::with_uvs(mut self, uvs: [[f32; 2]; 3]) -> Self
```
✅️完成 · 挂上逐顶点 UV（链式构造用）。

```rust
Surface::with_tangents(mut self, tangents: [[f32; 4]; 3]) -> Self
```
✅️完成 · 挂上逐顶点切线（链式构造用）。

```rust
Surface::with_normals(mut self, normals: [[f32; 3]; 3]) -> Self
```
✅️完成 · 挂上逐顶点着色法线（链式构造用；三个顶点各一条，朝向应与面绕序一致）。

```rust
Surface::with_vertex_colors(mut self, colors: [[f32; 3]; 3]) -> Self
```
✅️完成 · 挂上逐顶点颜色（链式构造用；线性 RGB，三个顶点各一份，渲染时乘到材质基色上）。

```rust
Surface::vertex_color_at(&self, bary: [f64; 3]) -> Option<[f32; 3]>
```
✅️完成 · 按重心坐标插值顶点色（线性 RGB）；该面没有顶点色时返回 `None`（不伪造白色）。

```rust
Surface::diffuse(a: Point3D, b: Point3D, c: Point3D, color: Color4) -> Self
```
✅️完成 · 漫反射三角形（常用捷径）。

```rust
Surface::uv_at(&self, bary: [f64; 3]) -> Option<[f32; 2]>
```
✅️完成 · 按重心坐标插值 UV；该面没有 UV 时返回 `None`（不编造 `(0,0)`）。

```rust
Surface::tangent_at(&self, bary: [f64; 3]) -> Option<[f32; 4]>
```
✅️完成 · 按重心坐标插值切线；该面没有切线基时返回 `None`。

```rust
Surface::normal(&self) -> Option<Vector3>
```
✅️完成 · 几何法线（未定向）；退化三角形返回 `None`。

```rust
Surface::shading_normal(&self) -> Option<Vector3>
```
✅️完成 · 着色法线：材质给了就用材质的，否则用几何的。

```rust
Surface::normal_at(&self, bary: [f64; 3]) -> Option<Vector3>
```
✅️完成 · 命中点着色法线（带重心插值）：有逐顶点法线就按 `bary` 加权归一化（光滑着色，如球面）， 没有（或插值退化）退回几何面法线（平面着色）。

```rust
Surface::shading_normal_at(&self, bary: [f64; 3]) -> Option<Vector3>
```
✅️完成 · 命中点着色法线（材质常量法线优先，其次逐顶点法线插值，最后几何面法线）。

```rust
Surface::bounds(&self) -> Option<BBox3D>
```
✅️完成 · 三角形自身的包围盒（求交预筛用）。

```rust
struct DirectionalLight
```
成员：`direction`, `color`
✅️完成 · 一盏附加的平行光（[`Lighting::extra_lights`] 的条目，口径与主光相同）。

```rust
struct Lighting
```
成员：`direction`, `color`, `extra_lights`, `ambient`, `background`
✅️完成 · 光照与背景：主方向光 + 附加方向光表 + 常量环境 + 天空色。

```rust
struct RayHit
```
成员：`surface`, `t`, `bary`, `uv`
✅️完成 · 一次命中。

```rust
struct TraceScene
```
✅️完成 · 一个待追踪的场景。

```rust
TraceScene::new(surfaces: Vec<Surface>, lighting: Lighting) -> Self
```
✅️完成 · 由表面与光照建场景（同时预算每颗三角形的包围盒并按缺省 [`Opts`] 建 BVH）。

```rust
TraceScene::new_with_bvh(surfaces: Vec<Surface>, lighting: Lighting, bvh_opts: Opts) -> Self
```
✅️完成 · 同 [`Self::new`]，但由调用方指定 BVH 构建选项（引擎参数表 `09_renderer/01_parameter.rs` 的 `BVH_*` 常量经此接通 `geom23_math::bvh::Opts`，不在这里另存一份默认值）。

```rust
TraceScene::with_area_lights(mut self, area_lights: Vec<AreaLight>) -> Self
```
✅️完成 · 附加物理灯表（球 / 矩形 / 圆盘 / 柱面灯；NEE 与阴影采样用）；空表表示只有方向光。

```rust
TraceScene::area_lights(&self) -> &[AreaLight]
```
✅️完成 · 物理灯表。

```rust
TraceScene::surfaces(&self) -> &[Surface]
```
✅️完成 · 表面表。

```rust
TraceScene::surfaces_mut(&mut self) -> &mut [Surface]
```
✅️完成 · 可变表面表：动画刚体帧只改顶点与面角法线时使用。  改完必须调用 [`Self::refresh_geometry`] 同步包围盒、阴影边表并做 BVH 重拟合； 增删三角形、改材质或 UV/切线（拓扑/属性布局变化）时不应走这条路径，应整体重建 [`TraceScene`]（`Bvh::refit` 只在拓扑不变时有效）。

```rust
TraceScene::update_rigid_triangle( &mut self, index: usize, a: Point3D, b: Point3D, c: Point3D, normals: Option<[[f32; 3]; 3]>, )
```
✅️完成 · 顶点/法线原地更新时，同步刷新该三角形的包围盒与 f32 阴影边（一次遍历内完成， 避免更新后再回头重读整个 `Surface`）。  调用方需按三角形顺序、且在 `surfaces()` 长度不变（刚体变换）时使用；全部更新完后 调用 [`Self::refit_bvh`]。若三角形数量或拓扑变化，请整体重建场景。

```rust
TraceScene::update_rigid_vertices( &mut self, index: usize, a: Point3D, b: Point3D, c: Point3D, normals: Option<[[f32; 3]; 3]>, )
```
✅️完成 · 只原地更新世界顶点与面角法线，不重算包围盒 / 紧凑阴影边 / BVH。  适用于调用方另有与当前光照方向绑定的候选网格（如光栅方向光光空间网格），或 随后会立即做完整派生刷新的场景。调用后 [`Self::bvh_valid`] 为 `false`： [`Self::occluded`] / [`Self::occluded_until`] / [`Self::hit_from`] 会改走线性精确求交； 若仍需 BVH 加速，请在更新后调用 [`Self::refit_bvh`]（或 [`Self::refresh_geometry`]）。

```rust
TraceScene::mark_geometry_dirty(&mut self)
```
✅️完成 · 标记几何派生结构（包围盒、阴影边、BVH）已过期。  并行只写 `surfaces` 顶点时使用：写入结束后调用一次，避免逐三角形置位。

```rust
TraceScene::refit_bvh(&mut self) -> bool
```
✅️完成 · 刚体顶点更新完成后，按新包围盒自底向上重拟合 BVH（拓扑不变）。  返回 `true` 表示成功；返回 `false` 表示树为空或图元数与建树时不一致，调用方必须 整体重建。逐三角形包围盒/阴影边已由 [`Self::update_rigid_triangle`] 同步。

```rust
TraceScene::refresh_geometry(&mut self) -> bool
```
✅️完成 · 顶点/法线原地更新后，重算全部包围盒与阴影紧凑边，并按新包围盒做 BVH 重拟合。  适用于无法逐三角形同步派生数据的调用方；热路径（动画每帧）优先用 [`Self::update_rigid_triangle`] + [`Self::refit_bvh`]，少一遍表面遍历。 返回 `false` 表示三角形数量与建树时不一致（或树为空），调用方必须整体重建场景。

```rust
TraceScene::surface_bounds(&self) -> &[BBox3D]
```
✅️完成 · 每颗三角形的包围盒（与 `surfaces` 同序）。

```rust
TraceScene::lighting(&self) -> &Lighting
```
✅️完成 · 光照参数。

```rust
TraceScene::hit(&self, ray: &Ray3D) -> Option<RayHit>
```
✅️完成 · 最近命中；全部不相交返回 `None`。

```rust
TraceScene::hit_from(&self, ray: &Ray3D, t_min: f64) -> Option<RayHit>
```
✅️完成 · 最近命中，`t` 必须大于 `t_min`（自交规避）。  走 [`Bvh::nearest`] 的无分配近端剪枝遍历（栈上定长栈，不再为每条射线收集并排序 候选 `Vec`）；同 `t` 平局恒取最小下标（快照可复现），闭包拿到当前最优 `t` 剪枝。

```rust
TraceScene::occluded(&self, ray: &Ray3D, t_min: f64) -> bool
```
✅️完成 · 这条射线是否被任何表面挡住（阴影射线用）。  走 [`Bvh::any`] 的无分配遍历：命中任意一颗三角形即早退（不再收集并排序整个 候选集合）；命中判定仍是精确三角形求交，不拿包围盒命中冒充遮挡。

```rust
TraceScene::occluded_until(&self, ray: &Ray3D, t_min: f64, t_max: f64) -> bool
```
✅️完成 · 同 [`Self::occluded`]，但只认 `t_min < t ≤ t_max` 区间的遮挡（有限距离灯：到灯之前 有面挡住才算，越过灯面不算；与 V2 `shadow` 的 `tMax = dist − margin` 同口径）。

```rust
struct PinholeCamera
```
成员：`origin`, `forward`, `right`, `up`, `horizontal_fov_deg`
✅️完成 · 针孔相机：契约 §2.1 的「看 −Z、+Y 上、+X 右、水平视场角」。

```rust
PinholeCamera::new(origin: Point3D, forward: Vector3, up: Vector3, horizontal_fov_deg: f64) -> Self
```
✅️完成 · 由位置、前向、上向与水平视场角构造（内部正交归一化）。

```rust
PinholeCamera::ray(&self, extent: Extent2D, x: f64, y: f64) -> Ray3D
```
✅️完成 · 由像素坐标（可带亚像素抖动）生成射线。  `x / y` 是像素坐标，`y` 向下（§2.6）；亚像素位置直接落在 `[0, 1)` 内即可。

```rust
PinholeCamera::ray_with_dof( &self, extent: Extent2D, x: f64, y: f64, aperture: f64, focus_dist: f64, stream: &mut SampleStream, ) -> Ray3D
```
✅️完成 · 带薄透镜景深的像素射线（迁自 V2 `CameraV2::rayWithInv` 的 DOF 口径）。  `aperture <= 0` 时直接退化为 [`Self::ray`]；开光圈时在单位圆盘上取一点作镜头偏移， 射线从 `origin + lens` 指向对焦平面上同一条针孔射线对应的点（`focus_dist` 米）。 每次调用消耗一组 2D 采样（`stream.next_2d()`），与路径采样流同源可复现。

```rust
trace_ray(scene: &TraceScene, ray: &Ray3D, params: &PathParams) -> Color4
```
✅️完成 · 单条射线的着色结果（自带一条采样流，`seed` 取自参数）。

```rust
trace_ray_with( scene: &TraceScene, ray: &Ray3D, params: &PathParams, stream: &mut SampleStream, ) -> Color4
```
✅️完成 · 单条射线的着色结果，采样流由调用方给（逐像素/逐样本/逐弹射唯一）。

```rust
trace_ray_with_sampler( scene: &TraceScene, ray: &Ray3D, params: &PathParams, stream: &mut SampleStream, sampler: Option<&dyn TextureSampler>, ) -> Color4
```
✅️完成 · 同 [`trace_ray_with`]，另收调用方注入的 [`TextureSampler`]（命中点逐像素采样材质贴图）。  `sampler` 为 `None` 时只吃常量通道；带贴图的材质在 `None` 下路径零贡献（`render` / `render_with_sampler` 这类返回 `Result` 的入口会先在入口显式报 `Unsupported`）。

```rust
render( scene: &TraceScene, camera: &PinholeCamera, params: &PathParams, extent: Extent2D, ) -> Result<ColorTarget>
```
✅️完成 · 渲染整帧到一张颜色目标（只吃常量材质通道；场景带贴图 → 显式 `Unsupported`）。  分带并行，按带序拼回；同 `(seed, params)` 下线程数不改变任何像素值。

```rust
render_with_sampler( scene: &TraceScene, camera: &PinholeCamera, params: &PathParams, extent: Extent2D, sampler: Option<&dyn TextureSampler>, ) -> Result<ColorTarget>
```
✅️完成 · 同 [`render`]，另收调用方注入的 [`TextureSampler`]（材质贴图逐像素采样）。  缺注入 / 句柄未登记 / 带贴图的面缺 UV / 法线贴图缺切线基 → 入口显式报 `Unsupported`， 不静默回退常量色。

```rust
render_sample_rows_with_sampler( scene: &TraceScene, camera: &PinholeCamera, params: &PathParams, extent: Extent2D, sample: u32, rows: std::ops::Range<u32>, sampler: Option<&dyn TextureSampler>, ) -> Result<Vec<f32>>
```
✅️完成 · 只追**一个样本层**的一段行（`rows` 为全局行号 `[start, end)`）：返回该段原始样本颜色 `f32 RGBA` （长度 `(end - start) × width × 4`，未除以样本数，由调用方累加 / 求均值）。  采样点与 [`render_with_sampler`] 逐位一致：`pixel = y × width + x`， 样本流起点 `(pixel × samples_per_pixel + sample) × (bounces × 2 + 2)`；因此按样本层 / 行片累加 到同一组样本后求均值，与整帧 `render_with_sampler` 同图（仅浮点累加顺序不同）。 `params.band_rows` 是片内并行行带高度（切片逐帧调度时传 `1`，让每行都能分到一条线程）。

## `l1_geom23_soft::denoise`

文件：`src/04_raytrace/04_denoise.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 2 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct DenoiseParams
```
成员：`settings`
✅️完成 · 降噪参数：判据取契约 `DenoiseSettings`（CPU 与 GPU 后处理同源），算法留本库。  契约只放数据、非零/正有限校验留实现层（§10-3），所以 `validate` 仍在这里。

```rust
DenoiseParams::radius(&self) -> u32
```
✅️完成 · 邻域半径（像素）。

```rust
DenoiseParams::sigma_spatial(&self) -> f64
```
✅️完成 · 空间高斯标准差（像素）。

```rust
DenoiseParams::sigma_color(&self) -> f64
```
✅️完成 · 颜色高斯标准差（RGB 欧氏距离）。

```rust
DenoiseParams::iterations(&self) -> u32
```
✅️完成 · 迭代次数。

```rust
DenoiseParams::with_radius(mut self, radius: u32) -> Self
```
✅️完成 · 改邻域半径。

```rust
DenoiseParams::with_sigma_spatial(mut self, sigma_spatial: f64) -> Self
```
✅️完成 · 改空间标准差。

```rust
DenoiseParams::with_sigma_color(mut self, sigma_color: f64) -> Self
```
✅️完成 · 改颜色标准差。

```rust
DenoiseParams::with_iterations(mut self, iterations: u32) -> Self
```
✅️完成 · 改迭代次数。

```rust
DenoiseParams::validate(&self) -> Result<()>
```
✅️完成 · 参数自检。

```rust
DenoiseParams::taps(&self) -> Vec<(i64, i64, f64)>
```
✅️完成 · 一次遍历的权重表：`(dx, dy, 空间权重)`，顺序固定。

```rust
struct DenoiseStats
```
成员：`pixels`, `mean_abs_change`
✅️完成 · 一次降噪的统计（性能面板与验收共用）。

```rust
denoise(target: &mut ColorTarget, params: &DenoiseParams) -> Result<DenoiseStats>
```
✅️完成 · 对整张颜色目标做边缘感知降噪，原地写回。

## `l1_geom23_soft::accumulate`

文件：`src/04_raytrace/05_accumulate.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 1 / 函数 17 / 常量 0 / 再导出 0）

```rust
struct Accumulator
```
✅️完成 · 渐进累积器：累加和缓冲 + 轮数/样本层 + 分片进度 + 诊断读数。

```rust
Accumulator::new() -> Self
```
✅️完成 · 空累积器（首次 [`prepare`](Self::prepare) 时按画幅分配）。

```rust
Accumulator::reset(&mut self)
```
✅️完成 · 清空累加缓冲与全部读数；下次 [`prepare`](Self::prepare) 重新按画幅分配。

```rust
Accumulator::prepare(&mut self, extent: Extent2D) -> bool
```
✅️完成 · 按画幅准备累加缓冲：画幅变了或缓冲为空就清空重建（返回 `true` 表示清过）。

```rust
Accumulator::add_round( &mut self, scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, params: &PathParams, ) -> SoftResult<()>
```
✅️完成 · 追一轮并累进 `sums`：本轮种子 = `params.settings.seed + 已完成轮数`。

```rust
Accumulator::add_round_with_sampler( &mut self, scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, params: &PathParams, sampler: Option<&dyn TextureSampler>, ) -> SoftResult<()>
```
✅️完成 · 同 [`add_round`](Self::add_round)，另收调用方注入的 [`TextureSampler`]（材质贴图逐像素 采样，经 `path::render_with_sampler` 透传）；`None` 时带贴图面按 SDK 口径显式报 `Unsupported`。

```rust
Accumulator::add_sample_rows_with_sampler( &mut self, scene: &TraceScene, camera: &PinholeCamera, extent: Extent2D, params: &PathParams, rows: Range<u32>, sampler: Option<&dyn TextureSampler>, ) -> SoftResult<()>
```
✅️完成 · 只追**一个样本层的一段行**并累进 `sums`（连续分片要求 `rows.start == partial_rows`）。  - 轮内样本下标为 `pass_sample`，轮种子为 `params.seed + 已完成轮数`，与整轮采样逐位一致； - 每完成一整层（`rows.end == height`）`samples += 1`，一层内样本追满后 `rounds += 1`； - 返回 `Ok(())`；行范围不连续、越界、未 `prepare` 或画幅不符时返回契约错误。

```rust
Accumulator::resolve(&self) -> SoftResult<ColorTarget>
```
✅️完成 · 解析：累加和 ÷ 已完成样本层数 → 均值 [`ColorTarget`]。  分片累积进行中也可解析：已追到的行除以 `samples + 1`，其余行除以 `samples`（为 0 时填背景色）； 没有任何进展（没完成轮也没有未完成分片）返回 [`SoftError::NoRounds`]。

```rust
Accumulator::resolve_rows(&self, rows: Range<u32>) -> SoftResult<Vec<f32>>
```
✅️完成 · 只解析一段行的均值颜色（`rows` 为全局行号）：返回 `(end - start) × width × 4` 个 `f32`。  供引擎在分片累积后**增量**更新输出图（只重算刚追到的行，避免整帧解析与拷贝）。

```rust
Accumulator::rounds(&self) -> u32
```
✅️完成 · 已完成轮数。

```rust
Accumulator::rays(&self) -> u64
```
✅️完成 · 累计射线（估算上界）。

```rust
Accumulator::samples(&self) -> u64
```
✅️完成 · 累计样本数（每像素已完成样本层数）。

```rust
Accumulator::last_round_ms(&self) -> f64
```
✅️完成 · 最近一次切片 / 整轮耗时（毫秒）。

```rust
Accumulator::covered(&self) -> u64
```
✅️完成 · 最近一轮（或当前未完成样本层已追部分）覆盖像素数。

```rust
Accumulator::partial_rows(&self) -> u32
```
✅️完成 · 当前未完成样本层已追到的行数（`0` 表示无进行中分片）。

```rust
Accumulator::has_progress(&self) -> bool
```
✅️完成 · 是否已有任何可解析进展（至少完成一个样本层或追到部分行）。

```rust
Accumulator::sums(&self) -> &[f32]
```
✅️完成 · 累加和（`w × h × 4`）。

```rust
Accumulator::extent(&self) -> Extent2D
```
✅️完成 · 当前累积画幅。

## `l1_geom23_soft::lights`

文件：`src/04_raytrace/06_lights.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct LightCone
```
成员：`cone_angle_deg`
✅️完成 · 锥形整形（USD `Shaping`；迁自 V2 `Lamp::sample` 的锥外拒光口径）：只要外锥半角余弦。

```rust
LightCone::new(cone_angle_deg: f64) -> Self
```
✅️完成 · 由外锥半角（度）构造。

```rust
LightCone::outer_cos(&self) -> f64
```
✅️完成 · 外锥半角余弦（角度夹到 `0.01°..=180°`）。

```rust
enum AreaLightKind
```
成员：`Sphere`, `Rect`, `Disk`, `Cylinder`
✅️完成 · 物理灯的形状与位姿（只列需要采样的几何量；穹顶灯与平行光不进本表）。

```rust
struct AreaLight
```
成员：`kind`, `color`, `diffuse`, `specular`, `shaping`
✅️完成 · 一盏物理灯（颜色 / 强度已折进 `color`；`diffuse`/`specular` 为 USD 两瓣权重，默认 1）。

```rust
struct AreaLightSample
```
成员：`direction`, `distance`, `delta`, `pdf`, `radiance`
✅️完成 · 一次灯采样（NEE 用）：从着色点朝 `direction` 走到灯。  - 面光：`radiance` 是灯面辐射亮度 `L_e`，`pdf` 是立体角密度 `d² / (A·cos_l)`，直接光系数取 `radiance / pdf`； - 球光（delta 点光）：`radiance` 已含 `1/d²` 衰减，`pdf = 1`、`delta = true`。

```rust
AreaLight::sample(&self, origin: Point3D, xi: [f64; 2]) -> Option<AreaLightSample>
```
✅️完成 · 从着色点 `origin` 按随机数 `xi∈[0,1)²` 采一次灯。  返回 `None`：灯与着色点退化重合、灯背面（`cos_l ≤ 0`）、球光在 Shaping 锥外、 或（柱面光）着色点在柱截面内 / 落在不可见弧段。

```rust
AreaLight::pdf(&self, origin: Point3D, direction: Vector3) -> f64
```
✅️完成 · 从着色点 `origin` 朝 `direction` 命中灯的立体角 pdf（面光同式反算；球光为 0）。

```rust
AreaLight::representative(&self, origin: Point3D) -> Option<AreaLightSample>
```
✅️完成 · 确定性代表采样（软光栅逐像素近似用）：矩形取面心、圆盘取盘心、柱面取正对着色点的最近侧点、 球光取球心；与 [`Self::sample`] 同一套衰减与 Shaping 口径。

## `l1_geom23_soft::parallel`

文件：`src/05_parallel/01_split.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
bands(height: u32, band_rows: u32) -> Result<Vec<Range<u32>>>
```
✅️完成 · 按 `band_rows` 行一条，切出覆盖 `height` 的行带。

```rust
map_bands<T, F>(bands: &[Range<u32>], threads: usize, map: F) -> Result<Vec<T>> where T: Send, F: Fn(usize, Range<u32>) -> T + Sync,
```
✅️完成 · 逐带映射，按带序拼回一个 `Vec<T>`。  `threads <= 1` 直接顺序跑（确定性基线）；否则按带序切块、每块一条作用域线程。 无论几线程，返回值顺序都与 `bands` 一致。

## `l1_geom23_soft::soft_backend`

文件：`src/06_device/01_soft_backend.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct SubmissionRecord
```
成员：`z_order`, `renderer`, `tag`
✅️完成 · 一次提交的记账。

```rust
struct SoftBackend
```
✅️完成 · CPU 后端。

```rust
SoftBackend::new() -> Self
```
✅️完成 · 新建。

```rust
SoftBackend::submissions(&self) -> u64
```
✅️完成 · 累计提交次数。

```rust
SoftBackend::last(&self) -> Option<SubmissionRecord>
```
✅️完成 · 最近一次提交的记账。

```rust
SoftBackend::skipped_frames(&self) -> u32
```
✅️完成 · 本后端从未丢帧（同步执行）。

## `l1_geom23_soft::buffers`

文件：`src/06_device/02_buffers.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 1 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct PixelBufferStore
```
✅️完成 · 句柄 → 颜色目标。

```rust
PixelBufferStore::new() -> Self
```
✅️完成 · 空表。

```rust
PixelBufferStore::insert(&mut self, target: ColorTarget) -> PixelBufferHandle
```
✅️完成 · 登记一张颜色目标，返回句柄。

```rust
PixelBufferStore::get(&self, handle: PixelBufferHandle) -> Option<&ColorTarget>
```
✅️完成 · 按句柄取。

```rust
PixelBufferStore::get_mut(&mut self, handle: PixelBufferHandle) -> Option<&mut ColorTarget>
```
✅️完成 · 按句柄取（可写）。

```rust
PixelBufferStore::remove(&mut self, handle: PixelBufferHandle) -> Option<ColorTarget>
```
✅️完成 · 移除并交回目标。

```rust
PixelBufferStore::len(&self) -> usize
```
✅️完成 · 表里还有几张。

```rust
PixelBufferStore::is_empty(&self) -> bool
```
✅️完成 · 是否空表。

```rust
PixelBufferStore::export(&self, handle: PixelBufferHandle, desc: &PixelBufferDesc) -> Option<Vec<u8>>
```
✅️完成 · 按契约描述导出（像素描述 + 线性 f32 字节），供 io / 比对侧使用。  `desc` 由调用方给：契约要求「字节按 `desc` 解释」，本模块不猜格式。 目前只支持 `f32` × 4 通道（CPU 基线的原生口径），别的档返回 `None`，不静默转格式。

