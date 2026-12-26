//! 选择历史（`网格.md` §4 `select`：选择历史）。
//!
//! 只记选择集本身：撤销栈归调用方（`网格.md` §9 末条），这里是「上次选了哪些元素」的
//! 环形记录，供重新选中、切换模式时回退。

use crate::select::Selection;

/// 选择历史：一条线性记录 + 游标，`push` 会截断游标之后的分支。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionHistory {
    entries: Vec<Selection>,
    cursor: usize,
}

impl SelectionHistory {
    /// 建一份只含 `initial` 的历史；`None` 时历史为空。
    #[must_use]
    pub fn new(initial: Option<Selection>) -> Self {
        match initial {
            Some(selection) => Self {
                entries: vec![selection],
                cursor: 0,
            },
            None => Self::default(),
        }
    }

    /// 记录条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 没有记录。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 当前选择集。
    #[must_use]
    pub fn current(&self) -> Option<&Selection> {
        self.entries.get(self.cursor)
    }

    /// 记一笔新选择；游标之后的分支被丢弃。
    ///
    /// 与当前条相同则不重复记录，返回 `false`。
    pub fn push(&mut self, selection: Selection) -> bool {
        if self.current() == Some(&selection) {
            return false;
        }
        self.entries.truncate(self.cursor + 1);
        self.entries.push(selection);
        self.cursor = self.entries.len() - 1;
        true
    }

    /// 回到上一条。
    pub fn undo(&mut self) -> Option<&Selection> {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
        self.current()
    }

    /// 前进到下一条。
    pub fn redo(&mut self) -> Option<&Selection> {
        if self.cursor + 1 < self.entries.len() {
            self.cursor += 1;
        }
        self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::{IdSet, SelectMode, SelectOp};

    fn selection_with(vertices: &[u32]) -> Selection {
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, SelectOp::Set, vertices);
        selection
    }

    #[test]
    fn empty_history_has_no_current() {
        let history = SelectionHistory::default();
        assert!(history.is_empty());
        assert_eq!(history.len(), 0);
        assert_eq!(history.current(), None);
    }

    #[test]
    fn push_then_undo_and_redo_walks_the_chain() {
        let mut history = SelectionHistory::new(Some(selection_with(&[0])));
        assert!(history.push(selection_with(&[0, 1])));
        assert!(history.push(selection_with(&[0, 1, 2])));
        assert_eq!(history.len(), 3);

        assert_eq!(history.undo().unwrap().vertices.as_slice(), &[0, 1]);
        assert_eq!(history.undo().unwrap().vertices.as_slice(), &[0]);
        // 到头顶后停住
        assert_eq!(history.undo().unwrap().vertices.as_slice(), &[0]);

        assert_eq!(history.redo().unwrap().vertices.as_slice(), &[0, 1]);
        assert_eq!(history.redo().unwrap().vertices.as_slice(), &[0, 1, 2]);
        assert_eq!(history.redo().unwrap().vertices.as_slice(), &[0, 1, 2]);
    }

    #[test]
    fn pushing_after_undo_drops_the_branch() {
        let mut history = SelectionHistory::new(Some(selection_with(&[0])));
        history.push(selection_with(&[1]));
        history.undo();
        assert!(history.push(selection_with(&[2])));
        assert_eq!(history.len(), 2);
        assert_eq!(history.current().unwrap(), &selection_with(&[2]));
    }

    #[test]
    fn identical_selection_is_not_recorded_twice() {
        let mut history = SelectionHistory::new(Some(selection_with(&[3])));
        assert!(!history.push(selection_with(&[3])));
        assert_eq!(history.len(), 1);

        let mut set = IdSet::new();
        set.insert(3);
        assert_eq!(set.len(), 1);
    }
}
