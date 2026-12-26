//! 样条（`2D图形生成器.md` 二「样条曲线」）：Catmull-Rom 与均匀三次 B 样条。
//!
//! # 口径
//!
//! - 两种样条都直接产**三次贝塞尔段**，不引入新的段类型：Catmull-Rom 的切线取
//!   `m_i = (p_{i+1} - p_{i-1}) / 2`（端点用单侧差分），B 样条按标准「控制点 → 贝塞尔」
//!   换算（`Q0 = (P0 + 4P1 + P2) / 6`，`Q1 = Q0 + (P2 - P0) / 6`，`Q3 = (P1 + 4P2 + P3) / 6`，
//!   `Q2 = Q3 - (P3 - P1) / 6`）。
//! - 闭合样条把首尾接上：Catmull-Rom 直接循环取邻居；B 样条把控制点首尾互借。
//! - 少于 2 个点没有几何意义，报 `Invalid`，**不返回空路径冒充成功**。

use geom23_contracts::base::Point2D;

use crate::error::{Geom2dError, Result};
use crate::path::Path;
use crate::vec2;

/// Catmull-Rom 样条过所有控制点（插值型）。
pub fn catmull_rom(points: &[Point2D], closed: bool) -> Result<Path> {
    check_points(points)?;
    if points.len() < 3 && closed {
        return Err(Geom2dError::Invalid("闭合样条至少 3 个点"));
    }
    let count = points.len();
    let mut path = Path::new();
    path.move_to(points[0]);
    let spans = if closed { count } else { count - 1 };
    for index in 0..spans {
        let p0 = neighbor(points, index as isize - 1, closed);
        let p1 = points[index];
        let p2 = points[(index + 1) % count];
        let p3 = neighbor(points, index as isize + 2, closed);
        let m1 = vec2::scale(vec2::sub(p2, p0), 0.5);
        let m2 = vec2::scale(vec2::sub(p3, p1), 0.5);
        let c1 = vec2::add(p1, vec2::scale(m1, 1.0 / 3.0));
        let c2 = vec2::sub(p2, vec2::scale(m2, 1.0 / 3.0));
        path.cubic_to(c1, c2, p2);
    }
    if closed {
        path.close();
    }
    Ok(path)
}

/// 均匀三次 B 样条（逼近型，端点按重复控制点夹持）。
pub fn b_spline(points: &[Point2D], closed: bool) -> Result<Path> {
    check_points(points)?;
    if points.len() < 4 && !closed {
        return Err(Geom2dError::Invalid("三次 B 样条至少 4 个点"));
    }
    let count = points.len();
    let mut path = Path::new();
    let first = segment_bezier(points, 0, closed)?;
    path.move_to(first.0);
    path.cubic_to(first.1, first.2, first.3);
    let spans = if closed { count } else { count - 3 };
    for index in 1..spans {
        let seg = segment_bezier(points, index, closed)?;
        path.cubic_to(seg.1, seg.2, seg.3);
    }
    if closed {
        path.close();
    }
    Ok(path)
}

/// 一段 B 样条的贝塞尔形式 `(p0, c1, c2, p3)`：第 `index` 段用 `P_index..=P_{index+3}`。
fn segment_bezier(
    points: &[Point2D],
    index: usize,
    closed: bool,
) -> Result<(Point2D, Point2D, Point2D, Point2D)> {
    let p0 = neighbor(points, index as isize, closed);
    let p1 = neighbor(points, index as isize + 1, closed);
    let p2 = neighbor(points, index as isize + 2, closed);
    let p3 = neighbor(points, index as isize + 3, closed);
    let six = |p: Point2D| vec2::scale(p, 1.0 / 6.0);
    let q0 = six(vec2::add(vec2::add(p0, vec2::scale(p1, 4.0)), p2));
    let q3 = six(vec2::add(vec2::add(p1, vec2::scale(p2, 4.0)), p3));
    let q1 = vec2::add(q0, six(vec2::sub(p2, p0)));
    let q2 = vec2::sub(q3, six(vec2::sub(p3, p1)));
    Ok((q0, q1, q2, q3))
}

/// 取第 `index` 个控制点：闭合时循环，非闭合时夹到端点（重复端点 = 夹持）。
fn neighbor(points: &[Point2D], index: isize, closed: bool) -> Point2D {
    let count = points.len() as isize;
    let resolved = if closed {
        index.rem_euclid(count)
    } else {
        index.clamp(0, count - 1)
    };
    points[resolved as usize]
}

fn check_points(points: &[Point2D]) -> Result<()> {
    if points.len() < 2 {
        return Err(Geom2dError::Invalid("样条至少 2 个点"));
    }
    if points.iter().any(|p| !vec2::is_finite(*p)) {
        return Err(Geom2dError::Invalid("样条控制点不是有限数"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn catmull_rom_passes_through_every_point() {
        let points = [p(0.0, 0.0), p(10.0, 10.0), p(20.0, 0.0), p(30.0, 10.0)];
        let path = catmull_rom(&points, false).expect("样条");
        let sub = &path.subpaths[0];
        assert_eq!(sub.segments.len(), 3);
        // 每段的终点必须正好是下一个控制点。
        let ends: Vec<f64> = sub
            .segments
            .iter()
            .map(|segment| match *segment {
                geom23_contracts::curve::Segment::Cubic { b, .. } => b.x,
                _ => f64::NAN,
            })
            .collect();
        assert_eq!(ends, vec![10.0, 20.0, 30.0]);
        assert!(!sub.closed);
    }

    #[test]
    fn closed_catmull_rom_wraps_and_closes() {
        let points = [p(0.0, 0.0), p(10.0, 0.0), p(5.0, 10.0)];
        let path = catmull_rom(&points, true).expect("样条");
        assert_eq!(path.subpaths[0].segments.len(), 3, "闭合时每点一段");
        assert!(path.subpaths[0].closed);
    }

    #[test]
    fn b_spline_approximates_and_rejects_short_input() {
        let points = [p(0.0, 0.0), p(10.0, 10.0), p(20.0, 0.0), p(30.0, 10.0)];
        let path = b_spline(&points, false).expect("B 样条");
        // 4 个点只出一段。
        assert_eq!(path.subpaths[0].segments.len(), 1);
        // 起点是加权平均，不等于第一个控制点（逼近型）。
        let start = path.subpaths[0].start;
        assert!((start.x - 10.0).abs() < 1e-9, "Q0.x = (0 + 40 + 20) / 6");
        assert!(matches!(
            b_spline(&[p(0.0, 0.0), p(1.0, 1.0)], false),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            catmull_rom(&[p(0.0, 0.0)], false),
            Err(Geom2dError::Invalid(_))
        ));
    }
}
