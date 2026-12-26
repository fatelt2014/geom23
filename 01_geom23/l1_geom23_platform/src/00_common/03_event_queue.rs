//! 输入事件缓冲（公共层，`平台适配.md` §8）。
//!
//! 平台线程只入队；kernel 在 `DrainInput` 阶段经 [`InputSource::drain`] 一次抽干，形成 barrier。
//! 抽干时逐条过 [`NormalizeContext`]：坐标 → vp、时间 → 秒（§8）。
//!
//! 骨架用 `VecDeque` 占位，接鸿蒙 / Win32 输入源时替换为原子环形缓冲（保持同签名）。

use std::collections::VecDeque;

use geom23_contracts::input::{InputSink, InputSource, KeyEvent, PointerEvent};
use geom23_contracts::window::{DisplayInfo, WindowEvents, WindowState};

use crate::backend::RawInput;
use crate::normalize::NormalizeContext;

/// 窗口事件空接收器：只把消息泵转起来，不消费窗口状态 / 显示器快照。
#[derive(Clone, Copy, Debug, Default)]
pub struct QuietWindowEvents;

impl WindowEvents for QuietWindowEvents {
    fn on_state(&mut self, _state: WindowState) {}

    fn on_displays(&mut self, _displays: &[DisplayInfo]) {}
}

/// 一帧内收到的输入事件收集器：实现契约 [`InputSink`]，宿主 `drain` 后直接读两个 `Vec`。
///
/// 每帧清空一次（[`EventCollector::clear`]），收集到的顺序就是 `InputSource::drain` 的派发顺序。
#[derive(Clone, Debug, Default)]
pub struct EventCollector {
    /// 本帧收到的指针事件。
    pub pointers: Vec<PointerEvent>,
    /// 本帧收到的键盘事件。
    pub keys: Vec<KeyEvent>,
}

impl EventCollector {
    /// 清空本帧事件（下一帧 `drain` 前调）。
    pub fn clear(&mut self) {
        self.pointers.clear();
        self.keys.clear();
    }

    /// 本帧是否既没有指针事件也没有键盘事件。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pointers.is_empty() && self.keys.is_empty()
    }
}

impl InputSink for EventCollector {
    fn pointer(&mut self, event: &PointerEvent) {
        self.pointers.push(*event);
    }

    fn key(&mut self, event: &KeyEvent) {
        self.keys.push(*event);
    }
}

/// 无锁输入队列的公共外壳。
#[derive(Clone, Debug, Default)]
pub struct InputEventQueue {
    /// 未抽干的原始事件。
    pub raw: VecDeque<RawInput>,
    /// 归一化上下文（屏幕度量 + 时间基准）。
    pub ctx: NormalizeContext,
    /// 因队列满被丢掉的条数，诊断面板读它。
    pub dropped: u64,
}

impl InputEventQueue {
    /// 由归一化上下文新建空队列。
    pub fn new(ctx: NormalizeContext) -> Self {
        Self {
            raw: VecDeque::new(),
            ctx,
            dropped: 0,
        }
    }

    /// 入队；平台线程调用，不做任何换算。
    pub fn push(&mut self, raw: RawInput) {
        self.raw.push_back(raw);
    }

    /// 待抽干条数。
    pub fn len(&self) -> usize {
        self.raw.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    /// 丢弃全部待抽干事件（窗口失焦、Surface 重建后清场）。
    pub fn clear(&mut self) {
        self.dropped = self.dropped.saturating_add(self.raw.len() as u64);
        self.raw.clear();
    }
}

impl InputSource for InputEventQueue {
    fn drain(&mut self, sink: &mut dyn InputSink) {
        while let Some(raw) = self.raw.pop_front() {
            self.ctx.dispatch(raw, sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::input::{DeviceId, PointerEvent, PointerId, PointerKind};

    use crate::backend::RawPointer;
    use crate::normalize::ScreenMetrics;

    #[derive(Default)]
    struct Collector {
        pointers: Vec<PointerEvent>,
    }

    impl InputSink for Collector {
        fn pointer(&mut self, event: &PointerEvent) {
            self.pointers.push(*event);
        }

        fn key(&mut self, _event: &geom23_contracts::input::KeyEvent) {}
    }

    #[test]
    fn drain_normalizes_px_to_vp() {
        let ctx = NormalizeContext {
            metrics: ScreenMetrics {
                scale_factor: 2.0,
                ..ScreenMetrics::default()
            },
            time_origin: 0.0,
        };
        let mut queue = InputEventQueue::new(ctx);
        queue.push(RawInput::Pointer(RawPointer {
            device: DeviceId(1),
            pointer: PointerId(1),
            kind: PointerKind::Down,
            pos_px: Point2D { x: 200.0, y: 100.0 },
            pressure: 0.5,
            tilt: Point2D::default(),
            wheel_delta: Point2D::default(),
            button: geom23_contracts::input::PointerButton::None,
            stamp: 0.25,
        }));
        let mut sink = Collector::default();
        queue.drain(&mut sink);
        assert_eq!(sink.pointers.len(), 1);
        assert_eq!(sink.pointers[0].pos.x, 100.0);
        assert_eq!(sink.pointers[0].pos.y, 50.0);
        assert!(queue.is_empty());
    }
}
