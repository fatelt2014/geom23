//! `geom23_scene2d`：2D 场景层（`l2_`，设计见 `l2_geom23_scene2d/2d场景.md`）。
//!
//! # 定位
//!
//! 只回答「2D 画面由哪些内容组成、按什么顺序叠加」：显示树、路径运算、图层组合流程、
//! 绘制列表。**不负责**文档结构与撤销（归 document / layers）、像素计算（归 image）、
//! 排版（归 text）、SVG 解析（归 svg）、上屏（归 render）、业务逻辑（`2d场景.md` §1 §13）。
//!
//! 文档以 Adobe（Photoshop / Illustrator）为准：图层顺序、混合、蒙版、剪贴、组隔离的语义
//! 都照 PS 口径实现，不另立一套。
//!
//! # 依赖口径（`2d场景.md` §11）
//!
//! | 依赖 | 用途 | 本期状态 |
//! | --- | --- | --- |
//! | `geom23_contracts` | `base` / `space` / `curve` / `layer` / `error` | 已用 |
//! | `geom23_image` | 像素缓冲、27 种混合、重采样 | 已用（`blend` / `resample`） |
//! | `geom23_text` | 排版结果 `Layout` 作文字内容句柄 | 已用（只存句柄，不调排版） |
//! | `geom23_anim` | §11 列出的依赖 | 骨架期无调用点，**未声明**（不写空依赖） |
//! | `geom23_math` | §11 列出的数值库 | 仓库里不存在该 crate，矩阵乘法先自留（见下） |
//!
//! # 目录（对应 `2d场景.md` §4 的六个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_node` | 显示树、节点号、变换、世界变换 | [`id`] [`transform`] [`node`] [`scene`] |
//! | `02_path` | 描边口径、布尔、简化、环提取、包围盒、矢量光栅化 | [`stroke`] [`boolean`] [`simplify`] [`rings`] [`raster`] [`extent`] |
//! | `03_content` | 六种图层内容、来源句柄、资源表 | [`content`] [`resources`] |
//! | `04_composite` | §8 六步组合流程 | [`composite`] |
//! | `05_cache` | 组合结果缓存（版本 + LRU） | [`cache`] |
//! | `06_output` | 绘制列表、导出 | [`draw_list`] [`export`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_image` / `svg` / `text` 一致；workspace 的
//! `rustfmt.toml` 已关掉 `reorder_modules`，序号不会被格式化打乱）。
//!
//! # 实现状态（2026-12-25，对应 `2d场景.md` §16 的落地顺序）
//!
//! | 期 | 范围 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`node`] [`scene`] [`transform`] + 简单叠加 | **已实现**（含局部/世界变换、逐节点版本） |
//! | 二 | [`composite`]（混合 / 不透明度 / 编组 / 穿透） | **已实现**（像素 / 矢量 / 编组 / 智能对象 / 调整，27 种混合） |
//! | 三 | 蒙版 / 剪贴 / 图层样式 / 矢量光栅化 / 文字光栅化 | **已实现**（`raster` 超采样 + `resources` 资源表；文字层走 `geom23_text` 的 `glyph_outline` 出轮廓后真光栅化） |
//! | 四 | [`stroke`] 轮廓化、[`boolean`] 五种布尔、[`simplify`] 简化平滑 | **已实现**（描边内/中/外 + 角限制 + 虚线；布尔含重合边与 T 型连接） |
//! | 五 | [`cache`] + 调整图层 + 区域导出 | **已实现**（版本键 + LRU + 尺寸维度；调整层转 `geom23_image::adjust`，色彩平衡 / 黑白 / 渐变映射已在 image 侧接通） |
//!
//! 未接通的入口一律 [`SceneError::Unsupported`] 并写明归属，**禁止静默降级**（`00_doc/00_契约.md` §7）。
//! 当前只剩两类显式未接通，且都是「本层不该自己做」：①绘制列表里的文字项（列表不带字体资源，
//! 文字层一律由 [`composite`] 先光栅成像素再下发）②绘制列表里的智能对象 / 调整层（必须整幅组合，
//! 走 `needs_precompose` 降级）。
//!
//! # 交接提醒（缺 API 时先自留，契约 / 下层层补齐后删掉对应实现）
//!
//! 1. `geom23_contracts::space::AffineTransform` 只有 `IDENTITY / from_rows / rows`，
//!    **没有乘法与求逆**；世界变换的逐级相乘在 [`transform::multiply`] 自留。
//! 2. 契约层没有 `paint` 契约，[`content::Fill`] 先只留纯色；渐变 / 图案要先补契约。
//! 3. 契约层没有 `path` 契约，路径直接用 `curve::PathDesc`（与 svg 同源）。
//! 4. `geom23_text` 的排版结果与内核 `TextMeasure` 是 f32 口径，本层只存 `Layout` 句柄，
//!    桥接等 kernel 接入时统一。
//! 5. 调用方向与辅助显示已裁定（2026-12-25，见协作看板归档）：①保持由 document/layers
//!    调本层建树，`Scene` 是被动数据，本层不反向读文档（Cargo 依赖仅
//!    contracts/image/text）；若将来要本层主动读文档，需把本层上移到比 document 更高的
//!    层级。②参考线 / 网格 / 选区边框归 `editor` 独立叠加显示树（`2d场景.md` §12/§14），
//!    本层不加「仅显示」节点标记，辅助线不进入可导出的 Figma/PSD 内容模型。
//! 6. 区域合成 / 区域导出已接（[`composite::CompositeOptions::region`]、[`export::CanvasExport::region`]）：
//!    输出缓冲就是区域取整尺寸，内容按 `-origin` 平移，一份像素都不多算。
//!    旧名 `ExportOptions` 已删除（`geom23_2d` 已切到 `CanvasExport`）；契约
//!    `format::ExportOptions` 是格式参数，二者不同名同义。
//! 7. 像素层尺寸不再要求等于画板：`composite::place_pixels` 按内容变换反向双线性采样，
//!    小层落在自己的位置上（`image::blend` 的同尺寸约束由本层「先落到画板」消化）。
//! 8. `image::blend` 的合成式（`Co = (1-as)·Cb + as·Cr`）在输出 alpha < 1 时按直通值写入，
//!    串联两次会把颜色再衰减一次（实测：0.5 不透明层套一层隔离组 → 0.25）。本层让根直接
//!    叠画板规避了这一层，但「组里再套不透明组」仍会遇到；等 image 把「除以输出 alpha」的
//!    直通口径补齐后再放开多层不透明嵌套的期望值。
//! 9. 文字层已接通：`geom23_text::outline::glyph_outline` 出轮廓（TrueType `glyf`），
//!    [`composite`] 真光栅化；`CFF ` 轮廓在 text 侧仍显式 `Unsupported`，遇到 CFF 字体会一路报上来。
//! 10. 绘制列表（[`draw_list`]）不带字体资源，`Content::Text` 在该入口显式报错——文字要上屏请走
//!     「先组合成像素」的路径；是否给绘制列表加文字项（需把资源表带进 walk）记在协作看板待拍板。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_node/01_id.rs"]
pub mod id;
#[path = "01_node/02_transform.rs"]
pub mod transform;
#[path = "01_node/03_node.rs"]
pub mod node;
#[path = "01_node/04_scene.rs"]
pub mod scene;

#[path = "02_path/01_stroke.rs"]
pub mod stroke;
#[path = "02_path/02_boolean.rs"]
pub mod boolean;
#[path = "02_path/03_simplify.rs"]
pub mod simplify;
#[path = "02_path/04_extent.rs"]
pub mod extent;
#[path = "02_path/05_rings.rs"]
pub mod rings;
#[path = "02_path/06_raster.rs"]
pub mod raster;
#[path = "02_path/07_text.rs"]
pub mod text_raster;
#[path = "02_path/08_glyph.rs"]
pub mod glyph;
#[path = "02_path/09_paint.rs"]
pub mod paint;
#[path = "02_path/10_hit.rs"]
pub mod hit;

#[path = "03_content/01_content.rs"]
pub mod content;
#[path = "03_content/02_resources.rs"]
pub mod resources;

#[path = "04_composite/01_composite.rs"]
pub mod composite;

#[path = "05_cache/01_cache.rs"]
pub mod cache;

#[path = "06_output/01_draw_list.rs"]
pub mod draw_list;
#[path = "06_output/02_export.rs"]
pub mod export;
