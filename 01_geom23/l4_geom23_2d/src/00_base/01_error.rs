//! 2D 编辑层内部错误（`2d.md` §3：提交失败必须能回退到操作前状态，不静默降级）。
//!
//! 内部错误只为定位服务；出 crate 一律转 `geom23_contracts::error::ContractError`。

use core::fmt;

use geom23_contracts::error::ContractError;

use crate::layer::LayerId;

/// `geom23_2d` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error2d {
    /// 骨架期未接通；口径必须写清楚，**禁止静默降级**。
    Unsupported(&'static str),
    /// 图层 / 文档节点不存在。
    NotFound(LayerId),
    /// 参数不合法（尺寸非正、分辨率非正、编组层里塞组等）。
    InvalidParam(&'static str),
    /// 下层（`scene2d` / `image` / `svg` / `text`）错误折算而来。
    Backend(String),
}

impl fmt::Display for Error2d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::NotFound(layer) => write!(f, "layer {} not found", layer.index()),
            Self::InvalidParam(what) => write!(f, "invalid parameter: {what}"),
            Self::Backend(text) => write!(f, "backend: {text}"),
        }
    }
}

impl std::error::Error for Error2d {}

/// 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type Doc2dResult<T> = core::result::Result<T, Error2d>;

/// crate 内简写；类型本体即公开的 [`Doc2dResult`]。
pub(crate) use Doc2dResult as Result;

impl From<Error2d> for ContractError {
    /// `Unsupported` 与参数类错误原样透传，其余折成 `Backend`。
    fn from(err: Error2d) -> Self {
        match err {
            Error2d::Unsupported(what) => Self::Unsupported(what),
            Error2d::InvalidParam(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<ContractError> for Error2d {
    fn from(err: ContractError) -> Self {
        match err {
            ContractError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_scene2d::error::SceneError> for Error2d {
    fn from(err: geom23_scene2d::error::SceneError) -> Self {
        match err {
            geom23_scene2d::error::SceneError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_to_contract_error() {
        match ContractError::from(Error2d::Unsupported("document: open psd")) {
            ContractError::Unsupported(what) => assert_eq!(what, "document: open psd"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn missing_layer_becomes_backend_text() {
        let missing = Error2d::NotFound(LayerId::from_index(7));
        assert!(missing.to_string().contains("layer 7"));
        match ContractError::from(missing) {
            ContractError::Backend(text) => assert!(text.contains("layer 7")),
            other => panic!("unexpected: {other:?}"),
        }
    }
}
