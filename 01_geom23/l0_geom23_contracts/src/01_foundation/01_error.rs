//! 统一错误契约（Stable）。
//!
//! 手写 `Display` + `impl Error`，不用 `thiserror`：契约是全家族的根，
//! 它挂一个派生宏会把 `syn` / `proc-macro2` / `quote` / `unicode-ident` 一并带进
//! 所有下游 product，与 `00_doc/需求与目标/02_安全性保障.md` 的零三方底线冲突。
//! 四个变体的错误文本就这几行，手写没有任何维护负担。

use core::fmt;

/// 跨 crate 传递的唯一错误类型。
///
/// 契约层不做错误分类学：能落到这四档就够，细分留给实现方的内部错误。
#[derive(Debug)]
pub enum ContractError {
    /// Surface 代次过期：鸿蒙等平台上 Surface 被重建，提交前校验失败（§5 `surface`）。
    StaleGeneration,

    /// 明确不支持：跨家族传递特性缺口，禁止静默降级（§5、§7 `usd`）。
    Unsupported(&'static str),

    /// 后端层失败。
    Backend(String),

    /// io / 编解码失败。
    Io(String),
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleGeneration => f.write_str("surface generation is stale"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Backend(detail) => write!(f, "backend: {detail}"),
            Self::Io(detail) => write!(f, "io: {detail}"),
        }
    }
}

impl core::error::Error for ContractError {}

/// 契约层的统一返回类型。
pub type Result<T> = core::result::Result<T, ContractError>;
