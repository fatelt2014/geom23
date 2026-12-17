// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧区间，半开区间含头不含尾。
//! 参数和返回：FrameRange { start, end }；len、contains、intersect、union。
//! 一般用法：片段、选择区、导出范围统一用它，避免闭区间混用差一帧。
//! 用在案例：暂无

use core::fmt;
use std::time::Duration;

use super::rate::FrameRate;

/// 半开帧区间 `[start, end)`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FrameRange {
    pub start: u64,
    pub end: u64,
}

impl FrameRange {
    pub fn new(start: u64, end: u64) -> Self {
        Self { start, end }
    }

    /// 只含一帧的空区间（`frame..frame`）。
    pub fn empty_at(frame: u64) -> Self {
        Self {
            start: frame,
            end: frame,
        }
    }

    /// 从 `start` 开始、长度为 `len` 帧。
    pub fn from_len(start: u64, len: u64) -> Self {
        Self {
            start,
            end: start.saturating_add(len),
        }
    }

    /// 帧数。
    pub fn len(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    pub fn contains(&self, frame: u64) -> bool {
        frame >= self.start && frame < self.end
    }

    /// 交集。不相交时返回空区间（`start == end == 较大者`）。
    pub fn intersect(&self, other: &Self) -> Self {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);
        if end <= start {
            Self {
                start,
                end: start,
            }
        } else {
            Self { start, end }
        }
    }

    /// 包住两个区间的最小区间。
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    /// 整体平移（负值用 `wrapping` 风险太大，这里用饱和加减）。
    pub fn shift(&self, delta: i64) -> Self {
        if delta >= 0 {
            let d = delta as u64;
            Self {
                start: self.start.saturating_add(d),
                end: self.end.saturating_add(d),
            }
        } else {
            let d = delta.unsigned_abs();
            Self {
                start: self.start.saturating_sub(d),
                end: self.end.saturating_sub(d),
            }
        }
    }

    /// 两端各扩 `n` 帧（起点不会低于 0）。
    pub fn expand(&self, n: u64) -> Self {
        Self {
            start: self.start.saturating_sub(n),
            end: self.end.saturating_add(n),
        }
    }

    pub fn frames(&self) -> impl Iterator<Item = u64> + '_ {
        self.start..self.end
    }

    /// 该区间在给定帧率下的时长。
    pub fn duration(&self, rate: FrameRate) -> Duration {
        rate.mul_frames(self.len())
    }
}

impl fmt::Display for FrameRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}, {})", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_is_half_open() {
        let r = FrameRange::new(10, 20);
        assert_eq!(r.len(), 10);
        assert!(r.contains(10));
        assert!(r.contains(19));
        assert!(!r.contains(20));
        assert_eq!(r.frames().count(), 10);
    }

    #[test]
    fn adjacent_ranges_do_not_overlap() {
        let a = FrameRange::new(0, 10);
        let b = FrameRange::new(10, 20);
        assert!(a.intersect(&b).is_empty());
        assert_eq!(a.len() + b.len(), 20);
        assert_eq!(a.frames().chain(b.frames()).count(), 20);
    }

    #[test]
    fn empty_and_inverted_ranges() {
        assert!(FrameRange::new(5, 5).is_empty());
        // 反转区间也按空处理，不 panic、不返回巨大长度。
        let inverted = FrameRange::new(9, 3);
        assert!(inverted.is_empty());
        assert_eq!(inverted.len(), 0);
        assert_eq!(inverted.frames().count(), 0);
    }

    #[test]
    fn intersect_and_union() {
        let a = FrameRange::new(0, 10);
        let b = FrameRange::new(5, 15);
        assert_eq!(a.intersect(&b), FrameRange::new(5, 10));
        assert_eq!(a.union(&b), FrameRange::new(0, 15));

        // 空区间不参与并集。
        assert_eq!(a.union(&FrameRange::new(20, 20)), a);
        assert_eq!(FrameRange::new(20, 20).union(&a), a);

        // 不相交的交集落在较大的起点上，长度 0。
        let c = FrameRange::new(30, 40);
        let i = a.intersect(&c);
        assert!(i.is_empty());
        assert_eq!(i.start, 30);
    }

    #[test]
    fn shift_and_expand_saturate() {
        let r = FrameRange::new(10, 20);
        assert_eq!(r.shift(5), FrameRange::new(15, 25));
        assert_eq!(r.shift(-15), FrameRange::new(0, 5));
        assert_eq!(r.expand(5), FrameRange::new(5, 25));
        assert_eq!(FrameRange::new(1, 2).expand(10), FrameRange::new(0, 12));
    }

    #[test]
    fn from_len_and_duration() {
        let r = FrameRange::from_len(100, 30);
        assert_eq!(r, FrameRange::new(100, 130));
        // 30 帧 @ 30fps = 1 秒。
        assert_eq!(r.duration(FrameRate::FPS_30), Duration::from_secs(1));
    }

    #[test]
    fn display_shows_half_open() {
        assert_eq!(FrameRange::new(1, 2).to_string(), "[1, 2)");
    }
}