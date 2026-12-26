//! 数学库统一错误与常量。
//!
//! `geom23_math` 不引入第三方错误处理库（`00_doc/需求与目标/02_安全性保障.md`），
//! 因此错误类型手写 `Display` / `Error`，不使用 `thiserror`。
//!
//! # 为什么没有 `From<MathError> for ContractError`
//!
//! 契约四档（`StaleGeneration` / `Unsupported` / `Backend` / `Io`）里没有「输入非法」
//! 这一档：形状不匹配、轴越界、矩阵奇异都是调用方的编程错误，硬折成 `Unsupported`
//! 会把 bug 伪装成「特性缺口」，与「禁止静默降级」相冲突。本库不实现任何契约 trait，
//! 错误不出现在 trait 边界上，`MathError` 就是 l1 内的细分类（`00_契约` §8「细分留给
//! 实现方的内部错误」）。唯一与契约同名同义的是 [`MathError::Unsupported`]，需要时在
//! 调用点直接透传即可；`platform` 也不做这种折叠，同属一类。
//!
//! # 为什么不叫 `Result`
//!
//! `Result` 的真值在 `geom23_contracts::error`，本库对外用 [`MathResult`]，
//! 避免两处 `use` 撞名（§10-12）。

use std::fmt;

/// 数学运算可能出现的失败。
///
/// 只保留调用方真的会分支处理的几档；细分原因放在 `Display` 文案里。
#[derive(Clone, Debug, PartialEq)]
pub enum MathError {
    /// 形状不可广播或不匹配。
    ShapeMismatch {
        /// 左操作数形状。
        lhs: Vec<usize>,
        /// 右操作数形状。
        rhs: Vec<usize>,
    },
    /// 轴号越界。
    AxisOutOfBounds {
        /// 传入的轴。
        axis: usize,
        /// 实际维数。
        ndim: usize,
    },
    /// 线性下标越界。
    IndexOutOfBounds {
        /// 传入下标。
        index: usize,
        /// 长度。
        len: usize,
    },
    /// 形状非法（元素数对不上、含 0 维等）。
    InvalidShape(Vec<usize>),
    /// 步长为 0 或符号不合法。
    InvalidStep(f64),
    /// 矩阵奇异，不可求逆 / 不可解。
    Singular,
    /// 非正定矩阵，Cholesky 失败。
    NotPositiveDefinite,
    /// 数据里出现 NaN / Inf，而该运算不接受。
    NotFinite,
    /// 明确不支持的能力，禁止静默降级。
    Unsupported(&'static str),
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShapeMismatch { lhs, rhs } => {
                write!(f, "shape mismatch: {lhs:?} vs {rhs:?}")
            }
            Self::AxisOutOfBounds { axis, ndim } => {
                write!(f, "axis {axis} out of bounds for ndim {ndim}")
            }
            Self::IndexOutOfBounds { index, len } => {
                write!(f, "index {index} out of bounds for len {len}")
            }
            Self::InvalidShape(shape) => write!(f, "invalid shape {shape:?}"),
            Self::InvalidStep(step) => write!(f, "invalid step {step}"),
            Self::Singular => write!(f, "matrix is singular"),
            Self::NotPositiveDefinite => write!(f, "matrix is not positive definite"),
            Self::NotFinite => write!(f, "value is not finite"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for MathError {}

/// 数学库统一返回类型。
///
/// 名字不叫 `Result`：`Result` 这一名词的真值在 `geom23_contracts::error`（§10-12
/// 一个名词一处定义），本库再 `pub` 一个同名别名会让调用方两处 `use` 就歧义。
/// 本库函数签名一律写 `MathResult<T>`，crate 内不再另起简写。
pub type MathResult<T> = core::result::Result<T, MathError>;

/// 浮点比较的默认容差（§2.2：交换用 f64）。
pub const EPS: f64 = 1e-12;

/// 按默认容差比较两个浮点数。
pub fn approx_eq(lhs: f64, rhs: f64) -> bool {
    approx_eq_eps(lhs, rhs, EPS)
}

/// 按给定容差比较两个浮点数；NaN 恒不相等。
pub fn approx_eq_eps(lhs: f64, rhs: f64, eps: f64) -> bool {
    if lhs.is_nan() || rhs.is_nan() {
        return false;
    }
    if lhs == rhs {
        return true;
    }
    (lhs - rhs).abs() <= eps * lhs.abs().max(rhs.abs()).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_eq_handles_scale_and_nan() {
        assert!(approx_eq(1.0, 1.0 + 1e-15));
        // 相对容差：1e6 量级下 1e-7 的差算相等（1e-12 × 1e6 = 1e-6）
        assert!(approx_eq(1e6, 1e6 + 1e-7));
        assert!(!approx_eq(1.0, 1.1));
        assert!(!approx_eq(f64::NAN, f64::NAN));
    }
}
