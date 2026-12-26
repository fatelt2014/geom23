//! 算术算子（大模块 6 的第二块）：四则、取余、幂、取负、绝对差。
//!
//! 语义按 IEEE 754：除零得 ±inf、0/0 得 NaN，不抛错、不静默替换。
//! 调用方若不接受非有限值，用 `08_logic::logic::all_finite` 兜一道。

use crate::array::Array;
use crate::error::{MathError, MathResult};
use crate::ufunc::{map_binary_direct, map_scalar_direct, map_unary_direct};

/// 加。
pub fn add(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| a + b)
}

/// 加并写入预分配输出（零分配热路径）；`lhs`、`rhs`、`out` 三者形状必须完全一致。
pub fn add_into(lhs: &Array, rhs: &Array, out: &mut Array) -> MathResult<()> {
    if lhs.shape() != rhs.shape() {
        return Err(MathError::ShapeMismatch {
            lhs: lhs.shape().to_vec(),
            rhs: rhs.shape().to_vec(),
        });
    }
    if lhs.shape() != out.shape() {
        return Err(MathError::ShapeMismatch {
            lhs: lhs.shape().to_vec(),
            rhs: out.shape().to_vec(),
        });
    }
    for ((a, b), slot) in lhs
        .data()
        .iter()
        .zip(rhs.data().iter())
        .zip(out.data_mut().iter_mut())
    {
        *slot = a + b;
    }
    Ok(())
}

/// 减。
pub fn sub(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| a - b)
}

/// 乘。
pub fn mul(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| a * b)
}

/// 除。
pub fn div(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| a / b)
}

/// 取余（符号跟随被除数，等价 `f64::rem_euclid` 的兄弟 `%`）。
pub fn rem(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| a % b)
}

/// 幂。
pub fn pow(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, f64::powf)
}

/// 绝对差。
pub fn abs_diff(lhs: &Array, rhs: &Array) -> MathResult<Array> {
    map_binary_direct(lhs, rhs, |a, b| (a - b).abs())
}

/// 取负。
pub fn neg(array: &Array) -> Array {
    map_unary_direct(array, |v| -v)
}

/// 倒数。
pub fn reciprocal(array: &Array) -> Array {
    map_unary_direct(array, |v| 1.0 / v)
}

/// 加标量。
pub fn add_scalar(array: &Array, value: f64) -> Array {
    map_scalar_direct(array, value, |a, b| a + b)
}

/// 减标量。
pub fn sub_scalar(array: &Array, value: f64) -> Array {
    map_scalar_direct(array, value, |a, b| a - b)
}

/// 乘标量。
pub fn scale(array: &Array, factor: f64) -> Array {
    map_scalar_direct(array, factor, |a, b| a * b)
}

/// 除标量。
pub fn div_scalar(array: &Array, divisor: f64) -> Array {
    map_scalar_direct(array, divisor, |a, b| a / b)
}

/// 幂（标量指数）。
pub fn pow_scalar(array: &Array, exponent: f64) -> Array {
    map_scalar_direct(array, exponent, f64::powf)
}

/// 线性插值 `a + t * (b - a)`（t 不夹取，允许外插）。
pub fn lerp(lhs: &Array, rhs: &Array, t: f64) -> MathResult<Array> {
    crate::broadcast::zip_broadcast(lhs, rhs, |a, b| a + t * (b - a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_broadcasts_and_keeps_ieee() {
        let a = Array::from_slice(&[2, 1], &[1.0, 2.0]).unwrap();
        let b = Array::from_slice(&[1, 2], &[10.0, 20.0]).unwrap();
        assert_eq!(add(&a, &b).unwrap().data(), &[11.0, 21.0, 12.0, 22.0]);

        let zero = Array::vector(vec![0.0]);
        assert!(div(&a, &zero).unwrap().data()[0].is_infinite());
        assert_eq!(scale(&a, 3.0).data(), &[3.0, 6.0]);
        assert_eq!(lerp(&a, &a, 0.5).unwrap().data(), &[1.0, 2.0]);

        // 零分配热路径：写入预分配输出，形状不符报错。
        let flat_a = Array::vector(vec![1.0, 2.0, 3.0, 4.0]);
        let flat_b = Array::vector(vec![10.0, 20.0, 30.0, 40.0]);
        let mut out = Array::zeros(&[4]);
        add_into(&flat_a, &flat_b, &mut out).unwrap();
        assert_eq!(out.data(), &[11.0, 22.0, 33.0, 44.0]);
        assert!(add_into(&a, &flat_b, &mut out).is_err());
        assert!(add_into(&flat_a, &flat_b, &mut Array::zeros(&[2, 2])).is_err());
    }
}
