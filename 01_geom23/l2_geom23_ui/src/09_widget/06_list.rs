//! `List`：长列表容器（`ui.md` §11）。
//!
//! 组件只带 [`LazyList`] 参数；该挂哪几项由 [`crate::lazy::LazyList::visible_range`] 算，
//! 建节点由调用方按区间做（本文件给一个 [`List::attach_visible`] 的骨架做法：
//! 只挂可见区间的条目，滚出后由调用方删）。
//!
//! TODO(四期)：条目回收与复用池还没做，现在每次按区间重建节点（节点号不复用，见
//! [`crate::tree::ComponentTree::remove`]）。

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::id::NodeId;
use crate::lazy::LazyList;
use crate::tree::{ComponentTree, NodeKind};

/// 列表组件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct List {
    /// 懒加载参数。
    pub lazy: LazyList,
    /// 通用属性。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl List {
    /// 构造。
    pub fn new(lazy: LazyList) -> Self {
        Self {
            lazy,
            attrs: CommonAttrs::default(),
            layout: LayoutSpec::default(),
        }
    }

    /// 换通用属性。
    pub fn with_attrs(mut self, attrs: CommonAttrs) -> Self {
        self.attrs = attrs;
        self
    }

    /// 挂到树上，返回列表节点。
    pub fn build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId> {
        tree.insert_with(parent, NodeKind::List, self.attrs, self.layout, None)
    }

    /// 按当前滚动偏移挂出可见区间的条目，返回它们的节点号。
    ///
    /// `make_item` 负责给第 `index` 条建节点（文案、图片、点击回调都由它决定），
    /// 本文件不猜条目长什么样——`ui.md` §11 只规定「建哪几条」。
    pub fn attach_visible(
        &self,
        tree: &mut ComponentTree,
        parent: NodeId,
        make_item: &mut dyn FnMut(&mut ComponentTree, NodeId, usize) -> Result<NodeId>,
    ) -> Result<Vec<NodeId>> {
        let range = self.lazy.visible_range(self.lazy.scroll);
        let mut ids = Vec::with_capacity(range.len());
        for index in range {
            ids.push(make_item(tree, parent, index)?);
        }
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_visible_builds_only_the_visible_window() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let list = List::new(LazyList::new(100_000, 20.0, 600.0));
        let list_id = list.build(&mut tree, Some(root)).unwrap();

        let ids = list
            .attach_visible(&mut tree, list_id, &mut |tree, parent, index| {
                crate::text::Text::new(
                    format!("第 {index} 条"),
                    geom23_contracts::text::TextStyle::new(14.0, 400),
                )
                .build(tree, Some(parent))
            })
            .unwrap();

        assert_eq!(ids.len(), 60, "十万条也只挂可见区间的 60 项");
        assert_eq!(tree.children(list_id).unwrap().len(), 60);
    }
}
