// 代码风格鸿蒙化
// USD 未涉及：数据文件只产出数值（曲线 / 散点 / 柱值 / 螺旋点列），不碰 USD 场景。
//! 是什么：**最复杂 viz 案例**的全部数据（只产出数值，不碰图表配置与窗口）。
//!
//! | 函数 | 产出 |
//! | --- | --- |
//! | [`sine`] / [`cosine`] / [`half_sine`] | 100 个点的曲线 `(x, y)`，`x ∈ [0, 2π]` |
//! | [`scatter_points`] | 50 个带确定性噪声的点 `(x, y)`（趋势 `y = 0.5 x + 2`） |
//! | [`fit_line`] | 与散点同趋势的拟合直线 `(x, y)`（两个端点） |
//! | [`bars`] | 两组各 8 个柱值 `[A, B]`（配 [`bar_x`] / [`BAR_LABELS`]） |
//! | [`step`] | 阶梯数据 `(x, y)`（8 个台阶锚点） |
//! | [`area`] | 面积数据 `(x, y)`（40 个点，恒为正） |
//! | [`exponential`] / [`log_curve`] | 对数横轴用的两条曲线 `2^x` / `ln x`（`x ∈ [1.5, 12]` 对数等距 60 点） |
//! | [`helix`] | 三维螺旋线 200 个点 `[x, y, z]` |
//! | [`large_curves`] | 大数据量视图：20 条曲线，每条 10000 个点 |
//!
//! 所有数据都是确定性生成（无随机种子输入）；任何修改都应保持表里的点数 / 条数不变
//! （`tests.rs` 会逐项检查）。

use std::f64::consts::PI;

/// 基础曲线点数（`sine` / `cosine` / `half_sine` 各 100 个点）。
pub const CURVE_POINTS: usize = 100;
/// 散点点数（[`scatter_points`]）。
pub const SCATTER_POINTS: usize = 50;
/// 柱状图每组柱数（[`bars`] 两组各 8 个值）。
pub const BAR_COUNT: usize = 8;
/// 柱状图分类标签（8 个类别，横轴为分带轴）。
pub const BAR_LABELS: [&str; BAR_COUNT] = [
    "1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月",
];
/// 三维螺旋点数（[`helix`]）。
pub const HELIX_POINTS: usize = 200;
/// 大数据量视图曲线条数（[`large_curves`]）。
pub const LARGE_CURVE_COUNT: usize = 20;
/// 大数据量视图每条曲线的点数（[`large_curves`]）。
pub const LARGE_POINTS_PER_CURVE: usize = 10_000;

/// 对数横轴曲线的点数（[`exponential`] / [`log_curve`]）。
const LOG_AXIS_POINTS: usize = 60;

/// 等距采样：`[start, end]` 上 `count` 个点（`count == 1` 时只取 `start`）。
fn linspace(start: f64, end: f64, count: usize) -> Vec<f64> {
    match count {
        0 => Vec::new(),
        1 => vec![start],
        _ => (0..count)
            .map(|index| start + (end - start) * index as f64 / (count - 1) as f64)
            .collect(),
    }
}

/// 对数等距采样：`[start, end]`（均为正）上 `count` 个点（几何级数）。
fn logspace(start: f64, end: f64, count: usize) -> Vec<f64> {
    match count {
        0 => Vec::new(),
        1 => vec![start],
        _ => {
            let ratio = (end / start).powf(1.0 / (count - 1) as f64);
            (0..count)
                .map(|index| start * ratio.powi(index as i32))
                .collect()
        }
    }
}

/// 曲线横坐标：`[0, 2π]` 上 100 个等距点（三条基础曲线共用）。
fn curve_x() -> Vec<f64> {
    linspace(0.0, 2.0 * PI, CURVE_POINTS)
}

/// 正弦曲线 `y = sin x`：100 个点（`x ∈ [0, 2π]`）。
#[must_use]
pub fn sine() -> (Vec<f64>, Vec<f64>) {
    let xs = curve_x();
    let ys = xs.iter().map(|x| x.sin()).collect();
    (xs, ys)
}

/// 余弦曲线 `y = cos x`：100 个点（`x ∈ [0, 2π]`）。
#[must_use]
pub fn cosine() -> (Vec<f64>, Vec<f64>) {
    let xs = curve_x();
    let ys = xs.iter().map(|x| x.cos()).collect();
    (xs, ys)
}

/// 半幅正弦 `y = 0.5 sin x`：100 个点（`x ∈ [0, 2π]`）。
#[must_use]
pub fn half_sine() -> (Vec<f64>, Vec<f64>) {
    let xs = curve_x();
    let ys = xs.iter().map(|x| 0.5 * x.sin()).collect();
    (xs, ys)
}

/// 线性同余伪随机数（确定性噪声；与平台 / 标准库版本无关）。
struct Lcg(u64);

impl Lcg {
    /// 固定种子起序。
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// 下一个 `[0, 1)` 均匀分布的数。
    fn next_unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1_u64 << 53) as f64)
    }
}

/// 散点横坐标范围：`[0, 9.8]`（50 个点等距，间距 0.2）。
const SCATTER_X_END: f64 = 9.8;
/// 散点趋势线斜率。
pub const FIT_SLOPE: f64 = 0.5;
/// 散点趋势线截距。
pub const FIT_INTERCEPT: f64 = 2.0;

/// 50 个带确定性噪声的散点：`x` 等距 `0..=9.8`，`y = 0.5 x + 2 + 噪声`（噪声幅值 ±0.8）。
#[must_use]
pub fn scatter_points() -> (Vec<f64>, Vec<f64>) {
    let xs = linspace(0.0, SCATTER_X_END, SCATTER_POINTS);
    let mut rng = Lcg::new(0x5EED_1234_ABCD_9876);
    let ys = xs
        .iter()
        .map(|x| {
            let noise = (rng.next_unit() * 2.0 - 1.0) * 0.8;
            FIT_SLOPE * x + FIT_INTERCEPT + noise
        })
        .collect();
    (xs, ys)
}

/// 拟合直线 `y = 0.5 x + 2`：覆盖散点横坐标范围的两个端点。
#[must_use]
pub fn fit_line() -> (Vec<f64>, Vec<f64>) {
    let xs = vec![0.0, SCATTER_X_END];
    let ys = xs.iter().map(|x| FIT_SLOPE * x + FIT_INTERCEPT).collect();
    (xs, ys)
}

/// 柱状图横坐标：`0..8`（8 个分带位置，配 [`BAR_LABELS`] 使用）。
#[must_use]
pub fn bar_x() -> Vec<f64> {
    (0..BAR_COUNT).map(|index| index as f64).collect()
}

/// 柱状图数值：两组各 8 个值，`[A 组, B 组]`。
#[must_use]
pub fn bars() -> [Vec<f64>; 2] {
    [
        vec![42.0, 58.0, 47.0, 63.0, 71.0, 55.0, 66.0, 52.0],
        vec![36.0, 49.0, 62.0, 54.0, 48.0, 68.0, 45.0, 59.0],
    ]
}

/// 阶梯数据：8 个台阶锚点 `(x, y)`（绘制时每段先水平后竖直）。
#[must_use]
pub fn step() -> (Vec<f64>, Vec<f64>) {
    let xs = vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let ys = vec![1.0, 3.0, 2.0, 5.0, 4.0, 6.0, 5.0, 7.0];
    (xs, ys)
}

/// 面积数据：40 个点，`y = 2 + sin x + 0.4 cos 2x`（恒为正，填充在曲线与零线之间）。
#[must_use]
pub fn area() -> (Vec<f64>, Vec<f64>) {
    let xs = linspace(0.0, 6.0, 40);
    let ys = xs
        .iter()
        .map(|x| 2.0 + x.sin() + 0.4 * (2.0 * x).cos())
        .collect();
    (xs, ys)
}

/// 对数横轴左轴曲线：`y = 2^x`，横坐标在 `[1.5, 12]` 上对数等距取 60 点（`y ∈ [2.83, 4096]`）。
#[must_use]
pub fn exponential() -> (Vec<f64>, Vec<f64>) {
    let xs = logspace(1.5, 12.0, LOG_AXIS_POINTS);
    let ys = xs.iter().map(|x| 2_f64.powf(*x)).collect();
    (xs, ys)
}

/// 对数横轴右轴曲线：`y = ln x`，横坐标在 `[1.5, 12]` 上对数等距取 60 点（`y ∈ [0.41, 2.48]`，恒为正）。
#[must_use]
pub fn log_curve() -> (Vec<f64>, Vec<f64>) {
    let xs = logspace(1.5, 12.0, LOG_AXIS_POINTS);
    let ys = xs.iter().map(|x| x.ln()).collect();
    (xs, ys)
}

/// 三维螺旋线：200 个点 `[cos t, sin t, t / (2π)]`，`t ∈ [0, 6π]`（半径 1、高 3）。
#[must_use]
pub fn helix() -> Vec<[f64; 3]> {
    let ts = linspace(0.0, 6.0 * PI, HELIX_POINTS);
    ts.iter()
        .map(|t| [t.cos(), t.sin(), t / (2.0 * PI)])
        .collect()
}

/// 大数据量视图的数据：20 条曲线，每条 10000 个点 `(x, y)`。
///
/// 横坐标统一取 `[0, 4π]` 上 10000 个等距点；第 `i` 条曲线
/// `y = 偏移_i + 幅值_i · sin(x + 相位_i) + 0.15 cos(3x + 相位_i)`，
/// 偏移 `(i - 9.5) · 0.35`、幅值 `0.6 + 0.04 i`、相位 `i · π / 10`，让 20 条曲线在纵向上错开可辨。
#[must_use]
pub fn large_curves() -> Vec<(Vec<f64>, Vec<f64>)> {
    let xs = linspace(0.0, 4.0 * PI, LARGE_POINTS_PER_CURVE);
    (0..LARGE_CURVE_COUNT)
        .map(|curve| {
            let phase = curve as f64 * PI / 10.0;
            let amplitude = 0.6 + 0.04 * curve as f64;
            let offset = (curve as f64 - 9.5) * 0.35;
            let ys = xs
                .iter()
                .map(|x| offset + amplitude * (x + phase).sin() + 0.15 * (3.0 * x + phase).cos())
                .collect();
            (xs.clone(), ys)
        })
        .collect()
}
