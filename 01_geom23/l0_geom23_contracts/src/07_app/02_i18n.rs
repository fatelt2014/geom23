//! 国际化契约（Provisional，`00_doc/00_契约.md` §6 应用）。
//!
//! 要点：文本键 + 复数格式。词条来源与热更新在实现方。

/// 复数类别（CLDR 口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluralCategory {
    /// 零。
    Zero,
    /// 单数。
    One,
    /// 双数。
    Two,
    /// 少量。
    Few,
    /// 大量。
    Many,
    /// 其它。
    Other,
}

/// 翻译器。
pub trait Translator {
    /// 单数无关的词条；缺失返回 `None`，由调用方回落原文。
    fn translate(&self, key: &str) -> Option<String>;

    /// 带数量的词条。
    fn translate_plural(&self, key: &str, count: u64, category: PluralCategory) -> Option<String>;
}
