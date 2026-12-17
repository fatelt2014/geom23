// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧号与帧时间。
//! 参数和返回：FrameTime { frame, delta_secs, elapsed_secs }；advance() 推进一帧。
//! 一般用法：每帧循环开头推进一次，动画与插值都用它给的时间。
//! 用在案例：暂无

use std::time::Duration;

/// 一帧的时间信息。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTime {
    /// 从启动开始累计的帧号（首帧为 0）。
    pub frame: u64,
    /// 距上一帧的秒数。首帧为 0。
    pub delta_secs: f32,
    /// 从启动到当前帧开始的累计秒数。
    pub elapsed_secs: f64,
}

impl FrameTime {
    pub fn new(delta_secs: f32, elapsed_secs: f64) -> Self {
        Self {
            frame: 0,
            delta_secs,
            elapsed_secs,
        }
    }

    /// 前进一帧，返回新的帧时间。
    pub fn advance(&self, delta_secs: f32) -> Self {
        Self {
            frame: self.frame + 1,
            delta_secs,
            elapsed_secs: self.elapsed_secs + delta_secs as f64,
        }
    }

    /// 瞬时帧率。`delta` 为 0（首帧）时返回 0，不返回无穷大。
    pub fn fps(&self) -> f32 {
        if self.delta_secs > 0.0 {
            1.0 / self.delta_secs
        } else {
            0.0
        }
    }

    /// 把 `delta` 夹到 `max` 以内，`elapsed` 同步修正，保持一致性。
    pub fn clamp_delta(&self, max: f32) -> Self {
        if self.delta_secs <= max {
            return *self;
        }
        let diff = (self.delta_secs - max) as f64;
        Self {
            frame: self.frame,
            delta_secs: max,
            elapsed_secs: (self.elapsed_secs - diff).max(0.0),
        }
    }
}

/// 把时钟读数切成帧时间序列。
#[derive(Clone, Debug)]
pub struct FrameClock {
    last_nanos: Option<u64>,
    frame: u64,
    elapsed_nanos: u128,
    max_delta_secs: f32,
}

impl Default for FrameClock {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameClock {
    pub const DEFAULT_MAX_DELTA: f32 = 0.25;

    pub fn new() -> Self {
        Self {
            last_nanos: None,
            frame: 0,
            elapsed_nanos: 0,
            max_delta_secs: Self::DEFAULT_MAX_DELTA,
        }
    }

    /// 设置单帧 `delta` 上限（秒）。传 `f32::INFINITY` 表示不夹取。
    pub fn set_max_delta(&mut self, secs: f32) {
        self.max_delta_secs = if secs > 0.0 { secs } else { 0.0 };
    }

    pub fn max_delta(&self) -> f32 {
        self.max_delta_secs
    }

    /// 输入当前时钟读数（纳秒），产出这一帧的时间。
    ///
    /// 时钟回退（`now < last`）时按 `delta = 0` 处理，不产生负时间。
    pub fn tick(&mut self, now_nanos: u64) -> FrameTime {
        let delta_nanos = match self.last_nanos {
            Some(last) if now_nanos > last => now_nanos - last,
            _ => 0,
        };
        self.last_nanos = Some(now_nanos);

        let mut delta_secs = delta_nanos as f64 / 1.0e9;

        if self.max_delta_secs.is_finite() && delta_secs > self.max_delta_secs as f64 {
            delta_secs = self.max_delta_secs as f64;
        }

        self.elapsed_nanos += (delta_secs * 1.0e9) as u128;
        let frame_time = FrameTime {
            frame: self.frame,
            delta_secs: delta_secs as f32,
            elapsed_secs: self.elapsed_nanos as f64 / 1.0e9,
        };
        self.frame += 1;
        frame_time
    }

    /// 便捷方法：用 `Duration` 推进（每帧睡一段时间）。
    pub fn tick_duration(&mut self, now: Duration) -> FrameTime {
        self.tick(now.as_nanos() as u64)
    }

    /// 重置到初始状态。下一帧的 `delta` 会是 0。
    pub fn reset(&mut self) {
        self.last_nanos = None;
        self.frame = 0;
        self.elapsed_nanos = 0;
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_has_zero_delta() {
        let mut clock = FrameClock::new();
        let f = clock.tick(1_000);
        assert_eq!(f.frame, 0);
        assert_eq!(f.delta_secs, 0.0);
        assert_eq!(f.fps(), 0.0);
    }

    #[test]
    fn successive_ticks_measure_delta() {
        let mut clock = FrameClock::new();
        clock.tick(0);
        let f = clock.tick(16_666_667);
        assert_eq!(f.frame, 1);
        assert!((f.delta_secs - 0.016_666_667).abs() < 1e-8);
        assert!((f.fps() - 60.0).abs() < 0.01, "fps = {}", f.fps());
        assert!((f.elapsed_secs - 0.016_666_667).abs() < 1e-6);
    }

    #[test]
    fn long_stall_is_clamped() {
        let mut clock = FrameClock::new();
        clock.tick(0);
        // 调试器停了 10 秒。
        let f = clock.tick(10_000_000_000);
        assert_eq!(f.delta_secs, FrameClock::DEFAULT_MAX_DELTA);
        assert!(f.elapsed_secs <= 0.250_001);
    }

    #[test]
    fn infinite_max_delta_disables_clamping() {
        let mut clock = FrameClock::new();
        clock.set_max_delta(f32::INFINITY);
        clock.tick(0);
        let f = clock.tick(2_000_000_000);
        assert!((f.delta_secs - 2.0).abs() < 1e-6);
    }

    #[test]
    fn clock_going_backwards_is_not_negative() {
        let mut clock = FrameClock::new();
        clock.tick(1_000_000);
        let f = clock.tick(500_000);
        assert_eq!(f.delta_secs, 0.0);
        assert!(f.elapsed_secs >= 0.0);
    }

    #[test]
    fn reset_restarts_sequence() {
        let mut clock = FrameClock::new();
        clock.tick(0);
        clock.tick(16_000_000);
        clock.reset();
        let f = clock.tick(99_000_000);
        assert_eq!(f.frame, 0);
        assert_eq!(f.delta_secs, 0.0);
        assert_eq!(clock.frame(), 1);
    }

    #[test]
    fn frame_time_advance_and_clamp() {
        // `new(delta, elapsed)` 里的 `elapsed` 已经是当前帧的累计值，
        // `advance` 只在此基础上加新的 delta。
        let a = FrameTime::new(0.016, 0.016);
        let b = a.advance(0.020);
        assert_eq!(b.frame, 1);
        assert_eq!(b.delta_secs, 0.020);
        assert!((b.elapsed_secs - 0.036).abs() < 1e-6, "got {}", b.elapsed_secs);

        let clamped = FrameTime::new(9.0, 100.0).clamp_delta(0.25);
        assert_eq!(clamped.delta_secs, 0.25);
        assert!((clamped.elapsed_secs - 91.25).abs() < 0.01);
    }
}