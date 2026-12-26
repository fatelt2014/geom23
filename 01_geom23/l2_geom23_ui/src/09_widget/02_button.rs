//! `Button`：按钮（`ui.md` §6.1 的基础组件）。
//!
//! 按钮 = 一段文字 + 一个可点的圆角底。底色与圆角默认值来自主题
//! （[`crate::record::Recorder`] 在没给背景时用 `ColorRole::Accent`），
//! 本文件只给一套不依赖具体主题的内边距默认值。

use geom23_contracts::text::TextStyle;

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::geom::{Insets, InsetsLayoutExt};
use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind, TextRun};

/// 按钮默认内边距，逻辑单位。
pub const DEFAULT_PADDING: f32 = 8.0;

/// 按钮组件。
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// 标签文字。
    pub label: String,
    /// 标签样式。
    pub style: TextStyle,
    /// 通用属性。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl Button {
    /// 构造：内边距 [`DEFAULT_PADDING`]，其余取默认。
    pub fn new(label: impl Into<String>, style: TextStyle) -> Self {
        Self {
            label: label.into(),
            style,
            attrs: CommonAttrs::default().with_padding(Insets::all(DEFAULT_PADDING)),
            layout: LayoutSpec::default(),
        }
    }

    /// 换通用属性（会覆盖默认内边距）。
    pub fn with_attrs(mut self, attrs: CommonAttrs) -> Self {
        self.attrs = attrs;
        self
    }

    /// 换排布参数。
    pub fn with_layout(mut self, layout: LayoutSpec) -> Self {
        self.layout = layout;
        self
    }

    /// 挂到树上。
    pub fn build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId> {
        tree.insert_with(
            parent,
            NodeKind::Button,
            self.attrs,
            self.layout,
            Some(TextRun::new(self.label.clone(), self.style.clone())),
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
    fn button_is_focusable_and_has_default_padding() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Row).unwrap();
        let id = Button::new("确定", style())
            .build(&mut tree, Some(root))
            .unwrap();
        let node = tree.node(id).unwrap();
        assert_eq!(node.kind, NodeKind::Button);
        assert!(crate::focus::is_focusable(node.kind));
        assert_eq!(node.attrs.padding, Insets::all(DEFAULT_PADDING));
        assert_eq!(node.text.as_ref().unwrap().text, "确定");
    }
}
