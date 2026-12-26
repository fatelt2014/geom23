//! 本层内部错误；出 crate 统一转契约 [`ContractError`]。
//!
//! 口径与 `l1_geom23_svg` 一致：未接通的能力一律显式返回
//! [`TextError::Unsupported`]，**不静默降级**（`00_doc/00_契约.md` §7）。

use core::fmt;

use geom23_contracts::error::ContractError;

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<TextError> for ContractError` 折叠）。
pub type TextResult<T> = core::result::Result<T, TextError>;

/// crate 内简写；类型本体即公开的 [`TextResult`]，公开函数签名不触发私有接口告警。
pub(crate) use TextResult as Result;

/// 本层错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextError {
    /// 能力尚未接通；内容写清归属与期次。
    Unsupported(&'static str),
    /// 字体文件读写失败。
    Io(String),
    /// 字体表结构非法。
    Font(String),
    /// 回退链全部落空。
    MissingFace(String),
    /// 入参越界或自相矛盾。
    Invalid(&'static str),
}

impl TextError {
    /// 构造 [`TextError::Invalid`]。
    pub fn invalid(what: &'static str) -> Self {
        Self::Invalid(what)
    }
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "未接通：{what}"),
            Self::Io(text) => write!(f, "字体读写失败：{text}"),
            Self::Font(text) => write!(f, "字体表非法：{text}"),
            Self::MissingFace(name) => write!(f, "字体回退链落空：{name}"),
            Self::Invalid(what) => write!(f, "入参非法：{what}"),
        }
    }
}

impl std::error::Error for TextError {}

impl From<TextError> for ContractError {
    fn from(error: TextError) -> Self {
        match error {
            TextError::Unsupported(what) => Self::Unsupported(what),
            TextError::Io(text) => Self::Io(text),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_contract() {
        let contract: ContractError = TextError::Unsupported("竖排（四期）").into();
        assert!(matches!(
            contract,
            ContractError::Unsupported("竖排（四期）")
        ));
    }

    #[test]
    fn io_maps_to_contract_io() {
        let contract: ContractError = TextError::Io("缺字体文件".into()).into();
        assert!(matches!(contract, ContractError::Io(_)));
    }

    #[test]
    fn font_and_invalid_become_backend_message() {
        let contract: ContractError = TextError::Font("表目录越界".into()).into();
        match contract {
            ContractError::Backend(text) => assert!(text.contains("表目录越界")),
            other => panic!("非预期变体：{other:?}"),
        }
    }
}
