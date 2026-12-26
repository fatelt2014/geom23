//! Linux 任务后端：线程池（文档 §6「任务线程 = 线程池」）。
//!
//! 工作池不暴露原生类型，跨线程只传 `Job` 与取消令牌（契约 §6 `job`）；账本与进度记账在
//! [`job_core`](crate::job_core)。线程池实现复用公共层，Linux 侧没有额外语义要接。

use geom23_contracts::job::{CancelToken, Job, Progress};

use crate::backend::{JobBackend, JobHandle};
use crate::job_core::ThreadPool;

/// Linux 任务后端句柄：克隆只是共享同一个池。
#[derive(Clone)]
pub struct LinuxJob {
    /// 公共层线程池。
    pool: ThreadPool,
}

impl Default for LinuxJob {
    fn default() -> Self {
        Self::new(ThreadPool::default_threads())
    }
}

impl LinuxJob {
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

impl JobBackend for LinuxJob {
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
