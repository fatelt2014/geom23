//! 多项式（`数学库.md` 第 13 项，原后置、现补齐）。
//!
//! 系数**升幂**存放（常数项在 `[0]`），与 NumPy `poly1d` 一致：
//! `p(x) = c0 + c1·x + … + cn·xⁿ`。求根走 Durand–Kerner 迭代（复数域全覆盖），
//! 拟合走 Vandermonde + 伪逆最小二乘。

use crate::complex::Complex;
use crate::error::{MathError, MathResult};

/// 用 Horner 法求值；空系数返回 0。
pub fn eval(coefficients: &[f64], x: f64) -> f64 {
    let mut acc = 0.0;
    for &c in coefficients.iter().rev() {
        acc = acc * x + c;
    }
    acc
}

/// 复变量求值。
pub fn eval_complex(coefficients: &[f64], x: Complex) -> Complex {
    let mut acc = Complex::ZERO;
    for &c in coefficients.iter().rev() {
        acc = acc * x + Complex::new(c, 0.0);
    }
    acc
}

/// 批量求值。
pub fn eval_many(coefficients: &[f64], xs: &[f64]) -> Vec<f64> {
    xs.iter().map(|&x| eval(coefficients, x)).collect()
}

/// 去掉最高位的 0 系数（保留至少一项）。
pub fn trim(coefficients: &[f64]) -> Vec<f64> {
    let mut out = coefficients.to_vec();
    while out.len() > 1 && out.last() == Some(&0.0) {
        out.pop();
    }
    if out.is_empty() {
        out.push(0.0);
    }
    out
}

/// 次数（`trim` 后的最高次幂）。
pub fn degree(coefficients: &[f64]) -> usize {
    trim(coefficients).len().saturating_sub(1)
}

/// 导数。
pub fn derivative(coefficients: &[f64]) -> Vec<f64> {
    if coefficients.len() <= 1 {
        return vec![0.0];
    }
    coefficients
        .iter()
        .enumerate()
        .skip(1)
        .map(|(power, &c)| c * power as f64)
        .collect()
}

/// 积分（`constant` 为积分常数，落在常数项）。
pub fn integral(coefficients: &[f64], constant: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(coefficients.len() + 1);
    out.push(constant);
    for (power, &c) in coefficients.iter().enumerate() {
        out.push(c / (power + 1) as f64);
    }
    out
}

/// 相加（长度按较长者，缺项补 0）。
pub fn add(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    let len = lhs.len().max(rhs.len());
    (0..len)
        .map(|i| lhs.get(i).copied().unwrap_or(0.0) + rhs.get(i).copied().unwrap_or(0.0))
        .collect()
}

/// 相乘（卷积）。
pub fn mul(lhs: &[f64], rhs: &[f64]) -> Vec<f64> {
    if lhs.is_empty() || rhs.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0.0f64; lhs.len() + rhs.len() - 1];
    for (i, &a) in lhs.iter().enumerate() {
        for (j, &b) in rhs.iter().enumerate() {
            out[i + j] += a * b;
        }
    }
    out
}

/// 求根（Durand–Kerner，复数域）；零多项式返回空表。
pub fn roots(coefficients: &[f64]) -> MathResult<Vec<Complex>> {
    let coeffs = trim(coefficients);
    if coeffs.iter().any(|v| !v.is_finite()) {
        return Err(MathError::NotFinite);
    }
    if coeffs.len() < 2 {
        return Ok(Vec::new());
    }
    let order = coeffs.len() - 1;
    let lead = coeffs[order];
    let monic: Vec<f64> = coeffs.iter().map(|c| c / lead).collect();

    // 初始猜测取 (0.4 + 0.9i)^k，彼此不重合，收敛快。
    let seed = Complex::new(0.4, 0.9);
    let mut guess: Vec<Complex> = (0..order)
        .map(|k| seed.pow(Complex::new(k as f64, 0.0)))
        .collect();

    for _ in 0..512 {
        let mut shift = 0.0f64;
        for i in 0..order {
            let zi = guess[i];
            let value = eval_complex(&monic, zi);
            let mut denominator = Complex::ONE;
            for (j, other) in guess.iter().enumerate() {
                if i != j {
                    denominator = denominator * (zi - *other);
                }
            }
            if denominator.abs() < 1e-300 {
                continue;
            }
            let delta = value / denominator;
            guess[i] = zi - delta;
            shift = shift.max(delta.abs());
        }
        if shift < 1e-14 {
            break;
        }
    }
    Ok(guess)
}

/// 由根反构系数（升幂，首项为 1）：逐次乘 `(x - root)`。
pub fn from_roots(values: &[Complex]) -> Vec<Complex> {
    let mut coeffs = vec![Complex::ONE];
    for &root in values {
        let mut next = vec![Complex::ZERO; coeffs.len() + 1];
        for (power, &c) in coeffs.iter().enumerate() {
            next[power] = next[power] + (c * root).scale(-1.0);
            next[power + 1] = next[power + 1] + c;
        }
        coeffs = next;
    }
    coeffs
}

/// 最小二乘多项式拟合（升幂系数，`degree + 1` 项）。
pub fn polyfit(xs: &[f64], ys: &[f64], degree: usize) -> MathResult<Vec<f64>> {
    if xs.len() != ys.len() || xs.is_empty() {
        return Err(MathError::ShapeMismatch {
            lhs: vec![xs.len()],
            rhs: vec![ys.len()],
        });
    }
    if xs.len() < degree + 1 {
        return Err(MathError::InvalidShape(vec![xs.len(), degree + 1]));
    }
    let rows = xs.len();
    let cols = degree + 1;
    let mut vandermonde = vec![0.0f64; rows * cols];
    for (row, &x) in xs.iter().enumerate() {
        let mut power = 1.0;
        for col in 0..cols {
            vandermonde[row * cols + col] = power;
            power *= x;
        }
    }
    let matrix = crate::array::Array::from_vec(vec![rows, cols], vandermonde)?;
    crate::decompose::lstsq(&matrix, ys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_and_calculus() {
        // p(x) = 1 + 2x + 3x²
        let p = [1.0, 2.0, 3.0];
        assert_eq!(eval(&p, 2.0), 17.0);
        assert_eq!(derivative(&p), vec![2.0, 6.0]);
        assert_eq!(integral(&p, 0.0), vec![0.0, 1.0, 1.0, 1.0]);
        assert_eq!(degree(&[0.0, 0.0, 0.0]), 0);
        assert_eq!(add(&[1.0, 1.0], &[1.0]), vec![2.0, 1.0]);
        assert_eq!(mul(&[1.0, 1.0], &[1.0, -1.0]), vec![1.0, 0.0, -1.0]);
    }

    #[test]
    fn roots_of_quadratic() {
        // x² - 3x + 2 = (x-1)(x-2)
        let found = roots(&[2.0, -3.0, 1.0]).unwrap();
        assert_eq!(found.len(), 2);
        let mut reals: Vec<f64> = found.iter().map(|c| c.re).collect();
        reals.sort_by(f64::total_cmp);
        assert!((reals[0] - 1.0).abs() < 1e-8);
        assert!((reals[1] - 2.0).abs() < 1e-8);
        for c in &found {
            assert!(c.im.abs() < 1e-8);
        }
    }

    #[test]
    fn roots_of_cubic_with_complex_pair() {
        // x³ - 1 = 0
        let found = roots(&[-1.0, 0.0, 0.0, 1.0]).unwrap();
        assert_eq!(found.len(), 3);
        let real_count = found.iter().filter(|c| c.im.abs() < 1e-9).count();
        assert_eq!(real_count, 1);
        for c in &found {
            assert!(eval_complex(&[-1.0, 0.0, 0.0, 1.0], *c).abs() < 1e-8);
        }
    }

    #[test]
    fn polyfit_recovers_line() {
        let xs = [-1.0, 0.0, 1.0, 2.0, 3.0];
        let ys: Vec<f64> = xs.iter().map(|x| 3.0 + 2.0 * x).collect();
        let coeffs = polyfit(&xs, &ys, 1).unwrap();
        assert!((coeffs[0] - 3.0).abs() < 1e-9);
        assert!((coeffs[1] - 2.0).abs() < 1e-9);
        assert!(polyfit(&xs, &ys, 9).is_err());
    }

    #[test]
    fn from_roots_rebuilds_coefficients() {
        let values = [Complex::new(1.0, 0.0), Complex::new(2.0, 0.0)];
        let coeffs = from_roots(&values);
        // (x-1)(x-2) = 2 - 3x + x²
        assert!(coeffs[0].approx_eq(Complex::new(2.0, 0.0)));
        assert!(coeffs[1].approx_eq(Complex::new(-3.0, 0.0)));
        assert!(coeffs[2].approx_eq(Complex::ONE));
        // 与求根互逆
        let real: Vec<f64> = coeffs.iter().map(|c| c.re).collect();
        let found = roots(&real).unwrap();
        assert_eq!(found.len(), 2);
        let mut reals: Vec<f64> = found.iter().map(|c| c.re).collect();
        reals.sort_by(f64::total_cmp);
        assert!((reals[0] - 1.0).abs() < 1e-8);
        assert!((reals[1] - 2.0).abs() < 1e-8);
    }
}
