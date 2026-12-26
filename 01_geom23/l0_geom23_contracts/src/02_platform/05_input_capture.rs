//! 输入仲裁契约（Stable）。
//!
//! 架构图里 `l3_geom23_ui_scene` 的「输入仲裁 / 捕获」就是本模块：谁先拿事件、
//! 拖动时事件归谁、键盘焦点在谁、模态层挡不挡，全部由这里的类型说清。
//!
//! 规则：
//! * 指针按下后若发生捕获，后续 Move / Up / Cancel **直达**捕获方，不再走命中测试；
//! * 键盘事件只给焦点持有者，没有焦点则不投递；
//! * 模态栈非空时，栈顶之外的所有方都不接收输入（Esc 是否关闭由 [`ModalLayer`] 声明）。

use crate::input::PointerId;

/// 输入归属编号：图层、工具、控件的稳定标识，由使用方分配。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OwnerId(pub u32);

/// 一次指针捕获。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerCapture {
    /// 被捕获的指针。
    pub pointer: PointerId,
    /// 捕获方。
    pub owner: OwnerId,
}

/// 键盘焦点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyboardFocus {
    /// 焦点持有者。
    pub owner: OwnerId,
    /// 是否需要文本输入（为真时平台侧才起 IME）。
    pub text_input: bool,
}

/// 模态层：非空时只有栈顶收输入。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModalLayer {
    /// 模态方。
    pub owner: OwnerId,
    /// Esc 是否等同于取消该模态。
    pub dismiss_on_escape: bool,
}

/// 一层输入的仲裁优先级，**小的先拿**。
///
/// 约定：工具层 < 场景层 < UI 覆盖层 < 模态。契约层只给类型，具体数值由使用方声明。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputPriority(pub i16);

/// 指针事件的最终去向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputRoute {
    /// 被捕获方吃掉（拖动中）。
    Captured(OwnerId),
    /// 按命中测试投递给该方。
    Hit(OwnerId),
    /// 被模态层拦截。
    Blocked(OwnerId),
    /// 无人接收。
    Unhandled,
}

/// 输入仲裁器：内核每帧向它问一次去向，不自己维护捕获状态。
pub trait InputArbiter {
    /// 建立捕获；同一指针重复捕获以后者为准。
    fn capture(&mut self, pointer: PointerId, owner: OwnerId);

    /// 释放捕获（Up / Cancel 后必须调用）。
    fn release(&mut self, pointer: PointerId);

    /// 当前捕获方。
    fn capture_of(&self, pointer: PointerId) -> Option<OwnerId>;

    /// 设置键盘焦点；`None` 表示清除。
    fn set_focus(&mut self, focus: Option<KeyboardFocus>);

    /// 当前焦点。
    fn focus(&self) -> Option<KeyboardFocus>;

    /// 压入模态层。
    fn push_modal(&mut self, layer: ModalLayer);

    /// 弹出栈顶模态层；空栈无操作。
    fn pop_modal(&mut self);

    /// 给一个指针事件定去向；`hit` 是命中测试的结果（未命中的为 `None`）。
    fn route_pointer(&self, pointer: PointerId, hit: Option<OwnerId>) -> InputRoute;
}
