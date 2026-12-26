//! viz 层错误。

use std::fmt;

use geom23_contracts::error::ContractError;

/// viz 层错误。
#[derive(Clone, Debug, PartialEq)]
pub enum VizError {
    /// 域或域值非法（空区间、非有限值、对数域含非正数）。
    BadDomain(&'static str),
    /// 像素域退化（range 两端相等）。
    EmptyRange,
    /// 该变换还没实现。
    Unsupported(&'static str),
}

impl fmt::Display for VizError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadDomain(detail) => write!(f, "viz: bad domain: {detail}"),
            Self::EmptyRange => write!(f, "viz: range has zero span"),
            Self::Unsupported(detail) => write!(f, "viz: unsupported: {detail}"),
        }
    }
}

impl std::error::Error for VizError {}

/// 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type VizResult<T> = std::result::Result<T, VizError>;

/// crate 内简写；类型本体即公开的 [`VizResult`]。
pub(crate) use VizResult as Result;

impl From<VizError> for ContractError {
    fn from(error: VizError) -> Self {
        match error {
            VizError::Unsupported(detail) => Self::Unsupported(detail),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_converts_to_contract_error() {
        assert_eq!(
            VizError::BadDomain("log needs positive").to_string(),
            "viz: bad domain: log needs positive"
        );
        assert_eq!(VizError::EmptyRange.to_string(), "viz: range has zero span");
        assert!(matches!(
            ContractError::from(VizError::Unsupported("x")),
            ContractError::Unsupported("x")
        ));
        assert!(matches!(
            ContractError::from(VizError::EmptyRange),
            ContractError::Backend(_)
        ));
    }
}
