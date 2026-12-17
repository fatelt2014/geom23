// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**求值图调度器**——按「哪些输入变了」决定九段里跑哪几段，并给出这一帧 CPU/GPU
//!   的分界点。它不实现任何一段，只负责「跑不跑」「按什么顺序跑」「在哪切一刀」。
//!
//! 参数和返回：`FrameInputs` 描述本帧变化；`Scheduler::plan` 出 [`Plan`]（段掩码 + 分界点）；
//!   `Scheduler::run` 按计划依次回调调用方的分发器；`report()` 给面板读数。
//! 一般用法：
//! ```no_run
//! use geom23_engine::scheduler::{Cut, Driver, FrameInputs, Scheduler, Stage};
//! let mut sched = Scheduler::new();
//! let mut calls = 0u32;
//! sched.step(FrameInputs::time_only(), Driver::Cpu, Cut::AllCpu, &mut calls, |_stage, c| *c += 1);
//! ```
//! 用在案例：`demo_geometry_pipeline`（每帧喂 `FrameInputs`，动画段只在播放头动了才跑）。
//!
//! ## 九段与两件事
//!
//! 段就是 `02` §12.3 的 S0–S9（S2 不设独立阶段）。调度器只做两件判断：
//!
//! 1. **跑哪几段**：由 [`FrameInputs`] 的六个字段推出段掩码。`02` §12.5 的传播规则逐条
//!    落在这里，尤其是最值钱的那条——**相机只到 S6、S8，完全不碰 S1–S5**。
//! 2. **切在哪**：`CPU` 档整条在 CPU；`GPU` 档默认切在 S7（CPU 算完矩阵上传），
//!    可以推到 S1（GPU-driven）。**一条流水线只允许一刀**，所以分界点是单个值不是集合。
//!
//! 判断逻辑是纯函数（[`plan_for`]），不碰线程、不碰 GPU：这样「这一帧该跑什么」可以被单测
//! 逐条钉住，而并发只出现在同一段内部（段间是全量屏障）。
//!
//! ## 整帧短路
//!
//! `t` 不动 + 相机不动 + 无编辑 → 段掩码为空，[`Scheduler::run`] 一次回调都不发，
//! 直接重用上一帧的提交列表。这是「静止场景 CPU 0%」的唯一实现方式：先算掩码，
//! 再去碰任何数据。把它写成「每段自己判断要不要跑」就必然会有人漏判。
//!
//! ## 刻意不做的事
//!
//! - **不做对象流水**（每对象自己跑完 S1..S6 才提交）。第一版只做段级全量屏障：
//!   并行 bug 的调试成本会吃掉全部收益（`02` §12.6 的明确口径）。
//! - **不持有各段的实现**。段实现带各自的 `&mut` 状态（场景、BVH、缓冲），塞进调度器就得
//!   统一成一个巨型 `Context`，那是把依赖关系藏进结构体字段。这里只回调调用方给的分发器
//!   `FnMut(Stage, &mut C)`，状态归调用方。

use geom23_core::time::FrameTime;

/// 求值图的段（S0–S9，S2 不设独立阶段，见 `02` §12.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// S0 输入：读统一时间轴、编辑事件、相机与视口、渲染器与抗锯齿档。
    Input,
    /// S1 属性求值：通道源 → 扁平 TRS 缓冲 + 对象脏位图（可并行 / 可 GPU compute）。
    Eval,
    /// S3 世界合成：局部缓冲 + 父链 → 世界矩阵（**唯一必须按层级顺序**的段）。
    World,
    /// S4 世界包围体：几何 AABB + 世界矩阵 → `BoundSphere`（完全并行）。
    Bounds,
    /// S5 加速结构：包围体 + 几何 → BVH（refit 或 rebuild）。
    Accel,
    /// S6 可见性：包围体 + 相机 + 预算 → 有序可见列表（视锥 → 预算 → 遮挡，三级串行细化）。
    Visible,
    /// S7 提交：可见列表 + 几何 + 矩阵 → draw / indirect / 推送常量。**渲染器从这里接管。**
    Submit,
    /// S8 渲染：三条执行链各自消费 S1–S7 的产物，只读，不反查场景。
    Render,
    /// S9 后处理：抗锯齿、tone map、sRGB 编码、离屏读回（色彩与抗锯齿的唯一落点）。
    Post,
}

impl Stage {
    /// 九段的全序：跑的顺序就是这个顺序（含 S0，跳过不存在的 S2）。
    pub const ALL: [Stage; 9] = [
        Stage::Input,
        Stage::Eval,
        Stage::World,
        Stage::Bounds,
        Stage::Accel,
        Stage::Visible,
        Stage::Submit,
        Stage::Render,
        Stage::Post,
    ];

    /// 段名（面板 / 日志用，编号与 `02` 一致）。
    pub fn name(self) -> &'static str {
        match self {
            Stage::Input => "S0 输入",
            Stage::Eval => "S1 求值",
            Stage::World => "S3 世界",
            Stage::Bounds => "S4 包围体",
            Stage::Accel => "S5 加速结构",
            Stage::Visible => "S6 可见性",
            Stage::Submit => "S7 提交",
            Stage::Render => "S8 渲染",
            Stage::Post => "S9 后处理",
        }
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// 段集合（按位）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageMask(u16);

impl StageMask {
    pub const EMPTY: Self = Self(0);

    pub fn insert(&mut self, stage: Stage) {
        self.0 |= stage.bit();
    }

    /// 一次插一批（「这条规则要跑这几段」读起来比九次 `insert` 清楚）。
    pub fn insert_all(&mut self, stages: &[Stage]) {
        for &s in stages {
            self.insert(s);
        }
    }

    pub fn contains(self, stage: Stage) -> bool {
        self.0 & stage.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 段数。
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// 按 S0→S9 顺序给掩码里的段（执行顺序就是这个顺序）。
    pub fn iter(self) -> impl Iterator<Item = Stage> {
        Stage::ALL.into_iter().filter(move |s| self.contains(*s))
    }

    /// 原始位（日志 / 快照比对用）。
    pub fn bits(self) -> u16 {
        self.0
    }
}

/// 本帧的输入变化。六个字段与 `02` §12.5 的传播规则一一对应。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameInputs {
    /// 统一时间轴前进了（播放、拖动播放头）。只脏「动态通道」。
    pub time: bool,
    /// 用户改了对象变换（移动/旋转/缩放手柄、数值输入）。
    pub transform: bool,
    /// 用户改了几何（顶点、形变），**世界不脏**。
    pub geometry: bool,
    /// 拓扑变了（增删对象、改索引）——加速结构必须重建而不是 refit。
    pub topology: bool,
    /// 相机或视口变了。**只到 S6、S8，完全不碰 S1–S5。**
    pub camera: bool,
    /// 材质 / 灯光 / 天空变了。只到 S7、S8，**完全不进变换链**。
    pub shading: bool,
}

impl FrameInputs {
    /// 什么都没有变：整帧短路。
    pub const NONE: Self = Self {
        time: false,
        transform: false,
        geometry: false,
        topology: false,
        camera: false,
        shading: false,
    };

    /// 只有时间在走（最常见的播放帧）。
    pub fn time_only() -> Self {
        Self {
            time: true,
            ..Self::NONE
        }
    }

    /// 只有相机在动（转视角）。
    pub fn camera_only() -> Self {
        Self {
            camera: true,
            ..Self::NONE
        }
    }

    /// 什么都没变。
    pub fn is_idle(self) -> bool {
        self == Self::NONE
    }

    /// 变换链上有东西变了（S1–S5 可能受影响）。
    pub fn touches_transform_chain(self) -> bool {
        self.time || self.transform || self.geometry || self.topology
    }
}

/// 执行档：产品层唯一的主轴（`02` §12.10）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Driver {
    /// 全 CPU（S8 是软光栅）。
    #[default]
    Cpu,
    /// `GPU（Vulkan）`。
    Vulkan,
    /// `GPU（GLES）`。
    Gles,
}

impl Driver {
    pub fn is_gpu(self) -> bool {
        matches!(self, Self::Vulkan | Self::Gles)
    }
}

/// 这一帧 CPU / GPU 的分界点：一条流水线只允许一刀。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// 整条在 CPU（`CPU` 档；S8 走软光栅、S9 走 CPU 抗锯齿）。
    AllCpu,
    /// 从该段起归 GPU，其左全在 CPU。合法取值 S1–S7（S8/S9 恒在 GPU）。
    At(Stage),
}

impl Cut {
    /// 该段是否在 GPU 上执行。
    pub fn runs_on_gpu(self, stage: Stage) -> bool {
        match self {
            Self::AllCpu => false,
            Self::At(cut) => stage >= cut,
        }
    }

    /// 落在哪一段（`AllCpu` 返回 `None`）。
    pub fn stage(self) -> Option<Stage> {
        match self {
            Self::AllCpu => None,
            Self::At(stage) => Some(stage),
        }
    }
}

/// 一帧的执行计划。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 本帧要跑的段（空 = 整帧短路，重用上一帧提交列表）。
    pub stages: StageMask,
    /// CPU / GPU 分界点。
    pub cut: Cut,
}

impl Plan {
    /// 整帧短路（什么都不用跑）。
    pub fn is_idle(&self) -> bool {
        self.stages.is_empty()
    }

    pub fn runs(&self, stage: Stage) -> bool {
        self.stages.contains(stage)
    }
}

/// 纯函数：输入 + 档位 + 分界点偏好 → 计划。
///
/// 分界点 `cut` 由调用方给（性能策略，不是固定值，见 `02` §12.6）；`CPU` 档下会被强制
/// 改成 [`Cut::AllCpu`]，这是**唯一**允许覆盖调用方偏好的地方——`CPU` 档上谈 GPU 分界点没有意义。
pub fn plan_for(inputs: FrameInputs, driver: Driver, cut: Cut) -> Plan {
    let mut stages = StageMask::EMPTY;

    // S1 求值 → S3 世界 → S4 包围体 → S5 加速结构 → S6 可见性：整条变换链。
    if inputs.time {
        stages.insert_all(&[
            Stage::Eval,
            Stage::World,
            Stage::Bounds,
            Stage::Accel,
            Stage::Visible,
        ]);
    }
    // 变换编辑：不重采通道（曲线没变），从世界合成起。
    if inputs.transform {
        stages.insert_all(&[Stage::World, Stage::Bounds, Stage::Accel, Stage::Visible]);
    }
    // 几何编辑：包围体要重算，世界矩阵不脏。
    if inputs.geometry {
        stages.insert_all(&[Stage::Bounds, Stage::Accel, Stage::Visible]);
    }
    // 拓扑变了：树必须重建（不是 refit），包围体也按新几何重算。
    if inputs.topology {
        stages.insert_all(&[Stage::Bounds, Stage::Accel, Stage::Visible]);
    }
    // 相机：只到 S6。这一条最值钱——多数「每帧全量重算」的根因就是没把相机和变换链切开。
    if inputs.camera {
        stages.insert(Stage::Visible);
    }
    // 材质 / 灯光 / 天空：只到 S7，完全不进变换链。
    if inputs.shading {
        stages.insert(Stage::Submit);
    }

    // 有任何一段要跑，S0（读时间轴与输入）与下游的提交/渲染/后处理就都要跑：
    // 可见列表变了要重新组批（S7），画面要重画（S8），抗锯齿与编码在 S9。
    if !stages.is_empty() {
        stages.insert(Stage::Input);
        stages.insert(Stage::Submit);
        stages.insert(Stage::Render);
        stages.insert(Stage::Post);
    }

    let cut = if driver.is_gpu() {
        // S8/S9 恒在 GPU，分界点不许落到它们之后；推到 S1 就是 GPU-driven。
        match cut {
            Cut::AllCpu => Cut::At(Stage::Submit),
            Cut::At(stage) if stage <= Stage::Submit => Cut::At(stage),
            Cut::At(_) => Cut::At(Stage::Submit),
        }
    } else {
        Cut::AllCpu
    };

    Plan { stages, cut }
}

/// 一帧跑完的读数。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// 本帧计划跑的段数。
    pub planned: u32,
    /// 本帧实际回调到实现方的段数（没注册实现的段不计）。
    pub ran: u32,
    /// 整帧短路次数（累计）。
    pub idle_frames: u64,
    /// 总帧数（累计）。
    pub frames: u64,
    /// 上一帧的分界点。
    pub cut: Option<Stage>,
    /// 上一帧的段掩码原始位（`StageMask::bits`）。
    pub bits: u16,
}

/// 调度器：持有累计读数与「上一帧的计划」。段实现由调用方在 `run` 里分发。
#[derive(Clone, Debug, Default)]
pub struct Scheduler {
    last: Option<Plan>,
    report: Report,
}

impl Scheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// 算计划（不改状态）。
    pub fn plan(&self, inputs: FrameInputs, driver: Driver, cut: Cut) -> Plan {
        plan_for(inputs, driver, cut)
    }

    /// 算计划并记为「本帧」（累加帧数、短路数、段数）。
    pub fn begin(&mut self, inputs: FrameInputs, driver: Driver, cut: Cut) -> Plan {
        let plan = plan_for(inputs, driver, cut);
        self.report.frames += 1;
        self.report.planned = plan.stages.count();
        self.report.bits = plan.stages.bits();
        self.report.cut = plan.cut.stage();
        if plan.is_idle() {
            self.report.idle_frames += 1;
        }
        self.last = Some(plan);
        plan
    }

    /// 按计划依次回调 `dispatch`（顺序 = S0→S9，段间是全量屏障）。
    ///
    /// 返回实际回调的次数。调用方在 `dispatch` 里对「这一段没实现」直接早退，
    /// 调度器不替它判断——「计划要跑」与「有实现可跑」是两件事，混在一起就诊断不出
    /// 「该跑的段其实没实现」。
    pub fn run<C>(&mut self, plan: &Plan, ctx: &mut C, mut dispatch: impl FnMut(Stage, &mut C)) -> u32 {
        let mut ran = 0;
        if plan.is_idle() {
            // 整帧短路：一次都不发，调用方直接复用上一帧的提交列表。
            self.report.ran = 0;
            return 0;
        }
        for stage in plan.stages.iter() {
            dispatch(stage, ctx);
            ran += 1;
        }
        self.report.ran = ran;
        ran
    }

    /// 一步到位：算计划 + 执行（最常见用法）。
    pub fn step<C>(
        &mut self,
        inputs: FrameInputs,
        driver: Driver,
        cut: Cut,
        ctx: &mut C,
        dispatch: impl FnMut(Stage, &mut C),
    ) -> Plan {
        let plan = self.begin(inputs, driver, cut);
        self.run(&plan, ctx, dispatch);
        plan
    }

    /// 上一帧的计划（整帧短路时下游要复用的就是它）。
    pub fn last(&self) -> Option<Plan> {
        self.last
    }

    pub fn report(&self) -> Report {
        self.report
    }

    /// 记录一帧时间（给面板的帧率行留的口；调度器本身不算耗时）。
    pub fn note_frame_time(&mut self, _time: FrameTime) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(inputs: FrameInputs) -> StageMask {
        plan_for(inputs, Driver::Cpu, Cut::AllCpu).stages
    }

    /// 规则 1：`t` 变 → 动态通道 → 对象 → 世界 → 包围体 → 加速结构 → 可见性。
    #[test]
    fn time_walks_the_whole_transform_chain() {
        let m = runs(FrameInputs::time_only());
        for s in [
            Stage::Eval,
            Stage::World,
            Stage::Bounds,
            Stage::Accel,
            Stage::Visible,
        ] {
            assert!(m.contains(s), "t 变了必须跑 {}", s.name());
        }
        assert!(m.contains(Stage::Submit) && m.contains(Stage::Render) && m.contains(Stage::Post));
    }

    /// 规则 2：变换编辑 → 不重采通道（曲线没变），从世界合成起。
    #[test]
    fn transform_edit_starts_at_world_not_eval() {
        let m = runs(FrameInputs {
            transform: true,
            ..FrameInputs::NONE
        });
        assert!(!m.contains(Stage::Eval), "通道数据没变，不该重采");
        assert!(m.contains(Stage::World) && m.contains(Stage::Bounds) && m.contains(Stage::Accel));
    }

    /// 规则 3：几何编辑 → 世界**不脏**（矩阵一次都不重算）。
    #[test]
    fn geometry_edit_does_not_touch_world() {
        let m = runs(FrameInputs {
            geometry: true,
            ..FrameInputs::NONE
        });
        assert!(!m.contains(Stage::World), "几何变了世界矩阵不该重算");
        assert!(!m.contains(Stage::Eval));
        assert!(m.contains(Stage::Bounds) && m.contains(Stage::Accel) && m.contains(Stage::Visible));
    }

    /// 规则 4：材质 / 灯光 / 天空 → 只到 S7、S8，完全不进变换链。
    #[test]
    fn shading_edit_skips_the_whole_transform_chain() {
        let m = runs(FrameInputs {
            shading: true,
            ..FrameInputs::NONE
        });
        for s in [
            Stage::Eval,
            Stage::World,
            Stage::Bounds,
            Stage::Accel,
            Stage::Visible,
        ] {
            assert!(!m.contains(s), "改材质不该跑 {}", s.name());
        }
        assert!(m.contains(Stage::Submit) && m.contains(Stage::Render) && m.contains(Stage::Post));
    }

    /// 规则 5（最值钱的一条）：相机只到 S6、S8，完全不碰 S1–S5。
    #[test]
    fn camera_never_dirty_the_transform_chain() {
        let m = runs(FrameInputs::camera_only());
        for s in [Stage::Eval, Stage::World, Stage::Bounds, Stage::Accel] {
            assert!(!m.contains(s), "相机不动变换链：{} 不该跑", s.name());
        }
        assert!(m.contains(Stage::Visible), "相机变了必须重算可见列表");
        assert!(m.contains(Stage::Render));
    }

    /// 整帧短路：什么都没变 → 掩码为空，一次回调都不发。
    #[test]
    fn idle_frame_dispatches_nothing() {
        let mut sched = Scheduler::new();
        let mut calls = 0u32;
        let plan = sched.step(
            FrameInputs::NONE,
            Driver::Vulkan,
            Cut::At(Stage::Submit),
            &mut calls,
            |_, c| *c += 1,
        );
        assert!(plan.is_idle());
        assert_eq!(calls, 0, "整帧短路必须一次都不回调");
        assert_eq!(sched.report().idle_frames, 1);
        assert_eq!(sched.report().ran, 0);
        assert_eq!(sched.last().unwrap().stages, StageMask::EMPTY);
    }

    /// 段序：回调顺序必须是 S0→S9，而不是掩码位序 / 插入序。
    #[test]
    fn stages_dispatch_in_pipeline_order() {
        let mut sched = Scheduler::new();
        let mut seen: Vec<Stage> = Vec::new();
        sched.step(
            FrameInputs {
                camera: true,
                shading: true,
                ..FrameInputs::NONE
            },
            Driver::Cpu,
            Cut::AllCpu,
            &mut seen,
            |stage, out: &mut Vec<Stage>| out.push(stage),
        );
        let expected: Vec<Stage> = Stage::ALL.into_iter().filter(|s| seen.contains(s)).collect();
        assert_eq!(seen, expected, "必须是流水线顺序");
        let pos = |s: Stage| seen.iter().position(|x| *x == s).unwrap();
        assert!(pos(Stage::Visible) < pos(Stage::Submit));
        assert!(pos(Stage::Submit) < pos(Stage::Render));
        assert!(pos(Stage::Render) < pos(Stage::Post));
    }

    /// 分界点：CPU 档强制全 CPU（调用方偏好被忽略）；GPU 档保留合法偏好，
    /// 落在 S8/S9 之后的非法值被夹回 S7。
    #[test]
    fn cut_point_follows_driver_and_is_clamped_to_the_legal_band() {
        assert_eq!(
            plan_for(FrameInputs::time_only(), Driver::Cpu, Cut::At(Stage::Eval)).cut,
            Cut::AllCpu
        );
        assert_eq!(
            plan_for(FrameInputs::time_only(), Driver::Vulkan, Cut::AllCpu).cut,
            Cut::At(Stage::Submit)
        );
        assert_eq!(
            plan_for(FrameInputs::time_only(), Driver::Gles, Cut::At(Stage::Eval)).cut,
            Cut::At(Stage::Eval)
        );
        assert_eq!(
            plan_for(FrameInputs::time_only(), Driver::Vulkan, Cut::At(Stage::Post)).cut,
            Cut::At(Stage::Submit)
        );

        // 「一刀」的语义：左侧 CPU、右侧 GPU，中间没有回切。
        let cut = Cut::At(Stage::Accel);
        assert!(!cut.runs_on_gpu(Stage::Bounds));
        assert!(cut.runs_on_gpu(Stage::Accel) && cut.runs_on_gpu(Stage::Post));
    }

    /// 「计划要跑」与「有实现可跑」是两件事：没实现的段照样回调，由调用方自己早退。
    #[test]
    fn planned_stages_are_all_dispatched() {
        let mut sched = Scheduler::new();
        let plan = sched.begin(FrameInputs::time_only(), Driver::Cpu, Cut::AllCpu);
        let mut seen: Vec<Stage> = Vec::new();
        let ran = sched.run(&plan, &mut seen, |stage, out: &mut Vec<Stage>| out.push(stage));
        assert_eq!(ran as usize, seen.len());
        assert_eq!(seen.len(), plan.stages.count() as usize);
        assert_eq!(sched.report().ran, ran);
    }

    /// 累计读数：帧数、短路数、段数各自独立统计。
    #[test]
    fn report_counts_frames_and_skips() {
        let mut sched = Scheduler::new();
        let mut n = 0u32;
        sched.step(FrameInputs::time_only(), Driver::Cpu, Cut::AllCpu, &mut n, |_, c| *c += 1);
        sched.step(FrameInputs::NONE, Driver::Cpu, Cut::AllCpu, &mut n, |_, c| *c += 1);
        sched.step(FrameInputs::camera_only(), Driver::Cpu, Cut::AllCpu, &mut n, |_, c| *c += 1);
        let r = sched.report();
        assert_eq!(r.frames, 3);
        assert_eq!(r.idle_frames, 1);
        // 相机帧 = S0 + S6 + S7 + S8 + S9 五段。
        assert_eq!(r.planned, 5);
        assert_eq!(r.bits.count_ones(), 5);
        assert!(r.cut.is_none(), "CPU 档没有 GPU 分界点");
    }
}
