//! 终端表格：一行一个 API，末尾给汇总与覆盖率。
//!
//! 只管排版，不做测量——宽度的活交给 [`crate::width`]。

use crate::probe::Probe;
use crate::width::pad;

// 这里不写"清单共几条"——那是 `03_coverage` 的活。两个工具各写一个总数，
// 迟早对不上，覆盖率就会变成谎话。

/// 打表。
pub fn print(probes: &[Probe], baseline_ns: f64) {
    let w_lib = probes
        .iter()
        .map(|p| p.lib.chars().count())
        .max()
        .unwrap_or(2);
    let w_name = probes
        .iter()
        .map(|p| p.name.chars().count())
        .max()
        .unwrap_or(3);
    let w_time = 16;

    println!(
        "{}  {}  {}  结果",
        pad("库", w_lib),
        pad("API", w_name),
        pad("耗时", w_time)
    );
    let rule = format!(
        "{}+-{}+-{}+-{}",
        "-".repeat(w_lib),
        "-".repeat(w_name),
        "-".repeat(w_time),
        "-".repeat(12)
    );
    println!("{rule}");

    for p in probes {
        println!(
            "{}  {}  {}  {}",
            pad(p.lib, w_lib),
            pad(p.name, w_name),
            pad(&p.time_cell(), w_time),
            p.result_cell()
        );
    }

    println!("{rule}");

    let ok = probes.iter().filter(|p| p.ok).count();
    let err = probes
        .iter()
        .filter(|p| !p.ok && p.note.as_deref() != Some("panic"))
        .count();
    let panicked = probes
        .iter()
        .filter(|p| p.note.as_deref() == Some("panic"))
        .count();
    println!(
        "{ok} 项 ok / {err} 项 err / {panicked} 项 panic · 基线 {baseline_ns:.2} ns/次 · {} 条探针（覆盖率看 03_coverage）",
        probes.len()
    );

    let below = probes.iter().filter(|p| p.ok && p.ns < baseline_ns).count();
    if below > 0 {
        println!(
            "提示：{below} 条耗时低于基线，读数被循环开销主导，不能当性能看（要看差值，或改用更外层的 API 测）。"
        );
    }
}

/// 打契约 `Diagnostics` 那张表：证明确实经契约上报，而不是工具自留一份读数。
///
/// 只打平均毫秒与成败计数；错误文本不在契约里（契约只给布尔），仍在上面那张表的「结果」列。
pub fn print_sink(sink: &crate::sink::ProbeSink) {
    let rows = sink.rows();
    let samples: u64 = rows.iter().map(|r| r.samples).sum();
    let failed = sink.failed_total();
    println!(
        "契约 Diagnostics 上报：{} 行 / {samples} 次采样 / 失败 {failed} 次（同名累加，成败按次计）",
        rows.len()
    );

    let w_name = rows
        .iter()
        .map(|r| r.name.chars().count())
        .max()
        .unwrap_or(3);
    println!("{}  {}  成败", pad("API", w_name), pad("平均", 14));
    for r in rows {
        // 自适应单位：契约里统一是毫秒，但终端上 0.0000 ms 会把 ns 级 API 打成「零」。
        let mean = match r.mean_ms() {
            Some(ms) if ms >= 1.0 => format!("{ms:.3} ms"),
            Some(ms) if ms >= 0.001 => format!("{:.3} us", ms * 1e3),
            Some(ms) => format!("{:.2} ns", ms * 1e6),
            None => "--".to_string(),
        };
        let verdict = if r.all_ok() {
            format!("ok x{}", r.ok)
        } else {
            format!("ok x{} / err x{}", r.ok, r.failed)
        };
        println!("{}  {}  {verdict}", pad(r.name, w_name), pad(&mean, 14));
    }
}
