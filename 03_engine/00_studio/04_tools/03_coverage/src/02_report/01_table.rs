//! 报表格：按库汇总 + 逐条欠账，`--emit` 时给探针模板。
//!
//! 宽度用 `api_probe::width`（中文占两列），跟 `01_api_probe` 同一套，不另写一份。

use std::collections::BTreeMap;

use api_probe::width::pad;

use crate::manifest::{Kind, Report};

/// 打汇总表 + 欠账明细。
pub fn print(report: &Report) {
    // 按库汇总：库 → (全量, 已探针, 需实例, 可补)
    let mut by_lib: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for row in &report.rows {
        let slot = by_lib.entry(row.entry.lib.as_str()).or_insert([0; 4]);
        slot[0] += 1;
        match row.kind {
            Kind::Probed => slot[1] += 1,
            Kind::NeedsInstance => slot[2] += 1,
            Kind::Gap => slot[3] += 1,
        }
    }

    let w_lib = by_lib.keys().map(|k| k.len()).max().unwrap_or(3).max(2);
    println!(
        "{}  {}  {}  {}  {}  覆盖率",
        pad("库", w_lib),
        pad("函数", 6),
        pad("已探针", 8),
        pad("需实例", 8),
        pad("可补", 6)
    );
    println!(
        "{}+-{}+-{}+-{}+-{}+-{}",
        "-".repeat(w_lib),
        "-".repeat(6),
        "-".repeat(8),
        "-".repeat(8),
        "-".repeat(6),
        "-".repeat(8)
    );

    for (lib, n) in &by_lib {
        let probe_share = if n[0] == 0 {
            0.0
        } else {
            n[1] as f64 / n[0] as f64 * 100.0
        };
        println!(
            "{}  {}  {}  {}  {}  {:.1}%",
            pad(lib, w_lib),
            pad(&n[0].to_string(), 6),
            pad(&n[1].to_string(), 8),
            pad(&n[2].to_string(), 8),
            pad(&n[3].to_string(), 6),
            probe_share
        );
    }

    println!(
        "{}+-{}+-{}+-{}+-{}+-{}",
        "-".repeat(w_lib),
        "-".repeat(6),
        "-".repeat(8),
        "-".repeat(8),
        "-".repeat(6),
        "-".repeat(8)
    );
    let total = report.total();
    let share = if total == 0 {
        0.0
    } else {
        report.probed() as f64 / total as f64 * 100.0
    };
    println!(
        "合计 {} 条：已探针 {}（{:.1}%）· 需实例 {} · 可补 {}",
        total,
        report.probed(),
        share,
        report.needs_instance(),
        report.gaps()
    );

    // 欠账明细：只列「可补」，需实例的不列——列了也没法补。
    let gaps: Vec<_> = report.rows.iter().filter(|r| r.kind == Kind::Gap).collect();
    if gaps.is_empty() {
        println!("\n没有欠账。");
        return;
    }

    println!("\n可补的（自由函数，造参数就能跑）：");
    let w_name = gaps
        .iter()
        .map(|r| r.entry.key().len() + r.entry.lib.len() + 3)
        .max()
        .unwrap_or(20);
    let mut shown = 0usize;
    for r in &gaps {
        let full = format!("{}::{}", r.entry.lib, r.entry.key());
        println!("  {}", pad(&full, w_name));
        shown += 1;
        if shown >= 40 {
            println!(
                "  …还有 {} 条，用 `--lib <名字>` 逐库看",
                gaps.len() - shown
            );
            break;
        }
    }
}

/// 给「可补」的每条打一段探针模板。
pub fn emit(report: &Report) {
    let gaps: Vec<_> = report.rows.iter().filter(|r| r.kind == Kind::Gap).collect();
    if gaps.is_empty() {
        return;
    }
    println!("// ── 探针模板：把下面每条补进 01_api_probe/01_core/02_registry.rs ──");
    println!("// 补完记得在 CASES 里加一行：CaseDef {{ lib: \"…\", name: \"模块::函数\", repeat: SCALAR, call: … }}");
    println!();
    for r in gaps {
        let id = format!("{}_{}", r.entry.module.replace("::", "_"), r.entry.func);
        println!("// {}::{}", r.entry.lib, r.entry.key());
        println!("fn {id}() -> Case {{");
        println!(
            "    let _ = probe::keep(geom23_{}::{}::{}(/* TODO: 参数 */));",
            r.entry.lib, r.entry.module, r.entry.func
        );
        println!("    Ok(())");
        println!("}}");
        println!();
    }
}
