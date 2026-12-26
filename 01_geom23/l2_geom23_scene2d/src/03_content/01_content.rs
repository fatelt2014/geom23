//! 图层内容（`2d场景.md` §5 `Content`）。
//!
//! 只描述「这一层由什么组成」，不含像素运算（归 `geom23_image`）、排版（归 `geom23_text`）、
//! SVG 解析（归 `geom23_svg`）。六种内容逐一对应文档：像素、矢量、文字、编组、智能对象、调整图层。

use std::sync::Arc;

use geom23_contracts::base::Color4;
use geom23_contracts::curve::PathDesc;
use geom23_image::buffer::ImageBuffer;
use geom23_text::line::Layout;

use crate::id::NodeId;
use crate::stroke::StrokeOptions;

/// 像素内容的来源：图像层交给本层的一块已解好的缓冲（行主序、线性、非预乘）。
#[derive(Clone, Debug)]
pub struct PixelSource {
    buffer: Arc<ImageBuffer>,
}

impl PixelSource {
    /// 用一块像素缓冲建来源。
    pub fn new(buffer: ImageBuffer) -> Self {
        Self {
            buffer: Arc::new(buffer),
        }
    }

    /// 复用已有缓冲（多节点共享同一份像素时省一次拷贝）。
    pub fn shared(buffer: Arc<ImageBuffer>) -> Self {
        Self { buffer }
    }

    /// 读缓冲。
    pub fn buffer(&self) -> &ImageBuffer {
        &self.buffer
    }

    /// 共享句柄（缓存与绘制列表都用引用计数传递，不拷像素）。
    pub fn handle(&self) -> Arc<ImageBuffer> {
        Arc::clone(&self.buffer)
    }
}

/// 矢量内容的路径来源（`PathDesc` 由 svg / 用户侧构造后交进来）。
#[derive(Clone, Debug)]
pub struct PathRef {
    path: Arc<PathDesc>,
}

impl PathRef {
    /// 用一条路径建来源。
    pub fn new(path: PathDesc) -> Self {
        Self {
            path: Arc::new(path),
        }
    }

    /// 读路径。
    pub fn path(&self) -> &PathDesc {
        &self.path
    }

    /// 共享句柄。
    pub fn handle(&self) -> Arc<PathDesc> {
        Arc::clone(&self.path)
    }
}

/// 文字内容的排版结果（排版本身归 `geom23_text`，本层只要结果）。
#[derive(Clone, Debug)]
pub struct TextLayoutRef {
    layout: Arc<Layout>,
}

impl TextLayoutRef {
    /// 用一份排版结果建来源。
    pub fn new(layout: Layout) -> Self {
        Self {
            layout: Arc::new(layout),
        }
    }

    /// 读排版结果。
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 共享句柄。
    pub fn handle(&self) -> Arc<Layout> {
        Arc::clone(&self.layout)
    }
}

/// 智能对象引用的嵌套场景根。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SceneRef {
    /// 嵌套场景的根节点号（与本场景同一个 `NodeStore`）。
    pub root: NodeId,
}

/// 调整图层的种类（像素运算归 `geom23_image::adjust`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdjustmentKind {
    /// 曲线。
    Curves,
    /// 色阶。
    Levels,
    /// 色相 / 饱和度。
    HueSaturation,
    /// 阈值（`图像.md` §4 `adjust` 里的亮度阈值）。
    Threshold,
    /// 色彩平衡。
    ColorBalance,
    /// 黑白。
    BlackAndWhite,
    /// 渐变映射。
    GradientMap,
}

/// 填充方式。
///
/// 交接提醒：契约层没有 `paint` 契约（渐变 / 图案无统一类型），本期只留纯色；
/// 需要渐变时先补 `l0_geom23_contracts` 的 paint 模块，或复用 `geom23_svg::paint`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// 不填充（只描边）。
    None,
    /// 纯色填充（线性、非预乘）。
    Color(Color4),
}

/// 图层内容（§5 `Content`）。
#[derive(Clone, Debug)]
pub enum Content {
    /// 像素层：位图、解好的图像、外部渲好的图层。
    Pixels {
        /// 像素来源。
        source: PixelSource,
    },
    /// 矢量层：路径 + 填充 + 可选描边。
    Vector {
        /// 路径来源。
        path: PathRef,
        /// 填充方式（`Fill::None` 为只描边）。
        fill: Fill,
        /// 描边（`None` 为不描边）。
        stroke: Option<StrokeOptions>,
        /// 描边色（线性、非预乘）：
        /// - `Some(color)`：描边用这份颜色——`fill == Fill::None` 也能单独画描边；
        /// - `None`：沿用旧口径，描边与填充同色（`fill == Fill::None` 时描边不可见）。
        ///
        /// 契约 `curve::StrokeStyle` 没有颜色字段（描边几何在契约、画色在 paint），
        /// 在契约补 `paint` 之前由本字段承载（与 [`Fill`] 同口径，见 `06_raster.rs` 模块文档）。
        stroke_color: Option<Color4>,
    },
    /// 文字层：排版结果。
    Text {
        /// 排版结果来源。
        layout: TextLayoutRef,
    },
    /// 编组：只有子节点，内容在子节点上。
    Group {
        /// 是否穿透（`true` 时组不整体叠加，直接与下层混合，§8 第六步）。
        pass_through: bool,
    },
    /// 智能对象：引用另一棵场景树。
    SmartObject {
        /// 嵌套场景根。
        scene: SceneRef,
    },
    /// 调整图层：对下方组合结果做像素调整。
    Adjustment {
        /// 调整种类。
        kind: AdjustmentKind,
    },
}

impl Content {
    /// 种类标签，用于分派与性能面板记账（对齐契约 `LayerContent::tag`）。
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Pixels { .. } => "pixels",
            Self::Vector { .. } => "vector",
            Self::Text { .. } => "text",
            Self::Group { .. } => "group",
            Self::SmartObject { .. } => "smart-object",
            Self::Adjustment { .. } => "adjustment",
        }
    }

    /// 是否是编组（只有子节点、没有自身像素）。
    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group { .. })
    }

    /// 矢量层：只填充（不描边）。
    pub fn filled(path: PathRef, color: Color4) -> Self {
        Self::Vector {
            path,
            fill: Fill::Color(color),
            stroke: None,
            stroke_color: None,
        }
    }

    /// 矢量层：只描边（不填充，描边色单独给）。
    pub fn stroked(path: PathRef, stroke: StrokeOptions, color: Color4) -> Self {
        Self::Vector {
            path,
            fill: Fill::None,
            stroke: Some(stroke),
            stroke_color: Some(color),
        }
    }

    /// 矢量层：填充 + 描边；`stroke_color == None` 时描边与填充同色。
    pub fn filled_stroked(
        path: PathRef,
        fill: Color4,
        stroke: StrokeOptions,
        stroke_color: Option<Color4>,
    ) -> Self {
        Self::Vector {
            path,
            fill: Fill::Color(fill),
            stroke: Some(stroke),
            stroke_color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;

    fn one_pixel() -> ImageBuffer {
        ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ))
    }

    #[test]
    fn tags_match_doc_names() {
        let pixels = Content::Pixels {
            source: PixelSource::new(one_pixel()),
        };
        assert_eq!(pixels.tag(), "pixels");
        assert!(!pixels.is_group());

        let group = Content::Group {
            pass_through: false,
        };
        assert_eq!(group.tag(), "group");
        assert!(group.is_group());

        let smart = Content::SmartObject {
            scene: SceneRef { root: NodeId(9) },
        };
        assert_eq!(smart.tag(), "smart-object");

        let adjust = Content::Adjustment {
            kind: AdjustmentKind::Curves,
        };
        assert_eq!(adjust.tag(), "adjustment");
    }

    #[test]
    fn pixel_handle_is_shared_not_copied() {
        let source = PixelSource::new(one_pixel());
        let a = source.handle();
        let b = source.handle();
        assert!(Arc::ptr_eq(&a, &b), "句柄应共享同一块像素");
        assert_eq!(source.buffer().size().width, 1);
    }
}
