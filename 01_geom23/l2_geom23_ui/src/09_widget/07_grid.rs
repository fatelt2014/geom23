//! `Grid`：网格容器（`ui.md` §6.1 的基础组件）。
//!
//! 骨架期只声明列数与子间距；列宽分配与跨行跨列还没做，测量 / 排布现在按 `Stack` 兜底
//! （见 [`crate::measure`] 顶部 TODO），二期按 ArkUI `Grid` 的 `columnsTemplate` 补齐。

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind};

/// 网格组件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// 通用属性。
    pub attrs: CommonAttrs,
    /// 排布参数（`columns` 是列数）。
    pub layout: LayoutSpec,
}

impl Grid {
    /// 按列数构造。
    pub fn new(columns: u32) -> Self {
        Self {
            attrs: CommonAttrs::default(),
            layout: LayoutSpec {
                columns: columns.max(1),
                ..LayoutSpec::default()
            },
        }
    }

    /// 换通用属性。
    pub fn with_attrs(mut self, attrs: CommonAttrs) -> Self {
        self.attrs = attrs;
        self
    }

    /// 挂到树上。
    pub fn build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId> {
        tree.insert_with(parent, NodeKind::Grid, self.attrs, self.layout, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_keeps_at_least_one_column() {
        assert_eq!(Grid::new(0).layout.columns, 1);
        let grid = Grid::new(3);
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let id = grid.build(&mut tree, Some(root)).unwrap();
        assert_eq!(tree.node(id).unwrap().layout.columns, 3);
    }
}
