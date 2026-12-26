//! 后台任务（`kernel.md` §7 / §16 第一期）。
//!
//! 口径：
//! - 本模块叫 `job`（`kernel.md` §4 的模块格），里面的任务描述类型叫 [`Task`]；
//!   **`Job` 这个名字只留给契约 `geom23_contracts::job::Job`**（可 `split` 的并行工作体），
//!   两套都能提交：[`TaskSystem::submit`]（闭包任务）与 [`TaskSystem::submit_contract`]（契约任务）。
//! - 任务有名字、依赖、种类，`submit` 返回 [`TaskHandle`]；句柄**可查状态、可取消、可等待**；
//! - 三类并行度各有上限（计算 / 读取 / 主线程），避免占满全部核心；
//! - **取消是协作式**的：闭包任务看 [`TaskContext::is_cancelled`]，契约任务拿 [`TaskContext::cancel_token`]；
//! - **任务的错误存在句柄里**，由提交方取出处理，内核不弹提示。
//!
//! 执行策略：
//! - 接了线程池（[`TaskSystem::parallel`] / [`TaskSystem::with_pool`]）时，
//!   计算与读取任务投到工作线程上**真并行**跑，每类同时最多 `limit` 条；
//! - 主线程类任务**永远在调用线程上就地跑**（§7「主线程，在输入阶段执行」= 契约 `StageKind::DrainInput`），不进池；
//! - 没接池（[`TaskSystem::new`]）时就地串行跑同一套语义，供确定性场景与无线程宿主使用；
//! - 依赖按波次推进：上一波跑完、下游的依赖都 `Done`，下一波才会开跑；
//! - 契约任务的 `split` 切片在池上 `fan_out` 并行，进度折成 0..1 汇总到 [`TaskContext::report_progress`]。
//!
//! 任务体 panic 不算进程事故：兜成 [`TaskState::Failed`]，句柄里给出说明，不静默吞掉。

use std::collections::HashMap;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use geom23_contracts::job::{CancelToken, Job as ContractJob, Progress};

use crate::error::{panic_payload_text, KernelError, Result};
use crate::thread::{worker_count, ThreadKind, ThreadPool};

/// 任务种类（`kernel.md` §7 的表）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskKind {
    /// 计算：图片解码、路径运算、包围盒、文件解析 → 工作线程。
    Compute,
    /// 读取：文件与网络读取 → 读取线程。
    Io,
    /// 主线程：必须主线程完成的事 → 主线程，在 `DrainInput` 阶段执行。
    MainThread,
}

impl TaskKind {
    /// 种类下标（并行度上限表用）。
    pub const fn index(self) -> usize {
        match self {
            Self::Compute => 0,
            Self::Io => 1,
            Self::MainThread => 2,
        }
    }

    /// 种类名（统计与日志用）。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Compute => "compute",
            Self::Io => "io",
            Self::MainThread => "main_thread",
        }
    }

    /// 该种类的任务该跑在哪种线程上（`kernel.md` §7 的「线程」一列）。
    pub const fn thread(self) -> ThreadKind {
        match self {
            Self::Compute => ThreadKind::Worker,
            Self::Io => ThreadKind::Io,
            Self::MainThread => ThreadKind::Main,
        }
    }

    /// 默认并行度上限：计算 = 工作线程数，读取 = 1（独立读取线程一条），主线程 = 1。
    pub fn default_limit(self) -> usize {
        match self {
            Self::Compute => worker_count(),
            Self::Io => 1,
            Self::MainThread => 1,
        }
    }

    const ALL: [TaskKind; 3] = [TaskKind::Compute, TaskKind::Io, TaskKind::MainThread];
}

/// 任务结果：`Ok(())` 完成，`Err(说明)` 失败（存在句柄里给提交方）。
///
/// 取消**不是** `Err`：任务看到取消标记后自己 `return Ok(())`，句柄状态记 `Cancelled`。
pub type TaskResult = core::result::Result<(), String>;

type ProgressSink = Box<dyn FnMut(f32) + Send>;

/// 任务可见的上下文：取消标记与进度回调。
///
/// 可克隆（内部只持 `Arc`）：契约任务把切片投池时，每片拿一份，进度都汇到同一个回调。
#[derive(Clone)]
pub struct TaskContext {
    shared: Arc<SharedState>,
    progress: Option<Arc<Mutex<ProgressSink>>>,
}

impl TaskContext {
    /// 是否已被要求取消（协作式：看到就尽早退出）。
    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::SeqCst)
    }

    /// 契约 `job::CancelToken` 的克隆体（交给契约 `Job::run` 用，与 [`Self::is_cancelled`] 同源）。
    pub fn cancel_token(&self) -> CancelToken {
        self.shared.token.clone()
    }

    /// 报一次进度（0.0..=1.0），**当场**交给任务自己的 `on_progress`（在工作线程上直接回调）。
    pub fn report_progress(&self, fraction: f32) {
        let fraction = fraction.clamp(0.0, 1.0);
        let Some(sink) = &self.progress else {
            return;
        };
        let mut sink = match sink.lock() {
            Ok(sink) => sink,
            Err(poisoned) => poisoned.into_inner(),
        };
        sink(fraction);
    }
}

/// 一个待跑的任务。
pub struct Task {
    /// 任务名（依赖引用、统计、日志都用它）。
    pub name: String,
    /// 任务种类。
    pub kind: TaskKind,
    /// 依赖的任务名（全部 `Done` 后才可跑）。
    pub deps: Vec<String>,
    /// 任务体。
    pub work: Box<dyn FnOnce(&TaskContext) -> TaskResult + Send>,
    /// 进度回调（`None` 表示不关心进度）。
    pub on_progress: Option<ProgressSink>,
}

impl Task {
    /// 造一个任务。
    pub fn new(
        name: impl Into<String>,
        kind: TaskKind,
        work: impl FnOnce(&TaskContext) -> TaskResult + Send + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            deps: Vec::new(),
            work: Box::new(work),
            on_progress: None,
        }
    }

    /// 加一个依赖（名字）。
    pub fn depends_on(mut self, dep: impl Into<String>) -> Self {
        self.deps.push(dep.into());
        self
    }

    /// 加进度回调。
    pub fn with_progress(mut self, callback: impl FnMut(f32) + Send + 'static) -> Self {
        self.on_progress = Some(Box::new(callback));
        self
    }
}

impl fmt::Debug for Task {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Task")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("deps", &self.deps)
            .finish_non_exhaustive()
    }
}

/// 任务状态（`kernel.md` §7「句柄可查询状态、取消、等待」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskState {
    /// 等依赖 / 等执行。
    Pending,
    /// 正在跑。
    Running,
    /// 正常跑完。
    Done,
    /// 被取消（任务自己看到标记后退出，或被取消于执行之前）。
    Cancelled,
    /// 失败，带说明。
    Failed(String),
}

impl TaskState {
    /// 是否已有结论。
    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled | Self::Failed(_))
    }

    /// 是否成功完成。
    pub fn is_done(&self) -> bool {
        matches!(self, Self::Done)
    }
}

struct SharedState {
    id: u64,
    state: Mutex<TaskState>,
    wake: Condvar,
    cancelled: AtomicBool,
    /// 契约 `job::CancelToken`：交契约任务用，与 `cancelled` 同步置位。
    token: CancelToken,
}

impl SharedState {
    fn snapshot(&self) -> TaskState {
        match self.state.lock() {
            Ok(state) => state.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn set(&self, state: TaskState) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = state;
        drop(guard);
        self.wake.notify_all();
    }
}

/// 任务句柄：查状态、取消、等待。
#[derive(Clone)]
pub struct TaskHandle {
    shared: Arc<SharedState>,
}

impl TaskHandle {
    /// 任务序号（提交顺序，单调递增）。
    pub fn id(&self) -> u64 {
        self.shared.id
    }

    /// 当前状态。
    pub fn state(&self) -> TaskState {
        self.shared.snapshot()
    }

    /// 是否已结束（完成 / 取消 / 失败）。
    pub fn is_finished(&self) -> bool {
        self.state().is_finished()
    }

    /// 成功完成的错误为 `None`；失败给出说明。**内核不弹提示**，由提交方处理。
    pub fn error(&self) -> Option<String> {
        match self.state() {
            TaskState::Failed(message) => Some(message),
            _ => None,
        }
    }

    /// 请求取消（协作式：只置标记；未开跑的任务直接变 `Cancelled`）。
    ///
    /// 契约 `job::CancelToken` 同步置位，契约任务与闭包任务看到的是同一个取消意图。
    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::SeqCst);
        self.shared.token.cancel();
        {
            let mut state = match self.shared.state.lock() {
                Ok(state) => state,
                Err(poisoned) => poisoned.into_inner(),
            };
            if matches!(*state, TaskState::Pending) {
                *state = TaskState::Cancelled;
            }
        }
        self.shared.wake.notify_all();
    }

    /// 是否已被要求取消。
    pub fn is_cancel_requested(&self) -> bool {
        self.shared.cancelled.load(Ordering::SeqCst)
    }

    /// 阻塞等到任务有结论，返回最终状态。
    pub fn wait(&self) -> TaskState {
        let mut state = match self.shared.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        while !state.is_finished() {
            state = match self.shared.wake.wait(state) {
                Ok(state) => state,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        state.clone()
    }

    /// 等到 `timeout` 为止；到时还没结论返回 `None`。
    pub fn wait_timeout(&self, timeout: Duration) -> Option<TaskState> {
        let mut state = match self.shared.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.is_finished() {
            return Some(state.clone());
        }
        let deadline = Instant::now() + timeout;
        while !state.is_finished() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            state = match self.shared.wake.wait_timeout(state, left) {
                Ok((state, _)) => state,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        Some(state.clone())
    }
}

impl fmt::Debug for TaskHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskHandle")
            .field("id", &self.shared.id)
            .field("state", &self.state())
            .finish()
    }
}

/// 一条任务记录。
struct Entry {
    task: Option<Task>,
    handle: TaskHandle,
    progress_events: Arc<Mutex<Vec<f32>>>,
}

/// 在飞任务计数：投出去加一，跑完（含 panic）减一，等待方睡在条件变量上。
#[derive(Default)]
struct InFlight {
    count: Mutex<usize>,
    wake: Condvar,
}

impl InFlight {
    fn add(&self) {
        let mut count = match self.count.lock() {
            Ok(count) => count,
            Err(poisoned) => poisoned.into_inner(),
        };
        *count += 1;
    }

    fn done(&self) {
        let mut count = match self.count.lock() {
            Ok(count) => count,
            Err(poisoned) => poisoned.into_inner(),
        };
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.wake.notify_all();
        }
    }

    fn wait_zero(&self) {
        let mut count = match self.count.lock() {
            Ok(count) => count,
            Err(poisoned) => poisoned.into_inner(),
        };
        while *count > 0 {
            count = match self.wake.wait(count) {
                Ok(count) => count,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    fn count(&self) -> usize {
        match self.count.lock() {
            Ok(count) => *count,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
}

/// 任务系统。
pub struct TaskSystem {
    entries: Vec<Entry>,
    by_name: HashMap<String, usize>,
    limits: [usize; 3],
    timings: Arc<Mutex<Vec<(String, f64)>>>,
    in_flight: Arc<InFlight>,
    pool: Option<Arc<ThreadPool>>,
    next_id: u64,
}

impl Default for TaskSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskSystem {
    /// 就地串行跑（不建线程）：语义与并行版一致，供确定性场景与无线程宿主使用。
    pub fn new() -> Self {
        let mut limits = [0; 3];
        for kind in TaskKind::ALL {
            limits[kind.index()] = kind.default_limit();
        }
        Self {
            entries: Vec::new(),
            by_name: HashMap::new(),
            limits,
            timings: Arc::new(Mutex::new(Vec::new())),
            in_flight: Arc::new(InFlight::default()),
            pool: None,
            next_id: 1,
        }
    }

    /// 按 [`worker_count`] 建池（§8：核心数 − 主线程 − 渲染线程，最少一个）。
    pub fn parallel() -> Self {
        Self::with_pool(Arc::new(ThreadPool::with_default_size()))
    }

    /// 用宿主给的池（与 [`crate::schedule`] 共用一个池时不重复建线程）。
    pub fn with_pool(pool: Arc<ThreadPool>) -> Self {
        let mut system = Self::new();
        system.pool = Some(pool);
        system
    }

    /// 改某类任务并行度上限（`0` 表示不限制）。
    pub fn set_limit(&mut self, kind: TaskKind, limit: usize) {
        self.limits[kind.index()] = limit;
    }

    /// 某类任务并行度上限。
    pub fn limit(&self, kind: TaskKind) -> usize {
        self.limits[kind.index()]
    }

    /// 是否接了线程池。
    pub fn is_parallel(&self) -> bool {
        self.pool.is_some()
    }

    /// 提交任务；重名或依赖未知直接拒（`kernel.md` §7 依赖是名字引用）。
    pub fn submit(&mut self, task: Task) -> Result<TaskHandle> {
        if self.by_name.contains_key(&task.name) {
            return Err(KernelError::DuplicateWork { name: task.name });
        }
        for dep in &task.deps {
            if !self.by_name.contains_key(dep) {
                return Err(KernelError::UnknownDependency {
                    work: task.name.clone(),
                    dependency: dep.clone(),
                });
            }
        }
        let id = self.next_id;
        self.next_id += 1;
        let handle = TaskHandle {
            shared: Arc::new(SharedState {
                id,
                state: Mutex::new(TaskState::Pending),
                wake: Condvar::new(),
                cancelled: AtomicBool::new(false),
                token: CancelToken::new(),
            }),
        };
        let progress_events = Arc::new(Mutex::new(Vec::new()));
        self.by_name.insert(task.name.clone(), self.entries.len());
        self.entries.push(Entry {
            task: Some(task),
            handle: handle.clone(),
            progress_events,
        });
        Ok(handle)
    }

    /// 提交一个契约任务（`geom23_contracts::job::Job`）：由内核把它的 `split` 切片并行跑掉。
    ///
    /// - 切片数 = 本类并行度上限（`0` = 不限 → 用工作线程数），至少 1 片；
    ///   契约允许 `split` 返回比 `parts` 更少的切片，**但不许空**——真给了空切片，内核按「整块就是一片」兜住；
    /// - 每片在池上 `fan_out` 并行（无池时逐片就地跑），全部跑完才算这条任务结束；
    /// - 取消：契约 `CancelToken` 与 [`TaskHandle::cancel`] 同源，任务照自己的节奏退出；
    /// - 进度：每片的 `Progress` 折成 0..1 的整条进度，汇到 [`TaskContext::report_progress`]；
    /// - 契约 `Job::run` 没有错误通道，片里的失败请任务自己发事件，不要指望句柄里出现 `Failed`。
    pub fn submit_contract(
        &mut self,
        name: impl Into<String>,
        kind: TaskKind,
        job: Box<dyn ContractJob>,
    ) -> Result<TaskHandle> {
        let parts = match self.limit(kind) {
            0 => worker_count().max(1),
            limit => limit.max(1),
        };
        let pool = self.pool.clone();
        let task = Task::new(name, kind, move |ctx: &TaskContext| {
            let mut pieces = job.split(parts);
            if pieces.is_empty() {
                pieces.push(job);
            }
            let total = pieces.len();
            let done = Arc::new(AtomicUsize::new(0));
            let mut runners = Vec::with_capacity(total);
            for mut piece in pieces {
                let ctx = ctx.clone();
                let done = Arc::clone(&done);
                let token = ctx.cancel_token();
                runners.push(move || {
                    let mut report = |progress: Progress| {
                        let share = if progress.total > 0 {
                            progress.done as f32 / progress.total as f32
                        } else {
                            1.0
                        };
                        let finished = done.load(Ordering::Relaxed) as f32;
                        ctx.report_progress((finished + share) / total as f32);
                    };
                    piece.run(&token, &mut report);
                    done.fetch_add(1, Ordering::Relaxed);
                });
            }
            match pool.as_ref() {
                Some(pool) => {
                    pool.fan_out(runners);
                }
                None => {
                    for mut runner in runners {
                        runner();
                    }
                }
            }
            Ok(())
        });
        self.submit(task)
    }

    /// 名字查句柄。
    pub fn handle(&self, name: &str) -> Option<TaskHandle> {
        self.by_name
            .get(name)
            .map(|index| self.entries[*index].handle.clone())
    }

    /// 还没结束的任务数。
    pub fn pending(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| !entry.handle.is_finished())
            .count()
    }

    /// 已投出去、还在跑的条数。
    pub fn in_flight(&self) -> usize {
        self.in_flight.count()
    }

    /// 投递当前可跑的任务，**不等**它们跑完，返回投出去（或在原地跑掉）几条。
    ///
    /// - 依赖全部 `Done` 且种类名额没满的才走；
    /// - 主线程类在这里就地跑（§7：在输入阶段执行）；
    /// - 计算 / 读取在有池时投池，无池时就地跑；
    /// - 依赖被取消 / 失败的下游**不执行**，级联记 `Cancelled`（显式，不留僵尸 `Pending`）。
    pub fn start_ready(&mut self) -> usize {
        self.start_ready_of(&TaskKind::ALL)
    }

    /// 只投「指定种类」的可跑任务（帧循环用它单独放行主线程类）。
    pub fn start_ready_of(&mut self, kinds: &[TaskKind]) -> usize {
        let ready = self.ready_indices();
        if ready.is_empty() {
            return 0;
        }
        let mut taken = [0usize; 3];
        let mut batch = Vec::new();
        for index in ready {
            let Some(job) = self.entries[index].task.as_ref() else {
                continue;
            };
            if !kinds.contains(&job.kind) {
                continue;
            }
            let slot = job.kind.index();
            let limit = self.limits[slot];
            if limit > 0 && taken[slot] >= limit {
                continue;
            }
            taken[slot] += 1;
            batch.push(index);
        }
        if batch.is_empty() {
            return 0;
        }

        let mut started = 0;
        for index in batch {
            let Some(job) = self.entries[index].task.take() else {
                continue;
            };
            let handle = self.entries[index].handle.clone();
            let events = Arc::clone(&self.entries[index].progress_events);
            if self.cancel_broken_dependents_at(index) {
                handle.shared.set(TaskState::Cancelled);
                started += 1;
                continue;
            }
            let inline = job.kind == TaskKind::MainThread || self.pool.is_none();
            let io = job.kind == TaskKind::Io;
            if inline {
                run_task(job, handle, events, Arc::clone(&self.timings));
            } else if let Some(pool) = self.pool.as_ref() {
                self.in_flight.add();
                let task = {
                    let in_flight = Arc::clone(&self.in_flight);
                    let timings = Arc::clone(&self.timings);
                    move || {
                        run_task(job, handle, events, timings);
                        in_flight.done();
                    }
                };
                // 读取类走独立读取线程（§7），其余走计算车道；池已回收时就地跑，闭包不丢
                if io {
                    pool.spawn_io_or_run(task);
                } else {
                    pool.spawn_or_run(task);
                }
            }
            started += 1;
        }
        started
    }

    /// 等已投出去的任务全部结束。
    pub fn wait_idle(&mut self) {
        self.in_flight.wait_zero();
    }

    /// 跑到底：反复「投递 → 等一波 → 级联取消」直到没有可推进的，返回跑掉几条。
    pub fn run_ready(&mut self) -> usize {
        let mut ran = 0;
        loop {
            let mut progressed = self.cancel_broken_dependents();
            let started = self.start_ready();
            if started > 0 {
                self.wait_idle();
                ran += started;
                progressed += started;
            }
            if progressed == 0 {
                break;
            }
        }
        ran
    }

    /// 推进后台任务一帧：级联取消 + 投递可跑的（**不等待**），返回投出去几条。
    ///
    /// 帧循环用它让后台任务随帧推进而不占用本帧时间（§7「不占帧的后台任务」）。
    pub fn pump(&mut self) -> usize {
        self.cancel_broken_dependents();
        self.start_ready()
    }

    /// 只跑指定种类的任务（帧循环的 `DrainInput` 阶段放行主线程类）。
    pub fn run_ready_of(&mut self, kinds: &[TaskKind]) -> usize {
        let mut ran = 0;
        loop {
            let started = self.start_ready_of(kinds);
            if started == 0 {
                break;
            }
            self.wait_idle();
            ran += started;
        }
        ran
    }

    /// 把「依赖已结束但没成功」的待跑任务级联记为 `Cancelled`，返回处理个数。
    fn cancel_broken_dependents(&mut self) -> usize {
        let mut cancelled = 0;
        for index in 0..self.entries.len() {
            if !matches!(self.entries[index].handle.state(), TaskState::Pending) {
                continue;
            }
            if self.cancel_broken_dependents_at(index) {
                cancelled += 1;
            }
        }
        cancelled
    }

    /// 单条级联：依赖里有取消 / 失败的，就把这条记为 `Cancelled`（返回是否处理了）。
    fn cancel_broken_dependents_at(&mut self, index: usize) -> bool {
        let broken = {
            let Some(job) = self.entries[index].task.as_ref() else {
                return false;
            };
            job.deps.iter().any(|dep| {
                self.by_name.get(dep).is_some_and(|dep_index| {
                    matches!(
                        self.entries[*dep_index].handle.state(),
                        TaskState::Cancelled | TaskState::Failed(_)
                    )
                })
            })
        };
        if broken {
            self.entries[index].task = None;
            self.entries[index].handle.shared.set(TaskState::Cancelled);
        }
        broken
    }

    /// 本刻可跑的任务下标（按提交顺序）。
    fn ready_indices(&self) -> Vec<usize> {
        let mut ready = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if !matches!(entry.handle.state(), TaskState::Pending) {
                continue;
            }
            let Some(job) = entry.task.as_ref() else {
                continue;
            };
            let all_done = job.deps.iter().all(|dep| {
                self.by_name
                    .get(dep)
                    .map(|dep_index| self.entries[*dep_index].handle.state().is_done())
                    .unwrap_or(false)
            });
            if all_done {
                ready.push(index);
            }
        }
        ready
    }

    /// 取走本轮到现在的逐任务耗时（喂 [`crate::stats`] 或 `step_log`）。
    pub fn take_timings(&mut self) -> Vec<(String, f64)> {
        match self.timings.lock() {
            Ok(mut timings) => core::mem::take(&mut *timings),
            Err(poisoned) => core::mem::take(&mut *poisoned.into_inner()),
        }
    }

    /// 某个任务收到的进度事件（测试与提交方复核用）。
    pub fn progress_events(&self, name: &str) -> Vec<f32> {
        self.by_name
            .get(name)
            .map(|index| {
                self.entries[*index]
                    .progress_events
                    .lock()
                    .map(|events| events.clone())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }
}

/// 跑一条任务：置状态、给上下文、兜 panic、记耗时。
fn run_task(
    task: Task,
    handle: TaskHandle,
    events: Arc<Mutex<Vec<f32>>>,
    timings: Arc<Mutex<Vec<(String, f64)>>>,
) {
    let Task {
        name,
        work,
        on_progress,
        ..
    } = task;

    if handle.is_cancel_requested() {
        handle.shared.set(TaskState::Cancelled);
        return;
    }
    handle.shared.set(TaskState::Running);

    let sink: Arc<Mutex<ProgressSink>> = {
        let events = Arc::clone(&events);
        let mut on_progress = on_progress;
        Arc::new(Mutex::new(Box::new(move |fraction: f32| {
            if let Ok(mut sink) = events.lock() {
                sink.push(fraction);
            }
            if let Some(callback) = on_progress.as_mut() {
                callback(fraction);
            }
        })))
    };
    let ctx = TaskContext {
        shared: Arc::clone(&handle.shared),
        progress: Some(Arc::clone(&sink)),
    };

    let started = Instant::now();
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| work(&ctx)));
    let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
    drop(ctx);
    drop(sink);

    let final_state = if handle.is_cancel_requested() {
        TaskState::Cancelled
    } else {
        match outcome {
            Ok(Ok(())) => TaskState::Done,
            Ok(Err(message)) => TaskState::Failed(message),
            Err(payload) => TaskState::Failed(format!(
                "kernel: 任务 panic：{}",
                panic_payload_text(payload.as_ref())
            )),
        }
    };
    handle.shared.set(final_state);

    if let Ok(mut timings) = timings.lock() {
        timings.push((name, elapsed_ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn deps_decide_the_order() {
        let mut system = TaskSystem::new();
        let log = Arc::new(Mutex::new(Vec::new()));

        let first = Arc::clone(&log);
        let a = system
            .submit(Task::new("a", TaskKind::Compute, move |_| {
                first.lock().expect("lock").push("a");
                Ok(())
            }))
            .expect("a 无依赖");
        let second = Arc::clone(&log);
        let b = system
            .submit(
                Task::new("b", TaskKind::Compute, move |_| {
                    second.lock().expect("lock").push("b");
                    Ok(())
                })
                .depends_on("a"),
            )
            .expect("b 依赖 a");
        assert!(!a.is_finished() && !b.is_finished());

        assert_eq!(system.run_ready(), 2, "一轮内 a → b 都跑掉");
        assert_eq!(*log.lock().expect("lock"), vec!["a", "b"], "依赖先行");
        assert_eq!(a.state(), TaskState::Done);
        assert_eq!(b.state(), TaskState::Done);
        assert_eq!(system.pending(), 0);
        assert_eq!(system.take_timings().len(), 2);
    }

    #[test]
    fn unknown_dependency_is_rejected() {
        let mut system = TaskSystem::new();
        let err = system
            .submit(Task::new("b", TaskKind::Io, |_| Ok(())).depends_on("missing"))
            .unwrap_err();
        assert!(matches!(
            err,
            KernelError::UnknownDependency { dependency, .. } if dependency == "missing"
        ));
    }

    #[test]
    fn cancel_before_run_never_executes_the_work() {
        let mut system = TaskSystem::new();
        let executed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&executed);
        let handle = system
            .submit(Task::new("decode", TaskKind::Compute, move |_| {
                flag.store(true, Ordering::SeqCst);
                Ok(())
            }))
            .expect("提交成功");

        handle.cancel();
        assert_eq!(handle.state(), TaskState::Cancelled, "未开跑直接取消");
        system.run_ready();
        assert!(!executed.load(Ordering::SeqCst), "取消的任务不许被执行");
    }

    #[test]
    fn cancellation_is_cooperative_and_observed_by_the_job() {
        let mut system = TaskSystem::new();
        let observations = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&observations);
        let handle = system
            .submit(Task::new("bake", TaskKind::Compute, move |ctx| {
                for step in 0..3 {
                    if ctx.is_cancelled() {
                        seen.lock().expect("lock").push(format!("stop@{step}"));
                        return Ok(());
                    }
                    seen.lock().expect("lock").push(format!("step{step}"));
                }
                Ok(())
            }))
            .expect("提交成功");

        handle.cancel();
        system.run_ready();
        assert_eq!(handle.state(), TaskState::Cancelled);
        assert!(observations.lock().expect("lock").is_empty());
    }

    #[test]
    fn progress_callback_fires_while_the_job_runs() {
        // 进度是「即时」回调：任务还在跑，回调已经收到（不是跑完补发）
        let mut system = TaskSystem::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let handle = system
            .submit(
                Task::new("bake", TaskKind::Compute, |ctx| {
                    ctx.report_progress(0.25);
                    ctx.report_progress(0.75);
                    Ok(())
                })
                .with_progress(move |fraction| sink.lock().expect("lock").push(fraction)),
            )
            .expect("提交成功");

        system.run_ready();
        assert_eq!(handle.state(), TaskState::Done);
        assert_eq!(
            *seen.lock().expect("lock"),
            vec![0.25, 0.75],
            "两次都回调了"
        );
        assert_eq!(system.progress_events("bake"), vec![0.25, 0.75], "也留档");
    }

    #[test]
    fn failure_is_stored_in_the_handle_not_raised() {
        let mut system = TaskSystem::new();
        let handle = system
            .submit(Task::new("parse", TaskKind::Io, |_| Err("坏文件".into())))
            .expect("提交成功");
        system.run_ready();
        assert_eq!(handle.state(), TaskState::Failed("坏文件".into()));
        assert_eq!(handle.error().as_deref(), Some("坏文件"));
    }

    #[test]
    fn a_panicking_job_fails_instead_of_hanging() {
        let mut system = TaskSystem::new();
        let handle = system
            .submit(Task::new("boom", TaskKind::Compute, |_| panic!("炸了")))
            .expect("提交成功");
        system.run_ready();
        match handle.state() {
            TaskState::Failed(message) => assert!(message.contains("炸了"), "带出原因：{message}"),
            other => panic!("unexpected: {other:?}"),
        }
        assert_eq!(system.in_flight(), 0, "panic 也要把在飞计数抹平");
    }

    #[test]
    fn cancelled_dependency_cancels_its_dependents() {
        let mut system = TaskSystem::new();
        let a = system
            .submit(Task::new("a", TaskKind::Compute, |_| Ok(())))
            .expect("a");
        let b = system
            .submit(Task::new("b", TaskKind::Compute, |_| Ok(())).depends_on("a"))
            .expect("b");
        a.cancel();
        system.run_ready();
        assert_eq!(a.state(), TaskState::Cancelled);
        assert_eq!(b.state(), TaskState::Cancelled, "上游取消 → 下游不跑");
    }

    #[test]
    fn duplicate_name_is_rejected() {
        let mut system = TaskSystem::new();
        system
            .submit(Task::new("a", TaskKind::Compute, |_| Ok(())))
            .expect("首次");
        assert!(matches!(
            system
                .submit(Task::new("a", TaskKind::Compute, |_| Ok(())))
                .unwrap_err(),
            KernelError::DuplicateWork { .. }
        ));
    }

    #[test]
    fn limits_and_threads_follow_the_doc_table() {
        assert_eq!(TaskKind::Compute.thread(), ThreadKind::Worker);
        assert_eq!(TaskKind::Io.thread(), ThreadKind::Io, "读取走独立读取线程");
        assert_eq!(TaskKind::MainThread.thread(), ThreadKind::Main);
        let mut system = TaskSystem::new();
        assert_eq!(system.limit(TaskKind::MainThread), 1, "主线程任务串行");
        assert_eq!(system.limit(TaskKind::Io), 1, "读取线程一条");
        system.set_limit(TaskKind::Io, 4);
        assert_eq!(system.limit(TaskKind::Io), 4);
    }

    #[test]
    fn eight_independent_jobs_really_run_in_parallel() {
        // kernel.md §15.3：八个无依赖任务在线程池中确实并行（用并行度计数验证），
        // 且同时在跑的不超过该类上限（§7：每类并行度有上限）
        let mut system = TaskSystem::parallel();
        let limit = system.limit(TaskKind::Compute);
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));

        for index in 0..8 {
            let live = Arc::clone(&live);
            let peak = Arc::clone(&peak);
            system
                .submit(Task::new(
                    format!("task{index}"),
                    TaskKind::Compute,
                    move |_| {
                        let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(10));
                        live.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    },
                ))
                .expect("提交成功");
        }

        assert_eq!(system.run_ready(), 8, "八个都跑了");
        assert_eq!(system.pending(), 0);
        assert!(peak.load(Ordering::SeqCst) >= 2, "并行度 ≥ 2");
        assert!(
            peak.load(Ordering::SeqCst) <= limit.max(1),
            "并行度 {} 不超过上限 {limit}",
            peak.load(Ordering::SeqCst)
        );
        assert_eq!(system.in_flight(), 0);
    }

    #[test]
    fn io_limit_throttles_the_wave() {
        // 读取类在独立读取线程上跑：默认上限 1，同时最多一条
        let mut system = TaskSystem::parallel();
        assert_eq!(system.limit(TaskKind::Io), 1);
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        for index in 0..5 {
            let live = Arc::clone(&live);
            let peak = Arc::clone(&peak);
            system
                .submit(Task::new(format!("read{index}"), TaskKind::Io, move |_| {
                    let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    live.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                }))
                .expect("提交成功");
        }
        assert_eq!(system.run_ready(), 5);
        assert!(peak.load(Ordering::SeqCst) <= 1, "读取类不超过一条");
    }

    #[test]
    fn io_tasks_run_on_the_read_thread() {
        // §7 表第三行：读取类的「线程」是读取线程，不是计算工作线程
        let mut system = TaskSystem::parallel();
        let seen = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&seen);
        let handle = system
            .submit(Task::new("read", TaskKind::Io, move |_| {
                let name = std::thread::current().name().map(str::to_owned);
                *sink.lock().expect("lock") = name;
                Ok(())
            }))
            .expect("提交成功");
        system.run_ready();
        assert_eq!(handle.state(), TaskState::Done);
        let name = seen.lock().expect("lock").clone().expect("有线程名");
        assert_eq!(name, "geom23-io", "读取任务跑在独立读取线程上");
    }

    #[test]
    fn main_thread_jobs_run_on_the_calling_thread() {
        let mut system = TaskSystem::parallel();
        let caller = std::thread::current().id();
        let seen = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&seen);
        system
            .submit(Task::new("ui", TaskKind::MainThread, move |_| {
                *sink.lock().expect("lock") = Some(std::thread::current().id());
                Ok(())
            }))
            .expect("提交成功");
        system.run_ready();
        assert_eq!(*seen.lock().expect("lock"), Some(caller), "主线程类就地跑");
    }

    #[test]
    fn handle_can_be_waited_on() {
        // kernel.md §7：句柄「可查询状态、取消、等待」
        let mut system = TaskSystem::parallel();
        let handle = system
            .submit(Task::new("slow", TaskKind::Compute, |_| {
                std::thread::sleep(Duration::from_millis(20));
                Ok(())
            }))
            .expect("提交成功");
        assert_eq!(system.start_ready(), 1, "投出去不等待");
        assert!(handle.wait_timeout(Duration::from_millis(2)).is_none());
        assert_eq!(handle.wait(), TaskState::Done, "等到有结论");
        system.wait_idle();
        assert_eq!(system.in_flight(), 0);
    }

    #[test]
    fn parallel_and_serial_agree_on_dependencies() {
        // 同一张图，并行与串行得到同样的完成集合
        fn run(parallel: bool) -> Vec<(&'static str, TaskState)> {
            let mut system = if parallel {
                TaskSystem::parallel()
            } else {
                TaskSystem::new()
            };
            let names = ["a", "b", "c", "d"];
            for (index, name) in names.iter().enumerate() {
                let mut job = Task::new(*name, TaskKind::Compute, |_| Ok(()));
                if index > 0 {
                    job = job.depends_on(names[index - 1]);
                }
                system.submit(job).expect("提交成功");
            }
            system.run_ready();
            let mut out = Vec::new();
            for name in names {
                out.push((name, system.handle(name).expect("有句柄").state()));
            }
            out
        }
        assert_eq!(run(true), run(false));
    }

    /// 契约 `job::Job` 的最小实现：把自身切成若干片，每片记一次跑。
    struct Pieces {
        runs: Arc<AtomicUsize>,
        pieces: usize,
        steps: usize,
    }

    impl ContractJob for Pieces {
        fn split(&self, parts: usize) -> Vec<Box<dyn ContractJob>> {
            let pieces = self.pieces.clamp(1, parts.max(1));
            (0..pieces)
                .map(|_| {
                    Box::new(Pieces {
                        runs: Arc::clone(&self.runs),
                        pieces: 1,
                        steps: self.steps,
                    }) as Box<dyn ContractJob>
                })
                .collect()
        }

        fn run(&mut self, _cancel: &CancelToken, progress: &mut dyn FnMut(Progress)) {
            for unit in 1..=self.steps {
                progress(Progress {
                    done: unit as u64,
                    total: self.steps as u64,
                });
            }
            self.runs.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn contract_job_splits_and_runs_every_piece() {
        // 契约 `Job` 走内核：切片在池上并行，全片跑完才算结束，进度折成 0..1
        let runs = Arc::new(AtomicUsize::new(0));
        let mut system = TaskSystem::parallel();
        let handle = system
            .submit_contract(
                "bake",
                TaskKind::Compute,
                Box::new(Pieces {
                    runs: Arc::clone(&runs),
                    pieces: 4,
                    steps: 2,
                }),
            )
            .expect("提交契约任务");

        system.run_ready();
        assert_eq!(handle.state(), TaskState::Done);
        assert_eq!(runs.load(Ordering::SeqCst), 4, "四片每片跑一次");
        let events = system.progress_events("bake");
        assert!(!events.is_empty(), "进度有上报（内核逐条留档）");
        assert!(
            events.iter().all(|fraction| (0.0..=1.0).contains(fraction)),
            "折好的进度始终在 0..1 内：{events:?}"
        );
        let last = events.last().copied().expect("有进度");
        assert!(last > 0.0, "末次进度应当推进，实测 {last}");
    }

    #[test]
    fn contract_job_sees_the_cancel_token() {
        struct Spin {
            stopped: Arc<AtomicBool>,
        }

        impl ContractJob for Spin {
            fn split(&self, _parts: usize) -> Vec<Box<dyn ContractJob>> {
                Vec::new()
            }

            fn run(&mut self, cancel: &CancelToken, _progress: &mut dyn FnMut(Progress)) {
                let started = Instant::now();
                while !cancel.is_cancelled() {
                    if started.elapsed() > Duration::from_secs(2) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                self.stopped.store(true, Ordering::SeqCst);
            }
        }

        let stopped = Arc::new(AtomicBool::new(false));
        let mut system = TaskSystem::parallel();
        let handle = system
            .submit_contract(
                "spin",
                TaskKind::Compute,
                Box::new(Spin {
                    stopped: Arc::clone(&stopped),
                }),
            )
            .expect("提交契约任务");

        assert_eq!(system.start_ready(), 1, "投出去");
        let canceller = handle.clone();
        let spawned = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            canceller.cancel();
        });
        system.wait_idle();
        spawned.join().expect("取消线程跑完");

        assert!(
            stopped.load(Ordering::SeqCst),
            "契约任务看到了同一个取消意图"
        );
        assert_eq!(handle.state(), TaskState::Cancelled, "取消不是失败");
        assert!(handle.error().is_none());
    }
}
