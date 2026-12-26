//! 播放状态机：契约 `playback::Playback` 的落地（`动画.md` §3 / §7）。
//!
//! 只做**状态**：播放头在哪、区间多少、怎么循环、倍速几倍、吸附到哪一帧。
//! 时间轴面板、按钮、键位这些界面与交互归 `l2_geom23_ui` 与产品线（`动画.md` §12）。
//!
//! 时间一律秒（契约 §2.5）；`fps` 只用于吸附与 timecode 显示。

use geom23_contracts::playback::{PlayMode, Playback, Playhead, Timeline};

use crate::time::{self, FrameRate, TimeCode};

/// 播放状态机。
///
/// 与 [`crate::eval::Evaluator`] 的分工：本结构回答「现在播到哪」，
/// 求值器回答「这一刻值是多少」；两者都只认秒，可独立使用。
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackState {
    timeline: Timeline,
    time: f64,
    speed: f64,
    playing: bool,
    direction: f64,
}

impl PlaybackState {
    /// 由时间轴构造，播放头停在区间起点、暂停、1 倍速、正向。
    pub fn new(timeline: Timeline) -> Self {
        Self {
            time: timeline.range.start,
            timeline,
            speed: 1.0,
            playing: false,
            direction: 1.0,
        }
    }

    /// 只给区间构造：`24 fps`、`Loop`，其余同 [`PlaybackState::new`]。
    pub fn with_range(range: geom23_contracts::anim::TimeRange) -> Self {
        Self::new(Timeline {
            range,
            fps: FrameRate::FILM_24.fps(),
            mode: PlayMode::default(),
        })
    }

    /// 时间轴里的帧率；非法（0 / NaN）时按 24 fps 兜底，吸附不会失败。
    pub fn frame_rate(&self) -> FrameRate {
        FrameRate::from_fps(self.timeline.fps).unwrap_or_default()
    }

    /// 当前时刻的时间码。
    pub fn time_code(&self) -> TimeCode {
        TimeCode::new(self.time)
    }

    /// 当前帧号（按 [`PlaybackState::frame_rate`] 换算）。
    pub fn frame(&self) -> i64 {
        time::frame_at(self.time_code(), self.frame_rate())
    }

    /// 是否已停在区间端点（`Once` 播完、或手动 seek 到端点）。
    pub fn at_end(&self) -> bool {
        (self.time - self.timeline.range.end).abs() <= f64::EPSILON
    }

    /// 设置倍速；非有限或非正值按 `1.0` 处理（暂停请用 [`Playback::pause`]）。
    pub fn set_speed(&mut self, speed: f64) {
        self.speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            1.0
        };
    }

    /// 当前倍速。
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// 区间跨度，秒。
    fn span(&self) -> f64 {
        (self.timeline.range.end - self.timeline.range.start).max(0.0)
    }

    /// 把时间夹回区间。
    fn clamp_time(&mut self) {
        let range = self.timeline.range;
        self.time = time::clamp(TimeCode::new(self.time), &range).seconds;
    }
}

impl Playback for PlaybackState {
    fn timeline(&self) -> Timeline {
        self.timeline
    }

    /// 换时间轴；播放头按新区间夹取（`动画.md` §7 的「拖拽到任意时间」也走这里）。
    fn set_timeline(&mut self, timeline: Timeline) {
        self.timeline = timeline;
        self.clamp_time();
    }

    fn playhead(&self) -> Playhead {
        Playhead {
            time: self.time,
            speed: self.speed,
            playing: self.playing,
            direction: self.direction,
        }
    }

    /// 开始播放；`Once` 模式下若已停在终点，自动回到起点重播。
    fn play(&mut self) {
        if self.at_end() && self.timeline.mode == PlayMode::Once {
            self.time = self.timeline.range.start;
        }
        self.playing = true;
    }

    fn pause(&mut self) {
        self.playing = false;
    }

    /// 跳到指定时刻，秒；夹回区间。
    fn seek(&mut self, time: f64) {
        self.time = time;
        self.clamp_time();
    }

    /// 吸附到最近帧（帧率取时间轴声明）。
    fn snap_to_frame(&mut self) {
        let fps = self.frame_rate();
        let frame = time::frame_at(self.time_code(), fps);
        self.time = time::time_at(frame, fps).seconds;
        self.clamp_time();
    }

    /// 推进 `delta` 秒（`delta` 为负即倒放），返回推进后的时刻。
    ///
    /// - `Once`：撞端点即停，`playing` 置 `false`；
    /// - `Loop`：按区间长度折回，多次跨端也正确；
    /// - `PingPong`：撞端点反射并把 `direction` 翻面，所以下一帧自然往回走。
    ///
    /// 单次 `delta` 超过一个来回时只反射一次（帧步长恒小于区间时与多次反射等价）。
    fn advance(&mut self, delta: f64) -> f64 {
        if !self.playing || !delta.is_finite() || delta == 0.0 {
            return self.time;
        }
        let (start, end) = (self.timeline.range.start, self.timeline.range.end);
        let span = self.span();
        let step = delta * self.speed * self.direction;
        let mut next = self.time + step;

        if span <= 0.0 {
            self.time = start;
            return self.time;
        }

        match self.timeline.mode {
            PlayMode::Once => {
                if next >= end {
                    next = end;
                    self.playing = false;
                } else if next <= start {
                    next = start;
                    self.playing = false;
                }
            }
            PlayMode::Loop => {
                let local = (next - start).rem_euclid(span);
                next = start + local;
            }
            PlayMode::PingPong => {
                if next > end {
                    next = 2.0 * end - next;
                    self.direction = -1.0;
                } else if next < start {
                    next = 2.0 * start - next;
                    self.direction = 1.0;
                }
            }
        }

        self.time = next.clamp(start, end);
        self.time
    }
}

/// 墙钟秒 → 舞台帧号（帧区间内循环回放）：`seconds × fps` 对 `range = (起帧, 止帧)` 的跨度取模。
///
/// 舞台帧号 = 起点 + `(seconds × fps) mod 跨度`（负秒数按正向绕回）；`跨度 <= 0`、`fps`
/// 非正或 `seconds` 非有限时停在起点（静态画）。墙钟回放 / 实时预览用它，不碰播放头状态。
#[must_use]
pub fn loop_frame(seconds: f64, fps: f64, range: (f64, f64)) -> f64 {
    let (start, end) = range;
    let span = end - start;
    if span > 0.0 && fps > 0.0 && seconds.is_finite() {
        let raw = (seconds * fps) % span;
        start + if raw < 0.0 { raw + span } else { raw }
    } else {
        start
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::anim::TimeRange;
    use geom23_math::error::approx_eq;

    fn state(mode: PlayMode) -> PlaybackState {
        let mut state = PlaybackState::new(Timeline {
            range: TimeRange {
                start: 0.0,
                end: 1.0,
            },
            fps: FrameRate::FILM_24.fps(),
            mode,
        });
        state.play();
        state
    }

    #[test]
    fn defaults_are_paused_at_range_start() {
        let state = PlaybackState::with_range(TimeRange {
            start: 2.0,
            end: 5.0,
        });
        let head = state.playhead();
        assert!(!head.playing);
        assert_eq!(head.time, 2.0);
        assert_eq!(head.speed, 1.0);
        assert_eq!(head.direction, 1.0);
        assert!(!state.at_end());
    }

    #[test]
    fn once_stops_at_the_end_and_replays_from_start() {
        let mut state = state(PlayMode::Once);
        assert_eq!(state.advance(0.6), 0.6);
        assert!(state.playhead().playing);

        assert_eq!(state.advance(0.6), 1.0);
        assert!(!state.playhead().playing, "Once must stop at the end");
        assert!(state.at_end());

        // 再播一次：回到起点
        state.play();
        assert_eq!(state.playhead().time, 0.0);
        assert!(state.playhead().playing);
    }

    #[test]
    fn loop_wraps_around_multiple_times() {
        let mut state = state(PlayMode::Loop);
        assert!(approx_eq(state.advance(1.25), 0.25));
        assert!(approx_eq(state.advance(0.9), 0.15));
        assert!(approx_eq(state.advance(10.0), 0.15));
        assert_eq!(state.playhead().direction, 1.0);
    }

    #[test]
    fn pingpong_reflects_and_flips_direction() {
        let mut state = state(PlayMode::PingPong);
        assert!(approx_eq(state.advance(1.2), 0.8));
        assert_eq!(state.playhead().direction, -1.0);

        // 往回走穿过起点 → 再反射回正
        assert!(approx_eq(state.advance(0.9), 0.1));
        assert_eq!(state.playhead().direction, 1.0);
        assert!(state.playhead().playing);
    }

    #[test]
    fn seek_and_snap_stay_inside_range() {
        let mut state = state(PlayMode::Loop);
        state.seek(0.51);
        state.snap_to_frame();
        // 24fps 下 0.51s 吸附到第 12 帧
        assert_eq!(state.playhead().time, 0.5);
        assert_eq!(state.frame(), 12);

        state.seek(-3.0);
        assert_eq!(state.playhead().time, 0.0);
        state.seek(9.0);
        assert_eq!(state.playhead().time, 1.0);
    }

    #[test]
    fn set_timeline_clamps_the_playhead() {
        let mut state = state(PlayMode::Once);
        state.seek(0.9);
        state.set_timeline(Timeline {
            range: TimeRange {
                start: 0.0,
                end: 0.5,
            },
            fps: 30.0,
            mode: PlayMode::Once,
        });
        assert_eq!(state.playhead().time, 0.5);
        assert!(state.at_end());
    }

    #[test]
    fn forward_then_backward_returns_to_the_same_time() {
        let mut state = state(PlayMode::Once);
        for _ in 0..10 {
            state.advance(0.05);
        }
        let middle = state.playhead().time;
        assert!(approx_eq(middle, 0.5));

        // 倒放（delta 为负）走回来
        state.play();
        for _ in 0..10 {
            state.advance(-0.05);
        }
        assert!(state.playhead().time.abs() < 1e-9, "back to start");
    }

    #[test]
    fn invalid_speed_falls_back_to_normal() {
        let mut state = state(PlayMode::Loop);
        state.set_speed(2.0);
        assert_eq!(state.speed(), 2.0);
        assert!(approx_eq(state.advance(0.25), 0.5));

        state.set_speed(f64::NAN);
        assert_eq!(state.speed(), 1.0);
        state.set_speed(-3.0);
        assert_eq!(state.speed(), 1.0);
    }
}
