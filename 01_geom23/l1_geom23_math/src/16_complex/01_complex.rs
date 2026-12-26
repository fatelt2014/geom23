//! 复数（原先后置项，按"数学模块全部完成"的口径补齐）：`Complex { re, im }` 与初等函数。
//!
//! 位置说明：复数不是独立"大分类"，但 FFT 与多项式求根都要它，所以单列一个文件夹，
//! 内部只放标量复数，数组层面的复数由 `fft` / `polynomial` 自己用 `Vec<Complex>` 处理。

use std::f64::consts::PI;

/// 标量复数。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    /// 实部。
    pub re: f64,
    /// 虚部。
    pub im: f64,
}

impl Complex {
    /// 零。
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };
    /// 一。
    pub const ONE: Self = Self { re: 1.0, im: 0.0 };
    /// 虚数单位。
    pub const I: Self = Self { re: 0.0, im: 1.0 };

    /// 构造。
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// 极坐标构造 `r·e^{iθ}`。
    pub fn from_polar(radius: f64, theta: f64) -> Self {
        let (s, c) = theta.sin_cos();
        Self {
            re: radius * c,
            im: radius * s,
        }
    }

    /// 模。
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// 模平方（避免开方）。
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    /// 幅角 `(-π, π]`。
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    /// 共轭。
    pub fn conj(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }

    /// 乘实数。
    pub fn scale(self, factor: f64) -> Self {
        Self {
            re: self.re * factor,
            im: self.im * factor,
        }
    }
}

impl core::ops::Add for Complex {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            re: self.re + other.re,
            im: self.im + other.im,
        }
    }
}

impl core::ops::Sub for Complex {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            re: self.re - other.re,
            im: self.im - other.im,
        }
    }
}

impl core::ops::Mul for Complex {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }
}

impl core::ops::Div for Complex {
    type Output = Self;

    /// 除；除数为 0 时按 IEEE 语义返回 NaN。
    ///
    /// 按模较大的一边做比值缩放（Smith 算法），避免 `c² + d²` 在分量很大/很小时溢出或下溢。
    fn div(self, other: Self) -> Self {
        let (a, b) = (self.re, self.im);
        let (c, d) = (other.re, other.im);
        if c.abs() >= d.abs() {
            let ratio = d / c;
            let denom = c + d * ratio;
            Self {
                re: (a + b * ratio) / denom,
                im: (b - a * ratio) / denom,
            }
        } else {
            let ratio = c / d;
            let denom = d + c * ratio;
            Self {
                re: (a * ratio + b) / denom,
                im: (b * ratio - a) / denom,
            }
        }
    }
}

impl core::ops::Neg for Complex {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            re: -self.re,
            im: -self.im,
        }
    }
}

impl Complex {
    /// 指数 `e^z = e^a·(cos b + i·sin b)`。
    pub fn exp(self) -> Self {
        Self::from_polar(self.re.exp(), self.im)
    }

    /// 自然对数（主值分支）。
    pub fn ln(self) -> Self {
        Self {
            re: self.abs().ln(),
            im: self.arg(),
        }
    }

    /// 幂 `z^w = e^{w·ln z}`。
    pub fn pow(self, exponent: Self) -> Self {
        if self == Self::ZERO {
            if exponent == Self::ZERO {
                return Self::ONE;
            }
            if exponent.re > 0.0 {
                return Self::ZERO;
            }
        }
        (exponent * self.ln()).exp()
    }

    /// 平方根（主值）。
    ///
    /// 按实部符号选稳定分支：实部为负时先算虚部再反推实部，避免 `radius + re` 的相消误差
    /// （例如 `sqrt(-1e10 + 1i)` 不会把实部算成 0）。
    pub fn sqrt(self) -> Self {
        let radius = self.abs();
        if radius == 0.0 {
            return Self::ZERO;
        }
        if self.re >= 0.0 {
            let real = ((radius + self.re) * 0.5).sqrt();
            let imag = if real == 0.0 {
                ((radius - self.re) * 0.5).sqrt() * if self.im < 0.0 { -1.0 } else { 1.0 }
            } else {
                self.im / (2.0 * real)
            };
            Self { re: real, im: imag }
        } else {
            let imag = ((radius - self.re) * 0.5).sqrt() * if self.im < 0.0 { -1.0 } else { 1.0 };
            let real = self.im.abs() / (2.0 * imag.abs());
            Self { re: real, im: imag }
        }
    }

    /// 正弦 `sin(a + bi) = sin a · cosh b + i · cos a · sinh b`。
    pub fn sin(self) -> Self {
        let (sin_a, cos_a) = self.re.sin_cos();
        Self {
            re: sin_a * self.im.cosh(),
            im: cos_a * self.im.sinh(),
        }
    }

    /// 余弦 `cos(a + bi) = cos a · cosh b − i · sin a · sinh b`。
    pub fn cos(self) -> Self {
        let (sin_a, cos_a) = self.re.sin_cos();
        Self {
            re: cos_a * self.im.cosh(),
            im: -sin_a * self.im.sinh(),
        }
    }

    /// 正切 `tan z = sin z / cos z`。
    pub fn tan(self) -> Self {
        self.sin() / self.cos()
    }

    /// 双曲正弦 `sinh(a + bi) = sinh a · cos b + i · cosh a · sin b`。
    pub fn sinh(self) -> Self {
        let (sin_b, cos_b) = self.im.sin_cos();
        Self {
            re: self.re.sinh() * cos_b,
            im: self.re.cosh() * sin_b,
        }
    }

    /// 双曲余弦 `cosh(a + bi) = cosh a · cos b + i · sinh a · sin b`。
    pub fn cosh(self) -> Self {
        let (sin_b, cos_b) = self.im.sin_cos();
        Self {
            re: self.re.cosh() * cos_b,
            im: self.re.sinh() * sin_b,
        }
    }

    /// 双曲正切 `tanh z = sinh z / cosh z`。
    pub fn tanh(self) -> Self {
        self.sinh() / self.cosh()
    }

    /// 是否有限。
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    /// 近似相等（实部虚部各自按库容差）。
    pub fn approx_eq(self, other: Self) -> bool {
        crate::error::approx_eq(self.re, other.re) && crate::error::approx_eq(self.im, other.im)
    }
}

/// `e^{iθ}` 的单位根（旋转因子）。
pub fn unit_phase(theta: f64) -> Complex {
    Complex::from_polar(1.0, theta)
}

/// n 次单位根 `e^{2πi k / n}`。
pub fn unity_root(index: usize, count: usize) -> Complex {
    unit_phase(2.0 * PI * index as f64 / count as f64)
}

/// 实序列 → 复数序列。
pub fn from_real(values: &[f64]) -> Vec<Complex> {
    values.iter().map(|&v| Complex { re: v, im: 0.0 }).collect()
}

/// 复序列 → 实部序列。
pub fn real_parts(values: &[Complex]) -> Vec<f64> {
    values.iter().map(|c| c.re).collect()
}

/// 复序列 → 虚部序列。
pub fn imag_parts(values: &[Complex]) -> Vec<f64> {
    values.iter().map(|c| c.im).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_and_polar() {
        let a = Complex::new(3.0, 4.0);
        assert!((a.abs() - 5.0).abs() < 1e-12);
        let b = Complex::new(1.0, -2.0);
        let product = a * b;
        assert_eq!(product, Complex::new(11.0, -2.0));
        let back = product / b;
        assert!(back.approx_eq(a));
        let polar = Complex::from_polar(2.0, PI / 2.0);
        assert!(polar.approx_eq(Complex::new(0.0, 2.0)));
    }

    #[test]
    fn exp_ln_sqrt() {
        let i_pi = Complex::new(0.0, PI);
        assert!(i_pi.exp().approx_eq(Complex::new(-1.0, 0.0)));
        let z = Complex::new(2.0, 0.0);
        assert!(z.ln().approx_eq(Complex::new(2.0f64.ln(), 0.0)));
        let root = Complex::new(-4.0, 0.0).sqrt();
        assert!(root.approx_eq(Complex::new(0.0, 2.0)));
        assert!(Complex::new(2.0, 0.0)
            .pow(Complex::new(0.5, 0.0))
            .approx_eq(root_branch()));
    }

    fn root_branch() -> Complex {
        Complex::new(2.0f64.sqrt(), 0.0)
    }

    #[test]
    fn trigonometric_and_hyperbolic_identities() {
        // sin(i) = i·sinh(1)，cos(i) = cosh(1)
        let i = Complex::I;
        assert!(i.sin().approx_eq(Complex::new(0.0, 1.0f64.sinh())));
        assert!(i.cos().approx_eq(Complex::new(1.0f64.cosh(), 0.0)));
        assert!(Complex::new(PI / 2.0, 0.0).sin().approx_eq(Complex::ONE));
        // sin²z + cos²z = 1，cosh²z − sinh²z = 1
        let z = Complex::new(0.3, 1.2);
        assert!((z.sin() * z.sin() + z.cos() * z.cos()).approx_eq(Complex::ONE));
        assert!((z.cosh() * z.cosh() - z.sinh() * z.sinh()).approx_eq(Complex::ONE));
        // tan z = sin z / cos z
        assert!(z.tan().approx_eq(z.sin() / z.cos()));
        assert!(z.tanh().approx_eq(z.sinh() / z.cosh()));
        // sinh(z) = -i·sin(i·z)
        let shifted = i * z;
        assert!((-i * shifted.sin()).approx_eq(z.sinh()));
    }

    #[test]
    fn division_and_sqrt_survive_large_magnitudes() {
        // 朴素 (ac+bd)/(c²+d²) 在 1e300 分量上会溢出成 NaN。
        let huge = Complex::new(1.0e300, 1.0e300);
        let quotient = huge / huge;
        assert!(
            (quotient.re - 1.0).abs() < 1e-12 && quotient.im.abs() < 1e-12,
            "{quotient:?}"
        );
        // 实部为大负数时 sqrt(-1e10 + i) 的实部约为 1/(2e5) = 5e-6，不能被相消误差吃掉。
        let root = Complex::new(-1.0e10, 1.0).sqrt();
        assert!(
            root.re > 0.0 && (root.re - 5.0e-6).abs() < 1.0e-9,
            "{root:?}"
        );
        let squared = root * root;
        assert!((squared.re + 1.0e10).abs() < 1.0e-3 && (squared.im - 1.0).abs() < 1e-9);
        assert_eq!(Complex::ZERO.pow(Complex::ZERO), Complex::ONE);
        assert_eq!(Complex::ZERO.pow(Complex::new(2.0, 0.0)), Complex::ZERO);
    }

    #[test]
    fn unity_roots_sum_to_zero() {
        let mut acc = Complex::ZERO;
        for k in 0..8 {
            acc = acc + unity_root(k, 8);
        }
        assert!(acc.abs() < 1e-12);
    }
}
