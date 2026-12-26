//! 绘制列表的条目（`ui.md` §9）：矩形、圆角矩形、边框、文字排版结果、图片、路径、裁剪、效果。
//!
//! 这里只有「画什么」，没有「怎么画」：像素计算归 `geom23_render`（光栅化 / 光追）与
//! `geom23_image`（混合、模糊、阴影），文字的行与字形由 `geom23_text` 排好再进来
//! （`00_doc/00_契约.md` §9：DisplayList 结构不进契约，所以它定义在本层）。

use geom23_contracts::base::{Color4, Point2D, Rect2D};
use geom23_contracts::curve::PathDesc;

use crate::attr::Border;
use crate::tree::TextRun;

/// 图片句柄：树的节点与绘制指令只传编号，像素来源与固有尺寸由
/// [`crate::image_source::ImageStore`] 按句柄保管；编解码与采样归 `geom23_image`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ImageRef(pub u64);

/// 效果描述：阴影、模糊等只写参数，像素计算交给 render 与 image。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EffectKind {
    /// 投影。
    Shadow {
        /// 模糊半径。
        blur: f32,
        /// 偏移 `(dx, dy)`。
        offset: (f32, f32),
        /// 颜色，线性非预乘。
        color: Color4,
    },
    /// 高斯模糊。
    Blur {
        /// 模糊半径。
        radius: f32,
    },
}

/// 一条绘制指令。
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp {
    /// 矩形填充。
    Rect {
        /// 目标矩形。
        rect: Rect2D,
        /// 填充色。
        color: Color4,
    },
    /// 圆角矩形填充；`radius == 0` 等价于 [`DrawOp::Rect`]。
    RoundRect {
        /// 目标矩形。
        rect: Rect2D,
        /// 圆角半径。
        radius: f32,
        /// 填充色。
        color: Color4,
    },
    /// 边框（描边）。
    Border {
        /// 目标矩形。
        rect: Rect2D,
        /// 圆角半径。
        radius: f32,
        /// 边框参数。
        border: Border,
    },
    /// 文字：`rect` 是排布给它的行盒区域，行与字形由 `geom23_text` 按同一区域排出。
    Text {
        /// 行盒区域。
        rect: Rect2D,
        /// 文本与样式。
        run: TextRun,
    },
    /// 图片。
    Image {
        /// 目标矩形。
        rect: Rect2D,
        /// 图片句柄。
        image: ImageRef,
    },
    /// 路径（矢量）。
    Path {
        /// 路径描述（与 `svg`、2D 画布共用一套段与填充规则）。
        path: PathDesc,
        /// 填充色；`None` 表示只描边。
        fill: Option<Color4>,
    },
    /// 裁剪：本条之后到下一个裁剪边界的内容按它截断。
    Clip {
        /// 裁剪矩形。
        rect: Rect2D,
    },
    /// 效果：阴影、模糊等，作用在 `rect` 上。
    Effect {
        /// 作用区域。
        rect: Rect2D,
        /// 效果参数。
        effect: EffectKind,
    },
}

impl DrawOp {
    /// 本条的包围盒（文字取行盒区域，不在这里算字形外框）。
    pub fn bounds(&self) -> Rect2D {
        match self {
            Self::Rect { rect, .. }
            | Self::RoundRect { rect, .. }
            | Self::Border { rect, .. }
            | Self::Text { rect, .. }
            | Self::Image { rect, .. }
            | Self::Clip { rect }
            | Self::Effect { rect, .. } => *rect,
            Self::Path { path, .. } => path_bounds(path),
        }
    }

    /// 本条的左上角（调试与逐条对比用）。
    pub fn origin(&self) -> Point2D {
        let rect = self.bounds();
        Point2D {
            x: rect.x,
            y: rect.y,
        }
    }
}

/// 路径包围盒：骨架期只按段端点估，极值点要等 `geom23_math` 的曲线求极值接进来。
fn path_bounds(path: &PathDesc) -> Rect2D {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut include = |point: Point2D| {
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    };
    for segment in &path.segments {
        match segment {
            geom23_contracts::curve::Segment::Line { a, b } => {
                include(*a);
                include(*b);
            }
            geom23_contracts::curve::Segment::Quad { a, c, b } => {
                include(*a);
                include(*c);
                include(*b);
            }
            geom23_contracts::curve::Segment::Cubic { a, c1, c2, b } => {
                include(*a);
                include(*c1);
                include(*c2);
                include(*b);
            }
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return Rect2D::default();
    }
    Rect2D {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::curve::{FillRule, Segment};

    #[test]
    fn rect_bounds_come_from_the_op() {
        let op = DrawOp::Rect {
            rect: Rect2D {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0,
            },
            color: Color4::default(),
        };
        assert_eq!(op.bounds().width, 3.0);
        assert_eq!(op.origin(), Point2D { x: 1.0, y: 2.0 });
    }

    #[test]
    fn path_bounds_take_segment_endpoints() {
        let path = PathDesc {
            segments: vec![
                Segment::Line {
                    a: Point2D { x: 0.0, y: 0.0 },
                    b: Point2D { x: 10.0, y: 0.0 },
                },
                Segment::Line {
                    a: Point2D { x: 10.0, y: 0.0 },
                    b: Point2D { x: 10.0, y: 5.0 },
                },
            ],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        let op = DrawOp::Path { path, fill: None };
        assert_eq!(
            op.bounds(),
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 5.0
            }
        );
    }
}
