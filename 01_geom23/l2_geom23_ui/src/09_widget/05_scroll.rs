//! `Scroll`：滚动容器（`ui.md` §6.1 的基础组件）。
//!
//! 骨架期只声明「哪根轴可滚 + 当前偏移」，滚动本身（限位、吸附、惯性）与列表的懒加载
//! 分别归 [`crate::lazy`] 与四期的动画；测量 / 排布现在按 `Column` 兜底
//! （见 [`crate::measure`] 顶部 TODO）。

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::geom::Axis;
use crate::id::NodeId;
use crate::tree::{ComponentTree, NodeKind};

/// 滚动容器。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    /// 可滚动的轴。
    pub axis: Axis,
    /// 当前滚动偏移，逻辑单位。
    pub offset: f32,
    /// 通用属性（通常要与视口同样大小并开 `clip`）。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl Scroll {
    /// 构造：默认纵向、偏移 0、开裁剪。
    pub fn new() -> Self {
        Self {
            axis: Axis::Vertical,
            offset: 0.0,
            attrs: CommonAttrs::default().with_clip(true),
            layout: LayoutSpec::default(),
        }
    }

    /// 设轴向。
    pub fn with_axis(mut self, axis: Axis) -> Self {
        self.axis = axis;
        self
    }

    /// 设滚动偏移。
    pub fn with_offset(mut self, offset: f32) -> Self {
        self.offset = offset.max(0.0);
        self
    }

    /// 换通用属性。
    pub fn with_attrs(mut self, attrs: CommonAttrs) -> Self {
        self.attrs = attrs;
        self
    }

    /// 挂到树上（子组件由调用方按需继续挂）。
    ///
    /// 滚动轴与偏移写入节点 `layout`，排布阶段据此把子组件沿轴平移。
    pub fn build(&self, tree: &mut ComponentTree, parent: Option<NodeId>) -> Result<NodeId> {
        let mut layout = self.layout;
        layout.scroll_axis = self.axis;
        layout.scroll_offset = self.offset;
        tree.insert_with(parent, NodeKind::Scroll, self.attrs, layout, None)
    }
}

impl Default for Scroll {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_clips_by_default_and_keeps_offset_positive() {
        let scroll = Scroll::new().with_offset(-5.0);
        assert_eq!(scroll.offset, 0.0);
        assert!(scroll.attrs.clip);

        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let id = scroll.build(&mut tree, Some(root)).unwrap();
        assert_eq!(tree.node(id).unwrap().kind, NodeKind::Scroll);
        // 滚动容器能挂子组件
        assert!(tree.insert(Some(id), NodeKind::Text).is_ok());
    }
}
