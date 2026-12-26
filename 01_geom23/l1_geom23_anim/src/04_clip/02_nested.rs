//! 嵌套片段：把一个片段摆到另一个片段的时间轴上（`动画.md` §9「嵌套片段」）。
//!
//! §5 的 [`AnimClip`] 只有「范围 + 轨道」，没有子节点。嵌套因此**不塞进 `AnimClip`**，
//! 而由本模块的 [`NestedClip`] 表达「子片段 + 在宿主上的位置 + 时间伸缩」这一层放置关系：
//!
//! ```text
//! 宿主片段（AnimClip）时间轴
//! 0        1        2        3        4   (s)
//! |--------|--------|--------|--------|
//!           [ 子片段（offset = 1, time_scale = 2） ]
//! ```
//!
//! 时间映射只有一条：
//!
//! ```text
//! 子片段时间 = (宿主时间 - offset) × time_scale
//! ```
//!
//! `time_scale = 2` 表示子片段以两倍速播放（占宿主一半时长），`0.5` 表示慢放。
//! 子片段在宿主上的占用区间是 `[offset, offset + 子时长 / time_scale]`，
//! 区间之外**子片段不出值**，由下层（宿主或更下面的层）顶上——这正是嵌套片段
//! 与「多层叠加」的区别：多层覆盖看属性，嵌套覆盖看时间。
//!
//! 展开成逐帧关键帧走 [`crate::bake::bake_nested`]；预览直接走 [`evaluate_stack`]，
//! 两者共用同一份合并口径。

use geom23_contracts::anim::TimeRange;

use crate::clip::AnimClip;
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;
use crate::time::TimeCode;

/// 摆在宿主片段时间轴上的一个子片段。
#[derive(Clone, Debug, PartialEq)]
pub struct NestedClip {
    clip: AnimClip,
    offset: f64,
    time_scale: f64,
}

impl NestedClip {
    /// 从宿主时间 `0` 开始、原速播放。
    pub fn new(clip: AnimClip) -> Self {
        Self {
            clip,
            offset: 0.0,
            time_scale: 1.0,
        }
    }

    /// 改在宿主上的起始时刻（秒）。
    pub fn with_offset(mut self, offset: f64) -> Self {
        self.offset = offset;
        self
    }

    /// 改时间伸缩：`2.0` 两倍速、`0.5` 慢放。
    pub fn with_time_scale(mut self, time_scale: f64) -> Self {
        self.time_scale = time_scale;
        self
    }

    /// 子片段本体。
    pub fn clip(&self) -> &AnimClip {
        &self.clip
    }

    /// 子片段本体（可改；改了要自己 [`AnimClip::touch`]，宿主侧不跟踪子片段版本）。
    pub fn clip_mut(&mut self) -> &mut AnimClip {
        &mut self.clip
    }

    /// 在宿主上的起始时刻，秒。
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// 时间伸缩（原样返回，可能非法）。
    pub fn time_scale(&self) -> f64 {
        self.time_scale
    }

    /// 实际生效的时间伸缩：非有限值或非正数按 `1.0`（原速）兜底。
    fn effective_scale(&self) -> f64 {
        if self.time_scale.is_finite() && self.time_scale > 0.0 {
            self.time_scale
        } else {
            1.0
        }
    }

    /// 在宿主时间轴上的占用区间。
    pub fn span(&self) -> TimeRange {
        let start = self.offset;
        let end = start + self.clip.duration() / self.effective_scale();
        TimeRange { start, end }
    }

    /// 宿主时间 `host_time` 是否落在本子片段的占用区间内（含两端）。
    pub fn contains(&self, host_time: f64) -> bool {
        let span = self.span();
        host_time >= span.start && host_time <= span.end
    }

    /// 宿主时间 → 子片段时间；区间外返回 `None`。
    pub fn local_time(&self, host_time: f64) -> Option<f64> {
        if !self.contains(host_time) {
            return None;
        }
        Some((host_time - self.offset) * self.effective_scale())
    }

    /// 在宿主时间 `host_time` 求子片段的值；区间外返回空表（不出值，不覆盖下层）。
    pub fn sample(&self, host_time: f64) -> Vec<(PropertyPath, KeyValue)> {
        match self.local_time(host_time) {
            Some(local) => self.clip.evaluate(TimeCode::new(local)),
            None => Vec::new(),
        }
    }
}

/// 「宿主 + 一串子片段」在 `t` 时刻的合成值：底是宿主，`nested` 依序往上盖。
///
/// 与 [`crate::bake::bake_nested`] 用的是**同一份**合并口径：
/// 后放的层覆盖同属性；子片段只在 [`NestedClip::span`] 内出值，区间外由下层顶上。
/// 预览 / 拖拽时直接调它，不必先烘焙。
pub fn evaluate_stack(
    host: Option<&AnimClip>,
    nested: &[NestedClip],
    t: TimeCode,
) -> Vec<(PropertyPath, KeyValue)> {
    let mut out = Vec::new();
    evaluate_stack_into(host, nested, t, &mut out);
    out
}

/// [`evaluate_stack`] 的复用缓冲版本（逐帧预览 / 烘焙内部用）。
pub fn evaluate_stack_into(
    host: Option<&AnimClip>,
    nested: &[NestedClip],
    t: TimeCode,
    out: &mut Vec<(PropertyPath, KeyValue)>,
) {
    out.clear();
    if let Some(host) = host {
        host.evaluate_into(t, out);
    }
    for instance in nested {
        for (property, value) in instance.sample(t.seconds) {
            match out.iter_mut().find(|(path, _)| path == &property) {
                Some(slot) => slot.1 = value,
                None => out.push((property, value)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::AnimCurve;
    use crate::keyframe::Keyframe;
    use crate::track::AnimTrack;

    fn ramp_clip(duration: f64) -> AnimClip {
        AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: duration,
            },
            vec![AnimTrack::new(
                "/A/opacity",
                AnimCurve::from_keys(vec![
                    Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0)),
                    Keyframe::new(TimeCode::new(duration), KeyValue::Float(1.0)),
                ]),
            )],
        )
    }

    #[test]
    fn default_placement_starts_at_zero_at_normal_speed() {
        let nested = NestedClip::new(ramp_clip(2.0));
        assert_eq!(nested.offset(), 0.0);
        assert_eq!(nested.time_scale(), 1.0);
        assert_eq!(
            nested.span(),
            TimeRange {
                start: 0.0,
                end: 2.0
            }
        );
        assert_eq!(nested.local_time(1.0), Some(1.0));
    }

    #[test]
    fn offset_shifts_the_active_window() {
        let nested = NestedClip::new(ramp_clip(2.0)).with_offset(1.0);
        assert_eq!(
            nested.span(),
            TimeRange {
                start: 1.0,
                end: 3.0
            }
        );
        assert!(!nested.contains(0.5));
        assert_eq!(nested.local_time(0.5), None);
        assert!(nested.sample(0.5).is_empty());
        assert_eq!(nested.local_time(1.5), Some(0.5));
        assert_eq!(
            nested.sample(1.5)[0].1,
            KeyValue::Float(0.25),
            "子片段 0.5s 处就是宿主 1.5s 处的值"
        );
    }

    #[test]
    fn time_scale_compresses_the_window() {
        let nested = NestedClip::new(ramp_clip(2.0)).with_time_scale(2.0);
        // 两倍速：占用一半时长，结束那一刻取到子片段终点值
        assert_eq!(
            nested.span(),
            TimeRange {
                start: 0.0,
                end: 1.0
            }
        );
        assert_eq!(nested.local_time(0.5), Some(1.0));
        assert_eq!(nested.sample(1.0)[0].1, KeyValue::Float(1.0));
        assert!(!nested.contains(1.25));
    }

    #[test]
    fn invalid_time_scale_falls_back_to_normal_speed() {
        for scale in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            let nested = NestedClip::new(ramp_clip(2.0)).with_time_scale(scale);
            assert_eq!(
                nested.span(),
                TimeRange {
                    start: 0.0,
                    end: 2.0
                },
                "scale {scale} 应按原速处理"
            );
        }
    }

    #[test]
    fn stack_lets_the_nested_layer_win_only_inside_its_window() {
        let host = AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 3.0,
            },
            vec![
                AnimTrack::new(
                    "/A/opacity",
                    AnimCurve::from_keys(vec![
                        Keyframe::new(TimeCode::new(0.0), KeyValue::Float(9.0)),
                        Keyframe::new(TimeCode::new(3.0), KeyValue::Float(9.0)),
                    ]),
                ),
                AnimTrack::new(
                    "/A/fov",
                    AnimCurve::from_keys(vec![
                        Keyframe::new(TimeCode::new(0.0), KeyValue::Float(30.0)),
                        Keyframe::new(TimeCode::new(3.0), KeyValue::Float(30.0)),
                    ]),
                ),
            ],
        );
        let nested = NestedClip::new(ramp_clip(1.0)).with_offset(1.0);

        let inside = evaluate_stack(
            Some(&host),
            std::slice::from_ref(&nested),
            TimeCode::new(1.5),
        );
        // 属性顺序：先是宿主的，子片段只覆盖已有属性，不新增列
        assert_eq!(inside.len(), 2);
        assert_eq!(inside[0].0.as_str(), "/A/opacity");
        assert_eq!(inside[0].1, KeyValue::Float(0.5));
        assert_eq!(inside[1].1, KeyValue::Float(30.0));

        let outside = evaluate_stack(
            Some(&host),
            std::slice::from_ref(&nested),
            TimeCode::new(2.5),
        );
        assert_eq!(outside[0].1, KeyValue::Float(9.0));

        // 只有子片段、没有宿主也能出值
        let child_only = evaluate_stack(None, std::slice::from_ref(&nested), TimeCode::new(1.25));
        assert_eq!(child_only.len(), 1);
        assert_eq!(child_only[0].1, KeyValue::Float(0.25));
        assert!(evaluate_stack(None, &[], TimeCode::ZERO).is_empty());
    }
}
