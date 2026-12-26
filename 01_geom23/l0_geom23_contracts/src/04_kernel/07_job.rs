//! 任务契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 要点：工作池不暴露 rayon 类型（§6），跨线程只传 `Job` 与取消令牌。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// 取消令牌，可被任意线程设置。
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// 新建未取消的令牌。
    pub fn new() -> Self {
        Self::default()
    }

    /// 请求取消。
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// 是否已取消；`Job` 内部需周期性检查。
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// 进度读数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// 已完成单位数。
    pub done: u64,
    /// 总单位数；未知时为 0。
    pub total: u64,
}

/// 一个可切分的任务。
///
/// `split` 口径（2026-12-25 定稿）：返回的切片是**实际要并行跑的子任务**，
/// 长度可以小于 `parts`（分不了那么多份），也可以是 1（整块就是最细粒度，含自身）；
/// **不许返回空 `Vec`** —— 工作池会把空切片当成任务丢失。
pub trait Job: Send {
    /// 切成 `parts` 份独立子任务，供工作池并行。
    fn split(&self, parts: usize) -> Vec<Box<dyn Job>>;

    /// 执行；实现方需周期检查 `cancel` 并尽快返回。
    fn run(&mut self, cancel: &CancelToken, progress: &mut dyn FnMut(Progress));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token_starts_clear_and_stays_cancelled() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        token.cancel();
        assert!(token.is_cancelled());
        // 再取消一次仍是已取消（幂等）
        token.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn cancel_token_clones_share_state() {
        let token = CancelToken::new();
        let observer = token.clone();
        assert!(!observer.is_cancelled());
        token.cancel();
        assert!(observer.is_cancelled(), "克隆体共享同一原子位");
    }

    #[test]
    fn progress_defaults_to_unknown_total() {
        let progress = Progress::default();
        assert_eq!(progress.done, 0);
        assert_eq!(progress.total, 0, "0 表示总单位数未知");
    }
}
