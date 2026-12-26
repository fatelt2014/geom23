//! 逐元素基础函数（大模块 7 的第一块）：绝对值、取整族、符号、夹取。
//!
//! 与 NumPy 同名的 `abs / sign / floor / ceil / trunc / round / clip`。

use crate::array::Array;
use crate::error::{MathError, MathResult};
use crate::ufunc::map_unary_direct;

/// 绝对值。
pub fn abs(array: &Array) -> Array {
    map_unary_direct(array, f64::abs)
}

/// 符号：-1 / 0 / 1，NaN 传染。
pub fn sign(array: &Array) -> Array {
    map_unary_direct(array, |v| {
        if v.is_nan() {
            f64::NAN
        } else if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            0.0
        }
    })
}

/// 向下取整。
pub fn floor(array: &Array) -> Array {
    map_unary_direct(array, f64::floor)
}

/// 向上取整。
pub fn ceil(array: &Array) -> Array {
    map_unary_direct(array, f64::ceil)
}

/// 向零取整。
pub fn trunc(array: &Array) -> Array {
    map_unary_direct(array, f64::trunc)
}

/// 四舍五入（半数远离零，与 `f64::round` 一致）。
pub fn round(array: &Array) -> Array {
    map_unary_direct(array, f64::round)
}

/// 小数部分。
pub fn fract(array: &Array) -> Array {
    map_unary_direct(array, f64::fract)
}

/// 夹取到 `[low, high]`；`low > high` 时按交换后的区间处理。
///
/// 单遍完成（原先两次 `map_scalar` 会分配两轮输出），
/// 每个元素仍按 `v.max(lo).min(hi)` 的先后顺序计算，NaN 语义与两遍版一致。
pub fn clip(array: &Array, low: f64, high: f64) -> Array {
    let (lo, hi) = if low <= high {
        (low, high)
    } else {
        (high, low)
    };
    let data: Vec<f64> = array.data().iter().map(|&v| v.max(lo).min(hi)).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

/// 夹取到 `[low, high]` 并写入预分配输出（零分配热路径）；形状必须一致。
pub fn clip_into(array: &Array, low: f64, high: f64, out: &mut Array) -> MathResult<()> {
    if array.shape() != out.shape() {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: out.shape().to_vec(),
        });
    }
    let (lo, hi) = if low <= high {
        (low, high)
    } else {
        (high, low)
    };
    for (v, slot) in array.data().iter().zip(out.data_mut().iter_mut()) {
        *slot = v.max(lo).min(hi);
    }
    Ok(())
}

/// 把值映射到 `[0, 1]` 区间（线性归一化）；跨度 0 时全 0。
pub fn normalize01(array: &Array) -> Array {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &v in array.data() {
        if v < min {
            min = v;
        }
        if v > max {
            max = v;
        }
    }
    let span = max - min;
    if !span.is_finite() || span == 0.0 {
        return Array::zeros(array.shape());
    }
    let data = array.data().iter().map(|&v| (v - min) / span).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_family() {
        let a = Array::vector(vec![-1.5, -0.5, 0.5, 1.5]);
        assert_eq!(round(&a).data(), &[-2.0, -1.0, 1.0, 2.0]);
        assert_eq!(floor(&a).data(), &[-2.0, -1.0, 0.0, 1.0]);
        assert_eq!(trunc(&a).data(), &[-1.0, -0.0, 0.0, 1.0]);
        assert_eq!(sign(&a).data(), &[-1.0, -1.0, 1.0, 1.0]);
    }

    #[test]
    fn clip_and_normalize() {
        let a = Array::vector(vec![-2.0, 0.0, 4.0]);
        assert_eq!(clip(&a, 0.0, 3.0).data(), &[0.0, 0.0, 3.0]);
        assert_eq!(normalize01(&a).data(), &[0.0, 1.0 / 3.0, 1.0]);

        // 零分配版：写入预分配输出，并与分配版逐位一致；形状不符报错。
        let mut out = Array::zeros(&[3]);
        clip_into(&a, 0.0, 3.0, &mut out).unwrap();
        assert_eq!(out.data(), clip(&a, 0.0, 3.0).data());
        assert!(clip_into(&a, 0.0, 3.0, &mut Array::zeros(&[2, 2])).is_err());
    }
}
