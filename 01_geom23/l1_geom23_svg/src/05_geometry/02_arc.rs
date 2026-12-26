//! 椭圆弧 → 三次贝塞尔（`svg.md` §6.2）。
//!
//! 按 SVG 1.1 实现附注 F.6.5 的端点参数化 → 中心参数化换算，再把每段不超过 90° 的弧
//! 用标准 `α = 4/3 · tan(Δθ/4)` 逼近（该逼近在 `geom23_geom2d::arc::Arc::spans`，本层只做端点→中心换算）。验收口径是 `svg.md` §11-2：与浏览器逐点比对误差
//! < 0.01 用户单位（逼近误差上限约 0.027% 半径，满足该口径）。
//!
//! 退化情形（半径为 0、起终点重合）返回空表，由调用方按直线处理。

use core::f64::consts::TAU;
use geom23_contracts::base::Point2D;

/// 一段椭圆弧的端点参数化描述。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// 起点。
    pub from: Point2D,
    /// 终点。
    pub to: Point2D,
    /// 两个半径 `(rx, ry)`，符号按标准取绝对值。
    pub radii: (f64, f64),
    /// 椭圆相对 X 轴的旋转角（角度制）。
    pub rotation_deg: f64,
    /// 是否走大于 180° 的那一侧。
    pub large_arc: bool,
    /// 是否沿正角方向画。
    pub sweep: bool,
}

impl Arc {
    /// 半径为 0 或起终点重合时为退化弧。
    pub fn is_degenerate(&self) -> bool {
        self.radii.0.abs() < f64::EPSILON
            || self.radii.1.abs() < f64::EPSILON
            || self.from == self.to
    }
}

/// 把一段弧拆成若干三次贝塞尔，返回 `[起点, 控制点1, 控制点2, 终点]`。
pub fn arc_to_cubics(arc: &Arc) -> Vec<[Point2D; 4]> {
    if arc.is_degenerate() {
        return Vec::new();
    }
    let (mut rx, mut ry) = (arc.radii.0.abs(), arc.radii.1.abs());
    let (sin_phi, cos_phi) = arc.rotation_deg.to_radians().sin_cos();

    let dx2 = (arc.from.x - arc.to.x) / 2.0;
    let dy2 = (arc.from.y - arc.to.y) / 2.0;
    let x1 = cos_phi * dx2 + sin_phi * dy2;
    let y1 = -sin_phi * dx2 + cos_phi * dy2;

    // F.6.6：半径太小放不下端点时按标准整体放大
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let grow = lambda.sqrt();
        rx *= grow;
        ry *= grow;
    }

    // F.6.5.2：求中心（椭圆自身坐标系）
    let numerator = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let factor = if denominator <= 0.0 {
        0.0
    } else {
        let sign = if arc.large_arc != arc.sweep {
            1.0
        } else {
            -1.0
        };
        sign * (numerator.max(0.0) / denominator).sqrt()
    };
    let cx1 = factor * rx * y1 / ry;
    let cy1 = -factor * ry * x1 / rx;
    let cx = cos_phi * cx1 - sin_phi * cy1 + (arc.from.x + arc.to.x) / 2.0;
    let cy = sin_phi * cx1 + cos_phi * cy1 + (arc.from.y + arc.to.y) / 2.0;

    // F.6.5.5 / F.6.5.6：起止角与扫过角
    let start = ((x1 - cx1) / rx, (y1 - cy1) / ry);
    let end = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let theta0 = start.1.atan2(start.0);
    let mut delta = angle_between(start.0, start.1, end.0, end.1);
    if !arc.sweep && delta > 0.0 {
        delta -= TAU;
    }
    if arc.sweep && delta < 0.0 {
        delta += TAU;
    }

    // 换算完就是**中心参数化**弧：拆 90° 段与 `α = 4/3·tan(Δ/4)` 逼近交给 SDK 的 2D 几何内核（`geom23_geom2d::arc`），
    // 本层只把结果摆成 `[起点, 控制点1, 控制点2, 终点]`。
    let centered = geom23_geom2d::arc::Arc {
        center: geom23_contracts::base::Point2D { x: cx, y: cy },
        rx,
        ry,
        rotation: arc.rotation_deg.to_radians(),
        start: theta0,
        sweep: delta,
    };
    let Ok(spans) = centered.spans() else {
        return Vec::new();
    };
    spans
        .into_iter()
        .map(|(from, cubic)| [from, cubic.c1, cubic.c2, cubic.end])
        .collect()
}

fn angle_between(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let dot = ux * vx + uy * vy;
    let cross = ux * vy - uy * vx;
    cross.atan2(dot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn half_circle_becomes_two_cubics_with_matching_endpoints() {
        let arc = Arc {
            from: point(0.0, 0.0),
            to: point(100.0, 0.0),
            radii: (50.0, 50.0),
            rotation_deg: 0.0,
            large_arc: false,
            sweep: true,
        };
        let cubics = arc_to_cubics(&arc);
        assert_eq!(cubics.len(), 2);
        let first = cubics[0][0];
        let last = cubics[cubics.len() - 1][3];
        assert!((first.x - 0.0).abs() < 1e-9 && (first.y - 0.0).abs() < 1e-9);
        assert!((last.x - 100.0).abs() < 1e-9 && (last.y - 0.0).abs() < 1e-9);
        // 半径 50 的半圆，最高处到 y = -50（Y 向下，负方向是上）
        let mid = cubics[0][3];
        assert!((mid.x - 50.0).abs() < 1e-9, "mid x = {}", mid.x);
        assert!((mid.y + 50.0).abs() < 1e-9, "mid y = {}", mid.y);
    }

    #[test]
    fn small_radii_are_scaled_up_to_fit_endpoints() {
        let arc = Arc {
            from: point(0.0, 0.0),
            to: point(100.0, 0.0),
            radii: (10.0, 10.0),
            rotation_deg: 0.0,
            large_arc: false,
            sweep: true,
        };
        let cubics = arc_to_cubics(&arc);
        let first = cubics[0][0];
        let last = cubics[cubics.len() - 1][3];
        assert!((first.x - 0.0).abs() < 1e-9 && (last.x - 100.0).abs() < 1e-9);
        for cubic in &cubics {
            for p in cubic {
                assert!(p.x.is_finite() && p.y.is_finite());
            }
        }
    }

    #[test]
    fn sweep_flag_picks_opposite_side() {
        let base = Arc {
            from: point(0.0, 0.0),
            to: point(100.0, 0.0),
            radii: (50.0, 50.0),
            rotation_deg: 0.0,
            large_arc: false,
            sweep: true,
        };
        let flipped = Arc {
            sweep: false,
            ..base
        };
        let up = arc_to_cubics(&base)[0][3];
        let down = arc_to_cubics(&flipped)[0][3];
        assert!(up.y * down.y < 0.0);
    }

    #[test]
    fn degenerate_arcs_return_no_cubics() {
        let zero_radius = Arc {
            from: point(0.0, 0.0),
            to: point(10.0, 0.0),
            radii: (0.0, 5.0),
            rotation_deg: 0.0,
            large_arc: false,
            sweep: true,
        };
        assert!(arc_to_cubics(&zero_radius).is_empty());
        let same_point = Arc {
            to: point(0.0, 0.0),
            ..zero_radius
        };
        assert!(same_point.is_degenerate());
    }
}
