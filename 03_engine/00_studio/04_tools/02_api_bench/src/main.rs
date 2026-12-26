//! `02_api_bench`：批量基准，出 p50 / p99。
//!
//! 和 `01_api_probe` 的分工：探针给「单次均值」，一眼看快慢量级；这里给**分布**，
//! 用来看「有没有尖刺」——均值一样的两个 API，p99 差 10 倍意味着一个稳一个抖。
//!
//! 为什么按「批」采样而不是每次打点：`Instant::now()` 自身约 58 ns（Windows 实测），
//! 单次打点会把 2.6 ns 的点积淹掉 22 倍。改成「一批 1000 次只打两次点」，
//! 打点开销摊到每次 0.06 ns，对结果的影响可忽略。
//!
//! 每条的批大小按 `registry` 的档位推（1e7 / 1e5 / 1e4），保证总调用数在 20 万上下，
//! 重活不会把整轮拖成几分钟。
//!
//! 用法：`cargo run --release -p api_bench`、`--lib math`、`--batches 500`。

#[path = "00_cli/01_args.rs"]
mod args;
#[path = "01_core/01_bench.rs"]
mod bench;
#[path = "02_report/01_table.rs"]
mod table;

use std::process::ExitCode;

use api_probe::sink::ProbeSink;
use api_probe::table as probe_table;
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

    let results = bench::run(&run_args);
    if results.done.is_empty() {
        eprintln!("没有可基准的条目（可能全被筛掉了，或全都在报错）。");
        return ExitCode::from(2);
    }
    table::print(&results);

    // 读数经契约 `Diagnostics` 上报：p50 当 sample，失败条目只报 outcome（无耗时可报）。
    let mut sink = ProbeSink::new();
    for b in &results.done {
        sink.span(b.name, b.p50_ns / 1e6, true);
    }
    for s in &results.skipped {
        sink.outcome(s.name, false);
    }
    probe_table::print_sink(&sink);

    ExitCode::SUCCESS
}
