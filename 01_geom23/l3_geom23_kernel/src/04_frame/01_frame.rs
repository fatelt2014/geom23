//! 帧循环与帧阶段（`kernel.md` §4 `frame`、§5 帧循环 / §16 第二期）。
//!
//! 文档口径（§5）：一帧按固定顺序分为八个阶段，**阶段名与顺序以契约 `frame::StageKind` 为唯一口径**
//! （2026-12-25 裁定：以契约为准，内核不再另立五段名）：
//!
//! | 阶段（契约 `StageKind`） | 内容 | 所在线程 |
//! | --- | --- | --- |
//! | `DrainInput` | 取出平台积压的输入事件，交给 ui、editor（tick 内 barrier） | 主线程 |
//! | `AnimTick` | 推进动画时间 | 主线程 |
//! | `FlushSignals` | 应用跨线程信号写入 | 主线程 |
//! | `EffectRerun` | 请求了新数据后重跑对应工作 | 主线程发起，重活拆给工作线程 |
//! | `Layout` | UI 布局；scene2d / scene3d 整理渲染数据 | 工作线程 |
//! | `Composite` | ui 生成绘制列表，按图层树合成 | 工作线程 |
//! | `Render` | 把本帧数据交给 render | 主线程或渲染线程 |
//! | `Present` | 显示编码与提交（提交前校验 Surface 代次） | 渲染线程 |
//!
//! 三条硬规则：
//! 1. 一帧内时序确定：同一份输入必然得到同一帧的更新结果 → 只按 [`STAGES`] 的固定顺序放行；
//! 2. 帧预算按刷新率算（60Hz 16.6ms / 120Hz 8.3ms），**超出只记录、不跳过阶段**（记账在 [`crate::stats`]）；
//! 3. 应用进入后台时**停止等待垂直同步**，恢复时重置时钟、**不补算错过的帧**。
//!
//! 本模块管三件事：阶段口径（[`Stage`] / [`StageExt`] / [`STAGES`]）、帧时间（[`FrameLoop`]）、
//! **把一帧真正跑完的驱动器**（[`FrameDriver`]，同时是契约 `StageExecutor` 的实现）。
//! 阶段里具体干什么由 [`crate::schedule`] 登记的工作决定。

use std::sync::Arc;
use std::time::Instant;

use geom23_contracts::clock::{Clock, FrameClock, TimeScale, WakeSource};
use geom23_contracts::frame::{
    DirtySet, FrameCtx, SchedulerPolicy, StageDescriptor, StageKind, StagePlan, TickReport,
};
use geom23_contracts::surface::SurfaceTicket;

use crate::error::{KernelError, Result};
use crate::event::EventBus;
use crate::job::{TaskKind, TaskSystem};
use crate::schedule::{FrameContext, FullFramePolicy, Scheduler};
use crate::stats::{FrameSummary, Stats};
use crate::thread::{worker_count, MainThreadQueue, ThreadKind, ThreadPool};
use crate::time::FrameTime;

/// 帧阶段 = 契约 `frame::StageKind`（`kernel.md` §6：`Stage` 即契约 `StageKind`）。
pub use geom23_contracts::frame::StageKind as Stage;

/// 八个阶段，顺序即契约 `StageKind` 的声明顺序（一帧只按这个顺序放行）。
pub const STAGES: [Stage; 8] = [
    Stage::DrainInput,
    Stage::AnimTick,
    Stage::FlushSignals,
    Stage::EffectRerun,
    Stage::Layout,
    Stage::Composite,
    Stage::Render,
    Stage::Present,
];

/// 契约 `StageKind` 的内核侧读法（下标 / 名字 / 所在线程 / 下一段）。
///
/// 契约只给种类，不给下标与线程；这层薄读法留在内核，不改契约类型。
pub trait StageExt {
    /// 阶段下标（0..8，与 [`STAGES`] 一致）。
    fn index(self) -> usize;

    /// 阶段名（统计、日志、错误信息用）。
    fn name(self) -> &'static str;

    /// 该阶段主要跑在哪种线程（§5 第三列）。
    fn thread(self) -> ThreadKind;

    /// 下一个阶段；`Present` 之后返回 `None`（一帧闭合）。
    fn next(self) -> Option<Stage>;
}

impl StageExt for Stage {
    fn index(self) -> usize {
        match self {
            Self::DrainInput => 0,
            Self::AnimTick => 1,
            Self::FlushSignals => 2,
            Self::EffectRerun => 3,
            Self::Layout => 4,
            Self::Composite => 5,
            Self::Render => 6,
            Self::Present => 7,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::DrainInput => "drain_input",
            Self::AnimTick => "anim_tick",
            Self::FlushSignals => "flush_signals",
            Self::EffectRerun => "effect_rerun",
            Self::Layout => "layout",
            Self::Composite => "composite",
            Self::Render => "render",
            Self::Present => "present",
        }
    }

    fn thread(self) -> ThreadKind {
        match self {
            Self::DrainInput | Self::AnimTick | Self::FlushSignals | Self::EffectRerun => {
                ThreadKind::Main
            }
            Self::Layout | Self::Composite => ThreadKind::Worker,
            Self::Render | Self::Present => ThreadKind::Render,
        }
    }

    fn next(self) -> Option<Stage> {
        STAGES.get(self.index() + 1).copied()
    }
}

/// 按文档顺序把八段装成契约计划（`skip_present` 供离屏 / 后台帧）。
pub fn plan_of(skip_present: bool) -> StagePlan {
    StagePlan {
        stages: STAGES
            .iter()
            .map(|kind| StageDescriptor { kind: *kind })
            .collect(),
        skip_present,
    }
}

/// 一帧的时间快照（由 [`FrameLoop::begin`] 给出）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTick {
    /// 帧号，从 1 开始单调递增。
    pub frame_index: u64,
    /// 本帧 delta，秒（平台垂直同步时间戳给）。
    pub delta: f64,
    /// 累计时间，秒。
    pub elapsed: f64,
    /// 帧预算，毫秒。
    pub budget_ms: f64,
    /// 本帧是否刚从后台恢复（恢复帧不补算错过的帧）。
    pub resumed: bool,
}

/// 帧循环：垂直同步等待开关 + 帧号 + 帧时间。
pub struct FrameLoop {
    time: FrameTime,
    frame_index: u64,
    background: bool,
    resume_pending: bool,
}

impl FrameLoop {
    /// 以刷新率新建（`0` 或负数按 60Hz）。
    pub fn new(refresh_hz: f64) -> Self {
        Self {
            time: FrameTime::from_refresh_hz(refresh_hz),
            frame_index: 0,
            background: false,
            resume_pending: false,
        }
    }

    /// 帧预算（毫秒）。
    pub fn budget_ms(&self) -> f64 {
        self.time.budget_ms()
    }

    /// 帧间隔（秒）。
    pub fn interval(&self) -> f64 {
        self.time.interval()
    }

    /// 打开/关闭「进入后台」。
    ///
    /// 进后台：§5「停止等待垂直同步」；回前台：置恢复标记，下一帧 [`FrameLoop::begin`]
    /// 会重置时钟并给出 `resumed = true`，**不补算错过的帧**。
    pub fn set_background(&mut self, background: bool) {
        if self.background == background {
            return;
        }
        self.background = background;
        if !background {
            self.resume_pending = true;
        }
    }

    /// 是否在后台。
    pub fn is_background(&self) -> bool {
        self.background
    }

    /// 本帧是否该等垂直同步（后台时不等待，直接按需出帧）。
    pub fn should_wait_vsync(&self) -> bool {
        !self.background
    }

    /// 已跑过多少帧。
    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// 开一帧：推进帧号与时间，给出本帧快照。
    ///
    /// `vsync_delta` 是平台给的垂直同步间隔（秒）；恢复帧会用它重置基准后按一个 interval 计。
    pub fn begin(&mut self, vsync_delta: f64) -> FrameTick {
        let resumed = self.resume_pending;
        if resumed {
            // 回前台：重置时钟，不补算错过的帧（只按一个正常间隔起算）
            self.time.reset();
            let interval = self.time.interval();
            self.time.advance(interval);
            self.resume_pending = false;
        } else {
            self.time.advance(vsync_delta);
        }
        self.frame_index += 1;
        FrameTick {
            frame_index: self.frame_index,
            delta: self.time.last_delta(),
            elapsed: self.time.elapsed(),
            budget_ms: self.time.budget_ms(),
            resumed,
        }
    }

    /// 本帧总耗时是否超预算（§5：只记录，不跳过阶段）。
    pub fn over_budget(&self, frame_total_ms: f64) -> bool {
        frame_total_ms > self.time.budget_ms()
    }
}

/// 一帧跑完的报告（宿主验收与性能面板都吃这个）。
#[derive(Clone, Debug, PartialEq)]
pub struct FrameReport {
    /// 本帧时间快照。
    pub tick: FrameTick,
    /// 本帧照着跑的计划（契约 `StagePlan`）。
    pub plan: StagePlan,
    /// 本帧是否因空计划被整帧跳过。
    pub skipped: bool,
    /// 契约回执：各阶段耗时（按执行顺序）。
    pub report: TickReport,
    /// 统计汇总（逐阶段均值、本帧总耗时、是否超预算）。
    pub summary: FrameSummary,
    /// `DrainInput` 抽干的主线程回调数（§8：下一帧输入阶段执行）。
    pub main_callbacks: usize,
    /// 主线程订阅者当场收到的事件数（§9）。
    pub main_events: usize,
    /// 投到工作线程上送达的事件数（§9：指定送达线程）。
    pub worker_events: usize,
    /// 渲染线程订阅者收到的事件数。
    pub render_events: usize,
    /// `DrainInput` 就地跑掉的主线程任务数（§7：主线程任务在输入阶段执行）。
    pub main_jobs: usize,
    /// 帧末投出去的后台任务数（§7：不占帧，只投不等）。
    pub pumped_jobs: usize,
    /// 本帧中断原因（有值时后续阶段没跑）。
    pub error: Option<String>,
}

/// 现价探针：`Present` 前取一次当前 Surface 快照（宿主用 `SurfaceTicket::of(&provider.acquire())` 实现）。
pub type TicketProbe = Box<dyn Fn() -> Option<SurfaceTicket> + Send + Sync>;

/// 定步进时钟：实现契约 `clock::Clock`，但时间由调用方（或固定步长）推，不读系统时钟。
///
/// 只给「离线跑帧」用（重放验收、无窗口宿主、单测）：每次 [`Clock::frame`] 推进一个固定步长。
/// 真机帧时间仍必须来自平台 `VsyncClock`（§10），本类型不替代它，也不是「收现成 delta」的旁路
/// ——它照样走契约 `Clock`，delta 从 `frame()` 里出。
#[derive(Clone, Debug)]
pub struct StepClock {
    epoch: f64,
    now: f64,
    frame_index: u64,
    step: f64,
    scale: TimeScale,
    interval: f64,
}

impl StepClock {
    /// 按刷新率建：每次 `frame()` 推进 `1/hz` 秒（`hz <= 0` 按 60）。
    pub fn new(refresh_hz: f64) -> Self {
        let hz = if refresh_hz > 0.0 { refresh_hz } else { 60.0 };
        Self::with_step(1.0 / hz)
    }

    /// 按固定步长建（秒）。
    pub fn with_step(step: f64) -> Self {
        let step = if step.is_finite() && step > 0.0 {
            step
        } else {
            1.0 / 60.0
        };
        Self {
            epoch: 0.0,
            now: 0.0,
            frame_index: 0,
            step,
            scale: TimeScale::Normal,
            interval: step,
        }
    }

    /// 每次推进的步长（秒）。
    pub fn step(&self) -> f64 {
        self.step
    }
}

impl Clock for StepClock {
    fn epoch(&self) -> f64 {
        self.epoch
    }

    fn now(&self) -> f64 {
        self.now
    }

    fn frame(&mut self) -> FrameClock {
        self.frame_index = self.frame_index.saturating_add(1);
        self.now += self.step;
        let delta = match self.scale {
            TimeScale::Paused => 0.0,
            TimeScale::Normal => self.step,
            TimeScale::Scaled(scale) if scale > 0.0 => self.step * scale,
            TimeScale::Scaled(_) => 0.0,
        };
        FrameClock {
            now: self.now,
            delta,
            frame_index: self.frame_index,
        }
    }

    fn set_scale(&mut self, scale: TimeScale) {
        self.scale = scale;
    }

    fn scale(&self) -> TimeScale {
        self.scale
    }

    fn wake(&mut self, _source: WakeSource) {
        // 离线时钟不排队唤醒：每帧都按调用方节奏来
    }

    fn set_frame_interval(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds > 0.0 {
            self.interval = seconds;
        }
    }
}

/// 帧驱动器：等垂直同步 → 过八阶段 → 记统计；同时是契约 `StageExecutor` 的实现。
///
/// 一帧内的固定分工（都对应 `kernel.md` 的明文条款）：
///
/// | 阶段 | 驱动器额外做的事 |
/// | --- | --- |
/// | `DrainInput` | 抽干主线程队列（§8）、送达主线程订阅者（§9）、跑主线程类任务（§7） |
/// | `Composite` | 把工作线程类事件**投到工作线程上**送达（§9） |
/// | `Render` | 送达渲染线程订阅者（§9） |
/// | 帧末（`Present` 之后） | 投递后台任务（不等待，§7）、把任务耗时记进 [`Stats`] |
///
/// 阶段里登记的 [`crate::schedule::Scheduler`] 工作照计划顺序跑，同波并行。
/// 接池（[`FrameDriver::new`]）时上述并行是真的；[`FrameDriver::serial`] 是同一套语义的
/// 串行版（确定性场景、无线程宿主）。
pub struct FrameDriver {
    clock: FrameLoop,
    stats: Stats,
    main_queue: Arc<MainThreadQueue>,
    pool: Option<Arc<ThreadPool>>,
    scheduler: Scheduler,
    bus: EventBus,
    jobs: TaskSystem,
    dirty: DirtySet,
    ticket: Option<SurfaceTicket>,
    ticket_probe: Option<TicketProbe>,
    last_error: Option<KernelError>,
}

impl FrameDriver {
    /// 按 [`worker_count`] 建池（§8：核心数 − 主线程 − 渲染线程，最少一个）。
    pub fn new(refresh_hz: f64) -> Self {
        Self::with_pool(refresh_hz, Arc::new(ThreadPool::new(worker_count().max(1))))
    }

    /// 不建池，全部就地跑（语义一致，供确定性场景与无线程宿主）。
    pub fn serial(refresh_hz: f64) -> Self {
        Self::build(refresh_hz, None)
    }

    /// 用宿主给的池（`Scheduler` 与 `TaskSystem` 也用同一个池，不重复建线程）。
    pub fn with_pool(refresh_hz: f64, pool: Arc<ThreadPool>) -> Self {
        Self::build(refresh_hz, Some(pool))
    }

    fn build(refresh_hz: f64, pool: Option<Arc<ThreadPool>>) -> Self {
        let clock = FrameLoop::new(refresh_hz);
        let stats = Stats::new(clock.budget_ms());
        let scheduler = match pool.as_ref() {
            Some(pool) => Scheduler::with_pool(Arc::clone(pool)),
            None => Scheduler::new(),
        };
        let jobs = match pool.as_ref() {
            Some(pool) => TaskSystem::with_pool(Arc::clone(pool)),
            None => TaskSystem::new(),
        };
        Self {
            clock,
            stats,
            main_queue: Arc::new(MainThreadQueue::new()),
            pool,
            scheduler,
            bus: EventBus::new(),
            jobs,
            dirty: DirtySet::empty(),
            ticket: None,
            ticket_probe: None,
            last_error: None,
        }
    }

    /// 帧循环本体（帧号、预算、后台开关）。
    pub fn clock(&self) -> &FrameLoop {
        &self.clock
    }

    /// 帧循环本体（可变：切后台、改刷新率）。
    pub fn clock_mut(&mut self) -> &mut FrameLoop {
        &mut self.clock
    }

    /// 主线程队列（任何线程都能往里投，`DrainInput` 阶段抽干）。
    pub fn main_queue(&self) -> &Arc<MainThreadQueue> {
        &self.main_queue
    }

    /// 池；宿主需要时拿去建别的东西。
    pub fn pool(&self) -> Option<Arc<ThreadPool>> {
        self.pool.clone()
    }

    /// 帧内调度表（宿主在这里登记工作，见 [`crate::schedule`]）。
    pub fn scheduler(&self) -> &Scheduler {
        &self.scheduler
    }

    /// 帧内调度表（可变：登记工作）。
    pub fn scheduler_mut(&mut self) -> &mut Scheduler {
        &mut self.scheduler
    }

    /// 事件总线。
    pub fn events(&self) -> &EventBus {
        &self.bus
    }

    /// 事件总线（可变：订阅、发布）。
    pub fn events_mut(&mut self) -> &mut EventBus {
        &mut self.bus
    }

    /// 后台任务系统。
    pub fn jobs(&self) -> &TaskSystem {
        &self.jobs
    }

    /// 后台任务系统（可变：提交任务）。
    pub fn jobs_mut(&mut self) -> &mut TaskSystem {
        &mut self.jobs
    }

    /// 标一位脏（契约 `DirtySet`，位含义由使用方约定）。
    pub fn mark_dirty(&mut self, bit: u8) {
        self.dirty.mark(bit);
    }

    /// 本帧脏集合。
    pub fn dirty(&self) -> DirtySet {
        self.dirty
    }

    /// 取走本帧中断原因（契约 `StageExecutor` 没有 `Result`，错误留在这里给宿主取）。
    pub fn take_error(&mut self) -> Option<KernelError> {
        self.last_error.take()
    }

    /// 已跑帧数。
    pub fn frame_index(&self) -> u64 {
        self.clock.frame_index()
    }

    /// 帧预算（毫秒）。
    pub fn budget_ms(&self) -> f64 {
        self.clock.budget_ms()
    }

    /// 帧间隔（秒）。
    pub fn interval(&self) -> f64 {
        self.clock.interval()
    }

    /// 累计统计。
    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// 进 / 出后台（§5：进后台停止等垂直同步，回前台重置时钟、不补帧）。
    pub fn set_background(&mut self, background: bool) {
        self.clock.set_background(background);
    }

    /// 交本帧的 Surface 快照（宿主在跑帧前从 `SurfaceProvider::acquire()` 派生：`SurfaceTicket::of`）。
    ///
    /// §5 `Present` 提交前校验 Surface 代次：快照只有代次与尺寸、可 `Send`，会随
    /// [`crate::schedule::FrameContext`] 发给每个工作体比对；裸指针留渲染线程，内核不碰。
    /// 一帧用掉即弃（不跨帧残留）。
    pub fn set_ticket(&mut self, ticket: Option<SurfaceTicket>) {
        self.ticket = ticket;
    }

    /// 当前待用的快照（还没被某帧花掉）。
    pub fn ticket(&self) -> Option<SurfaceTicket> {
        self.ticket
    }

    /// 交「现价探针」：`Present` 前取一次当时的 Surface 快照来比对本帧快照。
    ///
    /// 宿主实现成一次 `SurfaceTicket::of(&provider.acquire())`（或 `current_generation()` + 当前尺寸）：
    /// 代次变了 / 尺寸变了就说明本帧算的结果已经投不出去，内核**不提交**并记
    /// [`KernelError::Backend`]。不设探针时只校验「本帧有快照」。
    pub fn set_ticket_probe(&mut self, probe: Option<TicketProbe>) {
        self.ticket_probe = probe;
    }

    /// 按现价校验本帧快照：`Ok` 可提交，`Err` 是拒绝原因。
    ///
    /// 没交探针＝宿主没登记可校验的 surface（离线 / 无窗口 / 单测），此时不拦；
    /// 交了探针就必须有本帧快照，且代次与尺寸都对得上。
    fn check_present_ticket(&self, frame_ticket: Option<SurfaceTicket>) -> Result<()> {
        let Some(probe) = self.ticket_probe.as_ref() else {
            return Ok(());
        };
        let Some(mine) = frame_ticket else {
            return Err(KernelError::Backend(
                "Present 前没有 Surface 快照（SurfaceTicket），拒绝提交".into(),
            ));
        };
        match probe() {
            Some(live) if mine.matches(&live) => Ok(()),
            Some(live) => Err(KernelError::Backend(
                if live.generation.get() != mine.generation.get() {
                    format!(
                        "Surface 代次已变（本帧 {} → 现价 {}），本帧不提交",
                        mine.generation.get().get(),
                        live.generation.get().get()
                    )
                } else {
                    format!(
                        "Surface 尺寸已变（本帧 {}×{} → 现价 {}×{}），本帧不提交",
                        mine.extent.width,
                        mine.extent.height,
                        live.extent.width,
                        live.extent.height
                    )
                },
            )),
            None => Err(KernelError::Backend(
                "Surface 现价取不到（surface 可能已失效），本帧不提交".into(),
            )),
        }
    }

    /// 跑一帧（全帧策略）。
    ///
    /// 帧时间只认平台时钟（契约 `clock::Clock`，§10）：平台把垂直同步时间戳喂进 `frame()`，
    /// 内核取它的 `delta`，**不收「宿主自己算好的 delta」**（2026-12-25 裁定：删该旁路）。
    pub fn run_frame(&mut self, clock: &mut dyn Clock) -> Result<FrameReport> {
        self.run_frame_with_policy(clock, &FullFramePolicy::default())
    }

    /// 跑一帧（自定策略）：阶段计划由契约 `SchedulerPolicy` 决定，帧时间仍只认平台时钟。
    pub fn run_frame_with_policy(
        &mut self,
        clock: &mut dyn Clock,
        policy: &dyn SchedulerPolicy,
    ) -> Result<FrameReport> {
        let snapshot = clock.frame();
        let tick = self.clock.begin(snapshot.delta);
        let mut ctx = FrameCtx {
            frame_index: tick.frame_index,
            time: tick.elapsed,
            delta_time: tick.delta,
            dirty: self.dirty,
            // 裸指针不进 `FrameCtx`；只有可 `Send` 的 `SurfaceTicket` 快照（代次 + 尺寸）
            ticket: None,
        };
        let plan = policy.plan(&ctx.dirty, &ctx);
        let report = self.drive(&plan, &mut ctx, tick);
        // 一帧只传播一次（契约 `DirtySet`）：本帧消费完即清空
        self.dirty.clear();
        match self.last_error.take() {
            Some(error) => Err(error),
            None => Ok(report),
        }
    }

    /// 照着计划跑一帧（内部实现，两条入口共用）。
    fn drive(&mut self, plan: &StagePlan, ctx: &mut FrameCtx, tick: FrameTick) -> FrameReport {
        let started = Instant::now();
        let frame_ticket = self.ticket.take();
        let frame_ctx = FrameContext::with_dirty(tick, ctx.dirty).with_ticket(frame_ticket);
        let mut report = TickReport::default();
        let mut main_callbacks = 0;
        let mut main_events = 0;
        let mut worker_events = 0;
        let mut render_events = 0;
        let mut main_jobs = 0;
        let mut error: Option<KernelError> = None;

        for descriptor in &plan.stages {
            let kind = descriptor.kind;
            if kind == StageKind::Present && plan.skip_present {
                continue;
            }
            // 阶段前的固定动作（§7 主线程任务、§8 主线程队列、§9 指定线程送达）
            match kind {
                StageKind::DrainInput => {
                    main_callbacks = self.main_queue.drain();
                    main_events = self.bus.drain_for(ThreadKind::Main);
                    main_jobs = self.jobs.run_ready_of(&[TaskKind::MainThread]);
                }
                StageKind::Composite => {
                    let pool = self.pool.clone();
                    worker_events = match pool.as_ref() {
                        Some(pool) => self.bus.deliver_on_pool(ThreadKind::Worker, pool),
                        None => self.bus.drain_for(ThreadKind::Worker),
                    };
                }
                StageKind::Render => {
                    render_events = self.bus.drain_for(ThreadKind::Render);
                }
                StageKind::Present => {
                    // §5：提交前校验 Surface 代次与尺寸（契约 `SurfaceTicket`），不符就不提交
                    if let Err(stale) = self.check_present_ticket(frame_ticket) {
                        error = Some(stale);
                        break;
                    }
                }
                _ => {}
            }
            match self.scheduler.run_stage(kind, &frame_ctx) {
                Ok(timing) => {
                    self.stats.record_stage(&timing);
                    report.timings.push(timing);
                }
                Err(failed) => {
                    error = Some(failed);
                    break;
                }
            }
        }

        // 帧末：把后台任务推一帧（§7 不占帧），并把跑完的任务耗时收进统计
        let pumped_jobs = self.jobs.pump();
        for (name, elapsed_ms) in self.jobs.take_timings() {
            self.stats.record_task(&name, elapsed_ms);
        }

        let summary = self
            .stats
            .end_frame(tick.frame_index, since_ms(started), &report.timings);
        let error_text = error.as_ref().map(ToString::to_string);
        self.last_error = error;
        FrameReport {
            tick,
            plan: plan.clone(),
            skipped: plan.stages.is_empty(),
            report,
            summary,
            main_callbacks,
            main_events,
            worker_events,
            render_events,
            main_jobs,
            pumped_jobs,
            error: error_text,
        }
    }
}

impl geom23_contracts::frame::StageExecutor for FrameDriver {
    /// 契约 [`geom23_contracts::frame::StageExecutor`]：照着 `plan` 跑，回报各阶段耗时。
    ///
    /// 契约签名没有 `Result`，中断原因留在 [`FrameDriver::take_error`]。
    fn execute(&mut self, plan: &StagePlan, ctx: &mut FrameCtx) -> TickReport {
        let tick = FrameTick {
            frame_index: ctx.frame_index,
            delta: ctx.delta_time,
            elapsed: ctx.time,
            budget_ms: self.clock.budget_ms(),
            resumed: false,
        };
        self.dirty = ctx.dirty;
        let report = self.drive(plan, ctx, tick);
        report.report
    }
}

/// 从计时起点到现在的毫秒数。
fn since_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1_000.0
}

/// 契约阶段登记口（`frame::StageRegistrar`，看板 `## geom23_ui · stage 端口待内核适配` 裁定 ③）：
/// 把契约 `StageWork`（吃契约 `StageTick`）包成内核 [`crate::schedule::Work`]（吃 `FrameContext`）
/// ——帧号取 `ctx.tick.frame_index`、时间取 `ctx.tick.elapsed`；work 的契约错误以
/// `KernelError::Contract` 上抛并中断本帧后续阶段（语义同内核自有 work）。
///
/// 登记进调度表本体（撞名 / 未知依赖的报错折成契约 `Backend(String)`，不静默覆盖）。
impl geom23_contracts::frame::StageRegistrar for Scheduler {
    fn register(
        &mut self,
        stage: StageKind,
        name: &'static str,
        deps: &'static [&'static str],
        mut work: geom23_contracts::frame::StageWork,
    ) -> geom23_contracts::error::Result<()> {
        let wrapped: crate::schedule::Work = Box::new(move |ctx: &FrameContext| {
            let tick = geom23_contracts::frame::StageTick {
                frame_index: ctx.tick.frame_index,
                time: ctx.tick.elapsed,
            };
            work(&tick).map_err(KernelError::from)
        });
        Scheduler::register(self, stage, name, deps, wrapped)
            .map_err(geom23_contracts::error::ContractError::from)
    }
}

/// 契约阶段登记口（`frame::StageRegistrar`）：转发给本驱动自己的调度表。
///
/// 宿主 / 上层拿 [`FrameDriver`] 当 `&mut dyn StageRegistrar` 直接登记每帧 work
/// （如 `geom23_ui::stage::register(&mut driver, layout, composite)`），内核不认识的模块也能挂进八段。
impl geom23_contracts::frame::StageRegistrar for FrameDriver {
    fn register(
        &mut self,
        stage: StageKind,
        name: &'static str,
        deps: &'static [&'static str],
        work: geom23_contracts::frame::StageWork,
    ) -> geom23_contracts::error::Result<()> {
        geom23_contracts::frame::StageRegistrar::register(
            &mut self.scheduler,
            stage,
            name,
            deps,
            work,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn stages_follow_the_contract_eight_and_close() {
        assert_eq!(
            STAGES.map(StageExt::name),
            [
                "drain_input",
                "anim_tick",
                "flush_signals",
                "effect_rerun",
                "layout",
                "composite",
                "render",
                "present"
            ]
        );
        assert_eq!(Stage::DrainInput.next(), Some(Stage::AnimTick));
        assert_eq!(Stage::Present.next(), None, "上屏之后一帧闭合");
        for (index, stage) in STAGES.into_iter().enumerate() {
            assert_eq!(stage.index(), index, "下标与顺序一致");
        }
        assert_eq!(Stage::DrainInput.thread(), ThreadKind::Main);
        assert_eq!(Stage::Layout.thread(), ThreadKind::Worker);
        assert_eq!(Stage::Present.thread(), ThreadKind::Render);
    }

    #[test]
    fn budget_follows_the_refresh_rate() {
        assert!((FrameLoop::new(60.0).budget_ms() - 16.666).abs() < 0.01);
        assert!((FrameLoop::new(120.0).budget_ms() - 8.333).abs() < 0.01);
    }

    #[test]
    fn frames_advance_one_by_one() {
        let mut frame = FrameLoop::new(60.0);
        let first = frame.begin(1.0 / 60.0);
        let second = frame.begin(1.0 / 60.0);
        assert_eq!(first.frame_index, 1);
        assert_eq!(second.frame_index, 2);
        assert!(!first.resumed);
        assert!(!frame.is_background());
        assert!(frame.should_wait_vsync());
    }

    #[test]
    fn background_stops_waiting_vsync() {
        let mut frame = FrameLoop::new(60.0);
        frame.begin(1.0 / 60.0);
        frame.set_background(true);
        assert!(!frame.should_wait_vsync(), "后台不等垂直同步");
        frame.set_background(false);
        assert!(frame.should_wait_vsync(), "回前台恢复等待");
    }

    #[test]
    fn resume_resets_the_clock_without_catching_up() {
        // kernel.md §15.5：切后台再切回，帧时间无跳变、动画不快进
        let mut frame = FrameLoop::new(60.0);
        frame.begin(1.0 / 60.0);
        frame.set_background(true);
        // 后台待了 10 秒：这些时间不该进累计
        frame.begin(10.0);
        frame.set_background(false);
        let resumed = frame.begin(10.0);

        assert!(resumed.resumed, "恢复帧要有标记");
        assert!(
            (resumed.delta - 1.0 / 60.0).abs() < 1e-9,
            "恢复帧只按一个正常间隔算，delta = {}",
            resumed.delta
        );
        assert!(
            resumed.elapsed <= 2.0 / 60.0 + 1e-9,
            "错过的帧不被补算，累计 = {}",
            resumed.elapsed
        );
    }

    #[test]
    fn over_budget_is_recorded_not_blocking() {
        let frame = FrameLoop::new(60.0);
        assert!(!frame.over_budget(10.0));
        assert!(frame.over_budget(20.0), "超预算只记账，帧照走");
    }

    #[test]
    fn driver_walks_eight_stages_and_feeds_stats() {
        let mut driver = FrameDriver::serial(60.0);
        let log = Arc::new(Mutex::new(Vec::new()));
        for stage in STAGES {
            let log = Arc::clone(&log);
            driver
                .scheduler_mut()
                .register(stage, stage.name(), &[], move |_| {
                    log.lock().expect("lock").push(stage.name());
                    Ok(())
                })
                .expect("登记");
        }

        let mut clock = StepClock::new(60.0);
        for expected in 1..=3 {
            let report = driver.run_frame(&mut clock).expect("整帧跑通");
            assert_eq!(report.tick.frame_index, expected);
            assert_eq!(report.summary.frame_index, expected);
            assert_eq!(report.report.timings.len(), 8);
            assert!(!report.skipped);
        }
        let log = log.lock().expect("lock");
        assert_eq!(log.len(), 24, "八阶段 × 三帧");
        assert_eq!(log[0], "drain_input");
        assert_eq!(log[7], "present");
        assert_eq!(log[8], "drain_input", "下一帧回到第一段");
        drop(log);
        assert_eq!(driver.stats().frames(), 3);
        assert_eq!(driver.stats().stage(Stage::Layout).samples, 3);
        assert_eq!(driver.frame_index(), 3);
    }

    #[test]
    fn main_thread_callbacks_run_in_the_drain_input_stage() {
        let mut driver = FrameDriver::serial(60.0);
        let log = Arc::new(Mutex::new(Vec::new()));

        // 主线程队列里的回调必须在 drain_input 阶段跑、且早于本阶段登记的工作（§8）
        let queue = Arc::clone(driver.main_queue());
        let queued = Arc::clone(&log);
        queue.post(move || queued.lock().expect("lock").push("callback"));

        let work = Arc::clone(&log);
        driver
            .scheduler_mut()
            .register(Stage::DrainInput, "drain", &[], move |_| {
                work.lock().expect("lock").push("input-work");
                Ok(())
            })
            .expect("登记");
        let anim = Arc::clone(&log);
        driver
            .scheduler_mut()
            .register(Stage::AnimTick, "anim", &[], move |_| {
                anim.lock().expect("lock").push("anim");
                Ok(())
            })
            .expect("登记");

        let mut clock = StepClock::new(60.0);
        let report = driver.run_frame(&mut clock).expect("整帧跑通");
        assert_eq!(report.main_callbacks, 1);
        assert_eq!(
            *log.lock().expect("lock"),
            vec!["callback", "input-work", "anim"],
            "队列先抽干，再跑本阶段登记的工作"
        );
    }

    #[test]
    fn stage_registrar_runs_ui_works_inside_the_eight_stages() {
        use geom23_contracts::frame::{StageRegistrar, StageTick};

        let mut driver = FrameDriver::serial(60.0);
        let log = Arc::new(Mutex::new(Vec::<(String, u64, f64)>::new()));

        let layout_log = Arc::clone(&log);
        StageRegistrar::register(
            &mut driver,
            StageKind::Layout,
            "ui.layout",
            &[],
            Box::new(move |tick: &StageTick| {
                layout_log.lock().expect("lock").push((
                    "ui.layout".to_string(),
                    tick.frame_index,
                    tick.time,
                ));
                Ok(())
            }),
        )
        .expect("登记 ui.layout");

        let composite_log = Arc::clone(&log);
        StageRegistrar::register(
            &mut driver,
            StageKind::Composite,
            "ui.composite",
            &[],
            Box::new(move |tick: &StageTick| {
                composite_log.lock().expect("lock").push((
                    "ui.composite".to_string(),
                    tick.frame_index,
                    tick.time,
                ));
                Ok(())
            }),
        )
        .expect("登记 ui.composite");

        let mut clock = StepClock::new(60.0);
        driver.run_frame(&mut clock).expect("整帧跑通");

        let entries = log.lock().expect("lock").clone();
        assert_eq!(
            entries
                .iter()
                .map(|(name, ..)| name.as_str())
                .collect::<Vec<_>>(),
            vec!["ui.layout", "ui.composite"],
            "八段里 ui 的两段按 Layout → Composite 被调到"
        );
        assert!(
            entries
                .iter()
                .all(|(_, frame, time)| *frame == 1 && *time > 0.0),
            "work 拿到的是本帧帧号与时间快照：{entries:?}"
        );

        // 同名冲突报错不覆盖。
        let again = StageRegistrar::register(
            &mut driver,
            StageKind::Layout,
            "ui.layout",
            &[],
            Box::new(|_| Ok(())),
        );
        assert!(again.is_err(), "重名 work 必须报错");
    }

    #[test]
    fn main_thread_jobs_run_in_the_drain_input_stage() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let pool = Arc::new(ThreadPool::new(2));
        let mut driver = FrameDriver::with_pool(60.0, Arc::clone(&pool));

        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        driver
            .jobs_mut()
            .submit(crate::job::Task::new(
                "ui",
                TaskKind::MainThread,
                move |_| {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            ))
            .expect("提交成功");

        let mut clock = StepClock::new(60.0);
        let report = driver.run_frame(&mut clock).expect("整帧跑通");
        assert_eq!(report.main_jobs, 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1, "主线程任务在输入阶段跑掉");
    }

    #[test]
    fn worker_events_are_delivered_on_a_worker_thread() {
        use crate::event::Delivery;

        let main_thread = std::thread::current().id();
        let mut driver = FrameDriver::new(60.0);

        let seen_thread = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&seen_thread);
        driver
            .events_mut()
            .subscribe("warm", Delivery::Worker, move |_| {
                *sink.lock().expect("lock") = Some(std::thread::current().id());
            });
        driver
            .events_mut()
            .publish(ThreadKind::Main, "warm", vec![1]);

        let mut clock = StepClock::new(60.0);
        let report = driver.run_frame(&mut clock).expect("整帧跑通");
        assert_eq!(report.worker_events, 1);
        let handled_on = seen_thread.lock().expect("lock").expect("送达过");
        assert_ne!(handled_on, main_thread, "工作线程类事件真的在工作线程上跑");
    }

    #[test]
    fn background_jobs_do_not_block_the_frame() {
        let pool = Arc::new(ThreadPool::new(2));
        let mut driver = FrameDriver::with_pool(60.0, Arc::clone(&pool));

        let handle = driver
            .jobs_mut()
            .submit(crate::job::Task::new("slow", TaskKind::Compute, |_| {
                std::thread::sleep(Duration::from_millis(60));
                Ok(())
            }))
            .expect("提交成功");

        let started = Instant::now();
        let mut clock = StepClock::new(60.0);
        let report = driver.run_frame(&mut clock).expect("整帧跑通");
        let elapsed = started.elapsed();
        assert_eq!(report.pumped_jobs, 1, "帧末投出去，不等待");
        assert!(
            elapsed < Duration::from_millis(50),
            "帧不等后台任务，实测 {elapsed:?}"
        );

        driver.jobs_mut().wait_idle();
        assert_eq!(handle.state(), crate::job::TaskState::Done);
        // 下一帧才会把上一帧跑完的任务耗时收进统计
        driver.run_frame(&mut clock).expect("整帧跑通");
        assert!(driver.stats().task("slow").is_some(), "任务耗时进统计");
    }

    #[test]
    fn dirty_driven_policy_can_skip_a_whole_frame() {
        let mut driver = FrameDriver::serial(60.0);
        let ran = Arc::new(AtomicUsizeCounter::default());
        let counter = Arc::clone(&ran);
        driver
            .scheduler_mut()
            .register(Stage::Layout, "layout", &[], move |_| {
                counter.bump();
                Ok(())
            })
            .expect("登记");

        let policy = crate::schedule::DirtyDrivenPolicy::default();
        let mut clock = StepClock::new(60.0);
        let clean = driver
            .run_frame_with_policy(&mut clock, &policy)
            .expect("整帧跑通");
        assert!(clean.skipped, "脏集合为空 → 空计划 → 整帧跳过");
        assert_eq!(clean.report.timings.len(), 0);

        driver.mark_dirty(2);
        let dirty = driver
            .run_frame_with_policy(&mut clock, &policy)
            .expect("整帧跑通");
        assert!(!dirty.skipped);
        assert_eq!(dirty.report.timings.len(), 8);
        assert_eq!(ran.value(), 1);
        assert!(driver.dirty().is_empty(), "一帧只传播一次，用完即清");
    }

    #[test]
    fn stage_executor_follows_the_contract_plan() {
        use geom23_contracts::frame::StageExecutor;

        let mut driver = FrameDriver::serial(60.0);
        driver
            .scheduler_mut()
            .register(Stage::Layout, "layout", &[], |_| Ok(()))
            .expect("登记");
        let plan = plan_of(true);
        let mut ctx = FrameCtx {
            frame_index: 1,
            time: 0.0,
            delta_time: 1.0 / 60.0,
            dirty: DirtySet::empty(),
            ticket: None,
        };
        let report = driver.execute(&plan, &mut ctx);
        assert_eq!(report.timings.len(), 7, "skip_present 生效");
        assert_eq!(report.timings.last().expect("有段").kind, Stage::Render);
        assert!(driver.take_error().is_none());
    }

    #[derive(Default)]
    struct AtomicUsizeCounter(std::sync::atomic::AtomicUsize);

    impl AtomicUsizeCounter {
        fn bump(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }

        fn value(&self) -> usize {
            self.0.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    fn ticket(gen: u64, width: u32, height: u32) -> SurfaceTicket {
        use geom23_contracts::surface::Generation;
        SurfaceTicket {
            generation: Generation::new(core::num::NonZeroU64::new(gen).expect("代次非零")),
            extent: geom23_contracts::base::Extent2D { width, height },
        }
    }

    #[test]
    fn ticket_is_consumed_by_exactly_one_frame() {
        // §5 `Present` 前的代次校验要用本帧快照：交进来一帧用掉即弃，不跨帧残留
        let mut driver = FrameDriver::serial(60.0);
        driver.set_ticket_probe(Some(Box::new(|| Some(ticket(1, 1280, 720)))));
        driver.set_ticket(Some(ticket(1, 1280, 720)));
        assert_eq!(driver.ticket().map(|it| it.extent.width), Some(1280));

        let mut clock = StepClock::new(60.0);
        driver.run_frame(&mut clock).expect("第一帧");
        assert!(driver.ticket().is_none(), "一帧用掉即弃");

        // 第二帧没有快照 → Present 前拒绝提交（拿不出「这帧投给谁」的凭据）
        assert!(driver.run_frame(&mut clock).is_err(), "无快照不提交");
        assert!(driver.ticket().is_none(), "不会自己冒出来");
    }

    #[test]
    fn present_rejects_a_stale_generation_or_a_resized_surface() {
        // 裁定 C 的内核半边：Present 前用契约 `SurfaceTicket` 校验代次与尺寸
        use std::sync::atomic::{AtomicU64, Ordering};
        static GEN: AtomicU64 = AtomicU64::new(1);

        let mut driver = FrameDriver::serial(60.0);
        driver
            .scheduler_mut()
            .register(Stage::Present, "swap", &[], |_| Ok(()))
            .expect("登记");
        driver.set_ticket_probe(Some(Box::new(|| {
            Some(ticket(GEN.load(Ordering::SeqCst), 1280, 720))
        })));

        let mut clock = StepClock::new(60.0);
        driver.set_ticket(Some(ticket(1, 1280, 720)));
        let fresh = driver.run_frame(&mut clock).expect("同代同尺寸可提交");
        assert_eq!(fresh.report.timings.len(), 8, "八段全跑");

        // 代次变了：本帧算的结果已投不出去
        driver.set_ticket(Some(ticket(1, 1280, 720)));
        GEN.store(2, Ordering::SeqCst);
        let stale = driver.run_frame(&mut clock).expect_err("代次过期要拒绝");
        assert!(
            stale.to_string().contains("代次已变"),
            "报出是代次过期：{stale}"
        );

        // 尺寸变了：同样拒绝
        driver.set_ticket(Some(ticket(2, 1024, 768)));
        let resized = driver.run_frame(&mut clock).expect_err("尺寸变了要拒绝");
        assert!(
            resized.to_string().contains("尺寸已变"),
            "报出是尺寸过期：{resized}"
        );

        // 现价取不到（surface 失效）也不提交
        driver.set_ticket_probe(Some(Box::new(|| None)));
        driver.set_ticket(Some(ticket(2, 1024, 768)));
        let gone = driver.run_frame(&mut clock).expect_err("现价取不到要拒绝");
        assert!(gone.to_string().contains("取不到"), "报出是取不到：{gone}");
        GEN.store(1, Ordering::SeqCst);
    }

    #[test]
    fn frame_time_comes_from_the_clock_only() {
        // 2026-12-25 裁定：帧时间只认契约 `clock::Clock`，「收现成 delta」旁路已删
        let mut driver = FrameDriver::serial(60.0);
        let mut clock = StepClock::with_step(0.5);

        let report = driver.run_frame(&mut clock).expect("整帧跑通");
        assert!((report.tick.delta - 0.5).abs() < 1e-9, "delta 取时钟快照");
        assert!(
            (report.tick.delta - driver.interval()).abs() > 1e-6,
            "与驱动器的刷新率无关"
        );

        clock.set_scale(TimeScale::Paused);
        let paused = driver.run_frame(&mut clock).expect("暂停帧");
        assert_eq!(paused.tick.delta, 0.0, "暂停帧 delta 为 0");
        assert_eq!(paused.tick.frame_index, 2, "暂停也照样走帧号");

        clock.set_scale(TimeScale::Scaled(2.0));
        let fast = driver.run_frame(&mut clock).expect("加速帧");
        assert!((fast.tick.delta - 1.0).abs() < 1e-9, "加速帧按倍率放大");

        assert_eq!(clock.frame_index, 3, "时钟自己记帧号");
        assert!((clock.now() - 1.5).abs() < 1e-9, "三帧各推进 0.5 秒");
    }
}
