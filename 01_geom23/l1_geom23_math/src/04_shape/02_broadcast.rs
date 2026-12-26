//! 广播规则（大模块 4 的第二块）：对齐、扩张、二元逐元素驱动。
//!
//! 规则与 NumPy 一致：从最后一维往前对齐，长度相等或其中一方为 1 才可广播。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// 计算两个形状广播后的形状。
pub fn broadcast_shapes(lhs: &[usize], rhs: &[usize]) -> MathResult<Vec<usize>> {
    let ndim = lhs.len().max(rhs.len());
    let mut out = vec![0usize; ndim];
    for step in 0..ndim {
        let a = dim_from_tail(lhs, step);
        let b = dim_from_tail(rhs, step);
        out[ndim - 1 - step] = match (a, b) {
            (x, y) if x == y => x,
            (1, y) => y,
            (x, 1) => x,
            _ => {
                return Err(MathError::ShapeMismatch {
                    lhs: lhs.to_vec(),
                    rhs: rhs.to_vec(),
                })
            }
        };
    }
    Ok(out)
}

/// 从末尾数第 `step` 维的长度，缺维按 1 处理。
fn dim_from_tail(shape: &[usize], step: usize) -> usize {
    if step < shape.len() {
        shape[shape.len() - 1 - step]
    } else {
        1
    }
}

/// 把数组扩张到目标形状（只允许在长度为 1 的维上重复）。
pub fn broadcast_to(array: &Array, shape: &[usize]) -> MathResult<Array> {
    let out_shape = broadcast_shapes(array.shape(), shape)?;
    if out_shape != shape {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: shape.to_vec(),
        });
    }
    let numel: usize = shape.iter().copied().product();
    let src_shape = array.shape();
    // 形状一致：直接整段拷贝，不做逐元素下标换算。
    if src_shape == shape {
        return Array::from_vec(shape.to_vec(), array.data().to_vec());
    }
    let src = array.data();
    let ndim = shape.len();
    let mut data = Vec::with_capacity(numel);
    if ndim == 0 {
        data.push(src[0]);
        return Array::from_vec(shape.to_vec(), data);
    }
    // 源轴在输出形状中右对齐；输出形状中长度为 1 的源维步长记 0（偏移不前进）。
    let pad = ndim - src_shape.len();
    let mut src_strides = vec![0usize; ndim];
    let mut acc = 1usize;
    for axis in (0..src_shape.len()).rev() {
        if src_shape[axis] != 1 {
            src_strides[pad + axis] = acc;
        }
        acc *= src_shape[axis].max(1);
    }
    // 用输出多维下标计数器逐行走，每步只做进位加法，不再逐元素分配 `Vec`。
    let mut idx = vec![0usize; ndim];
    let mut src_off = 0usize;
    for _ in 0..numel {
        data.push(src[src_off]);
        for axis in (0..ndim).rev() {
            idx[axis] += 1;
            src_off += src_strides[axis];
            if idx[axis] < shape[axis] {
                break;
            }
            idx[axis] = 0;
            src_off -= src_strides[axis] * shape[axis];
        }
    }
    Array::from_vec(shape.to_vec(), data)
}

/// 二元逐元素驱动：先求广播形状，再按同一输出下标回读两侧元素。
pub fn zip_broadcast<F>(lhs: &Array, rhs: &Array, mut op: F) -> MathResult<Array>
where
    F: FnMut(f64, f64) -> f64,
{
    // 同形快路径：形状相同则广播是恒等拷贝，直接本序 zip（语义逐位一致、不改变结果）；
    // 也省掉一次广播形状的临时 `Vec` 分配。
    if lhs.shape() == rhs.shape() {
        let shape = lhs.shape().to_vec();
        let data = lhs
            .data()
            .iter()
            .zip(rhs.data().iter())
            .map(|(a, b)| op(*a, *b))
            .collect();
        return Array::from_vec(shape, data);
    }
    let shape = broadcast_shapes(lhs.shape(), rhs.shape())?;
    let left = broadcast_to(lhs, &shape)?;
    let right = broadcast_to(rhs, &shape)?;
    let mut data = Vec::with_capacity(left.len());
    for (a, b) in left.data().iter().zip(right.data().iter()) {
        data.push(op(*a, *b));
    }
    Array::from_vec(shape, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_shapes_aligns_from_tail() {
        assert_eq!(broadcast_shapes(&[3, 1], &[1, 4]).unwrap(), vec![3, 4]);
        assert_eq!(broadcast_shapes(&[5], &[2, 5]).unwrap(), vec![2, 5]);
        assert!(broadcast_shapes(&[3], &[4]).is_err());
    }

    #[test]
    fn broadcast_to_repeats_columns() {
        let a = Array::from_slice(&[3, 1], &[1.0, 2.0, 3.0]).unwrap();
        let b = broadcast_to(&a, &[3, 2]).unwrap();
        assert_eq!(b.data(), &[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]);
        let sum = zip_broadcast(&a, &a, |x, y| x + y).unwrap();
        assert_eq!(sum.shape(), &[3, 1]);
    }
}
