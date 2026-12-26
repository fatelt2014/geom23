//! 段落排版：分行、行高、基线、对齐、两端对齐（`文本.md` §4 `layout`、§6 排版流程、§7.2）。
//!
//! # 流程（对应 §6）
//!
//! 1. 双向分段（[`crate::bidi::analyze`]）——骨架期由调用方按段调 [`layout_with`]，
//!    本函数先不做多段拼接（三期接）；
//! 2. 整形（[`TextShaper`]，默认 [`OpenTypeShaper`]：走装配期登记的默认字体链，
//!    未登记字体时显式 `Unsupported`）；
//! 3. 换行机会（[`crate::line_break`]）+ 避头尾过滤（[`crate::kinsoku`]）；
//! 4. 分行、行高、基线、对齐、两端对齐；
//! 5. 输出 [`Layout`]。
//!
//! # 一期兜底值
//!
//! 行内基线以上的高度用 [`ASCENT_RATIO`] × 字号，行高用
//! [`crate::style::LineHeight`]；字体度量接入后
//! （`FontMetrics::ascent` / `descent` / `line_gap`）两者都换成真值，接口不变。

use geom23_contracts::base::Point2D;
use geom23_contracts::error::ContractError;
use geom23_contracts::text::{TextLayout, TextLine, TextStyle as ContractStyle};

use crate::error::{Result, TextError};
use crate::kinsoku::allows_break;
use crate::line::{Layout, Line, PlacedRun};
use crate::line_break::{break_opportunities, BreakStrength};
use crate::shaping::{GlyphRun, OpenTypeShaper, ShapedGlyph, TextShaper};
use crate::style::{CharStyle, LineHeight, ParagraphStyle, TextAlign};

/// 基线以上高度占字号的比例（字体度量接入前的兜底）。
pub const ASCENT_RATIO: f64 = 0.8;

/// 排版一段**单一字体、单一方向**的文字。
///
/// 走默认整形器 [`OpenTypeShaper`]：字体链由装配期经
/// [`OpenTypeShaper::add_font`] 登记；未登记字体时返回
/// [`TextError::Unsupported`]——这是刻意显式报错，不是崩。
pub fn layout(text: &str, paragraph: &ParagraphStyle, style: &CharStyle) -> Result<Layout> {
    layout_with(&OpenTypeShaper, text, paragraph, style)
}

/// 用指定整形器排版；`layout` 的实现与测试都走这里。
pub fn layout_with(
    shaper: &dyn TextShaper,
    text: &str,
    paragraph: &ParagraphStyle,
    style: &CharStyle,
) -> Result<Layout> {
    if paragraph.vertical {
        return Err(TextError::Unsupported("竖排（四期）"));
    }
    if !style.size.is_finite() || style.size <= 0.0 {
        return Err(TextError::invalid("字号必须是正的有限数"));
    }
    let max_width = paragraph.max_width.unwrap_or(f64::INFINITY);
    if !max_width.is_nan() && max_width <= 0.0 {
        return Err(TextError::invalid("max_width 必须为正"));
    }

    let runs = shaper.shape(text, style)?;
    let line_height = paragraph.line_height.resolve(style.size);
    let ascent = style.size * ASCENT_RATIO;
    let segments = wrap(text, &runs, paragraph, style, max_width);
    let last_index = segments.len().saturating_sub(1);

    let mut lines = Vec::with_capacity(segments.len());
    for (index, (start, end)) in segments.into_iter().enumerate() {
        let mut line = place_line(text, &runs, start, end, style);
        let top = index as f64 * line_height;
        line.top = top;
        line.height = line_height;
        line.baseline = top + ascent;

        let free = if max_width.is_finite() {
            (max_width - line.width).max(0.0)
        } else {
            0.0
        };
        let shift = align_offset(paragraph.align, free);
        if shift > 0.0 {
            shift_line(&mut line, shift);
        }
        if paragraph.align.is_justified() && index != last_index && max_width.is_finite() {
            justify(text, &mut line, max_width);
        }
        lines.push(line);
    }
    Ok(Layout::from_lines(lines))
}

/// 多段拼接：逐段排版，再按累计高度把多段行表串成一个 [`Layout`]（`文本.md` §6 流程 1）。
///
/// `gap` 是段间距（pt），只加在段与段之间，串首串尾不加。
/// 每段用同一样式；段与段之间的双向隔离由调用方按 [`crate::bidi::analyze`] 分段后决定（本函数不合并段落）。
pub fn layout_paragraphs(
    shaper: &dyn TextShaper,
    texts: &[&str],
    paragraph: &ParagraphStyle,
    style: &CharStyle,
    gap: f64,
) -> Result<Layout> {
    if !gap.is_finite() || gap < 0.0 {
        return Err(TextError::invalid("段间距必须是非负有限数"));
    }
    let mut lines = Vec::new();
    let mut cursor = 0.0;
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            cursor += gap;
        }
        let laid = layout_with(shaper, text, paragraph, style)?;
        for mut line in laid.lines {
            line.top += cursor;
            line.baseline += cursor;
            for placed in &mut line.runs {
                placed.origin[1] += cursor;
            }
            lines.push(line);
        }
        cursor += laid.bounds.height;
    }
    Ok(Layout::from_lines(lines))
}

/// 一行里可分配的空余量按对齐方式折算成起始偏移。
///
/// `Start` / `End` 按 LTR 口径处理；RTL 段的镜像交换随三期双向排版一起做。
pub fn align_offset(align: TextAlign, free: f64) -> f64 {
    let free = free.max(0.0);
    match align {
        TextAlign::Center => free * 0.5,
        TextAlign::Right | TextAlign::End => free,
        TextAlign::Start | TextAlign::Left | TextAlign::Justify => 0.0,
    }
}

/// 分行：按 `max_width` 取最靠后的可行断点，取不到就硬切。
fn wrap(
    text: &str,
    runs: &[GlyphRun],
    paragraph: &ParagraphStyle,
    style: &CharStyle,
    max_width: f64,
) -> Vec<(u32, u32)> {
    let length = text.len() as u32;
    if length == 0 {
        return vec![(0, 0)];
    }
    let points = break_opportunities(text);
    let mut segments = Vec::new();
    let mut start = 0u32;
    while start < length {
        let mut chosen = None;
        for point in points.iter().filter(|point| point.offset > start) {
            // 先量宽：超宽的断点（哪怕它是串尾的强制断点）都不能用，宁可硬切
            if width_of(text, runs, start, point.offset, style) > max_width {
                break;
            }
            if point.strength == BreakStrength::Mandatory {
                chosen = Some(point.offset);
                break;
            }
            if break_allowed_at(text, paragraph, point.offset) {
                chosen = Some(point.offset);
            }
        }
        let end = chosen
            .unwrap_or_else(|| hard_break(text, runs, start, style, max_width))
            .max(next_boundary(text, start));
        segments.push((start, end));
        start = end;
    }
    segments
}

/// 断点两侧的避头尾判定；串尾永远可断。
fn break_allowed_at(text: &str, paragraph: &ParagraphStyle, offset: u32) -> bool {
    let index = offset as usize;
    if index >= text.len() {
        return true;
    }
    let prev = text[..index].chars().next_back();
    let next = text[index..].chars().next();
    match (prev, next) {
        (Some(prev), Some(next)) => allows_break(paragraph.kinsoku, prev, next),
        _ => true,
    }
}

/// 单行硬切：累加前进量，超宽就停在当前字符之前，至少切一个字符。
fn hard_break(text: &str, runs: &[GlyphRun], start: u32, style: &CharStyle, max_width: f64) -> u32 {
    let mut width = 0.0;
    let mut end = start;
    for (offset, _) in text[start as usize..].char_indices() {
        let cluster = start + offset as u32;
        let advance = cluster_advance(text, runs, cluster, style);
        if end > start && width + advance > max_width {
            break;
        }
        width += advance;
        end = next_boundary(text, cluster);
    }
    if end == start {
        next_boundary(text, start)
    } else {
        end
    }
}

/// 某个字节偏移之后的下一个字符边界（越界则返回串尾）。
fn next_boundary(text: &str, offset: u32) -> u32 {
    let index = offset as usize;
    match text[index..].chars().next() {
        Some(ch) => (index + ch.len_utf8()) as u32,
        None => text.len() as u32,
    }
}

/// 区间 `[start, end)` 的横向前进量。
fn width_of(text: &str, runs: &[GlyphRun], start: u32, end: u32, style: &CharStyle) -> f64 {
    let mut width = 0.0;
    for run in runs {
        for glyph in &run.glyphs {
            if glyph.cluster < start || glyph.cluster >= end {
                continue;
            }
            width += glyph_advance(text, glyph, style);
        }
    }
    width
}

/// 某个簇的横向前进量；簇落在连字内部时返回 0（不重复计）。
fn cluster_advance(text: &str, runs: &[GlyphRun], cluster: u32, style: &CharStyle) -> f64 {
    for run in runs {
        if let Some(glyph) = run.glyphs.iter().find(|glyph| glyph.cluster == cluster) {
            return glyph_advance(text, glyph, style);
        }
    }
    0.0
}

/// 单字形的推进量：整形器给的值 + 字距 + 空格词距。
fn glyph_advance(text: &str, glyph: &ShapedGlyph, style: &CharStyle) -> f64 {
    let ch = text
        .get(glyph.cluster as usize..)
        .and_then(|rest| rest.chars().next());
    let word = if ch == Some(' ') {
        style.word_spacing
    } else {
        0.0
    };
    glyph.advance[0].max(0.0) + style.letter_spacing + word
}

/// 把一行区间内的字形摆进 [`Line`]，段原点按顺序累加。
fn place_line(text: &str, runs: &[GlyphRun], start: u32, end: u32, style: &CharStyle) -> Line {
    let mut placed = Vec::new();
    let mut x = 0.0;
    for run in runs {
        let origin = x;
        let mut glyphs = Vec::new();
        for glyph in &run.glyphs {
            if glyph.cluster < start || glyph.cluster >= end {
                continue;
            }
            glyphs.push(*glyph);
            x += glyph_advance(text, glyph, style);
        }
        if !glyphs.is_empty() {
            placed.push(PlacedRun {
                run: GlyphRun {
                    font: run.font.clone(),
                    direction: run.direction,
                    glyphs,
                },
                origin: [origin, 0.0],
                size: style.size,
            });
        }
    }
    Line::new(0.0, 0.0, 0.0, placed, x)
}

fn shift_line(line: &mut Line, dx: f64) {
    for placed in &mut line.runs {
        placed.origin[0] += dx;
    }
}

/// 两端对齐：按间隙权重分配余量——空格与汉字之间可伸展，西文字母之间不伸展（§7.2）。
fn justify(text: &str, line: &mut Line, target: f64) {
    if target <= line.width {
        return;
    }
    let mut weights = Vec::new();
    let mut total = 0.0;
    for placed in &line.runs {
        for glyph in &placed.run.glyphs {
            let weight = gap_weight(text, glyph.cluster);
            weights.push(weight);
            total += weight;
        }
    }
    if total <= 0.0 {
        return;
    }
    let per = (target - line.width) / total;
    let mut shift = 0.0;
    let mut index = 0;
    for placed in &mut line.runs {
        for glyph in &mut placed.run.glyphs {
            glyph.offset[0] += shift;
            shift += per * weights[index];
            index += 1;
        }
    }
    line.width = target;
}

/// 某簇之后那个间隙的可伸展权重。
fn gap_weight(text: &str, cluster: u32) -> f64 {
    match text
        .get(cluster as usize..)
        .and_then(|rest| rest.chars().next())
    {
        Some(' ') => 1.0,
        Some(ch) if crate::line_break::class_of(ch) == crate::line_break::BreakClass::Ideograph => {
            1.0
        }
        _ => 0.0,
    }
}

/// 契约 `text::TextLayout` 的落地口：持一个整形器，按契约样式排一段文字。
///
/// 这是本层**对外**的排版入口（`00_doc/00_契约.md` §10-12 一名词一处定义）；
/// [`TextShaper`] 只是本层内部的整形缝——整形本身在上位契约里没有对应项。
pub struct ParagraphLayouter<'a> {
    shaper: &'a dyn TextShaper,
}

impl<'a> ParagraphLayouter<'a> {
    /// 用给定整形器建排版口。
    pub fn new(shaper: &'a dyn TextShaper) -> Self {
        Self { shaper }
    }
}

/// 契约样式 → 本层样式（f32 → f64，回退链首族当族名，空链按平台默认）。
fn style_from_contract(style: &ContractStyle) -> CharStyle {
    let base = CharStyle::new(f64::from(style.size));
    let base = match style.chain.families.first() {
        Some(family) => base.with_family(family.clone()),
        None => base,
    };
    base.with_weight(style.weight)
}

/// 契约样式 + 限宽 → 本层段落样式（行高 0 表示字体默认，限宽非正表示不限宽）。
fn paragraph_from_contract(style: &ContractStyle, max_width: f32) -> ParagraphStyle {
    let mut paragraph = ParagraphStyle::default();
    if style.line_height.is_finite() && style.line_height > 0.0 {
        paragraph.line_height = LineHeight::Absolute(f64::from(style.line_height));
    }
    if max_width.is_finite() && max_width > 0.0 {
        paragraph.max_width = Some(f64::from(max_width));
    }
    paragraph
}

impl TextLayout for ParagraphLayouter<'_> {
    fn layout(
        &self,
        text: &str,
        style: &ContractStyle,
        max_width: f32,
        out: &mut Vec<TextLine>,
    ) -> core::result::Result<f32, ContractError> {
        let paragraph = paragraph_from_contract(style, max_width);
        let laid = layout_with(self.shaper, text, &paragraph, &style_from_contract(style))?;
        for line in &laid.lines {
            let (start, end) = line.cluster_span().unwrap_or((0, 0));
            out.push(TextLine {
                text_range: (start, end),
                baseline: Point2D {
                    x: 0.0,
                    y: line.baseline,
                },
                width: line.width as f32,
            });
        }
        Ok(laid.height() as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bidi::TextDirection;
    use crate::face::FontFaceRef;
    use geom23_contracts::font::{FaceId, FallbackChain};

    /// 每个字符固定推进量的整形器，用于把排版逻辑与字体解耦。
    struct FixedShaper {
        advance: f64,
    }

    impl TextShaper for FixedShaper {
        fn shape(&self, text: &str, _style: &CharStyle) -> Result<Vec<GlyphRun>> {
            let glyphs = text
                .char_indices()
                .map(|(offset, _)| ShapedGlyph::new(0, offset as u32, self.advance))
                .collect();
            Ok(vec![GlyphRun {
                font: FontFaceRef {
                    face: FaceId(0),
                    family: "Fixed".into(),
                },
                direction: TextDirection::LeftToRight,
                glyphs,
            }])
        }
    }

    fn shaper() -> FixedShaper {
        FixedShaper { advance: 10.0 }
    }

    #[test]
    fn single_line_places_and_measures() {
        let style = CharStyle::new(10.0);
        let layout = layout_with(&shaper(), "ab", &ParagraphStyle::default(), &style).unwrap();
        assert_eq!(layout.line_count(), 1);
        assert!((layout.lines[0].width - 20.0).abs() < 1e-9);
        assert!((layout.lines[0].baseline - 8.0).abs() < 1e-9);
        assert!((layout.height() - 12.0).abs() < 1e-9);
    }

    #[test]
    fn wraps_at_space_and_keeps_three_lines() {
        let style = CharStyle::new(10.0);
        let paragraph = ParagraphStyle::with_width(35.0);
        let layout = layout_with(&shaper(), "aa bb cc", &paragraph, &style).unwrap();
        assert_eq!(layout.line_count(), 3);
        let widths: Vec<f64> = layout.lines.iter().map(|line| line.width).collect();
        assert!((widths[0] - 30.0).abs() < 1e-9);
        assert!((widths[1] - 30.0).abs() < 1e-9);
        assert!((widths[2] - 20.0).abs() < 1e-9);
    }

    #[test]
    fn justify_stretches_non_last_lines() {
        let style = CharStyle::new(10.0);
        let paragraph = ParagraphStyle {
            align: TextAlign::Justify,
            max_width: Some(35.0),
            ..ParagraphStyle::default()
        };
        let layout = layout_with(&shaper(), "a b c", &paragraph, &style).unwrap();
        assert_eq!(layout.line_count(), 2);
        assert!((layout.lines[0].width - 35.0).abs() < 1e-9);
        // 末行不拉伸
        assert!((layout.lines[1].width - 30.0).abs() < 1e-9);
    }

    #[test]
    fn alignment_offsets() {
        assert!((align_offset(TextAlign::Center, 10.0) - 5.0).abs() < 1e-9);
        assert!((align_offset(TextAlign::Right, 10.0) - 10.0).abs() < 1e-9);
        assert!((align_offset(TextAlign::Left, 10.0)).abs() < 1e-9);
    }

    #[test]
    fn vertical_layout_is_explicitly_unsupported() {
        let style = CharStyle::new(10.0);
        let vertical = ParagraphStyle {
            vertical: true,
            ..ParagraphStyle::default()
        };
        assert!(matches!(
            layout_with(&shaper(), "a", &vertical, &style),
            Err(TextError::Unsupported(_))
        ));
    }

    #[test]
    fn empty_text_still_yields_one_line() {
        let style = CharStyle::new(10.0);
        let layout = layout_with(&shaper(), "", &ParagraphStyle::default(), &style).unwrap();
        assert_eq!(layout.line_count(), 1);
        assert!((layout.lines[0].width).abs() < 1e-9);
    }

    #[test]
    fn paragraphs_stack_with_gap_between_them() {
        let style = CharStyle::new(10.0);
        let paragraph = ParagraphStyle::default();
        let laid = layout_paragraphs(&shaper(), &["aa", "bb"], &paragraph, &style, 4.0).unwrap();
        assert_eq!(laid.line_count(), 2);
        // 行高 12，段间距 4 → 第二段基线在 12 + 4 + 8 = 24。
        assert!((laid.lines[1].top - 16.0).abs() < 1e-9);
        assert!((laid.lines[1].baseline - 24.0).abs() < 1e-9);
        assert!((laid.lines[1].runs[0].origin[1] - 16.0).abs() < 1e-9);
        assert!((laid.height() - 28.0).abs() < 1e-9);
        // 串首不加段间距。
        assert!((laid.lines[0].top).abs() < 1e-9);
        assert!((laid.lines[0].baseline - 8.0).abs() < 1e-9);
    }

    #[test]
    fn paragraphs_reject_negative_gap_and_keep_wrapping() {
        let style = CharStyle::new(10.0);
        let paragraph = ParagraphStyle::with_width(35.0);
        assert!(matches!(
            layout_paragraphs(&shaper(), &["aa"], &paragraph, &style, -1.0),
            Err(TextError::Invalid(_))
        ));
        let laid = layout_paragraphs(&shaper(), &["aa bb", "cc"], &paragraph, &style, 0.0).unwrap();
        assert_eq!(laid.line_count(), 3, "第一段两行 + 第二段一行");
        assert!((laid.lines[2].top - 24.0).abs() < 1e-9);
    }

    fn contract_style() -> ContractStyle {
        ContractStyle {
            chain: FallbackChain::single("Fixed"),
            size: 10.0,
            line_height: 0.0,
            weight: 400,
        }
    }

    #[test]
    fn contract_layout_fills_lines_and_returns_height() {
        let fixed = shaper();
        let layouter = ParagraphLayouter::new(&fixed);
        let mut out = Vec::new();
        let height = layouter
            .layout("aa bb cc", &contract_style(), 35.0, &mut out)
            .unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].text_range.0, 0);
        assert!((out[0].width - 30.0).abs() < 1e-6);
        assert!((out[0].baseline.y - 8.0).abs() < 1e-6);
        assert!((height - 36.0).abs() < 1e-6);
    }

    #[test]
    fn contract_layout_reports_unsupported_instead_of_zero_height() {
        struct RefusingShaper;
        impl TextShaper for RefusingShaper {
            fn shape(&self, _text: &str, _style: &CharStyle) -> Result<Vec<GlyphRun>> {
                Err(TextError::Unsupported("refused"))
            }
        }
        let mut out = Vec::new();
        let unsupported =
            ParagraphLayouter::new(&RefusingShaper).layout("a", &contract_style(), 100.0, &mut out);
        assert!(matches!(unsupported, Err(ContractError::Unsupported(_))));
        assert!(out.is_empty());
    }
}
