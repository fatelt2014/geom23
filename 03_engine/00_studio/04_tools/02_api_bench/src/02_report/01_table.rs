//! 报表格：一行一个 API，p50 / p99 / 总调用数；末尾给尖刺提示。
//!
//! 宽度用 `api_probe::width`，跟 `01_api_probe` 同一套。

use api_probe::width::pad;

use crate::bench::Outcome;

/// 按 p99/p50 的倍数给一句判断：超过 3 倍就点出来。
const SPIKE_RATIO: f64 = 3.0;

/// 打表。
pub fn print(outcome: &Outcome) {
    // 按 p50 从慢到快排：先看贵的，后面是零头。
    let mut rows: Vec<_> = outcome.done.iter().collect();
    rows.sort_by(|a, b| {
        b.p50_ns
            .partial_cmp(&a.p50_ns)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let w_lib = rows.iter().map(|b| b.lib.len()).max().unwrap_or(3).max(2);
    let w_name = rows.iter().map(|b| b.name.len()).max().unwrap_or(3).max(3);

    println!(
        "{}  {}  {}  {}  n",
        pad("库", w_lib),
        pad("API", w_name),
        pad("p50", 12),
        pad("p99", 12)
    );
    println!(
        "{}+-{}+-{}+-{}+-{}",
        "-".repeat(w_lib),
        "-".repeat(w_name),
        "-".repeat(12),
        "-".repeat(12),
        "-".repeat(9)
    );

    let mut spikes = Vec::new();
    for b in &rows {
        let (v50, unit) = human(b.p50_ns);
        let (v99, _) = human_in(b.p99_ns, unit);
        if b.p99_ns > b.p50_ns * SPIKE_RATIO {
            spikes.push((b.name, b.p99_ns / b.p50_ns.max(f64::MIN_POSITIVE)));
        }
        println!(
            "{}  {}  {}  {}  {}",
            pad(b.lib, w_lib),
            pad(b.name, w_name),
            pad(&format!("{v50:.2} {unit}"), 12),
            pad(&format!("{v99:.2} {unit}"), 12),
            b.calls
        );
    }

    println!(
        "{}+-{}+-{}+-{}+-{}",
        "-".repeat(w_lib),
        "-".repeat(w_name),
        "-".repeat(12),
        "-".repeat(12),
        "-".repeat(9)
    );
    println!(
        "{} 条基准完 · {} 条跳过（被测 API 报错或 panic）",
        rows.len(),
        outcome.skipped.len()
    );

    for s in &outcome.skipped {
        println!("  跳过 {}：{}", s.name, s.why);
    }

    if !spikes.is_empty() {
        println!("\n尖刺（p99 超过 p50 的 {SPIKE_RATIO:.0} 倍，值得看是不是分配抖动）：");
        for (name, ratio) in &spikes {
            println!("  {name}  p99/p50 = {ratio:.1}x");
        }
    }
}

/// 自适应单位：返回 (数值, 单位)。
fn human(ns: f64) -> (f64, &'static str) {
    if ns >= 1e6 {
        (ns / 1e6, "ms")
    } else if ns >= 1e3 {
        (ns / 1e3, "us")
    } else {
        (ns, "ns")
    }
}

/// 用指定单位换算（p99 跟 p50 同一单位，便于横向比）。
fn human_in(ns: f64, unit: &str) -> (f64, &str) {
    match unit {
        "ms" => (ns / 1e6, unit),
        "us" => (ns / 1e3, unit),
        _ => (ns, unit),
    }
}
