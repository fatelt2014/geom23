//! 工具契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：工具 = 状态机 + 事件处理 + 光标 + Overlay 挂载点。
//! 工具不直接改文档：状态机只回报事件结果，落数据走 `edit::Command`。

use crate::input::{KeyEvent, PointerEvent};
use crate::layer::LayerContent;

/// 光标形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// 默认箭头。
    Arrow,
    /// 十字准星。
    Crosshair,
    /// 平移。
    Move,
    /// 水平缩放。
    ResizeHorizontal,
    /// 垂直缩放。
    ResizeVertical,
    /// 旋转。
    Rotate,
    /// 文本插入。
    Text,
    /// 画笔。
    Pencil,
    /// 取色。
    Eyedropper,
    /// 抓手。
    Hand,
    /// 实现方自定义光标。
    Custom(u32),
}

/// 一次事件处理后的工具状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolOutcome {
    /// 未参与本次事件，事件继续下传。
    Ignored,
    /// 已消费，工具仍在进行中（后续事件继续给它）。
    Active,
    /// 已消费并结束。
    Finished,
    /// 已消费并取消。
    Cancelled,
}

/// 工具：状态机 + 事件处理 + 光标 + Overlay 挂载点。
pub trait Tool {
    /// 工具标识，用于注册表与撤销栈标签。
    fn id(&self) -> &'static str;

    /// 当前光标。
    fn cursor(&self) -> Cursor;

    /// 指针事件。
    fn on_pointer(&mut self, event: &PointerEvent) -> ToolOutcome;

    /// 按键事件（Esc、Shift 约束等）。
    fn on_key(&mut self, event: &KeyEvent) -> ToolOutcome;

    /// Overlay 挂载点：要画的东西交给图层树，工具内部不做绘制。
    fn overlay(&self) -> Option<&dyn LayerContent>;

    /// 强制取消：Esc、切换工具、窗口失焦。
    fn cancel(&mut self);
}

/// 工具宿主，同一时刻只有一个激活工具。
pub trait ToolHost {
    /// 激活工具；旧工具会先收到 `cancel`。
    fn activate(&mut self, tool: Box<dyn Tool>);

    /// 当前激活工具标识。
    fn active_id(&self) -> Option<&'static str>;

    /// 改写光标（工具可在此之上做修饰）。
    fn set_cursor(&mut self, cursor: Cursor);
}
