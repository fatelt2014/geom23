// USD 符合性待核：未过契约 §21 三闸
//! 是什么：geom23 USD 读写层（crate `geom23-usd-io`）——把 `geom23-usd` 的 `Stage`
//! 与 `usda` 文本、`usdz` 归档、sidecar JSON 互转。
//! 参数和返回：`usda::{import, export}`；`usdz::{read, write}`；`sidecar::{read, write}`；
//! `file::{load, save, load_bytes, save_bytes}`；`sha256::{digest, hex}`。
//! 一般用法：永远单层单文件导出（§21.13）；写入恒 `upAxis="Z"` / `metersPerUnit=1` / `defaultPrim=/World`，
//! 不做任何轴交换（§27）。
//! 边界：数据与求值在 `geom23-usd`；本 crate 只负责「文件 ↔ Stage」与安全上限（§25.5）。
//!
//! 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §18 属性对照、§20 保留清单、§21 组合与层、
//! §22 实例与集合、§24 边界与并置文件、§25.5 不可信输入加固、§27 方向契约。

#![forbid(unsafe_code)]

pub mod file;
pub mod sha256;
pub mod sidecar;
pub mod usda;
pub mod usdz;

/// 读写错误（诊断码 + 说明）。码与规范 §25.5 一致，例如 `usd.err.security.zip`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoError {
    pub code: &'static str,
    pub message: String,
}

impl IoError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for IoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for IoError {}
