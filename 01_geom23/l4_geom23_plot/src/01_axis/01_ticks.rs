//! 刻度：好看刻度 [`nice_ticks`]（线性 / 时间，1 / 2 / 5 × 10ⁿ 步长，端点对齐到整齐值）、
//! 对数刻度 [`log_ticks`]（1 / 2 / 5 × 10ⁿ 或十进位，落在数据域内）、标签格式化 [`format_tick`]。
//!
//! 口径与 d3 / matplotlib 的「好看刻度」一致：
//!
//! 1. 先按目标条数估一个粗步长 `(max - min) / (count - 1)`；
//! 2. 把粗步长抬到最近的 `1/2/5 × 10ⁿ`；
//! 3. 端点向下 / 向上取整到步长的整数倍；
//! 4. 按步长铺满，小数位由步长决定（`0.5 → 1 位`、`2 → 0 位`）。
//!
//! 不画、不排字：这里只产出数值与字符串。

use crate::error::{PlotError, Result};

/// 一组刻度。
#[derive(Clone, Debug, PartialEq)]
pub struct TickSet {
    /// 刻度值，升序。
    pub values: Vec<f64>,
    /// 实际步长：线性 / 时间与分带轴有效（分带为 `1`）；对数刻度不等距，记 `0`。
    pub step: f64,
    /// 标签（与 `values` 一一对应）。
    pub labels: Vec<String>,
}

impl TickSet {
    /// 刻度条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// 没有刻度。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// 生成线性 / 时间轴刻度：`domain` 为数据域，`count` 为目标条数（`2..=100`）。
///
/// 返回的刻度升序，首尾是步长的整数倍并覆盖 `domain`。
pub fn nice_ticks(domain: (f64, f64), count: usize) -> Result<TickSet> {
    if !(2..=100).contains(&count) {
        return Err(PlotError::BadTickCount(count));
    }
    let (min, max) = domain;
    if !min.is_finite() || !max.is_finite() {
        return Err(PlotError::BadDomain("domain must be finite"));
    }
    if min.partial_cmp(&max) != Some(std::cmp::Ordering::Less) {
        return Err(PlotError::BadDomain("domain min must be below max"));
    }
    let raw_step = (max - min) / (count - 1) as f64;
    let step = nice_step(raw_step);
    let start = (min / step).floor() * step;
    let end = (max / step).ceil() * step;
    let total = ((end - start) / step).round() as i64;
    let mut values = Vec::with_capacity(total.max(0) as usize + 1);
    for index in 0..=total {
        values.push(start + step * index as f64);
    }
    let decimals = decimals_for(step);
    let labels = values
        .iter()
        .map(|value| format_tick(*value, decimals))
        .collect();
    Ok(TickSet {
        values,
        step,
        labels,
    })
}

/// 生成「固定数据域内」的线性 / 时间轴刻度：刻度不越出 `domain`，步长取 `1 / 2 / 5 × 10ⁿ`
/// 中让刻度条数最接近 `count` 的一档（显式指定数据域时用；自动数据域用 [`nice_ticks`]，它会把域对齐到刻度端点）。
pub fn nice_ticks_within(domain: (f64, f64), count: usize) -> Result<TickSet> {
    if !(2..=100).contains(&count) {
        return Err(PlotError::BadTickCount(count));
    }
    let (min, max) = domain;
    if !min.is_finite() || !max.is_finite() {
        return Err(PlotError::BadDomain("domain must be finite"));
    }
    if min.partial_cmp(&max) != Some(std::cmp::Ordering::Less) {
        return Err(PlotError::BadDomain("domain min must be below max"));
    }
    let raw_step = (max - min) / (count - 1) as f64;
    let (low, high) = nice_neighbours(raw_step);
    // 候选步长：(与目标条数的差, 步长, 首刻度序号, 末刻度序号)，取差最小的一档；并列时取大步长（刻度更疏）。
    let mut best: Option<(usize, f64, i64, i64)> = None;
    for step in [low, high] {
        if !step.is_finite() || step <= 0.0 {
            continue;
        }
        let first_index = (min / step - 1e-9).ceil() as i64;
        let last_index = (max / step + 1e-9).floor() as i64;
        if first_index > last_index {
            continue;
        }
        let actual = (last_index - first_index + 1) as usize;
        let difference = actual.abs_diff(count);
        let better = match best {
            None => true,
            Some((best_difference, best_step, _, _)) => {
                difference < best_difference || (difference == best_difference && step > best_step)
            }
        };
        if better {
            best = Some((difference, step, first_index, last_index));
        }
    }
    let Some((_, step, first_index, last_index)) = best else {
        // 域内没有步长的整数倍：退化为两端点。
        return Ok(TickSet {
            values: vec![min, max],
            step: max - min,
            labels: vec![format_tick(min, 0), format_tick(max, 0)],
        });
    };
    let total = (last_index - first_index) as usize;
    let mut values = Vec::with_capacity(total + 1);
    for offset in 0..=total {
        values.push((first_index + offset as i64) as f64 * step);
    }
    let decimals = decimals_for(step);
    let labels = values
        .iter()
        .map(|value| format_tick(*value, decimals))
        .collect();
    Ok(TickSet {
        values,
        step,
        labels,
    })
}

/// 粗步长两侧的 `1 / 2 / 5 × 10ⁿ` 档位：`(不大于 raw 的最大档, 下一档)`。
fn nice_neighbours(raw: f64) -> (f64, f64) {
    debug_assert!(raw > 0.0);
    let exponent = raw.log10().floor();
    let base = 10f64.powf(exponent);
    let fraction = raw / base;
    let (low, high) = if fraction >= 5.0 - 1e-9 {
        (5.0, 10.0)
    } else if fraction >= 2.0 - 1e-9 {
        (2.0, 5.0)
    } else {
        (1.0, 2.0)
    };
    (low * base, high * base)
}

/// 生成对数轴刻度：`domain` 必须全正（`0 < min < max`），`count` 为目标条数（`2..=100`）。
///
/// 候选都要求落在 `domain` 内，按以下顺序挑第一档合适的：
/// 十进位 `10ⁿ`（条数在 `3..=count`）→ `1 / 2 / 5 × 10ⁿ`（`2..=count`）→ `1..9 × 10ⁿ`（`2..=count`）→
/// 十进位（`2..=count`）；十进位多于 `count` 时按等间隔抽取十进位；
/// 都不合适时退回线性好看刻度并只留域内值，仍不足两条则取两端点。
pub fn log_ticks(domain: (f64, f64), count: usize) -> Result<TickSet> {
    if !(2..=100).contains(&count) {
        return Err(PlotError::BadTickCount(count));
    }
    let (min, max) = domain;
    if !min.is_finite() || !max.is_finite() || min <= 0.0 || min >= max {
        return Err(PlotError::BadDomain(
            "log domain must be strictly positive with min below max",
        ));
    }
    let decades = log_candidates(min, max, &[1]);
    // 十进位只有两三条时优先更细的 1/2/5 档（如 1..77 用 1,2,5,10,20,50 而不是只有 1,10）。
    if (3..=count).contains(&decades.len()) {
        return Ok(log_tick_set(decades));
    }
    let halves = log_candidates(min, max, &[1, 2, 5]);
    if (2..=count).contains(&halves.len()) {
        return Ok(log_tick_set(halves));
    }
    let all = log_candidates(min, max, &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
    if (2..=count).contains(&all.len()) {
        return Ok(log_tick_set(all));
    }
    if (2..=count).contains(&decades.len()) {
        return Ok(log_tick_set(decades));
    }
    if decades.len() > count {
        let stride = decades.len().div_ceil(count);
        let picked: Vec<f64> = decades.into_iter().step_by(stride).collect();
        return Ok(log_tick_set(picked));
    }
    // 域落在两档候选之间（没有整数尾数落在域内）：退回线性好看刻度，只保留域内正值。
    let fallback = nice_ticks((min, max), count)?;
    let keep: Vec<f64> = fallback
        .values
        .into_iter()
        .filter(|value| *value > 0.0 && within_domain(*value, min, max))
        .collect();
    if keep.len() >= 2 {
        return Ok(log_tick_set(keep));
    }
    Ok(log_tick_set(vec![min, max]))
}

/// 把粗步长抬到最近的 `1 / 2 / 5 × 10ⁿ`。
fn nice_step(raw: f64) -> f64 {
    debug_assert!(raw > 0.0);
    let exponent = raw.log10().floor();
    let base = 10f64.powf(exponent);
    let fraction = raw / base;
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

/// 标签小数位：步长 `>= 1` 用 0 位，否则取到步长的有效小数位。
fn decimals_for(step: f64) -> usize {
    if step >= 1.0 {
        return 0;
    }
    let digits = (-step.log10().floor()) as i32;
    digits.clamp(0, 10) as usize
}

/// 格式化一个刻度值：固定小数位，整数部分加千分位分隔。
#[must_use]
pub fn format_tick(value: f64, decimals: usize) -> String {
    let negative = value < 0.0;
    let magnitude = value.abs();
    let text = format!("{magnitude:.decimals$}");
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer.to_string(), Some(fraction.to_string())),
        None => (text, None),
    };
    let mut grouped = String::with_capacity(integer.len() + 4);
    for (index, ch) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    if negative && magnitude != 0.0 {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(&fraction);
    }
    out
}

/// 域内判定（相对容差，避免 `1.2` 与 `1.2000000000000002` 这类浮点噪声被挡在域外）。
fn within_domain(value: f64, min: f64, max: f64) -> bool {
    value >= min * (1.0 - 1e-12) && value <= max * (1.0 + 1e-12)
}

/// 枚举落在 `domain` 内的 `mantissa × 10ⁿ` 候选（升序）。
fn log_candidates(min: f64, max: f64, mantissas: &[u32]) -> Vec<f64> {
    let exponent_min = min.log10().floor() as i32 - 1;
    let exponent_max = max.log10().ceil() as i32 + 1;
    let mut values = Vec::new();
    for exponent in exponent_min..=exponent_max {
        let base = 10f64.powi(exponent);
        for mantissa in mantissas {
            let value = f64::from(*mantissa) * base;
            if within_domain(value, min, max) {
                values.push(value);
            }
        }
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    values
}

/// 对数刻度的小数位：取能把值写准的最少小数位（`0.1 → 1 位`、`0.001 → 3 位`、`10 → 0 位`、`1.2 → 1 位`）。
fn log_decimals(value: f64) -> usize {
    let magnitude = value.abs();
    for decimals in 0..=10 {
        let scaled = magnitude * 10f64.powi(decimals as i32);
        if (scaled - scaled.round()).abs() <= 1e-9 * scaled.abs().max(1.0) {
            return decimals;
        }
    }
    10
}

fn log_tick_set(values: Vec<f64>) -> TickSet {
    let labels = values
        .iter()
        .map(|value| format_tick(*value, log_decimals(*value)))
        .collect();
    TickSet {
        values,
        step: 0.0,
        labels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_one_two_five_steps() {
        // 0..10 目标 6 条 → 粗步长 2 → 正好 2
        let set = nice_ticks((0.0, 10.0), 6).unwrap();
        assert!((set.step - 2.0).abs() < 1e-12);
        assert_eq!(set.values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(set.labels, vec!["0", "2", "4", "6", "8", "10"]);

        // 0..9 目标 5 条 → 粗步长 2.25 → 抬到 5
        let set = nice_ticks((0.0, 9.0), 5).unwrap();
        assert!((set.step - 5.0).abs() < 1e-12);
        assert_eq!(set.values, vec![0.0, 5.0, 10.0]);
    }

    #[test]
    fn endpoints_snap_to_nice_values() {
        // 粗步长 84 / 4 = 21 → 抬到 50
        let set = nice_ticks((3.0, 87.0), 5).unwrap();
        assert!((set.step - 50.0).abs() < 1e-12);
        assert!((set.values.first().copied().unwrap() - 0.0).abs() < 1e-12);
        assert!((set.values.last().copied().unwrap() - 100.0).abs() < 1e-12);
    }

    #[test]
    fn small_steps_keep_decimals() {
        let set = nice_ticks((0.0, 1.0), 6).unwrap();
        assert!((set.step - 0.2).abs() < 1e-12);
        assert_eq!(set.labels[1], "0.2");
        assert_eq!(set.labels[5], "1.0");
    }

    #[test]
    fn labels_use_thousand_separators() {
        assert_eq!(format_tick(12345.0, 0), "12,345");
        assert_eq!(format_tick(-1234.5, 1), "-1,234.5");
        assert_eq!(format_tick(999.0, 0), "999");
        assert_eq!(format_tick(0.0, 0), "0");
        assert_eq!(format_tick(-0.0, 0), "0");
    }

    #[test]
    fn bad_inputs_are_rejected() {
        assert!(matches!(
            nice_ticks((0.0, 1.0), 1),
            Err(PlotError::BadTickCount(1))
        ));
        assert!(matches!(
            nice_ticks((0.0, 1.0), 101),
            Err(PlotError::BadTickCount(101))
        ));
        assert!(matches!(
            nice_ticks((1.0, 1.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            nice_ticks((f64::INFINITY, 1.0), 5),
            Err(PlotError::BadDomain(_))
        ));
    }

    #[test]
    fn ticks_within_fixed_domain_stay_inside() {
        // 固定域 -1.5..1.5、目标 6 条 → 步长 0.5，7 条刻度（0.5 比 1.0 的 3 条更接近目标）
        let set = nice_ticks_within((-1.5, 1.5), 6).unwrap();
        assert!((set.step - 0.5).abs() < 1e-12);
        assert_eq!(set.values, vec![-1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5]);
        assert_eq!(
            set.labels,
            vec!["-1.5", "-1.0", "-0.5", "0.0", "0.5", "1.0", "1.5"]
        );

        // 固定域 3..87、目标 5 条 → 步长 20，刻度 20/40/60/80 都在域内
        let set = nice_ticks_within((3.0, 87.0), 5).unwrap();
        assert!((set.step - 20.0).abs() < 1e-12);
        assert_eq!(set.values, vec![20.0, 40.0, 60.0, 80.0]);
        assert_eq!(set.labels, vec!["20", "40", "60", "80"]);

        // 固定域 0..2、目标 6 条 → 步长 0.5（5 条比 0.2 的 11 条更接近目标）
        let set = nice_ticks_within((0.0, 2.0), 6).unwrap();
        assert!((set.step - 0.5).abs() < 1e-12);
        assert_eq!(set.values, vec![0.0, 0.5, 1.0, 1.5, 2.0]);

        assert!(matches!(
            nice_ticks_within((1.0, 1.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            nice_ticks_within((0.0, 1.0), 1),
            Err(PlotError::BadTickCount(1))
        ));
    }

    #[test]
    fn log_ticks_prefer_decades() {
        let set = log_ticks((1.0, 1000.0), 6).unwrap();
        assert_eq!(set.values, vec![1.0, 10.0, 100.0, 1000.0]);
        assert_eq!(set.labels, vec!["1", "10", "100", "1,000"]);
        assert_eq!(set.step, 0.0);

        let set = log_ticks((0.1, 10.0), 6).unwrap();
        assert_eq!(set.values, vec![0.1, 1.0, 10.0]);
        assert_eq!(set.labels, vec!["0.1", "1", "10"]);
    }

    #[test]
    fn log_ticks_fall_back_to_halves_and_integers() {
        // 只有 1 个十进位 → 用 1/2/5
        let set = log_ticks((1.0, 5.0), 6).unwrap();
        assert_eq!(set.values, vec![1.0, 2.0, 5.0]);
        assert_eq!(set.labels, vec!["1", "2", "5"]);

        // 只有 2 个十进位（1、10）→ 换更细的 1/2/5 档：1,2,5,10,20,50
        let set = log_ticks((1.0, 77.0), 6).unwrap();
        assert_eq!(set.values, vec![1.0, 2.0, 5.0, 10.0, 20.0, 50.0]);
        assert_eq!(set.labels, vec!["1", "2", "5", "10", "20", "50"]);

        // 十进位与 1/2/5 都不在域内 → 用 1..9 尾数
        let set = log_ticks((3.0, 4.0), 6).unwrap();
        assert_eq!(set.values, vec![3.0, 4.0]);
        assert_eq!(set.labels, vec!["3", "4"]);

        // 域落在 1.2..1.8：退回线性好看刻度，只留域内值
        let set = log_ticks((1.2, 1.8), 6).unwrap();
        assert_eq!(set.values, vec![1.2, 1.4, 1.6, 1.8]);
        assert_eq!(set.labels, vec!["1.2", "1.4", "1.6", "1.8"]);
    }

    #[test]
    fn log_ticks_thin_out_long_ranges() {
        let set = log_ticks((1.0, 1.0e9), 4).unwrap();
        assert_eq!(set.values.len(), 4);
        assert!(set.values.windows(2).all(|pair| pair[1] > pair[0]));
        assert!(set.values.iter().all(|value| (1.0..=1.0e9).contains(value)));
    }

    #[test]
    fn log_ticks_reject_non_positive_domains() {
        assert!(matches!(
            log_ticks((0.0, 10.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            log_ticks((-1.0, 10.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            log_ticks((1.0, 10.0), 1),
            Err(PlotError::BadTickCount(1))
        ));
    }
}
