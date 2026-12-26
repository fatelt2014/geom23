//! 线程（`kernel.md` §8 / §16 第一期）。
//!
//! 文档口径：
//! - 工作线程数 = 核心数 − 主线程 − 渲染线程，**最少一个**；
//! - 主线程只做输入、界面状态更新和提交，不做耗时计算；
//! - 延迟到主线程执行的回调，按提交顺序在**下一帧的 `DrainInput` 阶段**执行。
//!
//! 本模块只做「线程从哪来、活往哪送」，不认任务语义（依赖 / 取消 / 进度在 [`crate::job`]）。
//! 线程能力归 `geom23_platform`（`kernel.md` §11），本骨架先用 `std::thread` 顶上，
//! 与 platform 的对接点在 [`ThreadPool::spawn`] 一处，替换时不动调用方。

use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Sender};
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::error::{KernelError, Result};

/// 线程角色（`kernel.md` §5 的「所在线程」一列 + §7 / §8）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadKind {
    /// 主线程：输入、界面状态更新、提交。
    Main,
    /// 渲染线程：`Render` / `Present` 阶段的渲染调用。
    Render,
    /// 工作线程：构建、收尾、后台计算。
    Worker,
    /// 读取线程：文件与网络读取（§7 表第三行），阻塞在那儿也不拖住计算。
    Io,
}

impl ThreadKind {
    /// 是否允许跑耗时计算（`kernel.md` §8：主线程不做耗时计算）。
    pub fn allows_heavy_work(self) -> bool {
        !matches!(self, Self::Main)
    }
}

/// 可用核心数（拿不到就按 1 处理）。
pub fn core_count() -> usize {
    thread::available_parallelism().map_or(1, |count| count.get())
}

/// 工作线程数：核心数减去主线程与渲染线程，最少一个（`kernel.md` §8）。
pub fn worker_count() -> usize {
    core_count().saturating_sub(2).max(1)
}

/// 投到工作线程上执行的一次闭包（线程池内部的裸工作项；
/// 带依赖 / 状态 / 取消的任务描述是 [`crate::job::Task`]，二者不是一个名词）。
type QueuedWork = Box<dyn FnOnce() + Send + 'static>;

/// 一批并行任务的完成计数：谁跑完谁减一，等待方在条件变量上睡。
///
/// 任务体 panic 也必须减一（由 [`ThreadPool::fan_out`] 兜），否则等待方永远醒不来。
pub struct Completion {
    remaining: Mutex<usize>,
    wake: Condvar,
}

impl Completion {
    /// 以总数新建。
    pub fn new(total: usize) -> Self {
        Self {
            remaining: Mutex::new(total),
            wake: Condvar::new(),
        }
    }

    /// 一条任务跑完（减一并唤醒等待方，减到 0 为止不越界）。
    pub fn done(&self) {
        let mut remaining = match self.remaining.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *remaining = remaining.saturating_sub(1);
        if *remaining == 0 {
            self.wake.notify_all();
        }
    }

    /// 等到全部结束。
    pub fn wait(&self) {
        let mut remaining = match self.remaining.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        while *remaining > 0 {
            remaining = match self.wake.wait(remaining) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    /// 还剩几条没跑完。
    pub fn remaining(&self) -> usize {
        match self.remaining.lock() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
}

/// 一条车道的循环：取一个跑一个；发送端释放（池回收）即收工。
fn lane_loop(receiver: &Mutex<mpsc::Receiver<QueuedWork>>) {
    loop {
        // 一次只持锁取一个任务，取到就放锁去跑（不在锁内执行任务）
        let task = {
            let guard = match receiver.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.recv()
        };
        match task {
            Ok(task) => task(),
            Err(_) => break, // 发送端已释放 = 收工
        }
    }
}

/// 工作线程池：一条工作线程车道 + 一条独立的读取车道（`kernel.md` §7「读取线程」）。
///
/// 任务没有优先级、没有依赖：依赖与取消由 [`crate::job`] 决定「谁能进来」，
/// 进来之后就只是「在某个工作线程上跑一次」。读取类单独一条线程，
/// 是为了让阻塞的 `read` 只占住自己，不把计算线程一起堵死。
pub struct ThreadPool {
    sender: Option<Sender<QueuedWork>>,
    io_sender: Option<Sender<QueuedWork>>,
    workers: Vec<JoinHandle<()>>,
    io_thread: Option<JoinHandle<()>>,
    count: usize,
}

impl ThreadPool {
    /// 起 `count` 个工作线程（`0` 按 1 处理）+ 一条读取线程。
    pub fn new(count: usize) -> Self {
        let count = count.max(1);
        let (sender, receiver) = mpsc::channel::<QueuedWork>();
        let receiver = std::sync::Arc::new(Mutex::new(receiver));
        let mut workers = Vec::with_capacity(count);
        for index in 0..count {
            let receiver = std::sync::Arc::clone(&receiver);
            let handle = thread::Builder::new()
                .name(format!("geom23-worker-{index}"))
                .spawn(move || lane_loop(&receiver))
                .expect("worker thread");
            workers.push(handle);
        }
        let (io_sender, io_receiver) = mpsc::channel::<QueuedWork>();
        let io_receiver = std::sync::Arc::new(Mutex::new(io_receiver));
        let io_thread = Some(
            thread::Builder::new()
                .name("geom23-io".to_owned())
                .spawn(move || lane_loop(&io_receiver))
                .expect("io thread"),
        );
        Self {
            sender: Some(sender),
            io_sender: Some(io_sender),
            workers,
            io_thread,
            count,
        }
    }

    /// 按 [`worker_count`] 起池。
    pub fn with_default_size() -> Self {
        Self::new(worker_count())
    }

    /// 线程数。
    pub fn count(&self) -> usize {
        self.count
    }

    /// 投一个任务；池已回收时返回 [`KernelError::Shutdown`]。
    pub fn spawn(&self, task: impl FnOnce() + Send + 'static) -> Result<()> {
        let sender = self.sender.as_ref().ok_or(KernelError::Shutdown)?;
        sender
            .send(Box::new(task))
            .map_err(|_| KernelError::Shutdown)
    }

    /// 投一个任务；池已回收时就地跑掉（闭包不丢，语义仍是「跑一次」）。
    ///
    /// 返回 `true` 表示真进了池（跑在工作线程上），`false` 表示就地跑完。
    pub fn spawn_or_run(&self, task: impl FnOnce() + Send + 'static) -> bool {
        let Some(sender) = self.sender.as_ref() else {
            task();
            return false;
        };
        match sender.send(Box::new(task)) {
            Ok(()) => true,
            Err(error) => {
                // 通道已闭：把任务取回来就地跑，不静默丢闭包
                let task = error.0;
                task();
                false
            }
        }
    }

    /// 读取车道上的任务数（§7「读取线程」：独立一条，不占计算线程）。
    pub fn io_count(&self) -> usize {
        usize::from(self.io_thread.is_some())
    }

    /// 投一个读取任务（跑在 `geom23-io` 那条线程上）；池已回收时返回 [`KernelError::Shutdown`]。
    pub fn spawn_io(&self, task: impl FnOnce() + Send + 'static) -> Result<()> {
        let sender = self.io_sender.as_ref().ok_or(KernelError::Shutdown)?;
        sender
            .send(Box::new(task))
            .map_err(|_| KernelError::Shutdown)
    }

    /// 投一个读取任务；池已回收时就地跑掉（闭包不丢）。
    pub fn spawn_io_or_run(&self, task: impl FnOnce() + Send + 'static) -> bool {
        let Some(sender) = self.io_sender.as_ref() else {
            task();
            return false;
        };
        match sender.send(Box::new(task)) {
            Ok(()) => true,
            Err(error) => {
                let task = error.0;
                task();
                false
            }
        }
    }

    /// 回收：关掉两条入口并等所有线程退出。
    pub fn shutdown(&mut self) {
        self.sender = None;
        self.io_sender = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if let Some(io_thread) = self.io_thread.take() {
            let _ = io_thread.join();
        }
    }

    /// 投一批任务并**等它们全部结束**，返回跑掉的条数。
    ///
    /// 「阶段结束等本阶段全部工作完成」（`kernel.md` §6）与「一轮任务跑完再推进依赖」
    /// 都靠这一条；任务体 panic 也算结束（`catch_unwind` 兜住，不让等待方永远挂着）。
    pub fn fan_out<F>(&self, tasks: Vec<F>) -> usize
    where
        F: FnOnce() + Send + 'static,
    {
        let total = tasks.len();
        if total == 0 {
            return 0;
        }
        let done = std::sync::Arc::new(Completion::new(total));
        for task in tasks {
            let done = std::sync::Arc::clone(&done);
            // 池已回收时就地跑，计数照样减一，不会悬挂
            self.spawn_or_run(move || {
                let _ = panic::catch_unwind(AssertUnwindSafe(task));
                done.done();
            });
        }
        done.wait();
        total
    }

    /// 是否已回收。
    pub fn is_shutdown(&self) -> bool {
        self.sender.is_none()
    }
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 主线程队列：`kernel.md` §8「延迟到主线程执行的回调，按提交顺序在下一帧的输入阶段执行」——即契约 `StageKind::DrainInput`。
///
/// 任何线程都能 [`MainThreadQueue::post`]，主线程在 `DrainInput` 阶段 [`MainThreadQueue::drain`]。
/// 队列本身只有一把锁，回调在锁外执行（避免回调里再 post 造成死锁）。
#[derive(Default)]
pub struct MainThreadQueue {
    queue: Mutex<VecDeque<Box<dyn FnOnce() + Send>>>,
}

impl MainThreadQueue {
    /// 空队列。
    pub fn new() -> Self {
        Self::default()
    }

    /// 投一个回调（任意线程可调）。
    pub fn post(&self, callback: impl FnOnce() + Send + 'static) {
        let mut queue = match self.queue.lock() {
            Ok(queue) => queue,
            Err(poisoned) => poisoned.into_inner(),
        };
        queue.push_back(Box::new(callback));
    }

    /// 取走当前全部回调（保 FIFO），返回个数。
    ///
    /// 主线程在 **`DrainInput` 阶段**调一次，等价于「下一帧执行」。
    pub fn drain(&self) -> usize {
        let callbacks: Vec<_> = {
            let mut queue = match self.queue.lock() {
                Ok(queue) => queue,
                Err(poisoned) => poisoned.into_inner(),
            };
            queue.drain(..).collect()
        };
        let count = callbacks.len();
        for callback in callbacks {
            callback();
        }
        count
    }

    /// 队列里还有多少没跑。
    pub fn len(&self) -> usize {
        let queue = match self.queue.lock() {
            Ok(queue) => queue,
            Err(poisoned) => poisoned.into_inner(),
        };
        queue.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn worker_count_leaves_room_for_main_and_render() {
        let workers = worker_count();
        assert!(workers >= 1, "最少一个工作线程");
        assert_eq!(workers, core_count().saturating_sub(2).max(1));
        assert!(ThreadKind::Worker.allows_heavy_work());
        assert!(!ThreadKind::Main.allows_heavy_work());
    }

    #[test]
    fn eight_independent_tasks_run_in_parallel() {
        // kernel.md §15.3：八个无依赖任务确实并行，用并行度计数验证
        let pool = ThreadPool::new(4);
        let arrived = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicUsize::new(0));

        // 4 个并发名额：前四个任务先互相等到齐，才可能继续 → 证明确实在并行
        let barrier = Arc::new(std::sync::Barrier::new(4));
        for _ in 0..4 {
            let arrived = Arc::clone(&arrived);
            let peak = Arc::clone(&peak);
            let done = Arc::clone(&done);
            let barrier = Arc::clone(&barrier);
            pool.spawn(move || {
                let now = arrived.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                barrier.wait();
                done.fetch_add(1, Ordering::SeqCst);
            })
            .expect("投递成功");
        }
        for _ in 0..4 {
            let done = Arc::clone(&done);
            pool.spawn(move || {
                done.fetch_add(1, Ordering::SeqCst);
            })
            .expect("投递成功");
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        while done.load(Ordering::SeqCst) < 8 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(done.load(Ordering::SeqCst), 8, "八个任务都要跑完");
        assert!(peak.load(Ordering::SeqCst) >= 2, "至少两个任务同时在跑");
    }

    #[test]
    fn read_lane_is_a_separate_thread() {
        // §7：读取线程独立一条，与计算工作线程不是同一个
        let pool = ThreadPool::new(2);
        assert_eq!(pool.io_count(), 1, "读取车道一条");
        let io_name = Arc::new(Mutex::new(None));
        let worker_name = Arc::new(Mutex::new(None));

        let sink = Arc::clone(&io_name);
        let done = Arc::new(Completion::new(1));
        let flag = Arc::clone(&done);
        pool.spawn_io(move || {
            *sink.lock().expect("lock") = std::thread::current().name().map(str::to_owned);
            flag.done();
        })
        .expect("投读取任务");
        done.wait();

        let sink = Arc::clone(&worker_name);
        let done = Arc::new(Completion::new(1));
        let flag = Arc::clone(&done);
        pool.spawn(move || {
            *sink.lock().expect("lock") = std::thread::current().name().map(str::to_owned);
            flag.done();
        })
        .expect("投计算任务");
        done.wait();

        assert_eq!(
            io_name.lock().expect("lock").clone().expect("有线程名"),
            "geom23-io"
        );
        assert!(
            worker_name
                .lock()
                .expect("lock")
                .clone()
                .expect("有线程名")
                .starts_with("geom23-worker-"),
            "计算任务仍在工作线程上"
        );
    }

    #[test]
    fn fan_out_waits_for_every_task() {
        let pool = ThreadPool::new(3);
        let hits = Arc::new(AtomicUsize::new(0));
        let tasks: Vec<_> = (0..7)
            .map(|_| {
                let hits = Arc::clone(&hits);
                move || {
                    hits.fetch_add(1, Ordering::SeqCst);
                }
            })
            .collect();
        assert_eq!(pool.fan_out(tasks), 7, "七条都投进去了");
        assert_eq!(hits.load(Ordering::SeqCst), 7, "fan_out 返回时已全部跑完");
    }

    #[test]
    fn a_panicking_task_still_releases_the_wait() {
        // 任务 panic 也要算结束，否则阶段末 join 会永远挂着
        let pool = ThreadPool::new(2);
        let reached = Arc::new(AtomicUsize::new(0));
        let tasks: Vec<Box<dyn FnOnce() + Send>> = vec![
            {
                let reached = Arc::clone(&reached);
                Box::new(move || {
                    reached.fetch_add(1, Ordering::SeqCst);
                    panic!("任务炸了");
                })
            },
            {
                let reached = Arc::clone(&reached);
                Box::new(move || {
                    reached.fetch_add(1, Ordering::SeqCst);
                })
            },
        ];
        assert_eq!(pool.fan_out(tasks), 2);
        assert_eq!(reached.load(Ordering::SeqCst), 2, "另一条不受影响");
    }

    #[test]
    fn completion_cannot_go_negative() {
        let done = Completion::new(1);
        assert_eq!(done.remaining(), 1);
        done.done();
        assert_eq!(done.remaining(), 0);
        done.done();
        assert_eq!(done.remaining(), 0, "多减不越界");
        done.wait();
    }

    #[test]
    fn shutdown_closes_the_entry() {
        let mut pool = ThreadPool::new(2);
        assert!(!pool.is_shutdown());
        pool.shutdown();
        assert!(pool.is_shutdown());
        assert!(matches!(pool.spawn(|| {}), Err(KernelError::Shutdown)));
    }

    #[test]
    fn main_thread_queue_is_fifo_and_drains_once() {
        let queue = Arc::new(MainThreadQueue::new());
        let order = Arc::new(Mutex::new(Vec::new()));
        for index in 0..3 {
            let order = Arc::clone(&order);
            queue.post(move || order.lock().expect("lock").push(index));
        }
        assert_eq!(queue.len(), 3);
        assert_eq!(queue.drain(), 3, "一次取走本帧全部回调");
        assert!(queue.is_empty());
        assert_eq!(
            *order.lock().expect("lock"),
            vec![0, 1, 2],
            "按提交顺序执行"
        );
    }

    #[test]
    fn callbacks_may_post_again_while_draining() {
        let queue = Arc::new(MainThreadQueue::new());
        let counter = Arc::new(AtomicUsize::new(0));
        let inner = Arc::clone(&queue);
        let inner_counter = Arc::clone(&counter);
        queue.post(move || {
            // 锁外执行 → 回调里再 post 不会死锁，但会落到下一帧
            inner_counter.fetch_add(1, Ordering::SeqCst);
            inner.post(|| {});
        });
        assert_eq!(queue.drain(), 1);
        assert_eq!(queue.len(), 1, "回调里再投的落到下一帧");
        assert_eq!(queue.drain(), 1);
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }
}
