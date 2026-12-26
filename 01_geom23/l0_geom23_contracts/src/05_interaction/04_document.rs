//! 文档契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：dirty / 保存 / 只读 / 关闭确认；撤销栈挂载处。
//! 文档不认识图层、网格、USD 的具体结构，只提供状态与撤销栈入口。

use crate::edit::Command;
use crate::error::Result;

/// 文档标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);

/// 文档状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentState {
    /// 已保存、无改动。
    Clean,
    /// 有未保存改动。
    Dirty,
    /// 只读。
    ReadOnly,
    /// 正在关闭（等待用户选择）。
    Closing,
}

/// 关闭前用户的选择。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseChoice {
    /// 保存后关闭。
    Save,
    /// 放弃改动并关闭。
    Discard,
    /// 取消关闭。
    Cancel,
}

/// 文档。
pub trait Document {
    /// 标识。
    fn id(&self) -> DocumentId;

    /// 状态。
    fn state(&self) -> DocumentState;

    /// 是否有未保存改动。
    fn is_dirty(&self) -> bool;

    /// 标记为已保存。
    fn mark_clean(&mut self);

    /// 关闭请求：`None` 表示可直接关闭；`Some` 表示需要用户先选。
    fn request_close(&mut self) -> Option<CloseChoice>;

    /// 压入命令并执行，撤销栈唯一入口。
    ///
    /// 命令执行失败时不得入栈；返回错误由调用方保留原文档状态。
    fn push(&mut self, command: Box<dyn Command>) -> Result<()>;

    /// 撤销；无历史返回 `Ok(false)`。
    ///
    /// 上下文命令的逆向操作可能因文档状态异常而失败，因此保留 `Result`。
    fn undo(&mut self) -> Result<bool>;

    /// 重做；无历史返回 `Ok(false)`。
    ///
    /// 重做执行失败时，调用方应恢复到重做前状态，命令仍留在重做栈顶。
    fn redo(&mut self) -> Result<bool>;
}
