// USD 符合性待核：未过契约 §21 三闸
//! 是什么：键盘事件与键位枚举。
//! 参数和返回：KeyEvent { key, physical, state, repeat }；PhysicalKey 按位置命名，Key 按语义命名。
//! 一般用法：文本输入用 Key 或 TextEvent，快捷键用 PhysicalKey，避免换键盘布局失效。
//! 用在案例：3D 案例、3D 案例 的快捷键

use super::Modifiers;

/// 按键的按下 / 抬起。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeyState {
    Pressed,
    Released,
}

/// 键在键盘上的位置分类。
///
/// 只用于区分左右修饰键与数字小键盘——**不要用它判断「这个键是干什么的」**，
/// 那是 `Key` 的职责。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum KeyLocation {
    #[default]
    Standard,
    Left,
    Right,
    Numpad,
}

/// 物理键位置。
///
/// 命名沿用美式 QWERTY 的键帽文字（与业界惯例一致），语义是**位置**：
/// 法语键盘上 `PhysicalKey::KeyQ` 打出来的是 `A`。
///
/// 变体顺序即 `input::KeyboardState` 位集下标，**只能在末尾追加**。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum PhysicalKey {
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,

    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,

    Backquote,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    /// ISO 102 键（回车左边的 `\`）。
    IntlBackslash,
    /// 日式键盘的 `ろ` 键。
    IntlRo,
    /// 日式键盘的 `¥` 键。
    IntlYen,

    Escape,
    Tab,
    CapsLock,
    Space,
    Enter,
    Backspace,

    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,

    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,

    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    SuperLeft,
    SuperRight,

    PrintScreen,
    ScrollLock,
    Pause,
    ContextMenu,
    NumLock,

    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,

    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadDecimal,
    NumpadEnter,
    NumpadEqual,

    MediaPlayPause,
    MediaStop,
    MediaTrackNext,
    MediaTrackPrevious,
    VolumeUp,
    VolumeDown,
    VolumeMute,

    /// 平台给了扫描码但我们没有对应位置（宏键盘、未知布局）。
    ///
    /// 只在事件里出现一次，**不进入状态表的后半段**：它的下标是最后一个，
    /// 多个未知键会共用这一位。需要逐键区分时用 `Key::Unknown`。
    Unidentified,
}

impl PhysicalKey {
    /// 位集下标，范围 `0..COUNT`。
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// 变体总数，等于 `Unidentified` 的下标 + 1。
    pub const COUNT: u8 = PhysicalKey::Unidentified as u8 + 1;

    /// 这个位置是不是修饰键；是则返回它在 [`Modifiers`] 里的那一位。
    pub const fn modifier_flag(self) -> Option<Modifiers> {
        match self {
            PhysicalKey::ShiftLeft | PhysicalKey::ShiftRight => Some(Modifiers::SHIFT),
            PhysicalKey::ControlLeft | PhysicalKey::ControlRight => Some(Modifiers::CTRL),
            PhysicalKey::AltLeft | PhysicalKey::AltRight => Some(Modifiers::ALT),
            PhysicalKey::SuperLeft | PhysicalKey::SuperRight => Some(Modifiers::SUPER),
            _ => None,
        }
    }

    /// 是否属于数字小键盘（`location` 为 `Numpad` 的那一批）。
    pub const fn is_numpad(self) -> bool {
        matches!(
            self,
            PhysicalKey::Numpad0
                | PhysicalKey::Numpad1
                | PhysicalKey::Numpad2
                | PhysicalKey::Numpad3
                | PhysicalKey::Numpad4
                | PhysicalKey::Numpad5
                | PhysicalKey::Numpad6
                | PhysicalKey::Numpad7
                | PhysicalKey::Numpad8
                | PhysicalKey::Numpad9
                | PhysicalKey::NumpadAdd
                | PhysicalKey::NumpadSubtract
                | PhysicalKey::NumpadMultiply
                | PhysicalKey::NumpadDivide
                | PhysicalKey::NumpadDecimal
                | PhysicalKey::NumpadEnter
                | PhysicalKey::NumpadEqual
        )
    }
}

/// 逻辑键：这个键在**当前布局**下代表什么。
///
/// 左右修饰键合并（要看左右用 `KeyLocation`），未知键走 `Unknown`。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,

    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,

    Backquote,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    IntlBackslash,
    IntlRo,
    IntlYen,

    Escape,
    Tab,
    CapsLock,
    Space,
    Enter,
    Backspace,

    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,

    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,

    /// 左右合并。
    Shift,
    Control,
    Alt,
    Super,

    PrintScreen,
    ScrollLock,
    Pause,
    ContextMenu,
    NumLock,

    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,

    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadDecimal,
    NumpadEnter,
    NumpadEqual,

    MediaPlayPause,
    MediaStop,
    MediaTrackNext,
    MediaTrackPrevious,
    VolumeUp,
    VolumeDown,
    VolumeMute,

    /// 未识别的键，保留平台原始码，便于日志定位。
    Unknown(u32),
}

impl Key {
    /// 是不是修饰键（左右合并后的那四个）。
    pub const fn is_modifier(self) -> bool {
        matches!(self, Key::Shift | Key::Control | Key::Alt | Key::Super)
    }

    /// 字母 / 数字键对应的字符，其余返回 `None`。
    ///
    /// 只做「键帽字符」，**不含 Shift 效果**：拿真实字符请用 [`TextEvent`]。
    pub const fn as_char(self) -> Option<char> {
        match self {
            Key::KeyA => Some('a'),
            Key::KeyB => Some('b'),
            Key::KeyC => Some('c'),
            Key::KeyD => Some('d'),
            Key::KeyE => Some('e'),
            Key::KeyF => Some('f'),
            Key::KeyG => Some('g'),
            Key::KeyH => Some('h'),
            Key::KeyI => Some('i'),
            Key::KeyJ => Some('j'),
            Key::KeyK => Some('k'),
            Key::KeyL => Some('l'),
            Key::KeyM => Some('m'),
            Key::KeyN => Some('n'),
            Key::KeyO => Some('o'),
            Key::KeyP => Some('p'),
            Key::KeyQ => Some('q'),
            Key::KeyR => Some('r'),
            Key::KeyS => Some('s'),
            Key::KeyT => Some('t'),
            Key::KeyU => Some('u'),
            Key::KeyV => Some('v'),
            Key::KeyW => Some('w'),
            Key::KeyX => Some('x'),
            Key::KeyY => Some('y'),
            Key::KeyZ => Some('z'),
            Key::Digit0 => Some('0'),
            Key::Digit1 => Some('1'),
            Key::Digit2 => Some('2'),
            Key::Digit3 => Some('3'),
            Key::Digit4 => Some('4'),
            Key::Digit5 => Some('5'),
            Key::Digit6 => Some('6'),
            Key::Digit7 => Some('7'),
            Key::Digit8 => Some('8'),
            Key::Digit9 => Some('9'),
            Key::Space => Some(' '),
            _ => None,
        }
    }

    /// 物理位置 → 逻辑键（**US QWERTY 兜底**）。
    ///
    /// `Key` 是「当前布局下这个位置代表什么」，正常由平台事件给出；一旦输入法把虚拟键改写成
    /// 包通道（Windows 上是 `Key::Unknown(229)`），只有扫描码派生的 [`PhysicalKey`] 还可靠。
    /// 这时用它换回 US QWERTY 位置上的那个键——中文环境下 `N` / `L` / `DEL` 才不会全哑。
    ///
    /// - 只做「位置 → 键名」查表，**不看修饰键状态**（Shift + `1` 仍是 `Digit1`）。
    /// - 左右修饰键合并成 [`Key::Shift`] / [`Key::Control`] / [`Key::Alt`] / [`Key::Super`]，
    ///   要区分左右请用 [`KeyLocation`]。
    /// - 非 US 布局上的字符键返回 US QWERTY 的键名：这是**兜底**，不是布局翻译；
    ///   要真实字符应从 [`TextEvent`] 取。
    /// - 没有任何逻辑键对应的位置（[`PhysicalKey::Unidentified`]）返回 `None`，不 panic。
    pub fn from_physical(physical: PhysicalKey) -> Option<Key> {
        Some(match physical {
            PhysicalKey::KeyA => Key::KeyA,
            PhysicalKey::KeyB => Key::KeyB,
            PhysicalKey::KeyC => Key::KeyC,
            PhysicalKey::KeyD => Key::KeyD,
            PhysicalKey::KeyE => Key::KeyE,
            PhysicalKey::KeyF => Key::KeyF,
            PhysicalKey::KeyG => Key::KeyG,
            PhysicalKey::KeyH => Key::KeyH,
            PhysicalKey::KeyI => Key::KeyI,
            PhysicalKey::KeyJ => Key::KeyJ,
            PhysicalKey::KeyK => Key::KeyK,
            PhysicalKey::KeyL => Key::KeyL,
            PhysicalKey::KeyM => Key::KeyM,
            PhysicalKey::KeyN => Key::KeyN,
            PhysicalKey::KeyO => Key::KeyO,
            PhysicalKey::KeyP => Key::KeyP,
            PhysicalKey::KeyQ => Key::KeyQ,
            PhysicalKey::KeyR => Key::KeyR,
            PhysicalKey::KeyS => Key::KeyS,
            PhysicalKey::KeyT => Key::KeyT,
            PhysicalKey::KeyU => Key::KeyU,
            PhysicalKey::KeyV => Key::KeyV,
            PhysicalKey::KeyW => Key::KeyW,
            PhysicalKey::KeyX => Key::KeyX,
            PhysicalKey::KeyY => Key::KeyY,
            PhysicalKey::KeyZ => Key::KeyZ,

            PhysicalKey::Digit0 => Key::Digit0,
            PhysicalKey::Digit1 => Key::Digit1,
            PhysicalKey::Digit2 => Key::Digit2,
            PhysicalKey::Digit3 => Key::Digit3,
            PhysicalKey::Digit4 => Key::Digit4,
            PhysicalKey::Digit5 => Key::Digit5,
            PhysicalKey::Digit6 => Key::Digit6,
            PhysicalKey::Digit7 => Key::Digit7,
            PhysicalKey::Digit8 => Key::Digit8,
            PhysicalKey::Digit9 => Key::Digit9,

            PhysicalKey::Backquote => Key::Backquote,
            PhysicalKey::Minus => Key::Minus,
            PhysicalKey::Equal => Key::Equal,
            PhysicalKey::BracketLeft => Key::BracketLeft,
            PhysicalKey::BracketRight => Key::BracketRight,
            PhysicalKey::Backslash => Key::Backslash,
            PhysicalKey::Semicolon => Key::Semicolon,
            PhysicalKey::Quote => Key::Quote,
            PhysicalKey::Comma => Key::Comma,
            PhysicalKey::Period => Key::Period,
            PhysicalKey::Slash => Key::Slash,
            PhysicalKey::IntlBackslash => Key::IntlBackslash,
            PhysicalKey::IntlRo => Key::IntlRo,
            PhysicalKey::IntlYen => Key::IntlYen,

            PhysicalKey::Escape => Key::Escape,
            PhysicalKey::Tab => Key::Tab,
            PhysicalKey::CapsLock => Key::CapsLock,
            PhysicalKey::Space => Key::Space,
            PhysicalKey::Enter => Key::Enter,
            PhysicalKey::Backspace => Key::Backspace,
            PhysicalKey::Insert => Key::Insert,
            PhysicalKey::Delete => Key::Delete,
            PhysicalKey::Home => Key::Home,
            PhysicalKey::End => Key::End,
            PhysicalKey::PageUp => Key::PageUp,
            PhysicalKey::PageDown => Key::PageDown,
            PhysicalKey::ArrowUp => Key::ArrowUp,
            PhysicalKey::ArrowDown => Key::ArrowDown,
            PhysicalKey::ArrowLeft => Key::ArrowLeft,
            PhysicalKey::ArrowRight => Key::ArrowRight,

            PhysicalKey::ShiftLeft | PhysicalKey::ShiftRight => Key::Shift,
            PhysicalKey::ControlLeft | PhysicalKey::ControlRight => Key::Control,
            PhysicalKey::AltLeft | PhysicalKey::AltRight => Key::Alt,
            PhysicalKey::SuperLeft | PhysicalKey::SuperRight => Key::Super,

            PhysicalKey::PrintScreen => Key::PrintScreen,
            PhysicalKey::ScrollLock => Key::ScrollLock,
            PhysicalKey::Pause => Key::Pause,
            PhysicalKey::ContextMenu => Key::ContextMenu,
            PhysicalKey::NumLock => Key::NumLock,

            PhysicalKey::F1 => Key::F1,
            PhysicalKey::F2 => Key::F2,
            PhysicalKey::F3 => Key::F3,
            PhysicalKey::F4 => Key::F4,
            PhysicalKey::F5 => Key::F5,
            PhysicalKey::F6 => Key::F6,
            PhysicalKey::F7 => Key::F7,
            PhysicalKey::F8 => Key::F8,
            PhysicalKey::F9 => Key::F9,
            PhysicalKey::F10 => Key::F10,
            PhysicalKey::F11 => Key::F11,
            PhysicalKey::F12 => Key::F12,
            PhysicalKey::F13 => Key::F13,
            PhysicalKey::F14 => Key::F14,
            PhysicalKey::F15 => Key::F15,
            PhysicalKey::F16 => Key::F16,
            PhysicalKey::F17 => Key::F17,
            PhysicalKey::F18 => Key::F18,
            PhysicalKey::F19 => Key::F19,
            PhysicalKey::F20 => Key::F20,
            PhysicalKey::F21 => Key::F21,
            PhysicalKey::F22 => Key::F22,
            PhysicalKey::F23 => Key::F23,
            PhysicalKey::F24 => Key::F24,

            PhysicalKey::Numpad0 => Key::Numpad0,
            PhysicalKey::Numpad1 => Key::Numpad1,
            PhysicalKey::Numpad2 => Key::Numpad2,
            PhysicalKey::Numpad3 => Key::Numpad3,
            PhysicalKey::Numpad4 => Key::Numpad4,
            PhysicalKey::Numpad5 => Key::Numpad5,
            PhysicalKey::Numpad6 => Key::Numpad6,
            PhysicalKey::Numpad7 => Key::Numpad7,
            PhysicalKey::Numpad8 => Key::Numpad8,
            PhysicalKey::Numpad9 => Key::Numpad9,
            PhysicalKey::NumpadAdd => Key::NumpadAdd,
            PhysicalKey::NumpadSubtract => Key::NumpadSubtract,
            PhysicalKey::NumpadMultiply => Key::NumpadMultiply,
            PhysicalKey::NumpadDivide => Key::NumpadDivide,
            PhysicalKey::NumpadDecimal => Key::NumpadDecimal,
            PhysicalKey::NumpadEnter => Key::NumpadEnter,
            PhysicalKey::NumpadEqual => Key::NumpadEqual,

            PhysicalKey::MediaPlayPause => Key::MediaPlayPause,
            PhysicalKey::MediaStop => Key::MediaStop,
            PhysicalKey::MediaTrackNext => Key::MediaTrackNext,
            PhysicalKey::MediaTrackPrevious => Key::MediaTrackPrevious,
            PhysicalKey::VolumeUp => Key::VolumeUp,
            PhysicalKey::VolumeDown => Key::VolumeDown,
            PhysicalKey::VolumeMute => Key::VolumeMute,

            PhysicalKey::Unidentified => return None,
        })
    }
}

/// 一次已处理完成的文本输入。
///
/// 来源是系统的字符消息 / IME 提交回调，**不是**由按键拼出来的：
/// 输入法提交「中文」时，一次事件里就有两个字符。
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextEvent {
    pub text: String,
}

impl TextEvent {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// 一次键盘事件。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    /// 逻辑键：当前布局下这个位置代表什么。
    pub key: Key,
    /// 物理位置：快捷键与游戏输入用这个。
    pub physical: PhysicalKey,
    pub state: KeyState,
    /// 系统自动重复。只用于「按住连续移动」，**快捷键必须忽略它**。
    pub repeat: bool,
    pub modifiers: Modifiers,
    pub location: KeyLocation,
}

impl KeyEvent {
    pub fn new(key: Key, physical: PhysicalKey, state: KeyState, modifiers: Modifiers) -> Self {
        Self {
            key,
            physical,
            state,
            repeat: false,
            modifiers,
            location: KeyLocation::Standard,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_is_stable_and_unique_for_modifiers() {
        // 位集下标依赖声明顺序，这条测试就是「别在中间插变体」的报警器。
        assert_eq!(PhysicalKey::KeyA.index(), 0);
        assert_eq!(PhysicalKey::Unidentified.index(), PhysicalKey::COUNT - 1);
        assert!(PhysicalKey::COUNT as usize >= 128);
    }

    #[test]
    fn modifier_flags_are_side_agnostic() {
        assert_eq!(
            PhysicalKey::ShiftLeft.modifier_flag(),
            PhysicalKey::ShiftRight.modifier_flag()
        );
        assert_eq!(PhysicalKey::AltRight.modifier_flag(), Some(Modifiers::ALT));
        assert_eq!(PhysicalKey::KeyA.modifier_flag(), None);
    }

    #[test]
    fn numpad_detection_does_not_swallow_main_row() {
        assert!(PhysicalKey::Numpad5.is_numpad());
        assert!(!PhysicalKey::Digit5.is_numpad());
    }

    #[test]
    fn text_event_keeps_ime_payload_whole() {
        let ev = TextEvent::new("中文");
        assert_eq!(ev.as_str().chars().count(), 2);
        assert!(!ev.is_empty());
    }

    #[test]
    fn from_physical_restores_editor_keys_under_packet_mode() {
        // 中文输入法把虚拟键改写成 229 时，案例只能靠物理位置取回键名。
        // 这 19 个键就是 geometry 案例原先手写的那张表，逐项对齐才叫「等价替换」。
        for (physical, key) in [
            (PhysicalKey::KeyN, Key::KeyN),
            (PhysicalKey::KeyB, Key::KeyB),
            (PhysicalKey::KeyL, Key::KeyL),
            (PhysicalKey::KeyM, Key::KeyM),
            (PhysicalKey::Digit1, Key::Digit1),
            (PhysicalKey::Digit2, Key::Digit2),
            (PhysicalKey::Digit3, Key::Digit3),
            (PhysicalKey::Digit4, Key::Digit4),
            (PhysicalKey::Minus, Key::Minus),
            (PhysicalKey::Equal, Key::Equal),
            (PhysicalKey::Escape, Key::Escape),
            (PhysicalKey::Tab, Key::Tab),
            (PhysicalKey::Delete, Key::Delete),
            (PhysicalKey::ArrowUp, Key::ArrowUp),
            (PhysicalKey::ArrowDown, Key::ArrowDown),
            (PhysicalKey::ArrowLeft, Key::ArrowLeft),
            (PhysicalKey::ArrowRight, Key::ArrowRight),
            (PhysicalKey::NumpadAdd, Key::NumpadAdd),
            (PhysicalKey::NumpadSubtract, Key::NumpadSubtract),
        ] {
            assert_eq!(Key::from_physical(physical), Some(key), "{physical:?}");
        }
        // 案例表里没有的位置以前返回 `None`，现在返回具体键名也不会改变案例行为：
        // `apply_keys` 对未列出的键就是 `_ => {}`。
        assert_eq!(Key::from_physical(PhysicalKey::KeyQ), Some(Key::KeyQ));
    }

    #[test]
    fn from_physical_merges_left_and_right_modifiers() {
        assert_eq!(Key::from_physical(PhysicalKey::ShiftLeft), Some(Key::Shift));
        assert_eq!(
            Key::from_physical(PhysicalKey::ShiftRight),
            Some(Key::Shift)
        );
        assert_eq!(
            Key::from_physical(PhysicalKey::ControlRight),
            Some(Key::Control)
        );
    }

    #[test]
    fn from_physical_has_no_answer_for_unidentified() {
        assert_eq!(Key::from_physical(PhysicalKey::Unidentified), None);
    }
}
