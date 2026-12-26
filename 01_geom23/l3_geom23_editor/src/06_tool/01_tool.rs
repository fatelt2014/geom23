// 代码风格鸿蒙化
// USD 未涉及：本模块只保存编辑器工具元数据、当前工具与切换生命周期，不读写 USD。
//! 工具登记与切换（`编辑.md` §6、§15 期四）。
//!
//! 本层不实现工具算法。`ToolInfo` 只保存 UI 与快捷键需要的元数据；2D / 3D 工具流程
//! 仍由对应 L4 层实现。切换工具时，[`ToolRegistry`] 只负责工具状态，真正的预览清理由
//! [`crate::Editor::set_tool`] 调用当前操作的取消回调，并通过 [`ToolLifecycle`]
//! 通知旧工具结束、新工具开始。选择集不会因切换而清空。

use crate::error::EditError;

/// 工具的静态展示信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolInfo {
    /// 稳定标识，例如 `move`、`rect-select`、`object-select`。
    pub id: String,
    /// 界面显示名。
    pub name: String,
    /// 鼠标光标标识；由 UI 层映射成具体光标资源。
    pub cursor: Option<String>,
    /// 快捷键或组合键显示文本，例如 `V`、`Ctrl+Z`。
    pub shortcut: Option<String>,
}

impl ToolInfo {
    /// 新建最小工具信息；光标和快捷键可继续链式设置。
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            cursor: None,
            shortcut: None,
        }
    }

    /// 设置光标标识。
    #[must_use]
    pub fn with_cursor(mut self, cursor: impl Into<String>) -> Self {
        self.cursor = Some(cursor.into());
        self
    }

    /// 设置快捷键显示文本。
    #[must_use]
    pub fn with_shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

/// 工具切换生命周期接收方；由 2D / 3D 工具会话实现。
pub trait ToolLifecycle {
    /// 旧工具被切换结束；参数是旧工具标识。
    fn on_tool_end(&mut self, old_id: &str);

    /// 新工具开始；参数是新工具标识。
    fn on_tool_start(&mut self, new_id: &str);
}

/// 工具登记表与当前工具标识。
#[derive(Clone, Debug, Default)]
pub struct ToolRegistry {
    tools: Vec<ToolInfo>,
    current: Option<String>,
}

impl ToolRegistry {
    /// 新建空登记表，默认没有当前工具。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一个工具；相同标识重复登记返回错误，不覆盖已有元数据。
    pub fn register(&mut self, info: ToolInfo) -> Result<(), EditError> {
        if self.tools.iter().any(|tool| tool.id == info.id) {
            return Err(EditError::DuplicateTool { id: info.id });
        }
        self.tools.push(info);
        Ok(())
    }

    /// 切换当前工具；未登记的标识不会改变当前状态。
    pub fn set_current(&mut self, id: &str) -> Result<(), EditError> {
        if !self.contains(id) {
            return Err(EditError::UnknownTool { id: id.to_string() });
        }
        self.current = Some(id.to_string());
        Ok(())
    }

    /// 当前工具标识；未设置时返回空字符串，避免上层到处处理 `Option`。
    #[must_use]
    pub fn current(&self) -> &str {
        self.current.as_deref().unwrap_or("")
    }

    /// 当前工具的完整信息；未设置或登记信息缺失时返回 `None`。
    #[must_use]
    pub fn current_info(&self) -> Option<&ToolInfo> {
        self.current.as_deref().and_then(|id| self.info(id))
    }

    /// 按标识取工具信息。
    #[must_use]
    pub fn info(&self, id: &str) -> Option<&ToolInfo> {
        self.tools.iter().find(|tool| tool.id == id)
    }

    /// 已登记工具列表（按登记顺序）。
    #[must_use]
    pub fn tools(&self) -> &[ToolInfo] {
        &self.tools
    }

    /// 是否登记了指定工具。
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.tools.iter().any(|tool| tool.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_query_keep_order_and_metadata() {
        let mut registry = ToolRegistry::new();
        registry
            .register(ToolInfo::new("move", "移动")
                .with_cursor("move")
                .with_shortcut("V"))
            .unwrap();
        registry
            .register(ToolInfo::new("select", "选择").with_shortcut("S"))
            .unwrap();

        assert_eq!(registry.tools().len(), 2);
        let move_tool = registry.info("move").unwrap();
        assert_eq!(move_tool.name, "移动");
        assert_eq!(move_tool.cursor.as_deref(), Some("move"));
        assert_eq!(move_tool.shortcut.as_deref(), Some("V"));
        assert_eq!(registry.current(), "");
    }

    #[test]
    fn duplicate_registration_and_unknown_switch_are_rejected() {
        let mut registry = ToolRegistry::new();
        let tool = ToolInfo::new("move", "移动");
        registry.register(tool.clone()).unwrap();

        assert!(matches!(
            registry.register(tool),
            Err(EditError::DuplicateTool { id }) if id == "move"
        ));
        assert!(matches!(
            registry.set_current("missing"),
            Err(EditError::UnknownTool { id }) if id == "missing"
        ));
        assert_eq!(registry.current(), "", "失败切换不得改变当前工具");

        registry.set_current("move").unwrap();
        assert_eq!(registry.current(), "move");
    }
}
