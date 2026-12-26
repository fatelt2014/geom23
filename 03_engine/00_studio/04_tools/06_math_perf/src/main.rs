// 代码风格鸿蒙化
// USD 未涉及：只量数学库性能指标并印表
//! `06_math_perf`：数学库性能指标测试小工具（对应《数学库优化方案（百万面渲染负载）》的基线指标）。
//!
//! 一次跑完看这些指标（默认测 `render_f32` 的 f32 渲染热路径；`--suite f64` 测原 f64 Array API）：
//! - 顶点变换耗时（`render_f32::transform_points_into` 与 `matmul4_into`，预热 + 多轮取中位数）；
//! - 有效带宽（理论最小流量 ÷ 耗时，GB/s 与占 `--mem-bandwidth-gbs` 实测带宽基线的百分比）；
//! - 分配次数/帧（全局分配计数器，单次执行内的分配次数与字节数）；
//! - 浮点误差（与工具内参考实现的最大绝对误差 max|Δ|）；
//! - f32 参照内核：`(N,4)×(4,4)` 与 `1/√x`（P3 rsqrt 的前置基线）；
//! - 多核加速比（`std::thread` 按块切分 `Mat4::mul_point`，对比单核中位耗时）；
//! - 环境信息：CPU 型号、逻辑核、运行时指令集（sse4.2 / avx2 / fma / avx512f）与 `ufunc::backend_label()`。
//!
//! 每条用例按《数学库优化方案》的合格线 / 优秀线判定（耗时 ≤3 / ≤1.5 ms 每百万顶点、
//! 有效带宽 ≥85% / ≥95% 单核流式实测基线、每帧分配 0、误差 ≤1e-4 / ≤1e-5、多核加速比 ≥0.7× / ≥0.85×核数）。
//!
//! 读数照样经契约 `geom23_contracts::diagnostics::Diagnostics` 上报（复用 `api_probe::sink::ProbeSink`）：
//! 各用例中位耗时走 `span`，顶点变换的有效带宽 / 分配次数 / 浮点误差与多核加速比走 `counter`。
//!
//! 用法：`cargo run --release -p math_perf`、`-- --vertices 3000000`、`-- --rounds 7`、
//! `-- --threads 8`、`-- --mem-bandwidth-gbs 25`、`-- --check`。

#[path = "00_cli/01_args.rs"]
mod args;
#[path = "01_core/03_cases.rs"]
mod cases;
#[path = "01_core/06_cases_f32.rs"]
mod cases_f32;
#[path = "01_core/02_harness.rs"]
mod harness;
#[path = "01_core/05_host.rs"]
mod host;
#[path = "02_report/01_table.rs"]
mod table;
#[path = "01_core/04_verdict.rs"]
mod verdict;

#[path = "01_core/01_alloc.rs"]
mod alloc;

use std::process::ExitCode;

use api_probe::sink::ProbeSink;
use geom23_contracts::diagnostics::Diagnostics;

use verdict::{Grade, Thresholds};

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "-h" || a == "--help") {
        println!("{}", args::USAGE);
        return ExitCode::SUCCESS;
    }
    let run_args = match args::parse(&argv) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}\n\n{}", args::USAGE);
            return ExitCode::from(2);
        }
    };

    let report = match host::run(&run_args) {
        Ok(r) => r,
        Err(msg) => {
            eprintln!("math_perf：{msg}");
            return ExitCode::from(2);
        }
    };
    let threads = report.parallel.as_ref().map(|p| p.threads).unwrap_or(1);
    let thresholds = Thresholds {
        vertices: report.vertices,
        theory_gbs: report.bandwidth_gbs,
        threads,
    };
    table::print(&report, &thresholds);

    // 读数经契约 Diagnostics 上报（与性能面板 / step_log 同一个读数口）。
    let mut sink = ProbeSink::new();
    for c in &report.cases {
        sink.span(c.title, c.ms, true);
    }
    if let Some(p) = &report.parallel {
        sink.span("多核加速比（顶点变换）", p.ms, true);
    }
    if let Some(first) = report.cases.first() {
        sink.counter("math_perf::顶点变换_有效带宽_gbs", first.gbps());
        sink.counter("math_perf::顶点变换_每帧分配次数", first.allocs as f64);
        sink.counter("math_perf::顶点变换_浮点误差_max", first.max_err);
    }
    if let Some(p) = &report.parallel {
        sink.counter("math_perf::多核加速比", p.speedup());
    }
    table::print_diagnostics(&sink);

    if run_args.check {
        let case_failed = report
            .cases
            .iter()
            .any(|c| thresholds.judge_case(c).grade == Grade::Fail);
        let speed_failed = report
            .parallel
            .as_ref()
            .map(|p| thresholds.judge_speedup(p.speedup()) == Grade::Fail)
            .unwrap_or(false);
        if case_failed || speed_failed {
            eprintln!("math_perf：有指标未达合格线（--check 返回 1）");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}
