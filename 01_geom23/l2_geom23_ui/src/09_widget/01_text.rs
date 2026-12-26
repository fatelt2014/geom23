//! `Text`：一段文字（`ui.md` §6.1 的基础组件）。
//!
//! 只声明「什么内容、什么样式、什么属性」，节点落到树上后由 [`crate::measure`] 经契约
//! `text::TextMeasure` 量、由 [`crate::record`] 出 [`crate::op::DrawOp::Text`]。
//! 字形与断行不在这里（`geom23_text`）。

use geom23_contracts::text::TextStyle;

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind, TextRun};

/// 文字组件。
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// 文本内容。
    pub content: String,
    /// 样式。
    pub style: TextStyle,
    /// 通用属性。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl Text {
    /// 构造：只给内容与样式，属性与排布参数取默认。
    pub fn new(content: impl Into<String>, style: TextStyle) -> Self {
        Self {
            content: content.into(),
            style,
            attrs: CommonAttrs::default(),
            layout: LayoutSpec::default(),
        }
    }

    /// 换通用属性。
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
            NodeKind::Text,
            self.attrs,
            self.layout,
            Some(TextRun::new(self.content.clone(), self.style.clone())),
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
    fn text_builds_a_leaf_node_with_its_run() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let id = Text::new("标题", style())
            .build(&mut tree, Some(root))
            .unwrap();
        let node = tree.node(id).unwrap();
        assert_eq!(node.kind, NodeKind::Text);
        assert_eq!(node.text.as_ref().unwrap().text, "标题");
        assert_eq!(node.text.as_ref().unwrap().style.size, 14.0);
    }
}
