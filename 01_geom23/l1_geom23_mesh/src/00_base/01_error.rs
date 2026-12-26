//! 网格层内部错误（`网格.md` §9：操作失败必须返回错误、不改网格）。
//!
//! 内部错误只为定位服务；出 crate 一律转 `geom23_contracts::error::ContractError`。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_mesh` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshError {
    /// 本期未接通；口径必须写清楚，**禁止静默降级**（`网格.md` §9）。
    Unsupported(&'static str),
    /// 元素下标越界。
    IndexOutOfBounds {
        /// 出错上下文（函数名）。
        context: &'static str,
        /// 传入下标。
        index: usize,
        /// 实际长度。
        len: usize,
    },
    /// 数量对不上（属性长度、面顶点数之和等）。
    CountMismatch {
        /// 出错上下文（函数名）。
        context: &'static str,
        /// 期望数量。
        expected: usize,
        /// 实际数量。
        got: usize,
    },
    /// 面退化（顶点数 < 3，或面内重复顶点）。
    DegenerateFace {
        /// 面下标。
        face: u32,
    },
    /// 非流形（一条边被两个以上的面共用）。
    NonManifold {
        /// 边下标。
        edge: u32,
    },
    /// 坐标出现 NaN / Inf。
    NotFinite {
        /// 出错上下文（函数名）。
        context: &'static str,
    },
    /// 选择集为空，操作没有作用对象。
    EmptySelection,
    /// 参数不合法（半径非正、分段为 0 等）。
    InvalidParam(&'static str),
    /// 契约层错误折算而来（网格数据类型在契约层，越界等错误由那边报）。
    Backend(String),
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::IndexOutOfBounds {
                context,
                index,
                len,
            } => write!(f, "{context}: index {index} out of bounds for len {len}"),
            Self::CountMismatch {
                context,
                expected,
                got,
            } => write!(f, "{context}: expected {expected} elements, got {got}"),
            Self::DegenerateFace { face } => write!(f, "face {face} is degenerate"),
            Self::NonManifold { edge } => write!(f, "edge {edge} is non-manifold"),
            Self::NotFinite { context } => write!(f, "{context}: coordinate is NaN or infinite"),
            Self::EmptySelection => write!(f, "selection is empty"),
            Self::InvalidParam(what) => write!(f, "invalid parameter: {what}"),
            Self::Backend(text) => write!(f, "backend: {text}"),
        }
    }
}

impl std::error::Error for MeshError {}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<MeshError> for ContractError` 折叠）。
pub type MeshResult<T> = core::result::Result<T, MeshError>;

/// crate 内简写；类型本体即公开的 [`MeshResult`]，公开函数签名不触发私有接口告警。
pub(crate) use MeshResult as Result;

impl From<MeshError> for ContractError {
    /// `Unsupported` / 口径类错误原样透传，其余折成 `Backend`。
    fn from(err: MeshError) -> Self {
        match err {
            MeshError::Unsupported(what) => Self::Unsupported(what),
            MeshError::InvalidParam(what) => Self::Unsupported(what),
            MeshError::EmptySelection => Self::Unsupported("empty selection"),
            other => Self::Backend(other.to_string()),
        }
    }
}

impl From<ContractError> for MeshError {
    /// 网格数据类型住在契约层，它的 `Unsupported` 原样透传，其余折成 `Backend`。
    fn from(err: ContractError) -> Self {
        match err {
            ContractError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_passes_through_to_contract_error() {
        let err = MeshError::Unsupported("knife: phase four");
        match ContractError::from(err) {
            ContractError::Unsupported(what) => assert_eq!(what, "knife: phase four"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn data_errors_become_backend_strings() {
        let err = MeshError::CountMismatch {
            context: "validate",
            expected: 4,
            got: 3,
        };
        match ContractError::from(err) {
            ContractError::Backend(text) => assert!(text.contains("expected 4")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn display_covers_every_variant() {
        let cases = [
            MeshError::Unsupported("uv unwrap"),
            MeshError::IndexOutOfBounds {
                context: "point",
                index: 7,
                len: 3,
            },
            MeshError::DegenerateFace { face: 2 },
            MeshError::NonManifold { edge: 5 },
            MeshError::NotFinite { context: "points" },
            MeshError::EmptySelection,
            MeshError::InvalidParam("radius must be positive"),
        ];
        for case in cases {
            assert!(!case.to_string().is_empty());
        }
    }
}
