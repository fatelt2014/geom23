//! 时间（`kernel.md` §10 / §16 第二期）。
//!
//! 文档口径：
//! - 帧时间取自平台的**垂直同步时间戳**，不用系统时钟逐次读取（本模块只消费别人给的 delta）；
//! - 时间统一为秒，用 `f64`；
//! - 需要固定步长的模块用累积器，**单帧最多追赶 5 步**，超出后丢弃余量；
//! - 应用切后台再切回：重置时钟，**不补算错过的帧**。
//!
//! 两个部件分工：
//! - [`FrameTime`]：帧间隔与累计时间（供帧循环与性能面板）；
//! - [`FixedStep`]：固定步长累积器（供动画 / 物理这类必须等步长推进的模块）。

/// 单帧最多追赶的固定步数（`kernel.md` §10）。
pub const MAX_CATCH_UP_STEPS: u32 = 5;

/// 常用刷新率的帧预算（毫秒）：60Hz → 16.6ms，120Hz → 8.3ms（`kernel.md` §5）。
pub fn frame_budget_ms(refresh_hz: f64) -> f64 {
    if refresh_hz <= 0.0 {
        return 0.0;
    }
    1_000.0 / refresh_hz
}

/// 帧间隔与累计时间。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTime {
    interval: f64,
    elapsed: f64,
    last_delta: f64,
    frames: u64,
}

impl FrameTime {
    /// 以刷新率新建（`0` 或负数按 60Hz 处理）。
    pub fn from_refresh_hz(refresh_hz: f64) -> Self {
        let hz = if refresh_hz > 0.0 { refresh_hz } else { 60.0 };
        Self {
            interval: 1.0 / hz,
            elapsed: 0.0,
            last_delta: 1.0 / hz,
            frames: 0,
        }
    }

    /// 以秒为单位的帧间隔新建（`0` 或负数按 60Hz 处理）。
    pub fn from_interval(interval: f64) -> Self {
        let interval = if interval > 0.0 { interval } else { 1.0 / 60.0 };
        Self {
            interval,
            elapsed: 0.0,
            last_delta: interval,
            frames: 0,
        }
    }

    /// 帧间隔（秒）。
    pub fn interval(&self) -> f64 {
        self.interval
    }

    /// 帧预算（毫秒）。
    pub fn budget_ms(&self) -> f64 {
        self.interval * 1_000.0
    }

    /// 推进一帧，`delta` 是平台垂直同步给的间隔（秒）。
    ///
    /// 负数按 0 处理（时钟跳变的兜底）；返回本帧实际计入的 delta。
    pub fn advance(&mut self, delta: f64) -> f64 {
        let delta = if delta.is_finite() {
            delta.max(0.0)
        } else {
            0.0
        };
        self.elapsed += delta;
        self.last_delta = delta;
        self.frames += 1;
        delta
    }

    /// 累计时间（秒）。
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// 上一帧的 delta（秒）。
    pub fn last_delta(&self) -> f64 {
        self.last_delta
    }

    /// 已推进的帧数。
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// 重置（切后台 → 回前台时调，不补算错过的帧）。帧计数保留，累计时间归零摆动基准。
    pub fn reset(&mut self) {
        self.elapsed = 0.0;
        self.last_delta = self.interval;
    }
}

/// 固定步长累积器。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedStep {
    step: f64,
    max_steps: u32,
    accumulator: f64,
    dropped: f64,
}

impl FixedStep {
    /// 以步长新建（默认最多追赶 [`MAX_CATCH_UP_STEPS`] 步）。
    pub fn new(step: f64) -> Self {
        let step = if step > 0.0 { step } else { 1.0 / 60.0 };
        Self {
            step,
            max_steps: MAX_CATCH_UP_STEPS,
            accumulator: 0.0,
            dropped: 0.0,
        }
    }

    /// 改进最多追赶步数。
    pub fn with_max_steps(mut self, max_steps: u32) -> Self {
        self.max_steps = max_steps.max(1);
        self
    }

    /// 步长（秒）。
    pub fn step(&self) -> f64 {
        self.step
    }

    /// 最多追赶步数。
    pub fn max_steps(&self) -> u32 {
        self.max_steps
    }

    /// 当前累积量（秒）。
    pub fn accumulator(&self) -> f64 {
        self.accumulator
    }

    /// 因超步被丢弃的余量（秒，累计）。
    pub fn dropped(&self) -> f64 {
        self.dropped
    }

    /// 推入一帧 delta，返回本帧要跑的固定步数（`0..=max_steps`）。
    ///
    /// 步数达上限时余量**丢弃**，不滚到下一帧（否则会雪崩）。
    pub fn push(&mut self, delta: f64) -> u32 {
        let delta = if delta.is_finite() {
            delta.max(0.0)
        } else {
            0.0
        };
        self.accumulator += delta;
        let wanted = (self.accumulator / self.step).floor();
        if wanted <= 0.0 {
            return 0;
        }
        let steps = wanted.min(f64::from(self.max_steps)) as u32;
        self.accumulator -= f64::from(steps) * self.step;
        if wanted > f64::from(self.max_steps) {
            // 超出部分整段丢弃（文档：单帧最多追赶 5 步，超出后丢弃余量）
            self.dropped += self.accumulator;
            self.accumulator = 0.0;
        }
        steps
    }

    /// 重置累积器（切前台调；丢弃计数保留作诊断）。
    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_match_the_doc() {
        assert!(
            (frame_budget_ms(60.0) - 16.666).abs() < 0.01,
            "60Hz ≈ 16.6ms"
        );
        assert!(
            (frame_budget_ms(120.0) - 8.333).abs() < 0.01,
            "120Hz ≈ 8.3ms"
        );
        assert_eq!(frame_budget_ms(0.0), 0.0, "非法刷新率不除零");
    }

    #[test]
    fn frame_time_accumulates_seconds() {
        let mut time = FrameTime::from_refresh_hz(60.0);
        assert_eq!(time.frames(), 0);
        for _ in 0..3 {
            time.advance(1.0 / 60.0);
        }
        assert_eq!(time.frames(), 3);
        assert!((time.elapsed() - 0.05).abs() < 1e-9);
        assert!((time.last_delta() - 1.0 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn negative_delta_is_clamped() {
        let mut time = FrameTime::from_refresh_hz(60.0);
        assert_eq!(time.advance(-1.0), 0.0, "时钟跳变不倒扣");
        assert_eq!(time.advance(f64::NAN), 0.0);
        assert_eq!(time.elapsed(), 0.0);
    }

    #[test]
    fn fixed_step_follows_the_interval() {
        let mut step = FixedStep::new(1.0 / 60.0);
        assert_eq!(step.push(1.0 / 120.0), 0, "半帧不够一步");
        assert_eq!(step.push(1.0 / 120.0), 1, "凑满一步");
        assert_eq!(step.push(4.0 / 60.0), 4);
        assert_eq!(step.max_steps(), MAX_CATCH_UP_STEPS);
    }

    #[test]
    fn catch_up_is_capped_and_the_surplus_is_dropped() {
        let mut step = FixedStep::new(1.0 / 60.0);
        // 一帧交了 1 秒 = 60 步，只许追 5 步
        let steps = step.push(1.0);
        assert_eq!(steps, MAX_CATCH_UP_STEPS);
        assert_eq!(step.accumulator(), 0.0, "余量丢弃，不滚到下一帧");
        assert!(step.dropped() > 0.9, "丢弃量可查：{}", step.dropped());
        // 下一帧恢复正常节奏
        assert_eq!(step.push(1.0 / 60.0), 1);
    }

    #[test]
    fn reset_clears_the_accumulator() {
        let mut step = FixedStep::new(1.0 / 60.0);
        step.push(0.5 / 60.0);
        assert!(step.accumulator() > 0.0);
        step.reset();
        assert_eq!(step.accumulator(), 0.0);
    }
}
