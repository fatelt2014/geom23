//! 时间码、帧率与帧号换算（`动画.md` §7）。
//!
//! 家族约定（`00_doc/00_契约.md` §2.5）：内部时间一律**秒**（`f64`），帧率只用于吸附与
//! timecode 显示；timecode ↔ 秒的换算只在这里做一次。
//!
//! 本模块**不读系统时钟**：现在几秒由契约 `clock::Clock` 提供，这里只做「给定秒数，
//! 换算成帧号 / 折回区间」这类纯计算。

use core::fmt;

use geom23_contracts::playback::PlayMode;

pub use geom23_contracts::anim::TimeRange;

use crate::error::{AnimError, Result};

/// 时间码：对外统一用秒。
///
/// 与契约 `anim::TimeRange` 的字段同单位、同精度，跨 crate 直接传 `f64` 也不失真。
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct TimeCode {
    /// 秒；`0` 是该条动画的起点（是否对齐 stage 起点由调用方决定）。
    pub seconds: f64,
}

impl TimeCode {
    /// 原点。
    pub const ZERO: Self = Self { seconds: 0.0 };

    /// 由秒构造。
    pub const fn new(seconds: f64) -> Self {
        Self { seconds }
    }

    /// 取秒数。
    pub const fn seconds(self) -> f64 {
        self.seconds
    }

    /// 平移 `delta` 秒。
    pub fn offset(self, delta: f64) -> Self {
        Self {
            seconds: self.seconds + delta,
        }
    }
}

impl From<f64> for TimeCode {
    fn from(seconds: f64) -> Self {
        Self::new(seconds)
    }
}

impl From<TimeCode> for f64 {
    fn from(t: TimeCode) -> Self {
        t.seconds
    }
}

impl fmt::Display for TimeCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.6}s", self.seconds)
    }
}

/// 有理帧率：`numerator / denominator`（如 `30000 / 1001`）。
///
/// 契约 `playback::Timeline::fps` 是 `f64`，两者用 [`FrameRate::from_fps`] /
/// [`FrameRate::fps`] 互换；精确比值请直接 [`FrameRate::new`]，别经过 `f64`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRate {
    /// 分子，必须为正。
    pub numerator: u32,
    /// 分母，必须为正。
    pub denominator: u32,
}

impl FrameRate {
    /// 24 fps（USD 默认，`00_doc/00_契约.md` §2.5）。
    pub const FILM_24: Self = Self::new(24, 1);
    /// 25 fps（PAL）。
    pub const PAL_25: Self = Self::new(25, 1);
    /// 29.97 fps（NTSC，`30000 / 1001`）。
    pub const NTSC_2997: Self = Self::new(30_000, 1_001);
    /// 59.94 fps（NTSC 双倍，`60000 / 1001`）。
    pub const NTSC_5994: Self = Self::new(60_000, 1_001);

    /// 按分子分母构造；不做校验，用 [`FrameRate::validate`] 检查。
    pub const fn new(numerator: u32, denominator: u32) -> Self {
        Self {
            numerator,
            denominator,
        }
    }

    /// 校验：分子与分母都必须为正。
    pub fn validate(self) -> Result<()> {
        if self.numerator == 0 || self.denominator == 0 {
            return Err(AnimError::InvalidFrameRate {
                numerator: self.numerator,
                denominator: self.denominator,
            });
        }
        Ok(())
    }

    /// 换算成 `f64` 帧率；非法帧率返回 `0.0`（调用前请 `validate`）。
    pub fn fps(self) -> f64 {
        if self.denominator == 0 {
            return 0.0;
        }
        f64::from(self.numerator) / f64::from(self.denominator)
    }

    /// 从契约侧的 `f64` 帧率还原，精度 1/1000。
    ///
    /// 例：`29.97` → `2997 / 100`；`24.0` → `24 / 1`。
    /// NTSC 的精确比值（`30000 / 1001`）请直接 [`FrameRate::new`]。
    pub fn from_fps(fps: f64) -> Result<Self> {
        if !fps.is_finite() || fps <= 0.0 {
            return Err(AnimError::InvalidFrameRate {
                numerator: 0,
                denominator: 0,
            });
        }
        let scaled = (fps * 1000.0).round();
        if scaled <= 0.0 || scaled > f64::from(u32::MAX) {
            return Err(AnimError::InvalidFrameRate {
                numerator: 0,
                denominator: 0,
            });
        }
        let numerator = scaled as u32;
        let denominator = 1_000_u32;
        let divisor = gcd(numerator, denominator);
        Ok(Self::new(numerator / divisor, denominator / divisor))
    }
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FILM_24
    }
}

impl fmt::Display for FrameRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.numerator, self.denominator)
    }
}

/// 最大公约数（欧几里得）。
fn gcd(mut lhs: u32, mut rhs: u32) -> u32 {
    while rhs != 0 {
        let rest = lhs % rhs;
        lhs = rhs;
        rhs = rest;
    }
    lhs.max(1)
}

/// 秒 → 帧号，取整规则固定为「向下取整加半帧」（`动画.md` §7），避免浮点抖动跳帧。
///
/// 帧率非法时返回 `0`；需要报错时先 [`FrameRate::validate`]。
pub fn frame_at(t: TimeCode, fps: FrameRate) -> i64 {
    let rate = fps.fps();
    if !rate.is_finite() || rate <= 0.0 {
        return 0;
    }
    (t.seconds * rate + 0.5).floor() as i64
}

/// 帧号 → 秒，与 [`frame_at`] 互逆（非整数帧率下也不跳帧）。
///
/// 先乘分母再除分子（而不是乘 `1/fps`），只要一次舍入，`12` 帧在 24fps 下
/// 精确等于 `0.5s`，烘焙出的关键帧时间不会带浮点毛刺。
///
/// 帧率非法时返回 [`TimeCode::ZERO`]。
pub fn time_at(frame: i64, fps: FrameRate) -> TimeCode {
    if fps.validate().is_err() {
        return TimeCode::ZERO;
    }
    let scaled = frame as f64 * f64::from(fps.denominator);
    TimeCode::new(scaled / f64::from(fps.numerator))
}

/// 把时间夹进区间；区间非法（`end < start`）时取起点。
pub fn clamp(t: TimeCode, range: &TimeRange) -> TimeCode {
    if range.end < range.start {
        return TimeCode::new(range.start);
    }
    TimeCode::new(t.seconds.clamp(range.start, range.end))
}

/// 时间折叠的结果：折回区间后的时刻 + 圈数 + 当前方向。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Folded {
    /// 折回 `TimeRange` 内的时刻。
    pub time: TimeCode,
    /// 跨过终点的圈数；起点之前为负。
    pub loops: i64,
    /// 播放方向：`1.0` 正放，`-1.0` 只在 `PingPong` 回程出现。
    pub direction: f64,
}

/// 求值流程第 1 步（`动画.md` §6）：按播放模式把时间折回区间。
///
/// 循环模式本身归契约 `playback` 管，这里只借它的 [`PlayMode`] 做纯计算。
pub fn fold(t: TimeCode, range: &TimeRange, mode: PlayMode) -> Folded {
    let span = range.end - range.start;
    if span <= 0.0 {
        return Folded {
            time: TimeCode::new(range.start),
            loops: 0,
            direction: 1.0,
        };
    }
    let x = t.seconds - range.start;
    match mode {
        PlayMode::Once => {
            if x <= 0.0 {
                Folded {
                    time: TimeCode::new(range.start),
                    loops: 0,
                    direction: 1.0,
                }
            } else if x >= span {
                Folded {
                    time: TimeCode::new(range.end),
                    loops: 1,
                    direction: 1.0,
                }
            } else {
                Folded {
                    time: TimeCode::new(t.seconds),
                    loops: 0,
                    direction: 1.0,
                }
            }
        }
        PlayMode::Loop => {
            let loops = (x / span).floor();
            let mut local = x - loops * span;
            if local < 0.0 {
                local += span;
            }
            Folded {
                time: TimeCode::new(range.start + local),
                loops: loops as i64,
                direction: 1.0,
            }
        }
        PlayMode::PingPong => {
            let period = 2.0 * span;
            let loops = (x / period).floor();
            let mut local = x - loops * period;
            if local < 0.0 {
                local += period;
            }
            if local <= span {
                Folded {
                    time: TimeCode::new(range.start + local),
                    loops: loops as i64,
                    direction: 1.0,
                }
            } else {
                Folded {
                    time: TimeCode::new(range.end - (local - span)),
                    loops: loops as i64,
                    direction: -1.0,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_math::error::approx_eq;

    fn tr(start: f64, end: f64) -> TimeRange {
        TimeRange { start, end }
    }

    #[test]
    fn ntsc_frames_round_trip_without_skipping() {
        let fps = FrameRate::NTSC_2997;
        assert!(fps.validate().is_ok());
        assert!(approx_eq(fps.fps(), 29.970_029_970_029_97));

        for frame in 0..120_i64 {
            let t = time_at(frame, fps);
            assert_eq!(frame_at(t, fps), frame, "frame {frame} skipped");
        }
    }

    #[test]
    fn frame_at_rounds_half_frame_up() {
        let fps = FrameRate::FILM_24;
        // 1.0s × 24fps = 第 24 帧；再加半帧才进位
        assert_eq!(frame_at(TimeCode::new(1.0), fps), 24);
        assert_eq!(frame_at(TimeCode::new(1.0 / 48.0), fps), 1);
        assert_eq!(frame_at(TimeCode::from(1.0), FrameRate::NTSC_2997), 30);
    }

    #[test]
    fn invalid_frame_rate_is_reported() {
        let bad = FrameRate::new(24, 0);
        assert!(matches!(
            bad.validate(),
            Err(AnimError::InvalidFrameRate { .. })
        ));
        assert_eq!(frame_at(TimeCode::new(1.0), bad), 0);
        assert_eq!(time_at(7, bad), TimeCode::ZERO);
        assert!(FrameRate::from_fps(0.0).is_err());
        assert!(FrameRate::from_fps(f64::NAN).is_err());
    }

    #[test]
    fn from_fps_reduces_to_small_rational() {
        assert_eq!(FrameRate::from_fps(24.0).unwrap(), FrameRate::new(24, 1));
        assert_eq!(
            FrameRate::from_fps(29.97).unwrap(),
            FrameRate::new(2997, 100)
        );
    }

    #[test]
    fn clamp_and_fold_cover_all_modes() {
        let range = tr(0.0, 1.0);
        assert_eq!(clamp(TimeCode::new(2.0), &range), TimeCode::new(1.0));
        assert_eq!(clamp(TimeCode::new(-1.0), &range), TimeCode::new(0.0));

        let once = fold(TimeCode::new(2.0), &range, PlayMode::Once);
        assert_eq!(once.time, TimeCode::new(1.0));
        assert_eq!(once.loops, 1);

        let looping = fold(TimeCode::new(2.5), &range, PlayMode::Loop);
        assert_eq!(looping.time, TimeCode::new(0.5));
        assert_eq!(looping.loops, 2);

        let pingpong = fold(TimeCode::new(1.5), &range, PlayMode::PingPong);
        assert_eq!(pingpong.time, TimeCode::new(0.5));
        assert_eq!(pingpong.direction, -1.0);

        let backwards = fold(TimeCode::new(-0.5), &range, PlayMode::Loop);
        assert_eq!(backwards.time, TimeCode::new(0.5));
        assert_eq!(backwards.loops, -1);
    }
}
