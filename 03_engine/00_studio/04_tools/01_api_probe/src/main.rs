//! `api_probe` 入口：解析参数 → 跑清单 → 打表 → 给退出码。
//!
//! 逻辑都在 [`api_probe`] 库里；这里只做「连起来」。
//! 同目录另两个工具（`02_api_bench` / `03_coverage`）复用同一个库的清单，
//! 所以清单只能定义一次——见 `01_core/02_registry.rs`。

use std::process::ExitCode;

use api_probe::{args, probe, registry, sink, table};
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

    if run_args.list {
        registry::print_list();
        return ExitCode::SUCCESS;
    }

    let probes = registry::run(&run_args);
    if probes.is_empty() {
        eprintln!("没有匹配的探针；`--list` 看清单，`--lib math` 只跑 math。");
        return ExitCode::from(2);
    }

    let baseline = probe::baseline_ns(200_000);

    // 读数经契约 `Diagnostics::span` 上报（一次带耗时 + 成败），再从同一张表打终端。
    // 工具不自留第二套读数口径——表里看到的和任何其它 `Diagnostics` 实现方拿到的是同一份。
    let mut sink = sink::ProbeSink::new();
    for p in &probes {
        sink.span(p.name, p.ns / 1e6, p.ok);
    }
    table::print(&probes, baseline);
    table::print_sink(&sink);

    // 退出码口径：panic 一定非 0（那是工具或 API 崩了）；
    // 普通 err 是「被测 API 自己报的错」，清单里还有故意造的失败样本，
    // 所以只有 `--strict` 时才算失败。
    let panicked = probes.iter().any(|p| p.note.as_deref() == Some("panic"));
    let errored = probes.iter().any(|p| !p.ok);
    if panicked || (run_args.strict && errored) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
