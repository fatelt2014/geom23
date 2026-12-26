//! 路径包围盒（`2d场景.md` §8 / §10：组合范围、绘制列表项的范围）。
//!
//! 精确口径：端点 + 每段在两个轴上的**导数零点**（二次 / 三次贝塞尔的极值），
//! 不是控制点包络——控制点当包围盒会把「曲线根本没到那里」的区域也算进去，
//! 裁剪与脏区都会虚胖。
//!
//! 公式全在 `geom23_math`：求值用 `curve::{bezier_quad_2d, bezier_cubic_2d}`、
//! 单段紧包围盒用 `curve::{bezier_quad_bounds_2d, bezier_cubic_bounds_2d}`、
//! 矩形并/交用 `vec2::{union_rect, intersect_rect}`。本文件只做「按段累加」这一层组装，
//! 不再自留伯恩斯坦展开与求根。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::curve::{PathDesc, Segment};
use geom23_math::curve::{
    bezier_cubic_2d, bezier_cubic_bounds_2d, bezier_quad_2d, bezier_quad_bounds_2d,
};
use geom23_math::vec2 as math2d;

/// 一条路径的精确包围盒；空路径返回零矩形。
pub fn of_path(path: &PathDesc) -> Rect2D {
    let mut accumulated: Option<Rect2D> = None;
    for segment in &path.segments {
        accumulated = Some(math2d::union_rect(accumulated, segment_bounds(segment)));
    }
    accumulated.unwrap_or(Rect2D {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    })
}

/// 单段紧包围盒（直线取两端点，曲线取 `geom23_math::curve` 的极值口径）。
pub fn segment_bounds(segment: &Segment) -> Rect2D {
    match *segment {
        Segment::Line { a, b } => math2d::rect_of(a, b),
        Segment::Quad { a, c, b } => bezier_quad_bounds_2d(a, c, b),
        Segment::Cubic { a, c1, c2, b } => bezier_cubic_bounds_2d(a, c1, c2, b),
    }
}

/// 二次贝塞尔在参数 `t` 处的点（转发 `geom23_math::curve::bezier_quad_2d`）。
pub fn quad_at(a: Point2D, c: Point2D, b: Point2D, t: f64) -> Point2D {
    bezier_quad_2d(a, c, b, t)
}

/// 三次贝塞尔在参数 `t` 处的点（转发 `geom23_math::curve::bezier_cubic_2d`）。
pub fn cubic_at(a: Point2D, c1: Point2D, c2: Point2D, b: Point2D, t: f64) -> Point2D {
    bezier_cubic_2d(a, c1, c2, b, t)
}

/// 两个矩形的并（`None` 视为空）；转发 `geom23_math::vec2::union_rect`。
pub fn union(a: Option<Rect2D>, b: Rect2D) -> Rect2D {
    math2d::union_rect(a, b)
}

/// 两个矩形的交；不相交返回 `None`；转发 `geom23_math::vec2::intersect_rect`。
pub fn intersect(a: Rect2D, b: Rect2D) -> Option<Rect2D> {
    math2d::intersect_rect(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::curve::FillRule;

    fn path(segments: Vec<Segment>) -> PathDesc {
        PathDesc {
            segments,
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    #[test]
    fn line_bounds() {
        let bounds = of_path(&path(vec![Segment::Line {
            a: Point2D { x: 0.0, y: 0.0 },
            b: Point2D { x: 10.0, y: 5.0 },
        }]));
        assert_eq!((bounds.x, bounds.y), (0.0, 0.0));
        assert_eq!((bounds.width, bounds.height), (10.0, 5.0));
    }

    #[test]
    fn quad_bounds_use_the_real_apex() {
        // 二次贝塞尔 (0,0)-(0,4)-(4,0)：y 峰在 t=0.5 处为 2，不是控制点的 4。
        let bounds = of_path(&path(vec![Segment::Quad {
            a: Point2D { x: 0.0, y: 0.0 },
            c: Point2D { x: 0.0, y: 4.0 },
            b: Point2D { x: 4.0, y: 0.0 },
        }]));
        assert!(
            bounds.height > 1.99 && bounds.height < 2.01,
            "height = {}",
            bounds.height
        );
        assert_eq!(bounds.width, 4.0);
    }

    #[test]
    fn cubic_bounds_ignore_overshooting_control_points() {
        // (0,0) c1(0,-4) c2(8,4) b(10,0)：y 极值 ±12·(t(1−t)(2t−1)) ≈ ±1.1547，不是 ±4。
        let bounds = of_path(&path(vec![Segment::Cubic {
            a: Point2D { x: 0.0, y: 0.0 },
            c1: Point2D { x: 0.0, y: -4.0 },
            c2: Point2D { x: 8.0, y: 4.0 },
            b: Point2D { x: 10.0, y: 0.0 },
        }]));
        assert!((bounds.y + 1.154_700_5).abs() < 1e-4, "y = {}", bounds.y);
        assert!(
            (bounds.height - 2.309_401).abs() < 1e-4,
            "h = {}",
            bounds.height
        );
        assert_eq!(bounds.width, 10.0);
    }

    #[test]
    fn empty_path_is_zero_rect() {
        let bounds = of_path(&path(Vec::new()));
        assert_eq!(
            (bounds.x, bounds.y, bounds.width, bounds.height),
            (0.0, 0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn union_and_intersect() {
        let a = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 2.0,
        };
        let b = Rect2D {
            x: 1.0,
            y: 3.0,
            width: 2.0,
            height: 1.0,
        };
        let merged = union(Some(a), b);
        assert_eq!((merged.width, merged.height), (3.0, 4.0));
        assert_eq!(union(None, b), b);

        let c = Rect2D {
            x: 1.0,
            y: 1.0,
            width: 2.0,
            height: 2.0,
        };
        let overlap = intersect(a, c).expect("相交");
        assert_eq!((overlap.x, overlap.y), (1.0, 1.0));
        assert_eq!((overlap.width, overlap.height), (1.0, 1.0));

        let d = Rect2D {
            x: 9.0,
            y: 9.0,
            width: 1.0,
            height: 1.0,
        };
        assert!(intersect(a, d).is_none());
    }
}
