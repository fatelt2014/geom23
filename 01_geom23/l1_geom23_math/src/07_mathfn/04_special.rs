#![allow(clippy::excessive_precision)] // Lanczos 系数按文献原样保留，不做手工截断

//! 特殊函数（大模块 7 的第四块）：误差函数与 Gamma 族。
//!
//! 零依赖前提下自己实现，精度对齐 double 级（erf/erfc 相对误差 ≲ 1e-15，lgamma 绝对误差 ≲ 1e-14）：
//! - `erf/erfc`：正则化不完全 Gamma `P(½, x²)` / `Q(½, x²)`——小参数走级数、大参数走 Lentz 连分式
//!   （Numerical Recipes 口径）；`erfc` 直接求 `Q`，不走 `1 - erf`（大参数不丢相对精度）；
//! - `gamma/lgamma`：Lanczos g = 7、n = 9；`lgamma` 直接在对数域求值（大参数不溢出，
//!   `lgamma(1000)` 仍有限；`gamma` 在大参数段改走 `exp(lgamma)`，不再出现 `inf * 0 = NaN`）；
//! - `beta`：正参数走 `exp(lgamma(a) + lgamma(b) - lgamma(a + b))`，避免中间溢出。

use std::f64::consts::{PI, SQRT_2};

use crate::array::Array;
use crate::ufunc::map_unary;

/// Lanczos 系数（g = 7）。
const LANCZOS: [f64; 9] = [
    0.999_999_999_999_809_93,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_13,
    -176.615_029_162_140_59,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];

/// 级数 / 连分式迭代上限（f64 下 300 步内必收敛）。
const SERIES_MAX_ITER: usize = 300;

/// Lentz 连分式的防零下限。
const FPMIN: f64 = f64::MIN_POSITIVE / f64::EPSILON;

/// 正则化下不完全 Gamma `P(a, x)`（`a > 0`，`x >= 0`）。
fn gamma_p(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else if x < a + 1.0 {
        gamma_p_series(a, x)
    } else {
        1.0 - gamma_q_cf(a, x)
    }
}

/// 正则化上不完全 Gamma `Q(a, x) = 1 - P(a, x)`（`a > 0`，`x >= 0`）。
fn gamma_q(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        1.0
    } else if x < a + 1.0 {
        1.0 - gamma_p_series(a, x)
    } else {
        gamma_q_cf(a, x)
    }
}

/// `P(a, x)` 的级数展开（`x < a + 1` 时收敛快、各项同号不抵消）。
fn gamma_p_series(a: f64, x: f64) -> f64 {
    let mut ap = a;
    let mut sum = 1.0 / a;
    let mut del = sum;
    for _ in 0..SERIES_MAX_ITER {
        ap += 1.0;
        del *= x / ap;
        sum += del;
        if del.abs() <= sum.abs() * f64::EPSILON {
            break;
        }
    }
    sum * (-x + a * x.ln() - lgamma_scalar(a)).exp()
}

/// `Q(a, x)` 的 Lentz 连分式（`x >= a + 1` 时收敛快）。
fn gamma_q_cf(a: f64, x: f64) -> f64 {
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / FPMIN;
    let mut d = 1.0 / b;
    let mut h = d;
    for step in 1..=SERIES_MAX_ITER {
        let i = step as f64;
        let an = -i * (i - a);
        b += 2.0;
        d = an * d + b;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = b + an / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() <= f64::EPSILON {
            break;
        }
    }
    (-x + a * x.ln() - lgamma_scalar(a)).exp() * h
}

/// 误差函数 `erf(x)`。
pub fn erf_scalar(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return x;
    }
    let ax = x.abs();
    // erf(6) = 1 - 2.2e-17，在 f64 里已等于 1。
    if ax >= 6.0 {
        return x.signum();
    }
    x.signum() * gamma_p(0.5, ax * ax)
}

/// 互补误差函数 `erfc(x) = 1 - erf(x)`。
///
/// 大正数直接求 `Q(½, x²)` 保留相对精度；负数一侧用 `erfc(-y) = 1 + erf(y)`。
pub fn erfc_scalar(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x < 0.0 {
        let y = -x;
        return if y >= 6.0 { 2.0 } else { 1.0 + erf_scalar(y) };
    }
    if x == 0.0 {
        return 1.0;
    }
    // erfc(27.3) 已小于 f64 最小次正规数。
    if x > 27.3 {
        return 0.0;
    }
    gamma_q(0.5, x * x)
}

/// Gamma 函数（负整数与 0 处返回 NaN）。
pub fn gamma_scalar(x: f64) -> f64 {
    if x.is_nan() || x == f64::NEG_INFINITY {
        return f64::NAN;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    if x <= 0.0 && x.fract() == 0.0 {
        return f64::NAN;
    }
    if x >= 0.5 {
        // 大参数段在指数域整体求值，避免 t^(x-0.5) 先溢出成 inf 再乘 0。
        return lgamma_positive(x).exp();
    }
    // 反射公式：Γ(x)Γ(1-x) = π / sin(πx)
    PI / ((PI * x).sin() * gamma_scalar(1.0 - x))
}

/// 正半轴上的 `ln Γ(x)`（Lanczos 对数式，`x >= 0.5`）。
fn lgamma_positive(x: f64) -> f64 {
    let shifted = x - 1.0;
    let mut acc = LANCZOS[0];
    for (index, &coefficient) in LANCZOS.iter().enumerate().skip(1) {
        acc += coefficient / (shifted + index as f64);
    }
    let t = shifted + 7.5;
    0.5 * (2.0 * PI).ln() + (shifted + 0.5) * t.ln() - t + acc.ln()
}

/// Gamma 函数的自然对数，`ln|Γ(x)|`。
///
/// 负半轴用反射式 `ln|Γ(x)| = ln(π / |sin(πx)|) - ln|Γ(1-x)|`；非正整点返回 `+inf`。
pub fn lgamma_scalar(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    if x <= 0.0 && x.fract() == 0.0 {
        return f64::INFINITY;
    }
    if x < 0.5 {
        let sin_abs = (PI * x).sin().abs();
        return (PI / sin_abs).ln() - lgamma_scalar(1.0 - x);
    }
    lgamma_positive(x)
}

/// Beta 函数 `B(a, b) = Γ(a)Γ(b)/Γ(a+b)`。
///
/// 正参数走对数域（`exp(lgamma(a) + lgamma(b) - lgamma(a+b))`），大参数不经过中间溢出；
/// 其余情况退回 Gamma 直乘（结果按 Gamma 的符号/NaN 语义走）。
pub fn beta_scalar(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a > 0.0 && b > 0.0 {
        return (lgamma_scalar(a) + lgamma_scalar(b) - lgamma_scalar(a + b)).exp();
    }
    gamma_scalar(a) * gamma_scalar(b) / gamma_scalar(a + b)
}

/// 逐元素 `erf`。
pub fn erf(array: &Array) -> Array {
    map_unary(array, erf_scalar)
}

/// 逐元素 `erfc`。
pub fn erfc(array: &Array) -> Array {
    map_unary(array, erfc_scalar)
}

/// 逐元素 `gamma`。
pub fn gamma(array: &Array) -> Array {
    map_unary(array, gamma_scalar)
}

/// 逐元素 `lgamma`。
pub fn lgamma(array: &Array) -> Array {
    map_unary(array, lgamma_scalar)
}

/// 标准正态分布的累积分布 `Φ(x) = erfc(-x/√2)/2`（统计与图表用）。
pub fn norm_cdf_scalar(x: f64) -> f64 {
    0.5 * erfc_scalar(-x / SQRT_2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
        (actual - expected).abs() <= tolerance * expected.abs().max(1.0)
    }

    #[test]
    fn erf_matches_reference_values() {
        assert!(erf_scalar(0.0).abs() < 1e-16);
        assert!(close(erf_scalar(0.5), 0.520_499_877_813_046_5, 1e-15));
        assert!(close(erf_scalar(1.0), 0.842_700_792_949_714_9, 1e-15));
        assert!(close(erf_scalar(2.0), 0.995_322_265_018_952_7, 1e-15));
        assert!(close(erf_scalar(-2.0), -0.995_322_265_018_952_7, 1e-15));
        assert_eq!(erf_scalar(6.0), 1.0);
    }

    #[test]
    fn erfc_keeps_relative_accuracy_in_the_tail() {
        assert!(close(erfc_scalar(0.0), 1.0, 1e-15));
        assert!(close(erfc_scalar(1.0), 0.157_299_207_050_285_14, 1e-15));
        assert!(close(erfc_scalar(3.0), 2.209_049_699_858_544e-5, 1e-13));
        assert!(close(erfc_scalar(10.0), 2.088_487_583_762_544_7e-45, 1e-13));
        assert!(close(erfc_scalar(-3.0), 1.999_977_909_503_001_4, 1e-15));
        assert!(erfc_scalar(28.0) == 0.0);
        // 与 erf 互补：小参数处 1 - erf 与 erfc 一致。
        for x in [0.0, 0.3, 1.2, 2.5] {
            let lhs = 1.0 - erf_scalar(x);
            assert!((lhs - erfc_scalar(x)).abs() < 1e-15, "x = {x}");
        }
    }

    #[test]
    fn gamma_matches_factorials_and_survives_large_arguments() {
        assert!(close(gamma_scalar(0.5), PI.sqrt(), 1e-14));
        assert!(close(gamma_scalar(5.0), 24.0, 1e-13));
        assert!(close(gamma_scalar(0.5 + 1.0), 0.5 * PI.sqrt(), 1e-13));
        assert!(close(gamma_scalar(-0.5), -2.0 * PI.sqrt(), 1e-13));
        assert!(gamma_scalar(0.0).is_nan());
        assert!(gamma_scalar(-3.0).is_nan());
        // 大参数：以前 t^(x-0.5) 先溢出会得到 NaN，现在应是有限值且与已知值一致。
        assert!(close(gamma_scalar(100.0), 9.332_621_544_394_415e155, 1e-12));
        assert!(close(gamma_scalar(171.0), 7.257_415_615_307_999e306, 1e-12));
        assert!(gamma_scalar(172.0).is_infinite());
    }

    #[test]
    fn lgamma_is_finite_beyond_the_gamma_overflow_line() {
        assert!(close(lgamma_scalar(0.5), 0.572_364_942_924_700_1, 1e-14));
        assert!(close(lgamma_scalar(1.0), 0.0, 1e-14));
        assert!(close(lgamma_scalar(6.0), 120.0_f64.ln(), 1e-14));
        assert!(close(lgamma_scalar(-0.5), 1.265_512_123_484_645_4, 1e-13));
        assert!(close(lgamma_scalar(1000.0), 5_905.220_423_209_181, 1e-14));
        assert!(lgamma_scalar(0.0).is_infinite());
        assert!(lgamma_scalar(-2.0).is_infinite());
        assert!(lgamma_scalar(f64::NAN).is_nan());
    }

    #[test]
    fn beta_stays_in_the_log_domain_for_positive_arguments() {
        assert!(close(beta_scalar(2.0, 3.0), 1.0 / 12.0, 1e-13));
        assert!(close(beta_scalar(0.5, 0.5), PI, 1e-13));
        // B(100, 100) 极小但不为 0（直乘 Gamma 不会溢出，但会把精度打薄）。
        let tiny = beta_scalar(100.0, 100.0);
        assert!(tiny > 0.0 && tiny < 1e-59, "{tiny}");
        assert!(beta_scalar(f64::NAN, 1.0).is_nan());
    }

    #[test]
    fn norm_cdf_is_centred_and_accurate() {
        assert!(close(norm_cdf_scalar(0.0), 0.5, 1e-15));
        assert!(close(norm_cdf_scalar(1.96), 0.975_002_104_851_780_1, 1e-10));
        assert!(close(
            norm_cdf_scalar(-1.0),
            0.158_655_253_931_457_05,
            1e-13
        ));
        assert!(norm_cdf_scalar(10.0) == 1.0);
    }
}
