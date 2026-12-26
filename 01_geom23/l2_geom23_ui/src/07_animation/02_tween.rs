//! 补间求值（`ui.md` §10）：一个标量从 `from` 过渡到 `to`，按时间取当前值。
//!
//! 只做标量：位置 / 尺寸 / 透明度 / 颜色的每个分量各来一条即可，
//! 组合与驱动由 kernel 的 `AnimTick` 阶段逐帧调用 [`Tween::value_at`]。

use crate::transition::Transition;

/// 一条标量补间。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    /// 起点值。
    pub from: f32,
    /// 终点值。
    pub to: f32,
    /// 开始时间，秒（`00_doc/00_契约.md` §2.5）。
    pub start: f64,
    /// 过渡参数（时长、曲线、开关）。
    pub transition: Transition,
}

impl Tween {
    /// 构造。
    pub fn new(from: f32, to: f32, start: f64, transition: Transition) -> Self {
        Self {
            from,
            to,
            start,
            transition,
        }
    }

    /// 线性进度 `0..=1`；关闭或零时长时直接返回 1。
    pub fn progress(&self, now: f64) -> f64 {
        if self.transition.is_instant() {
            return 1.0;
        }
        ((now - self.start) / self.transition.duration).clamp(0.0, 1.0)
    }

    /// 当前值。
    pub fn value_at(&self, now: f64) -> f32 {
        let eased = self.transition.eased(self.progress(now)) as f32;
        self.from + (self.to - self.from) * eased
    }

    /// 是否已经结束（容 1e-9 的浮点误差：`1.2 - 1.0` 在 f64 里不等于 `0.2`）。
    pub fn is_done(&self, now: f64) -> bool {
        if self.transition.is_instant() {
            return true;
        }
        now - self.start + 1e-9 >= self.transition.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transition::TransitionKind;

    #[test]
    fn tween_moves_from_start_to_end() {
        let tween = Tween::new(
            0.0,
            100.0,
            1.0,
            Transition::new(TransitionKind::Move).with_duration(0.2),
        );
        assert_eq!(tween.value_at(1.0), 0.0);
        assert_eq!(tween.value_at(1.2), 100.0);
        assert!(!tween.is_done(1.1));
        assert!(tween.is_done(1.2));

        let mid = tween.value_at(1.1);
        assert!(mid > 0.0 && mid < 100.0);
    }

    #[test]
    fn instant_transition_lands_immediately() {
        let tween = Tween::new(
            10.0,
            20.0,
            0.0,
            Transition::disabled(TransitionKind::Opacity),
        );
        assert_eq!(tween.progress(0.0), 1.0);
        assert_eq!(tween.value_at(0.0), 20.0);
        assert!(tween.is_done(0.0));
    }

    #[test]
    fn progress_is_clamped_before_start() {
        let tween = Tween::new(0.0, 10.0, 5.0, Transition::displaced());
        assert_eq!(tween.progress(1.0), 0.0);
        assert_eq!(tween.value_at(1.0), 0.0);
    }
}
