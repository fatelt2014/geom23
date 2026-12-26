# l1_geom23_math API

模块 41 个 / 函数 618 个 / 类型 37 个 / 常量 10 个 / 再导出 2 个；✅️完成 667 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_math`](#l1_geom23_math) | 1 | 1 | 0 | 0 | 0 | 0 | 1 |
| [`l1_geom23_math::error`](#l1_geom23_matherror) | 5 | 5 | 0 | 2 | 2 | 1 | 0 |
| [`l1_geom23_math::dtype`](#l1_geom23_mathdtype) | 15 | 15 | 0 | 1 | 13 | 1 | 0 |
| [`l1_geom23_math::array`](#l1_geom23_matharray) | 47 | 47 | 0 | 5 | 42 | 0 | 0 |
| [`l1_geom23_math::create`](#l1_geom23_mathcreate) | 14 | 14 | 0 | 0 | 14 | 0 | 0 |
| [`l1_geom23_math::shape`](#l1_geom23_mathshape) | 13 | 13 | 0 | 0 | 13 | 0 | 0 |
| [`l1_geom23_math::broadcast`](#l1_geom23_mathbroadcast) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_math::join`](#l1_geom23_mathjoin) | 12 | 12 | 0 | 0 | 12 | 0 | 0 |
| [`l1_geom23_math::slice`](#l1_geom23_mathslice) | 17 | 17 | 0 | 1 | 16 | 0 | 0 |
| [`l1_geom23_math::mask`](#l1_geom23_mathmask) | 8 | 8 | 0 | 0 | 8 | 0 | 0 |
| [`l1_geom23_math::ufunc`](#l1_geom23_mathufunc) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`l1_geom23_math::arith`](#l1_geom23_matharith) | 16 | 16 | 0 | 0 | 16 | 0 | 0 |
| [`l1_geom23_math::elemwise`](#l1_geom23_mathelemwise) | 10 | 10 | 0 | 0 | 10 | 0 | 0 |
| [`l1_geom23_math::trig`](#l1_geom23_mathtrig) | 15 | 15 | 0 | 0 | 15 | 0 | 0 |
| [`l1_geom23_math::explog`](#l1_geom23_mathexplog) | 13 | 13 | 0 | 0 | 13 | 0 | 0 |
| [`l1_geom23_math::special`](#l1_geom23_mathspecial) | 10 | 10 | 0 | 0 | 10 | 0 | 0 |
| [`l1_geom23_math::logic`](#l1_geom23_mathlogic) | 21 | 21 | 0 | 0 | 21 | 0 | 0 |
| [`l1_geom23_math::bits`](#l1_geom23_mathbits) | 11 | 11 | 0 | 0 | 11 | 0 | 0 |
| [`l1_geom23_math::reduce`](#l1_geom23_mathreduce) | 23 | 23 | 0 | 0 | 23 | 0 | 0 |
| [`l1_geom23_math::stats`](#l1_geom23_mathstats) | 15 | 15 | 0 | 1 | 14 | 0 | 0 |
| [`l1_geom23_math::mat`](#l1_geom23_mathmat) | 56 | 56 | 0 | 4 | 51 | 1 | 0 |
| [`l1_geom23_math::decompose`](#l1_geom23_mathdecompose) | 12 | 12 | 0 | 0 | 12 | 0 | 0 |
| [`l1_geom23_math::vec2`](#l1_geom23_mathvec2) | 19 | 19 | 0 | 0 | 19 | 0 | 0 |
| [`l1_geom23_math::affine2d`](#l1_geom23_mathaffine2d) | 4 | 4 | 0 | 0 | 4 | 0 | 0 |
| [`l1_geom23_math::rng`](#l1_geom23_mathrng) | 18 | 18 | 0 | 2 | 16 | 0 | 0 |
| [`l1_geom23_math::noise`](#l1_geom23_mathnoise) | 6 | 6 | 0 | 0 | 6 | 0 | 0 |
| [`l1_geom23_math::sort`](#l1_geom23_mathsort) | 9 | 9 | 0 | 0 | 9 | 0 | 0 |
| [`l1_geom23_math::set`](#l1_geom23_mathset) | 8 | 8 | 0 | 0 | 8 | 0 | 0 |
| [`l1_geom23_math::transform`](#l1_geom23_mathtransform) | 16 | 16 | 0 | 1 | 14 | 0 | 1 |
| [`l1_geom23_math::quat3`](#l1_geom23_mathquat3) | 18 | 18 | 0 | 0 | 18 | 0 | 0 |
| [`l1_geom23_math::projection`](#l1_geom23_mathprojection) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_math::bbox`](#l1_geom23_mathbbox) | 15 | 15 | 0 | 0 | 15 | 0 | 0 |
| [`l1_geom23_math::curve`](#l1_geom23_mathcurve) | 29 | 29 | 0 | 1 | 28 | 0 | 0 |
| [`l1_geom23_math::bvh`](#l1_geom23_mathbvh) | 89 | 89 | 0 | 14 | 72 | 3 | 0 |
| [`l1_geom23_math::complex`](#l1_geom23_mathcomplex) | 28 | 28 | 0 | 1 | 24 | 3 | 0 |
| [`l1_geom23_math::fft`](#l1_geom23_mathfft) | 11 | 11 | 0 | 0 | 11 | 0 | 0 |
| [`l1_geom23_math::polynomial`](#l1_geom23_mathpolynomial) | 12 | 12 | 0 | 0 | 12 | 0 | 0 |
| [`l1_geom23_math::npy`](#l1_geom23_mathnpy) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_math::transfer`](#l1_geom23_mathtransfer) | 6 | 6 | 0 | 0 | 6 | 0 | 0 |
| [`l1_geom23_math::color`](#l1_geom23_mathcolor) | 11 | 11 | 0 | 1 | 10 | 0 | 0 |
| [`l1_geom23_math::render_f32`](#l1_geom23_mathrender_f32) | 12 | 12 | 0 | 0 | 11 | 1 | 0 |

## `l1_geom23_math`

文件：`src/lib.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::base;
```
✅️完成 · 通用量（点/向量/四元数/颜色/包围盒）的真值来源：直接转出契约层的 `base`。  用 `geom23_math::base::Quat` 与用 `geom23_contracts::base::Quat` 是同一个类型。

## `l1_geom23_math::error`

文件：`src/00_base/01_error.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 2 / 常量 1 / 再导出 0）

```rust
enum MathError
```
成员：`ShapeMismatch`, `AxisOutOfBounds`, `IndexOutOfBounds`, `InvalidShape`, `InvalidStep`, `Singular`, `NotPositiveDefinite`, `NotFinite`, `Unsupported`
✅️完成 · 数学运算可能出现的失败。  只保留调用方真的会分支处理的几档；细分原因放在 `Display` 文案里。

```rust
type MathResult<T> = core::result::Result<T, MathError>
```
✅️完成 · 数学库统一返回类型。  名字不叫 `Result`：`Result` 这一名词的真值在 `geom23_contracts::error`（§10-12 一个名词一处定义），本库再 `pub` 一个同名别名会让调用方两处 `use` 就歧义。 本库函数签名一律写 `MathResult<T>`，crate 内不再另起简写。

```rust
const EPS: f64 = 1e-12
```
✅️完成 · 浮点比较的默认容差（§2.2：交换用 f64）。

```rust
approx_eq(lhs: f64, rhs: f64) -> bool
```
✅️完成 · 按默认容差比较两个浮点数。

```rust
approx_eq_eps(lhs: f64, rhs: f64, eps: f64) -> bool
```
✅️完成 · 按给定容差比较两个浮点数；NaN 恒不相等。

## `l1_geom23_math::dtype`

文件：`src/01_dtype/01_dtype.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 13 / 常量 1 / 再导出 0）

```rust
enum DType
```
成员：`F64`, `F32`, `I64`, `I32`, `U32`, `U8`, `Bool`
✅️完成 · 标量类型标签。

```rust
const ALL: [Self; 7] = [ Self::F64, Self::F32, Self::I64, Self::I32, Self::U32, Self::U8, Self::Bool, ]
```
✅️完成 · 全部类型，按"宽度 + 有符号性"排列。

```rust
DType::size_of(self) -> usize
```
✅️完成 · 单元素字节数。

```rust
DType::alignment(self) -> usize
```
✅️完成 · 推荐对齐字节数（SIMD 后端按它切块）。

```rust
DType::is_float(self) -> bool
```
✅️完成 · 是否浮点。

```rust
DType::is_integer(self) -> bool
```
✅️完成 · 是否整数（含无符号）。

```rust
DType::is_bool(self) -> bool
```
✅️完成 · 是否布尔。

```rust
DType::name(self) -> &'static str
```
✅️完成 · 小写名字，与 NumPy 的 `dtype.name` 对齐。

```rust
promote(lhs: DType, rhs: DType) -> DType
```
✅️完成 · 混合运算的结果类型，口径对齐 NumPy `promote_types`（在 7 种 dtype 的子集上逐格钉死）。  - 布尔是单位元：`Bool + X = X`； - 浮点恒胜过整数；`F32` 只有配 `Bool / U8` 时仍是 `F32`——`I32 / U32 / I64` 都超出 f32 的 24 位尾数可精确表示范围，按 NumPy 提升到 `F64`； - 整数同号取宽者，混号取能同时容纳两者的有符号宽度：`U32 + I32 → I64`（不是 `I32`）。

```rust
to_f32(values: &[f64]) -> Vec<f32>
```
✅️完成 · f64 → f32。

```rust
to_f64(values: &[f32]) -> Vec<f64>
```
✅️完成 · f32 → f64。

```rust
to_i64(values: &[f64]) -> MathResult<Vec<i64>>
```
✅️完成 · f64 → i64（四舍五入到最近整数）；NaN / 无穷返回 [`MathError::NotFinite`]。

```rust
to_u8_clamped(values: &[f64]) -> Vec<u8>
```
✅️完成 · f64 → u8（夹取 0..=255）。

```rust
to_bool(values: &[f64]) -> Vec<bool>
```
✅️完成 · f64 → bool（非零为真，NaN 为真）。

```rust
from_bool(values: &[bool]) -> Vec<f64>
```
✅️完成 · bool → f64（0.0 / 1.0），`ufunc` 与掩码运算的统一表示。

## `l1_geom23_math::array`

文件：`src/02_array/01_array.rs` · 共 47 条（✅️完成 47 / ❌️骨架 0；类型 5 / 函数 42 / 常量 0 / 再导出 0）

```rust
struct Layout
```
✅️完成 · 行主序布局（C order）：最后一维步长为 1，逐维乘以前一维长度。

```rust
Layout::contiguous(shape: &[usize]) -> Self
```
✅️完成 · 按形状构造连续布局。

```rust
Layout::shape(&self) -> &[usize]
```
✅️完成 · 形状。

```rust
Layout::strides(&self) -> &[usize]
```
✅️完成 · 各维步长（元素个数，不是字节）。

```rust
Layout::offset(&self) -> usize
```
✅️完成 · 起始偏移（元素个数）。

```rust
Layout::ndim(&self) -> usize
```
✅️完成 · 维数。

```rust
Layout::numel(&self) -> usize
```
✅️完成 · 元素总数。

```rust
Layout::is_contiguous(&self) -> bool
```
✅️完成 · 是否连续（步长等于连续布局；不新建临时 `Layout`，热路径零分配）。

```rust
Layout::index_of(&self, index: &[usize]) -> MathResult<usize>
```
✅️完成 · 多维下标 → 线性偏移。

```rust
type Scalar = f64
```
✅️完成 · 存储标量（小写 `Array` 会与 `Vec` 混淆，这里直接叫 `Scalar`）。

```rust
struct Array
```
✅️完成 · 连续数组：`data.len() == shape 之积`。

```rust
Array::from_vec(shape: Vec<usize>, data: Vec<f64>) -> MathResult<Self>
```
✅️完成 · 用形状与数据构造，元素数必须对得上。

```rust
Array::from_slice(shape: &[usize], data: &[f64]) -> MathResult<Self>
```
✅️完成 · 从切片拷贝构造。

```rust
Array::zeros(shape: &[usize]) -> Self
```
✅️完成 · 全零。

```rust
Array::full(shape: &[usize], value: f64) -> Self
```
✅️完成 · 全 `value`。

```rust
Array::scalar(value: f64) -> Self
```
✅️完成 · 0 维标量数组。

```rust
Array::vector(values: Vec<f64>) -> Self
```
✅️完成 · 一维数组。

```rust
Array::shape(&self) -> &[usize]
```
✅️完成 · 形状。

```rust
Array::ndim(&self) -> usize
```
✅️完成 · 维数。

```rust
Array::len(&self) -> usize
```
✅️完成 · 元素总数。

```rust
Array::is_empty(&self) -> bool
```
✅️完成 · 是否空数组。

```rust
Array::data(&self) -> &[f64]
```
✅️完成 · 只读数据。

```rust
Array::data_mut(&mut self) -> &mut [f64]
```
✅️完成 · 可写数据（形状不变时允许直接改）。

```rust
Array::into_data(self) -> Vec<f64>
```
✅️完成 · 取走底层数据。

```rust
Array::layout(&self) -> &Layout
```
✅️完成 · 布局。

```rust
Array::get(&self, index: &[usize]) -> Option<f64>
```
✅️完成 · 读一个元素。

```rust
Array::set(&mut self, index: &[usize], value: f64) -> bool
```
✅️完成 · 写一个元素；下标非法返回 `false`。

```rust
Array::view(&self) -> ArrayView<'_>
```
✅️完成 · 借用为视图。

```rust
Array::strided_view(&self) -> StridedView<'_>
```
✅️完成 · 借用为跨步视图（连续数组的 strides 即行主序步长）。

```rust
Array::slice_view( &self, axis: usize, slice: &crate::slice::Slice, ) -> MathResult<StridedView<'_>>
```
✅️完成 · 沿单轴切片的**零拷贝**视图：步长按 `slice.step` 放大，偏移按起点推进。  这是 `slice::slice_axis`（拷贝语义）的视图版；需要共享底层数据时用它。 `slice.reverse` 为真时步长取负、偏移落到最后一个取到的元素，于是同一个视图也能 表达 NumPy 的 `a[::-1]` 而无需拷贝。

```rust
struct StridedView<'a>
```
✅️完成 · 跨步只读视图：形状 + 步长 + 偏移 + 底层数据，不拥有数据。  与 NumPy 的 `ndarray` 视图同语义：`get` 按 `offset + Σ index[i] * strides[i]` 定位， 步长是**有符号**的（反向切片即负步长），因此切片、转置、逆向都能零拷贝表达。

```rust
StridedView::new(shape: Vec<usize>, strides: Vec<isize>, offset: usize, data: &'a [f64]) -> Self
```
✅️完成 · 显式构造（调用方保证按有符号步长算出的每个位置都落在 `data` 内）。

```rust
StridedView::shape(&self) -> &[usize]
```
✅️完成 · 形状。

```rust
StridedView::strides(&self) -> &[isize]
```
✅️完成 · 步长（有符号：负数表示该轴逐元素向前走）。

```rust
StridedView::offset(&self) -> usize
```
✅️完成 · 起始偏移（指向视图 `[0, 0, …]` 处那个元素）。

```rust
StridedView::len(&self) -> usize
```
✅️完成 · 元素总数。

```rust
StridedView::is_empty(&self) -> bool
```
✅️完成 · 是否空视图。

```rust
StridedView::is_contiguous(&self) -> bool
```
✅️完成 · 是否连续（正步长且与行主序连续布局一致；反向视图不算连续）。

```rust
StridedView::get(&self, index: &[usize]) -> Option<f64>
```
✅️完成 · 读一个元素。

```rust
StridedView::to_owned_array(&self) -> Array
```
✅️完成 · 逐下标聚集为独立连续数组。

```rust
StridedView::copy_into(&self, out: &mut Vec<f64>)
```
✅️完成 · 按行主序把视图元素逐个追加到 `out`（连续时可整段拷贝）。

```rust
struct ArrayView<'a>
```
✅️完成 · 只读数组视图（连续，行主序）。

```rust
ArrayView::new(shape: &'a [usize], data: &'a [f64]) -> Self
```
✅️完成 · 由形状与数据直接构造，调用方保证二者自洽（内部只用于已校验的数组）。

```rust
ArrayView::shape(&self) -> &'a [usize]
```
✅️完成 · 形状。

```rust
ArrayView::data(&self) -> &'a [f64]
```
✅️完成 · 数据。

```rust
ArrayView::get(&self, index: &[usize]) -> Option<f64>
```
✅️完成 · 读一个元素。

```rust
ArrayView::to_owned_array(&self) -> Array
```
✅️完成 · 拷贝成独立数组。

## `l1_geom23_math::create`

文件：`src/03_create/01_create.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 0 / 函数 14 / 常量 0 / 再导出 0）

```rust
zeros(shape: &[usize]) -> Array
```
✅️完成 · 全零。

```rust
ones(shape: &[usize]) -> Array
```
✅️完成 · 全一。

```rust
full(shape: &[usize], value: f64) -> Array
```
✅️完成 · 全 `value`。

```rust
eye(n: usize) -> Array
```
✅️完成 · 单位阵，形状 `[n, n]`。

```rust
diag(values: &[f64]) -> Array
```
✅️完成 · 对角线矩阵，形状 `[n, n]`。

```rust
from_slice(shape: &[usize], data: &[f64]) -> MathResult<Array>
```
✅️完成 · 按行主序铺数据；元素数不足或超出都报错。

```rust
full_like(like: &Array, value: f64) -> Array
```
✅️完成 · 与 `like` 同形状、全 `value`。

```rust
zeros_like(like: &Array) -> Array
```
✅️完成 · 与 `like` 同形状的全零。

```rust
arange(start: f64, stop: f64, step: f64) -> MathResult<Array>
```
✅️完成 · 等差序列（半开区间 `[start, stop)`），等价 NumPy `arange`。  `step` 为 0 返回 [`MathError::InvalidStep`]；方向不匹配返回空数组而不是报错， 与 NumPy 行为一致（调用方若需要严格报错自行判空）。

```rust
linspace(start: f64, stop: f64, num: usize) -> MathResult<Array>
```
✅️完成 · 等分序列，闭区间 `[start, stop]`，含 `num` 个点。

```rust
geomspace(start: f64, stop: f64, num: usize) -> MathResult<Array>
```
✅️完成 · 等比序列，闭区间 `[start, stop]`；端点必须同号且非 0。

```rust
ones_like(like: &Array) -> Array
```
✅️完成 · 与 `like` 同形状的全一。

```rust
from_fn<F>(shape: &[usize], mut f: F) -> Array where F: FnMut(&[usize]) -> f64,
```
✅️完成 · 逐下标构造函数：`f` 收到多维下标，返回该位置的值。

```rust
meshgrid(x: &[f64], y: &[f64]) -> (Array, Array)
```
✅️完成 · 二维网格（等价 NumPy `meshgrid(x, y, indexing='xy')`）：返回 `(X, Y)`，形状均为 `[y.len(), x.len()]`。

## `l1_geom23_math::shape`

文件：`src/04_shape/01_shape.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 0 / 函数 13 / 常量 0 / 再导出 0）

```rust
ravel_index(index: &[usize], shape: &[usize]) -> usize
```
✅️完成 · 多维下标 → 行主序线性下标；下标维数必须与形状一致。

```rust
unravel_index(linear: usize, shape: &[usize]) -> Vec<usize>
```
✅️完成 · 行主序线性下标 → 多维下标。

```rust
reshape(array: &Array, shape: &[usize]) -> MathResult<Array>
```
✅️完成 · 改形状，元素按行主序重排（等价 NumPy `reshape`，不看原始轴的语义）。

```rust
reshape_infer(array: &Array, dims: &[Option<usize>]) -> MathResult<Array>
```
✅️完成 · 用 `None` 表示"这一维自动推断"，其余维必须整除。  例：`reshape_infer(&a, &[Some(2), None])`。

```rust
transpose(array: &Array) -> Array
```
✅️完成 · 反转全部轴（等价 NumPy `transpose()` 不带 axes 参数）。

```rust
transpose_axes(array: &Array, axes: &[usize]) -> MathResult<Array>
```
✅️完成 · 按给定轴顺序重排。

```rust
flatten(array: &Array) -> Array
```
✅️完成 · 展平成一维（拷贝）。

```rust
squeeze(array: &Array) -> Array
```
✅️完成 · 去掉长度为 1 的维；全 1 形状退化为 0 维标量。

```rust
expand_dims(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 在 `axis` 处插入一个长度 1 的维；`axis` 允许等于 `ndim`（追加到末尾）。

```rust
swap_axes(array: &Array, first: usize, second: usize) -> MathResult<Array>
```
✅️完成 · 交换两个轴。

```rust
moveaxis(array: &Array, from: usize, to: usize) -> MathResult<Array>
```
✅️完成 · 把轴 `from` 移到位置 `to`（等价 NumPy `moveaxis`）。

```rust
flip(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 翻转元素顺序（等价 NumPy `flip`，返回新数组）。

```rust
roll(array: &Array, shift: isize, axis: usize) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 循环移位（等价 NumPy `roll`）：正 `shift` 往高下标方向滚，负值反向； `shift` 自动对轴长取模，越界不报错。

## `l1_geom23_math::broadcast`

文件：`src/04_shape/02_broadcast.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
broadcast_shapes(lhs: &[usize], rhs: &[usize]) -> MathResult<Vec<usize>>
```
✅️完成 · 计算两个形状广播后的形状。

```rust
broadcast_to(array: &Array, shape: &[usize]) -> MathResult<Array>
```
✅️完成 · 把数组扩张到目标形状（只允许在长度为 1 的维上重复）。

```rust
zip_broadcast<F>(lhs: &Array, rhs: &Array, mut op: F) -> MathResult<Array> where F: FnMut(f64, f64) -> f64,
```
✅️完成 · 二元逐元素驱动：先求广播形状，再按同一输出下标回读两侧元素。

## `l1_geom23_math::join`

文件：`src/04_shape/03_join.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 0 / 函数 12 / 常量 0 / 再导出 0）

```rust
concatenate(arrays: &[Array], axis: usize) -> MathResult<Array>
```
✅️完成 · 沿已有轴拼接，除 `axis` 外各维必须相等。

```rust
stack(arrays: &[Array], axis: usize) -> MathResult<Array>
```
✅️完成 · 沿新插入的轴堆叠，各数组形状必须完全一致。

```rust
split_sizes(array: &Array, axis: usize, sizes: &[usize]) -> MathResult<Vec<Array>>
```
✅️完成 · 按尺寸沿 `axis` 切分，尺寸之和必须等于该轴长度。

```rust
split(array: &Array, axis: usize, parts: usize) -> MathResult<Vec<Array>>
```
✅️完成 · 沿 `axis` 等分成 `parts` 份（必须整除）。

```rust
repeat(array: &Array, axis: usize, times: usize) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 每个元素重复 `times` 次。

```rust
tile(array: &Array, reps: &[usize]) -> MathResult<Array>
```
✅️完成 · 按 `reps` 逐维平铺（不足维按 1 补齐）。

```rust
vstack(arrays: &[Array]) -> MathResult<Array>
```
✅️完成 · 垂直堆叠（自动把一维升成行，等价 NumPy `vstack`）。

```rust
hstack(arrays: &[Array]) -> MathResult<Array>
```
✅️完成 · 水平堆叠：一维按轴 0 拼，其余按轴 1 拼（等价 NumPy `hstack`）。

```rust
column_stack(arrays: &[Array]) -> MathResult<Array>
```
✅️完成 · 按列堆叠（一维输入各成一列、二维输入按列接上，等价 NumPy `column_stack`）。

```rust
atleast_2d(array: &Array) -> MathResult<Array>
```
✅️完成 · 至少二维：一维变 `[1, n]`，零维变 `[1, 1]`。

```rust
atleast_1d(array: &Array) -> MathResult<Array>
```
✅️完成 · 至少一维：零维标量变 `[1]`，其余原样返回。

```rust
atleast_3d(array: &Array) -> MathResult<Array>
```
✅️完成 · 至少三维（等价 NumPy `atleast_3d`）：零维 → `[1, 1, 1]`， 一维 `n` → `[1, n, 1]`，二维 `m×n` → `[m, n, 1]`，其余原样。

## `l1_geom23_math::slice`

文件：`src/05_index/01_slice.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 1 / 函数 16 / 常量 0 / 再导出 0）

```rust
struct Slice
```
成员：`start`, `stop`, `step`, `reverse`
✅️完成 · 沿某一轴的切片描述：`start..stop`，步长 `step`，可选反向 `reverse`。

```rust
Slice::all() -> Self
```
✅️完成 · 全选（正向）。

```rust
Slice::new(start: usize, stop: usize) -> Self
```
✅️完成 · 半开区间 `start..stop`，步长 1。

```rust
Slice::stepped(start: usize, stop: Option<usize>, step: usize) -> Self
```
✅️完成 · 带步长。

```rust
Slice::tail(axis_len: usize, count: usize) -> Self
```
✅️完成 · 末尾 `count` 个元素（需要该轴长度，不做负下标回绕）。

```rust
Slice::rev_all() -> Self
```
✅️完成 · 全选后倒序（等价 NumPy `a[::-1]`）。

```rust
Slice::rev_range(start: usize, stop: usize) -> Self
```
✅️完成 · 区间 `start..stop` 倒序（等价 NumPy `a[start:stop:-1]` 的「先取区间再反转」语义）。

```rust
Slice::stepped_rev(start: usize, stop: Option<usize>, step: usize) -> Self
```
✅️完成 · 带步长的倒序。

```rust
Slice::reversed(self) -> Self
```
✅️完成 · 把已有切片翻成反向（方向位取反；下标越界判定完全不变）。

```rust
Slice::indices(&self, axis_len: usize) -> MathResult<Vec<usize>>
```
✅️完成 · 解析成具体下标列表；越界或步长为 0 报错。  `reverse` 为真时输出是正向取值的倒序。

```rust
Slice::len(&self, axis_len: usize) -> MathResult<usize>
```
✅️完成 · 解析后的长度。

```rust
Slice::is_empty(&self, axis_len: usize) -> MathResult<bool>
```
✅️完成 · 是否为空切片。

```rust
slice_axis(array: &Array, axis: usize, slice: &Slice) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 取切片（`slice.reverse` 为真时输出倒序）。

```rust
take_axis(array: &Array, axis: usize, picked: &[usize]) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 按下标列表取值（花式索引）。

```rust
at(array: &Array, index: &[usize]) -> MathResult<f64>
```
✅️完成 · 取单个多维下标处的标量（等价 NumPy `a[i, j, k]`）。

```rust
at_flat(array: &Array, linear: usize) -> MathResult<f64>
```
✅️完成 · 按行主序线性下标取标量。

```rust
index_of_flat(array: &Array, linear: usize) -> Vec<usize>
```
✅️完成 · 线性下标 → 多维下标（对外暴露，画布命中检测会用到）。

## `l1_geom23_math::mask`

文件：`src/05_index/02_mask.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 8 / 常量 0 / 再导出 0）

```rust
boolean_mask(array: &Array, mask: &[bool]) -> MathResult<Array>
```
✅️完成 · 按布尔掩码筛选，掩码长度必须等于元素总数。

```rust
where_select(cond: &[bool], when_true: &Array, when_false: &Array) -> MathResult<Array>
```
✅️完成 · 条件选择：`cond` 为真取 `when_true`，否则取 `when_false`；三者形状必须一致。

```rust
masked_assign(array: &mut Array, mask: &[bool], value: f64) -> MathResult<()>
```
✅️完成 · 把掩码位置上写成 `value`（掩码按展平长度对齐）。

```rust
nonzero_flat(array: &Array) -> Vec<usize>
```
✅️完成 · 非零元素的行主序线性下标。

```rust
nonzero(array: &Array) -> Vec<Vec<usize>>
```
✅️完成 · 非零元素的多维下标（等价 NumPy `nonzero` 的转置形式）。

```rust
take_flat(array: &Array, picked: &[usize]) -> MathResult<Array>
```
✅️完成 · 取若干线性下标组成一维数组。

```rust
compress(array: &Array, mask: &[bool], axis: usize) -> MathResult<Array>
```
✅️完成 · 沿 `axis` 按掩码挑元素（等价 NumPy `compress`）。

```rust
select_multi(conditions: &[&[bool]], choices: &[f64], default: f64) -> MathResult<Vec<f64>>
```
✅️完成 · 多条件选择（等价 NumPy `select`）：按顺序取第一个为真的条件，都不真取 `default`。

## `l1_geom23_math::ufunc`

文件：`src/06_ufunc/01_ufunc.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
type UnaryFn = fn(f64) -> f64
```
✅️完成 · 一元标量函数。

```rust
type BinaryFn = fn(f64, f64) -> f64
```
✅️完成 · 二元标量函数。

```rust
map_unary(array: &Array, op: UnaryFn) -> Array
```
✅️完成 · 一元映射，产出同形状新数组。

```rust
map_unary_inplace(array: &mut Array, op: UnaryFn)
```
✅️完成 · 一元映射，原地覆盖（大块数据换道到内部 SIMD 内核）。

```rust
backend_label() -> &'static str
```
✅️完成 · 当前逐元素运算走的后端标签（`"simd"` / `"scalar"`）。  只暴露标签、不暴露后端类型：上层用它可以往性能面板上标一行"这一帧走的哪条道"， 但没法据此写分支逻辑，换道决定权仍留在库内部。

```rust
map_binary(lhs: &Array, rhs: &Array, op: BinaryFn) -> MathResult<Array>
```
✅️完成 · 二元映射，自动广播。

```rust
map_scalar(array: &Array, value: f64, op: BinaryFn) -> Array
```
✅️完成 · 与标量做二元运算（等价 NumPy 的 `a + 3`）。

```rust
map_binary_inplace(lhs: &mut Array, rhs: &Array, op: BinaryFn) -> MathResult<()>
```
✅️完成 · 二元映射，写回 `lhs`；只在形状完全一致时允许（广播结果不能原地写）。

```rust
map_indexed<F>(array: &Array, mut op: F) -> Array where F: FnMut(usize, f64) -> f64,
```
✅️完成 · 带下标的映射，用于"按位置取值"的算子（画布坐标翻转、窗函数等）。

## `l1_geom23_math::arith`

文件：`src/06_ufunc/02_arith.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 0 / 函数 16 / 常量 0 / 再导出 0）

```rust
add(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 加。

```rust
add_into(lhs: &Array, rhs: &Array, out: &mut Array) -> MathResult<()>
```
✅️完成 · 加并写入预分配输出（零分配热路径）；`lhs`、`rhs`、`out` 三者形状必须完全一致。

```rust
sub(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 减。

```rust
mul(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 乘。

```rust
div(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 除。

```rust
rem(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 取余（符号跟随被除数，等价 `f64::rem_euclid` 的兄弟 `%`）。

```rust
pow(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 幂。

```rust
abs_diff(lhs: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 绝对差。

```rust
neg(array: &Array) -> Array
```
✅️完成 · 取负。

```rust
reciprocal(array: &Array) -> Array
```
✅️完成 · 倒数。

```rust
add_scalar(array: &Array, value: f64) -> Array
```
✅️完成 · 加标量。

```rust
sub_scalar(array: &Array, value: f64) -> Array
```
✅️完成 · 减标量。

```rust
scale(array: &Array, factor: f64) -> Array
```
✅️完成 · 乘标量。

```rust
div_scalar(array: &Array, divisor: f64) -> Array
```
✅️完成 · 除标量。

```rust
pow_scalar(array: &Array, exponent: f64) -> Array
```
✅️完成 · 幂（标量指数）。

```rust
lerp(lhs: &Array, rhs: &Array, t: f64) -> MathResult<Array>
```
✅️完成 · 线性插值 `a + t * (b - a)`（t 不夹取，允许外插）。

## `l1_geom23_math::elemwise`

文件：`src/07_mathfn/01_elemwise.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 0 / 函数 10 / 常量 0 / 再导出 0）

```rust
abs(array: &Array) -> Array
```
✅️完成 · 绝对值。

```rust
sign(array: &Array) -> Array
```
✅️完成 · 符号：-1 / 0 / 1，NaN 传染。

```rust
floor(array: &Array) -> Array
```
✅️完成 · 向下取整。

```rust
ceil(array: &Array) -> Array
```
✅️完成 · 向上取整。

```rust
trunc(array: &Array) -> Array
```
✅️完成 · 向零取整。

```rust
round(array: &Array) -> Array
```
✅️完成 · 四舍五入（半数远离零，与 `f64::round` 一致）。

```rust
fract(array: &Array) -> Array
```
✅️完成 · 小数部分。

```rust
clip(array: &Array, low: f64, high: f64) -> Array
```
✅️完成 · 夹取到 `[low, high]`；`low > high` 时按交换后的区间处理。  单遍完成（原先两次 `map_scalar` 会分配两轮输出）， 每个元素仍按 `v.max(lo).min(hi)` 的先后顺序计算，NaN 语义与两遍版一致。

```rust
clip_into(array: &Array, low: f64, high: f64, out: &mut Array) -> MathResult<()>
```
✅️完成 · 夹取到 `[low, high]` 并写入预分配输出（零分配热路径）；形状必须一致。

```rust
normalize01(array: &Array) -> Array
```
✅️完成 · 把值映射到 `[0, 1]` 区间（线性归一化）；跨度 0 时全 0。

## `l1_geom23_math::trig`

文件：`src/07_mathfn/02_trig.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 0 / 函数 15 / 常量 0 / 再导出 0）

```rust
sin(array: &Array) -> Array
```
✅️完成 · 正弦（弧度）。

```rust
cos(array: &Array) -> Array
```
✅️完成 · 余弦（弧度）。

```rust
tan(array: &Array) -> Array
```
✅️完成 · 正切（弧度）。

```rust
asin(array: &Array) -> Array
```
✅️完成 · 反正弦，返回弧度。

```rust
acos(array: &Array) -> Array
```
✅️完成 · 反余弦，返回弧度。

```rust
atan(array: &Array) -> Array
```
✅️完成 · 反正切，返回弧度。

```rust
atan2(y: &Array, x: &Array) -> crate::error::MathResult<Array>
```
✅️完成 · 四象限反正切 `atan2(y, x)`，返回弧度（`atan2` 的第一个参数是 y）。

```rust
sinh(array: &Array) -> Array
```
✅️完成 · 双曲正弦。

```rust
cosh(array: &Array) -> Array
```
✅️完成 · 双曲余弦。

```rust
tanh(array: &Array) -> Array
```
✅️完成 · 双曲正切，S 曲线驱动常用。

```rust
asinh(array: &Array) -> Array
```
✅️完成 · 反双曲正弦。

```rust
acosh(array: &Array) -> Array
```
✅️完成 · 反双曲余弦。

```rust
atanh(array: &Array) -> Array
```
✅️完成 · 反双曲正切。

```rust
deg2rad(array: &Array) -> Array
```
✅️完成 · 角度 → 弧度。

```rust
rad2deg(array: &Array) -> Array
```
✅️完成 · 弧度 → 角度。

## `l1_geom23_math::explog`

文件：`src/07_mathfn/03_explog.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 0 / 函数 13 / 常量 0 / 再导出 0）

```rust
exp(array: &Array) -> Array
```
✅️完成 · e 为底的指数。

```rust
exp2(array: &Array) -> Array
```
✅️完成 · 2 为底的指数。

```rust
expm1(array: &Array) -> Array
```
✅️完成 · `exp(x) - 1`，小 x 时保精度。

```rust
log(array: &Array) -> Array
```
✅️完成 · 自然对数（负数得 NaN，0 得 -inf）。

```rust
log2(array: &Array) -> Array
```
✅️完成 · 2 为底的对数。

```rust
log10(array: &Array) -> Array
```
✅️完成 · 10 为底的对数。

```rust
log1p(array: &Array) -> Array
```
✅️完成 · `ln(1 + x)`，小 x 时保精度。

```rust
sqrt(array: &Array) -> Array
```
✅️完成 · 平方根。

```rust
sqrt_into(array: &Array, out: &mut Array) -> crate::error::MathResult<()>
```
✅️完成 · 平方根并写入预分配输出（零分配热路径）；形状必须一致。  运行时分发 AVX-512 / AVX2：`sqrtpd` 一次算 8 / 4 个 f64，摆脱标量 `sqrtsd` 的吞吐瓶颈 （`06_math_perf --suite f64` 里带宽从 17 GB/s 提到内存带宽档）。

```rust
rsqrt(array: &Array) -> Array
```
✅️完成 · 平方根倒数 `1 / √x`（批量，逐元素）。  无分支 `1.0 / v.sqrt()`：保持 IEEE 语义（0 → +inf，负数 → NaN，inf → 0，NaN → NaN）， 且便于编译器自动向量化为 `vsqrtpd` + `vdivpd`。

```rust
rsqrt_into(array: &Array, out: &mut Array) -> crate::error::MathResult<()>
```
✅️完成 · 平方根倒数并写入预分配输出（零分配热路径）；形状必须一致。  与分配版同为 `1.0 / v.sqrt()`（逐位一致），运行时分发 AVX-512 / AVX2 向量化。

```rust
cbrt(array: &Array) -> Array
```
✅️完成 · 立方根（负输入返回负根，与 NumPy `cbrt` 一致）。

```rust
hypot(lhs: &Array, rhs: &Array) -> crate::error::MathResult<Array>
```
✅️完成 · 直角三角形斜边 `sqrt(x² + y²)`，内部避免溢出。

## `l1_geom23_math::special`

文件：`src/07_mathfn/04_special.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 0 / 函数 10 / 常量 0 / 再导出 0）

```rust
erf_scalar(x: f64) -> f64
```
✅️完成 · 误差函数 `erf(x)`。

```rust
erfc_scalar(x: f64) -> f64
```
✅️完成 · 互补误差函数 `erfc(x) = 1 - erf(x)`。  大正数直接求 `Q(½, x²)` 保留相对精度；负数一侧用 `erfc(-y) = 1 + erf(y)`。

```rust
gamma_scalar(x: f64) -> f64
```
✅️完成 · Gamma 函数（负整数与 0 处返回 NaN）。

```rust
lgamma_scalar(x: f64) -> f64
```
✅️完成 · Gamma 函数的自然对数，`ln|Γ(x)|`。  负半轴用反射式 `ln|Γ(x)| = ln(π / |sin(πx)|) - ln|Γ(1-x)|`；非正整点返回 `+inf`。

```rust
beta_scalar(a: f64, b: f64) -> f64
```
✅️完成 · Beta 函数 `B(a, b) = Γ(a)Γ(b)/Γ(a+b)`。  正参数走对数域（`exp(lgamma(a) + lgamma(b) - lgamma(a+b))`），大参数不经过中间溢出； 其余情况退回 Gamma 直乘（结果按 Gamma 的符号/NaN 语义走）。

```rust
erf(array: &Array) -> Array
```
✅️完成 · 逐元素 `erf`。

```rust
erfc(array: &Array) -> Array
```
✅️完成 · 逐元素 `erfc`。

```rust
gamma(array: &Array) -> Array
```
✅️完成 · 逐元素 `gamma`。

```rust
lgamma(array: &Array) -> Array
```
✅️完成 · 逐元素 `lgamma`。

```rust
norm_cdf_scalar(x: f64) -> f64
```
✅️完成 · 标准正态分布的累积分布 `Φ(x) = erfc(-x/√2)/2`（统计与图表用）。

## `l1_geom23_math::logic`

文件：`src/08_logic/01_logic.rs` · 共 21 条（✅️完成 21 / ❌️骨架 0；类型 0 / 函数 21 / 常量 0 / 再导出 0）

```rust
eq(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素相等。

```rust
ne(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素不等。

```rust
lt(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素小于。

```rust
le(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素小于等于。

```rust
gt(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素大于。

```rust
ge(lhs: &Array, rhs: &Array) -> MathResult<Vec<bool>>
```
✅️完成 · 逐元素大于等于。

```rust
compare<F>(lhs: &Array, rhs: &Array, mut op: F) -> MathResult<Vec<bool>> where F: FnMut(f64, f64) -> bool,
```
✅️完成 · 通用比较驱动，自动广播。

```rust
is_close(lhs: &Array, rhs: &Array, rtol: f64, atol: f64) -> MathResult<Vec<bool>>
```
✅️完成 · 按容差比较（`|a-b| <= atol + rtol*|b|`，与 NumPy `isclose` 同式）。

```rust
all_close(lhs: &Array, rhs: &Array, rtol: f64, atol: f64) -> MathResult<bool>
```
✅️完成 · 全部接近。

```rust
logical_and(lhs: &[bool], rhs: &[bool]) -> Vec<bool>
```
✅️完成 · 逻辑与。

```rust
logical_or(lhs: &[bool], rhs: &[bool]) -> Vec<bool>
```
✅️完成 · 逻辑或。

```rust
logical_xor(lhs: &[bool], rhs: &[bool]) -> Vec<bool>
```
✅️完成 · 逻辑异或。

```rust
logical_not(values: &[bool]) -> Vec<bool>
```
✅️完成 · 逻辑非。

```rust
all(values: &[bool]) -> bool
```
✅️完成 · 全部为真（空集为真，与 NumPy `all` 一致）。

```rust
any(values: &[bool]) -> bool
```
✅️完成 · 存在真值（空集为假）。

```rust
is_finite(array: &Array) -> Vec<bool>
```
✅️完成 · 逐元素是否有限。

```rust
is_nan(array: &Array) -> Vec<bool>
```
✅️完成 · 逐元素是否 NaN。

```rust
is_inf(array: &Array) -> Vec<bool>
```
✅️完成 · 逐元素是否无穷。

```rust
all_finite(array: &Array) -> bool
```
✅️完成 · 全部有限（图形管线提交前的前置校验）。

```rust
select(cond: bool, when_true: f64, when_false: f64) -> f64
```
✅️完成 · 三元条件：`cond ? a : b`，标量形式，供紧缩循环使用。

```rust
where_numeric(cond: &Array, when_true: &Array, when_false: &Array) -> MathResult<Array>
```
✅️完成 · 用三数组广播做数值化条件选择：`cond != 0 ? a : b`。

## `l1_geom23_math::bits`

文件：`src/08_logic/02_bits.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 11 / 常量 0 / 再导出 0）

```rust
bit_and(lhs: &[u64], rhs: &[u64]) -> Vec<u64>
```
✅️完成 · 位运算（大模块 8 的第二块）。  家族里位运算只出现在三类场景：颜色打包、哈希、GPU 缓冲里做整型 flag， 因此这里的接口直接吃 `&[u64]`，不与 f64 数组混。 逐元素按位与。

```rust
bit_or(lhs: &[u64], rhs: &[u64]) -> Vec<u64>
```
✅️完成 · 逐元素按位或。

```rust
bit_xor(lhs: &[u64], rhs: &[u64]) -> Vec<u64>
```
✅️完成 · 逐元素按位异或。

```rust
bit_not(values: &[u64]) -> Vec<u64>
```
✅️完成 · 逐元素按位取反。

```rust
shift_left(values: &[u64], shift: u32) -> Vec<u64>
```
✅️完成 · 左移（`shift >= 64` 结果为 0，避免 UB 语义差异）。

```rust
shift_right(values: &[u64], shift: u32) -> Vec<u64>
```
✅️完成 · 逻辑右移（`shift >= 64` 结果为 0）。

```rust
test_bit(values: &[u64], bit: u32) -> Vec<bool>
```
✅️完成 · 逐元素取第 `bit` 位。

```rust
set_bit(values: &[u64], bit: u32) -> Vec<u64>
```
✅️完成 · 置位，返回新向量。

```rust
clear_bit(values: &[u64], bit: u32) -> Vec<u64>
```
✅️完成 · 清位，返回新向量。

```rust
popcount(values: &[u64]) -> Vec<u32>
```
✅️完成 · 逐元素 popcount。

```rust
leading_zeros(values: &[u64]) -> Vec<u32>
```
✅️完成 · 逐元素前导零个数。

## `l1_geom23_math::reduce`

文件：`src/09_stats/01_reduce.rs` · 共 23 条（✅️完成 23 / ❌️骨架 0；类型 0 / 函数 23 / 常量 0 / 再导出 0）

```rust
sum(values: &[f64]) -> f64
```
✅️完成 · 求和。

```rust
prod(values: &[f64]) -> f64
```
✅️完成 · 求积。

```rust
min(values: &[f64]) -> Option<f64>
```
✅️完成 · 最小值。

```rust
max(values: &[f64]) -> Option<f64>
```
✅️完成 · 最大值。

```rust
argmin(values: &[f64]) -> Option<usize>
```
✅️完成 · 最小值下标（并列取第一个）。

```rust
argmax(values: &[f64]) -> Option<usize>
```
✅️完成 · 最大值下标（并列取第一个）。

```rust
ptp(values: &[f64]) -> Option<f64>
```
✅️完成 · 极差 `max - min`。

```rust
cumsum(values: &[f64]) -> Vec<f64>
```
✅️完成 · 累计和。

```rust
cumprod(values: &[f64]) -> Vec<f64>
```
✅️完成 · 累计积。

```rust
reduce_axis<F>(array: &Array, axis: usize, init: f64, mut op: F) -> MathResult<Array> where F: FnMut(f64, f64) -> f64,
```
✅️完成 · 按轴归约的通用驱动：`op` 必须满足结合律，`init` 是空轴时的值。

```rust
sum_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求和。

```rust
prod_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求积。

```rust
min_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求最小值；空轴报错（`f64::INFINITY` 起手会让空集悄悄得 inf，不接受）。

```rust
max_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求最大值；空轴报错（与 [`min_axis`] 同口径）。

```rust
argmin_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求最小值下标（返回数组里存的是下标，按 f64 编码）。

```rust
argmax_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求最大值下标。

```rust
mean_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴求均值。

```rust
ptp_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴极差（max − min）。

```rust
median_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴中位数（偶数个取中间两个的均值，与 [`crate::stats::median`] 同口径）。

```rust
var_axis(array: &Array, axis: usize, ddof: usize) -> MathResult<Array>
```
✅️完成 · 按轴方差；`ddof` 为自由度修正（0 为总体方差，1 为样本方差）。  当某组样本数 `<= ddof` 时该位置得 `NaN`（对齐 NumPy `np.var` 的口径， 不做静默置 0）。

```rust
std_axis(array: &Array, axis: usize, ddof: usize) -> MathResult<Array>
```
✅️完成 · 按轴标准差（`var_axis` 开方）。

```rust
cumsum_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴累计和（输出与输入同形状）。

```rust
cumprod_axis(array: &Array, axis: usize) -> MathResult<Array>
```
✅️完成 · 按轴累计积。

## `l1_geom23_math::stats`

文件：`src/09_stats/02_stats.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 14 / 常量 0 / 再导出 0）

```rust
mean(values: &[f64]) -> Option<f64>
```
✅️完成 · 均值；空集返回 `None`。

```rust
weighted_mean(values: &[f64], weights: &[f64]) -> Option<f64>
```
✅️完成 · 加权均值。

```rust
var(values: &[f64], ddof: usize) -> Option<f64>
```
✅️完成 · 方差，`ddof` 为自由度修正（0 = 总体，1 = 样本）。

```rust
std(values: &[f64], ddof: usize) -> Option<f64>
```
✅️完成 · 标准差。

```rust
median(values: &[f64]) -> Option<f64>
```
✅️完成 · 中位数（偶数个取中间两个的平均）。

```rust
quantile(values: &[f64], q: f64) -> Option<f64>
```
✅️完成 · 分位数，`q ∈ [0, 1]`，线性插值（与 NumPy `percentile` 默认一致）。

```rust
percentile(values: &[f64], p: f64) -> Option<f64>
```
✅️完成 · 百分位（`p ∈ [0, 100]`）。

```rust
iqr(values: &[f64]) -> Option<f64>
```
✅️完成 · 四分位距 `Q3 - Q1`。

```rust
cov(lhs: &[f64], rhs: &[f64], ddof: usize) -> Option<f64>
```
✅️完成 · 协方差（两序列等长）。

```rust
corrcoef(lhs: &[f64], rhs: &[f64]) -> Option<f64>
```
✅️完成 · 皮尔逊相关系数；任一序列方差为 0 返回 `None`。

```rust
struct Histogram
```
成员：`counts`, `edges`
✅️完成 · 直方图结果：每个桶的计数 + 桶边界（升序，长度 = counts + 1）。

```rust
histogram(values: &[f64], bins: usize) -> MathResult<Histogram>
```
✅️完成 · 等宽直方图；数据为空或 `bins == 0` 返回 [`MathError::InvalidShape`]。

```rust
zscore(values: &[f64]) -> Vec<f64>
```
✅️完成 · 标准分 `(x - mean) / std`；标准差为 0 时返回全 0。

```rust
skew(values: &[f64]) -> Option<f64>
```
✅️完成 · 偏度（三阶标准矩，总体口径）。

```rust
kurtosis(values: &[f64]) -> Option<f64>
```
✅️完成 · 峰度（四阶标准矩减 3，即超额峰度，正态为 0）。

## `l1_geom23_math::mat`

文件：`src/10_linalg/01_mat.rs` · 共 56 条（✅️完成 56 / ❌️骨架 0；类型 4 / 函数 51 / 常量 1 / 再导出 0）

```rust
const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0
```
✅️完成 · 角度 → 弧度（矩阵构造入参统一用角度制，§2.1）。

```rust
struct Mat2
```
成员：`rows`
✅️完成 · 2×2 矩阵，行主序。

```rust
Mat2::identity() -> Self
```
✅️完成 · 单位阵。

```rust
Mat2::from_rows(rows: [[f64; 2]; 2]) -> Self
```
✅️完成 · 按行构造。

```rust
Mat2::mul(&self, rhs: &Self) -> Self
```
✅️完成 · 乘法 `self * rhs`。

```rust
Mat2::mul_vec(&self, v: [f64; 2]) -> [f64; 2]
```
✅️完成 · 行向量左乘 `v * M`。

```rust
Mat2::transpose(&self) -> Self
```
✅️完成 · 转置。

```rust
Mat2::determinant(&self) -> f64
```
✅️完成 · 行列式。

```rust
Mat2::inverse(&self) -> Option<Self>
```
✅️完成 · 逆矩阵；奇异返回 `None`。

```rust
struct Mat3
```
成员：`rows`
✅️完成 · 3×3 矩阵，行主序。

```rust
Mat3::identity() -> Self
```
✅️完成 · 单位阵。

```rust
Mat3::from_rows(rows: [[f64; 3]; 3]) -> Self
```
✅️完成 · 按行构造。

```rust
Mat3::from_axis_angle(axis: Vector3, degrees: f64) -> Self
```
✅️完成 · 绕任意轴旋转（角度制，右手定则）。

```rust
Mat3::mul(&self, rhs: &Self) -> Self
```
✅️完成 · 乘法 `self * rhs`。

```rust
Mat3::mul_vec(&self, v: Vector3) -> Vector3
```
✅️完成 · 行向量左乘 `v * M`。

```rust
Mat3::transpose(&self) -> Self
```
✅️完成 · 转置。

```rust
Mat3::determinant(&self) -> f64
```
✅️完成 · 行列式。

```rust
Mat3::inverse(&self) -> Option<Self>
```
✅️完成 · 逆矩阵（伴随矩阵法）；奇异返回 `None`。

```rust
struct Mat4
```
成员：`rows`
✅️完成 · 4×4 矩阵，行主序；仿射变换的平移在第 3 行。

```rust
Mat4::identity() -> Self
```
✅️完成 · 单位阵。

```rust
Mat4::from_rows(rows: [[f64; 4]; 4]) -> Self
```
✅️完成 · 按行构造。

```rust
Mat4::translation(offset: Vector3) -> Self
```
✅️完成 · 平移（第 3 行）。

```rust
Mat4::scaling(scale: Vector3) -> Self
```
✅️完成 · 缩放（对角）。

```rust
Mat4::rotation_x(degrees: f64) -> Self
```
✅️完成 · 绕 X 轴旋转（角度制）。

```rust
Mat4::rotation_y(degrees: f64) -> Self
```
✅️完成 · 绕 Y 轴旋转（角度制）。

```rust
Mat4::rotation_z(degrees: f64) -> Self
```
✅️完成 · 绕 Z 轴旋转（角度制）。

```rust
Mat4::from_axis_angle(axis: Vector3, degrees: f64) -> Self
```
✅️完成 · 绕任意轴旋转（角度制，右手定则；轴内部归一化）。

```rust
Mat4::mul(&self, rhs: &Self) -> Self
```
✅️完成 · 乘法 `self * rhs`（行向量语义下即"先 self 后 rhs"）。

```rust
Mat4::mul_point(&self, point: Point3D) -> Point3D
```
✅️完成 · 变换点（齐次 w = 1，含透视除法）。  热路径：按行显式展开 4 列乘加（不做通用循环与临时数组），透视除法合并为一次倒数乘。

```rust
Mat4::mul_vector(&self, vector: Vector3) -> Vector3
```
✅️完成 · 变换方向（齐次 w = 0，忽略平移）。

```rust
Mat4::transpose(&self) -> Self
```
✅️完成 · 转置。

```rust
Mat4::is_affine(&self) -> bool
```
✅️完成 · 是否仿射（前三行第 4 列为 0，末行第 4 列为 1；平移在末行，不在末列）。

```rust
Mat4::determinant(&self) -> f64
```
✅️完成 · 行列式（高斯消元，带行交换）。

```rust
Mat4::inverse(&self) -> Option<Self>
```
✅️完成 · 逆矩阵（Gauss-Jordan，部分主元）；奇异返回 `None`。

```rust
dot(lhs: Vector3, rhs: Vector3) -> f64
```
✅️完成 · 向量点积。

```rust
cross(lhs: Vector3, rhs: Vector3) -> Vector3
```
✅️完成 · 向量叉积（右手：`x × y = z`）。

```rust
add(lhs: Vector3, rhs: Vector3) -> Vector3
```
✅️完成 · 向量加法（逐分量）。

```rust
sub(lhs: Vector3, rhs: Vector3) -> Vector3
```
✅️完成 · 向量减法（`lhs - rhs`，逐分量）。

```rust
scale(vector: Vector3, factor: f64) -> Vector3
```
✅️完成 · 向量数乘。

```rust
sub_point(lhs: Point3D, rhs: Point3D) -> Vector3
```
✅️完成 · 两点之差（`lhs - rhs`）。

```rust
add_point(point: Point3D, vector: Vector3) -> Point3D
```
✅️完成 · 点 + 向量。

```rust
length_squared(vector: Vector3) -> f64
```
✅️完成 · 长度平方（避免开方，比较距离时优先用它）。

```rust
length(vector: Vector3) -> f64
```
✅️完成 · 长度（hypot 链，避免大/小分量平方时溢出或下溢）。

```rust
normalize(vector: Vector3) -> Option<Vector3>
```
✅️完成 · 归一化；零向量或含非有限分量返回 `None`（不静默返回零向量）。  先按最大分量缩放再求模，任意量级的有限非零向量都能稳定单位化 （不再用绝对阈值 1e-12，也不会因 `x²+y²+z²` 溢出而误判零向量）。

```rust
distance(lhs: Point3D, rhs: Point3D) -> f64
```
✅️完成 · 两点距离。

```rust
lerp_vector(lhs: Vector3, rhs: Vector3, t: f64) -> Vector3
```
✅️完成 · 向量线性插值。

```rust
reflect(direction: Vector3, normal: Vector3) -> Vector3
```
✅️完成 · 沿法线反射（法线需已归一）。

```rust
approx_vec(lhs: Vector3, rhs: Vector3) -> bool
```
✅️完成 · 向量逐分量近似相等（容差用库默认 [`crate::error::EPS`]）。

```rust
approx_point(lhs: Point3D, rhs: Point3D) -> bool
```
✅️完成 · 点逐分量近似相等。

```rust
dot_slice(lhs: &[f64], rhs: &[f64]) -> MathResult<f64>
```
✅️完成 · 通用一维点积（`Array` 展平后使用）。  4 元素（逐行点积热路径）直接展开；更长切片用 8 路累加打破串行依赖链， 尾部再逐项累加。`#[inline]` 让逐行调用的调用方能把小长度分支内联掉。

```rust
outer( lhs: &crate::array::Array, rhs: &crate::array::Array, ) -> MathResult<crate::array::Array>
```
✅️完成 · 通用外积：一维 `m` 与一维 `n` 得 `m×n`，元素为 `lhs[i]·rhs[j]`。

```rust
matmul( lhs: &crate::array::Array, rhs: &crate::array::Array, ) -> MathResult<crate::array::Array>
```
✅️完成 · 通用矩阵乘（对齐 `numpy.matmul`）：行主序，支持 1D / 2D 与 N 维批量广播。  - 1D·1D → 标量（形状 `[]`，即内积）； - 2D·1D → 1D；1D·2D → 1D； - N 维输入把末尾两维当矩阵、前面的维按广播规则对齐，批量内各自做 (m×k)·(k·n)； - 零维标量不接受（与 NumPy 一致，标量乘法请用 `arith::mul`）。

```rust
matmul_into( lhs: &crate::array::Array, rhs: &crate::array::Array, out: &mut crate::array::Array, ) -> MathResult<()>
```
✅️完成 · 通用矩阵乘并写入预分配输出（零分配热路径）。  语义与 [`matmul`] 完全一致；`out` 的形状必须等于 `matmul` 的结果形状， 否则返回 [`MathError::ShapeMismatch`]（`lhs` 为 `out` 的实际形状）。

```rust
enum NormOrder
```
成员：`L1`, `L2`, `Inf`, `Frobenius`
✅️完成 · 范数口径。

```rust
det(matrix: &crate::array::Array) -> MathResult<f64>
```
✅️完成 · 方阵行列式（部分主元高斯消元，任意阶）。

```rust
norm(array: &crate::array::Array, order: NormOrder) -> MathResult<f64>
```
✅️完成 · 范数（按元素口径，与 NumPy `linalg.norm(a)` 默认行为一致）。

## `l1_geom23_math::decompose`

文件：`src/10_linalg/02_decompose.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 0 / 函数 12 / 常量 0 / 再导出 0）

```rust
lu(matrix: &Array) -> MathResult<(Array, Array, Vec<usize>)>
```
✅️完成 · LU 分解（Doolittle，部分主元）：`P·A = L·U`，`L` 单位下三角。  奇异判定阈值是相对 `max|A|` 的 `1e-12`：整体缩放的良态矩阵不会因为绝对量级小被误判奇异。

```rust
solve(matrix: &Array, rhs: &[f64]) -> MathResult<Vec<f64>>
```
✅️完成 · 解 `A·x = b`（唯一解）；`A` 奇异返回 [`MathError::Singular`]。  注意：家族是行向量口径 `p' = p*M`，而线性方程组天然写成列向量形式， 这里按"数学上的 `A·x = b`"实现，与 `Mat4::inverse` 的几何语义互不影响。

```rust
inverse(matrix: &Array) -> MathResult<Array>
```
✅️完成 · 矩阵求逆（逐步解 `A·x = e_i`）。

```rust
cholesky(matrix: &Array) -> MathResult<Array>
```
✅️完成 · Cholesky 分解 `A = L·Lᵀ`（`L` 下三角，对角为正）；非正定返回 [`MathError::NotPositiveDefinite`]。

```rust
qr(matrix: &Array) -> MathResult<(Array, Array)>
```
✅️完成 · 简化 QR 分解（Householder）：`A = Q·R`，`Q` 为 `m×k`、`R` 为 `k×k`。  用 Householder 反射累积正交列而不是 Gram-Schmidt：对 Hilbert / 近似共线矩阵也能保持 `QᵀQ ≈ I` 到机器精度，且列范数判零按 `max|A|` 相对缩放（均匀缩小不误判奇异）。

```rust
eigen_symmetric(matrix: &Array) -> MathResult<(Vec<f64>, Array)>
```
✅️完成 · 对称矩阵特征分解（Jacobi 旋转）：返回 `(特征值, 特征向量矩阵)`， 第 `i` 列特征向量对应第 `i` 个特征值（升序遍历）。

```rust
trace(matrix: &Array) -> MathResult<f64>
```
✅️完成 · 迹。

```rust
rank(matrix: &Array) -> MathResult<usize>
```
✅️完成 · 矩阵秩（方形或矩形，`0×0` 与全零阵为 0）。  判零口径对齐 `numpy.linalg.matrix_rank`：`tol = max(m, n) · eps · max|A|`，大于 `tol` 的主元才计数。实现用**列主元高斯消元**直接作用在原矩阵上（不由 SVD 数奇异值）： 消元不含 SVD 迭代的收敛误差，秩判断只看消元主元是否超过相对容差，口径与 NumPy 一致。

```rust
solve_matrix(matrix: &Array, rhs: &Array) -> MathResult<Array>
```
✅️完成 · 多右端线性方程组 `A·X = B`（`B` 为 `n×k`）。

```rust
svd(matrix: &Array) -> MathResult<(Array, Vec<f64>, Array)>
```
✅️完成 · 奇异值分解 `A = U·diag(s)·Vᵀ`：`U` 为 `m×k`、`s` 长 `k`（降序）、`Vt` 为 `k×n`，`k = min(m, n)`。  实现方式：**单边 Jacobi**——对 `A` 的列两两做正交旋转（`‖A·v_p‖` 与 `‖A·v_q‖` 的 交叉项消到 0），同时把同一旋转累积到 `V`；收敛后列范数就是奇异值、单位化后的列就是 `U`。 不显式形成 `AᵀA`，因此小奇异值不被平方垫高到 `√eps` 量级（相对误差仍在 `eps` 量级）。 `m < n` 时对 `Aᵀ` 走同一分解再交换两侧。

```rust
pinv(matrix: &Array) -> MathResult<Array>
```
✅️完成 · 伪逆（Moore-Penrose），截断阈值 `1e-12 · max(m, n) · σmax`。

```rust
lstsq(matrix: &Array, rhs: &[f64]) -> MathResult<Vec<f64>>
```
✅️完成 · 最小二乘 `min ‖A·x − b‖`（走伪逆，秩亏也给出最小范数解）。

## `l1_geom23_math::vec2`

文件：`src/10_linalg/03_vec2.rs` · 共 19 条（✅️完成 19 / ❌️骨架 0；类型 0 / 函数 19 / 常量 0 / 再导出 0）

```rust
add(lhs: Point2D, rhs: Point2D) -> Point2D
```
✅️完成 · 加法。

```rust
sub(lhs: Point2D, rhs: Point2D) -> Point2D
```
✅️完成 · 减法 `lhs - rhs`。

```rust
scale(point: Point2D, factor: f64) -> Point2D
```
✅️完成 · 数乘。

```rust
mul(lhs: Point2D, rhs: Point2D) -> Point2D
```
✅️完成 · 分量乘（逐分量相乘，不是点积）。

```rust
lerp(lhs: Point2D, rhs: Point2D, t: f64) -> Point2D
```
✅️完成 · 线性插值；`t = 0` 取 `lhs`，`t = 1` 取 `rhs`。

```rust
mid(lhs: Point2D, rhs: Point2D) -> Point2D
```
✅️完成 · 中点。

```rust
dot(lhs: Point2D, rhs: Point2D) -> f64
```
✅️完成 · 点积。

```rust
cross(lhs: Point2D, rhs: Point2D) -> f64
```
✅️完成 · 二维叉积的标量值 `a.x * b.y - a.y * b.x`（正负即左右）。

```rust
length(point: Point2D) -> f64
```
✅️完成 · 模长（hypot，避免大/小分量平方时溢出或下溢）。

```rust
distance(lhs: Point2D, rhs: Point2D) -> f64
```
✅️完成 · 两点距离。

```rust
normalize(point: Point2D) -> Option<Point2D>
```
✅️完成 · 单位化；零向量返回 `None`（不返回 `NaN` 冒充单位向量）。

```rust
perp(point: Point2D) -> Point2D
```
✅️完成 · 左法向：逆时针转 90°（`(x, y) → (-y, x)`）。

```rust
rotate(point: Point2D, degrees: f64) -> Point2D
```
✅️完成 · 绕原点旋转，`degrees` 为角度制，逆时针为正。

```rust
rotate_about(point: Point2D, center: Point2D, degrees: f64) -> Point2D
```
✅️完成 · 绕 `center` 旋转，角度制，逆时针为正。

```rust
polar(center: Point2D, radius: f64, degrees: f64) -> Point2D
```
✅️完成 · 极坐标取点：`center` 为极点，`radius` 沿 +X，`degrees` 逆时针。

```rust
rect_of(lhs: Point2D, rhs: Point2D) -> Rect2D
```
✅️完成 · 由两个对角点造矩形；四边自动取正（与 `Rect2D` 的「宽高为非负」口径一致）。

```rust
is_finite(point: Point2D) -> bool
```
✅️完成 · 两个分量是否都有限（`NaN` / `±inf` 返回 `false`）。

```rust
union_rect(accumulated: Option<Rect2D>, rect: Rect2D) -> Rect2D
```
✅️完成 · 矩形并集：把 `rect` 并进 `accumulated`（`None` 表示还没有，直接给 `rect`）。  这是「路径包围盒逐段累加」的公共算子，`geom23_scene2d::extent::union` 与 2D 几何内核都转发它，避免同一条 min/max 在三层各写一遍。

```rust
intersect_rect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D>
```
✅️完成 · 矩形交集；两者不相交（含只贴一条边）返回 `None`。

## `l1_geom23_math::affine2d`

文件：`src/10_linalg/04_affine2d.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 4 / 常量 0 / 再导出 0）

```rust
translation(dx: f64, dy: f64) -> AffineTransform
```
✅️完成 · 平移矩阵。

```rust
scaling(sx: f64, sy: f64) -> AffineTransform
```
✅️完成 · 缩放矩阵（`z` 不缩放，2D 层内恒 1）。

```rust
rotation(radians: f64) -> AffineTransform
```
✅️完成 · 旋转矩阵（弧度；Y 向下，正角视觉顺时针）。  行向量口径 `p · M`：`x' = x·cosθ + y·sinθ`、`y' = -x·sinθ + y·cosθ`。

```rust
skewing(kx: f64, ky: f64) -> AffineTransform
```
✅️完成 · 错切矩阵：`kx` 水平斜率（`x' = x + kx·y`）、`ky` 垂直斜率（`y' = y + ky·x`）。  SVG 的 `skewX(a) / skewY(a)` 是「角度制斜率」，换算成 `tan a` 后调这里。

## `l1_geom23_math::rng`

文件：`src/11_random/01_rng.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 2 / 函数 16 / 常量 0 / 再导出 0）

```rust
struct Pcg32
```
✅️完成 · 随机数（大模块 11 的第一块）：PCG32 生成器 + 常用分布 + 洗牌。  只服务笔刷抖动、粒子初值、噪声种子、采样抗锯齿这类"可复现的伪随机"， 不做密码学强度。不引入 `rand` 等随机数库，因此自己实现 PCG（O'Neill 2014）。 PCG32 伪随机数生成器（XSH-RR 输出）。

```rust
type Rng = Pcg32
```
✅️完成 · 通用随机入口名：与 [`Pcg32`] 是同一个类型（`Rng::new(seed)` 即 `Pcg32::new(seed)`）。  上层（如 `geom23_image` 的噪声）按这个名字等过；同种子同序列，跨库复现同一段噪声。

```rust
Pcg32::new(seed: u64) -> Self
```
✅️完成 · 用种子构造（同种子必得同序列）。

```rust
Pcg32::from_state(seed: u64, stream: u64) -> Self
```
✅️完成 · 指定状态与流，便于跨进程复现同一段序列。

```rust
Pcg32::next_u32(&mut self) -> u32
```
✅️完成 · 下一个 32 位随机数。

```rust
Pcg32::next_u64(&mut self) -> u64
```
✅️完成 · 下一个 64 位随机数（两次 32 位拼接）。

```rust
Pcg32::next_f64(&mut self) -> f64
```
✅️完成 · `[0, 1)` 均匀浮点。

```rust
Pcg32::next_f32(&mut self) -> f32
```
✅️完成 · `[0, 1)` 均匀浮点（f32 口径：取高 24 位有效位，正好填满 f32 尾数）。  噪声抖动、采样抗锯齿这类按 f32 存储的像素热路径直接用它，不必先转 f64 再窄化。

```rust
Pcg32::uniform(&mut self, low: f64, high: f64) -> f64
```
✅️完成 · 均匀分布 `[low, high)`。

```rust
Pcg32::randint(&mut self, low: i64, high: i64) -> i64
```
✅️完成 · 整数均匀分布 `[low, high)`；区间为空返回 `low`。  用 64 位随机源 + 拒绝采样：跨度超过 `2³²` 时也能取到整个区间（不再只用 `next_u32`）， 同时消除取模偏差；用 i128 算跨度，`low = i64::MIN, high = i64::MAX` 不溢出。

```rust
Pcg32::next_normal(&mut self) -> f64
```
✅️完成 · 标准正态（Box-Muller），带一份缓存。

```rust
Pcg32::next_normal_f32(&mut self) -> f32
```
✅️完成 · 标准正态（Box-Muller），f32 口径（结果由 f64 样本窄化，仍带缓存）。

```rust
Pcg32::normal(&mut self, mu: f64, sigma: f64) -> f64
```
✅️完成 · 正态分布 `N(mu, sigma)`。

```rust
Pcg32::exponential(&mut self, mean: f64) -> f64
```
✅️完成 · 指数分布（均值 `mean`）。

```rust
Pcg32::shuffle<T>(&mut self, data: &mut [T])
```
✅️完成 · 原地洗牌（Fisher-Yates）。

```rust
Pcg32::choice(&mut self, len: usize) -> Option<usize>
```
✅️完成 · 从 `len` 个候选里等概率取一个下标；`len == 0` 返回 `None`。

```rust
Pcg32::fill_uniform(&mut self, out: &mut [f64], low: f64, high: f64)
```
✅️完成 · 批量填均匀值。

```rust
halton(mut index: u64, base: u32) -> f64
```
✅️完成 · 低差异 Halton 序列第 `index` 项（van der Corput 按 `base` 展开到 `0..1`）。  全仓唯一实现：TAA 亚像素抖动（base 2 / 3）与路径追踪采样流都用这里。 `base` 小于 2 时按 2 处理；`index = 0` 返回 `0.0`。

## `l1_geom23_math::noise`

文件：`src/11_random/02_noise.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 6 / 常量 0 / 再导出 0）

```rust
hash01(seed: u64, x: i64, y: i64, z: i64) -> f64
```
✅️完成 · 程序化噪声（大模块 11 的第二块）：值噪声、分形叠加、蓝噪声式的确定性抖动。  用整数哈希而不是查表，保证同样的坐标在任何平台、任何后端都得到同一结果—— 这是"同一场景在 CPU 与 GPU 上噪点一致"的前提（见 `00_doc/00_契约.md` §2.1）。 整数哈希 → `[0, 1)`，位运算版（无三角函数，跨平台逐位一致）。

```rust
value_noise_2d(seed: u64, x: f64, y: f64) -> f64
```
✅️完成 · 二维值噪声，返回 `[0, 1)`。

```rust
value_noise_3d(seed: u64, x: f64, y: f64, z: f64) -> f64
```
✅️完成 · 三维值噪声，返回 `[0, 1)`。

```rust
fbm_2d(seed: u64, x: f64, y: f64, octaves: u32, lacunarity: f64, gain: f64) -> f64
```
✅️完成 · 分形叠加（fBm）2D：`octaves` 层，每层频率 ×`lacunarity`、幅度 ×`gain`。

```rust
fbm_3d(seed: u64, x: f64, y: f64, z: f64, octaves: u32, lacunarity: f64, gain: f64) -> f64
```
✅️完成 · 分形叠加 3D。

```rust
dither(seed: u64, x: i64, y: i64, value: f64, amount: f64) -> f64
```
✅️完成 · 抖动：把 `value` 按像素坐标打散到 `±amount`，用于消除条带。

## `l1_geom23_math::sort`

文件：`src/12_sort/01_sort.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 0 / 函数 9 / 常量 0 / 再导出 0）

```rust
sort(values: &mut [f64]) -> bool
```
✅️完成 · 排序与查找（大模块 12）：原地排序、下标排序、top-k、二分。  一律用 `f64::total_cmp`（NaN 排在最后），不用 `partial_cmp`——后者遇到 NaN 会 panic 或给出不确定顺序，渲染数据里出现 NaN 时不能让面板跟着崩。 升序排序，返回是否发生过交换（供"已排序就跳过"的热路径判断）。

```rust
is_sorted(values: &[f64]) -> bool
```
✅️完成 · 是否升序。

```rust
argsort(values: &[f64]) -> Vec<usize>
```
✅️完成 · 下标排序：返回使 `values[i]` 升序的下标序列（等价 NumPy `argsort`）。

```rust
sort_desc(values: &mut [f64])
```
✅️完成 · 降序排序。

```rust
nth_smallest(values: &[f64], k: usize) -> Option<f64>
```
✅️完成 · 第 k 小元素（k 从 0 起）；`k` 越界返回 `None`。

```rust
topk(values: &[f64], k: usize) -> Vec<f64>
```
✅️完成 · top-k（降序，长度 `min(k, len)`）。

```rust
search_sorted(values: &[f64], needle: f64) -> usize
```
✅️完成 · 二分插入位置：返回第一个 `values[i] >= needle` 的下标（等价 NumPy `searchsorted(side='left')`）。

```rust
search_sorted_right(values: &[f64], needle: f64) -> usize
```
✅️完成 · 二分插入位置（右侧）：第一个 `values[i] > needle`。

```rust
binary_search(values: &[f64], needle: f64) -> Option<usize>
```
✅️完成 · 精确二分查找；要求 `values` 已升序。

## `l1_geom23_math::set`

文件：`src/13_set/01_set.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 8 / 常量 0 / 再导出 0）

```rust
unique(values: &[f64]) -> Vec<f64>
```
✅️完成 · 升序去重。

```rust
union(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 并集。

```rust
intersection(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 交集。

```rust
difference(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 差集 `lhs - rhs`。

```rust
symmetric_difference(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 对称差。

```rust
in1d(lhs: &[f64], rhs: &[f64]) -> Vec<bool>
```
✅️完成 · 成员判断：`rhs` 中是否含有 `lhs` 的每个值（等价 NumPy `in1d`）。

```rust
is_subset(lhs: &[f64], rhs: &[f64]) -> bool
```
✅️完成 · 是否子集（去重后判断）。

```rust
first_index(values: &[f64]) -> Vec<usize>
```
✅️完成 · 各值首次出现的位置（配合 [`unique`] 使用，可还原原始顺序）。

## `l1_geom23_math::transform`

文件：`src/15_xform3d/01_transform.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 1 / 函数 14 / 常量 0 / 再导出 1）

```rust
struct Trs
```
成员：`translate`, `rotate`, `scale`, `pivot`
✅️完成 · 三维 TRS 变换（平移 + 旋转 + 缩放 + 支点）。  名字只叫 `Trs`：矩阵本体归契约 `space::AffineTransform`（本模块末尾 `pub use ... as Transform` 转出，同一类型），`to_affine` / `from_affine` 直接对接；`to_mat4` / `from_mat4` 走 math 的 固定尺寸运算核 [`Mat4`]，两者逐项相同。

```rust
Trs::identity() -> Self
```
✅️完成 · 恒等变换。

```rust
Trs::from_translation(translate: Vector3) -> Self
```
✅️完成 · 只有平移。

```rust
Trs::from_rotation(rotate: Quat) -> Self
```
✅️完成 · 只有旋转。

```rust
Trs::from_scale(scale: Vector3) -> Self
```
✅️完成 · 只有缩放。

```rust
Trs::to_mat4(&self) -> Mat4
```
✅️完成 · 转 4×4 矩阵。

```rust
Trs::from_mat4(matrix: &Mat4) -> Self
```
✅️完成 · 从 4×4 矩阵反解（要求仿射且三轴缩放非零）。  分支：`scale` 由三行长度得出；行列式为负时把 X 轴缩放取负，保证旋转部分仍是纯旋转。

```rust
Trs::to_affine(&self) -> AffineTransform
```
✅️完成 · 转契约矩阵 `space::AffineTransform`（行主序 4×4，行向量左乘，平移在 `rows[3][0..3]`）。  与 [`Self::to_mat4`] 数值逐项相同；3D 与契约侧交换变换矩阵时走这一口。

```rust
Trs::from_affine(matrix: &AffineTransform) -> Self
```
✅️完成 · 从契约矩阵 `space::AffineTransform` 反解 TRS（要求仿射且三轴缩放非零）。

```rust
Trs::transform_point(&self, point: Point3D) -> Point3D
```
✅️完成 · 变换点。

```rust
Trs::transform_vector(&self, vector: Vector3) -> Vector3
```
✅️完成 · 变换方向（不受平移影响，缩放照常作用）。

```rust
Trs::compose(&self, next: &Trs) -> Self
```
✅️完成 · 组合：先 `self` 再 `next`（与 `Mat4::mul` 的"左边先做"一致）。

```rust
Trs::inverse(&self) -> Option<Self>
```
✅️完成 · 求逆；缩放有 0 轴时返回 `None`。

```rust
Trs::lerp(&self, other: &Self, t: f64) -> Self
```
✅️完成 · 插值：平移/缩放/支点线性，旋转走最短弧 slerp。

```rust
trs_y(translate: Vector3, degrees_y: f64, uniform_scale: f64) -> Trs
```
✅️完成 · 便捷构造：平移 + 绕 Y 轴角度（度）+ 均匀缩放。

```rust
pub use geom23_contracts::space::AffineTransform as Transform;
```
✅️完成 · 矩阵本体只有一份：math 的 `Transform` 就是契约 `space::AffineTransform`（不再自持）。

## `l1_geom23_math::quat3`

文件：`src/15_xform3d/02_quat.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 0 / 函数 18 / 常量 0 / 再导出 0）

```rust
identity() -> Quat
```
✅️完成 · 单位四元数（恒等旋转）。

```rust
from_axis_angle(axis: Vector3, degrees: f64) -> Quat
```
✅️完成 · 从轴角构造；轴内部归一化，零轴退回恒等旋转。

```rust
multiply(lhs: Quat, rhs: Quat) -> Quat
```
✅️完成 · Hamilton 乘法 `lhs * rhs`（先 `rhs` 旋转再 `lhs`，与矩阵左乘顺序一致见 [`to_mat3`]）。

```rust
conjugate(q: Quat) -> Quat
```
✅️完成 · 共轭（单位四元数下等于逆）。

```rust
norm(q: Quat) -> f64
```
✅️完成 · 范数。

```rust
normalize(q: Quat) -> Option<Quat>
```
✅️完成 · 归一化；零四元数返回 `None`。

```rust
dot(lhs: Quat, rhs: Quat) -> f64
```
✅️完成 · 四元数点积（用于取最短弧与"是否同向"判断）。

```rust
rotate_vector(q: Quat, v: Vector3) -> Vector3
```
✅️完成 · 旋转一个方向向量。

```rust
rotate_axis(v: Vector3, axis: Vector3, degrees: f64) -> Vector3
```
✅️完成 · 绕任意轴旋转一个方向向量 `degrees` 度（右手定则；轴内部归一化，零轴 / 0 度原样返回）。

```rust
rotate_y(v: Vector3, degrees: f64) -> Vector3
```
✅️完成 · 绕 +Y 轴旋转一个方向向量 `degrees` 度（右手定则：`+X → −Z`；0 度原样返回）。

```rust
rotate_y_cos_sin(v: Vector3, cos: f64, sin: f64) -> Vector3
```
✅️完成 · 用预计算的 `cosθ / sinθ` 绕 +Y 轴旋转方向向量（右手定则：`+X → −Z`）。  批量变换同一角度下的点 / 法线 / 切线时，调用方只需算一次 [`f64::to_radians`] + `cos/sin`， 逐顶点直接走这里，避免重复三角函数；公式与 [`rotate_y`] 共用这一处定义。

```rust
to_mat3(q: Quat) -> Mat3
```
✅️完成 · 转 3×3 旋转矩阵（行向量左乘口径，即 `to_mat3(q)` 的转置等于列向量版）。

```rust
to_mat4(q: Quat) -> Mat4
```
✅️完成 · 转 4×4 旋转矩阵。

```rust
from_mat3(m: &Mat3) -> Quat
```
✅️完成 · 从旋转矩阵反解四元数（Shepperd 分支法，数值最稳）。  入参是**行向量口径**的旋转矩阵（[`to_mat3`] 的产出），内部先转成列向量口径再套公式。

```rust
from_euler_xyz(degrees: Vector3) -> Quat
```
✅️完成 · 从欧拉角构造（USD 口径：XYZ 顺序，先 X 再 Y 再 Z，角度制）。  走矩阵相乘而不是四元数连乘，保证与 [`to_euler_xyz`] 的反解严格互逆。

```rust
to_euler_xyz(q: Quat) -> Vector3
```
✅️完成 · 反解欧拉角（与 [`from_euler_xyz`] 互逆，角度制）。

```rust
slerp(lhs: Quat, rhs: Quat, t: f64) -> Quat
```
✅️完成 · 球面线性插值（走最短弧，`t ∈ [0, 1]`）。

```rust
is_unit(q: Quat) -> bool
```
✅️完成 · 是否为单位四元数（容差内）。

## `l1_geom23_math::projection`

文件：`src/15_xform3d/03_projection.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct CameraBasis
```
成员：`eye`, `right`, `up`, `forward`
✅️完成 · 相机基：位置 + 右/上/前三个单位正交轴。

```rust
camera_basis(eye: Point3D, target: Point3D, up: Vector3) -> Option<CameraBasis>
```
✅️完成 · 构造相机基；`eye == target` 或 `up` 与视线共线时返回 `None`。

```rust
look_at(eye: Point3D, target: Point3D, up: Vector3) -> Option<Mat4>
```
✅️完成 · 视图矩阵（世界 → 相机）：行即相机轴，平移行取 `-eye·axis`。

```rust
perspective(horizontal_fov_deg: f64, aspect: f64, near: f64, far: f64) -> Option<Mat4>
```
✅️完成 · 透视投影（水平 fov、角度制）；`aspect = 宽/高`。  非法入参（`fov ∉ (0, 180)`、`aspect <= 0`、`near <= 0`、`far <= near`）返回 `None`， 不静默产出坏矩阵。

```rust
orthographic(width: f64, height: f64, near: f64, far: f64) -> Option<Mat4>
```
✅️完成 · 正交投影（宽高按世界单位，相机看向 −Z）。

```rust
view_projection(view: &Mat4, projection: &Mat4) -> Mat4
```
✅️完成 · 视图 × 投影。

```rust
vertical_to_horizontal_fov(vertical_fov_deg: f64, aspect: f64) -> Option<f64>
```
✅️完成 · 从垂直 fov 换算水平 fov（Houdini / usdview 常见对接口径）。

```rust
distance_to(eye: Point3D, target: Point3D) -> f64
```
✅️完成 · 相机到目标的距离（做 LOD 与景深时常用）。

## `l1_geom23_math::bbox`

文件：`src/15_xform3d/04_bbox.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 0 / 函数 15 / 常量 0 / 再导出 0）

```rust
empty() -> BBox3D
```
✅️完成 · 空盒（min 为正无穷、max 为负无穷），用于从零累积。

```rust
is_empty(bounds: &BBox3D) -> bool
```
✅️完成 · 是否空盒。

```rust
from_points(points: &[Point3D]) -> Option<BBox3D>
```
✅️完成 · 由点集构造；空集返回 `None`。

```rust
union_point(bounds: &BBox3D, point: Point3D) -> BBox3D
```
✅️完成 · 并入一个点。

```rust
union(lhs: &BBox3D, rhs: &BBox3D) -> BBox3D
```
✅️完成 · 合并两个盒。

```rust
center(bounds: &BBox3D) -> Point3D
```
✅️完成 · 中心。

```rust
extent(bounds: &BBox3D) -> Vector3
```
✅️完成 · 尺寸。

```rust
surface_area(bounds: &BBox3D) -> f64
```
✅️完成 · 表面积（空盒为 0）。

```rust
contains(bounds: &BBox3D, point: Point3D) -> bool
```
✅️完成 · 是否包含点（含边界）。

```rust
edges(bounds: &BBox3D) -> [(Point3D, Point3D); 12]
```
✅️完成 · 包围盒 12 条棱（`(起点, 终点)` 对）：按 8 个角沿 X / Y / Z 正向各连一条，每条恰好出现一次。

```rust
expand(bounds: &BBox3D, margin: f64) -> BBox3D
```
✅️完成 · 外扩 `margin`。

```rust
intersects(lhs: &BBox3D, rhs: &BBox3D) -> bool
```
✅️完成 · 两盒是否相交（含相切）。

```rust
transformed(bounds: &BBox3D, matrix: &Mat4) -> BBox3D
```
✅️完成 · 用变换矩阵收紧包围盒：把 8 个角都变过去再重新包。

```rust
ray_hit(bounds: &BBox3D, ray: &Ray3D) -> Option<f64>
```
✅️完成 · 射线与盒求交（slab 法），返回进入参数 `t ≥ 0`；不相交返回 `None`。

```rust
ray_triangle(ray: &Ray3D, a: Point3D, b: Point3D, c: Point3D) -> Option<f64>
```
✅️完成 · 射线与三角形求交（Möller–Trumbore，双面），返回 `t`。

## `l1_geom23_math::curve`

文件：`src/15_xform3d/05_curve.rs` · 共 29 条（✅️完成 29 / ❌️骨架 0；类型 1 / 函数 28 / 常量 0 / 再导出 0）

```rust
lerp_point(lhs: Point3D, rhs: Point3D, t: f64) -> Point3D
```
✅️完成 · 两点线性插值。

```rust
bezier_quad(p0: Point3D, p1: Point3D, p2: Point3D, t: f64) -> Point3D
```
✅️完成 · 二次贝塞尔。

```rust
bezier_cubic(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, t: f64) -> Point3D
```
✅️完成 · 三次贝塞尔。

```rust
hermite(p0: Point3D, m0: Vector3, p1: Point3D, m1: Vector3, t: f64) -> Point3D
```
✅️完成 · 三次 Hermite：给端点与端点切线。

```rust
catmull_rom(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, t: f64) -> Point3D
```
✅️完成 · Catmull-Rom（过 `p1 → p2` 段，`p0 / p3` 只提供切线）。

```rust
sample_bezier_cubic( p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, segments: usize, ) -> Vec<Point3D>
```
✅️完成 · 采样三次贝塞尔为折线（`segments` 段，返回 `segments + 1` 个点）。

```rust
polyline_length(points: &[Point3D]) -> f64
```
✅️完成 · 折线长度。

```rust
bezier_quad_2d(p0: Point2D, p1: Point2D, p2: Point2D, t: f64) -> Point2D
```
✅️完成 · 二维二次贝塞尔求值（`geom23_svg` 的 `Segment::Quad`、UI 描边共用）。

```rust
bezier_cubic_2d(p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D, t: f64) -> Point2D
```
✅️完成 · 二维三次贝塞尔求值。

```rust
quad_extrema_1d(p0: f64, p1: f64, p2: f64) -> Option<f64>
```
✅️完成 · 一维二次贝塞尔在 `(0, 1)` 内的极值参数 `t`；没有内部极值返回 `None`。

```rust
cubic_extrema_1d(p0: f64, p1: f64, p2: f64, p3: f64) -> Vec<f64>
```
✅️完成 · 一维三次贝塞尔在 `(0, 1)` 内的极值参数 `t`（升序，0 或 1 或 2 个）。  导数是二次式 `3(a t² + b t + c)`；判别式非负时用数值稳定的求根式 （`q = -½(b + sign(b)√Δ)`，两根 `q/a` 与 `c/q`），避免两根相近时相减丢精度。

```rust
bezier_quad_bounds_2d(p0: Point2D, p1: Point2D, p2: Point2D) -> Rect2D
```
✅️完成 · 二维二次贝塞尔的**紧**包围盒（端点 + 两轴内部极值，不是控制点外接框）。

```rust
bezier_cubic_bounds_2d(p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D) -> Rect2D
```
✅️完成 · 二维三次贝塞尔的**紧**包围盒（端点 + 两轴各自在 `(0, 1)` 内的导数零点）。

```rust
struct ArcLengthTable
```
✅️完成 · 曲线的弧长表：按参数 `t ∈ [0, 1]` 等分 `segments` 段求值、累加弦长。  用途是按**弧长**取点（匀速沿曲线运动、虚线偏移、描边等距撒点）： `t = table.t_at_length(s)` 再代回曲线求值函数即可。表只依赖曲线本身，可缓存复用。 折线弦长对弧长的误差是 O(1/segments²) 量级（曲率有界时），`segments` 取 32–128 通常已足够；端点处恒精确（`t_at_length(0) = 0`、`t_at_length(total) = 1`）。

```rust
ArcLengthTable::from_fn(segments: usize, point: impl Fn(f64) -> [f64; 3]) -> Self
```
✅️完成 · 由任意参数曲线构造：`point(t)` 给出 `t ∈ [0, 1]` 处的坐标（`[x, y, z]`，二维曲线 z 填 0）。  `segments` 为 0 时按 1 段处理（只含首尾两点）。

```rust
ArcLengthTable::for_quad(p0: Point3D, p1: Point3D, p2: Point3D, segments: usize) -> Self
```
✅️完成 · 三维二次贝塞尔的弧长表。

```rust
ArcLengthTable::for_cubic(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, segments: usize) -> Self
```
✅️完成 · 三维三次贝塞尔的弧长表。

```rust
ArcLengthTable::for_quad_2d(p0: Point2D, p1: Point2D, p2: Point2D, segments: usize) -> Self
```
✅️完成 · 二维二次贝塞尔的弧长表。

```rust
ArcLengthTable::for_cubic_2d( p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D, segments: usize, ) -> Self
```
✅️完成 · 二维三次贝塞尔的弧长表。

```rust
ArcLengthTable::total_length(&self) -> f64
```
✅️完成 · 曲线总长（折线弦长之和；曲线退化成一点时为 0）。

```rust
ArcLengthTable::t_at_length(&self, length: f64) -> f64
```
✅️完成 · 弧长 `length` 处的参数 `t`（越界夹到 `[0, 1]`，负值 / NaN 当 0）。  在表内二分定位所在弦段再线性插值；`length == total_length()` 精确返回 1.0。

```rust
ArcLengthTable::length_at_t(&self, t: f64) -> f64
```
✅️完成 · 参数 `t` 处的累计弧长（越界夹到 `[0, 1]`）。

```rust
ArcLengthTable::parameters(&self) -> &[f64]
```
✅️完成 · 采样参数表（升序，首 0 末 1）。

```rust
smoothstep(edge0: f64, edge1: f64, x: f64) -> f64
```
✅️完成 · Hermite 平滑阶跃：`[edge0, edge1]` 之外夹取。

```rust
ease_in_cubic(t: f64) -> f64
```
✅️完成 · 缓入（三次）。

```rust
ease_out_cubic(t: f64) -> f64
```
✅️完成 · 缓出（三次）。

```rust
ease_in_out_cubic(t: f64) -> f64
```
✅️完成 · 缓入缓出（三次）。

```rust
ease_in_out_sine(t: f64) -> f64
```
✅️完成 · 缓入缓出（正弦）。

```rust
ease_out_back(t: f64) -> f64
```
✅️完成 · 弹簧式过冲（UI 弹层用），`t ∈ [0, 1]`。

## `l1_geom23_math::bvh`

文件：`src/15_xform3d/06_bvh.rs` · 共 89 条（✅️完成 89 / ❌️骨架 0；类型 14 / 函数 72 / 常量 3 / 再导出 0）

```rust
const LEAF_MAX: usize = 4
```
✅️完成 · 叶子容量缺省值（叶内线性扫，4 是「盒测试省下的比叶内多扫的少」的经验点）。

```rust
const BINS: usize = 16
```
✅️完成 · SAH 分桶数缺省值。

```rust
const MAX_DEPTH: u32 = 32
```
✅️完成 · 最大树深（安全阀：防退化数据把递归拖到栈爆）。

```rust
enum Build
```
成员：`Sah`, `Median`, `Lbvh`
✅️完成 · 构建策略。

```rust
Build::name(self) -> &'static str
```
✅️完成 · 简短名字（面板与日志用）。

```rust
struct Opts
```
成员：`leaf`, `max_depth`, `ordered`, `build`
✅️完成 · 构建选项。

```rust
Opts::with_leaf(mut self, leaf: usize) -> Self
```
✅️完成 · 改叶子容量（`0` 按 1 算，见 [`Self::leaf_count`]）。

```rust
Opts::with_max_depth(mut self, max_depth: u32) -> Self
```
✅️完成 · 改最大树深（生效值夹在 `1..=64`，见 [`Self::depth_limit`]）。

```rust
Opts::with_ordered(mut self, ordered: bool) -> Self
```
✅️完成 · 开关有序遍历。

```rust
Opts::with_build(mut self, build: Build) -> Self
```
✅️完成 · 换构建策略。

```rust
Opts::leaf_count(&self) -> usize
```
✅️完成 · 生效叶子容量（至少 1）。

```rust
Opts::depth_limit(&self) -> u32
```
✅️完成 · 生效最大树深（夹到 `1..=64`）。

```rust
struct Bvh
```
✅️完成 · 一棵建好的 BVH。  只存「图元顺序表 + 结点表 + 图元包围盒镜像」，不存图元本身：图元留在调用方的数组里， 查询用闭包取。这样拾取可以借 `Mesh` 的顶点数组、光追可以借 `Scene` 的三角，零拷贝。 `prims` 镜像只用于 `prim_bounds` / `leaf_surface_ratio` / `refit` 长度校验与 `PartialEq`。

```rust
Bvh::build(bounds: &[BBox3D], opts: Opts) -> Self
```
✅️完成 · 按包围盒建树（质心取盒中心）。图元下标 = 传入数组下标；空输入得到空树。

```rust
Bvh::build_with(bounds: &[BBox3D], centroids: &[Point3D], opts: Opts) -> Self
```
✅️完成 · 按包围盒 + 显式质心建树。  球的质心是球心、三角的质心是三点平均——两者都不等于盒中心；分裂轴与排序用质心， 盒只用于「这一坨要不要测」。质心可以给得不准（退化时退回盒中心），但不许给 NaN； 包围盒与质心长度必须一一对应（少一个就有一片几何永远查不到）。

```rust
Bvh::refit(&mut self, bounds: &[BBox3D]) -> bool
```
✅️完成 · 重拟合：拓扑不动，只按新包围盒自底向上更新结点盒（`bounds` 必须与建树时同序同长）。  用在「位置变、个数不变」：球在动、太阳在转、蒙皮顶点小幅位移。拓扑变了（增删图元） 必须重建——重拟合不会分裂也不会合并结点。  返回是否真的重拟合了（树为空或长度不符时返回 `false`，调用方应改走重建）。

```rust
Bvh::is_empty(&self) -> bool
```
✅️完成 · 是否空树。

```rust
Bvh::prim_bounds(&self, index: usize) -> Option<BBox3D>
```
✅️完成 · 图元包围盒（与建树输入同序）。

```rust
Bvh::nodes_count(&self) -> usize
```
✅️完成 · 结点数（面板 / 诊断用）。

```rust
Bvh::leaves_count(&self) -> usize
```
✅️完成 · 叶子结点数。

```rust
Bvh::depth(&self) -> u32
```
✅️完成 · 树深。

```rust
Bvh::primitives(&self) -> usize
```
✅️完成 · 图元数。

```rust
Bvh::build_kind(&self) -> Build
```
✅️完成 · 建树策略。

```rust
Bvh::opts(&self) -> Opts
```
✅️完成 · 建树选项。

```rust
Bvh::root_bounds(&self) -> Option<BBox3D>
```
✅️完成 · 整棵树的盒（空树返回 `None`）；剔除统计与调试用。

```rust
Bvh::heap_bytes(&self) -> usize
```
✅️完成 · 树本体占的堆内存（结点 + 顺序表 + 图元盒镜像），面板读数用。

```rust
Bvh::leaf_mean(&self) -> f64
```
✅️完成 · 平均叶子占用（诊断用：明显小于 `leaf` 说明数据退化）。

```rust
Bvh::leaf_surface_ratio(&self, bounds: &[BBox3D]) -> f64
```
✅️完成 · 退化度量：叶子结点盒的总表面积 / 图元盒的总表面积。  刚建好时叶子盒就是图元盒的并集，比值接近 1（叶子里有几个图元时略大于 1）； `refit` 只能放大叶子盒，所以比值单调上升。这是 refit 质量的唯一廉价指标： 遍历代价约等于「盒测试次数 × 盒面积」，而盒测试次数由树形决定，树形不变。  `bounds` 必须与建树时同序同长；不符时返回 1.0（等于「没退化」，让调用方走原逻辑）。

```rust
Bvh::ray_hit(&self, ray: &Ray3D) -> Option<(usize, f64)>
```
✅️完成 · 盒最近命中（只看图元包围盒入口距离，不做精确求交）：返图元下标与 `t`。  精确求交用 [`Self::nearest`] 把求交闭包传进来；这条留给「盒级粗筛」口径。

```rust
Bvh::nearest( &self, ray: &Ray3D, t_max: f64, mut hit: impl FnMut(usize, f64) -> Option<f64>, ) -> Option<(usize, f64)>
```
✅️完成 · 最近命中：闭包 `(图元下标, 当前最优 t) -> Option<t>`，返回 `(图元下标, t)`。  闭包拿到的 `t_max` 是**当前最优**（不是调用方传的初值）：能早退就得早退， 这是 BVH 唯一能拿到「子线性」的原因。`t` 越大越远，`t < t_min` 的命中由闭包自己挡。  平局稳定：同 `t` 取最小图元下标（与 V2 的「先到先得」不同，V3 快照基线要求同输入 同输出与遍历次序无关）；返回的 `t` 严格小于初值 `t_max` 或等于已命中的更优值。 热路径零分配（栈上定长栈 `STACK`）。

```rust
Bvh::any(&self, ray: &Ray3D, t_max: f64, mut hit: impl FnMut(usize, f64) -> bool) -> bool
```
✅️完成 · 遮挡查询：任一次命中就返回 `true`（不找最近，也不再往下走）。  闭包 `(图元下标, t_max) -> bool` 返回 `true` 表示「这一颗挡住了」；命中即收手。 热路径零分配（栈上定长栈 `STACK`）。

```rust
Bvh::overlap(&self, query: &BBox3D, mut visit: impl FnMut(usize))
```
✅️完成 · 盒重叠：把「盒子与查询盒可能相交」的叶子里的图元全报给闭包（**保守，可多报**）。  为什么允许粗：剔除的正确方向是「多报 = 多画一点」，而「漏报 = 画面缺东西」不可接受。 需要精确的调用方在闭包里再做一次逐图元判定。

```rust
Bvh::candidate_indices(&self, ray: &Ray3D, t_min: f64, t_max: f64) -> Vec<usize>
```
✅️完成 · 区间内的**全部**候选：返回与射线在 `[t_min, t_max]` 内相交的图元下标，按升序。  与 [`Self::nearest`] 的分工：那条给「最近一个」，这条给「候选集合」—— 碰撞、遮挡剔除、拾取优先级这类需要多候选的场合用本方法，别在调用侧遍历所有图元。 平局稳定：结果按图元下标升序（不看树遍历次序）。会分配 `Vec`，热路径优先用 `nearest` / `any`（零分配）。

```rust
struct TriHit
```
成员：`tri`, `t`
✅️完成 · 一次三角形命中。

```rust
struct TriSoup
```
✅️完成 · 一份三角形索引（树本体）。  **不持有几何**：位置 / 索引留在调用方（`Mesh` 的 SoA 镜像、场景三角池），这里只存树。 命中时把同一份几何传回来即可——零拷贝，也不会出现「索引与树脱同步」。

```rust
TriSoup::build(positions: &[[f64; 3]], indices: &[u32], opts: Opts) -> Self
```
✅️完成 · 按三角形汤建树：`positions` 是顶点位置（`[x, y, z]`），`indices` 每三个一组。  越界索引与退化三角形（面积近 0）参与的盒会退化成一条线 / 一个点：仍然能建、能查， 只是不会命中——**不许因为一个坏三角形让整次拾取失效**。

```rust
TriSoup::is_empty(&self) -> bool
```
✅️完成 · 是否空树。

```rust
TriSoup::triangles(&self) -> usize
```
✅️完成 · 有效三角形数（跳过越界索引的坏三角）。

```rust
TriSoup::nodes(&self) -> usize
```
✅️完成 · 结点数。

```rust
TriSoup::depth(&self) -> u32
```
✅️完成 · 树深。

```rust
TriSoup::heap_bytes(&self) -> usize
```
✅️完成 · 树本体堆字节。

```rust
TriSoup::as_bvh(&self) -> &Bvh
```
✅️完成 · 底层树（需要 `overlap` / `refit` 时用）。

```rust
TriSoup::nearest( &self, ray: &Ray3D, positions: &[[f64; 3]], indices: &[u32], t_max: f64, ) -> Option<TriHit>
```
✅️完成 · 最近命中（双面：不做背面剔除，薄片与翻错面的模型也要能选中）。

```rust
TriSoup::any(&self, ray: &Ray3D, positions: &[[f64; 3]], indices: &[u32], t_max: f64) -> bool
```
✅️完成 · 遮挡查询：任意一个三角形挡住就是 `true`（阴影 / 可见性用）。

```rust
enum Needs
```
成员：`EveryFrame`, `OnChange`, `Manual`
✅️完成 · 维护频率：由消费者声明。

```rust
struct Policy
```
成员：`needs`, `degrade`, `max_refits`
✅️完成 · 维护阈值。

```rust
Policy::new(needs: Needs) -> Self
```
✅️完成 · 按频率建默认阈值（`degrade = 1.6`、`max_refits = 64`）。

```rust
Policy::with_degrade(mut self, degrade: f64) -> Self
```
✅️完成 · 改退化倍数（小于 1 夹到 1：等于「刚建好就算退化」，会把每帧都变成重建）。

```rust
Policy::with_max_refits(mut self, max_refits: u32) -> Self
```
✅️完成 · 改连续 refit 次数上限。

```rust
enum Maint
```
成员：`Skip`, `Refit`, `Rebuild`
✅️完成 · 这一帧对加速结构的处置。

```rust
Maint::rebuilds(self) -> bool
```
✅️完成 · 是否要整棵重建。

```rust
Maint::touches(self) -> bool
```
✅️完成 · 是否要动树（`Skip` 之外都算）。

```rust
struct Stats
```
成员：`refits`, `rebuilds`, `skips`, `degrade_rebuilds`
✅️完成 · 维护读数（面板「加速结构」那几行）。

```rust
struct Maintainer
```
✅️完成 · 维护记账与决策。

```rust
Maintainer::new(policy: Policy) -> Self
```
✅️完成 · 建账：`baseline` 先按 1.0 算，第一次 `observe_build` 会校正。

```rust
Maintainer::policy(&self) -> Policy
```
✅️完成 · 当前策略。

```rust
Maintainer::set_policy(&mut self, policy: Policy)
```
✅️完成 · 换策略（面板改档）：把 refit 计数清零，让新策略从干净状态起算。

```rust
Maintainer::observe_build(&mut self, ratio: f64)
```
✅️完成 · 记下「刚建好时的退化度量」。重建之后必须调，否则基准会一直是最老的。

```rust
Maintainer::baseline(&self) -> f64
```
✅️完成 · 当前退化基准。

```rust
Maintainer::plan(&mut self, dirty: bool, topology: bool, ratio: f64) -> Maint
```
✅️完成 · 决策：脏了要不要动、动的话 refit 还是 rebuild。  `topology` 由调用方判断（图元个数 / 索引变了），树自己看不出来——refit 会静默返回 `false`，但那时已经白花了一次遍历。

```rust
Maintainer::note(&mut self, done: Maint, degraded: bool)
```
✅️完成 · 记账（执行完之后的实际结果）。`degraded` 为真表示这次重建是「退化」引起的。

```rust
Maintainer::stats(&self) -> Stats
```
✅️完成 · 累计读数。

```rust
Maintainer::refits_since_build(&self) -> u32
```
✅️完成 · 连续 refit 次数（面板「距上次重建」）。

```rust
struct Blas
```
✅️完成 · 一份底层加速结构（BLAS）：装一份局部几何的树 + 局部紧盒。  BLAS 不认识实例：它只回答「局部空间里这棵树的盒 / 遍历」。实例变换留在 [`Instance`] 上。

```rust
Blas::build(bounds: &[BBox3D], centroids: &[Point3D], opts: Opts) -> Self
```
✅️完成 · 按局部包围盒建树（质心可显式给；退化时用盒中心）。

```rust
Blas::bounds(&self) -> &BBox3D
```
✅️完成 · 局部紧盒（未变换到世界）。

```rust
Blas::bvh(&self) -> &Bvh
```
✅️完成 · 局部树（遍历闭包由调用方按局部图元池取几何）。

```rust
Blas::primitives(&self) -> usize
```
✅️完成 · 局部图元数。

```rust
Blas::heap_bytes(&self) -> usize
```
✅️完成 · 树本体堆字节（面板读数用）。

```rust
struct Instance
```
成员：`blas`, `transform`, `bounds`
✅️完成 · 一个实例：引用哪份 BLAS、世界变换、世界紧盒。  `transform` 只供下游闭包把射线 / 点搬进 BLAS 局部空间；TLAS 遍历看的是 [`Self::bounds`]。

```rust
struct TlasTiming
```
成员：`build_ms`, `refit_ms`, `instances`, `nodes`, `depth`
✅️完成 · 建树 / 重拟合耗时读数（台账取数入口：建树 ≤100 ms、refit ≤2 ms 的对照基准）。  只记耗时与树形态，不存几何；阈值随机器变，案例侧只报实测毫秒，不在这里卡死线。

```rust
struct Tlas
```
✅️完成 · 顶层加速结构（TLAS）：实例层 BVH，叶图元是 [`Instance`]。

```rust
Tlas::build(blases: Vec<Blas>, instances: Vec<Instance>, opts: Opts) -> Self
```
✅️完成 · 建树：`blases` 是全部局部树，`instances` 按世界盒排进顶层树。  实例个数为 0 时返回空树；查询全部早退，不许 panic。

```rust
Tlas::build_timed( blases: Vec<Blas>, instances: Vec<Instance>, opts: Opts, ) -> (Self, TlasTiming)
```
✅️完成 · 建树并记建树毫秒：返回树与 [`TlasTiming`] 读数。

```rust
Tlas::refit_timed(&mut self, world_bounds: &[BBox3D], timing: &mut TlasTiming) -> bool
```
✅️完成 · 重拟合并记毫秒；结果写回 `timing.refit_ms`，返回值语义与 [`Self::refit`] 相同。

```rust
Tlas::refit(&mut self, world_bounds: &[BBox3D]) -> bool
```
✅️完成 · 重拟合：实例个数与顺序不变、只动了位置时，按新世界盒自底向上更新 TLAS 结点盒。  返回是否真的重拟合了（树为空或长度不符返回 `false`，调用方应改走重建）。 拓扑变了（增删实例、换 BLAS）必须 [`Tlas::build`] 重建——refit 不会分裂或合并结点。

```rust
Tlas::is_empty(&self) -> bool
```
✅️完成 · 是否空树。

```rust
Tlas::instances(&self) -> &[Instance]
```
✅️完成 · 实例表。

```rust
Tlas::blases(&self) -> &[Blas]
```
✅️完成 · 局部树表。

```rust
Tlas::instance(&self, index: u32) -> Option<&Instance>
```
✅️完成 · 取某个实例。

```rust
Tlas::set_instance(&mut self, index: usize, instance: Instance) -> bool
```
✅️完成 · 改写某个实例（变换 / 世界盒）。改完调 [`Self::refit`] 更新树的上层盒。

```rust
Tlas::instance_count(&self) -> usize
```
✅️完成 · 实例数。

```rust
Tlas::depth(&self) -> u32
```
✅️完成 · TLAS 树深（诊断 / 面板用）。

```rust
Tlas::nodes_count(&self) -> usize
```
✅️完成 · TLAS 结点数。

```rust
Tlas::heap_bytes(&self) -> usize
```
✅️完成 · 树本体堆字节（TLAS 结点 + 顺序表；BLAS 另计 [`Blas::heap_bytes`]）。

```rust
Tlas::nearest( &self, ray: &Ray3D, t_max: f64, mut hit: impl FnMut(usize, &Blas, &Instance, f64) -> Option<f64>, ) -> Option<(usize, f64)>
```
✅️完成 · 下游一：拾取 / 光追最近命中。  闭包参数：`(实例下标, BLAS, 实例, 当前最优 t)`；局部求交由闭包做，返回命中距离。 TLAS 只负责「盒筛到候选实例 → 交给闭包进 BLAS」，与单层树的 [`Bvh::nearest`] 同口径。

```rust
Tlas::any( &self, ray: &Ray3D, t_max: f64, mut hit: impl FnMut(usize, &Blas, &Instance) -> bool, ) -> bool
```
✅️完成 · 下游二：光追遮挡（阴影 / 可见性）——任一实例局部命中即返回 `true`。

```rust
Tlas::overlap(&self, probe: &BBox3D, mut visit: impl FnMut(usize, &Instance))
```
✅️完成 · 下游三：剔除宽相——盒子与查询盒相交的实例全部报给闭包（保守，可多报）。  闭包参数：`(实例下标, 实例)`。

```rust
Tlas::point_query(&self, point: Point3D, mut visit: impl FnMut(usize, &Instance))
```
✅️完成 · 下游四：对象点查询——包含该点的实例全部报给闭包。  与 [`Self::overlap`] 走同一份树，只是查询盒退化成一个点；粗筛在 TLAS，精确命中由调用方在闭包里做。

## `l1_geom23_math::complex`

文件：`src/16_complex/01_complex.rs` · 共 28 条（✅️完成 28 / ❌️骨架 0；类型 1 / 函数 24 / 常量 3 / 再导出 0）

```rust
struct Complex
```
成员：`re`, `im`
✅️完成 · 标量复数。

```rust
const ZERO: Self = Self { re: 0.0, im: 0.0 }
```
✅️完成 · 零。

```rust
const ONE: Self = Self { re: 1.0, im: 0.0 }
```
✅️完成 · 一。

```rust
const I: Self = Self { re: 0.0, im: 1.0 }
```
✅️完成 · 虚数单位。

```rust
Complex::new(re: f64, im: f64) -> Self
```
✅️完成 · 构造。

```rust
Complex::from_polar(radius: f64, theta: f64) -> Self
```
✅️完成 · 极坐标构造 `r·e^{iθ}`。

```rust
Complex::abs(self) -> f64
```
✅️完成 · 模。

```rust
Complex::norm_sqr(self) -> f64
```
✅️完成 · 模平方（避免开方）。

```rust
Complex::arg(self) -> f64
```
✅️完成 · 幅角 `(-π, π]`。

```rust
Complex::conj(self) -> Self
```
✅️完成 · 共轭。

```rust
Complex::scale(self, factor: f64) -> Self
```
✅️完成 · 乘实数。

```rust
Complex::exp(self) -> Self
```
✅️完成 · 指数 `e^z = e^a·(cos b + i·sin b)`。

```rust
Complex::ln(self) -> Self
```
✅️完成 · 自然对数（主值分支）。

```rust
Complex::pow(self, exponent: Self) -> Self
```
✅️完成 · 幂 `z^w = e^{w·ln z}`。

```rust
Complex::sqrt(self) -> Self
```
✅️完成 · 平方根（主值）。  按实部符号选稳定分支：实部为负时先算虚部再反推实部，避免 `radius + re` 的相消误差 （例如 `sqrt(-1e10 + 1i)` 不会把实部算成 0）。

```rust
Complex::sin(self) -> Self
```
✅️完成 · 正弦 `sin(a + bi) = sin a · cosh b + i · cos a · sinh b`。

```rust
Complex::cos(self) -> Self
```
✅️完成 · 余弦 `cos(a + bi) = cos a · cosh b − i · sin a · sinh b`。

```rust
Complex::tan(self) -> Self
```
✅️完成 · 正切 `tan z = sin z / cos z`。

```rust
Complex::sinh(self) -> Self
```
✅️完成 · 双曲正弦 `sinh(a + bi) = sinh a · cos b + i · cosh a · sin b`。

```rust
Complex::cosh(self) -> Self
```
✅️完成 · 双曲余弦 `cosh(a + bi) = cosh a · cos b + i · sinh a · sin b`。

```rust
Complex::tanh(self) -> Self
```
✅️完成 · 双曲正切 `tanh z = sinh z / cosh z`。

```rust
Complex::is_finite(self) -> bool
```
✅️完成 · 是否有限。

```rust
Complex::approx_eq(self, other: Self) -> bool
```
✅️完成 · 近似相等（实部虚部各自按库容差）。

```rust
unit_phase(theta: f64) -> Complex
```
✅️完成 · `e^{iθ}` 的单位根（旋转因子）。

```rust
unity_root(index: usize, count: usize) -> Complex
```
✅️完成 · n 次单位根 `e^{2πi k / n}`。

```rust
from_real(values: &[f64]) -> Vec<Complex>
```
✅️完成 · 实序列 → 复数序列。

```rust
real_parts(values: &[Complex]) -> Vec<f64>
```
✅️完成 · 复序列 → 实部序列。

```rust
imag_parts(values: &[Complex]) -> Vec<f64>
```
✅️完成 · 复序列 → 虚部序列。

## `l1_geom23_math::fft`

文件：`src/17_fft/01_fft.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 0 / 函数 11 / 常量 0 / 再导出 0）

```rust
is_power_of_two(value: usize) -> bool
```
✅️完成 · 是否 2 的幂。

```rust
next_power_of_two(value: usize) -> usize
```
✅️完成 · 不小于 `value` 的最小 2 的幂（卷积补零用）。

```rust
dft(values: &[Complex]) -> Vec<Complex>
```
✅️完成 · O(n²) 离散傅里叶变换（正向，`e^{-2πi kn/N}`）。

```rust
fft(values: &[Complex]) -> MathResult<Vec<Complex>>
```
✅️完成 · 快速傅里叶变换（正向，`e^{-2πi kn/N}`），任意长度。  2 的幂长度走 radix-2 Cooley-Tukey；其余长度走 Bluestein（chirp-z，精确 DFT 等价， O(n log n) 当 `2n-1` 的补零长度是 2 的幂时；这里补到不小于 `2n-1` 的 2 的幂）。

```rust
ifft(values: &[Complex]) -> MathResult<Vec<Complex>>
```
✅️完成 · 逆快速傅里叶变换（`1/N` 缩放，任意长度）。

```rust
rfft(values: &[f64]) -> MathResult<Vec<Complex>>
```
✅️完成 · 实输入的快速傅里叶变换，返回 `n/2 + 1` 个频点（任意长度）。

```rust
fft_freq(count: usize, sample_rate: f64) -> Vec<f64>
```
✅️完成 · 频点坐标（`n` 点采样、采样率 `sample_rate`），等价 NumPy `fft.fftfreq`。

```rust
fftshift<T: Clone>(values: &[T]) -> Vec<T>
```
✅️完成 · 把零频移到中心（等价 NumPy `fftshift`）。

```rust
magnitude(values: &[Complex]) -> Vec<f64>
```
✅️完成 · 幅度谱。

```rust
phase(values: &[Complex]) -> Vec<f64>
```
✅️完成 · 相位谱。

```rust
convolve(lhs: &[f64], rhs: &[f64]) -> MathResult<Vec<f64>>
```
✅️完成 · 实数序列线性卷积（补零到 2 的幂后走 FFT，长度 `a + b - 1`）。

## `l1_geom23_math::polynomial`

文件：`src/18_polynomial/01_polynomial.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 0 / 函数 12 / 常量 0 / 再导出 0）

```rust
eval(coefficients: &[f64], x: f64) -> f64
```
✅️完成 · 用 Horner 法求值；空系数返回 0。

```rust
eval_complex(coefficients: &[f64], x: Complex) -> Complex
```
✅️完成 · 复变量求值。

```rust
eval_many(coefficients: &[f64], xs: &[f64]) -> Vec<f64>
```
✅️完成 · 批量求值。

```rust
trim(coefficients: &[f64]) -> Vec<f64>
```
✅️完成 · 去掉最高位的 0 系数（保留至少一项）。

```rust
degree(coefficients: &[f64]) -> usize
```
✅️完成 · 次数（`trim` 后的最高次幂）。

```rust
derivative(coefficients: &[f64]) -> Vec<f64>
```
✅️完成 · 导数。

```rust
integral(coefficients: &[f64], constant: f64) -> Vec<f64>
```
✅️完成 · 积分（`constant` 为积分常数，落在常数项）。

```rust
add(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 相加（长度按较长者，缺项补 0）。

```rust
mul(lhs: &[f64], rhs: &[f64]) -> Vec<f64>
```
✅️完成 · 相乘（卷积）。

```rust
roots(coefficients: &[f64]) -> MathResult<Vec<Complex>>
```
✅️完成 · 求根（Durand–Kerner，复数域）；零多项式返回空表。

```rust
from_roots(values: &[Complex]) -> Vec<Complex>
```
✅️完成 · 由根反构系数（升幂，首项为 1）：逐次乘 `(x - root)`。

```rust
polyfit(xs: &[f64], ys: &[f64], degree: usize) -> MathResult<Vec<f64>>
```
✅️完成 · 最小二乘多项式拟合（升幂系数，`degree + 1` 项）。

## `l1_geom23_math::npy`

文件：`src/19_io/01_npy.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
encode(array: &Array) -> Vec<u8>
```
✅️完成 · 把数组编码为 `.npy` 字节流（`<f8`、C 序）。

```rust
decode(bytes: &[u8]) -> MathResult<Array>
```
✅️完成 · 从 `.npy` 字节流解码（数值 dtype 提升到 f64，Fortran 序自动转 C 序）。

## `l1_geom23_math::transfer`

文件：`src/20_color/01_transfer.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 6 / 常量 0 / 再导出 0）

```rust
srgb_to_linear(value: f32) -> f32
```
✅️完成 · sRGB 编码值 → 线性值（IEC 61966-2-1 分段函数）；负值按线性段原样穿过。

```rust
linear_to_srgb(value: f32) -> f32
```
✅️完成 · 线性值 → sRGB 编码值（IEC 61966-2-1 分段函数）。  与 `render::present` 的口径一致：**不夹取**，`0..=1` 之外由调用方决定是夹取还是保留 HDR （上屏编码那边自己做 `clamp(0, 1)`，这里保持纯曲线语义）。

```rust
srgb_to_linear_f64(value: f64) -> f64
```
✅️完成 · `f64` 版 sRGB 编码值 → 线性值（颜色算子内部与高精度计算用）。

```rust
linear_to_srgb_f64(value: f64) -> f64
```
✅️完成 · `f64` 版线性值 → sRGB 编码值。

```rust
srgb_to_linear_array(array: &Array) -> Array
```
✅️完成 · 逐元素把 sRGB 编码值数组搬到线性（`Array` 版，`f64`）。

```rust
linear_to_srgb_array(array: &Array) -> Array
```
✅️完成 · 逐元素把线性值数组编码成 sRGB（`Array` 版，`f64`）。

## `l1_geom23_math::color`

文件：`src/20_color/02_color.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct GradientStop
```
成员：`offset`, `color`
✅️完成 · 渐变的一个色标（归一化位置 + 线性非预乘颜色）：全仓唯一真值。

```rust
GradientStop::new(offset: f64, color: Color4) -> Self
```
✅️完成 · 新色标：非有限位置按 `0` 处理，其余夹到 `0..=1`。

```rust
sample_gradient(stops: &[GradientStop], t: f64) -> Color4
```
✅️完成 · 在色标序列（按 `offset` 升序；调用方给有序输入）上求位置 `t` 的颜色： `t` 夹到 `0..=1`，空序列返回透明黑，单色标返回该色，落在档间按 [`Color4::mix`] 线性混色。

```rust
linear_luminance(rgb: [f64; 3]) -> f64
```
✅️完成 · 线性 RGB 的相对亮度（Rec.709）。

```rust
relative_luminance(srgb: [f64; 3]) -> f64
```
✅️完成 · sRGB 编码值 RGB 的相对亮度（WCAG 2.x 口径：先线性化再加权）。

```rust
srgb_hex(hex: u32) -> Color4
```
✅️完成 · sRGB 十六进制色（`0xRRGGBB`）→ 线性、不透明 `Color4`；三通道经 `transfer::srgb_to_linear`。

```rust
contrast_ratio(lhs: [f64; 3], rhs: [f64; 3]) -> f64
```
✅️完成 · WCAG 对比度 `(L亮 + 0.05) / (L暗 + 0.05)`；输入为 sRGB 编码值，返回值 ∈ `[1, 21]`。

```rust
rgb_to_hsv(rgb: [f64; 3]) -> [f64; 3]
```
✅️完成 · RGB（sRGB 编码值）→ HSV：`[h(度 0..360), s, v]`；灰色 `s = 0`、`h = 0`。

```rust
hsv_to_rgb(hsv: [f64; 3]) -> [f64; 3]
```
✅️完成 · HSV → RGB（sRGB 编码值）。

```rust
rgb_to_hsl(rgb: [f64; 3]) -> [f64; 3]
```
✅️完成 · RGB（sRGB 编码值）→ HSL：`[h(度 0..360), s, l]`。

```rust
hsl_to_rgb(hsl: [f64; 3]) -> [f64; 3]
```
✅️完成 · HSL → RGB（sRGB 编码值）。

## `l1_geom23_math::render_f32`

文件：`src/21_render_f32/01_render_f32.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 0 / 函数 11 / 常量 1 / 再导出 0）

```rust
const SINGULAR_EPS_F32: f32 = 1e-6
```
✅️完成 · f32 归一化判定零向量的阈值（长度小于它视为零向量，原样写回）。

```rust
transform_point(point: [f32; 3], matrix: &[[f32; 4]; 4]) -> [f32; 3]
```
✅️完成 · 变换单个 f32 点（齐次 w = 1，含透视除法；w = 0 时按 w = 1 处理）。

```rust
transform_points_into( points: &[[f32; 3]], matrix: &[[f32; 4]; 4], out: &mut [[f32; 3]], ) -> MathResult<()>
```
✅️完成 · 批量变换 f32 点并写入 `out`（长度必须一致，零分配）。

```rust
matmul4_into(rows: &[f32], matrix: &[[f32; 4]; 4], out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 批量 `(N,4) × (4,4)` 行向量乘矩阵（不含透视除法），写入 `out`（零分配）。  `rows` 与 `out` 长度必须相等且是 4 的倍数（行主序连续存放）。

```rust
add_into(lhs: &[f32], rhs: &[f32], out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 逐元素 f32 加法并写入 `out`（三者长度一致，零分配）。

```rust
clip_into(src: &[f32], low: f32, high: f32, out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 逐元素 f32 裁剪到 `[low, high]` 并写入 `out`（零分配；NaN 输入原样保留）。

```rust
dot4_rows_into(rows: &[f32], axis: [f32; 4], out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 批量逐行 4 元素点积：`rows` 为 `(N,4)` 行主序，`out` 为 `N` 个结果（零分配）。

```rust
dot_f32_slice(lhs: &[f32], rhs: &[f32]) -> MathResult<f32>
```
✅️完成 · 一维点积（长度一致，零分配）：8 路独立累加打破串行依赖，最后树形归约。

```rust
normalize_vector(v: [f32; 3]) -> Option<[f32; 3]>
```
✅️完成 · 归一化单个 f32 三维向量；长度小于 [`SINGULAR_EPS_F32`] 返回 `None`。  先按最大分量缩放再求模，避免 `x²+y²+z²` 在 1e20 量级溢出成 inf。

```rust
normalize_points_into(points: &[[f32; 3]], out: &mut [[f32; 3]]) -> MathResult<()>
```
✅️完成 · 批量归一化 f32 点并写入 `out`（长度必须一致；零向量原样写回，零分配）。

```rust
sqrt_into(src: &[f32], out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 逐元素 f32 平方根并写入 `out`（长度一致，零分配；负数得 NaN）。

```rust
rsqrt_into(src: &[f32], out: &mut [f32]) -> MathResult<()>
```
✅️完成 · 逐元素 f32 平方根倒数 `1 / √x` 并写入 `out`（长度一致，零分配）。  无分支写法（`1.0 / v.sqrt()`），保持 IEEE 语义（0 → +inf，负数 → NaN）， 便于编译器自动向量化为 `vsqrtps` + `vdivps`。

