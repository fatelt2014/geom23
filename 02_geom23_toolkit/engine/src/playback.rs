// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**统一时间轴**——全仓唯一的播放头。播放状态、帧号、变速、循环区间都在这里，
//!   求值图 S0 读的就是它给出的 `t`。
//!
//! 参数和返回：`Playback::new(rate)` 建轴；`play/pause/stop/scrub` 改状态；`advance(dt)` 按真实
//!   时长推进并返回 [`Advance`]；`seek_frame/seek_time` 跳转；`frame()/t()/time_code()` 读位置。
//! 一般用法：每帧 `let a = pb.advance(dt); if a.changed { bank.sample(pb.t()); }`
//! 用在案例：`demo_geometry_pipeline`（播放头驱动 `AnimBank::sample`，暂停时不再采样）。
//!
//! ## 三件事只有这里做
//!
//! 1. **帧号是整数、时间是导出量**。播放头存 `u64` 帧号，`t = frame * den / num`。
//!    反过来（存 `f32` 秒、再折算帧）会漂：跑几分钟后 `f32` 的秒已经不是 1/60 的整数倍，
//!    帧号会跳帧或重复，协作时两个客户端还会各自漂到不同帧号。
//! 2. **推进用余量累加，不丢小数**。`advance` 把 `dt * speed` 换成帧，整数部分进播放头，
//!    小数部分留在 `acc` 里等下一帧。少了这个余量，60 fps 素材在 144 Hz 屏上会走慢。
//! 3. **循环与端点在同一处收口**。`range` 之外的行为（停在末尾 / 回到起点继续）只有一套，
//!    下游不许各自判断「到头了没有」。
//!
//! ## 与调度器的关系
//!
//! `advance` 返回 `changed`，调用方据此填 [`FrameInputs::time`](crate::scheduler::FrameInputs::time)。
//! 停着的播放头 + 不动的相机 + 无编辑 = 调度器整帧短路。**「暂停时 CPU 归零」靠的是这条链**，
//! 不是靠各处 `if playing`。

use core::fmt;

use geom23_core::time::{FrameRate, FrameRange, TimeCode};

/// 播放状态四态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlayState {
    /// 停止：播放头在区间起点，按播放从头走。
    #[default]
    Stopped,
    /// 正在走：`advance` 会推进播放头。
    Playing,
    /// 暂停：播放头不动，位置保留。
    Paused,
    /// 拖拽中：外部直接设位置（时间轴拖动、点击跳转），不自动推进。
    Scrub,
}

impl PlayState {
    pub fn is_playing(self) -> bool {
        matches!(self, Self::Playing)
    }
}

/// 一次推进的结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Advance {
    /// 播放头是否真的动了（暂停 / 拖拽 / 速度 0 时是 `false`）。
    pub changed: bool,
    /// 本次跨过的整帧数（可能 > 1：卡顿后补帧）。
    pub frames: u64,
    /// 是否发生了循环回卷。
    pub wrapped: bool,
    /// 是否撞到区间末尾停住（非循环模式）。
    pub hit_end: bool,
}

impl Advance {
    /// 什么都没动。
    pub const IDLE: Self = Self {
        changed: false,
        frames: 0,
        wrapped: false,
        hit_end: false,
    };
}

/// 统一时间轴。
#[derive(Clone, Debug)]
pub struct Playback {
    rate: FrameRate,
    /// 播放头：整数帧号（**不是**浮点秒）。
    frame: u64,
    /// 播放区间（闭开）：默认 `[0, 1)`，即「只有第 0 帧」。
    range: FrameRange,
    state: PlayState,
    /// 速度倍率：1.0 = 实时，2.0 = 双速，0.5 = 半速。倒放走 `step(-n)`。
    speed: f32,
    /// 循环：撞到末尾回到起点继续，否则停在末尾并转 `Paused`。
    looping: bool,
    /// 不足一帧的余量（单位：帧）。不丢它，否则长时间播放会系统性走慢。
    ///
    /// 用 `f64` 而不是 `f32`：144 Hz 上攒 240 次 `60/144` 帧，`f32` 会攒成 99.9999 帧
    /// （差一帧的整帧就永远上不来），`f64` 才稳稳凑到 100。
    acc: f64,
}

impl Playback {
    /// 建一条 0 帧的轴（帧率决定「帧 ↔ 秒」的唯一换算）。
    pub fn new(rate: FrameRate) -> Self {
        Self {
            rate,
            frame: 0,
            range: FrameRange::new(0, 1),
            state: PlayState::Stopped,
            speed: 1.0,
            looping: true,
            acc: 0.0,
        }
    }

    pub fn rate(&self) -> FrameRate {
        self.rate
    }

    /// 换帧率：**保持当前时间位置**（0.5 秒在 25fps 下换到 30fps 仍是 0.5 秒）。
    pub fn set_rate(&mut self, rate: FrameRate) {
        let t = self.t();
        self.rate = rate;
        self.seek_time(t);
    }

    /// 播放区间（闭开区间 `[start, end)`）。
    pub fn set_range(&mut self, range: FrameRange) {
        self.range = if range.is_empty() {
            // 空区间退化成「只有一帧」，避免后续所有推进都无处可去。
            FrameRange::new(range.start, range.start + 1)
        } else {
            range
        };
        if !self.range.contains(self.frame) {
            self.frame = self.range.start;
            self.acc = 0.0;
        }
    }

    pub fn range(&self) -> FrameRange {
        self.range
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// 当前时间（秒）。**唯一的 `t` 来源**：`t = frame * den / num`。
    pub fn t(&self) -> f32 {
        let secs =
            self.frame as f64 * self.rate.den() as f64 / self.rate.num() as f64;
        secs as f32
    }

    pub fn state(&self) -> PlayState {
        self.state
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        // 负速度走 `step`，`advance` 只负责正向推进。
        self.speed = if speed.is_finite() { speed.max(0.0) } else { 1.0 };
    }

    pub fn looping(&self) -> bool {
        self.looping
    }

    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// 播放：从当前位置继续（在末尾时回到起点）。
    pub fn play(&mut self) {
        if self.state.is_playing() {
            return;
        }
        if !self.looping && self.frame + 1 >= self.range.end {
            self.frame = self.range.start;
            self.acc = 0.0;
        }
        self.state = PlayState::Playing;
    }

    /// 暂停：从任何非暂停态进 `Paused`（`Stopped` 上按暂停也是「停在当前位置」，位置不动）。
    pub fn pause(&mut self) {
        if self.state != PlayState::Paused {
            self.state = PlayState::Paused;
        }
    }

    pub fn toggle(&mut self) {
        if self.state.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    /// 停止：回区间起点，清余量。
    pub fn stop(&mut self) {
        self.state = PlayState::Stopped;
        self.frame = self.range.start;
        self.acc = 0.0;
    }

    /// 进入拖拽：位置由外部给，不自动推进。
    pub fn scrub(&mut self) {
        self.state = PlayState::Scrub;
    }

    /// 结束拖拽：回到暂停（不自动播放，动画软件的口径如此）。
    pub fn end_scrub(&mut self) {
        if self.state == PlayState::Scrub {
            self.state = PlayState::Paused;
        }
    }

    /// 跳帧（夹到区间内）。
    pub fn seek_frame(&mut self, frame: u64) {
        self.frame = frame.clamp(self.range.start, self.range.end - 1);
        self.acc = 0.0;
    }

    /// 跳到某个时间（秒）：按帧率换算成帧号再夹。
    pub fn seek_time(&mut self, secs: f32) {
        let frames = if secs.is_finite() && secs > 0.0 {
            (secs as f64 * self.rate.num() as f64 / self.rate.den() as f64).round() as u64
        } else {
            0
        };
        self.seek_frame(frames);
    }

    /// 相对跳帧（逐帧步进、方向键）。
    pub fn step(&mut self, delta: i64) -> Advance {
        let before = self.frame;
        let target = if delta >= 0 {
            self.frame.saturating_add(delta as u64)
        } else {
            self.frame.saturating_sub(delta.unsigned_abs())
        };
        self.seek_frame(target);
        Advance {
            changed: self.frame != before,
            frames: self.frame.abs_diff(before),
            wrapped: false,
            hit_end: false,
        }
    }

    /// 跳到区间头（Home）。
    pub fn seek_start(&mut self) -> Advance {
        self.step(i64::MIN / 2)
    }

    /// 跳到区间尾（End）。
    pub fn seek_end(&mut self) -> Advance {
        let before = self.frame;
        let end = self.range.end.saturating_sub(1).max(self.range.start);
        self.seek_frame(end);
        Advance {
            changed: self.frame != before,
            frames: self.frame.abs_diff(before),
            wrapped: false,
            hit_end: self.frame == end,
        }
    }

    /// 按真实时长推进（单位：秒）。只有 `Playing` 会动。
    ///
    /// `dt` 是这一帧实际耗时；`acc` 记住不足一帧的余量，所以高刷屏上看 60 fps 素材不会走慢。
    pub fn advance(&mut self, dt: f32) -> Advance {
        if !self.state.is_playing() || self.speed <= 0.0 {
            return Advance::IDLE;
        }
        if !dt.is_finite() || dt <= 0.0 {
            return Advance::IDLE;
        }
        let frames =
            dt as f64 * self.rate.num() as f64 / self.rate.den() as f64 * self.speed as f64;
        self.acc += frames;
        let whole = self.acc.floor();
        if whole < 1.0 {
            return Advance::IDLE;
        }
        self.acc -= whole;
        let step = whole as u64;
        let before = self.frame;
        let span = self.range.len().max(1);
        let end = self.range.end;
        let start = self.range.start;

        let mut wrapped = false;
        let mut hit_end = false;
        let target = self.frame.saturating_add(step);
        if target < end {
            self.frame = target;
        } else if self.looping {
            // 回卷：跨过的帧数按区间长度取模，卡顿补帧时也只绕一圈。
            self.frame = start + (target - start) % span;
            wrapped = true;
        } else {
            self.frame = end.saturating_sub(1).max(start);
            self.state = PlayState::Paused;
            hit_end = true;
        }

        Advance {
            changed: self.frame != before,
            frames: self.frame.abs_diff(before),
            wrapped,
            hit_end,
        }
    }

    /// 当前位置的时间码（面板显示用）。
    pub fn time_code(&self) -> TimeCode {
        TimeCode::from_frames(self.frame, self.rate).unwrap_or_default()
    }

    /// 区间尾的时间码（面板「当前 / 总长」）。
    pub fn end_time_code(&self) -> TimeCode {
        TimeCode::from_frames(self.range.end.saturating_sub(1), self.rate).unwrap_or_default()
    }

    /// 区间总时长（秒）。
    pub fn duration_secs(&self) -> f32 {
        let frames = self.range.end.saturating_sub(self.range.start) as f64;
        (frames * self.rate.den() as f64 / self.rate.num() as f64) as f32
    }
}

impl Default for Playback {
    fn default() -> Self {
        Self::new(FrameRate::FPS_30)
    }
}

impl fmt::Display for Playback {
    /// `播放 00:00:03:12 / 00:00:09:24`——面板那一行就是这个。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = match self.state {
            PlayState::Playing => "播放",
            PlayState::Paused => "暂停",
            PlayState::Stopped => "停止",
            PlayState::Scrub => "拖拽",
        };
        write!(f, "{} {} / {}", state, self.time_code(), self.end_time_code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(rate: FrameRate, frames: u64) -> Playback {
        let mut pb = Playback::new(rate);
        pb.set_range(FrameRange::new(0, frames));
        pb.play();
        pb
    }

    /// `t` 必须严格由整数帧号导出：第 n 帧的时间就是 n/fps，不累积浮点误差。
    #[test]
    fn time_is_derived_from_the_integer_frame() {
        let mut pb = Playback::new(FrameRate::FPS_25);
        pb.set_range(FrameRange::new(0, 1000));
        pb.seek_frame(250);
        assert_eq!(pb.frame(), 250);
        assert!((pb.t() - 10.0).abs() < 1e-6, "250 帧 @25fps = 10 s，实数 {}", pb.t());
        assert_eq!(pb.time_code(), TimeCode::new(0, 0, 10, 0));

        // 29.97：30000/1001，30000 帧 = 1001 秒（非整数帧率必须精确，不许用 29.97 近似）。
        let mut p = Playback::new(FrameRate::FPS_29_97);
        p.set_range(FrameRange::new(0, 60_000));
        p.seek_frame(30_000);
        assert!((p.t() - 1001.0).abs() < 1e-2, "30000 帧 @29.97fps = 1001 s，实数 {}", p.t());
    }

    /// 余量不丢：144 Hz 上推进 60 fps 素材，240 次后必须正好走 100 帧。
    #[test]
    fn sub_frame_remainder_is_not_lost() {
        let mut pb = playing(FrameRate::FPS_60, 1000);
        let dt = 1.0f32 / 144.0;
        for _ in 0..240 {
            pb.advance(dt);
        }
        assert_eq!(pb.frame(), 100, "余量必须攒着，否则长时间播放会走慢");
    }

    /// 暂停 / 拖拽 / 速度 0：一律不动，且报告 `changed = false`（调度器据此整帧短路）。
    #[test]
    fn non_playing_states_never_advance() {
        let mut pb = Playback::new(FrameRate::FPS_30);
        pb.set_range(FrameRange::new(0, 100));
        assert_eq!(pb.advance(0.5), Advance::IDLE, "Stopped 不推进");
        pb.play();
        pb.pause();
        assert_eq!(pb.advance(0.5), Advance::IDLE, "Paused 不推进");
        pb.scrub();
        pb.seek_frame(10);
        assert_eq!(pb.advance(0.5), Advance::IDLE, "Scrub 不推进");
        pb.end_scrub();
        assert_eq!(pb.state(), PlayState::Paused);
        pb.play();
        pb.set_speed(0.0);
        assert_eq!(pb.advance(1.0), Advance::IDLE, "速度 0 不推进");
    }

    /// 循环：过末尾回到起点继续，`wrapped` 标记一次。
    #[test]
    fn looping_wraps_at_the_range_end() {
        let mut pb = playing(FrameRate::from_u32(10), 10);
        pb.seek_frame(9);
        let a = pb.advance(0.2); // 2 帧 → 11 → 回卷到 1
        assert!(a.wrapped, "过末尾必须标记回卷");
        assert_eq!(pb.frame(), 1);
        assert!(pb.state().is_playing(), "循环模式下不许自己停");

        // 卡顿补帧：一次跨 30 帧（区间只有 10 帧）也只绕一圈。
        let mut pb = playing(FrameRate::from_u32(10), 10);
        let a = pb.advance(3.0);
        assert!(a.wrapped);
        assert_eq!(pb.frame(), 0, "30 帧 % 10 = 0，回到起点");
    }

    /// 非循环：撞末尾停在最后一帧并转 Paused。
    #[test]
    fn non_looping_stops_at_the_last_frame() {
        let mut pb = playing(FrameRate::from_u32(10), 10);
        pb.set_looping(false);
        pb.seek_frame(8);
        let a = pb.advance(1.0);
        assert!(a.hit_end, "非循环撞末尾要报 hit_end");
        assert_eq!(pb.frame(), 9, "停在最后一帧（区间是 [0,10)）");
        assert_eq!(pb.state(), PlayState::Paused);

        // 再次 play：回到起点重播，而不是卡在末尾。
        pb.play();
        assert_eq!(pb.frame(), 0);
    }

    /// 跳帧必须夹在区间内：区间外的时间点不许把播放头带出去。
    #[test]
    fn seeks_are_clamped_to_the_range() {
        let mut pb = Playback::new(FrameRate::FPS_30);
        pb.set_range(FrameRange::new(100, 200));
        pb.seek_frame(0);
        assert_eq!(pb.frame(), 100);
        pb.seek_frame(9999);
        assert_eq!(pb.frame(), 199);
        pb.seek_time(1000.0);
        assert_eq!(pb.frame(), 199, "超长跳转也要夹在区间内");
        pb.seek_start();
        assert_eq!(pb.frame(), 100);
        pb.seek_end();
        assert_eq!(pb.frame(), 199);
        pb.step(-5);
        assert_eq!(pb.frame(), 194);
        pb.step(1);
        assert_eq!(pb.frame(), 195);
    }

    /// 换帧率保持时间位置（25fps 第 25 帧 = 1.0 s → 30fps 应落在第 30 帧）。
    #[test]
    fn changing_rate_keeps_the_time_position() {
        let mut pb = Playback::new(FrameRate::FPS_25);
        pb.set_range(FrameRange::new(0, 1000));
        pb.seek_frame(25);
        let t = pb.t();
        pb.set_rate(FrameRate::FPS_30);
        assert!((pb.t() - t).abs() < 1e-3, "换帧率不许改时间位置");
        assert_eq!(pb.frame(), 30);
    }

    /// 空区间（起点 == 终点）不许让推进卡死或越界。
    #[test]
    fn empty_range_degrades_to_a_single_frame() {
        let mut pb = Playback::new(FrameRate::FPS_30);
        pb.set_range(FrameRange::empty_at(42));
        assert_eq!(pb.range().len(), 1);
        pb.play();
        let a = pb.advance(1.0);
        assert!(a.changed || a.wrapped, "单帧区间也要能「走」");
        assert_eq!(pb.frame(), 42);
    }

    /// 面板那一行：状态 + 当前时间码 / 总长。
    #[test]
    fn display_is_state_and_timecodes() {
        let mut pb = Playback::new(FrameRate::FPS_25);
        pb.set_range(FrameRange::new(0, 25 * 10));
        pb.seek_frame(25 * 3 + 12);
        pb.pause();
        assert_eq!(format!("{pb}"), "暂停 00:00:03:12 / 00:00:09:24");
    }
}
