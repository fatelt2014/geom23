//! 手势识别（`ui.md` §8）：点击、长按、拖动、滑动、捏合的识别。
//!
//! 每个识别器是一台只认「采样流」的状态机：喂「按下 / 移动 / 抬起」三件事，
//! 自己回一个状态。谁赢的裁决在 [`crate::arbitrate`]，本文件不关心别的识别器。
//!
//! 骨架期落地点击、长按、拖动三种；滑动与捏合在 [`GestureKind::is_supported`] 里显式标
//! `false`，四期补齐（`ui.md` §16-四），**不静默当点击**。

use geom23_contracts::base::Point2D;

/// 一次采样：位置、时间、同时按下的手指数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureSample {
    /// 位置，逻辑单位、Y 向下。
    pub pos: Point2D,
    /// 事件时间，秒（`00_doc/00_契约.md` §2.5）。
    pub time: f64,
    /// 同时按下多少根手指 / 指针。
    pub pointer_count: u32,
}

impl GestureSample {
    /// 构造。
    pub fn new(pos: Point2D, time: f64, pointer_count: u32) -> Self {
        Self {
            pos,
            time,
            pointer_count,
        }
    }
}

/// 识别状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureState {
    /// 还在判定。
    Possible,
    /// 已成立（可以开始跟手）。
    Recognized,
    /// 不会成立了。
    Failed,
    /// 已结束（抬起或越过边界）。
    Ended,
}

/// 手势种类与参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GestureKind {
    /// 点击，`count` 是要求的连击次数。
    Tap {
        /// 连击次数。
        count: u32,
    },
    /// 长按，`hold` 是最短按住时长，秒。
    LongPress {
        /// 最短按住时长，秒。
        hold: f64,
    },
    /// 拖动，`threshold` 是开始跟手的位移阈值，逻辑单位。
    Pan {
        /// 位移阈值。
        threshold: f32,
    },
    /// 滑动（四期落地）。
    Swipe {
        /// 判定为滑动的最小速度，逻辑单位每秒。
        speed: f32,
    },
    /// 捏合（四期落地）。
    Pinch,
}

impl GestureKind {
    /// 骨架期是否已接通。
    pub const fn is_supported(self) -> bool {
        matches!(
            self,
            Self::Tap { .. } | Self::LongPress { .. } | Self::Pan { .. }
        )
    }
}

/// 识别器。
pub trait Recognizer {
    /// 自己的种类与参数。
    fn kind(&self) -> GestureKind;

    /// 当前状态。
    fn state(&self) -> GestureState;

    /// 一次按下。
    fn down(&mut self, sample: &GestureSample);

    /// 一次移动。
    fn moved(&mut self, sample: &GestureSample) -> GestureState;

    /// 一次抬起。
    fn up(&mut self, sample: &GestureSample) -> GestureState;
}

/// 点击识别：按下 → 抬起且位移没超过容差，就算一次点击。
#[derive(Clone, Debug)]
pub struct TapRecognizer {
    needed: u32,
    hits: u32,
    origin: Point2D,
    state: GestureState,
    tolerance: f32,
}

impl TapRecognizer {
    /// 按要求的连击次数构造；容差默认 8 逻辑单位（ArkUI 的手指点按抖动范围）。
    pub fn new(count: u32) -> Self {
        Self {
            needed: count.max(1),
            hits: 0,
            origin: Point2D::default(),
            state: GestureState::Possible,
            tolerance: 8.0,
        }
    }

    /// 改容差。
    pub fn with_tolerance(mut self, tolerance: f32) -> Self {
        self.tolerance = tolerance.max(0.0);
        self
    }

    /// 已累计的点击数。
    pub fn hits(&self) -> u32 {
        self.hits
    }
}

impl Recognizer for TapRecognizer {
    fn kind(&self) -> GestureKind {
        GestureKind::Tap { count: self.needed }
    }

    fn state(&self) -> GestureState {
        self.state
    }

    fn down(&mut self, sample: &GestureSample) {
        if self.state == GestureState::Failed {
            return;
        }
        self.origin = sample.pos;
        self.state = GestureState::Possible;
    }

    fn moved(&mut self, sample: &GestureSample) -> GestureState {
        if distance(self.origin, sample.pos) > self.tolerance {
            self.state = GestureState::Failed;
        }
        self.state
    }

    fn up(&mut self, sample: &GestureSample) -> GestureState {
        if self.state == GestureState::Failed {
            self.state = GestureState::Ended;
            return self.state;
        }
        if distance(self.origin, sample.pos) > self.tolerance {
            self.state = GestureState::Failed;
            return self.state;
        }
        self.hits += 1;
        if self.hits >= self.needed {
            self.state = GestureState::Recognized;
            self.hits = 0;
        }
        self.state
    }
}

/// 长按识别：按住超过 `hold` 秒就算成立。
#[derive(Clone, Debug)]
pub struct LongPressRecognizer {
    hold: f64,
    start: f64,
    state: GestureState,
    tolerance: f32,
    origin: Point2D,
}

impl LongPressRecognizer {
    /// 按最短按住时长（秒）构造；容差默认 8 逻辑单位。
    pub fn new(hold: f64) -> Self {
        Self {
            hold: hold.max(0.0),
            start: 0.0,
            state: GestureState::Possible,
            tolerance: 8.0,
            origin: Point2D::default(),
        }
    }

    /// 改容差。
    pub fn with_tolerance(mut self, tolerance: f32) -> Self {
        self.tolerance = tolerance.max(0.0);
        self
    }
}

impl Recognizer for LongPressRecognizer {
    fn kind(&self) -> GestureKind {
        GestureKind::LongPress { hold: self.hold }
    }

    fn state(&self) -> GestureState {
        self.state
    }

    fn down(&mut self, sample: &GestureSample) {
        self.start = sample.time;
        self.origin = sample.pos;
        self.state = GestureState::Possible;
    }

    fn moved(&mut self, sample: &GestureSample) -> GestureState {
        if self.state == GestureState::Failed {
            return self.state;
        }
        if distance(self.origin, sample.pos) > self.tolerance {
            self.state = GestureState::Failed;
        } else if sample.time - self.start >= self.hold {
            self.state = GestureState::Recognized;
        }
        self.state
    }

    fn up(&mut self, sample: &GestureSample) -> GestureState {
        if self.state != GestureState::Recognized && sample.time - self.start >= self.hold {
            self.state = GestureState::Recognized;
        }
        if self.state != GestureState::Recognized {
            self.state = GestureState::Failed;
        }
        self.state
    }
}

/// 拖动识别：位移超过阈值开始跟手，抬起结束。
#[derive(Clone, Debug)]
pub struct PanRecognizer {
    threshold: f32,
    origin: Point2D,
    state: GestureState,
}

impl PanRecognizer {
    /// 按位移阈值（逻辑单位）构造。
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold: threshold.max(0.0),
            origin: Point2D::default(),
            state: GestureState::Possible,
        }
    }
}

impl Recognizer for PanRecognizer {
    fn kind(&self) -> GestureKind {
        GestureKind::Pan {
            threshold: self.threshold,
        }
    }

    fn state(&self) -> GestureState {
        self.state
    }

    fn down(&mut self, sample: &GestureSample) {
        self.origin = sample.pos;
        self.state = GestureState::Possible;
    }

    fn moved(&mut self, sample: &GestureSample) -> GestureState {
        if self.state == GestureState::Failed {
            return self.state;
        }
        if distance(self.origin, sample.pos) >= self.threshold {
            self.state = GestureState::Recognized;
        }
        self.state
    }

    fn up(&mut self, _sample: &GestureSample) -> GestureState {
        if self.state != GestureState::Failed {
            self.state = GestureState::Ended;
        }
        self.state
    }
}

fn distance(a: Point2D, b: Point2D) -> f32 {
    let dx = (a.x - b.x) as f32;
    let dy = (a.y - b.y) as f32;
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, time: f64) -> GestureSample {
        GestureSample::new(Point2D { x, y }, time, 1)
    }

    #[test]
    fn tap_recognizes_on_release_within_tolerance() {
        let mut tap = TapRecognizer::new(1);
        tap.down(&at(10.0, 10.0, 0.0));
        assert_eq!(tap.moved(&at(12.0, 11.0, 0.05)), GestureState::Possible);
        assert_eq!(tap.up(&at(12.0, 11.0, 0.1)), GestureState::Recognized);
    }

    #[test]
    fn tap_fails_when_dragged_too_far() {
        let mut tap = TapRecognizer::new(1);
        tap.down(&at(10.0, 10.0, 0.0));
        assert_eq!(tap.moved(&at(40.0, 10.0, 0.05)), GestureState::Failed);
        assert_eq!(tap.up(&at(40.0, 10.0, 0.1)), GestureState::Ended);
    }

    #[test]
    fn double_tap_needs_two_releases() {
        let mut tap = TapRecognizer::new(2);
        tap.down(&at(0.0, 0.0, 0.0));
        assert_eq!(tap.up(&at(0.0, 0.0, 0.1)), GestureState::Possible);
        tap.down(&at(0.0, 0.0, 0.2));
        assert_eq!(tap.up(&at(0.0, 0.0, 0.3)), GestureState::Recognized);
    }

    #[test]
    fn long_press_needs_hold_time() {
        let mut long_press = LongPressRecognizer::new(0.5);
        long_press.down(&at(0.0, 0.0, 0.0));
        assert_eq!(long_press.moved(&at(0.0, 0.0, 0.3)), GestureState::Possible);
        assert_eq!(
            long_press.moved(&at(0.0, 0.0, 0.6)),
            GestureState::Recognized
        );
    }

    #[test]
    fn long_press_fails_on_move_and_short_release() {
        let mut long_press = LongPressRecognizer::new(0.5);
        long_press.down(&at(0.0, 0.0, 0.0));
        assert_eq!(long_press.up(&at(0.0, 0.0, 0.1)), GestureState::Failed);

        let mut moved_away = LongPressRecognizer::new(0.5);
        moved_away.down(&at(0.0, 0.0, 0.0));
        assert_eq!(moved_away.moved(&at(30.0, 0.0, 0.1)), GestureState::Failed);
    }

    #[test]
    fn pan_starts_after_threshold() {
        let mut pan = PanRecognizer::new(5.0);
        pan.down(&at(0.0, 0.0, 0.0));
        assert_eq!(pan.moved(&at(3.0, 0.0, 0.1)), GestureState::Possible);
        assert_eq!(pan.moved(&at(6.0, 0.0, 0.2)), GestureState::Recognized);
        assert_eq!(pan.up(&at(6.0, 0.0, 0.3)), GestureState::Ended);
    }

    #[test]
    fn swipe_and_pinch_are_declared_unsupported() {
        assert!(!GestureKind::Swipe { speed: 1.0 }.is_supported());
        assert!(!GestureKind::Pinch.is_supported());
        assert!(GestureKind::Tap { count: 1 }.is_supported());
    }
}
