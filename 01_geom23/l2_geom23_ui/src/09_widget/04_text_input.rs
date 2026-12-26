//! `TextInput`：输入框（`ui.md` §6.1 的基础组件）。
//!
//! 组件只带「当前值 + 占位符 + 样式」；获得焦点后请求软键盘的判据在
//! [`crate::focus::FocusChain::requests_keyboard`]，软键盘本身归 `geom23_platform` 的 `ime`
//! （五期，见 lib.rs 交接提醒）。
//!
//! TODO(五期)：候选窗锚点（契约 `ime::ImeHost::set_candidate_anchor`）要等 IME 接通后
//! 按本组件的行盒位置上报。

use geom23_contracts::text::TextStyle;

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::geom::{Insets, InsetsLayoutExt};
use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind, TextRun};

/// 输入框默认内边距，逻辑单位。
pub const DEFAULT_PADDING: f32 = 6.0;

/// 输入框组件。
#[derive(Clone, Debug, PartialEq)]
pub struct TextInput {
    /// 当前值；为空时显示占位符。
    pub value: String,
    /// 占位符。
    pub placeholder: String,
    /// 文字样式。
    pub style: TextStyle,
    /// 通用属性。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl TextInput {
    /// 构造：值默认为空。
    pub fn new(placeholder: impl Into<String>, style: TextStyle) -> Self {
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            style,
            attrs: CommonAttrs::default().with_padding(Insets::all(DEFAULT_PADDING)),
            layout: LayoutSpec::default(),
        }
    }

    /// 设当前值。
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    /// 换通用属性。
    pub fn with_attrs(mut self, attrs: CommonAttrs) -> Self {
        self.attrs = attrs;
        self
    }

    /// 要显示的文字：有值显示值，没值显示占位符。
    pub fn display_text(&self) -> &str {
        if self.value.is_empty() {
            &self.placeholder
        } else {
            &self.value
        }
    }

    /// 挂到树上。
    pub fn build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId> {
        tree.insert_with(
            parent,
            NodeKind::TextInput,
            self.attrs,
            self.layout,
            Some(TextRun::new(self.display_text(), self.style.clone())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> TextStyle {
        TextStyle::new(14.0, 400)
    }

    #[test]
    fn placeholder_shows_until_a_value_is_set() {
        let empty = TextInput::new("请输入", style());
        assert_eq!(empty.display_text(), "请输入");
        let filled = empty.clone().with_value("hello");
        assert_eq!(filled.display_text(), "hello");

        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let id = filled.build(&mut tree, Some(root)).unwrap();
        let node = tree.node(id).unwrap();
        assert_eq!(node.kind, NodeKind::TextInput);
        assert!(crate::focus::is_focusable(node.kind));
        assert_eq!(node.text.as_ref().unwrap().text, "hello");
    }
}
