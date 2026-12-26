//! 轨道并行求值入口（`动画.md` §6「求值可按轨道并行（交给 `job` 契约）」）。
//!
//! 只提供**任务**，不提供线程池：统一池归 `l1_geom23_platform`，本库自己起线程会让
//! 「算力只有一个来源」这条约定失真。宿主拿 [`TrackEvalJob`] 交给池即可。
//!
//! 确定性的保证来自「槽位」：每条轨道固定一个下标，谁先算完不影响合并顺序，
//! 所以并行结果与 [`crate::clip::AnimClip::evaluate`] 逐位相同。

use std::sync::{Arc, Mutex};

use geom23_contracts::job::{CancelToken, Job, Progress};

use crate::clip::AnimClip;
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;
use crate::time::TimeCode;

/// 结果槽位：下标即轨道下标，未算完的留 `None`。
type Slots = Arc<Mutex<Vec<Option<(PropertyPath, KeyValue)>>>>;

/// 按轨道切分的求值任务。
///
/// ```ignore
/// let job = TrackEvalJob::new(&clip, t);
/// let parts = job.split(4);          // 交给工作池
/// for mut part in parts { part.run(&cancel, &mut |_| {}); }
/// let values = job.values();         // 顺序与串行求值一致
/// ```
#[derive(Clone)]
pub struct TrackEvalJob {
    clip: Arc<AnimClip>,
    time: TimeCode,
    slots: Slots,
    indices: Vec<usize>,
}

impl TrackEvalJob {
    /// 建根任务：覆盖全部轨道。
    pub fn new(clip: &AnimClip, time: TimeCode) -> Self {
        Self {
            slots: Arc::new(Mutex::new(vec![None; clip.len()])),
            clip: Arc::new(clip.clone()),
            time,
            indices: (0..clip.len()).collect(),
        }
    }

    /// 取结果：按槽位顺序压紧，取消时未完成的轨道直接丢弃。
    ///
    /// 结果与 [`AnimClip::evaluate`] 同序同值（含「空轨道不出条目」的口径）。
    pub fn values(&self) -> Vec<(PropertyPath, KeyValue)> {
        let slots = self.slots.lock().expect("eval slots poisoned");
        slots.iter().flatten().cloned().collect()
    }

    /// 本次任务负责的轨道数。
    pub fn track_count(&self) -> usize {
        self.indices.len()
    }
}

impl Job for TrackEvalJob {
    /// 按轨道下标均分；`parts <= 1` 或轨道不足时退回整份，不做无意义的切分。
    fn split(&self, parts: usize) -> Vec<Box<dyn Job>> {
        let parts = parts.clamp(1, self.indices.len().max(1));
        if parts <= 1 || self.indices.len() <= 1 {
            return vec![Box::new(self.clone())];
        }
        let chunk = self.indices.len().div_ceil(parts);
        self.indices
            .chunks(chunk)
            .map(|chunk| {
                Box::new(Self {
                    clip: Arc::clone(&self.clip),
                    time: self.time,
                    slots: Arc::clone(&self.slots),
                    indices: chunk.to_vec(),
                }) as Box<dyn Job>
            })
            .collect()
    }

    /// 逐轨道求值写回自己的槽位；每算完一条上报一次进度，取消即刻收手。
    fn run(&mut self, cancel: &CancelToken, progress: &mut dyn FnMut(Progress)) {
        let total = self.indices.len() as u64;
        progress(Progress { done: 0, total });
        for (done, &index) in self.indices.iter().enumerate() {
            if cancel.is_cancelled() {
                return;
            }
            let Some(track) = self.clip.tracks().get(index) else {
                continue;
            };
            if let Some(value) = track.value_at(self.time) {
                let mut slots = self.slots.lock().expect("eval slots poisoned");
                slots[index] = Some((track.property.clone(), value));
            }
            progress(Progress {
                done: done as u64 + 1,
                total,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::AnimCurve;
    use crate::keyframe::Keyframe;
    use crate::track::AnimTrack;
    use geom23_contracts::anim::TimeRange;

    fn many_tracks(count: usize) -> AnimClip {
        let tracks = (0..count)
            .map(|index| {
                let property = format!("/A/prop{index}");
                let curve = AnimCurve::from_keys(vec![
                    Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0)),
                    Keyframe::new(TimeCode::new(1.0), KeyValue::Float(index as f64)),
                ]);
                AnimTrack::new(property, curve)
            })
            .collect();
        AnimClip::with_tracks(
            TimeRange {
                start: 0.0,
                end: 1.0,
            },
            tracks,
        )
    }

    fn run_all(jobs: Vec<Box<dyn Job>>) {
        let cancel = CancelToken::new();
        for mut job in jobs {
            job.run(&cancel, &mut |_| {});
        }
    }

    #[test]
    fn split_and_run_matches_serial_evaluation() {
        let clip = many_tracks(7);
        let t = TimeCode::new(0.5);
        let expected = clip.evaluate(t);

        for parts in 1..=7 {
            let job = TrackEvalJob::new(&clip, t);
            run_all(job.split(parts));
            assert_eq!(job.values(), expected, "parts = {parts}");
        }
    }

    #[test]
    fn split_count_is_clamped_to_the_track_count() {
        let clip = many_tracks(5);
        let job = TrackEvalJob::new(&clip, TimeCode::ZERO);
        assert_eq!(job.track_count(), 5);
        // 请求再多的分片也不会超过轨道数
        assert!(job.split(100).len() <= 5);
        // 0 / 1 份退回整份
        assert_eq!(job.split(0).len(), 1);
        assert_eq!(job.split(1).len(), 1);
    }

    #[test]
    fn cancelled_job_leaves_slots_empty() {
        let clip = many_tracks(4);
        let mut job = TrackEvalJob::new(&clip, TimeCode::new(0.25));
        let cancel = CancelToken::new();
        cancel.cancel();
        job.run(&cancel, &mut |_| {});
        assert!(job.values().is_empty());

        // 未取消时可以正常跑完
        let mut fresh = TrackEvalJob::new(&clip, TimeCode::new(0.25));
        fresh.run(&CancelToken::new(), &mut |_| {});
        assert_eq!(fresh.values().len(), 4);
    }

    #[test]
    fn progress_is_reported_per_track() {
        let clip = many_tracks(3);
        let mut job = TrackEvalJob::new(&clip, TimeCode::new(0.5));
        let mut seen = Vec::new();
        job.run(&CancelToken::new(), &mut |progress| seen.push(progress));
        assert_eq!(seen.first().map(|p| p.done), Some(0));
        assert_eq!(seen.last().map(|p| p.done), Some(3));
        assert!(seen.iter().all(|p| p.total == 3));
    }

    #[test]
    fn empty_clip_yields_no_slots() {
        let clip = AnimClip::new(TimeRange {
            start: 0.0,
            end: 1.0,
        });
        let job = TrackEvalJob::new(&clip, TimeCode::ZERO);
        run_all(job.split(4));
        assert!(job.values().is_empty());
        assert_eq!(job.track_count(), 0);
    }
}
