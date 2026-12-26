//! `动画.md` §13 的验收五条 + 性能门槛。
//!
//! 只用公开 API（`geom23_anim::…`），所以这份文件等于**对外验收**：
//! 任何一条不绿，说明库对调用方的承诺被破坏。

use std::time::{Duration, Instant};

use geom23_anim::clip::AnimClip;
use geom23_anim::curve::AnimCurve;
use geom23_anim::driven::{DrivenGraph, DrivenLink, DrivenMap};
use geom23_anim::eval::Evaluator;
use geom23_anim::keyframe::{KeyValue, Keyframe};
use geom23_anim::playback::PlaybackState;
use geom23_anim::property::PropertyPath;
use geom23_anim::time::{self, FrameRate, TimeCode};
use geom23_anim::track::AnimTrack;
use geom23_contracts::anim::{ChannelValue, TimeRange, TrackSource};
use geom23_contracts::playback::{PlayMode, Playback, Timeline};

/// 一条从 0 到 1 的标量轨道。
fn ramp_clip() -> AnimClip {
    let curve = AnimCurve::from_keys(vec![
        Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0)),
        Keyframe::new(TimeCode::new(1.0), KeyValue::Float(1.0)),
    ]);
    AnimClip::with_tracks(
        TimeRange {
            start: 0.0,
            end: 1.0,
        },
        vec![AnimTrack::new("/A/opacity", curve)],
    )
}

/// 把一次求值压成可以逐位比较的形状。
fn fingerprint(values: &[(PropertyPath, KeyValue)]) -> Vec<(String, u64)> {
    values
        .iter()
        .map(|(path, value)| {
            let bits = match value {
                KeyValue::Float(scalar) => scalar.to_bits(),
                _ => 0,
            };
            (path.as_str().to_owned(), bits)
        })
        .collect()
}

/// 验收 1：同一数据、同一时间，多次求值逐位相同。
#[test]
fn repeated_evaluation_is_bitwise_identical() {
    let clip = ramp_clip();
    let mut evaluator = Evaluator::new();
    for step in 0..=20 {
        let t = TimeCode::new(f64::from(step) / 20.0);
        let reference = fingerprint(evaluator.evaluate(&clip, t));
        for round in 0..20 {
            let again = fingerprint(evaluator.evaluate(&clip, t));
            assert_eq!(again, reference, "t = {t}, round {round}");
        }
    }
}

/// 验收 2：正放、倒放、拖拽到任意时间，结果与逐帧计算（烘焙）一致。
#[test]
fn playback_forward_backward_and_seek_match_the_baked_frames() {
    let clip = ramp_clip();
    let fps = FrameRate::FILM_24;
    let baked = geom23_anim::bake::bake(&clip, fps, None).unwrap();

    let mut evaluator = Evaluator::new();
    let mut playback = PlaybackState::new(Timeline {
        range: clip.range,
        fps: fps.fps(),
        mode: PlayMode::Loop,
    });
    playback.play();

    // 正放一整秒
    for _ in 0..24 {
        playback.advance(1.0 / 24.0);
        let t = playback.time_code();
        assert_eq!(
            Some(evaluator.evaluate(&baked, t)[0].1),
            baked.tracks()[0].value_at(t),
            "forward at {t}"
        );
    }

    // 倒放一整秒
    for _ in 0..24 {
        playback.advance(-1.0 / 24.0);
        let t = playback.time_code();
        assert_eq!(
            Some(evaluator.evaluate(&baked, t)[0].1),
            baked.tracks()[0].value_at(t),
            "backward at {t}"
        );
    }

    // 拖拽到任意时间（含区间外）
    for target in [-2.0, -0.25, 0.0, 0.137, 0.5, 0.999, 1.0, 3.0] {
        playback.seek(target);
        let t = playback.time_code();
        assert_eq!(
            Some(evaluator.evaluate(&baked, t)[0].1),
            baked.tracks()[0].value_at(t),
            "seek to {target}"
        );
    }
}

/// 验收 3：非整数帧率下帧号换算无跳帧。
#[test]
fn fractional_frame_rate_never_skips_a_frame() {
    for fps in [
        FrameRate::NTSC_2997,
        FrameRate::NTSC_5994,
        FrameRate::PAL_25,
    ] {
        for frame in 0..2000_i64 {
            let t = time::time_at(frame, fps);
            assert_eq!(time::frame_at(t, fps), frame, "fps {fps}, frame {frame}");
        }
    }

    // 播放头吸附帧号单调不减
    let fps = FrameRate::NTSC_2997;
    let mut playback = PlaybackState::new(Timeline {
        range: TimeRange {
            start: 0.0,
            end: 10.0,
        },
        fps: fps.fps(),
        mode: PlayMode::Loop,
    });
    let mut previous = -1_i64;
    for step in 0..500 {
        playback.seek(f64::from(step) * 0.01);
        playback.snap_to_frame();
        let frame = playback.frame();
        assert!(frame >= previous, "frame went backwards at step {step}");
        previous = frame;
    }
}

/// 验收 4：驱动成环时报错，不成环时按拓扑顺序求值。
#[test]
fn driven_cycles_fail_and_acyclic_graphs_follow_topological_order() {
    let mut graph = DrivenGraph::new();
    graph.push(DrivenLink::new("/A/x", "/B/y")).unwrap();
    let cycle = graph.push(DrivenLink::new("/B/y", "/A/x"));
    assert!(cycle.is_err(), "cycle must be rejected");
    assert_eq!(graph.len(), 1, "rejected edge must be rolled back");

    assert_eq!(
        graph.order().unwrap(),
        vec![PropertyPath::new("/A/x"), PropertyPath::new("/B/y")]
    );

    // 链式 A→B→C：求值器按拓扑序把驱动写回
    let mut chain = DrivenGraph::new();
    chain
        .push(DrivenLink::new("/A/x", "/B/y").with_map(DrivenMap::Scale(2.0)))
        .unwrap();
    chain
        .push(DrivenLink::new("/B/y", "/C/z").with_map(DrivenMap::Offset(1.0)))
        .unwrap();

    let clip = AnimClip::with_tracks(
        TimeRange {
            start: 0.0,
            end: 1.0,
        },
        vec![
            AnimTrack::new(
                "/A/x",
                AnimCurve::from_keys(vec![Keyframe::new(
                    TimeCode::new(0.0),
                    KeyValue::Float(2.0),
                )]),
            ),
            AnimTrack::new(
                "/B/y",
                AnimCurve::from_keys(vec![Keyframe::new(
                    TimeCode::new(0.0),
                    KeyValue::Float(0.0),
                )]),
            ),
        ],
    );
    let mut evaluator = Evaluator::with_driven(chain).unwrap();
    let values = evaluator.evaluate(&clip, TimeCode::new(0.5)).to_vec();
    let lookup = |path: &str| {
        values
            .iter()
            .find(|(name, _)| name.as_str() == path)
            .map(|(_, value)| *value)
    };
    assert_eq!(lookup("/B/y"), Some(KeyValue::Float(4.0)));
    assert_eq!(lookup("/C/z"), Some(KeyValue::Float(5.0)));
}

/// 验收 5：十万关键帧的曲线单次求值在毫秒级。
#[test]
fn a_hundred_thousand_keys_stay_in_the_millisecond_budget() {
    const COUNT: usize = 100_000;
    let keys = (0..COUNT)
        .map(|index| {
            let t = index as f64 / COUNT as f64;
            Keyframe::new(
                TimeCode::new(t),
                KeyValue::Float((t * std::f64::consts::TAU).sin()),
            )
        })
        .collect();
    let curve = AnimCurve::from_keys(keys);
    assert_eq!(curve.len(), COUNT);

    let probes = 1000_u32;
    let start = Instant::now();
    let mut sink = 0.0_f64;
    for probe in 0..probes {
        let t = TimeCode::new((f64::from(probe) + 0.5) / f64::from(probes));
        if let Some(KeyValue::Float(scalar)) = curve.evaluate(t) {
            sink += scalar;
        }
    }
    let elapsed = start.elapsed();
    let per_evaluation = elapsed / probes;
    println!("十万关键帧：{probes} 次求值耗时 {elapsed:?}，单次 {per_evaluation:?}");
    assert!(sink.is_finite());
    assert!(
        per_evaluation < Duration::from_millis(1),
        "single evaluation took {per_evaluation:?}, over the 1ms budget"
    );
}

/// 验收 6：烘焙产物只读、手写轨道可编辑（契约 `TrackSource::editable`）。
#[test]
fn baked_tracks_report_read_only_through_the_contract() {
    let clip = ramp_clip();
    let baked = geom23_anim::bake::bake(&clip, FrameRate::FILM_24, None).unwrap();

    // 走契约口径读，而不是本 crate 的本体方法
    assert!(!baked.tracks()[0].editable(), "烘焙结果必须只读");
    assert!(clip.tracks()[0].editable(), "手写轨道必须可编辑");
    // 只读不影响取值
    assert_eq!(
        baked.tracks()[0].sample(0.5),
        Some(ChannelValue::Scalar(0.5))
    );
}

/// 验收 7：嵌套片段按放置关系展开，宿主与子片段在时间上接力。
#[test]
fn nested_clips_expand_into_the_host_timeline() {
    use geom23_anim::nested::NestedClip;

    // 宿主 0..2 恒定 5；子片段 0..1 是 0→1 的坡，摆在 0.5s 处、原速
    let host = AnimClip::with_tracks(
        TimeRange {
            start: 0.0,
            end: 2.0,
        },
        vec![AnimTrack::new(
            "/A/opacity",
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Float(5.0)),
                Keyframe::new(TimeCode::new(2.0), KeyValue::Float(5.0)),
            ]),
        )],
    );
    let child = ramp_clip();
    let nested = NestedClip::new(child).with_offset(0.5);

    let baked = geom23_anim::bake::bake_nested(
        Some(&host),
        std::slice::from_ref(&nested),
        FrameRate::FILM_24,
        None,
        None,
    )
    .unwrap();

    let track = &baked.tracks()[0];
    assert_eq!(
        track.value_at(TimeCode::new(0.25)),
        Some(KeyValue::Float(5.0))
    );
    assert_eq!(
        track.value_at(TimeCode::new(1.0)),
        Some(KeyValue::Float(0.5))
    );
    assert_eq!(
        track.value_at(TimeCode::new(1.75)),
        Some(KeyValue::Float(5.0))
    );
    assert!(!track.editable(), "嵌套烘焙结果只读");
}

/// 验收 8：烘焙 → 精简的整段管线在误差阈值内，且不改帧数与既有语义。
#[test]
fn bake_then_reduce_keeps_the_shape_within_tolerance() {
    use geom23_anim::bake::{bake, reduce_clip};

    let clip = ramp_clip();
    let baked = bake(&clip, FrameRate::FILM_24, None).unwrap();
    let tolerance = 1e-6;
    let reduced = reduce_clip(&baked, tolerance);
    assert!(reduced.tracks()[0].curve.len() <= baked.tracks()[0].curve.len());

    // 逐帧比对：精简前后的差必须落在阈值内
    for frame in 0..=24 {
        let t = time::time_at(frame, FrameRate::FILM_24);
        let before = baked.tracks()[0].value_at(t).unwrap();
        let after = reduced.tracks()[0].value_at(t).unwrap();
        assert!(before.max_abs_diff(after) <= tolerance, "frame {frame}");
    }
}

/// 验收 9：嵌套片段的「预览」与「烘焙」逐帧同值——两条路径共用一份合并口径。
#[test]
fn nested_runtime_stack_matches_the_baked_frames() {
    use geom23_anim::nested::{evaluate_stack, NestedClip};

    let host = AnimClip::with_tracks(
        TimeRange {
            start: 0.0,
            end: 2.0,
        },
        vec![AnimTrack::new(
            "/A/opacity",
            AnimCurve::from_keys(vec![
                Keyframe::new(TimeCode::new(0.0), KeyValue::Float(5.0)),
                Keyframe::new(TimeCode::new(2.0), KeyValue::Float(5.0)),
            ]),
        )],
    );
    let nested = NestedClip::new(ramp_clip()).with_offset(0.5);
    let layers = std::slice::from_ref(&nested);

    let baked = geom23_anim::bake::bake_nested(Some(&host), layers, FrameRate::FILM_24, None, None)
        .unwrap();
    let host_ref = Some(&host);

    for frame in 0..=48 {
        let t = time::time_at(frame, FrameRate::FILM_24);
        let runtime = evaluate_stack(host_ref, layers, t);
        let baked_value = baked.tracks()[0].value_at(t).unwrap();
        assert_eq!(runtime[0].1, baked_value, "frame {frame} / t {t}");
    }
}
