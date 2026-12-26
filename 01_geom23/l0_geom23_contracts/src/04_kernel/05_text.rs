//! 文本契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 要点：布局期只出尺寸，渲染期出 DisplayList（DisplayList 结构不进契约，§9）。

use crate::base::Point2D;
use crate::error::Result;
use crate::font::FallbackChain;

/// 文本样式。
///
/// TODO(Provisional)：字段按 ArkUI/鸿蒙的字体口径落地后收敛，当前只留布局必需项。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// 字体回退链；空链表示平台默认（见 `font`）。
    pub chain: FallbackChain,
    /// 字号，逻辑单位。
    pub size: f32,
    /// 行高；0 表示用字体默认行高。
    pub line_height: f32,
    /// 字重。
    pub weight: u16,
}

impl TextStyle {
    /// 常规字重（`400`）。
    pub const REGULAR: u16 = 400;

    /// 由字号与字重构造：回退链取平台默认（空链），行高取字体默认（`0`）。
    ///
    /// 给「只关心字号和字重」的调用方一个不留字段的入口——UI 与 product 两侧
    /// 都不必再自写一份 `TextStyle { chain: FallbackChain::default(), … }`。
    /// 要固定行高自己改 `line_height`，要指定字体族自己改 `chain`。
    pub fn new(size: f32, weight: u16) -> Self {
        Self {
            chain: FallbackChain::default(),
            size,
            line_height: 0.0,
            weight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_leaves_line_height_to_the_font() {
        let style = TextStyle::new(14.0, TextStyle::REGULAR);
        assert_eq!(style.size, 14.0);
        assert_eq!(style.weight, 400);
        // 0 表示「用字体默认行高」，不是「0 行高」——见字段文档。
        assert_eq!(style.line_height, 0.0);
        // 空链表示平台默认字体，不在这里点名任何字体族。
        assert!(style.chain.families.is_empty());
    }

    #[test]
    fn default_matches_an_unsized_style() {
        let style = TextStyle::default();
        assert_eq!(style.size, 0.0);
        assert_eq!(style.line_height, 0.0);
        assert_eq!(style.weight, 0);
        assert_eq!(style.chain, FallbackChain::default());
        assert_ne!(style, TextStyle::new(14.0, TextStyle::REGULAR));
    }
}

/// 度量结果。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextMetrics {
    /// 行长推进量。
    pub advance: f32,
    /// 首行基线以上高度。
    pub ascent: f32,
    /// 末行基线以下高度。
    pub descent: f32,
    /// 行数。
    pub line_count: u32,
}

/// 一行排好的文本。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLine {
    /// 该行在源串中的字节区间。
    pub text_range: (u32, u32),
    /// 该行基线起点，容器坐标。
    pub baseline: Point2D,
    /// 该行宽度。
    pub width: f32,
}

/// 度量。
pub trait TextMeasure {
    /// 单次度量，不产生缓存副作用。
    fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> TextMetrics;
}

/// 断行与排布。
///
/// 返回 `Err(ContractError::Unsupported)` 表示本后端拿不到字形（整形未接通、字体缺失）；
/// 此时**不许**返回 0 高度冒充成功（§7 禁静默降级）。
pub trait TextLayout {
    /// 按 `max_width` 断行，结果追加到 `out`；返回总高度。
    fn layout(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
        out: &mut Vec<TextLine>,
    ) -> Result<f32>;
}
