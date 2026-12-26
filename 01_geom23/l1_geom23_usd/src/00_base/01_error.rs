//! USD 层内部错误（`usd.md` §6：所有读写返回契约错误类型，不暴露 OpenUSD 的异常）。
//!
//! 内部错误只为定位服务；出 crate 一律转 `geom23_contracts::error::ContractError`。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_usd` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsdError {
    /// 该能力本期未接通（多半是 OpenUSD 绑定还没落地）；口径写清楚，**禁止静默降级**。
    Unsupported(&'static str),
    /// 打开 / 保存失败。
    Io {
        /// 定位串（路径或匿名层标识）。
        locator: String,
        /// 原因。
        detail: String,
    },
    /// 路径不存在（prim / 属性 / 层）。
    NotFound(String),
    /// 类型不匹配（期望的 USD 类型名 vs 实际）。
    TypeMismatch {
        /// 期望类型（USD token）。
        expected: String,
        /// 实际类型（USD token）。
        got: String,
    },
    /// SdfPath 不合法。
    InvalidPath(String),
    /// 句柄没有绑定 stage（`Prim::new` / `Attr::new` 造出来的游离句柄），读不到任何数据。
    Detached(&'static str),
    /// `.usda` 文本解析失败，带行号定位。
    Parse {
        /// 出错行（1 起）。
        line: usize,
        /// 原因。
        detail: String,
    },
    /// 元数据或参数取值不合法（`metersPerUnit` 非正等）。
    InvalidValue(&'static str),
    /// 组合相关能力受限（缺引用、变体集未定义等）。
    Compose(&'static str),
    /// 后端报错（OpenUSD 返回的诊断文本）。
    Backend(String),
}

impl fmt::Display for UsdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Io { locator, detail } => write!(f, "io error at {locator}: {detail}"),
            Self::NotFound(path) => write!(f, "not found: {path}"),
            Self::TypeMismatch { expected, got } => {
                write!(f, "type mismatch: expected {expected}, got {got}")
            }
            Self::InvalidPath(path) => write!(f, "invalid sdf path: {path}"),
            Self::Detached(what) => write!(f, "detached handle: {what}"),
            Self::Parse { line, detail } => write!(f, "usda parse error at line {line}: {detail}"),
            Self::InvalidValue(what) => write!(f, "invalid value: {what}"),
            Self::Compose(what) => write!(f, "compose error: {what}"),
            Self::Backend(text) => write!(f, "usd backend: {text}"),
        }
    }
}

impl std::error::Error for UsdError {}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<UsdError> for ContractError` 折叠）。
pub type UsdResult<T> = core::result::Result<T, UsdError>;

/// crate 内简写；类型本体即公开的 [`UsdResult`]，公开函数签名不触发私有接口告警。
pub(crate) use UsdResult as Result;

impl From<UsdError> for ContractError {
    /// 口径类错误原样透传，找不到的资源折成 `Io`，其余折成 `Backend`。
    fn from(err: UsdError) -> Self {
        match err {
            UsdError::Unsupported(what) => Self::Unsupported(what),
            UsdError::Compose(what) => Self::Unsupported(what),
            UsdError::InvalidValue(what) => Self::Unsupported(what),
            UsdError::NotFound(path) => Self::Io(format!("not found: {path}")),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_and_compose_pass_through() {
        match ContractError::from(UsdError::Unsupported("stage::open")) {
            ContractError::Unsupported(what) => assert_eq!(what, "stage::open"),
            other => panic!("unexpected: {other:?}"),
        }
        match ContractError::from(UsdError::Compose("variant set missing")) {
            ContractError::Unsupported(what) => assert_eq!(what, "variant set missing"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn not_found_becomes_io_and_others_become_backend() {
        match ContractError::from(UsdError::NotFound("/World/Foo".to_string())) {
            ContractError::Io(text) => assert!(text.contains("/World/Foo")),
            other => panic!("unexpected: {other:?}"),
        }
        match ContractError::from(UsdError::TypeMismatch {
            expected: "float3".to_string(),
            got: "token".to_string(),
        }) {
            ContractError::Backend(text) => assert!(text.contains("float3")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn display_covers_every_variant() {
        let cases = [
            UsdError::Unsupported("mesh schema"),
            UsdError::Io {
                locator: "a.usda".to_string(),
                detail: "permission denied".to_string(),
            },
            UsdError::NotFound("/A".to_string()),
            UsdError::TypeMismatch {
                expected: "int".to_string(),
                got: "double".to_string(),
            },
            UsdError::InvalidPath("A".to_string()),
            UsdError::Detached("prim::children"),
            UsdError::Parse {
                line: 3,
                detail: "缺右花括号".to_string(),
            },
            UsdError::InvalidValue("metersPerUnit must be positive"),
            UsdError::Compose("layer stack"),
            UsdError::Backend("TfError".to_string()),
        ];
        for case in cases {
            assert!(!case.to_string().is_empty());
        }
    }
}
