# l3_geom23_kernel API

模块 10 个 / 函数 202 个 / 类型 41 个 / 常量 5 个 / 再导出 9 个；✅️完成 257 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l3_geom23_kernel::prelude`](#l3_geom23_kernelprelude) | 8 | 8 | 0 | 0 | 0 | 0 | 8 |
| [`l3_geom23_kernel::error`](#l3_geom23_kernelerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l3_geom23_kernel::thread`](#l3_geom23_kernelthread) | 27 | 27 | 0 | 4 | 23 | 0 | 0 |
| [`l3_geom23_kernel::job`](#l3_geom23_kerneljob) | 46 | 46 | 0 | 7 | 39 | 0 | 0 |
| [`l3_geom23_kernel::time`](#l3_geom23_kerneltime) | 21 | 21 | 0 | 2 | 18 | 1 | 0 |
| [`l3_geom23_kernel::frame`](#l3_geom23_kernelframe) | 52 | 52 | 0 | 7 | 43 | 1 | 1 |
| [`l3_geom23_kernel::schedule`](#l3_geom23_kernelschedule) | 22 | 22 | 0 | 5 | 17 | 0 | 0 |
| [`l3_geom23_kernel::event`](#l3_geom23_kernelevent) | 13 | 13 | 0 | 3 | 10 | 0 | 0 |
| [`l3_geom23_kernel::stats`](#l3_geom23_kernelstats) | 30 | 30 | 0 | 6 | 24 | 0 | 0 |
| [`l3_geom23_kernel::ledger`](#l3_geom23_kernelledger) | 36 | 36 | 0 | 5 | 28 | 3 | 0 |

## `l3_geom23_kernel::prelude`

文件：`src/lib.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 8）

```rust
pub use crate::error::{KernelError, KernelResult};
```
✅️完成

```rust
pub use crate::event::{Delivery, Event, EventBus};
```
✅️完成

```rust
pub use crate::frame::{ plan_of, FrameDriver, FrameLoop, FrameReport, FrameTick, Stage, StageExt, StepClock, STAGES, };
```
✅️完成

```rust
pub use crate::job::{Task, TaskHandle, TaskKind, TaskState, TaskSystem};
```
✅️完成

```rust
pub use crate::schedule::{DirtyDrivenPolicy, FrameContext, FullFramePolicy, Scheduler};
```
✅️完成

```rust
pub use crate::stats::{FrameSummary, Stats};
```
✅️完成

```rust
pub use crate::thread::{worker_count, Completion, MainThreadQueue, ThreadKind, ThreadPool};
```
✅️完成

```rust
pub use crate::time::{frame_budget_ms, FixedStep, FrameTime, MAX_CATCH_UP_STEPS};
```
✅️完成

## `l3_geom23_kernel::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
type KernelResult<T> = core::result::Result<T, KernelError>
```
✅️完成 · kernel 侧结果类型（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。

```rust
enum KernelError
```
成员：`DuplicateWork`, `UnknownDependency`, `DependencyCycle`, `TaskCancelled`, `TaskFailed`, `Shutdown`, `Backend`, `Contract`, `Unsupported`
✅️完成 · kernel 内部错误。

## `l3_geom23_kernel::thread`

文件：`src/01_thread/01_thread.rs` · 共 27 条（✅️完成 27 / ❌️骨架 0；类型 4 / 函数 23 / 常量 0 / 再导出 0）

```rust
enum ThreadKind
```
成员：`Main`, `Render`, `Worker`, `Io`
✅️完成 · 线程角色（`kernel.md` §5 的「所在线程」一列 + §7 / §8）。

```rust
ThreadKind::allows_heavy_work(self) -> bool
```
✅️完成 · 是否允许跑耗时计算（`kernel.md` §8：主线程不做耗时计算）。

```rust
core_count() -> usize
```
✅️完成 · 可用核心数（拿不到就按 1 处理）。

```rust
worker_count() -> usize
```
✅️完成 · 工作线程数：核心数减去主线程与渲染线程，最少一个（`kernel.md` §8）。

```rust
struct Completion
```
✅️完成 · 一批并行任务的完成计数：谁跑完谁减一，等待方在条件变量上睡。  任务体 panic 也必须减一（由 [`ThreadPool::fan_out`] 兜），否则等待方永远醒不来。

```rust
Completion::new(total: usize) -> Self
```
✅️完成 · 以总数新建。

```rust
Completion::done(&self)
```
✅️完成 · 一条任务跑完（减一并唤醒等待方，减到 0 为止不越界）。

```rust
Completion::wait(&self)
```
✅️完成 · 等到全部结束。

```rust
Completion::remaining(&self) -> usize
```
✅️完成 · 还剩几条没跑完。

```rust
struct ThreadPool
```
✅️完成 · 工作线程池：一条工作线程车道 + 一条独立的读取车道（`kernel.md` §7「读取线程」）。  任务没有优先级、没有依赖：依赖与取消由 [`crate::job`] 决定「谁能进来」， 进来之后就只是「在某个工作线程上跑一次」。读取类单独一条线程， 是为了让阻塞的 `read` 只占住自己，不把计算线程一起堵死。

```rust
ThreadPool::new(count: usize) -> Self
```
✅️完成 · 起 `count` 个工作线程（`0` 按 1 处理）+ 一条读取线程。

```rust
ThreadPool::with_default_size() -> Self
```
✅️完成 · 按 [`worker_count`] 起池。

```rust
ThreadPool::count(&self) -> usize
```
✅️完成 · 线程数。

```rust
ThreadPool::spawn(&self, task: impl FnOnce() + Send + 'static) -> Result<()>
```
✅️完成 · 投一个任务；池已回收时返回 [`KernelError::Shutdown`]。

```rust
ThreadPool::spawn_or_run(&self, task: impl FnOnce() + Send + 'static) -> bool
```
✅️完成 · 投一个任务；池已回收时就地跑掉（闭包不丢，语义仍是「跑一次」）。  返回 `true` 表示真进了池（跑在工作线程上），`false` 表示就地跑完。

```rust
ThreadPool::io_count(&self) -> usize
```
✅️完成 · 读取车道上的任务数（§7「读取线程」：独立一条，不占计算线程）。

```rust
ThreadPool::spawn_io(&self, task: impl FnOnce() + Send + 'static) -> Result<()>
```
✅️完成 · 投一个读取任务（跑在 `geom23-io` 那条线程上）；池已回收时返回 [`KernelError::Shutdown`]。

```rust
ThreadPool::spawn_io_or_run(&self, task: impl FnOnce() + Send + 'static) -> bool
```
✅️完成 · 投一个读取任务；池已回收时就地跑掉（闭包不丢）。

```rust
ThreadPool::shutdown(&mut self)
```
✅️完成 · 回收：关掉两条入口并等所有线程退出。

```rust
ThreadPool::fan_out<F>(&self, tasks: Vec<F>) -> usize where F: FnOnce() + Send + 'static,
```
✅️完成 · 投一批任务并**等它们全部结束**，返回跑掉的条数。  「阶段结束等本阶段全部工作完成」（`kernel.md` §6）与「一轮任务跑完再推进依赖」 都靠这一条；任务体 panic 也算结束（`catch_unwind` 兜住，不让等待方永远挂着）。

```rust
ThreadPool::is_shutdown(&self) -> bool
```
✅️完成 · 是否已回收。

```rust
struct MainThreadQueue
```
✅️完成 · 主线程队列：`kernel.md` §8「延迟到主线程执行的回调，按提交顺序在下一帧的输入阶段执行」——即契约 `StageKind::DrainInput`。  任何线程都能 [`MainThreadQueue::post`]，主线程在 `DrainInput` 阶段 [`MainThreadQueue::drain`]。 队列本身只有一把锁，回调在锁外执行（避免回调里再 post 造成死锁）。

```rust
MainThreadQueue::new() -> Self
```
✅️完成 · 空队列。

```rust
MainThreadQueue::post(&self, callback: impl FnOnce() + Send + 'static)
```
✅️完成 · 投一个回调（任意线程可调）。

```rust
MainThreadQueue::drain(&self) -> usize
```
✅️完成 · 取走当前全部回调（保 FIFO），返回个数。  主线程在 **`DrainInput` 阶段**调一次，等价于「下一帧执行」。

```rust
MainThreadQueue::len(&self) -> usize
```
✅️完成 · 队列里还有多少没跑。

```rust
MainThreadQueue::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

## `l3_geom23_kernel::job`

文件：`src/02_job/01_job.rs` · 共 46 条（✅️完成 46 / ❌️骨架 0；类型 7 / 函数 39 / 常量 0 / 再导出 0）

```rust
enum TaskKind
```
成员：`Compute`, `Io`, `MainThread`
✅️完成 · 任务种类（`kernel.md` §7 的表）。

```rust
TaskKind::index(self) -> usize
```
✅️完成 · 种类下标（并行度上限表用）。

```rust
TaskKind::name(self) -> &'static str
```
✅️完成 · 种类名（统计与日志用）。

```rust
TaskKind::thread(self) -> ThreadKind
```
✅️完成 · 该种类的任务该跑在哪种线程上（`kernel.md` §7 的「线程」一列）。

```rust
TaskKind::default_limit(self) -> usize
```
✅️完成 · 默认并行度上限：计算 = 工作线程数，读取 = 1（独立读取线程一条），主线程 = 1。

```rust
type TaskResult = core::result::Result<(), String>
```
✅️完成 · 任务结果：`Ok(())` 完成，`Err(说明)` 失败（存在句柄里给提交方）。  取消**不是** `Err`：任务看到取消标记后自己 `return Ok(())`，句柄状态记 `Cancelled`。

```rust
struct TaskContext
```
✅️完成 · 任务可见的上下文：取消标记与进度回调。  可克隆（内部只持 `Arc`）：契约任务把切片投池时，每片拿一份，进度都汇到同一个回调。

```rust
TaskContext::is_cancelled(&self) -> bool
```
✅️完成 · 是否已被要求取消（协作式：看到就尽早退出）。

```rust
TaskContext::cancel_token(&self) -> CancelToken
```
✅️完成 · 契约 `job::CancelToken` 的克隆体（交给契约 `Job::run` 用，与 [`Self::is_cancelled`] 同源）。

```rust
TaskContext::report_progress(&self, fraction: f32)
```
✅️完成 · 报一次进度（0.0..=1.0），**当场**交给任务自己的 `on_progress`（在工作线程上直接回调）。

```rust
struct Task
```
成员：`name`, `kind`, `deps`, `work`, `on_progress`
✅️完成 · 一个待跑的任务。

```rust
Task::new( name: impl Into<String>, kind: TaskKind, work: impl FnOnce(&TaskContext) -> TaskResult + Send + 'static, ) -> Self
```
✅️完成 · 造一个任务。

```rust
Task::depends_on(mut self, dep: impl Into<String>) -> Self
```
✅️完成 · 加一个依赖（名字）。

```rust
Task::with_progress(mut self, callback: impl FnMut(f32) + Send + 'static) -> Self
```
✅️完成 · 加进度回调。

```rust
enum TaskState
```
成员：`Pending`, `Running`, `Done`, `Cancelled`, `Failed`
✅️完成 · 任务状态（`kernel.md` §7「句柄可查询状态、取消、等待」）。

```rust
TaskState::is_finished(&self) -> bool
```
✅️完成 · 是否已有结论。

```rust
TaskState::is_done(&self) -> bool
```
✅️完成 · 是否成功完成。

```rust
struct TaskHandle
```
✅️完成 · 任务句柄：查状态、取消、等待。

```rust
TaskHandle::id(&self) -> u64
```
✅️完成 · 任务序号（提交顺序，单调递增）。

```rust
TaskHandle::state(&self) -> TaskState
```
✅️完成 · 当前状态。

```rust
TaskHandle::is_finished(&self) -> bool
```
✅️完成 · 是否已结束（完成 / 取消 / 失败）。

```rust
TaskHandle::error(&self) -> Option<String>
```
✅️完成 · 成功完成的错误为 `None`；失败给出说明。**内核不弹提示**，由提交方处理。

```rust
TaskHandle::cancel(&self)
```
✅️完成 · 请求取消（协作式：只置标记；未开跑的任务直接变 `Cancelled`）。  契约 `job::CancelToken` 同步置位，契约任务与闭包任务看到的是同一个取消意图。

```rust
TaskHandle::is_cancel_requested(&self) -> bool
```
✅️完成 · 是否已被要求取消。

```rust
TaskHandle::wait(&self) -> TaskState
```
✅️完成 · 阻塞等到任务有结论，返回最终状态。

```rust
TaskHandle::wait_timeout(&self, timeout: Duration) -> Option<TaskState>
```
✅️完成 · 等到 `timeout` 为止；到时还没结论返回 `None`。

```rust
struct TaskSystem
```
✅️完成 · 任务系统。

```rust
TaskSystem::new() -> Self
```
✅️完成 · 就地串行跑（不建线程）：语义与并行版一致，供确定性场景与无线程宿主使用。

```rust
TaskSystem::parallel() -> Self
```
✅️完成 · 按 [`worker_count`] 建池（§8：核心数 − 主线程 − 渲染线程，最少一个）。

```rust
TaskSystem::with_pool(pool: Arc<ThreadPool>) -> Self
```
✅️完成 · 用宿主给的池（与 [`crate::schedule`] 共用一个池时不重复建线程）。

```rust
TaskSystem::set_limit(&mut self, kind: TaskKind, limit: usize)
```
✅️完成 · 改某类任务并行度上限（`0` 表示不限制）。

```rust
TaskSystem::limit(&self, kind: TaskKind) -> usize
```
✅️完成 · 某类任务并行度上限。

```rust
TaskSystem::is_parallel(&self) -> bool
```
✅️完成 · 是否接了线程池。

```rust
TaskSystem::submit(&mut self, task: Task) -> Result<TaskHandle>
```
✅️完成 · 提交任务；重名或依赖未知直接拒（`kernel.md` §7 依赖是名字引用）。

```rust
TaskSystem::submit_contract( &mut self, name: impl Into<String>, kind: TaskKind, job: Box<dyn ContractJob>, ) -> Result<TaskHandle>
```
✅️完成 · 提交一个契约任务（`geom23_contracts::job::Job`）：由内核把它的 `split` 切片并行跑掉。  - 切片数 = 本类并行度上限（`0` = 不限 → 用工作线程数），至少 1 片； 契约允许 `split` 返回比 `parts` 更少的切片，**但不许空**——真给了空切片，内核按「整块就是一片」兜住； - 每片在池上 `fan_out` 并行（无池时逐片就地跑），全部跑完才算这条任务结束； - 取消：契约 `CancelToken` 与 [`TaskHandle::cancel`] 同源，任务照自己的节奏退出； - 进度：每片的 `Progress` 折成 0..1 的整条进度，汇到 [`TaskContext::report_progress`]； - 契约 `Job::run` 没有错误通道，片里的失败请任务自己发事件，不要指望句柄里出现 `Failed`。

```rust
TaskSystem::handle(&self, name: &str) -> Option<TaskHandle>
```
✅️完成 · 名字查句柄。

```rust
TaskSystem::pending(&self) -> usize
```
✅️完成 · 还没结束的任务数。

```rust
TaskSystem::in_flight(&self) -> usize
```
✅️完成 · 已投出去、还在跑的条数。

```rust
TaskSystem::start_ready(&mut self) -> usize
```
✅️完成 · 投递当前可跑的任务，**不等**它们跑完，返回投出去（或在原地跑掉）几条。  - 依赖全部 `Done` 且种类名额没满的才走； - 主线程类在这里就地跑（§7：在输入阶段执行）； - 计算 / 读取在有池时投池，无池时就地跑； - 依赖被取消 / 失败的下游**不执行**，级联记 `Cancelled`（显式，不留僵尸 `Pending`）。

```rust
TaskSystem::start_ready_of(&mut self, kinds: &[TaskKind]) -> usize
```
✅️完成 · 只投「指定种类」的可跑任务（帧循环用它单独放行主线程类）。

```rust
TaskSystem::wait_idle(&mut self)
```
✅️完成 · 等已投出去的任务全部结束。

```rust
TaskSystem::run_ready(&mut self) -> usize
```
✅️完成 · 跑到底：反复「投递 → 等一波 → 级联取消」直到没有可推进的，返回跑掉几条。

```rust
TaskSystem::pump(&mut self) -> usize
```
✅️完成 · 推进后台任务一帧：级联取消 + 投递可跑的（**不等待**），返回投出去几条。  帧循环用它让后台任务随帧推进而不占用本帧时间（§7「不占帧的后台任务」）。

```rust
TaskSystem::run_ready_of(&mut self, kinds: &[TaskKind]) -> usize
```
✅️完成 · 只跑指定种类的任务（帧循环的 `DrainInput` 阶段放行主线程类）。

```rust
TaskSystem::take_timings(&mut self) -> Vec<(String, f64)>
```
✅️完成 · 取走本轮到现在的逐任务耗时（喂 [`crate::stats`] 或 `step_log`）。

```rust
TaskSystem::progress_events(&self, name: &str) -> Vec<f32>
```
✅️完成 · 某个任务收到的进度事件（测试与提交方复核用）。

## `l3_geom23_kernel::time`

文件：`src/03_time/01_time.rs` · 共 21 条（✅️完成 21 / ❌️骨架 0；类型 2 / 函数 18 / 常量 1 / 再导出 0）

```rust
const MAX_CATCH_UP_STEPS: u32 = 5
```
✅️完成 · 时间（`kernel.md` §10 / §16 第二期）。  文档口径： - 帧时间取自平台的**垂直同步时间戳**，不用系统时钟逐次读取（本模块只消费别人给的 delta）； - 时间统一为秒，用 `f64`； - 需要固定步长的模块用累积器，**单帧最多追赶 5 步**，超出后丢弃余量； - 应用切后台再切回：重置时钟，**不补算错过的帧**。  两个部件分工： - [`FrameTime`]：帧间隔与累计时间（供帧循环与性能面板）； - [`FixedStep`]：固定步长累积器（供动画 / 物理这类必须等步长推进的模块）。 单帧最多追赶的固定步数（`kernel.md` §10）。

```rust
frame_budget_ms(refresh_hz: f64) -> f64
```
✅️完成 · 常用刷新率的帧预算（毫秒）：60Hz → 16.6ms，120Hz → 8.3ms（`kernel.md` §5）。

```rust
struct FrameTime
```
✅️完成 · 帧间隔与累计时间。

```rust
FrameTime::from_refresh_hz(refresh_hz: f64) -> Self
```
✅️完成 · 以刷新率新建（`0` 或负数按 60Hz 处理）。

```rust
FrameTime::from_interval(interval: f64) -> Self
```
✅️完成 · 以秒为单位的帧间隔新建（`0` 或负数按 60Hz 处理）。

```rust
FrameTime::interval(&self) -> f64
```
✅️完成 · 帧间隔（秒）。

```rust
FrameTime::budget_ms(&self) -> f64
```
✅️完成 · 帧预算（毫秒）。

```rust
FrameTime::advance(&mut self, delta: f64) -> f64
```
✅️完成 · 推进一帧，`delta` 是平台垂直同步给的间隔（秒）。  负数按 0 处理（时钟跳变的兜底）；返回本帧实际计入的 delta。

```rust
FrameTime::elapsed(&self) -> f64
```
✅️完成 · 累计时间（秒）。

```rust
FrameTime::last_delta(&self) -> f64
```
✅️完成 · 上一帧的 delta（秒）。

```rust
FrameTime::frames(&self) -> u64
```
✅️完成 · 已推进的帧数。

```rust
FrameTime::reset(&mut self)
```
✅️完成 · 重置（切后台 → 回前台时调，不补算错过的帧）。帧计数保留，累计时间归零摆动基准。

```rust
struct FixedStep
```
✅️完成 · 固定步长累积器。

```rust
FixedStep::new(step: f64) -> Self
```
✅️完成 · 以步长新建（默认最多追赶 [`MAX_CATCH_UP_STEPS`] 步）。

```rust
FixedStep::with_max_steps(mut self, max_steps: u32) -> Self
```
✅️完成 · 改进最多追赶步数。

```rust
FixedStep::step(&self) -> f64
```
✅️完成 · 步长（秒）。

```rust
FixedStep::max_steps(&self) -> u32
```
✅️完成 · 最多追赶步数。

```rust
FixedStep::accumulator(&self) -> f64
```
✅️完成 · 当前累积量（秒）。

```rust
FixedStep::dropped(&self) -> f64
```
✅️完成 · 因超步被丢弃的余量（秒，累计）。

```rust
FixedStep::push(&mut self, delta: f64) -> u32
```
✅️完成 · 推入一帧 delta，返回本帧要跑的固定步数（`0..=max_steps`）。  步数达上限时余量**丢弃**，不滚到下一帧（否则会雪崩）。

```rust
FixedStep::reset(&mut self)
```
✅️完成 · 重置累积器（切前台调；丢弃计数保留作诊断）。

## `l3_geom23_kernel::frame`

文件：`src/04_frame/01_frame.rs` · 共 52 条（✅️完成 52 / ❌️骨架 0；类型 7 / 函数 43 / 常量 1 / 再导出 1）

```rust
pub use geom23_contracts::frame::StageKind as Stage;
```
✅️完成 · 帧阶段 = 契约 `frame::StageKind`（`kernel.md` §6：`Stage` 即契约 `StageKind`）。

```rust
const STAGES: [Stage; 8] = [ Stage::DrainInput, Stage::AnimTick, Stage::FlushSignals, Stage::EffectRerun, Stage::Layout, Stage::Composite, Stage::Render, Stage::Present, ]
```
✅️完成 · 八个阶段，顺序即契约 `StageKind` 的声明顺序（一帧只按这个顺序放行）。

```rust
trait StageExt
```
✅️完成 · 契约 `StageKind` 的内核侧读法（下标 / 名字 / 所在线程 / 下一段）。  契约只给种类，不给下标与线程；这层薄读法留在内核，不改契约类型。

```rust
StageExt::index(self) -> usize
```
✅️完成 · 阶段下标（0..8，与 [`STAGES`] 一致）。

```rust
StageExt::name(self) -> &'static str
```
✅️完成 · 阶段名（统计、日志、错误信息用）。

```rust
StageExt::thread(self) -> ThreadKind
```
✅️完成 · 该阶段主要跑在哪种线程（§5 第三列）。

```rust
StageExt::next(self) -> Option<Stage>
```
✅️完成 · 下一个阶段；`Present` 之后返回 `None`（一帧闭合）。

```rust
plan_of(skip_present: bool) -> StagePlan
```
✅️完成 · 按文档顺序把八段装成契约计划（`skip_present` 供离屏 / 后台帧）。

```rust
struct FrameTick
```
成员：`frame_index`, `delta`, `elapsed`, `budget_ms`, `resumed`
✅️完成 · 一帧的时间快照（由 [`FrameLoop::begin`] 给出）。

```rust
struct FrameLoop
```
✅️完成 · 帧循环：垂直同步等待开关 + 帧号 + 帧时间。

```rust
FrameLoop::new(refresh_hz: f64) -> Self
```
✅️完成 · 以刷新率新建（`0` 或负数按 60Hz）。

```rust
FrameLoop::budget_ms(&self) -> f64
```
✅️完成 · 帧预算（毫秒）。

```rust
FrameLoop::interval(&self) -> f64
```
✅️完成 · 帧间隔（秒）。

```rust
FrameLoop::set_background(&mut self, background: bool)
```
✅️完成 · 打开/关闭「进入后台」。  进后台：§5「停止等待垂直同步」；回前台：置恢复标记，下一帧 [`FrameLoop::begin`] 会重置时钟并给出 `resumed = true`，**不补算错过的帧**。

```rust
FrameLoop::is_background(&self) -> bool
```
✅️完成 · 是否在后台。

```rust
FrameLoop::should_wait_vsync(&self) -> bool
```
✅️完成 · 本帧是否该等垂直同步（后台时不等待，直接按需出帧）。

```rust
FrameLoop::frame_index(&self) -> u64
```
✅️完成 · 已跑过多少帧。

```rust
FrameLoop::begin(&mut self, vsync_delta: f64) -> FrameTick
```
✅️完成 · 开一帧：推进帧号与时间，给出本帧快照。  `vsync_delta` 是平台给的垂直同步间隔（秒）；恢复帧会用它重置基准后按一个 interval 计。

```rust
FrameLoop::over_budget(&self, frame_total_ms: f64) -> bool
```
✅️完成 · 本帧总耗时是否超预算（§5：只记录，不跳过阶段）。

```rust
struct FrameReport
```
成员：`tick`, `plan`, `skipped`, `report`, `summary`, `main_callbacks`, `main_events`, `worker_events`, `render_events`, `main_jobs`, `pumped_jobs`, `error`
✅️完成 · 一帧跑完的报告（宿主验收与性能面板都吃这个）。

```rust
type TicketProbe = Box<dyn Fn() -> Option<SurfaceTicket> + Send + Sync>
```
✅️完成 · 现价探针：`Present` 前取一次当前 Surface 快照（宿主用 `SurfaceTicket::of(&provider.acquire())` 实现）。

```rust
struct StepClock
```
✅️完成 · 定步进时钟：实现契约 `clock::Clock`，但时间由调用方（或固定步长）推，不读系统时钟。  只给「离线跑帧」用（重放验收、无窗口宿主、单测）：每次 [`Clock::frame`] 推进一个固定步长。 真机帧时间仍必须来自平台 `VsyncClock`（§10），本类型不替代它，也不是「收现成 delta」的旁路 ——它照样走契约 `Clock`，delta 从 `frame()` 里出。

```rust
StepClock::new(refresh_hz: f64) -> Self
```
✅️完成 · 按刷新率建：每次 `frame()` 推进 `1/hz` 秒（`hz <= 0` 按 60）。

```rust
StepClock::with_step(step: f64) -> Self
```
✅️完成 · 按固定步长建（秒）。

```rust
StepClock::step(&self) -> f64
```
✅️完成 · 每次推进的步长（秒）。

```rust
struct FrameDriver
```
✅️完成 · 帧驱动器：等垂直同步 → 过八阶段 → 记统计；同时是契约 `StageExecutor` 的实现。  一帧内的固定分工（都对应 `kernel.md` 的明文条款）：  | 阶段 | 驱动器额外做的事 | | --- | --- | | `DrainInput` | 抽干主线程队列（§8）、送达主线程订阅者（§9）、跑主线程类任务（§7） | | `Composite` | 把工作线程类事件**投到工作线程上**送达（§9） | | `Render` | 送达渲染线程订阅者（§9） | | 帧末（`Present` 之后） | 投递后台任务（不等待，§7）、把任务耗时记进 [`Stats`] |  阶段里登记的 [`crate::schedule::Scheduler`] 工作照计划顺序跑，同波并行。 接池（[`FrameDriver::new`]）时上述并行是真的；[`FrameDriver::serial`] 是同一套语义的 串行版（确定性场景、无线程宿主）。

```rust
FrameDriver::new(refresh_hz: f64) -> Self
```
✅️完成 · 按 [`worker_count`] 建池（§8：核心数 − 主线程 − 渲染线程，最少一个）。

```rust
FrameDriver::serial(refresh_hz: f64) -> Self
```
✅️完成 · 不建池，全部就地跑（语义一致，供确定性场景与无线程宿主）。

```rust
FrameDriver::with_pool(refresh_hz: f64, pool: Arc<ThreadPool>) -> Self
```
✅️完成 · 用宿主给的池（`Scheduler` 与 `TaskSystem` 也用同一个池，不重复建线程）。

```rust
FrameDriver::clock(&self) -> &FrameLoop
```
✅️完成 · 帧循环本体（帧号、预算、后台开关）。

```rust
FrameDriver::clock_mut(&mut self) -> &mut FrameLoop
```
✅️完成 · 帧循环本体（可变：切后台、改刷新率）。

```rust
FrameDriver::main_queue(&self) -> &Arc<MainThreadQueue>
```
✅️完成 · 主线程队列（任何线程都能往里投，`DrainInput` 阶段抽干）。

```rust
FrameDriver::pool(&self) -> Option<Arc<ThreadPool>>
```
✅️完成 · 池；宿主需要时拿去建别的东西。

```rust
FrameDriver::scheduler(&self) -> &Scheduler
```
✅️完成 · 帧内调度表（宿主在这里登记工作，见 [`crate::schedule`]）。

```rust
FrameDriver::scheduler_mut(&mut self) -> &mut Scheduler
```
✅️完成 · 帧内调度表（可变：登记工作）。

```rust
FrameDriver::events(&self) -> &EventBus
```
✅️完成 · 事件总线。

```rust
FrameDriver::events_mut(&mut self) -> &mut EventBus
```
✅️完成 · 事件总线（可变：订阅、发布）。

```rust
FrameDriver::jobs(&self) -> &TaskSystem
```
✅️完成 · 后台任务系统。

```rust
FrameDriver::jobs_mut(&mut self) -> &mut TaskSystem
```
✅️完成 · 后台任务系统（可变：提交任务）。

```rust
FrameDriver::mark_dirty(&mut self, bit: u8)
```
✅️完成 · 标一位脏（契约 `DirtySet`，位含义由使用方约定）。

```rust
FrameDriver::dirty(&self) -> DirtySet
```
✅️完成 · 本帧脏集合。

```rust
FrameDriver::take_error(&mut self) -> Option<KernelError>
```
✅️完成 · 取走本帧中断原因（契约 `StageExecutor` 没有 `Result`，错误留在这里给宿主取）。

```rust
FrameDriver::frame_index(&self) -> u64
```
✅️完成 · 已跑帧数。

```rust
FrameDriver::budget_ms(&self) -> f64
```
✅️完成 · 帧预算（毫秒）。

```rust
FrameDriver::interval(&self) -> f64
```
✅️完成 · 帧间隔（秒）。

```rust
FrameDriver::stats(&self) -> &Stats
```
✅️完成 · 累计统计。

```rust
FrameDriver::set_background(&mut self, background: bool)
```
✅️完成 · 进 / 出后台（§5：进后台停止等垂直同步，回前台重置时钟、不补帧）。

```rust
FrameDriver::set_ticket(&mut self, ticket: Option<SurfaceTicket>)
```
✅️完成 · 交本帧的 Surface 快照（宿主在跑帧前从 `SurfaceProvider::acquire()` 派生：`SurfaceTicket::of`）。  §5 `Present` 提交前校验 Surface 代次：快照只有代次与尺寸、可 `Send`，会随 [`crate::schedule::FrameContext`] 发给每个工作体比对；裸指针留渲染线程，内核不碰。 一帧用掉即弃（不跨帧残留）。

```rust
FrameDriver::ticket(&self) -> Option<SurfaceTicket>
```
✅️完成 · 当前待用的快照（还没被某帧花掉）。

```rust
FrameDriver::set_ticket_probe(&mut self, probe: Option<TicketProbe>)
```
✅️完成 · 交「现价探针」：`Present` 前取一次当时的 Surface 快照来比对本帧快照。  宿主实现成一次 `SurfaceTicket::of(&provider.acquire())`（或 `current_generation()` + 当前尺寸）： 代次变了 / 尺寸变了就说明本帧算的结果已经投不出去，内核**不提交**并记 [`KernelError::Backend`]。不设探针时只校验「本帧有快照」。

```rust
FrameDriver::run_frame(&mut self, clock: &mut dyn Clock) -> Result<FrameReport>
```
✅️完成 · 跑一帧（全帧策略）。  帧时间只认平台时钟（契约 `clock::Clock`，§10）：平台把垂直同步时间戳喂进 `frame()`， 内核取它的 `delta`，**不收「宿主自己算好的 delta」**（2026-12-25 裁定：删该旁路）。

```rust
FrameDriver::run_frame_with_policy( &mut self, clock: &mut dyn Clock, policy: &dyn SchedulerPolicy, ) -> Result<FrameReport>
```
✅️完成 · 跑一帧（自定策略）：阶段计划由契约 `SchedulerPolicy` 决定，帧时间仍只认平台时钟。

## `l3_geom23_kernel::schedule`

文件：`src/05_schedule/01_schedule.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 5 / 函数 17 / 常量 0 / 再导出 0）

```rust
type Work = Box<dyn FnMut(&FrameContext) -> Result<()> + Send>
```
✅️完成 · 登记的工作：每帧跑一次，只读本帧快照，返回错误就中断本帧的后续阶段。

```rust
struct FrameContext
```
成员：`tick`, `dirty`, `ticket`
✅️完成 · 帧上下文：本帧时间快照 + 本帧脏集合（契约 `DirtySet`）+ 本帧 Surface 快照（契约 `SurfaceTicket`）。  工作体只拿到这份只读快照，不持有任何锁（§6 最后一条）。  不带 Surface 裸指针：契约 `surface::NativeSurface` 不是 `Send`，带进快照就投不了池； 要跨线程比对代次的用契约 `SurfaceTicket`（2026-12-25 裁定），指针只留渲染线程。

```rust
FrameContext::new(tick: FrameTick) -> Self
```
✅️完成 · 只要时间快照，脏集合为空。

```rust
FrameContext::with_dirty(tick: FrameTick, dirty: DirtySet) -> Self
```
✅️完成 · 带上本帧脏集合。

```rust
FrameContext::with_ticket(mut self, ticket: Option<SurfaceTicket>) -> Self
```
✅️完成 · 再带上本帧 Surface 快照。

```rust
FrameContext::ticket_matches(&self, live: &SurfaceTicket) -> bool
```
✅️完成 · 本帧快照是否仍与「现价」同一代且同尺寸（契约 `SurfaceTicket::matches`）。  没有快照时返回 `false`：没登记 surface 的宿主不该误以为能提交。

```rust
FrameContext::is_dirty(&self, bit: u8) -> bool
```
✅️完成 · 本帧第几位脏（契约 `DirtySet::contains`）。

```rust
struct Scheduler
```
✅️完成 · 帧内调度表：名字全局唯一，依赖按名字解析、且必须同阶段。

```rust
Scheduler::new() -> Self
```
✅️完成 · 串行调度（全部就地在调用线程上跑，语义与并行版一致）。

```rust
Scheduler::parallel() -> Self
```
✅️完成 · 并行调度：同波无依赖的工作投到池上真并行。

```rust
Scheduler::with_pool(pool: Arc<ThreadPool>) -> Self
```
✅️完成 · 用宿主给的池（与 `TaskSystem` / `FrameDriver` 共用，不重复建线程）。

```rust
Scheduler::is_parallel(&self) -> bool
```
✅️完成 · 是否并行。

```rust
Scheduler::register( &mut self, stage: Stage, name: &str, deps: &[&str], work: impl FnMut(&FrameContext) -> Result<()> + Send + 'static, ) -> Result<()>
```
✅️完成 · 登记一件工作（§6：启动时登记，属于哪个阶段、依赖谁）。  依赖必须已经登记在同一个阶段里；重名、未知依赖都当场报错（不静默忽略）。

```rust
Scheduler::len(&self) -> usize
```
✅️完成 · 登记总数。

```rust
Scheduler::is_empty(&self) -> bool
```
✅️完成 · 是否一件工作都没登记。

```rust
Scheduler::names(&self, stage: Stage) -> Vec<String>
```
✅️完成 · 某阶段登记的名字（登记顺序）。

```rust
Scheduler::order(&self, stage: Stage) -> Result<Vec<String>>
```
✅️完成 · 某阶段按依赖排好的顺序（拓扑序，同层保持登记顺序）；有环报错。

```rust
Scheduler::waves(&self, stage: Stage) -> Result<Vec<Vec<String>>>
```
✅️完成 · 按依赖深度分波：同一波内互不依赖，可并行；波与波之间严格先后。

```rust
Scheduler::run_stage(&mut self, stage: Stage, ctx: &FrameContext) -> Result<StageTiming>
```
✅️完成 · 跑一个阶段：逐波投递、每波等齐（§6「阶段结束等本阶段全部工作完成」）。

```rust
Scheduler::run_plan(&mut self, plan: &StagePlan, ctx: &FrameContext) -> Result<TickReport>
```
✅️完成 · 照契约计划跑一帧的各个阶段（[`StagePlan::skip_present`] 生效）。  只执行不决策：计划给几段就跑几段，顺序照计划给。

```rust
struct FullFramePolicy
```
成员：`skip_present`
✅️完成 · 全帧策略：总是跑完契约 `StageKind` 的八段（离线 / 确定性宿主用）。

```rust
struct DirtyDrivenPolicy
```
成员：`skip_present`
✅️完成 · 脏驱动策略：脏集合为空时给空计划（整帧可跳过），有脏就跑八段。

## `l3_geom23_kernel::event`

文件：`src/06_event/01_event.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 3 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum Delivery
```
成员：`SameThread`, `Main`, `Render`, `Worker`
✅️完成 · 事件的送达目标。

```rust
Delivery::resolve(self, source: ThreadKind) -> ThreadKind
```
✅️完成 · 解析成本次发布实际送达的线程：`SameThread` 落回发布方所在线程。

```rust
struct Event
```
成员：`sequence`, `topic`, `source`, `payload`
✅️完成 · 一条已发布、待送达的事件。

```rust
struct EventBus
```
✅️完成 · 主题订阅 + 发布队列。

```rust
EventBus::new() -> Self
```
✅️完成 · 空总线。

```rust
EventBus::subscribe( &mut self, topic: impl Into<String>, delivery: Delivery, handler: impl FnMut(&Event) + Send + 'static, )
```
✅️完成 · 订阅一个主题；`delivery` 是送达线程（默认用 [`Delivery::SameThread`]）。

```rust
EventBus::subscriber_count(&self) -> usize
```
✅️完成 · 订阅数量。

```rust
EventBus::publish( &mut self, source: ThreadKind, topic: impl Into<String>, payload: impl Into<Vec<u8>>, ) -> u64
```
✅️完成 · 发布一条事件：入队并返回序号（不当场回调）。

```rust
EventBus::pending(&self) -> usize
```
✅️完成 · 待送达的事件数。

```rust
EventBus::drain_for(&mut self, target: ThreadKind) -> usize
```
✅️完成 · 把「该送本站线程」的那一份送达，其余留在队列里。  主线程在帧末调 `drain_for(ThreadKind::Main)`，渲染线程调自己的那一份。

```rust
EventBus::drain_same_thread(&mut self) -> usize
```
✅️完成 · 把「送发布方自己线程」的那一份送达（`SameThread` 订阅者的口子），返回送达次数。  跨线程的订阅者不动，事件继续留在队列等目标线程。

```rust
EventBus::drain_frame(&mut self) -> usize
```
✅️完成 · 不限线程，把队列里所有能送的都送掉（测试与 `SameThread` 场景用）。  与 [`EventBus::drain_same_thread`] 的区别：这条连跨线程订阅者也当场送（骨架期没有真线程切换）。

```rust
EventBus::deliver_on_pool(&mut self, target: ThreadKind, pool: &ThreadPool) -> usize
```
✅️完成 · 把「该送 `target` 那一份」投到工作线程上送达，等它送完再返回，返回送达次数。  工作线程类（[`ThreadKind::Worker`]）订阅者走这条：回调**真的在工作线程上跑**， 且为了满足 §9「处理顺序与发布顺序一致」，这一份用**一条**池任务按序送完（不拆并行）。

## `l3_geom23_kernel::stats`

文件：`src/07_stats/01_stats.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 6 / 函数 24 / 常量 0 / 再导出 0）

```rust
struct StageStat
```
成员：`samples`, `total_ms`, `max_ms`
✅️完成 · 单阶段累计量。

```rust
StageStat::avg_ms(&self) -> f64
```
✅️完成 · 平均耗时（毫秒），没样本时 0。

```rust
struct TaskStat
```
成员：`name`, `samples`, `total_ms`, `max_ms`
✅️完成 · 单任务累计量（按名字聚合）。

```rust
TaskStat::avg_ms(&self) -> f64
```
✅️完成 · 平均耗时（毫秒）。

```rust
struct FrameSummary
```
成员：`frame_index`, `timings`, `stage_avg_ms`, `total_ms`, `budget_ms`, `over_budget`
✅️完成 · 一帧的汇总（性能面板吃这个）。

```rust
struct Stats
```
✅️完成 · 各阶段、各任务的耗时统计。

```rust
Stats::new(budget_ms: f64) -> Self
```
✅️完成 · 以帧预算（毫秒）新建。

```rust
Stats::budget_ms(&self) -> f64
```
✅️完成 · 帧预算（毫秒）。

```rust
Stats::set_budget_ms(&mut self, budget_ms: f64)
```
✅️完成 · 换预算（窗口改刷新率时调）。

```rust
Stats::record_stage(&mut self, timing: &StageTiming)
```
✅️完成 · 记一次阶段耗时（契约 `StageTiming` 直接喂进来）。

```rust
Stats::record_stages(&mut self, timings: &[StageTiming])
```
✅️完成 · 记一批阶段耗时（[`crate::schedule::Scheduler::run_plan`] 的回执直接喂进来）。

```rust
Stats::record_task(&mut self, name: &str, elapsed_ms: f64)
```
✅️完成 · 记一次任务耗时（任务名聚合）。

```rust
Stats::end_frame( &mut self, frame_index: u64, total_ms: f64, timings: &[StageTiming], ) -> FrameSummary
```
✅️完成 · 收一帧：给帧号、总耗时与本帧各阶段耗时，返回本帧汇总（超预算只记账，不影响后续阶段）。

```rust
Stats::stage(&self, stage: Stage) -> StageStat
```
✅️完成 · 某阶段的累计量。

```rust
Stats::task(&self, name: &str) -> Option<&TaskStat>
```
✅️完成 · 某任务的累计量。

```rust
Stats::tasks_by_cost(&self) -> Vec<&TaskStat>
```
✅️完成 · 所有任务累计量（按累计耗时降序，性能面板取前几名）。

```rust
Stats::frames(&self) -> u64
```
✅️完成 · 统计过的帧数。

```rust
Stats::over_budget_frames(&self) -> u64
```
✅️完成 · 超预算的帧数。

```rust
Stats::last_total_ms(&self) -> f64
```
✅️完成 · 上一帧总耗时（毫秒）。

```rust
Stats::stages_total_avg_ms(&self) -> f64
```
✅️完成 · 全阶段累计均值合计（毫秒）。

```rust
struct Dist
```
成员：`count`, `avg`, `p50`, `p95`, `p99`, `max`
✅️完成 · 一组耗时样本的分位与极值（最近秩分位：升序后取 `(n − 1)·q` 下标）。  性能面板常用档：均值、P50、P95、P99、最大；全仓只算这一份（产品侧不再自留分位公式）。

```rust
Dist::from_samples(samples: &[f64]) -> Option<Self>
```
✅️完成 · 从样本切片算分位；空切片返回 `None`。

```rust
struct Window
```
✅️完成 · 固定容量滑窗：只留最近 `capacity` 个样本（超了丢最旧），分位按当前窗口算。  帧时间 / 渲染耗时 / 交互响应 / 分场景耗时等指标各持一扇；`push` 是 O(1) 摊还（满了整体左移一位）。

```rust
Window::new(capacity: usize) -> Self
```
✅️完成 · 新滑窗：容量至少 1。

```rust
Window::push(&mut self, value: f64)
```
✅️完成 · 压入一个样本（超容量丢最旧）。

```rust
Window::samples(&self) -> &[f64]
```
✅️完成 · 当前窗口内的样本（最旧 → 最新）。

```rust
Window::len(&self) -> usize
```
✅️完成 · 窗口内样本数。

```rust
Window::is_empty(&self) -> bool
```
✅️完成 · 窗口是否为空。

```rust
Window::capacity(&self) -> usize
```
✅️完成 · 窗口容量。

```rust
Window::dist(&self) -> Option<Dist>
```
✅️完成 · 当前窗口的分位（空窗给 `None`）。

## `l3_geom23_kernel::ledger`

文件：`src/07_stats/02_ledger.rs` · 共 36 条（✅️完成 36 / ❌️骨架 0；类型 5 / 函数 28 / 常量 3 / 再导出 0）

```rust
const WINDOW: usize = 600
```
✅️完成 · 滑窗长度（帧）：`600` 帧 ≈ 60 fps 下 10 秒。

```rust
const DEFAULT_BUDGET_MS: f32 = 16.7
```
✅️完成 · 默认预算（ms）：60 fps 一帧 16.7 ms。

```rust
enum Scene
```
成员：`Startup`, `Idle`, `Drag`, `Scale`, `Scroll`
✅️完成 · 当前帧所属场景（分场景统计帧时间的口径）。

```rust
const ALL: [Self; 5] = [ Self::Startup, Self::Idle, Self::Drag, Self::Scale, Self::Scroll, ]
```
✅️完成 · 全部场景（固定顺序：启动 → 空闲 → 拖拽 → 缩放 → 滚动）。

```rust
Scene::name(self) -> &'static str
```
✅️完成 · 展示名（分场景行的标签用它）。

```rust
Scene::index(self) -> usize
```
✅️完成 · 在 [`Scene::ALL`] 中的下标。

```rust
struct FrameSample
```
成员：`scene`, `frame_ms`, `render_ms`, `interaction_ms`, `alloc_bytes`
✅️完成 · 一帧的性能样本（由调用方每帧末提交一次）。

```rust
struct SystemReading
```
成员：`cpu_time_ns`, `resident_bytes`, `wall_ns`
✅️完成 · 提交样本时随帧采集的系统读数（平台相关的部分由调用方采集）。

```rust
struct StepRow
```
成员：`name`, `ms`, `ok`
✅️完成 · 渲染步骤的一行（面板「渲染步骤（最近渲染帧）」用）。

```rust
struct Ledger
```
✅️完成 · 性能账本：滑窗账本 + 实时读数，一扇面板一份。

```rust
Ledger::new() -> Self
```
✅️完成 · 新账本：预算取 [`DEFAULT_BUDGET_MS`]。

```rust
Ledger::with_budget_ms(budget_ms: f32) -> Self
```
✅️完成 · 新账本：自定义首帧预算（ms）。

```rust
Ledger::mark_startup(&mut self, elapsed_ms: f32)
```
✅️完成 · 记下「首帧已出图」的墙钟毫秒（从调用方建账本时刻算起；只认第一次调用）。

```rust
Ledger::startup_ms(&self) -> Option<f32>
```
✅️完成 · 启动到首帧（ms）；还没画过首帧给 `None`。

```rust
Ledger::budget_ms(&self) -> f32
```
✅️完成 · 首帧预算（ms）。

```rust
Ledger::submit(&mut self, sample: FrameSample, reading: SystemReading)
```
✅️完成 · 报一帧样本：首帧（`frame_ms <= 0`）只计帧数（作为场景样本进分场景窗口），不计掉帧； 其余进滑窗（超 [`WINDOW`] 丢最旧）。同时按 [`SystemReading`] 采一次 CPU / 内存读数。

```rust
Ledger::set_steps(&mut self, steps: Vec<StepRow>)
```
✅️完成 · 记下最近一帧的渲染步骤（面板「渲染步骤（最近渲染帧）」用）。

```rust
Ledger::steps(&self) -> &[StepRow]
```
✅️完成 · 最近一帧的渲染步骤。

```rust
Ledger::set_chain_line(&mut self, line: impl Into<String>)
```
✅️完成 · 记下执行链那一行（如 `"CPU 软件合成 ｜ geom23_studio"`）。

```rust
Ledger::chain_line(&self) -> Option<&str>
```
✅️完成 · 执行链那一行；没设过给 `None`。

```rust
Ledger::set_gpu(&mut self, utilization_pct: Option<f32>, vram_bytes: Option<u64>)
```
✅️完成 · 报 GPU 读数（利用率 %、显存字节）；当前链路没有 GPU 就给 `(None, None)`。

```rust
Ledger::gpu_pct(&self) -> Option<f32>
```
✅️完成 · GPU 利用率（%）。

```rust
Ledger::vram_bytes(&self) -> Option<u64>
```
✅️完成 · 显存占用（字节）。

```rust
Ledger::cpu_pct(&self) -> Option<f32>
```
✅️完成 · 进程 CPU 占用（%，单核满载 = 100%）；取不到给 `None`。

```rust
Ledger::rss_bytes(&self) -> Option<u64>
```
✅️完成 · 进程常驻内存（字节）；取不到给 `None`。

```rust
Ledger::frame_dist(&self) -> Option<Dist>
```
✅️完成 · 帧时间分位（最近 [`WINDOW`] 帧，不含首帧）。

```rust
Ledger::render_dist(&self) -> Option<Dist>
```
✅️完成 · 渲染耗时分位（最近 [`WINDOW`] 帧）。

```rust
Ledger::interaction_dist(&self) -> Option<Dist>
```
✅️完成 · 交互响应分位（最近 [`WINDOW`] 次交互）。

```rust
Ledger::scene_dist(&self, scene: Scene) -> Option<Dist>
```
✅️完成 · 某场景的帧时间分位（该场景还没样本给 `None`）。

```rust
Ledger::frame_samples(&self) -> usize
```
✅️完成 · 帧时间样本数（最近 [`WINDOW`] 帧窗口内的个数）。

```rust
Ledger::drops(&self) -> usize
```
✅️完成 · 掉帧数（首帧之后，`frame_ms > budget_ms`）。

```rust
Ledger::hitches(&self) -> usize
```
✅️完成 · 卡顿数（首帧之后，`frame_ms >= 2 × budget_ms`）。

```rust
Ledger::frames(&self) -> usize
```
✅️完成 · 首帧之后的帧数。

```rust
Ledger::fps(&self) -> Option<f32>
```
✅️完成 · FPS：首帧起每帧 `(t − t_prev)` 的均值取倒数（还没帧给 `None`）。

```rust
Ledger::last_alloc_bytes(&self) -> u64
```
✅️完成 · 最近一帧为出图新分配的字节数。

```rust
Ledger::avg_alloc_bytes(&self) -> u64
```
✅️完成 · 分配字节数窗口均值（没有样本给 0）。

