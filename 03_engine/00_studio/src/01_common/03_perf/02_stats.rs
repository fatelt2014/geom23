// 代码风格鸿蒙化
// USD 未涉及：性能账本只记帧时间与系统读数，不碰 USD 场景。
//! 引擎侧性能账本适配：**滑窗 / 分位 / 掉帧 / 卡顿 / FPS / 分配均值 / CPU 占用算法全部在
//! `geom23_kernel::ledger`**；本文件只做两件事：
//!
//! 1. 采集系统读数：建账本时刻 `Instant::now()`（首帧启动耗时、单调墙钟）与
//!    `geom23_platform::process::{process_cpu_time_ns, process_resident_bytes}`，每帧经
//!    [`geom23_kernel::ledger::SystemReading`] 喂给 SDK 账本；
//! 2. 面板读数窄化：SDK 分位数是 `f64`，面板排版按 `f32`（[`Dist`] 适配壳，转发 SDK 计算）。
//!
//! 对外类型 [`FrameSample`] / [`StepRow`] / [`Scene`] / [`WINDOW`] / [`DEFAULT_BUDGET_MS`] 直接再导出 SDK。

use std::time::Instant;

use geom23_kernel::ledger as sdk;
use geom23_platform::process::{process_cpu_time_ns, process_resident_bytes};

pub use geom23_kernel::ledger::{FrameSample, Scene, StepRow, DEFAULT_BUDGET_MS, WINDOW};

/// 分位数分布（面板口径 `f32`：`count` 个样本的 P50 / P95 / P99 / 最大值与均值）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dist {
    /// 样本个数。
    pub count: usize,
    /// 平均值。
    pub avg: f32,
    /// 中位数（nearest-rank）。
    pub p50: f32,
    /// 第 95 百分位（nearest-rank）。
    pub p95: f32,
    /// 第 99 百分位（nearest-rank）。
    pub p99: f32,
    /// 最大值。
    pub max: f32,
}

impl Dist {
    /// 按样本切片算分布（空切片给 `None`）；分位算法归 `geom23_kernel::stats::Dist`。
    #[must_use]
    pub fn from_samples(samples: &[f32]) -> Option<Self> {
        let wide: Vec<f64> = samples.iter().map(|&sample| f64::from(sample)).collect();
        geom23_kernel::stats::Dist::from_samples(&wide).map(Self::from_sdk)
    }

    /// SDK `f64` 分布 → 面板 `f32` 适配。
    fn from_sdk(dist: geom23_kernel::stats::Dist) -> Self {
        Self {
            count: dist.count,
            avg: dist.avg as f32,
            p50: dist.p50 as f32,
            p95: dist.p95 as f32,
            p99: dist.p99 as f32,
            max: dist.max as f32,
        }
    }
}

/// 引擎性能账本：SDK [`sdk::Ledger`] + 建账本时刻（采集启动耗时与单调墙钟）。
#[derive(Debug)]
pub struct Ledger {
    /// 通用滑窗账本与读数（算法在 `geom23_kernel::ledger`）。
    inner: sdk::Ledger,
    /// 建账本时刻：`mark_startup` 算启动到首帧；`elapsed().as_nanos()` 作单调墙钟喂 CPU 采样。
    started: Instant,
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

impl Ledger {
    /// 新账本：预算取 [`DEFAULT_BUDGET_MS`]，从此刻开始计「启动到首帧」。
    #[must_use]
    pub fn new() -> Self {
        Self::with_budget_ms(DEFAULT_BUDGET_MS)
    }

    /// 新账本：自定义首帧预算（ms）。
    #[must_use]
    pub fn with_budget_ms(budget_ms: f32) -> Self {
        Self {
            inner: sdk::Ledger::with_budget_ms(budget_ms),
            started: Instant::now(),
        }
    }

    /// 记下「首帧已出图」：从建账本到现在的墙钟毫秒（只认第一次调用）。
    pub fn mark_startup(&mut self) {
        let elapsed_ms = self.started.elapsed().as_secs_f32() * 1000.0;
        self.inner.mark_startup(elapsed_ms);
    }

    /// 提交一帧样本：采集进程 CPU / 常驻内存读数与单调墙钟，交 SDK 账本统计。
    pub fn submit(&mut self, sample: FrameSample) {
        let wall_ns = u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.inner.submit(
            sample,
            sdk::SystemReading {
                cpu_time_ns: process_cpu_time_ns(),
                resident_bytes: process_resident_bytes(),
                wall_ns,
            },
        );
    }

    /// 启动到首帧（ms）；还没画过首帧给 `None`。
    #[must_use]
    pub fn startup_ms(&self) -> Option<f32> {
        self.inner.startup_ms()
    }

    /// 首帧预算（ms）。
    #[must_use]
    pub fn budget_ms(&self) -> f32 {
        self.inner.budget_ms()
    }

    /// 记下最近一帧的渲染步骤。
    pub fn set_steps(&mut self, steps: Vec<StepRow>) {
        self.inner.set_steps(steps);
    }

    /// 最近一帧的渲染步骤。
    #[must_use]
    pub fn steps(&self) -> &[StepRow] {
        self.inner.steps()
    }

    /// 记下执行链那一行。
    pub fn set_chain_line(&mut self, line: impl Into<String>) {
        self.inner.set_chain_line(line);
    }

    /// 执行链那一行；没设过给 `None`。
    #[must_use]
    pub fn chain_line(&self) -> Option<&str> {
        self.inner.chain_line()
    }

    /// 报 GPU 读数（利用率 %、显存字节）；取不到给 `(None, None)`。
    pub fn set_gpu(&mut self, utilization_pct: Option<f32>, vram_bytes: Option<u64>) {
        self.inner.set_gpu(utilization_pct, vram_bytes);
    }

    /// GPU 利用率（%）。
    #[must_use]
    pub fn gpu_pct(&self) -> Option<f32> {
        self.inner.gpu_pct()
    }

    /// 显存占用（字节）。
    #[must_use]
    pub fn vram_bytes(&self) -> Option<u64> {
        self.inner.vram_bytes()
    }

    /// 进程 CPU 占用（%，单核满载 = 100%）。
    #[must_use]
    pub fn cpu_pct(&self) -> Option<f32> {
        self.inner.cpu_pct()
    }

    /// 进程常驻内存（字节）。
    #[must_use]
    pub fn rss_bytes(&self) -> Option<u64> {
        self.inner.rss_bytes()
    }

    /// 帧时间分位（最近 [`WINDOW`] 帧，不含首帧）。
    #[must_use]
    pub fn frame_dist(&self) -> Option<Dist> {
        self.inner.frame_dist().map(Dist::from_sdk)
    }

    /// 渲染耗时分位（最近 [`WINDOW`] 帧）。
    #[must_use]
    pub fn render_dist(&self) -> Option<Dist> {
        self.inner.render_dist().map(Dist::from_sdk)
    }

    /// 交互响应分位（最近 [`WINDOW`] 次交互）。
    #[must_use]
    pub fn interaction_dist(&self) -> Option<Dist> {
        self.inner.interaction_dist().map(Dist::from_sdk)
    }

    /// 某场景的帧时间分位。
    #[must_use]
    pub fn scene_dist(&self, scene: Scene) -> Option<Dist> {
        self.inner.scene_dist(scene).map(Dist::from_sdk)
    }

    /// 帧时间样本数（滑窗内）。
    #[must_use]
    pub fn frame_samples(&self) -> usize {
        self.inner.frame_samples()
    }

    /// 掉帧数（首帧之后，`frame_ms > budget_ms`）。
    #[must_use]
    pub fn drops(&self) -> usize {
        self.inner.drops()
    }

    /// 卡顿数（首帧之后，`frame_ms >= 2 × budget_ms`）。
    #[must_use]
    pub fn hitches(&self) -> usize {
        self.inner.hitches()
    }

    /// 首帧之后的帧数。
    #[must_use]
    pub fn frames(&self) -> usize {
        self.inner.frames()
    }

    /// FPS：首帧起每帧间隔均值取倒数。
    #[must_use]
    pub fn fps(&self) -> Option<f32> {
        self.inner.fps()
    }

    /// 最近一帧为出图新分配的字节数。
    #[must_use]
    pub fn last_alloc_bytes(&self) -> u64 {
        self.inner.last_alloc_bytes()
    }

    /// 分配字节数窗口均值。
    #[must_use]
    pub fn avg_alloc_bytes(&self) -> u64 {
        self.inner.avg_alloc_bytes()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_uses_nearest_rank() {
        let samples: Vec<f32> = (1..=100).map(|v| v as f32).collect();
        let dist = Dist::from_samples(&samples).expect("有样本");
        assert_eq!(dist.count, 100);
        assert_eq!(dist.p50, 50.0);
        assert_eq!(dist.p95, 95.0);
        assert_eq!(dist.p99, 99.0);
        assert_eq!(dist.max, 100.0);
        assert!((dist.avg - 50.5).abs() < 1e-3);
    }

    #[test]
    fn drops_and_hitches_count_only_non_first_frames() {
        let mut ledger = Ledger::with_budget_ms(16.0);
        let sample = |frame_ms: f32| FrameSample {
            scene: Scene::Idle,
            frame_ms,
            ..Default::default()
        };
        ledger.submit(sample(0.0)); // 首帧：不进滑窗、不算掉帧
        ledger.submit(sample(10.0));
        ledger.submit(sample(20.0)); // > 16 → 掉帧
        ledger.submit(sample(40.0)); // >= 32 → 掉帧 + 卡顿
        assert_eq!(ledger.frames(), 3);
        assert_eq!(ledger.frame_samples(), 3);
        assert_eq!(ledger.drops(), 2);
        assert_eq!(ledger.hitches(), 1);
        let fps = ledger.fps().expect("有帧就有 fps");
        let expected = 1000.0 / ((10.0 + 20.0 + 40.0) / 3.0);
        assert!((fps - expected).abs() < 1e-3, "fps = {fps}");
    }

    #[test]
    fn scene_and_interaction_windows_are_separate() {
        let mut ledger = Ledger::new();
        ledger.submit(FrameSample {
            scene: Scene::Startup,
            frame_ms: 0.0,
            ..Default::default()
        });
        ledger.submit(FrameSample {
            scene: Scene::Drag,
            frame_ms: 20.0,
            interaction_ms: Some(30.0),
            alloc_bytes: 100,
            ..Default::default()
        });
        assert_eq!(ledger.scene_dist(Scene::Startup).map(|d| d.count), Some(1));
        assert_eq!(ledger.scene_dist(Scene::Drag).map(|d| d.max), Some(20.0));
        assert_eq!(ledger.scene_dist(Scene::Scale), None);
        assert_eq!(ledger.interaction_dist().map(|d| d.max), Some(30.0));
        assert_eq!(ledger.last_alloc_bytes(), 100);
        assert_eq!(ledger.avg_alloc_bytes(), 100);
    }

    #[test]
    fn startup_and_sliding_window() {
        let mut ledger = Ledger::new();
        assert!(ledger.startup_ms().is_none());
        ledger.mark_startup();
        let startup = ledger.startup_ms().expect("已记启动");
        assert!(startup >= 0.0);
        ledger.mark_startup();
        assert_eq!(ledger.startup_ms(), Some(startup), "只认第一次");

        for _ in 0..(WINDOW + 10) {
            ledger.submit(FrameSample {
                scene: Scene::Idle,
                frame_ms: 8.0,
                ..Default::default()
            });
        }
        assert_eq!(ledger.frame_samples(), WINDOW, "滑窗不超 WINDOW 帧");
    }

    #[test]
    fn cpu_and_memory_readings_do_not_panic() {
        let mut ledger = Ledger::new();
        ledger.submit(FrameSample {
            scene: Scene::Idle,
            frame_ms: 8.0,
            ..Default::default()
        });
        // 具体数值依赖系统：只要求不崩、要么 None 要么正数。
        if let Some(pct) = ledger.cpu_pct() {
            assert!(pct >= 0.0, "CPU 占用应非负：{pct}");
        }
        if let Some(rss) = ledger.rss_bytes() {
            assert!(rss > 0, "常驻内存应大于 0：{rss}");
        }
    }
}
