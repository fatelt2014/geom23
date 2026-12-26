//! 拖放契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：`DragPayload`；与图层 Overlay 的拖拽幽灵共用。

use crate::base::{Point2D, Rect2D};

/// 拖拽来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragSource {
    /// 系统文件管理器。
    FileSystem,
    /// 家族内部（图层树、素材面板）。
    Internal,
    /// 其它应用。
    External,
}

/// 一个拖拽项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragItem {
    /// 文件路径。
    Path(String),
    /// 内部对象句柄。
    Object(u64),
    /// 纯文本。
    Text(String),
}

/// 一次拖拽携带的数据。
#[derive(Clone, Debug, PartialEq)]
pub struct DragPayload {
    /// 来源。
    pub source: DragSource,
    /// 项目。
    pub items: Vec<DragItem>,
    /// 拖拽幽灵在画布上的矩形（逻辑单位、Y 向下），`None` 表示不显示。
    pub ghost: Option<Rect2D>,
}

/// 拖放相位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragPhase {
    /// 进入目标区。
    Enter,
    /// 在目标区内移动。
    Over {
        /// 当前位置。
        pos: Point2D,
    },
    /// 离开目标区。
    Leave,
    /// 落下。
    Drop {
        /// 落下位置。
        pos: Point2D,
    },
    /// 拖拽被取消。
    Cancel,
}

/// 目标对当前相位的回答。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragAccept {
    /// 不接受。
    Reject,
    /// 接受（移动）。
    Accept,
    /// 接受（复制）。
    AcceptCopy,
}

/// 放置目标。
pub trait DropTarget {
    /// 每个相位都会被调用一次；`Enter/Over` 的返回值决定光标与幽灵样式。
    fn drag(&mut self, phase: DragPhase, payload: &DragPayload) -> DragAccept;
}
