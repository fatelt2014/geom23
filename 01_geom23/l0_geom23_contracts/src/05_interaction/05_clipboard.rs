//! 剪贴板契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：格式 id + 字节；家族内部格式与系统格式并列注册，同一次复制可携带多种格式。
//!
//! 格式标识全家族只有一处：复用 [`crate::format::FormatId`]，本模块不再定义常量。

pub use crate::format::FormatId;

/// 一种格式的数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardPayload {
    /// 格式。
    pub format: FormatId,
    /// 字节。
    pub bytes: Vec<u8>,
}

/// 剪贴板。
pub trait Clipboard {
    /// 写入多种格式；返回是否写成功（系统剪贴板可能只收第一种）。
    fn write(&mut self, payloads: &[ClipboardPayload]) -> bool;

    /// 读取指定格式，不存在返回 `None`。
    fn read(&self, format: FormatId) -> Option<&[u8]>;

    /// 当前可读格式列表。
    fn formats(&self) -> Vec<FormatId>;
}
