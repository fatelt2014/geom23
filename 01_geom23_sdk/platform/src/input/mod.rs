// USD 符合性待核：未过契约 §21 三闸
//! 是什么：输入状态机：把事件流压成「当前按下 / 本帧按下 / 本帧抬起」。
//! 参数和返回：InputState::new()；on_event(&Event)（每个事件都要喂）；end_frame()（帧末清边沿）。
//! 一般用法：每帧开头处理交互，帧末必须调 end_frame，否则边沿状态会残留。
//! 用在案例：3D 案例 的按键与鼠标交互

pub mod keyboard;
pub mod mouse;

pub use keyboard::KeyboardState;
pub use mouse::MouseState;

use crate::event::Event;

/// 定长位集。
///
/// 按键表用位集而不是 `HashSet`：查询是一次移位 + 一次与运算，而 `HashSet` 的
/// 哈希计算在 1000Hz 轮询下会成为热点。键盘 256 位（`BitSet<4>`）、鼠标 6 位（`BitSet<1>`）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BitSet<const WORDS: usize> {
    words: [u64; WORDS],
}

impl<const WORDS: usize> BitSet<WORDS> {
    pub(crate) const fn new() -> Self {
        Self { words: [0; WORDS] }
    }

    /// 越界一律返回 `false` / 空操作：位集大小是内部的，调用方不应因此 panic。
    pub(crate) fn get(&self, index: u8) -> bool {
        let (word, bit) = Self::split(index);
        word < WORDS && self.words[word] & (1u64 << bit) != 0
    }

    pub(crate) fn set(&mut self, index: u8) {
        let (word, bit) = Self::split(index);
        if word < WORDS {
            self.words[word] |= 1u64 << bit;
        }
    }

    pub(crate) fn clear_bit(&mut self, index: u8) {
        let (word, bit) = Self::split(index);
        if word < WORDS {
            self.words[word] &= !(1u64 << bit);
        }
    }

    pub(crate) fn clear_all(&mut self) {
        self.words = [0; WORDS];
    }

    pub(crate) fn any(&self) -> bool {
        self.words.iter().any(|w| *w != 0)
    }

    fn split(index: u8) -> (usize, u32) {
        ((index as usize) / 64, (index as u32) % 64)
    }
}

/// 输入状态的唯一入口。
#[derive(Clone, Debug)]
pub struct InputState {
    key: KeyboardState,
    mouse: MouseState,
    frames: u64,
}

impl InputState {
    /// 用默认拖拽阈值构造（4 像素，等于 `SM_CXDRAG` 的出厂值）。
    ///
    /// 平台后端拿到系统真实阈值后应改用 [`InputState::with_drag_threshold`]。
    pub fn new() -> Self {
        Self::with_drag_threshold(mouse::DEFAULT_DRAG_THRESHOLD)
    }

    /// `threshold` 是「按下后移动多少物理像素才算拖拽」，来自系统设置。
    pub fn with_drag_threshold(threshold: (f32, f32)) -> Self {
        Self {
            key: KeyboardState::new(),
            mouse: MouseState::new(threshold),
            frames: 0,
        }
    }

    /// 喂一个事件。**必须按系统顺序、每个都喂**，不要在调用前过滤。
    pub fn on_event(&mut self, event: &Event) {
        match event {
            Event::Key(ev) => self.key.on_event(ev),
            Event::Mouse(ev) => self.mouse.on_event(ev),
            Event::Focused(false) => self.on_focus_lost(),
            Event::PointerCaptureLost => self.mouse.on_capture_lost(),
            // 文本已由系统处理完，不参与按键状态（IME 提交的字与按键不是一一对应）。
            Event::Text(_) => {}
            // 其余事件不改变输入状态。
            Event::Close
            | Event::Focused(true)
            | Event::Resized(_)
            | Event::ScaleFactorChanged(_)
            | Event::Touch(_)
            | Event::RedrawRequested
            | Event::FileDrop { .. } => {}
        }
    }

    /// 结束这一帧：只清「本帧边沿」与帧内累积量。
    ///
    /// 必须在所有读取之后调用。
    pub fn end_frame(&mut self) {
        self.key.end_frame();
        self.mouse.end_frame();
        self.frames += 1;
    }

    /// 已经结束的帧数，从 0 开始。
    pub fn frame(&self) -> u64 {
        self.frames
    }

    pub fn key(&self) -> &KeyboardState {
        &self.key
    }

    pub fn mouse(&self) -> &MouseState {
        &self.mouse
    }

    /// 焦点丢失：清空所有按下状态。
    ///
    /// 由 `Event::Focused(false)` 自动触发，也可在「指针捕获被抢走」时手动调。
    pub fn on_focus_lost(&mut self) {
        self.key.clear();
        self.mouse.clear();
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::key::{Key, PhysicalKey};
    use crate::event::{KeyEvent, KeyState, Modifiers};

    fn press(physical: PhysicalKey) -> Event {
        Event::Key(KeyEvent::new(
            Key::KeyA,
            physical,
            KeyState::Pressed,
            Modifiers::empty(),
        ))
    }

    fn release(physical: PhysicalKey) -> Event {
        Event::Key(KeyEvent::new(
            Key::KeyA,
            physical,
            KeyState::Released,
            Modifiers::empty(),
        ))
    }

    #[test]
    fn edge_is_true_only_in_the_frame_it_happened() {
        let mut state = InputState::new();
        state.on_event(&press(PhysicalKey::KeyW));

        assert!(state.key().is_down(PhysicalKey::KeyW));
        assert!(state.key().was_pressed(PhysicalKey::KeyW));

        state.end_frame();

        // 下一帧：仍然按着，但边沿必须已经清掉。
        assert!(state.key().is_down(PhysicalKey::KeyW));
        assert!(!state.key().was_pressed(PhysicalKey::KeyW));
        assert_eq!(state.frame(), 1);
    }

    #[test]
    fn press_and_release_in_one_frame_are_both_visible() {
        let mut state = InputState::new();
        state.on_event(&press(PhysicalKey::KeyA));
        state.on_event(&release(PhysicalKey::KeyA));

        assert!(state.key().was_pressed(PhysicalKey::KeyA));
        assert!(state.key().was_released(PhysicalKey::KeyA));
        assert!(!state.key().is_down(PhysicalKey::KeyA));
    }

    #[test]
    fn focus_lost_clears_held_keys() {
        let mut state = InputState::new();
        state.on_event(&press(PhysicalKey::KeyW));
        state.on_event(&Event::Focused(false));

        assert!(!state.key().is_down(PhysicalKey::KeyW));
        assert!(!state.key().any_down());
    }
}
