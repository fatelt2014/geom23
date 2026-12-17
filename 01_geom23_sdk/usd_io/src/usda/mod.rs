// USD 符合性待核：未过契约 §21 三闸
//! `usda` 文本读写入口：`import`（文本 → `Stage`，带安全上限与诊断）/ `export`（`Stage` → 文本，确定性）。
//!
//! 解析覆盖本仓写出的全部 USD 原生属性（§18 对照表）+ 保留清单（§20）+ 材质图（§8）+ 实例/集合（§22）；
//! 不支持的特性按 §25.5 上限拒绝或按 §20 进 bag，不静默丢。

mod ast;
mod convert;
mod lexer;
mod parser;
mod writer;

use crate::IoError;
use geom23_usd::{Diagnostics, Limits, Stage};

/// 解析 `usda` 文本为 `Stage`。语法 / 安全上限失败返回 `IoError`（码同规范 §25.5）。
pub fn import(src: &str, limits: &Limits, diags: &mut Diagnostics) -> Result<Stage, IoError> {
    let layer = parser::parse_layer(src, limits)?;
    convert::build_stage(layer, limits, diags)
}

/// 序列化 `Stage` 为 `usda` 文本（单层单文件；恒 `upAxis="Z"`、`metersPerUnit=1`、`defaultPrim="World"`）。
pub fn export(stage: &Stage) -> String {
    writer::write_usda(stage)
}

/// 段名合法化：不合法字符替换为 `_`，首字符非字母/下划线则前缀 `_`（§1.4）。
pub(crate) fn sanitize_segment(s: &str) -> String {
    if geom23_usd::is_valid_segment(s) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 1);
    for (i, ch) in s.chars().enumerate() {
        let ok = if i == 0 {
            ch.is_ascii_alphabetic() || ch == '_'
        } else {
            ch.is_ascii_alphanumeric() || ch == '_'
        };
        out.push(if ok { ch } else { '_' });
    }
    if out.is_empty() {
        out.push('_');
    } else {
        let first = out.chars().next().unwrap();
        if !(first.is_ascii_alphabetic() || first == '_') {
            out.insert(0, '_');
        }
    }
    out
}
