//! 过渡动画（`ui.md` §10）：组件出现 / 消失的过渡，以及位置、大小、透明度、颜色的渐变。
//!
//! 曲线一律由 `geom23_anim` 算（[`Easing::apply`]），本层不重复实现缓动公式；
//! 本层只决定「哪些变化有过渡、默认开不开、时长多少」。
//!
//! 口径（`ui.md` §10 末条）：组件增删或位置改变时**默认做位移动画**，可关闭——
//! 对应 [`Transition::displaced`] 与 [`Transition::disabled`]。

use geom23_anim::keyframe::Easing;

/// 过渡种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    /// 出现。
    Appear,
    /// 消失。
    Disappear,
    /// 位置变化（默认开）。
    Move,
    /// 尺寸变化。
    Size,
    /// 透明度变化。
    Opacity,
    /// 颜色变化。
    Color,
}

/// 一条过渡参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    /// 种类。
    pub kind: TransitionKind,
    /// 时长，秒。
    pub duration: f64,
    /// 曲线（取自 `geom23_anim`）。
    pub easing: Easing,
    /// 是否启用；`false` 表示这一项立即生效、不做补间。
    pub enabled: bool,
}

impl Transition {
    /// 默认时长，秒（ArkUI 常规动画量级，数值由应用侧可覆盖）。
    pub const DEFAULT_DURATION: f64 = 0.2;

    /// 按种类给默认参数。
    pub fn new(kind: TransitionKind) -> Self {
        Self {
            kind,
            duration: Self::DEFAULT_DURATION,
            easing: Easing::EaseOutCubic,
            enabled: true,
        }
    }

    /// 关闭某一项的过渡（立即生效）。
    pub fn disabled(kind: TransitionKind) -> Self {
        Self {
            kind,
            duration: 0.0,
            easing: Easing::None,
            enabled: false,
        }
    }

    /// 位移动画：组件增删或位置改变时的默认项（`ui.md` §10）。
    pub fn displaced() -> Self {
        Self::new(TransitionKind::Move)
    }

    /// 改时长。
    pub fn with_duration(mut self, duration: f64) -> Self {
        self.duration = duration.max(0.0);
        self
    }

    /// 改曲线。
    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// 把线性进度 `t ∈ [0, 1]` 映射成缓动后的进度。
    pub fn eased(&self, t: f64) -> f64 {
        if !self.enabled {
            return 1.0;
        }
        self.easing.apply(t)
    }

    /// 是否立即生效（关闭或零时长）。
    pub fn is_instant(&self) -> bool {
        !self.enabled || self.duration <= 0.0
    }
}

impl Default for Transition {
    fn default() -> Self {
        Self::displaced()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displacement_is_the_default_and_is_enabled() {
        let transition = Transition::displaced();
        assert_eq!(transition.kind, TransitionKind::Move);
        assert!(transition.enabled);
        assert!(!transition.is_instant());
        assert_eq!(Transition::default().kind, TransitionKind::Move);
    }

    #[test]
    fn disabled_transition_jumps_to_the_end() {
        let transition = Transition::disabled(TransitionKind::Opacity);
        assert!(transition.is_instant());
        assert_eq!(transition.eased(0.0), 1.0);
        assert_eq!(transition.eased(0.5), 1.0);
    }

    #[test]
    fn easing_endpoints_are_pinned() {
        let transition =
            Transition::new(TransitionKind::Appear).with_easing(Easing::EaseInOutCubic);
        assert!((transition.eased(0.0) - 0.0).abs() < 1e-9);
        assert!((transition.eased(1.0) - 1.0).abs() < 1e-9);
        let mid = transition.eased(0.5);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(transition.with_duration(0.0).is_instant());
    }
}
