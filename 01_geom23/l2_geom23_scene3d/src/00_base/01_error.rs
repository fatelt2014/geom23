//! 3D 场景层内部错误（`3d场景.md` §1：操作失败必须返回错误，不静默降级）。
//!
//! 内部错误只为定位服务；出 crate 一律转 `geom23_contracts::error::ContractError`。

use core::fmt;

use geom23_contracts::error::ContractError;

use crate::node::NodeId;

/// `geom23_scene3d` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneError {
    /// 本期未接通；口径必须写清楚，**禁止静默降级**。
    Unsupported(&'static str),
    /// 节点不存在。
    NotFound(NodeId),
    /// 参数不合法（要删根、父子成环、尺寸非正等）。
    InvalidParam(&'static str),
    /// 后端 / 数据层错误折算而来。
    Backend(String),
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::NotFound(node) => write!(f, "node {} not found", node.index()),
            Self::InvalidParam(what) => write!(f, "invalid parameter: {what}"),
            Self::Backend(text) => write!(f, "backend: {text}"),
        }
    }
}

impl std::error::Error for SceneError {}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<SceneError> for ContractError` 折叠）。
pub type Scene3dResult<T> = core::result::Result<T, SceneError>;

/// crate 内简写；类型本体即公开的 [`Scene3dResult`]，公开函数签名不触发私有接口告警。
pub(crate) use Scene3dResult as Result;

impl From<SceneError> for ContractError {
    /// `Unsupported` / 参数类错误原样透传，其余折成 `Backend`。
    fn from(err: SceneError) -> Self {
        match err {
            SceneError::Unsupported(what) => Self::Unsupported(what),
            SceneError::InvalidParam(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<ContractError> for SceneError {
    /// 契约层错误（网格访问、包围盒等）折进来，`Unsupported` 原样透传。
    fn from(err: ContractError) -> Self {
        match err {
            ContractError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<geom23_usd::error::UsdError> for SceneError {
    /// USD 侧错误（路径解析、类型名转换）折进来，`Unsupported` 原样透传。
    fn from(err: geom23_usd::error::UsdError) -> Self {
        match err {
            geom23_usd::error::UsdError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_to_contract_error() {
        match ContractError::from(SceneError::Unsupported("pick: phase four")) {
            ContractError::Unsupported(what) => assert_eq!(what, "pick: phase four"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn data_errors_become_backend_strings() {
        let missing = SceneError::NotFound(NodeId::from_index(3));
        assert!(missing.to_string().contains("node 3"));
        match ContractError::from(missing) {
            ContractError::Backend(text) => assert!(text.contains("node 3")),
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(
            SceneError::from(ContractError::Unsupported("mesh")),
            SceneError::Unsupported("mesh")
        );
    }
}
