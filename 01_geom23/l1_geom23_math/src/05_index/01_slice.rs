//! 索引与切片（大模块 5）：沿单轴的切片、反向切片与花式取值。
//!
//! 口径：切片产出新数组（拷贝），负下标不做 Python 式回绕——家族里索引统一 `usize`，
//! 需要看尾部就写 `Slice::tail(n)`。这样越界在调用点就暴露，而不是悄悄回绕。
//!
//! 反向（对应 NumPy 的负步长 `a[::-1]` / `a[5:1:-1]`）不在下标上做回绕，而是给切片加
//! 一个方向位 `reverse`：先按 `start..stop`、`step` 取出升序下标，再整体倒序输出。
//! `Array::slice_view` 的零拷贝视图同样支持（步长取负，见 [`crate::array::StridedView`]）。

use crate::array::Array;
use crate::error::{MathError, MathResult};
use crate::shape::unravel_index;

/// 沿某一轴的切片描述：`start..stop`，步长 `step`，可选反向 `reverse`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    /// 起点（含）。
    pub start: usize,
    /// 终点（不含）；`None` 表示到该轴末尾。
    pub stop: Option<usize>,
    /// 步长，必须 ≥ 1。
    pub step: usize,
    /// 是否倒序输出（先按升序取 `start..stop` 再整体倒序；等价 NumPy 负步长）。
    pub reverse: bool,
}

impl Slice {
    /// 全选（正向）。
    pub const fn all() -> Self {
        Self {
            start: 0,
            stop: None,
            step: 1,
            reverse: false,
        }
    }

    /// 半开区间 `start..stop`，步长 1。
    pub const fn new(start: usize, stop: usize) -> Self {
        Self {
            start,
            stop: Some(stop),
            step: 1,
            reverse: false,
        }
    }

    /// 带步长。
    pub const fn stepped(start: usize, stop: Option<usize>, step: usize) -> Self {
        Self {
            start,
            stop,
            step,
            reverse: false,
        }
    }

    /// 末尾 `count` 个元素（需要该轴长度，不做负下标回绕）。
    pub const fn tail(axis_len: usize, count: usize) -> Self {
        Self {
            start: axis_len.saturating_sub(count),
            stop: None,
            step: 1,
            reverse: false,
        }
    }

    /// 全选后倒序（等价 NumPy `a[::-1]`）。
    pub const fn rev_all() -> Self {
        Self {
            start: 0,
            stop: None,
            step: 1,
            reverse: true,
        }
    }

    /// 区间 `start..stop` 倒序（等价 NumPy `a[start:stop:-1]` 的「先取区间再反转」语义）。
    pub const fn rev_range(start: usize, stop: usize) -> Self {
        Self {
            start,
            stop: Some(stop),
            step: 1,
            reverse: true,
        }
    }

    /// 带步长的倒序。
    pub const fn stepped_rev(start: usize, stop: Option<usize>, step: usize) -> Self {
        Self {
            start,
            stop,
            step,
            reverse: true,
        }
    }

    /// 把已有切片翻成反向（方向位取反；下标越界判定完全不变）。
    pub const fn reversed(self) -> Self {
        Self {
            start: self.start,
            stop: self.stop,
            step: self.step,
            reverse: !self.reverse,
        }
    }

    /// 解析成具体下标列表；越界或步长为 0 报错。
    ///
    /// `reverse` 为真时输出是正向取值的倒序。
    pub fn indices(&self, axis_len: usize) -> MathResult<Vec<usize>> {
        if self.step == 0 {
            return Err(MathError::Unsupported("切片步长必须 ≥ 1"));
        }
        let stop = self.stop.unwrap_or(axis_len);
        if self.start > stop || stop > axis_len {
            return Err(MathError::IndexOutOfBounds {
                index: stop.max(self.start),
                len: axis_len,
            });
        }
        let mut out = Vec::new();
        let mut cursor = self.start;
        while cursor < stop {
            out.push(cursor);
            cursor += self.step;
        }
        if self.reverse {
            out.reverse();
        }
        Ok(out)
    }

    /// 解析后的长度。
    pub fn len(&self, axis_len: usize) -> MathResult<usize> {
        Ok(self.indices(axis_len)?.len())
    }

    /// 是否为空切片。
    pub fn is_empty(&self, axis_len: usize) -> MathResult<bool> {
        Ok(self.len(axis_len)? == 0)
    }
}

/// 沿 `axis` 取切片（`slice.reverse` 为真时输出倒序）。
pub fn slice_axis(array: &Array, axis: usize, slice: &Slice) -> MathResult<Array> {
    let axis_len = *array.shape().get(axis).ok_or(MathError::AxisOutOfBounds {
        axis,
        ndim: array.ndim(),
    })?;
    let picked = slice.indices(axis_len)?;
    take_axis(array, axis, &picked)
}

/// 沿 `axis` 按下标列表取值（花式索引）。
pub fn take_axis(array: &Array, axis: usize, picked: &[usize]) -> MathResult<Array> {
    let ndim = array.ndim();
    let shape = array.shape();
    if axis >= ndim {
        return Err(MathError::AxisOutOfBounds { axis, ndim });
    }
    for &index in picked {
        if index >= shape[axis] {
            return Err(MathError::IndexOutOfBounds {
                index,
                len: shape[axis],
            });
        }
    }
    let outer: usize = shape[..axis].iter().copied().product();
    let inner: usize = shape[axis + 1..].iter().copied().product();
    let axis_len = shape[axis];
    let mut data = Vec::with_capacity(outer * picked.len() * inner);
    for block in 0..outer {
        let base = block * axis_len * inner;
        for &index in picked {
            let start = base + index * inner;
            data.extend_from_slice(&array.data()[start..start + inner]);
        }
    }
    let mut out_shape = shape.to_vec();
    out_shape[axis] = picked.len();
    Array::from_vec(out_shape, data)
}

/// 取单个多维下标处的标量（等价 NumPy `a[i, j, k]`）。
pub fn at(array: &Array, index: &[usize]) -> MathResult<f64> {
    array.get(index).ok_or_else(|| MathError::IndexOutOfBounds {
        index: index.iter().copied().max().unwrap_or(0),
        len: array.len(),
    })
}

/// 按行主序线性下标取标量。
pub fn at_flat(array: &Array, linear: usize) -> MathResult<f64> {
    array
        .data()
        .get(linear)
        .copied()
        .ok_or(MathError::IndexOutOfBounds {
            index: linear,
            len: array.len(),
        })
}

/// 线性下标 → 多维下标（对外暴露，画布命中检测会用到）。
pub fn index_of_flat(array: &Array, linear: usize) -> Vec<usize> {
    unravel_index(linear, array.shape())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_resolves_and_gathers() {
        let a = Array::vector(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let s = slice_axis(&a, 0, &Slice::new(1, 4)).unwrap();
        assert_eq!(s.data(), &[1.0, 2.0, 3.0]);
        let stepped = slice_axis(&a, 0, &Slice::stepped(0, None, 2)).unwrap();
        assert_eq!(stepped.data(), &[0.0, 2.0, 4.0]);
        assert!(Slice::new(3, 9).indices(6).is_err());
        assert!(Slice::stepped(0, Some(6), 0).indices(6).is_err());
    }

    #[test]
    fn reversed_slices_mirror_numpy_negative_steps() {
        let a = Array::vector(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        // a[::-1]
        assert_eq!(
            slice_axis(&a, 0, &Slice::rev_all()).unwrap().data(),
            &[5.0, 4.0, 3.0, 2.0, 1.0, 0.0]
        );
        // a[1:6:2][::-1] → 正向 [1, 3, 5] 倒序 [5, 3, 1]
        let rev_step = Slice::stepped(1, Some(6), 2).reversed();
        assert_eq!(
            slice_axis(&a, 0, &rev_step).unwrap().data(),
            &[5.0, 3.0, 1.0]
        );
        assert_eq!(Slice::stepped_rev(1, Some(6), 2), rev_step);
        // a[2:5][::-1] → [4, 3, 2]
        assert_eq!(
            slice_axis(&a, 0, &Slice::rev_range(2, 5)).unwrap().data(),
            &[4.0, 3.0, 2.0]
        );
        // 方向位取反两次回到正向。
        assert_eq!(Slice::all().reversed().reversed(), Slice::all());

        // 二维：只反向第 0 轴（行序倒过来，行内列序不动）。
        let m = Array::from_slice(&[3, 2], &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
        let flipped = slice_axis(&m, 0, &Slice::rev_all()).unwrap();
        assert_eq!(flipped.shape(), &[3, 2]);
        assert_eq!(flipped.data(), &[4.0, 5.0, 2.0, 3.0, 0.0, 1.0]);

        // 空区间反向仍是空切片，不越界不报错。
        assert_eq!(
            Slice::rev_range(2, 2).indices(6).unwrap(),
            Vec::<usize>::new()
        );
        assert!(Slice::rev_all().is_empty(0).unwrap());
    }

    #[test]
    fn take_axis_picks_rows() {
        let a = Array::from_slice(&[3, 2], &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
        let picked = take_axis(&a, 0, &[2, 0]).unwrap();
        assert_eq!(picked.data(), &[4.0, 5.0, 0.0, 1.0]);
    }
}
