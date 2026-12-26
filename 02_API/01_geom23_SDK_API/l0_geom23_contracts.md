# l0_geom23_contracts API

模块 54 个 / 函数 274 个 / 类型 275 个 / 常量 34 个 / 再导出 1 个；✅️完成 583 条 / ❌️骨架 1 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l0_geom23_contracts::base`](#l0_geom23_contractsbase) | 22 | 22 | 0 | 10 | 7 | 5 | 0 |
| [`l0_geom23_contracts::error`](#l0_geom23_contractserror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l0_geom23_contracts::space`](#l0_geom23_contractsspace) | 16 | 16 | 0 | 6 | 8 | 2 | 0 |
| [`l0_geom23_contracts::color`](#l0_geom23_contractscolor) | 5 | 5 | 0 | 4 | 1 | 0 | 0 |
| [`l0_geom23_contracts::logger`](#l0_geom23_contractslogger) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l0_geom23_contracts::font`](#l0_geom23_contractsfont) | 10 | 10 | 0 | 5 | 5 | 0 | 0 |
| [`l0_geom23_contracts::surface`](#l0_geom23_contractssurface) | 17 | 17 | 0 | 6 | 10 | 1 | 0 |
| [`l0_geom23_contracts::window`](#l0_geom23_contractswindow) | 9 | 9 | 0 | 6 | 2 | 1 | 0 |
| [`l0_geom23_contracts::input`](#l0_geom23_contractsinput) | 14 | 14 | 0 | 11 | 3 | 0 | 0 |
| [`l0_geom23_contracts::ime`](#l0_geom23_contractsime) | 3 | 3 | 0 | 2 | 1 | 0 | 0 |
| [`l0_geom23_contracts::input_capture`](#l0_geom23_contractsinput_capture) | 15 | 15 | 0 | 7 | 8 | 0 | 0 |
| [`l0_geom23_contracts::clock`](#l0_geom23_contractsclock) | 11 | 11 | 0 | 4 | 7 | 0 | 0 |
| [`l0_geom23_contracts::fs`](#l0_geom23_contractsfs) | 13 | 13 | 0 | 4 | 9 | 0 | 0 |
| [`l0_geom23_contracts::frame`](#l0_geom23_contractsframe) | 22 | 21 | 1 | 12 | 10 | 0 | 0 |
| [`l0_geom23_contracts::hit`](#l0_geom23_contractshit) | 6 | 6 | 0 | 5 | 1 | 0 | 0 |
| [`l0_geom23_contracts::pixel`](#l0_geom23_contractspixel) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l0_geom23_contracts::present`](#l0_geom23_contractspresent) | 7 | 7 | 0 | 3 | 4 | 0 | 0 |
| [`l0_geom23_contracts::reactive`](#l0_geom23_contractsreactive) | 10 | 10 | 0 | 4 | 6 | 0 | 0 |
| [`l0_geom23_contracts::render`](#l0_geom23_contractsrender) | 20 | 20 | 0 | 12 | 7 | 1 | 0 |
| [`l0_geom23_contracts::layer`](#l0_geom23_contractslayer) | 23 | 23 | 0 | 10 | 9 | 4 | 0 |
| [`l0_geom23_contracts::edit`](#l0_geom23_contractsedit) | 7 | 7 | 0 | 2 | 5 | 0 | 0 |
| [`l0_geom23_contracts::text`](#l0_geom23_contractstext) | 9 | 9 | 0 | 5 | 3 | 1 | 0 |
| [`l0_geom23_contracts::anim`](#l0_geom23_contractsanim) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l0_geom23_contracts::job`](#l0_geom23_contractsjob) | 8 | 8 | 0 | 3 | 5 | 0 | 0 |
| [`l0_geom23_contracts::playback`](#l0_geom23_contractsplayback) | 12 | 12 | 0 | 4 | 8 | 0 | 0 |
| [`l0_geom23_contracts::tool`](#l0_geom23_contractstool) | 13 | 13 | 0 | 4 | 9 | 0 | 0 |
| [`l0_geom23_contracts::selection`](#l0_geom23_contractsselection) | 16 | 16 | 0 | 5 | 11 | 0 | 0 |
| [`l0_geom23_contracts::gizmo`](#l0_geom23_contractsgizmo) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l0_geom23_contracts::document`](#l0_geom23_contractsdocument) | 12 | 12 | 0 | 4 | 8 | 0 | 0 |
| [`l0_geom23_contracts::clipboard`](#l0_geom23_contractsclipboard) | 6 | 6 | 0 | 2 | 3 | 0 | 1 |
| [`l0_geom23_contracts::drag_drop`](#l0_geom23_contractsdrag_drop) | 7 | 7 | 0 | 6 | 1 | 0 | 0 |
| [`l0_geom23_contracts::asset`](#l0_geom23_contractsasset) | 9 | 9 | 0 | 5 | 4 | 0 | 0 |
| [`l0_geom23_contracts::gpu_resource`](#l0_geom23_contractsgpu_resource) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l0_geom23_contracts::data_table`](#l0_geom23_contractsdata_table) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |
| [`l0_geom23_contracts::mesh`](#l0_geom23_contractsmesh) | 39 | 39 | 0 | 15 | 24 | 0 | 0 |
| [`l0_geom23_contracts::curve`](#l0_geom23_contractscurve) | 6 | 6 | 0 | 6 | 0 | 0 | 0 |
| [`l0_geom23_contracts::camera`](#l0_geom23_contractscamera) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l0_geom23_contracts::image_codec`](#l0_geom23_contractsimage_codec) | 8 | 8 | 0 | 3 | 5 | 0 | 0 |
| [`l0_geom23_contracts::viz`](#l0_geom23_contractsviz) | 9 | 9 | 0 | 7 | 2 | 0 | 0 |
| [`l0_geom23_contracts::image_diff`](#l0_geom23_contractsimage_diff) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |
| [`l0_geom23_contracts::settings`](#l0_geom23_contractssettings) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l0_geom23_contracts::i18n`](#l0_geom23_contractsi18n) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l0_geom23_contracts::a11y`](#l0_geom23_contractsa11y) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l0_geom23_contracts::diagnostics`](#l0_geom23_contractsdiagnostics) | 12 | 12 | 0 | 4 | 8 | 0 | 0 |
| [`l0_geom23_contracts::theme`](#l0_geom23_contractstheme) | 12 | 12 | 0 | 8 | 4 | 0 | 0 |
| [`l0_geom23_contracts::usd`](#l0_geom23_contractsusd) | 30 | 30 | 0 | 6 | 23 | 1 | 0 |
| [`l0_geom23_contracts::svg`](#l0_geom23_contractssvg) | 5 | 5 | 0 | 2 | 3 | 0 | 0 |
| [`l0_geom23_contracts::material`](#l0_geom23_contractsmaterial) | 18 | 18 | 0 | 10 | 6 | 2 | 0 |
| [`l0_geom23_contracts::light`](#l0_geom23_contractslight) | 3 | 3 | 0 | 2 | 1 | 0 | 0 |
| [`l0_geom23_contracts::skeleton`](#l0_geom23_contractsskeleton) | 7 | 7 | 0 | 6 | 1 | 0 | 0 |
| [`l0_geom23_contracts::brush`](#l0_geom23_contractsbrush) | 11 | 11 | 0 | 5 | 6 | 0 | 0 |
| [`l0_geom23_contracts::node_graph`](#l0_geom23_contractsnode_graph) | 10 | 10 | 0 | 6 | 4 | 0 | 0 |
| [`l0_geom23_contracts::plugin`](#l0_geom23_contractsplugin) | 10 | 10 | 0 | 4 | 6 | 0 | 0 |
| [`l0_geom23_contracts::format`](#l0_geom23_contractsformat) | 27 | 27 | 0 | 7 | 4 | 16 | 0 |

## `l0_geom23_contracts::base`

文件：`src/00_base/01_base.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 10 / 函数 7 / 常量 5 / 再导出 0）

```rust
struct Point2D
```
成员：`x`, `y`
✅️完成 · 契约层自留的标量基元。  contracts 零三方依赖（`00_doc/00_契约.md` §1、§10-1），不能引用 `geom23_math`； 而 §5 的签名需要点、向量、尺寸这类基础量，故在此给出值语义一致的最小数据结构。  只放数据：运算符与算法一律由 `geom23_math` 以自由函数提供（§2.2）， 本模块任何类型都不实现算术 trait。  注：本模块在 `00_doc/00_契约.md` §0 与 §4 中登记为「基元」层，签名见 §5 `base`。 二维点（数学空间，Y 向上；2D 画布的 Y 向下见 §2.6）。

```rust
struct Point3D
```
成员：`x`, `y`, `z`
✅️完成 · 三维点（齐次 w = 1，见 §2.2）。

```rust
struct Vector3
```
成员：`x`, `y`, `z`
✅️完成 · 三维方向（齐次 w = 0，见 §2.2）。

```rust
const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0, }
```
✅️完成 · 原点 `(0, 0, 0)`。

```rust
const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0, }
```
✅️完成 · 零向量 `(0, 0, 0)`。

```rust
struct Ray3D
```
成员：`origin`, `direction`
✅️完成 · 射线：命中测试的输入（§5 `hit`）。

```rust
struct Quat
```
成员：`w`, `x`, `y`, `z`
✅️完成 · 四元数 `(w, x, y, z)`，Hamilton 乘法、单位四元数（§2.2）。  只存不算：归一化、乘法、与矩阵互转由 `geom23_math` 提供。

```rust
struct Color4
```
成员：`r`, `g`, `b`, `a`
✅️完成 · 线性 RGBA 颜色，分量 0..=1，**非预乘**（§2.3）。  家族内一切「一个颜色」都用它；sRGB 编码值只在 io / Present 边界出现。

```rust
const TRANSPARENT: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 0.0, }
```
✅️完成 · 全透明。

```rust
const WHITE: Self = Self { r: 1.0, g: 1.0, b: 1.0, a: 1.0, }
```
✅️完成 · 不透明白。

```rust
const BLACK: Self = Self { r: 0.0, g: 0.0, b: 0.0, a: 1.0, }
```
✅️完成 · 不透明黑。

```rust
Color4::new(r: f32, g: f32, b: f32, a: f32) -> Self
```
✅️完成 · 全分量构造。

```rust
Color4::mix(self, other: Self, t: f32) -> Self
```
✅️完成 · 分量线性插值（`t` 夹到 0..=1，四通道一起插；线性空间直接插即可，不做 sRGB 往返）。  这是全仓唯一的一份颜色混色定义：主题派生（hover / disabled）、过渡与合成都转发它。

```rust
Color4::lift_toward(self, target: Self, amount: f32) -> Self
```
✅️完成 · 朝 `target` 靠 `amount`（0..=1），**alpha 保持自身**：不透明色提亮 / 压暗不会变半透明。

```rust
Color4::with_alpha(self, alpha: f32) -> Self
```
✅️完成 · 只换 alpha（`alpha` 夹到 0..=1）。

```rust
Color4::scale_alpha(self, factor: f32) -> Self
```
✅️完成 · 按系数缩放 alpha（`factor` 夹到 0..=1，用于「这条 token 再淡一档」）。

```rust
Color4::capped_alpha(self, limit: f32) -> Self
```
✅️完成 · alpha 上限裁剪（淡出但不改成半透明以上的值）。

```rust
struct Extent2D
```
成员：`width`, `height`
✅️完成 · 像素尺寸。

```rust
struct Extent3D
```
成员：`width`, `height`, `depth`
✅️完成 · 三维尺寸（体素、体积纹理、包围盒尺寸）。

```rust
struct BBox3D
```
成员：`min`, `max`
✅️完成 · 轴对齐包围盒，家族空间（Y 上、右手、米，§2.1）。  CI 禁令 6 要求「非默认 stage 经 `to_family` 后的包围盒与 usdview 一致」， 校验两侧都用本类型比较，不各写一份。

```rust
struct Rect2D
```
成员：`x`, `y`, `width`, `height`
✅️完成 · 轴对齐矩形，坐标单位由调用方约定（§2.6：2D 为像素、Y 向下）。

```rust
Rect2D::transformed(&self, transform: &crate::space::AffineTransform) -> Self
```
✅️完成 · 把本矩形的四个角映射过去再取 min / max；唯一入口，调用方不再手写「四角 + 并」。

## `l0_geom23_contracts::error`

文件：`src/01_foundation/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum ContractError
```
成员：`StaleGeneration`, `Unsupported`, `Backend`, `Io`
✅️完成 · 跨 crate 传递的唯一错误类型。  契约层不做错误分类学：能落到这四档就够，细分留给实现方的内部错误。

```rust
type Result<T> = core::result::Result<T, ContractError>
```
✅️完成 · 契约层的统一返回类型。

## `l0_geom23_contracts::space`

文件：`src/01_foundation/02_space.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 6 / 函数 8 / 常量 2 / 再导出 0）

```rust
enum UpAxis
```
成员：`Y`, `Z`
✅️完成 · 上轴。

```rust
enum Handedness
```
成员：`RightHanded`, `LeftHanded`
✅️完成 · 手性（对应 `UsdGeomGprim.orientation`）。

```rust
enum ForwardAxis
```
成员：`NegZ`, `PosZ`, `NegY`, `PosY`
✅️完成 · 场景正面朝向。  与相机视线相反：USD 的 `UsdGeomCamera` 看向 −Z，所以正面是 +Z。  依据（裁定「先看 USD 有没有标准，有就按 USD」）：`UsdGeom` 明文规定右手系、 up = +Y、right = +X、相机前向 = −Z；stage 上只多一个 `upAxis`（Y / Z）。 所以这里**只开 Z / Y 两组**，不加 `NegX` / `PosX`：UE 的「前 +X」不是 USD 标准， 跨家族时用 [`from_family`] 显式转，不在契约里多开变体。

```rust
enum EulerOrder
```
成员：`Xyz`
✅️完成 · 欧拉顺序。  USD 的 `UsdGeomXformable` 固定 `rotateXYZ`，其它顺序不进契约， 边界遇到时返回 [`ContractError::Unsupported`]。

```rust
struct SpaceConvention
```
成员：`up_axis`, `meters_per_unit`, `kilograms_per_unit`, `handedness`, `forward`, `euler`, `time_codes_per_frame`, `frames_per_second`
✅️完成 · 一份 stage / 文档声明的空间约定。  字段与 `UsdGeom` 的 stage 元数据一一对应：`upAxis`、`metersPerUnit`、 `kilogramsPerUnit`、`timeCodesPerSecond`、`framesPerSecond`。

```rust
const USD_DEFAULT: SpaceConvention = …
```
✅️完成 · 家族规范：USD 规范的一致子集，单位取米、千克（§2.1），帧率 24（§2.5）。  注意 USD 的 stage 默认 `metersPerUnit = 0.01`；家族规范取米， 因此读入默认 stage 时单位步进为 0.01，仍然只走一次边界转换。

```rust
struct AffineTransform([[f64; 4]; 4])
```
✅️完成 · 行主序 4×4 仿射矩阵，行向量左乘 `p' = p * M`，平移在第 4 行（§2.2）。  与 `GfMatrix4d` 对齐，避免边界转置。矩阵运算由 `geom23_math` 提供。

```rust
const IDENTITY: Self = Self([ [1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0], ])
```
✅️完成 · 单位阵。

```rust
AffineTransform::from_rows(rows: [[f64; 4]; 4]) -> Self
```
✅️完成 · 由行主序 4×4 数据构造。

```rust
AffineTransform::rows(self) -> [[f64; 4]; 4]
```
✅️完成 · 取出行主序 4×4 数据。

```rust
AffineTransform::multiply(&self, rhs: &Self) -> Self
```
✅️完成 · 乘法：`self * rhs`。  口径与契约 §2.2 一致——**行主序、行向量左乘**，`A * B` 表示「先 A 后 B」， 平移在 `rows[3][0..3]`。2D 仿射只用前两列，第 3 列与最后一行照单位阵填。

```rust
AffineTransform::apply(&self, point: Point2D) -> Point2D
```
✅️完成 · 把一个点映射过去（行向量左乘 `p' = p * M`，`w = 1`）。  只取前两列 —— 这是 2D 仿射的口径；齐次项与第 3 列不参与， 免得 3D 的 `z` 混进 2D 结果。

```rust
AffineTransform::inverse(&self) -> Option<Self>
```
✅️完成 · 求逆；奇异（或含非有限分量）返回 `None`，不返回垃圾矩阵。  只求 2D 仿射子块（左上 2×2 + 平移两格）：`det == 0` 即不可逆。

```rust
to_family(from: &SpaceConvention) -> Result<AffineTransform>
```
✅️完成 · 把 `from` 约定下的数据转换到家族空间。  步进固定为：单位 → 上轴 → 前向 → 手性（§2.1）；每一步都是可交换的纯线性项， 前向只在归一后正面落到 −Z 时补一次 180° 偏航。

```rust
from_family(to: &SpaceConvention) -> Result<AffineTransform>
```
✅️完成 · 把家族空间数据转换到 `to` 声明的约定；与 [`to_family`] 互为逆。

```rust
flip_y_2d(height: f64) -> AffineTransform
```
✅️完成 · 把平面坐标 `(x, y)` 组成的二维点从家族空间 Y 向上翻到 2D 画布 Y 向下（§2.6）。  只在 ui_scene / 2D 图层的合成边界调用，禁止在画布内部随意翻转。

## `l0_geom23_contracts::color`

文件：`src/01_foundation/03_color.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 4 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum ColorSpace
```
成员：`Srgb`, `Linear`, `Raw`, `Auto`
✅️完成 · 色彩契约（Stable，`00_doc/00_契约.md` §2.3）。  口径：计算一律线性；文档 alpha 非预乘，GPU 纹理内部可预乘； 显示编码统一在 Present 阶段做一次。 像素色彩空间标签。

```rust
struct PixelColor
```
成员：`space`, `premultiplied`
✅️完成 · 一块像素数据的色彩描述。

```rust
struct ConversionId(pub u64)
```
✅️完成 · 一次色彩转换的句柄，由实现方分配，调用方只做比较与引用。

```rust
trait ColorConvert
```
✅️完成 · 色彩转换登记表：渲染与图像之间唯一的口子。

```rust
ColorConvert::request(&mut self, src: PixelColor, dst: PixelColor) -> ConversionId
```
✅️完成 · 申请一次 `src → dst` 的转换，返回可缓存的句柄。

## `l0_geom23_contracts::logger`

文件：`src/01_foundation/04_logger.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum Level
```
成员：`Trace`, `Debug`, `Info`, `Warn`, `Error`
✅️完成 · 日志契约（Stable）。  契约只给「能记」与「能打标记」两件事；后端、格式化、落盘都在实现方。 日志级别，与 `tracing` 的常用 5 档对齐。

```rust
trait Logger
```
✅️完成 · 日志接收方。

```rust
Logger::log(&self, level: Level, target: &str, msg: &str)
```
✅️完成 · 记录一条日志，`target` 为模块路径。

```rust
Logger::mark(&self, name: &str)
```
✅️完成 · 打一个性能标记，供 step_log 一类工具对齐；不参与日志过滤。

## `l0_geom23_contracts::font`

文件：`src/01_foundation/05_font.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 5 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct FaceId(pub u32)
```
✅️完成 · 字体契约（Stable）。  「三端字体回退」的唯一交换点：platform 枚举与解析字体面， `text` / `ui` / `scene2d` / `scene3d` 只按 [`FallbackChain`] 取面，不各自扫系统。  口径（§2.6 UI 约定）：字号、行高、度量一律逻辑单位，换算由 `dpi` 在平台侧完成； 具体字形缓存、shaping、栅格化留在 `geom23_text`。 一个具体字体面的编号，由 [`FontProvider`] 分配，跨 crate 只传递与比较。

```rust
struct FallbackChain
```
成员：`families`
✅️完成 · 字体回退链：第一项首选，逐项回落；空链表示平台默认字体。

```rust
FallbackChain::single(family: impl Into<String>) -> Self
```
✅️完成 · 由单个字体族构造。

```rust
struct FontFace
```
成员：`family`, `weight`, `italic`, `face`
✅️完成 · 字体面描述：某个家族的某个字重 / 倾斜。

```rust
struct FontMetrics
```
成员：`ascent`, `descent`, `line_gap`, `units_per_em`
✅️完成 · 字体度量，**已按当前字号换算为逻辑单位**。

```rust
trait FontProvider
```
✅️完成 · 字体提供方：平台侧实现，负责枚举、回退与度量。

```rust
FontProvider::resolve(&self, chain: &FallbackChain, weight: u16, italic: bool) -> Option<FaceId>
```
✅️完成 · 按回退链取面；全部回落失败返回 `None`，由调用方决定是否报错。

```rust
FontProvider::face(&self, face: FaceId) -> Option<FontFace>
```
✅️完成 · 取面描述。

```rust
FontProvider::metrics(&self, face: FaceId, size: f32) -> Option<FontMetrics>
```
✅️完成 · 取度量；字号 `size` 由调用方给，实现方按 `units_per_em` 换算。

```rust
FontProvider::families(&self) -> Vec<String>
```
✅️完成 · 平台可枚举的字体族（设置面板展示用），按名称字典序。

## `l0_geom23_contracts::surface`

文件：`src/02_platform/01_surface.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 6 / 函数 10 / 常量 1 / 再导出 0）

```rust
struct Generation(NonZeroU64)
```
✅️完成 · Surface 代次，非零且单调递增。

```rust
const FIRST: Self = Self(NonZeroU64::MIN)
```
✅️完成 · 首个代次。

```rust
Generation::new(value: NonZeroU64) -> Self
```
✅️完成 · 由非零值构造。

```rust
Generation::get(self) -> NonZeroU64
```
✅️完成 · 取出数值。

```rust
struct NativeSurface(*mut c_void)
```
✅️完成 · 平台原生 Surface 指针的不透明包装。  只在渲染提交这一层出现；契约层不解释其内容，也不做任何类型转换。 该类型不是 `Send`/`Sync`，跨线程只允许传代次与尺寸。

```rust
NativeSurface::from_ptr(ptr: *mut c_void) -> Self
```
✅️完成 · 由平台侧指针构造（空指针表示尚未就绪）。

```rust
NativeSurface::as_ptr(self) -> *mut c_void
```
✅️完成 · 取回平台指针。

```rust
NativeSurface::is_null(self) -> bool
```
✅️完成 · 是否为空。

```rust
struct SurfaceCaps
```
成员：`vulkan_ohos`, `gles_version`, `metal`, `max_texture_dim`, `raytrace_compute`
✅️完成 · 后端能力快照。

```rust
struct SurfaceLease
```
成员：`generation`, `native`, `caps`, `extent`, `dpi`
✅️完成 · 一次 Surface 租约。

```rust
SurfaceLease::logical_extent(&self) -> Extent2D
```
✅️完成 · 逻辑画幅：客户区物理像素 ÷ 像素密度（四舍五入，至少 1×1）。  画面按逻辑画幅合成、上屏时拉伸到物理客户区；高分屏（DPR=2）像素数省 4 倍。

```rust
trait SurfaceProvider
```
✅️完成 · Surface 提供方。

```rust
SurfaceProvider::acquire(&self) -> SurfaceLease
```
✅️完成 · 取当前租约；失效期间返回空指针租约，不阻塞。

```rust
SurfaceProvider::current_generation(&self) -> Generation
```
✅️完成 · 当前代次，用于提交前校验。

```rust
struct SurfaceTicket
```
成员：`generation`, `extent`
✅️完成 · 可跨线程传的租约快照：只有代次与尺寸，不含原生指针。  用途：要投池的工作体拿它比对「我算的这帧是不是还投得出去」——代次变了或尺寸变了 就作废，不必碰 [`NativeSurface`]（它留在渲染线程、不是 `Send`）。  与 `02 安全性保障` 的第「平台原生句柄只允许 `NativeSurface` 这一个不透明包装」一致： 本类型不持任何句柄，`Send + Sync` 是安全的。

```rust
SurfaceTicket::of(lease: &SurfaceLease) -> Self
```
✅️完成 · 由租约取快照（丢弃指针，只留代次与尺寸）。

```rust
SurfaceTicket::matches(&self, other: &Self) -> bool
```
✅️完成 · 与另一份快照是否同一代且同尺寸。  提交前用它校验：任何一项不同都视为过期，不得投出。

## `l0_geom23_contracts::window`

文件：`src/02_platform/02_window.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 6 / 函数 2 / 常量 1 / 再导出 0）

```rust
struct DisplayId(pub u32)
```
✅️完成 · 显示器标识。

```rust
struct DisplayInfo
```
成员：`id`, `scale_factor`, `size_px`, `hdr`
✅️完成 · 一个显示器的静态信息。

```rust
enum FoldState
```
成员：`Unknown`, `Folded`, `Unfolded`, `HalfFolded`
✅️完成 · 折叠态（鸿蒙折叠屏是约束来源，按最严约束定义契约）。

```rust
struct Insets
```
成员：`left`, `top`, `right`, `bottom`
✅️完成 · 安全区（避让区），逻辑单位；无安全区平台四值全零。

```rust
const ZERO: Self = Self { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0, }
```
✅️完成 · 四值全零。

```rust
struct WindowState
```
成员：`scale_factor`, `dark_mode`, `fullscreen`, `fold`, `safe_area`, `density`
✅️完成 · 窗口状态快照。

```rust
trait WindowEvents
```
✅️完成 · 窗口与显示器事件。

```rust
WindowEvents::on_state(&mut self, state: WindowState)
```
✅️完成 · 窗口状态变化。

```rust
WindowEvents::on_displays(&mut self, displays: &[DisplayInfo])
```
✅️完成 · 显示器集合变化。

## `l0_geom23_contracts::input`

文件：`src/02_platform/03_input.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 11 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct DeviceId(pub u32)
```
✅️完成 · 输入设备标识。

```rust
struct PointerId(pub u32)
```
✅️完成 · 指针标识（多指、多笔的内部分配号）。

```rust
struct KeyCode(pub u32)
```
✅️完成 · 按键标识，采用实现方的扫描码/虚拟键码，契约层不解释语义。

```rust
struct Modifiers
```
成员：`shift`, `ctrl`, `alt`, `meta`, `caps_lock`
✅️完成 · 修饰键状态。

```rust
enum PointerKind
```
成员：`Down`, `Move`, `Up`, `Cancel`, `Wheel`
✅️完成 · 指针事件类型。

```rust
enum PointerButton
```
成员：`None`, `Primary`, `Secondary`, `Middle`, `Other`
✅️完成 · 指针按键（鼠标左右中键 / 笔按键；触控 / 无按键事件为 [`PointerButton::None`]）。

```rust
struct PointerEvent
```
成员：`device`, `pointer`, `kind`, `button`, `pos`, `pressure`, `tilt`, `wheel_delta`, `time`
✅️完成 · 单条指针事件。

```rust
enum KeyState
```
成员：`Pressed`, `Released`
✅️完成 · 按键状态。

```rust
struct KeyEvent
```
成员：`key`, `modifiers`, `state`, `time`
✅️完成 · 单条按键事件。

```rust
trait InputSink
```
✅️完成 · 输入事件接收方。

```rust
InputSink::pointer(&mut self, event: &PointerEvent)
```
✅️完成 · 指针事件。

```rust
InputSink::key(&mut self, event: &KeyEvent)
```
✅️完成 · 按键事件。

```rust
trait InputSource
```
✅️完成 · 输入源：一帧内由 `DrainInput` 阶段抽干，形成 barrier。

```rust
InputSource::drain(&mut self, sink: &mut dyn InputSink)
```
✅️完成 · 抽干当前缓冲，逐条推给 `sink`。

## `l0_geom23_contracts::ime`

文件：`src/02_platform/04_ime.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 2 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum ImeEvent
```
成员：`CompositionStart`, `Update`, `Commit`, `End`
✅️完成 · 输入法事件。

```rust
trait ImeHost
```
✅️完成 · 输入法宿主：把候选窗钉在正确位置。

```rust
ImeHost::set_candidate_anchor(&mut self, p: Point2D)
```
✅️完成 · 设置候选窗锚点，逻辑单位、Y 向下。

## `l0_geom23_contracts::input_capture`

文件：`src/02_platform/05_input_capture.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 7 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct OwnerId(pub u32)
```
✅️完成 · 输入归属编号：图层、工具、控件的稳定标识，由使用方分配。

```rust
struct PointerCapture
```
成员：`pointer`, `owner`
✅️完成 · 一次指针捕获。

```rust
struct KeyboardFocus
```
成员：`owner`, `text_input`
✅️完成 · 键盘焦点。

```rust
struct ModalLayer
```
成员：`owner`, `dismiss_on_escape`
✅️完成 · 模态层：非空时只有栈顶收输入。

```rust
struct InputPriority(pub i16)
```
✅️完成 · 一层输入的仲裁优先级，**小的先拿**。  约定：工具层 < 场景层 < UI 覆盖层 < 模态。契约层只给类型，具体数值由使用方声明。

```rust
enum InputRoute
```
成员：`Captured`, `Hit`, `Blocked`, `Unhandled`
✅️完成 · 指针事件的最终去向。

```rust
trait InputArbiter
```
✅️完成 · 输入仲裁器：内核每帧向它问一次去向，不自己维护捕获状态。

```rust
InputArbiter::capture(&mut self, pointer: PointerId, owner: OwnerId)
```
✅️完成 · 建立捕获；同一指针重复捕获以后者为准。

```rust
InputArbiter::release(&mut self, pointer: PointerId)
```
✅️完成 · 释放捕获（Up / Cancel 后必须调用）。

```rust
InputArbiter::capture_of(&self, pointer: PointerId) -> Option<OwnerId>
```
✅️完成 · 当前捕获方。

```rust
InputArbiter::set_focus(&mut self, focus: Option<KeyboardFocus>)
```
✅️完成 · 设置键盘焦点；`None` 表示清除。

```rust
InputArbiter::focus(&self) -> Option<KeyboardFocus>
```
✅️完成 · 当前焦点。

```rust
InputArbiter::push_modal(&mut self, layer: ModalLayer)
```
✅️完成 · 压入模态层。

```rust
InputArbiter::pop_modal(&mut self)
```
✅️完成 · 弹出栈顶模态层；空栈无操作。

```rust
InputArbiter::route_pointer(&self, pointer: PointerId, hit: Option<OwnerId>) -> InputRoute
```
✅️完成 · 给一个指针事件定去向；`hit` 是命中测试的结果（未命中的为 `None`）。

## `l0_geom23_contracts::clock`

文件：`src/02_platform/06_clock.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 4 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct FrameClock
```
成员：`now`, `delta`, `frame_index`
✅️完成 · 时钟契约（Stable，§2.5）。  家族内部时间只用秒（f64），单调不回退；timecode ↔ 秒的换算是 io 边界的事。 本模块回答三件事：现在几点、本帧走了多久、下一帧为什么要再来一次。 一帧的时间快照，由 [`Clock::frame`] 给出，贯穿 `FrameCtx`。

```rust
enum TimeScale
```
成员：`Paused`, `Normal`, `Scaled`
✅️完成 · 时间缩放：暂停或倍速。

```rust
enum WakeSource
```
成员：`Input`, `Dirty`, `JobDone`, `Timer`, `External`
✅️完成 · 唤醒原因：谁要求下一帧。调度策略据此决定要不要跑整条 StagePlan。

```rust
trait Clock
```
✅️完成 · 时钟：平台侧实现，全家族唯一时间源。

```rust
Clock::epoch(&self) -> f64
```
✅️完成 · 纪元起点，秒；同一进程内恒定。

```rust
Clock::now(&self) -> f64
```
✅️完成 · 当前单调时间，秒。

```rust
Clock::frame(&mut self) -> FrameClock
```
✅️完成 · 推进一帧并返回快照；同一帧内重复调用不得重复推进。

```rust
Clock::set_scale(&mut self, scale: TimeScale)
```
✅️完成 · 设置缩放。

```rust
Clock::scale(&self) -> TimeScale
```
✅️完成 · 当前缩放。

```rust
Clock::wake(&mut self, source: WakeSource)
```
✅️完成 · 合并一次唤醒原因；内核在帧末取走并清空。

```rust
Clock::set_frame_interval(&mut self, seconds: f64)
```
✅️完成 · 声明下次唤醒所依据的帧间隔，秒；`0` 表示不按固定间隔唤醒。

## `l0_geom23_contracts::fs`

文件：`src/02_platform/07_fs.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 4 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct FsEntry
```
成员：`path`, `is_dir`, `size`
✅️完成 · 一次目录枚举结果。

```rust
enum FsChange
```
成员：`Created`, `Modified`, `Removed`, `Renamed`
✅️完成 · 一次文件变更。

```rust
struct WatchId(pub u64)
```
✅️完成 · 监视句柄，由实现方分配。

```rust
trait FileSystem
```
✅️完成 · 受控文件访问。

```rust
FileSystem::root(&self) -> &str
```
✅️完成 · 沙箱根，绝对路径；空串表示不限（仅桌面端允许）。

```rust
FileSystem::read(&self, path: &str) -> Result<Vec<u8>>
```
✅️完成 · 读全部字节。

```rust
FileSystem::write(&mut self, path: &str, bytes: &[u8]) -> Result<()>
```
✅️完成 · 写全部字节，父目录不存在时创建。

```rust
FileSystem::exists(&self, path: &str) -> bool
```
✅️完成 · 是否存在。

```rust
FileSystem::canonicalize(&self, path: &str) -> Result<String>
```
✅️完成 · 规范化路径（消 `.` / `..` / 符号链接），并校验仍在 root 内。

```rust
FileSystem::list(&self, dir: &str) -> Result<Vec<FsEntry>>
```
✅️完成 · 枚举目录，不递归；非目录返回 `Io`。

```rust
FileSystem::watch(&mut self, path: &str) -> Result<WatchId>
```
✅️完成 · 监视文件或目录。

```rust
FileSystem::unwatch(&mut self, watch: WatchId)
```
✅️完成 · 取消监视。

```rust
FileSystem::take_changes(&mut self, watch: WatchId) -> Vec<FsChange>
```
✅️完成 · 拉取自上次调用以来的变更（不阻塞）；未登记或已取消返回空。

## `l0_geom23_contracts::frame`

文件：`src/03_frame/01_frame.rs` · 共 22 条（✅️完成 21 / ❌️骨架 1；类型 12 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum StageKind
```
成员：`DrainInput`, `AnimTick`, `FlushSignals`, `EffectRerun`, `Layout`, `Composite`, `Render`, `Present`
✅️完成 · 一帧的阶段种类，顺序即 `StagePlan` 的数组顺序。

```rust
struct StageDescriptor
```
成员：`kind`
❌️骨架 · 单个阶段的描述。  TODO(Provisional→Stable)：`00_doc/00_契约.md` §5 只给了名字，未给字段； 骨架期先只带种类，接入 kernel 后再补预算与依赖。

```rust
struct StagePlan
```
成员：`stages`, `skip_present`
✅️完成 · 一帧的执行计划。

```rust
struct StageTiming
```
成员：`kind`, `elapsed_ms`
✅️完成 · 单个阶段的耗时读数，供性能面板与 step_log 对齐。

```rust
struct TickReport
```
成员：`timings`, `frames_skipped`
✅️完成 · 一帧的执行回执。

```rust
struct DirtySet
```
✅️完成 · 脏标记位图 + 代次。

```rust
DirtySet::empty() -> Self
```
✅️完成 · 空集合。

```rust
DirtySet::mark(&mut self, bit: u8)
```
✅️完成 · 标记一位（0..64），位含义由使用方约定。

```rust
DirtySet::contains(&self, bit: u8) -> bool
```
✅️完成 · 该位是否脏。

```rust
DirtySet::is_empty(&self) -> bool
```
✅️完成 · 是否整体为空。

```rust
DirtySet::clear(&mut self)
```
✅️完成 · 清空位图，代次保留。

```rust
DirtySet::generation(&self) -> Option<Generation>
```
✅️完成 · 当前代次。

```rust
DirtySet::set_generation(&mut self, generation: Generation)
```
✅️完成 · 换帧时更新代次。

```rust
struct FrameCtx
```
成员：`frame_index`, `time`, `delta_time`, `dirty`, `ticket`
✅️完成 · 一帧的上下文，贯穿所有阶段。  **不得含裸指针**：`FrameCtx` 会被逐工作体共享（§02 安全性：原生句柄只允许 `NativeSurface` 这一个不透明包装），Surface 的跨线程口径只有可 `Send` 的 [`SurfaceTicket`]（代次 + 尺寸）；`SurfaceLease` / `NativeSurface` 只留渲染线程。

```rust
struct StageTick
```
成员：`frame_index`, `time`
✅️完成 · 帧时间快照：登记给调度器的阶段 work 拿到的只读视图（跨库共用，不依赖内核类型）。

```rust
type StageWork = Box<dyn FnMut(&StageTick) -> Result<()> + Send>
```
✅️完成 · 一段阶段 work：拿本帧时间快照做事，错误原样上抛给调度器（必须 `Send`，可投线程池）。

```rust
trait StageRegistrar
```
✅️完成 · 阶段工作登记口：各层（ui / render / …）不依赖内核也能把每帧 work 登记给调度器。  内核的 `FrameContext` / `FrameDriver` 实现本 trait（把帧号 / 时间折成 [`StageTick`]）； 同名冲突由登记方定口径（内核报错、不覆盖）。

```rust
StageRegistrar::register( &mut self, stage: StageKind, name: &'static str, deps: &'static [&'static str], work: StageWork, ) -> Result<()>
```
✅️完成 · 登记一段 work；`stage` 是契约 [`StageKind`]，`deps` 是同阶段内的前置 work 名。

```rust
trait SchedulerPolicy
```
✅️完成 · 调度策略：只做决策，不执行。

```rust
SchedulerPolicy::plan(&self, dirty: &DirtySet, ctx: &FrameCtx) -> StagePlan
```
✅️完成 · 依据脏集合与上下文给出本帧计划（可返回空计划以跳过整帧）。

```rust
trait StageExecutor
```
✅️完成 · 阶段执行器：只执行，不做决策。

```rust
StageExecutor::execute(&mut self, plan: &StagePlan, ctx: &mut FrameCtx) -> TickReport
```
✅️完成 · 执行计划并回报耗时。

## `l0_geom23_contracts::hit`

文件：`src/03_frame/02_hit.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 5 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum RayOrPoint
```
成员：`Point`, `Ray`
✅️完成 · 命中查询的输入。

```rust
enum HitFilter
```
成员：`ToolLayer`, `SceneLayer`
✅️完成 · 命中层过滤。

```rust
struct InstanceId(pub u64)
```
✅️完成 · 实例标识，由实现方分配、跨帧稳定。

```rust
struct Hit
```
成员：`instance_id`, `depth`, `uv`, `extra`
✅️完成 · 一条命中结果。

```rust
trait HitTest
```
✅️完成 · 命中测试。

```rust
HitTest::hit(&self, at: RayOrPoint, filter: HitFilter) -> Vec<Hit>
```
✅️完成 · 按 `filter` 返回按 `depth` 升序的命中列表。

## `l0_geom23_contracts::pixel`

文件：`src/03_frame/03_pixel.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct PixelBufferDesc
```
成员：`size`, `channels`, `bit_depth`, `color`, `stride`
✅️完成 · 像素缓冲描述。

```rust
struct PixelBufferHandle(pub u64)
```
✅️完成 · 像素缓冲句柄，由实现方分配，跨 crate 只传递与比较。

## `l0_geom23_contracts::present`

文件：`src/03_frame/04_present.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 3 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum PresentMode
```
成员：`Fifo`, `Mailbox`, `Immediate`
✅️完成 · 呈现模式，语义对齐 Vulkan `VkPresentModeKHR` 的通用三档。

```rust
enum PresentOutcome
```
成员：`Presented`, `Suboptimal`, `Skipped`
✅️完成 · 一次上屏的结果。

```rust
trait Presenter
```
✅️完成 · 上屏器。

```rust
Presenter::present(&mut self, lease: &SurfaceLease, image: PixelBufferHandle) -> Result<PresentOutcome>
```
✅️完成 · 把 `image` 呈现到租约对应的 Surface。  `lease.generation` 必须等于当前代次，否则 `StaleGeneration`。

```rust
Presenter::reconfigure( &mut self, caps: &SurfaceCaps, extent: Extent2D, mode: PresentMode, ) -> Result<()>
```
✅️完成 · 重建交换链（尺寸、能力、呈现模式变化时调用）。

```rust
Presenter::mode(&self) -> PresentMode
```
✅️完成 · 当前呈现模式。

```rust
Presenter::images_in_flight(&self) -> u32
```
✅️完成 · 当前交换链里的图像数，供 kernel 决定最多能连发几帧。

## `l0_geom23_contracts::reactive`

文件：`src/04_kernel/01_reactive.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 4 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct UiSignal<T>
```
✅️完成 · UI 线程独占的信号。  `!Send` 是设计而非疏忽：跨线程写必须走 [`SignalWriteTx`]。

```rust
UiSignal::new(value: T) -> Self
```
✅️完成 · 新建信号，只能在 UI 线程。

```rust
UiSignal::get(&self) -> &T
```
✅️完成 · 只读访问。

```rust
UiSignal::set(&mut self, value: T)
```
✅️完成 · UI 线程内写。

```rust
struct SignalSnapshot<T>(pub T)
```
✅️完成 · 可跨线程传递的信号快照。

```rust
struct SignalWriteTx<T>
```
✅️完成 · 跨线程写入端：发送后不立即生效，等 `FlushSignals` 阶段合并。

```rust
SignalWriteTx::new(tx: std::sync::mpsc::Sender<T>) -> Self
```
✅️完成 · 由通道发送端构造。

```rust
SignalWriteTx::send(&self, value: T) -> bool
```
✅️完成 · 提交一次写入；失败表示 UI 线程侧已销毁，调用方应放弃该次更新。

```rust
trait SignalStore
```
✅️完成 · 信号仓库：在 `FlushSignals` 阶段把所有待合并写入按序 apply。

```rust
SignalStore::flush(&mut self) -> usize
```
✅️完成 · 合并本帧所有跨线程写入；返回实际应用条数。

## `l0_geom23_contracts::render`

文件：`src/04_kernel/02_render.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 12 / 函数 7 / 常量 1 / 再导出 0）

```rust
enum BackendKind
```
成员：`Vulkan`, `Metal`, `Gles`, `Cpu`
✅️完成 · 图形后端种类（需求硬目标 2：四档，Vulkan/Metal → GLES → CPU）。

```rust
enum RendererKind
```
成员：`Raster`, `PathTrace`
✅️完成 · 渲染器种类：同一后端上并列的两条执行链。

```rust
const BACKEND_FALLBACK: [BackendKind; 4] = [ BackendKind::Vulkan, BackendKind::Metal, BackendKind::Gles, BackendKind::Cpu, ]
```
✅️完成 · 降级顺序：协商只能沿此顺序向后，不得隐式换渲染器。

```rust
struct BackendChoice
```
成员：`kind`, `renderer`, `degraded_from`
✅️完成 · 一次协商结果。

```rust
trait BackendSelector
```
✅️完成 · 后端协商：按 [`SurfaceCaps`] 选后端，按需求顺序降级。

```rust
BackendSelector::select(&self, caps: &SurfaceCaps, renderer: RendererKind) -> Result<BackendChoice>
```
✅️完成 · 以 `renderer` 为目标协商；四档全不可用时返回 [`crate::error::ContractError::Unsupported`]，**禁止隐式换渲染器**。

```rust
BackendSelector::supports(&self, kind: BackendKind, renderer: RendererKind, caps: &SurfaceCaps) -> bool
```
✅️完成 · 该组合在给定能力下是否可用。

```rust
trait RenderPayload
```
✅️完成 · 不透明渲染载荷：由具体渲染器实现，内核与图层只按 tag 分派。

```rust
RenderPayload::tag(&self) -> &'static str
```
✅️完成 · 载荷种类标签，同类载荷共用一个 tag。

```rust
struct RenderSubmission<'a>
```
成员：`payload`, `viewport`, `generation`, `surface`, `z_order`, `renderer`
✅️完成 · 一次渲染提交。  TODO(Provisional)：`z_order` 与 UI 覆盖层、视口层的层序口径需与 `layer` 契约对齐后定稿。

```rust
enum FencePoll
```
成员：`Pending`, `Ready`
✅️完成 · fence 轮询结果。

```rust
trait RenderBackend
```
✅️完成 · 渲染后端。

```rust
RenderBackend::submit(&mut self, submission: &RenderSubmission<'_>)
```
✅️完成 · 提交一帧。

```rust
RenderBackend::poll_fence(&mut self) -> FencePoll
```
✅️完成 · 轮询 fence。

```rust
trait PayloadRegistry
```
✅️完成 · 载荷注册表：tag → 构造与生命周期钩子。

```rust
PayloadRegistry::register(&mut self, tag: &'static str)
```
✅️完成 · 登记一种载荷。

```rust
PayloadRegistry::contains(&self, tag: &str) -> bool
```
✅️完成 · 是否登记过。

```rust
struct PixelRect
```
成员：`x`, `y`, `width`, `height`
✅️完成 · 像素网格上的整数矩形（瓦片、脏区、回读区）。  与 [`Rect2D`] 的分工：`Rect2D` 是 f64 逻辑单位的矩形（布局、视口）， 本类型是像素格上的整数矩形（分块派发、区域回读），两者不互相替代。 面积、包含判定、蛇形排序都属算法，留在实现 crate（§10-3 契约不实现算法）。

```rust
struct PathTraceSettings
```
成员：`samples_per_pixel`, `max_depth`, `diffuse_max`, `specular_max`, `light_samples`, `shadow_taps`, `t_min`, `russian_roulette_start`, `rr_min`, `rr_max`, `firefly`, `clip`, `mis`, `nee`, `diffuse_on`, `specular_on`, `smooth_normal`, `aperture`, `focus_dist`, `shutter`, `seed`
✅️完成 · 路径追踪的跨 CPU/GPU 语义参数：只放数据，校验与执行策略留实现侧。  光追的 CPU 执行链与每条 GPU 执行链必须吃这同一份设置，否则同参数出不同图。 行带高度、线程数、GPU 的分块/workgroup 调度属执行策略，不进这里。

```rust
struct DenoiseSettings
```
成员：`radius`, `sigma_spatial`, `sigma_color`, `iterations`
✅️完成 · 降噪参数：CPU 与 GPU 后处理共用同一套判据。  降噪算法（双缓冲、空间×颜色权重、RGB/alpha 处理）不属契约；这里只有参数。

## `l0_geom23_contracts::layer`

文件：`src/04_kernel/03_layer.rs` · 共 23 条（✅️完成 23 / ❌️骨架 0；类型 10 / 函数 9 / 常量 4 / 再导出 0）

```rust
struct BlendMode(pub &'static str)
```
✅️完成 · 混合模式，用 USD 风格 token 表达，算子实现在 render，不进契约。

```rust
const NORMAL: Self = Self("normal")
```
✅️完成 · 常规覆盖。

```rust
const PLUS: Self = Self("plus")
```
✅️完成 · 相加。

```rust
const MULTIPLY: Self = Self("multiply")
```
✅️完成 · 相乘。

```rust
struct MaskRef(pub u64)
```
✅️完成 · 蒙版引用，由实现方分配。

```rust
struct LayerStyle
```
成员：`visible`, `opacity`, `blend`, `transform`, `clip`, `mask`, `isolated`, `time`
✅️完成 · 图层样式（§6 `LayerStyle`）。

```rust
enum LayerPoll
```
成员：`Clean`, `Repaint`, `Relayout`
✅️完成 · 图层内容的刷新诉求。

```rust
struct LayerPaint
```
成员：`transform`, `clip`
✅️完成 · 本层出图视图：本层变换 + 本层裁剪，逐次出图给一份只读快照。  两个字段的坐标系都是**这一层自己的局部坐标**（与 [`LayerStyle`] 的 `transform` / `clip` 同空间）：合成端把祖先链折进合成栈，本层只需按这一份 视图压栈求交，不再自己去翻图层树。  只读、可 `Copy`、不含指针，因此能安全地进逐工作体的渲染闭包。

```rust
const IDENTITY: Self = Self { transform: AffineTransform::IDENTITY, clip: None, }
```
✅️完成 · 单位变换、不裁：没有祖先变换时的基线。

```rust
trait LayerContent
```
✅️完成 · 图层内容：结构封闭、内容开放的另一半。

```rust
LayerContent::tag(&self) -> &'static str
```
✅️完成 · 种类标签，用于分派与插件注册。

```rust
LayerContent::bounds(&self) -> Rect2D
```
✅️完成 · 内容包围盒，图层坐标。

```rust
LayerContent::poll(&mut self) -> LayerPoll
```
✅️完成 · 本帧刷新诉求。

```rust
LayerContent::render(&mut self, frame: &mut FrameCtx)
```
✅️完成 · 出图：DisplayList 结构不进契约，故直接对帧上下文产出。

```rust
LayerContent::render_with(&mut self, frame: &mut FrameCtx, _paint: &LayerPaint)
```
✅️完成 · 带本层变换与裁剪的出图。  默认实现按单位变换、不裁转发 [`render`](Self::render)——只认 `render` 的 老内容不需要改；真要在自己坐标系里画的实现覆盖这个方法，用 `paint` 压栈，而不是去读父层的 `LayerStyle`。

```rust
LayerContent::hit(&self, at: RayOrPoint) -> Option<Hit>
```
✅️完成 · 命中。

```rust
struct LayerGroup
```
成员：`children`, `style`
✅️完成 · 一个组节点：子节点 + 组样式。  单独成结构体后 `LayerNode` 两个变体都是指针宽度，不会因为 `LayerStyle` 内联而撑大整个枚举。

```rust
enum LayerNode
```
成员：`Group`, `Leaf`
✅️完成 · 图层树节点。  不派生 `Debug`：`Leaf` 内部是不透明的 `dyn LayerContent`，调试输出由 图层宿主按 `tag` 提供。

```rust
enum RootPolicy
```
成员：`Shared`, `Isolated`
✅️完成 · 根策略。  口径（2026-12-25 裁定）：`Shared` 一遍合成、`Isolated` 每根一遍； 合成只排顺序并驱动 [`LayerContent`]，混合算子实现归 render / soft。

```rust
trait LayerHost
```
✅️完成 · 图层宿主：挂载、卸载、改样式，不关心内容。

```rust
LayerHost::mount(&mut self, parent: Option<u64>, node: LayerNode) -> u64
```
✅️完成 · 挂载子树，返回节点号。

```rust
LayerHost::unmount(&mut self, node: u64)
```
✅️完成 · 卸载子树。

```rust
LayerHost::restyle(&mut self, node: u64, style: LayerStyle)
```
✅️完成 · 改样式。

## `l0_geom23_contracts::edit`

文件：`src/04_kernel/04_edit.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 2 / 函数 5 / 常量 0 / 再导出 0）

```rust
enum MergePolicy
```
成员：`Never`, `Always`, `IfSameTarget`
✅️完成 · 撤销栈合并策略。

```rust
trait Command
```
✅️完成 · 一条可撤销命令。  命令自己持有改数据的手段（可变借用、句柄或闭包），因此 `apply`/`undo` 不需要再传文档参数；执行顺序与失败回滚由撤销栈负责。

```rust
Command::label(&self) -> &str
```
✅️完成 · 撤销栈上的显示名。

```rust
Command::apply(&mut self) -> Result<()>
```
✅️完成 · 执行。  返回 `Err` 表示命令中途失败：撤销栈必须**不入栈**、`undo_count` 不变， 且不调用 [`Self::undo`]（`编辑.md` §14-3）。

```rust
Command::undo(&mut self)
```
✅️完成 · 回退；只在 `apply` 成功后被调用。

```rust
Command::merge_policy(&self) -> MergePolicy
```
✅️完成 · 合并策略。

```rust
Command::merge_from(&mut self, _next: &mut dyn Command) -> bool
```
✅️完成 · 把紧随其后的同类命令并入自身：已并入返回 `true`（撤销栈不再入新条）。  默认不合并（`false`）；`MergePolicy::{Always, IfSameTarget}` 的执行入口在这里， 由撤销栈按 `merge_policy` 决定是否调用（`编辑.md` §7）。

## `l0_geom23_contracts::text`

文件：`src/04_kernel/05_text.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 5 / 函数 3 / 常量 1 / 再导出 0）

```rust
struct TextStyle
```
成员：`chain`, `size`, `line_height`, `weight`
✅️完成 · 文本样式。  TODO(Provisional)：字段按 ArkUI/鸿蒙的字体口径落地后收敛，当前只留布局必需项。

```rust
const REGULAR: u16 = 400
```
✅️完成 · 常规字重（`400`）。

```rust
TextStyle::new(size: f32, weight: u16) -> Self
```
✅️完成 · 由字号与字重构造：回退链取平台默认（空链），行高取字体默认（`0`）。  给「只关心字号和字重」的调用方一个不留字段的入口——UI 与 product 两侧 都不必再自写一份 `TextStyle { chain: FallbackChain::default(), … }`。 要固定行高自己改 `line_height`，要指定字体族自己改 `chain`。

```rust
struct TextMetrics
```
成员：`advance`, `ascent`, `descent`, `line_count`
✅️完成 · 度量结果。

```rust
struct TextLine
```
成员：`text_range`, `baseline`, `width`
✅️完成 · 一行排好的文本。

```rust
trait TextMeasure
```
✅️完成 · 度量。

```rust
TextMeasure::measure(&self, text: &str, style: &TextStyle, max_width: f32) -> TextMetrics
```
✅️完成 · 单次度量，不产生缓存副作用。

```rust
trait TextLayout
```
✅️完成 · 断行与排布。  返回 `Err(ContractError::Unsupported)` 表示本后端拿不到字形（整形未接通、字体缺失）； 此时**不许**返回 0 高度冒充成功（§7 禁静默降级）。

```rust
TextLayout::layout( &self, text: &str, style: &TextStyle, max_width: f32, out: &mut Vec<TextLine>, ) -> Result<f32>
```
✅️完成 · 按 `max_width` 断行，结果追加到 `out`；返回总高度。

## `l0_geom23_contracts::anim`

文件：`src/04_kernel/06_anim.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum ChannelValue
```
成员：`Scalar`, `Vec3`, `Quat`, `Color`
✅️完成 · 通道值。

```rust
struct TimeRange
```
成员：`start`, `end`
✅️完成 · 时间区间，秒（§2.5）。

```rust
trait TrackSource
```
✅️完成 · 一条可采样轨道。

```rust
TrackSource::sample(&self, time: f64) -> Option<ChannelValue>
```
✅️完成 · 在 `time` 处求值；区间外返回 `None`（是否外插由实现方策略决定）。

```rust
TrackSource::editable(&self) -> bool
```
✅️完成 · 是否可编辑；只读轨道（导入、烘焙结果）返回 `false`。

## `l0_geom23_contracts::job`

文件：`src/04_kernel/07_job.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct CancelToken(Arc<AtomicBool>)
```
✅️完成 · 取消令牌，可被任意线程设置。

```rust
CancelToken::new() -> Self
```
✅️完成 · 新建未取消的令牌。

```rust
CancelToken::cancel(&self)
```
✅️完成 · 请求取消。

```rust
CancelToken::is_cancelled(&self) -> bool
```
✅️完成 · 是否已取消；`Job` 内部需周期性检查。

```rust
struct Progress
```
成员：`done`, `total`
✅️完成 · 进度读数。

```rust
trait Job: Send
```
✅️完成 · 一个可切分的任务。  `split` 口径（2026-12-25 定稿）：返回的切片是**实际要并行跑的子任务**， 长度可以小于 `parts`（分不了那么多份），也可以是 1（整块就是最细粒度，含自身）； **不许返回空 `Vec`** —— 工作池会把空切片当成任务丢失。

```rust
Job::split(&self, parts: usize) -> Vec<Box<dyn Job>>
```
✅️完成 · 切成 `parts` 份独立子任务，供工作池并行。

```rust
Job::run(&mut self, cancel: &CancelToken, progress: &mut dyn FnMut(Progress))
```
✅️完成 · 执行；实现方需周期检查 `cancel` 并尽快返回。

## `l0_geom23_contracts::playback`

文件：`src/04_kernel/08_playback.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 8 / 常量 0 / 再导出 0）

```rust
enum PlayMode
```
成员：`Once`, `Loop`, `PingPong`
✅️完成 · 播放模式。

```rust
struct Timeline
```
成员：`range`, `fps`, `mode`
✅️完成 · 时间轴配置。

```rust
struct Playhead
```
成员：`time`, `speed`, `playing`, `direction`
✅️完成 · 播放头快照。

```rust
trait Playback
```
✅️完成 · 播放控制：实现方持有播放头状态，内核每帧 `advance` 一次。

```rust
Playback::timeline(&self) -> Timeline
```
✅️完成 · 当前时间轴配置。

```rust
Playback::set_timeline(&mut self, timeline: Timeline)
```
✅️完成 · 改时间轴（改 `range` 时播放头按实现方策略夹取）。

```rust
Playback::playhead(&self) -> Playhead
```
✅️完成 · 当前播放头快照。

```rust
Playback::play(&mut self)
```
✅️完成 · 开始播放。

```rust
Playback::pause(&mut self)
```
✅️完成 · 暂停。

```rust
Playback::seek(&mut self, time: f64)
```
✅️完成 · 跳转到指定时刻，秒。

```rust
Playback::snap_to_frame(&mut self)
```
✅️完成 · 吸附到最近帧。

```rust
Playback::advance(&mut self, delta: f64) -> f64
```
✅️完成 · 推进 `delta` 秒，返回推进后的时间；循环/往返由实现方按 `mode` 处理。

## `l0_geom23_contracts::tool`

文件：`src/05_interaction/01_tool.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 4 / 函数 9 / 常量 0 / 再导出 0）

```rust
enum Cursor
```
成员：`Arrow`, `Crosshair`, `Move`, `ResizeHorizontal`, `ResizeVertical`, `Rotate`, `Text`, `Pencil`, `Eyedropper`, `Hand`, `Custom`
✅️完成 · 光标形态。

```rust
enum ToolOutcome
```
成员：`Ignored`, `Active`, `Finished`, `Cancelled`
✅️完成 · 一次事件处理后的工具状态。

```rust
trait Tool
```
✅️完成 · 工具：状态机 + 事件处理 + 光标 + Overlay 挂载点。

```rust
Tool::id(&self) -> &'static str
```
✅️完成 · 工具标识，用于注册表与撤销栈标签。

```rust
Tool::cursor(&self) -> Cursor
```
✅️完成 · 当前光标。

```rust
Tool::on_pointer(&mut self, event: &PointerEvent) -> ToolOutcome
```
✅️完成 · 指针事件。

```rust
Tool::on_key(&mut self, event: &KeyEvent) -> ToolOutcome
```
✅️完成 · 按键事件（Esc、Shift 约束等）。

```rust
Tool::overlay(&self) -> Option<&dyn LayerContent>
```
✅️完成 · Overlay 挂载点：要画的东西交给图层树，工具内部不做绘制。

```rust
Tool::cancel(&mut self)
```
✅️完成 · 强制取消：Esc、切换工具、窗口失焦。

```rust
trait ToolHost
```
✅️完成 · 工具宿主，同一时刻只有一个激活工具。

```rust
ToolHost::activate(&mut self, tool: Box<dyn Tool>)
```
✅️完成 · 激活工具；旧工具会先收到 `cancel`。

```rust
ToolHost::active_id(&self) -> Option<&'static str>
```
✅️完成 · 当前激活工具标识。

```rust
ToolHost::set_cursor(&mut self, cursor: Cursor)
```
✅️完成 · 改写光标（工具可在此之上做修饰）。

## `l0_geom23_contracts::selection`

文件：`src/05_interaction/02_selection.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 5 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct SelectId
```
成员：`instance`, `sub`
✅️完成 · 可选元素：实例 + 子元素号。  `sub == 0` 表示整个实例；点 / 边 / 面等细分元素用其它值，语义由实现方定义。

```rust
SelectId::whole(instance: InstanceId) -> Self
```
✅️完成 · 整个实例。

```rust
struct SelectionSet
```
✅️完成 · 选择集：去重、保持加入顺序。

```rust
SelectionSet::empty() -> Self
```
✅️完成 · 空集合。

```rust
SelectionSet::len(&self) -> usize
```
✅️完成 · 数量。

```rust
SelectionSet::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
SelectionSet::contains(&self, id: SelectId) -> bool
```
✅️完成 · 是否包含。

```rust
SelectionSet::insert(&mut self, id: SelectId) -> bool
```
✅️完成 · 加入；已存在返回 `false`。

```rust
SelectionSet::remove(&mut self, id: SelectId) -> bool
```
✅️完成 · 移除；不存在返回 `false`。

```rust
SelectionSet::clear(&mut self)
```
✅️完成 · 清空。

```rust
SelectionSet::iter(&self) -> impl Iterator<Item = SelectId> + '_
```
✅️完成 · 按加入顺序迭代。

```rust
enum SelectionMode
```
成员：`Replace`, `Add`, `Remove`, `Toggle`
✅️完成 · 区域选择的叠加方式。

```rust
enum SelectionRegion
```
成员：`Point`, `Rect`
✅️完成 · 选择区域：画布点或矩形框。

```rust
trait SelectionHost
```
✅️完成 · 选择宿主。

```rust
SelectionHost::set(&self) -> &SelectionSet
```
✅️完成 · 当前集合，只读；面板高亮与 gizmo 直接读它。

```rust
SelectionHost::apply(&mut self, region: SelectionRegion, mode: SelectionMode, filter: HitFilter)
```
✅️完成 · 按 `region` + `mode` 更新集合，命中判定复用 `HitTest`。

## `l0_geom23_contracts::gizmo`

文件：`src/05_interaction/03_gizmo.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
enum GizmoKind
```
成员：`Translate`, `Rotate`, `Scale`
✅️完成 · 操纵器种类。

```rust
enum GizmoAxis
```
成员：`X`, `Y`, `Z`, `Screen`, `Uniform`
✅️完成 · 受约束的轴。

```rust
enum GizmoDrag
```
成员：`Start`, `Update`, `End`
✅️完成 · 一次拖动的相位。

```rust
trait Gizmo
```
✅️完成 · 操纵器。

```rust
Gizmo::kind(&self) -> GizmoKind
```
✅️完成 · 种类。

```rust
Gizmo::drag(&mut self, phase: GizmoDrag)
```
✅️完成 · 吃一个拖动相位。

```rust
Gizmo::delta(&self) -> Option<AffineTransform>
```
✅️完成 · 本帧增量，行向量左乘（§2.2）；未拖动或无增量返回 `None`。

```rust
Gizmo::reset(&mut self)
```
✅️完成 · 归零，拖动结束后由宿主调用。

```rust
Gizmo::active_axis(&self) -> Option<GizmoAxis>
```
✅️完成 · 当前受约束轴。

## `l0_geom23_contracts::document`

文件：`src/05_interaction/04_document.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct DocumentId(pub u64)
```
✅️完成 · 文档标识。

```rust
enum DocumentState
```
成员：`Clean`, `Dirty`, `ReadOnly`, `Closing`
✅️完成 · 文档状态。

```rust
enum CloseChoice
```
成员：`Save`, `Discard`, `Cancel`
✅️完成 · 关闭前用户的选择。

```rust
trait Document
```
✅️完成 · 文档。

```rust
Document::id(&self) -> DocumentId
```
✅️完成 · 标识。

```rust
Document::state(&self) -> DocumentState
```
✅️完成 · 状态。

```rust
Document::is_dirty(&self) -> bool
```
✅️完成 · 是否有未保存改动。

```rust
Document::mark_clean(&mut self)
```
✅️完成 · 标记为已保存。

```rust
Document::request_close(&mut self) -> Option<CloseChoice>
```
✅️完成 · 关闭请求：`None` 表示可直接关闭；`Some` 表示需要用户先选。

```rust
Document::push(&mut self, command: Box<dyn Command>) -> Result<()>
```
✅️完成 · 压入命令并执行，撤销栈唯一入口。  命令执行失败时不得入栈；返回错误由调用方保留原文档状态。

```rust
Document::undo(&mut self) -> Result<bool>
```
✅️完成 · 撤销；无历史返回 `Ok(false)`。  上下文命令的逆向操作可能因文档状态异常而失败，因此保留 `Result`。

```rust
Document::redo(&mut self) -> Result<bool>
```
✅️完成 · 重做；无历史返回 `Ok(false)`。  重做执行失败时，调用方应恢复到重做前状态，命令仍留在重做栈顶。

## `l0_geom23_contracts::clipboard`

文件：`src/05_interaction/05_clipboard.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 1）

```rust
pub use crate::format::FormatId;
```
✅️完成 · 剪贴板契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。  要点：格式 id + 字节；家族内部格式与系统格式并列注册，同一次复制可携带多种格式。  格式标识全家族只有一处：复用 [`crate::format::FormatId`]，本模块不再定义常量。

```rust
struct ClipboardPayload
```
成员：`format`, `bytes`
✅️完成 · 一种格式的数据。

```rust
trait Clipboard
```
✅️完成 · 剪贴板。

```rust
Clipboard::write(&mut self, payloads: &[ClipboardPayload]) -> bool
```
✅️完成 · 写入多种格式；返回是否写成功（系统剪贴板可能只收第一种）。

```rust
Clipboard::read(&self, format: FormatId) -> Option<&[u8]>
```
✅️完成 · 读取指定格式，不存在返回 `None`。

```rust
Clipboard::formats(&self) -> Vec<FormatId>
```
✅️完成 · 当前可读格式列表。

## `l0_geom23_contracts::drag_drop`

文件：`src/05_interaction/06_drag_drop.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 6 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum DragSource
```
成员：`FileSystem`, `Internal`, `External`
✅️完成 · 拖拽来源。

```rust
enum DragItem
```
成员：`Path`, `Object`, `Text`
✅️完成 · 一个拖拽项。

```rust
struct DragPayload
```
成员：`source`, `items`, `ghost`
✅️完成 · 一次拖拽携带的数据。

```rust
enum DragPhase
```
成员：`Enter`, `Over`, `Leave`, `Drop`, `Cancel`
✅️完成 · 拖放相位。

```rust
enum DragAccept
```
成员：`Reject`, `Accept`, `AcceptCopy`
✅️完成 · 目标对当前相位的回答。

```rust
trait DropTarget
```
✅️完成 · 放置目标。

```rust
DropTarget::drag(&mut self, phase: DragPhase, payload: &DragPayload) -> DragAccept
```
✅️完成 · 每个相位都会被调用一次；`Enter/Over` 的返回值决定光标与幽灵样式。

## `l0_geom23_contracts::asset`

文件：`src/06_resource/01_asset.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 5 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum AssetLocator
```
成员：`Relative`, `Absolute`, `SdfPath`, `Packed`
✅️完成 · 资源定位方式。

```rust
enum AssetState
```
成员：`Unknown`, `Loading`, `Ready`, `Failed`
✅️完成 · 资源状态。

```rust
struct AssetKey(pub u64)
```
✅️完成 · 缓存键：定位方式 + 解析器版本决定，跨帧稳定。

```rust
struct AssetChange
```
成员：`key`, `state`
✅️完成 · 一次状态变更。

```rust
trait AssetStore
```
✅️完成 · 资源库。

```rust
AssetStore::resolve(&mut self, locator: AssetLocator) -> Result<AssetKey>
```
✅️完成 · 解析定位，拿到稳定键；同一 `locator` 必然得到同一键。

```rust
AssetStore::begin_load(&mut self, key: AssetKey) -> Result<()>
```
✅️完成 · 触发异步加载；重复调用幂等。

```rust
AssetStore::state(&self, key: AssetKey) -> AssetState
```
✅️完成 · 查询状态。

```rust
AssetStore::take_changes(&mut self) -> Vec<AssetChange>
```
✅️完成 · 拉取自上次调用以来的变更（不阻塞）。

## `l0_geom23_contracts::gpu_resource`

文件：`src/06_resource/02_gpu_resource.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct TextureHandle(pub u64)
```
✅️完成 · 纹理句柄。

```rust
struct BufferHandle(pub u64)
```
✅️完成 · 缓冲句柄。

```rust
enum Residency
```
成员：`Resident`, `Evicted`
✅️完成 · 驻留状态。

```rust
trait GpuResources
```
✅️完成 · 资源上传与驱逐。

```rust
GpuResources::upload_texture(&mut self, desc: PixelBufferDesc, bytes: &[u8]) -> TextureHandle
```
✅️完成 · 上传纹理，字节按 `desc` 解释。

```rust
GpuResources::upload_buffer(&mut self, bytes: &[u8]) -> BufferHandle
```
✅️完成 · 上传缓冲。

```rust
GpuResources::evict_texture(&mut self, handle: TextureHandle) -> bool
```
✅️完成 · 点名驱逐纹理；返回是否真的驱逐（已驻留才算）。

```rust
GpuResources::residency(&self, handle: TextureHandle) -> Option<Residency>
```
✅️完成 · 当前驻留状态。

```rust
GpuResources::upload_texture_checked( &mut self, desc: PixelBufferDesc, bytes: &[u8], ) -> Result<TextureHandle>
```
✅️完成 · 带错误通道的上传：字节长度与 `desc` 对不上就报错、不占句柄。  默认实现只做长度校验（§10-3 契约不实现上传算法）：`desc` 自述的每行字节数 × 行数 必须能被 `bytes` 覆盖；不符时返回 [`ContractError::Backend`] 且**不得**分配句柄—— 实现方覆写本方法时也必须守住这一条（真实后端错误同样走 `Backend`）。  为什么与 [`Self::upload_texture`] 并存：前者无错误通道、已在用；直接把它改成 `Result` 是破坏式演进，故做加法，新代码用本方法。

## `l0_geom23_contracts::data_table`

文件：`src/06_resource/03_data_table.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum ColumnKind
```
成员：`Text`, `Int`, `Float`, `Bool`, `Time`, `Path`
✅️完成 · 数据表契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。  要点：列名、类型、零拷贝切片。仪表盘与节点检查器共用。 列类型。

```rust
struct Column
```
成员：`name`, `kind`
✅️完成 · 一列。

```rust
struct DataTableDesc
```
成员：`columns`, `row_count`
✅️完成 · 表结构。

```rust
trait DataTable
```
✅️完成 · 只读数据表访问。

```rust
DataTable::desc(&self) -> &DataTableDesc
```
✅️完成 · 表结构。

```rust
DataTable::slice(&self, column: usize) -> &[u8]
```
✅️完成 · 取第 `column` 列的零拷贝字节切片；越界返回空切片。

## `l0_geom23_contracts::mesh`

文件：`src/06_resource/04_mesh.rs` · 共 39 条（✅️完成 39 / ❌️骨架 0；类型 15 / 函数 24 / 常量 0 / 再导出 0）

```rust
enum AttributeFormat
```
成员：`F32`, `F32x2`, `F32x3`, `F32x4`, `U32`, `U8x4`
✅️完成 · 顶点属性元素格式。

```rust
struct VertexAttribute
```
成员：`name`, `format`, `offset`
✅️完成 · 一项顶点属性在顶点缓冲中的位置。

```rust
enum Topology
```
成员：`Triangles`, `Quads`, `Lines`, `Points`
✅️完成 · 图元拓扑。

```rust
enum IndexFormat
```
成员：`U16`, `U32`
✅️完成 · 索引位宽。

```rust
struct MeshLayout
```
成员：`attributes`, `vertex_stride`, `vertex_count`, `topology`, `indices`, `subdiv_level`, `instance_count`
✅️完成 · 一份网格的缓冲布局。

```rust
enum Orientation
```
成员：`RightHanded`, `LeftHanded`
✅️完成 · 面的绕序朝向（对齐 `UsdGeomGprim.orientation`，家族值右手）。

```rust
Orientation::usd_token(self) -> &'static str
```
✅️完成 · USD 的 token 写法（`rightHanded` / `leftHanded`）。

```rust
enum SubdivisionScheme
```
成员：`None`, `CatmullClark`, `Loop`, `Bilinear`
✅️完成 · 细分方案（对齐 `UsdGeomMesh.subdivisionScheme`，家族默认 `none`）。

```rust
SubdivisionScheme::is_none(self) -> bool
```
✅️完成 · 是否不细分。

```rust
SubdivisionScheme::usd_token(self) -> &'static str
```
✅️完成 · USD 的 token 写法（`none` / `catmullClark` / `loop` / `bilinear`）。

```rust
SubdivisionScheme::from_usd_token(token: &str) -> Option<Self>
```
✅️完成 · 由 USD token 解析；未知 token 返回 `None`（调用方报 `Unsupported`，不猜）。

```rust
enum Interpolation
```
成员：`Constant`, `Uniform`, `Vertex`, `FaceVarying`, `FaceVaryingLinear`
✅️完成 · primvar 的插值方式（USD `interpolation`）。

```rust
Interpolation::usd_token(self) -> &'static str
```
✅️完成 · USD 的 token 写法。

```rust
Interpolation::from_usd_token(token: &str) -> Option<Self>
```
✅️完成 · 由 USD token 解析；未知 token 返回 `None`。

```rust
struct Primvar<T>
```
成员：`name`, `values`, `interpolation`
✅️完成 · 一份同类型属性：名字 + 逐元素值 + 插值口径。

```rust
Primvar::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
Primvar::is_empty(&self) -> bool
```
✅️完成 · 没有元素。

```rust
type Normals = Primvar<[f64; 3]>
```
✅️完成 · 法线属性（`primvars:normals`，`[f64; 3]`）。

```rust
type UvSet = Primvar<[f64; 2]>
```
✅️完成 · UV 属性（`primvars:st`，`[f64; 2]`）。

```rust
struct PrimvarData
```
成员：`name`, `interpolation`, `values`
✅️完成 · 一份类型不定的属性，供 [`Mesh::primvars`] 这类异构表使用。

```rust
PrimvarData::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
PrimvarData::is_empty(&self) -> bool
```
✅️完成 · 没有元素。

```rust
enum PrimvarValues
```
成员：`Float`, `Float2`, `Float3`, `Color`, `Int`
✅️完成 · 异构属性的值域（只覆盖 USD 常见的几档，够不上的走 `Unsupported`）。

```rust
PrimvarValues::len(&self) -> usize
```
✅️完成 · 元素个数。

```rust
PrimvarValues::is_empty(&self) -> bool
```
✅️完成 · 没有元素。

```rust
struct Mesh
```
成员：`points`, `face_vertex_counts`, `face_vertex_indices`, `orientation`, `normals`, `uvs`, `tangents`, `primvars`, `subdiv`, `revision`
✅️完成 · 一份网格：USD 扁平数组 + 属性 + 细分口径（`网格.md` §5）。  扁平数组的不变量由 `geom23_mesh::validate` 保证：`face_vertex_counts` 之和等于 `face_vertex_indices` 的长度，且所有索引落在 `points` 内。

```rust
struct TriangleAttributes
```
成员：`positions`, `uvs`, `tangents`
✅️完成 · 网格解出的**逐三角形**属性：能力层（渲染 / 光栅）唯一消费形状。  为什么存在：`geom23_render` 与 `geom23_soft` 都不能反向依赖 `geom23_mesh`（能力层彼此零依赖）， 故「`Mesh` → 逐三角形 UV / 切线基」这一步的产物必须落在契约里，两边只吃这个结构。  三角化与属性展开本身是算法，留实现侧（§10-3）；本类型只是数据。三条： - 三个数组长度一致：`positions.len() == uvs/tangents` 的三角形数； - 逐三角形的三个顶点按逆时针为正面（与 [`Mesh::face_vertex_indices`] 同口径）； - `uvs` / `tangents` 为 `None` 表示该网格没这项数据，消费方不得伪造。

```rust
TriangleAttributes::len(&self) -> usize
```
✅️完成 · 三角形数。

```rust
TriangleAttributes::is_empty(&self) -> bool
```
✅️完成 · 是否没有三角形。

```rust
TriangleAttributes::is_consistent(&self) -> bool
```
✅️完成 · 三个数组是否自洽（长度一致）；不自洽即产出方 bug，消费方应显式报错。

```rust
Mesh::new() -> Self
```
✅️完成 · 空网格。

```rust
Mesh::is_empty(&self) -> bool
```
✅️完成 · 没有任何顶点也没有任何面。

```rust
Mesh::vertex_count(&self) -> usize
```
✅️完成 · 顶点数。

```rust
Mesh::face_count(&self) -> usize
```
✅️完成 · 面数。

```rust
Mesh::face_range(&self, face: u32) -> Result<Range<usize>, ContractError>
```
✅️完成 · 第 `face` 个面在 [`Mesh::face_vertex_indices`] 里的区间。

```rust
Mesh::face(&self, face: u32) -> Result<&[u32], ContractError>
```
✅️完成 · 第 `face` 个面的顶点下标切片。

```rust
Mesh::point(&self, vertex: u32) -> Result<[f64; 3], ContractError>
```
✅️完成 · 第 `vertex` 个点的坐标。

```rust
Mesh::set_point(&mut self, vertex: u32, value: [f64; 3]) -> Result<(), ContractError>
```
✅️完成 · 改一个点的坐标，并把 [`Mesh::revision`] 加一。

```rust
Mesh::touch(&mut self) -> u64
```
✅️完成 · 标记一次修改（`revision` 加一），返回新的修订号。

## `l0_geom23_contracts::curve`

文件：`src/06_resource/05_curve.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 6 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum Segment
```
成员：`Line`, `Quad`, `Cubic`
✅️完成 · 一个路径段，端点为绝对坐标。

```rust
enum FillRule
```
成员：`NonZero`, `EvenOdd`
✅️完成 · 填充规则。

```rust
enum CapStyle
```
成员：`Butt`, `Round`, `Square`
✅️完成 · 线帽。

```rust
enum JoinStyle
```
成员：`Miter`, `Round`, `Bevel`
✅️完成 · 拐角连接。

```rust
struct StrokeStyle
```
成员：`width`, `cap`, `join`, `miter_limit`
✅️完成 · 描边样式。

```rust
struct PathDesc
```
成员：`segments`, `closed`, `fill`, `stroke`
✅️完成 · 一条完整路径。

## `l0_geom23_contracts::camera`

文件：`src/06_resource/06_camera.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum Projection
```
成员：`Perspective`, `Orthographic`
✅️完成 · 相机契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。  遵循 §2.1：相机看向 −Z、+Y 上、+X 右，水平视场角、角度制。 参数与 `UsdGeomCamera` 的可写项一一对应，避免第二套语义。 投影类型。

```rust
struct CameraParams
```
成员：`projection`, `horizontal_fov_deg`, `clipping_range`, `focus_distance`, `f_stop`
✅️完成 · 相机参数。

## `l0_geom23_contracts::image_codec`

文件：`src/06_resource/07_image_codec.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct CodecOptions
```
成员：`max_dim`, `premultiplied`, `quality`, `preserve_metadata`, `background`
✅️完成 · 编解码参数。

```rust
struct DecodedImage
```
成员：`desc`, `pixels`
✅️完成 · 解码产物：描述 + 字节。字节按 `desc` 解释，契约层不记账。

```rust
DecodedImage::size(&self) -> Extent2D
```
✅️完成 · 尺寸。

```rust
trait ImageCodec
```
✅️完成 · 图像编解码器：一种或多种格式由一个实现方统一提供。

```rust
ImageCodec::probe(&self, bytes: &[u8]) -> Option<FormatId>
```
✅️完成 · 按文件头探测，不解析像素。

```rust
ImageCodec::decode(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<DecodedImage>
```
✅️完成 · 解码。

```rust
ImageCodec::encode( &mut self, image: &DecodedImage, format: FormatId, options: &CodecOptions, ) -> Result<Vec<u8>>
```
✅️完成 · 编码；`format` 不被本实现方支持时返回 [`crate::error::ContractError::Unsupported`]。

```rust
ImageCodec::encodable(&self) -> Vec<FormatId>
```
✅️完成 · 本实现方支持的编码格式。

## `l0_geom23_contracts::viz`

文件：`src/06_resource/08_viz.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 7 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum ScaleKind
```
成员：`Linear`, `Log`, `Time`, `Band`, `Point`
✅️完成 · 比例尺种类。

```rust
struct Scale
```
成员：`kind`, `domain`, `range`, `clamp`
✅️完成 · 一条比例尺：`domain`（数据）→ `range`（像素）。

```rust
enum EncodingChannel
```
成员：`X`, `Y`, `Color`, `Size`, `Shape`, `Opacity`, `Text`
✅️完成 · 视觉编码通道。

```rust
struct Encoding
```
成员：`channel`, `field`, `scale`, `legend`
✅️完成 · 一条编码：某列 → 某个视觉通道。

```rust
enum TransformKind
```
成员：`Aggregate`, `Bin`, `Sort`, `Limit`, `Filter`
✅️完成 · 数据流变换种类。

```rust
struct DataFlow
```
成员：`table`, `transforms`
✅️完成 · 一条数据流：源表 + 变换链，按顺序执行。

```rust
trait ScaleMap
```
✅️完成 · 比例尺求值：实现方在 `geom23_plot::scale::ScaleEvaluator`，调用方不自己算。

```rust
ScaleMap::map(&self, value: f64) -> f64
```
✅️完成 · 数据值 → 像素。

```rust
ScaleMap::invert(&self, pixel: f64) -> f64
```
✅️完成 · 像素 → 数据值。

## `l0_geom23_contracts::image_diff`

文件：`src/06_resource/09_image_diff.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct ImageDigest(pub u64)
```
✅️完成 · 图像摘要：同一帧、同一摘要实现下的稳定指纹。

```rust
struct DiffTolerance
```
成员：`max_channel_error`, `allowed_fraction`
✅️完成 · 比对容差。

```rust
struct DiffReport
```
成员：`passed`, `differing_pixels`, `total_pixels`, `max_error`, `bounds`
✅️完成 · 比对结果。

```rust
trait ImageDiffer
```
✅️完成 · 图像摘要与比对。

```rust
ImageDiffer::digest(&self, image: PixelBufferHandle) -> ImageDigest
```
✅️完成 · 对一张像素缓冲求摘要。

```rust
ImageDiffer::diff( &self, reference: PixelBufferHandle, candidate: PixelBufferHandle, tolerance: &DiffTolerance, ) -> DiffReport
```
✅️完成 · 逐像素比对两张图；尺寸不同直接 `false` 并在报告中给出全量像素。

## `l0_geom23_contracts::settings`

文件：`src/07_app/01_settings.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum SettingValue
```
成员：`Bool`, `Int`, `Float`, `Text`
✅️完成 · 偏好设置契约（Provisional，`00_doc/00_契约.md` §6 应用）。  要点：偏好键值 + schema。落盘格式与位置在实现方。 一个偏好值。

```rust
trait Settings
```
✅️完成 · 偏好读写。

```rust
Settings::get(&self, key: &str) -> Option<SettingValue>
```
✅️完成 · 读；缺失返回 `None`，由调用方用自己的缺省值。

```rust
Settings::set(&mut self, key: &str, value: SettingValue)
```
✅️完成 · 写；不负责落盘时机。

## `l0_geom23_contracts::i18n`

文件：`src/07_app/02_i18n.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum PluralCategory
```
成员：`Zero`, `One`, `Two`, `Few`, `Many`, `Other`
✅️完成 · 国际化契约（Provisional，`00_doc/00_契约.md` §6 应用）。  要点：文本键 + 复数格式。词条来源与热更新在实现方。 复数类别（CLDR 口径）。

```rust
trait Translator
```
✅️完成 · 翻译器。

```rust
Translator::translate(&self, key: &str) -> Option<String>
```
✅️完成 · 单数无关的词条；缺失返回 `None`，由调用方回落原文。

```rust
Translator::translate_plural(&self, key: &str, count: u64, category: PluralCategory) -> Option<String>
```
✅️完成 · 带数量的词条。

## `l0_geom23_contracts::a11y`

文件：`src/07_app/03_a11y.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum A11yRole
```
成员：`Group`, `Button`, `Text`, `Slider`, `Input`
✅️完成 · 无障碍契约（Provisional，`00_doc/00_契约.md` §6 应用）。  要点：无障碍节点树。节点角色命名对齐平台（鸿蒙 / Windows）后收敛。 节点角色。

```rust
struct A11yNode
```
成员：`role`, `label`, `children`
✅️完成 · 无障碍节点。

## `l0_geom23_contracts::diagnostics`

文件：`src/07_app/04_diagnostics.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 8 / 常量 0 / 再导出 0）

```rust
trait Diagnostics
```
✅️完成 · 诊断契约（Provisional，`00_doc/00_契约.md` §6 应用）。  要点：性能计数器与内存统计。性能面板与 step_log 从这里取数。 GPU 侧耗时用 [`GpuTimer`]：与 CPU 阶段耗时并列上报，面板不区分来源。  三条上报口的分工（别混用）： - [`Diagnostics::counter`]：瞬时量，同名覆盖，如「当前常驻网格数」。 - [`Diagnostics::sample`]：耗时，同名累加，如「一帧 12.3 ms」。 - [`Diagnostics::outcome`]：成败，同名累计次数，如「这个 API 调了 1e7 次、0 次失败」。  想「一次上报耗时 + 成败」用 [`Diagnostics::span`]，别自己连调两个口—— 两口的 `name` 写岔了，面板上就会出现「有耗时、没成败」的孤儿行。  GPU 区间的成败不塞进 [`GpuSample`]：GPU 失败是后端错误（`ContractError::Backend`）， 该走错误回流，采样只记「读回来的耗时」。 诊断上报口。

```rust
Diagnostics::counter(&mut self, name: &'static str, value: f64)
```
✅️完成 · 上报一个计数器读数（同名覆盖，不累加）。

```rust
Diagnostics::sample(&mut self, name: &'static str, elapsed_ms: f64)
```
✅️完成 · 上报一次采样，累加型指标用它。

```rust
Diagnostics::outcome(&mut self, name: &'static str, ok: bool)
```
✅️完成 · 上报一次调用的成败，`name` 与 [`Diagnostics::sample`] 用同一个。  只给布尔：契约层不做错误分类学（见 `error` 模块），错误文本归 `Logger`。

```rust
Diagnostics::memory(&mut self, bytes: u64)
```
✅️完成 · 上报当前进程内存占用。

```rust
Diagnostics::span(&mut self, name: &'static str, elapsed_ms: f64, ok: bool)
```
✅️完成 · 一次上报「耗时 + 成败」，给探针与小工具用。  默认实现就是连调 [`Diagnostics::sample`] 与 [`Diagnostics::outcome`]； 实现方若本就是一张表，可以覆盖它少走一趟。

```rust
struct GpuTimerId(pub u32)
```
✅️完成 · GPU 计时区间句柄。

```rust
struct GpuSample
```
成员：`label`, `elapsed_ms`
✅️完成 · 一次 GPU 耗时采样。

```rust
trait GpuTimer
```
✅️完成 · GPU 计时：异步写时间戳、滞后读回，不阻塞提交。

```rust
GpuTimer::begin(&mut self, label: &'static str) -> GpuTimerId
```
✅️完成 · 在命令流中标记起点。

```rust
GpuTimer::end(&mut self, timer: GpuTimerId)
```
✅️完成 · 在命令流中标记终点。

```rust
GpuTimer::read_back(&mut self) -> Vec<GpuSample>
```
✅️完成 · 取回已完成的采样；未完成的区间留在内部，下次再取。

## `l0_geom23_contracts::theme`

文件：`src/07_app/05_theme.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 8 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum ColorScheme
```
成员：`Dark`, `Light`
✅️完成 · 色彩方案。

```rust
enum ColorRole
```
成员：`Background`, `Surface`, `SurfaceAlt`, `Border`, `TextPrimary`, `TextSecondary`, `Accent`, `AccentHover`, `Danger`, `Warning`, `Success`, `Overlay`
✅️完成 · 颜色令牌角色。

```rust
struct ThemeColor
```
成员：`role`, `color`
✅️完成 · 一个颜色令牌。

```rust
struct Typography
```
成员：`caption`, `body`, `subtitle`, `title`, `line_height`
✅️完成 · 排版令牌，逻辑单位。

```rust
struct Shape
```
成员：`radius_sm`, `radius_md`, `radius_lg`, `border_width`
✅️完成 · 形状令牌，逻辑单位。

```rust
struct Spacing
```
成员：`xxs`, `xs`, `sm`, `md`, `lg`, `xl`
✅️完成 · 间距令牌，逻辑单位。

```rust
struct Theme
```
成员：`scheme`, `colors`, `typography`, `shape`, `spacing`
✅️完成 · 一套完整主题。

```rust
Theme::color(&self, role: ColorRole) -> Option<Color4>
```
✅️完成 · 按角色取色；该角色缺失时返回 `None`。  查色只认这一个入口：`l2_geom23_ui` 的录制期与 product 的构建期都不许再各自 线性扫 `colors`，否则同一张查找表会有两份、缺角色时的行为也会有两套。 缺失怎么兜底由调用方决定——要固定兜底值用 [`Theme::color_or`]。

```rust
Theme::color_or(&self, role: ColorRole, fallback: Color4) -> Color4
```
✅️完成 · 按角色取色，缺失时回报 `fallback`。  `fallback` 由调用方给而不是契约内定：契约里没有「标准暗色调色板」这种东西 （颜色是应用侧的数据，见模块文档），契约只保证**查找与缺失判定只有一处**。

```rust
trait ThemeSource
```
✅️完成 · 主题来源：应用侧实现，UI 每帧按需取，不缓存副本。

```rust
ThemeSource::theme(&self, scheme: ColorScheme) -> Theme
```
✅️完成 · 取指定方案的主题。

```rust
ThemeSource::scheme(&self) -> ColorScheme
```
✅️完成 · 当前方案。

## `l0_geom23_contracts::usd`

文件：`src/08_experimental/01_usd.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 6 / 函数 23 / 常量 1 / 再导出 0）

```rust
enum ComposeLevel
```
成员：`LocalOnly`, `Full`, `FullWithSession`
✅️完成 · 组合强度：调用方必须显式说明要哪一层，不做隐式 `UsdStage::Open` 语义。

```rust
trait UsdReader
```
✅️完成 · 读：纯 Rust 路径，不应携带 C++ 依赖。

```rust
UsdReader::open(&mut self, locator: &str, level: ComposeLevel) -> Result<()>
```
✅️完成 · 以 `level` 打开一个 stage，`locator` 由 `io` 解释。

```rust
UsdReader::space(&self) -> Option<crate::space::SpaceConvention>
```
✅️完成 · 取 stage 声明的空间约定（§2.1 的 upAxis / metersPerUnit 等）。

```rust
trait UsdWriter
```
✅️完成 · 写：经 C++ 桥接，只写不改读路径。

```rust
UsdWriter::create(&mut self, locator: &str) -> Result<()>
```
✅️完成 · 新建可写 stage。

```rust
UsdWriter::save(&mut self, version: &str) -> Result<()>
```
✅️完成 · 写出；`version` 为 USD 目标版本标签。

```rust
trait HydraDelegate
```
✅️完成 · Hydra 委托：把场景交给 Hydra 渲染时只需同步，不暴露 Hydra 类型。

```rust
HydraDelegate::sync(&mut self) -> Result<()>
```
✅️完成 · 把当前脏数据同步给委托。

```rust
struct SdfPath(String)
```
✅️完成 · USD 路径（`SdfPath` 语义子集）：绝对 / 相对、prim 段、变体选择、末段属性。  认这些写法：  - 绝对 `/World/Geom/Cube`，相对 `Geom/Cube`（源层内查子节点用）； - 相对路径里可用 `..` 回退一段，绝对路径不许出现 `..`； - 变体选择 `{set=variant}` 跟在本段之后，如 `/World/Cube{modeling=v2}`； - 属性只在末段、用 `.` 分隔，如 `/World/Cube.size`。  段名按 USD 的 prim 名规则：`[A-Za-z_][A-Za-z0-9_]*`；其余字符一律拒绝， 避免「看起来能过、到 `geom23_usd` 才炸」。

```rust
SdfPath::new(text: impl Into<String>) -> Result<Self>
```
✅️完成 · 建路径并校验；非法写法返回 [`ContractError::Backend`]（契约不做错误分类学）。

```rust
SdfPath::as_str(&self) -> &str
```
✅️完成 · 原样取回文本。

```rust
SdfPath::is_absolute(&self) -> bool
```
✅️完成 · 是否绝对路径（以 `/` 起头）。

```rust
SdfPath::is_property(&self) -> bool
```
✅️完成 · 是否属性路径（末段带 `.`）。

```rust
SdfPath::name(&self) -> Option<&str>
```
✅️完成 · 末段 prim 名（去掉变体选择；属性路径返回 `None`）。

```rust
SdfPath::property(&self) -> Option<&str>
```
✅️完成 · 末段属性名（不是属性路径返回 `None`）。

```rust
SdfPath::parent(&self) -> Option<Self>
```
✅️完成 · 父路径；根路径 `/` 与只剩一段的相对路径返回 `None`。  绝对路径去掉末段后仍是绝对路径（`/World/Cube` → `/World`，`/World` → `/`）。

```rust
SdfPath::child(&self, name: &str) -> Result<Self>
```
✅️完成 · 挂一个子节点，名字按 prim 名规则校验。

```rust
const ROOT_TEXT: &'static str = "/"
```
✅️完成 · 根路径文本。

```rust
SdfPath::root() -> Self
```
✅️完成 · 根路径 `/`。

```rust
SdfPath::is_root(&self) -> bool
```
✅️完成 · 是否根路径。

```rust
SdfPath::parse(text: &str) -> Result<Self>
```
✅️完成 · 解析一条**绝对**路径；相对写法一律拒绝。  这是实作 crate 对外的建路径入口：USD 场景里对外暴露的路径必须绝对， 相对的「源层内查子节点」写法只在读侧内部用 [`Self::new`]。

```rust
SdfPath::prim_path(&self) -> Self
```
✅️完成 · 属性路径所属的 prim 路径（`/World/M.points` → `/World/M`）；非属性路径原样返回。  注意 [`Self::parent`] 对属性路径返的是**祖父**（属性段前那个 `/` 之后整段都是末段）， 所以连接目标（`outputs:surface` 之类）一律走这里取 prim。

```rust
SdfPath::segments(&self) -> impl Iterator<Item = &str>
```
✅️完成 · 逐段名字（不含根与空段）。

```rust
SdfPath::is_ancestor_of(&self, other: &Self) -> bool
```
✅️完成 · 是否为另一条路径的祖先（严格包含，不含自身）。

```rust
enum Value
```
成员：`Bool`, `Int`, `Int64`, `UInt`, `UInt64`, `Float`, `Double`, `Vec2`, `Vec3`, `Vec4`, `Quat`, `Color3`, `Color4`, `Matrix4d`, `String`, `Token`, `Asset`, `Path`, `IntArray`, `FloatArray`, `Vec2Array`, `Vec3Array`, `StringArray`, `TokenArray`, `TimeCode`
✅️完成 · USD 属性值域（`SdfValueTypeName` 的常用子集）。  一类数组（`*2` / `*3` / `*4`）在 USD 里靠**类型名**区分 point / vector / normal， 值本身都是同宽浮点；契约只保值域与类型名两块，语义由用到的 schema 决定。 通用量（`Quat` / `Color4`）不另写一份，直接用 [`crate::base`] 的交换类型（§10-12）。

```rust
Value::type_name(&self) -> &'static str
```
✅️完成 · 对应的 `SdfValueTypeName` 文本（与 `SdfValueTypeNames` 同名）。  一种存储可能对应多个类型名（`Vec3` 可为 `float3` / `point3f` / `color3f`）， 这里只回最中性的一档；精确类型名由写出的 schema 决定。

```rust
Value::is_array(&self) -> bool
```
✅️完成 · 是否 USD 数组属性（类型名以 `[]` 收尾）。

```rust
Value::len(&self) -> usize
```
✅️完成 · 元素个数（标量为 1，数组为长度）。

```rust
Value::is_empty(&self) -> bool
```
✅️完成 · 空数组（标量永远不为空）。

## `l0_geom23_contracts::svg`

文件：`src/08_experimental/02_svg.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct SvgDiffSummary
```
成员：`added`, `removed`, `changed`
✅️完成 · 一次增量编辑的影响面。

```rust
SvgDiffSummary::is_empty(&self) -> bool
```
✅️完成 · 是否没有实质变化（可用于跳过重绘）。

```rust
trait SvgEditable
```
✅️完成 · 可增量编辑的 SVG 文档。

```rust
SvgEditable::apply(&mut self, edit: &[u8]) -> Result<SvgDiffSummary>
```
✅️完成 · 应用一次增量编辑（SVG 片段或补丁字节）；解析失败返回 `Unsupported`。

```rust
SvgEditable::undo(&mut self) -> Result<SvgDiffSummary>
```
✅️完成 · 回退最近一次增量编辑。

## `l0_geom23_contracts::material`

文件：`src/08_experimental/03_material.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 10 / 函数 6 / 常量 2 / 再导出 0）

```rust
enum ShaderInput
```
成员：`Scalar`, `Color`, `Vector`, `Texture`
✅️完成 · 一个着色器输入的实际取值。

```rust
struct MaterialBinding
```
成员：`name`, `input`
✅️完成 · 输入名 → 取值。

```rust
struct MaterialDesc
```
成员：`surface_shader`, `bindings`
✅️完成 · 材质描述。

```rust
struct ShaderProgram(pub u32)
```
✅️完成 · 编译后的着色器程序句柄。

```rust
trait MaterialCompiler
```
✅️完成 · 材质编译：只在 render 侧实现。

```rust
MaterialCompiler::compile(&mut self, desc: &MaterialDesc) -> Result<ShaderProgram>
```
✅️完成 · 编译；缺必需输入或后端不支持时返回 `Unsupported`。

```rust
const PREVIEW_SURFACE_SHADER: &str = "UsdPreviewSurface"
```
✅️完成 · `UsdPreviewSurface` 的 shader 标识（`MaterialDesc::surface_shader` 取这个值）。

```rust
const PREVIEW_SURFACE_INPUTS: [&str; 14] = …
```
✅️完成 · `UsdPreviewSurface` 的规范输入名（USD 原样拼写，别在别处自造同义名）。  前 10 条是光栅与路径追踪共同要消费的交集；后 4 条只有部分执行链实现， 暂不支持的必须显式记 `Unsupported` 或按文档写明忽略规则，**不得静默改色**。

```rust
enum TextureChannel
```
成员：`Rgb`, `R`, `G`, `B`, `A`
✅️完成 · 纹理取色通道：打包图（如 ORM 合图）取哪一路。

```rust
enum SourceColorSpace
```
成员：`Srgb`, `Raw`, `Linear`
✅️完成 · 纹理像素的色彩空间（`UsdPreviewSurface` 的 `sourceColorSpace`）。

```rust
struct TextureBinding
```
成员：`texture`, `channel`, `color_space`
✅️完成 · 纹理绑定：句柄 + 通道取路 + 色彩空间。  一个通道要带图，就必须能表达「取哪一路」与「什么色彩空间」——否则 ORM 合图与 sRGB/raw 之别在契约层就丢了（对齐 `UsdPreviewSurface` 的 `sourceColorSpace` 与 打包图取路）。

```rust
TextureBinding::rgb(texture: TextureHandle) -> Self
```
✅️完成 · 颜色图的默认绑定：取 RGB、按 sRGB 解码。

```rust
TextureBinding::raw(texture: TextureHandle, channel: TextureChannel) -> Self
```
✅️完成 · 数据图绑定：取单通道、按 raw 不解码。

```rust
struct PreviewSurfaceInputs
```
成员：`base_color`, `base_color_texture`, `emissive_color`, `emissive_color_texture`, `metallic`, `metallic_texture`, `roughness`, `roughness_texture`, `clearcoat`, `clearcoat_texture`, `clearcoat_roughness`, `clearcoat_roughness_texture`, `opacity`, `opacity_texture`, `opacity_threshold`, `opacity_threshold_texture`, `occlusion`, `occlusion_texture`, `normal`, `normal_texture`, `specular_color`, `specular_color_texture`, `use_specular_workflow`, `ior`, `ior_texture`, `displacement`, `displacement_texture`
✅️完成 · `UsdPreviewSurface` 的一份规范输入（纯数据，默认值取 USD 官方默认）。  为什么收在契约：`geom23_render` 的 `PreviewSurface` 与 `geom23_soft` 的 `SurfaceMaterial` 曾各写一份同义字段（§10-12 一个名词一处定义）。现在真值只在这里，两侧改为引用或单向适配。  法线的一处口径：常量法线用 `normal`（向量），法线贴图用 `normal_texture`（纹理绑定）， **不是**两个 bool 或两种 Option 语义——「绑定是向量还是纹理」就是二者的区别。 同理每个可贴图通道都是「数值 + 可选纹理覆写」一对字段；纹理一律是 [`TextureBinding`]（句柄 + 通道取路 + 色彩空间），共 13 个纹理位 （`PREVIEW_SURFACE_INPUTS` 14 条里 `useSpecularWorkflow` 是标量不是纹理，除外）。

```rust
PreviewSurfaceInputs::texture_slots(&self) -> [(&'static str, Option<TextureBinding>); 13]
```
✅️完成 · 13 个纹理位逐一列出（顺序 = `PREVIEW_SURFACE_INPUTS` 去掉标量 `useSpecularWorkflow`）。  返回 `(USD 输入名, 是否接了贴图)`：消费方与契约单测按它核对「13 位一一对应」。

```rust
trait TextureSampler: Send + Sync
```
✅️完成 · 纹理采样能力（契约入口）：入参是 [`TextureBinding`]（句柄 + 通道取路 + 色彩空间）， 出参是**线性、非预乘**的 RGBA（`Color4`）。  实现方归 `l1_geom23_image`（像素域能力，不属共用内核数学，不进「只依赖契约」的例外）； 由上层（l4 / 产品壳）以 `&dyn TextureSampler` 注入 `geom23_render` / `geom23_soft`， 两边只依赖契约、互不依赖。句柄未登记 / 已驱逐时返回 `None`——调用方须显式 `Unsupported` 并指名缺哪条通道（或按已裁口径回退常量色），不静默出常数。

```rust
TextureSampler::sample_binding(&self, binding: &TextureBinding, uv: [f32; 2]) -> Option<Color4>
```
✅️完成 · 在 `uv`（`0..1`，左上原点、v 向下）按绑定采样一条纹理；取路与色彩空间解码都在实现里。  出参约定：线性、非预乘；`channel` 不是 [`TextureChannel::Rgb`] 时，选中通道的值 **复制到 `r`/`g`/`b` 三路**（`a` 原样保留）——标量通道直接取 `.r`，颜色通道取 `.r/.g/.b`。

```rust
TextureSampler::is_bound(&self, binding: &TextureBinding) -> bool
```
✅️完成 · 该绑定当前可采样吗（句柄未登记 / 已驱逐 → `false`）。  默认实现用 `(0,0)` 探一次；实现方若知道句柄表，可覆写为纯查表。

## `l0_geom23_contracts::light`

文件：`src/08_experimental/04_light.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 2 / 函数 1 / 常量 0 / 再导出 0）

```rust
enum LightKind
```
成员：`Point`, `Spot`, `Area`, `Distant`
✅️完成 · 灯光契约（Experimental，`00_doc/00_契约.md` §2.4 / §7）。  单位口径：点光 / 聚光 candela；面光 nit；Distant 无单位辐照； 有效强度 = `value × 2^exposure`。 灯光类型，对齐 `UsdLux`。

```rust
struct LightIntensity
```
成员：`value`, `exposure`
✅️完成 · 强度与曝光。

```rust
LightIntensity::effective(self) -> f64
```
✅️完成 · 有效强度：`value × 2^exposure`。

## `l0_geom23_contracts::skeleton`

文件：`src/08_experimental/05_skeleton.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 6 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct JointId(pub u32)
```
✅️完成 · 关节标识，`Skeleton::joints` 的下标语义。

```rust
struct Joint
```
成员：`name`, `parent`, `rest`
✅️完成 · 一个关节。

```rust
struct Skeleton
```
成员：`joints`
✅️完成 · 骨架层级。

```rust
struct SkelInfluence
```
成员：`joint`, `weight`
✅️完成 · 单个顶点影响。

```rust
struct SkelBinding
```
成员：`influences_per_vertex`
✅️完成 · 蒙皮绑定：每顶点固定影响数，便于 GPU 定长布局。

```rust
trait SkelDeformer
```
✅️完成 · 求值后的关节矩阵来源。

```rust
SkelDeformer::joint_matrices(&self) -> &[AffineTransform]
```
✅️完成 · 关节矩阵表，长度等于 `Skeleton::joints`。

## `l0_geom23_contracts::brush`

文件：`src/08_experimental/06_brush.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 5 / 函数 6 / 常量 0 / 再导出 0）

```rust
enum BrushKind
```
成员：`Paint`, `Erase`, `Smudge`, `Sculpt`
✅️完成 · 笔刷种类。

```rust
struct BrushParams
```
成员：`radius`, `hardness`, `spacing`, `flow`
✅️完成 · 笔刷参数。

```rust
struct StrokeSample
```
成员：`pos`, `pressure`, `tilt`, `time`
✅️完成 · 一个笔划采样点。

```rust
trait StrokeSink
```
✅️完成 · 笔划接收方：绘画落在 2D 画布，雕刻落在三维网格。

```rust
StrokeSink::begin(&mut self, params: &BrushParams)
```
✅️完成 · 开始一笔。

```rust
StrokeSink::sample(&mut self, sample: &StrokeSample)
```
✅️完成 · 采样。

```rust
StrokeSink::end(&mut self, cancelled: bool)
```
✅️完成 · 结束；`cancelled` 为真时应回滚本笔。

```rust
trait Brush
```
✅️完成 · 笔刷：只描述参数，不描述落笔实现。

```rust
Brush::kind(&self) -> BrushKind
```
✅️完成 · 种类。

```rust
Brush::params(&self) -> BrushParams
```
✅️完成 · 当前参数。

```rust
Brush::set_params(&mut self, params: BrushParams)
```
✅️完成 · 改参数（面板拖动时逐帧调用）。

## `l0_geom23_contracts::node_graph`

文件：`src/08_experimental/07_node_graph.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 6 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum PortDir
```
成员：`In`, `Out`
✅️完成 · 端口方向。

```rust
enum PortType
```
成员：`Scalar`, `Vec2`, `Vec3`, `Color`, `Texture`, `Geometry`
✅️完成 · 端口类型。

```rust
struct PortId
```
成员：`node`, `index`, `dir`
✅️完成 · 端口标识。

```rust
struct NodeDesc
```
成员：`id`, `kind`, `inputs`, `outputs`
✅️完成 · 一个节点的声明。

```rust
struct Connection
```
成员：`from`, `to`
✅️完成 · 一条连接。

```rust
trait NodeGraph
```
✅️完成 · 节点图。

```rust
NodeGraph::nodes(&self) -> &[NodeDesc]
```
✅️完成 · 节点表。

```rust
NodeGraph::connections(&self) -> &[Connection]
```
✅️完成 · 连接表。

```rust
NodeGraph::connect(&mut self, connection: Connection) -> Result<()>
```
✅️完成 · 连接；方向或类型不符返回 `Unsupported`。

```rust
NodeGraph::disconnect(&mut self, connection: Connection) -> bool
```
✅️完成 · 断开；不存在返回 `false`。

## `l0_geom23_contracts::plugin`

文件：`src/08_experimental/08_plugin.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 4 / 函数 6 / 常量 0 / 再导出 0）

```rust
enum Extension
```
成员：`Tool`, `LayerContent`, `Format`, `Brush`
✅️完成 · 可被插件扩展的点。

```rust
struct PluginManifest
```
成员：`name`, `version`, `extensions`
✅️完成 · 插件清单。

```rust
trait Plugin
```
✅️完成 · 插件。

```rust
Plugin::manifest(&self) -> PluginManifest
```
✅️完成 · 清单。

```rust
Plugin::init(&mut self, registry: &mut dyn PluginRegistry) -> Result<()>
```
✅️完成 · 接入：只允许通过注册表暴露能力，不得拿到底层内核句柄。

```rust
trait PluginRegistry
```
✅️完成 · 插件注册表。

```rust
PluginRegistry::register_tool(&mut self, id: &'static str) -> Result<()>
```
✅️完成 · 注册工具，`id` 与 `Tool::id` 一致。

```rust
PluginRegistry::register_layer(&mut self, tag: &'static str) -> Result<()>
```
✅️完成 · 注册图层内容，`tag` 与 `LayerContent::tag` 一致。

```rust
PluginRegistry::register_format(&mut self, extension: &'static str, format: FormatId) -> Result<()>
```
✅️完成 · 注册文件格式。

```rust
PluginRegistry::register_brush(&mut self, id: &'static str) -> Result<()>
```
✅️完成 · 注册笔刷。

## `l0_geom23_contracts::format`

文件：`src/09_io/01_format.rs` · 共 27 条（✅️完成 27 / ❌️骨架 0；类型 7 / 函数 4 / 常量 16 / 再导出 0）

```rust
struct FormatId(pub &'static str)
```
✅️完成 · 格式标识。  家族内部格式用 `geom23/` 前缀；系统格式沿用 MIME；USD 家族沿用官方扩展名的 `usd/` 前缀。字符串是稳定键，禁止改名（改名即破坏剪贴板与插件兼容）。

```rust
const LAYERS: Self = Self("geom23/layers")
```
✅️完成 · 家族图层。

```rust
const SELECTION: Self = Self("geom23/selection")
```
✅️完成 · 家族选择集。

```rust
const G23X: Self = Self("geom23/g23x")
```
✅️完成 · 家族打包格式（`g23x`）。

```rust
const TEXT: Self = Self("text/plain")
```
✅️完成 · 纯文本。

```rust
const PNG: Self = Self("image/png")
```
✅️完成 · PNG 位图。

```rust
const SVG: Self = Self("image/svg+xml")
```
✅️完成 · SVG 矢量图（导出）。

```rust
const JPG: Self = Self("image/jpeg")
```
✅️完成 · JPEG 位图。

```rust
const USDA: Self = Self("usd/usda")
```
✅️完成 · USD 文本（`.usda`）。

```rust
const USDC: Self = Self("usd/usdc")
```
✅️完成 · USD 二进制（`.usdc`）。

```rust
const USDZ: Self = Self("usd/usdz")
```
✅️完成 · USD 打包（`.usdz`）。

```rust
const OBJ: Self = Self("model/obj")
```
✅️完成 · OBJ。

```rust
const FBX: Self = Self("model/fbx")
```
✅️完成 · FBX。

```rust
const GLTF: Self = Self("model/gltf+json")
```
✅️完成 · glTF 2.0 JSON。

```rust
const GLB: Self = Self("model/gltf-binary")
```
✅️完成 · glTF 2.0 二进制。

```rust
const PSD: Self = Self("image/vnd.adobe.photoshop")
```
✅️完成 · Photoshop 文档。

```rust
const FIGMA: Self = Self("application/vnd.figma")
```
✅️完成 · Figma 文档（导出用）。

```rust
enum FormatDirection
```
成员：`Import`, `Export`, `Both`
✅️完成 · 格式的可用方向。

```rust
struct FormatDescriptor
```
成员：`id`, `extensions`, `mime`, `magic`, `direction`
✅️完成 · 一种格式的描述，注册进 [`FormatRegistry`]。

```rust
enum MergeMode
```
成员：`Replace`, `Append`, `Convert`
✅️完成 · 导入时的合并方式。

```rust
struct ImportOptions
```
成员：`space`, `merge`, `preserve_names`
✅️完成 · 导入参数。

```rust
struct ExportOptions
```
成员：`space`, `compression`, `usd_version`
✅️完成 · 导出参数。

```rust
trait FormatRegistry
```
✅️完成 · 格式注册表。

```rust
FormatRegistry::register(&mut self, descriptor: FormatDescriptor) -> Result<()>
```
✅️完成 · 登记一种格式；`id` 重复或扩展名与已登记格式冲突返回 [`crate::error::ContractError::Unsupported`]。

```rust
FormatRegistry::descriptor(&self, id: FormatId) -> Option<&FormatDescriptor>
```
✅️完成 · 按标识取描述。

```rust
FormatRegistry::probe(&self, bytes: &[u8], extension: Option<&str>) -> Option<FormatId>
```
✅️完成 · 探测格式：先按 `magic` 比对文件头，再按 `extension` 兜底；都不中返回 `None`。

```rust
FormatRegistry::ids(&self) -> Vec<FormatId>
```
✅️完成 · 已登记的全部格式，按登记顺序。

