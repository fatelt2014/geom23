//! 直线型图元：点、直线、矩形 / 圆角矩形（`2D图形生成器.md` 一）。
//!
//! 圆角矩形的圆角用三次贝塞尔近似四分之一圆（`KAPPA` 系数），与 [`crate::conic`]
//! 的圆同口径：圆角半径按「半宽、半高」夹住，超了就退化成胶囊而不是自交。

use geom23_contracts::base::{Point2D, Rect2D};

use crate::error::{Geom2dError, Result};
use crate::path::Path;
use crate::KAPPA;

/// 点画成方块的路径（中心在 `at`，边长为 `size`，`size <= 0` 按 1 处理）。
pub fn point_path(at: Point2D, size: f64) -> Path {
    let half = if size.is_finite() && size > 0.0 {
        size * 0.5
    } else {
        0.5
    };
    let mut path = Path::new();
    path.move_to(Point2D {
        x: at.x - half,
        y: at.y - half,
    })
    .line_to(Point2D {
        x: at.x + half,
        y: at.y - half,
    })
    .line_to(Point2D {
        x: at.x + half,
        y: at.y + half,
    })
    .line_to(Point2D {
        x: at.x - half,
        y: at.y + half,
    })
    .close();
    path
}

/// 直线路径（不闭合）。
pub fn line_path(from: Point2D, to: Point2D) -> Path {
    let mut path = Path::new();
    path.move_to(from).line_to(to);
    path
}

/// 矩形路径；`corner > 0` 时出圆角矩形。
pub fn rect_path(rect: Rect2D, corner: f64) -> Result<Path> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
    {
        return Err(Geom2dError::Invalid("矩形参数不是有限数"));
    }
    if rect.width < 0.0 || rect.height < 0.0 {
        return Err(Geom2dError::Invalid("矩形宽高不能为负"));
    }
    if !corner.is_finite() || corner < 0.0 {
        return Err(Geom2dError::Invalid("圆角半径不能为负"));
    }
    let limit = (rect.width.min(rect.height) * 0.5).max(0.0);
    let radius = corner.min(limit);
    if radius <= 0.0 {
        let mut path = Path::new();
        path.move_to(Point2D {
            x: rect.x,
            y: rect.y,
        })
        .line_to(Point2D {
            x: rect.x + rect.width,
            y: rect.y,
        })
        .line_to(Point2D {
            x: rect.x + rect.width,
            y: rect.y + rect.height,
        })
        .line_to(Point2D {
            x: rect.x,
            y: rect.y + rect.height,
        })
        .close();
        return Ok(path);
    }
    let k = radius * KAPPA;
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let mut path = Path::new();
    // 左上角起笔，顺时针（画布 Y 向下）。
    path.move_to(Point2D {
        x: left + radius,
        y: top,
    })
    .line_to(Point2D {
        x: right - radius,
        y: top,
    })
    .cubic_to(
        Point2D {
            x: right - radius + k,
            y: top,
        },
        Point2D {
            x: right,
            y: top + radius - k,
        },
        Point2D {
            x: right,
            y: top + radius,
        },
    )
    .line_to(Point2D {
        x: right,
        y: bottom - radius,
    })
    .cubic_to(
        Point2D {
            x: right,
            y: bottom - radius + k,
        },
        Point2D {
            x: right - radius + k,
            y: bottom,
        },
        Point2D {
            x: right - radius,
            y: bottom,
        },
    )
    .line_to(Point2D {
        x: left + radius,
        y: bottom,
    })
    .cubic_to(
        Point2D {
            x: left + radius - k,
            y: bottom,
        },
        Point2D {
            x: left,
            y: bottom - radius + k,
        },
        Point2D {
            x: left,
            y: bottom - radius,
        },
    )
    .line_to(Point2D {
        x: left,
        y: top + radius,
    })
    .cubic_to(
        Point2D {
            x: left,
            y: top + radius - k,
        },
        Point2D {
            x: left + radius - k,
            y: top,
        },
        Point2D {
            x: left + radius,
            y: top,
        },
    )
    .close();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    const RECT: Rect2D = Rect2D {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 4.0,
    };

    #[test]
    fn point_is_a_centred_square() {
        let path = point_path(p(5.0, 5.0), 2.0);
        let bounds = path.bounds().expect("盒");
        assert!((bounds.x - 4.0).abs() < 1e-12 && (bounds.width - 2.0).abs() < 1e-12);
        assert!(path.subpaths[0].closed);
    }

    #[test]
    fn sharp_rect_is_four_lines_and_round_rect_adds_cubics() {
        let sharp = rect_path(RECT, 0.0).expect("矩形");
        assert_eq!(sharp.subpaths[0].segments.len(), 3);
        assert!(matches!(
            sharp.subpaths[0].segments[0],
            geom23_contracts::curve::Segment::Line { .. }
        ));
        let rounded = rect_path(RECT, 1.0).expect("圆角矩形");
        assert_eq!(rounded.subpaths[0].segments.len(), 8, "四条直线 + 四个圆角");
        let cubics = rounded.subpaths[0]
            .segments
            .iter()
            .filter(|segment| matches!(segment, geom23_contracts::curve::Segment::Cubic { .. }))
            .count();
        assert_eq!(cubics, 4);
    }

    #[test]
    fn corner_is_clamped_and_bad_inputs_are_rejected() {
        // 半径 100 夹到半高 2：竖直方向两段 line 归零，但不自交。
        let clamped = rect_path(RECT, 100.0).expect("夹圆角");
        let bounds = clamped.bounds().expect("盒");
        assert!((bounds.height - 4.0).abs() < 1e-9);
        assert!(matches!(
            rect_path(
                Rect2D {
                    width: -1.0,
                    ..RECT
                },
                0.0
            ),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            rect_path(RECT, -1.0),
            Err(Geom2dError::Invalid(_))
        ));
        let line = line_path(p(0.0, 0.0), p(3.0, 4.0));
        assert!(!line.subpaths[0].closed);
        assert_eq!(line.subpaths[0].segments.len(), 1);
    }
}
