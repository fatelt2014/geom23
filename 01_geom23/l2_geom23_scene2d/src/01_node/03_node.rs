//! 显示树节点（`2d场景.md` §5 `Node`）。
//!
//! 一个节点 = 一份内容 + 局部变换 + 叠加参数 + 与相邻层的耦合（蒙版 / 剪贴 / 样式）。
//! 字段与文档逐项对应，没有额外字段：文档没写的语义不进结构体，免得调用方以为存在。

use geom23_contracts::layer::MaskRef;
use geom23_contracts::space::AffineTransform;

use crate::content::Content;
use crate::error::{Result, SceneError};
use crate::id::NodeId;

/// 图层样式引用（样式本身的实现归 `geom23_image::style`，本层只存引用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerStyleRef(pub u64);

impl LayerStyleRef {
    /// 按序号建引用。
    pub fn new(index: u64) -> Self {
        Self(index)
    }
}

/// 显示树节点。
#[derive(Clone, Debug)]
pub struct Node {
    /// 父节点；根为 `None`。
    pub parent: Option<NodeId>,
    /// 子节点，顺序即叠加顺序（先画的在前，后面的盖在上面）。
    pub children: Vec<NodeId>,
    /// 相对父节点的局部变换（§6）。
    pub transform: AffineTransform,
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 是否可见。
    pub visible: bool,
    /// 是否锁定（只影响编辑，不影响出图）。
    pub locked: bool,
    /// 混合模式（§8 第五步；27 种实现归 `geom23_image::blend_mode`）。
    pub blend: geom23_image::blend_mode::PixelBlendMode,
    /// 蒙版引用（§8 第三步）。
    pub mask: Option<MaskRef>,
    /// 剪贴基底节点（§8 第四步；`Some(id)` 表示本层被 `id` 剪贴）。
    pub clipping: Option<NodeId>,
    /// 内容。
    pub content: Content,
    /// 图层样式引用（§8 第二步）。
    pub style: Option<LayerStyleRef>,
}

impl Node {
    /// 用内容建节点，其余取默认：单位变换、不透明、可见、不锁定、正常混合、无蒙版 / 剪贴 / 样式。
    pub fn new(content: Content) -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            transform: AffineTransform::IDENTITY,
            opacity: 1.0,
            visible: true,
            locked: false,
            blend: geom23_image::blend_mode::PixelBlendMode::Normal,
            mask: None,
            clipping: None,
            content,
            style: None,
        }
    }

    /// 编组节点。
    pub fn group(pass_through: bool) -> Self {
        Self::new(Content::Group { pass_through })
    }

    /// 改局部变换。
    pub fn with_transform(mut self, transform: AffineTransform) -> Self {
        self.transform = transform;
        self
    }

    /// 改不透明度。
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// 改可见性。
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// 改混合模式。
    pub fn with_blend(mut self, blend: geom23_image::blend_mode::PixelBlendMode) -> Self {
        self.blend = blend;
        self
    }

    /// 挂蒙版。
    pub fn with_mask(mut self, mask: MaskRef) -> Self {
        self.mask = Some(mask);
        self
    }

    /// 挂剪贴基底。
    pub fn with_clipping(mut self, base: NodeId) -> Self {
        self.clipping = Some(base);
        self
    }

    /// 挂图层样式。
    pub fn with_style(mut self, style: LayerStyleRef) -> Self {
        self.style = Some(style);
        self
    }

    /// 是否是编组（只有编组能挂子节点）。
    pub fn is_group(&self) -> bool {
        self.content.is_group()
    }

    /// 参数自检：不透明度在 0..=1，变换元素有限。
    pub fn validate(&self) -> Result<()> {
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(SceneError::Invalid("节点不透明度必须在 0..=1"));
        }
        if !self
            .transform
            .rows()
            .iter()
            .flatten()
            .all(|v| v.is_finite())
        {
            return Err(SceneError::Invalid("节点变换含非有限值"));
        }
        if !self.is_group() && !self.children.is_empty() {
            return Err(SceneError::Invalid("非编组节点不能挂子节点"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::PixelSource;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::{ImageBuffer, ImageDesc};
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;

    fn pixels() -> Content {
        Content::Pixels {
            source: PixelSource::new(ImageBuffer::new(ImageDesc::new(
                Extent2D {
                    width: 1,
                    height: 1,
                },
                ChannelLayout::Rgba,
                BitDepth::F32,
            ))),
        }
    }

    #[test]
    fn defaults_follow_doc_table() {
        let node = Node::new(pixels());
        assert_eq!(node.transform.rows(), AffineTransform::IDENTITY.rows());
        assert_eq!(node.opacity, 1.0);
        assert!(node.visible && !node.locked);
        assert_eq!(node.blend, geom23_image::blend_mode::PixelBlendMode::Normal);
        assert!(node.mask.is_none() && node.clipping.is_none() && node.style.is_none());
        assert!(!node.is_group());
        node.validate().expect("默认值应合法");
    }

    #[test]
    fn group_defaults_to_no_pass_through() {
        let group = Node::group(false);
        assert!(group.is_group());
        assert!(matches!(
            group.content,
            Content::Group {
                pass_through: false
            }
        ));
    }

    #[test]
    fn validate_rejects_overflow_and_leaf_children() {
        let bad_opacity = Node::new(pixels()).with_opacity(1.5);
        assert!(matches!(
            bad_opacity.validate(),
            Err(SceneError::Invalid("节点不透明度必须在 0..=1"))
        ));

        let mut leaf = Node::new(pixels());
        leaf.children.push(NodeId(3));
        assert!(leaf.validate().is_err());
    }

    #[test]
    fn dissolve_blend_is_storable_but_rejected_by_image() {
        // 本层不判混合模式语义（归 image）；这里只验证枚举能存进去。
        let node =
            Node::new(pixels()).with_blend(geom23_image::blend_mode::PixelBlendMode::Dissolve);
        assert_eq!(
            node.blend,
            geom23_image::blend_mode::PixelBlendMode::Dissolve
        );
    }
}
