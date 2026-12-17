// USD 符合性待核：未过契约 §21 三闸
//! 是什么：补间动画与缓动曲线。
//! 参数和返回：Easing 五种；Tween{from, to, start, duration, easing} 的取值。
//! 一般用法：按时间取当前值，不自己维护进度。
//! 用在案例：暂无
//! 公式：t = clamp((now − start)/duration, 0, 1)；线性 v = from + (to − from)·t；ease-in 为 t²；ease-out 为 1 − (1−t)²；ease-in-out 为 t < 0.5 ? 2t² : 1 − 2(1−t)²
//! 符号：t 归一化进度；from、to 起止值；start 起始时刻；duration 时长；now 当前时刻
//! 核心思想：动画只由「时间 + 曲线」决定，不累加每帧增量（掉帧也不会漂移）；进度统一钳到 [0,1]，曲线在端点严格等于 0 与 1

use geom23_core::math::color::Color;
use geom23_core::math::scalar::clamp01;

/// 缓动曲线。输入输出都在 `[0, 1]`（`Spring` 中段会短暂越过 1，这是过冲，不是错误）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Easing {
    Linear,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
    /// 弹簧近似：先过冲再收敛，终点精确等于 1。
    Spring,
}

impl Easing {
    pub const ALL: [Easing; 5] = [
        Easing::Linear,
        Easing::EaseIn,
        Easing::EaseOut,
        Easing::EaseInOut,
        Easing::Spring,
    ];

    /// 采样。`t` 会被夹到 `[0, 1]`：调用方传越界值不应该得到越界结果。
    pub fn sample(self, t: f32) -> f32 {
        let t = clamp01(t);
        match self {
            Easing::Linear => t,
            Easing::EaseIn => t * t,
            Easing::EaseOut => {
                let u = 1.0 - t;
                1.0 - u * u
            }
            Easing::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    let u = 1.0 - t;
                    1.0 - 2.0 * u * u
                }
            }
            Easing::Spring => {
                // easeOutBack：过冲约 10%，t = 1 时严格等于 1。
                const C1: f32 = 1.701_58;
                const C3: f32 = C1 + 1.0;
                let u = t - 1.0;
                1.0 + C3 * u * u * u + C1 * u * u
            }
        }
    }
}

/// 一个标量补间。
///
/// 内部存的是「起点 + 起点时间 + 时长」，不是「每帧算差值」：
/// 后者会累积误差，长时间拖拽后位置会漂。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: f32,
    duration: f32,
    easing: Easing,
}

impl Tween {
    /// 停在 `value` 上（时长 0，等价于没有动画）。
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: 0.0,
            duration: 0.0,
            easing: Easing::EaseOut,
        }
    }

    pub fn with_duration(mut self, seconds: f32) -> Self {
        self.duration = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        self
    }

    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// 从当前显示值补间到 `to`，`now` 是单调秒。
    ///
    /// 从**当前显示值**而不是原目标值出发，是为了支持「动画还没跑完就改目标」：
    /// 从当前值接着走不会跳。
    pub fn run(&mut self, now: f32, to: f32) {
        self.from = self.sample(now);
        self.to = to;
        self.start = now;
    }

    /// 立即跳到 `value`，不产生动画（用户拖拽、程序改值时用）。
    pub fn jump_to(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.start = 0.0;
        self.duration = 0.0;
    }

    pub const fn target(&self) -> f32 {
        self.to
    }

    pub const fn easing(&self) -> Easing {
        self.easing
    }

    /// 进度 `[0, 1]`。时长为 0 时永远返回 1（已经到位）。
    pub fn progress(&self, now: f32) -> f32 {
        if self.duration <= 0.0 {
            return 1.0;
        }
        clamp01((now - self.start) / self.duration)
    }

    pub fn sample(&self, now: f32) -> f32 {
        if self.duration <= 0.0 {
            return self.to;
        }
        let t = self.easing.sample(self.progress(now));
        self.from + (self.to - self.from) * t
    }

    pub fn is_done(&self, now: f32) -> bool {
        self.progress(now) >= 1.0
    }
}

/// 两色之间补间。走 8 bit sRGB 插值，与 `Color` 自身的表示一致。
pub fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    let step = (clamp01(t) * 255.0).round() as u8;
    from.lerp(to, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for e in Easing::ALL {
            assert!(e.sample(0.0).abs() < 1e-5, "{e:?} 起点应为 0");
            assert!((e.sample(1.0) - 1.0).abs() < 1e-5, "{e:?} 终点应为 1");
            // 越界输入必须被夹住，不能外插出一堆离谱的值。
            assert!(e.sample(-3.0).abs() < 1e-5);
            assert!((e.sample(9.0) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn curves_differ_in_the_middle() {
        let mid: Vec<f32> = Easing::ALL.iter().map(|e| e.sample(0.5)).collect();
        assert!((mid[0] - 0.5).abs() < 1e-5, "Linear 中点是 0.5");
        assert!(mid[1] < 0.5, "EaseIn 前段慢");
        assert!(mid[2] > 0.5, "EaseOut 前段快");
        assert!((mid[3] - 0.5).abs() < 1e-5, "EaseInOut 中点对称");
    }

    #[test]
    fn spring_overshoots_but_lands_exactly() {
        let peak = (0..=100)
            .map(|i| Easing::Spring.sample(i as f32 / 100.0))
            .fold(0.0f32, f32::max);
        assert!(peak > 1.0, "弹簧应当过冲，实际峰值 {peak}");
        assert_eq!(Easing::Spring.sample(1.0), 1.0);
    }

    #[test]
    fn tween_is_zero_duration_until_configured() {
        let t = Tween::new(5.0);
        assert_eq!(t.sample(0.0), 5.0);
        assert_eq!(t.sample(100.0), 5.0);
        assert!(t.is_done(0.0));
    }

    #[test]
    fn tween_interpolates_over_time() {
        let mut t = Tween::new(0.0)
            .with_duration(1.0)
            .with_easing(Easing::Linear);
        t.run(10.0, 100.0);
        assert_eq!(t.sample(10.0), 0.0);
        assert!((t.sample(10.5) - 50.0).abs() < 1e-3);
        assert_eq!(t.sample(11.0), 100.0);
        assert!(t.is_done(11.0));
        assert!(!t.is_done(10.9));
        // 超时后保持在终点，不回弹。
        assert_eq!(t.sample(99.0), 100.0);
    }

    #[test]
    fn retargeting_mid_flight_does_not_jump() {
        let mut t = Tween::new(0.0)
            .with_duration(1.0)
            .with_easing(Easing::Linear);
        t.run(0.0, 100.0);
        let at_mid = t.sample(0.5);
        t.run(0.5, 200.0);
        // 改目标的那一刻显示值不变。
        assert!((t.sample(0.5) - at_mid).abs() < 1e-4);
        assert!((t.sample(1.5) - 200.0).abs() < 1e-3);
    }

    #[test]
    fn jump_to_kills_animation() {
        let mut t = Tween::new(0.0).with_duration(1.0);
        t.run(0.0, 100.0);
        t.jump_to(42.0);
        assert_eq!(t.sample(0.0), 42.0);
        assert_eq!(t.target(), 42.0);
        assert!(t.is_done(0.0));
    }

    #[test]
    fn color_lerp_hits_both_ends() {
        let a = Color::from_hex(0x000000);
        let b = Color::WHITE;
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        // 越界夹住，不溢出成怪色。
        assert_eq!(lerp_color(a, b, -1.0), a);
        let mid = lerp_color(a, b, 0.5);
        assert!((mid.r as i32 - 128).abs() <= 1);
    }

    #[test]
    fn invalid_duration_falls_back_to_instant() {
        let mut t = Tween::new(1.0).with_duration(f32::NAN);
        t.run(0.0, 9.0);
        assert_eq!(t.sample(0.0), 9.0);
        let neg = Tween::new(1.0).with_duration(-2.0);
        assert!(neg.is_done(0.0));
    }
}
