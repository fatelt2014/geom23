// 代码风格鸿蒙化
// USD 未涉及：二维路径命中测试（只认契约路径与 2D 点）。
//! 是什么：**矢量路径命中测试**（几何层唯一真值，从引擎 `12_interaction2d/hit` 收归）——
//!   - [`hit_surface`]：指针在路径描边带（`stroke_reach` 内）或闭合且 `filled` 的内部；
//!   - [`hit_interior`]：指针在闭合子路径内部（不看描边宽与是否填充）。
//!
//! 曲线按固定段数展平（[`HIT_STEPS`]），绕数复用 [`crate::rings::winding_number`]，
//! 点到线段距离复用 [`crate::simplify::distance_to_segment`]，不在调用方留第二份公式。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::PathDesc;

use crate::rings::{rings, winding_number};
use crate::simplify::distance_to_segment;

/// 命中测试时每段贝塞尔的展平采样段数。
pub const HIT_STEPS: usize = 12;

/// 指针是否命中路径表面：描边带 ∪（闭合路径且 `filled` 时）内部。
///
/// - `stroke_reach` 是命中半宽（通常 = 描边半宽 + 容差，负值按 0 处理）；
/// - 开放路径只按描边带判定；闭合路径先判描边带，再判非零绕数内部；
/// - 空路径恒为 `false`。
#[must_use]
pub fn hit_surface(path: &PathDesc, point: Point2D, stroke_reach: f64, filled: bool) -> bool {
    let reach = if stroke_reach.is_finite() {
        stroke_reach.max(0.0)
    } else {
        0.0
    };
    for ring in rings(path, HIT_STEPS) {
        if hit_ring_stroke(&ring, path.closed, point, reach) {
            return true;
        }
        if path.closed && filled && winding_number(point, std::slice::from_ref(&ring)) != 0 {
            return true;
        }
    }
    false
}

/// 指针是否在路径任一闭合子路径内部（不看是否填充，也不看描边宽度）。
#[must_use]
pub fn hit_interior(path: &PathDesc, point: Point2D) -> bool {
    if !path.closed {
        return false;
    }
    rings(path, HIT_STEPS)
        .into_iter()
        .any(|ring| winding_number(point, std::slice::from_ref(&ring)) != 0)
}

fn hit_ring_stroke(ring: &[Point2D], closed: bool, point: Point2D, reach: f64) -> bool {
    if ring.len() < 2 {
        return false;
    }
    if closed {
        for index in 0..ring.len() {
            let a = ring[index];
            let b = ring[(index + 1) % ring.len()];
            if distance_to_segment(point, a, b) <= reach {
                return true;
            }
        }
        false
    } else {
        ring.windows(2)
            .any(|segment| distance_to_segment(point, segment[0], segment[1]) <= reach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::curve::{FillRule, Segment};

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    fn rect() -> PathDesc {
        PathDesc {
            segments: vec![
                Segment::Line {
                    a: point(0.0, 0.0),
                    b: point(100.0, 0.0),
                },
                Segment::Line {
                    a: point(100.0, 0.0),
                    b: point(100.0, 60.0),
                },
                Segment::Line {
                    a: point(100.0, 60.0),
                    b: point(0.0, 60.0),
                },
                Segment::Line {
                    a: point(0.0, 60.0),
                    b: point(0.0, 0.0),
                },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    #[test]
    fn filled_closed_path_hits_interior_and_edge() {
        let path = rect();
        assert!(hit_surface(&path, point(50.0, 30.0), 2.0, true));
        assert!(hit_surface(&path, point(0.0, 30.0), 2.0, false));
        assert!(!hit_surface(&path, point(150.0, 30.0), 2.0, true));
    }

    #[test]
    fn unfilled_closed_path_only_hits_stroke_not_interior() {
        let path = rect();
        assert!(!hit_surface(&path, point(50.0, 30.0), 2.0, false));
        assert!(hit_interior(&path, point(50.0, 30.0)));
        assert!(!hit_interior(&path, point(150.0, 30.0)));
    }

    #[test]
    fn open_path_hits_stroke_only() {
        let path = PathDesc {
            segments: vec![Segment::Line {
                a: point(0.0, 0.0),
                b: point(100.0, 0.0),
            }],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        assert!(hit_surface(&path, point(50.0, 1.0), 2.0, true));
        assert!(!hit_surface(&path, point(50.0, 20.0), 2.0, true));
        assert!(!hit_interior(&path, point(50.0, 0.0)));
    }
}