//! 输入契约（Stable）。
//!
//! 设备无关：指针、按键只有「谁、在哪、什么状态、何时」，坐标一律逻辑单位、Y 向下。

use crate::base::Point2D;

/// 输入设备标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DeviceId(pub u32);

/// 指针标识（多指、多笔的内部分配号）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointerId(pub u32);

/// 按键标识，采用实现方的扫描码/虚拟键码，契约层不解释语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyCode(pub u32);

/// 修饰键状态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift。
    pub shift: bool,
    /// Ctrl / Command。
    pub ctrl: bool,
    /// Alt / Option。
    pub alt: bool,
    /// Meta / Win / Super。
    pub meta: bool,
    /// Caps Lock 是否锁定。
    pub caps_lock: bool,
}

/// 指针事件类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    /// 按下。
    Down,
    /// 移动。
    Move,
    /// 抬起。
    Up,
    /// 取消（被系统接管，例如手势抢占）。
    Cancel,
    /// 滚轮。
    Wheel,
}

/// 指针按键（鼠标左右中键 / 笔按键；触控 / 无按键事件为 [`PointerButton::None`]）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerButton {
    /// 无按键（移动 / 滚轮 / 触摸）。
    #[default]
    None,
    /// 主键（鼠标左键 / 笔尖 / 触摸）。
    Primary,
    /// 次键（鼠标右键）。
    Secondary,
    /// 中键（滚轮按下）。
    Middle,
    /// 其它扩展键。
    Other,
}

/// 单条指针事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    /// 设备。
    pub device: DeviceId,
    /// 指针。
    pub pointer: PointerId,
    /// 类型。
    pub kind: PointerKind,
    /// 按键（Down / Up 标明哪颗键；Move / Wheel 为 [`PointerButton::None`] 或当前按住的键）。
    pub button: PointerButton,
    /// 位置，逻辑单位、Y 向下。
    pub pos: Point2D,
    /// 压感，无压感设备恒为 0.5。
    pub pressure: f32,
    /// 倾角，无支持设备恒为零。
    pub tilt: Point2D,
    /// 滚轮增量（仅 [`PointerKind::Wheel`] 有意义：`x` 水平、`y` 垂直，正为向右 / 向上）；
    /// 非滚轮事件恒为零。
    pub wheel_delta: Point2D,
    /// 事件时间，秒。
    pub time: f64,
}

/// 按键状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyState {
    /// 按下。
    Pressed,
    /// 抬起。
    Released,
}

/// 单条按键事件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyEvent {
    /// 键码。
    pub key: KeyCode,
    /// 修饰键。
    pub modifiers: Modifiers,
    /// 状态。
    pub state: KeyState,
    /// 事件时间，秒。
    pub time: f64,
}

/// 输入事件接收方。
pub trait InputSink {
    /// 指针事件。
    fn pointer(&mut self, event: &PointerEvent);

    /// 按键事件。
    fn key(&mut self, event: &KeyEvent);
}

/// 输入源：一帧内由 `DrainInput` 阶段抽干，形成 barrier。
pub trait InputSource {
    /// 抽干当前缓冲，逐条推给 `sink`。
    fn drain(&mut self, sink: &mut dyn InputSink);
}
