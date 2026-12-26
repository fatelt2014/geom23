//! 数组本体（大模块 2）：稠密、行主序、f64 存储。
//!
//! 约定：
//! - 存储恒为 `f64`，与 `00_doc/00_契约.md` §2.2 一致；
//! - 下标按 `index[i] < shape[i]` 校验，越界返回 `Option` / `Result`，不 panic；
//! - 切片、reshape 等对外函数先产出连续数组（拷贝语义），跨步视图后续按需再加。

use crate::error::{MathError, MathResult};

/// 行主序布局（C order）：最后一维步长为 1，逐维乘以前一维长度。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    shape: Vec<usize>,
    strides: Vec<usize>,
    offset: usize,
}

impl Layout {
    /// 按形状构造连续布局。
    pub fn contiguous(shape: &[usize]) -> Self {
        Self::from_shape(shape.to_vec())
    }

    /// 接管已有形状向量构造连续布局（少一次 `shape` 拷贝分配）。
    fn from_shape(shape: Vec<usize>) -> Self {
        let mut strides = vec![0usize; shape.len()];
        let mut acc = 1usize;
        for axis in (0..shape.len()).rev() {
            strides[axis] = acc;
            acc *= shape[axis].max(1);
        }
        Self {
            shape,
            strides,
            offset: 0,
        }
    }

    /// 形状。
    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    /// 各维步长（元素个数，不是字节）。
    pub fn strides(&self) -> &[usize] {
        &self.strides
    }

    /// 起始偏移（元素个数）。
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// 维数。
    pub fn ndim(&self) -> usize {
        self.shape.len()
    }

    /// 元素总数。
    pub fn numel(&self) -> usize {
        self.shape.iter().copied().product()
    }

    /// 是否连续（步长等于连续布局；不新建临时 `Layout`，热路径零分配）。
    pub fn is_contiguous(&self) -> bool {
        let mut acc = 1usize;
        for axis in (0..self.shape.len()).rev() {
            if self.strides[axis] != acc {
                return false;
            }
            acc *= self.shape[axis].max(1);
        }
        true
    }

    /// 多维下标 → 线性偏移。
    pub fn index_of(&self, index: &[usize]) -> MathResult<usize> {
        if index.len() != self.ndim() {
            return Err(MathError::ShapeMismatch {
                lhs: self.shape.clone(),
                rhs: index.to_vec(),
            });
        }
        let mut acc = self.offset;
        for (axis, &i) in index.iter().enumerate() {
            if i >= self.shape[axis] {
                return Err(MathError::IndexOutOfBounds {
                    index: i,
                    len: self.shape[axis],
                });
            }
            acc += i * self.strides[axis];
        }
        Ok(acc)
    }
}

/// 存储标量（小写 `Array` 会与 `Vec` 混淆，这里直接叫 `Scalar`）。
pub type Scalar = f64;

/// 连续数组：`data.len() == shape 之积`。
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    layout: Layout,
    data: Vec<f64>,
}

impl Array {
    /// 用形状与数据构造，元素数必须对得上。
    pub fn from_vec(shape: Vec<usize>, data: Vec<f64>) -> MathResult<Self> {
        let numel: usize = shape.iter().copied().product();
        if numel != data.len() {
            return Err(MathError::InvalidShape(shape));
        }
        Ok(Self {
            layout: Layout::from_shape(shape),
            data,
        })
    }

    /// 从切片拷贝构造。
    pub fn from_slice(shape: &[usize], data: &[f64]) -> MathResult<Self> {
        Self::from_vec(shape.to_vec(), data.to_vec())
    }

    /// 全零。
    pub fn zeros(shape: &[usize]) -> Self {
        let layout = Layout::contiguous(shape);
        Self {
            data: vec![0.0; layout.numel()],
            layout,
        }
    }

    /// 全 `value`。
    pub fn full(shape: &[usize], value: f64) -> Self {
        let layout = Layout::contiguous(shape);
        Self {
            data: vec![value; layout.numel()],
            layout,
        }
    }

    /// 0 维标量数组。
    pub fn scalar(value: f64) -> Self {
        Self::full(&[], value)
    }

    /// 一维数组。
    pub fn vector(values: Vec<f64>) -> Self {
        let len = values.len();
        Self {
            layout: Layout::contiguous(&[len]),
            data: values,
        }
    }

    /// 形状。
    pub fn shape(&self) -> &[usize] {
        self.layout.shape()
    }

    /// 维数。
    pub fn ndim(&self) -> usize {
        self.layout.ndim()
    }

    /// 元素总数。
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// 是否空数组。
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// 只读数据。
    pub fn data(&self) -> &[f64] {
        &self.data
    }

    /// 可写数据（形状不变时允许直接改）。
    pub fn data_mut(&mut self) -> &mut [f64] {
        &mut self.data
    }

    /// 取走底层数据。
    pub fn into_data(self) -> Vec<f64> {
        self.data
    }

    /// 布局。
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 读一个元素。
    pub fn get(&self, index: &[usize]) -> Option<f64> {
        let at = self.layout.index_of(index).ok()?;
        self.data.get(at).copied()
    }

    /// 写一个元素；下标非法返回 `false`。
    pub fn set(&mut self, index: &[usize], value: f64) -> bool {
        match self.layout.index_of(index) {
            Ok(at) => {
                self.data[at] = value;
                true
            }
            Err(_) => false,
        }
    }

    /// 借用为视图。
    pub fn view(&self) -> ArrayView<'_> {
        ArrayView {
            shape: self.layout.shape(),
            data: &self.data,
        }
    }

    /// 借用为跨步视图（连续数组的 strides 即行主序步长）。
    pub fn strided_view(&self) -> StridedView<'_> {
        StridedView {
            shape: self.layout.shape().to_vec(),
            strides: self
                .layout
                .strides()
                .iter()
                .map(|&stride| stride as isize)
                .collect(),
            offset: 0,
            data: &self.data,
        }
    }

    /// 沿单轴切片的**零拷贝**视图：步长按 `slice.step` 放大，偏移按起点推进。
    ///
    /// 这是 `slice::slice_axis`（拷贝语义）的视图版；需要共享底层数据时用它。
    /// `slice.reverse` 为真时步长取负、偏移落到最后一个取到的元素，于是同一个视图也能
    /// 表达 NumPy 的 `a[::-1]` 而无需拷贝。
    pub fn slice_view(
        &self,
        axis: usize,
        slice: &crate::slice::Slice,
    ) -> MathResult<StridedView<'_>> {
        let ndim = self.ndim();
        if axis >= ndim {
            return Err(MathError::AxisOutOfBounds { axis, ndim });
        }
        let axis_len = self.layout.shape()[axis];
        let picked = slice.indices(axis_len)?;
        let elem_stride = self.layout.strides()[axis] as isize;
        let mut shape = self.layout.shape().to_vec();
        let mut strides: Vec<isize> = self
            .layout
            .strides()
            .iter()
            .map(|&stride| stride as isize)
            .collect();
        shape[axis] = picked.len();
        let signed_step = elem_stride * slice.step as isize;
        strides[axis] = if slice.reverse {
            -signed_step
        } else {
            signed_step
        };
        // 正向视图从第一个取到的下标起步；反向视图从最后一个（即倒序后的首元素）起步。
        let first = picked.first().copied().unwrap_or(0);
        let offset = self.layout.offset() + first * self.layout.strides()[axis];
        Ok(StridedView {
            shape,
            strides,
            offset,
            data: &self.data,
        })
    }
}

/// 跨步只读视图：形状 + 步长 + 偏移 + 底层数据，不拥有数据。
///
/// 与 NumPy 的 `ndarray` 视图同语义：`get` 按 `offset + Σ index[i] * strides[i]` 定位，
/// 步长是**有符号**的（反向切片即负步长），因此切片、转置、逆向都能零拷贝表达。
#[derive(Clone, Debug)]
pub struct StridedView<'a> {
    shape: Vec<usize>,
    strides: Vec<isize>,
    offset: usize,
    data: &'a [f64],
}

impl<'a> StridedView<'a> {
    /// 显式构造（调用方保证按有符号步长算出的每个位置都落在 `data` 内）。
    pub fn new(shape: Vec<usize>, strides: Vec<isize>, offset: usize, data: &'a [f64]) -> Self {
        Self {
            shape,
            strides,
            offset,
            data,
        }
    }

    /// 形状。
    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    /// 步长（有符号：负数表示该轴逐元素向前走）。
    pub fn strides(&self) -> &[isize] {
        &self.strides
    }

    /// 起始偏移（指向视图 `[0, 0, …]` 处那个元素）。
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// 元素总数。
    pub fn len(&self) -> usize {
        self.shape.iter().copied().product()
    }

    /// 是否空视图。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 是否连续（正步长且与行主序连续布局一致；反向视图不算连续）。
    pub fn is_contiguous(&self) -> bool {
        let contiguous = Layout::contiguous(&self.shape);
        self.strides.len() == contiguous.strides().len()
            && self
                .strides
                .iter()
                .zip(contiguous.strides())
                .all(|(&got, &want)| got == want as isize)
    }

    /// 读一个元素。
    pub fn get(&self, index: &[usize]) -> Option<f64> {
        if index.len() != self.shape.len() {
            return None;
        }
        let mut at = self.offset as isize;
        for (axis, &i) in index.iter().enumerate() {
            if i >= self.shape[axis] {
                return None;
            }
            at += i as isize * self.strides[axis];
        }
        if at < 0 {
            return None;
        }
        self.data.get(at as usize).copied()
    }

    /// 逐下标聚集为独立连续数组。
    pub fn to_owned_array(&self) -> Array {
        let numel = self.len();
        let mut data = Vec::with_capacity(numel);
        for linear in 0..numel {
            let index = crate::shape::unravel_index(linear, &self.shape);
            data.push(self.get(&index).unwrap_or(0.0));
        }
        Array {
            layout: Layout::contiguous(&self.shape),
            data,
        }
    }

    /// 按行主序把视图元素逐个追加到 `out`（连续时可整段拷贝）。
    pub fn copy_into(&self, out: &mut Vec<f64>) {
        if self.is_contiguous() {
            let end = self.offset + self.len();
            if let Some(slice) = self.data.get(self.offset..end) {
                out.extend_from_slice(slice);
                return;
            }
        }
        let mut array = self.to_owned_array();
        out.append(&mut array.data);
    }
}

/// 只读数组视图（连续，行主序）。
#[derive(Clone, Copy, Debug)]
pub struct ArrayView<'a> {
    shape: &'a [usize],
    data: &'a [f64],
}

impl<'a> ArrayView<'a> {
    /// 由形状与数据直接构造，调用方保证二者自洽（内部只用于已校验的数组）。
    pub fn new(shape: &'a [usize], data: &'a [f64]) -> Self {
        Self { shape, data }
    }

    /// 形状。
    pub fn shape(&self) -> &'a [usize] {
        self.shape
    }

    /// 数据。
    pub fn data(&self) -> &'a [f64] {
        self.data
    }

    /// 读一个元素。
    pub fn get(&self, index: &[usize]) -> Option<f64> {
        let layout = Layout::contiguous(self.shape);
        let at = layout.index_of(index).ok()?;
        self.data.get(at).copied()
    }

    /// 拷贝成独立数组。
    pub fn to_owned_array(&self) -> Array {
        Array {
            layout: Layout::contiguous(self.shape),
            data: self.data.to_vec(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_row_major() {
        let layout = Layout::contiguous(&[2, 3, 4]);
        assert_eq!(layout.strides(), &[12, 4, 1]);
        assert_eq!(layout.index_of(&[1, 2, 3]).unwrap(), 12 + 8 + 3);
        assert!(layout.index_of(&[2, 0, 0]).is_err());
    }

    #[test]
    fn strided_view_slices_without_copy() {
        let a = Array::vector(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let view = a
            .slice_view(0, &crate::slice::Slice::stepped(1, None, 2))
            .unwrap();
        assert_eq!(view.shape(), &[3]);
        assert_eq!(view.offset(), 1);
        assert_eq!(view.strides(), &[2]);
        assert_eq!(view.to_owned_array().data(), &[1.0, 3.0, 5.0]);
        assert!(!view.is_contiguous());

        let owned = a.slice_view(0, &crate::slice::Slice::all()).unwrap();
        assert!(owned.is_contiguous());
        let mut buf = Vec::new();
        owned.copy_into(&mut buf);
        assert_eq!(buf, a.data());
    }

    #[test]
    fn strided_view_slices_backwards_with_negative_strides() {
        let a = Array::vector(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        // a[::-1] 的零拷贝视图：偏移落在最后一个元素，步长 −1，逐个下标读出倒序值。
        let view = a.slice_view(0, &crate::slice::Slice::rev_all()).unwrap();
        assert_eq!(view.shape(), &[6]);
        assert_eq!(view.strides(), &[-1]);
        assert_eq!(view.offset(), 5);
        assert!(!view.is_contiguous());
        assert_eq!(view.get(&[0]), Some(5.0));
        assert_eq!(view.get(&[5]), Some(0.0));
        assert_eq!(view.get(&[6]), None);
        assert_eq!(
            view.to_owned_array().data(),
            &[5.0, 4.0, 3.0, 2.0, 1.0, 0.0]
        );

        // a[1:6:2][::-1] → [5, 3, 1]：偏移 5、步长 −2。
        let stepped = a
            .slice_view(0, &crate::slice::Slice::stepped(1, Some(6), 2).reversed())
            .unwrap();
        assert_eq!(stepped.shape(), &[3]);
        assert_eq!(stepped.strides(), &[-2]);
        assert_eq!(stepped.to_owned_array().data(), &[5.0, 3.0, 1.0]);

        // 二维：反向行序（第 0 轴步长 −2），列内仍连续。
        let m = Array::from_slice(&[3, 2], &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
        let rows = m.slice_view(0, &crate::slice::Slice::rev_all()).unwrap();
        assert_eq!(rows.strides(), &[-2, 1]);
        assert_eq!(rows.offset(), 4);
        assert_eq!(
            rows.to_owned_array().data(),
            &[4.0, 5.0, 2.0, 3.0, 0.0, 1.0]
        );

        // 空区间反向视图：没有元素，get 恒 None，不会越界。
        let empty = a
            .slice_view(0, &crate::slice::Slice::rev_range(2, 2))
            .unwrap();
        assert_eq!(empty.len(), 0);
        assert_eq!(empty.get(&[0]), None);
    }

    #[test]
    fn array_rejects_bad_len_and_round_trips() {
        assert!(Array::from_vec(vec![2, 2], vec![1.0; 3]).is_err());
        let mut a = Array::zeros(&[2, 2]);
        assert!(a.set(&[1, 1], 7.0));
        assert_eq!(a.get(&[1, 1]), Some(7.0));
        assert_eq!(a.get(&[2, 0]), None);
        assert_eq!(a.view().to_owned_array(), a);
    }
}
