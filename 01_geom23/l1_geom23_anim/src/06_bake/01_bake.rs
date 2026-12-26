//! 烘焙、重采样与精简（`动画.md` §9）。
//!
//! | 功能 | 入口 | 语义 |
//! | --- | --- | --- |
//! | 烘焙 | [`bake`] | 片段内每条轨道按帧率逐帧取点，结果全 `Linear` |
//! | 多层烘焙 | [`bake_layers`] | 多层片段同轴叠加 + 驱动一起展开成逐帧关键帧 |
//! | 嵌套烘焙 | [`bake_nested`] | 子片段按放置关系（偏移 / 时间伸缩）展开进宿主 |
//! | 重采样 | [`resample`] / [`resample_clip`] | 单条曲线 / 整段片段按新帧率取点 |
//! | 精简 | [`reduce`] / [`reduce_clip`] | 误差阈值内删多余关键帧（Ramer–Douglas–Peucker） |
//!
//! 所有烘焙产物的轨道都是**只读**的（[`AnimTrack::baked`]），对应契约
//! `TrackSource::editable`「只读轨道（导入、烘焙结果）返回 `false`」。

use geom23_contracts::anim::TimeRange;

use crate::clip::AnimClip;
use crate::curve::AnimCurve;
use crate::driven::DrivenGraph;
use crate::error::{AnimError, Result};
use crate::keyframe::{KeyValue, Keyframe};
use crate::nested::NestedClip;
use crate::property::PropertyPath;
use crate::time::{self, FrameRate, TimeCode};
use crate::track::AnimTrack;

/// 烘焙：把片段按 `fps` 逐帧展开成关键帧（`动画.md` §9）。
///
/// `range` 缺省用片段自己的范围；时间点由 [`time::time_at`] 生成，
/// 所以非整数帧率（29.97 / 59.94）也不会累积漂移。结果关键帧一律 `Linear`。
pub fn bake(clip: &AnimClip, fps: FrameRate, range: Option<TimeRange>) -> Result<AnimClip> {
    fps.validate()?;
    let range = range.unwrap_or(clip.range);
    if range.end < range.start {
        return Err(AnimError::InvalidRange {
            start: range.start,
            end: range.end,
        });
    }
    let frames = frames_in(range, fps);
    let mut tracks = Vec::with_capacity(clip.len());
    for track in clip.tracks() {
        let keys = frames
            .iter()
            .filter_map(|&frame| {
                let t = time::time_at(frame, fps);
                track.value_at(t).map(|value| Keyframe::new(t, value))
            })
            .collect();
        tracks.push(AnimTrack::baked(
            track.property.clone(),
            AnimCurve::from_keys(keys),
        ));
    }
    Ok(AnimClip::with_tracks(range, tracks))
}

/// 多层烘焙：`动画.md` §9 说的「把驱动、嵌套片段展开为逐帧关键帧」。
///
/// - `layers` 按**从底到顶**排列，同一属性由靠后的层覆盖（与 2D 图层叠放一致）；
/// - `driven` 给了就在每帧求值后跑一遍驱动，**烘焙结果再求值不需要图**；
/// - 属性集合取各层轨道与驱动输出的并集，顺序按首次出现（底 → 顶），保证确定性；
/// - 结果关键帧一律 `Linear`，范围取 `range` 或首层的范围。
pub fn bake_layers(
    layers: &[AnimClip],
    fps: FrameRate,
    range: Option<TimeRange>,
    driven: Option<&DrivenGraph>,
) -> Result<AnimClip> {
    let Some(first_layer) = layers.first() else {
        return Err(AnimError::Unsupported("bake_layers: no input layer"));
    };
    fps.validate()?;
    let range = range.unwrap_or(first_layer.range);
    if range.end < range.start {
        return Err(AnimError::InvalidRange {
            start: range.start,
            end: range.end,
        });
    }

    let mut properties: Vec<PropertyPath> = Vec::new();
    for layer in layers {
        for track in layer.tracks() {
            if !properties.contains(&track.property) {
                properties.push(track.property.clone());
            }
        }
    }

    // 每个属性逐帧落关键帧；属性顺序在执行中固定，后出现的驱动输出追加在末尾。
    let mut baked: Vec<(PropertyPath, Vec<Keyframe>)> = Vec::with_capacity(properties.len());
    for frame in frames_in(range, fps) {
        let t = time::time_at(frame, fps);
        let mut values: Vec<(PropertyPath, KeyValue)> = Vec::with_capacity(properties.len());
        for property in &properties {
            // 从顶到底找第一个有值的层
            let resolved = layers
                .iter()
                .rev()
                .find_map(|layer| layer.track(property).and_then(|track| track.value_at(t)));
            if let Some(value) = resolved {
                values.push((property.clone(), value));
            }
        }
        if let Some(graph) = driven {
            graph.apply(&mut values)?;
        }
        for (property, value) in &values {
            let key = Keyframe::new(t, *value);
            match baked.iter_mut().find(|(path, _)| path == property) {
                Some((_, keys)) => keys.push(key),
                None => baked.push((property.clone(), vec![key])),
            }
        }
    }

    let tracks = baked
        .into_iter()
        .map(|(property, keys)| AnimTrack::baked(property, AnimCurve::from_keys(keys)))
        .collect();
    Ok(AnimClip::with_tracks(range, tracks))
}

/// 嵌套烘焙：把子片段按放置关系展开进宿主（`动画.md` §9「嵌套片段」）。
///
/// - `host` 是底层片段（可以没有），`nested` 按**从底到顶**排列，后放的层覆盖前面的；
/// - 覆盖是**按时间**的：子片段只在 [`NestedClip::span`] 内出值，区间之外由下层顶上；
/// - 属性集合 = 宿主轨道 + 各子片段轨道（顺序按首次出现），保证列序逐帧固定；
/// - `driven` 给了就在每帧求值后跑一遍驱动，结果再求值不需要图；
/// - 结果关键帧一律 `Linear`、轨道一律只读；范围取 `range`，缺省用宿主范围，
///   没宿主时用第一个子片段的占用区间。
///
/// 某个属性只在「永远没激活」的子片段里出现时，它不会留下任何关键帧，也不会出现在结果里。
pub fn bake_nested(
    host: Option<&AnimClip>,
    nested: &[NestedClip],
    fps: FrameRate,
    range: Option<TimeRange>,
    driven: Option<&DrivenGraph>,
) -> Result<AnimClip> {
    let Some(fallback) = host
        .map(|clip| clip.range)
        .or_else(|| nested.first().map(NestedClip::span))
    else {
        return Err(AnimError::Unsupported(
            "bake_nested: no host and no nested clip",
        ));
    };
    fps.validate()?;
    let range = range.unwrap_or(fallback);
    if range.end < range.start {
        return Err(AnimError::InvalidRange {
            start: range.start,
            end: range.end,
        });
    }

    // 属性列序：宿主在前，子片段按放置顺序追加；只出现一次。
    let mut properties: Vec<PropertyPath> = Vec::new();
    if let Some(host) = host {
        for track in host.tracks() {
            if !properties.contains(&track.property) {
                properties.push(track.property.clone());
            }
        }
    }
    for instance in nested {
        for track in instance.clip().tracks() {
            if !properties.contains(&track.property) {
                properties.push(track.property.clone());
            }
        }
    }

    let mut columns: Vec<Vec<Keyframe>> = vec![Vec::new(); properties.len()];
    let mut resolved: Vec<(PropertyPath, KeyValue)> = Vec::with_capacity(properties.len());
    for frame in frames_in(range, fps) {
        let t = time::time_at(frame, fps);
        // 与预览共用同一份合并口径（`nested::evaluate_stack_into`）
        crate::nested::evaluate_stack_into(host, nested, t, &mut resolved);
        if let Some(graph) = driven {
            graph.apply(&mut resolved)?;
        }
        for (column, property) in columns.iter_mut().zip(&properties) {
            if let Some((_, value)) = resolved.iter().find(|(path, _)| path == property) {
                column.push(Keyframe::new(t, *value));
            }
        }
    }

    let tracks = properties
        .into_iter()
        .zip(columns)
        .filter(|(_, keys)| !keys.is_empty())
        .map(|(property, keys)| AnimTrack::baked(property, AnimCurve::from_keys(keys)))
        .collect();
    Ok(AnimClip::with_tracks(range, tracks))
}

/// 重采样：把一条曲线按 `fps` 重新取点（`动画.md` §9）。
pub fn resample(curve: &AnimCurve, fps: FrameRate, range: Option<TimeRange>) -> Result<AnimCurve> {
    fps.validate()?;
    let range = match range.or_else(|| curve.time_range()) {
        Some(range) => range,
        None => return Ok(curve.clone()),
    };
    if range.end < range.start {
        return Err(AnimError::InvalidRange {
            start: range.start,
            end: range.end,
        });
    }
    let keys = frames_in(range, fps)
        .into_iter()
        .filter_map(|frame| {
            let t = time::time_at(frame, fps);
            curve.evaluate(t).map(|value| Keyframe::new(t, value))
        })
        .collect();
    Ok(AnimCurve::from_keys(keys))
}

/// 整段片段重采样：每条轨道按 `fps` 重新取点，范围缺省用片段自己的范围。
///
/// 与 [`resample`] 的区别只是作用对象；轨道原有的只读标记原样保留
/// （重采样不会把烘焙结果变成可编辑轨道）。
pub fn resample_clip(
    clip: &AnimClip,
    fps: FrameRate,
    range: Option<TimeRange>,
) -> Result<AnimClip> {
    fps.validate()?;
    let range = range.unwrap_or(clip.range);
    if range.end < range.start {
        return Err(AnimError::InvalidRange {
            start: range.start,
            end: range.end,
        });
    }
    let mut tracks = Vec::with_capacity(clip.len());
    for track in clip.tracks() {
        let resampled = resample(&track.curve, fps, Some(range))?;
        let mut rebuilt = AnimTrack::new(track.property.clone(), resampled);
        rebuilt.set_editable(track.is_editable());
        tracks.push(rebuilt);
    }
    Ok(AnimClip::with_tracks(range, tracks))
}

/// 整段片段精简：逐轨道跑 [`reduce`]，范围与只读标记原样保留。
///
/// 这是烘焙后的常规收尾：[`bake`] → [`reduce_clip`]，逐帧关键帧按误差阈值压回曲线。
pub fn reduce_clip(clip: &AnimClip, tolerance: f64) -> AnimClip {
    let tracks = clip
        .tracks()
        .iter()
        .map(|track| {
            let mut rebuilt =
                AnimTrack::new(track.property.clone(), reduce(&track.curve, tolerance));
            rebuilt.set_editable(track.is_editable());
            rebuilt
        })
        .collect();
    AnimClip::with_tracks(clip.range, tracks)
}

/// 精简：在误差阈值内删掉多余关键帧（`动画.md` §9）。
///
/// Ramer–Douglas–Peucker：在区间里找误差最大的关键帧，超过 `tolerance` 就保留并把
/// 区间一分为二继续；两端关键帧永远保留。误差按「该关键帧的实际值」与
/// 「两侧保留帧的时间线性插值」之间的最大分量差算（[`KeyValue::max_abs_diff`]）。
///
/// 用显式栈展开递归，十万关键帧的退化输入也不会把栈打穿；遍历顺序固定，
/// 结果与递归版本逐位一致。
///
/// `tolerance` 为负数或非有限值按 `0` 处理（只合并严格共线的点）。
pub fn reduce(curve: &AnimCurve, tolerance: f64) -> AnimCurve {
    let tolerance = if tolerance.is_finite() {
        tolerance.max(0.0)
    } else {
        0.0
    };
    let keys = curve.keys();
    if keys.len() <= 2 {
        return curve.clone();
    }

    let last_index = keys.len() - 1;
    let mut keep = vec![false; keys.len()];
    keep[0] = true;
    keep[last_index] = true;

    let mut pending = vec![(0_usize, last_index)];
    while let Some((first, last)) = pending.pop() {
        if last <= first + 1 {
            continue;
        }
        let span = keys[last].time.seconds - keys[first].time.seconds;
        let mut worst = first + 1;
        let mut worst_error = 0.0;
        for index in first + 1..last {
            let weight = if span > 0.0 {
                (keys[index].time.seconds - keys[first].time.seconds) / span
            } else {
                0.0
            };
            let error = match keys[first].value.lerp(keys[last].value, weight) {
                Some(approximated) => curve
                    .evaluate(keys[index].time)
                    .map_or(f64::INFINITY, |actual| actual.max_abs_diff(approximated)),
                // 类型对不上：这一帧必须留
                None => f64::INFINITY,
            };
            if error > worst_error {
                worst_error = error;
                worst = index;
            }
        }
        if worst_error > tolerance {
            keep[worst] = true;
            pending.push((first, worst));
            pending.push((worst, last));
        }
    }

    AnimCurve::from_keys(
        keys.iter()
            .enumerate()
            .filter(|(index, _)| keep[*index])
            .map(|(_, key)| *key)
            .collect(),
    )
}

/// `range` 覆盖的帧号（含两端）。
fn frames_in(range: TimeRange, fps: FrameRate) -> Vec<i64> {
    let start = time::frame_at(TimeCode::new(range.start), fps);
    let end = time::frame_at(TimeCode::new(range.end), fps);
    if end < start {
        return Vec::new();
    }
    (start..=end).collect()
}

/// 帧号采样表 → `AnimCurve`（线性关键帧：帧折成秒 `frame / fps`，值落成 [`KeyValue::Float`]）。
///
/// 采样表（`frames` 与 `values` 等长，帧号可小数）是美术 / 编辑器常见的导入形态：
/// 第 `i` 个点的时间取 `frames[i] / fps` 秒、值取 `values[i]`；不做缓动烘焙（线性插值即原采样折线）。
/// `fps` 非正或不是有限数时返回 [`AnimError`]；两张表长度不等也报错（不截断凑合）。
pub fn curve_from_samples(frames: &[f64], values: &[f64], fps: f64) -> Result<AnimCurve> {
    if !fps.is_finite() || fps <= 0.0 {
        return Err(AnimError::InvalidParams(format!(
            "采样表折曲线要求 fps 为正有限数，实际 {fps}"
        )));
    }
    if frames.len() != values.len() {
        return Err(AnimError::InvalidParams(format!(
            "采样表帧号与值数量不一致：{} 帧 vs {} 值",
            frames.len(),
            values.len()
        )));
    }
    let keys = frames
        .iter()
        .zip(values)
        .map(|(frame, value)| Keyframe::new(TimeCode::new(frame / fps), KeyValue::Float(*value)))
        .collect();
    Ok(AnimCurve::from_keys(keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframe::{KeyInterpolation, KeyValue, Keyframe};

    fn scalar_curve(points: &[(f64, f64)]) -> AnimCurve {
        AnimCurve::from_keys(
            points
                .iter()
                .map(|(t, v)| Keyframe::new(TimeCode::new(*t), KeyValue::Float(*v)))
                .collect(),
        )
    }

    fn clip_of(curve: AnimCurve) -> AnimClip {
        AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            vec![AnimTrack::new("/A/opacity", curve)],
        )
    }

    #[test]
    fn bake_expands_every_frame() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let baked = bake(&clip, FrameRate::FILM_24, None).unwrap();
        let track = &baked.tracks()[0];
        // 0..=24 共 25 帧
        assert_eq!(track.curve.len(), 25);
        assert_eq!(
            track.time_range(),
            Some(TimeRange {
                start: 0.0,
                end: 1.0
            })
        );
        assert!(track
            .curve
            .keys()
            .iter()
            .all(|key| key.interpolation == KeyInterpolation::Linear));
        assert_eq!(
            track.value_at(TimeCode::new(0.5)),
            Some(KeyValue::Float(0.5))
        );
    }

    #[test]
    fn resample_keeps_shape_at_new_rate() {
        let curve = scalar_curve(&[(0.0, 0.0), (1.0, 2.0)]);
        let resampled = resample(&curve, FrameRate::PAL_25, None).unwrap();
        assert_eq!(resampled.len(), 26);
        assert_eq!(
            resampled.evaluate(TimeCode::new(0.4)),
            Some(KeyValue::Float(0.8))
        );
    }

    #[test]
    fn reduce_drops_collinear_keys_only() {
        let linear = scalar_curve(&[(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)]);
        assert_eq!(reduce(&linear, 1e-9).len(), 2);

        let bent = scalar_curve(&[(0.0, 0.0), (0.5, 2.0), (1.0, 1.0)]);
        assert_eq!(reduce(&bent, 1e-3).len(), 3);
        // 阈值为 0 时不做任何合并（除非严格共线）
        assert_eq!(reduce(&bent, 0.0).len(), 3);
    }

    #[test]
    fn reduce_keeps_error_within_tolerance() {
        // 12 个关键帧的折线，压到能容下 0.05 误差的最少帧数
        let points: Vec<(f64, f64)> = (0..12)
            .map(|step| {
                let t = f64::from(step) / 11.0;
                (t, (t * std::f64::consts::PI).sin())
            })
            .collect();
        let curve = scalar_curve(&points);
        let tolerance = 0.05;
        let reduced = reduce(&curve, tolerance);
        assert!(reduced.len() < curve.len(), "RDP must drop something");

        // 精简后再按 0.01 步长采样，逐点误差必须落在阈值内
        let mut t = 0.0;
        while t <= 1.0 {
            let code = TimeCode::new(t);
            let actual = curve.evaluate(code).unwrap();
            let approximated = reduced.evaluate(code).unwrap();
            assert!(
                actual.max_abs_diff(approximated) <= tolerance + 1e-12,
                "error at t={t} exceeds tolerance"
            );
            t += 0.01;
        }
        // 端点必须保留
        assert_eq!(reduced.keys()[0].value, curve.keys()[0].value);
        assert_eq!(
            reduced.keys()[reduced.len() - 1].value,
            curve.keys()[curve.len() - 1].value
        );
    }

    #[test]
    fn bake_layers_matches_plain_bake_with_one_layer() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let via_layers =
            bake_layers(std::slice::from_ref(&clip), FrameRate::FILM_24, None, None).unwrap();
        let plain = bake(&clip, FrameRate::FILM_24, None).unwrap();
        assert_eq!(via_layers.tracks(), plain.tracks());
    }

    #[test]
    fn bake_layers_lets_the_top_layer_win() {
        let bottom = clip_of(scalar_curve(&[(0.0, 9.0), (1.0, 9.0)]));
        let mut top = AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            vec![AnimTrack::new(
                "/A/opacity",
                scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]),
            )],
        );
        top.insert_track(AnimTrack::new(
            "/A/fov",
            scalar_curve(&[(0.0, 30.0), (1.0, 60.0)]),
        ));

        let baked = bake_layers(&[bottom, top], FrameRate::FILM_24, None, None).unwrap();
        // 叠放顺序：后层覆盖同属性；新属性追加在后面
        assert_eq!(baked.len(), 2);
        assert_eq!(baked.tracks()[0].property.as_str(), "/A/opacity");
        assert_eq!(
            baked.tracks()[0].value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(1.0))
        );
        assert_eq!(baked.tracks()[1].property.as_str(), "/A/fov");
        assert_eq!(
            baked.tracks()[1].value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(60.0))
        );
    }

    #[test]
    fn bake_layers_expands_driven_relations() {
        use crate::driven::{DrivenLink, DrivenMap};

        let clip = AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            vec![
                AnimTrack::new("/A/opacity", scalar_curve(&[(0.0, 0.0), (1.0, 1.0)])),
                AnimTrack::new("/B/opacity", scalar_curve(&[(0.0, 0.0), (1.0, 0.0)])),
            ],
        );
        let mut graph = DrivenGraph::new();
        graph
            .push(DrivenLink::new("/A/opacity", "/B/opacity").with_map(DrivenMap::Scale(0.5)))
            .unwrap();

        let baked = bake_layers(
            std::slice::from_ref(&clip),
            FrameRate::FILM_24,
            None,
            Some(&graph),
        )
        .unwrap();
        // 烘焙结果已含驱动：不挂图直接求值就能拿到被驱动的值
        assert_eq!(
            baked.tracks()[1].value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(0.5))
        );
        // 原片段不挂驱动时仍是 0
        assert_eq!(
            clip.tracks()[1].value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(0.0))
        );
    }

    #[test]
    fn bake_layers_needs_at_least_one_layer() {
        assert!(matches!(
            bake_layers(&[], FrameRate::FILM_24, None, None),
            Err(AnimError::Unsupported(_))
        ));
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        assert!(bake(&clip, FrameRate::new(24, 0), None).is_err());
        assert!(bake(
            &clip,
            FrameRate::FILM_24,
            Some(TimeRange {
                start: 2.0,
                end: 1.0
            })
        )
        .is_err());
        assert!(resample(
            &scalar_curve(&[(0.0, 0.0)]),
            FrameRate::FILM_24,
            Some(TimeRange {
                start: 1.0,
                end: 0.0
            })
        )
        .is_err());
    }

    #[test]
    fn bake_is_deterministic() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (0.7, 3.0), (1.0, 1.0)]));
        let first = bake(&clip, FrameRate::NTSC_2997, None).unwrap();
        let second = bake(&clip, FrameRate::NTSC_2997, None).unwrap();
        assert_eq!(first.tracks(), second.tracks());
    }

    #[test]
    fn baked_tracks_are_read_only() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let baked = bake(&clip, FrameRate::FILM_24, None).unwrap();
        assert!(baked.tracks().iter().all(|track| !track.is_editable()));
        // 原片段仍是可编辑的手写轨道
        assert!(clip.tracks().iter().all(|track| track.is_editable()));

        let layered =
            bake_layers(std::slice::from_ref(&clip), FrameRate::FILM_24, None, None).unwrap();
        assert!(layered.tracks().iter().all(|track| !track.is_editable()));
    }

    #[test]
    fn bake_nested_places_child_in_the_host_timeline() {
        // 宿主 0..3：/A/opacity 恒为 9；子片段 0..1 是 0→1 的坡，摆在 offset=1
        let host = AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 3.0,
            },
            vec![AnimTrack::new(
                "/A/opacity",
                scalar_curve(&[(0.0, 9.0), (3.0, 9.0)]),
            )],
        );
        let child = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let nested = NestedClip::new(child).with_offset(1.0);

        let baked = bake_nested(
            Some(&host),
            std::slice::from_ref(&nested),
            FrameRate::FILM_24,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            baked.range,
            TimeRange {
                start: 0.0,
                end: 3.0
            }
        );
        let track = &baked.tracks()[0];
        // 子片段窗口之外：宿主的 9
        assert_eq!(
            track.value_at(TimeCode::new(0.5)),
            Some(KeyValue::Float(9.0))
        );
        // 窗口之内：子片段的值（1.5s → 子片段 0.5s → 0.5）
        assert_eq!(
            track.value_at(TimeCode::new(1.5)),
            Some(KeyValue::Float(0.5))
        );
        // 窗口之后：回到宿主的 9
        assert_eq!(
            track.value_at(TimeCode::new(2.5)),
            Some(KeyValue::Float(9.0))
        );
        assert!(!track.is_editable(), "嵌套烘焙结果只读");
    }

    #[test]
    fn bake_nested_respects_time_scale_and_layer_order() {
        let host = clip_of(scalar_curve(&[(0.0, 0.0), (2.0, 2.0)]));
        // 子片段原速 1s 的 0→1，两倍速摆在 0：占用 0..0.5
        let child = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let nested = NestedClip::new(child).with_time_scale(2.0);

        let baked = bake_nested(
            Some(&host),
            std::slice::from_ref(&nested),
            FrameRate::FILM_24,
            None,
            None,
        )
        .unwrap();
        let track = &baked.tracks()[0];
        // 0.25s 处子片段已播到一半 → 0.5；宿主此时是 0.25
        assert_eq!(
            track.value_at(TimeCode::new(0.25)),
            Some(KeyValue::Float(0.5))
        );
        // 0.5s 之后子片段退出，宿主接管（宿主 0.5s 处是 0.5，两者正好接上）
        assert_eq!(
            track.value_at(TimeCode::new(1.0)),
            Some(KeyValue::Float(1.0))
        );
    }

    #[test]
    fn bake_nested_needs_some_source() {
        assert!(matches!(
            bake_nested(None, &[], FrameRate::FILM_24, None, None),
            Err(AnimError::Unsupported(_))
        ));
    }

    #[test]
    fn resample_and_reduce_work_at_clip_level() {
        let clip = clip_of(scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]));
        let resampled = resample_clip(&clip, FrameRate::PAL_25, None).unwrap();
        assert_eq!(resampled.tracks()[0].curve.len(), 26);
        assert_eq!(
            resampled.tracks()[0].value_at(TimeCode::new(0.4)),
            Some(KeyValue::Float(0.4))
        );

        // 烘焙成逐帧后精简：线性坡应压回 2 帧
        let baked = bake(&clip, FrameRate::FILM_24, None).unwrap();
        assert_eq!(baked.tracks()[0].curve.len(), 25);
        let reduced = reduce_clip(&baked, 1e-9);
        assert_eq!(reduced.tracks()[0].curve.len(), 2);
        assert!(!reduced.tracks()[0].is_editable(), "只读标记要留住");
    }
}
