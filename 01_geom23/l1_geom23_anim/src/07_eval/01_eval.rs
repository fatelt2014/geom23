//! 求值器：时间 → 属性值，带缓存（`动画.md` §6）。
//!
//! 流程固定为五步：折叠时间 → 逐轨道定位关键帧 → 插值 → 驱动求值 → 输出。
//! 缓存只认「片段版本号 + 时间 + 驱动版本 + 播放模式」，数据没变就命中
//! （`动画.md` §6「动画数据带版本号」）。
//!
//! 拖拽或倒放时逐帧求值，不做额外假设；单次求值本身是确定性的——并行化
//! （`job` 契约）留到与 2D / 3D 对接时再开，避免先引入线程带来不确定性。

use geom23_contracts::playback::PlayMode;

use crate::clip::AnimClip;
use crate::driven::DrivenGraph;
use crate::error::Result;
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;
use crate::time::{self, TimeCode};

/// 不带缓存的求值（`动画.md` §6 的 `evaluate(clip, t)`）。
///
/// 时间按 `Once` 口径夹进片段范围；需要循环 / 往返折叠时用 [`Evaluator`]。
pub fn evaluate(clip: &AnimClip, t: TimeCode) -> Vec<(PropertyPath, KeyValue)> {
    clip.evaluate(t)
}

/// 一次求值的结果。
type Values = Vec<(PropertyPath, KeyValue)>;

/// 缓存命中计数（性能面板与冒烟测试用；纯观测，不影响求值结果）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// 命中次数：版本、时间、驱动版本、播放模式全同。
    pub hits: u64,
    /// 未命中次数：真算了一遍。
    pub misses: u64,
}

impl CacheStats {
    /// 总调用次数。
    pub fn calls(&self) -> u64 {
        self.hits + self.misses
    }

    /// 命中率，`[0, 1]`；没有调用过时返回 `0.0`。
    pub fn hit_rate(&self) -> f64 {
        let calls = self.calls();
        if calls == 0 {
            0.0
        } else {
            self.hits as f64 / calls as f64
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CacheEntry {
    version: u64,
    time_bits: u64,
    driven_version: u64,
    mode: PlayMode,
    values: Values,
}

/// 带缓存的求值器。
///
/// 无状态求值 + 有状态缓存：把 [`Evaluator`] 丢掉再重建，结果逐位相同。
#[derive(Clone, Debug)]
pub struct Evaluator {
    cache: Option<CacheEntry>,
    driven: Option<DrivenGraph>,
    driven_version: u64,
    mode: PlayMode,
    stats: CacheStats,
}

impl Evaluator {
    /// 新建（无驱动、`Once` 口径：时间只夹取，不折叠）。
    ///
    /// 默认取 `Once` 而不是契约 `PlayMode` 的默认 `Loop`：本 crate 只回答
    /// 「t 时刻值是多少」，循环是播放层的语义，要循环就用 [`Evaluator::set_mode`] 打开，
    /// 这样 [`Evaluator::evaluate`] 与 [`crate::clip::AnimClip::evaluate`] 默认逐位一致。
    pub fn new() -> Self {
        Self {
            cache: None,
            driven: None,
            driven_version: 0,
            mode: PlayMode::Once,
            stats: CacheStats::default(),
        }
    }

    /// 带驱动关系新建；成环直接拒绝（`动画.md` §8）。
    pub fn with_driven(graph: DrivenGraph) -> Result<Self> {
        let mut evaluator = Self::new();
        evaluator.set_driven(Some(graph))?;
        Ok(evaluator)
    }

    /// 换驱动关系（`None` 表示拆掉驱动）；成环返回 [`crate::error::AnimError::CyclicDriven`]。
    pub fn set_driven(&mut self, graph: Option<DrivenGraph>) -> Result<()> {
        if let Some(graph) = &graph {
            graph.order()?;
        }
        self.driven = graph;
        self.driven_version = self.driven_version.wrapping_add(1);
        self.cache = None;
        Ok(())
    }

    /// 当前驱动关系。
    pub fn driven(&self) -> Option<&DrivenGraph> {
        self.driven.as_ref()
    }

    /// 设置播放模式（只影响时间折叠）。
    pub fn set_mode(&mut self, mode: PlayMode) {
        if self.mode != mode {
            self.mode = mode;
            self.cache = None;
        }
    }

    /// 当前播放模式。
    pub fn mode(&self) -> PlayMode {
        self.mode
    }

    /// 丢弃缓存（外部改了数据但没走 [`AnimClip`] 的写入口时用）。
    pub fn invalidate(&mut self) {
        self.cache = None;
    }

    /// 缓存命中统计（只观测，不影响结果）。
    pub fn stats(&self) -> CacheStats {
        self.stats
    }

    /// 清零统计。
    pub fn reset_stats(&mut self) {
        self.stats = CacheStats::default();
    }

    /// 求值：版本与时间都没变时直接返回上次结果。
    pub fn evaluate(&mut self, clip: &AnimClip, t: TimeCode) -> &[(PropertyPath, KeyValue)] {
        let time_bits = t.seconds.to_bits();
        let hit = self.cache.as_ref().is_some_and(|entry| {
            entry.version == clip.version()
                && entry.time_bits == time_bits
                && entry.driven_version == self.driven_version
                && entry.mode == self.mode
        });
        if hit {
            self.stats.hits += 1;
        } else {
            self.stats.misses += 1;
            let mut values = self.compute(clip, t);
            values.shrink_to_fit();
            self.cache = Some(CacheEntry {
                version: clip.version(),
                time_bits,
                driven_version: self.driven_version,
                mode: self.mode,
                values,
            });
        }
        self.cache
            .as_ref()
            .map_or(&[], |entry| entry.values.as_slice())
    }

    /// [`Evaluator::evaluate`] 的复用缓冲版本：跳过缓存，直接算进 `out`。
    ///
    /// 逐帧烘焙、倒放预览这类「每帧都不同」的场景用它，省掉一次缓存字段比较。
    pub fn evaluate_into(&self, clip: &AnimClip, t: TimeCode, out: &mut Values) {
        out.clear();
        let folded = time::fold(t, &clip.range, self.mode).time;
        clip.evaluate_into(folded, out);
        if let Some(graph) = &self.driven {
            // 环在 set_driven 时已经拒绝过；这里若仍失败就保持动画值，不让求值炸掉。
            let _ = graph.apply(out);
        }
    }

    /// 实际算一遍：折叠 → 逐轨道求值 → 驱动。
    fn compute(&self, clip: &AnimClip, t: TimeCode) -> Values {
        let mut values = Values::with_capacity(clip.len());
        self.evaluate_into(clip, t, &mut values);
        values
    }
}

impl Default for Evaluator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::AnimCurve;
    use crate::driven::{DrivenLink, DrivenMap};
    use crate::keyframe::Keyframe;
    use crate::track::AnimTrack;
    use geom23_contracts::anim::TimeRange;

    fn scalar_curve(from: f64, to: f64) -> AnimCurve {
        AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(from)),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Float(to)),
        ])
    }

    fn clip() -> AnimClip {
        AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            vec![AnimTrack::new("/A/opacity", scalar_curve(0.0, 1.0))],
        )
    }

    #[test]
    fn same_time_hits_cache_and_data_change_misses() {
        let clip = clip();
        let mut evaluator = Evaluator::new();
        let first = evaluator.evaluate(&clip, TimeCode::new(0.25)).as_ptr();
        let again = evaluator.evaluate(&clip, TimeCode::new(0.25)).as_ptr();
        assert_eq!(first, again, "same version + time must reuse the buffer");

        let mut edited = clip.clone();
        edited.insert_track(AnimTrack::new("/A/fov", scalar_curve(30.0, 60.0)));
        let after = evaluator.evaluate(&edited, TimeCode::new(0.25));
        assert_eq!(after.len(), 2);
        assert_ne!(first, after.as_ptr());
    }

    #[test]
    fn evaluate_is_bitwise_identical_to_plain_clip() {
        let clip = clip();
        let mut evaluator = Evaluator::new();
        for step in 0..=10 {
            let t = TimeCode::new(f64::from(step) / 10.0);
            let via_evaluator = evaluator.evaluate(&clip, t).to_vec();
            assert_eq!(via_evaluator, clip.evaluate(t));
        }
    }

    #[test]
    fn loop_mode_folds_time_like_playback() {
        let clip = clip();
        let mut evaluator = Evaluator::new();
        evaluator.set_mode(PlayMode::Loop);
        // 1.25s 在 [0,1] 上折回 0.25s
        assert_eq!(
            evaluator.evaluate(&clip, TimeCode::new(1.25))[0].1,
            KeyValue::Float(0.25)
        );

        evaluator.set_mode(PlayMode::Once);
        assert_eq!(
            evaluator.evaluate(&clip, TimeCode::new(1.25))[0].1,
            KeyValue::Float(1.0)
        );
    }

    #[test]
    fn driven_graph_rewrites_target_values() {
        let clip = AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            vec![
                AnimTrack::new("/A/opacity", scalar_curve(0.0, 1.0)),
                AnimTrack::new("/B/opacity", scalar_curve(0.0, 0.0)),
            ],
        );
        let mut graph = DrivenGraph::new();
        graph
            .push(DrivenLink::new("/A/opacity", "/B/opacity").with_map(DrivenMap::Scale(0.5)))
            .unwrap();

        let mut evaluator = Evaluator::with_driven(graph).unwrap();
        let values = evaluator.evaluate(&clip, TimeCode::new(1.0));
        assert_eq!(values[0].1, KeyValue::Float(1.0));
        assert_eq!(values[1].1, KeyValue::Float(0.5));
    }

    #[test]
    fn cache_stats_count_hits_and_misses() {
        let clip = clip();
        let mut evaluator = Evaluator::new();
        assert_eq!(evaluator.stats(), CacheStats::default());
        assert_eq!(evaluator.stats().hit_rate(), 0.0);

        evaluator.evaluate(&clip, TimeCode::new(0.25));
        evaluator.evaluate(&clip, TimeCode::new(0.25));
        evaluator.evaluate(&clip, TimeCode::new(0.5));
        let stats = evaluator.stats();
        assert_eq!(stats.misses, 2);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.calls(), 3);
        assert!((stats.hit_rate() - 1.0 / 3.0).abs() < 1e-12);

        evaluator.reset_stats();
        assert_eq!(evaluator.stats(), CacheStats::default());
    }

    #[test]
    fn cyclic_driven_cannot_enter_evaluator() {
        let mut graph = DrivenGraph::new();
        graph.push(DrivenLink::new("/A/x", "/B/y")).unwrap();
        // 环在 push 处就被挡住，图里不可能出现环，求值器自然也不会拿到成环的图
        assert!(graph.push(DrivenLink::new("/B/y", "/A/x")).is_err());
        assert!(Evaluator::with_driven(graph).is_ok());
    }
}
