//! 2D 几何内核的错误与结果类型。
//!
//! 三档（与产品侧同一口径，`00_doc/00_契约.md` §7）：
//! `Invalid`（调用参数不成立）、`Unsupported`（能力不在这层，字符串写明归属）、
//! `Upstream`（上游 SDK 报错原文透传，例如数学库或场库的错误文本）。
//! **不设「未知错误」**：说不清的错误就是设计没想清。

use geom23_contracts::error::ContractError;

/// 本库结果类型（对外独立命名，不占用 `Result`——`00_doc/00_契约.md` §10-14：
/// `Result` 只在契约 `error` 定义一次，实现库不得 `pub type Result`）。
pub type Geom2dResult<T> = std::result::Result<T, Geom2dError>;

/// crate 内沿用短名 `Result`（只在本 crate 可见，不出现在公开 API 里）。
pub(crate) use Geom2dResult as Result;

/// 2D 几何内核错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Geom2dError {
    /// 参数不成立（坐标为 NaN、半径为负、点数不足等）。
    Invalid(&'static str),
    /// 能力不在这层，字符串写明归属。
    Unsupported(&'static str),
    /// 上游 SDK 报错的原文（保留定位信息，不折成一句「参数不成立」）。
    Upstream(String),
}

impl std::fmt::Display for Geom2dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(what) => write!(f, "参数不成立：{what}"),
            Self::Unsupported(what) => write!(f, "未接通：{what}"),
            Self::Upstream(what) => write!(f, "上游报错：{what}"),
        }
    }
}

impl std::error::Error for Geom2dError {}

impl From<Geom2dError> for ContractError {
    fn from(error: Geom2dError) -> Self {
        match error {
            // 口径不能被抹成一句后端错误：`Unsupported` 原样透传。
            Geom2dError::Unsupported(what) => Self::Unsupported(what),
            Geom2dError::Invalid(what) => Self::Backend(what.to_string()),
            Geom2dError::Upstream(what) => Self::Backend(what),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_survives_the_contract_fold() {
        let folded: ContractError = Geom2dError::Unsupported("归 geom23_svg").into();
        assert!(matches!(
            folded,
            ContractError::Unsupported("归 geom23_svg")
        ));
    }

    #[test]
    fn invalid_and_upstream_fold_into_backend() {
        let invalid: ContractError = Geom2dError::Invalid("半径为负").into();
        assert!(matches!(invalid, ContractError::Backend(_)));
        let upstream: ContractError = Geom2dError::Upstream("场景库报错".to_string()).into();
        assert!(matches!(upstream, ContractError::Backend(_)));
    }
}
