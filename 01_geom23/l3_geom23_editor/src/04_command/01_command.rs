// 代码风格鸿蒙化
// USD 未涉及：本模块只保存编辑器撤销/重做命令，不直接读写 USD 场景。
//! 命令、合并、撤销栈与容量策略（`编辑.md` §7、§14）。
//!
//! # 两种命令形态
//!
//! 1. **状态自有命令**：实现契约 [`Command`]，命令内部持有状态句柄、快照或闭包，
//!    `apply` / `undo` 不需要文档参数。共享栈可直接保存 `Box<dyn Command>`，
//!    并调用契约规定的 [`Command::merge_from`]。
//! 2. **需要文档上下文的命令**：2D / 3D 的 pipeline 命令要访问具体文档的图层树、
//!    场景树或选择状态，因此使用 [`EditorCommand`]。它的 apply/undo 接收
//!    [`EditContext<'_, D>`]，由 `Editor` 在具体文档上装配。
//!
//! 契约 `Command::apply(&mut self)` 没有上下文参数，是因为契约假设命令自己持有可变状态。
//! 对 L4 中「一次操作同时改文档结构、场景、版本号」的命令，强行把所有句柄搬进命令会产生
//! 大量生命周期与共享借用；因此本层增加带上下文的闭包命令。它与契约共享
//! `label / merge_key / merge_policy` 语义，且状态自有的契约命令仍可直接入栈。
//!
//! # 合并与失败
//!
//! - 同一连续操作、相同 `merge_key` 且合并策略允许时，多条上下文命令的正向步骤和逆向步骤
//!   分别组合；撤销时按逆序执行，重做时按正序执行。
//! - 新命令成功提交后清空重做栈。
//! - 提交失败时不写入撤销栈；`Editor` 先在文档副本上执行，原文档保持操作前状态。
//! - 撤销/重做遇到具体文档操作错误时，命令仍留在对应栈顶，不静默丢历史。

use geom23_contracts::edit::{Command, MergePolicy};
use geom23_contracts::error::Result as ContractResult;

use crate::context::EditContext;

/// 上下文命令的执行闭包。
pub type ContextApply<D> =
    Box<dyn for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static>;

/// 上下文命令的撤销闭包。
pub type ContextUndo<D> =
    Box<dyn for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static>;

/// 一条可合并的编辑器命令；apply/undo 都能访问具体文档上下文。
pub struct EditorCommand<D: ?Sized> {
    label: String,
    merge_key: Option<String>,
    merge_policy: MergePolicy,
    apply_steps: Vec<ContextApply<D>>,
    undo_steps: Vec<ContextUndo<D>>,
}

impl<D: ?Sized> EditorCommand<D> {
    /// 新建命令。
    ///
    /// `apply` 只在首次提交时执行；之后重做会再次执行全部已合并的 apply 步骤。
    /// `undo` 按合并步骤的逆序执行，因此每条逆向闭包只需要恢复自己那一步的旧值。
    pub fn new<F, U>(label: impl Into<String>, apply: F, undo: U) -> Self
    where
        F: for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static,
        U: for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static,
    {
        Self {
            label: label.into(),
            merge_key: None,
            merge_policy: MergePolicy::Never,
            apply_steps: vec![Box::new(apply)],
            undo_steps: vec![Box::new(undo)],
        }
    }

    /// 设置合并键；设置后默认允许同键命令合并。
    #[must_use]
    pub fn with_merge_key(mut self, key: impl Into<String>) -> Self {
        self.merge_key = Some(key.into());
        if self.merge_policy == MergePolicy::Never {
            self.merge_policy = MergePolicy::Always;
        }
        self
    }

    /// 显式设置契约合并策略。
    #[must_use]
    pub fn with_merge_policy(mut self, policy: MergePolicy) -> Self {
        self.merge_policy = policy;
        self
    }

    /// 命令显示名。
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// 合并键。
    #[must_use]
    pub fn merge_key(&self) -> Option<&str> {
        self.merge_key.as_deref()
    }

    /// 合并策略。
    #[must_use]
    pub const fn merge_policy(&self) -> MergePolicy {
        self.merge_policy
    }

    /// 把另一条同键上下文命令并入自身。
    pub(crate) fn merge_with(&mut self, mut next: Self) {
        self.apply_steps.append(&mut next.apply_steps);
        self.undo_steps.append(&mut next.undo_steps);
    }

    pub(crate) fn apply_initial(&mut self, ctx: &mut EditContext<'_, D>) -> ContractResult<()> {
        (self.apply_steps[0])(ctx)
    }

    pub(crate) fn undo_all(&mut self, ctx: &mut EditContext<'_, D>) -> ContractResult<()> {
        for undo in self.undo_steps.iter_mut().rev() {
            undo(ctx)?;
        }
        Ok(())
    }

    pub(crate) fn redo_all(&mut self, ctx: &mut EditContext<'_, D>) -> ContractResult<()> {
        for apply in &mut self.apply_steps {
            apply(ctx)?;
        }
        Ok(())
    }
}

impl ContractEntry {
    pub(crate) fn apply(&mut self) -> ContractResult<()> {
        self.command.apply()
    }
}

/// 契约 [`Command`] 的栈内条目；额外保存编辑器合并键。
pub(crate) struct ContractEntry {
    label: String,
    merge_key: Option<String>,
    merge_policy: MergePolicy,
    command: Box<dyn Command>,
}

enum StoredCommand<D: ?Sized> {
    Context(EditorCommand<D>),
    Contract(ContractEntry),
}

impl<D: ?Sized> StoredCommand<D> {
    fn label(&self) -> &str {
        match self {
            Self::Context(command) => command.label(),
            Self::Contract(entry) => &entry.label,
        }
    }

    fn merge_key(&self) -> Option<&str> {
        match self {
            Self::Context(command) => command.merge_key(),
            Self::Contract(entry) => entry.merge_key.as_deref(),
        }
    }

    fn merge_policy(&self) -> MergePolicy {
        match self {
            Self::Context(command) => command.merge_policy(),
            Self::Contract(entry) => entry.merge_policy,
        }
    }
}

/// 共享撤销/重做栈。
///
/// 每个 2D / 3D 文档只有一个 [`CommandStack`]（由 [`crate::Editor`] 持有），
/// 不在 `Document2d` / `Document3d` 内另建第二份。
pub struct CommandStack<D: ?Sized> {
    capacity: usize,
    undo: Vec<StoredCommand<D>>,
    redo: Vec<StoredCommand<D>>,
}

impl<D: ?Sized> CommandStack<D> {
    /// 按给定容量建栈；默认容量见 [`crate::preset::DEFAULT_UNDO_CAPACITY`]。
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// 撤销栈长度。
    #[must_use]
    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }

    /// 重做栈长度。
    #[must_use]
    pub fn redo_count(&self) -> usize {
        self.redo.len()
    }

    /// 下一条可撤销命令的显示名。
    #[must_use]
    pub fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(StoredCommand::label)
    }

    /// 下一条可重做命令的显示名。
    #[must_use]
    pub fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(StoredCommand::label)
    }

    /// 清空撤销与重做栈；打开或新建文档时调用。
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// 修改容量；缩小容量时立即丢弃最早的命令。
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        self.enforce_capacity();
    }

    /// 当前容量。
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub(crate) fn push_context(&mut self, command: EditorCommand<D>) {
        if self.can_merge_context(&command) {
            if let Some(StoredCommand::Context(top)) = self.undo.last_mut() {
                top.merge_with(command);
                self.redo.clear();
                return;
            }
        }

        self.undo.push(StoredCommand::Context(command));
        self.enforce_capacity();
        self.redo.clear();
    }

    pub(crate) fn push_contract(&mut self, mut entry: ContractEntry) {
        let can_merge = self.can_merge_contract(&entry);
        if can_merge {
            if let Some(StoredCommand::Contract(top)) = self.undo.last_mut() {
                if top.command.merge_from(&mut *entry.command) {
                    self.redo.clear();
                    return;
                }
            }
        }

        self.undo.push(StoredCommand::Contract(entry));
        self.enforce_capacity();
        self.redo.clear();
    }

    pub(crate) fn undo(
        &mut self,
        ctx: &mut EditContext<'_, D>,
    ) -> ContractResult<bool> {
        let result = {
            let Some(entry) = self.undo.last_mut() else {
                return Ok(false);
            };
            match entry {
                StoredCommand::Context(command) => command.undo_all(ctx),
                StoredCommand::Contract(entry) => {
                    entry.command.undo();
                    Ok(())
                }
            }
        };

        if let Err(error) = result {
            return Err(error);
        }

        if let Some(entry) = self.undo.pop() {
            self.redo.push(entry);
        }
        Ok(true)
    }

    pub(crate) fn redo(
        &mut self,
        ctx: &mut EditContext<'_, D>,
    ) -> ContractResult<bool> {
        let result = {
            let Some(entry) = self.redo.last_mut() else {
                return Ok(false);
            };
            match entry {
                StoredCommand::Context(command) => command.redo_all(ctx),
                StoredCommand::Contract(entry) => entry.command.apply(),
            }
        };

        if let Err(error) = result {
            return Err(error);
        }

        if let Some(entry) = self.redo.pop() {
            self.undo.push(entry);
        }
        Ok(true)
    }

    fn can_merge_context(&self, next: &EditorCommand<D>) -> bool {
        let Some(key) = next.merge_key() else {
            return false;
        };
        let Some(top) = self.undo.last() else {
            return false;
        };
        if top.merge_key() != Some(key) {
            return false;
        }
        !matches!(top.merge_policy(), MergePolicy::Never)
    }

    fn can_merge_contract(&self, next: &ContractEntry) -> bool {
        let Some(key) = next.merge_key.as_deref() else {
            return false;
        };
        let Some(top) = self.undo.last() else {
            return false;
        };
        if top.merge_key() != Some(key) {
            return false;
        }
        !matches!(next.merge_policy, MergePolicy::Never)
    }

    fn enforce_capacity(&mut self) {
        if self.capacity == 0 {
            self.undo.clear();
            return;
        }
        if self.undo.len() > self.capacity {
            let excess = self.undo.len() - self.capacity;
            self.undo.drain(0..excess);
        }
    }
}

/// 构造契约命令的栈内条目；合并键来自当前操作或命令自身的元数据。
pub(crate) fn contract_entry(
    command: Box<dyn Command>,
    merge_key: Option<String>,
) -> ContractEntry {
    ContractEntry {
        label: command.label().to_string(),
        merge_key,
        merge_policy: command.merge_policy(),
        command,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::Changed;
    use crate::selection_state::SelectionState;
    use crate::sync::ChangeVersions;

    /// 只保存一个数值的最小文档；命令测试不经过真实图层树。
    #[derive(Clone, Debug)]
    struct CounterDoc {
        value: i32,
    }

    impl CounterDoc {
        fn new(value: i32) -> Self {
            Self { value }
        }
    }

    impl geom23_contracts::document::Document for CounterDoc {
        fn id(&self) -> geom23_contracts::document::DocumentId {
            geom23_contracts::document::DocumentId(1)
        }

        fn state(&self) -> geom23_contracts::document::DocumentState {
            geom23_contracts::document::DocumentState::Clean
        }

        fn is_dirty(&self) -> bool {
            false
        }

        fn mark_clean(&mut self) {}

        fn request_close(
            &mut self,
        ) -> Option<geom23_contracts::document::CloseChoice> {
            None
        }

        fn push(
            &mut self,
            _command: Box<dyn Command>,
        ) -> geom23_contracts::error::Result<()> {
            Ok(())
        }

        fn undo(&mut self) -> geom23_contracts::error::Result<bool> {
            Ok(false)
        }

        fn redo(&mut self) -> geom23_contracts::error::Result<bool> {
            Ok(false)
        }
    }

    fn context<'a>(
        doc: &'a mut CounterDoc,
        selection: &'a SelectionState,
        changes: &'a mut ChangeVersions,
    ) -> EditContext<'a, CounterDoc> {
        EditContext::new(doc, selection, "test", changes)
    }

    fn set_value(
        value: i32,
        previous: i32,
        key: Option<&'static str>,
    ) -> EditorCommand<CounterDoc> {
        let mut command = EditorCommand::new(
            format!("set-{value}"),
            move |ctx: &mut EditContext<'_, CounterDoc>| {
                ctx.document_mut().value = value;
                Ok(())
            },
            move |ctx: &mut EditContext<'_, CounterDoc>| {
                ctx.document_mut().value = previous;
                Ok(())
            },
        );
        if let Some(key) = key {
            command = command.with_merge_key(key);
        }
        command
    }

    #[test]
    fn fifty_same_key_steps_merge_into_one_undo_entry() {
        let mut stack = CommandStack::<CounterDoc>::new(100);
        let mut doc = CounterDoc::new(0);
        let selection = SelectionState::new();
        let mut changes = ChangeVersions::new();

        for value in 1..=50 {
            let command = set_value(value, value - 1, Some("slider"));
            assert_eq!(command.apply_steps.len(), 1);
            stack.push_context(command);
        }

        assert_eq!(stack.undo_count(), 1);
        assert_eq!(stack.undo_name(), Some("set-50"));

        let mut ctx = context(&mut doc, &selection, &mut changes);
        assert!(stack.undo(&mut ctx).unwrap());
        assert_eq!(doc.value, 0);
    }

    #[test]
    fn undo_and_redo_restore_each_command_in_order() {
        let mut stack = CommandStack::<CounterDoc>::new(100);
        let mut doc = CounterDoc::new(0);
        let selection = SelectionState::new();
        let mut changes = ChangeVersions::new();

        stack.push_context(set_value(1, 0, None));
        stack.push_context(set_value(2, 1, None));

        assert!(stack.undo(&mut context(&mut doc, &selection, &mut changes)).unwrap());
        assert_eq!(doc.value, 1);
        assert!(stack.undo(&mut context(&mut doc, &selection, &mut changes)).unwrap());
        assert_eq!(doc.value, 0);

        assert!(stack.redo(&mut context(&mut doc, &selection, &mut changes)).unwrap());
        assert_eq!(doc.value, 1);
        assert!(stack.redo(&mut context(&mut doc, &selection, &mut changes)).unwrap());
        assert_eq!(doc.value, 2);
        assert_eq!(stack.redo_count(), 0);
    }

    #[test]
    fn capacity_drops_the_earliest_command() {
        let mut stack = CommandStack::<CounterDoc>::new(100);
        for value in 1..=101 {
            stack.push_context(set_value(value, value - 1, None));
        }

        assert_eq!(stack.undo_count(), 100);
        assert_eq!(stack.undo_name(), Some("set-101"));

        let mut doc = CounterDoc::new(101);
        let selection = SelectionState::new();
        let mut changes = ChangeVersions::new();
        let mut ctx = context(&mut doc, &selection, &mut changes);

        for _ in 0..100 {
            assert!(stack.undo(&mut ctx).unwrap());
        }
        // 第 1 步已被容量丢弃；连续撤销到第 2 步的逆操作，值停在 1。
        assert_eq!(doc.value, 1);
        assert_eq!(stack.undo_count(), 0);
    }

    #[test]
    fn new_command_clears_redo_stack() {
        let mut stack = CommandStack::<CounterDoc>::new(100);
        let mut doc = CounterDoc::new(0);
        let selection = SelectionState::new();
        let mut changes = ChangeVersions::new();

        stack.push_context(set_value(1, 0, None));
        let mut ctx = context(&mut doc, &selection, &mut changes);
        assert!(stack.undo(&mut ctx).unwrap());
        assert_eq!(stack.redo_count(), 1);

        stack.push_context(set_value(3, 0, None));
        assert_eq!(stack.redo_count(), 0);
        assert_eq!(stack.undo_count(), 2);
    }

    #[test]
    fn undo_failure_keeps_command_on_stack() {
        let mut stack = CommandStack::<CounterDoc>::new(100);
        let mut doc = CounterDoc::new(0);
        let selection = SelectionState::new();
        let mut changes = ChangeVersions::new();
        stack.push_context(EditorCommand::new(
            "failing-undo",
            |_| Ok(()),
            |_| Err(geom23_contracts::error::ContractError::Backend("undo failed".into())),
        ));

        let mut ctx = context(&mut doc, &selection, &mut changes);
        let error = stack.undo(&mut ctx).unwrap_err();
        assert!(matches!(error, geom23_contracts::error::ContractError::Backend(_)));
        assert_eq!(stack.undo_count(), 1);
        assert_eq!(stack.redo_count(), 0);
    }

    #[test]
    fn contract_command_merge_uses_contract_merge_from() {
        #[derive(Default)]
        struct Mergeable {
            merged: u32,
        }

        impl Command for Mergeable {
            fn label(&self) -> &str {
                "mergeable"
            }

            fn apply(&mut self) -> ContractResult<()> {
                Ok(())
            }

            fn undo(&mut self) {}

            fn merge_policy(&self) -> MergePolicy {
                MergePolicy::Always
            }

            fn merge_from(&mut self, _next: &mut dyn Command) -> bool {
                self.merged += 1;
                true
            }
        }

        let mut stack = CommandStack::<CounterDoc>::new(100);
        let first = contract_entry(Box::new(Mergeable::default()), Some("k".into()));
        let second = contract_entry(Box::new(Mergeable::default()), Some("k".into()));
        stack.push_contract(first);
        stack.push_contract(second);
        assert_eq!(stack.undo_count(), 1);
    }

    #[test]
    fn changed_versions_are_available_through_context_sink() {
        let mut doc = CounterDoc::new(0);
        let selection = SelectionState::new();
        let mut versions = ChangeVersions::new();
        {
            let mut ctx = context(&mut doc, &selection, &mut versions);
            ctx.mark_changed(Changed::Layers);
        }
        assert_eq!(versions.version(Changed::Layers), 1);
    }
}
