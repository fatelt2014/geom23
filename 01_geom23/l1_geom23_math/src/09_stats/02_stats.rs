//! 统计（大模块 9 的第二块）：中心/离散度、分位、协方差、直方图。
//!
//! 方差自由度按 NumPy 默认 `ddof = 0`（总体方差）；采样方差由调用方传 `ddof = 1`。

use crate::error::{MathError, MathResult};
use crate::reduce::{max, min, sum};

/// 均值；空集返回 `None`。
pub fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        None
    } else {
        Some(sum(values) / values.len() as f64)
    }
}

/// 加权均值。
pub fn weighted_mean(values: &[f64], weights: &[f64]) -> Option<f64> {
    if values.len() != weights.len() || values.is_empty() {
        return None;
    }
    let total: f64 = sum(weights);
    if total == 0.0 {
        return None;
    }
    Some(
        values
            .iter()
            .zip(weights.iter())
            .map(|(v, w)| v * w)
            .sum::<f64>()
            / total,
    )
}

/// 方差，`ddof` 为自由度修正（0 = 总体，1 = 样本）。
pub fn var(values: &[f64], ddof: usize) -> Option<f64> {
    let count = values.len();
    if count <= ddof {
        return None;
    }
    let avg = mean(values)?;
    let sq: f64 = values.iter().map(|v| (v - avg) * (v - avg)).sum();
    Some(sq / (count - ddof) as f64)
}

/// 标准差。
pub fn std(values: &[f64], ddof: usize) -> Option<f64> {
    Some(var(values, ddof)?.sqrt())
}

/// 中位数（偶数个取中间两个的平均）。
pub fn median(values: &[f64]) -> Option<f64> {
    quantile(values, 0.5)
}

/// 分位数，`q ∈ [0, 1]`，线性插值（与 NumPy `percentile` 默认一致）。
pub fn quantile(values: &[f64], q: f64) -> Option<f64> {
    if values.is_empty() || !(0.0..=1.0).contains(&q) || q.is_nan() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let position = q * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    let weight = position - lower as f64;
    Some(sorted[lower] * (1.0 - weight) + sorted[upper] * weight)
}

/// 百分位（`p ∈ [0, 100]`）。
pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    quantile(values, p / 100.0)
}

/// 四分位距 `Q3 - Q1`。
pub fn iqr(values: &[f64]) -> Option<f64> {
    Some(quantile(values, 0.75)? - quantile(values, 0.25)?)
}

/// 协方差（两序列等长）。
pub fn cov(lhs: &[f64], rhs: &[f64], ddof: usize) -> Option<f64> {
    let count = lhs.len();
    if count != rhs.len() || count <= ddof {
        return None;
    }
    let mean_l = mean(lhs)?;
    let mean_r = mean(rhs)?;
    let acc: f64 = lhs
        .iter()
        .zip(rhs.iter())
        .map(|(a, b)| (a - mean_l) * (b - mean_r))
        .sum();
    Some(acc / (count - ddof) as f64)
}

/// 皮尔逊相关系数；任一序列方差为 0 返回 `None`。
pub fn corrcoef(lhs: &[f64], rhs: &[f64]) -> Option<f64> {
    let c = cov(lhs, rhs, 0)?;
    let sl = std(lhs, 0)?;
    let sr = std(rhs, 0)?;
    if sl == 0.0 || sr == 0.0 {
        None
    } else {
        Some(c / (sl * sr))
    }
}

/// 直方图结果：每个桶的计数 + 桶边界（升序，长度 = counts + 1）。
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    /// 每桶计数。
    pub counts: Vec<usize>,
    /// 桶边界。
    pub edges: Vec<f64>,
}

/// 等宽直方图；数据为空或 `bins == 0` 返回 [`MathError::InvalidShape`]。
pub fn histogram(values: &[f64], bins: usize) -> MathResult<Histogram> {
    if values.is_empty() || bins == 0 {
        return Err(MathError::InvalidShape(vec![values.len(), bins]));
    }
    let low = min(values).ok_or(MathError::NotFinite)?;
    let high = max(values).ok_or(MathError::NotFinite)?;
    let span = high - low;
    let width = if span == 0.0 { 1.0 } else { span / bins as f64 };
    let low = if span == 0.0 { low - 0.5 } else { low };
    let mut edges = Vec::with_capacity(bins + 1);
    for i in 0..=bins {
        edges.push(low + width * i as f64);
    }
    let mut counts = vec![0usize; bins];
    for &v in values {
        let mut slot = ((v - low) / width).floor() as isize;
        if slot < 0 {
            slot = 0;
        }
        if slot as usize >= bins {
            slot = bins as isize - 1;
        }
        counts[slot as usize] += 1;
    }
    Ok(Histogram { counts, edges })
}

/// 标准分 `(x - mean) / std`；标准差为 0 时返回全 0。
pub fn zscore(values: &[f64]) -> Vec<f64> {
    match (mean(values), std(values, 0)) {
        (Some(avg), Some(sigma)) if sigma > 0.0 => {
            values.iter().map(|v| (v - avg) / sigma).collect()
        }
        _ => vec![0.0; values.len()],
    }
}

/// 偏度（三阶标准矩，总体口径）。
pub fn skew(values: &[f64]) -> Option<f64> {
    let count = values.len() as f64;
    if count < 1.0 {
        return None;
    }
    let avg = mean(values)?;
    let sigma = std(values, 0)?;
    if sigma == 0.0 {
        return None;
    }
    let m3: f64 = values.iter().map(|v| ((v - avg) / sigma).powi(3)).sum();
    Some(m3 / count)
}

/// 峰度（四阶标准矩减 3，即超额峰度，正态为 0）。
pub fn kurtosis(values: &[f64]) -> Option<f64> {
    let count = values.len() as f64;
    if count < 1.0 {
        return None;
    }
    let avg = mean(values)?;
    let sigma = std(values, 0)?;
    if sigma == 0.0 {
        return None;
    }
    let m4: f64 = values.iter().map(|v| ((v - avg) / sigma).powi(4)).sum();
    Some(m4 / count - 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn central_tendency_and_spread() {
        let v = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        assert_eq!(mean(&v), Some(5.0));
        assert_eq!(median(&v), Some(4.5));
        assert_eq!(var(&v, 0), Some(4.0));
        let sample = std(&v, 1).unwrap();
        assert!(crate::error::approx_eq(sample, (32.0f64 / 7.0).sqrt()));
        assert_eq!(quantile(&v, 0.0), Some(2.0));
        assert_eq!(quantile(&v, 1.0), Some(9.0));
    }

    #[test]
    fn covariance_and_correlation() {
        let x = [1.0, 2.0, 3.0, 4.0];
        let y = [2.0, 4.0, 6.0, 8.0];
        assert_eq!(cov(&x, &y, 0), Some(2.5));
        let r = corrcoef(&x, &y).unwrap();
        assert!(crate::error::approx_eq(r, 1.0));
    }

    #[test]
    fn histogram_counts_all_samples() {
        let h = histogram(&[0.0, 0.25, 0.6, 0.9], 2).unwrap();
        assert_eq!(h.counts.iter().sum::<usize>(), 4);
        assert_eq!(h.edges.len(), 3);
        assert!(histogram(&[], 2).is_err());
    }

    #[test]
    fn standardised_moments() {
        let z = zscore(&[1.0, 2.0, 3.0, 4.0]);
        let z_mean = z.iter().sum::<f64>() / z.len() as f64;
        assert!(z_mean.abs() < 1e-12);
        let z_var = z.iter().map(|v| v * v).sum::<f64>() / z.len() as f64;
        assert!(crate::error::approx_eq(z_var, 1.0));
        // 对称样本偏度为 0、超额峰度为 -1.36
        let skew_value = skew(&[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert!(skew_value.abs() < 1e-12);
        let kurt_value = kurtosis(&[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert!(crate::error::approx_eq(kurt_value, -1.36));
        // 右偏样本偏度为正
        assert!(skew(&[1.0, 1.0, 1.0, 10.0]).unwrap() > 0.0);
        assert_eq!(skew(&[2.0, 2.0]), None);
    }
}
