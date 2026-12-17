// USD 符合性待核：未过契约 §21 三闸
//! 是什么：统一输入事件：键盘、鼠标、文本输入与修饰键。
//! 参数和返回：enum Event；Modifiers 位标志（Shift/Ctrl/Alt/Super/Caps/Num）。
//! 一般用法：后端把原生消息翻成 Event 后交给 InputState，上层只匹配 Event。
//! 用在案例：3D 案例 的 Esc 退出与按钮点击

use std::path::PathBuf;

use crate::window::Extent2D;

pub mod key;
pub mod mouse;

pub use key::{Key, KeyEvent, KeyLocation, KeyState, PhysicalKey, TextEvent};
pub use mouse::{MouseButton, MouseEvent};

/// 修饰键与锁定键状态。
///
/// 用位标记而不是一堆 `bool`：一次比较就能问「Ctrl+Shift 恰好按着吗」，
/// 且快捷键表可以直接做成 `(PhysicalKey, Modifiers)` 常量。
///
/// `CAPS` / `NUM` 是**锁定状态**，来自系统而不是「键按着」——它们的键事件里
/// 带的是过期值，所以由 [`crate::input::KeyboardState`] 从事件同步。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const SHIFT: Modifiers = Modifiers(1 << 0);
    pub const CTRL: Modifiers = Modifiers(1 << 1);
    pub const ALT: Modifiers = Modifiers(1 << 2);
    pub const SUPER: Modifiers = Modifiers(1 << 3);
    pub const CAPS: Modifiers = Modifiers(1 << 4);
    pub const NUM: Modifiers = Modifiers(1 << 5);

    /// 四个按住类修饰键的合集。
    pub const HELD: Modifiers =
        Modifiers(Modifiers::SHIFT.0 | Modifiers::CTRL.0 | Modifiers::ALT.0 | Modifiers::SUPER.0);

    /// 全部位。
    pub const ALL: Modifiers = Modifiers(Modifiers::HELD.0 | Modifiers::CAPS.0 | Modifiers::NUM.0);

    pub const fn empty() -> Self {
        Modifiers(0)
    }

    /// 从原始位构造。只保留已知位，避免上层传进来的垃圾位污染比较。
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Modifiers(bits & Modifiers::ALL.0)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Modifiers) -> bool {
        self.0 & other.0 != 0
    }

    pub const fn insert(self, other: Modifiers) -> Self {
        Modifiers(self.0 | other.0)
    }

    pub const fn remove(self, other: Modifiers) -> Self {
        Modifiers(self.0 & !other.0)
    }

    /// 「按住类」的那四位，不含 CapsLock / NumLock。
    ///
    /// 快捷键匹配必须用它：`Ctrl+S` 不该因为开着大写锁定就匹配不上。
    pub const fn held(self) -> Modifiers {
        Modifiers(self.0 & Modifiers::HELD.0)
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Modifiers;
    fn bitor(self, rhs: Modifiers) -> Modifiers {
        Modifiers(self.0 | rhs.0)
    }
}

impl std::ops::BitAnd for Modifiers {
    type Output = Modifiers;
    fn bitand(self, rhs: Modifiers) -> Modifiers {
        Modifiers(self.0 & rhs.0)
    }
}

impl std::ops::BitOrAssign for Modifiers {
    fn bitor_assign(&mut self, rhs: Modifiers) {
        self.0 |= rhs.0;
    }
}

impl std::ops::BitAndAssign for Modifiers {
    fn bitand_assign(&mut self, rhs: Modifiers) {
        self.0 &= rhs.0;
    }
}

/// 触摸阶段。
///
/// 只做「一根手指的 4 个阶段」，捏合 / 三指这类手势由上层基于多指组合自己判。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TouchPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// 一次触摸事件。
///
/// `id` 是平台给的触点编号，同一根手指从 `Started` 到 `Ended` 保持不变。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TouchEvent {
    pub id: u64,
    pub phase: TouchPhase,
    /// 物理像素。
    pub x: f32,
    pub y: f32,
}

/// 统一事件。
#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// 用户要求关闭窗口（点关闭按钮、Alt+F4）。
    Close,
    /// 获得 / 失去焦点。失去焦点后平台必须把「当前按住的键」清空。
    Focused(bool),
    /// 客户区尺寸变化，单位物理像素。
    Resized(Extent2D),
    /// 缩放比例变化（拖到另一块屏、系统改缩放）。
    ScaleFactorChanged(f32),
    Key(KeyEvent),
    /// 已处理完成的文本（IME 提交后）。
    Text(TextEvent),
    Mouse(MouseEvent),
    Touch(TouchEvent),
    /// 需要重绘。用于「合成器要求刷新」这类外部触发。
    RedrawRequested,
    /// 指针捕获被别人抢走了（Windows 的 `WM_CAPTURECHANGED`）。
    ///
    /// 收到就**必须**放弃当前拖动：否则松开事件永远等不到，界面会「粘住」在拖动状态。
    PointerCaptureLost,
    /// 文件拖入客户区，坐标是落点（物理像素）。
    FileDrop {
        paths: Vec<PathBuf>,
        x: f32,
        y: f32,
    },
}

/// 一帧的事件缓冲。
///
/// 平台后端往里 `push`，帧回调按顺序 `iter` / `drain` 消费。两个不变量写在这里而不是
/// 交给调用方记：
///
/// 1. **`Close` 之后不再有任何事件**：`push(Close)` 会先清空队列再放进去，
///    之后的所有 `push` 都被丢弃。系统在关窗时还会补一串 `WM_SIZE` / `WM_KILLFOCUS`，
///    放过去就是给上层喂「窗口已经不要了但还在改尺寸」的矛盾序列。
/// 2. **顺序就是系统顺序**：不排序、不合并。同一帧内「A 按下又抬起」必须能看出来，
///    合并会让快速按键丢失。
#[derive(Clone, Debug, Default)]
pub struct EventQueue {
    events: Vec<Event>,
}

impl EventQueue {
    pub const fn new() -> Self {
        Self { events: Vec::new() }
    }

    /// 投递一个事件。`Close` 之后一切投递都被丢弃。
    pub fn push(&mut self, event: Event) {
        if matches!(self.events.last(), Some(Event::Close)) {
            return;
        }
        if matches!(event, Event::Close) {
            self.events.clear();
        }
        self.events.push(event);
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Event> {
        self.events.iter()
    }

    /// 取走全部事件，队列清空。回调消费完之后由窗口循环调用 [`EventQueue::clear`] 也行，
    /// 区别只是「谁持有这批事件的存储」。
    pub fn drain(&mut self) -> std::vec::Drain<'_, Event> {
        self.events.drain(..)
    }

    /// 直接读底层切片，供 `for ev in queue.as_slice()` 这类写法。
    pub fn as_slice(&self) -> &[Event] {
        &self.events
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// 队列里是否已经有 `Close`（窗口循环据此决定画完这一帧就退出）。
    pub fn closing(&self) -> bool {
        matches!(self.events.last(), Some(Event::Close))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_excludes_lock_keys() {
        let m = Modifiers::CTRL | Modifiers::CAPS | Modifiers::NUM;
        assert_eq!(m.held(), Modifiers::CTRL);
        assert!(m.contains(Modifiers::CAPS));
        assert!(!m.held().contains(Modifiers::NUM));
    }

    #[test]
    fn contains_requires_exact_set() {
        let m = Modifiers::CTRL | Modifiers::SHIFT;
        // 快捷键匹配要求「恰好相等」：带 Shift 的 Ctrl+Shift+S 不能触发 Ctrl+S。
        assert!(!m.contains(Modifiers::CTRL | Modifiers::SHIFT | Modifiers::ALT));
        assert!(m.contains(Modifiers::CTRL));
        assert!(m.intersects(Modifiers::SHIFT));
    }

    #[test]
    fn unknown_bits_are_dropped() {
        assert_eq!(
            Modifiers::from_bits_truncate(0xFF).bits(),
            Modifiers::ALL.bits()
        );
        assert_eq!(Modifiers::from_bits_truncate(0x00), Modifiers::empty());
    }

    #[test]
    fn remove_is_idempotent() {
        let m = Modifiers::ALT.remove(Modifiers::ALT).remove(Modifiers::ALT);
        assert!(m.is_empty());
    }

    #[test]
    fn close_truncates_the_queue() {
        let mut q = EventQueue::new();
        q.push(Event::Focused(true));
        q.push(Event::Close);
        q.push(Event::Focused(false));
        q.push(Event::RedrawRequested);

        assert_eq!(q.len(), 1, "Close 之后的事件必须被丢掉");
        assert!(q.closing());
        assert_eq!(q.as_slice()[0], Event::Close);
    }

    #[test]
    fn close_clears_earlier_events_too() {
        let mut q = EventQueue::new();
        q.push(Event::Focused(true));
        q.push(Event::Close);
        // Close 到达时队列直接清空——留在里面的事件
        // 会让上层去处理一个即将消失的窗口。
        assert_eq!(q.len(), 1);
        assert_eq!(q.as_slice()[0], Event::Close);
    }

    #[test]
    fn order_is_preserved() {
        let mut q = EventQueue::new();
        q.push(Event::Resized(Extent2D::new(10, 10)));
        q.push(Event::RedrawRequested);
        q.push(Event::Focused(false));

        let kinds: Vec<&Event> = q.iter().collect();
        assert!(matches!(kinds[0], Event::Resized(_)));
        assert!(matches!(kinds[1], Event::RedrawRequested));
        assert!(matches!(kinds[2], Event::Focused(false)));
    }
}

impl Event {
    /// 指针类事件按本帧缩放比重算 `x_pt` / `y_pt`（其余事件原样返回）。
    ///
    /// **唯一**一次 pt 换算就在这里：`engine::runner` 在把平台事件拷进 `Frame` 之前
    /// 对每条事件调一次，`scale` 取 `Canvas::scale()`（窗口自己的 DPI，不是系统近似值）。
    /// 平台后端只产出物理像素；`ui` 与案例消费 `x_pt` / `y_pt`，需要像素空间时读 `x_px` / `y_px`。
    pub fn scaled_by(self, scale: f32) -> Self {
        match self {
            Event::Mouse(m) => Event::Mouse(m.scaled_by(scale)),
            other => other,
        }
    }
}
