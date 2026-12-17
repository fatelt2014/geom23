// USD 符合性待核：未过契约 §21 三闸
//! 是什么：历史面板的只读视图——从撤销栈摊出一条条目表，跳转按索引重放，不重建栈。
//! 参数和返回：[`HistoryEntry`]；[`HistoryView`]；[`HistoryView::from_stack`]。
//! 一般用法：面板每帧从栈生成视图；选中条目只记索引，实际回退由栈的 undo/redo 走。
//! 用在：engine 历史列表面板。

use super::undo::UndoStack;

/// 一条历史条目（栈命令的只读投影）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    /// 在 undo 栈里的下标（0 = 最旧）。
    pub index: usize,
    pub label: String,
    /// 这条命令的补丁字节数。
    pub patch_bytes: usize,
    /// 当前是否处于已应用位置（undo 栈顶往上都算已应用）。
    pub applied: bool,
}

/// 历史视图：条目表 + 光标（栈顶位置）。
#[derive(Clone, Debug, Default)]
pub struct HistoryView {
    pub entries: Vec<HistoryEntry>,
    /// 已应用条目数（= undo 深度）。
    pub cursor: usize,
}

impl HistoryView {
    /// 从撤销栈生成只读视图；不复制命令本体，只投影标签与字节数。
    pub fn from_stack(stack: &UndoStack) -> Self {
        let entries: Vec<HistoryEntry> = stack
            .iter_commands()
            .enumerate()
            .map(|(index, command)| HistoryEntry {
                index,
                label: command.label().to_string(),
                patch_bytes: command.patch_bytes(),
                applied: true,
            })
            .collect();
        Self {
            entries,
            cursor: stack.depth(),
        }
    }

    /// 视图条目数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::command::PatchCommand;
    use crate::edit::undo::UndoStack;

    #[test]
    fn view_reflects_stack_depth_and_cursor() {
        let mut stack = UndoStack::default();
        for i in 0..3 {
            stack.push(Box::new(PatchCommand::new("移动", i, vec![0; 4], vec![1; 4])));
        }
        let view = HistoryView::from_stack(&stack);
        assert_eq!(view.len(), 3);
        assert_eq!(view.cursor, 3);
        stack.undo();
        let view = HistoryView::from_stack(&stack);
        assert_eq!(view.cursor, 2);
    }
}
