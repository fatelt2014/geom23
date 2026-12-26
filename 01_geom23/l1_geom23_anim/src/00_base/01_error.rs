//! 动画层统一错误（`动画.md` §8 / §13-4）。
//!
//! `geom23_anim` 零第三方依赖（`00_doc/需求与目标/02_安全性保障.md`），
//! 因此错误类型手写 `Display` / `Error`，不使用 `thiserror`。
//!
//! 只保留调用方真的会分支处理的几档；细分原因放在 `Display` 文案里。
//! 跨 crate 的出口统一经 [`From<AnimError> for ContractError`] 折叠成契约四档。

use core::fmt;

use geom23_contracts::error::ContractError;

/// 动画层的失败。
#[derive(Clone, Debug, PartialEq)]
pub enum AnimError {
    /// 驱动关系成环（`动画.md` §8：加载时检测，有环则拒绝）。
    CyclicDriven {
        /// 环上的属性路径，按发现顺序。
        path: Vec<String>,
    },
    /// 帧率非法：分子或分母为 0。
    InvalidFrameRate {
        /// 分子。
        numerator: u32,
        /// 分母。
        denominator: u32,
    },
    /// 时间区间非法：`end < start`。
    InvalidRange {
        /// 起点，秒。
        start: f64,
        /// 终点，秒。
        end: f64,
    },
    /// 值类型不匹配：同一轨道内的关键帧必须是同一种值。
    ValueMismatch {
        /// 期望的类型名，取 [`crate::keyframe::KeyValue::kind_name`]。
        expected: &'static str,
        /// 实际遇到的类型名。
        found: &'static str,
    },
    /// 曲线没有任何关键帧，无法求值。
    EmptyCurve,
    /// 入参非法（fps 非正、采样表长度不一致等），文案写清实际值。
    InvalidParams(String),
    /// 明确不支持的能力，禁止静默降级。
    Unsupported(&'static str),
}

impl fmt::Display for AnimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CyclicDriven { path } => {
                write!(f, "cyclic driven dependency: {}", path.join(" -> "))
            }
            Self::InvalidFrameRate {
                numerator,
                denominator,
            } => write!(f, "invalid frame rate {numerator}/{denominator}"),
            Self::InvalidRange { start, end } => write!(f, "invalid time range [{start}, {end}]"),
            Self::ValueMismatch { expected, found } => {
                write!(f, "value mismatch: expected {expected}, found {found}")
            }
            Self::EmptyCurve => f.write_str("curve has no keyframe"),
            Self::InvalidParams(message) => write!(f, "invalid params: {message}"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for AnimError {}

/// 动画层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次；
/// 跨 crate 边界经 `From<AnimError> for ContractError` 折叠）。
pub type AnimResult<T> = core::result::Result<T, AnimError>;

/// crate 内简写；类型本体即公开的 [`AnimResult`]，公开函数签名不触发私有接口告警。
pub(crate) use AnimResult as Result;

impl From<AnimError> for ContractError {
    /// 契约只有四档（`00_doc/00_契约.md` §5 `error`）：明确不支持走 `Unsupported`，
    /// 其余都是本层内部语义，按后端失败上抛，文案保留原因。
    fn from(err: AnimError) -> Self {
        match err {
            AnimError::Unsupported(what) => ContractError::Unsupported(what),
            other => ContractError::Backend(format!("anim: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_error_folds_into_backend_failure() {
        let err = AnimError::CyclicDriven {
            path: vec!["/A.x".to_owned(), "/B.y".to_owned(), "/A.x".to_owned()],
        };
        assert!(err.to_string().contains("/A.x -> /B.y -> /A.x"));

        let folded: ContractError = err.into();
        match folded {
            ContractError::Backend(msg) => assert!(msg.starts_with("anim: cyclic")),
            other => panic!("unexpected folding: {other:?}"),
        }
    }

    #[test]
    fn unsupported_keeps_contract_verbatim() {
        let folded: ContractError = AnimError::Unsupported("sub-frame sampling").into();
        assert!(matches!(
            folded,
            ContractError::Unsupported("sub-frame sampling")
        ));
    }
}
