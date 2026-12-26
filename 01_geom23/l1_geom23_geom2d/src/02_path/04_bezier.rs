//! 贝塞尔曲线的公共算子：求值 / 二次升三次 / de Casteljau 拆分 / 定步展平。
//!
//! # 为什么在 SDK
//!
//! 「二次升三次」（`2D图形生成器.md` 二、SVG `Q` 指令）与「按 `t` 拆分」、「定步展平」
//! 在 2D 生成器与 SVG 前端两侧都要用，公式只能有一份：本模块是唯一真值。
//! 求值转发 `geom23_math::curve` 的 `bezier_quad_2d` / `bezier_cubic_2d`（导数零点求极值也在那儿），
//! 本模块只补「升阶 / 拆分 / 采样」这三件 SDK 里原本没有的组合算子。

use geom23_contracts::base::Point2D;
pub use geom23_math::curve::{bezier_cubic_2d as cubic_at, bezier_quad_2d as quad_at};

/// 二次升三次：返回两个三次控制点（起点与终点不变）。
///
/// `c1 = p0 + 2/3·(c − p0)`、`c2 = p1 + 2/3·(c − p1)`；升阶不改变曲线本身。
pub fn quad_to_cubic(p0: Point2D, c: Point2D, p1: Point2D) -> (Point2D, Point2D) {
    let third = 2.0 / 3.0;
    (
        Point2D {
            x: p0.x + third * (c.x - p0.x),
            y: p0.y + third * (c.y - p0.y),
        },
        Point2D {
            x: p1.x + third * (c.x - p1.x),
            y: p1.y + third * (c.y - p1.y),
        },
    )
}

/// 一段三次贝塞尔的四个点 `(起点, 控制点1, 控制点2, 终点)`。
pub type CubicPoints = (Point2D, Point2D, Point2D, Point2D);

/// 在 `t` 处把三次贝塞尔拆成两段（de Casteljau），返回 `(左段, 右段)`。
pub fn cubic_split(
    p0: Point2D,
    c1: Point2D,
    c2: Point2D,
    p3: Point2D,
    t: f64,
) -> (CubicPoints, CubicPoints) {
    let lerp = |a: Point2D, b: Point2D, s: f64| Point2D {
        x: a.x + (b.x - a.x) * s,
        y: a.y + (b.y - a.y) * s,
    };
    let a = lerp(p0, c1, t);
    let b = lerp(c1, c2, t);
    let c = lerp(c2, p3, t);
    let d = lerp(a, b, t);
    let e = lerp(b, c, t);
    let m = lerp(d, e, t);
    ((p0, a, d, m), (m, e, c, p3))
}

/// 按固定步数展平三次贝塞尔（含起点与终点，共 `steps + 1` 个点）。
pub fn flatten_cubic(
    p0: Point2D,
    c1: Point2D,
    c2: Point2D,
    p3: Point2D,
    steps: usize,
) -> Vec<Point2D> {
    let steps = steps.max(1);
    (0..=steps)
        .map(|index| cubic_at(p0, c1, c2, p3, index as f64 / steps as f64))
        .collect()
}

/// 按固定步数展平二次贝塞尔（含起点与终点，共 `steps + 1` 个点）。
pub fn flatten_quad(p0: Point2D, c: Point2D, p1: Point2D, steps: usize) -> Vec<Point2D> {
    let steps = steps.max(1);
    (0..=steps)
        .map(|index| quad_at(p0, c, p1, index as f64 / steps as f64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn endpoints_are_exact() {
        let (p0, c, p1) = (p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0));
        assert!((quad_at(p0, c, p1, 0.0).x - 0.0).abs() < 1e-12);
        assert!((quad_at(p0, c, p1, 1.0).x - 10.0).abs() < 1e-12);
        // 对称二次曲线顶点在 t = 0.5，y = 10 / 2 = 5。
        assert!((quad_at(p0, c, p1, 0.5).y - 5.0).abs() < 1e-12);
        let cubic = cubic_at(p(0.0, 0.0), p(0.0, 0.0), p(10.0, 10.0), p(10.0, 10.0), 0.5);
        assert!((cubic.x - 5.0).abs() < 1e-12 && (cubic.y - 5.0).abs() < 1e-12);
    }

    #[test]
    fn raising_quad_to_cubic_keeps_the_curve() {
        let (p0, c, p1) = (p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0));
        let (c1, c2) = quad_to_cubic(p0, c, p1);
        for step in 0..=4 {
            let t = step as f64 / 4.0;
            let quad = quad_at(p0, c, p1, t);
            let cubic = cubic_at(p0, c1, c2, p1, t);
            assert!((quad.x - cubic.x).abs() < 1e-12, "t={t}");
            assert!((quad.y - cubic.y).abs() < 1e-12, "t={t}");
        }
    }

    #[test]
    fn split_meets_at_the_split_point() {
        let (p0, c1, c2, p3) = (p(0.0, 0.0), p(0.0, 10.0), p(10.0, 10.0), p(10.0, 0.0));
        let (left, right) = cubic_split(p0, c1, c2, p3, 0.25);
        assert_eq!(left.3, right.0);
        assert_eq!(left.0, p0);
        assert_eq!(right.3, p3);
        let expected = cubic_at(p0, c1, c2, p3, 0.25);
        assert!((left.3.x - expected.x).abs() < 1e-12);
    }

    #[test]
    fn flatten_keeps_both_endpoints_and_caps_steps() {
        let (p0, c1, c2, p3) = (p(0.0, 0.0), p(0.0, 10.0), p(10.0, 10.0), p(10.0, 0.0));
        let points = flatten_cubic(p0, c1, c2, p3, 4);
        assert_eq!(points.len(), 5);
        assert_eq!(points[0], p0);
        assert_eq!(points[4], p3);
        // 步数给 0 也至少给首尾两点。
        assert_eq!(flatten_quad(p0, c1, p3, 0).len(), 2);
    }
}
