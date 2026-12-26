//! 路径简化与平滑（`2d场景.md` §7 第 4 行「简化 / 平滑，按误差阈值减少节点」）。
//!
//! - 简化：曲线按固定步数展平成环，再用 Ramer–Douglas–Peucker 按误差阈值丢点。**不改形状语义**，
//!   只减节点；闭环会在接缝处补一个环首点，避免接缝附近被过度丢掉。
//! - 平滑：Chaikin 切角（每轮把每条边切成 3:1 两个点），**改点位置**；节点变多、拐角变圆，
//!   用于「平滑」而不是「简化」。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::{PathDesc, Segment};
use geom23_math::vec2::lerp;

use crate::error::{Result, SceneError};
use crate::extent::{cubic_at, quad_at};
use crate::rings::{from_rings, nearly_equal, rings, EPSILON};

/// 展平曲线时的默认采样段数（每段）。
pub const DEFAULT_STEPS: usize = 16;

/// 取一个段的起点。
pub fn segment_start(segment: &Segment) -> Point2D {
    match segment {
        Segment::Line { a, .. } | Segment::Quad { a, .. } | Segment::Cubic { a, .. } => *a,
    }
}

/// 取一个段的终点。
pub fn segment_end(segment: &Segment) -> Point2D {
    match segment {
        Segment::Line { b, .. } | Segment::Quad { b, .. } | Segment::Cubic { b, .. } => *b,
    }
}

/// 段在参数 `t ∈ [0,1]` 上的点。
pub fn segment_point(segment: &Segment, t: f64) -> Point2D {
    match segment {
        Segment::Line { a, b } => lerp(*a, *b, t),
        Segment::Quad { a, c, b } => quad_at(*a, *c, *b, t),
        Segment::Cubic { a, c1, c2, b } => cubic_at(*a, *c1, *c2, *b, t),
    }
}

/// 把路径展平成**首条环**的折线点序列（单环路径的便捷入口；多环用 [`rings`]）。
pub fn flatten(path: &PathDesc, steps: usize) -> Vec<Point2D> {
    rings(path, steps).into_iter().next().unwrap_or_default()
}

/// 点到线段（`a`–`b`）的距离。
pub fn distance_to_segment(point: Point2D, a: Point2D, b: Point2D) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 <= f64::EPSILON {
        return ((point.x - a.x).powi(2) + (point.y - a.y).powi(2)).sqrt();
    }
    let t = (((point.x - a.x) * dx + (point.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    let nearest = Point2D {
        x: a.x + dx * t,
        y: a.y + dy * t,
    };
    ((point.x - nearest.x).powi(2) + (point.y - nearest.y).powi(2)).sqrt()
}

/// Ramer–Douglas–Peucker：保留首末点与偏离超阈值的点，用显式栈避免深递归。
pub fn reduce(points: &[Point2D], tolerance: f64) -> Vec<Point2D> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let last = points.len() - 1;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[last] = true;
    let mut stack = vec![(0_usize, last)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let mut farthest = start;
        let mut max_distance = -1.0_f64;
        for (offset, point) in points[start + 1..end].iter().enumerate() {
            let distance = distance_to_segment(*point, points[start], points[end]);
            if distance > max_distance {
                max_distance = distance;
                farthest = start + 1 + offset;
            }
        }
        if max_distance > tolerance {
            keep[farthest] = true;
            stack.push((start, farthest));
            stack.push((farthest, end));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, kept)| *kept)
        .map(|(point, _)| *point)
        .collect()
}

/// 闭环的 RDP：把环首接到环尾，简化后再去掉重复尾点（接缝不再被拉直）。
pub fn reduce_ring(ring: &[Point2D], tolerance: f64, closed: bool) -> Vec<Point2D> {
    if !closed || ring.len() < 4 {
        return reduce(ring, tolerance);
    }
    let mut sealed = ring.to_vec();
    sealed.push(ring[0]);
    let mut reduced = reduce(&sealed, tolerance);
    while reduced.len() > 1 && nearly_equal(reduced[0], reduced[reduced.len() - 1]) {
        reduced.pop();
    }
    if reduced.len() < 3 {
        return ring.to_vec();
    }
    reduced
}

/// Chaikin 切角一轮：每条边按 3:1 切成两个新点。
pub fn chaikin(ring: &[Point2D]) -> Vec<Point2D> {
    let count = ring.len();
    if count < 3 {
        return ring.to_vec();
    }
    let mut out = Vec::with_capacity(count * 2);
    for index in 0..count {
        let a = ring[index];
        let b = ring[(index + 1) % count];
        out.push(lerp(a, b, 0.25));
        out.push(lerp(a, b, 0.75));
    }
    out
}

/// 按误差阈值简化路径（多环各自简化）。
pub fn simplify(path: &PathDesc, tolerance: f64) -> Result<PathDesc> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(SceneError::Invalid("简化误差阈值必须为有限正数"));
    }
    if path.segments.is_empty() {
        return Err(SceneError::Invalid("空路径无需简化"));
    }
    let source = rings(path, DEFAULT_STEPS);
    let simplified: Vec<Vec<Point2D>> = source
        .iter()
        .map(|ring| reduce_ring(ring, tolerance, path.closed))
        .collect();
    Ok(from_rings(&simplified, path.closed, path.fill, path.stroke))
}

/// 平滑路径：每个环跑 `iterations` 轮 Chaikin；`iterations = 0` 原样返回。
pub fn smooth(path: &PathDesc, iterations: usize) -> Result<PathDesc> {
    if path.segments.is_empty() {
        return Err(SceneError::Invalid("空路径无需平滑"));
    }
    let mut work = rings(path, DEFAULT_STEPS);
    for _ in 0..iterations {
        work = work.iter().map(|ring| chaikin(ring)).collect();
    }
    Ok(from_rings(&work, path.closed, path.fill, path.stroke))
}

/// 展平曲线时的采样步数是否合法（`0` 视为 1）。
pub fn steps_or_one(steps: usize) -> usize {
    steps.max(1)
}

/// 两点距离。
pub fn distance(a: Point2D, b: Point2D) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// 容差是否足够小而不会把整条环丢光。
pub fn is_degenerate(ring: &[Point2D]) -> bool {
    ring.len() < 2 || ring.iter().all(|p| distance(*p, ring[0]) <= EPSILON)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::curve::FillRule;

    fn polyline(points: &[(f64, f64)]) -> PathDesc {
        let segments = points
            .windows(2)
            .map(|pair| Segment::Line {
                a: Point2D {
                    x: pair[0].0,
                    y: pair[0].1,
                },
                b: Point2D {
                    x: pair[1].0,
                    y: pair[1].1,
                },
            })
            .collect();
        PathDesc {
            segments,
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn square(size: f64) -> PathDesc {
        polyline(&[
            (0.0, 0.0),
            (size, 0.0),
            (size, size),
            (0.0, size),
            (0.0, 0.0),
        ])
    }

    #[test]
    fn collinear_points_collapse() {
        let path = polyline(&[(0.0, 0.0), (2.0, 0.0), (5.0, 0.0), (10.0, 0.0)]);
        assert_eq!(flatten(&path, DEFAULT_STEPS).len(), 4);
        let simplified = simplify(&path, 0.5).expect("阈值合法");
        assert_eq!(simplified.segments.len(), 1, "一条直线只留首末点");
        assert_eq!(
            segment_start(&simplified.segments[0]),
            Point2D { x: 0.0, y: 0.0 }
        );
        assert_eq!(
            segment_end(&simplified.segments[0]),
            Point2D { x: 10.0, y: 0.0 }
        );
    }

    #[test]
    fn corner_is_kept() {
        let path = polyline(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)]);
        let simplified = simplify(&path, 0.1).expect("阈值合法");
        assert_eq!(simplified.segments.len(), 2, "拐角偏离阈值，必须保留");
    }

    #[test]
    fn cubic_flattens_and_stays_close() {
        let path = PathDesc {
            segments: vec![Segment::Cubic {
                a: Point2D { x: 0.0, y: 0.0 },
                c1: Point2D { x: 3.0, y: 4.0 },
                c2: Point2D { x: 7.0, y: 4.0 },
                b: Point2D { x: 10.0, y: 0.0 },
            }],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        let points = flatten(&path, 8);
        assert_eq!(points.len(), 9, "首点 + 8 个采样点");
        assert_eq!(points[0], Point2D { x: 0.0, y: 0.0 });
        assert_eq!(points[8], Point2D { x: 10.0, y: 0.0 });
        let max_y = points.iter().map(|p| p.y).fold(0.0_f64, f64::max);
        assert!(max_y > 2.9 && max_y < 3.1, "max_y = {max_y}");

        let simplified = simplify(&path, 0.2).expect("阈值合法");
        assert!(simplified.segments.len() > 1, "弯曲不能被简化掉");
    }

    #[test]
    fn closed_ring_keeps_its_corners() {
        let path = square(10.0);
        let simplified = simplify(&path, 0.2).expect("阈值合法");
        let again = rings(&simplified, 8);
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].len(), 4, "四角都在，环没被接缝拉直");
    }

    #[test]
    fn smooth_rounds_corners_and_grows_points() {
        let path = square(8.0);
        let smoothed = smooth(&path, 2).expect("平滑");
        let ring = rings(&smoothed, 8).remove(0);
        assert!(
            ring.len() >= 16,
            "两轮切角后点数翻两番，len = {}",
            ring.len()
        );
        // 切角把角上点往里拉：原来在 (8,0) 的角不再有点落在角点上。
        assert!(
            ring.iter()
                .all(|p| (p.x - 8.0).abs() > 1e-6 || (p.y - 0.0).abs() > 1e-6),
            "角点应被切掉"
        );
        // 面积略减但仍在同一数量级。
        let area = crate::rings::total_area(&[ring]);
        assert!(area > 50.0 && area < 64.0, "area = {area}");
    }

    #[test]
    fn bad_tolerance_is_rejected() {
        let path = polyline(&[(0.0, 0.0), (1.0, 0.0)]);
        assert!(matches!(simplify(&path, 0.0), Err(SceneError::Invalid(_))));
        assert!(matches!(simplify(&path, -1.0), Err(SceneError::Invalid(_))));
    }

    #[test]
    fn distance_matches_hand_calculation() {
        let a = Point2D { x: 0.0, y: 0.0 };
        let b = Point2D { x: 4.0, y: 0.0 };
        let d = distance_to_segment(Point2D { x: 2.0, y: 3.0 }, a, b);
        assert!((d - 3.0).abs() < 1e-12);
        let d = distance_to_segment(Point2D { x: 7.0, y: 0.0 }, a, b);
        assert!((d - 3.0).abs() < 1e-12);
        assert!((distance(a, b) - 4.0).abs() < 1e-12);
    }
}
