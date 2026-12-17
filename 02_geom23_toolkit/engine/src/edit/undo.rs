// USD 符合性待核：未过契约 §21 三闸
//! 是什么：撤销栈——只持有已提交的命令（差异补丁），按补丁字节估算容量，超限先丢最旧。
//! 参数和返回：[`UndoStack`] 的 `push` / `undo` / `redo` / `clear`；`used_bytes` / `depth`。
//! 一般用法：新命令入栈清掉重做分支；undo 逆序回退，redo 正向再做；栈里不存场景快照。
//! 用在：engine 编辑历史；面板撤销 / 重做按钮。

use super::command::EditCommand;

/// 撤销 / 重做栈。
pub struct UndoStack {
    undo: Vec<Box<dyn EditCommand>>,
    redo: Vec<Box<dyn EditCommand>>,
    /// 栈内命令补丁字节合计（不含命令对象自身的 Vec 元数据）。
    used_bytes: usize,
    /// 补丁字节上限；超限从最旧命令开始丢。
    limit_bytes: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(64 * 1024 * 1024)
    }
}

impl UndoStack {
    /// 建栈：`limit_bytes` 是补丁字节上限。
    pub fn new(limit_bytes: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            used_bytes: 0,
            limit_bytes: limit_bytes.max(1),
        }
    }

    /// 提交一条命令（先 `apply` 由调用方做，这里只管入栈）；重做分支随之清空。
    pub fn push(&mut self, command: Box<dyn EditCommand>) {
        let bytes = command.patch_bytes();
        self.used_bytes += bytes;
        self.undo.push(command);
        self.redo.clear();
        self.evict_oldest();
    }

    /// 回退一条：弹出 undo 顶命令调 `revert`，挪进 redo。返回命令名字。
    pub fn undo(&mut self) -> Option<&str> {
        let mut command = self.undo.pop()?;
        self.used_bytes = self.used_bytes.saturating_sub(command.patch_bytes());
        command.revert();
        self.redo.push(command);
        self.redo.last().map(|c| c.label())
    }

    /// 重做一条：弹出 redo 顶命令调 `apply`，挪回 undo。返回命令名字。
    pub fn redo(&mut self) -> Option<&str> {
        let mut command = self.redo.pop()?;
        self.used_bytes += command.patch_bytes();
        command.apply();
        self.undo.push(command);
        self.undo.last().map(|c| c.label())
    }

    /// 清掉两个分支。
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.used_bytes = 0;
    }

    /// undo 深度。
    pub fn depth(&self) -> usize {
        self.undo.len()
    }

    /// 只读遍历栈内命令（历史视图用）。
    pub fn iter_commands(&self) -> impl Iterator<Item = &dyn EditCommand> {
        self.undo.iter().map(|c| c.as_ref())
    }

    /// redo 深度。
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// 栈内补丁字节合计。
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    /// 按字节上限丢最旧命令（栈底），丢到不超上限为止。
    fn evict_oldest(&mut self) {
        while self.used_bytes > self.limit_bytes && !self.undo.is_empty() {
            let oldest = self.undo.remove(0);
            self.used_bytes = self.used_bytes.saturating_sub(oldest.patch_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::command::PatchCommand;

    fn cmd(label: &'static str, target: u32, bytes: usize) -> Box<dyn EditCommand> {
        Box::new(PatchCommand::new(label, target, vec![0u8; bytes], vec![1u8; bytes]))
    }

    #[test]
    fn push_undo_redo_roundtrip() {
        let mut stack = UndoStack::default();
        stack.push(cmd("甲", 1, 8));
        stack.push(cmd("乙", 2, 8));
        assert_eq!(stack.depth(), 2);
        assert_eq!(stack.undo(), Some("乙"));
        assert_eq!(stack.depth(), 1);
        assert_eq!(stack.redo(), Some("乙"));
        assert_eq!(stack.depth(), 2);
    }

    #[test]
    fn new_command_clears_redo_branch() {
        let mut stack = UndoStack::default();
        stack.push(cmd("甲", 1, 8));
        stack.undo();
        assert_eq!(stack.redo_depth(), 1);
        stack.push(cmd("丙", 3, 8));
        assert_eq!(stack.redo_depth(), 0);
    }

    #[test]
    fn stack_counts_only_patch_bytes_not_scene_snapshot() {
        let mut stack = UndoStack::new(1024);
        for i in 0..10 {
            stack.push(cmd("移动", i, 16));
        }
        // 每条命令 32 字节补丁；栈内只累计补丁，不出现整场景拷贝的量级。
        assert_eq!(stack.used_bytes(), 10 * 32);
        assert!(stack.used_bytes() < 1024);
    }

    #[test]
    fn evict_oldest_when_over_byte_limit() {
        let mut stack = UndoStack::new(100);
        for i in 0..10 {
            stack.push(cmd("移动", i, 30));
        }
        // 上限 100：只留得下补丁合计 ≤100 的最近命令。
        assert!(stack.used_bytes() <= 100 + 30);
        assert!(stack.depth() < 10);
    }
}
