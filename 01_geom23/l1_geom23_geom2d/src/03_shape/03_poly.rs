//! 多边形与折线（`2D图形生成器.md` 一「多边形」「折线」、三「自定义图形」的最小形态）。
//!
//! 顶点一律按**调用方给的顺序**连线，本模块不排序、不去重、不判凸：简化与顶点合并
//! 归 `geom23_scene2d`（见协作看板）。星形与正多边形只是「程序化顶点 + 多边形」。

use geom23_contracts::base::Point2D;
use std::f64::consts::TAU;

use crate::error::{Geom2dError, Result};
use crate::path::Path;

/// 正五角星的内外半径比：`cos 72° / cos 36° = 0.381966…`（五角星隔点连线的交点半径）。
///
/// 五角星外半径乘本常数即内凹顶点半径，全仓只在这里定义一次。
pub const STAR_INNER_RATIO: f64 = 0.381_966_011_250_105_1;

/// 正多边形 / 五角星的首顶点朝向：正上方（屏幕坐标 Y 向下，`−90°` 弧度）。
pub const FIRST_VERTEX_UP: f64 = -std::f64::consts::FRAC_PI_2;
/// 多边形路径（闭合，至少 3 点）。
pub fn polygon_path(points: &[Point2D]) -> Result<Path> {
    if points.len() < 3 {
        return Err(Geom2dError::Invalid("多边形至少 3 个顶点"));
    }
    check_points(points)?;
    let mut path = Path::new();
    path.move_to(points[0]);
    for point in &points[1..] {
        path.line_to(*point);
    }
    path.close();
    Ok(path)
}

/// 折线路径（不闭合，至少 2 点）。
pub fn polyline_path(points: &[Point2D]) -> Result<Path> {
    if points.len() < 2 {
        return Err(Geom2dError::Invalid("折线至少 2 个顶点"));
    }
    check_points(points)?;
    let mut path = Path::new();
    path.move_to(points[0]);
    for point in &points[1..] {
        path.line_to(*point);
    }
    Ok(path)
}

/// 正多边形（闭合，顶点在半径圆上，`rotation` 为第一个顶点的角）。
pub fn regular_polygon(center: Point2D, radius: f64, sides: usize, rotation: f64) -> Result<Path> {
    if sides < 3 {
        return Err(Geom2dError::Invalid("正多边形至少 3 条边"));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(Geom2dError::Invalid("正多边形半径必须为正的有限数"));
    }
    let points: Vec<Point2D> = (0..sides)
        .map(|index| {
            let angle = rotation + TAU * index as f64 / sides as f64;
            Point2D {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            }
        })
        .collect();
    polygon_path(&points)
}

/// 星形（闭合）：`tips` 个尖，尖与外角交替，外角 `rotation` 起。
pub fn star_path(
    center: Point2D,
    outer: f64,
    inner: f64,
    tips: usize,
    rotation: f64,
) -> Result<Path> {
    if tips < 3 {
        return Err(Geom2dError::Invalid("星形至少 3 个尖"));
    }
    if !outer.is_finite() || !inner.is_finite() || outer <= 0.0 || inner <= 0.0 {
        return Err(Geom2dError::Invalid("星形半径必须为正的有限数"));
    }
    if inner > outer {
        return Err(Geom2dError::Invalid("星形内半径不能大于外半径"));
    }
    let step = TAU / (tips as f64 * 2.0);
    let points: Vec<Point2D> = (0..tips * 2)
        .map(|index| {
            let radius = if index % 2 == 0 { outer } else { inner };
            let angle = rotation + step * index as f64;
            Point2D {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            }
        })
        .collect();
    polygon_path(&points)
}

/// 圆角多边形路径：`points` 按调用方给的顺序围成凸多边形，每个顶点用一段三次贝塞尔圆角
/// （圆弧与相邻直边相切；圆角半径过大时按各边长度统一收小，保证相邻圆弧不相碰）。
///
/// 口径（与 `geom23_v2` 的 `roundedPolygonPath` 同一套，V3 迁移 `10_graphic_2d` 反推补齐）：
/// 切点距离 `d = r / tan(θ/2)`，圆弧张角 `Δ = π − θ`，贝塞尔把手 `k = 4/3 · tan(Δ/4) · r`。
pub fn rounded_polygon_path(points: &[Point2D], corner_radius: f64) -> Result<Path> {
    if points.len() < 3 {
        return Err(Geom2dError::Invalid("圆角多边形至少 3 个顶点"));
    }
    check_points(points)?;
    if !corner_radius.is_finite() || corner_radius < 0.0 {
        return Err(Geom2dError::Invalid("圆角半径必须是非负的有限数"));
    }
    if corner_radius <= 0.0 {
        return polygon_path(points);
    }
    let count = points.len();
    /// 一个顶点的圆角参数（内角、两条边方向、切点距离系数）。
    struct Corner {
        p: Point2D,
        u_prev: Point2D,
        u_next: Point2D,
        theta: f64,
        d_coeff: f64,
    }
    let mut corners: Vec<Corner> = Vec::with_capacity(count);
    for index in 0..count {
        let p = points[index];
        let prev = points[(index + count - 1) % count];
        let next = points[(index + 1) % count];
        let to_prev = crate::vec2::sub(prev, p);
        let to_next = crate::vec2::sub(next, p);
        let prev_len = crate::vec2::length(to_prev);
        let next_len = crate::vec2::length(to_next);
        if prev_len <= 0.0 || next_len <= 0.0 {
            return Err(Geom2dError::Invalid("圆角多边形相邻顶点重合"));
        }
        let u_prev = crate::vec2::scale(to_prev, 1.0 / prev_len);
        let u_next = crate::vec2::scale(to_next, 1.0 / next_len);
        let theta = crate::vec2::dot(u_prev, u_next).clamp(-1.0, 1.0).acos();
        let tan_half = (theta * 0.5).tan();
        let d_coeff = if tan_half > 1e-4 { 1.0 / tan_half } else { 0.0 };
        corners.push(Corner {
            p,
            u_prev,
            u_next,
            theta,
            d_coeff,
        });
    }
    // 每条边：两端切点距离之和不得超过边长 ⇒ 全多边形统一收到最小上限。
    let mut max_radius = f64::INFINITY;
    for index in 0..count {
        let j = (index + 1) % count;
        let edge = crate::vec2::distance(points[index], points[j]);
        let denom = corners[index].d_coeff + corners[j].d_coeff;
        if denom > 1e-6 {
            max_radius = max_radius.min((edge / denom).max(0.0));
        }
    }
    let radius = if max_radius.is_finite() {
        corner_radius.min(max_radius)
    } else {
        corner_radius
    };
    if radius <= 1e-4 {
        return polygon_path(points);
    }
    let mut path = Path::new();
    for (index, corner) in corners.iter().enumerate() {
        let d = radius * corner.d_coeff;
        let start = crate::vec2::add(corner.p, crate::vec2::scale(corner.u_prev, d));
        let end = crate::vec2::add(corner.p, crate::vec2::scale(corner.u_next, d));
        let sweep = std::f64::consts::PI - corner.theta;
        let handle = (4.0 / 3.0) * (sweep * 0.25).tan() * radius;
        let control_1 = crate::vec2::sub(start, crate::vec2::scale(corner.u_prev, handle));
        let control_2 = crate::vec2::sub(end, crate::vec2::scale(corner.u_next, handle));
        if index == 0 {
            path.move_to(start);
        } else {
            path.line_to(start);
        }
        path.cubic_to(control_1, control_2, end);
    }
    path.close();
    Ok(path)
}

/// 圆角正多边形：顶点在半径 `radius` 的圆上，第一个顶点在 `rotation` 角
/// （正上方是 `-std::f64::consts::FRAC_PI_2`，弧度），顺时针依次连线；
/// 各顶点按 `corner_radius` 倒圆（过大时自动收小，见 [`rounded_polygon_path`]）。
pub fn rounded_regular_polygon(
    center: Point2D,
    radius: f64,
    sides: usize,
    corner_radius: f64,
    rotation: f64,
) -> Result<Path> {
    if sides < 3 {
        return Err(Geom2dError::Invalid("正多边形至少 3 条边"));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(Geom2dError::Invalid("正多边形半径必须为正的有限数"));
    }
    if !rotation.is_finite() {
        return Err(Geom2dError::Invalid("正多边形起始角不是有限数"));
    }
    let points: Vec<Point2D> = (0..sides)
        .map(|index| {
            let angle = rotation + TAU * index as f64 / sides as f64;
            Point2D {
                x: center.x + radius * angle.cos(),
                y: center.y + radius * angle.sin(),
            }
        })
        .collect();
    rounded_polygon_path(&points, corner_radius)
}

fn check_points(points: &[Point2D]) -> Result<()> {
    if points.iter().any(|p| !crate::vec2::is_finite(*p)) {
        return Err(Geom2dError::Invalid("顶点不是有限数"));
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
    fn polygon_closes_and_polyline_stays_open() {
        let points = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)];
        let polygon = polygon_path(&points).expect("多边形");
        assert!(polygon.subpaths[0].closed);
        assert_eq!(polygon.subpaths[0].segments.len(), 2);
        let polyline = polyline_path(&points).expect("折线");
        assert!(!polyline.subpaths[0].closed);
    }

    #[test]
    fn regular_polygon_touches_the_radius_circle() {
        let path = regular_polygon(p(0.0, 0.0), 10.0, 4, 0.0).expect("正多边形");
        let bounds = path.bounds().expect("盒");
        assert!((bounds.x + 10.0).abs() < 1e-9 || (bounds.x - 0.0).abs() < 1e-9);
        assert!(bounds.width <= 20.0 + 1e-9);
    }

    #[test]
    fn star_alternates_and_rejects_bad_numbers() {
        let path = star_path(p(0.0, 0.0), 10.0, 4.0, 5, 0.0).expect("星形");
        assert_eq!(path.subpaths[0].segments.len(), 9, "10 个顶点，末边收口");
        assert!(matches!(
            star_path(p(0.0, 0.0), 10.0, 4.0, 2, 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            star_path(p(0.0, 0.0), 4.0, 10.0, 5, 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            polygon_path(&[p(0.0, 0.0), p(1.0, 1.0)]),
            Err(Geom2dError::Invalid(_))
        ));
    }

    #[test]
    fn rounded_polygon_zero_radius_is_plain_polygon() {
        let points = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
        let plain = polygon_path(&points).expect("直角多边形");
        let rounded = rounded_polygon_path(&points, 0.0).expect("半径 0");
        assert_eq!(rounded, plain);
    }

    #[test]
    fn rounded_polygon_replaces_each_corner_with_a_cubic() {
        let path = rounded_regular_polygon(p(0.0, 0.0), 10.0, 4, 2.0, -std::f64::consts::FRAC_PI_2)
            .expect("圆角正方形");
        let sub = &path.subpaths[0];
        assert!(sub.closed, "闭合");
        // 4 个角各一段三次贝塞尔 + 3 段直边（首段是 move_to，不占段位）。
        let cubic_count = sub
            .segments
            .iter()
            .filter(|segment| matches!(segment, geom23_contracts::curve::Segment::Cubic { .. }))
            .count();
        assert_eq!(cubic_count, 4, "四个角各一段圆弧");
        assert_eq!(sub.segments.len(), 7, "4 角 + 3 条角间直边");
    }

    #[test]
    fn rounded_polygon_clamps_oversized_radius_and_rejects_bad_input() {
        // 外接圆半径 10 的正方形边长 10√2，内角 90°，半径上限 = 边长 / 2 ≈ 7.07。
        let path = rounded_regular_polygon(p(0.0, 0.0), 10.0, 4, 100.0, 0.0).expect("自动收小");
        let bounds = path.bounds().expect("盒");
        assert!(bounds.width <= 20.0 + 1e-9 && bounds.height <= 20.0 + 1e-9);
        assert!(matches!(
            rounded_regular_polygon(p(0.0, 0.0), 10.0, 4, -1.0, 0.0),
            Err(Geom2dError::Invalid(_))
        ));
        assert!(matches!(
            rounded_polygon_path(&[p(0.0, 0.0), p(1.0, 1.0)], 1.0),
            Err(Geom2dError::Invalid(_))
        ));
    }
}
