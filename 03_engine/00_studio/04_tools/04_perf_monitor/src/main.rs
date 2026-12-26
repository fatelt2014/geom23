//! `04_perf_monitor`：跑一次、看结果——统计 CPU / GPU 使用率、FPS、帧耗时 ms。
//!
//! 两类来源，分工清楚：
//! - **CPU / GPU 使用率**：走 Windows CIM 性能计数器（`Win32_PerfFormattedData_*`，类名与语言无关）。
//!   CPU 取 `_Total` 的 `PercentProcessorTime`；GPU 取各引擎（3D / Copy / …）按进程求和后的
//!   **最高一路**（与任务管理器「GPU」总利用率同口径），夹到 0..100。
//! - **FPS / ms**：不挂钩子、不注入进程，只数**帧标记**——被测应用每画完一帧发一次标记
//!   （UDP 一个数据报 / stdin 一行 / 内置演示节拍）。本工具按采样窗口数帧：
//!   `FPS = 窗口帧数 ÷ 窗口秒数`，`ms = 窗口毫秒 ÷ 帧数`。不给帧源时两列显示 `--`。
//!
//! 读数照样经契约 `geom23_contracts::diagnostics::Diagnostics` 上报（复用 `api_probe::sink::ProbeSink`）：
//! CPU% / GPU% / FPS 是瞬时量走 `counter`，帧耗时走 `span`（同名 `perf::frame_ms`，平均与次数同表）。
//!
//! 用法：`cargo run --release -p perf_monitor`、`-- --demo`、`-- --port 47800`、`-- --stdin`。

#[path = "00_cli/01_args.rs"]
mod args;
#[path = "01_core/02_frames.rs"]
mod frames;
#[path = "01_core/03_host.rs"]
mod host;
#[path = "01_core/01_sample.rs"]
mod sample;
#[path = "02_report/01_table.rs"]
mod table;

use std::process::ExitCode;

use api_probe::sink::ProbeSink;
use geom23_contracts::diagnostics::Diagnostics;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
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
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    table::print(&report);

    // 读数经契约 Diagnostics 上报：瞬时量（CPU% / GPU% / FPS）走 counter，
    // 帧耗时走 span（同名累加出均值与次数，与面板、step_log 同一个上报口）。
    let mut sink = ProbeSink::new();
    for s in &report.samples {
        sink.counter("perf::cpu_pct", s.cpu_pct);
        sink.counter("perf::gpu_pct", s.gpu_pct);
        if let Some(fps) = s.fps {
            sink.counter("perf::fps", fps);
        }
        if let Some(ms) = s.frame_ms {
            sink.span("perf::frame_ms", ms, true);
        }
    }
    if !sink.rows().is_empty() || !sink.counters().is_empty() {
        table::print_diagnostics(&sink);
    }

    ExitCode::SUCCESS
}
