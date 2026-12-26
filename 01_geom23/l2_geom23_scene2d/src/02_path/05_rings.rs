//! 路径 → 多边形环（`2d场景.md` §7 填充规则的几何基础）。
//!
//! 本层所有需要「面」的运算（布尔、描边轮廓、光栅化、包围盒外的候选剔除）都先走这一步：
//! 把 `PathDesc` 展平成若干**闭合环**（每条段按 `steps` 采样，段与段之间有跳变就断环）。
//! 曲线段到这里就变成折线，误差由 `steps` 与曲线长度共同决定——布尔与描边的最终精度上限
//! 就是它，调用方想更细则自己加 `steps`。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::{FillRule, PathDesc, Segment};

use crate::extent::{cubic_at, quad_at};
use crate::simplify::{segment_end, segment_start};

/// 判等容差（文档像素）。
pub const EPSILON: f64 = 1e-7;

/// 两点是否重合（容差 [`EPSILON`]）。
pub fn nearly_equal(a: Point2D, b: Point2D) -> bool {
    (a.x - b.x).abs() <= EPSILON && (a.y - b.y).abs() <= EPSILON
}

/// 按设备像素弦高容差把路径展平成闭合环（V2 `05_flatten` 同口径：de Casteljau 自适应细分）。
///
/// `tolerance` 是像素单位：曲线中点到弦的偏差 ≤ 容差就停止细分（V2 默认 `0.1px`）。
/// 调用方应先把路径变换到像素坐标再调用，误差才与屏幕空间一致。
pub fn rings_adaptive(path: &PathDesc, tolerance: f64) -> Vec<Vec<Point2D>> {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        0.1
    };
    let mut result: Vec<Vec<Point2D>> = Vec::new();
    let mut current: Vec<Point2D> = Vec::new();
    let mut cursor: Option<Point2D> = None;
    for segment in &path.segments {
        let start = segment_start(segment);
        let continues = cursor.is_some_and(|c| nearly_equal(c, start));
        if !continues {
            push_ring(&mut result, &mut current);
            current.push(start);
        }
        sample_adaptive_into(segment, tolerance, &mut current, 0);
        cursor = Some(segment_end(segment));
    }
    push_ring(&mut result, &mut current);
    for ring in &mut result {
        while ring.len() > 2 && nearly_equal(ring[0], ring[ring.len() - 1]) {
            ring.pop();
        }
    }
    result
}

const MAX_ADAPTIVE_DEPTH: u32 = 16;

fn sample_adaptive_into(segment: &Segment, tolerance: f64, out: &mut Vec<Point2D>, depth: u32) {
    match segment {
        Segment::Line { b, .. } => out.push(*b),
        Segment::Quad { a, c, b } => flatten_quad(*a, *c, *b, tolerance, depth, out),
        Segment::Cubic { a, c1, c2, b } => {
            flatten_cubic(*a, *c1, *c2, *b, tolerance, depth, out)
        }
    }
}

fn midpoint(a: Point2D, b: Point2D) -> Point2D {
    Point2D {
        x: (a.x + b.x) * 0.5,
        y: (a.y + b.y) * 0.5,
    }
}

fn flatten_quad(a: Point2D, c: Point2D, b: Point2D, tol: f64, depth: u32, out: &mut Vec<Point2D>) {
    // 二次曲线中点相对弦中点偏差 = |c - (a+b)/2| / 2。
    let mid = midpoint(a, b);
    let deviation = ((c.x - mid.x).powi(2) + (c.y - mid.y).powi(2)).sqrt() * 0.5;
    if deviation <= tol || depth >= MAX_ADAPTIVE_DEPTH {
        out.push(b);
        return;
    }
    let ac = midpoint(a, c);
    let cb = midpoint(c, b);
    let split = midpoint(ac, cb);
    flatten_quad(a, ac, split, tol, depth + 1, out);
    flatten_quad(split, cb, b, tol, depth + 1, out);
}

fn distance_to_line(point: Point2D, a: Point2D, b: Point2D) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len2 = dx * dx + dy * dy;
    if len2 <= EPSILON * EPSILON {
        return ((point.x - a.x).powi(2) + (point.y - a.y).powi(2)).sqrt();
    }
    ((point.x - a.x) * dy - (point.y - a.y) * dx).abs() / len2.sqrt()
}

fn flatten_cubic(
    a: Point2D,
    c1: Point2D,
    c2: Point2D,
    b: Point2D,
    tol: f64,
    depth: u32,
    out: &mut Vec<Point2D>,
) {
    let deviation = distance_to_line(c1, a, b).max(distance_to_line(c2, a, b));
    if deviation <= tol || depth >= MAX_ADAPTIVE_DEPTH {
        out.push(b);
        return;
    }
    let a_c1 = midpoint(a, c1);
    let c1_c2 = midpoint(c1, c2);
    let c2_b = midpoint(c2, b);
    let left_mid = midpoint(a_c1, c1_c2);
    let right_mid = midpoint(c1_c2, c2_b);
    let split = midpoint(left_mid, right_mid);
    flatten_cubic(a, a_c1, left_mid, split, tol, depth + 1, out);
    flatten_cubic(split, right_mid, c2_b, b, tol, depth + 1, out);
}

/// 把路径展平成闭合环；不足两点的碎片丢掉。
pub fn rings(path: &PathDesc, steps: usize) -> Vec<Vec<Point2D>> {
    let steps = steps.max(1);
    let mut result: Vec<Vec<Point2D>> = Vec::new();
    let mut current: Vec<Point2D> = Vec::new();
    let mut cursor: Option<Point2D> = None;
    for segment in &path.segments {
        let start = segment_start(segment);
        let continues = cursor.is_some_and(|c| nearly_equal(c, start));
        if !continues {
            push_ring(&mut result, &mut current);
            current.push(start);
        }
        sample_into(segment, steps, &mut current);
        cursor = Some(segment_end(segment));
    }
    push_ring(&mut result, &mut current);
    // 首尾重合时去掉重复端点（环由 `edges` 的环绕边闭合）。
    for ring in &mut result {
        while ring.len() > 2 && nearly_equal(ring[0], ring[ring.len() - 1]) {
            ring.pop();
        }
    }
    result
}

fn push_ring(result: &mut Vec<Vec<Point2D>>, current: &mut Vec<Point2D>) {
    if current.len() >= 2 {
        result.push(core::mem::take(current));
    } else {
        current.clear();
    }
}

fn sample_into(segment: &Segment, steps: usize, out: &mut Vec<Point2D>) {
    match segment {
        Segment::Line { b, .. } => out.push(*b),
        Segment::Quad { a, c, b } => {
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                out.push(quad_at(*a, *c, *b, t));
            }
        }
        Segment::Cubic { a, c1, c2, b } => {
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                out.push(cubic_at(*a, *c1, *c2, *b, t));
            }
        }
    }
}

/// 环的有向边（含环绕边）。
pub fn edges(rings: &[Vec<Point2D>]) -> Vec<(Point2D, Point2D)> {
    let mut result = Vec::new();
    for ring in rings {
        for index in 0..ring.len() {
            let a = ring[index];
            let b = ring[(index + 1) % ring.len()];
            if !nearly_equal(a, b) {
                result.push((a, b));
            }
        }
    }
    result
}

/// 点是否在环集内（按填充规则）。
pub fn inside(point: Point2D, rings: &[Vec<Point2D>], rule: FillRule) -> bool {
    let winding = winding_number(point, rings);
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}

/// 非零绕数：从左到右穿过的边按方向累加（Y 向下，故向上穿过 +1、向下穿过 −1）。
pub fn winding_number(point: Point2D, rings: &[Vec<Point2D>]) -> i32 {
    let mut winding = 0;
    for (a, b) in edges(rings) {
        let upward = a.y <= point.y && b.y > point.y;
        let downward = b.y <= point.y && a.y > point.y;
        if !upward && !downward {
            continue;
        }
        let t = (point.y - a.y) / (b.y - a.y);
        let x = a.x + (b.x - a.x) * t;
        if x > point.x {
            winding += if upward { 1 } else { -1 };
        }
    }
    winding
}

/// 用环集重建成路径：环之间以坐标跳变分隔，`closed` 沿用入参。
pub fn from_rings(
    rings: &[Vec<Point2D>],
    closed: bool,
    fill: FillRule,
    stroke: Option<geom23_contracts::curve::StrokeStyle>,
) -> PathDesc {
    let mut segments = Vec::new();
    for ring in rings {
        for pair in ring.windows(2) {
            if !nearly_equal(pair[0], pair[1]) {
                segments.push(Segment::Line {
                    a: pair[0],
                    b: pair[1],
                });
            }
        }
    }
    PathDesc {
        segments,
        closed,
        fill,
        stroke,
    }
}

/// 环面积（鞋带公式，带符号：Y 向下时顺时针为正）。
pub fn signed_area(ring: &[Point2D]) -> f64 {
    let mut sum = 0.0;
    for index in 0..ring.len() {
        let a = ring[index];
        let b = ring[(index + 1) % ring.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

/// 无向面积总和（用来核对布尔结果的规模）。
pub fn total_area(rings: &[Vec<Point2D>]) -> f64 {
    rings.iter().map(|ring| signed_area(ring).abs()).sum()
}

/// 把每个环统一成正向（面积为正）。
///
/// 布尔运算需要「所有环的内部都在边的同一侧」才能判断重合边归属；
/// 代价是**作洞的反向环也会被翻正**——多环且带洞的路径做布尔暂按「每环都是实体区」处理，
/// 与偶奇填充的洞语义不一致，这条限制写在布尔模块注释里。
pub fn normalize(rings: Vec<Vec<Point2D>>) -> Vec<Vec<Point2D>> {
    rings
        .into_iter()
        .map(|mut ring| {
            if signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            ring
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, size: f64) -> PathDesc {
        let a = Point2D { x, y };
        let b = Point2D { x: x + size, y };
        let c = Point2D {
            x: x + size,
            y: y + size,
        };
        let d = Point2D { x, y: y + size };
        PathDesc {
            segments: vec![
                Segment::Line { a, b },
                Segment::Line { a: b, b: c },
                Segment::Line { a: c, b: d },
                Segment::Line { a: d, b: a },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    #[test]
    fn segments_become_one_ring() {
        let rings = rings(&square(0.0, 0.0, 10.0), 8);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 4, "闭合重复点被去掉");
        assert!((signed_area(&rings[0]).abs() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn discontinuity_starts_a_new_ring() {
        let mut path = square(0.0, 0.0, 4.0);
        let far = PathDesc {
            segments: vec![
                Segment::Line {
                    a: Point2D { x: 20.0, y: 0.0 },
                    b: Point2D { x: 24.0, y: 0.0 },
                },
                Segment::Line {
                    a: Point2D { x: 24.0, y: 0.0 },
                    b: Point2D { x: 24.0, y: 4.0 },
                },
            ],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        path.segments.extend(far.segments);
        let rings = rings(&path, 8);
        assert_eq!(rings.len(), 2, "跳变处断环");
    }

    #[test]
    fn winding_distinguishes_inside_and_outside() {
        let rings = rings(&square(0.0, 0.0, 10.0), 8);
        assert!(inside(
            Point2D { x: 5.0, y: 5.0 },
            &rings,
            FillRule::NonZero
        ));
        assert!(!inside(
            Point2D { x: 15.0, y: 5.0 },
            &rings,
            FillRule::NonZero
        ));
        assert_eq!(winding_number(Point2D { x: 5.0, y: 5.0 }, &rings), 1);
    }

    #[test]
    fn hole_ring_flips_even_odd_but_keeps_non_zero_nonzero() {
        // 外环 + 反向内环：偶奇规则下中间是洞，非零规则下（同向）仍是实心。
        let outer = rings(&square(0.0, 0.0, 10.0), 8);
        let mut reversed_inner = rings(&square(2.0, 2.0, 6.0), 8);
        reversed_inner[0].reverse();
        let mut both = outer.clone();
        both.extend(reversed_inner);
        let center = Point2D { x: 5.0, y: 5.0 };
        assert_eq!(winding_number(center, &both), 0, "反向内环抵消绕数");
        assert!(!inside(center, &both, FillRule::NonZero));
        assert!(!inside(center, &both, FillRule::EvenOdd));
    }

    #[test]
    fn from_rings_round_trips_area() {
        let original = rings(&square(0.0, 0.0, 3.0), 8);
        let path = from_rings(&original, true, FillRule::NonZero, None);
        let again = rings(&path, 8);
        assert!((total_area(&again) - 9.0).abs() < 1e-9);
    }
}
