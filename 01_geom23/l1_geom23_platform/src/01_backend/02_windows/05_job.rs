//! Windows 任务后端：`std::thread` 线程池（`平台适配.md` §6「任务线程 = 线程池」）。
//!
//! 调度、取消、进度记账全在公共层 [`job_core`](crate::job_core) 的
//! [`ThreadPool`]；本文件只声明 Windows 的口径：
//! 线程数取可用并行度、夹在 `1..=4`，与 DXGI / 渲染线程无关，任务不得碰窗口对象。

use geom23_contracts::job::{CancelToken, Job, Progress};

use crate::backend::{JobBackend, JobHandle};
use crate::job_core::ThreadPool;

/// Windows 任务后端句柄：克隆只是共享同一个池。
#[derive(Clone)]
pub struct WindowsJob {
    /// 公共层线程池。
    pool: ThreadPool,
}

impl Default for WindowsJob {
    fn default() -> Self {
        Self::new(ThreadPool::default_threads())
    }
}

impl WindowsJob {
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

    /// 清掉已完成任务，返回条数（帧末调用，账本不无限增长）。
    pub fn retain_unfinished(&self) -> usize {
        self.pool.retain_unfinished()
    }
}

impl JobBackend for WindowsJob {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 一次报满进度的定长任务。
    struct Fixed {
        /// 总格数。
        total: u64,
    }

    impl Job for Fixed {
        fn split(&self, _parts: usize) -> Vec<Box<dyn Job>> {
            Vec::new()
        }

        fn run(&mut self, _cancel: &CancelToken, progress: &mut dyn FnMut(Progress)) {
            progress(Progress {
                done: self.total,
                total: self.total,
            });
        }
    }

    #[test]
    fn spawn_reports_finished_progress() {
        let backend = WindowsJob::new(1);
        let handle = backend.spawn("导入 USD", Box::new(Fixed { total: 4 }), CancelToken::new());
        let mut last = Progress::default();
        for _ in 0..200 {
            last = backend.progress(handle);
            if last.total > 0 && last.done >= last.total {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!((last.done, last.total), (4, 4));
        assert!(backend.is_idle());
        assert_eq!(backend.retain_unfinished(), 1);
    }

    #[test]
    fn thread_count_is_clamped() {
        assert_eq!(WindowsJob::new(0).threads(), 1);
        assert_eq!(WindowsJob::new(2).threads(), 2);
    }
}
