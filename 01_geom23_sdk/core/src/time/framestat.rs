// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧耗时统计，滚动窗口给出均值、中位数、P95、P99 与卡顿事件。
//! 参数和返回：FrameStats::new(window)；push(Duration)；summary() -> FrameSummary。
//! 一般用法：画质自动降档、性能面板读数都读这里的分位数，不要用帧率判断。
//! 用在案例：暂无
//! 公式：FPS = 1e9 / 平均帧时长（ns）；P95 = 排序后第 ⌈0.95·n⌉ 个样本（最近秩、不插值）；1% low = 最差 1% 帧时长的均值
//! 符号：n 窗口样本数；ns 纳秒；P95 第 95 百分位帧时长；⌈·⌉ 向上取整
//! 核心思想：环形窗口只留最近 n 帧，分位用最近秩保证多次读取稳定；零帧时长按 0 处理而不是除零得 Inf

use std::time::Duration;

use crate::container::ring::RingBuffer;

/// 默认采样窗口：约 2 秒 @60fps。
pub const DEFAULT_WINDOW: usize = 120;

/// 预算取数窗口（`00_doc/00_必读/03_geom23 USD 规范.md` §7.1 口径）：连续 600 帧。
pub const BENCH_WINDOW: usize = 600;

/// 预热丢弃帧数：前 60 帧不进预算统计（建窗 / 首次落笔的台阶不算稳态）。
pub const BENCH_WARMUP: usize = 60;

/// 卡顿事件留痕条数：最近 10 次，定长轮转、构造后零分配。
pub const STUTTER_EVENT_LIMIT: usize = 10;

/// 卡顿判据：帧时间超过窗口中位数的这个倍数记一次卡顿。
pub const STUTTER_RATIO: f64 = 2.0;

/// 三位小数毫秒打印的量化下限（纳秒）：`< 0.0005 ms`（500 ns）会被 `{:.3}` 打成 `0.000`。
///
/// 这是 #43 的判据常量：贴下限的读数**不许当 0**（0 会被读成「这一帧真的没成本」），
/// 也**不许据此判达标**（中位被量化成 0 不等于实测为 0）；必须看同帧的原始纳秒行。
pub const MS3_PRINT_FLOOR_NS: u64 = 500;

/// 读数是否贴三位小数毫秒的打印下限（#43）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorVerdict {
    /// 原始纳秒高于打印下限，毫秒行可用于判达标。
    Measurable,
    /// 低于打印下限：毫秒可能显示为 `0.000`，不得当 0、不得判达标，只能标「贴下限未证实」。
    Clamped,
}

/// 按原始纳秒判定是否贴打印下限。严格小于 500 ns 才判 `Clamped`，
/// 与 `demo_ui::fps_probe` 的 `< 0.0005 ms` 文案口径一致。
pub fn floor_verdict(median_ns: u64) -> FloorVerdict {
    if median_ns < MS3_PRINT_FLOOR_NS {
        FloorVerdict::Clamped
    } else {
        FloorVerdict::Measurable
    }
}

/// 卡顿帧的三类归因快照（#35）。
///
/// 采集钩子划在**帧末**：渲染侧 `RenderStats::end_frame()` 之后、`FrameStats::push` 之前，
/// 由帧循环把本帧的 draw / upload / alloc 填进来：
/// - `draw_calls`、`uploaded_bytes` 来自 `RenderStats`（`record_draw` / `record_upload`）；
/// - `allocations` 来自计数分配器（`tools/steady_alloc` 的每帧增量；CPU 软渲染路径没有
///   GPU 上传，`uploaded_bytes` 为 0 是「该路径无上传」，不是漏记）。
///
/// 生产渲染循环（`gpu/viewport.rs`）与 engine 统计的接线分别归 B 组 / engine 侧；
/// 本结构只负责定长对齐存储与随卡顿事件取回，`a_measure` 已在 CPU 路径真实填值证明。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StutterSnapshot {
    /// 本帧 draw call 次数（CPU 软渲染路径为案例提交的 `draw_mesh` 次数）。
    pub draw_calls: u32,
    /// 本帧实际上传字节数（CPU 软渲染无 GPU 上传时为 0）。
    pub uploaded_bytes: u64,
    /// 本帧堆分配次数（计数分配器每帧增量）。
    pub allocations: u64,
}

/// 一次卡顿事件：帧时间超过中位数 2 倍的那一帧（卡顿口径）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StutterEvent {
    /// 帧序号（从 1 起，按 `push` 次数计）。
    pub frame_index: u64,
    /// 该帧耗时。
    pub dt: Duration,
    /// 事件发生时窗口中位数。
    pub median: Duration,
    /// `dt / median`；中位数为 0 时记 0。
    pub ratio: f64,
    /// 该帧的 draw / upload / alloc 归因快照（#35）；未接采集点时为全 0 的默认值。
    pub snapshot: StutterSnapshot,
}

/// 帧耗时分布。
#[derive(Debug)]
pub struct FrameStats {
    buf: RingBuffer<Duration>,
    /// 与 [`buf`] 对齐的帧序号（入窗次序，从 1 起）。
    seqs: RingBuffer<u64>,
    /// 与 [`buf`] 对齐的每帧归因快照（#35）；`push` 未带快照时为默认值。
    snapshots: RingBuffer<StutterSnapshot>,
    /// 最近 [`STUTTER_EVENT_LIMIT`] 次卡顿事件，定长轮转。
    events: RingBuffer<StutterEvent>,
    /// 已入窗帧数（同时是下一帧的序号）。
    frame_seq: u64,
}

impl FrameStats {
    /// 建一个窗口为 `window` 帧的统计器。`window == 0` 会退化成「只记最近一帧」。
    pub fn new(window: usize) -> Self {
        Self {
            buf: RingBuffer::with_capacity(window),
            seqs: RingBuffer::with_capacity(window),
            snapshots: RingBuffer::with_capacity(window),
            events: RingBuffer::with_capacity(STUTTER_EVENT_LIMIT),
            frame_seq: 0,
        }
    }

    /// 窗口容量（帧数）。
    pub fn window(&self) -> usize {
        self.buf.capacity()
    }

    /// 已采样帧数（达到窗口容量后不再增长）。
    pub fn samples(&self) -> usize {
        self.buf.len()
    }

    /// 记录一帧的耗时。每帧调一次，零分配。
    ///
    /// 没有归因快照的调用方（如只关心耗时的旧接线）走这里，快照记全 0；
    /// 需要 draw / upload / alloc 归因的帧循环改用 [`Self::push_with_snapshot`]。
    pub fn push(&mut self, dt: Duration) {
        self.push_with_snapshot(dt, StutterSnapshot::default());
    }

    /// 记录一帧的耗时与该帧的 draw / upload / alloc 归因快照（#35）。
    ///
    /// 快照与耗时、帧序号在同一次写入里进各自的定长环，窗口滚动时三者一起覆盖，
    /// 因此卡顿事件取回的快照一定属于那一帧，不会错位。
    pub fn push_with_snapshot(&mut self, dt: Duration, snapshot: StutterSnapshot) {
        self.frame_seq = self.frame_seq.saturating_add(1);
        self.buf.push(dt);
        self.seqs.push(self.frame_seq);
        self.snapshots.push(snapshot);
    }

    /// 最近一帧耗时。
    pub fn last(&self) -> Duration {
        self.buf.last().unwrap_or_default()
    }

    /// 汇总当前窗口。**会分配并排序**，只在显示时（≤10Hz）调。
    pub fn summary(&mut self) -> FrameSummary {
        let mut nanos: Vec<u64> = self.buf.iter().map(|d| d.as_nanos() as u64).collect();
        let samples = nanos.len();
        if samples == 0 {
            self.events.clear();
            return FrameSummary::default();
        }

        nanos.sort_unstable();

        let sum: u64 = nanos.iter().sum();
        let avg_ns = sum / samples as u64;
        let median_ns = percentile(&nanos, 50);

        // 1% low：取最差的那 `k` 帧求平均帧耗时，再反算 FPS。至少取 1 帧。
        let k = (samples / 100).max(1);
        let worst_sum: u64 = nanos[samples - k..].iter().sum();
        let worst_avg_ns = worst_sum / k as u64;

        self.refresh_stutters(median_ns);

        FrameSummary {
            samples,
            last: self.last(),
            avg: Duration::from_nanos(avg_ns),
            p50: Duration::from_nanos(median_ns),
            p95: Duration::from_nanos(percentile(&nanos, 95)),
            p99: Duration::from_nanos(percentile(&nanos, 99)),
            worst: Duration::from_nanos(*nanos.last().unwrap_or(&0)),
            one_percent_low_fps: fps_from_nanos(worst_avg_ns),
            fps: fps_from_nanos(avg_ns),
        }
    }

    /// 窗口内卡顿帧数：帧时间 > 中位数 [`STUTTER_RATIO`] 倍。
    pub fn stutter_count(&self) -> usize {
        let Some(median) = self.median_ns() else { return 0 };
        let threshold = (median as f64 * STUTTER_RATIO).ceil() as u64;
        self.buf.iter().filter(|d| d.as_nanos() as u64 > threshold).count()
    }

    /// 最近 [`STUTTER_EVENT_LIMIT`] 次卡顿事件（最老 → 最新）。
    pub fn stutter_events(&self) -> impl Iterator<Item = &StutterEvent> {
        self.events.iter()
    }

    /// 中位数（纳秒）；空窗口返回 `None`。
    fn median_ns(&self) -> Option<u64> {
        let mut nanos: Vec<u64> = self.buf.iter().map(|d| d.as_nanos() as u64).collect();
        if nanos.is_empty() {
            return None;
        }
        nanos.sort_unstable();
        Some(percentile(&nanos, 50))
    }

    /// 按当前中位数重刷卡顿事件环：只留超过阈值的帧，最近 10 次轮转。
    fn refresh_stutters(&mut self, median_ns: u64) {
        self.events.clear();
        let threshold = (median_ns as f64 * STUTTER_RATIO).ceil() as u64;
        for ((seq, dt), snapshot) in self
            .seqs
            .iter()
            .zip(self.buf.iter())
            .zip(self.snapshots.iter())
        {
            let dt_ns = dt.as_nanos() as u64;
            if dt_ns > threshold {
                let ratio = if median_ns == 0 { 0.0 } else { dt_ns as f64 / median_ns as f64 };
                self.events.push(StutterEvent {
                    frame_index: *seq,
                    dt: *dt,
                    median: Duration::from_nanos(median_ns),
                    ratio,
                    snapshot: *snapshot,
                });
            }
        }
    }

    /// 清空窗口，容量不变。
    pub fn clear(&mut self) {
        self.buf.clear();
        self.seqs.clear();
        self.snapshots.clear();
        self.events.clear();
        self.frame_seq = 0;
    }
}

/// 升序切片上取第 `pct` 百分位，取整规则：**最近秩（nearest rank）**。
///
/// `rank = ceil(n × pct / 100)`（1 起），索引取 `rank - 1`，越界夹到最后一帧。
/// 120 帧窗口的 p99 因此是第 119 帧——与 `00_doc/00_必读/03_geom23 USD 规范.md` 的口径一致。
///
/// 不做插值：几十个样本插值只是把误差藏进小数位。
fn percentile(sorted_nanos: &[u64], pct: u32) -> u64 {
    debug_assert!(!sorted_nanos.is_empty());
    let n = sorted_nanos.len();
    let rank = ((n as u64 * pct as u64).div_ceil(100)).max(1) as usize;
    sorted_nanos[(rank - 1).min(n - 1)]
}

/// 平均帧耗时换 FPS。`0` 帧耗时返回 `0`，不返回 `inf`。
fn fps_from_nanos(ns: u64) -> f32 {
    if ns == 0 {
        return 0.0;
    }
    1_000_000_000.0 / ns as f32
}

/// 一帧窗口的汇总结果。`Copy`：只有数字，展示层随便传。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameSummary {
    /// 参与统计的帧数（不足窗口容量时如实偏小）。
    pub samples: usize,
    /// 最近一帧耗时。
    pub last: Duration,
    /// 平均帧耗时。
    pub avg: Duration,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    /// 窗口内最差的一帧。
    pub worst: Duration,
    /// 最差 1% 帧的平均帧耗时换算的 FPS。
    pub one_percent_low_fps: f32,
    /// 由平均帧耗时反算的 FPS。
    pub fps: f32,
}

#[cfg(test)]
mod tests {
    use super::{
        floor_verdict, FloorVerdict, FrameStats, StutterSnapshot, fps_from_nanos,
    };
    use std::time::Duration;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn empty_window_summarizes_to_zero() {
        let mut stats = FrameStats::new(8);
        let s = stats.summary();
        assert_eq!(s.samples, 0);
        assert_eq!(s.fps, 0.0);
        assert_eq!(s.avg, Duration::ZERO);
        assert_eq!(stats.stutter_count(), 0);
        assert_eq!(stats.stutter_events().count(), 0);
    }

    #[test]
    fn constant_frame_time_gives_matching_fps() {
        let mut stats = FrameStats::new(8);
        for _ in 0..8 {
            stats.push(Duration::from_nanos(16_666_667));
        }
        let s = stats.summary();
        assert_eq!(s.samples, 8);
        assert!((s.fps - 60.0).abs() < 0.01, "fps = {}", s.fps);
        assert_eq!(s.p50, s.p99);
    }

    #[test]
    fn percentiles_are_nearest_rank_without_interpolation() {
        let mut stats = FrameStats::new(20);
        for ms_value in 1..=20 {
            stats.push(ms(ms_value));
        }
        let s = stats.summary();
        // 20 个样本：p50 → 第 10 个（10ms），p95 → 第 19 个（19ms），p99 → 第 20 个（20ms）。
        assert_eq!(s.p50, ms(10));
        assert_eq!(s.p95, ms(19));
        assert_eq!(s.p99, ms(20));
        assert_eq!(s.worst, ms(20));
    }

    #[test]
    fn one_percent_low_uses_worst_frames_average() {
        // 100 帧：99 帧 10ms、1 帧 100ms。最差 1% = 1 帧 → 100ms → 10 fps。
        let mut stats = FrameStats::new(100);
        for _ in 0..99 {
            stats.push(ms(10));
        }
        stats.push(ms(100));
        let s = stats.summary();
        assert_eq!(s.samples, 100);
        assert!((s.one_percent_low_fps - 10.0).abs() < 0.01, "1% low = {}", s.one_percent_low_fps);
        assert!((s.fps - 1000.0 / 10.9).abs() < 0.5, "fps = {}", s.fps);
    }

    #[test]
    fn window_keeps_only_latest_samples() {
        let mut stats = FrameStats::new(4);
        for _ in 0..6 {
            stats.push(ms(5));
        }
        assert_eq!(stats.samples(), 4);
        assert_eq!(stats.summary().samples, 4);
    }

    #[test]
    fn zero_duration_does_not_divide_by_zero() {
        assert_eq!(fps_from_nanos(0), 0.0);
    }

    #[test]
    fn stutter_counts_frames_over_twice_median() {
        // 19 帧 5ms + 1 帧 20ms：中位数 5ms，阈值 10ms；20ms 记一次卡顿。
        let mut stats = FrameStats::new(20);
        for _ in 0..19 {
            stats.push(ms(5));
        }
        stats.push(ms(20));
        let s = stats.summary();
        assert_eq!(s.p50, ms(5));
        assert_eq!(stats.stutter_count(), 1);
        let events: Vec<_> = stats.stutter_events().collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].dt, ms(20));
        assert!((events[0].ratio - 4.0).abs() < 1e-6);
    }

    #[test]
    fn stutter_events_ring_keeps_only_latest_ten() {
        let mut stats = FrameStats::new(100);
        // 常态 1ms，每帧都尖峰到 5ms（> 2×1ms = 2ms），共 15 次。
        for i in 0..15 {
            stats.push(ms(1));
            stats.push(ms(5));
            let _ = i;
        }
        let _ = stats.summary();
        assert_eq!(stats.stutter_count(), 15);
        let events: Vec<_> = stats.stutter_events().collect();
        assert_eq!(events.len(), super::STUTTER_EVENT_LIMIT, "环定长 10 次轮转");
        // 留的是最近 10 次：最后一次事件的序号是最后一帧（第 30 帧）。
        assert_eq!(events.last().unwrap().frame_index, 30);
    }

    #[test]
    fn stutter_index_follows_push_sequence_after_window_rolls() {
        let mut stats = FrameStats::new(4);
        for i in 1..=6 {
            stats.push(ms(if i == 6 { 20 } else { 5 }));
        }
        let _ = stats.summary();
        let events: Vec<_> = stats.stutter_events().collect();
        assert_eq!(events.len(), 1);
        // 窗口滚过两轮，序号仍记真实第 6 帧，不是环内位置。
        assert_eq!(events[0].frame_index, 6);
    }

    #[test]
    fn stutter_event_carries_attached_snapshot() {
        // #35：19 帧常态 + 1 帧卡顿；卡顿帧带 draw/upload/alloc 三类快照。
        let mut stats = FrameStats::new(20);
        for _ in 0..19 {
            stats.push_with_snapshot(
                ms(5),
                StutterSnapshot {
                    draw_calls: 1,
                    uploaded_bytes: 0,
                    allocations: 2,
                },
            );
        }
        stats.push_with_snapshot(
            ms(20),
            StutterSnapshot {
                draw_calls: 7,
                uploaded_bytes: 4096,
                allocations: 33,
            },
        );
        let _ = stats.summary();
        let events: Vec<_> = stats.stutter_events().collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].frame_index, 20);
        assert_eq!(
            events[0].snapshot,
            StutterSnapshot {
                draw_calls: 7,
                uploaded_bytes: 4096,
                allocations: 33,
            }
        );
    }

    #[test]
    fn snapshot_ring_stays_aligned_after_window_rolls() {
        // 窗口容量 4：滚过两轮后，卡顿事件取回的快照必须是卡顿那一帧的，不是旧帧的。
        let mut stats = FrameStats::new(4);
        for i in 1..=8 {
            let (dt, snap) = if i == 7 {
                (
                    ms(20),
                    StutterSnapshot {
                        draw_calls: 9,
                        uploaded_bytes: 8192,
                        allocations: 77,
                    },
                )
            } else {
                (ms(5), StutterSnapshot::default())
            };
            stats.push_with_snapshot(dt, snap);
        }
        let _ = stats.summary();
        let events: Vec<_> = stats.stutter_events().collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].frame_index, 7);
        assert_eq!(events[0].snapshot.draw_calls, 9);
        assert_eq!(events[0].snapshot.uploaded_bytes, 8192);
        assert_eq!(events[0].snapshot.allocations, 77);
    }

    #[test]
    fn floor_verdict_matches_500ns_boundary() {
        assert_eq!(floor_verdict(0), FloorVerdict::Clamped);
        assert_eq!(floor_verdict(499), FloorVerdict::Clamped);
        assert_eq!(floor_verdict(500), FloorVerdict::Measurable);
        assert_eq!(floor_verdict(460_900), FloorVerdict::Measurable);
    }
}