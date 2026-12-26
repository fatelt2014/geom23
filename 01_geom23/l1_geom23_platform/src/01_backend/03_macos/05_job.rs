//! macOS 任务后端：GCD 语义（`平台适配.md` §6「任务线程 = GCD 语义」）。
//!
//! GCD 只在 Objective-C / Swift 侧有 API，C 侧只有 `dispatch_*` 函数；它对任务的承诺是
//! 「固定并发度 + 可取消 + 有进度」，与公共层 [`ThreadPool`] 一致，
//! 所以这里复用它，并声明 macOS 的口径：工作线程不碰 `NSView` / `CAMetalLayer`（AppKit 只能在
//! 主线程），跨线程只传 `Job` 与取消令牌。

use geom23_contracts::job::{CancelToken, Job, Progress};

use crate::backend::{JobBackend, JobHandle};
use crate::job_core::ThreadPool;

/// macOS 任务后端句柄：克隆只是共享同一个池。
#[derive(Clone)]
pub struct MacosJob {
    /// 公共层线程池。
    pool: ThreadPool,
}

impl Default for MacosJob {
    fn default() -> Self {
        Self::new(ThreadPool::default_threads())
    }
}

impl MacosJob {
    /// 按线程数建池（夹在 `1..=64`）。
    pub fn new(threads: usize) -> Self {
        Self {
            pool: ThreadPool::new(threads),
        }
    }

    /// 池内工作线程数。
    pub fn threads(&self) -> usize {
        self.pool.threads()
    }

    /// 是否所有任务都跑完了。
    pub fn is_idle(&self) -> bool {
        self.pool.is_idle()
    }

    /// 清掉已完成任务，返回条数。
    pub fn retain_unfinished(&self) -> usize {
        self.pool.retain_unfinished()
    }
}

impl JobBackend for MacosJob {
    fn spawn(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> JobHandle {
        self.pool.submit(label, job, cancel)
    }

    fn progress(&self, handle: JobHandle) -> Progress {
        self.pool.progress(handle)
    }

    fn cancel(&self, handle: JobHandle) {
        self.pool.cancel(handle);
    }
}
