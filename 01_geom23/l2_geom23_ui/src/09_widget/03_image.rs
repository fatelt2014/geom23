//! `Image`：图片（`ui.md` §6.1 的基础组件）。
//!
//! 组件只带句柄（[`ImageRef`]）；像素来源由 [`crate::image_source::ImageStore`] 按句柄保管，
//! 解码、采样、金字塔与 ICC 归 `geom23_image`，像素上屏归 `geom23_render`。
//! 布局量固有尺寸时可走 [`crate::measure::measure_node_with_images`] 按句柄查像素宽高。

use crate::attr::CommonAttrs;
use crate::error::Result;
use crate::flow::LayoutSpec;
use crate::id::NodeId;
use crate::op::ImageRef;
use crate::tree::{ComponentTree, NodeKind};

/// 图片组件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Image {
    /// 图片句柄。
    pub source: ImageRef,
    /// 通用属性（宽高建议显式给）。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
}

impl Image {
    /// 构造。
    pub fn new(source: ImageRef) -> Self {
        Self {
            source,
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
        let id = tree.insert_with(parent, NodeKind::Image, self.attrs, self.layout, None)?;
        tree.update_image(id, Some(self.source));
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_node_carries_its_handle() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let id = Image::new(ImageRef(42))
            .build(&mut tree, Some(root))
            .unwrap();
        assert_eq!(tree.node(id).unwrap().image, Some(ImageRef(42)));
    }
}
