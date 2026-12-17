// USD 符合性待核：未过契约 §21 三闸
//! 是什么：输入转 egui 帧输入：累积、时钟、修饰键。
//! 参数和返回：InputAccumulator 的 new/push/finish/finish_at -> FrameInput。
//! 一般用法：每帧 push 全部事件后 finish 一次。
//! 用在案例：3D 案例 的按钮点击

use geom23_platform::dpi;
use geom23_platform::event::{
    Event, Key as PlatformKey, KeyEvent, KeyState, Modifiers as PlatformModifiers, MouseButton,
    MouseEvent, PhysicalKey,
};
use geom23_platform::time;

use super::bridge::{FrameInput, InputEvent, Key, Modifiers, NamedKey, PointerButton};

/// 一帧最多攒多少条事件，超过丢最旧的。
pub const MAX_EVENTS: usize = 512;

/// 把平台事件攒成一帧的 [`FrameInput`]。
#[derive(Clone, Debug)]
pub struct InputAccumulator {
    /// 客户区尺寸，物理像素。存物理而不是逻辑：缩放变化时不用反算。
    physical_size: (f32, f32),
    scale: f32,
    focused: bool,
    /// 当前修饰键状态。鼠标事件本身不带修饰键，要靠键盘事件同步过来。
    modifiers: PlatformModifiers,
    events: Vec<InputEvent>,
    /// 尺寸 / 缩放 / 焦点变过。这些没有对应事件，但同样要求新帧。
    meta_changed: bool,
    input_seq: u64,
    dropped: u32,
}

impl InputAccumulator {
    pub fn new(scale: f32) -> Self {
        Self {
            physical_size: (0.0, 0.0),
            scale: dpi::sanitize_scale(scale),
            focused: true,
            modifiers: PlatformModifiers::empty(),
            events: Vec::new(),
            meta_changed: false,
            input_seq: 0,
            dropped: 0,
        }
    }

    /// 当前缩放（已收进有效区间）。
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// 当前客户区尺寸，逻辑点。窗口还没报过尺寸时是 `(0, 0)`。
    pub fn logical_size(&self) -> [f32; 2] {
        [
            dpi::physical_to_logical(self.physical_size.0, self.scale),
            dpi::physical_to_logical(self.physical_size.1, self.scale),
        ]
    }

    pub const fn is_focused(&self) -> bool {
        self.focused
    }

    /// 已产出的帧序号。`frame::diff` 用它判断「这一帧有没有新输入」。
    pub const fn input_seq(&self) -> u64 {
        self.input_seq
    }

    /// 累计丢掉了多少条事件（超过 [`MAX_EVENTS`] 的部分）。
    pub const fn dropped(&self) -> u32 {
        self.dropped
    }

    /// 攒着多少条还没交出去。
    pub fn pending(&self) -> usize {
        self.events.len()
    }

    /// 收一条平台事件。
    pub fn push(&mut self, event: &Event) {
        match event {
            // 关窗不是 UI 的输入，由窗口循环直接处理，不进事件流。
            Event::Close => {}
            // 合成器要求刷新：没有语义输入。帧驱动由窗口层管。
            Event::RedrawRequested => {}
            Event::Focused(focused) => {
                if self.focused != *focused {
                    self.focused = *focused;
                    self.meta_changed = true;
                }
                if !self.focused {
                    // 焦点丢了，排队的键鼠事件已经没有意义。
                    self.events.retain(|e| matches!(e, InputEvent::Zoom(_)));
                }
            }
            Event::Resized(extent) => {
                self.physical_size = (extent.width as f32, extent.height as f32);
                self.meta_changed = true;
            }
            Event::ScaleFactorChanged(scale) => {
                self.scale = dpi::sanitize_scale(*scale);
                self.meta_changed = true;
            }
            Event::Key(key) => {
                if !self.focused {
                    return;
                }
                // 修饰键状态随每条键盘事件全量同步，鼠标事件复用它。
                self.modifiers = key.modifiers;
                self.push_event(key_to_input(key));
            }
            Event::Text(text) => {
                if !self.focused || text.is_empty() {
                    return;
                }
                self.push_event(InputEvent::Text(text.as_str().to_owned()));
            }
            Event::Mouse(mouse) => {
                if !self.focused {
                    return;
                }
                if let Some(ev) = self.mouse_to_input(*mouse) {
                    self.push_event(ev);
                }
            }
            // 多指与手势设计未定，暂不进桥。见文件头「明确不做」。
            Event::Touch(_) => {}
            // 捕获被抢走：必须让上位把「按住」这件事作废，否则滑块会粘住。
            Event::PointerCaptureLost => self.push_event(InputEvent::PointerCancel),
            // 走 engine 的导入流程，不走 UI 事件通道。
            Event::FileDrop { .. } => {}
        }
    }

    /// 产出这一帧的输入并清空累加器。时间取单调时钟。
    pub fn finish(&mut self) -> FrameInput {
        self.finish_at(time::now().as_secs_f64())
    }

    /// 同上，但由调用方指定时间（录制回放、测试）。
    pub fn finish_at(&mut self, time: f64) -> FrameInput {
        let size = self.logical_size();
        let events = core::mem::take(&mut self.events);
        if !events.is_empty() || self.meta_changed {
            self.input_seq = self.input_seq.wrapping_add(1);
        }
        self.meta_changed = false;

        let mut input = FrameInput::new(size, self.scale, time);
        input.focused = self.focused;
        input.events = events;
        input
    }

    /// 切窗口 / 重建窗口时清空全部状态，避免上一扇窗的按键粘住。
    pub fn reset(&mut self) {
        self.events.clear();
        self.modifiers = PlatformModifiers::empty();
        self.meta_changed = false;
    }

    fn push_event(&mut self, event: InputEvent) {
        if self.events.len() >= MAX_EVENTS {
            self.events.remove(0);
            self.dropped = self.dropped.saturating_add(1);
        }
        self.events.push(event);
    }

    fn mouse_to_input(&self, mouse: MouseEvent) -> Option<InputEvent> {
        Some(match mouse {
            // 事件层已经给好了 pt（`engine::runner` 折过一次），这里直接用，不再自己乘。
            MouseEvent::Moved { x_pt, y_pt, .. } => InputEvent::PointerMoved { x: x_pt, y: y_pt },
            MouseEvent::Button {
                button,
                state,
                x_pt,
                y_pt,
                ..
            } => InputEvent::PointerButton {
                x: x_pt,
                y: y_pt,
                button: to_pointer_button(button),
                pressed: matches!(state, KeyState::Pressed),
                modifiers: to_modifiers(self.modifiers),
            },
            MouseEvent::Wheel { dx, dy, lines } => InputEvent::Wheel {
                dx,
                dy,
                lines,
                modifiers: to_modifiers(self.modifiers),
            },
            // 进入客户区当作一次移动：上位需要知道指针现在在哪。
            MouseEvent::Entered { x_pt, y_pt, .. } => InputEvent::PointerMoved { x: x_pt, y: y_pt },
            MouseEvent::Left { .. } => InputEvent::PointerGone,
        })
    }
}

fn key_to_input(key: &KeyEvent) -> InputEvent {
    InputEvent::Key {
        key: to_key(key.key, key.physical),
        pressed: matches!(key.state, KeyState::Pressed),
        repeat: key.repeat,
        modifiers: to_modifiers(key.modifiers),
    }
}

fn to_modifiers(m: PlatformModifiers) -> Modifiers {
    Modifiers {
        shift: m.contains(PlatformModifiers::SHIFT),
        ctrl: m.contains(PlatformModifiers::CTRL),
        alt: m.contains(PlatformModifiers::ALT),
        super_key: m.contains(PlatformModifiers::SUPER),
    }
}

fn to_pointer_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Extra1,
        // 五键以上的侧键没有独立语义，统一当第二侧键。
        MouseButton::Forward | MouseButton::Other(_) => PointerButton::Extra2,
    }
}

/// 平台逻辑键 → 桥上的键。
///
/// 认不出的键不丢：用物理位置编号塞进 `Unknown`，保证不同键不会混成同一个「未知」，
/// 日志里也能定位到是哪个位置的键。
fn to_key(key: PlatformKey, physical: PhysicalKey) -> Key {
    let named = match key {
        PlatformKey::Escape => Some(NamedKey::Escape),
        PlatformKey::Enter | PlatformKey::NumpadEnter => Some(NamedKey::Enter),
        PlatformKey::Tab => Some(NamedKey::Tab),
        PlatformKey::Backspace => Some(NamedKey::Backspace),
        PlatformKey::Delete => Some(NamedKey::Delete),
        PlatformKey::Space => Some(NamedKey::Space),
        PlatformKey::ArrowLeft => Some(NamedKey::Left),
        PlatformKey::ArrowRight => Some(NamedKey::Right),
        PlatformKey::ArrowUp => Some(NamedKey::Up),
        PlatformKey::ArrowDown => Some(NamedKey::Down),
        PlatformKey::Home => Some(NamedKey::Home),
        PlatformKey::End => Some(NamedKey::End),
        PlatformKey::PageUp => Some(NamedKey::PageUp),
        PlatformKey::PageDown => Some(NamedKey::PageDown),
        PlatformKey::Insert => Some(NamedKey::Insert),
        PlatformKey::F1 => Some(NamedKey::F(1)),
        PlatformKey::F2 => Some(NamedKey::F(2)),
        PlatformKey::F3 => Some(NamedKey::F(3)),
        PlatformKey::F4 => Some(NamedKey::F(4)),
        PlatformKey::F5 => Some(NamedKey::F(5)),
        PlatformKey::F6 => Some(NamedKey::F(6)),
        PlatformKey::F7 => Some(NamedKey::F(7)),
        PlatformKey::F8 => Some(NamedKey::F(8)),
        PlatformKey::F9 => Some(NamedKey::F(9)),
        PlatformKey::F10 => Some(NamedKey::F(10)),
        PlatformKey::F11 => Some(NamedKey::F(11)),
        PlatformKey::F12 => Some(NamedKey::F(12)),
        _ => None,
    };
    if let Some(named) = named {
        return Key::Named(named);
    }
    match key.as_char() {
        Some(c) => Key::Char(c),
        None => Key::Unknown(physical.index() as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_platform::event::{TextEvent, TouchEvent, TouchPhase};
    use geom23_platform::window::Extent2D;

    /// 测试里按「已折好的 pt」构造：`runner` 那把尺子在事件层测，不在 ui 里。
    fn mouse_move(x: f32, y: f32) -> Event {
        Event::Mouse(MouseEvent::moved(x, y, 0.0, 0.0).scaled_by(1.0))
    }

    fn key_event(key: PlatformKey, physical: PhysicalKey, mods: PlatformModifiers) -> Event {
        Event::Key(KeyEvent::new(key, physical, KeyState::Pressed, mods))
    }

    fn only_event(input: &FrameInput) -> &InputEvent {
        assert_eq!(input.events.len(), 1, "期望正好一条事件");
        &input.events[0]
    }

    #[test]
    fn pointer_coordinates_arrive_as_pt_and_pass_through() {
        // 单位换算不再发生在 ui：`engine::runner` 已把 `x_px/y_px` 折成 `x_pt/y_pt`。
        // 这里只验证「收进来的 pt 原样传出去」+「客户区尺寸仍按 scale 折」。
        let mut acc = InputAccumulator::new(2.0);
        acc.push(&Event::Resized(Extent2D::new(200, 100)));
        let moved = MouseEvent::moved(10.0, 20.0, 0.0, 0.0).scaled_by(2.0);
        acc.push(&Event::Mouse(moved));
        let input = acc.finish_at(0.0);
        assert_eq!(input.screen_size, [100.0, 50.0]);
        assert_eq!(input.pixels_per_point, 2.0);
        match only_event(&input) {
            InputEvent::PointerMoved { x, y } => {
                assert_eq!((*x, *y), (5.0, 10.0));
            }
            other => panic!("应为移动事件，实际 {other:?}"),
        }
    }

    #[test]
    fn scale_change_applies_to_size_regardless_of_order() {
        let mut acc = InputAccumulator::new(2.0);
        acc.push(&Event::Resized(Extent2D::new(200, 100)));
        acc.push(&Event::ScaleFactorChanged(1.0));
        assert_eq!(acc.finish_at(0.0).screen_size, [200.0, 100.0]);

        let mut acc = InputAccumulator::new(2.0);
        acc.push(&Event::ScaleFactorChanged(1.0));
        acc.push(&Event::Resized(Extent2D::new(200, 100)));
        assert_eq!(acc.finish_at(0.0).screen_size, [200.0, 100.0]);
    }

    #[test]
    fn invalid_scale_falls_back_to_one() {
        let acc = InputAccumulator::new(f32::NAN);
        assert_eq!(acc.scale(), 1.0);
    }

    #[test]
    fn wheel_keeps_line_unit_and_modifiers() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&Event::Key(KeyEvent::new(
            PlatformKey::Control,
            PhysicalKey::ControlLeft,
            KeyState::Pressed,
            PlatformModifiers::CTRL,
        )));
        acc.push(&Event::Mouse(MouseEvent::Wheel {
            dx: 0.0,
            dy: 120.0,
            lines: true,
        }));
        let input = acc.finish_at(0.0);
        match &input.events[1] {
            InputEvent::Wheel {
                dy,
                lines,
                modifiers,
                ..
            } => {
                assert_eq!(*dy, 120.0);
                assert!(*lines, "单位是行就必须保持是行");
                assert!(modifiers.ctrl, "滚轮要带当前修饰键");
            }
            other => panic!("应为滚轮事件，实际 {other:?}"),
        }
    }

    #[test]
    fn pointer_buttons_map_to_primary_secondary_and_extra() {
        let mut acc = InputAccumulator::new(1.0);
        for button in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
            MouseButton::Other(0x40),
        ] {
            acc.push(&Event::Mouse(MouseEvent::button(
                button,
                KeyState::Pressed,
                1.0,
                2.0,
                1,
            )));
        }
        let input = acc.finish_at(0.0);
        let buttons: Vec<_> = input
            .events
            .iter()
            .filter_map(|e| match e {
                InputEvent::PointerButton {
                    button, pressed, ..
                } => {
                    assert!(pressed);
                    Some(*button)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            buttons,
            vec![
                PointerButton::Primary,
                PointerButton::Secondary,
                PointerButton::Middle,
                PointerButton::Extra1,
                PointerButton::Extra2,
                PointerButton::Extra2,
            ]
        );
    }

    #[test]
    fn entered_is_a_move_and_left_is_pointer_gone() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&Event::Mouse(MouseEvent::entered(3.0, 4.0)));
        acc.push(&Event::Mouse(MouseEvent::left(5.0, 6.0)));
        let input = acc.finish_at(0.0);
        assert!(matches!(
            input.events[0],
            InputEvent::PointerMoved { x: 3.0, y: 4.0 }
        ));
        assert!(matches!(input.events[1], InputEvent::PointerGone));
    }

    #[test]
    fn all_moves_are_kept_in_order() {
        // 合并移动事件会让画笔轨迹变成折线，这条钉住「不合并」。
        let mut acc = InputAccumulator::new(1.0);
        for i in 0..8 {
            acc.push(&mouse_move(i as f32, 0.0));
        }
        let input = acc.finish_at(0.0);
        assert_eq!(input.events.len(), 8);
        for (i, ev) in input.events.iter().enumerate() {
            match ev {
                InputEvent::PointerMoved { x, .. } => assert_eq!(*x, i as f32),
                other => panic!("应为移动事件，实际 {other:?}"),
            }
        }
    }

    #[test]
    fn focus_loss_drops_keyboard_and_mouse() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&key_event(
            PlatformKey::KeyA,
            PhysicalKey::KeyA,
            PlatformModifiers::empty(),
        ));
        acc.push(&Event::Focused(false));
        // 焦点丢失之后再来事件，一条都不收。
        acc.push(&key_event(
            PlatformKey::KeyB,
            PhysicalKey::KeyB,
            PlatformModifiers::empty(),
        ));
        acc.push(&mouse_move(1.0, 1.0));
        let input = acc.finish_at(0.0);
        assert!(input.events.is_empty(), "焦点丢失后必须清空键鼠事件");
        assert!(!input.focused);
    }

    #[test]
    fn text_passes_through_but_empty_text_does_not() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&Event::Text(TextEvent::new("中文")));
        acc.push(&Event::Text(TextEvent::new("")));
        let input = acc.finish_at(0.0);
        match only_event(&input) {
            InputEvent::Text(text) => assert_eq!(text, "中文"),
            other => panic!("应为文本事件，实际 {other:?}"),
        }
    }

    #[test]
    fn key_mapping_covers_named_letters_and_unknowns() {
        let mut acc = InputAccumulator::new(1.0);
        let samples = [
            (PlatformKey::KeyA, PhysicalKey::KeyA),
            (PlatformKey::Escape, PhysicalKey::Escape),
            (PlatformKey::F5, PhysicalKey::F5),
            (PlatformKey::NumpadEnter, PhysicalKey::NumpadEnter),
            (PlatformKey::Digit3, PhysicalKey::Digit3),
            // 没有独立语义的键：用物理位置编号进 Unknown，而不是丢掉。
            (PlatformKey::Semicolon, PhysicalKey::Semicolon),
            (PlatformKey::F13, PhysicalKey::F13),
        ];
        for (key, physical) in samples {
            acc.push(&key_event(key, physical, PlatformModifiers::empty()));
        }
        let input = acc.finish_at(0.0);
        let keys: Vec<Key> = input
            .events
            .iter()
            .filter_map(|e| match e {
                InputEvent::Key { key, .. } => Some(*key),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            vec![
                Key::Char('a'),
                Key::Named(NamedKey::Escape),
                Key::Named(NamedKey::F(5)),
                Key::Named(NamedKey::Enter),
                Key::Char('3'),
                Key::Unknown(PhysicalKey::Semicolon.index() as u32),
                Key::Unknown(PhysicalKey::F13.index() as u32),
            ]
        );
    }

    #[test]
    fn input_seq_advances_only_when_something_changed() {
        let mut acc = InputAccumulator::new(1.0);
        let first = acc.finish_at(0.0);
        assert_eq!(first.events.len(), 0);
        // 什么都没发生：序号不动，`frame::diff` 才能判成 Skip。
        assert_eq!(acc.input_seq(), 0);

        acc.push(&mouse_move(1.0, 1.0));
        acc.finish_at(0.1);
        assert_eq!(acc.input_seq(), 1);

        // 只有尺寸变化也算「有新输入」。
        acc.push(&Event::Resized(Extent2D::new(10, 10)));
        acc.finish_at(0.2);
        assert_eq!(acc.input_seq(), 2);

        acc.finish_at(0.3);
        assert_eq!(acc.input_seq(), 2, "没有变化就不推进");
    }

    #[test]
    fn overflow_drops_oldest_and_counts() {
        let mut acc = InputAccumulator::new(1.0);
        for i in 0..(MAX_EVENTS + 5) {
            acc.push(&mouse_move(i as f32, 0.0));
        }
        assert_eq!(acc.pending(), MAX_EVENTS);
        assert_eq!(acc.dropped(), 5);
        let input = acc.finish_at(0.0);
        // 留下的必须是最新的那些，第一条是第 5 个事件。
        match input.events.first() {
            Some(InputEvent::PointerMoved { x, .. }) => assert_eq!(*x, 5.0),
            other => panic!("应为移动事件，实际 {other:?}"),
        }
        match input.events.last() {
            Some(InputEvent::PointerMoved { x, .. }) => assert_eq!(*x, (MAX_EVENTS + 4) as f32),
            other => panic!("应为移动事件，实际 {other:?}"),
        }
    }

    #[test]
    fn touches_and_file_drops_do_not_enter_the_bridge() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&Event::Touch(TouchEvent {
            id: 1,
            phase: TouchPhase::Started,
            x: 1.0,
            y: 1.0,
        }));
        acc.push(&Event::FileDrop {
            paths: vec!["a.svg".into()],
            x: 1.0,
            y: 1.0,
        });
        assert_eq!(acc.finish_at(0.0).events.len(), 0);
    }

    #[test]
    fn capture_lost_becomes_a_cancel() {
        // 捕获被抢走必须变成「作废按住」，否则滑块会粘住。
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&Event::PointerCaptureLost);
        let input = acc.finish_at(0.0);
        assert!(matches!(only_event(&input), InputEvent::PointerCancel));
    }

    #[test]
    fn reset_clears_pending_events_and_state() {
        let mut acc = InputAccumulator::new(1.0);
        acc.push(&mouse_move(1.0, 1.0));
        acc.reset();
        assert_eq!(acc.pending(), 0);
        assert_eq!(acc.input_seq(), 0);
    }
}
