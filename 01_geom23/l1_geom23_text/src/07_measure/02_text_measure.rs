//! 契约 `TextMeasure` 的实现（`文本.md` §5、§13 第五期「对接」）。
//!
//! # 为什么在这一层
//!
//! 契约 `kernel::text::TextMeasure` 只给一个 `measure(&self, text, style, max_width) -> TextMetrics`，
//! 没有错误通道；而「一段文字排出来多宽多高」正是本层的排版结果（行宽 / 基线 / 行数）。
//! 早先 product 侧的 `09_shell::SimpleTextMeasure` 用「ASCII 0.55×字号、CJK 1×字号」自己估，
//! 违反「一个名词一处定义」——按协作看板 2026-12-26 裁定，度量落在本库，product 只注入。
//!
//! # 两条路径
//!
//! - **有字体**（[`TextMeasurer::new`] 注入 [`TextShaper`]）：与 [`crate::layout::ParagraphLayouter`]
//!   同一条排版链（分行 + 行高 + 基线），`TextMetrics` 的四个字段都来自真排版结果。
//! - **无字体**（[`TextMeasurer::estimate_only`]）：契约没有错误通道，故返回**显式标注的估算**
//!   （[`FALLBACK_ADVANCE_RATIO`] / [`FALLBACK_CJK_ADVANCE_RATIO`] / [`FALLBACK_LINE_HEIGHT_RATIO`]），
//!   并把次数记在 [`TextMeasurer::fallback_count`] 上——调用方拿不到字形时必须能看出来，
//!   不许把估算当真排版结果静默使用（`00_doc/00_契约.md` §7）。

use core::cell::Cell;

use geom23_contracts::text::{TextLayout, TextMeasure, TextMetrics, TextStyle as ContractStyle};

use crate::layout::ParagraphLayouter;
use crate::shaping::TextShaper;

/// 无字体时非汉字字符的推进量系数（× 字号）。
pub const FALLBACK_ADVANCE_RATIO: f32 = 0.55;

/// 无字体时汉字字符的推进量系数（× 字号）。
pub const FALLBACK_CJK_ADVANCE_RATIO: f32 = 1.0;

/// 无字体时的行高系数（× 字号，`line_height == 0` 时用）。
pub const FALLBACK_LINE_HEIGHT_RATIO: f32 = 1.5;

/// 契约 `TextMeasure` 的实现：真排版优先，无字体时显式估算并计数。
pub struct TextMeasurer<'a> {
    shaper: Option<&'a dyn TextShaper>,
    fallbacks: Cell<u32>,
}

impl<'a> TextMeasurer<'a> {
    /// 注入整形器：度量走真排版（分行、行宽、基线、行数都来自 [`ParagraphLayouter`]）。
    #[must_use]
    pub fn new(shaper: &'a dyn TextShaper) -> Self {
        Self {
            shaper: Some(shaper),
            fallbacks: Cell::new(0),
        }
    }

    /// 无字体：每次度量都按显式估算返回，并让 [`Self::fallback_count`] 递增。
    #[must_use]
    pub fn estimate_only() -> Self {
        Self {
            shaper: None,
            fallbacks: Cell::new(0),
        }
    }

    /// 已经用估算顶替真排版的次数（`> 0` 表示调用方看到过估算值）。
    #[must_use]
    pub fn fallback_count(&self) -> u32 {
        self.fallbacks.get()
    }

    /// 估算路径：非汉字 `0.55 × 字号`、汉字 `1.0 × 字号`、行盒 `1.5 × 字号`（或显式行高）。
    fn estimate(&self, text: &str, style: &ContractStyle, max_width: f32) -> TextMetrics {
        self.fallbacks.set(self.fallbacks.get() + 1);
        let advance: f32 = text
            .chars()
            .map(|ch| {
                let ratio = if ch.is_ascii() {
                    FALLBACK_ADVANCE_RATIO
                } else {
                    FALLBACK_CJK_ADVANCE_RATIO
                };
                ratio * style.size
            })
            .sum();
        let line_height = if style.line_height.is_finite() && style.line_height > 0.0 {
            style.line_height
        } else {
            style.size * FALLBACK_LINE_HEIGHT_RATIO
        };
        let line_count = if max_width.is_finite() && max_width > 0.0 && advance > max_width {
            (advance / max_width).ceil() as u32
        } else {
            1
        };
        TextMetrics {
            advance,
            ascent: line_height * 0.8,
            descent: line_height * 0.2,
            line_count,
        }
    }
}

impl TextMeasure for TextMeasurer<'_> {
    fn measure(&self, text: &str, style: &ContractStyle, max_width: f32) -> TextMetrics {
        let Some(shaper) = self.shaper else {
            return self.estimate(text, style, max_width);
        };
        let layouter = ParagraphLayouter::new(shaper);
        let mut lines = Vec::new();
        let Ok(height) = layouter.layout(text, style, max_width, &mut lines) else {
            // 整形失败（缺字形 / 字体没接）：契约无错误通道，退回显式估算并计数。
            return self.estimate(text, style, max_width);
        };
        let advance = lines.iter().map(|line| line.width).fold(0.0_f32, f32::max);
        let first_baseline = lines.first().map_or(0.0, |line| line.baseline.y);
        let last_baseline = lines.last().map_or(0.0, |line| line.baseline.y);
        TextMetrics {
            advance,
            ascent: (first_baseline as f32).max(0.0),
            descent: ((f64::from(height) - last_baseline) as f32).max(0.0),
            line_count: u32::try_from(lines.len()).unwrap_or(u32::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bidi::TextDirection;
    use crate::error::{Result, TextError};
    use crate::face::FontFaceRef;
    use crate::shaping::GlyphRun;
    use crate::shaping::ShapedGlyph;
    use crate::style::CharStyle;
    use geom23_contracts::font::FaceId;

    /// 每个字符固定推进量、固定单段的整形器：把度量逻辑与字体解耦。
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

    /// 永不成功的整形器（模拟「平台没交字体字节」）。
    struct MissingFont;

    impl TextShaper for MissingFont {
        fn shape(&self, _text: &str, _style: &CharStyle) -> Result<Vec<GlyphRun>> {
            Err(TextError::Unsupported("没有字体字节"))
        }
    }

    #[test]
    fn real_layout_supplies_every_metric() {
        let shaper = FixedShaper { advance: 10.0 };
        let measurer = TextMeasurer::new(&shaper);
        let metrics = measurer.measure("abcd", &ContractStyle::new(10.0, 400), 0.0);
        assert_eq!(metrics.line_count, 1);
        assert!((metrics.advance - 40.0).abs() < 1e-3, "{metrics:?}");
        assert!(metrics.ascent > 0.0 && metrics.descent >= 0.0);
        assert_eq!(measurer.fallback_count(), 0, "真排版不该记估算");
    }

    #[test]
    fn missing_font_falls_back_explicitly_and_counts() {
        let shaper = MissingFont;
        let measurer = TextMeasurer::new(&shaper);
        let metrics = measurer.measure("abcd", &ContractStyle::new(10.0, 400), 0.0);
        assert!(
            (metrics.advance - 4.0 * 10.0 * FALLBACK_ADVANCE_RATIO).abs() < 1e-3,
            "退回显式估算：{metrics:?}"
        );
        assert_eq!(measurer.fallback_count(), 1);
        assert!(metrics.ascent > 0.0, "估算也不许给 0 高度");
    }

    #[test]
    fn estimate_only_never_claims_real_layout() {
        let measurer = TextMeasurer::estimate_only();
        let metrics = measurer.measure("汉字", &ContractStyle::new(16.0, 400), 0.0);
        assert!((metrics.advance - 32.0).abs() < 1e-3, "{metrics:?}");
        assert_eq!(measurer.fallback_count(), 1);
        // 窄限宽 → 行数按估算推进量算。
        let wrapped = measurer.measure("abcdef", &ContractStyle::new(10.0, 400), 20.0);
        assert!(wrapped.line_count >= 2, "{wrapped:?}");
    }
}
