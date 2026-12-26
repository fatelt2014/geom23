// 代码风格鸿蒙化
// USD 未涉及：只印终端表格与中文标注
//! 终端输出：指标表（耗时 / 有效带宽 / 分配 / 浮点误差 / 判定）+
//! SIMD 与硬件口径 + f32 参照内核 + 多核加速比 + 契约 Diagnostics 中文标注。
//!
//! 排版复用 `api_probe::width`（中文占两列），不另写宽度函数。

use api_probe::sink::ProbeSink;
use api_probe::width::{disp_width, pad};

use crate::host::Report;
use crate::verdict::{
    Grade, Thresholds, Verdict, BW_GOOD, BW_PASS, ERR_GOOD, ERR_PASS, SPEEDUP_GOOD, SPEEDUP_PASS,
};

fn pad_left(text: &str, width: usize) -> String {
    let w = disp_width(text);
    if w >= width {
        text.to_string()
    } else {
        format!("{}{}", " ".repeat(width - w), text)
    }
}

fn format_ms(ms: f64) -> String {
    if !ms.is_finite() {
        return "--".to_string();
    }
    if ms < 0.1 {
        format!("{ms:.3} ms")
    } else if ms < 100.0 {
        format!("{ms:.2} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

fn format_err(err: f64) -> String {
    if err.is_finite() {
        format!("{err:.2e}")
    } else {
        err.to_string()
    }
}

fn format_alloc(allocs: u64, bytes: u64) -> String {
    if allocs == 0 {
        "0 次".to_string()
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        if mb >= 0.1 {
            format!("{allocs} 次 / {mb:.1} MB")
        } else {
            format!("{allocs} 次 / {bytes} B")
        }
    }
}

fn isa_text(isa: &[(&'static str, bool)]) -> String {
    if isa.is_empty() {
        return "未知（非 x86_64）".to_string();
    }
    isa.iter()
        .map(|(name, ok)| format!("{name} {}", if *ok { "✓" } else { "✗" }))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn verdict_text(v: &Verdict) -> String {
    match v.grade {
        Grade::Excellent | Grade::Pass => v.grade.label().to_string(),
        Grade::Fail => {
            if v.failed.is_empty() {
                "未达合格".to_string()
            } else {
                format!("未达合格（{}）", v.failed.join("、"))
            }
        }
    }
}

const COLS: usize = 7;

fn print_table(header: &[&str; COLS], rows: &[[String; COLS]], right: &[bool; COLS]) {
    let mut widths = [0usize; COLS];
    for (i, h) in header.iter().enumerate() {
        widths[i] = disp_width(h);
    }
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(disp_width(cell));
        }
    }
    let mut line = String::new();
    for i in 0..COLS {
        let cell = pad(header[i], widths[i]);
        if i > 0 {
            line.push_str("  ");
        }
        line.push_str(&cell);
    }
    println!("{}", line.trim_end());
    let rule: usize = widths.iter().sum::<usize>() + 2 * (COLS - 1);
    println!("{}", "-".repeat(rule));
    for row in rows {
        let mut line = String::new();
        for i in 0..COLS {
            let cell = if right[i] {
                pad_left(&row[i], widths[i])
            } else {
                pad(&row[i], widths[i])
            };
            if i > 0 {
                line.push_str("  ");
            }
            line.push_str(&cell);
        }
        println!("{}", line.trim_end());
    }
}

/// 打整份报告。
pub fn print(report: &Report, thresholds: &Thresholds) {
    println!("math_perf · 数学库性能指标测试（百万面渲染负载）");
    println!(
        "负载：{} 顶点（{} 套件；预热 1 轮、计时 {} 轮取中位数）",
        report.vertices, report.suite, report.rounds
    );
    println!(
        "硬件：{}｜逻辑核 {}｜运行时指令集 {}",
        report.host.cpu,
        report.host.logical_cores,
        isa_text(&report.host.isa)
    );
    println!(
        "单核流式实测带宽基线：{:.1} GB/s（默认 27；按本机实测覆盖 --mem-bandwidth-gbs）",
        report.bandwidth_gbs
    );
    println!();

    let header = [
        "指标",
        "单核耗时(中位)",
        "有效带宽",
        "占基线",
        "分配/帧",
        "浮点误差",
        "判定",
    ];
    let right = [false, true, true, true, false, true, false];
    let rows: Vec<[String; COLS]> = report
        .cases
        .iter()
        .map(|c| {
            let verdict = thresholds.judge_case(c);
            let pct = if thresholds.theory_gbs > 0.0 {
                c.gbps() / thresholds.theory_gbs * 100.0
            } else {
                0.0
            };
            [
                c.title.to_string(),
                format_ms(c.ms),
                format!("{:.2} GB/s", c.gbps()),
                format!("{pct:.0}%"),
                format_alloc(c.allocs, c.alloc_bytes),
                format_err(c.max_err),
                verdict_text(&verdict),
            ]
        })
        .collect();
    print_table(&header, &rows, &right);
    println!();
    println!(
        "判定门槛：单核耗时 ≤{:.2} ms 合格 / ≤{:.2} ms 优秀（仅顶点变换两行，按 N/100 万折算）；有效带宽 ≥{:.0}% 实测基线 合格 / ≥{:.0}% 优秀；每帧分配 = 0；浮点误差 ≤{err_pass:.0e} 合格 / ≤{err_good:.0e} 优秀",
        thresholds.time_pass_ms(),
        thresholds.time_good_ms(),
        BW_PASS * 100.0,
        BW_GOOD * 100.0,
        err_pass = ERR_PASS,
        err_good = ERR_GOOD,
    );
    println!();

    println!("SIMD 向量化（cargo asm 口径）");
    println!("  运行时指令集：{}", isa_text(&report.host.isa));
    println!(
        "  库 ufunc 后端标签：{}（ufunc::backend_label()；建成默认标量，SIMD 内核尚未手写）",
        report.host.backend_label
    );
    println!("  汇编核验：热点循环是否含 vfmadd / vmovups 需外部跑 cargo asm（本工具不代跑）");
    println!();

    let r = &report.f32_refs;
    let ref_pct = if thresholds.theory_gbs > 0.0 {
        r.transform_gbps / thresholds.theory_gbs * 100.0
    } else {
        0.0
    };
    println!("f32 参照内核（工具内标量循环，非库 API；仅供看硬件量级）");
    println!(
        "  (N,4)×(4,4) f32 行×矩阵：{}｜{:.2} GB/s（{:.0}% 基线）｜理论流量 {:.1} MB｜缓冲预分配 0 次分配",
        format_ms(r.transform_ms),
        r.transform_gbps,
        ref_pct,
        r.transform_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "  1/√x f32（rsqrt 前置基线）：{}｜{:.1} Melem/s｜{:.2} GB/s｜{} 元素",
        format_ms(r.rsqrt_ms),
        r.rsqrt_melems,
        r.rsqrt_gbps,
        r.rsqrt_count
    );
    println!(
        "  rsqrt 达标线（对照此行）：吞吐 ≥ 3× 此行（≥ {:.1} Melem/s）；误差 ≤{err_pass:.0e} 合格 / ≤{err_good:.0e} 优秀；库已提供 explog::rsqrt（f64 Array 版，见上表）",
        r.rsqrt_melems * 3.0,
        err_pass = ERR_PASS,
        err_good = ERR_GOOD,
    );
    println!();

    match &report.parallel {
        Some(p) => {
            let speedup = p.speedup();
            let grade = thresholds.judge_speedup(speedup);
            let ratio = speedup / p.threads.max(1) as f64;
            let t = p.threads.max(1) as f64;
            println!("多核加速比（顶点变换，std::thread 按块切分）");
            println!(
                "  单核 {}｜{} 线程 {}｜加速 {:.2}×（{:.2}×核数）",
                format_ms(p.single_ms),
                p.threads,
                format_ms(p.ms),
                speedup,
                ratio
            );
            println!(
                "  达标线：≥{:.2}×核数 = {:.2}× 合格 / ≥{:.2}×核数 = {:.2}× 优秀 → {}",
                SPEEDUP_PASS,
                SPEEDUP_PASS * t,
                SPEEDUP_GOOD,
                SPEEDUP_GOOD * t,
                grade.label()
            );
        }
        None => {
            println!("多核加速比：单线程运行（--threads 1 或只有 1 个逻辑核），跳过");
        }
    }
}

fn counter_value_text(name: &str, value: f64) -> String {
    if name.contains("次数") {
        format!("{value:.0}")
    } else if name.contains("误差") {
        format!("{value:.2e}")
    } else {
        format!("{value:.3}")
    }
}

fn counter_unit(name: &str) -> &'static str {
    match name {
        "math_perf::顶点变换_有效带宽_gbs" => " GB/s",
        "math_perf::顶点变换_每帧分配次数" => " 次",
        "math_perf::多核加速比" => "×",
        _ => "",
    }
}

/// 打契约 `Diagnostics` 上报读数（与性能面板 / step_log 同一个读数口）。
pub fn print_diagnostics(sink: &ProbeSink) {
    println!();
    println!("契约 Diagnostics 上报（与性能面板 / step_log 同一个读数口）：");
    for (name, value) in sink.counters() {
        println!(
            "  {name}：最后一拍 {}{}",
            counter_value_text(name, *value),
            counter_unit(name)
        );
    }
    for row in sink.rows() {
        let mean = row
            .mean_ms()
            .map(format_ms)
            .unwrap_or_else(|| "--".to_string());
        println!(
            "  {}：平均 {mean}｜上报 {} 次｜成功 {} 次｜失败 {} 次",
            row.name, row.samples, row.ok, row.failed
        );
    }
}
