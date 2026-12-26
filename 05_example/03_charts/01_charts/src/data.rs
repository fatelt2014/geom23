// 代码风格鸿蒙化
// USD 未涉及：数据层只产出数值（采样点、固定种子噪声、螺旋线坐标），不碰 USD 场景。
//! 是什么：两个案例的**数据**——只产出数值，不引用其他案例文件、不建图表、不碰窗口：
//!
//! | 案例 | 面板 / 图 | 数据 |
//! | --- | --- | --- |
//! | 最小案例 | 一条曲线 | `x` 取 `0..=2π` 等距 100 点，`y = sin(x)` |
//! | 综合案例 | 多条折线 | `x` 同上：`sin(x)` / `cos(x)` / `0.5 sin(x)` |
//! | 综合案例 | 散点 + 拟合直线 | 50 个点：`x` 在 `0..=10` 等距，`y = x/2 + 噪声`（固定种子，噪声在 `[-0.5, 0.5)`）；拟合直线 `y = x/2` |
//! | 综合案例 | 对数坐标 | `x` 取 `1..=10` 整数，`y = 2^x`（全正，适合对数纵轴） |
//! | 综合案例 | 柱状 | 两组各 5 个值：`A = [3 5 2 7 4]`、`B = [2 4 6 1 3]`，`x = 0..=4` 类目下标 |
//! | 综合案例 | 双纵轴 | `x` 取 `0..=10` 整数，左轴 `y = x²`，右轴 `y = √x` |
//! | 综合案例 | 三维曲线 | `t` 取 `0..=6π` 等距 200 点：`[cos t, sin t, t / (3π)]` |
//!
//! 参数和返回：每个函数返回 `Vec<f64>`（或三维点 `Vec<[f64; 3]>`、常量表）；同一函数每次返回同一列数值。

use std::f64::consts::{PI, TAU};

/// 折线采样点数（最小案例与综合案例的折线面板共用 `x`：`0..=2π` 等距 100 点）。
pub const LINE_POINTS: usize = 100;
/// 散点面板的点数。
pub const SCATTER_POINTS: usize = 50;
/// 散点噪声的固定种子（SplitMix64；每次生成同一组噪声，便于对照）。
pub const NOISE_SEED: u64 = 0x9E37_79B9_7F4A_7C15;
/// 三维螺旋线的点数（`t` 在 `0..=6π` 上等距 200 个点）。
pub const SPIRAL_POINTS: usize = 200;
/// 柱状图第一组 A 的 5 个值。
pub const BAR_A: [f64; 5] = [3.0, 5.0, 2.0, 7.0, 4.0];
/// 柱状图第二组 B 的 5 个值。
pub const BAR_B: [f64; 5] = [2.0, 4.0, 6.0, 1.0, 3.0];
/// 柱状图 5 个类目的刻度名。
pub const BAR_LABELS: [&str; 5] = ["1", "2", "3", "4", "5"];

fn linspace(start: f64, end: f64, count: usize) -> Vec<f64> {
    (0..count)
        .map(|index| start + (end - start) * index as f64 / (count - 1) as f64)
        .collect()
}

/// 折线 `x`：`0..=2π` 等距 100 点（最小案例的 `sin(x)` 与综合案例折线面板共用）。
#[must_use]
pub fn line_x() -> Vec<f64> {
    linspace(0.0, TAU, LINE_POINTS)
}

/// `y = sin(x)`（最小案例的唯一曲线；综合案例折线面板第一条）。
#[must_use]
pub fn sine() -> Vec<f64> {
    line_x().into_iter().map(f64::sin).collect()
}

/// `y = cos(x)`（综合案例折线面板第二条）。
#[must_use]
pub fn cosine() -> Vec<f64> {
    line_x().into_iter().map(f64::cos).collect()
}

/// `y = 0.5 sin(x)`（综合案例折线面板第三条）。
#[must_use]
pub fn half_sine() -> Vec<f64> {
    line_x().into_iter().map(|x| 0.5 * x.sin()).collect()
}

/// SplitMix64 固定种子伪随机数（`0..1`）：同一初始状态每次生成同一列。
fn next_unit(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// 散点面板的 `x`：`0..=10` 等距 50 点。
#[must_use]
pub fn scatter_x() -> Vec<f64> {
    linspace(0.0, 10.0, SCATTER_POINTS)
}

/// 散点面板的 50 个噪声值（`[-0.5, 0.5)`，固定种子 `NOISE_SEED`）。
#[must_use]
pub fn scatter_noise() -> Vec<f64> {
    let mut state = NOISE_SEED;
    (0..SCATTER_POINTS)
        .map(|_| next_unit(&mut state) - 0.5)
        .collect()
}

/// 散点面板：`y = x / 2 + 噪声`（50 个点）。
#[must_use]
pub fn scatter_y() -> Vec<f64> {
    scatter_x()
        .into_iter()
        .zip(scatter_noise())
        .map(|(x, value)| x * 0.5 + value)
        .collect()
}

/// 拟合直线：`y = x / 2`（与散点同一组 `x`）。
#[must_use]
pub fn fit_y() -> Vec<f64> {
    scatter_x().into_iter().map(|x| x * 0.5).collect()
}

/// 对数坐标面板的 `x`：`1..=10` 整数。
#[must_use]
pub fn log_x() -> Vec<f64> {
    (1..=10).map(f64::from).collect()
}

/// 对数坐标面板的 `y = 2^x`（全正）。
#[must_use]
pub fn log_y() -> Vec<f64> {
    log_x().into_iter().map(|x| 2f64.powf(x)).collect()
}

/// 柱状图的 `x`：`0..=4` 类目下标。
#[must_use]
pub fn bar_x() -> Vec<f64> {
    (0..5).map(|index| index as f64).collect()
}

/// 柱状图第一组 A（与 [`bar_x`] 配对）。
#[must_use]
pub fn bar_a() -> Vec<f64> {
    BAR_A.to_vec()
}

/// 柱状图第二组 B（与 [`bar_x`] 配对）。
#[must_use]
pub fn bar_b() -> Vec<f64> {
    BAR_B.to_vec()
}

/// 双纵轴面板的 `x`：`0..=10` 整数。
#[must_use]
pub fn dual_x() -> Vec<f64> {
    (0..=10).map(f64::from).collect()
}

/// 双纵轴左轴：`y = x²`。
#[must_use]
pub fn dual_left() -> Vec<f64> {
    dual_x().into_iter().map(|x| x * x).collect()
}

/// 双纵轴右轴：`y = √x`。
#[must_use]
pub fn dual_right() -> Vec<f64> {
    dual_x().into_iter().map(f64::sqrt).collect()
}

/// 三维曲线面板：`t` 取 `0..=6π` 等距 200 点，`[cos t, sin t, t / (3π)]`。
#[must_use]
pub fn spiral_points() -> Vec<[f64; 3]> {
    let denominator = 3.0 * PI;
    (0..SPIRAL_POINTS)
        .map(|index| {
            let t = 6.0 * PI * index as f64 / (SPIRAL_POINTS - 1) as f64;
            [t.cos(), t.sin(), t / denominator]
        })
        .collect()
}
