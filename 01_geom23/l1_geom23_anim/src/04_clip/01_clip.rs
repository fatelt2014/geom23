//! 片段：时间范围 + 轨道集合（`动画.md` §5）。
//!
//! 片段是编辑与序列化的单位，也是求值缓存的失效依据：**任何写入口都会自增 `version`**，
//! 缓存只认版本号 + 时间，不看内容（`动画.md` §6「动画数据带版本号」）。

use geom23_contracts::anim::TimeRange;

use crate::error::Result;
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;
use crate::time::{self, TimeCode};
use crate::track::AnimTrack;

/// 一个动画片段。
#[derive(Clone, Debug, PartialEq)]
pub struct AnimClip {
    /// 片段覆盖的时间范围，秒。
    pub range: TimeRange,
    tracks: Vec<AnimTrack>,
    version: u64,
}

impl AnimClip {
    /// 空片段。
    pub fn new(range: TimeRange) -> Self {
        Self {
            range,
            tracks: Vec::new(),
            version: 0,
        }
    }

    /// 由轨道集合构造。
    pub fn with_tracks(range: TimeRange, tracks: Vec<AnimTrack>) -> Self {
        let mut clip = Self::new(range);
        clip.tracks = tracks;
        clip.touch();
        clip
    }

    /// 数据版本号；任何写操作都会让它变，缓存据此失效。
    pub fn version(&self) -> u64 {
        self.version
    }

    /// 手动标记一次变更（例如直接改了 `range`）。
    pub fn touch(&mut self) -> u64 {
        self.version = self.version.wrapping_add(1);
        self.version
    }

    /// 片段时长，秒。
    pub fn duration(&self) -> f64 {
        (self.range.end - self.range.start).max(0.0)
    }

    /// 全部轨道。
    pub fn tracks(&self) -> &[AnimTrack] {
        &self.tracks
    }

    /// 轨道数量。
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// 是否没有轨道。
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// 按属性查轨道。
    pub fn track(&self, property: &PropertyPath) -> Option<&AnimTrack> {
        self.tracks.iter().find(|track| &track.property == property)
    }

    /// 按节点 / 图层前缀批量取轨道，顺序同 `tracks()`。
    ///
    /// 绑定侧用它一次拿走某个节点的全部属性轨道：3D 是 `/World/Cube`，
    /// 2D 是 `/Layer/Background`。匹配按段边界（[`PropertyPath::is_under`]），
    /// 所以 `/World/Cube` 不会误配 `/World/CubeX/...`。
    pub fn tracks_under(&self, prefix: &PropertyPath) -> Vec<&AnimTrack> {
        self.tracks
            .iter()
            .filter(|track| track.property.is_under(prefix))
            .collect()
    }

    /// 按属性取可写轨道；**调用即自增版本**（改了内容就必须让缓存失效）。
    pub fn track_mut(&mut self, property: &PropertyPath) -> Option<&mut AnimTrack> {
        self.touch();
        self.tracks
            .iter_mut()
            .find(|track| &track.property == property)
    }

    /// 插入轨道；同属性已存在时**原地替换**（不改变顺序）并自增版本。
    pub fn insert_track(&mut self, track: AnimTrack) {
        self.touch();
        match self
            .tracks
            .iter_mut()
            .find(|existing| existing.property == track.property)
        {
            Some(slot) => *slot = track,
            None => self.tracks.push(track),
        }
    }

    /// 按属性删除轨道。
    pub fn remove_track(&mut self, property: &PropertyPath) -> Option<AnimTrack> {
        let index = self
            .tracks
            .iter()
            .position(|track| &track.property == property)?;
        self.touch();
        Some(self.tracks.remove(index))
    }

    /// 在 `t` 时刻求值（不带缓存）：先把时间夹进片段范围，再逐轨道取值。
    ///
    /// 循环 / 往返折叠归 [`crate::eval::Evaluator`] 与契约 `playback`，
    /// 这里按 `Once` 口径只夹取，保证同一片段的求值只依赖 `t`（`动画.md` §2）。
    pub fn evaluate(&self, t: TimeCode) -> Vec<(PropertyPath, KeyValue)> {
        let mut out = Vec::with_capacity(self.tracks.len());
        self.evaluate_into(t, &mut out);
        out
    }

    /// [`AnimClip::evaluate`] 的复用缓冲版本。
    pub fn evaluate_into(&self, t: TimeCode, out: &mut Vec<(PropertyPath, KeyValue)>) {
        out.clear();
        let t = time::clamp(t, &self.range);
        for track in &self.tracks {
            if let Some(value) = track.value_at(t) {
                out.push((track.property.clone(), value));
            }
        }
    }

    /// 校验片段：范围合法、每条曲线内值类型一致（`动画.md` §5 / §13-4）。
    pub fn validate(&self) -> Result<()> {
        if self.range.end < self.range.start {
            return Err(crate::error::AnimError::InvalidRange {
                start: self.range.start,
                end: self.range.end,
            });
        }
        for track in &self.tracks {
            track.curve.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::AnimCurve;
    use crate::keyframe::Keyframe;

    fn track(path: &str, from: f64, to: f64) -> AnimTrack {
        AnimTrack::new(
            path,
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Float(from)),
                Keyframe::new(TimeCode::new(2.0), KeyValue::Float(to)),
            ]),
        )
    }

    fn clip() -> AnimClip {
        AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 2.0,
            },
            vec![track("/A/opacity", 1.0, 0.0), track("/A/fov", 30.0, 60.0)],
        )
    }

    #[test]
    fn evaluate_returns_one_entry_per_track() {
        let clip = clip();
        let values = clip.evaluate(TimeCode::new(1.0));
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].0.as_str(), "/A/opacity");
        assert_eq!(values[0].1, KeyValue::Float(0.5));
        assert_eq!(values[1].1, KeyValue::Float(45.0));
    }

    #[test]
    fn evaluate_clamps_to_clip_range() {
        let clip = clip();
        assert_eq!(
            clip.evaluate(TimeCode::new(-5.0))[0].1,
            KeyValue::Float(1.0)
        );
        assert_eq!(
            clip.evaluate(TimeCode::new(99.0))[0].1,
            KeyValue::Float(0.0)
        );
        assert_eq!(clip.duration(), 2.0);
    }

    #[test]
    fn every_write_bumps_version() {
        let mut clip = clip();
        let before = clip.version();
        clip.insert_track(track("/A/fov", 1.0, 2.0));
        assert_eq!(clip.len(), 2);
        assert!(clip.version() > before);

        let after_insert = clip.version();
        let path = PropertyPath::new("/A/fov");
        assert!(clip.track_mut(&path).is_some());
        assert!(clip.version() > after_insert);

        let after_mut = clip.version();
        assert!(clip.remove_track(&path).is_some());
        assert!(clip.version() > after_mut);
        assert!(clip.remove_track(&path).is_none());
    }

    #[test]
    fn insert_replaces_same_property_in_place() {
        let mut clip = clip();
        clip.insert_track(track("/A/opacity", 5.0, 5.0));
        assert_eq!(clip.len(), 2);
        assert_eq!(
            clip.track(&PropertyPath::new("/A/opacity"))
                .unwrap()
                .value_at(TimeCode::ZERO),
            Some(KeyValue::Float(5.0))
        );
    }

    #[test]
    fn validate_rejects_inverted_range_and_mixed_values() {
        let mut bad = AnimClip::new(TimeRange {
            start: 2.0,
            end: 1.0,
        });
        assert!(bad.validate().is_err());

        bad.range = TimeRange {
            start: 0.0,
            end: 1.0,
        };
        bad.insert_track(AnimTrack::new(
            "/A/mixed",
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0)),
                Keyframe::new(TimeCode::new(1.0), KeyValue::Color(Default::default())),
            ]),
        ));
        assert!(bad.validate().is_err());
        assert!(clip().validate().is_ok());
    }
}
