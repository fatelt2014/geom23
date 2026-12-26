//! 文字与段落样式（`文本.md` §5 `CharStyle` / `ParagraphStyle`，§6 末条「单位用 pt」）。
//!
//! # 与契约 `text` 的关系
//!
//! 契约层 `text`（Provisional）里的 `TextStyle`（`chain` / `size` / `line_height` / `weight`）
//! 是**内核口径**（f32、逻辑单位、只出尺寸与 `TextLine`）；本文件的 [`CharStyle`] 是
//! **排版口径**（f64、pt、带字形级开关）。两者不是同一个类型：
//! 内核要排版结果时走 `layout` 的结果，五期对接时做一次字段转换即可，
//! 转换放在 l3 的适配处，本 crate 不 import 契约 `text` 的样式类型。
//!
//! 本类型原名 `TextStyle`，与契约 `kernel/text::TextStyle` 同名不同义；按协作看板
//! 2026-12-25 裁定改为 `CharStyle`（段落样式仍是 `ParagraphStyle`），**不再保留
//! 旧名的别名**——同仓两处 `use TextStyle` 必须无歧义。

use crate::bidi::{ParagraphDirection, TextDirection};
use crate::feature::{default_features, FontFeature};
use crate::kinsoku::{Kinsoku, Mojikumi};

/// 缺省行高倍率（行高 / 字号）。
///
/// 字体度量接入前用它兜底；二期改成 `FontMetrics::ascent + descent + line_gap`。
pub const DEFAULT_LINE_HEIGHT_RATIO: f64 = 1.2;

/// 字符样式（`文本.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct CharStyle {
    /// 字体族名；空串表示平台默认（与契约 `FallbackChain` 空链同义）。
    pub family: String,
    /// 字重，100..=900。
    pub weight: u16,
    /// 是否斜体。
    pub italic: bool,
    /// 字号，单位 pt。
    pub size: f64,
    /// 字距，pt，逐字追加。
    pub letter_spacing: f64,
    /// 词距，pt，只在空格字符后追加。
    pub word_spacing: f64,
    /// 排版特性开关（连字、小型大写等）。
    pub features: Vec<FontFeature>,
    /// 下划线。
    pub underline: bool,
    /// 删除线。
    pub strike: bool,
}

impl Default for CharStyle {
    fn default() -> Self {
        Self {
            family: String::new(),
            weight: crate::face::WEIGHT_NORMAL,
            italic: false,
            size: 12.0,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            features: default_features(),
            underline: false,
            strike: false,
        }
    }
}

impl CharStyle {
    /// 按字号建缺省样式。
    pub fn new(size: f64) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    /// 设族名。
    pub fn with_family(mut self, family: impl Into<String>) -> Self {
        self.family = family.into();
        self
    }

    /// 设字重。
    pub fn with_weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }
}

/// 水平对齐。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// 起始侧对齐（LTR 为左）。
    #[default]
    Start,
    /// 结束侧对齐（LTR 为右）。
    End,
    /// 左对齐。
    Left,
    /// 右对齐。
    Right,
    /// 居中。
    Center,
    /// 两端对齐：中文在字间、西文只在空格处分配余量（§7.2）。
    Justify,
}

impl TextAlign {
    /// 是否两端对齐。
    pub fn is_justified(self) -> bool {
        matches!(self, Self::Justify)
    }
}

/// 行高（`文本.md` §5 `LineHeight`）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LineHeight {
    /// 字体默认（`DEFAULT_LINE_HEIGHT_RATIO` 倍字号）。
    #[default]
    Normal,
    /// 绝对行高，pt。
    Absolute(f64),
    /// 字号倍数。
    Multiple(f64),
}

impl LineHeight {
    /// 折算成 pt；非法值按 [`LineHeight::Normal`] 处理，保证排版不会得到负行高。
    pub fn resolve(self, size: f64) -> f64 {
        match self {
            Self::Normal => size * DEFAULT_LINE_HEIGHT_RATIO,
            Self::Absolute(value) if value.is_finite() && value > 0.0 => value,
            Self::Multiple(value) if value.is_finite() && value > 0.0 => size * value,
            _ => size * DEFAULT_LINE_HEIGHT_RATIO,
        }
    }
}

/// 段落样式（`文本.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphStyle {
    /// 水平对齐。
    pub align: TextAlign,
    /// 行高。
    pub line_height: LineHeight,
    /// 首行缩进，pt。
    pub indent: f64,
    /// 基础方向。
    pub direction: ParagraphDirection,
    /// 是否竖排；竖排原点在右上角、行从右到左（§7.1），四期落地。
    pub vertical: bool,
    /// 避头尾档位。
    pub kinsoku: Kinsoku,
    /// 标点挤压档位。
    pub mojikumi: Mojikumi,
    /// 最大行宽，pt；`None` 表示不限宽（整段一行）。
    pub max_width: Option<f64>,
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        Self {
            align: TextAlign::Start,
            line_height: LineHeight::Normal,
            indent: 0.0,
            direction: ParagraphDirection::Auto,
            vertical: false,
            kinsoku: Kinsoku::Basic,
            mojikumi: Mojikumi::Normal,
            max_width: None,
        }
    }
}

impl ParagraphStyle {
    /// 限宽段落。
    pub fn with_width(max_width: f64) -> Self {
        Self {
            max_width: Some(max_width),
            ..Self::default()
        }
    }

    /// 排完后的行方向（横排由基础方向决定；竖排为从上到下）。
    pub fn line_direction(&self) -> TextDirection {
        if self.vertical {
            return TextDirection::TopToBottom;
        }
        match self.direction {
            ParagraphDirection::RightToLeft => TextDirection::RightToLeft,
            _ => TextDirection::LeftToRight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_height_resolution() {
        assert!((LineHeight::Normal.resolve(10.0) - 12.0).abs() < 1e-9);
        assert!((LineHeight::Absolute(14.0).resolve(10.0) - 14.0).abs() < 1e-9);
        assert!((LineHeight::Multiple(1.5).resolve(10.0) - 15.0).abs() < 1e-9);
        // 非法值回落 Normal，不产生负行高
        assert!((LineHeight::Absolute(-2.0).resolve(10.0) - 12.0).abs() < 1e-9);
    }

    #[test]
    fn default_text_style_is_twelve_pt_regular() {
        let style = CharStyle::default();
        assert!((style.size - 12.0).abs() < 1e-9);
        assert_eq!(style.weight, crate::face::WEIGHT_NORMAL);
        assert_eq!(style.features.len(), 2);
        assert_eq!(CharStyle::new(9.0).with_weight(700).weight, 700);
    }

    #[test]
    fn paragraph_defaults_and_direction() {
        let paragraph = ParagraphStyle::default();
        assert_eq!(paragraph.align, TextAlign::Start);
        assert_eq!(paragraph.line_direction(), TextDirection::LeftToRight);
        assert_eq!(ParagraphStyle::with_width(120.0).max_width, Some(120.0));
        let vertical = ParagraphStyle {
            vertical: true,
            ..ParagraphStyle::default()
        };
        assert_eq!(vertical.line_direction(), TextDirection::TopToBottom);
    }
}
