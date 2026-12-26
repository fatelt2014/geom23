//! 逻辑与比较（大模块 8 的第一块）。
//!
//! 布尔在数组里用 `Vec<bool>` 表达（与 NumPy 的 bool ndarray 对齐）；
//! 需要和数值数组混算时，用 `dtype::from_bool` 转 0/1。

use crate::array::Array;
use crate::broadcast::broadcast_shapes;
use crate::error::MathResult;

/// 逐元素相等。
pub fn eq(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a == b)
}

/// 逐元素不等。
pub fn ne(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a != b)
}

/// 逐元素小于。
pub fn lt(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a < b)
}

/// 逐元素小于等于。
pub fn le(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a <= b)
}

/// 逐元素大于。
pub fn gt(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a > b)
}

/// 逐元素大于等于。
pub fn ge(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, |a, b| a >= b)
}

/// 通用比较驱动，自动广播。
pub fn compare<F>(lhs: &Array, rhs: &Array, mut op: F) -> MathResult<Vec<bool>>
where
    F: FnMut(f64, f64) -> bool,
{
    let shape = broadcast_shapes(lhs.shape(), rhs.shape())?;
    // 同形快路径：形状完全相同时广播是恒等拷贝，直接按本序 zip，语义逐位一致。
    if lhs.shape() == rhs.shape() {
        return Ok(lhs
            .data()
            .iter()
            .zip(rhs.data().iter())
            .map(|(&a, &b)| op(a, b))
            .collect());
    }
    let left = crate::broadcast::broadcast_to(lhs, &shape)?;
    let right = crate::broadcast::broadcast_to(rhs, &shape)?;
    Ok(left
        .data()
        .iter()
        .zip(right.data().iter())
        .map(|(&a, &b)| op(a, b))
        .collect())
}

/// 按容差比较（`|a-b| <= atol + rtol*|b|`，与 NumPy `isclose` 同式）。
pub fn is_close(lhs: &Array, rhs: &Array, rtol: f64, atol: f64) -> MathResult<Vec<bool>> {
    compare(lhs, rhs, move |a, b| {
        if a == b {
            return true;
        }
        if !a.is_finite() || !b.is_finite() {
            return false;
        }
        (a - b).abs() <= atol + rtol * b.abs()
    })
}

/// 全部接近。
pub fn all_close(lhs: &Array, rhs: &Array, rtol: f64, atol: f64) -> MathResult<bool> {
    Ok(is_close(lhs, rhs, rtol, atol)?.into_iter().all(|v| v))
}

/// 逻辑与。
pub fn logical_and(lhs: &[bool], rhs: &[bool]) -> Vec<bool> {
    lhs.iter().zip(rhs.iter()).map(|(&a, &b)| a && b).collect()
}

/// 逻辑或。
pub fn logical_or(lhs: &[bool], rhs: &[bool]) -> Vec<bool> {
    lhs.iter().zip(rhs.iter()).map(|(&a, &b)| a || b).collect()
}

/// 逻辑异或。
pub fn logical_xor(lhs: &[bool], rhs: &[bool]) -> Vec<bool> {
    lhs.iter().zip(rhs.iter()).map(|(&a, &b)| a ^ b).collect()
}

/// 逻辑非。
pub fn logical_not(values: &[bool]) -> Vec<bool> {
    values.iter().map(|&v| !v).collect()
}

/// 全部为真（空集为真，与 NumPy `all` 一致）。
pub fn all(values: &[bool]) -> bool {
    values.iter().all(|&v| v)
}

/// 存在真值（空集为假）。
pub fn any(values: &[bool]) -> bool {
    values.iter().any(|&v| v)
}

/// 逐元素是否有限。
pub fn is_finite(array: &Array) -> Vec<bool> {
    array.data().iter().map(|v| v.is_finite()).collect()
}

/// 逐元素是否 NaN。
pub fn is_nan(array: &Array) -> Vec<bool> {
    array.data().iter().map(|v| v.is_nan()).collect()
}

/// 逐元素是否无穷。
pub fn is_inf(array: &Array) -> Vec<bool> {
    array.data().iter().map(|v| v.is_infinite()).collect()
}

/// 全部有限（图形管线提交前的前置校验）。
pub fn all_finite(array: &Array) -> bool {
    all(&is_finite(array))
}

/// 三元条件：`cond ? a : b`，标量形式，供紧缩循环使用。
pub fn select(cond: bool, when_true: f64, when_false: f64) -> f64 {
    if cond {
        when_true
    } else {
        when_false
    }
}

/// 用三数组广播做数值化条件选择：`cond != 0 ? a : b`。
pub fn where_numeric(cond: &Array, when_true: &Array, when_false: &Array) -> MathResult<Array> {
    let inner = broadcast_shapes(when_true.shape(), when_false.shape())?;
    let shape = broadcast_shapes(cond.shape(), &inner)?;
    let c = crate::broadcast::broadcast_to(cond, &shape)?;
    let t = crate::broadcast::broadcast_to(when_true, &shape)?;
    let f = crate::broadcast::broadcast_to(when_false, &shape)?;
    let data = c
        .data()
        .iter()
        .zip(t.data().iter())
        .zip(f.data().iter())
        .map(|((&c, &t), &f)| if c != 0.0 { t } else { f })
        .collect();
    Array::from_vec(shape, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_and_close() {
        let a = Array::vector(vec![1.0, 2.0, 3.0]);
        let b = Array::vector(vec![1.0, 2.5, 2.0]);
        assert_eq!(eq(&a, &b).unwrap(), vec![true, false, false]);
        assert_eq!(gt(&a, &b).unwrap(), vec![false, false, true]);
        assert!(all_close(&a, &a, 1e-9, 1e-12).unwrap());
    }

    #[test]
    fn logical_and_predicates() {
        assert_eq!(
            logical_and(&[true, false], &[true, true]),
            vec![true, false]
        );
        assert!(all(&[true, true]));
        assert!(!any(&[false, false]));

        let mixed = Array::vector(vec![0.0, f64::NAN, f64::INFINITY]);
        assert!(!all_finite(&mixed));
        assert_eq!(is_nan(&mixed), vec![false, true, false]);
        assert_eq!(is_inf(&mixed), vec![false, false, true]);
    }

    #[test]
    fn where_numeric_blends() {
        let cond = Array::vector(vec![1.0, 0.0]);
        let t = Array::vector(vec![5.0, 5.0]);
        let f = Array::vector(vec![7.0, 7.0]);
        assert_eq!(where_numeric(&cond, &t, &f).unwrap().data(), &[5.0, 7.0]);
    }
}
