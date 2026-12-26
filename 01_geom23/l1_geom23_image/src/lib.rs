//! `geom23_image`：图像与色彩层（能力层 `l1_`，设计见 `l1_geom23_image/图像.md`）。
//!
//! # 定位
//!
//! 只回答「像素是什么颜色、怎么混合、怎么变换」：像素模型、色彩管理、混合、图层样式、
//! 调整、滤镜、重采样、通道。**不负责**文档与图层树（属 layers / document）、文件格式解析
//! （属 io）、上屏（属 render）、选区与路径算法（属 scene2d / svg）（`图像.md` §1 §10）。
//!
//! # 依赖口径
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `base`（`Extent2D` / `Color4` / `AffineTransform`）、`color` / `pixel` / `layer` / `error` |
//! | `geom23_math` | `array::Array` 的 H×W×C 桥接；sRGB 传递函数 / HSL↔RGB / Halton 走它的唯一实现 |
//!
//! 零第三方依赖（`00_doc/需求与目标/02_安全性保障.md`）：不引入 `image` / `lcms2` / `rayon`。
//!
//! # 数据口径
//!
//! - 存储：**行主序交错**，`data.len() == 宽 × 高 × 通道数`，元素是 `f32`，值域 `0..=1`
//!   （`BitDepth::F32` 允许越界）。`Rgba` 的通道顺序是 `R, G, B, A`，`Cmyk` 是 `C, M, Y, K`。
//! - 色彩：缓冲区自带 `PixelColor` 描述；**计算要求线性、非预乘**，sRGB 编码值只在
//!   io / Present 边界出入（`00_doc/00_契约.md` §2.3），唯一转换入口是 [`transfer`]。
//! - 位深：8 / 16 / 32 是**量化网格**，不是存储宽度；编解码见 [`depth`]（小端）。
//! - 2D 坐标：Y 向下、左上原点（§2.6）；遍历一律 `y` 在外、`x` 在内，按行连续。
//!
//! # 目录（对应 `图像.md` §4 的十个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_pixel` | 像素缓冲、通道布局、模式与位深、预乘 | [`layout`] [`mode`] [`buffer`] [`premultiply`] |
//! | `02_color` | sRGB 传递函数、位深量化、模式互转、Lab、`ColorConvert` | [`transfer`] [`depth`] [`convert`] [`lab`] |
//! | `03_icc` | ICC 头解析、标签表（矩阵 / TRC）、变换登记与求值 | [`profile`] [`transform`] [`tags`] |
//! | `04_blend` | 27 种混合模式（含溶解）、不透明度、组合成 | [`blend_mode`] [`blend_context`] [`blend`] |
//! | `05_style` | 图层样式（投影 / 描边 / 发光 / 图案叠加 …，十种全通） | [`effect`] [`style`] |
//! | `06_adjust` | 调整图层（曲线、色阶、色相饱和度 …） | [`tone`] [`adjust`] |
//! | `07_filter` | 滤镜（模糊、锐化、杂色、扭曲、风格化、形态学）与滤镜图执行 | [`blur`] [`sharpen`] [`noise`] [`distort`] [`stylize`] [`morphology`] [`filter_graph`] |
//! | `08_resample` | 缩放插值（六核全通）、仿射与透视变换、采样器与图案铺贴 | [`kernel`] [`resample`] [`warp`] [`sampler`] |
//! | `09_composite` | 蒙版（含羽化）、图层组合流程（含剪贴）、Porter-Duff 五算子 | [`mask`] [`composite`] [`porter_duff`] |
//! | `10_channel` | 通道拆分合并、alpha 处理 | [`channel`] [`alpha`] |
//! | `11_codec` | `ImageCodec`（PNG / JPG 解码 / PSD 编解码 + 头探测）/ `ImageDiffer`（快照比对）与自研 deflate | [`zlib`] [`png`] [`diff`] [`psd`] [`jpeg`] |
//!
//! | `13_aa` | 3D 画面空间后处理：TAA 历史混合与 Halton 抖动、FXAA 屏幕抗锯齿 | [`taa`] [`fxaa`] |
//!
//! `11_codec` 的归属说明：`00_doc/00_契约.md` §8 的实现方表把 `image_codec` / `image_diff`
//! 记在 **image**（`l5_geom23_io` 只负责 `FormatRegistry` 登记与文件落盘），所以编解码器落在
//! 本 crate，io 拿本 crate 的 `PngCodec` 去登记即可；这也解释了本文件开头「文件格式解析属 io」
//! 与 §8 的差异——**解析实现**在 image，**路径与登记**在 io。
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math`、`l1_geom23_platform` 一致；workspace 的
//! `rustfmt.toml` 已关掉 `reorder_modules`，序号不会被格式化打乱）。
//!
//! # 实现状态（2026-12-25，按 `图像.md` §12 的落地顺序）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`buffer`] [`layout`] [`mode`] [`premultiply`] [`transfer`] [`depth`] [`convert`] [`lab`] | **已落地**：五种模式互转（含 Lab ↔ RGB 的 D50 互换）、Lab 预乘口径 |
//! | 二 | [`blend`] [`blend_mode`] [`blend_context`] [`channel`] [`alpha`] [`mask`] [`composite`] | **已落地**：27 种模式全实现（含 `Dissolve`，按 `BlendContext::seed` 可复现）、CMYK/Lab 经 RGB 混合、蒙版羽化、剪贴组合 |
//! | 三 | [`kernel`] [`resample`] [`warp`] [`tone`] [`adjust`] [`blur`] [`sharpen`] | **已落地**：六种重采样核、`remap`、曲线 / 色阶 / HSL / 色彩平衡 / 黑白 / 渐变映射、高斯 / 动感 / 径向模糊、USM / 智能锐化 |
//! | 四 | [`profile`] [`transform`] [`tags`] [`effect`] [`style`] [`noise`] [`distort`] [`stylize`] [`morphology`] | **已落地**：ICC 矩阵 / TRC 求值、十种图层样式（图案叠加要外部图案像素）、加噪 / 中值 / 蒙尘、镜头 / 极坐标 / 球面 / 置换、浮雕 / 查找边缘 / 油画、膨胀腐蚀 |
//! | 五 | [`zlib`] [`png`] [`diff`] [`jpeg`] | **已落地**：自研 inflate（存储 / 固定 / 动态哈夫曼）+ 存储块 deflate + CRC-32 / Adler-32；PNG 读写（颜色类型 0/2/3/4/6、位深 1/2/4/8/16、滤波 0–4，隔行如实 `Unsupported`）；基线哈夫曼 JPEG 解码（`jpeg::decode_jpeg`，渐进式 / 算术编码如实 `Unsupported`；`PngCodec::decode` 按文件头分派）；`SnapshotStore` 即 `ImageDiffer` 唯一实现 |
//! | 六 | [`psd`] [`filter_graph`] [`porter_duff`] [`sampler`] | **已落地（协作看板裁定项）**：PSD 读 8/16 位灰度 / RGB / CMYK（原始 + PackBits RLE）、写 8 位原始压缩，`PsdCodec` 实现 `ImageCodec`；滤镜图把 SVG 七种原语落到 image 算子（含 `adjust::ColorMatrix` 与各向异性 `blur::gaussian_blur_sigma`）；Porter-Duff `Over/In/Out/Atop/Xor`；`Sampler` + `TilePattern` 提供按 UV 采样与图案铺贴 |
//!
//! 仍然显式报 `Unsupported` 的只有「本层拿不到输入」或「格式本身没覆盖」的情况，且都写清了口径
//! （**禁止静默降级**，`图像.md` §11 与 `00_doc/00_契约.md` §7 `usd` 的口径一致）：CMYK 预乘
//!（印刷没有 alpha 语义）、`Displace::apply`（要置换图）、`apply_effects` 的图案叠加（要图案像素）、
//! ICC 的 A2B0 LUT 型（印刷特性文件）与阶段函数外的非法参数、`FilterPrimitive` 的 `feTurbulence`
//!（缺分形 Perlin）、Porter-Duff 的算术型（需 `k1..k4`，本层不给默认值）、PSD 的索引色 / 32 位 /
//! PSB / 图层段。每处缺 API 的地方都带提醒注释，写明需要契约层或数学库补什么。
//!
//! # 与相邻 crate 的边界（`图像.md` §9）
//!
//! 图层树与顺序归 layers / document，文件读写归 io（io 调本 crate 的 [`depth`] 编解码），
//! 纹理上传与显示编码归 render，文字光栅化的像素由 text 交给本 crate，数组运算归 math。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_pixel/01_layout.rs"]
pub mod layout;
#[path = "01_pixel/02_mode.rs"]
pub mod mode;
#[path = "01_pixel/03_buffer.rs"]
pub mod buffer;
#[path = "01_pixel/04_premultiply.rs"]
pub mod premultiply;

#[path = "02_color/01_transfer.rs"]
pub mod transfer;
#[path = "02_color/02_depth.rs"]
pub mod depth;
#[path = "02_color/03_convert.rs"]
pub mod convert;
#[path = "02_color/04_lab.rs"]
pub mod lab;

#[path = "03_icc/01_profile.rs"]
pub mod profile;
#[path = "03_icc/02_transform.rs"]
pub mod transform;
#[path = "03_icc/03_tags.rs"]
pub mod tags;

#[path = "04_blend/01_mode.rs"]
pub mod blend_mode;
#[path = "04_blend/02_context.rs"]
pub mod blend_context;
#[path = "04_blend/03_blend.rs"]
pub mod blend;

#[path = "05_style/01_effect.rs"]
pub mod effect;
#[path = "05_style/02_apply.rs"]
pub mod style;

#[path = "06_adjust/01_tone.rs"]
pub mod tone;
#[path = "06_adjust/02_color_adjust.rs"]
pub mod adjust;

#[path = "07_filter/01_blur.rs"]
pub mod blur;
#[path = "07_filter/02_sharpen.rs"]
pub mod sharpen;
#[path = "07_filter/03_noise.rs"]
pub mod noise;
#[path = "07_filter/04_distort.rs"]
pub mod distort;
#[path = "07_filter/05_stylize.rs"]
pub mod stylize;
#[path = "07_filter/06_morphology.rs"]
pub mod morphology;
#[path = "07_filter/07_graph.rs"]
pub mod filter_graph;

#[path = "08_resample/01_kernel.rs"]
pub mod kernel;
#[path = "08_resample/02_resample.rs"]
pub mod resample;
#[path = "08_resample/03_warp.rs"]
pub mod warp;
#[path = "08_resample/04_sampler.rs"]
pub mod sampler;
#[path = "08_resample/05_texture_sampler.rs"]
pub mod texture_sampler;

#[path = "09_composite/01_mask.rs"]
pub mod mask;
#[path = "09_composite/02_pass.rs"]
pub mod composite;
#[path = "09_composite/03_porter_duff.rs"]
pub mod porter_duff;

#[path = "10_channel/01_split.rs"]
pub mod channel;
#[path = "10_channel/02_alpha.rs"]
pub mod alpha;

#[path = "11_codec/01_zlib.rs"]
pub mod zlib;
#[path = "11_codec/02_png.rs"]
pub mod png;
#[path = "11_codec/03_diff.rs"]
pub mod diff;
#[path = "11_codec/04_psd.rs"]
pub mod psd;
#[path = "11_codec/05_jpeg.rs"]
pub mod jpeg;

#[path = "12_overlay/01_painter.rs"]
pub mod overlay;

#[path = "13_aa/01_taa.rs"]
pub mod taa;
#[path = "13_aa/02_fxaa.rs"]
pub mod fxaa;
