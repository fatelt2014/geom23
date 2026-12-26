//! 鸿蒙任务后端：`taskpool` 语义（`平台适配.md` §6「任务线程 = taskpool 语义」）。
//!
//! 鸿蒙的 `taskpool` 只在 ArkTS 侧有 API，NDK 没给 C ABI；它对任务的承诺是
//! 「固定并发度 + 可取消 + 有进度」，与公共层
//! [`ThreadPool`] 一模一样，所以这里直接复用它，
//! 只声明鸿蒙的口径：线程不碰 `OHNativeWindow`，跨线程只传 `Job` 与取消令牌。

use geom23_contracts::job::{CancelToken, Job, Progress};

use crate::backend::{JobBackend, JobHandle};
use crate::job_core::ThreadPool;

/// 鸿蒙任务后端句柄：克隆只是共享同一个池。
#[derive(Clone)]
pub struct OhosJob {
    /// 公共层线程池。
    pool: ThreadPool,
}

impl Default for OhosJob {
    fn default() -> Self {
        Self::new(ThreadPool::default_threads())
    }
}

impl OhosJob {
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

    /// 是否所有任务都已跑完。
    pub fn is_idle(&self) -> bool {
        self.pool.is_idle()
    }

    /// 清掉已完成任务，返回条数。
    pub fn retain_unfinished(&self) -> usize {
        self.pool.retain_unfinished()
    }
}

impl JobBackend for OhosJob {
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
