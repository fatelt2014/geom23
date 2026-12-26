//! 归约（大模块 9 的第一块）：求和/积、极值及其下标、累计、按轴归约。
//!
//! 单值归约吃 `&[f64]`（展平视图），按轴归约吃 `&Array`；两者都遵循"空集有定义值"：
//! `sum = 0`、`prod = 1`、`min/max/argmin/argmax` 返回 `None`。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// 求和。
pub fn sum(values: &[f64]) -> f64 {
    values.iter().sum()
}

/// 求积。
pub fn prod(values: &[f64]) -> f64 {
    values.iter().product()
}

/// 最小值。
pub fn min(values: &[f64]) -> Option<f64> {
    values.iter().copied().reduce(f64::min)
}

/// 最大值。
pub fn max(values: &[f64]) -> Option<f64> {
    values.iter().copied().reduce(f64::max)
}

/// 最小值下标（并列取第一个）。
pub fn argmin(values: &[f64]) -> Option<usize> {
    arg_extreme(values, true)
}

/// 最大值下标（并列取第一个）。
pub fn argmax(values: &[f64]) -> Option<usize> {
    arg_extreme(values, false)
}

fn arg_extreme(values: &[f64], want_min: bool) -> Option<usize> {
    let mut best_index = 0usize;
    let mut best_value: Option<f64> = None;
    for (index, &value) in values.iter().enumerate() {
        match best_value {
            None => {
                best_value = Some(value);
                best_index = index;
            }
            Some(current) => {
                let better = if want_min {
                    value < current
                } else {
                    value > current
                };
                if better {
                    best_value = Some(value);
                    best_index = index;
                }
            }
        }
    }
    best_value.map(|_| best_index)
}

/// 极差 `max - min`。
pub fn ptp(values: &[f64]) -> Option<f64> {
    Some(max(values)? - min(values)?)
}

/// 累计和。
pub fn cumsum(values: &[f64]) -> Vec<f64> {
    let mut acc = 0.0;
    values
        .iter()
        .map(|&v| {
            acc += v;
            acc
        })
        .collect()
}

/// 累计积。
pub fn cumprod(values: &[f64]) -> Vec<f64> {
    let mut acc = 1.0;
    values
        .iter()
        .map(|&v| {
            acc *= v;
            acc
        })
        .collect()
}

/// 按轴归约的通用驱动：`op` 必须满足结合律，`init` 是空轴时的值。
pub fn reduce_axis<F>(array: &Array, axis: usize, init: f64, mut op: F) -> MathResult<Array>
where
    F: FnMut(f64, f64) -> f64,
{
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let axis_len = shape[axis];
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let mut data = Vec::with_capacity(outer * inner);
    for block in 0..outer {
        for slot in 0..inner {
            let mut acc = init;
            for step in 0..axis_len {
                let at = block * axis_len * inner + step * inner + slot;
                acc = op(acc, array.data()[at]);
            }
            data.push(acc);
        }
    }
    let mut out_shape = shape.to_vec();
    out_shape.remove(axis);
    Array::from_vec(out_shape, data)
}

/// 按轴求和。
pub fn sum_axis(array: &Array, axis: usize) -> MathResult<Array> {
    reduce_axis(array, axis, 0.0, |a, b| a + b)
}

/// 按轴求积。
pub fn prod_axis(array: &Array, axis: usize) -> MathResult<Array> {
    reduce_axis(array, axis, 1.0, |a, b| a * b)
}

/// 按轴求最小值；空轴报错（`f64::INFINITY` 起手会让空集悄悄得 inf，不接受）。
pub fn min_axis(array: &Array, axis: usize) -> MathResult<Array> {
    if array.shape().get(axis) == Some(&0) {
        return Err(MathError::InvalidShape(array.shape().to_vec()));
    }
    reduce_axis(array, axis, f64::INFINITY, f64::min)
}

/// 按轴求最大值；空轴报错（与 [`min_axis`] 同口径）。
pub fn max_axis(array: &Array, axis: usize) -> MathResult<Array> {
    if array.shape().get(axis) == Some(&0) {
        return Err(MathError::InvalidShape(array.shape().to_vec()));
    }
    reduce_axis(array, axis, f64::NEG_INFINITY, f64::max)
}

/// 按轴求最小值下标（返回数组里存的是下标，按 f64 编码）。
pub fn argmin_axis(array: &Array, axis: usize) -> MathResult<Array> {
    arg_extreme_axis(array, axis, true)
}

/// 按轴求最大值下标。
pub fn argmax_axis(array: &Array, axis: usize) -> MathResult<Array> {
    arg_extreme_axis(array, axis, false)
}

fn arg_extreme_axis(array: &Array, axis: usize, want_min: bool) -> MathResult<Array> {
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let axis_len = shape[axis];
    if axis_len == 0 {
        return Err(MathError::InvalidShape(shape.to_vec()));
    }
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let mut data = Vec::with_capacity(outer * inner);
    for block in 0..outer {
        for slot in 0..inner {
            let mut best_index = 0usize;
            let mut best_value = array.data()[block * axis_len * inner + slot];
            for step in 1..axis_len {
                let value = array.data()[block * axis_len * inner + step * inner + slot];
                let better = if want_min {
                    value < best_value
                } else {
                    value > best_value
                };
                if better {
                    best_value = value;
                    best_index = step;
                }
            }
            data.push(best_index as f64);
        }
    }
    let mut out_shape = shape.to_vec();
    out_shape.remove(axis);
    Array::from_vec(out_shape, data)
}

/// 按轴求均值。
pub fn mean_axis(array: &Array, axis: usize) -> MathResult<Array> {
    let len = *array.shape().get(axis).ok_or(MathError::AxisOutOfBounds {
        axis,
        ndim: array.ndim(),
    })?;
    if len == 0 {
        return Err(MathError::InvalidShape(array.shape().to_vec()));
    }
    let summed = sum_axis(array, axis)?;
    Ok(crate::ufunc::map_scalar(&summed, len as f64, |a, b| a / b))
}

/// 按轴极差（max − min）。
pub fn ptp_axis(array: &Array, axis: usize) -> MathResult<Array> {
    group_reduce_axis(array, axis, |group| {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &v in group {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        hi - lo
    })
}

/// 按轴中位数（偶数个取中间两个的均值，与 [`crate::stats::median`] 同口径）。
pub fn median_axis(array: &Array, axis: usize) -> MathResult<Array> {
    group_reduce_axis(array, axis, |group| {
        crate::stats::median(group).unwrap_or(f64::NAN)
    })
}

/// 按轴方差；`ddof` 为自由度修正（0 为总体方差，1 为样本方差）。
///
/// 当某组样本数 `<= ddof` 时该位置得 `NaN`（对齐 NumPy `np.var` 的口径，
/// 不做静默置 0）。
pub fn var_axis(array: &Array, axis: usize, ddof: usize) -> MathResult<Array> {
    group_reduce_axis(array, axis, |group| {
        let count = group.len();
        if count == 0 || count <= ddof {
            return f64::NAN;
        }
        let mean = group.iter().sum::<f64>() / count as f64;
        let squares: f64 = group.iter().map(|v| (v - mean) * (v - mean)).sum();
        squares / (count - ddof) as f64
    })
}

/// 按轴标准差（`var_axis` 开方）。
pub fn std_axis(array: &Array, axis: usize, ddof: usize) -> MathResult<Array> {
    group_reduce_axis(array, axis, |group| {
        let count = group.len();
        if count == 0 || count <= ddof {
            return f64::NAN;
        }
        let mean = group.iter().sum::<f64>() / count as f64;
        let squares: f64 = group.iter().map(|v| (v - mean) * (v - mean)).sum();
        (squares / (count - ddof) as f64).sqrt()
    })
}

/// 按轴分组后整组交给 `f` 的通用驱动（需要整组样本而不只是可结合的累加量时用它）。
fn group_reduce_axis<F>(array: &Array, axis: usize, mut f: F) -> MathResult<Array>
where
    F: FnMut(&[f64]) -> f64,
{
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let axis_len = shape[axis];
    if axis_len == 0 {
        return Err(MathError::InvalidShape(shape.to_vec()));
    }
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let mut data = Vec::with_capacity(outer * inner);
    let mut group = Vec::with_capacity(axis_len);
    for block in 0..outer {
        for slot in 0..inner {
            group.clear();
            for step in 0..axis_len {
                group.push(array.data()[block * axis_len * inner + step * inner + slot]);
            }
            data.push(f(&group));
        }
    }
    let mut out_shape = shape.to_vec();
    out_shape.remove(axis);
    Array::from_vec(out_shape, data)
}

/// 按轴累计和（输出与输入同形状）。
pub fn cumsum_axis(array: &Array, axis: usize) -> MathResult<Array> {
    scan_axis(array, axis, 0.0, |acc, v| acc + v)
}

/// 按轴累计积。
pub fn cumprod_axis(array: &Array, axis: usize) -> MathResult<Array> {
    scan_axis(array, axis, 1.0, |acc, v| acc * v)
}

fn scan_axis<F>(array: &Array, axis: usize, init: f64, mut op: F) -> MathResult<Array>
where
    F: FnMut(f64, f64) -> f64,
{
    let ndim = array.ndim();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    let shape = array.shape();
    let axis_len = shape[axis];
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let mut data = vec![0.0f64; array.len()];
    for block in 0..outer {
        for slot in 0..inner {
            let mut acc = init;
            for step in 0..axis_len {
                let at = block * axis_len * inner + step * inner + slot;
                acc = op(acc, array.data()[at]);
                data[at] = acc;
            }
        }
    }
    Array::from_vec(shape.to_vec(), data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_reductions() {
        let v = [3.0, 1.0, 4.0, 1.0, 5.0];
        assert_eq!(sum(&v), 14.0);
        assert_eq!(min(&v), Some(1.0));
        assert_eq!(max(&v), Some(5.0));
        assert_eq!(argmin(&v), Some(1));
        assert_eq!(argmax(&v), Some(4));
        assert_eq!(ptp(&v), Some(4.0));
        assert_eq!(cumsum(&v), vec![3.0, 4.0, 8.0, 9.0, 14.0]);
        assert_eq!(min(&[]), None);
    }

    #[test]
    fn axis_reductions() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        assert_eq!(sum_axis(&a, 0).unwrap().data(), &[5.0, 7.0, 9.0]);
        assert_eq!(sum_axis(&a, 1).unwrap().data(), &[6.0, 15.0]);
        assert_eq!(max_axis(&a, 1).unwrap().data(), &[3.0, 6.0]);
        assert!(sum_axis(&a, 2).is_err());

        // 空轴：sum 给单位元 0，min/max 必须报错而不是悄悄给 ±inf。
        let empty = Array::zeros(&[0, 2]);
        assert_eq!(sum_axis(&empty, 0).unwrap().data(), &[0.0, 0.0]);
        assert!(min_axis(&empty, 0).is_err());
        assert!(max_axis(&empty, 0).is_err());
        assert!(min_axis(&empty, 2).is_err());
    }

    #[test]
    fn axis_means_indices_and_scans() {
        let a = Array::from_slice(&[2, 3], &[3.0, 1.0, 2.0, 4.0, 9.0, 7.0]).unwrap();
        assert_eq!(argmin_axis(&a, 1).unwrap().data(), &[1.0, 0.0]);
        assert_eq!(argmax_axis(&a, 1).unwrap().data(), &[0.0, 1.0]);
        assert_eq!(argmin_axis(&a, 0).unwrap().data(), &[0.0, 0.0, 0.0]);
        assert_eq!(argmax_axis(&a, 0).unwrap().data(), &[1.0, 1.0, 1.0]);

        assert_eq!(mean_axis(&a, 0).unwrap().data(), &[3.5, 5.0, 4.5]);
        let row_means = mean_axis(&a, 1).unwrap();
        assert!(crate::error::approx_eq(row_means.data()[0], 2.0));
        assert!(crate::error::approx_eq(row_means.data()[1], 20.0 / 3.0));

        assert_eq!(
            cumsum_axis(&a, 1).unwrap().data(),
            &[3.0, 4.0, 6.0, 4.0, 13.0, 20.0]
        );
        assert_eq!(
            cumprod_axis(&a, 1).unwrap().data(),
            &[3.0, 3.0, 6.0, 4.0, 36.0, 252.0]
        );
        assert_eq!(
            cumsum_axis(&a, 0).unwrap().data(),
            &[3.0, 1.0, 2.0, 7.0, 10.0, 9.0]
        );
    }

    #[test]
    fn axis_dispersion_and_median() {
        let a = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 6.0, 8.0]).unwrap();
        // 极差
        assert_eq!(ptp_axis(&a, 1).unwrap().data(), &[2.0, 4.0]);
        assert_eq!(ptp_axis(&a, 0).unwrap().data(), &[3.0, 4.0, 5.0]);
        // 中位数
        assert_eq!(median_axis(&a, 1).unwrap().data(), &[2.0, 6.0]);
        assert_eq!(median_axis(&a, 0).unwrap().data(), &[2.5, 4.0, 5.5]);
        // 总体方差 / 标准差（ddof = 0）
        let var = var_axis(&a, 1, 0).unwrap();
        assert!(crate::error::approx_eq(var.data()[0], 2.0 / 3.0));
        let std = std_axis(&a, 1, 0).unwrap();
        assert!(crate::error::approx_eq(
            std.data()[1],
            (8.0f64 / 3.0).sqrt()
        ));
        // ddof = 1（样本）
        let sample = var_axis(&a, 1, 1).unwrap();
        assert!(crate::error::approx_eq(sample.data()[0], 1.0));
        // 样本数不足时该位置为 NaN，不静默置 0
        assert!(var_axis(&a, 1, 3).unwrap().data()[0].is_nan());
        assert!(ptp_axis(&a, 2).is_err());
    }
}
