//! `geom23_kernel`：内核层（`01_geom23/l3_geom23_kernel`，设计见 `l3_geom23_kernel/kernel.md`）。
//!
//! # 定位（`kernel.md` §1）
//!
//! 「负责帧循环、任务调度、事件分发和帧内时序，把各模块的工作按帧组织起来。
//! 一句话：只回答『这一帧做什么、先后顺序是什么、哪些可以并行』，不做界面、不做渲染算法、不做业务。」
//!
//! # 模块划分（`kernel.md` §4，一格不多一格不少）
//!
//! | 模块 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `frame` | 等待垂直同步，驱动一帧的各个阶段 | [`frame`] |
//! | `schedule` | 各模块登记「本阶段要做的 work」，按依赖排出执行顺序 | [`schedule`] |
//! | `job` | 不占帧的后台任务，支持依赖、取消、进度回调（计算投工作线程、读取投读取线程、主线程类就地跑） | [`job`] |
//! | `thread` | 线程的创建与回收、向主线程投递、独立读取线程 | [`thread`] |
//! | `event` | 消息的订阅、发布，保证在指定的线程上送达 | [`event`] |
//! | `time` | 帧间隔、累计时间、固定步长的累积器 | [`time`] |
//! | `stats` | 各阶段、各任务的耗时统计 | [`stats`] |
//!
//! `src` 按「`NN_` 序号 + 域」建文件夹（序号即 `kernel.md` §16 的落地顺序），
//! 文件夹内按 `NN_` 拆文件；`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l1_geom23_anim`、`l2_geom23_scene2d` 一致）。`00_base` 只放 crate 内部错误，不对外。
//!
//! # 命名（2026-12-25 定：名字不撞契约）
//!
//! 模块叫 `job`（§4 的模块格不改），里面的类型一律 `Task*`：
//! [`job::Task`] / [`job::TaskKind`] / [`job::TaskState`] / [`job::TaskHandle`] / [`job::TaskContext`] /
//! [`job::TaskSystem`] / [`stats::TaskStat`]，错误变体是 `TaskCancelled` / `TaskFailed`。
//! **`Job` 这个名字只留给契约 `geom23_contracts::job::Job`**（可 `split` 的并行工作体）：
//! 闭包任务走 [`job::TaskSystem::submit`]，契约任务走 [`job::TaskSystem::submit_contract`]
//! （内核按 `split` 切片在池上并行，取消令牌与进度都接通）。
//!
//! # 帧循环（`kernel.md` §5，2026-12-25 裁定后）
//!
//! 阶段名、顺序、类型**一律以契约 `frame::StageKind` 为唯一口径**（八段，内核不另立五段名）：
//!
//! ```text
//! DrainInput → AnimTick → FlushSignals → EffectRerun → Layout → Composite → Render → Present
//!   主线程      主线程       主线程         主线程       工作线程  工作线程   渲染线程  渲染线程
//! ```
//!
//! - 阶段与耗时形状直接复用契约类型：[`frame::Stage`]（= `StageKind`）、`StagePlan`、
//!   `StageTiming`、`TickReport`、[`schedule::FrameContext::dirty`]（= `DirtySet`）；
//! - 「跑哪几段」是决策，归契约 `SchedulerPolicy`；内核只执行，[`frame::FrameDriver`] 即
//!   契约 `StageExecutor` 的实现。现成策略：[`schedule::FullFramePolicy`]（全跑）、
//!   [`schedule::DirtyDrivenPolicy`]（脏集合为空则整帧跳过）；
//! - 一帧内时序确定：同一份输入必然得到同一帧的更新结果；
//! - 帧预算按刷新率算（60Hz 16.6ms / 120Hz 8.3ms），超出由 [`stats`] 记录、**不跳过阶段**；
//! - 进后台停止等待垂直同步（[`frame::FrameLoop::should_wait_vsync`]），回前台重置时钟、不补算错过的帧。
//!
//! # 落地状态（`kernel.md` §16）
//!
//! | 期 | 内容 | 状态 |
//! | --- | --- | --- |
//! | 一 | `thread` + `job`：线程池与后台任务 | 已落地（计算/读取真并行、三类并行度上限、句柄可等待） |
//! | 二 | `time` + `frame`：帧循环 | 已落地（契约八段 + [`frame::FrameDriver`] 驱动一帧，即契约 `StageExecutor`） |
//! | 三 | `schedule`：帧内调度 | 已落地（同阶段无依赖并行、有依赖按波推进、阶段末 join、照契约 `StagePlan` 跑） |
//! | 四 | `event` + `stats` | 已落地（主线程/渲染线程就地送达、工作线程类投池送达，耗时进统计） |
//! | 五 | 与 ui / scene2d / scene3d / render 对接、性能验收 | 未开始（需上层 crate 先登记工作；不属本 crate） |
//!
//! # 依赖（`kernel.md` §11）
//!
//! - L0：契约 `geom23_contracts`（`frame` 的 `StageKind` / `StagePlan` / `StageTiming` /
//!   `TickReport` / `DirtySet` / `SchedulerPolicy` / `StageExecutor`，`clock::Clock`，错误折算）；
//! - L1：`geom23_platform`（垂直同步、线程、时间；`clock::Clock` / `fs::FileSystem` 的实现就在
//!   `geom23_platform::clock` / `geom23_platform::fs`）；
//! - 不依赖 `geom23_num`（未建包，2026-12-25 裁定）；也不依赖任何上层 crate。
//!
//! 现状：**帧时间只认契约 `clock::Clock`**（§10，2026-12-25 裁定：删掉「收现成 delta」旁路）——
//! 宿主把平台时钟（`geom23_platform::clock`，垂直同步时间戳由平台喂进 `frame()`）交进
//! [`frame::FrameDriver::run_frame`]，内核从 `frame()` 的快照取 `delta`；
//! 无窗口宿主与单测用 [`frame::StepClock`]（同样是 `Clock`，定步长推进）。
//! 线程用 `std::thread` 自建（§4 的 `thread` 模块本身就是「线程的创建与回收」），
//! 平台那套「契约 `Job` + 进度」执行器（`geom23_platform::job_core::ThreadPool`）**现在也接进来了**：
//! [`job::TaskSystem::submit_contract`] 收契约 `job::Job`，按 `split` 切片在自己的池上并行，
//! 取消令牌与进度语义都与契约同源；池本体仍是内核自己的
//! （2026-12-25 裁定要改成直接依赖 `geom23_platform` 的池，待 platform 先补
//! `submit_and_wait` / `with_threads`，见协作看板）。
//!
//! # 交接提醒（写代码前请先看）
//!
//! 1. **跨线程的前提是宿主在对应线程上驱动**：[`frame::FrameDriver::run_frame`] 本身跑在
//!    调用它的线程上；主线程类事件与主线程任务要求驱动方就是主线程（桌面端即如此）。
//!    若帧循环改到渲染线程驱动，主线程那一份要经 [`thread::MainThreadQueue`] 交接，
//!    两边都得泵，属第五期与平台线程模型一起定的事。
//! 2. **帧时间只认平台时钟**：契约 `clock::Clock` 是唯一来源（§10），平台 `VsyncClock` 落地后
//!    宿主直接把它交进 [`frame::FrameDriver::run_frame`]；不再有「宿主自己算 delta 传进来」的入口。
//!    现用 [`frame::StepClock`] 离线跑（定步长，仍是 `Clock`）。
//! 3. **Surface 凭据走可 `Send` 的快照，不走裸指针**：宿主每帧把
//!    `SurfaceTicket::of(&provider.acquire())` 经 [`frame::FrameDriver::set_ticket`] 交进来，
//!    它（只有代次 + 尺寸）随 [`schedule::FrameContext`] 发给每个工作体比对；`Present` 前内核再用
//!    [`frame::FrameDriver::set_ticket_probe`] 给的现价复核代次与尺寸，不符就**不提交**并记
//!    [`error::KernelError::Backend`]。契约 `surface::NativeSurface` 是裸指针、不是 `Send`，
//!    只留渲染线程，内核不经 `FrameCtx::lease` 转发（该字段留空）。
//! 4. **上游要登记工作**：`ui` / `scene2d` / `scene3d` / `render` 各自在
//!    [`schedule::Scheduler::register`] 里按契约 `StageKind` 登记自己的阶段工作，内核不认识具体模块。
//! 5. **`geom23_platform` 的 `fs` 用于读取任务**：内核只执行读取、不缓存（§12，2026-12-25 裁定）；
//!    缓存归资源侧（契约 `asset::AssetStore`）。
//! 6. **契约任务没有错误通道**：[`job::TaskSystem::submit_contract`] 只负责切片、并行、取消与进度；
//!    契约 `job::Job::run` 不返回错误，片里失败请任务自己
//!    [`event::EventBus::publish`] 一条事件上报，别指望句柄里冒出 `Failed(String)`
//!    （要错误就地取，用 [`job::TaskSystem::submit`] 的闭包任务）。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_thread/01_thread.rs"]
pub mod thread;

#[path = "02_job/01_job.rs"]
pub mod job;

#[path = "03_time/01_time.rs"]
pub mod time;

#[path = "04_frame/01_frame.rs"]
pub mod frame;

#[path = "05_schedule/01_schedule.rs"]
pub mod schedule;

#[path = "06_event/01_event.rs"]
pub mod event;

#[path = "07_stats/01_stats.rs"]
pub mod stats;
#[path = "07_stats/02_ledger.rs"]
pub mod ledger;

/// 常用类型的门面。
pub mod prelude {
    pub use crate::error::{KernelError, KernelResult};
    pub use crate::event::{Delivery, Event, EventBus};
    pub use crate::frame::{
        plan_of, FrameDriver, FrameLoop, FrameReport, FrameTick, Stage, StageExt, StepClock, STAGES,
    };
    pub use crate::job::{Task, TaskHandle, TaskKind, TaskState, TaskSystem};
    pub use crate::schedule::{DirtyDrivenPolicy, FrameContext, FullFramePolicy, Scheduler};
    pub use crate::stats::{FrameSummary, Stats};
    pub use crate::thread::{worker_count, Completion, MainThreadQueue, ThreadKind, ThreadPool};
    pub use crate::time::{frame_budget_ms, FixedStep, FrameTime, MAX_CATCH_UP_STEPS};
}
