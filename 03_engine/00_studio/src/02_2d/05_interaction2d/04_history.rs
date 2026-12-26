// 代码风格鸿蒙化
// USD 未涉及：二维画布编辑历史（撤销 / 重做），不认三维、USD。
//! 是什么：画布快照式编辑历史 [`History`]（迁自 V2 `02_engine/2d/history.rs`）——
//!   每次编辑前压入一份 [`Canvas`] 快照（带操作名），`undo` / `redo` 在快照与当前画布之间摆动，
//!   支持容量上限与深度查询。
//! 参数和返回：`History::{new, with_limit, record, undo, redo, can_undo, can_redo, undo_depth, redo_depth, last_label, clear}`。
//! 一般用法：`let before = canvas.clone(); ……改图形……; history.record("移动", before); history.undo(&mut canvas);`。

use crate::canvas::Canvas;

#[derive(Clone, Debug)]
struct Entry {
    label: String,
    canvas: Canvas,
}

/// 画布编辑历史（快照式撤销 / 重做栈）。
#[derive(Clone, Debug)]
pub struct History {
    undo_stack: Vec<Entry>,
    redo_stack: Vec<Entry>,
    limit: usize,
}

impl History {
    /// 默认最多保留 64 步撤销。
    #[must_use]
    pub fn new() -> Self {
        Self::with_limit(64)
    }

    /// 指定撤销栈容量（至少 1 步）。
    #[must_use]
    pub fn with_limit(limit: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit: limit.max(1),
        }
    }

    /// 记录一次编辑的「编辑前快照」；清空重做栈，超出容量丢最老一步。
    pub fn record(&mut self, label: impl Into<String>, before: Canvas) {
        self.undo_stack.push(Entry {
            label: label.into(),
            canvas: before,
        });
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// 撤销：把 `canvas` 换成撤销栈顶快照，并把原画布压进重做栈；返回被撤销的操作名。
    pub fn undo(&mut self, canvas: &mut Canvas) -> Option<String> {
        let entry = self.undo_stack.pop()?;
        let current = std::mem::replace(canvas, entry.canvas);
        self.redo_stack.push(Entry {
            label: entry.label.clone(),
            canvas: current,
        });
        Some(entry.label)
    }

    /// 重做：把 `canvas` 换成重做栈顶快照并压回撤销栈；返回被重做的操作名。
    pub fn redo(&mut self, canvas: &mut Canvas) -> Option<String> {
        let entry = self.redo_stack.pop()?;
        let current = std::mem::replace(canvas, entry.canvas);
        self.undo_stack.push(Entry {
            label: entry.label.clone(),
            canvas: current,
        });
        Some(entry.label)
    }

    /// 是否可撤销。
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// 是否可重做。
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// 撤销栈深度。
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// 重做栈深度。
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// 最近一步可撤销操作名（无则 `None`）。
    #[must_use]
    pub fn last_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|entry| entry.label.as_str())
    }

    /// 清空两栈。
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_swap_canvas_snapshots() {
        let mut canvas = Canvas::new(10, 10);
        let before = canvas.clone();
        let mut history = History::new();
        history.record("加图形", before);
        assert!(history.can_undo());
        assert_eq!(history.last_label(), Some("加图形"));
        let label = history.undo(&mut canvas);
        assert_eq!(label.as_deref(), Some("加图形"));
        assert!(history.can_redo());
        assert_eq!(history.redo(&mut canvas).as_deref(), Some("加图形"));
        assert!(!history.can_redo());
    }
}
