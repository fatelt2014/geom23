//! 曲线与缓动（三维变换的配套件，对应契约里 `curve` 的求值侧）。
//!
//! 只放"渲染真的会调"的那几条：二次/三次贝塞尔、Catmull-Rom、Hermite，
//! 以及 UI 与动画用的缓动函数。采样一律按参数 `t ∈ [0, 1]`；
//! 按**弧长**取点 / 重参数化走 [`ArcLengthTable`]（等分采样累加弦长，表可缓存复用）。

use geom23_contracts::base::{Point2D, Point3D, Rect2D, Vector3};

/// 两点线性插值。
pub fn lerp_point(lhs: Point3D, rhs: Point3D, t: f64) -> Point3D {
    Point3D {
        x: lhs.x + t * (rhs.x - lhs.x),
        y: lhs.y + t * (rhs.y - lhs.y),
        z: lhs.z + t * (rhs.z - lhs.z),
    }
}

/// 二次贝塞尔。
pub fn bezier_quad(p0: Point3D, p1: Point3D, p2: Point3D, t: f64) -> Point3D {
    let u = 1.0 - t;
    let (a, b, c) = (u * u, 2.0 * u * t, t * t);
    Point3D {
        x: a * p0.x + b * p1.x + c * p2.x,
        y: a * p0.y + b * p1.y + c * p2.y,
        z: a * p0.z + b * p1.z + c * p2.z,
    }
}

/// 三次贝塞尔。
pub fn bezier_cubic(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, t: f64) -> Point3D {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point3D {
        x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        y: a * p0.y + b * p1.y + c * p2.y + d * p3.y,
        z: a * p0.z + b * p1.z + c * p2.z + d * p3.z,
    }
}

/// 三次 Hermite：给端点与端点切线。
pub fn hermite(p0: Point3D, m0: Vector3, p1: Point3D, m1: Vector3, t: f64) -> Point3D {
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    Point3D {
        x: h00 * p0.x + h10 * m0.x + h01 * p1.x + h11 * m1.x,
        y: h00 * p0.y + h10 * m0.y + h01 * p1.y + h11 * m1.y,
        z: h00 * p0.z + h10 * m0.z + h01 * p1.z + h11 * m1.z,
    }
}

/// Catmull-Rom（过 `p1 → p2` 段，`p0 / p3` 只提供切线）。
pub fn catmull_rom(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, t: f64) -> Point3D {
    let tangent = |a: Point3D, b: Point3D| Vector3 {
        x: 0.5 * (b.x - a.x),
        y: 0.5 * (b.y - a.y),
        z: 0.5 * (b.z - a.z),
    };
    hermite(p1, tangent(p0, p2), p2, tangent(p1, p3), t)
}

/// 采样三次贝塞尔为折线（`segments` 段，返回 `segments + 1` 个点）。
pub fn sample_bezier_cubic(
    p0: Point3D,
    p1: Point3D,
    p2: Point3D,
    p3: Point3D,
    segments: usize,
) -> Vec<Point3D> {
    let mut out = Vec::with_capacity(segments + 1);
    for step in 0..=segments {
        let t = step as f64 / segments as f64;
        out.push(bezier_cubic(p0, p1, p2, p3, t));
    }
    out
}

/// 折线长度。
pub fn polyline_length(points: &[Point3D]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].x - pair[0].x;
            let dy = pair[1].y - pair[0].y;
            let dz = pair[1].z - pair[0].z;
            (dx * dx + dy * dy + dz * dz).sqrt()
        })
        .sum()
}

/// 二维二次贝塞尔求值（`geom23_svg` 的 `Segment::Quad`、UI 描边共用）。
pub fn bezier_quad_2d(p0: Point2D, p1: Point2D, p2: Point2D, t: f64) -> Point2D {
    let u = 1.0 - t;
    let (a, b, c) = (u * u, 2.0 * u * t, t * t);
    Point2D {
        x: a * p0.x + b * p1.x + c * p2.x,
        y: a * p0.y + b * p1.y + c * p2.y,
    }
}

/// 二维三次贝塞尔求值。
pub fn bezier_cubic_2d(p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D, t: f64) -> Point2D {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point2D {
        x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        y: a * p0.y + b * p1.y + c * p2.y + d * p3.y,
    }
}

/// 一维二次贝塞尔在 `(0, 1)` 内的极值参数 `t`；没有内部极值返回 `None`。
pub fn quad_extrema_1d(p0: f64, p1: f64, p2: f64) -> Option<f64> {
    let denom = p0 - 2.0 * p1 + p2;
    if denom == 0.0 {
        return None;
    }
    let t = (p0 - p1) / denom;
    if t > 0.0 && t < 1.0 {
        Some(t)
    } else {
        None
    }
}

/// 一维三次贝塞尔在 `(0, 1)` 内的极值参数 `t`（升序，0 或 1 或 2 个）。
///
/// 导数是二次式 `3(a t² + b t + c)`；判别式非负时用数值稳定的求根式
/// （`q = -½(b + sign(b)√Δ)`，两根 `q/a` 与 `c/q`），避免两根相近时相减丢精度。
pub fn cubic_extrema_1d(p0: f64, p1: f64, p2: f64, p3: f64) -> Vec<f64> {
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let scale = p0.abs() + p1.abs() + p2.abs() + p3.abs();
    let mut roots = Vec::new();
    let mut keep = |t: f64| {
        if t > 0.0 && t < 1.0 {
            roots.push(t);
        }
    };
    if a.abs() <= 16.0 * f64::EPSILON * scale.max(1.0) {
        // 退化成一次式（或常值）：只剩一个可能根。
        if b != 0.0 {
            keep(-c / b);
        }
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let sqrt_disc = disc.sqrt();
            let q = -0.5 * (b + if b >= 0.0 { sqrt_disc } else { -sqrt_disc });
            if q != 0.0 {
                keep(q / a);
                keep(c / q);
            } else {
                // b == 0 且 Δ == 0：重根 t = 0。
                keep(-b / (2.0 * a));
            }
        }
    }
    roots.sort_by(f64::total_cmp);
    roots.dedup_by(|lhs, rhs| (*lhs - *rhs).abs() <= 1e-14);
    roots
}

/// 二维二次贝塞尔的**紧**包围盒（端点 + 两轴内部极值，不是控制点外接框）。
pub fn bezier_quad_bounds_2d(p0: Point2D, p1: Point2D, p2: Point2D) -> Rect2D {
    let mut xs = vec![p0.x, p2.x];
    let mut ys = vec![p0.y, p2.y];
    // 二次贝塞尔两轴的极值参数相同（同一分母 `p0 - 2p1 + p2`），有一个就两轴都用它。
    if let Some(t) = quad_extrema_1d(p0.x, p1.x, p2.x) {
        let point = bezier_quad_2d(p0, p1, p2, t);
        xs.push(point.x);
        ys.push(point.y);
    }
    if let Some(t) = quad_extrema_1d(p0.y, p1.y, p2.y) {
        let point = bezier_quad_2d(p0, p1, p2, t);
        xs.push(point.x);
        ys.push(point.y);
    }
    bounds_from_points(&xs, &ys)
}

/// 二维三次贝塞尔的**紧**包围盒（端点 + 两轴各自在 `(0, 1)` 内的导数零点）。
pub fn bezier_cubic_bounds_2d(p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D) -> Rect2D {
    let mut xs = vec![p0.x, p3.x];
    let mut ys = vec![p0.y, p3.y];
    let mut ts = cubic_extrema_1d(p0.x, p1.x, p2.x, p3.x);
    ts.extend(cubic_extrema_1d(p0.y, p1.y, p2.y, p3.y));
    for t in ts {
        let point = bezier_cubic_2d(p0, p1, p2, p3, t);
        xs.push(point.x);
        ys.push(point.y);
    }
    bounds_from_points(&xs, &ys)
}

/// 由采样点集装矩形（宽高恒非负，对齐 `Rect2D` 口径）。
fn bounds_from_points(xs: &[f64], ys: &[f64]) -> Rect2D {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &x in xs {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
    }
    for &y in ys {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    Rect2D {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0.0),
        height: (max_y - min_y).max(0.0),
    }
}

/// 曲线的弧长表：按参数 `t ∈ [0, 1]` 等分 `segments` 段求值、累加弦长。
///
/// 用途是按**弧长**取点（匀速沿曲线运动、虚线偏移、描边等距撒点）：
/// `t = table.t_at_length(s)` 再代回曲线求值函数即可。表只依赖曲线本身，可缓存复用。
/// 折线弦长对弧长的误差是 O(1/segments²) 量级（曲率有界时），`segments` 取 32–128
/// 通常已足够；端点处恒精确（`t_at_length(0) = 0`、`t_at_length(total) = 1`）。
#[derive(Clone, Debug, PartialEq)]
pub struct ArcLengthTable {
    /// 采样参数（升序，首 0 末 1）。
    ts: Vec<f64>,
    /// 自起点累计的弦长（非降，首 0）。
    lengths: Vec<f64>,
}

impl ArcLengthTable {
    /// 由任意参数曲线构造：`point(t)` 给出 `t ∈ [0, 1]` 处的坐标（`[x, y, z]`，二维曲线 z 填 0）。
    ///
    /// `segments` 为 0 时按 1 段处理（只含首尾两点）。
    pub fn from_fn(segments: usize, point: impl Fn(f64) -> [f64; 3]) -> Self {
        let segments = segments.max(1);
        let mut ts = Vec::with_capacity(segments + 1);
        let mut lengths = Vec::with_capacity(segments + 1);
        let mut previous = point(0.0);
        let mut total = 0.0;
        ts.push(0.0);
        lengths.push(0.0);
        for step in 1..=segments {
            let t = step as f64 / segments as f64;
            let current = point(t);
            total += segment_length(previous, current);
            ts.push(t);
            lengths.push(total);
            previous = current;
        }
        Self { ts, lengths }
    }

    /// 三维二次贝塞尔的弧长表。
    pub fn for_quad(p0: Point3D, p1: Point3D, p2: Point3D, segments: usize) -> Self {
        Self::from_fn(segments, |t| {
            let point = bezier_quad(p0, p1, p2, t);
            [point.x, point.y, point.z]
        })
    }

    /// 三维三次贝塞尔的弧长表。
    pub fn for_cubic(p0: Point3D, p1: Point3D, p2: Point3D, p3: Point3D, segments: usize) -> Self {
        Self::from_fn(segments, |t| {
            let point = bezier_cubic(p0, p1, p2, p3, t);
            [point.x, point.y, point.z]
        })
    }

    /// 二维二次贝塞尔的弧长表。
    pub fn for_quad_2d(p0: Point2D, p1: Point2D, p2: Point2D, segments: usize) -> Self {
        Self::from_fn(segments, |t| {
            let point = bezier_quad_2d(p0, p1, p2, t);
            [point.x, point.y, 0.0]
        })
    }

    /// 二维三次贝塞尔的弧长表。
    pub fn for_cubic_2d(
        p0: Point2D,
        p1: Point2D,
        p2: Point2D,
        p3: Point2D,
        segments: usize,
    ) -> Self {
        Self::from_fn(segments, |t| {
            let point = bezier_cubic_2d(p0, p1, p2, p3, t);
            [point.x, point.y, 0.0]
        })
    }

    /// 曲线总长（折线弦长之和；曲线退化成一点时为 0）。
    pub fn total_length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// 弧长 `length` 处的参数 `t`（越界夹到 `[0, 1]`，负值 / NaN 当 0）。
    ///
    /// 在表内二分定位所在弦段再线性插值；`length == total_length()` 精确返回 1.0。
    pub fn t_at_length(&self, length: f64) -> f64 {
        let total = self.total_length();
        if length.is_nan() || length <= 0.0 {
            return 0.0;
        }
        if total <= 0.0 || length >= total {
            return if total <= 0.0 { 0.0 } else { 1.0 };
        }
        // 第一个累计长大于 length 的下标 → 区间 [lo, hi] 夹住 length。
        let hi = self.lengths.partition_point(|&acc| acc <= length);
        let hi = hi.min(self.lengths.len() - 1);
        let lo = hi - 1;
        let span = self.lengths[hi] - self.lengths[lo];
        if span <= 0.0 {
            return self.ts[lo];
        }
        let fraction = (length - self.lengths[lo]) / span;
        self.ts[lo] + fraction * (self.ts[hi] - self.ts[lo])
    }

    /// 参数 `t` 处的累计弧长（越界夹到 `[0, 1]`）。
    pub fn length_at_t(&self, t: f64) -> f64 {
        if t.is_nan() || t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return self.total_length();
        }
        let hi = self.ts.partition_point(|&sample| sample <= t);
        let hi = hi.min(self.ts.len() - 1);
        let lo = hi - 1;
        let span = self.ts[hi] - self.ts[lo];
        if span <= 0.0 {
            return self.lengths[lo];
        }
        let fraction = (t - self.ts[lo]) / span;
        self.lengths[lo] + fraction * (self.lengths[hi] - self.lengths[lo])
    }

    /// 采样参数表（升序，首 0 末 1）。
    pub fn parameters(&self) -> &[f64] {
        &self.ts
    }
}

/// 两个 `[x, y, z]` 坐标之间的欧氏距离。
fn segment_length(lhs: [f64; 3], rhs: [f64; 3]) -> f64 {
    let dx = rhs[0] - lhs[0];
    let dy = rhs[1] - lhs[1];
    let dz = rhs[2] - lhs[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Hermite 平滑阶跃：`[edge0, edge1]` 之外夹取。
pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if edge0 == edge1 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 缓入（三次）。
pub fn ease_in_cubic(t: f64) -> f64 {
    t * t * t
}

/// 缓出（三次）。
pub fn ease_out_cubic(t: f64) -> f64 {
    let u = 1.0 - t;
    1.0 - u * u * u
}

/// 缓入缓出（三次）。
pub fn ease_in_out_cubic(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = -2.0 * t + 2.0;
        1.0 - u * u * u / 2.0
    }
}

/// 缓入缓出（正弦）。
pub fn ease_in_out_sine(t: f64) -> f64 {
    -(std::f64::consts::PI * t).cos() / 2.0 + 0.5
}

/// 弹簧式过冲（UI 弹层用），`t ∈ [0, 1]`。
pub fn ease_out_back(t: f64) -> f64 {
    let c1 = 1.701_58;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    fn p(x: f64, y: f64) -> Point3D {
        Point3D { x, y, z: 0.0 }
    }

    #[test]
    fn bezier_endpoints_and_midpoint() {
        let a = p(0.0, 0.0);
        let b = p(1.0, 2.0);
        let c = p(2.0, 0.0);
        assert_eq!(bezier_quad(a, b, c, 0.0), a);
        assert_eq!(bezier_quad(a, b, c, 1.0), c);
        let mid = bezier_quad(a, b, c, 0.5);
        assert!(approx_eq(mid.x, 1.0) && approx_eq(mid.y, 1.0));

        let d = p(3.0, 3.0);
        let line = sample_bezier_cubic(a, b, c, d, 4);
        assert_eq!(line.len(), 5);
        assert_eq!(line[0], a);
        assert_eq!(line[4], d);
    }

    #[test]
    fn catmull_rom_passes_through_control_points() {
        let a = p(0.0, 0.0);
        let b = p(1.0, 1.0);
        let c = p(2.0, 0.0);
        let d = p(3.0, 1.0);
        assert_eq!(catmull_rom(a, b, c, d, 0.0), b);
        assert_eq!(catmull_rom(a, b, c, d, 1.0), c);
    }

    fn p2(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn two_dimensional_evaluation_and_extrema() {
        let a = p2(0.0, 0.0);
        let b = p2(1.0, 2.0);
        let c = p2(2.0, 0.0);
        let mid = bezier_quad_2d(a, b, c, 0.5);
        assert!(approx_eq(mid.x, 1.0) && approx_eq(mid.y, 1.0));
        assert_eq!(quad_extrema_1d(0.0, 2.0, 0.0), Some(0.5));
        assert_eq!(quad_extrema_1d(0.0, 1.0, 2.0), None);

        // 1D 三次：p = [0, 1, 0, 0] 的导数零点在 t = 1/3（另有一根 t = 1 落在边界外）。
        let roots = cubic_extrema_1d(0.0, 1.0, 0.0, 0.0);
        assert_eq!(roots.len(), 1);
        assert!((roots[0] - 1.0 / 3.0).abs() < 1e-12, "{roots:?}");
        // 退化成线性：a == 0，b = -6，c = 3 → t = 0.5。
        let linear_roots = cubic_extrema_1d(0.0, 3.0, 3.0, 0.0);
        assert_eq!(linear_roots.len(), 1);
        assert!((linear_roots[0] - 0.5).abs() < 1e-12);
        // 单调递增：没有内部极值。
        assert!(cubic_extrema_1d(0.0, 1.0, 2.0, 3.0).is_empty());
    }

    #[test]
    fn tight_bounds_beat_the_control_hull() {
        let a = p2(0.0, 0.0);
        let b = p2(1.0, 2.0);
        let c = p2(2.0, 0.0);
        let quad = bezier_quad_bounds_2d(a, b, c);
        assert!(approx_eq(quad.x, 0.0) && approx_eq(quad.width, 2.0));
        // 控制点最高到 y = 2，曲线最高只到 y = 1。
        assert!(approx_eq(quad.y, 0.0) && approx_eq(quad.height, 1.0));

        let c1 = p2(0.0, 1.0);
        let c2 = p2(0.0, 1.0);
        let cubic = bezier_cubic_bounds_2d(a, c1, c2, a);
        // 曲线只在 x = 0 与 y ∈ [0, 0.75] 之间；控制点外接框会高到 1。
        assert!(approx_eq(cubic.x, 0.0) && approx_eq(cubic.width, 0.0));
        assert!(approx_eq(cubic.height, 0.75), "{cubic:?}");
    }

    #[test]
    fn easing_bounds() {
        assert!(approx_eq(ease_in_cubic(0.0), 0.0));
        assert!(approx_eq(ease_out_cubic(1.0), 1.0));
        assert!(approx_eq(ease_in_out_cubic(0.5), 0.5));
        assert!(approx_eq(ease_in_out_sine(0.0), 0.0));
        assert!(smoothstep(0.0, 1.0, 2.0) == 1.0);
        assert!((polyline_length(&[p(0.0, 0.0), p(3.0, 4.0)]) - 5.0).abs() < 1e-12);
    }

    fn p3(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    #[test]
    fn arc_length_table_is_exact_on_straight_cubics() {
        // 控制点均分的直线三次：x(t) = 3t，弧长 = 3t。
        let p0 = p3(0.0, 0.0, 0.0);
        let p1 = p3(1.0, 0.0, 0.0);
        let p2 = p3(2.0, 0.0, 0.0);
        let p3_end = p3(3.0, 0.0, 0.0);
        let table = ArcLengthTable::for_cubic(p0, p1, p2, p3_end, 64);
        assert!((table.total_length() - 3.0).abs() < 1e-12);
        assert_eq!(table.t_at_length(0.0), 0.0);
        assert_eq!(table.t_at_length(3.0), 1.0);
        assert!((table.t_at_length(1.5) - 0.5).abs() < 1e-12);
        assert!((table.t_at_length(0.75) - 0.25).abs() < 1e-12);
        assert!((table.length_at_t(0.25) - 0.75).abs() < 1e-12);
        // 越界夹取：负值 / NaN 当 0，超过总长当 1。
        assert_eq!(table.t_at_length(-1.0), 0.0);
        assert_eq!(table.t_at_length(f64::NAN), 0.0);
        assert_eq!(table.t_at_length(99.0), 1.0);
        assert_eq!(table.length_at_t(-0.5), 0.0);
        assert_eq!(table.length_at_t(2.0), 3.0);
        assert_eq!(table.parameters().len(), 65);
    }

    #[test]
    fn arc_length_reparametrizes_a_curved_bezier_monotonically() {
        // 2D 二次：对称拱形 (0,0)-(1,2)-(2,0)，中点弧长应落在 t = 0.5。
        let a = p2(0.0, 0.0);
        let b = p2(1.0, 2.0);
        let c = p2(2.0, 0.0);
        let quad = ArcLengthTable::for_quad_2d(a, b, c, 256);
        let total = quad.total_length();
        // 弦长 2 ≤ 弧长 ≤ 控制多边形长 2√5。
        assert!(total > 2.0 && total < 2.0 * 5.0_f64.sqrt());
        assert!((quad.t_at_length(total * 0.5) - 0.5).abs() < 1e-3);
        let mid = bezier_quad_2d(a, b, c, quad.t_at_length(total * 0.5));
        assert!((mid.x - 1.0).abs() < 1e-3 && (mid.y - 1.0).abs() < 1e-3);

        // 等弧长步进：t 单调递增，映射回曲线的相邻步长近似相等。
        let (c0, c1, c2, c3) = (
            p3(0.0, 0.0, 0.0),
            p3(3.0, 6.0, 0.0),
            p3(6.0, -2.0, 2.0),
            p3(9.0, 0.0, 0.0),
        );
        let cubic = ArcLengthTable::for_cubic(c0, c1, c2, c3, 256);
        let mut previous_t = -1.0;
        let mut previous_point = bezier_cubic(c0, c1, c2, c3, 0.0);
        let step = cubic.total_length() / 8.0;
        for index in 1..=8 {
            let t = cubic.t_at_length(step * index as f64);
            assert!(t > previous_t, "t 必须随弧长单调增");
            previous_t = t;
            let point = bezier_cubic(c0, c1, c2, c3, t);
            let chord = polyline_length(&[previous_point, point]);
            // 弧长均匀 → 弦长也近似均匀（允许曲率造成的偏差）。
            assert!(
                (chord - step).abs() < step * 0.35,
                "第 {index} 步弦长 {chord}，期望约 {step}"
            );
            previous_point = point;
        }
    }

    #[test]
    fn degenerate_or_single_segment_tables_do_not_blow_up() {
        // 退化成一点的曲线：总长 0，任意弧长都夹在起点。
        let dot = p3(2.0, 3.0, 4.0);
        let table = ArcLengthTable::for_cubic(dot, dot, dot, dot, 32);
        assert_eq!(table.total_length(), 0.0);
        assert_eq!(table.t_at_length(0.0), 0.0);
        assert_eq!(table.t_at_length(1.0), 0.0);
        // segments = 0 按 1 段算：只含首尾两个采样。
        let line = ArcLengthTable::from_fn(0, |t| [t * 4.0, 0.0, 0.0]);
        assert_eq!(line.parameters(), &[0.0, 1.0]);
        assert!((line.total_length() - 4.0).abs() < 1e-12);
        assert!((line.t_at_length(1.0) - 0.25).abs() < 1e-12);
    }
}
