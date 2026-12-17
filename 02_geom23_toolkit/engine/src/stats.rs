// USD 符合性待核：未过契约 §21 三闸
//! 是什么：运行时遥测汇总：帧耗时、CPU、内存、GPU、FPS。
//! 参数和返回：Telemetry；StatsCollector 的 begin_frame/end_frame；Tone 配色。
//! 一般用法：全项目唯一的数字出口，面板只读这里。
//! 用在案例：3D 案例 性能面板
//! 公式：FPS = 1e9 / 平均帧时长（ns）；指数平均 m_t = α·x_t + (1−α)·m_{t−1}，α = 2/(n+1)
//! 符号：x_t 本次采样；m 平滑值；α 平滑系数；n 窗口长度
//! 核心思想：原始样本进环形窗口算分位，面板读数用指数平均防数字跳；全项目唯一数字出口，避免各面板各算一套导致互相矛盾

use std::time::Duration;

use geom23_core::time::framestat::{DEFAULT_WINDOW, FrameStats, FrameSummary};
use geom23_core::view::Driver;
use geom23_platform::info::cpu::{CpuInfo, CpuSampler};
use geom23_platform::info::memory::MemorySampler;
use geom23_platform::time;
use geom23_platform::window::{
    FRAME_STAGES, FrameTiming, PresentMode, STAGE_LOGIC, STAGE_PAINT, STAGE_PRESENT, STAGE_WAIT,
};

use crate::config::EngineConfig;
use crate::render_state::RenderState;

#[cfg(feature = "gpu")]
use geom23_gpu::info::{GpuInfoProvider, SystemGpuProvider};

/// `Telemetry` 的最短刷新间隔（10Hz）。
pub const TELEMETRY_INTERVAL: Duration = Duration::from_millis(100);

/// CPU 内存这一路的展示用数字。
///
/// 每个取值各自独立为 `Option<u64>`：哪一项取不到就是 `None`，展示写 `N/A`，
/// 不许退化成 `0`（`0 MB` 会被读成「真的没占内存」）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemTelemetry {
    /// 本进程工作集（Working Set），字节。与任务管理器「私有工作集」差 20%～40% 属正常。
    pub process_rss: Option<u64>,
    /// 整机物理内存总量，字节。
    pub system_total: Option<u64>,
    /// 整机可用物理内存，字节。
    pub system_available: Option<u64>,
}

/// 显卡这一路的展示用数字。
///
/// 刻意不直接暴露 `gpu::info::GpuSample`：一是不让 `gpu` crate 的类型漏到案例层，
/// 二是没有 `gpu` feature 时这个类型也得存在（否则展示层要为两种编译形态各写一遍）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuTelemetry {
    /// 适配器名，如 `NVIDIA GeForce RTX 4070`。取不到是空串。
    pub device_name: String,
    /// 利用率，`0.0..=1.0`。`None` = 取不到（**不是** 0%）。
    pub utilization: Option<f32>,
    /// 专用显存占用（整机，含其他进程），字节。
    pub used_bytes: u64,
    /// 专用显存上限，字节。`0` = 未知。
    pub total_bytes: u64,
    /// 本项目 allocator 账本自己统计的显存（**我们的**，验收生命周期只看这一格）。
    ///
    /// 来源是 `gpu::info::GpuSample::allocated_by_us`（`reserved` 口径），已是 `Option<u64>`：
    /// `None` = 账本未接（未知，面板显示 `N/A`）；`Some(0)` = 已接且块全部回收、reserved 真为 0。
    /// 与 [`GpuTelemetry::used_bytes`] 分两格显示，标签必须能区分（见契约 §2.3）。
    pub our_bytes: Option<u64>,
}

/// 一帧时刻看到的全部性能数字。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// 帧耗时分布（窗口 120 帧）。
    pub frame: FrameSummary,
    /// 同一批帧按阶段拆开的时间。
    pub phases: FramePhases,
    /// CPU 型号、核数与使用率。
    pub cpu: CpuInfo,
    /// CPU 内存：本进程工作集 + 整机总量/可用；没有可采集项时为 `None`。
    pub mem: Option<MemTelemetry>,
    /// 显卡数字；没有采集源时为 `None`。
    pub gpu: Option<GpuTelemetry>,
    /// 进程已运行的单调时间。
    pub uptime: Duration,
    /// 显示器刷新率（Hz）。`None` = 量不到（不是 60）。
    ///
    /// 引擎开发工程师：`60.0 fps` 单独一个数读不出好坏——60Hz 屏上是跑满、165Hz 屏上
    /// 刚过三分之一。由 `runner` 每帧从 `Canvas::refresh_hz()` 抄进来（平台侧一帧问一次是免费的）。
    pub refresh_hz: Option<f32>,
    /// 帧率上限（`EngineConfig::target_fps`）；`None` = 没设上限。
    pub target_fps: Option<u32>,
    /// 呈现节奏（`EngineConfig::present_mode`）。面板据此写 `60Hz vsync` 里的 `vsync`。
    pub present_mode: PresentMode,
    /// 采样序号，每刷新一次 +1；不变化说明数据是旧的。
    pub sample_seq: u64,
    /// 本帧渲染状态：视图维度（2D/3D）+ 执行者（CPU/GPU）+ API + 降级原因。
    ///
    /// 引擎开发工程师：**不是数字，是上下文**——所以不随 `TELEMETRY_INTERVAL` 节流，
    /// 由 `runner` 每帧从 `Canvas::driver()` 与 `EngineConfig::view` 抄一次。
    /// 想判断「现在是不是 GPU 在画」，只读 `render.driver`；
    /// 不要用 `gpu.is_some()` 推——那只表示「有采集源」（见 `render_state` 模块文档）。
    pub render: RenderState,
}

/// 单个阶段的耗时分布，毫秒。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhaseTime {
    /// 最近一帧。
    pub last_ms: f32,
    /// 窗口内均值。
    pub avg_ms: f32,
    /// 第 99 百分位。
    pub p99_ms: f32,
}

/// 一帧拆成四段 + 一段自检。
///
/// 为什么要有它：`avg = 25ms` 只能说明「慢」，说明不了「谁慢」。是等垂直同步等太久
/// （`wait`），还是这一帧的回调自己跑了 25ms（`logic`），两者的修法完全不同。
///
/// 四段的名字、顺序、量法**全部继承 platform**（`FRAME_STAGES` 的 `wait`/`logic`/
/// `paint`/`present`），本结构只是把 `FrameStats` 的分布搬到展示口径上。不要在这里
/// 加第五个「业务段」——要加段就去 platform 的 `StageProbe` 上插桩，再改 `FRAME_STAGES`。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FramePhases {
    /// 上一帧结束 → 本帧开始：节拍等待（`PresentMode` 决定），不含业务逻辑。
    pub wait: PhaseTime,
    /// 本帧回调耗时：逻辑 + 绘制命令录制。
    pub logic: PhaseTime,
    /// 回调之后的落笔 / 提交段（GDI 后端是填充后缓冲）。
    pub paint: PhaseTime,
    /// 呈现 / 等垂直同步。GDI 后端「贴后缓冲」就算呈现，这一段恒为 0，
    /// 真正花时间的是 [`FramePhases::paint`]；GPU 通路落地后由平台在 `Present` 前后打点。
    pub present: PhaseTime,
    /// 这一帧没被任何段覆盖的时间；`avg_ms > 0` 说明有段漏了插桩。
    pub unaccounted: PhaseTime,
}

impl FramePhases {
    /// 四段名，供日志 / 测试断言用；顺序与 [`geom23_platform::window::FRAME_STAGES`] 一致。
    ///
    /// 引擎开发工程师：名字只从 platform 取，别在这里抄一份字符串数组。
    /// 用法：`for (name, t) in FramePhases::NAMES.iter().zip([p.wait, p.logic, p.paint, p.present]) { .. }`
    pub const NAMES: [&'static str; 4] = FRAME_STAGES;
}

/// 后端取不到时填的 `0` 归一成 `None`：展示层写 `N/A`，不写 `0 MB`。
///
/// 引擎开发工程师：这是「未知」与「真的为 0」之间唯一的归一点。`gpu::device` 落地、
/// allocator 账本接上之后，要再回来区分「账本没接上」和「我们真的一个字节都没占」。
fn non_zero(bytes: u64) -> Option<u64> {
    (bytes > 0).then_some(bytes)
}

/// `FrameSummary` → 展示用的阶段耗时（毫秒）。
///
/// 引擎开发工程师：阶段只有这一个换算点。案例里再写一遍 `as_secs_f32() * 1000.0`，
/// 迟早出现「面板 24.9ms、日志 25.1ms」。
fn phase_of(summary: &FrameSummary) -> PhaseTime {
    PhaseTime {
        last_ms: summary.last.as_secs_f32() * 1000.0,
        avg_ms: summary.avg.as_secs_f32() * 1000.0,
        p99_ms: summary.p99.as_secs_f32() * 1000.0,
    }
}

/// 帧统计 + 系统信息采样器的装配点。
///
/// 引擎开发工程师：本结构**不持有探针**，也不调时钟量帧——探针在 platform
/// （`win::window` 的 `StageProbe<4>`），这里只按 `FRAME_STAGES` 的顺序收明细。
#[derive(Debug)]
pub struct StatsCollector {
    /// 帧周期（平台 `FrameTiming::total`）。
    frames: FrameStats,
    /// 四段耗时环，下标即 `STAGE_WAIT` / `STAGE_LOGIC` / `STAGE_PAINT` / `STAGE_PRESENT`。
    stages: [FrameStats; FRAME_STAGES.len()],
    /// 未被任何段覆盖的时间，用来发现「漏插桩」。
    unaccounted: FrameStats,
    cpu: CpuSampler,
    /// 上次抄进 `Telemetry` 的 CPU 版本号；`None` = 还没抄过。
    cpu_seq: Option<u64>,
    mem: MemorySampler,
    /// 上次抄进 `Telemetry` 的内存版本号；`None` = 还没抄过。
    mem_seq: Option<u64>,
    #[cfg(feature = "gpu")]
    gpu: Option<SystemGpuProvider>,
    started_ns: u64,
    last_refresh_ns: Option<u64>,
    /// 本轮配置的呈现节奏，随 `Telemetry` 一起给出去（面板要写 `vsync` / `uncapped`）。
    present_mode: PresentMode,
    /// 本轮配置的帧率上限；`None` = 没设。
    target_fps: Option<u32>,
    telemetry: Telemetry,
}

impl StatsCollector {
    /// 建一个采集器。构造时会采一次 CPU 基线（首帧就有数）并打开 GPU 查询。
    pub fn new() -> Self {
        #[cfg(feature = "gpu")]
        let gpu = Some(SystemGpuProvider::new());

        Self {
            // sdk · FrameStats::new(window: usize) -> FrameStats｜来源 01_geom23_sdk/core/src/time/framestat.rs
            frames: FrameStats::new(DEFAULT_WINDOW),
            // 五条环用同一个窗口长度：同一批帧拆开看，样本数才对得上。
            stages: std::array::from_fn(|_| FrameStats::new(DEFAULT_WINDOW)),
            unaccounted: FrameStats::new(DEFAULT_WINDOW),
            // sdk · CpuSampler::new() -> CpuSampler（构造时采一次基线）｜来源 01_geom23_sdk/platform/src/info/cpu.rs
            cpu: CpuSampler::new(),
            cpu_seq: None,
            // sdk · MemorySampler::new() -> MemorySampler（构造时采一次基线，内部 500ms 节流）
            //   来源 01_geom23_sdk/platform/src/info/memory.rs
            mem: MemorySampler::new(),
            mem_seq: None,
            #[cfg(feature = "gpu")]
            // sdk · SystemGpuProvider::new() -> SystemGpuProvider（后台线程采集，首帧已有数）
            //   来源 01_geom23_sdk/gpu/src/info.rs
            gpu,
            // sdk · platform::time::now_ns() -> u64（单调时钟，纳秒）｜来源 01_geom23_sdk/platform/src/time.rs
            started_ns: time::now_ns(),
            last_refresh_ns: None,
            // 不传配置时按默认节拍（`Vsync`、不限帧）：面板上写的才是「实际在用的」，
            // 不是「猜的」。
            present_mode: PresentMode::default(),
            target_fps: None,
            telemetry: Telemetry::default(),
        }
    }

    /// 带上本轮配置建采集器：面板第一行要写的是**在用的**节拍，不是默认值。
    ///
    /// 引擎开发工程师：`target_fps` / `present_mode` 只在这里抄一份给展示层，
    /// `runner` 该传 `WindowDesc` 的仍照传——统计不该反过来决定节拍。
    /// 用法：`let mut stats = StatsCollector::with_config(&config);`
    pub fn with_config(config: &EngineConfig) -> Self {
        let mut this = Self::new();
        this.present_mode = config.present_mode;
        this.target_fps = config.target_fps;
        this.telemetry.present_mode = config.present_mode;
        this.telemetry.target_fps = config.target_fps;
        // 维度来自配置（声明），执行者先按 CPU 记：`runner` 每帧会用 `Canvas::driver()`
        // 覆盖它。这里给的是「还没有平台画布时」的诚实默认值（`Frame` 在非 Windows 上
        // 也拿得到，不至于写 `GPU`）。
        this.telemetry.render = RenderState::new(config.view, Driver::Cpu);
        this
    }

    /// 报告本帧渲染状态（视图维度 + 执行者 + API + 降级原因）。
    ///
    /// 引擎开发工程师：每帧调一次不贵（`RenderState` 是 `Copy`，零分配）。
    /// 两个字段来源不同、**不要合并成一个开关**：
    /// `path` 来自 `EngineConfig::view`（声明），`driver` 来自 `Canvas::driver()`（事实）。
    /// 用法：`stats.set_render(RenderState::new(config.view, canvas.driver()));`
    pub fn set_render(&mut self, state: RenderState) {
        self.telemetry.render = state;
    }

    /// 报告当前显示器刷新率（`Canvas::refresh_hz()`）。
    ///
    /// 引擎开发工程师：平台侧已按窗口缓存，一帧问一次是免费的；这里不缓存，
    /// 拖动窗口到另一块屏时能立刻跟上（`None` 会如实变成 `?Hz`，不沿用旧值）。
    /// 用法：`stats.set_refresh_hz(canvas.refresh_hz());` —— 放在 `begin_frame` 之前。
    pub fn set_refresh_hz(&mut self, hz: Option<f32>) {
        // 0 / 负数 / NaN 一律按「量不到」处理：平台约定 0 是硬件默认，不是 0Hz。
        self.telemetry.refresh_hz = hz.filter(|hz| hz.is_finite() && *hz > 0.0);
    }

    /// 每帧开始时调一次：推进 CPU/GPU 采样，必要时刷新 `Telemetry`。
    ///
    /// 引擎开发工程师：本函数**不量时间**。帧间隔与四段全部由 platform 在
    /// `present_frame()` 里打完点后交给 [`StatsCollector::end_frame`]；这里再做一次
    /// 时间戳相减，就又是第二套口径了。成对写法见 `runner::run_platform`。
    /// 用法：`stats.begin_frame(); { let mut f = Frame::from_canvas(..); app.frame(&mut f)?; } stats.end_frame(canvas.timing());`
    pub fn begin_frame(&mut self) {
        // sdk · platform::time::now_ns() -> u64（单调时钟；只用于 uptime 与刷新节流）
        //   来源 01_geom23_sdk/platform/src/time.rs
        let now_ns = time::now_ns();

        // 采样器自带 500ms 节流，这里每帧调是安全的。
        // sdk · CpuSampler::sample(&mut self) -> &CpuInfo（内部 500ms 节流）｜来源 01_geom23_sdk/platform/src/info/cpu.rs
        self.cpu.sample();
        // sdk · MemorySampler::sample(&mut self) -> &MemoryInfo（内部 500ms 节流）
        //   来源 01_geom23_sdk/platform/src/info/memory.rs
        self.mem.sample();

        let due = match self.last_refresh_ns {
            Some(last) => now_ns.saturating_sub(last) >= TELEMETRY_INTERVAL.as_nanos() as u64,
            None => true,
        };
        if due {
            self.refresh(now_ns);
        }
    }

    /// 每帧回调返回后调一次：把平台量好的一帧明细抄进统计环。
    ///
    /// 引擎开发工程师：参数就是 `Canvas::timing()`（上一帧的明细，带 1 帧延迟）。
    /// `None` 只出现在没有窗口循环的场合（非 Windows、纯离屏），此时不记样本，
    /// 面板上的百分位会缺这几帧——如实缺着，不要拿 `Instant::now()` 补一个假数。
    /// 用法：`stats.end_frame(canvas.timing());`
    pub fn end_frame(&mut self, timing: Option<FrameTiming>) {
        let Some(sample) = timing else {
            return;
        };
        // sdk · FrameStats::push(&mut self, dt: Duration)｜来源 01_geom23_sdk/core/src/time/framestat.rs
        self.frames.push(sample.total);
        for (ring, dt) in self.stages.iter_mut().zip(sample.stages.iter()) {
            ring.push(*dt);
        }
        self.unaccounted.push(sample.unaccounted);
    }

    fn refresh(&mut self, now_ns: u64) {
        self.last_refresh_ns = Some(now_ns);
        // sdk · FrameStats::summary(&self) -> FrameSummary（复制 + 排序，只在显示节拍调）
        //   来源 01_geom23_sdk/core/src/time/framestat.rs
        self.telemetry.frame = self.frames.summary();
        self.telemetry.phases = FramePhases {
            wait: phase_of(&self.stages[STAGE_WAIT].summary()),
            logic: phase_of(&self.stages[STAGE_LOGIC].summary()),
            paint: phase_of(&self.stages[STAGE_PAINT].summary()),
            present: phase_of(&self.stages[STAGE_PRESENT].summary()),
            unaccounted: phase_of(&self.unaccounted.summary()),
        };

        // 引擎开发工程师：CPU 只在采样器真的换了一份读数时抄。`CpuInfo` 里带型号
        //   `String` 与每核 `Vec`，每 100ms 克隆一次纯属白给。
        // sdk · CpuSampler::seq(&self) -> u64（每采到一次新读数 +1，节流时不变）
        //   来源 01_geom23_sdk/platform/src/info/cpu.rs
        let seq = self.cpu.seq();
        if self.cpu_seq != Some(seq) {
            self.cpu_seq = Some(seq);
            // sdk · CpuSampler::info(&self) -> &CpuInfo（不触发采集，取上次结果）
            //   来源 01_geom23_sdk/platform/src/info/cpu.rs
            self.telemetry.cpu = self.cpu.info().clone();
        }

        // 引擎开发工程师：内存与 CPU 同模式，只在采样器真的换了一份读数时抄。
        // sdk · MemorySampler::seq(&self) -> u64（每采到一次新读数 +1，节流时不变）
        //   来源 01_geom23_sdk/platform/src/info/memory.rs
        let mem_seq = self.mem.seq();
        if self.mem_seq != Some(mem_seq) {
            self.mem_seq = Some(mem_seq);
            // sdk · MemorySampler::info(&self) -> &MemoryInfo（不触发采集）
            //   来源 01_geom23_sdk/platform/src/info/memory.rs
            let info = self.mem.info();
            self.telemetry.mem = Some(MemTelemetry {
                // 后端取不到填 0：这里把 0 归一成 `None`，展示层写 N/A，不写 0 MB。
                process_rss: non_zero(info.process_rss),
                system_total: non_zero(info.total_bytes),
                system_available: non_zero(info.available_bytes),
            });
        }

        self.telemetry.uptime = Duration::from_nanos(now_ns.saturating_sub(self.started_ns));
        // 节拍两项是「配置」，不随时间变；每次刷新照抄一遍，保证 `Telemetry` 自洽
        // （有调用方 clone 走 `Telemetry` 做离线分析时，不用再去问 config）。
        self.telemetry.present_mode = self.present_mode;
        self.telemetry.target_fps = self.target_fps;
        self.telemetry.sample_seq = self.telemetry.sample_seq.wrapping_add(1);

        // 引擎开发工程师：显卡走 `poll()` 而不是每 100ms `sample()` + 克隆适配器名。
        //   `poll()` 只在后台采到新样本时给 `Some`（≈1 次/秒），此时才重建展示值。
        #[cfg(feature = "gpu")]
        if let Some(provider) = self.gpu.as_mut() {
            // sdk · GpuInfoProvider::poll(&mut self) -> Option<GpuSample>（无新数据给 None）
            //   来源 01_geom23_sdk/gpu/src/info.rs
            if let Some(sample) = provider.poll() {
                // sdk · GpuInfoProvider::statics(&self) -> &GpuStatic（适配器名不随帧变化）
                //   来源 01_geom23_sdk/gpu/src/info.rs
                self.telemetry.gpu = Some(GpuTelemetry {
                    device_name: provider.statics().device_name.clone(),
                    utilization: sample.utilization,
                    used_bytes: sample.used_bytes,
                    total_bytes: sample.total_bytes,
                    // sdk · GpuSample::allocated_by_us: Option<u64>（reserved 口径）
                    //   None = 账本未接（未知）；Some(0) = 真的 0 字节。不再用 non_zero 把 0 当未知。
                    //   来源 01_geom23_sdk/gpu/src/info.rs
                    our_bytes: sample.allocated_by_us,
                });
            }
        }
    }

    /// 当前快照。返回引用，不复制。
    pub fn snapshot(&self) -> &Telemetry {
        &self.telemetry
    }

    /// 已采样的帧数（不超过窗口容量 120）。
    pub fn frame_samples(&self) -> usize {
        // sdk · FrameStats::samples(&self) -> usize｜来源 01_geom23_sdk/core/src/time/framestat.rs
        self.frames.samples()
    }
}

impl Default for StatsCollector {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// 展示形态：`Telemetry` → 面板文字 / 控制台行
//
// 为什么这部分不留在案例里：`Telemetry` 是**取数口径**（`Duration`、
// `0.0..=1.0`、`None` 表示取不到），面板与日志要的是**显示口径**（毫秒、
// 百分比、截断后的型号）。每个案例各换算一次，就必然出现「面板 61 fps、
// 日志 60 fps」「这里写 N/A、那里写 0%」。数字的换算也属于「唯一的数字出口」。
//
// 颜色不在这里决定：本模块只给语义（[`Tone`]），具体色值归主题 / 案例。
//
// 引擎开发工程师：面板 / 日志要的数字一律从这里取，**不要在案例里再拼一遍**。
// 加一个新的读数项（比如内存占用）时，改 `TelemetryView` 的字段与
// [`TelemetryView::push_lines`]，案例侧零改动——这正是这一层存在的目的。
// 用法：
// ```text
// let view = TelemetryView::from_telemetry(frame.telemetry());  // 离开 &Frame 借用
// view.push_lines(compact, &mut sink);   // 每行以 &str + Tone 交给 sink，不保留行副本
// if let Some(l) = log.poll(&view) { println!("{l}"); }          // 每秒一条
// ```
// ---------------------------------------------------------------------------

/// 判定「高负载」的百分比阈值。CPU 使用率与 GPU 利用率超过它标 [`Tone::Hot`]。
pub const HOT_PCT: f32 = 85.0;

/// 样本数少于此值时百分位没有统计意义，面板上要标出 `n=`。
pub const MIN_SAMPLES_FOR_PERCENTILE: usize = 30;

/// CPU 型号在面板上的字符预算（含省略号）。
pub const CPU_MODEL_MAX_CHARS: usize = 26;

/// 显卡名在面板上的字符预算（含省略号）。
pub const GPU_NAME_MAX_CHARS: usize = 22;

/// 未插桩时间超过这个值才在阶段行里报 `MISS`，毫秒。
///
/// 引擎开发工程师：这是「漏了插桩」的告警线，不是性能预算。设成 0 会让正常抖动
/// 每帧都印 `MISS 0.02`，读的人很快就会无视它。
pub const MISSING_MS_ALARM: f32 = 0.5;

/// 一行读数该用什么颜色画。
///
/// 刻意只给语义、不给 `Color`：换主题、换配色时不该改引擎。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// 正常，用前景色画。
    #[default]
    Normal,
    /// 超阈值（见 [`HOT_PCT`]），用告警色画。
    Hot,
}

/// 面板行接收端。
///
/// 引擎把每行格式化好后以 `&str` 推给 sink；实现方要么立即绘制（不持有 `text`），
/// 要么把 `text` 拷进自己的复用缓冲。面板链路里不再有按行持有的 `String` 中间副本——
/// 文本只在最终落点留一份（同一事实只有一个来源）。
///
/// 实现约定：`text` 的借用只在本次 [`LineSink::line`] 调用内有效，不要把它存进 `self`
/// 跨帧复用；下一帧 [`TelemetryView::push_lines`] 会重写引擎侧缓冲。
pub trait LineSink {
    /// 一行就绪：`text` 为本行完整文本（无换行符），`tone` 是语义色。
    fn line(&mut self, text: &str, tone: Tone);
}

/// 显卡读数的展示形态。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuView {
    /// 适配器名，如 `NVIDIA GeForce RTX 4070`。取不到是空串。
    pub device_name: String,
    /// 利用率百分比 `0.0..=100.0`；`None` = 取不到（**不是** 0%）。
    pub utilization_pct: Option<f32>,
    /// 专用显存占用（整机，含其他进程），字节。
    pub used_bytes: u64,
    /// 专用显存上限，字节。`0` = 未知。
    pub total_bytes: u64,
    /// 本项目自己分配的显存（**我们的**），字节；账本未接上时为 `None`。
    pub our_bytes: Option<u64>,
}

impl GpuView {
    /// 利用率的那一格文字，**取不到时是 `"  N/A"` 而不是 `0%`**。
    ///
    /// 面板（[`TelemetryView::push_lines`]）与控制台摘要（[`TelemetryView::console_line`]）
    /// 原先各写一遍这段判断，措辞与宽度还不同；现在只有一个出口。
    /// 保留前导空格是为了让 `N/A` 与 `100.0%` 在等宽字体里右对齐。
    pub fn utilization_text(&self) -> String {
        let mut out = String::new();
        self.write_utilization(&mut out);
        out
    }

    /// [`Self::utilization_text`] 的零分配版本：写进调用方复用的缓冲。
    ///
    /// 每帧都要拼面板行，所以`format!` 不许出现在这里。
    pub fn write_utilization(&self, out: &mut String) {
        use core::fmt::Write as _;
        match self.utilization_pct {
            // 取不到就写 N/A：0% 会被读成「显卡闲着」，与「不知道」是两件事。
            Some(v) => {
                let _ = write!(out, "{v:5.1}%");
            }
            None => out.push_str("  N/A"),
        }
    }

    /// 「我们的显存」那一格文字：`OUR 187 MB`；取不到是 `OUR N/A`。
    ///
    /// 与整机显存（`VRAM …`）分两格：验证「删模型有没有回落」只能看这一格
    /// （契约 §2.3）。判断与格式化只在这一处，面板与控制台逐字一致。
    pub fn our_text(&self) -> String {
        let mut out = String::new();
        self.write_our(&mut out);
        out
    }

    /// [`Self::our_text`] 的零分配版本。
    pub fn write_our(&self, out: &mut String) {
        use core::fmt::Write as _;
        match self.our_bytes {
            // sdk · geom23_core::mem::bytes::format_size(bytes: u64) -> ShortText
            //   自己选单位（B..PB，1024 进制）并按量级收小数位
            //   来源 01_geom23_sdk/core/src/mem/bytes.rs
            Some(bytes) => {
                let _ = write!(out, "OUR {}", geom23_core::mem::bytes::format_size(bytes));
            }
            None => out.push_str("OUR N/A"),
        }
    }

    /// 型号名那一格：未探测到写 `unknown`，超预算按字符截断补省略号。
    ///
    /// 名字在预算内时返回 `Cow::Borrowed`，稳态帧不分配。
    pub fn device_text(&self) -> std::borrow::Cow<'_, str> {
        if self.device_name.is_empty() {
            return std::borrow::Cow::Borrowed("unknown");
        }
        // sdk · geom23_core::text::truncate（同上）
        //   来源 01_geom23_sdk/core/src/text/mod.rs
        geom23_core::text::truncate(&self.device_name, GPU_NAME_MAX_CHARS)
    }

    /// 整机显存那一格的**唯一**兜底出口：三档判定只在这里。
    ///
    /// - `total > 0` → `used / total`
    /// - `total == 0 && used > 0` → `used (limit N/A)`
    /// - 两者都 0 → `N/A`
    ///
    /// 宽窄两种面板都调这个函数，不许各自写一份 if 链。
    pub fn write_vram(&self, out: &mut String) {
        use core::fmt::Write as _;
        // 自己选单位（B..PB，1024 进制）并按量级收小数位；两边单位可能不同
        // （如 `512 MB / 8.00 GB`），这正是想要的，不要为了对齐重算。
        let used = geom23_core::mem::bytes::format_size(self.used_bytes);
        let total = geom23_core::mem::bytes::format_size(self.total_bytes);
        if self.total_bytes > 0 {
            let _ = write!(out, "{used} / {total}");
        } else if self.used_bytes > 0 {
            let _ = write!(out, "{used} (limit N/A)");
        } else {
            out.push_str("N/A");
        }
    }
}

/// [`Telemetry`] 的展示形态：毫秒、百分比、已截断的型号名。
///
/// 构造一次就离开 `&Frame` 的借用，之后再怎么画都不会和 `&mut Frame` 打架。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TelemetryView {
    /// 帧率（由平均帧耗时反算）。
    pub fps: f32,
    /// 平均帧耗时，毫秒。
    pub avg_ms: f32,
    /// 第 99 百分位帧耗时，毫秒。
    pub p99_ms: f32,
    /// 最差 1% 帧的平均帧耗时换算的 FPS。
    pub one_percent_low_fps: f32,
    /// 同一批帧按阶段拆开的时间（与 `platform::window::FRAME_STAGES` 同名同序）。
    pub phases: FramePhases,
    /// 参与统计的帧数（不足窗口容量时偏小）。
    pub samples: usize,
    /// 整机 CPU 使用率，百分比。
    pub cpu_pct: f32,
    pub cores_physical: u16,
    pub cores_logical: u16,
    /// CPU 型号，原串（截断发生在 [`TelemetryView::push_lines`]）。
    pub cpu_model: String,
    /// CPU 内存：本进程工作集 + 整机总量/可用；无可采集项时为 `None`。
    pub mem: Option<MemTelemetry>,
    /// 进程已运行的单调时间。
    pub uptime: Duration,
    /// 显示器刷新率（Hz）；`None` = 量不到。
    pub refresh_hz: Option<f32>,
    /// 帧率上限；`None` = 没设。
    pub target_fps: Option<u32>,
    /// 呈现节奏。
    pub present_mode: PresentMode,
    /// 显卡读数；本构建未开 `gpu` feature 时为 `None`。
    pub gpu: Option<GpuView>,
    /// 本帧渲染状态：`2D`/`3D` + `CPU`/`GPU` + API 短名 + 降级原因。
    ///
    /// 引擎开发工程师：面板与控制台日志里的 `2D/CPU` 前缀都取
    /// [`RenderState::tag`]（这里只是转发），**不要**在案例里再拼一次。
    pub render: RenderState,
}

impl TelemetryView {
    /// 从帧快照抄出展示值。只做单位换算与字段整理，不做重采样。
    pub fn from_telemetry(t: &Telemetry) -> Self {
        Self {
            fps: t.frame.fps,
            avg_ms: t.frame.avg.as_secs_f32() * 1000.0,
            p99_ms: t.frame.p99.as_secs_f32() * 1000.0,
            one_percent_low_fps: t.frame.one_percent_low_fps,
            phases: t.phases,
            samples: t.frame.samples,
            cpu_pct: t.cpu.usage_total * 100.0,
            cores_physical: t.cpu.cores_physical,
            cores_logical: t.cpu.cores_logical,
            cpu_model: t.cpu.model.clone(),
            mem: t.mem,
            uptime: t.uptime,
            refresh_hz: t.refresh_hz,
            target_fps: t.target_fps,
            present_mode: t.present_mode,
            gpu: t.gpu.as_ref().map(|g| GpuView {
                device_name: g.device_name.clone(),
                utilization_pct: g.utilization.map(|u| u * 100.0),
                used_bytes: g.used_bytes,
                total_bytes: g.total_bytes,
                our_bytes: g.our_bytes,
            }),
            render: t.render,
        }
    }

    /// 是什么：用**本帧**的渲染状态覆盖快照里的那一份。
    /// 参数：`state` 取 `frame.render_state()`（案例可能用 `note_execution` 改过执行者）。
    /// 返回：改过的视图（字段都是 `Copy`，零分配）。
    /// 用在哪：面板与日志每帧构造视图时——`Telemetry` 里的 `render` 是上一帧末写的，
    ///   直接用会晚一帧，切换执行者那一瞬间面板与日志各说各话。
    pub fn with_render(mut self, state: RenderState) -> Self {
        self.render = state;
        self
    }

    /// 每秒一行的控制台摘要（含行首的 `[  12s]` 前缀）。
    ///
    /// 与 [`TelemetryView::push_lines`] 是同一批数字的两种排版：面板按行、日志压成一行。
    /// 排版不同，**取数与措辞必须同源**——所以 GPU 那段走
    /// [`GpuView::utilization_text`]，不要在这里再写一遍 `N/A` 判断。
    ///
    /// 引擎开发工程师：日志一句话只在这里拼。案例里再 `format!` 一遍，
    /// 迟早出现「面板 24.9ms、日志 25.1ms」。
    pub fn console_line(&self, secs: u64) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = write!(out, "[{secs:>4}s] ");
        self.write_state(&mut out);
        let _ = write!(
            out,
            " · fps {:6.1} ",
            self.fps
        );
        self.write_rate(&mut out);
        let _ = write!(
            out,
            " · {:5.2} ms (p99 {:5.2}) · cpu {:5.1}% · gpu ",
            self.avg_ms, self.p99_ms, self.cpu_pct
        );
        // 利用率与「我们的显存」各走各的唯一出口，面板与日志逐字一致。
        match self.gpu.as_ref() {
            Some(g) => {
                // toolkit · GpuView::write_our（OUR 格；None = OUR N/A）
                //   来源 02_geom23_toolkit/engine/src/stats.rs
                g.write_utilization(&mut out);
                let _ = write!(out, "  ·  ");
                g.write_our(&mut out);
            }
            None => out.push_str("  N/A"),
        }
        out
    }

    /// 面板与控制台共用的状态前缀：`2D/CPU`、`3D/GPU(vulkan)`。
    ///
    /// 只转发 [`RenderState::tag`]——**唯一的拼装点在 `render_state`**，
    /// 这里再 `match` 一遍就会出现「面板 3D/GPU、日志 3d/gpu」。
    /// 用法：`frame.telemetry().render.tag()`（等价，读同一个字段）。
    pub fn state_text(&self) -> String {
        let mut out = String::new();
        self.write_state(&mut out);
        out
    }

    /// [`Self::state_text`] 的零分配版本。
    pub fn write_state(&self, out: &mut String) {
        self.render.write_tag(out);
    }

    /// 帧率后面的「对谁而言」：`/ 60Hz vsync`。
    ///
    /// 引擎开发工程师：`60.0 fps` 单独一个数读不出好坏，所以要带出屏幕刷新率与节拍模式。
    /// 刷新率量不到时写 `?Hz`（不是 60）——把「不知道」伪装成常见值，比不写更糟。
    /// 用法：拼在面板第一行与日志行里，不要在案例里再拼一份。
    pub fn rate_text(&self) -> String {
        let mut out = String::new();
        self.write_rate(&mut out);
        out
    }

    /// [`Self::rate_text`] 的零分配版本。
    pub fn write_rate(&self, out: &mut String) {
        use core::fmt::Write as _;
        let mode = match self.present_mode {
            PresentMode::Vsync => "vsync",
            PresentMode::Uncapped => "uncapped",
            PresentMode::Off => "off",
        };
        // 只在真设了上限时才出现：`cap 30` 是「配置」，与实测 fps 不是一回事。
        match (self.refresh_hz, self.target_fps) {
            (Some(hz), Some(fps)) => {
                let _ = write!(out, "/ {hz:.0}Hz {mode} cap {fps}");
            }
            // 刷新率量不到时写 `?Hz`（不是 60）——把「不知道」伪装成常见值更糟。
            (None, Some(fps)) => {
                let _ = write!(out, "/ ?Hz {mode} cap {fps}");
            }
            (Some(hz), None) => {
                let _ = write!(out, "/ {hz:.0}Hz {mode}");
            }
            (None, None) => {
                let _ = write!(out, "/ ?Hz {mode}");
            }
        }
    }

    /// 内存行的工作集那一格：`WS 187 MB`；取不到是 `WS N/A`。
    ///
    /// `WS` 标出这是 Working Set（含共享 DLL 页），与任务管理器「私有工作集」口径不同；
    /// 字节格式化只走 [`geom23_core::mem::bytes::format_size`]，不在本文件另写换算。
    /// 面板每帧都拼这一格，所以只提供零分配的写出型。
    pub fn write_mem_ws(&self, out: &mut String) {
        use core::fmt::Write as _;
        match self.mem.and_then(|m| m.process_rss) {
            // sdk · geom23_core::mem::bytes::format_size(bytes: u64) -> ShortText
            //   来源 01_geom23_sdk/core/src/mem/bytes.rs
            Some(bytes) => {
                let _ = write!(out, "WS {}", geom23_core::mem::bytes::format_size(bytes));
            }
            None => out.push_str("WS N/A"),
        }
    }

    /// 内存行的整机那一格：`SYS 12.4 GB / 32.0 GB`；总量或可用任一取不到是 `SYS N/A`。
    ///
    /// 任一项取不到就整格 N/A：不许一半真数一半 0。
    pub fn write_mem_sys(&self, out: &mut String) {
        use core::fmt::Write as _;
        match self.mem {
            Some(mem) => match (mem.system_available, mem.system_total) {
                // sdk · geom23_core::mem::bytes::format_size(bytes: u64) -> ShortText
                //   来源 01_geom23_sdk/core/src/mem/bytes.rs
                (Some(avail), Some(total)) => {
                    let avail = geom23_core::mem::bytes::format_size(avail);
                    let total = geom23_core::mem::bytes::format_size(total);
                    let _ = write!(out, "SYS {avail} / {total}");
                }
                // 任一项取不到：整格写 N/A，不许一半真数一半 0。
                _ => out.push_str("SYS N/A"),
            },
            None => out.push_str("SYS N/A"),
        }
    }


    /// 面板要画的读数行：帧、CPU、内存、GPU，非紧凑模式下再加一行阶段拆分。
    ///
    /// `compact = true` 用于窄面板：去掉型号名与 1% low，字才读得清；
    /// 保留型号会把字号压到 9px 以下，不如只报「8C/16T + 使用率」。
    /// 紧凑模式也去掉阶段行——四段的时间戳在没有宽度的时候读不出结论。
    ///
    /// 全 ASCII：GDI 画布没有字体回退，中文在部分系统上会变方块。
    ///
    /// 引擎开发工程师：**行数由本函数决定**（非紧凑 5 行 / 紧凑 4 行），顺序固定为
    /// 帧 / CPU / 内存 / GPU / 阶段。要加行就在本函数里加，别在案例里 `push`——
    /// 各行字号是按「最长一行」反推的，案例自己加行会让字号算错。
    /// 每行经 [`LineSink::line`] 以 `&str` 交出，引擎侧不留行文本副本。
    /// 用法：`view.push_lines(compact, &mut sink);`
    pub fn push_lines(&self, compact: bool, sink: &mut impl LineSink) {
        // 单条复用行缓冲：每行 `clear()` 后重写，下一行交出内容前不被覆盖。
        // 一次 `push_lines` 内五行共用这一条缓冲，不在链路里新建按行保留的 String。
        let mut row = String::new();
        self.push_frame_line(compact, sink, &mut row);
        self.push_cpu_line(compact, sink, &mut row);
        self.push_mem_line(sink, &mut row);
        self.push_gpu_line(compact, sink, &mut row);
        if !compact {
            self.push_phase_line(sink, &mut row);
        }
    }

    /// 第 1 行：状态前缀 + FPS / 帧耗时 / p99（紧凑模式不带节拍与 1% low）。
    fn push_frame_line(&self, compact: bool, sink: &mut impl LineSink, row: &mut String) {
        use std::fmt::Write as _;
        row.clear();
        self.write_state(row);
        if compact {
            let _ = write!(
                row,
                " · FPS {:5.1} · {:5.2} ms · p99 {:5.1}",
                self.fps, self.avg_ms, self.p99_ms
            );
        } else {
            let _ = write!(row, " · FPS {:5.1} ", self.fps);
            self.write_rate(row);
            let _ = write!(
                row,
                "  ·  {:5.2} ms  ·  p99 {:5.2}  ·  1% low {:4.1}",
                self.avg_ms, self.p99_ms, self.one_percent_low_fps
            );
            // 帧数不足时百分位没有意义，如实标明而不是印一个漂亮的假数。
            if self.samples < MIN_SAMPLES_FOR_PERCENTILE {
                let _ = write!(row, "  (n={})", self.samples);
            }
        }
        sink.line(row.as_str(), Tone::Normal);
    }

    /// 第 2 行：CPU 使用率 + 物理/逻辑核数 + 型号（紧凑模式或型号为空时省略型号）。
    fn push_cpu_line(&self, compact: bool, sink: &mut impl LineSink, row: &mut String) {
        use std::fmt::Write as _;
        row.clear();
        let tone = if self.cpu_pct >= HOT_PCT {
            Tone::Hot
        } else {
            Tone::Normal
        };
        if self.cpu_model.is_empty() || compact {
            let _ = write!(
                row,
                "CPU {:5.1}%  ·  {}C/{}T",
                self.cpu_pct, self.cores_physical, self.cores_logical
            );
        } else {
            // sdk · geom23_core::text::truncate(s: &str, max_chars: usize) -> Cow<'_, str>
            //   未超长时借用、不复制；超长时「前 max_chars-2 字符 + ..」，省略号算在预算里
            //   来源 01_geom23_sdk/core/src/text/mod.rs
            let model = geom23_core::text::truncate(&self.cpu_model, CPU_MODEL_MAX_CHARS);
            let _ = write!(
                row,
                "CPU {:5.1}%  ·  {}C/{}T  ·  {}",
                self.cpu_pct, self.cores_physical, self.cores_logical, model
            );
        }
        sink.line(row.as_str(), tone);
    }

    /// 第 3 行：内存工作集 + 整机总量/可用；任一取不到整格写 N/A。
    fn push_mem_line(&self, sink: &mut impl LineSink, row: &mut String) {
        use std::fmt::Write as _;
        row.clear();
        let _ = write!(row, "MEM ");
        self.write_mem_ws(row);
        let _ = write!(row, "  ·  ");
        self.write_mem_sys(row);
        sink.line(row.as_str(), Tone::Normal);
    }

    /// 第 4 行：GPU 利用率 / 整机显存 / 我们的显存；未开 gpu feature 写 N/A 行。
    fn push_gpu_line(&self, compact: bool, sink: &mut impl LineSink, row: &mut String) {
        use std::fmt::Write as _;
        row.clear();
        match self.gpu.as_ref() {
            None => {
                let _ = write!(row, "GPU   N/A  ·  本机构建未启用 gpu feature");
                sink.line(row.as_str(), Tone::Normal);
            }
            Some(g) => {
                let tone = match g.utilization_pct {
                    Some(v) if v >= HOT_PCT => Tone::Hot,
                    _ => Tone::Normal,
                };
                // 三段文字（利用率 / 整机显存 / 我们的显存）都写进复用的行缓冲：
                // 各自只有一个出口，且不新建按行保留的 String。
                let _ = write!(row, "GPU ");
                g.write_utilization(row);
                let _ = write!(row, "  ·  ");
                if !compact {
                    let _ = write!(row, "{}  ·  ", g.device_text());
                }
                let _ = write!(row, "VRAM ");
                g.write_vram(row);
                let _ = write!(row, "  ·  ");
                g.write_our(row);
                sink.line(row.as_str(), tone);
            }
        }
    }

    /// 第 5 行（仅宽面板）：四段耗时；漏插桩超阈值时行尾补 `MISS`。
    fn push_phase_line(&self, sink: &mut impl LineSink, row: &mut String) {
        use std::fmt::Write as _;
        row.clear();
        let p = &self.phases;
        let _ = write!(
            row,
            "WAIT {:5.2}  ·  LOGIC {:5.2}  ·  PAINT {:5.2}  ·  PRESENT {:5.2}",
            p.wait.avg_ms, p.logic.avg_ms, p.paint.avg_ms, p.present.avg_ms,
        );
        // 漏插桩才出现：四段加起来盖不住一帧，说明有段时间没人量。
        // 0.5ms 是「比一次 sleep 唤醒抖动还大」的门槛，低于它不值得占一行。
        if p.unaccounted.avg_ms >= MISSING_MS_ALARM {
            let _ = write!(row, "  ·  MISS {:4.2}", p.unaccounted.avg_ms);
        }
        sink.line(row.as_str(), Tone::Normal);
    }
}

/// 每秒一行的控制台摘要。
///
/// 窗口被遮挡、远程桌面、无 GPU 的机器上，日志是唯一证据，所以这条不能靠案例自己拼。
/// 只**产生**字符串不打印：往哪写（stdout / 日志文件 / 测试断言）由调用方决定。
///
/// 引擎开发工程师：节流状态只有这一个字段，别在案例里再记一次「上次打印的秒数」——
/// 两处各记一次，`poll` 的语义就废了。
/// 用法：每帧 `if let Some(line) = log.poll(&view) { println!("{line}"); }`。
#[derive(Debug, Default)]
pub struct ConsoleLog {
    last_sec: Option<u64>,
}

impl ConsoleLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// 同一秒内多次调用只返回一次 `Some`，其余返回 `None`。
    pub fn poll(&mut self, view: &TelemetryView) -> Option<String> {
        let secs = view.uptime.as_secs();
        if self.last_sec == Some(secs) {
            return None;
        }
        self.last_sec = Some(secs);
        // 排版与措辞在 `TelemetryView::console_line`，这里只管节流。
        Some(view.console_line(secs))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ConsoleLog, GpuTelemetry, GpuView, LineSink, MemTelemetry, MIN_SAMPLES_FOR_PERCENTILE,
        Telemetry, TelemetryView, Tone,
    };
    use geom23_core::time::framestat::FrameSummary;
    use std::time::Duration;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    fn summary(samples: usize) -> FrameSummary {
        FrameSummary {
            samples,
            avg: ms(16),
            p99: ms(20),
            fps: 62.5,
            one_percent_low_fps: 55.0,
            ..FrameSummary::default()
        }
    }


    /// 测试专用捕获 sink：把每行拷进 `Vec<(String, Tone)>`。
    ///
    /// 生产 sink 不持有行文本；这里拷一份只为断言。`clear()` 只退游标、保留条目与
    /// 内层 String 容量，用来机器检查「同一个 sink 反复用不再增长容量」。
    struct CaptureSink {
        lines: Vec<(String, Tone)>,
        len: usize,
    }

    impl CaptureSink {
        fn new() -> Self {
            Self {
                lines: Vec::new(),
                len: 0,
            }
        }

        fn clear(&mut self) {
            self.len = 0;
        }

        fn push(&mut self, view: &TelemetryView, compact: bool) {
            view.push_lines(compact, self);
        }

        /// 本帧行数（游标）。
        fn len(&self) -> usize {
            self.len
        }
    }

    impl LineSink for CaptureSink {
        fn line(&mut self, text: &str, tone: Tone) {
            if self.len == self.lines.len() {
                self.lines.push((String::new(), tone));
            }
            let entry = &mut self.lines[self.len];
            entry.0.clear();
            entry.0.push_str(text);
            entry.1 = tone;
            self.len += 1;
        }
    }

    #[test]
    fn lines_report_missing_gpu_and_low_sample_note() {
        let v = TelemetryView {
            samples: MIN_SAMPLES_FOR_PERCENTILE - 1,
            ..TelemetryView::default()
        };

        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        // 非紧凑 = 帧 / CPU / 内存 / GPU / 阶段 五行。
        assert_eq!(sink.len(), 5);
        assert!(sink.lines[0].0.contains("(n=29)"));
        assert!(sink.lines[3].0.contains("未启用 gpu feature"));
        // 段名与 platform 的 FRAME_STAGES 一致：WAIT / LOGIC / PAINT / PRESENT。
        assert!(sink.lines[4].0.contains("PAINT"), "{}", sink.lines[4].0);
        assert!(sink.lines[4].0.contains("PRESENT"), "{}", sink.lines[4].0);
        // 没有漏插桩时不报 MISS：告警不应每帧都在。
        assert!(!sink.lines[4].0.contains("MISS"), "{}", sink.lines[4].0);

        // 窄面板不标 n、不报型号、不报阶段。
        sink.clear();
        sink.push(&v, true);
        assert_eq!(sink.len(), 4);
        assert!(!sink.lines[0].0.contains("(n="));
    }

    #[test]
    fn phase_line_reports_all_four_stages() {
        let mut phases = super::FramePhases::default();
        phases.wait.avg_ms = 3.25;
        phases.logic.avg_ms = 12.5;
        phases.paint.avg_ms = 1.5;
        phases.present.avg_ms = 16.6;
        let v = TelemetryView {
            phases,
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let phase = &sink.lines[4].0;
        for want in ["3.25", "12.50", "1.50", "16.60"] {
            assert!(phase.contains(want), "{want} 丢了：{phase}");
        }
        assert!(!phase.contains("MISS"), "{phase}");
    }

    #[test]
    fn phase_line_flags_missing_accounting() {
        let mut phases = super::FramePhases::default();
        phases.unaccounted.avg_ms = super::MISSING_MS_ALARM + 1.0;
        let v = TelemetryView {
            phases,
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        assert!(sink.lines[4].0.contains("MISS"), "漏插桩必须可见");
    }

    #[test]
    fn hot_tone_follows_threshold() {
        let hot_cpu = TelemetryView {
            cpu_pct: super::HOT_PCT,
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&hot_cpu, true);
        assert_eq!(sink.lines[1].1, Tone::Hot);

        let v = TelemetryView {
            cpu_pct: super::HOT_PCT - 1.0,
            gpu: Some(super::GpuView {
                utilization_pct: Some(super::HOT_PCT),
                ..super::GpuView::default()
            }),
            ..TelemetryView::default()
        };
        sink.clear();
        sink.push(&v, true);
        assert_eq!(sink.lines[1].1, Tone::Normal);
        assert_eq!(sink.lines[3].1, Tone::Hot);
    }

    #[test]
    fn gpu_vram_shows_limit_unknown() {
        let v = TelemetryView {
            gpu: Some(super::GpuView {
                used_bytes: 512 * 1024 * 1024,
                total_bytes: 0,
                ..super::GpuView::default()
            }),
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let gpu = &sink.lines[3].0;
        assert!(gpu.contains("limit N/A"), "{gpu}");
        assert!(!gpu.contains("0 B / 0 B"), "{gpu}");
    }

    /// 引擎开发工程师：第一行要读得出「这个 60.0 是对着什么节拍跑出来的」。
    /// 量不到刷新率必须写 `?Hz`，不能默认成 60；`cap N` 只在配置了上限时出现。
    #[test]
    fn first_line_carries_refresh_and_present_mode() {
        fn base() -> TelemetryView {
            TelemetryView {
                fps: 60.0,
                refresh_hz: Some(60.0),
                present_mode: super::PresentMode::Vsync,
                ..TelemetryView::default()
            }
        }

        let v = base();
        assert_eq!(v.rate_text(), "/ 60Hz vsync");
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let first = &sink.lines[0].0;
        assert!(first.contains("FPS  60.0 / 60Hz vsync"), "{first}");

        // 量不到刷新率：`?Hz`，不是 60Hz。
        let unknown = TelemetryView {
            refresh_hz: None,
            ..base()
        };
        assert_eq!(unknown.rate_text(), "/ ?Hz vsync");

        // 无上限 vsync，但被 `target_fps` 主动限到 30：两个数都要写出来。
        let capped = TelemetryView {
            present_mode: super::PresentMode::Uncapped,
            target_fps: Some(30),
            ..base()
        };
        assert_eq!(capped.rate_text(), "/ 60Hz uncapped cap 30");
        // 紧凑模式第一行不写节拍（宽度不够），但也不该丢掉实测值。
        sink.clear();
        sink.push(&capped, true);
        assert!(sink.lines[0].0.contains("FPS"));
    }

    /// 引擎开发工程师：`push_lines` 的收益是「同一个 sink 反复用不再分配」。
    /// 用 `capacity` 验证没被 `push` 换掉、容量也没退回，这比看耗时稳。
    #[test]
    fn push_lines_reuses_sink_capacity_and_truncates() {
        let v = TelemetryView {
            samples: 120,
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        assert_eq!(sink.len(), 5);

        let capacity = sink.lines.capacity();
        let row_capacity = sink.lines[0].0.capacity();

        // 宽 → 窄：行数降到 4，旧的第 5 行不能留成残影。
        sink.clear();
        sink.push(&v, true);
        assert_eq!(sink.len(), 4);
        assert_eq!(sink.lines.capacity(), capacity, "复用缓冲不该重新分配");
        assert_eq!(sink.lines[0].0.capacity(), row_capacity, "行串容量不该重新分配");
        // 窄 → 宽：第 5 行补回来，且是阶段行。
        sink.clear();
        sink.push(&v, false);
        assert_eq!(sink.len(), 5);
        assert!(sink.lines[4].0.contains("WAIT"), "{}", sink.lines[4].0);
        assert_eq!(sink.lines.capacity(), capacity);
        assert_eq!(sink.lines[0].0.capacity(), row_capacity);
    }

    #[test]
    fn view_converts_units_once() {
        let t = Telemetry {
            frame: summary(120),
            // sdk · geom23_platform::info::cpu::CpuInfo { model, cores_physical, cores_logical, usage_total, usage_per_core }
            //   纯数据、无外部状态，测试里直接构造，避免断言依赖本机 CPU 型号与核数
            //   来源 01_geom23_sdk/platform/src/info/cpu.rs
            cpu: geom23_platform::info::cpu::CpuInfo {
                model: "Test CPU".to_string(),
                cores_physical: 8,
                cores_logical: 16,
                usage_total: 0.25,
                usage_per_core: Vec::new(),
            },
            uptime: Duration::from_secs(7),
            ..Telemetry::default()
        };

        let v = TelemetryView::from_telemetry(&t);
        assert!((v.avg_ms - 16.0).abs() < 0.01);
        assert!((v.p99_ms - 20.0).abs() < 0.01);
        assert!((v.cpu_pct - 25.0).abs() < 0.01);
        assert_eq!(v.samples, 120);
        assert_eq!(v.uptime, Duration::from_secs(7));
        assert!(v.gpu.is_none());
    }




    #[test]
    fn end_frame_copies_platform_timing() {
        // sdk · FrameTiming = FrameSample<4>（platform::window 的别名）
        //   纯数据，测试里直接构造，不依赖真窗口
        //   来源 01_geom23_sdk/platform/src/window.rs
        let timing = super::FrameTiming {
            total: ms(20),
            stages: [ms(2), ms(15), ms(1), ms(2)],
            accounted: ms(20),
            unaccounted: Duration::ZERO,
        };

        let mut collector = super::StatsCollector::new();
        collector.end_frame(Some(timing));
        // 强制刷新，不等 100ms 节流。
        collector.refresh(1);

        let t = collector.snapshot();
        assert_eq!(collector.frame_samples(), 1);
        assert!((t.phases.wait.avg_ms - 2.0).abs() < 0.01);
        assert!((t.phases.logic.avg_ms - 15.0).abs() < 0.01);
        assert!((t.phases.paint.avg_ms - 1.0).abs() < 0.01);
        assert!((t.phases.present.avg_ms - 2.0).abs() < 0.01);
        assert!((t.frame.avg.as_secs_f32() * 1000.0 - 20.0).abs() < 0.01);
    }

    #[test]
    fn end_frame_without_timing_records_nothing() {
        let mut collector = super::StatsCollector::new();
        collector.end_frame(None);
        collector.refresh(1);
        assert_eq!(collector.frame_samples(), 0);
        assert_eq!(collector.snapshot().phases, super::FramePhases::default());
    }



    #[test]
    fn console_log_prints_once_per_second() {
        let telemetry = Telemetry {
            gpu: Some(GpuTelemetry {
                utilization: Some(0.5),
                ..GpuTelemetry::default()
            }),
            ..Telemetry::default()
        };
        let view = TelemetryView {
            gpu: TelemetryView::from_telemetry(&telemetry).gpu,
            ..TelemetryView::default()
        };

        let mut log = ConsoleLog::new();
        assert!(log.poll(&view).is_some());
        assert!(log.poll(&view).is_none());

        let next_second = TelemetryView {
            uptime: Duration::from_secs(1),
            ..view
        };
        let line = log.poll(&next_second).expect("下一秒应再输出一行");
        assert!(line.contains("50.0%"), "{line}");
    }



    #[test]
    fn console_line_and_panel_share_the_na_wording() {
        // 取不到利用率时，面板与日志必须写同一个 `N/A`（曾经各写一份，宽度还不同）。
        let view = TelemetryView::default();
        assert!(
            view.console_line(3).contains("N/A"),
            "{}",
            view.console_line(3)
        );
        assert!(
            view.console_line(3).starts_with("[   3s]"),
            "{}",
            view.console_line(3)
        );

        let gpu_only_util_missing = TelemetryView {
            gpu: Some(GpuView {
                device_name: "X".into(),
                ..GpuView::default()
            }),
            ..TelemetryView::default()
        };
        // `Some(GpuView)` 但利用率取不到，与「完全没开 gpu feature」同一种措辞。
        assert!(gpu_only_util_missing.console_line(0).contains("N/A"));
        assert_eq!(
            gpu_only_util_missing
                .gpu
                .as_ref()
                .unwrap()
                .utilization_text(),
            "  N/A"
        );
    }

    /// 引擎开发工程师：「2D/CPU」这类前缀只允许有一个拼装点（`render_state::RenderState::tag`），
    /// 面板与控制台必须逐字一致。这里双侧断言，防止有人只改一边的 `format!`。
    #[test]
    fn panel_and_console_share_the_render_state_prefix() {
        use crate::render_state::RenderState;
        use geom23_core::view::{Driver, Path};

        let state = RenderState::new(Path::Viewport3d, Driver::Gpu).with_api(Some("vulkan"));
        let view = TelemetryView {
            render: state,
            ..TelemetryView::default()
        };

        assert_eq!(view.state_text(), "3D/GPU(vulkan)");
        // 面板第一行（宽 / 窄两种排版都要有）。
        let mut sink = CaptureSink::new();
        sink.push(&view, false);
        assert!(sink.lines[0].0.starts_with("3D/GPU(vulkan)"));
        sink.clear();
        sink.push(&view, true);
        assert!(sink.lines[0].0.starts_with("3D/GPU(vulkan)"));
        // 控制台在 `[   7s]` 之后立刻是同一个词。
        let line = view.console_line(7);
        assert!(line.starts_with("[   7s] 3D/GPU(vulkan) · "), "{line}");
    }

    /// 引擎开发工程师：CPU 路径下前缀写 `2D/CPU`，而不是「有 GPU 采集源就是 GPU」。
    #[test]
    fn state_prefix_is_not_inferred_from_gpu_telemetry() {
        use geom23_core::view::{Driver, Path};

        let view = TelemetryView {
            gpu: Some(GpuView {
                device_name: "NVIDIA GeForce RTX 4070".into(),
                utilization_pct: Some(12.0),
                ..GpuView::default()
            }),
            render: crate::render_state::RenderState::new(Path::Canvas2d, Driver::Cpu),
            ..TelemetryView::default()
        };
        assert_eq!(view.state_text(), "2D/CPU");
        let mut sink = CaptureSink::new();
        sink.push(&view, false);
        assert!(sink.lines[0].0.starts_with("2D/CPU"));
    }

    #[test]
    fn memory_line_reports_values_when_present() {
        let v = TelemetryView {
            mem: Some(MemTelemetry {
                process_rss: Some(187 << 20),
                system_total: Some(32 << 30),
                system_available: Some(12 << 30),
            }),
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let mem = &sink.lines[2].0;
        // `WS` 标出这是工作集；字节只走 format_size，这里不另写换算。
        assert!(mem.contains("WS 187 MB"), "{mem}");
        assert!(mem.contains("SYS 12.0 GB / 32.0 GB"), "{mem}");
        assert!(!mem.contains("N/A"), "{mem}");
    }

    #[test]
    fn memory_line_writes_na_when_unavailable() {
        // `mem` 整体 None：两格都写 N/A，不许写 0 MB（0 会被读成真的没占内存）。
        let v = TelemetryView::default();
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let mem = &sink.lines[2].0;
        assert!(mem.contains("WS N/A"), "{mem}");
        assert!(mem.contains("SYS N/A"), "{mem}");
        assert!(!mem.contains("0 MB"), "{mem}");

        // 部分取不到：工作集有值、整机缺一项 → 整机格 N/A，工作集格不动。
        let partial = TelemetryView {
            mem: Some(MemTelemetry {
                process_rss: Some(4 << 20),
                system_total: None,
                system_available: Some(8 << 30),
            }),
            ..TelemetryView::default()
        };
        sink.clear();
        sink.push(&partial, false);
        let line = &sink.lines[2].0;
        assert!(line.contains("WS 4.00 MB"), "{line}");
        assert!(line.contains("SYS N/A"), "{line}");
    }

    #[test]
    fn our_bytes_none_shows_na_and_keeps_vram_cell() {
        // 账本未接上：`our_bytes = None`，整机 VRAM 格照旧，两格互不顶替。
        let v = TelemetryView {
            gpu: Some(GpuView {
                used_bytes: 2 << 30,
                total_bytes: 8 << 30,
                our_bytes: None,
                ..GpuView::default()
            }),
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let gpu = &sink.lines[3].0;
        assert!(gpu.contains("VRAM"), "{gpu}");
        assert!(gpu.contains("OUR N/A"), "{gpu}");
        assert!(!gpu.contains("OUR 0 B"), "{gpu}");
    }

    #[test]
    fn our_bytes_and_vram_are_distinct_cells() {
        let v = TelemetryView {
            gpu: Some(GpuView {
                used_bytes: 512 << 20,
                total_bytes: 8 << 30,
                our_bytes: Some(187 << 20),
                ..GpuView::default()
            }),
            ..TelemetryView::default()
        };
        let mut sink = CaptureSink::new();
        sink.push(&v, false);
        let gpu = &sink.lines[3].0;
        // 整机与我方各有独立标签，数字不串格。
        assert!(gpu.contains("VRAM 512 MB / 8.00 GB"), "{gpu}");
        assert!(gpu.contains("OUR 187 MB"), "{gpu}");
    }

    #[test]
    fn panel_and_console_share_the_our_bytes_wording() {
        let view = TelemetryView {
            gpu: Some(GpuView {
                utilization_pct: Some(12.0),
                our_bytes: Some(187 << 20),
                ..GpuView::default()
            }),
            ..TelemetryView::default()
        };
        let our = view.gpu.as_ref().unwrap().our_text();
        assert!(view.console_line(0).contains(&our), "{}", view.console_line(0));

        // 取不到时面板与日志都是同一个 `OUR N/A`。
        let missing = TelemetryView {
            gpu: Some(GpuView::default()),
            ..TelemetryView::default()
        };
        assert_eq!(missing.gpu.as_ref().unwrap().our_text(), "OUR N/A");
        assert!(missing.console_line(0).contains("OUR N/A"));
    }
}
