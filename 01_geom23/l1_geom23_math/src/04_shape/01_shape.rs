//! 形状操作（大模块 4）：reshape / 转置 / 展平 / 升降维 / 翻转 / 循环移位。
//!
//! 所有函数返回新的连续数组（拷贝语义），与 `02_array` 的"视图后续再加"保持一致。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// 多维下标 → 行主序线性下标；下标维数必须与形状一致。
pub fn ravel_index(index: &[usize], shape: &[usize]) -> usize {
    let mut acc = 0usize;
    for (axis, &i) in index.iter().enumerate() {
        acc = acc * shape[axis] + i;
    }
    acc
}

/// 行主序线性下标 → 多维下标。
pub fn unravel_index(linear: usize, shape: &[usize]) -> Vec<usize> {
    let mut out = vec![0usize; shape.len()];
    let mut rest = linear;
    for axis in (0..shape.len()).rev() {
        let dim = shape[axis].max(1);
        out[axis] = rest % dim;
        rest /= dim;
    }
    out
}

/// 改形状，元素按行主序重排（等价 NumPy `reshape`，不看原始轴的语义）。
pub fn reshape(array: &Array, shape: &[usize]) -> MathResult<Array> {
    let numel: usize = shape.iter().copied().product();
    if numel != array.len() {
        return Err(MathError::InvalidShape(shape.to_vec()));
    }
    Array::from_vec(shape.to_vec(), array.data().to_vec())
}

/// 用 `None` 表示"这一维自动推断"，其余维必须整除。
///
/// 例：`reshape_infer(&a, &[Some(2), None])`。
pub fn reshape_infer(array: &Array, dims: &[Option<usize>]) -> MathResult<Array> {
    let known: usize = dims.iter().flatten().copied().product();
    let holes = dims.iter().filter(|d| d.is_none()).count();
    if holes > 1 {
        return Err(MathError::Unsupported("reshape 只允许一个自动推断维"));
    }
    let mut shape = Vec::with_capacity(dims.len());
    for dim in dims {
        match dim {
            Some(n) => shape.push(*n),
            None => {
                if known == 0 || array.len() % known != 0 {
                    return Err(MathError::InvalidShape(shape.clone()));
                }
                shape.push(array.len() / known);
            }
        }
    }
    reshape(array, &shape)
}

/// 反转全部轴（等价 NumPy `transpose()` 不带 axes 参数）。
pub fn transpose(array: &Array) -> Array {
    let mut shape = array.shape().to_vec();
    shape.reverse();
    transpose_axes(array, &(0..array.ndim()).rev().collect::<Vec<_>>())
        .unwrap_or_else(|_| array.clone())
}

/// 按给定轴顺序重排。
pub fn transpose_axes(array: &Array, axes: &[usize]) -> MathResult<Array> {
    let src_shape = array.shape();
    if axes.len() != src_shape.len() {
        return Err(MathError::ShapeMismatch {
            lhs: src_shape.to_vec(),
            rhs: axes.to_vec(),
        });
    }
    let mut seen = vec![false; axes.len()];
    for &axis in axes {
        if axis >= src_shape.len() || seen[axis] {
            return Err(MathError::AxisOutOfBounds {
                axis,
                ndim: src_shape.len(),
            });
        }
        seen[axis] = true;
    }
    let out_shape: Vec<usize> = axes.iter().map(|&a| src_shape[a]).collect();
    let numel: usize = out_shape.iter().copied().product();
    let mut data = Vec::with_capacity(numel);
    for linear in 0..numel {
        let out_index = unravel_index(linear, &out_shape);
        let mut src_index = vec![0usize; out_index.len()];
        for (out_axis, &src_axis) in axes.iter().enumerate() {
            src_index[src_axis] = out_index[out_axis];
        }
        data.push(array.data()[ravel_index(&src_index, src_shape)]);
    }
    Array::from_vec(out_shape, data)
}

/// 展平成一维（拷贝）。
pub fn flatten(array: &Array) -> Array {
    Array::vector(array.data().to_vec())
}

/// 去掉长度为 1 的维；全 1 形状退化为 0 维标量。
pub fn squeeze(array: &Array) -> Array {
    let shape: Vec<usize> = array.shape().iter().copied().filter(|&d| d != 1).collect();
    Array::from_vec(shape, array.data().to_vec()).unwrap_or_else(|_| array.clone())
}

/// 在 `axis` 处插入一个长度 1 的维；`axis` 允许等于 `ndim`（追加到末尾）。
pub fn expand_dims(array: &Array, axis: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis > ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let mut shape = array.shape().to_vec();
    shape.insert(axis, 1);
    Array::from_vec(shape, array.data().to_vec())
}

/// 交换两个轴。
pub fn swap_axes(array: &Array, first: usize, second: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if first >= ndim {
        return Err(MathError::AxisOutOfBounds { axis: first, ndim });
    }
    if second >= ndim {
        return Err(MathError::AxisOutOfBounds { axis: second, ndim });
    }
    let mut axes: Vec<usize> = (0..ndim).collect();
    axes.swap(first, second);
    transpose_axes(array, &axes)
}

/// 把轴 `from` 移到位置 `to`（等价 NumPy `moveaxis`）。
pub fn moveaxis(array: &Array, from: usize, to: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if from >= ndim {
        return Err(MathError::AxisOutOfBounds { axis: from, ndim });
    }
    if to >= ndim {
        return Err(MathError::AxisOutOfBounds { axis: to, ndim });
    }
    let mut axes: Vec<usize> = (0..ndim).collect();
    let moved = axes.remove(from);
    axes.insert(to, moved);
    transpose_axes(array, &axes)
}

/// 沿 `axis` 翻转元素顺序（等价 NumPy `flip`，返回新数组）。
pub fn flip(array: &Array, axis: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let dim = shape[axis];
    let numel = array.len();
    let mut out = Vec::with_capacity(numel);
    for linear in 0..numel {
        let mut source = unravel_index(linear, shape);
        source[axis] = dim - 1 - source[axis];
        out.push(array.data()[ravel_index(&source, shape)]);
    }
    Array::from_vec(shape.to_vec(), out)
}

/// 沿 `axis` 循环移位（等价 NumPy `roll`）：正 `shift` 往高下标方向滚，负值反向；
/// `shift` 自动对轴长取模，越界不报错。
pub fn roll(array: &Array, shift: isize, axis: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let dim = shape[axis];
    if dim == 0 {
        return Ok(array.clone());
    }
    let offset = shift.rem_euclid(dim as isize) as usize;
    let numel = array.len();
    let mut out = Vec::with_capacity(numel);
    for linear in 0..numel {
        let mut source = unravel_index(linear, shape);
        source[axis] = (source[axis] + dim - offset) % dim;
        out.push(array.data()[ravel_index(&source, shape)]);
    }
    Array::from_vec(shape.to_vec(), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reshape_and_transpose() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        let t = transpose(&a);
        assert_eq!(t.shape(), &[3, 2]);
        assert_eq!(t.data(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);
        let r = reshape(&a, &[3, 2]).unwrap();
        assert_eq!(r.data(), a.data());
        assert!(reshape(&a, &[4, 2]).is_err());
    }

    #[test]
    fn reshape_infer_and_dims() {
        let a = Array::vector(vec![0.0; 6]);
        assert_eq!(
            reshape_infer(&a, &[Some(2), None]).unwrap().shape(),
            &[2, 3]
        );
        assert_weight(&a);
    }

    fn assert_weight(a: &Array) {
        let e = expand_dims(a, 0).unwrap();
        assert_eq!(e.shape(), &[1, 6]);
        assert_eq!(squeeze(&e).shape(), &[6]);
        assert_eq!(swap_axes(&e, 0, 1).unwrap().shape(), &[6, 1]);
    }

    #[test]
    fn flip_and_roll_match_numpy() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        // 上下翻转（axis 0）与左右翻转（axis 1）
        assert_eq!(flip(&a, 0).unwrap().data(), &[4.0, 5.0, 6.0, 1.0, 2.0, 3.0]);
        assert_eq!(flip(&a, 1).unwrap().data(), &[3.0, 2.0, 1.0, 6.0, 5.0, 4.0]);
        assert!(flip(&a, 2).is_err());

        // np.roll([1,2,3,4], 1) -> [4,1,2,3]；负移位反向；超出轴长取模
        let v = Array::vector(vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(roll(&v, 1, 0).unwrap().data(), &[4.0, 1.0, 2.0, 3.0]);
        assert_eq!(roll(&v, -1, 0).unwrap().data(), &[2.0, 3.0, 4.0, 1.0]);
        assert_eq!(roll(&v, 5, 0).unwrap().data(), &[4.0, 1.0, 2.0, 3.0]);
        // 2D 按列滚一格：[[1,2,3],[4,5,6]] -> [[3,1,2],[6,4,5]]
        assert_eq!(
            roll(&a, 1, 1).unwrap().data(),
            &[3.0, 1.0, 2.0, 6.0, 4.0, 5.0]
        );
        assert!(roll(&a, 1, 2).is_err());
    }

    #[test]
    fn moveaxis_permutes_axes() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        let moved = moveaxis(&a, 0, 1).unwrap();
        assert_eq!(moved.shape(), &[3, 2]);
        // a[i][j] → out[j][i]
        assert_eq!(moved.data(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);
        assert_eq!(moveaxis(&a, 1, 0).unwrap(), moved);
        assert_eq!(moveaxis(&a, 0, 0).unwrap(), a);
        assert!(moveaxis(&a, 2, 0).is_err());
    }
}
