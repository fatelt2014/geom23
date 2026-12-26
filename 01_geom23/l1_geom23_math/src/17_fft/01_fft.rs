//! 傅里叶变换（`数学库.md` 第 11 项，原后置、现补齐）。
//!
//! 提供三档：
//! - [`dft`]：O(n²) 参考实现，任意长度，用来给快速版做对照；
//! - [`fft`] / [`ifft`]：长度是 2 的幂时走迭代式 radix-2 Cooley-Tukey；**其它长度自动切
//!   Bluestein（chirp-z）归约到 2 的幂 FFT**，因此任意长度都能算、与 NumPy `fft.fft` 对齐；
//! - [`rfft`]：实输入，返回 `n/2 + 1` 个频点（DC 到奈奎斯特），长度限制同 [`fft`]。
//!
//! 不对输入做静默补零或截断——那会改变频谱语义；非 2 的幂长度是**精确**走 Bluestein，
//! 不是补零近似。

use std::f64::consts::{PI, TAU};

use crate::complex::{from_real, Complex};
use crate::error::MathResult;

/// 是否 2 的幂。
pub fn is_power_of_two(value: usize) -> bool {
    value != 0 && value & (value - 1) == 0
}

/// 不小于 `value` 的最小 2 的幂（卷积补零用）。
pub fn next_power_of_two(value: usize) -> usize {
    let mut power = 1usize;
    while power < value {
        power <<= 1;
    }
    power
}

/// O(n²) 离散傅里叶变换（正向，`e^{-2πi kn/N}`）。
pub fn dft(values: &[Complex]) -> Vec<Complex> {
    let count = values.len();
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let mut acc = Complex::ZERO;
        for (n, &value) in values.iter().enumerate() {
            let angle = -TAU * (k * n % count) as f64 / count as f64;
            acc = acc + value * Complex::from_polar(1.0, angle);
        }
        out.push(acc);
    }
    out
}

/// 快速傅里叶变换（正向，`e^{-2πi kn/N}`），任意长度。
///
/// 2 的幂长度走 radix-2 Cooley-Tukey；其余长度走 Bluestein（chirp-z，精确 DFT 等价，
/// O(n log n) 当 `2n-1` 的补零长度是 2 的幂时；这里补到不小于 `2n-1` 的 2 的幂）。
pub fn fft(values: &[Complex]) -> MathResult<Vec<Complex>> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    if is_power_of_two(values.len()) {
        Ok(fft_radix2(values))
    } else {
        bluestein(values)
    }
}

/// radix-2 Cooley-Tukey（长度必须是 2 的幂；空输入不合法，调用方保证）。
fn fft_radix2(values: &[Complex]) -> Vec<Complex> {
    let count = values.len();
    let mut buffer = values.to_vec();
    bit_reverse_permute(&mut buffer);

    let mut span = 2usize;
    while span <= count {
        let half = span / 2;
        let step = Complex::from_polar(1.0, -TAU / span as f64);
        for start in (0..count).step_by(span) {
            let mut twiddle = Complex::ONE;
            for offset in 0..half {
                let even = buffer[start + offset];
                let odd = buffer[start + offset + half] * twiddle;
                buffer[start + offset] = even + odd;
                buffer[start + offset + half] = even - odd;
                twiddle = twiddle * step;
            }
        }
        span <<= 1;
    }
    buffer
}

/// Bluestein（chirp-z）算法：把任意长度的 DFT 写成卷积，再用 2 的幂 FFT 求。
///
/// 恒等式 `nk = (n² + k² − (n−k)²)/2` 给出
/// `X[k] = w_k · Σ_n (x_n w_n) · conj(w_{n−k})`，其中 `w_j = e^{−iπ j²/N}`。
/// `j²` 先对 `2N` 取模再乘 `π/N`，保证大长度下相位不丢精度。
fn bluestein(values: &[Complex]) -> MathResult<Vec<Complex>> {
    let count = values.len();
    let size = next_power_of_two(count * 2 - 1);
    let modulus = 2 * count as u64;
    let chirp: Vec<Complex> = (0..count)
        .map(|k| {
            let k = k as u64;
            let angle = -PI * ((k * k) % modulus) as f64 / count as f64;
            Complex::from_polar(1.0, angle)
        })
        .collect();

    let mut a = vec![Complex::ZERO; size];
    for k in 0..count {
        a[k] = values[k] * chirp[k];
    }
    let mut b = vec![Complex::ZERO; size];
    b[0] = chirp[0].conj();
    for k in 1..count {
        let mirrored = chirp[k].conj();
        b[k] = mirrored;
        b[size - k] = mirrored;
    }

    let fa = fft_radix2(&a);
    let fb = fft_radix2(&b);
    let product: Vec<Complex> = fa.iter().zip(fb.iter()).map(|(&x, &y)| x * y).collect();
    // 逆变换 = 共轭 → 正变换 → 共轭 / size。
    let conjugated: Vec<Complex> = product.iter().map(|value| value.conj()).collect();
    let spectrum = fft_radix2(&conjugated);
    let scale = 1.0 / size as f64;
    Ok((0..count)
        .map(|k| spectrum[k].conj().scale(scale) * chirp[k])
        .collect())
}

/// 逆快速傅里叶变换（`1/N` 缩放，任意长度）。
pub fn ifft(values: &[Complex]) -> MathResult<Vec<Complex>> {
    let count = values.len();
    if count == 0 {
        return Ok(Vec::new());
    }
    let conjugated: Vec<Complex> = values.iter().map(|v| v.conj()).collect();
    let mut out = fft(&conjugated)?;
    let scale = 1.0 / count as f64;
    for value in out.iter_mut() {
        *value = value.conj().scale(scale);
    }
    Ok(out)
}

/// 实输入的快速傅里叶变换，返回 `n/2 + 1` 个频点（任意长度）。
pub fn rfft(values: &[f64]) -> MathResult<Vec<Complex>> {
    let spectrum = fft(&from_real(values))?;
    let bins = values.len() / 2 + 1;
    Ok(spectrum.into_iter().take(bins).collect())
}

/// 频点坐标（`n` 点采样、采样率 `sample_rate`），等价 NumPy `fft.fftfreq`。
pub fn fft_freq(count: usize, sample_rate: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let wrapped = if k <= count / 2 {
            k as f64
        } else {
            k as f64 - count as f64
        };
        out.push(wrapped * sample_rate / count as f64);
    }
    out
}

/// 把零频移到中心（等价 NumPy `fftshift`）。
pub fn fftshift<T: Clone>(values: &[T]) -> Vec<T> {
    let mid = values.len() / 2;
    let mut out = Vec::with_capacity(values.len());
    out.extend_from_slice(&values[mid..]);
    out.extend_from_slice(&values[..mid]);
    out
}

/// 幅度谱。
pub fn magnitude(values: &[Complex]) -> Vec<f64> {
    values.iter().map(|v| v.abs()).collect()
}

/// 相位谱。
pub fn phase(values: &[Complex]) -> Vec<f64> {
    values.iter().map(|v| v.arg()).collect()
}

/// 实数序列线性卷积（补零到 2 的幂后走 FFT，长度 `a + b - 1`）。
pub fn convolve(lhs: &[f64], rhs: &[f64]) -> MathResult<Vec<f64>> {
    if lhs.is_empty() || rhs.is_empty() {
        return Ok(Vec::new());
    }
    let size = next_power_of_two(lhs.len() + rhs.len() - 1);
    let mut left = from_real(lhs);
    left.resize(size, Complex::ZERO);
    let mut right = from_real(rhs);
    right.resize(size, Complex::ZERO);

    let left_spectrum = fft(&left)?;
    let right_spectrum = fft(&right)?;
    let product: Vec<Complex> = left_spectrum
        .iter()
        .zip(right_spectrum.iter())
        .map(|(&a, &b)| a * b)
        .collect();
    let time = ifft(&product)?;
    Ok(time
        .into_iter()
        .take(lhs.len() + rhs.len() - 1)
        .map(|c| c.re)
        .collect())
}

/// 原地位反转置换。
fn bit_reverse_permute(buffer: &mut [Complex]) {
    let count = buffer.len();
    let bits = count.trailing_zeros();
    if bits == 0 {
        // 长度 1：已经是结果，移位 usize::BITS 会溢出。
        return;
    }
    for index in 0..count {
        let reversed = index.reverse_bits() >> (usize::BITS - bits);
        if reversed > index {
            buffer.swap(index, reversed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    #[test]
    fn dft_and_fft_agree() {
        let samples = [
            Complex::new(1.0, 0.0),
            Complex::new(2.0, 0.0),
            Complex::new(0.0, 0.0),
            Complex::new(-1.0, 0.0),
            Complex::new(0.5, 0.0),
            Complex::new(0.0, 1.0),
            Complex::new(2.0, 0.0),
            Complex::new(1.0, 0.0),
        ];
        let slow = dft(&samples);
        let fast = fft(&samples).unwrap();
        for (a, b) in slow.iter().zip(fast.iter()) {
            assert!(a.approx_eq(*b));
        }
    }

    #[test]
    fn round_trip_and_dc() {
        let ones = vec![Complex::new(1.0, 0.0); 8];
        let spectrum = fft(&ones).unwrap();
        assert!(approx_eq(spectrum[0].re, 8.0));
        for value in spectrum.iter().skip(1) {
            assert!(value.abs() < 1e-9);
        }
        let restored = ifft(&spectrum).unwrap();
        for value in restored {
            assert!(value.approx_eq(Complex::new(1.0, 0.0)));
        }
        // 长度 1 是退化但合法的 radix-2 情形（曾因反转位移 64 位而 panic）。
        let single = fft(&[Complex::new(2.0, 1.0)]).unwrap();
        assert!(single[0].approx_eq(Complex::new(2.0, 1.0)));
    }

    #[test]
    fn bluestein_matches_dft_for_arbitrary_lengths() {
        for count in [1usize, 2, 3, 5, 6, 7, 9, 12, 15, 30] {
            let samples: Vec<Complex> = (0..count)
                .map(|n| Complex::new((n * 3 % 7) as f64 - 2.0, (n % 5) as f64 - 1.5))
                .collect();
            let slow = dft(&samples);
            let fast = fft(&samples).unwrap();
            for (a, b) in slow.iter().zip(fast.iter()) {
                assert!(a.approx_eq(*b), "count = {count}: {a:?} vs {b:?}");
            }
            let restored = ifft(&fast).unwrap();
            for (got, want) in restored.iter().zip(samples.iter()) {
                assert!(got.approx_eq(*want), "count = {count} round trip");
            }
        }
    }

    #[test]
    fn real_fft_handles_odd_lengths() {
        let count = 9usize;
        let samples: Vec<f64> = (0..count)
            .map(|n| (TAU * 2.0 * n as f64 / count as f64).cos())
            .collect();
        let spectrum = rfft(&samples).unwrap();
        assert_eq!(spectrum.len(), count / 2 + 1);
        let magnitudes = magnitude(&spectrum);
        let peak = magnitudes
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index)
            .unwrap();
        assert_eq!(peak, 2);
    }

    #[test]
    fn sine_peaks_at_expected_bin() {
        let count = 64;
        let samples: Vec<f64> = (0..count)
            .map(|n| (TAU * 4.0 * n as f64 / count as f64).sin())
            .collect();
        let spectrum = rfft(&samples).unwrap();
        assert_eq!(spectrum.len(), count / 2 + 1);
        let magnitudes = magnitude(&spectrum);
        let peak = magnitudes
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index)
            .unwrap();
        assert_eq!(peak, 4);
        let freqs = fft_freq(count, 1.0);
        assert!(approx_eq(freqs[4], 4.0 / count as f64));
    }

    #[test]
    fn convolve_matches_direct() {
        let a = [1.0, 2.0, 3.0];
        let b = [0.0, 1.0, 0.5];
        let fast = convolve(&a, &b).unwrap();
        let mut slow = [0.0f64; 5];
        for (i, &x) in a.iter().enumerate() {
            for (j, &y) in b.iter().enumerate() {
                slow[i + j] += x * y;
            }
        }
        for (got, want) in fast.iter().zip(slow.iter()) {
            assert!(approx_eq(*got, *want));
        }
        assert_eq!(next_power_of_two(9), 16);
        assert_eq!(fftshift(&[1, 2, 3, 4]), vec![3, 4, 1, 2]);
    }
}
