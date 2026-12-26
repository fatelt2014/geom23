//! 焦点（`ui.md` §8 末条）：按声明顺序用键盘切换，输入框获得焦点后请求软键盘。
//!
//! 「按声明顺序」= 树的**前序**遍历：先父后子、子按声明顺序（[`ComponentTree::walk`] 同序）。
//! 可聚焦组件骨架期只有输入框与按钮（ArkUI 默认 `focusable` 的口径，其余组件要显式开）。
//!
//! TODO(五期)：软键盘本身在 `geom23_platform` 的 `ime`，本层只给出「该请求了」的判据
//! [`FocusChain::requests_keyboard`]。

use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind};

/// 声明序焦点链。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FocusChain {
    order: Vec<NodeId>,
    current: Option<usize>,
}

impl FocusChain {
    /// 按声明顺序收集可聚焦组件（前序）。
    pub fn build(tree: &ComponentTree, root: NodeId) -> Self {
        let mut order = Vec::new();
        let mut visit = |node: &crate::tree::UiNode| {
            if is_focusable(node.kind) {
                order.push(node.id);
            }
        };
        tree.walk(root, &mut visit);
        Self {
            order,
            current: None,
        }
    }

    /// 当前焦点组件。
    pub fn current(&self) -> Option<NodeId> {
        self.current
            .and_then(|index| self.order.get(index).copied())
    }

    /// 焦点链顺序（声明序）。
    pub fn order(&self) -> &[NodeId] {
        &self.order
    }

    /// 链上组件数。
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// 是否没有可聚焦组件。
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// 直接聚焦某个组件；不在链上返回 `false`。
    pub fn focus(&mut self, id: NodeId) -> bool {
        match self.order.iter().position(|candidate| *candidate == id) {
            Some(index) => {
                self.current = Some(index);
                true
            }
            None => false,
        }
    }

    /// 下一个（Tab）；没有焦点时聚焦第一个。到头回绕。
    pub fn focus_next(&mut self) -> Option<NodeId> {
        if self.order.is_empty() {
            return None;
        }
        let next = match self.current {
            Some(index) => (index + 1) % self.order.len(),
            None => 0,
        };
        self.current = Some(next);
        self.current()
    }

    /// 上一个（Shift+Tab）；没有焦点时聚焦最后一个。到头回绕。
    pub fn focus_prev(&mut self) -> Option<NodeId> {
        if self.order.is_empty() {
            return None;
        }
        let prev = match self.current {
            Some(0) | None => self.order.len() - 1,
            Some(index) => index - 1,
        };
        self.current = Some(prev);
        self.current()
    }

    /// 失焦。
    pub fn blur(&mut self) {
        self.current = None;
    }

    /// 当前焦点是不是输入框：是就该请求软键盘（五期接 `ime`）。
    pub fn requests_keyboard(&self, tree: &ComponentTree) -> bool {
        self.current()
            .and_then(|id| tree.node(id))
            .map(|node| node.kind == NodeKind::TextInput)
            .unwrap_or(false)
    }
}

/// 默认是否可聚焦（ArkUI 口径：输入框与按钮默认可聚焦）。
pub fn is_focusable(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::TextInput | NodeKind::Button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attr::CommonAttrs;
    use crate::flow::LayoutSpec;
    use crate::tree::NodeKind;

    fn sample() -> (ComponentTree, NodeId, NodeId, NodeId) {
        let mut tree = ComponentTree::new();
        let column = tree.insert(None, NodeKind::Column).unwrap();
        let first = tree
            .insert_with(
                Some(column),
                NodeKind::Button,
                CommonAttrs::default(),
                LayoutSpec::default(),
                None,
            )
            .unwrap();
        let second = tree
            .insert_with(
                Some(column),
                NodeKind::TextInput,
                CommonAttrs::default(),
                LayoutSpec::default(),
                None,
            )
            .unwrap();
        (tree, column, first, second)
    }

    #[test]
    fn chain_follows_declaration_order() {
        let (tree, column, first, second) = sample();
        let chain = FocusChain::build(&tree, column);
        assert_eq!(chain.order(), &[first, second]);
        assert_eq!(chain.len(), 2);
    }

    #[test]
    fn tab_wraps_and_shift_tab_wraps_backwards() {
        let (tree, column, first, second) = sample();
        let mut chain = FocusChain::build(&tree, column);
        assert_eq!(chain.current(), None);
        assert_eq!(chain.focus_next(), Some(first));
        assert_eq!(chain.focus_next(), Some(second));
        assert_eq!(chain.focus_next(), Some(first), "到头回绕");
        assert_eq!(chain.focus_prev(), Some(second));
        assert!(chain.requests_keyboard(&tree));

        assert!(chain.focus(second));
        assert!(!chain.focus(NodeId::new(99)));
        assert!(chain.requests_keyboard(&tree));
        chain.blur();
        assert_eq!(chain.current(), None);
        assert!(!chain.requests_keyboard(&tree));
    }

    #[test]
    fn buttons_do_not_request_keyboard() {
        let (tree, column, first, _) = sample();
        let mut chain = FocusChain::build(&tree, column);
        assert!(chain.focus(first));
        assert!(!chain.requests_keyboard(&tree));
    }
}
