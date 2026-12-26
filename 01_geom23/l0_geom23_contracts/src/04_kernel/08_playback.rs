//! 播放控制契约（Provisional）。
//!
//! `l1_geom23_anim` 只回答「某时刻取什么值」，本模块回答「现在播到哪、怎么播」：
//! 播放头、时间区间、循环方式、倍速。3D 工作室的时间轴与 2D 的动画预览共用。
//!
//! 时间一律秒（§2.5），`fps` 只用于吸附与 timecode 显示。

use crate::anim::TimeRange;

/// 播放模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayMode {
    /// 播到终点停下。
    Once,
    /// 到终点回到起点（默认）。
    #[default]
    Loop,
    /// 到终点反向播放。
    PingPong,
}

/// 时间轴配置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    /// 播放区间。
    pub range: TimeRange,
    /// 帧率，用于吸附与 timecode 显示（§2.5）。
    pub fps: f64,
    /// 播放模式。
    pub mode: PlayMode,
}

/// 播放头快照。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playhead {
    /// 当前位置，秒。
    pub time: f64,
    /// 倍速，1.0 为正常。
    pub speed: f64,
    /// 是否在播。
    pub playing: bool,
    /// 当前方向，`PingPong` 反向时为 `-1.0`。
    pub direction: f64,
}

/// 播放控制：实现方持有播放头状态，内核每帧 `advance` 一次。
pub trait Playback {
    /// 当前时间轴配置。
    fn timeline(&self) -> Timeline;

    /// 改时间轴（改 `range` 时播放头按实现方策略夹取）。
    fn set_timeline(&mut self, timeline: Timeline);

    /// 当前播放头快照。
    fn playhead(&self) -> Playhead;

    /// 开始播放。
    fn play(&mut self);

    /// 暂停。
    fn pause(&mut self);

    /// 跳转到指定时刻，秒。
    fn seek(&mut self, time: f64);

    /// 吸附到最近帧。
    fn snap_to_frame(&mut self);

    /// 推进 `delta` 秒，返回推进后的时间；循环/往返由实现方按 `mode` 处理。
    fn advance(&mut self, delta: f64) -> f64;
}
