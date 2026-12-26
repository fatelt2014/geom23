//! 时钟契约（Stable，§2.5）。
//!
//! 家族内部时间只用秒（f64），单调不回退；timecode ↔ 秒的换算是 io 边界的事。
//! 本模块回答三件事：现在几点、本帧走了多久、下一帧为什么要再来一次。

/// 一帧的时间快照，由 [`Clock::frame`] 给出，贯穿 `FrameCtx`。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameClock {
    /// 单调时间，秒，自 [`Clock::epoch`] 起算。
    pub now: f64,
    /// 本帧 delta，秒；受 [`TimeScale`] 影响。
    pub delta: f64,
    /// 帧序号，单调递增。
    pub frame_index: u64,
}

/// 时间缩放：暂停或倍速。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TimeScale {
    /// 暂停：`delta` 恒为 0，但 `now` 照走。
    Paused,
    /// 正常速度。
    #[default]
    Normal,
    /// 倍速，必须为正；非正实现方应视为 `Paused`。
    Scaled(f64),
}

/// 唤醒原因：谁要求下一帧。调度策略据此决定要不要跑整条 StagePlan。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeSource {
    /// 有输入到达。
    Input,
    /// 有脏标记。
    Dirty,
    /// 异步任务完成。
    JobDone,
    /// 动画 / 计时器到期。
    Timer,
    /// 外部请求（截图、导出）。
    External,
}

/// 时钟：平台侧实现，全家族唯一时间源。
pub trait Clock {
    /// 纪元起点，秒；同一进程内恒定。
    fn epoch(&self) -> f64;

    /// 当前单调时间，秒。
    fn now(&self) -> f64;

    /// 推进一帧并返回快照；同一帧内重复调用不得重复推进。
    fn frame(&mut self) -> FrameClock;

    /// 设置缩放。
    fn set_scale(&mut self, scale: TimeScale);

    /// 当前缩放。
    fn scale(&self) -> TimeScale;

    /// 合并一次唤醒原因；内核在帧末取走并清空。
    fn wake(&mut self, source: WakeSource);

    /// 声明下次唤醒所依据的帧间隔，秒；`0` 表示不按固定间隔唤醒。
    fn set_frame_interval(&mut self, seconds: f64);
}
