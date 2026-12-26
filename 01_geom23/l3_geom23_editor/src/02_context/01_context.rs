// 代码风格鸿蒙化
// USD 未涉及：编辑上下文只转发文档、选择、工具与版本变化，不直接处理 USD 序列化。
//! 编辑上下文：命令与工具访问编辑状态的**唯一**入口（`编辑.md` §9）。
//!
//! # 提供什么（逐条对应 §9 的表）
//!
//! | 内容 | 这里的入口 | 权限 |
//! | --- | --- | --- |
//! | 当前文档 | [`EditContext::document`] / [`EditContext::document_mut`] | 读写 |
//! | 选择集 | [`EditContext::selection`] | 只读 |
//! | 当前工具 | [`EditContext::tool`] | 只读 |
//! | 标记变化 | [`EditContext::mark_changed`] | 只写变化项 |
//!
//! # 生命周期：命令结束即失效
//!
//! §9 末句「命令执行结束后上下文即失效，不能保存留待以后使用」由借用表达：
//! 上下文只持 `&mut` / `&` 引用、不带 `'static`，命令拿到的是一段借用的作用域，
//! 想让它在命令结束后还活着，编译器会先拦住。
//!
//! # 标记变化为什么是 trait 而不是字段
//!
//! 版本号与「按版本更新」由 [`crate::sync::ChangeVersions`] 实现；
//! 一期测试里的收集器仍可作为最小 [`ChangeSink`]。

use geom23_contracts::document::{Document, DocumentId, DocumentState};
use geom23_contracts::edit::Command;

use crate::selection_state::SelectionState;

/// 变化类别（`编辑.md` §8「每类变化各有一个版本号」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Changed {
    /// 文档数据本身。
    Document,
    /// 图层结构。
    Layers,
    /// 对象树。
    Objects,
    /// 选择集。
    Selection,
    /// 当前工具。
    Tool,
}

impl Changed {
    /// 类别名（错误文案与界面显示用）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Layers => "layers",
            Self::Objects => "objects",
            Self::Selection => "selection",
            Self::Tool => "tool",
        }
    }

    /// 版本数组中的固定下标；顺序必须与 [`Self::as_str`] 一致。
    pub const fn index(self) -> usize {
        match self {
            Self::Document => 0,
            Self::Layers => 1,
            Self::Objects => 2,
            Self::Selection => 3,
            Self::Tool => 4,
        }
    }
}

/// 变化广播的接收方（三期 `sync` 实现；期一用测试里的收集器验证转发）。
pub trait ChangeSink {
    /// 某一类变化发生了一次。
    fn mark_changed(&mut self, what: Changed);
}

/// 命令与工具的编辑上下文（`编辑.md` §9）。
///
/// `D` 是具体文档类型。命令闭包需要访问 2D / 3D 的图层树、场景树等具体能力时，
/// 使用 `EditContext<'_, Document2d>` 或 `EditContext<'_, Document3d>`；只依赖契约的
/// 状态自有命令可以继续实现 [`geom23_contracts::edit::Command`]，不经过具体文档泛型。
pub struct EditContext<'a, D: ?Sized = dyn Document> {
    document: &'a mut D,
    selection: &'a SelectionState,
    tool: &'a str,
    changes: &'a mut dyn ChangeSink,
}

impl<'a, D: ?Sized + Document> EditContext<'a, D> {
    /// 由上层（`Editor::commit`、`Editor::undo` 等）装配。
    pub fn new(
        document: &'a mut D,
        selection: &'a SelectionState,
        tool: &'a str,
        changes: &'a mut dyn ChangeSink,
    ) -> Self {
        Self {
            document,
            selection,
            tool,
            changes,
        }
    }

    /// 当前文档（只读）。
    pub fn document(&self) -> &D {
        self.document
    }

    /// 当前文档（读写）。改完数据要自己调 [`Self::mark_changed`]。
    pub fn document_mut(&mut self) -> &mut D {
        self.document
    }

    /// 当前文档标识（省得每处都 `document().id()`）。
    pub fn document_id(&self) -> DocumentId {
        self.document.id()
    }

    /// 当前文档状态（`Clean` / `Dirty` / `ReadOnly` / `Closing`）。
    pub fn document_state(&self) -> DocumentState {
        self.document.state()
    }

    /// 选择集（只读，§9：命令按它决定作用对象）。
    pub fn selection(&self) -> &SelectionState {
        self.selection
    }

    /// 当前工具（只读，§9）。
    pub fn tool(&self) -> &str {
        self.tool
    }

    /// 标记某类变化（§9「修改文档后调用」）。
    pub fn mark_changed(&mut self, what: Changed) {
        self.changes.mark_changed(what);
    }

    /// 转发契约 `Document::push`（共享命令栈由 `Editor` 持有，文档只做转发）。
    pub fn push(&mut self, command: Box<dyn Command>) -> geom23_contracts::error::Result<()> {
        self.document.push(command)?;
        Ok(())
    }

    /// 转发契约 `Document::undo`；无历史返回 `false`。
    pub fn undo(&mut self) -> geom23_contracts::error::Result<bool> {
        self.document.undo()
    }

    /// 转发契约 `Document::redo`；无历史返回 `false`。
    pub fn redo(&mut self) -> geom23_contracts::error::Result<bool> {
        self.document.redo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::document::CloseChoice;
    use geom23_contracts::edit::MergePolicy;
    use geom23_contracts::selection::SelectionMode;

    use crate::selection::{ElementMode, NodeRef, SelectItem};

    /// 只记调用次数的最小文档实现（本期不实现真文档，3d/2d 各自实现契约 `Document`）。
    struct FakeDocument {
        id: DocumentId,
        state: DocumentState,
        pushes: usize,
        undos: usize,
        redos: usize,
    }

    impl FakeDocument {
        fn new() -> Self {
            Self {
                id: DocumentId(1),
                state: DocumentState::Clean,
                pushes: 0,
                undos: 0,
                redos: 0,
            }
        }
    }

    impl Document for FakeDocument {
        fn id(&self) -> DocumentId {
            self.id
        }

        fn state(&self) -> DocumentState {
            self.state
        }

        fn is_dirty(&self) -> bool {
            self.state == DocumentState::Dirty
        }

        fn mark_clean(&mut self) {
            self.state = DocumentState::Clean;
        }

        fn request_close(&mut self) -> Option<CloseChoice> {
            self.is_dirty().then_some(CloseChoice::Save)
        }

        fn push(
            &mut self,
            _command: Box<dyn Command>,
        ) -> geom23_contracts::error::Result<()> {
            self.pushes += 1;
            self.state = DocumentState::Dirty;
            Ok(())
        }

        fn undo(&mut self) -> geom23_contracts::error::Result<bool> {
            if self.undos == 0 {
                return Ok(false);
            }
            self.undos -= 1;
            Ok(true)
        }

        fn redo(&mut self) -> geom23_contracts::error::Result<bool> {
            if self.redos == 0 {
                return Ok(false);
            }
            self.redos -= 1;
            Ok(true)
        }
    }

    /// 收集变化项（三期 `sync` 的替身）。
    #[derive(Default)]
    struct Recorder {
        seen: Vec<Changed>,
    }

    impl ChangeSink for Recorder {
        fn mark_changed(&mut self, what: Changed) {
            self.seen.push(what);
        }
    }

    #[test]
    fn context_exposes_document_selection_tool_and_forwards_changes() {
        let mut doc = FakeDocument::new();
        let mut selection = SelectionState::new();
        let object = SelectItem::Object(NodeRef::new(DocumentId(1), 4));
        selection.select(SelectionMode::Replace, [object]).unwrap();
        let mut recorder = Recorder::default();

        {
            let mut ctx = EditContext::new(&mut doc, &selection, "move", &mut recorder);
            assert_eq!(ctx.document_id(), DocumentId(1));
            assert_eq!(ctx.document_state(), DocumentState::Clean);
            assert_eq!(ctx.tool(), "move");
            assert_eq!(ctx.selection().items(), &[object]);
            assert_eq!(ctx.selection().mode(), ElementMode::Object);

            assert!(!ctx.undo().unwrap(), "空历史返回 false");
            ctx.mark_changed(Changed::Objects);
            ctx.mark_changed(Changed::Selection);
        }

        assert_eq!(selection.len(), 1, "上下文只读选择集，不会改它");
        assert_eq!(recorder.seen, vec![Changed::Objects, Changed::Selection]);
        assert_eq!(doc.state, DocumentState::Clean, "只标记不落盘");
    }

    /// 最小命令：只用来验证 `push` 的转发（命令内容归期二）。
    struct Tick;

    impl Command for Tick {
        fn label(&self) -> &str {
            "tick"
        }

        fn apply(&mut self) -> geom23_contracts::error::Result<()> {
            Ok(())
        }

        fn undo(&mut self) {}

        fn merge_policy(&self) -> MergePolicy {
            MergePolicy::Never
        }
    }

    #[test]
    fn document_writes_go_through_the_contract_document_and_dirty_follows_it() {
        let mut doc = FakeDocument::new();
        let selection = SelectionState::new();
        let mut recorder = Recorder::default();
        {
            let mut ctx = EditContext::new(&mut doc, &selection, "select", &mut recorder);
            assert!(
                ctx.document_mut().request_close().is_none(),
                "干净文档可直接关"
            );
            ctx.push(Box::new(Tick)).unwrap();
            assert!(ctx.document().is_dirty(), "push 之后文档变脏");
            assert_eq!(ctx.document_mut().request_close(), Some(CloseChoice::Save));
            assert!(!ctx.undo().unwrap(), "撤销历史归文档侧，空历史返回 false");
            ctx.document_mut().mark_clean();
            assert!(!ctx.document().is_dirty());
        }
        assert_eq!(doc.pushes, 1, "push 真的转发到了文档");
        assert!(
            recorder.seen.is_empty(),
            "写文档不会自己广播，命令要显式标记"
        );
    }

    #[test]
    fn changed_names_are_stable() {
        assert_eq!(Changed::Document.as_str(), "document");
        assert_eq!(Changed::Layers.as_str(), "layers");
        assert_eq!(Changed::Objects.as_str(), "objects");
        assert_eq!(Changed::Selection.as_str(), "selection");
        assert_eq!(Changed::Tool.as_str(), "tool");
    }
}
