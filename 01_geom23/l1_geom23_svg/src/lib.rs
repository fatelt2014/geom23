//! `geom23_svg`：SVG 层（能力层 `l1_`，设计见 `l1_geom23_svg/svg.md`）。
//!
//! # 定位
//!
//! 以 W3C SVG 标准为准，把 SVG 文本解析成 2D 场景能用的几何与绘制描述。
//! 只回答「这个 SVG 里有什么、怎么画」：**不负责**上屏（属 render）、文字排版与字形
//! （属 `geom23_text`）、像素级滤镜计算与渐变光栅化（属 `geom23_image`）、场景树执行
//! （属 scene2d）、脚本与交互（`svg.md` §1 §9 §10）。
//!
//! # 依赖口径
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `base`（`Point2D` / `Rect2D`）、`curve`（`Segment` / `FillRule` / `CapStyle` / `JoinStyle` / `PathDesc`）、`space::AffineTransform`、`svg::SvgEditable`、`error` |
//! | `geom23_geom2d` | 基本形状、圆弧 → 三次、渐变色标与 `KAPPA` 的唯一真值（[`arc`] [`shapes`] [`gradient`]） |
//! | `geom23_math` | 仿射矩阵构造、贝塞尔求值与紧包围盒（[`syntax`] [`path`]），以及 sRGB 传递函数与 HSL→RGB（[`paint`]） |
//!
//! 零第三方依赖：不引入 `quick-xml` / `roxmltree` / `svgtypes` / `cssparser`。
//!
//! # 数据口径
//!
//! - 长度一律 **f64 用户单位**：单位换算在 [`length`]，`viewBox` 映射在 [`viewbox`]。
//! - 坐标：**2D 画布口径，Y 向下、左上原点**（`00_doc/00_契约.md` §2.6）；矩阵行主序、
//!   行向量左乘 `p' = p * M`，平移在第 4 行；对角色的角度是「屏幕上看是顺时针」。
//! - 颜色：属性里读到的是 sRGB 编码值，出 crate 前统一转**线性 `Color4`**（§2.3），
//!   alpha 非预乘。转换入口只有 [`paint::parse_color`]。
//! - 路径：本层按**子路径**组织（[`path::SubPath`]），段类型复用契约 `curve::Segment`
//!   （绝对端点）；二次贝塞尔在 [`path`] 里统一升成三次，弧线在 [`arc`] 里转三次。
//!
//! # 目录（对应 `svg.md` §3 §4 的九个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_parser` | XML 词法与元素解析、属性/数字/`transform` | [`xml`] [`syntax`] |
//! | `02_dom` | 元素树、`id` 表、引用与成环检查 | [`node`] [`refs`] |
//! | `03_style` | 属性枚举、层叠、继承、`style=""` | [`property`] [`cascade`] |
//! | `04_units` | 单位换算、`viewBox` 与 `preserveAspectRatio` | [`length`] [`viewbox`] |
//! | `05_geometry` | `d` 数据、弧线转贝塞尔、基本形状转路径 | [`pathdata`] [`arc`] [`shapes`] [`path`] |
//! | `06_paint` | `fill` / `stroke`、渐变、图案、标记 | [`paint`] [`gradient`] [`pattern`] |
//! | `07_effects` | `clipPath` / `mask` / `filter` 及滤镜原语 | [`clip_mask`] [`filter`] |
//! | `08_text` | `text` / `tspan` / `textPath` 的结构描述 | [`text`] |
//! | `09_builder` | 按文档序组装 2D 场景节点、`SvgEditable` | [`builder`] |
//! | `10_write` | 全仓唯一 `<svg>` 序列化（图元 → SVG 文本，线性色写回 sRGB） | [`write`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math`、`l1_geom23_image` 一致；workspace 的
//! `rustfmt.toml` 已关掉 `reorder_modules`，序号不会被格式化打乱）。
//!
//! # 骨架状态（2026-12-25，对应 `svg.md` §12 的落地顺序）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`xml`] [`syntax`] [`node`] [`refs`] [`length`] [`viewbox`] [`pathdata`] [`arc`] [`shapes`] [`path`] | **已落地**，带单测（全部 `d` 指令、弧线转三次、形状转路径） |
//! | 二 | [`property`] [`cascade`] [`paint`] [`gradient`] [`pattern`] | 层叠 / 继承 / 颜色 / 渐变 / 图案解析**已落地**；`<style>` 只支持 `tag` / `.class` / `#id` / `*` 四种简单选择器 |
//! | 三 | [`clip_mask`] [`filter`] [`text`] | 结构与解析已落地；滤镜求值、文字排版一律 `Unsupported`（归属 image / text） |
//! | 四 | [`builder`] | 文档序组装、`use` 展开、`SvgEditable` 的 diff/undo 已落地；动画（SMIL / CSS）不接 |
//!
//! 未接通的入口都返回 [`SvgError::Unsupported`] 并写明口径，**禁止静默降级**
//! （`svg.md` §11 与 `00_doc/00_契约.md` §7 的口径一致）。
//!
//! # 交接提醒（缺 API / 缺契约的地方，都在对应文件顶部留了十行块）
//!
//! 1. `svg.md` §2 说本层实现 `svg` / `path` / `paint` / `io` 四份契约，但 `l0_geom23_contracts`
//!    里只有 `svg`（且只有 `SvgEditable` + `SvgDiffSummary`）与 `curve`（`Segment` /
//!    `FillRule` / `CapStyle` / `JoinStyle` / `PathDesc` / `StrokeStyle`）；**没有** `path`、
//!    `paint`、`io` 契约。本层先用 `curve` + 自留类型顶上，建议契约层补
//!    `path::PathData` / `paint::Paint` / `io::SvgDocument` 三条。
//! 2. `geom23_num` 在 workspace 里**还不存在**，`svg.md` §8 的数值计算目前没有落点；本层只用
//!    `f64` 与 `geom23_math` 的曲线 / 仿射工具，不引入数组与线代。
//! 3. 仿射乘法与点映射已转发契约 `space::AffineTransform`（[`syntax`] 只是薄包装），矩阵构造走
//!    `geom23_math::affine2d`；sRGB 传递函数与 HSL→RGB 已改走 `geom23_math`（[`paint`] 只再导出）。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_parser/01_xml.rs"]
pub mod xml;
#[path = "01_parser/02_syntax.rs"]
pub mod syntax;

#[path = "02_dom/01_node.rs"]
pub mod node;
#[path = "02_dom/02_refs.rs"]
pub mod refs;

#[path = "03_style/01_property.rs"]
pub mod property;
#[path = "03_style/02_cascade.rs"]
pub mod cascade;

#[path = "04_units/01_length.rs"]
pub mod length;
#[path = "04_units/02_viewbox.rs"]
pub mod viewbox;

#[path = "05_geometry/01_pathdata.rs"]
pub mod pathdata;
#[path = "05_geometry/02_arc.rs"]
pub mod arc;
#[path = "05_geometry/03_shapes.rs"]
pub mod shapes;
#[path = "05_geometry/04_path.rs"]
pub mod path;

#[path = "06_paint/01_paint.rs"]
pub mod paint;
#[path = "06_paint/02_gradient.rs"]
pub mod gradient;
#[path = "06_paint/03_pattern.rs"]
pub mod pattern;

#[path = "07_effects/01_clip_mask.rs"]
pub mod clip_mask;
#[path = "07_effects/02_filter.rs"]
pub mod filter;

#[path = "08_text/01_text.rs"]
pub mod text;

#[path = "09_builder/01_scene.rs"]
pub mod builder;

#[path = "10_write/01_write.rs"]
pub mod write;
