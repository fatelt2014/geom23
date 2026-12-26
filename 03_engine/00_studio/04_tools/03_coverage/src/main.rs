//! `03_coverage`：把 `02_API` 的全量清单和 `api_probe` 的实有探针做差集。
//!
//! 为什么要有它：「每个 API 都能打印耗时」这句话不能只靠说——得能把
//! 「全量 2071 条」与「实有 36 条」放在一起，并且逐条说出剩下的是什么。
//! 判据照 `l0_geom23_contracts` 的 `contract_manifest` 测试：清单是源、实有是实，`实 ⊆ 源`。
//!
//! 三分类口径（别混）：
//! - **已探针**：`api_probe::registry::CASES` 里有同名条目；
//! - **需实例**：`Type::method` 形式，或签名带 `&self` / `&mut self`——要先造出对象，
//!   探针不做，归各库集成测试；
//! - **可补**：自由函数且没探针——这些才是真欠账，`--emit` 直接出模板。
//!
//! 用法：`cargo run -p coverage`、`cargo run -p coverage -- --emit`、`-- --lib math`。

#[path = "00_cli/01_args.rs"]
mod args;
#[path = "01_core/01_manifest.rs"]
mod manifest;
#[path = "02_report/01_table.rs"]
mod table;

use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let run_args = match args::parse(&argv) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}\n\n{}", args::USAGE);
            return ExitCode::from(2);
        }
    };

    let api_dir = run_args
        .api_dir
        .clone()
        .unwrap_or_else(args::default_api_dir);

    let entries = match manifest::load(&api_dir) {
        Ok(e) => e,
        Err(msg) => {
            eprintln!("读清单失败：{msg}");
            return ExitCode::from(2);
        }
    };
    if entries.is_empty() {
        eprintln!("清单是空的：{}", api_dir.display());
        return ExitCode::from(2);
    }

    let report = manifest::diff(entries, &run_args.libs);

    if run_args.emit {
        table::emit(&report);
    }
    table::print(&report);

    // 有「可补」就返回 1：覆盖率是欠账，不该绿着过去。
    if report.gaps() > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
