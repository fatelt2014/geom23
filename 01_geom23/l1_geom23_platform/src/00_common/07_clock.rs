//! 平台时钟（公共层，`平台适配.md` §4 `clock`）：契约 `clock::Clock` 的实现。
//!
//! 一句话：全家族唯一时间源（`00_doc/00_契约.md` §2.5）。两种实现，`delta` 的来源不同：
//!
//! - [`SystemClock`]：`delta` 取本机单调时钟（`Instant`），独立运行 / 离线 / 没有显示器的场景；
//! - [`VsyncClock`]：`delta` 取 [`VsyncBackend::wait`](crate::backend::VsyncBackend::wait) 给的
//!   [`VsyncTick`] 时间戳——内核 `run_frame(&mut dyn Clock)` 直接吃它就能跟显示节拍对齐
//!   （看板 2026-12-25 裁定：platform 补 `VsyncClock`，不新增契约方法）。
//!
//! 两者共用同一条时间轴规则：秒（f64）、单调不回退、基准是进程内单调时钟；
//! `epoch()` 是创建时刻的挂钟秒，同一进程内恒定；`now()` = `epoch + 已过单调秒`。

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use geom23_contracts::clock::{Clock, FrameClock, TimeScale, WakeSource};

use crate::backend::VsyncTick;

/// 唤醒原因位：输入到达。
pub const WAKE_INPUT: u8 = 1 << 0;
/// 唤醒原因位：脏标记。
pub const WAKE_DIRTY: u8 = 1 << 1;
/// 唤醒原因位：异步任务完成。
pub const WAKE_JOB_DONE: u8 = 1 << 2;
/// 唤醒原因位：动画 / 计时器到期。
pub const WAKE_TIMER: u8 = 1 << 3;
/// 唤醒原因位：外部请求。
pub const WAKE_EXTERNAL: u8 = 1 << 4;

/// 把唤醒原因折成位。
const fn wake_bit(source: WakeSource) -> u8 {
    match source {
        WakeSource::Input => WAKE_INPUT,
        WakeSource::Dirty => WAKE_DIRTY,
        WakeSource::JobDone => WAKE_JOB_DONE,
        WakeSource::Timer => WAKE_TIMER,
        WakeSource::External => WAKE_EXTERNAL,
    }
}

/// 平台时钟：契约 [`Clock`] 的实现（Stable）。
#[derive(Debug)]
pub struct SystemClock {
    /// 纪元起点（创建时刻的挂钟秒），恒定。
    epoch: f64,
    /// 单调基准。
    origin: Instant,
    /// 时间缩放。
    scale: TimeScale,
    /// 上一帧推进时 `origin` 已过的真实秒。
    last_poll: f64,
    /// 截至上一帧的累计真实秒（受暂停影响前的「时间轴」）。
    real: f64,
    /// 当前帧序号。
    frame_index: u64,
    /// 上一帧缩放后的 delta。
    last_delta: f64,
    /// 声明的帧间隔（秒）；`0` 表示不按固定间隔唤醒。
    frame_interval: f64,
    /// 待取走的唤醒原因位。
    wakes: u8,
    /// 上一帧快照（帧间隔守卫用）。
    last_snapshot: Option<FrameClock>,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClock {
    /// 以当前时刻为纪元起点新建。
    pub fn new() -> Self {
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        Self::with_epoch(wall)
    }

    /// 用给定纪元起点新建（挂钟秒，测试或嵌入式时间基准用）。
    pub fn with_epoch(epoch: f64) -> Self {
        Self {
            epoch,
            origin: Instant::now(),
            scale: TimeScale::Normal,
            last_poll: 0.0,
            real: 0.0,
            frame_index: 0,
            last_delta: 0.0,
            frame_interval: 0.0,
            wakes: 0,
            last_snapshot: None,
        }
    }

    /// 按给定的真实间隔推进一帧（不读系统时钟，供测试与垂直同步时间戳直接喂入）。
    ///
    /// 这是 [`Clock::frame`] 的确定性内核：帧间隔守卫、缩放、序号与快照都在这里。
    pub fn step(&mut self, real_delta: f64) -> FrameClock {
        let real_delta = if real_delta.is_finite() {
            real_delta.max(0.0)
        } else {
            0.0
        };
        // 同一帧内重复调用不重复推进：声明了帧间隔且还没到点，返回上一份快照。
        if let Some(snapshot) = self.last_snapshot {
            if self.frame_interval > 0.0 && real_delta < self.frame_interval {
                return snapshot;
            }
        }
        let factor = match self.scale {
            TimeScale::Normal => 1.0,
            TimeScale::Paused => 0.0,
            // 非正倍速按 Paused 处理（契约 `TimeScale::Scaled` 的约定）。
            TimeScale::Scaled(speed) if speed > 0.0 && speed.is_finite() => speed,
            TimeScale::Scaled(_) => 0.0,
        };
        self.real += real_delta;
        self.frame_index += 1;
        self.last_delta = real_delta * factor;
        let snapshot = FrameClock {
            now: self.epoch + self.real,
            delta: self.last_delta,
            frame_index: self.frame_index,
        };
        self.last_snapshot = Some(snapshot);
        snapshot
    }

    /// 取走并清空全部唤醒原因位（内核在帧末调用）。
    pub fn take_wake_mask(&mut self) -> u8 {
        core::mem::take(&mut self.wakes)
    }

    /// 当前是否有待取走的唤醒原因。
    pub fn has_wake(&self) -> bool {
        self.wakes != 0
    }

    /// 某个唤醒原因是否待取走。
    pub fn is_woken(&self, source: WakeSource) -> bool {
        self.wakes & wake_bit(source) != 0
    }

    /// 已推进的帧数。
    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// 上一帧缩放后的 delta（秒）。
    pub fn last_delta(&self) -> f64 {
        self.last_delta
    }

    /// 声明的帧间隔（秒）。
    pub fn frame_interval(&self) -> f64 {
        self.frame_interval
    }
}

impl Clock for SystemClock {
    fn epoch(&self) -> f64 {
        self.epoch
    }

    fn now(&self) -> f64 {
        self.epoch + self.origin.elapsed().as_secs_f64()
    }

    fn frame(&mut self) -> FrameClock {
        let polled = self.origin.elapsed().as_secs_f64();
        let elapsed = (polled - self.last_poll).max(0.0);
        if let Some(snapshot) = self.last_snapshot {
            if self.frame_interval > 0.0 && elapsed < self.frame_interval {
                // 间隔未到：不推进、不挪基准，仍返回上一份快照。
                return snapshot;
            }
        }
        self.last_poll = polled;
        self.step(elapsed)
    }

    fn set_scale(&mut self, scale: TimeScale) {
        self.scale = scale;
    }

    fn scale(&self) -> TimeScale {
        self.scale
    }

    fn wake(&mut self, source: WakeSource) {
        self.wakes |= wake_bit(source);
    }

    fn set_frame_interval(&mut self, seconds: f64) {
        self.frame_interval = if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            0.0
        };
    }
}

/// 默认标称帧间隔：60 Hz。
pub const DEFAULT_FRAME_INTERVAL: f64 = 1.0 / 60.0;

/// 把外部给的周期收成能用的正有限值，非法一律回落 [`DEFAULT_FRAME_INTERVAL`]。
fn sane_period(period: f64) -> f64 {
    if period.is_finite() && period > 0.0 {
        period
    } else {
        DEFAULT_FRAME_INTERVAL
    }
}

/// 垂直同步时钟：契约 [`Clock`] 的第二种实现，`delta` 取显示节拍的时间戳。
///
/// 用法（内核 `run_frame(&mut dyn Clock)` 之前各来一次）：
/// ```text
/// let tick = vsync.wait();     // 阻塞到下一个节拍
/// clock.feed(tick);            // 记下时间戳（顺带用 tick.interval 校准标称周期）
/// driver.run_frame(&mut clock) // 内部 clock.frame() 取 now / delta / frame_index
/// ```
///
/// 口径（看板 2026-12-25 裁定）：
/// - `now` / `delta` / `frame_index` 全取自 [`VsyncTick`] 时间戳；**首帧 `delta` 恒 0**；
/// - `delta` = 本次 `stamp` − 上次 `stamp`，时间戳回拨（变小）**夹 0**，不出负值；
/// - 没喂节拍时退化成按标称刷新率 `period` 推进（`set_frame_interval` 改它），首帧仍 0；
/// - 时间缩放 / 暂停 / 唤醒位 / 帧间隔守卫复用 [`SystemClock`]，两条时间轴口径一致。
#[derive(Debug)]
pub struct VsyncClock {
    /// 时间轴、缩放、唤醒位、帧序号都在这里；本类型只负责算出「这一帧的 delta」。
    inner: SystemClock,
    /// 标称帧间隔（秒），无节拍时按它推进。
    period: f64,
    /// 上一次进帧用的节拍时间戳；`None` 表示还没吃过节拍（首个节拍按首帧算，delta 恒 0）。
    last_tick: Option<f64>,
    /// 无节拍时间轴上的上一个点；首帧落地后开始每帧加一个 `period`。
    last_fallback: Option<f64>,
    /// 已收到、还没进帧的节拍。
    pending: Option<VsyncTick>,
}

impl VsyncClock {
    /// 用标称帧间隔（秒）新建；非法周期回落 60 Hz。
    pub fn new(period: f64) -> Self {
        Self::with_epoch(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0),
            period,
        )
    }

    /// 用给定纪元起点与标称帧间隔新建（测试用）。
    pub fn with_epoch(epoch: f64, period: f64) -> Self {
        Self {
            inner: SystemClock::with_epoch(epoch),
            period: sane_period(period),
            last_tick: None,
            last_fallback: None,
            pending: None,
        }
    }

    /// 收一个节拍：记下时间戳，并用它的 `interval` 校准标称周期（非法间隔忽略）。
    ///
    /// 同一帧内多次收到只保留最后一个——进帧只看最新那次节拍。
    pub fn feed(&mut self, tick: VsyncTick) {
        if tick.interval.is_finite() && tick.interval > 0.0 {
            self.period = tick.interval;
        }
        self.pending = Some(tick);
    }

    /// 当前标称帧间隔（秒）。
    pub fn period(&self) -> f64 {
        self.period
    }

    /// 是否有还没进帧的节拍。
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// 算这一帧的真实 delta（秒），并推进时间戳。
    fn next_delta(&mut self) -> f64 {
        match self.pending.take() {
            Some(tick) => {
                // 吃第一个节拍时没有前一个时间戳：按首帧处理，delta 恒 0。
                let delta = self
                    .last_tick
                    .map_or(0.0, |last| (tick.stamp - last).max(0.0));
                self.last_tick = Some(tick.stamp);
                // 换回节拍时间轴后，退化轴上的点不再有意义。
                self.last_fallback = None;
                if delta.is_finite() {
                    delta
                } else {
                    0.0
                }
            }
            // 没有节拍：按标称周期推进，让 now 与帧序号照走（首帧仍 0）。
            None => match self.last_fallback {
                Some(prev) => {
                    self.last_fallback = Some(prev + self.period);
                    self.period
                }
                None => {
                    self.last_fallback = Some(0.0);
                    0.0
                }
            },
        }
    }

    /// 取走并清空全部唤醒原因位。
    pub fn take_wake_mask(&mut self) -> u8 {
        self.inner.take_wake_mask()
    }

    /// 当前是否有待取走的唤醒原因。
    pub fn has_wake(&self) -> bool {
        self.inner.has_wake()
    }

    /// 某个唤醒原因是否待取走。
    pub fn is_woken(&self, source: WakeSource) -> bool {
        self.inner.is_woken(source)
    }

    /// 已推进的帧数。
    pub fn frame_index(&self) -> u64 {
        self.inner.frame_index()
    }

    /// 上一帧缩放后的 delta（秒）。
    pub fn last_delta(&self) -> f64 {
        self.inner.last_delta()
    }
}

impl Clock for VsyncClock {
    fn epoch(&self) -> f64 {
        self.inner.epoch()
    }

    fn now(&self) -> f64 {
        self.inner.now()
    }

    fn frame(&mut self) -> FrameClock {
        let delta = self.next_delta();
        self.inner.step(delta)
    }

    fn set_scale(&mut self, scale: TimeScale) {
        self.inner.set_scale(scale);
    }

    fn scale(&self) -> TimeScale {
        self.inner.scale()
    }

    fn wake(&mut self, source: WakeSource) {
        self.inner.wake(source);
    }

    /// 无节拍时的退化节拍：改标称周期（内部时间轴不留帧间隔守卫，节拍由 vsync 决定）。
    fn set_frame_interval(&mut self, seconds: f64) {
        self.period = sane_period(seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_advances_frame_index_and_accumulates_now() {
        let mut clock = SystemClock::with_epoch(100.0);
        let first = clock.step(0.016);
        let second = clock.step(0.016);
        assert_eq!(clock.epoch(), 100.0);
        assert_eq!((first.frame_index, second.frame_index), (1, 2));
        assert!((second.now - 100.032).abs() < 1e-9);
        assert!((second.delta - 0.016).abs() < 1e-9);
        assert!((clock.last_delta() - 0.016).abs() < 1e-9);
        assert_eq!(clock.frame_index(), 2);
    }

    #[test]
    fn paused_keeps_now_moving_but_delta_zero() {
        let mut clock = SystemClock::with_epoch(0.0);
        clock.set_scale(TimeScale::Paused);
        let tick = clock.step(0.5);
        assert_eq!(tick.delta, 0.0, "暂停时 delta 恒为 0");
        assert!((tick.now - 0.5).abs() < 1e-9, "now 照走");
        assert_eq!(clock.scale(), TimeScale::Paused);
    }

    #[test]
    fn scaled_multiplies_delta_and_non_positive_is_paused() {
        let mut clock = SystemClock::with_epoch(0.0);
        clock.set_scale(TimeScale::Scaled(2.0));
        assert!((clock.step(0.01).delta - 0.02).abs() < 1e-12);
        clock.set_scale(TimeScale::Scaled(0.0));
        assert_eq!(clock.step(0.01).delta, 0.0, "非正倍速按 Paused");
        clock.set_scale(TimeScale::Scaled(f64::NAN));
        assert_eq!(clock.step(0.01).delta, 0.0);
    }

    #[test]
    fn frame_interval_guard_does_not_double_advance() {
        let mut clock = SystemClock::with_epoch(0.0);
        clock.set_frame_interval(0.016);
        let first = clock.step(0.016);
        // 同一帧内重复调用：间隔未到，序号与时间都不动。
        let again = clock.step(0.005);
        assert_eq!(again, first);
        assert_eq!(clock.frame_index(), 1);
        // 间隔已到：正常推进。
        let next = clock.step(0.020);
        assert_eq!(next.frame_index, 2);
        assert!(next.now > first.now);
    }

    #[test]
    fn zero_interval_advances_every_call() {
        let mut clock = SystemClock::with_epoch(0.0);
        clock.set_frame_interval(0.0);
        let _ = clock.step(0.001);
        let second = clock.step(0.001);
        assert_eq!(second.frame_index, 2);
        assert_eq!(clock.frame_interval(), 0.0);
    }

    #[test]
    fn frame_reads_real_time_and_never_goes_backwards() {
        let mut clock = SystemClock::with_epoch(10.0);
        let a = clock.frame();
        let b = clock.frame();
        assert_eq!(a.frame_index, 1);
        assert_eq!(b.frame_index, 2);
        assert!(b.now >= a.now, "单调不回退");
        assert!(b.delta >= 0.0);
        assert!(clock.now() >= b.now);
    }

    #[test]
    fn wakes_merge_and_are_taken_once() {
        let mut clock = SystemClock::with_epoch(0.0);
        assert!(!clock.has_wake());
        clock.wake(WakeSource::Input);
        clock.wake(WakeSource::Input);
        clock.wake(WakeSource::Timer);
        assert!(clock.has_wake());
        assert!(clock.is_woken(WakeSource::Input));
        assert!(clock.is_woken(WakeSource::Timer));
        assert!(!clock.is_woken(WakeSource::Dirty));
        assert_eq!(clock.take_wake_mask(), WAKE_INPUT | WAKE_TIMER);
        assert!(!clock.has_wake(), "取走后清空");
        assert_eq!(clock.take_wake_mask(), 0);
    }

    #[test]
    fn negative_and_non_finite_input_is_clamped() {
        let mut clock = SystemClock::with_epoch(0.0);
        assert_eq!(clock.step(-5.0).delta, 0.0);
        assert_eq!(clock.step(f64::INFINITY).delta, 0.0);
        clock.set_frame_interval(-1.0);
        assert_eq!(clock.frame_interval(), 0.0);
    }

    /// 造一个节拍：时间戳 + 间隔。
    fn tick(stamp: f64, interval: f64) -> VsyncTick {
        VsyncTick {
            stamp,
            interval,
            source: WakeSource::Timer,
        }
    }

    #[test]
    fn vsync_clock_first_frame_has_zero_delta() {
        let mut clock = VsyncClock::with_epoch(0.0, DEFAULT_FRAME_INTERVAL);
        clock.feed(tick(10.0, 0.016));
        let first = clock.frame();
        assert_eq!(first.delta, 0.0, "首帧 delta 恒 0");
        assert_eq!(first.frame_index, 1);
        assert!(
            (clock.period() - 0.016).abs() < 1e-12,
            "用 tick.interval 校准标称周期"
        );
    }

    #[test]
    fn vsync_clock_delta_is_stamp_difference() {
        let mut clock = VsyncClock::with_epoch(0.0, DEFAULT_FRAME_INTERVAL);
        clock.feed(tick(10.0, 0.0));
        let _ = clock.frame();
        clock.feed(tick(10.016, 0.0));
        let second = clock.frame();
        assert!((second.delta - 0.016).abs() < 1e-9, "delta = 相邻时间戳差");
        assert_eq!(second.frame_index, 2);
        assert!(!clock.has_pending(), "进帧后节拍被取走");
    }

    #[test]
    fn vsync_clock_clamps_rollback_to_zero() {
        let mut clock = VsyncClock::with_epoch(0.0, DEFAULT_FRAME_INTERVAL);
        clock.feed(tick(10.0, 0.0));
        let first = clock.frame();
        clock.feed(tick(9.5, 0.0));
        let second = clock.frame();
        assert_eq!(second.delta, 0.0, "时间戳回拨夹 0，不出负 delta");
        assert!(second.now >= first.now, "now 单调不回退");
    }

    #[test]
    fn vsync_clock_falls_back_to_refresh_period() {
        let mut clock = VsyncClock::with_epoch(0.0, 0.02);
        assert_eq!(clock.frame().delta, 0.0, "无节拍的首帧仍是 0");
        let second = clock.frame();
        assert!((second.delta - 0.02).abs() < 1e-12, "无 vsync 按刷新率节拍");
        clock.set_frame_interval(0.01);
        assert!((clock.period() - 0.01).abs() < 1e-12);
        // 非法间隔不把周期改坏。
        clock.set_frame_interval(-1.0);
        assert!(clock.period() > 0.0);
    }

    #[test]
    fn vsync_clock_keeps_scale_and_wakes() {
        let mut clock = VsyncClock::with_epoch(0.0, 0.016);
        clock.set_scale(TimeScale::Paused);
        clock.feed(tick(1.0, 0.0));
        assert_eq!(clock.frame().delta, 0.0, "暂停时 delta 恒 0");

        clock.set_scale(TimeScale::Scaled(2.0));
        clock.feed(tick(1.5, 0.0));
        assert!((clock.frame().delta - 1.0).abs() < 1e-9, "0.5 秒 × 2 倍速");

        clock.wake(WakeSource::Input);
        clock.wake(WakeSource::Input);
        assert!(clock.is_woken(WakeSource::Input));
        assert_eq!(clock.take_wake_mask(), WAKE_INPUT, "唤醒位合并去重");
        assert!(!clock.has_wake());
    }
}
