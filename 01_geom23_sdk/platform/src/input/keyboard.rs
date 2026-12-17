// USD 符合性待核：未过契约 §21 三闸
//! 是什么：键盘状态查询。
//! 参数和返回：is_down(PhysicalKey)、was_pressed、was_released；状态由 InputState 统一维护。
//! 一般用法：用 was_pressed 做「按一次触发一次」，不要用 is_down 判断点击。
//! 用在案例：3D 案例 的 Esc 退出

use crate::event::Modifiers;
use crate::event::key::{KeyEvent, KeyState, PhysicalKey};

use super::BitSet;

/// 键盘状态表。
#[derive(Clone, Copy, Debug)]
pub struct KeyboardState {
    down: BitSet<4>,
    pressed: BitSet<4>,
    released: BitSet<4>,
    held: Modifiers,
    locks: Modifiers,
}

impl KeyboardState {
    pub const fn new() -> Self {
        Self {
            down: BitSet::new(),
            pressed: BitSet::new(),
            released: BitSet::new(),
            held: Modifiers::empty(),
            locks: Modifiers::empty(),
        }
    }

    /// 现在按着吗。
    pub fn is_down(&self, key: PhysicalKey) -> bool {
        self.down.get(key.index())
    }

    /// 本帧刚按下吗（边沿）。
    pub fn was_pressed(&self, key: PhysicalKey) -> bool {
        self.pressed.get(key.index())
    }

    /// 本帧刚松开吗（边沿）。
    pub fn was_released(&self, key: PhysicalKey) -> bool {
        self.released.get(key.index())
    }

    /// 当前修饰键状态（按住类 + 锁定类）。
    pub fn modifiers(&self) -> Modifiers {
        self.held | self.locks
    }

    /// 有任何键按着吗。用于空闲检测，不含鼠标。
    pub fn any_down(&self) -> bool {
        self.down.any()
    }

    /// 喂一个键盘事件。
    pub fn on_event(&mut self, ev: &KeyEvent) {
        let index = ev.physical.index();
        match ev.state {
            KeyState::Pressed => {
                // 重复事件（repeat）不置边沿：否则长按会一直触发「按一次」逻辑。
                if !self.down.get(index) {
                    self.pressed.set(index);
                }
                self.down.set(index);
            }
            KeyState::Released => {
                if self.down.get(index) {
                    self.released.set(index);
                }
                self.down.clear_bit(index);
            }
        }

        // 按住类修饰键：不采信事件里的过期值，按「这一侧或另一侧是否还按着」重算。
        // 只按当前这个键算会出错：左右 Shift 同时按着时松开一只，SHIFT 仍然成立。
        if ev.physical.modifier_flag().is_some() {
            self.recompute_held();
        }

        // 锁定类：系统才是权威（CapsLock 的按下事件带的是切换前的状态）。
        self.locks = ev.modifiers & (Modifiers::CAPS | Modifiers::NUM);
    }

    /// 结束这一帧：清掉两个边沿位集，`down` 与修饰键保持不变。
    pub fn end_frame(&mut self) {
        self.pressed.clear_all();
        self.released.clear_all();
    }

    /// 焦点丢失：清空全部状态。系统不会重发按住的键，只能全清。
    pub fn clear(&mut self) {
        self.down.clear_all();
        self.pressed.clear_all();
        self.released.clear_all();
        self.held = Modifiers::empty();
        self.locks = Modifiers::empty();
    }

    /// 四个按住类修饰键，左右各一个物理位置，任一按着即成立。
    const MODIFIER_PAIRS: [(PhysicalKey, PhysicalKey, Modifiers); 4] = [
        (
            PhysicalKey::ShiftLeft,
            PhysicalKey::ShiftRight,
            Modifiers::SHIFT,
        ),
        (
            PhysicalKey::ControlLeft,
            PhysicalKey::ControlRight,
            Modifiers::CTRL,
        ),
        (PhysicalKey::AltLeft, PhysicalKey::AltRight, Modifiers::ALT),
        (
            PhysicalKey::SuperLeft,
            PhysicalKey::SuperRight,
            Modifiers::SUPER,
        ),
    ];

    fn recompute_held(&mut self) {
        let mut held = Modifiers::empty();
        for (left, right, flag) in Self::MODIFIER_PAIRS {
            if self.down.get(left.index()) || self.down.get(right.index()) {
                held = held.insert(flag);
            }
        }
        self.held = held;
    }
}

impl Default for KeyboardState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::key::{Key, KeyLocation};

    fn event(physical: PhysicalKey, state: KeyState) -> KeyEvent {
        KeyEvent::new(Key::KeyA, physical, state, Modifiers::empty())
    }

    fn repeat(physical: PhysicalKey) -> KeyEvent {
        let mut ev = event(physical, KeyState::Pressed);
        ev.repeat = true;
        ev
    }

    #[test]
    fn repeat_does_not_raise_the_edge_again() {
        let mut kb = KeyboardState::new();
        kb.on_event(&event(PhysicalKey::KeyW, KeyState::Pressed));
        assert!(kb.was_pressed(PhysicalKey::KeyW));

        kb.end_frame();
        kb.on_event(&repeat(PhysicalKey::KeyW));

        assert!(kb.is_down(PhysicalKey::KeyW));
        assert!(
            !kb.was_pressed(PhysicalKey::KeyW),
            "长按重复不能再次触发边沿"
        );
    }

    #[test]
    fn releasing_a_key_that_is_not_down_is_ignored_for_edges() {
        let mut kb = KeyboardState::new();
        kb.on_event(&event(PhysicalKey::KeyQ, KeyState::Released));
        assert!(!kb.was_released(PhysicalKey::KeyQ));
        assert!(!kb.is_down(PhysicalKey::KeyQ));
    }

    #[test]
    fn modifiers_follow_key_state_and_survive_the_other_side() {
        let mut kb = KeyboardState::new();
        kb.on_event(&event(PhysicalKey::ShiftLeft, KeyState::Pressed));
        kb.on_event(&event(PhysicalKey::ShiftRight, KeyState::Pressed));
        assert!(kb.modifiers().contains(Modifiers::SHIFT));

        // 松开一只手，另一只手还按着：SHIFT 仍成立。
        kb.on_event(&event(PhysicalKey::ShiftLeft, KeyState::Released));
        assert!(kb.modifiers().contains(Modifiers::SHIFT));

        kb.on_event(&event(PhysicalKey::ShiftRight, KeyState::Released));
        assert!(!kb.modifiers().contains(Modifiers::SHIFT));
    }

    #[test]
    fn stale_modifier_bits_from_the_system_are_not_trusted() {
        let mut kb = KeyboardState::new();
        // 系统说按着 CTRL，但我们没见过 CTRL 按下——以自己算的为准。
        let mut ev = event(PhysicalKey::KeyC, KeyState::Pressed);
        ev.modifiers = Modifiers::CTRL;
        kb.on_event(&ev);
        assert!(!kb.modifiers().contains(Modifiers::CTRL));
    }

    #[test]
    fn lock_keys_come_from_the_system() {
        let mut kb = KeyboardState::new();
        let mut ev = event(PhysicalKey::CapsLock, KeyState::Pressed);
        ev.location = KeyLocation::Standard;
        ev.modifiers = Modifiers::CAPS;
        kb.on_event(&ev);
        assert!(kb.modifiers().contains(Modifiers::CAPS));
        // 锁定键不是「按住」，不能出现在 held 位上影响快捷键匹配。
        assert!(!kb.modifiers().held().contains(Modifiers::CAPS));
    }

    #[test]
    fn clear_wipes_everything() {
        let mut kb = KeyboardState::new();
        kb.on_event(&event(PhysicalKey::KeyW, KeyState::Pressed));
        kb.on_event(&event(PhysicalKey::ShiftLeft, KeyState::Pressed));
        kb.clear();

        assert!(!kb.any_down());
        assert!(!kb.was_pressed(PhysicalKey::KeyW));
        assert!(kb.modifiers().is_empty());
    }
}
