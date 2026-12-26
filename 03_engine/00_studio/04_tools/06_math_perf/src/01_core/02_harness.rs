// 代码风格鸿蒙化
// USD 未涉及：只计时与换算
//! 计时工具：预热后跑 N 轮取中位数；带宽换算等纯算术。
//!
//! 为什么不引 criterion：03_engine/00_studio/04_tools 的底线是零第三方依赖（见 `03_engine/00_studio/04_tools/00_说明.md`）。
//! 这里的口径与 criterion 常用档一致：固定输入、先预热、多轮采样取中位数，
//! 每次返回值过 `std::hint::black_box`，防止纯函数结果被常量折叠或整段消掉。

use std::time::Instant;

/// 一次计时的汇总（毫秒）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// 各轮中位数。
    pub median_ms: f64,
    /// 最快一轮。
    pub min_ms: f64,
    /// 最慢一轮。
    pub max_ms: f64,
}

/// 中位数（会就地排序；空切片给 0）。
pub fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = values.len() / 2;
    if values.len() % 2 == 0 {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    }
}

/// 把多轮耗时（毫秒）汇总成中位 / 最小 / 最大。
pub fn summarize(mut samples: Vec<f64>) -> Timing {
    if samples.is_empty() {
        return Timing {
            median_ms: 0.0,
            min_ms: 0.0,
            max_ms: 0.0,
        };
    }
    let min_ms = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max_ms = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let median_ms = median(&mut samples);
    Timing {
        median_ms,
        min_ms,
        max_ms,
    }
}

/// 预热 `warmup` 次，再计时 `rounds` 轮，返回汇总。
pub fn measure<F, R>(rounds: usize, warmup: usize, mut f: F) -> Timing
where
    F: FnMut() -> R,
{
    for _ in 0..warmup {
        std::hint::black_box(f());
    }
    let mut samples = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let start = Instant::now();
        let out = f();
        std::hint::black_box(out);
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    summarize(samples)
}

/// 有效带宽（GB/s）= 字节数 ÷ 秒数 ÷ 10^9；耗时为 0 或字节数为 0 时给 0。
pub fn gbps(bytes: u64, ms: f64) -> f64 {
    if bytes == 0 || !ms.is_finite() || ms <= 0.0 {
        return 0.0;
    }
    bytes as f64 / (ms / 1000.0) / 1e9
}

#[cfg(test)]
mod tests {
    use super::{gbps, measure, median, summarize};
    use std::cell::Cell;

    #[test]
    fn median_handles_odd_and_even_counts() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&mut []), 0.0);
    }

    #[test]
    fn summarize_keeps_min_max_and_median() {
        let t = summarize(vec![5.0, 1.0, 3.0]);
        assert_eq!(t.median_ms, 3.0);
        assert_eq!(t.min_ms, 1.0);
        assert_eq!(t.max_ms, 5.0);
    }

    #[test]
    fn gbps_converts_bytes_and_ms() {
        // 10 亿字节 / 1 秒 = 1 GB/s
        assert!((gbps(1_000_000_000, 1000.0) - 1.0).abs() < 1e-12);
        assert_eq!(gbps(0, 10.0), 0.0);
        assert_eq!(gbps(100, 0.0), 0.0);
    }

    #[test]
    fn measure_runs_warmup_plus_rounds() {
        let calls = Cell::new(0);
        let t = measure(4, 2, || {
            calls.set(calls.get() + 1);
            1u64
        });
        assert_eq!(calls.get(), 6, "预热 2 + 计时 4");
        assert!(t.median_ms >= 0.0 && t.min_ms <= t.median_ms && t.median_ms <= t.max_ms);
    }
}
