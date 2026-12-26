// 代码风格鸿蒙化
// USD 未涉及：本文件是编辑器门面与共享命令栈装配，不直接处理 USD 数据。
//! 编辑器门面：把选择集、工具、版本同步、预设和共享命令栈装配成一个入口。
//!
//! `2d.md` §10.2 要求共享命令栈只在 `geom23_editor` 一份。2D / 3D 文档持有
//! [`Editor`]，并把契约 `Document::push / undo / redo` 转发到这里；pipeline 的
//! 编辑操作则使用 [`Editor::begin_operation`]、[`Editor::commit`] 与
//! [`Editor::cancel_operation`]。
//!
//! 命令需要具体文档类型时使用 [`EditorCommand<D>`]；状态自有的契约命令可通过
//! [`Editor::push_contract`] 入栈。`D: Clone` 让失败命令先在文档副本上执行，
//! 原文档不会被中途写入的部分状态污染。

use geom23_contracts::document::Document;
use geom23_contracts::edit::Command;
use geom23_contracts::error::Result as ContractResult;

use crate::command::{contract_entry, CommandStack, EditorCommand};
use crate::context::{Changed, EditContext};
use crate::preset::EditorPresets;
use crate::selection_state::SelectionState;
use crate::sync::{ChangeCursor, ChangeVersions};
use crate::tool::{ToolInfo, ToolLifecycle, ToolRegistry};

/// 2D / 3D 共用的编辑器状态与命令栈。
pub struct Editor<D: ?Sized = dyn Document> {
    selection: SelectionState,
    tool: ToolRegistry,
    changes: ChangeVersions,
    presets: EditorPresets,
    stack: CommandStack<D>,
    active_merge_key: Option<String>,
    preview_pending: bool,
    preview_cleanup: Option<Box<dyn FnMut() + 'static>>,
    tool_observer: Option<Box<dyn ToolLifecycle + 'static>>,
}

impl<D: ?Sized> Default for Editor<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: ?Sized> Editor<D> {
    /// 用默认预设创建编辑器。
    #[must_use]
    pub fn new() -> Self {
        Self::with_presets(EditorPresets::default())
    }

    /// 用指定预设创建编辑器。
    #[must_use]
    pub fn with_presets(presets: EditorPresets) -> Self {
        Self {
            selection: SelectionState::new(),
            tool: ToolRegistry::new(),
            changes: ChangeVersions::new(),
            stack: CommandStack::new(presets.undo_capacity),
            presets,
            active_merge_key: None,
            preview_pending: false,
            preview_cleanup: None,
            tool_observer: None,
        }
    }

    /// 当前选择集（只读）。
    #[must_use]
    pub const fn selection(&self) -> &SelectionState {
        &self.selection
    }

    /// 当前选择集（可写）；选择变化不进入撤销栈。
    pub fn selection_mut(&mut self) -> &mut SelectionState {
        &mut self.selection
    }

    /// 登记工具。
    pub fn register_tool(&mut self, info: ToolInfo) -> ContractResult<()> {
        self.tool.register(info)?;
        Ok(())
    }

    /// 注册工具切换生命周期接收方。
    pub fn set_tool_observer(&mut self, observer: Box<dyn ToolLifecycle + 'static>) {
        self.tool_observer = Some(observer);
    }

    /// 切换工具。
    ///
    /// 未知工具不会触发取消或通知。切换成功会取消上一操作的预览、推进工具版本，
    /// 并通知旧工具结束、新工具开始；选择集保持不变。
    pub fn set_tool(&mut self, id: &str) -> ContractResult<()> {
        if !self.tool.contains(id) {
            return Err(crate::error::EditError::UnknownTool { id: id.to_string() }.into());
        }

        let old_id = self.tool.current().to_string();
        if old_id == id {
            return Ok(());
        }

        self.cancel_operation()?;
        self.tool.set_current(id)?;
        self.changes.mark_changed(Changed::Tool);

        if let Some(observer) = self.tool_observer.as_mut() {
            if !old_id.is_empty() {
                observer.on_tool_end(&old_id);
            }
            observer.on_tool_start(id);
        }
        Ok(())
    }

    /// 当前工具标识；未设置时为空字符串。
    #[must_use]
    pub fn current_tool(&self) -> &str {
        self.tool.current()
    }

    /// 当前工具的完整信息。
    #[must_use]
    pub fn current_tool_info(&self) -> Option<&ToolInfo> {
        self.tool.current_info()
    }

    /// 按标识查询工具信息。
    #[must_use]
    pub fn tool_info(&self, id: &str) -> Option<&ToolInfo> {
        self.tool.info(id)
    }

    /// 已登记工具。
    #[must_use]
    pub fn tools(&self) -> &[ToolInfo] {
        self.tool.tools()
    }

    /// 开始一个可合并的编辑操作。
    pub fn begin_operation(&mut self, merge_key: impl Into<String>) {
        self.cancel_preview();
        self.active_merge_key = Some(merge_key.into());
        self.preview_pending = true;
    }

    /// 取消未提交操作：清除活动合并键与工具预览，不写命令栈。
    pub fn cancel_operation(&mut self) -> ContractResult<()> {
        self.active_merge_key = None;
        self.cancel_preview();
        Ok(())
    }

    /// 登记工具侧的预览清理回调；切换工具或提交/取消时执行一次。
    pub fn set_preview_cleanup(&mut self, cleanup: Box<dyn FnMut() + 'static>) {
        self.preview_cleanup = Some(cleanup);
    }

    /// 清空撤销/重做栈；打开或新建文档时调用。
    pub fn clear_history(&mut self) -> ContractResult<()> {
        self.cancel_operation()?;
        self.stack.clear();
        Ok(())
    }

    /// 打开或新建文档后的会话重置：清历史、选择集、版本号；保留已登记工具与当前工具。
    pub fn reset_for_document(&mut self) -> ContractResult<()> {
        self.clear_history()?;
        self.selection.clear();
        self.changes.reset();
        Ok(())
    }

    /// 撤销栈长度。
    #[must_use]
    pub fn undo_count(&self) -> usize {
        self.stack.undo_count()
    }

    /// 重做栈长度。
    #[must_use]
    pub fn redo_count(&self) -> usize {
        self.stack.redo_count()
    }

    /// 下一条撤销命令名。
    #[must_use]
    pub fn undo_name(&self) -> Option<&str> {
        self.stack.undo_name()
    }

    /// 下一条重做命令名。
    #[must_use]
    pub fn redo_name(&self) -> Option<&str> {
        self.stack.redo_name()
    }

    /// 标记一类数据发生变化。
    pub fn mark_changed(&mut self, what: Changed) {
        self.changes.mark_changed(what);
    }

    /// 读取一类数据的版本号。
    #[must_use]
    pub fn version(&self, what: Changed) -> u64 {
        self.changes.version(what)
    }

    /// 当前版本集合的接收方游标。
    #[must_use]
    pub fn change_cursor(&self) -> ChangeCursor {
        self.changes.cursor()
    }

    /// 编辑器预设。
    #[must_use]
    pub const fn presets(&self) -> &EditorPresets {
        &self.presets
    }

    fn cancel_preview(&mut self) {
        self.preview_pending = false;
        if let Some(mut cleanup) = self.preview_cleanup.take() {
            cleanup();
        }
    }
}

impl<D: Document + Clone + ?Sized> Editor<D> {
    /// 提交一条带文档上下文的命令。
    ///
    /// 命令先在文档副本上执行；失败时原文档不变、撤销栈不变。成功后副本替换原文档，
    /// 并按合并键和策略入栈。
    pub fn commit(&mut self, doc: &mut D, mut command: EditorCommand<D>) -> ContractResult<()> {
        if command.merge_key().is_none() {
            if let Some(key) = self.active_merge_key.take() {
                command = command.with_merge_key(key);
            }
        } else {
            self.active_merge_key = None;
        }

        let mut candidate = doc.clone();
        let result = {
            let mut ctx = EditContext::new(
                &mut candidate,
                &self.selection,
                self.tool.current(),
                &mut self.changes,
            );
            command.apply_initial(&mut ctx)
        };

        self.cancel_preview();

        if let Err(error) = result {
            return Err(error);
        }

        *doc = candidate;
        self.stack.push_context(command);
        Ok(())
    }

    /// 提交一条状态自有的契约命令。
    ///
    /// 合并键来自 [`Editor::begin_operation`]；契约命令自己持有数据或句柄。
    pub fn push_contract(
        &mut self,
        doc: &mut D,
        command: Box<dyn Command>,
    ) -> ContractResult<()> {
        let key = self.active_merge_key.take();
        let candidate = doc.clone();
        let mut entry = contract_entry(command, key);
        let result = entry.apply();
        self.cancel_preview();

        if let Err(error) = result {
            return Err(error);
        }

        *doc = candidate;
        self.stack.push_contract(entry);
        Ok(())
    }

    /// 撤销栈顶命令；无历史时返回 `false`。
    ///
    /// 撤销闭包失败时，文档恢复到执行撤销前的副本，命令仍保留在栈顶。
    pub fn undo(&mut self, doc: &mut D) -> ContractResult<bool> {
        let mut candidate = doc.clone();
        let result = {
            let mut ctx = EditContext::new(
                &mut candidate,
                &self.selection,
                self.tool.current(),
                &mut self.changes,
            );
            self.stack.undo(&mut ctx)
        };

        match result {
            Ok(changed) => {
                if changed {
                    *doc = candidate;
                }
                Ok(changed)
            }
            Err(error) => {
                *doc = candidate;
                Err(error)
            }
        }
    }

    /// 重做栈顶命令；无历史时返回 `false`。
    ///
    /// 重做失败时文档恢复到重做前状态，命令仍保留在重做栈顶。
    pub fn redo(&mut self, doc: &mut D) -> ContractResult<bool> {
        let mut candidate = doc.clone();
        let result = {
            let mut ctx = EditContext::new(
                &mut candidate,
                &self.selection,
                self.tool.current(),
                &mut self.changes,
            );
            self.stack.redo(&mut ctx)
        };

        match result {
            Ok(changed) => {
                if changed {
                    *doc = candidate;
                }
                Ok(changed)
            }
            Err(error) => {
                *doc = candidate;
                Err(error)
            }
        }
    }
}
