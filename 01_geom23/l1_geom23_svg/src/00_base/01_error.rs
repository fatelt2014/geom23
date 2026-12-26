//! SVG 层内部错误（`svg.md` §4 `parser`：语法错误必须带位置）。
//!
//! 内部错误只为定位服务；跨 crate 交换一律走
//! `geom23_contracts::error::ContractError`（[`From`] 已实现，`Unsupported` 原样透传）。

use core::fmt;

use geom23_contracts::error::ContractError;

/// `geom23_svg` 的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SvgError {
    /// 该能力本期未接通；口径必须写清楚，**禁止静默降级**（`svg.md` §11）。
    Unsupported(&'static str),
    /// 语法错误，行列都从 1 起（列按字节计，见 [`crate::xml`]）。
    Syntax {
        /// 可读的出错原因。
        message: String,
        /// 行号（1 起）。
        line: u32,
        /// 列号（1 起，按字节计）。
        column: u32,
    },
    /// 必需属性缺失。
    MissingAttribute(&'static str),
    /// 属性值非法；`value` 只存必要的片段，不整段回显。
    InvalidAttribute {
        /// 属性名。
        name: &'static str,
        /// 出问题的取值片段。
        value: String,
    },
    /// `id` 引用找不到。
    UnknownReference(String),
    /// 引用成环（`use` / 渐变 / 蒙版 / 裁剪互指，`svg.md` §6.5）。
    CyclicReference(String),
    /// 需要视口才能把 `viewBox` 映射到设备空间，但调用方没给。
    NoViewport,
}

impl SvgError {
    /// 构造带位置的语法错误。
    pub fn syntax(line: u32, column: u32, message: impl Into<String>) -> Self {
        Self::Syntax {
            message: message.into(),
            line,
            column,
        }
    }

    /// 构造属性值非法错误。
    pub fn invalid(name: &'static str, value: impl Into<String>) -> Self {
        Self::InvalidAttribute {
            name,
            value: value.into(),
        }
    }
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Syntax {
                message,
                line,
                column,
            } => write!(f, "{line}:{column}: {message}"),
            Self::MissingAttribute(name) => write!(f, "missing attribute `{name}`"),
            Self::InvalidAttribute { name, value } => {
                write!(f, "invalid value `{value}` for attribute `{name}`")
            }
            Self::UnknownReference(id) => write!(f, "unknown reference `#{id}`"),
            Self::CyclicReference(id) => write!(f, "cyclic reference at `#{id}`"),
            Self::NoViewport => write!(f, "viewport is required to map the viewBox"),
        }
    }
}

impl std::error::Error for SvgError {}

/// 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<SvgError> for ContractError` 折叠）。
pub type SvgResult<T> = core::result::Result<T, SvgError>;

/// crate 内简写；类型本体即公开的 [`SvgResult`]，公开函数签名不触发私有接口告警。
pub(crate) use SvgResult as Result;

impl From<SvgError> for ContractError {
    /// `Unsupported` 原样透传（口径不能被抹成一句后端错误），其余折成 `Backend` 并保留位置。
    fn from(err: SvgError) -> Self {
        match err {
            SvgError::Unsupported(what) => Self::Unsupported(what),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_error_shows_position() {
        let err = SvgError::syntax(3, 14, "标签未闭合");
        assert_eq!(err.to_string(), "3:14: 标签未闭合");
    }

    #[test]
    fn unsupported_survives_conversion() {
        let contract: ContractError = SvgError::Unsupported("smil 动画").into();
        assert!(matches!(contract, ContractError::Unsupported("smil 动画")));
    }

    #[test]
    fn other_errors_become_backend_text() {
        let contract: ContractError = SvgError::MissingAttribute("d").into();
        match contract {
            ContractError::Backend(text) => assert_eq!(text, "missing attribute `d`"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
