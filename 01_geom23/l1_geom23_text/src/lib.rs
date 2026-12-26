//! `geom23_text`：文字排版层（能力层 `l1_`，设计见 `l1_geom23_text/文本.md`）。
//!
//! # 定位
//!
//! 把文字与字体变成**排好版的字形位置与字形轮廓**，供 2D、SVG、UI 与 3D 使用：
//! 只回答「这段文字里每个字形放在哪、长什么样」，**不负责**上屏（属 render）、
//! 文本输入与编辑交互（属 editor / ui）、拼写检查、文件读写（`文本.md` §1 §11）。
//!
//! # 依赖口径
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `font`（`FaceId` / `FontFace` / `FontMetrics` / `FontProvider` / `FallbackChain`，Stable）、`base`（`Point2D` / `Rect2D`）、`curve`（`Segment` / `FillRule` / `PathDesc`）、`error` |
//! | `geom23_math` | **本期没有调用点**（排版是逐字形推进量累加，不用线代与数组核），不声明空依赖 |
//! | `geom23_num` | workspace 里**不存在**，见交接提醒第 1 条 |
//!
//! 零第三方依赖：HarfBuzz / OpenType 解析的绑定留在一期的 `shaping` / `outline`，
//! 且必须留在本 crate 内部（§9），对外只暴露本层的 `ShapedGlyph` / `PathDesc`。
//!
//! # 数据口径
//!
//! - 单位 **pt、f64**（§6 末条）；换算成像素由调用方给每英寸点数，本层不碰 `dpi`。
//! - 坐标：**2D 画布口径，原点在文字块左上、Y 向下**（§7.1）；竖排原点在右上、
//!   行从右到左，四期落地。
//! - 字形簇的 `cluster` 一律是**源串字节偏移**，与契约 `text::TextLine::text_range` 同口径。
//! - 字体度量的换算（`units_per_em` → pt）归 platform 的 `FontProvider`；
//!   本层只消费已换算好的 [`geom23_contracts::font::FontMetrics`]。
//!
//! # 目录（对应 `文本.md` §4 的七个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_font` | 族 → 面匹配、sfnt 表目录、契约 `FontProvider` 封装 | [`face`] [`sfnt`] [`resolver`] |
//! | `02_shaping` | 排版特性开关、字形整形 | [`feature`] [`shaping`] |
//! | `03_bidi` | 方向判定、按方向切段 | [`bidi`] |
//! | `04_line_break` | 换行机会、避头尾、标点挤压（`break` 是关键字，模块名 `line_break`） | [`line_break`] [`kinsoku`] |
//! | `05_layout` | 样式（`CharStyle` / `ParagraphStyle`）、行 / 列 / 段数据模型、分行与对齐 | [`style`] [`line`] [`layout`] |
//! | `06_outline` | 字形轮廓 → 路径、字体网格 → 画布映射 | [`outline`] |
//! | `07_measure` | 光标、命中、行盒 | [`measure`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math`、`l1_geom23_image`、`l1_geom23_svg` 一致；
//! workspace 的 `rustfmt.toml` 已关掉 `reorder_modules`）。
//!
//! # 实现状态（2026-12-25，对应 `文本.md` §13 的五期）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`face`] [`sfnt`] [`resolver`] [`feature`] [`shaping`] [`outline`] | ✅️ 面匹配、sfnt 表目录、`FontProvider` 封装、特性开关、`cmap`+`hmtx` 整形（[`shaping::FontShaper`]）、TrueType 轮廓解析（`loca`/`glyf`）与轮廓 → 路径全通；`GSUB`/`GPOS` 未做（`offset` 恒 0） |
//! | 二 | [`line_break`] [`style`] [`line`] [`layout`] | ✅️ 换行机会、样式（`CharStyle` / `ParagraphStyle`）、行 / 列 / 段模型（`Line` 与 `Column` 并存）、分行 + 行高 + 基线 + 对齐 + 两端对齐、**多段拼接**（[`layout::layout_paragraphs`]）全通 |
//! | 三 | [`bidi`] [`kinsoku`] | ✅️ UAX #9（P2/P3、X1–X8 显式层级与隔离、W1–W7、N1/N2、I1/I2、L1、L2、括号镜像）与避头尾 / 挤压表；N0 归入 N1/N2，UAX #14 用近似成对表 |
//! | 四 | [`measure`] [`layout::layout_paragraphs`] | ✅️ 光标 / 命中 / 行盒、段内字体回退（[`shaping::FallbackShaper`]）、多段拼接；**竖排仍显式 `Unsupported`**（见下） |
//! | 五 | 对接 | 契约 `text::TextLayout` 由 [`layout::ParagraphLayouter`] 落地；无字体字节时返回 `Unsupported`，不给 0 高度 |
//!
//! **未接通的入口一律返回 [`TextError::Unsupported`] 并写明归属与期次，禁止静默降级**
//! （`00_doc/00_契约.md` §7 口径）。当前只剩若干处，全部记在 `工作进度.md` 与协作看板：
//!
//! 1. 竖排（[`layout`]）：**列模型已按裁定落地**——[`line::Column`] 与 [`line::Line`] 并存、
//!    [`line::VerticalLayout`] 按右上原点从右到左排、缺 `vmtx` 时 [`line::Column::vertical_advance`]
//!    按 em 推进兜底；仍缺的是「字形旋转 / 竖向变体」与 [`measure`] 的竖排版命中与光标，
//!    故 `paragraph.vertical` 继续显式 `Unsupported`，不交半成品旋转逻辑。
//! 2. `CFF `（OTTO）轮廓（[`outline`]）：缺 Type2 charstring 解释器。
//! 3. `GSUB` / `GPOS`：连字、字距、组合符号定位。
//! 4. UAX #14 完整成对表与表情 / 区域指示符、[`kinsoku::Mojikumi`] 的 Adobe 四表精确挤压值、N0 括号配对。
//!
//! 2–4 按协作看板 2026-12-25 裁定列为**非阻塞路线图**（零三方下自研 CFF 解释器与 OpenType 表成本高）：
//! 拉丁与 CJK 常规文本可用，缺表 / 缺字形一律显式错误或 `notdef` 计数，不伪装已支持。
//! 建议推进顺序：UAX #14 与挤压 → GSUB/GPOS 常用特性 → CFF 轮廓（emoji 随需求）。
//!
//! # 命名（协作看板 2026-12-25 裁定）
//!
//! 本层的字符样式原名 `TextStyle`，与契约 `kernel/text::TextStyle` 同名不同义（本层 f64 / pt /
//! OpenType 特性 / 字距词距 / 下划线删除线，契约 f32 / 回退链 / 基础字号行高字重）。
//! 按裁定改为 [`style::CharStyle`]，段落样式仍是 [`style::ParagraphStyle`]，**不留旧名别名**；
//! 契约 ↔ 本层的转换由 l3 适配层做双向转换。
//!
//! # 交接提醒（缺 API / 缺契约的地方，都在对应文件顶部留了块）
//!
//! 1. `文本.md` §9 列 `geom23_contracts` / `geom23_math` / `geom23_num` 三个依赖，
//!    但 `geom23_num` 在 workspace 里**不存在**，`geom23_math` 本期无调用点；
//!    两者都等真正要用（曲线极值、数组核）时再加，先不挂空依赖。
//! 2. 契约 `text`（Provisional）的 `TextStyle` / `TextMetrics` / `TextLine` /
//!    `TextMeasure` / `TextLayout` 是**内核口径**（f32、只出尺寸与行区间）；
//!    本层 §5 的 `CharStyle` / `ParagraphStyle` / `Layout` 是**排版口径**（f64、pt、带字形）。
//!    两者的桥接已落地在 [`layout::ParagraphLayouter::layout`]：契约 `TextLayout` 是**对外**
//!    排版入口，契约样式进来、`TextLine`（字节区间 / 基线 / 行宽）出去；
//!    本层自带名词只留内部的整形缝 [`shaping::TextShaper`]，不另立对外排版概念
//!    （裁定：以契约为准，不自定义）。判据全绿：`TextLayout` / `TextMeasure` 两栏都已消失——
//!    `TextLayout` 由 [`layout::ParagraphLayouter`] 落地，`TextMeasure` 由
//!    [`text_measure::TextMeasurer`] 落地（真排版优先，无字体时显式估算并
//!    [`text_measure::TextMeasurer::fallback_count`] 计数；product 只注入，不再自持估算公式）。
//! 3. 契约 `font::FontProvider` **没有字体字节出口**，本层只能自持 [`fontdata::FontData`]，
//!    平台侧把字节交进来（[`store::FontStore`]）；缺口已写进协作看板 `geom23_text`。
//! 4. 行内基线以上高度与行高在字体度量接入前用 [`layout::ASCENT_RATIO`] 与
//!    [`style::DEFAULT_LINE_HEIGHT_RATIO`] 兜底，接 `FontMetrics` 真值时接口不变。
//! 5. 双向已按 UAX #9 出真实层级与显示序（[`bidi::resolve_levels`] / [`bidi::visual_order`]）；
//!    `align` 的 `Start` / `End` 仍按 LTR 口径处理。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_font/01_face.rs"]
pub mod face;
#[path = "01_font/02_sfnt.rs"]
pub mod sfnt;
#[path = "01_font/03_resolver.rs"]
pub mod resolver;
#[path = "01_font/04_cmap.rs"]
pub mod cmap;
#[path = "01_font/05_metrics.rs"]
pub mod metrics;
#[path = "01_font/06_glyf.rs"]
pub mod glyf;
#[path = "01_font/07_fontdata.rs"]
pub mod fontdata;
#[path = "01_font/08_store.rs"]
pub mod store;
#[cfg(any(test, feature = "test-fonts"))]
#[path = "09_tests_support.rs"]
pub mod tests_support;

#[path = "02_shaping/01_feature.rs"]
pub mod feature;
#[path = "02_shaping/02_shaping.rs"]
pub mod shaping;

#[path = "03_bidi/01_bidi.rs"]
pub mod bidi;

#[path = "04_line_break/01_line_break.rs"]
pub mod line_break;
#[path = "04_line_break/02_kinsoku.rs"]
pub mod kinsoku;

#[path = "05_layout/01_style.rs"]
pub mod style;
#[path = "05_layout/02_line.rs"]
pub mod line;
#[path = "05_layout/03_layout.rs"]
pub mod layout;

#[path = "06_outline/01_outline.rs"]
pub mod outline;

#[path = "07_measure/01_measure.rs"]
pub mod measure;
#[path = "07_measure/02_text_measure.rs"]
pub mod text_measure;
