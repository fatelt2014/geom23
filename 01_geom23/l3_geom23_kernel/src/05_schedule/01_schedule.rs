//! 帧内调度（`kernel.md` §4 `schedule`、§6 帧内调度 / §16 第三期）。
//!
//! 文档口径（§6）：
//! - 每个模块在启动时登记自己的工作属于哪个阶段、依赖谁；
//! - 没有依赖关系的工作在线程池中并行执行，有依赖的按顺序执行；
//! - 阶段结束时等待本阶段全部工作完成，再进入下一阶段；
//! - 阶段内的工作只读上一帧留下的数据，写入本帧自己的数据，不使用锁；
//! - `work` 取 `FnMut`（每帧执行）；
//! - 阶段即契约 `frame::StageKind`，`StagePlan` / `StageTiming` / `TickReport` / `DirtySet`
//!   直接复用契约类型。
//!
//! 本模块是三件事：登记表（[`Scheduler::register`]）、依赖分波（[`Scheduler::waves`]）、
//! 照着契约 `StagePlan` 逐阶段跑（[`Scheduler::run_plan`]）。
//! 「跑哪些阶段」是决策，归契约 [`SchedulerPolicy`] 的实现（本模块给两个现成策略），
//! 内核不做决策（契约 `frame` 头注释：kernel 只执行不决策）。

use std::sync::Arc;

use geom23_contracts::frame::{
    DirtySet, FrameCtx, SchedulerPolicy, StageDescriptor, StageKind, StagePlan, StageTiming,
    TickReport,
};
use geom23_contracts::surface::SurfaceTicket;

use crate::error::{KernelError, Result};
use crate::frame::{FrameTick, Stage, StageExt, STAGES};
use crate::thread::ThreadPool;

/// 登记的工作：每帧跑一次，只读本帧快照，返回错误就中断本帧的后续阶段。
pub type Work = Box<dyn FnMut(&FrameContext) -> Result<()> + Send>;

/// 帧上下文：本帧时间快照 + 本帧脏集合（契约 `DirtySet`）+ 本帧 Surface 快照（契约 `SurfaceTicket`）。
///
/// 工作体只拿到这份只读快照，不持有任何锁（§6 最后一条）。
///
/// 不带 Surface 裸指针：契约 `surface::NativeSurface` 不是 `Send`，带进快照就投不了池；
/// 要跨线程比对代次的用契约 `SurfaceTicket`（2026-12-25 裁定），指针只留渲染线程。
#[derive(Clone, Debug, Default)]
pub struct FrameContext {
    /// 本帧时间快照。
    pub tick: FrameTick,
    /// 本帧脏集合，契约口径（位含义由使用方约定）。
    pub dirty: DirtySet,
    /// 本帧的 Surface 快照（契约 `surface::SurfaceTicket`：只有代次与尺寸，可 `Send`）。
    ///
    /// 投池的工作体拿它比对「我算的这帧还投不投得出去」；裸指针留在渲染线程，不进这里。
    pub ticket: Option<SurfaceTicket>,
}

impl FrameContext {
    /// 只要时间快照，脏集合为空。
    pub fn new(tick: FrameTick) -> Self {
        Self {
            tick,
            dirty: DirtySet::empty(),
            ticket: None,
        }
    }

    /// 带上本帧脏集合。
    pub fn with_dirty(tick: FrameTick, dirty: DirtySet) -> Self {
        Self {
            tick,
            dirty,
            ticket: None,
        }
    }

    /// 再带上本帧 Surface 快照。
    pub fn with_ticket(mut self, ticket: Option<SurfaceTicket>) -> Self {
        self.ticket = ticket;
        self
    }

    /// 本帧快照是否仍与「现价」同一代且同尺寸（契约 `SurfaceTicket::matches`）。
    ///
    /// 没有快照时返回 `false`：没登记 surface 的宿主不该误以为能提交。
    pub fn ticket_matches(&self, live: &SurfaceTicket) -> bool {
        self.ticket.is_some_and(|mine| mine.matches(live))
    }

    /// 本帧第几位脏（契约 `DirtySet::contains`）。
    pub fn is_dirty(&self, bit: u8) -> bool {
        self.dirty.contains(bit)
    }
}

struct Item {
    stage: Stage,
    name: String,
    deps: Vec<String>,
    /// 工作体在投池时被临时取走，跑完放回；正常帧内始终是 `Some`。
    work: Option<Work>,
}

/// 帧内调度表：名字全局唯一，依赖按名字解析、且必须同阶段。
pub struct Scheduler {
    items: Vec<Item>,
    pool: Option<Arc<ThreadPool>>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl Scheduler {
    /// 串行调度（全部就地在调用线程上跑，语义与并行版一致）。
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            pool: None,
        }
    }

    /// 并行调度：同波无依赖的工作投到池上真并行。
    pub fn parallel() -> Self {
        Self::with_pool(Arc::new(ThreadPool::new(
            crate::thread::worker_count().max(1),
        )))
    }

    /// 用宿主给的池（与 `TaskSystem` / `FrameDriver` 共用，不重复建线程）。
    pub fn with_pool(pool: Arc<ThreadPool>) -> Self {
        Self {
            items: Vec::new(),
            pool: Some(pool),
        }
    }

    /// 是否并行。
    pub fn is_parallel(&self) -> bool {
        self.pool.is_some()
    }

    /// 登记一件工作（§6：启动时登记，属于哪个阶段、依赖谁）。
    ///
    /// 依赖必须已经登记在同一个阶段里；重名、未知依赖都当场报错（不静默忽略）。
    pub fn register(
        &mut self,
        stage: Stage,
        name: &str,
        deps: &[&str],
        work: impl FnMut(&FrameContext) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        if self.items.iter().any(|item| item.name == name) {
            return Err(KernelError::DuplicateWork {
                name: name.to_string(),
            });
        }
        for dependency in deps {
            let known = self
                .items
                .iter()
                .any(|item| item.stage == stage && item.name == *dependency);
            if !known {
                return Err(KernelError::UnknownDependency {
                    work: name.to_string(),
                    dependency: dependency.to_string(),
                });
            }
        }
        self.items.push(Item {
            stage,
            name: name.to_string(),
            deps: deps.iter().map(|dep| dep.to_string()).collect(),
            work: Some(Box::new(work)),
        });
        Ok(())
    }

    /// 登记总数。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否一件工作都没登记。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 某阶段登记的名字（登记顺序）。
    pub fn names(&self, stage: Stage) -> Vec<String> {
        self.items
            .iter()
            .filter(|item| item.stage == stage)
            .map(|item| item.name.clone())
            .collect()
    }

    /// 某阶段按依赖排好的顺序（拓扑序，同层保持登记顺序）；有环报错。
    pub fn order(&self, stage: Stage) -> Result<Vec<String>> {
        let mut ordered: Vec<String> = Vec::new();
        let mut remaining: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| item.stage == stage)
            .collect();

        while !remaining.is_empty() {
            let mut progressed = false;
            let mut index = 0;
            while index < remaining.len() {
                let ready = remaining[index]
                    .deps
                    .iter()
                    .all(|dep| ordered.iter().any(|done| done == dep));
                if ready {
                    let item = remaining.remove(index);
                    ordered.push(item.name.clone());
                    progressed = true;
                } else {
                    index += 1;
                }
            }
            if !progressed {
                return Err(KernelError::DependencyCycle {
                    stage: stage.name(),
                    works: remaining.iter().map(|item| item.name.clone()).collect(),
                });
            }
        }
        Ok(ordered)
    }

    /// 按依赖深度分波：同一波内互不依赖，可并行；波与波之间严格先后。
    pub fn waves(&self, stage: Stage) -> Result<Vec<Vec<String>>> {
        let ordered = self.order(stage)?;
        let mut depth: Vec<(String, usize)> = Vec::with_capacity(ordered.len());
        for name in &ordered {
            let item = self
                .items
                .iter()
                .find(|item| item.stage == stage && item.name == *name)
                .expect("order 只返回已登记的名字");
            let level = item
                .deps
                .iter()
                .map(|dep| {
                    depth
                        .iter()
                        .find(|(known, _)| known == dep)
                        .map(|(_, level)| level + 1)
                        .unwrap_or(0)
                })
                .max()
                .unwrap_or(0);
            depth.push((name.clone(), level));
        }
        let levels = depth.iter().map(|(_, level)| *level).max().unwrap_or(0);
        let mut waves: Vec<Vec<String>> = vec![Vec::new(); levels + 1];
        for (name, level) in depth {
            waves[level].push(name);
        }
        Ok(waves)
    }

    /// 跑一个阶段：逐波投递、每波等齐（§6「阶段结束等本阶段全部工作完成」）。
    pub fn run_stage(&mut self, stage: Stage, ctx: &FrameContext) -> Result<StageTiming> {
        let started = std::time::Instant::now();
        for wave in self.waves(stage)? {
            self.run_wave(stage, &wave, ctx)?;
        }
        Ok(StageTiming {
            kind: stage,
            elapsed_ms: started.elapsed().as_secs_f64() * 1_000.0,
        })
    }

    /// 照契约计划跑一帧的各个阶段（[`StagePlan::skip_present`] 生效）。
    ///
    /// 只执行不决策：计划给几段就跑几段，顺序照计划给。
    pub fn run_plan(&mut self, plan: &StagePlan, ctx: &FrameContext) -> Result<TickReport> {
        let mut report = TickReport::default();
        for descriptor in &plan.stages {
            if descriptor.kind == StageKind::Present && plan.skip_present {
                continue;
            }
            report.timings.push(self.run_stage(descriptor.kind, ctx)?);
        }
        Ok(report)
    }

    fn run_wave(&mut self, stage: Stage, wave: &[String], ctx: &FrameContext) -> Result<()> {
        if wave.len() == 1 || self.pool.is_none() {
            // 单条 / 串行版：就地跑（语义与并行版一致）
            for name in wave {
                let index = self.index_of(stage, name);
                self.call_in_place(index, ctx)?;
            }
            return Ok(());
        }
        let pool = self.pool.clone().expect("上面已判空");

        let (sender, receiver) = std::sync::mpsc::channel::<(usize, Work, Result<()>)>();
        let mut posted = 0_usize;
        for name in wave {
            let index = self.index_of(stage, name);
            let mut work = self.items[index].work.take().expect("工作体在帧内始终在位");
            let sender = sender.clone();
            // 投池要求 'static：本帧快照是只读副本，拷一份进去
            let ctx = ctx.clone();
            let ran = pool.spawn_or_run(move || {
                let outcome = call(&mut work, &ctx);
                // 工作体送回通道，闭包不跨帧丢
                let _ = sender.send((index, work, outcome));
            });
            if ran {
                posted += 1;
            }
        }
        drop(sender);

        let mut first_error: Option<KernelError> = None;
        for _ in 0..posted {
            let (index, work, outcome) = receiver.recv().expect("同波任务都会回话");
            self.items[index].work = Some(work);
            if let Err(error) = outcome {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn index_of(&self, stage: Stage, name: &str) -> usize {
        self.items
            .iter()
            .position(|item| item.stage == stage && item.name == name)
            .expect("waves 只返回已登记的名字")
    }

    fn call_in_place(&mut self, index: usize, ctx: &FrameContext) -> Result<()> {
        let mut work = self.items[index].work.take().expect("工作体在帧内始终在位");
        let outcome = call(&mut work, ctx);
        self.items[index].work = Some(work);
        outcome
    }
}

/// 跑一件工作：panic 折成 `KernelError::Backend`，不让工作线程带崩。
fn call(work: &mut Work, ctx: &FrameContext) -> Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(ctx))).unwrap_or_else(|payload| {
        Err(KernelError::Backend(format!(
            "kernel: 阶段工作 panic：{}",
            crate::error::panic_payload_text(payload.as_ref())
        )))
    })
}

/// 全帧策略：总是跑完契约 `StageKind` 的八段（离线 / 确定性宿主用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FullFramePolicy {
    /// 离屏帧跳过 `Present`。
    pub skip_present: bool,
}

impl SchedulerPolicy for FullFramePolicy {
    fn plan(&self, _dirty: &DirtySet, _ctx: &FrameCtx) -> StagePlan {
        StagePlan {
            stages: STAGES
                .iter()
                .map(|kind| StageDescriptor { kind: *kind })
                .collect(),
            skip_present: self.skip_present,
        }
    }
}

/// 脏驱动策略：脏集合为空时给空计划（整帧可跳过），有脏就跑八段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirtyDrivenPolicy {
    /// 离屏帧跳过 `Present`。
    pub skip_present: bool,
}

impl SchedulerPolicy for DirtyDrivenPolicy {
    fn plan(&self, dirty: &DirtySet, ctx: &FrameCtx) -> StagePlan {
        if dirty.is_empty() {
            return StagePlan {
                stages: Vec::new(),
                skip_present: self.skip_present,
            };
        }
        FullFramePolicy {
            skip_present: self.skip_present,
        }
        .plan(dirty, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    fn ctx() -> FrameContext {
        FrameContext::new(FrameTick {
            frame_index: 1,
            delta: 1.0 / 60.0,
            elapsed: 1.0 / 60.0,
            budget_ms: 16.666,
            resumed: false,
        })
    }

    fn contract_ctx() -> FrameCtx {
        FrameCtx {
            frame_index: 1,
            time: 0.0,
            delta_time: 1.0 / 60.0,
            dirty: DirtySet::empty(),
            ticket: None,
        }
    }

    #[test]
    fn unknown_and_duplicate_are_rejected() {
        let mut scheduler = Scheduler::new();
        scheduler
            .register(Stage::Layout, "a", &[], |_| Ok(()))
            .unwrap();
        assert!(matches!(
            scheduler.register(Stage::Layout, "b", &["missing"], |_| Ok(())),
            Err(KernelError::UnknownDependency { .. })
        ));
        assert!(matches!(
            scheduler.register(Stage::Layout, "a", &[], |_| Ok(())),
            Err(KernelError::DuplicateWork { .. })
        ));
        assert_eq!(scheduler.len(), 1);
    }

    #[test]
    fn deps_order_works_inside_a_stage() {
        let mut scheduler = Scheduler::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&log);
        scheduler
            .register(Stage::Composite, "base", &[], move |_| {
                sink.lock().unwrap().push("base");
                Ok(())
            })
            .unwrap();
        let sink = Arc::clone(&log);
        scheduler
            .register(Stage::Composite, "overlay", &["base"], move |_| {
                sink.lock().unwrap().push("overlay");
                Ok(())
            })
            .unwrap();
        assert_eq!(
            scheduler.order(Stage::Composite).unwrap(),
            ["base", "overlay"]
        );
        scheduler.run_stage(Stage::Composite, &ctx()).unwrap();
        assert_eq!(*log.lock().unwrap(), ["base", "overlay"]);
    }

    #[test]
    fn waves_group_the_dag_by_dependency_depth() {
        let mut scheduler = Scheduler::new();
        scheduler
            .register(Stage::Layout, "root", &[], |_| Ok(()))
            .unwrap();
        scheduler
            .register(Stage::Layout, "a", &["root"], |_| Ok(()))
            .unwrap();
        scheduler
            .register(Stage::Layout, "b", &["root"], |_| Ok(()))
            .unwrap();
        scheduler
            .register(Stage::Layout, "c", &["a", "b"], |_| Ok(()))
            .unwrap();
        assert_eq!(
            scheduler.waves(Stage::Layout).unwrap(),
            vec![
                vec!["root".to_string()],
                vec!["a".to_string(), "b".to_string()],
                vec!["c".to_string()]
            ]
        );
    }

    #[test]
    fn a_cycle_is_reported_not_hung() {
        let mut scheduler = Scheduler::new();
        scheduler
            .register(Stage::Layout, "a", &[], |_| Ok(()))
            .unwrap();
        // 手工塞一个环（绕过 register 的「依赖已登记」检查）
        scheduler.items[0].deps = vec!["b".to_string()];
        scheduler.items.push(Item {
            stage: Stage::Layout,
            name: "b".to_string(),
            deps: vec!["a".to_string()],
            work: Some(Box::new(|_| Ok(()))),
        });
        assert!(matches!(
            scheduler.order(Stage::Layout),
            Err(KernelError::DependencyCycle { .. })
        ));
    }

    #[test]
    fn work_runs_once_per_frame_and_sees_the_tick() {
        let mut scheduler = Scheduler::new();
        let frames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&frames);
        scheduler
            .register(Stage::AnimTick, "anim", &[], move |ctx: &FrameContext| {
                sink.lock().unwrap().push(ctx.tick.frame_index);
                Ok(())
            })
            .unwrap();
        let mut tick_ctx = ctx();
        scheduler.run_stage(Stage::AnimTick, &tick_ctx).unwrap();
        tick_ctx.tick.frame_index = 2;
        scheduler.run_stage(Stage::AnimTick, &tick_ctx).unwrap();
        assert_eq!(*frames.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn a_failing_work_in_a_wave_still_lets_the_others_finish() {
        let pool = Arc::new(ThreadPool::new(4));
        let mut scheduler = Scheduler::with_pool(Arc::clone(&pool));
        let ran = Arc::new(AtomicUsize::new(0));

        let counter = Arc::clone(&ran);
        scheduler
            .register(Stage::Layout, "bad", &[], move |_| {
                counter.fetch_add(1, Ordering::SeqCst);
                Err(KernelError::Unsupported("坏的"))
            })
            .unwrap();
        for name in ["a", "b", "c"] {
            let counter = Arc::clone(&ran);
            scheduler
                .register(Stage::Layout, name, &[], move |_| {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
                .unwrap();
        }

        let outcome = scheduler.run_stage(Stage::Layout, &ctx());
        assert!(outcome.is_err(), "错误照实上报");
        assert_eq!(ran.load(Ordering::SeqCst), 4, "同波其余工作照跑完");
    }

    #[test]
    fn independent_works_really_run_in_parallel() {
        let pool = Arc::new(ThreadPool::new(4));
        let mut scheduler = Scheduler::with_pool(Arc::clone(&pool));
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));

        for index in 0..4 {
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            scheduler
                .register(Stage::Layout, &format!("w{index}"), &[], move |_| {
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                })
                .unwrap();
        }

        scheduler.run_stage(Stage::Layout, &ctx()).unwrap();
        assert!(
            peak.load(Ordering::SeqCst) >= 2,
            "同波无依赖的工作确实并行，峰值 {}",
            peak.load(Ordering::SeqCst)
        );
    }

    #[test]
    fn downstream_wave_waits_for_the_whole_wave_before_it() {
        let pool = Arc::new(ThreadPool::new(4));
        let mut scheduler = Scheduler::with_pool(Arc::clone(&pool));
        let done = Arc::new(AtomicUsize::new(0));
        let saw = Arc::new(AtomicUsize::new(0));

        for index in 0..3 {
            let done = Arc::clone(&done);
            scheduler
                .register(Stage::Layout, &format!("w{index}"), &[], move |_| {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    done.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
                .unwrap();
        }
        let done = Arc::clone(&done);
        let writer = Arc::clone(&saw);
        scheduler
            .register(Stage::Layout, "join", &["w0", "w1", "w2"], move |_| {
                writer.store(done.load(Ordering::SeqCst), Ordering::SeqCst);
                Ok(())
            })
            .unwrap();

        scheduler.run_stage(Stage::Layout, &ctx()).unwrap();
        assert_eq!(saw.load(Ordering::SeqCst), 3, "下游在上一波全跑完之后才动");
    }

    #[test]
    fn work_bodies_come_back_after_a_pooled_wave() {
        let pool = Arc::new(ThreadPool::new(4));
        let mut scheduler = Scheduler::with_pool(Arc::clone(&pool));
        let ran = Arc::new(AtomicUsize::new(0));
        for index in 0..3 {
            let ran = Arc::clone(&ran);
            scheduler
                .register(Stage::Layout, &format!("w{index}"), &[], move |_| {
                    ran.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
                .unwrap();
        }
        scheduler.run_stage(Stage::Layout, &ctx()).unwrap();
        scheduler.run_stage(Stage::Layout, &ctx()).unwrap();
        assert_eq!(ran.load(Ordering::SeqCst), 6, "第二帧还能再跑（闭包没丢）");
    }

    #[test]
    fn run_plan_follows_the_contract_plan_and_skips_present() {
        let mut scheduler = Scheduler::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        for stage in [Stage::DrainInput, Stage::Render, Stage::Present] {
            let sink = Arc::clone(&log);
            scheduler
                .register(stage, stage.name(), &[], move |_| {
                    sink.lock().unwrap().push(stage.name());
                    Ok(())
                })
                .unwrap();
        }

        let plan = StagePlan {
            stages: vec![
                StageDescriptor {
                    kind: Stage::DrainInput,
                },
                StageDescriptor {
                    kind: Stage::Present,
                },
                StageDescriptor {
                    kind: Stage::Render,
                },
            ],
            skip_present: true,
        };
        let report = scheduler.run_plan(&plan, &ctx()).unwrap();
        assert_eq!(report.timings.len(), 2, "skip_present 生效");
        assert_eq!(
            report.timings.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [Stage::DrainInput, Stage::Render],
            "顺序照计划给"
        );
        assert_eq!(*log.lock().unwrap(), ["drain_input", "render"]);
    }

    #[test]
    fn full_frame_policy_plans_all_eight_stages() {
        let policy = FullFramePolicy::default();
        let plan = policy.plan(&DirtySet::empty(), &contract_ctx());
        assert_eq!(plan.stages.len(), 8, "契约八段");
        assert_eq!(plan.stages[0].kind, Stage::DrainInput);
        assert_eq!(plan.stages[7].kind, Stage::Present);
    }

    #[test]
    fn dirty_driven_policy_skips_the_whole_frame_when_clean() {
        let policy = DirtyDrivenPolicy {
            skip_present: false,
        };
        assert!(policy
            .plan(&DirtySet::empty(), &contract_ctx())
            .stages
            .is_empty());
        let mut dirty = DirtySet::empty();
        dirty.mark(0);
        assert_eq!(policy.plan(&dirty, &contract_ctx()).stages.len(), 8);
    }
}
