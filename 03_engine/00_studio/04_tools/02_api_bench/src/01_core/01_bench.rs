//! 量法：按批采样，出 p50 / p99。
//!
//! 一条 = `batches` 个样本，每个样本是「一批 `batch` 次调用」的平均耗时。
//! 打点开销（约 58 ns）摊到每次调用只有 `58 / batch` 纳秒，批够大就可忽略。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use crate::args::Args;
use api_probe::registry::{CaseDef, CASES};

/// 一条基准结果。
pub struct Bench {
    /// 归属库。
    pub lib: &'static str,
    /// API 名。
    pub name: &'static str,
    /// 中位数，纳秒/次。
    pub p50_ns: f64,
    /// 99 分位，纳秒/次。
    pub p99_ns: f64,
    /// 总调用次数。
    pub calls: u64,
}

/// 一条没能跑起来（被测 API 报错或 panic）。
pub struct Skipped {
    /// API 名。
    pub name: &'static str,
    /// 原因。
    pub why: String,
}

/// 一轮基准：`done` 是结果，`skipped` 是被跳过的。
pub struct Outcome {
    /// 正常跑完的。
    pub done: Vec<Bench>,
    /// 跳过的。
    pub skipped: Vec<Skipped>,
}

/// 默认采样批数：200 批足够估 p99（第 198 个样本）。
const DEFAULT_BATCHES: u64 = 200;

/// 跑一轮。
pub fn run(args: &Args) -> Outcome {
    let batches = args.batches.unwrap_or(DEFAULT_BATCHES);
    let mut done = Vec::new();
    let mut skipped = Vec::new();

    for case in CASES {
        if !args.libs.is_empty() && !args.libs.iter().any(|l| l == case.lib) {
            continue;
        }
        match measure(case, batches) {
            Ok(b) => done.push(b),
            Err(why) => skipped.push(Skipped {
                name: case.name,
                why,
            }),
        }
    }

    Outcome { done, skipped }
}

/// 批大小：按条目档位推，让总调用数落在 20 万上下。
fn batch_size(repeat: u64) -> u64 {
    (repeat / 100).clamp(1, 1_000)
}

/// 量一条。
fn measure(case: &CaseDef, batches: u64) -> Result<Bench, String> {
    let batch = batch_size(case.repeat);
    let mut samples: Vec<f64> = Vec::with_capacity(batches as usize);

    let guard = catch_unwind(AssertUnwindSafe(|| {
        for _ in 0..batches {
            let start = Instant::now();
            for _ in 0..batch {
                match std::hint::black_box((case.call)()) {
                    Ok(()) => {}
                    Err(why) => return Err(why),
                }
            }
            let per_call = start.elapsed().as_nanos() as f64 / batch as f64;
            samples.push(per_call);
        }
        Ok(())
    }));

    match guard {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(why),
        Err(_) => return Err("panic".to_string()),
    }

    if samples.is_empty() {
        return Err("没采到样本".to_string());
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    Ok(Bench {
        lib: case.lib,
        name: case.name,
        p50_ns: percentile(&samples, 50.0),
        p99_ns: percentile(&samples, 99.0),
        calls: batches * batch,
    })
}

/// 线性插值分位（样本已排序）。
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = (p / 100.0) * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    if lo == hi {
        return sorted[lo];
    }
    let t = rank - lo as f64;
    sorted[lo] * (1.0 - t) + sorted[hi] * t
}

#[cfg(test)]
mod tests {
    use super::{batch_size, percentile};

    #[test]
    fn percentile_hits_known_points() {
        let s = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((percentile(&s, 50.0) - 3.0).abs() < 1e-9);
        assert!((percentile(&s, 0.0) - 1.0).abs() < 1e-9);
        assert!((percentile(&s, 100.0) - 5.0).abs() < 1e-9);
        // 99 分位落在 4 和 5 之间。
        assert!(percentile(&s, 99.0) > 4.9);
    }

    #[test]
    fn batch_size_follows_tier() {
        assert_eq!(batch_size(10_000_000), 1_000);
        assert_eq!(batch_size(100_000), 1_000);
        assert_eq!(batch_size(10_000), 100);
        // 失败样本 repeat=1，批也得是 1，别硬套 1000。
        assert_eq!(batch_size(1), 1);
    }

    #[test]
    fn single_sample_is_itself() {
        assert_eq!(percentile(&[7.0], 99.0), 7.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }
}
