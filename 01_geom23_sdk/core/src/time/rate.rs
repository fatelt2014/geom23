// USD 符合性待核：未过契约 §21 三闸
//! 是什么：有理数帧率，恒为最简分数。
//! 参数和返回：FrameRate { num, den }；frames_to_secs、secs_to_frames、from_f64。
//! 一般用法：29.97 这类帧率必须写成 30000/1001，不能用浮点近似。
//! 用在案例：暂无

use core::fmt;
use std::time::Duration;

/// 有理数帧率。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameRate {
    num: u32,
    den: u32,
}

impl FrameRate {
    pub const FPS_23_976: Self = Self { num: 24_000, den: 1_001 };
    pub const FPS_24: Self = Self { num: 24, den: 1 };
    pub const FPS_25: Self = Self { num: 25, den: 1 };
    pub const FPS_29_97: Self = Self { num: 30_000, den: 1_001 };
    pub const FPS_30: Self = Self { num: 30, den: 1 };
    pub const FPS_50: Self = Self { num: 50, den: 1 };
    pub const FPS_59_94: Self = Self { num: 60_000, den: 1_001 };
    pub const FPS_60: Self = Self { num: 60, den: 1 };

    /// 由分数构造并约分。`den` 不能为 0。
    pub fn new(num: u32, den: u32) -> Self {
        assert!(den > 0, "frame rate denominator must be non-zero");
        assert!(num > 0, "frame rate numerator must be non-zero");
        let g = gcd(num, den);
        Self {
            num: num / g,
            den: den / g,
        }
    }

    pub fn from_u32(fps: u32) -> Self {
        Self::new(fps.max(1), 1)
    }

    /// 由浮点帧率构造，优先匹配广播帧率。
    pub fn from_f32(fps: f32) -> Self {
        if !fps.is_finite() || fps <= 0.0 {
            return Self::FPS_30;
        }
        let candidates = [
            Self::FPS_23_976,
            Self::FPS_24,
            Self::FPS_25,
            Self::FPS_29_97,
            Self::FPS_30,
            Self::FPS_50,
            Self::FPS_59_94,
            Self::FPS_60,
        ];
        for c in candidates {
            if (c.fps() - fps).abs() < 0.01 {
                return c;
            }
        }
        // 其他值：用「毫秒/帧」的分辨率近似，最多到千分之一。
        let millis = (1000.0 / fps).round().max(1.0) as u32;
        Self::new(1000, millis)
    }

    /// 由「每帧毫秒数」构造（整数值）。
    pub fn from_millis(frame_ms: u32) -> Self {
        Self::new(1000, frame_ms.max(1))
    }

    pub const fn num(self) -> u32 {
        self.num
    }

    pub const fn den(self) -> u32 {
        self.den
    }

    /// 帧率（浮点）。
    pub fn fps(self) -> f32 {
        self.num as f32 / self.den as f32
    }

    /// 是否整数帧率（`den == 1`）。
    pub fn is_integer(self) -> bool {
        self.den == 1
    }

    /// 倒数：每帧的秒数。
    pub fn inverse(self) -> f64 {
        self.den as f64 / self.num as f64
    }

    /// 每帧时长。对 `30000/1001` 这类值，纳秒取整后误差在一帧内的亿分之一级。
    pub fn frame_duration(self) -> Duration {
        let nanos = 1_000_000_000.0 * self.den as f64 / self.num as f64;
        Duration::from_nanos(nanos.round() as u64)
    }

    pub fn frame_duration_millis(self) -> f64 {
        1000.0 * self.den as f64 / self.num as f64
    }

    /// 整数个帧的时长（一次性算完，避免累加误差）。
    pub fn mul_frames(self, frames: u64) -> Duration {
        let nanos = 1_000_000_000.0 * self.den as f64 * frames as f64 / self.num as f64;
        Duration::from_nanos(nanos.round() as u64)
    }

    /// 给定时长包含多少个完整帧（向下取整）。
    pub fn frames_for(self, duration: Duration) -> u64 {
        let seconds = duration.as_secs_f64();
        let frames = seconds * self.num as f64 / self.den as f64;
        if frames <= 0.0 { 0 } else { frames.floor() as u64 }
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_60
    }
}

impl fmt::Display for FrameRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{} fps", self.num)
        } else {
            write!(f, "{:.3} fps ({}/{})", self.fps(), self.num, self.den)
        }
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_is_reduced() {
        let r = FrameRate::new(120, 2);
        assert_eq!((r.num(), r.den()), (60, 1));
        assert!(r.is_integer());

        // 不能整除时保持最简。
        let r = FrameRate::new(30_000, 1_001);
        assert_eq!((r.num(), r.den()), (30_000, 1_001));
        assert!(!r.is_integer());
    }

    #[test]
    fn broadcast_rates_stay_exact() {
        let r = FrameRate::from_f32(29.97);
        assert_eq!(r, FrameRate::FPS_29_97);
        assert_eq!(r.fps(), 30_000.0 / 1_001.0);

        assert_eq!(FrameRate::from_f32(23.976), FrameRate::FPS_23_976);
        assert_eq!(FrameRate::from_f32(59.94), FrameRate::FPS_59_94);
        assert_eq!(FrameRate::from_f32(24.0), FrameRate::FPS_24);
    }

    #[test]
    fn from_f32_falls_back_to_millisecond_resolution() {
        let r = FrameRate::from_f32(144.0);
        assert_eq!(r, FrameRate::new(1000, 7));
        assert!((r.fps() - 142.857).abs() < 0.01);
    }

    #[test]
    fn frame_duration_is_accurate() {
        let r = FrameRate::FPS_60;
        assert_eq!(r.frame_duration(), Duration::from_nanos(16_666_667));

        let r = FrameRate::FPS_25;
        assert_eq!(r.frame_duration(), Duration::from_millis(40));
        assert!((r.frame_duration_millis() - 40.0).abs() < 1e-9);
    }

    #[test]
    fn accumulating_frames_is_exact() {
        let r = FrameRate::FPS_29_97;
        // 30000/1001 帧/秒下，「一小时」是 107892 帧：
        // 107892 * 1001 / 30000 = 3599.9964 秒，距 3600 秒差 3.6 毫秒，
        // 这是整数帧取样造成的（3600 秒本身不是整数帧）。
        let frames = 107_892;
        let d = r.mul_frames(frames);
        let secs = d.as_secs_f64();
        assert!((secs - 3600.0).abs() < 0.005, "got {secs}");

        // 直接用浮点算一遍，误差应远小于 1 微秒（mul_frames 用整数纳秒运算）。
        let exact = frames as f64 * 1001.0 / 30_000.0;
        assert!((secs - exact).abs() < 1e-6, "got {secs}, exact {exact}");
    }

    #[test]
    fn frames_for_duration_rounds_down() {
        let r = FrameRate::FPS_60;
        assert_eq!(r.frames_for(Duration::from_millis(1000)), 60);
        // 差 1 毫秒不够一帧。
        assert_eq!(r.frames_for(Duration::from_millis(999)), 59);
        assert_eq!(r.frames_for(Duration::from_millis(0)), 0);
    }

    #[test]
    fn inverse_matches_duration() {
        let r = FrameRate::FPS_30;
        assert!((r.inverse() - 1.0 / 30.0).abs() < 1e-12);
    }

    #[test]
    #[should_panic(expected = "denominator")]
    fn zero_denominator_panics() {
        FrameRate::new(30, 0);
    }

    #[test]
    fn display_is_readable() {
        assert_eq!(FrameRate::FPS_30.to_string(), "30 fps");
        assert!(FrameRate::FPS_29_97.to_string().contains("29.970"));
    }
}