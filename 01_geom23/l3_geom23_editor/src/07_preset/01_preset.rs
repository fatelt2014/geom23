// 代码风格鸿蒙化
// USD 未涉及：本模块只保存编辑器通用交互默认值，不处理 USD 场景数据。
//! 编辑器默认设置（`编辑.md` §10）。
//!
//! 三个默认值分别被命令栈、3D 选择集与工具/选择行为读取。选择集变化不进入撤销栈
//! 是显式策略：[`EditorPresets::selection_changes_enter_undo`] 固定为 `false`，
//! 未来若产品需要把选择作为可撤销操作，应先改设计文档并评估共享命令栈语义。

use crate::selection::ElementMode;

/// 撤销栈默认容量（`编辑.md` §7、§10）。
pub const DEFAULT_UNDO_CAPACITY: usize = 100;

/// 编辑器预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorPresets {
    /// 最多保留多少条撤销命令；超出后丢弃最早一条。
    pub undo_capacity: usize,
    /// 3D 文档首次进入时的元素选择模式。
    pub initial_3d_selection_mode: ElementMode,
    /// 选择集变化是否进入撤销栈；当前固定为 `false`。
    pub selection_changes_enter_undo: bool,
}

impl Default for EditorPresets {
    fn default() -> Self {
        Self {
            undo_capacity: DEFAULT_UNDO_CAPACITY,
            initial_3d_selection_mode: ElementMode::Object,
            selection_changes_enter_undo: false,
        }
    }
}

impl EditorPresets {
    /// 新建默认预设。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            undo_capacity: DEFAULT_UNDO_CAPACITY,
            initial_3d_selection_mode: ElementMode::Object,
            selection_changes_enter_undo: false,
        }
    }

    /// 替换撤销容量；零表示不保留任何历史。
    #[must_use]
    pub const fn with_undo_capacity(mut self, capacity: usize) -> Self {
        self.undo_capacity = capacity;
        self
    }

    /// 替换初始 3D 选择模式。
    #[must_use]
    pub const fn with_initial_3d_selection_mode(mut self, mode: ElementMode) -> Self {
        self.initial_3d_selection_mode = mode;
        self
    }

    /// 覆盖「选择集是否入栈」的策略。
    ///
    /// 当前设计默认且推荐 `false`；该方法主要供受控实验和后续设计变更使用。
    #[must_use]
    pub const fn with_selection_undo(mut self, enabled: bool) -> Self {
        self.selection_changes_enter_undo = enabled;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_editor_spec() {
        let presets = EditorPresets::default();
        assert_eq!(presets.undo_capacity, 100);
        assert_eq!(presets.initial_3d_selection_mode, ElementMode::Object);
        assert!(!presets.selection_changes_enter_undo);
    }
}
