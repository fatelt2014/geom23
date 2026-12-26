//! 帧调度契约（Stable）。
//!
//! kernel 只执行不决策：`SchedulerPolicy` 出 `StagePlan`，`StageExecutor` 照着跑；
//! `DirtySet` 是位图 + 代次，一帧只传播一次。

use crate::error::Result;
use crate::surface::{Generation, SurfaceTicket};

/// 一帧的阶段种类，顺序即 `StagePlan` 的数组顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageKind {
    /// 抽干输入，形成 barrier。
    DrainInput,
    /// 推进动画时间。
    AnimTick,
    /// 应用跨线程信号写入。
    FlushSignals,
    /// 重跑副作用（请求了新数据）。
    EffectRerun,
    /// 布局。
    Layout,
    /// 合成图层树。
    Composite,
    /// 渲染提交。
    Render,
    /// 上屏。
    Present,
}

/// 单个阶段的描述。
///
/// TODO(Provisional→Stable)：`00_doc/00_契约.md` §5 只给了名字，未给字段；
/// 骨架期先只带种类，接入 kernel 后再补预算与依赖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageDescriptor {
    /// 阶段种类。
    pub kind: StageKind,
}

/// 一帧的执行计划。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StagePlan {
    /// 按执行顺序排列的阶段。
    pub stages: Vec<StageDescriptor>,
    /// 是否跳过 Present（离屏 / 后台）。
    pub skip_present: bool,
}

/// 单个阶段的耗时读数，供性能面板与 step_log 对齐。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageTiming {
    /// 阶段种类。
    pub kind: StageKind,
    /// 耗时，毫秒。
    pub elapsed_ms: f64,
}

/// 一帧的执行回执。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickReport {
    /// 各阶段耗时。
    pub timings: Vec<StageTiming>,
    /// 本帧跳过的帧数（fence 未就绪时累加）。
    pub frames_skipped: u32,
}

/// 脏标记位图 + 代次。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirtySet {
    bits: u64,
    generation: Option<Generation>,
}

impl DirtySet {
    /// 空集合。
    pub const fn empty() -> Self {
        Self {
            bits: 0,
            generation: None,
        }
    }

    /// 标记一位（0..64），位含义由使用方约定。
    pub fn mark(&mut self, bit: u8) {
        debug_assert!(bit < 64, "dirty bit out of range");
        self.bits |= 1u64 << (bit & 63);
    }

    /// 该位是否脏。
    pub const fn contains(&self, bit: u8) -> bool {
        bit < 64 && (self.bits >> bit) & 1 == 1
    }

    /// 是否整体为空。
    pub const fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// 清空位图，代次保留。
    pub fn clear(&mut self) {
        self.bits = 0;
    }

    /// 当前代次。
    pub const fn generation(&self) -> Option<Generation> {
        self.generation
    }

    /// 换帧时更新代次。
    pub const fn set_generation(&mut self, generation: Generation) {
        self.generation = Some(generation);
    }
}

/// 一帧的上下文，贯穿所有阶段。
///
/// **不得含裸指针**：`FrameCtx` 会被逐工作体共享（§02 安全性：原生句柄只允许
/// `NativeSurface` 这一个不透明包装），Surface 的跨线程口径只有可 `Send` 的
/// [`SurfaceTicket`]（代次 + 尺寸）；`SurfaceLease` / `NativeSurface` 只留渲染线程。
#[derive(Debug)]
pub struct FrameCtx {
    /// 帧序号，单调递增。
    pub frame_index: u64,
    /// 当前时间，秒（§2.5）。
    pub time: f64,
    /// 与上一帧的间隔，秒。
    pub delta_time: f64,
    /// 本帧脏集合。
    pub dirty: DirtySet,
    /// 本帧的 Surface 快照（代次 + 尺寸）；离屏帧或未登记 Surface 时为 `None`。
    ///
    /// 这是 `FrameCtx` 上唯一的租约快照口径；裸指针不进这里。
    pub ticket: Option<SurfaceTicket>,
}

/// 帧时间快照：登记给调度器的阶段 work 拿到的只读视图（跨库共用，不依赖内核类型）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageTick {
    /// 帧序号，从 0 起单调递增。
    pub frame_index: u64,
    /// 本帧时间戳，秒。
    pub time: f64,
}

/// 一段阶段 work：拿本帧时间快照做事，错误原样上抛给调度器（必须 `Send`，可投线程池）。
pub type StageWork = Box<dyn FnMut(&StageTick) -> Result<()> + Send>;

/// 阶段工作登记口：各层（ui / render / …）不依赖内核也能把每帧 work 登记给调度器。
///
/// 内核的 `FrameContext` / `FrameDriver` 实现本 trait（把帧号 / 时间折成 [`StageTick`]）；
/// 同名冲突由登记方定口径（内核报错、不覆盖）。
pub trait StageRegistrar {
    /// 登记一段 work；`stage` 是契约 [`StageKind`]，`deps` 是同阶段内的前置 work 名。
    fn register(
        &mut self,
        stage: StageKind,
        name: &'static str,
        deps: &'static [&'static str],
        work: StageWork,
    ) -> Result<()>;
}

/// 调度策略：只做决策，不执行。
pub trait SchedulerPolicy {
    /// 依据脏集合与上下文给出本帧计划（可返回空计划以跳过整帧）。
    fn plan(&self, dirty: &DirtySet, ctx: &FrameCtx) -> StagePlan;
}

/// 阶段执行器：只执行，不做决策。
pub trait StageExecutor {
    /// 执行计划并回报耗时。
    fn execute(&mut self, plan: &StagePlan, ctx: &mut FrameCtx) -> TickReport;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_set_marks_bits_and_keeps_generation() {
        let mut set = DirtySet::empty();
        assert!(set.is_empty());
        assert_eq!(set.generation(), None);

        set.set_generation(Generation::FIRST);
        set.mark(3);
        set.mark(63);
        assert!(!set.is_empty());
        assert!(set.contains(3) && set.contains(63));
        assert!(!set.contains(2));
        // 越界位读回 false，不 panic
        assert!(!set.contains(64));

        // 清空位图但代次保留（一帧只传播一次的依据）
        set.clear();
        assert!(set.is_empty());
        assert_eq!(set.generation(), Some(Generation::FIRST));
    }

    #[test]
    fn stage_plan_default_presents() {
        let plan = StagePlan::default();
        assert!(plan.stages.is_empty(), "空计划表示整帧可跳过");
        assert!(!plan.skip_present, "默认不是离屏帧");
        assert_eq!(TickReport::default().frames_skipped, 0);
    }

    #[test]
    fn frame_ctx_is_send_and_carries_only_the_ticket_snapshot() {
        fn assert_send<T: Send>() {}
        // `FrameCtx` 会被逐工作体共享：必须可 `Send`（裸指针进去就投不了池）。
        assert_send::<FrameCtx>();
        assert_send::<StageTick>();
        let ctx = FrameCtx {
            frame_index: 0,
            time: 0.0,
            delta_time: 0.0,
            dirty: DirtySet::empty(),
            ticket: None,
        };
        assert!(ctx.ticket.is_none());
        assert!(std::mem::size_of::<Option<SurfaceTicket>>() > 0);
    }

    #[test]
    fn stage_registrar_takes_stage_name_deps_and_work() {
        struct Fake {
            items: Vec<(StageKind, &'static str, Vec<&'static str>)>,
        }
        impl StageRegistrar for Fake {
            fn register(
                &mut self,
                stage: StageKind,
                name: &'static str,
                deps: &'static [&'static str],
                mut work: StageWork,
            ) -> Result<()> {
                work(&StageTick::default())?;
                self.items.push((stage, name, deps.to_vec()));
                Ok(())
            }
        }
        let mut fake = Fake { items: Vec::new() };
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = ran.clone();
        fake.register(
            StageKind::Layout,
            "ui.layout",
            &[],
            Box::new(move |tick| {
                assert_eq!(tick.frame_index, 0);
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }),
        )
        .unwrap();
        assert!(ran.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(fake.items[0].0, StageKind::Layout);
        assert_eq!(fake.items[0].1, "ui.layout");
    }
}
