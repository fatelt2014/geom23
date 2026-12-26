//! 输入法契约（Stable）。
//!
//! 只覆盖「正在组词」「上屏」「结束」三态与候选窗锚点；候选窗本身由平台绘制。

use crate::base::Point2D;

/// 输入法事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeEvent {
    /// 开始组词。
    CompositionStart,
    /// 组词更新：当前文本 + 光标在文本内的字节偏移。
    Update(String, u32),
    /// 上屏：最终文本。
    Commit(String),
    /// 结束组词（可能无上屏）。
    End,
}

/// 输入法宿主：把候选窗钉在正确位置。
pub trait ImeHost {
    /// 设置候选窗锚点，逻辑单位、Y 向下。
    fn set_candidate_anchor(&mut self, p: Point2D);
}
