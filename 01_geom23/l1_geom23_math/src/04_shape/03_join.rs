//! 拼接与切分（大模块 4 的第三块）：concatenate / stack / split / repeat / tile。

use crate::array::Array;
use crate::error::{MathError, MathResult};
use crate::shape::{expand_dims, ravel_index, unravel_index};

/// 沿已有轴拼接，除 `axis` 外各维必须相等。
pub fn concatenate(arrays: &[Array], axis: usize) -> MathResult<Array> {
    let first = arrays
        .first()
        .ok_or_else(|| MathError::InvalidShape(Vec::new()))?;
    let ndim = first.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let mut shape = first.shape().to_vec();
    shape[axis] = 0;
    for array in arrays {
        if array.ndim() != ndim {
            return Err(MathError::ShapeMismatch {
                lhs: first.shape().to_vec(),
                rhs: array.shape().to_vec(),
            });
        }
        for (dim, other) in array.shape().iter().enumerate() {
            if dim != axis && *other != first.shape()[dim] {
                return Err(MathError::ShapeMismatch {
                    lhs: first.shape().to_vec(),
                    rhs: array.shape().to_vec(),
                });
            }
        }
        shape[axis] += array.shape()[axis];
    }
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let mut data = Vec::with_capacity(shape.iter().copied().product());
    for block in 0..outer {
        for array in arrays {
            let run = array.shape()[axis] * inner;
            let start = block * run;
            data.extend_from_slice(&array.data()[start..start + run]);
        }
    }
    Array::from_vec(shape, data)
}

/// 沿新插入的轴堆叠，各数组形状必须完全一致。
pub fn stack(arrays: &[Array], axis: usize) -> MathResult<Array> {
    let lifted: MathResult<Vec<Array>> = arrays.iter().map(|a| expand_dims(a, axis)).collect();
    concatenate(&lifted?, axis)
}

/// 按尺寸沿 `axis` 切分，尺寸之和必须等于该轴长度。
pub fn split_sizes(array: &Array, axis: usize, sizes: &[usize]) -> MathResult<Vec<Array>> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    if sizes.iter().sum::<usize>() != array.shape()[axis] {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: sizes.to_vec(),
        });
    }
    let outer: usize = array.shape()[..axis].iter().copied().product();
    let inner: usize = array.shape()[axis + 1..].iter().copied().product();
    let mut pieces: Vec<Vec<f64>> = sizes
        .iter()
        .map(|&n| Vec::with_capacity(outer * n * inner))
        .collect();
    let mut cursor = 0usize;
    for _ in 0..outer {
        for (piece, &n) in pieces.iter_mut().zip(sizes.iter()) {
            let run = n * inner;
            piece.extend_from_slice(&array.data()[cursor..cursor + run]);
            cursor += run;
        }
    }
    let mut out = Vec::with_capacity(sizes.len());
    for (piece, &n) in pieces.into_iter().zip(sizes.iter()) {
        let mut shape = array.shape().to_vec();
        shape[axis] = n;
        out.push(Array::from_vec(shape, piece)?);
    }
    Ok(out)
}

/// 沿 `axis` 等分成 `parts` 份（必须整除）。
pub fn split(array: &Array, axis: usize, parts: usize) -> MathResult<Vec<Array>> {
    if parts == 0 {
        return Err(MathError::Unsupported("split 份数不能为 0"));
    }
    let len = array
        .shape()
        .get(axis)
        .copied()
        .ok_or(MathError::AxisOutOfBounds {
            axis,
            ndim: array.ndim(),
        })?;
    if len % parts != 0 {
        return Err(MathError::InvalidShape(array.shape().to_vec()));
    }
    let sizes = vec![len / parts; parts];
    split_sizes(array, axis, &sizes)
}

/// 沿 `axis` 每个元素重复 `times` 次。
pub fn repeat(array: &Array, axis: usize, times: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let outer: usize = array.shape()[..axis].iter().copied().product();
    let axis_len = array.shape()[axis];
    let inner: usize = array.shape()[axis + 1..].iter().copied().product();
    let mut data = Vec::with_capacity(array.len() * times);
    for block in 0..outer {
        let base = block * axis_len * inner;
        for slot in 0..axis_len {
            let start = base + slot * inner;
            let chunk = &array.data()[start..start + inner];
            for _ in 0..times {
                data.extend_from_slice(chunk);
            }
        }
    }
    let mut shape = array.shape().to_vec();
    shape[axis] = axis_len * times;
    Array::from_vec(shape, data)
}

/// 按 `reps` 逐维平铺（不足维按 1 补齐）。
pub fn tile(array: &Array, reps: &[usize]) -> MathResult<Array> {
    let ndim = array.ndim();
    if reps.len() < ndim {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: reps.to_vec(),
        });
    }
    let mut padded = vec![1usize; reps.len() - ndim];
    padded.extend_from_slice(array.shape());
    let out_shape: Vec<usize> = padded.iter().zip(reps.iter()).map(|(a, b)| a * b).collect();
    let numel: usize = out_shape.iter().copied().product();
    let mut data = Vec::with_capacity(numel);
    for linear in 0..numel {
        let out_index = unravel_index(linear, &out_shape);
        let mut src_index = Vec::with_capacity(ndim);
        for axis in 0..ndim {
            let out_axis = out_shape.len() - ndim + axis;
            src_index.push(out_index[out_axis] % array.shape()[axis].max(1));
        }
        data.push(array.data()[ravel_index(&src_index, array.shape())]);
    }
    Array::from_vec(out_shape, data)
}

/// 垂直堆叠（自动把一维升成行，等价 NumPy `vstack`）。
pub fn vstack(arrays: &[Array]) -> MathResult<Array> {
    let lifted: MathResult<Vec<Array>> = arrays.iter().map(atleast_2d).collect();
    concatenate(&lifted?, 0)
}

/// 水平堆叠：一维按轴 0 拼，其余按轴 1 拼（等价 NumPy `hstack`）。
pub fn hstack(arrays: &[Array]) -> MathResult<Array> {
    let axis = match arrays.first() {
        Some(first) if first.ndim() > 1 => 1,
        _ => 0,
    };
    concatenate(arrays, axis)
}

/// 按列堆叠（一维输入各成一列、二维输入按列接上，等价 NumPy `column_stack`）。
pub fn column_stack(arrays: &[Array]) -> MathResult<Array> {
    let columns: MathResult<Vec<Array>> = arrays
        .iter()
        .map(|a| match a.ndim() {
            1 => expand_dims(a, 1),
            2 => Ok(a.clone()),
            _ => Err(MathError::Unsupported("column_stack 只接受一维或二维")),
        })
        .collect();
    concatenate(&columns?, 1)
}

/// 至少二维：一维变 `[1, n]`，零维变 `[1, 1]`。
pub fn atleast_2d(array: &Array) -> MathResult<Array> {
    match array.ndim() {
        0 => expand_dims(&expand_dims(array, 0)?, 0),
        1 => expand_dims(array, 0),
        _ => Ok(array.clone()),
    }
}

/// 至少一维：零维标量变 `[1]`，其余原样返回。
pub fn atleast_1d(array: &Array) -> MathResult<Array> {
    match array.ndim() {
        0 => expand_dims(array, 0),
        _ => Ok(array.clone()),
    }
}

/// 至少三维（等价 NumPy `atleast_3d`）：零维 → `[1, 1, 1]`，
/// 一维 `n` → `[1, n, 1]`，二维 `m×n` → `[m, n, 1]`，其余原样。
pub fn atleast_3d(array: &Array) -> MathResult<Array> {
    match array.ndim() {
        0 => {
            let lifted = expand_dims(array, 0)?;
            expand_dims(&expand_dims(&lifted, 1)?, 2)
        }
        1 => expand_dims(&expand_dims(array, 0)?, 2),
        2 => expand_dims(array, 2),
        _ => Ok(array.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(values: &[f64]) -> Array {
        Array::vector(values.to_vec())
    }

    #[test]
    fn concatenate_and_split_round_trip() {
        let a = row(&[1.0, 2.0]);
        let b = row(&[3.0]);
        let joined = concatenate(&[a.clone(), b.clone()], 0).unwrap();
        assert_eq!(joined.data(), &[1.0, 2.0, 3.0]);
        let parts = split_sizes(&joined, 0, &[2, 1]).unwrap();
        assert_eq!(parts[0], a);
        assert_eq!(parts[1], b);
    }

    #[test]
    fn stack_repeat_tile() {
        let a = row(&[1.0, 2.0]);
        assert_eq!(stack(&[a.clone(), a.clone()], 0).unwrap().shape(), &[2, 2]);
        assert_eq!(repeat(&a, 0, 2).unwrap().data(), &[1.0, 1.0, 2.0, 2.0]);
        assert_eq!(tile(&a, &[2]).unwrap().data(), &[1.0, 2.0, 1.0, 2.0]);
    }

    #[test]
    fn stacking_families() {
        let a = row(&[1.0, 2.0]);
        let b = row(&[3.0, 4.0]);

        let v = vstack(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(v.shape(), &[2, 2]);
        assert_eq!(v.data(), &[1.0, 2.0, 3.0, 4.0]);

        let h = hstack(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(h.shape(), &[4]);
        assert_eq!(h.data(), &[1.0, 2.0, 3.0, 4.0]);

        // column_stack：把 1D 当列拼，a 在第 0 列
        let c = column_stack(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(c.shape(), &[2, 2]);
        assert_eq!(c.data(), &[1.0, 3.0, 2.0, 4.0]);

        let lifted = atleast_2d(&a).unwrap();
        assert_eq!(lifted.shape(), &[1, 2]);
        assert_eq!(atleast_2d(&lifted).unwrap(), lifted);
    }

    #[test]
    fn atleast_family_lifts_rank() {
        let scalar = Array::scalar(7.0);
        assert_eq!(atleast_1d(&scalar).unwrap().shape(), &[1]);
        assert_eq!(atleast_2d(&scalar).unwrap().shape(), &[1, 1]);
        assert_eq!(atleast_3d(&scalar).unwrap().shape(), &[1, 1, 1]);

        let vector = row(&[1.0, 2.0, 3.0]);
        assert_eq!(atleast_1d(&vector).unwrap(), vector);
        // 一维 n → [1, n, 1]（与 NumPy 同形）
        assert_eq!(atleast_3d(&vector).unwrap().shape(), &[1, 3, 1]);

        let matrix = Array::from_slice(&[2, 2], &[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!(atleast_3d(&matrix).unwrap().shape(), &[2, 2, 1]);
        // 已达标的不再升维
        let cube = atleast_3d(&matrix).unwrap();
        assert_eq!(atleast_3d(&cube).unwrap().shape(), &[2, 2, 1]);
    }
}
