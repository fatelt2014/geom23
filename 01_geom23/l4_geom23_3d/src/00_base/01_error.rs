// 代码风格鸿蒙化
// USD 未涉及：本文件只做 3D 层错误类型与跨 crate 错误折算。
//! 3D 编辑层内部错误（`2d.md` §3：提交失败必须能回退到操作前状态，不静默降级）。
//!
//! 内部错误只为定位服务；出 crate 一律转 `geom23_contracts::error::ContractError`。

use core::fmt;

use geom23_contracts::error::ContractError;
use geom23_scene3d::node::NodeId;

/// `geom23_3d` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error3d {
    /// 骨架期未接通；口径必须写清楚，**禁止静默降级**。
    Unsupported(&'static str),
    /// 场景节点不存在。
    NotFound(NodeId),
    /// 参数不合法（原始体参数非正、改名撞名等）。
    InvalidParam(&'static str),
    /// 下层（`scene3d` / `usd` / `mesh`）错误折算而来。
    Backend(String),
}

impl fmt::Display for Error3d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::NotFound(node) => write!(f, "node {} not found", node.index()),
            Self::InvalidParam(what) => write!(f, "invalid parameter: {what}"),
            Self::Backend(text) => write!(f, "backend: {text}"),
        }
    }
}

impl std::error::Error for Error3d {}

/// 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type Doc3dResult<T> = core::result::Result<T, Error3d>;

/// crate 内简写；类型本体即公开的 [`Doc3dResult`]。
pub(crate) use Doc3dResult as Result;

impl From<Error3d> for ContractError {
    /// `Unsupported` 与参数类错误原样透传，其余折成 `Backend`。
    fn from(err: Error3d) -> Self {
        match err {
            Error3d::Unsupported(what) => Self::Unsupported(what),
            Error3d::InvalidParam(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<ContractError> for Error3d {
    fn from(err: ContractError) -> Self {
        match err {
            ContractError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_scene3d::error::SceneError> for Error3d {
    fn from(err: geom23_scene3d::error::SceneError) -> Self {
        match err {
            geom23_scene3d::error::SceneError::Unsupported(what) => Self::Unsupported(what),
            geom23_scene3d::error::SceneError::NotFound(node) => Self::NotFound(node),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_usd::error::UsdError> for Error3d {
    fn from(err: geom23_usd::error::UsdError) -> Self {
        match err {
            geom23_usd::error::UsdError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_mesh::error::MeshError> for Error3d {
    fn from(err: geom23_mesh::error::MeshError) -> Self {
        match err {
            geom23_mesh::error::MeshError::Unsupported(what) => Self::Unsupported(what),
            geom23_mesh::error::MeshError::InvalidParam(what) => Self::InvalidParam(what),
            geom23_mesh::error::MeshError::EmptySelection => {
                Self::InvalidParam("mesh: empty selection")
            }
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_to_contract_error() {
        match ContractError::from(Error3d::Unsupported("document: save usd")) {
            ContractError::Unsupported(what) => assert_eq!(what, "document: save usd"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn missing_node_becomes_backend_text() {
        let missing = Error3d::NotFound(NodeId::from_index(5));
        assert!(missing.to_string().contains("node 5"));
        match ContractError::from(missing) {
            ContractError::Backend(text) => assert!(text.contains("node 5")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn usd_error_folds_in() {
        let folded = Error3d::from(geom23_usd::error::UsdError::Unsupported("stage"));
        assert_eq!(folded, Error3d::Unsupported("stage"));
    }
}
