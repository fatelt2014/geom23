// 代码风格鸿蒙化
// USD 未涉及：终端小工具，只算毫秒与印表
//! `step_log` 终端入口：不带参数（或 `--demo`）自检打表；`--stdin` / `--file` 把应用侧打出的原始步骤读数聚合成表。
//! 无参就是自检：IDE / 双击直接 run 也有一张表可看，不甩一段用法。
//!
//! 原始读数行格式（制表符分隔，应用侧设 `GEOM23_STEP_LOG=1` 时打）：
//! ```text
//! step_log<TAB>05 合成<TAB>1800.250<TAB>ok
//! ```
//! 聚合口径：按步骤名分桶，逐步骤出 次数 / 中位数 / 均值 / 最小 / 最大 / 失败数。

use std::io::Read;
use std::process::ExitCode;

use geom23_contracts::fs::FileSystem;
use geom23_platform::fs::SandboxFs;

use step_log::samples::Aggregator;
use step_log::table::{display_width, pad_right};
use step_log::{SampleSummary, StepLog};

const USAGE: &str = "用法：
  step_log                       不带参数 = --demo：自检打一张示例步骤表
  step_log --demo                 自检：打一张示例步骤表
  step_log --stdin                从标准输入读原始步骤读数并聚合
  step_log --file <路径>          从文件读原始步骤读数并聚合
  step_log -h, --help             打这段";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("--demo") => {
            run_demo();
            ExitCode::SUCCESS
        }
        Some("--stdin") => {
            let mut buffer = String::new();
            match std::io::stdin().read_to_string(&mut buffer) {
                Ok(_) => aggregate_and_print(&buffer),
                Err(error) => {
                    eprintln!("step_log：读标准输入失败：{error}");
                    ExitCode::from(2)
                }
            }
        }
        Some("--file") => {
            let Some(path) = args.get(1) else {
                eprintln!("step_log：--file 后面要跟读数文件路径");
                return ExitCode::from(2);
            };
            let fs = match SandboxFs::new("") {
                Ok(fs) => fs,
                Err(error) => {
                    eprintln!("step_log：文件系统不可用：{error}");
                    return ExitCode::from(2);
                }
            };
            match fs
                .read(path)
                .map_err(|error| error.to_string())
                .and_then(|bytes| String::from_utf8(bytes).map_err(|error| error.to_string()))
            {
                Ok(text) => aggregate_and_print(&text),
                Err(error) => {
                    eprintln!("step_log：读 {path} 失败：{error}");
                    ExitCode::from(2)
                }
            }
        }
        Some("-h") | Some("--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("step_log：不认识的参数 `{other}`\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// 自检：用 [`StepLog`] 记两条阶段 + 一条步骤，打一张表。
fn run_demo() {
    let mut log = StepLog::new("step_log 自检");
    log.timed("01 准备", || {
        std::hint::black_box(1 + 1);
    });
    log.timed("02 出图", || {
        std::hint::black_box(2 + 2);
    });
    log.measure_ok("03 收尾", || std::hint::black_box(3 + 3));
    log.print();
}

/// 聚合原始读数并打表；有失败读数或一条都没解析出来 → 出口码 1。
fn aggregate_and_print(text: &str) -> ExitCode {
    let mut aggregator = Aggregator::new();
    let parsed = aggregator.extend_from_text(text);
    let rows = aggregator.summaries();
    if parsed == 0 {
        eprintln!("step_log：一条读数都没解析出来（行格式：step_log\\t步骤名\\t毫秒\\tok|fail）");
        return ExitCode::from(1);
    }
    let failures = aggregator.total_failures();
    println!(
        "步骤聚合：{parsed} 条读数，{} 个步骤，失败 {failures} 次",
        rows.len()
    );
    print_summaries(rows);
    if failures > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// 打印聚合表：每步一行（次数 / 中位数 / 均值 / 最小 / 最大 / 失败）。
fn print_summaries(rows: &[SampleSummary]) {
    let width = rows
        .iter()
        .map(|row| display_width(&row.name))
        .max()
        .unwrap_or(0)
        .max(12);
    println!("┌─ 步骤耗时聚合（逐步骤中位数）");
    for row in rows {
        let mark = if row.failures == 0 { "✅" } else { "❌" };
        println!(
            "│ {mark} {}  次数 {:>4}  中位数 {:>10} ms  均值 {:>10} ms  最小 {:>10} ms  最大 {:>10} ms  失败 {}",
            pad_right(&row.name, width),
            row.count(),
            format_ms(row.median()),
            format_ms(row.mean()),
            format_ms(row.min()),
            format_ms(row.max()),
            row.failures
        );
    }
    println!("└─ 共 {} 个步骤", rows.len());
}

/// 毫秒格式化（`None` 给 `--`：未测 ≠ 0）。
fn format_ms(value: Option<f64>) -> String {
    match value {
        Some(ms) => format!("{ms:.2}"),
        None => String::from("--"),
    }
}
