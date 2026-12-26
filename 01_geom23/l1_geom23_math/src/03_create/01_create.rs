//! 数组构造（大模块 3）：零/一/常量/单位阵/等差与等分序列。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// 全零。
pub fn zeros(shape: &[usize]) -> Array {
    Array::zeros(shape)
}

/// 全一。
pub fn ones(shape: &[usize]) -> Array {
    Array::full(shape, 1.0)
}

/// 全 `value`。
pub fn full(shape: &[usize], value: f64) -> Array {
    Array::full(shape, value)
}

/// 单位阵，形状 `[n, n]`。
pub fn eye(n: usize) -> Array {
    let mut out = Array::zeros(&[n, n]);
    for i in 0..n {
        out.set(&[i, i], 1.0);
    }
    out
}

/// 对角线矩阵，形状 `[n, n]`。
pub fn diag(values: &[f64]) -> Array {
    let n = values.len();
    let mut out = Array::zeros(&[n, n]);
    for (i, &v) in values.iter().enumerate() {
        out.set(&[i, i], v);
    }
    out
}

/// 按行主序铺数据；元素数不足或超出都报错。
pub fn from_slice(shape: &[usize], data: &[f64]) -> MathResult<Array> {
    Array::from_slice(shape, data)
}

/// 与 `like` 同形状、全 `value`。
pub fn full_like(like: &Array, value: f64) -> Array {
    Array::full(like.shape(), value)
}

/// 与 `like` 同形状的全零。
pub fn zeros_like(like: &Array) -> Array {
    Array::zeros(like.shape())
}

/// 等差序列（半开区间 `[start, stop)`），等价 NumPy `arange`。
///
/// `step` 为 0 返回 [`MathError::InvalidStep`]；方向不匹配返回空数组而不是报错，
/// 与 NumPy 行为一致（调用方若需要严格报错自行判空）。
pub fn arange(start: f64, stop: f64, step: f64) -> MathResult<Array> {
    if step == 0.0 || !step.is_finite() {
        return Err(MathError::InvalidStep(step));
    }
    let span = (stop - start) / step;
    let count = if span <= 0.0 { 0 } else { span.ceil() as usize };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(start + (i as f64) * step);
    }
    Ok(Array::vector(out))
}

/// 等分序列，闭区间 `[start, stop]`，含 `num` 个点。
pub fn linspace(start: f64, stop: f64, num: usize) -> MathResult<Array> {
    if num == 0 {
        return Ok(Array::vector(Vec::new()));
    }
    if num == 1 {
        return Ok(Array::vector(vec![start]));
    }
    let step = (stop - start) / ((num - 1) as f64);
    let mut out = Vec::with_capacity(num);
    for i in 0..num {
        out.push(start + (i as f64) * step);
    }
    // 末点用 stop 覆盖，避免累积误差（NumPy 同样钉住端点）。
    out[num - 1] = stop;
    Ok(Array::vector(out))
}

/// 等比序列，闭区间 `[start, stop]`；端点必须同号且非 0。
pub fn geomspace(start: f64, stop: f64, num: usize) -> MathResult<Array> {
    if start == 0.0 || stop == 0.0 || start.signum() != stop.signum() {
        return Err(MathError::Unsupported("geomspace 端点必须同号且非 0"));
    }
    let logs = linspace(start.ln(), stop.ln(), num)?;
    Ok(Array::vector(logs.data().iter().map(|v| v.exp()).collect()))
}

/// 与 `like` 同形状的全一。
pub fn ones_like(like: &Array) -> Array {
    Array::full(like.shape(), 1.0)
}

/// 逐下标构造函数：`f` 收到多维下标，返回该位置的值。
pub fn from_fn<F>(shape: &[usize], mut f: F) -> Array
where
    F: FnMut(&[usize]) -> f64,
{
    let numel: usize = shape.iter().copied().product();
    let mut data = Vec::with_capacity(numel);
    for linear in 0..numel {
        let index = crate::shape::unravel_index(linear, shape);
        data.push(f(&index));
    }
    Array::from_vec(shape.to_vec(), data).unwrap_or_else(|_| Array::zeros(shape))
}

/// 二维网格（等价 NumPy `meshgrid(x, y, indexing='xy')`）：返回 `(X, Y)`，形状均为 `[y.len(), x.len()]`。
pub fn meshgrid(x: &[f64], y: &[f64]) -> (Array, Array) {
    let shape = [y.len(), x.len()];
    let grid_x = from_fn(&shape, |index| x[index[1]]);
    let grid_y = from_fn(&shape, |index| y[index[0]]);
    (grid_x, grid_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arange_and_linspace_match_numpy() {
        let a = arange(0.0, 1.0, 0.25).unwrap();
        assert_eq!(a.data(), &[0.0, 0.25, 0.5, 0.75]);
        let l = linspace(0.0, 1.0, 3).unwrap();
        assert_eq!(l.data(), &[0.0, 0.5, 1.0]);
        assert!(arange(0.0, 1.0, 0.0).is_err());
    }

    #[test]
    fn eye_and_diag() {
        assert_eq!(eye(2).data(), &[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(diag(&[2.0, 3.0]).data(), &[2.0, 0.0, 0.0, 3.0]);
    }

    #[test]
    fn from_fn_and_meshgrid() {
        let grid = from_fn(&[2, 2], |index| (index[0] * 2 + index[1]) as f64);
        assert_eq!(grid.data(), &[0.0, 1.0, 2.0, 3.0]);

        let (gx, gy) = meshgrid(&[0.0, 10.0], &[0.0, 1.0]);
        assert_eq!(gx.shape(), &[2, 2]);
        assert_eq!(gx.data(), &[0.0, 10.0, 0.0, 10.0]);
        assert_eq!(gy.data(), &[0.0, 0.0, 1.0, 1.0]);
    }
}
