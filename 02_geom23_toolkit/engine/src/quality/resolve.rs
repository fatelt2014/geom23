// USD 符合性待核：未过契约 §21 三闸
//! 是什么：双节拍状态机 + 档位参数展开。连续输入 [`INTERACTIVE_AFTER_INPUTS`] 帧进交互档；
//!   静止 [`IDLE_AFTER_MS`] 毫秒回完整档。档位切换只查表，不在热路径写参数分支。
//! 参数和返回：[`Beat`] 状态机；[`Resolved`]；[`resolve`]；[`Beat::on_input`] / [`Beat::on_idle`]。
//! 一般用法：输入事件调 [`Beat::on_input`]，每帧末调 [`Beat::on_idle`] 传当前时间；取档后 [`resolve`] 展开参数。
//! 用在：engine 渲染循环的档位选择；面板显示当前节拍。

use std::time::{Duration, Instant};

use super::tier::{baseline, Tier, INTERACTIVE_AFTER_INPUTS, IDLE_AFTER_MS};

/// 双节拍状态机。
///
/// 初始完整档；输入把计数往上推，达到阈值切交互；空闲超过阈值回完整并清计数。
#[derive(Clone, Debug)]
pub struct Beat {
    tier: Tier,
    /// 连续输入帧计数（停滞一段就清零）。
    streak: u32,
    last_input: Option<Instant>,
}

impl Default for Beat {
    fn default() -> Self {
        Self::new()
    }
}

impl Beat {
    /// 初始完整档。
    pub fn new() -> Self {
        Self {
            tier: Tier::Full,
            streak: 0,
            last_input: None,
        }
    }

    /// 一次输入（指针 / 拖拽 / 键盘）。返回切换后的档位。
    pub fn on_input(&mut self, now: Instant) -> Tier {
        self.streak += 1;
        self.last_input = Some(now);
        if self.streak >= INTERACTIVE_AFTER_INPUTS {
            self.tier = Tier::Interactive;
        }
        self.tier
    }

    /// 帧末空闲核对：距上次输入超过 [`IDLE_AFTER_MS`] 回完整档并清计数。返回切换后的档位。
    pub fn on_idle(&mut self, now: Instant) -> Tier {
        if let Some(last) = self.last_input {
            if now.duration_since(last) >= Duration::from_millis(IDLE_AFTER_MS) {
                self.tier = Tier::Full;
                self.streak = 0;
                self.last_input = None;
            }
        }
        self.tier
    }

    pub fn current(&self) -> Tier {
        self.tier
    }

    /// 当前连续输入计数（面板用）。
    pub fn streak(&self) -> u32 {
        self.streak
    }
}

/// 展开后的一档渲染参数（档位表一行 + 调用方覆盖夹取）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub tier: Tier,
    pub shadow_scale: f32,
    pub sample_scale: f32,
    pub cull_factor: f32,
}

/// 把档位表基线展开成实际参数；`max_sample` 是硬件 / 配置上限，超出夹回去。
pub fn resolve(tier: Tier, max_sample: f32) -> Resolved {
    let base = baseline(tier);
    Resolved {
        tier,
        shadow_scale: base.shadow_scale,
        sample_scale: base.sample_scale.min(max_sample.max(0.0)),
        cull_factor: base.cull_factor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_consecutive_inputs_enter_interactive() {
        let mut beat = Beat::new();
        let now = Instant::now();
        assert_eq!(beat.on_input(now), Tier::Full);
        assert_eq!(beat.on_input(now), Tier::Full);
        assert_eq!(beat.on_input(now), Tier::Interactive);
        assert_eq!(beat.current(), Tier::Interactive);
    }

    #[test]
    fn idle_after_150ms_returns_to_full() {
        let mut beat = Beat::new();
        let start = Instant::now();
        for _ in 0..3 {
            beat.on_input(start);
        }
        assert_eq!(beat.current(), Tier::Interactive);
        // 未到 150 ms：仍在交互档。
        beat.on_idle(start + Duration::from_millis(120));
        assert_eq!(beat.current(), Tier::Interactive);
        // 超过 150 ms：回完整档，计数清零。
        beat.on_idle(start + Duration::from_millis(160));
        assert_eq!(beat.current(), Tier::Full);
        assert_eq!(beat.streak(), 0);
    }

    #[test]
    fn interrupted_streak_resets_on_idle() {
        let mut beat = Beat::new();
        let start = Instant::now();
        beat.on_input(start);
        beat.on_input(start);
        beat.on_idle(start + Duration::from_millis(200));
        assert_eq!(beat.current(), Tier::Full);
        // 清空后要重新攒满 3 次输入。
        beat.on_input(start + Duration::from_millis(300));
        beat.on_input(start + Duration::from_millis(300));
        assert_eq!(beat.current(), Tier::Full);
    }

    #[test]
    fn resolve_clamps_sample_to_hardware_cap() {
        let full = resolve(Tier::Full, 0.5);
        assert_eq!(full.sample_scale, 0.5);
        let interactive = resolve(Tier::Interactive, 2.0);
        assert_eq!(interactive.sample_scale, 0.25);
    }
}
