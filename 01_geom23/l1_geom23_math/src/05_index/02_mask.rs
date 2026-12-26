//! 布尔掩码（大模块 5 的第二块）：筛选、条件选择、非零定位。
//!
//! 与 NumPy 一致：掩码作用在行主序展平后的元素上，筛选结果是一维。

use crate::array::Array;
use crate::error::{MathError, MathResult};
use crate::shape::unravel_index;

/// 按布尔掩码筛选，掩码长度必须等于元素总数。
pub fn boolean_mask(array: &Array, mask: &[bool]) -> MathResult<Array> {
    if mask.len() != array.len() {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: vec![mask.len()],
        });
    }
    let mut out = Vec::new();
    for (&keep, &value) in mask.iter().zip(array.data().iter()) {
        if keep {
            out.push(value);
        }
    }
    Ok(Array::vector(out))
}

/// 条件选择：`cond` 为真取 `when_true`，否则取 `when_false`；三者形状必须一致。
pub fn where_select(cond: &[bool], when_true: &Array, when_false: &Array) -> MathResult<Array> {
    if cond.len() != when_true.len() || when_true.shape() != when_false.shape() {
        return Err(MathError::ShapeMismatch {
            lhs: when_true.shape().to_vec(),
            rhs: when_false.shape().to_vec(),
        });
    }
    let data = cond
        .iter()
        .zip(when_true.data().iter())
        .zip(when_false.data().iter())
        .map(|((&c, &t), &f)| if c { t } else { f })
        .collect();
    Array::from_vec(when_true.shape().to_vec(), data)
}

/// 把掩码位置上写成 `value`（掩码按展平长度对齐）。
pub fn masked_assign(array: &mut Array, mask: &[bool], value: f64) -> MathResult<()> {
    if mask.len() != array.len() {
        return Err(MathError::ShapeMismatch {
            lhs: array.shape().to_vec(),
            rhs: vec![mask.len()],
        });
    }
    for (slot, &keep) in array.data_mut().iter_mut().zip(mask.iter()) {
        if keep {
            *slot = value;
        }
    }
    Ok(())
}

/// 非零元素的行主序线性下标。
pub fn nonzero_flat(array: &Array) -> Vec<usize> {
    array
        .data()
        .iter()
        .enumerate()
        .filter(|(_, &v)| v != 0.0)
        .map(|(i, _)| i)
        .collect()
}

/// 非零元素的多维下标（等价 NumPy `nonzero` 的转置形式）。
pub fn nonzero(array: &Array) -> Vec<Vec<usize>> {
    nonzero_flat(array)
        .into_iter()
        .map(|linear| unravel_index(linear, array.shape()))
        .collect()
}

/// 取若干线性下标组成一维数组。
pub fn take_flat(array: &Array, picked: &[usize]) -> MathResult<Array> {
    let mut out = Vec::with_capacity(picked.len());
    for &index in picked {
        let value = array
            .data()
            .get(index)
            .copied()
            .ok_or(MathError::IndexOutOfBounds {
                index,
                len: array.len(),
            })?;
        out.push(value);
    }
    Ok(Array::vector(out))
}

/// 沿 `axis` 按掩码挑元素（等价 NumPy `compress`）。
pub fn compress(array: &Array, mask: &[bool], axis: usize) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let axis_len = array.shape()[axis];
    if mask.len() != axis_len {
        return Err(MathError::ShapeMismatch {
            lhs: vec![axis_len],
            rhs: vec![mask.len()],
        });
    }
    let picked: Vec<usize> = mask
        .iter()
        .enumerate()
        .filter(|(_, &keep)| keep)
        .map(|(index, _)| index)
        .collect();
    crate::slice::take_axis(array, axis, &picked)
}

/// 多条件选择（等价 NumPy `select`）：按顺序取第一个为真的条件，都不真取 `default`。
pub fn select_multi(conditions: &[&[bool]], choices: &[f64], default: f64) -> MathResult<Vec<f64>> {
    let Some(first) = conditions.first() else {
        return Err(MathError::InvalidShape(Vec::new()));
    };
    if choices.len() != conditions.len() {
        return Err(MathError::ShapeMismatch {
            lhs: vec![conditions.len()],
            rhs: vec![choices.len()],
        });
    }
    let len = first.len();
    if conditions.iter().any(|c| c.len() != len) {
        return Err(MathError::ShapeMismatch {
            lhs: vec![len],
            rhs: conditions.iter().map(|c| c.len()).collect(),
        });
    }
    let mut out = vec![default; len];
    let mut done = vec![false; len];
    for (condition, &choice) in conditions.iter().zip(choices.iter()) {
        for ((slot, filled), &hit) in out.iter_mut().zip(done.iter_mut()).zip(condition.iter()) {
            if hit && !*filled {
                *slot = choice;
                *filled = true;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_selects_and_assigns() {
        let a = Array::vector(vec![0.0, 3.0, 0.0, 4.0]);
        let kept = boolean_mask(&a, &[false, true, false, true]).unwrap();
        assert_eq!(kept.data(), &[3.0, 4.0]);

        let mut b = a.clone();
        masked_assign(&mut b, &[true, false, true, false], -1.0).unwrap();
        assert_eq!(b.data(), &[-1.0, 3.0, -1.0, 4.0]);
        assert_eq!(nonzero_flat(&b), vec![0, 1, 2, 3]);
        assert_eq!(nonzero_flat(&a), vec![1, 3]);
    }

    #[test]
    fn where_select_picks_side() {
        let t = Array::vector(vec![1.0, 2.0]);
        let f = Array::vector(vec![9.0, 8.0]);
        let out = where_select(&[true, false], &t, &f).unwrap();
        assert_eq!(out.data(), &[1.0, 8.0]);
    }

    #[test]
    fn compress_rows_or_columns() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        let by_column = compress(&a, &[true, false, true], 1).unwrap();
        assert_eq!(by_column.shape(), &[2, 2]);
        assert_eq!(by_column.data(), &[1.0, 3.0, 4.0, 6.0]);

        let by_row = compress(&a, &[true, false], 0).unwrap();
        assert_eq!(by_row.shape(), &[1, 3]);
        assert_eq!(by_row.data(), &[1.0, 2.0, 3.0]);

        assert!(compress(&a, &[true], 1).is_err());
        assert!(compress(&a, &[true, false, true], 2).is_err());
    }

    #[test]
    fn select_multi_takes_first_hit() {
        let first = [true, false, true, false];
        let second = [false, true, false, false];
        let picked = select_multi(&[&first, &second], &[10.0, 20.0], -1.0).unwrap();
        assert_eq!(picked, vec![10.0, 20.0, 10.0, -1.0]);
        // 第一个条件优先
        let both = [true, true, false, false];
        let picked = select_multi(&[&both, &both], &[1.0, 2.0], 0.0).unwrap();
        assert_eq!(picked, vec![1.0, 1.0, 0.0, 0.0]);
        assert!(select_multi(&[&first], &[1.0, 2.0], 0.0).is_err());
    }
}
