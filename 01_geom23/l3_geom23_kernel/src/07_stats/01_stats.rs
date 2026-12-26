//! 统计（`kernel.md` §4 `stats`、§5 帧预算 / §16 第四期）。
//!
//! 文档口径：
//! - 帧预算按刷新率算（60Hz 16.6ms，120Hz 8.3ms），**超出时由 `stats` 记录，不跳过阶段**；
//! - 统计「各阶段、各任务」的耗时；
//! - 阶段与耗时形状直接复用契约 `frame::StageTiming`，与性能面板 / step_log 同口径。
//!
//! 本模块只收数、只算数：不读时钟（时间由调用方给毫秒），不决定要不要降级。
//! 一份 [`Stats`] 里同时有「逐帧样本」与「累计均值」，后者直接喂性能面板。

use geom23_contracts::frame::StageTiming;

use crate::frame::{Stage, StageExt, STAGES};

/// 阶段数（契约 `StageKind` 八段）。
const STAGE_COUNT: usize = 8;

/// 单阶段累计量。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageStat {
    /// 采样帧数。
    pub samples: u64,
    /// 累计耗时，毫秒。
    pub total_ms: f64,
    /// 单帧最大耗时，毫秒。
    pub max_ms: f64,
}

impl StageStat {
    /// 平均耗时（毫秒），没样本时 0。
    pub fn avg_ms(&self) -> f64 {
        if self.samples == 0 {
            0.0
        } else {
            self.total_ms / self.samples as f64
        }
    }

    fn record(&mut self, elapsed_ms: f64) {
        let elapsed_ms = if elapsed_ms.is_finite() {
            elapsed_ms.max(0.0)
        } else {
            0.0
        };
        self.samples += 1;
        self.total_ms += elapsed_ms;
        if elapsed_ms > self.max_ms {
            self.max_ms = elapsed_ms;
        }
    }
}

/// 单任务累计量（按名字聚合）。
#[derive(Clone, Debug, PartialEq)]
pub struct TaskStat {
    /// 任务名。
    pub name: String,
    /// 采样次数。
    pub samples: u64,
    /// 累计耗时，毫秒。
    pub total_ms: f64,
    /// 单次最大耗时，毫秒。
    pub max_ms: f64,
}

impl TaskStat {
    /// 平均耗时（毫秒）。
    pub fn avg_ms(&self) -> f64 {
        if self.samples == 0 {
            0.0
        } else {
            self.total_ms / self.samples as f64
        }
    }
}

/// 一帧的汇总（性能面板吃这个）。
#[derive(Clone, Debug, PartialEq)]
pub struct FrameSummary {
    /// 帧号。
    pub frame_index: u64,
    /// 本帧各阶段耗时（契约 `StageTiming`，按执行顺序）。
    pub timings: Vec<StageTiming>,
    /// 各阶段累计均值（毫秒），下标即 [`STAGES`] 下标。
    pub stage_avg_ms: [f64; STAGE_COUNT],
    /// 本帧总耗时，毫秒。
    pub total_ms: f64,
    /// 帧预算，毫秒。
    pub budget_ms: f64,
    /// 是否超预算。
    pub over_budget: bool,
}

/// 各阶段、各任务的耗时统计。
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    stages: [StageStat; STAGE_COUNT],
    jobs: Vec<TaskStat>,
    budget_ms: f64,
    frames: u64,
    over_budget_frames: u64,
    last_total_ms: f64,
}

impl Default for Stats {
    fn default() -> Self {
        Self::new(16.666)
    }
}

impl Stats {
    /// 以帧预算（毫秒）新建。
    pub fn new(budget_ms: f64) -> Self {
        Self {
            stages: [StageStat::default(); STAGE_COUNT],
            jobs: Vec::new(),
            budget_ms: if budget_ms > 0.0 { budget_ms } else { 16.666 },
            frames: 0,
            over_budget_frames: 0,
            last_total_ms: 0.0,
        }
    }

    /// 帧预算（毫秒）。
    pub fn budget_ms(&self) -> f64 {
        self.budget_ms
    }

    /// 换预算（窗口改刷新率时调）。
    pub fn set_budget_ms(&mut self, budget_ms: f64) {
        if budget_ms > 0.0 {
            self.budget_ms = budget_ms;
        }
    }

    /// 记一次阶段耗时（契约 `StageTiming` 直接喂进来）。
    pub fn record_stage(&mut self, timing: &StageTiming) {
        self.stages[timing.kind.index()].record(timing.elapsed_ms);
    }

    /// 记一批阶段耗时（[`crate::schedule::Scheduler::run_plan`] 的回执直接喂进来）。
    pub fn record_stages(&mut self, timings: &[StageTiming]) {
        for timing in timings {
            self.record_stage(timing);
        }
    }

    /// 记一次任务耗时（任务名聚合）。
    pub fn record_task(&mut self, name: &str, elapsed_ms: f64) {
        let elapsed_ms = if elapsed_ms.is_finite() {
            elapsed_ms.max(0.0)
        } else {
            0.0
        };
        if let Some(stat) = self.jobs.iter_mut().find(|stat| stat.name == name) {
            stat.samples += 1;
            stat.total_ms += elapsed_ms;
            if elapsed_ms > stat.max_ms {
                stat.max_ms = elapsed_ms;
            }
            return;
        }
        self.jobs.push(TaskStat {
            name: name.to_string(),
            samples: 1,
            total_ms: elapsed_ms,
            max_ms: elapsed_ms,
        });
    }

    /// 收一帧：给帧号、总耗时与本帧各阶段耗时，返回本帧汇总（超预算只记账，不影响后续阶段）。
    pub fn end_frame(
        &mut self,
        frame_index: u64,
        total_ms: f64,
        timings: &[StageTiming],
    ) -> FrameSummary {
        let total_ms = if total_ms.is_finite() {
            total_ms.max(0.0)
        } else {
            0.0
        };
        self.frames += 1;
        self.last_total_ms = total_ms;
        let over_budget = total_ms > self.budget_ms;
        if over_budget {
            self.over_budget_frames += 1;
        }
        let mut stage_avg_ms = [0.0; STAGE_COUNT];
        for stage in STAGES {
            stage_avg_ms[stage.index()] = self.stages[stage.index()].avg_ms();
        }
        FrameSummary {
            frame_index,
            timings: timings.to_vec(),
            stage_avg_ms,
            total_ms,
            budget_ms: self.budget_ms,
            over_budget,
        }
    }

    /// 某阶段的累计量。
    pub fn stage(&self, stage: Stage) -> StageStat {
        self.stages[stage.index()]
    }

    /// 某任务的累计量。
    pub fn task(&self, name: &str) -> Option<&TaskStat> {
        self.jobs.iter().find(|stat| stat.name == name)
    }

    /// 所有任务累计量（按累计耗时降序，性能面板取前几名）。
    pub fn tasks_by_cost(&self) -> Vec<&TaskStat> {
        let mut stats: Vec<&TaskStat> = self.jobs.iter().collect();
        stats.sort_by(|left, right| right.total_ms.total_cmp(&left.total_ms));
        stats
    }

    /// 统计过的帧数。
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// 超预算的帧数。
    pub fn over_budget_frames(&self) -> u64 {
        self.over_budget_frames
    }

    /// 上一帧总耗时（毫秒）。
    pub fn last_total_ms(&self) -> f64 {
        self.last_total_ms
    }

    /// 全阶段累计均值合计（毫秒）。
    pub fn stages_total_avg_ms(&self) -> f64 {
        STAGES
            .iter()
            .map(|stage| self.stages[stage.index()].avg_ms())
            .sum()
    }
}

/// 一组耗时样本的分位与极值（最近秩分位：升序后取 `(n − 1)·q` 下标）。
///
/// 性能面板常用档：均值、P50、P95、P99、最大；全仓只算这一份（产品侧不再自留分位公式）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dist {
    /// 样本数。
    pub count: usize,
    /// 均值。
    pub avg: f64,
    /// P50。
    pub p50: f64,
    /// P95。
    pub p95: f64,
    /// P99。
    pub p99: f64,
    /// 最大值。
    pub max: f64,
}

impl Dist {
    /// 从样本切片算分位；空切片返回 `None`。
    #[must_use]
    pub fn from_samples(samples: &[f64]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let mut sorted = samples.to_vec();
        sorted.sort_by(f64::total_cmp);
        let count = sorted.len();
        Some(Self {
            count,
            avg: sorted.iter().sum::<f64>() / count as f64,
            p50: percentile(&sorted, 0.50),
            p95: percentile(&sorted, 0.95),
            p99: percentile(&sorted, 0.99),
            max: sorted[count - 1],
        })
    }
}

/// 最近秩分位：`sorted` 已升序，`q ∈ [0,1]`；下标向下取整（`(n − 1) × q`）。
fn percentile(sorted: &[f64], q: f64) -> f64 {
    let index = ((sorted.len() - 1) as f64 * q) as usize;
    sorted[index.min(sorted.len() - 1)]
}

/// 固定容量滑窗：只留最近 `capacity` 个样本（超了丢最旧），分位按当前窗口算。
///
/// 帧时间 / 渲染耗时 / 交互响应 / 分场景耗时等指标各持一扇；`push` 是 O(1) 摊还（满了整体左移一位）。
#[derive(Clone, Debug)]
pub struct Window {
    capacity: usize,
    samples: Vec<f64>,
}

impl Window {
    /// 新滑窗：容量至少 1。
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            samples: Vec::with_capacity(capacity),
        }
    }

    /// 压入一个样本（超容量丢最旧）。
    pub fn push(&mut self, value: f64) {
        if self.samples.len() == self.capacity {
            self.samples.remove(0);
        }
        self.samples.push(value);
    }

    /// 当前窗口内的样本（最旧 → 最新）。
    #[must_use]
    pub fn samples(&self) -> &[f64] {
        &self.samples
    }

    /// 窗口内样本数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// 窗口是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// 窗口容量。
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// 当前窗口的分位（空窗给 `None`）。
    #[must_use]
    pub fn dist(&self) -> Option<Dist> {
        Dist::from_samples(&self.samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timing(stage: Stage, elapsed_ms: f64) -> StageTiming {
        StageTiming {
            kind: stage,
            elapsed_ms,
        }
    }

    #[test]
    fn stage_averages_and_max_are_tracked() {
        let mut stats = Stats::new(16.666);
        stats.record_stage(&timing(Stage::Layout, 2.0));
        stats.record_stage(&timing(Stage::Layout, 4.0));
        let stat = stats.stage(Stage::Layout);
        assert_eq!(stat.samples, 2);
        assert!((stat.avg_ms() - 3.0).abs() < 1e-9);
        assert_eq!(stat.max_ms, 4.0);

        // 非法耗时按 0 记，不污染均值
        stats.record_stage(&timing(Stage::Composite, f64::NAN));
        assert_eq!(stats.stage(Stage::Composite).samples, 1);
        assert_eq!(stats.stage(Stage::Composite).avg_ms(), 0.0);
    }

    #[test]
    fn record_stages_takes_the_contract_timing_shape() {
        let mut stats = Stats::new(16.666);
        stats.record_stages(&[timing(Stage::DrainInput, 1.0), timing(Stage::Present, 0.5)]);
        assert_eq!(stats.stage(Stage::DrainInput).samples, 1);
        assert_eq!(stats.stage(Stage::Present).samples, 1);
        assert!((stats.stages_total_avg_ms() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn budget_overflow_is_counted_not_blocking() {
        let mut stats = Stats::new(16.666);
        let ok = stats.end_frame(1, 10.0, &[]);
        assert!(!ok.over_budget);
        let over = stats.end_frame(2, 20.0, &[]);
        assert!(over.over_budget, "超预算要标出来");
        assert_eq!(over.budget_ms, 16.666);
        assert_eq!(stats.frames(), 2);
        assert_eq!(stats.over_budget_frames(), 1);
        assert_eq!(stats.last_total_ms(), 20.0);
    }

    #[test]
    fn jobs_aggregate_by_name_and_sort_by_cost() {
        let mut stats = Stats::new(16.666);
        stats.record_task("decode", 5.0);
        stats.record_task("decode", 3.0);
        stats.record_task("parse", 12.0);

        let decode = stats.task("decode").expect("有记录");
        assert_eq!(decode.samples, 2);
        assert!((decode.avg_ms() - 4.0).abs() < 1e-9);
        assert_eq!(decode.max_ms, 5.0);

        let order: Vec<&str> = stats
            .tasks_by_cost()
            .iter()
            .map(|stat| stat.name.as_str())
            .collect();
        assert_eq!(order, vec!["parse", "decode"], "贵的在前，面板好取");
        assert!(stats.task("missing").is_none());
    }

    #[test]
    fn summary_carries_per_stage_average_in_doc_order() {
        let mut stats = Stats::new(8.333);
        let mut timings = Vec::new();
        for stage in STAGES {
            let timing = timing(stage, 1.0);
            stats.record_stage(&timing);
            timings.push(timing);
        }
        let summary = stats.end_frame(7, 5.0, &timings);
        assert_eq!(summary.frame_index, 7);
        assert_eq!(summary.timings.len(), 8, "契约八段");
        assert_eq!(
            summary.stage_avg_ms, [1.0; 8],
            "下标即 StageKind 顺序（drain_input … present）"
        );
        assert!(!summary.over_budget);
    }
}
