//! 任务记账、取消与进度（公共层，`平台适配.md` §4 `job_core`）。
//!
//! 两层：
//!
//! - [`JobCore`]：纯**账本**，谁提交了什么、进行到哪、是否被取消；
//! - [`ThreadPool`]：把账本接到 `std::thread` 上的**可复用执行器**。
//!
//! 各平台 `job` 后端只是给 [`ThreadPool`] 起个本地名字（Windows 线程池、鸿蒙 taskpool 语义、
//! macOS GCD 语义都是同一件事：固定线程数 + 取消令牌 + 进度回报），真正的调度差异在
//! 各后端文件里声明，公共层不 `/cfg` 任何平台。

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use geom23_contracts::job::{CancelToken, Job, Progress};

/// 任务句柄，进程内唯一。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobHandle(pub u64);

/// 一条任务记录。
#[derive(Clone, Debug)]
pub struct JobEntry {
    /// 句柄。
    pub handle: JobHandle,
    /// 诊断用标签（`导入 USD`、`生成金字塔` 之类）。
    pub label: String,
    /// 最新进度读数。
    pub progress: Progress,
    /// 取消令牌，与任务执行方共享。
    pub cancel: CancelToken,
}

impl JobEntry {
    /// 是否已完成；`total == 0` 视为未完成（总数未知）。
    pub fn is_finished(&self) -> bool {
        self.progress.total > 0 && self.progress.done >= self.progress.total
    }
}

/// 任务账本。
#[derive(Clone, Debug, Default)]
pub struct JobCore {
    /// 下一个可分配的句柄值。
    pub next_id: u64,
    /// 全部在册任务。
    pub entries: Vec<JobEntry>,
}

impl JobCore {
    /// 新建空账本。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一次提交，返回句柄与要交给执行方的取消令牌。
    pub fn submit(&mut self, label: impl Into<String>) -> (JobHandle, CancelToken) {
        let cancel = CancelToken::new();
        let handle = self.submit_with(label, cancel.clone());
        (handle, cancel)
    }

    /// 用调用方给的取消令牌登记一次提交；令牌就是取消通道，不另建。
    pub fn submit_with(&mut self, label: impl Into<String>, cancel: CancelToken) -> JobHandle {
        let handle = JobHandle(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.entries.push(JobEntry {
            handle,
            label: label.into(),
            progress: Progress::default(),
            cancel,
        });
        handle
    }

    /// 写入进度读数；未知句柄忽略。
    pub fn report(&mut self, handle: JobHandle, progress: Progress) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.handle == handle) {
            entry.progress = progress;
        }
    }

    /// 请求取消；未知句柄忽略。
    pub fn cancel(&mut self, handle: JobHandle) {
        if let Some(entry) = self.entries.iter().find(|e| e.handle == handle) {
            entry.cancel.cancel();
        }
    }

    /// 清掉已完成的任务，返回清掉的条数；在帧末调用，避免账本无限增长。
    pub fn retain_unfinished(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| !e.is_finished());
        before - self.entries.len()
    }

    /// 在册条数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否没有在册任务。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 一条待执行任务。
struct Request {
    /// 句柄。
    handle: JobHandle,
    /// 任务本身。
    job: Box<dyn Job>,
    /// 取消令牌（与账本里同一条）。
    cancel: CancelToken,
    /// 任务收尾时把最终进度发回去；`Some` 表示有人在等（`submit_and_wait`）。
    done: Option<Sender<Progress>>,
}

/// 固定线程数执行器：账本 + 通道 + 工作线程，四平台共用。
///
/// `Drop` 时关通道并 join 全部线程；克隆只是共享同一个池。
#[derive(Clone)]
pub struct ThreadPool {
    /// 池本体。
    inner: Arc<PoolInner>,
}

/// 池本体（`Drop` 在这里收尾）。
struct PoolInner {
    /// 投递端；`Sender` 不是 `Sync`，包一层 `Mutex`。
    sender: Mutex<Sender<Request>>,
    /// 账本。
    ledger: Arc<Mutex<JobCore>>,
    /// 工作线程。
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl ThreadPool {
    /// 建池；线程数夹在 `1..=64`。
    pub fn new(threads: usize) -> Self {
        let threads = threads.clamp(1, 64);
        let (sender, receiver) = mpsc::channel::<Request>();
        let receiver = Arc::new(Mutex::new(receiver));
        let ledger = Arc::new(Mutex::new(JobCore::new()));
        let mut workers = Vec::with_capacity(threads);
        for index in 0..threads {
            let receiver = Arc::clone(&receiver);
            let ledger = Arc::clone(&ledger);
            let worker = std::thread::Builder::new()
                .name(format!("geom23-job-{index}"))
                .spawn(move || worker_loop(&receiver, &ledger))
                .expect("任务线程创建失败");
            workers.push(worker);
        }
        Self {
            inner: Arc::new(PoolInner {
                sender: Mutex::new(sender),
                ledger,
                workers: Mutex::new(workers),
            }),
        }
    }

    /// 默认线程数：可用并行度 − 2，最少 1（`01_设计方案.md` §8 的口径）。
    pub fn default_threads() -> usize {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .saturating_sub(2)
            .max(1)
    }

    /// 指定线程数建池；与 [`ThreadPool::new`] 同一入口，名字写清「线程数由调用方定」。
    pub fn with_threads(threads: usize) -> Self {
        Self::new(threads)
    }

    /// 取账本锁；被 panic 污染时继续用。
    fn ledger(&self) -> std::sync::MutexGuard<'_, JobCore> {
        self.inner
            .ledger
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 提交并立刻排队执行。
    pub fn submit(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> JobHandle {
        let handle = self.ledger().submit_with(label, cancel.clone());
        let request = Request {
            handle,
            job,
            cancel,
            done: None,
        };
        let sender = self
            .inner
            .sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if sender.send(request).is_err() {
            // 池已关闭：把这条标成完成，避免上层永远等一个不会跑的任务。
            self.ledger().report(handle, Progress { done: 1, total: 1 });
        }
        handle
    }

    /// 提交并**等这条任务跑完**，返回最终进度（逐任务 join）。
    ///
    /// 与 [`ThreadPool::submit`] 只差「这里等结果」：任一工作线程接单，跑完把最终进度发回来；
    /// 池已关闭、没人接单时退化成账本里的当前读数，不会无限阻塞。
    /// 占住一个调用线程等一个工作线程，别在池内任务里再调它（线程数不足会自锁）。
    pub fn submit_and_wait(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> Progress {
        let handle = self.ledger().submit_with(label, cancel.clone());
        let (done, waited) = mpsc::channel::<Progress>();
        let request = Request {
            handle,
            job,
            cancel,
            done: Some(done),
        };
        let sent = {
            let sender = self
                .inner
                .sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            sender.send(request).is_ok()
        };
        if !sent {
            self.ledger().report(handle, Progress { done: 1, total: 1 });
            return self.progress(handle);
        }
        // 工作线程收尾时把最终进度发回；池被 Drop 时通道断开，退回账本读数。
        waited.recv().unwrap_or_else(|_| self.progress(handle))
    }

    /// 进度读数。
    pub fn progress(&self, handle: JobHandle) -> Progress {
        let ledger = self.ledger();
        ledger
            .entries
            .iter()
            .find(|entry| entry.handle == handle)
            .map_or(Progress::default(), |entry| entry.progress)
    }

    /// 请求取消。
    pub fn cancel(&self, handle: JobHandle) {
        self.ledger().cancel(handle);
    }

    /// 线程数。
    pub fn threads(&self) -> usize {
        self.inner
            .workers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// 是否所有在册任务都已跑完。
    pub fn is_idle(&self) -> bool {
        self.ledger().entries.iter().all(JobEntry::is_finished)
    }

    /// 清掉已完成任务，返回条数。
    pub fn retain_unfinished(&self) -> usize {
        self.ledger().retain_unfinished()
    }
}

impl Drop for PoolInner {
    fn drop(&mut self) {
        // 换出旧发送端再丢：旧通道关闭 → worker 的 `recv` 返回 Err 退出。
        let old_sender = {
            let mut guard = self
                .sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let (dead, _dead_receiver) = mpsc::channel::<Request>();
            core::mem::replace(&mut *guard, dead)
        };
        drop(old_sender);
        let workers = {
            let mut guard = self
                .workers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            core::mem::take(&mut *guard)
        };
        for worker in workers {
            let _ = worker.join();
        }
    }
}

/// 工作线程：循环取任务执行，跑完把进度收尾成「已完成」。
fn worker_loop(receiver: &Mutex<Receiver<Request>>, ledger: &Mutex<JobCore>) {
    loop {
        let request = {
            let guard = receiver
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.recv()
        };
        let Ok(request) = request else {
            return;
        };
        let mut job = request.job;
        let cancel = request.cancel;
        let handle = request.handle;
        job.run(&cancel, &mut |progress: Progress| {
            let mut guard = ledger
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.report(handle, progress);
        });
        let mut guard = ledger
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let finished = guard
            .entries
            .iter()
            .find(|entry| entry.handle == handle)
            .map_or(Progress::default(), |entry| entry.progress);
        // 总数未知（total == 0）时补成 1/1，让上层按「已完成」收尾。
        let done = if finished.total == 0 {
            Progress { done: 1, total: 1 }
        } else {
            Progress {
                done: finished.total,
                total: finished.total,
            }
        };
        guard.report(handle, done);
        // 有调用方在等（`submit_and_wait`）就把最终进度发回去；发送失败说明对方已走，忽略。
        if let Some(done_tx) = request.done {
            let _ = done_tx.send(done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn submit_and_report() {
        let mut core = JobCore::new();
        let (handle, _cancel) = core.submit("导入 USD");
        core.report(handle, Progress { done: 4, total: 4 });
        assert!(core.entries[0].is_finished());
        assert_eq!(core.retain_unfinished(), 1);
        assert!(core.is_empty());
    }

    #[test]
    fn cancel_flips_token() {
        let mut core = JobCore::new();
        let (handle, cancel) = core.submit("生成金字塔");
        core.cancel(handle);
        assert!(cancel.is_cancelled());
    }

    /// 逐格报进度的计数任务。
    struct Counter {
        /// 总格数。
        total: u64,
    }

    impl Job for Counter {
        fn split(&self, parts: usize) -> Vec<Box<dyn Job>> {
            let chunk = (self.total / parts.max(1) as u64).max(1);
            (0..parts)
                .map(|_| Box::new(Self { total: chunk }) as Box<dyn Job>)
                .collect()
        }

        fn run(&mut self, cancel: &CancelToken, progress: &mut dyn FnMut(Progress)) {
            for done in 1..=self.total {
                if cancel.is_cancelled() {
                    return;
                }
                progress(Progress {
                    done,
                    total: self.total,
                });
            }
        }
    }

    #[test]
    fn pool_runs_job_and_reports_progress() {
        let pool = ThreadPool::new(2);
        let handle = pool.submit("计数", Box::new(Counter { total: 8 }), CancelToken::new());
        let mut last = Progress::default();
        for _ in 0..200 {
            last = pool.progress(handle);
            if last.total > 0 && last.done >= last.total {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(last.total, 8);
        assert_eq!(last.done, 8);
        assert!(pool.is_idle());
        assert_eq!(pool.retain_unfinished(), 1);
    }

    #[test]
    fn cancel_stops_job_early() {
        struct SlowJob {
            total: u64,
            hits: Arc<AtomicU64>,
        }

        impl Job for SlowJob {
            fn split(&self, _parts: usize) -> Vec<Box<dyn Job>> {
                Vec::new()
            }

            fn run(&mut self, cancel: &CancelToken, progress: &mut dyn FnMut(Progress)) {
                for done in 1..=self.total {
                    if cancel.is_cancelled() {
                        return;
                    }
                    self.hits.fetch_add(1, Ordering::Relaxed);
                    if done % 64 == 0 {
                        progress(Progress {
                            done,
                            total: self.total,
                        });
                        std::thread::sleep(std::time::Duration::from_micros(200));
                    }
                }
            }
        }

        let hits = Arc::new(AtomicU64::new(0));
        let pool = ThreadPool::new(1);
        let handle = pool.submit(
            "长任务",
            Box::new(SlowJob {
                total: 200_000,
                hits: Arc::clone(&hits),
            }),
            CancelToken::new(),
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        pool.cancel(handle);
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(
            hits.load(Ordering::Relaxed) < 200_000,
            "取消后任务应当提前返回"
        );
    }

    #[test]
    fn thread_count_is_clamped() {
        assert_eq!(ThreadPool::new(0).threads(), 1);
        assert_eq!(ThreadPool::new(2).threads(), 2);
        assert_eq!(ThreadPool::with_threads(3).threads(), 3);
    }

    #[test]
    fn default_threads_is_cores_minus_two_at_least_one() {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let expected = cores.saturating_sub(2).max(1);
        assert_eq!(ThreadPool::default_threads(), expected);
        assert!(ThreadPool::default_threads() >= 1);
    }

    #[test]
    fn submit_and_wait_returns_the_final_progress() {
        let pool = ThreadPool::with_threads(2);
        let progress =
            pool.submit_and_wait("计数", Box::new(Counter { total: 5 }), CancelToken::new());
        assert_eq!((progress.done, progress.total), (5, 5));
        assert!(pool.is_idle(), "等回来即已收尾");
        // 账本里这条已可回收，不会越积越多。
        assert_eq!(pool.retain_unfinished(), 1);
    }

    #[test]
    fn submit_and_wait_returns_even_when_the_job_is_cancelled() {
        let pool = ThreadPool::with_threads(1);
        let cancel = CancelToken::new();
        cancel.cancel();
        let progress = pool.submit_and_wait("已取消", Box::new(Counter { total: 4 }), cancel);
        // 取消后任务提前返回，进度被补成「已完成」，调用方不会永远等。
        assert_eq!((progress.done, progress.total), (1, 1));
    }
}
