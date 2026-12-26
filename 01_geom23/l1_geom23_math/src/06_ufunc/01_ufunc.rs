//! 逐元素运算框架（大模块 6 的第一块）：一元 / 二元 / 就地三种驱动。
//!
//! 这一层只管"怎么把标量函数铺到数组上"，具体算子放 `02_arith`，
//! 数学函数放 `07_mathfn`。GPU / SIMD 后端通过 `14_backend` 接管大块数据的同构替换。

use crate::array::Array;
use crate::broadcast::zip_broadcast;
use crate::error::MathResult;

/// 一元标量函数。
pub type UnaryFn = fn(f64) -> f64;

/// 二元标量函数。
pub type BinaryFn = fn(f64, f64) -> f64;

/// 一元映射，产出同形状新数组。
pub fn map_unary(array: &Array, op: UnaryFn) -> Array {
    let data = array.data().iter().map(|&v| op(v)).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

/// 一元映射，原地覆盖（大块数据换道到内部 SIMD 内核）。
pub fn map_unary_inplace(array: &mut Array, op: UnaryFn) {
    crate::backend::map_unary_block(array.data_mut(), op);
}

/// 当前逐元素运算走的后端标签（`"simd"` / `"scalar"`）。
///
/// 只暴露标签、不暴露后端类型：上层用它可以往性能面板上标一行"这一帧走的哪条道"，
/// 但没法据此写分支逻辑，换道决定权仍留在库内部。
pub fn backend_label() -> &'static str {
    match crate::backend::caps().backend {
        crate::backend::Backend::Scalar => "scalar",
        crate::backend::Backend::Simd => "simd",
    }
}

/// 二元映射，自动广播。
pub fn map_binary(lhs: &Array, rhs: &Array, op: BinaryFn) -> MathResult<Array> {
    zip_broadcast(lhs, rhs, op)
}

/// 不经过函数指针的一元映射：闭包在调用点单态化，便于内联与自动向量化。
pub(crate) fn map_unary_direct<F>(array: &Array, op: F) -> Array
where
    F: Fn(f64) -> f64,
{
    let data: Vec<f64> = array.data().iter().map(|&v| op(v)).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

/// 不经过函数指针的标量映射（二元算子固定第二个操作数）。
pub(crate) fn map_scalar_direct<F>(array: &Array, value: f64, op: F) -> Array
where
    F: Fn(f64, f64) -> f64,
{
    let data: Vec<f64> = array.data().iter().map(|&v| op(v, value)).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

/// 不经过函数指针的二元映射；同形走直接 zip，异形广播交给 `zip_broadcast`。
pub(crate) fn map_binary_direct<F>(lhs: &Array, rhs: &Array, op: F) -> MathResult<Array>
where
    F: Fn(f64, f64) -> f64,
{
    zip_broadcast(lhs, rhs, op)
}

/// 与标量做二元运算（等价 NumPy 的 `a + 3`）。
pub fn map_scalar(array: &Array, value: f64, op: BinaryFn) -> Array {
    let data = array.data().iter().map(|&v| op(v, value)).collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

/// 二元映射，写回 `lhs`；只在形状完全一致时允许（广播结果不能原地写）。
pub fn map_binary_inplace(lhs: &mut Array, rhs: &Array, op: BinaryFn) -> MathResult<()> {
    if lhs.shape() != rhs.shape() {
        return Err(crate::error::MathError::ShapeMismatch {
            lhs: lhs.shape().to_vec(),
            rhs: rhs.shape().to_vec(),
        });
    }
    for (slot, &other) in lhs.data_mut().iter_mut().zip(rhs.data().iter()) {
        *slot = op(*slot, other);
    }
    Ok(())
}

/// 带下标的映射，用于"按位置取值"的算子（画布坐标翻转、窗函数等）。
pub fn map_indexed<F>(array: &Array, mut op: F) -> Array
where
    F: FnMut(usize, f64) -> f64,
{
    let data = array
        .data()
        .iter()
        .enumerate()
        .map(|(i, &v)| op(i, v))
        .collect();
    Array::from_vec(array.shape().to_vec(), data).unwrap_or_else(|_| array.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unary_binary_and_inplace() {
        let a = Array::vector(vec![1.0, 4.0, 9.0]);
        assert_eq!(map_unary(&a, f64::sqrt).data(), &[1.0, 2.0, 3.0]);

        let b = Array::vector(vec![1.0, 1.0, 1.0]);
        let sum = map_binary(&a, &b, |x, y| x + y).unwrap();
        assert_eq!(sum.data(), &[2.0, 5.0, 10.0]);

        let mut c = a.clone();
        map_binary_inplace(&mut c, &b, |x, y| x * y).unwrap();
        assert_eq!(c.data(), &[1.0, 4.0, 9.0]);
    }
}
