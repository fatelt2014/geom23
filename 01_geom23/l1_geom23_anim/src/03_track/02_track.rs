//! 轨道：属性路径 → 曲线（`动画.md` §5）。
//!
//! 一条轨道就是「哪个属性 + 一条关键帧曲线」。本模块同时是契约
//! `anim::TrackSource` 的实现方：渲染 / 文档侧只认契约的 `sample(f64) -> Option<ChannelValue>`。

use geom23_contracts::anim::{ChannelValue, TimeRange, TrackSource};

use crate::curve::AnimCurve;
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;
use crate::time::TimeCode;

/// 一条动画轨道。
#[derive(Clone, Debug, PartialEq)]
pub struct AnimTrack {
    /// 被动画的属性。
    pub property: PropertyPath,
    /// 该属性的关键帧曲线。
    pub curve: AnimCurve,
    editable: bool,
}

impl AnimTrack {
    /// 由属性与曲线构造（可编辑轨道）。
    pub fn new(property: impl Into<PropertyPath>, curve: AnimCurve) -> Self {
        Self {
            property: property.into(),
            curve,
            editable: true,
        }
    }

    /// 由属性与曲线构造一条**只读**轨道（导入、烘焙产物的口径，契约 `TrackSource::editable`）。
    pub fn baked(property: impl Into<PropertyPath>, curve: AnimCurve) -> Self {
        Self {
            property: property.into(),
            curve,
            editable: false,
        }
    }

    /// 是否可编辑。
    ///
    /// 与契约 [`TrackSource::editable`] 同义；本体方法叫 `is_editable`，
    /// 避免与 trait 方法在方法解析里互相遮蔽。
    pub fn is_editable(&self) -> bool {
        self.editable
    }

    /// 改可编辑标记（例如把烘焙结果解锁成可手调）。
    pub fn set_editable(&mut self, editable: bool) {
        self.editable = editable;
    }

    /// 在 `t` 时刻取值；空曲线返回 `None`，区间外保持首尾（`动画.md` §5）。
    ///
    /// 这是本 crate 内部**唯一**的取数口径（两端保持）；
    /// 契约 `TrackSource::sample` 的「区间外 `None`」只在跨 crate 出口处生效。
    pub fn value_at(&self, t: TimeCode) -> Option<KeyValue> {
        self.curve.evaluate(t)
    }

    /// 本轨道关键帧覆盖的时间范围。
    pub fn time_range(&self) -> Option<TimeRange> {
        self.curve.time_range()
    }

    /// 是否没有任何关键帧。
    pub fn is_empty(&self) -> bool {
        self.curve.is_empty()
    }
}

impl TrackSource for AnimTrack {
    /// 契约口径：区间外返回 `None`，由调用方决定是否外插。
    ///
    /// 值类型映射见 [`KeyValue::to_channel`]：`Vec2` 没有对应通道，返回 `None`。
    fn sample(&self, time: f64) -> Option<ChannelValue> {
        let range = self.curve.time_range()?;
        if time < range.start || time > range.end {
            return None;
        }
        self.curve.evaluate(TimeCode::new(time))?.to_channel()
    }

    /// 手写轨道返回 `true`；导入与烘焙产物（[`AnimTrack::baked`]）返回 `false`。
    fn editable(&self) -> bool {
        self.editable
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframe::Keyframe;

    fn scalar_track() -> AnimTrack {
        AnimTrack::new(
            "/World/Cube/opacity",
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Float(1.0)),
                Keyframe::new(TimeCode::new(2.0), KeyValue::Float(0.0)),
            ]),
        )
    }

    #[test]
    fn value_at_holds_endpoints_but_sample_reports_none() {
        let track = scalar_track();
        assert_eq!(
            track.value_at(TimeCode::new(-1.0)),
            Some(KeyValue::Float(1.0))
        );
        assert_eq!(
            track.value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(0.5))
        );

        // 契约出口：区间外 None
        assert_eq!(track.sample(-1.0), None);
        assert_eq!(track.sample(1.0), Some(ChannelValue::Scalar(0.5)));
        assert_eq!(track.sample(3.0), None);
        assert!(track.editable());
    }

    #[test]
    fn vec2_has_no_contract_channel() {
        let track = AnimTrack::new(
            "/Layer/Background/size",
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Vec2([0.0, 0.0])),
                Keyframe::new(TimeCode::new(1.0), KeyValue::Vec2([10.0, 20.0])),
            ]),
        );
        assert_eq!(track.sample(0.5), None);
        assert_eq!(
            track.time_range(),
            Some(TimeRange {
                start: 0.0,
                end: 1.0
            })
        );
        assert!(!track.is_empty());
    }

    #[test]
    fn empty_track_is_transparent() {
        let track = AnimTrack::new("/World/Cube/opacity", AnimCurve::new());
        assert!(track.is_empty());
        assert_eq!(track.value_at(TimeCode::ZERO), None);
        assert_eq!(track.sample(0.0), None);
        assert_eq!(track.time_range(), None);
    }

    #[test]
    fn baked_track_is_read_only() {
        let mut track = AnimTrack::baked("/World/Cube/translate", AnimCurve::new());
        assert!(!track.editable());
        assert!(!track.is_editable());
        // 解锁成可手调
        track.set_editable(true);
        assert!(track.editable());
        // 手写轨道默认可编辑，且只读标记参与相等比较
        let manual = scalar_track();
        assert!(manual.editable());
        assert_ne!(
            manual,
            AnimTrack::baked("/World/Cube/opacity", manual.curve.clone())
        );
    }
}
