//! 字体契约（Stable）。
//!
//! 「三端字体回退」的唯一交换点：platform 枚举与解析字体面，
//! `text` / `ui` / `scene2d` / `scene3d` 只按 [`FallbackChain`] 取面，不各自扫系统。
//!
//! 口径（§2.6 UI 约定）：字号、行高、度量一律逻辑单位，换算由 `dpi` 在平台侧完成；
//! 具体字形缓存、shaping、栅格化留在 `geom23_text`。

/// 一个具体字体面的编号，由 [`FontProvider`] 分配，跨 crate 只传递与比较。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceId(pub u32);

/// 字体回退链：第一项首选，逐项回落；空链表示平台默认字体。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FallbackChain {
    /// 字体族名，按优先级排列。
    pub families: Vec<String>,
}

impl FallbackChain {
    /// 由单个字体族构造。
    pub fn single(family: impl Into<String>) -> Self {
        Self {
            families: vec![family.into()],
        }
    }
}

/// 字体面描述：某个家族的某个字重 / 倾斜。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFace {
    /// 家族名。
    pub family: String,
    /// 字重，100..=900，400 为常规。
    pub weight: u16,
    /// 是否倾斜。
    pub italic: bool,
    /// 面编号。
    pub face: FaceId,
}

/// 字体度量，**已按当前字号换算为逻辑单位**。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FontMetrics {
    /// 基线以上高度。
    pub ascent: f32,
    /// 基线以下高度。
    pub descent: f32,
    /// 行间附加量。
    pub line_gap: f32,
    /// 设计网格（em）单位数，仅用于换算，不参与排版。
    pub units_per_em: u16,
}

/// 字体提供方：平台侧实现，负责枚举、回退与度量。
pub trait FontProvider {
    /// 按回退链取面；全部回落失败返回 `None`，由调用方决定是否报错。
    fn resolve(&self, chain: &FallbackChain, weight: u16, italic: bool) -> Option<FaceId>;

    /// 取面描述。
    fn face(&self, face: FaceId) -> Option<FontFace>;

    /// 取度量；字号 `size` 由调用方给，实现方按 `units_per_em` 换算。
    fn metrics(&self, face: FaceId, size: f32) -> Option<FontMetrics>;

    /// 平台可枚举的字体族（设置面板展示用），按名称字典序。
    fn families(&self) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_chain_single_and_empty() {
        let chain = FallbackChain::single("HarmonyOS Sans");
        assert_eq!(chain.families, vec!["HarmonyOS Sans".to_string()]);
        // 空链表示平台默认字体（不是错误）
        assert!(FallbackChain::default().families.is_empty());
    }

    #[test]
    fn metrics_default_is_zero() {
        let metrics = FontMetrics::default();
        assert_eq!(metrics.ascent, 0.0);
        assert_eq!(metrics.units_per_em, 0);
    }
}
