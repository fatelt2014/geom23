//! 字形整形：字符序列 → 字形序列（`文本.md` §4 `shaping`、§5 `ShapedGlyph` / `GlyphRun`）。
//!
//! # 口径
//!
//! - 字形单位一律 **pt、f64**，与 [`crate::style::CharStyle`] 一致；
//!   指针在字体设计网格里，换算是 `size / units_per_em`（`文本.md` §6 末条）。
//! - `cluster` 是**源串字节偏移**（与契约 `text::TextLine::text_range` 同口径），
//!   一个字形簇里多个字形共享同一个 `cluster`（连字、组合符号）。
//! - 整形算法以 HarfBuzz 为准（`文本.md` §2），但**不引第三方**：真实实现是
//!   [`FontShaper`]（单字体）与 [`FallbackShaper`]（段内字体回退，§7.3）；
//!   [`OpenTypeShaper`] 是默认整形入口：读装配期登记的默认字体链并走同一套
//!   `cmap`+`hmtx` 回退整形，未登记任何字体时显式 `Unsupported`。
//!
//! # 交接提醒（缺 API）
//!
//! 1. 自研 `GSUB` / `GPOS` 解释器尚未接入（V2 也没有）：接入时在
//!    [`FontShaper`] / [`FallbackShaper`] 的字形生成后补布局表，`ShapedGlyph` /
//!    `GlyphRun` 的字段与语义不动。
//! 2. 整形需要 `cmap`（字符 → 字形）与 `hmtx`（前进量），两者都在
//!    [`crate::sfnt`] 之外：`sfnt` 只给表字节，解析入口随一期一起补。
//! 3. 缺字回退（§7.3）在 `layout` 里按段处理，整形器只负责「一段一种字体」。

use crate::bidi::TextDirection;
use crate::error::{Result, TextError};
use crate::face::FontFaceRef;
use crate::style::CharStyle;

/// 一个排好位的字形（`文本.md` §5）。
///
/// `advance` 是笔位推进量，`offset` 是相对笔位的附加偏移（组合符号、字距微调），
/// 两者都是 `[x, y]`，单位 pt，Y 向下。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShapedGlyph {
    /// 字形编号（字体内）。
    pub glyph_id: u32,
    /// 源串字节偏移（同一字形簇共享）。
    pub cluster: u32,
    /// 笔位推进量。
    pub advance: [f64; 2],
    /// 相对笔位的附加偏移。
    pub offset: [f64; 2],
}

impl ShapedGlyph {
    /// 只有横向推进量、无附加偏移的常见情形。
    pub fn new(glyph_id: u32, cluster: u32, advance: f64) -> Self {
        Self {
            glyph_id,
            cluster,
            advance: [advance, 0.0],
            offset: [0.0, 0.0],
        }
    }
}

/// 一段同一字体、同一方向的字形序列（`文本.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphRun {
    /// 本段使用的面。
    pub font: FontFaceRef,
    /// 本段方向。
    pub direction: TextDirection,
    /// 字形序列，逻辑序。
    pub glyphs: Vec<ShapedGlyph>,
}

impl GlyphRun {
    /// 整段横向推进量之和。
    pub fn advance(&self) -> f64 {
        self.glyphs.iter().map(|glyph| glyph.advance[0]).sum()
    }

    /// 本段覆盖的字节区间 `[起, 止)`；空段返回 `None`。
    pub fn cluster_span(&self) -> Option<(u32, u32)> {
        let first = self.glyphs.first()?.cluster;
        let last = self.glyphs.last()?.cluster;
        Some((first.min(last), first.max(last)))
    }
}

/// 整形器：把一段**单一字体、单一方向**的文字整成 [`GlyphRun`]。
///
/// 拆段（双向、字体回退）由调用方做，整形器只回答「这一段里字形怎么排」。
pub trait TextShaper {
    /// 整形一段文字；返回按逻辑序排列的运行结果。
    fn shape(&self, text: &str, style: &CharStyle) -> Result<Vec<GlyphRun>>;
}

/// OpenType 整形器：默认整形入口。
///
/// 默认字体链由调用方在装配期登记（[`Self::add_font`] / [`Self::set_fonts`]，
/// 与 V2 `FontSet` 同一口径：按面顺序回退，`cmap` 取字形、`hmtx` 取推进量）。
/// 没有登记字体时恒返回 [`TextError::Unsupported`]，**不编造字形**：上层拿到错误就知道
/// 「这段文字没被排出」，而不是拿到一条零宽的空行。
///
/// 字体里有 `GSUB` / `GPOS` 时本层仍按 V2 口径不解释布局表（无连字 / 字距 / mark 定位）；
/// [`FontShaper::has_layout_tables`] 可查。
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenTypeShaper;

thread_local! {
    /// 进程内默认字体链（按登记顺序回退）；`OpenTypeShaper` 是零大小类型，
    /// 默认 `layout()` 不接收字体参数，字体由装配期登记到这里。
    static DEFAULT_FONTS: core::cell::RefCell<Vec<(crate::fontdata::FontData, FontFaceRef)>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

impl OpenTypeShaper {
    /// 追加一份默认字体（按登记顺序参与缺字回退）。
    pub fn add_font(font: crate::fontdata::FontData, face: FontFaceRef) {
        DEFAULT_FONTS.with(|fonts| fonts.borrow_mut().push((font, face)));
    }

    /// 替换整条默认字体链（空表等价于清空）。
    pub fn set_fonts(fonts: Vec<(crate::fontdata::FontData, FontFaceRef)>) {
        DEFAULT_FONTS.with(|slot| *slot.borrow_mut() = fonts);
    }

    /// 清空默认字体链。
    pub fn clear_fonts() {
        DEFAULT_FONTS.with(|fonts| fonts.borrow_mut().clear());
    }

    /// 当前默认字体链长度。
    #[must_use]
    pub fn font_count() -> usize {
        DEFAULT_FONTS.with(|fonts| fonts.borrow().len())
    }
}

impl TextShaper for OpenTypeShaper {
    fn shape(&self, text: &str, style: &CharStyle) -> Result<Vec<GlyphRun>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let fonts = DEFAULT_FONTS.with(|slot| slot.borrow().clone());
        if fonts.is_empty() {
            return Err(TextError::Unsupported(
                "OpenType 整形需要字体字节：契约 FontProvider 没有字体数据出口（见协作看板）",
            ));
        }
        FallbackShaper::new(fonts).shape(text, style)
    }
}

/// 带字体字节的整形器：`cmap` 取字形、`hmtx` 取推进量（`文本.md` §4 `shaping`）。
///
/// # 已接通
///
/// - 字符 → 字形（`cmap` 格式 4 / 12）；
/// - 横向推进量（`hmtx`，`size / units_per_em` 换算成 pt）；
/// - `cluster` 记源串**字节偏移**（与契约 `TextLine::text_range` 同口径）。
///
/// # 未接通（显式差异，不假装做过）
///
/// `GSUB`（连字 / 上下文替换）与 `GPOS`（字距、组合符号定位、mark 挂接）需要 OpenType
/// 布局表解释器，本层没写：每个字符各出一个字形、`offset` 恒 0，段内不做字距调整。
/// 这对「每个字符一个字形、无字偶距」的文字（拉丁常规文本、CJK）是正确结果，
/// 对阿拉伯文连写、天城文重排、以及带字偶距的排版不适用——调用方看
/// [`FontShaper::has_layout_tables`] 就知道该不该指望它。
#[derive(Clone, Debug)]
pub struct FontShaper {
    font: crate::fontdata::FontData,
    face: FontFaceRef,
    direction: TextDirection,
}

impl FontShaper {
    /// 用一份字体与它对应的面描述建整形器，默认从左到右。
    pub fn new(font: crate::fontdata::FontData, face: FontFaceRef) -> Self {
        Self {
            font,
            face,
            direction: TextDirection::LeftToRight,
        }
    }

    /// 改段方向（调用方按 `bidi` 分段后给）。
    pub fn with_direction(mut self, direction: TextDirection) -> Self {
        self.direction = direction;
        self
    }

    /// 读字体。
    pub fn font(&self) -> &crate::fontdata::FontData {
        &self.font
    }

    /// 字体里是否有 `GSUB` / `GPOS`（有也不代表本层会用：见类型文档的未接通口径）。
    pub fn has_layout_tables(&self) -> bool {
        crate::sfnt::SfntFont::parse(self.font.bytes())
            .map(|font| {
                font.table(crate::sfnt::GSUB).is_some() || font.table(crate::sfnt::GPOS).is_some()
            })
            .unwrap_or(false)
    }

    /// 缺字统计：整形时被映射到 0 号 `.notdef` 的簇数。
    pub fn missing_clusters(&self, text: &str) -> usize {
        text.char_indices()
            .filter(|(_, ch)| self.font.glyph_index(*ch).is_none() && !ch.is_whitespace())
            .count()
    }
}

impl TextShaper for FontShaper {
    fn shape(&self, text: &str, style: &CharStyle) -> Result<Vec<GlyphRun>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        if !style.size.is_finite() || style.size <= 0.0 {
            return Err(TextError::Font("字号必须为有限正数".into()));
        }
        let mut glyphs = Vec::with_capacity(text.chars().count());
        for (offset, ch) in text.char_indices() {
            // 缺字按 OpenType 口径落到 0 号 .notdef（真字形，不是编造），推进量照 hmtx 取。
            let glyph_id = self.font.glyph_index(ch).unwrap_or(0);
            let advance = self.font.advance(glyph_id, style.size);
            glyphs.push(ShapedGlyph::new(glyph_id, offset as u32, advance));
        }
        Ok(vec![GlyphRun {
            font: self.face.clone(),
            direction: self.direction,
            glyphs,
        }])
    }
}

/// 缺字回退整形器：一串字体按顺序试，取第一个**有这个字形**的（`文本.md` §7.3 段内回退）。
///
/// 连续落在同一字体的字符合并成一个 [`GlyphRun`]，所以一段文字里出现多种字体时，
/// 返回的是多个运行段——上层 `PlacedRun` 已经带 `GlyphRun::font`，不用另加字段。
/// 所有字体都没有该字形时，落到**首个字体**的 0 号 `.notdef`（不在字体之间乱跳）。
#[derive(Clone, Debug)]
pub struct FallbackShaper {
    fonts: Vec<(crate::fontdata::FontData, FontFaceRef)>,
    direction: TextDirection,
}

impl FallbackShaper {
    /// 按优先级给一串字体。
    pub fn new(fonts: Vec<(crate::fontdata::FontData, FontFaceRef)>) -> Self {
        Self {
            fonts,
            direction: TextDirection::LeftToRight,
        }
    }

    /// 改段方向。
    pub fn with_direction(mut self, direction: TextDirection) -> Self {
        self.direction = direction;
        self
    }

    /// 字体链长度。
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// 是否没有字体（此时 [`TextShaper::shape`] 显式报错，不编造字形）。
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }

    /// 某个字符会被哪一份字体接住（下标）；都没有返回 `None`。
    pub fn font_for(&self, ch: char) -> Option<usize> {
        self.fonts
            .iter()
            .position(|(font, _)| font.glyph_index(ch).is_some())
    }

    /// 缺字统计（与 [`FontShaper::missing_clusters`] 同口径，但算「整条链都没有」）。
    pub fn missing_clusters(&self, text: &str) -> usize {
        text.chars()
            .filter(|ch| !ch.is_whitespace() && self.font_for(*ch).is_none())
            .count()
    }
}

impl TextShaper for FallbackShaper {
    fn shape(&self, text: &str, style: &CharStyle) -> Result<Vec<GlyphRun>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        if self.fonts.is_empty() {
            return Err(TextError::Unsupported(
                "字体回退链为空：没有字体可整形（不做假字形）",
            ));
        }
        if !style.size.is_finite() || style.size <= 0.0 {
            return Err(TextError::Font("字号必须为有限正数".into()));
        }
        let mut runs: Vec<GlyphRun> = Vec::new();
        let mut current: Option<usize> = None;
        for (offset, ch) in text.char_indices() {
            let chosen = self.font_for(ch).unwrap_or(0);
            let (font, face) = &self.fonts[chosen];
            let glyph_id = font.glyph_index(ch).unwrap_or(0);
            let advance = font.advance(glyph_id, style.size);
            let glyph = ShapedGlyph::new(glyph_id, offset as u32, advance);
            match current {
                Some(index) if index == chosen => {
                    if let Some(run) = runs.last_mut() {
                        run.glyphs.push(glyph);
                    }
                }
                _ => {
                    runs.push(GlyphRun {
                        font: face.clone(),
                        direction: self.direction,
                        glyphs: vec![glyph],
                    });
                    current = Some(chosen);
                }
            }
        }
        Ok(runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::TextError;
    use geom23_contracts::font::FaceId;

    /// 默认字体链是进程内共享状态：测试串行访问，避免并发污染。
    pub(crate) static DEFAULT_FONT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn run() -> GlyphRun {
        GlyphRun {
            font: FontFaceRef {
                face: FaceId(1),
                family: "Test".into(),
            },
            direction: TextDirection::LeftToRight,
            glyphs: vec![ShapedGlyph::new(3, 0, 6.0), ShapedGlyph::new(4, 1, 7.0)],
        }
    }

    #[test]
    fn advance_sums_glyphs() {
        assert!((run().advance() - 13.0).abs() < 1e-9);
    }

    #[test]
    fn cluster_span_covers_first_and_last() {
        assert_eq!(run().cluster_span(), Some((0, 1)));
        let empty = GlyphRun {
            glyphs: Vec::new(),
            ..run()
        };
        assert_eq!(empty.cluster_span(), None);
    }

    #[test]
    fn open_type_shaper_is_explicitly_unsupported_without_default_fonts() {
        let _guard = DEFAULT_FONT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        OpenTypeShaper::clear_fonts();
        let style = CharStyle::new(10.0);
        assert!(matches!(
            OpenTypeShaper.shape("hi", &style),
            Err(TextError::Unsupported(_))
        ));
    }

    #[test]
    fn open_type_shaper_uses_registered_default_fonts() {
        let _guard = DEFAULT_FONT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        OpenTypeShaper::clear_fonts();
        let face = FontFaceRef {
            face: FaceId(5),
            family: "Tiny".into(),
        };
        OpenTypeShaper::add_font(crate::tests_support::tiny_font(), face.clone());
        assert_eq!(OpenTypeShaper::font_count(), 1);
        let style = CharStyle::new(10.0);
        let runs = OpenTypeShaper.shape("AA", &style).expect("默认整形应走登记的字体");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].font, face);
        assert_eq!(runs[0].glyphs.len(), 2);
        assert_eq!(runs[0].glyphs[0].glyph_id, 1);
        assert!((runs[0].advance() - 12.0).abs() < 1e-9);
        assert!(OpenTypeShaper.shape("", &style).unwrap().is_empty());
        OpenTypeShaper::clear_fonts();
        assert_eq!(OpenTypeShaper::font_count(), 0);
    }

    #[test]
    fn font_shaper_maps_chars_and_advances() {
        let font = crate::tests_support::tiny_font();
        let face = FontFaceRef {
            face: FaceId(7),
            family: "Tiny".into(),
        };
        let shaper = FontShaper::new(font, face.clone());
        let style = CharStyle::new(10.0);
        let runs = shaper.shape("AA", &style).expect("整形");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].font, face);
        assert_eq!(runs[0].direction, TextDirection::LeftToRight);
        // unitsPerEm = 100，字形 1 前进量 60 → 10pt 时 6pt。
        assert!((runs[0].glyphs[0].advance[0] - 6.0).abs() < 1e-9);
        assert_eq!(runs[0].glyphs[0].glyph_id, 1);
        assert_eq!(runs[0].glyphs[1].cluster, 1, "cluster 是字节偏移");
        assert!((runs[0].advance() - 12.0).abs() < 1e-9);
    }

    #[test]
    fn missing_char_falls_to_notdef_and_is_counted() {
        let font = crate::tests_support::tiny_font();
        let shaper = FontShaper::new(
            font,
            FontFaceRef {
                face: FaceId(1),
                family: "Tiny".into(),
            },
        );
        let runs = shaper.shape("Z", &CharStyle::new(10.0)).expect("整形");
        assert_eq!(runs[0].glyphs[0].glyph_id, 0, "缺字落到 .notdef");
        assert_eq!(shaper.missing_clusters("AZ Z"), 2, "两个 Z 缺字，空白不算");
        assert_eq!(shaper.missing_clusters("AA A"), 0);
        assert!(!shaper.has_layout_tables(), "内置字体没有 GSUB/GPOS");
    }

    #[test]
    fn empty_text_shapes_to_no_run() {
        let shaper = FontShaper::new(
            crate::tests_support::tiny_font(),
            FontFaceRef {
                face: FaceId(1),
                family: "Tiny".into(),
            },
        );
        assert!(shaper.shape("", &CharStyle::new(10.0)).unwrap().is_empty());
    }

    fn tiny_pair() -> FallbackShaper {
        FallbackShaper::new(vec![
            (
                crate::tests_support::tiny_font(),
                FontFaceRef {
                    face: FaceId(1),
                    family: "First".into(),
                },
            ),
            (
                crate::fontdata::FontData::parse(crate::tests_support::tiny_cff_font_bytes())
                    .expect("OTTO 可解析"),
                FontFaceRef {
                    face: FaceId(2),
                    family: "Second".into(),
                },
            ),
        ])
    }

    #[test]
    fn fallback_picks_the_first_font_that_has_the_glyph() {
        let shaper = tiny_pair();
        assert_eq!(shaper.font_for('A'), Some(0));
        assert_eq!(shaper.len(), 2);
        assert!(!shaper.is_empty());
        // 两份夹具都只登记了 'A'，所以 'Z' 走缺字。
        assert_eq!(shaper.font_for('Z'), None);
        assert_eq!(shaper.missing_clusters("AZ A"), 1);
    }

    #[test]
    fn fallback_splits_runs_per_font_and_keeps_clusters() {
        let shaper = tiny_pair();
        let runs = shaper.shape("AA", &CharStyle::new(10.0)).expect("整形");
        assert_eq!(runs.len(), 1, "同一字体不拆段");
        assert_eq!(runs[0].glyphs.len(), 2);
        assert_eq!(runs[0].glyphs[1].cluster, 1);
        // 缺字落首个字体的 .notdef，不跨字体乱跳。
        let missing = shaper.shape("Z", &CharStyle::new(10.0)).expect("整形");
        assert_eq!(missing[0].font.face, FaceId(1));
        assert_eq!(missing[0].glyphs[0].glyph_id, 0);
    }

    #[test]
    fn empty_fallback_chain_is_explicit() {
        let shaper = FallbackShaper::new(Vec::new());
        assert!(matches!(
            shaper.shape("a", &CharStyle::new(10.0)),
            Err(TextError::Unsupported(_))
        ));
    }
}
