// 代码风格鸿蒙化
// USD 未涉及：性能账本只记帧时间与系统读数，不碰场景内容。
//! 性能账本（`ledger`）：每帧样本 → 分位数 / 掉帧 / 卡顿 / 交互响应 / FPS / CPU 占用 / 内存。
//!
//! 归 `geom23_kernel::stats` 的通用统计口径（产品侧只做时钟与进程读数采集）：
//!
//! - 滑窗 [`WINDOW`]：帧时间 / 渲染耗时 / 交互 / 各场景各留最近 600 个样本；
//! - 分位：[`crate::stats::Dist`] 取 P50 / P95 / P99 与 max，均值单独给（`avg`）；
//! - 掉帧（[`Ledger::drops`]）：首帧之后，`frame_ms > budget_ms` 的帧数（默认 [`DEFAULT_BUDGET_MS`]）；
//! - 卡顿（[`Ledger::hitches`]）：首帧之后，`frame_ms >= 2 × budget_ms` 的帧数；
//! - 启动到首帧（[`Ledger::startup_ms`]）：调用方在首帧出图时经 [`Ledger::mark_startup`] 喂墙钟毫秒；
//! - FPS（[`Ledger::fps`]）：首帧起每帧 `(t − t_prev)` 的均值取倒数（不算两帧之间的空档）；
//! - CPU（[`Ledger::cpu_pct`]）：两次 [`SystemReading::cpu_time_ns`] 增量 ÷ [`SystemReading::wall_ns`]
//!   增量 × 100（单核满载 = 100%）；
//! - 内存（[`Ledger::rss_bytes`]）：调用方喂的常驻内存字节数；
//! - GPU / 显存：[`Ledger::set_gpu`] 由上层喂，取不到给 `None` → 面板印 `--`。
//!
//! 本模块只收数、只算数：不读系统时钟、不碰平台 API，时间与进程读数由调用方经
//! [`SystemReading`] 传入。

use crate::stats::{Dist, Window};

/// 滑窗长度（帧）：`600` 帧 ≈ 60 fps 下 10 秒。
pub const WINDOW: usize = 600;

/// 默认预算（ms）：60 fps 一帧 16.7 ms。
pub const DEFAULT_BUDGET_MS: f32 = 16.7;

/// 当前帧所属场景（分场景统计帧时间的口径）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scene {
    /// 启动：首帧。
    Startup,
    /// 空闲：只有动画在跑。
    #[default]
    Idle,
    /// 拖拽平移。
    Drag,
    /// 滚轮缩放。
    Scale,
    /// 面板滚动 / 其它滚动。
    Scroll,
}

impl Scene {
    /// 全部场景（固定顺序：启动 → 空闲 → 拖拽 → 缩放 → 滚动）。
    pub const ALL: [Self; 5] = [
        Self::Startup,
        Self::Idle,
        Self::Drag,
        Self::Scale,
        Self::Scroll,
    ];

    /// 展示名（分场景行的标签用它）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Startup => "启动",
            Self::Idle => "空闲",
            Self::Drag => "拖拽",
            Self::Scale => "缩放",
            Self::Scroll => "滚动",
        }
    }

    /// 在 [`Scene::ALL`] 中的下标。
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|scene| *scene == self)
            .unwrap_or(1)
    }
}

/// 一帧的性能样本（由调用方每帧末提交一次）。
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameSample {
    /// 所属场景。
    pub scene: Scene,
    /// 帧间隔（`frameStart_n − frameStart_{n−1}`，ms；首帧为 0 不计入滑窗）。
    pub frame_ms: f32,
    /// 渲染耗时（合成 + 面板落笔，ms）。
    pub render_ms: f32,
    /// 交互响应（指针事件帧：`事件 → 本帧上屏完成`，ms；无交互帧为 `None`）。
    pub interaction_ms: Option<f32>,
    /// 该帧为出图新分配的字节数（没有出图记 0）。
    pub alloc_bytes: u64,
}

/// 提交样本时随帧采集的系统读数（平台相关的部分由调用方采集）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemReading {
    /// 进程累计 CPU 时间（纳秒）；取不到给 `None`。
    pub cpu_time_ns: Option<u64>,
    /// 进程常驻内存（字节）；取不到给 `None`。
    pub resident_bytes: Option<u64>,
    /// 单调墙钟（纳秒，只用于两次采样求差；起点任意）。
    pub wall_ns: u64,
}

/// 渲染步骤的一行（面板「渲染步骤（最近渲染帧）」用）。
#[derive(Clone, Debug, PartialEq)]
pub struct StepRow {
    /// 步骤名（如 `"05 合成"`）。
    pub name: String,
    /// 耗时（ms）。
    pub ms: f32,
    /// 是否成功（失败步骤面板标 `[失败]`）。
    pub ok: bool,
}

/// 本进程 CPU 占用采样（两次 `cpu_time_ns` 的增量 ÷ 墙钟增量）。
#[derive(Clone, Copy, Debug, Default)]
struct CpuSampler {
    last_cpu_ns: Option<u64>,
    last_wall_ns: Option<u64>,
    pct: Option<f32>,
}

impl CpuSampler {
    /// 取一次样本；与上次相隔太短（< 10 ms）不重算，沿用上次读数。
    fn sample(&mut self, wall_ns: u64, cpu_time_ns: Option<u64>) {
        let Some(cpu_ns) = cpu_time_ns else {
            self.pct = None;
            return;
        };
        if let (Some(prev_cpu), Some(prev_wall)) = (self.last_cpu_ns, self.last_wall_ns) {
            let wall = wall_ns.saturating_sub(prev_wall);
            if wall >= 10_000_000 {
                let used = cpu_ns.saturating_sub(prev_cpu);
                self.pct = Some((used as f32 / wall as f32) * 100.0);
                self.last_cpu_ns = Some(cpu_ns);
                self.last_wall_ns = Some(wall_ns);
            }
        } else {
            self.last_cpu_ns = Some(cpu_ns);
            self.last_wall_ns = Some(wall_ns);
        }
    }
}

/// 性能账本：滑窗账本 + 实时读数，一扇面板一份。
#[derive(Debug)]
pub struct Ledger {
    /// 首帧预算（ms），超过记掉帧。
    budget_ms: f32,
    /// 启动到首帧（ms）：`None` = 还没画过首帧。
    startup_ms: Option<f32>,
    /// 帧时间滑窗（ms）。
    frame_ms: Window,
    /// 渲染耗时滑窗（ms）。
    render_ms: Window,
    /// 交互响应滑窗（ms）。
    interaction_ms: Window,
    /// 各场景帧时间滑窗。
    scenes: [Window; 5],
    /// 首帧之后的帧数（掉帧 / 卡顿的分母口径）。
    frames: usize,
    /// 掉帧数（`frame_ms > budget_ms`）。
    drops: usize,
    /// 卡顿数（`frame_ms >= 2 × budget_ms`）。
    hitches: usize,
    /// 最近一帧新分配字节数。
    last_alloc_bytes: u64,
    /// 分配字节数滑窗累计（算均值用）。
    alloc_total: u64,
    /// 分配字节数样本数。
    alloc_count: usize,
    /// 最近一帧的渲染步骤。
    steps: Vec<StepRow>,
    /// 执行链那一行的文字（由调用方给）。
    chain_line: Option<String>,
    /// GPU 利用率（%，没有 GPU 链给 `None`）。
    gpu_pct: Option<f32>,
    /// 显存占用（字节，取不到给 `None`）。
    vram_bytes: Option<u64>,
    /// 进程 CPU 占用采样。
    cpu: CpuSampler,
    /// 进程常驻内存（字节）。
    rss_bytes: Option<u64>,
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

impl Ledger {
    /// 新账本：预算取 [`DEFAULT_BUDGET_MS`]。
    #[must_use]
    pub fn new() -> Self {
        Self::with_budget_ms(DEFAULT_BUDGET_MS)
    }

    /// 新账本：自定义首帧预算（ms）。
    #[must_use]
    pub fn with_budget_ms(budget_ms: f32) -> Self {
        Self {
            budget_ms,
            startup_ms: None,
            frame_ms: Window::new(WINDOW),
            render_ms: Window::new(WINDOW),
            interaction_ms: Window::new(WINDOW),
            scenes: std::array::from_fn(|_| Window::new(WINDOW)),
            frames: 0,
            drops: 0,
            hitches: 0,
            last_alloc_bytes: 0,
            alloc_total: 0,
            alloc_count: 0,
            steps: Vec::new(),
            chain_line: None,
            gpu_pct: None,
            vram_bytes: None,
            cpu: CpuSampler::default(),
            rss_bytes: None,
        }
    }

    /// 记下「首帧已出图」的墙钟毫秒（从调用方建账本时刻算起；只认第一次调用）。
    pub fn mark_startup(&mut self, elapsed_ms: f32) {
        if self.startup_ms.is_none() {
            self.startup_ms = Some(elapsed_ms);
        }
    }

    /// 启动到首帧（ms）；还没画过首帧给 `None`。
    #[must_use]
    pub fn startup_ms(&self) -> Option<f32> {
        self.startup_ms
    }

    /// 首帧预算（ms）。
    #[must_use]
    pub fn budget_ms(&self) -> f32 {
        self.budget_ms
    }

    /// 报一帧样本：首帧（`frame_ms <= 0`）只计帧数（作为场景样本进分场景窗口），不计掉帧；
    /// 其余进滑窗（超 [`WINDOW`] 丢最旧）。同时按 [`SystemReading`] 采一次 CPU / 内存读数。
    pub fn submit(&mut self, sample: FrameSample, reading: SystemReading) {
        self.scenes[sample.scene.index()].push(f64::from(sample.frame_ms));
        if sample.frame_ms > 0.0 {
            self.frame_ms.push(f64::from(sample.frame_ms));
            self.render_ms.push(f64::from(sample.render_ms));
            self.frames += 1;
            if sample.frame_ms > self.budget_ms {
                self.drops += 1;
            }
            if sample.frame_ms >= self.budget_ms * 2.0 {
                self.hitches += 1;
            }
        }
        if let Some(ms) = sample.interaction_ms {
            self.interaction_ms.push(f64::from(ms));
        }
        self.last_alloc_bytes = sample.alloc_bytes;
        if sample.alloc_bytes > 0 {
            self.alloc_total = self.alloc_total.saturating_add(sample.alloc_bytes);
            self.alloc_count += 1;
        }
        self.cpu.sample(reading.wall_ns, reading.cpu_time_ns);
        self.rss_bytes = reading.resident_bytes;
    }

    /// 记下最近一帧的渲染步骤（面板「渲染步骤（最近渲染帧）」用）。
    pub fn set_steps(&mut self, steps: Vec<StepRow>) {
        self.steps = steps;
    }

    /// 最近一帧的渲染步骤。
    #[must_use]
    pub fn steps(&self) -> &[StepRow] {
        &self.steps
    }

    /// 记下执行链那一行（如 `"CPU 软件合成 ｜ geom23_studio"`）。
    pub fn set_chain_line(&mut self, line: impl Into<String>) {
        self.chain_line = Some(line.into());
    }

    /// 执行链那一行；没设过给 `None`。
    #[must_use]
    pub fn chain_line(&self) -> Option<&str> {
        self.chain_line.as_deref()
    }

    /// 报 GPU 读数（利用率 %、显存字节）；当前链路没有 GPU 就给 `(None, None)`。
    pub fn set_gpu(&mut self, utilization_pct: Option<f32>, vram_bytes: Option<u64>) {
        self.gpu_pct = utilization_pct;
        self.vram_bytes = vram_bytes;
    }

    /// GPU 利用率（%）。
    #[must_use]
    pub fn gpu_pct(&self) -> Option<f32> {
        self.gpu_pct
    }

    /// 显存占用（字节）。
    #[must_use]
    pub fn vram_bytes(&self) -> Option<u64> {
        self.vram_bytes
    }

    /// 进程 CPU 占用（%，单核满载 = 100%）；取不到给 `None`。
    #[must_use]
    pub fn cpu_pct(&self) -> Option<f32> {
        self.cpu.pct
    }

    /// 进程常驻内存（字节）；取不到给 `None`。
    #[must_use]
    pub fn rss_bytes(&self) -> Option<u64> {
        self.rss_bytes
    }

    /// 帧时间分位（最近 [`WINDOW`] 帧，不含首帧）。
    #[must_use]
    pub fn frame_dist(&self) -> Option<Dist> {
        self.frame_ms.dist()
    }

    /// 渲染耗时分位（最近 [`WINDOW`] 帧）。
    #[must_use]
    pub fn render_dist(&self) -> Option<Dist> {
        self.render_ms.dist()
    }

    /// 交互响应分位（最近 [`WINDOW`] 次交互）。
    #[must_use]
    pub fn interaction_dist(&self) -> Option<Dist> {
        self.interaction_ms.dist()
    }

    /// 某场景的帧时间分位（该场景还没样本给 `None`）。
    #[must_use]
    pub fn scene_dist(&self, scene: Scene) -> Option<Dist> {
        self.scenes.get(scene.index()).and_then(Window::dist)
    }

    /// 帧时间样本数（最近 [`WINDOW`] 帧窗口内的个数）。
    #[must_use]
    pub fn frame_samples(&self) -> usize {
        self.frame_ms.len()
    }

    /// 掉帧数（首帧之后，`frame_ms > budget_ms`）。
    #[must_use]
    pub fn drops(&self) -> usize {
        self.drops
    }

    /// 卡顿数（首帧之后，`frame_ms >= 2 × budget_ms`）。
    #[must_use]
    pub fn hitches(&self) -> usize {
        self.hitches
    }

    /// 首帧之后的帧数。
    #[must_use]
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// FPS：首帧起每帧 `(t − t_prev)` 的均值取倒数（还没帧给 `None`）。
    #[must_use]
    pub fn fps(&self) -> Option<f32> {
        let dist = self.frame_dist()?;
        if dist.avg > 0.0 {
            Some((1000.0 / dist.avg) as f32)
        } else {
            None
        }
    }

    /// 最近一帧为出图新分配的字节数。
    #[must_use]
    pub fn last_alloc_bytes(&self) -> u64 {
        self.last_alloc_bytes
    }

    /// 分配字节数窗口均值（没有样本给 0）。
    #[must_use]
    pub fn avg_alloc_bytes(&self) -> u64 {
        if self.alloc_count == 0 {
            0
        } else {
            self.alloc_total / self.alloc_count as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading() -> SystemReading {
        SystemReading::default()
    }

    #[test]
    fn drops_and_hitches_count_only_non_first_frames() {
        let mut ledger = Ledger::with_budget_ms(16.0);
        let sample = |frame_ms: f32| FrameSample {
            scene: Scene::Idle,
            frame_ms,
            ..Default::default()
        };
        ledger.submit(sample(0.0), reading());
        ledger.submit(sample(10.0), reading());
        ledger.submit(sample(20.0), reading());
        ledger.submit(sample(40.0), reading());
        assert_eq!(ledger.frames(), 3);
        assert_eq!(ledger.frame_samples(), 3);
        assert_eq!(ledger.drops(), 2);
        assert_eq!(ledger.hitches(), 1);
        let fps = ledger.fps().expect("有帧就有 fps");
        let expected = 1000.0 / ((10.0 + 20.0 + 40.0) / 3.0);
        assert!((fps - expected as f32).abs() < 1e-3, "fps = {fps}");
    }

    #[test]
    fn scene_and_interaction_windows_are_separate() {
        let mut ledger = Ledger::new();
        ledger.submit(
            FrameSample {
                scene: Scene::Startup,
                frame_ms: 0.0,
                ..Default::default()
            },
            reading(),
        );
        ledger.submit(
            FrameSample {
                scene: Scene::Drag,
                frame_ms: 20.0,
                interaction_ms: Some(30.0),
                alloc_bytes: 100,
                ..Default::default()
            },
            reading(),
        );
        assert_eq!(
            ledger.scene_dist(Scene::Startup).map(|d| d.count),
            Some(1)
        );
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
        ledger.mark_startup(12.5);
        assert_eq!(ledger.startup_ms(), Some(12.5));
        ledger.mark_startup(99.0);
        assert_eq!(ledger.startup_ms(), Some(12.5), "只认第一次");

        for _ in 0..(WINDOW + 10) {
            ledger.submit(
                FrameSample {
                    scene: Scene::Idle,
                    frame_ms: 8.0,
                    ..Default::default()
                },
                reading(),
            );
        }
        assert_eq!(ledger.frame_samples(), WINDOW, "滑窗不超 WINDOW 帧");
    }

    #[test]
    fn cpu_sampler_needs_two_readings_ten_ms_apart() {
        let mut ledger = Ledger::new();
        ledger.submit(
            FrameSample {
                scene: Scene::Idle,
                frame_ms: 8.0,
                ..Default::default()
            },
            SystemReading {
                cpu_time_ns: Some(1_000_000),
                resident_bytes: Some(4096),
                wall_ns: 0,
            },
        );
        assert_eq!(ledger.cpu_pct(), None, "首次采样只记起点");
        assert_eq!(ledger.rss_bytes(), Some(4096));
        ledger.submit(
            FrameSample {
                scene: Scene::Idle,
                frame_ms: 8.0,
                ..Default::default()
            },
            SystemReading {
                cpu_time_ns: Some(6_000_000),
                resident_bytes: Some(8192),
                wall_ns: 10_000_000,
            },
        );
        let pct = ledger.cpu_pct().expect("第二次采样有读数");
        assert!((pct - 50.0).abs() < 1e-3, "pct = {pct}");
        // 取不到 CPU 读数 → None（不沿用旧值）。
        ledger.submit(
            FrameSample {
                scene: Scene::Idle,
                frame_ms: 8.0,
                ..Default::default()
            },
            SystemReading {
                cpu_time_ns: None,
                resident_bytes: None,
                wall_ns: 20_000_000,
            },
        );
        assert_eq!(ledger.cpu_pct(), None);
        assert_eq!(ledger.rss_bytes(), None);
    }

    #[test]
    fn gpu_and_chain_line_are_optional() {
        let mut ledger = Ledger::new();
        assert_eq!(ledger.chain_line(), None);
        assert_eq!(ledger.gpu_pct(), None);
        ledger.set_chain_line("CPU 软件合成");
        ledger.set_gpu(Some(42.0), Some(1024));
        assert_eq!(ledger.chain_line(), Some("CPU 软件合成"));
        assert_eq!(ledger.gpu_pct(), Some(42.0));
        assert_eq!(ledger.vram_bytes(), Some(1024));
        ledger.set_gpu(None, None);
        assert_eq!(ledger.gpu_pct(), None);
        assert_eq!(ledger.vram_bytes(), None);
    }
}