// 代码风格鸿蒙化
// USD 未涉及：三维变换把手的轴定义与环形把手采样点（只认契约点与轴）。
//! 是什么：**三维变换把手几何**（从引擎 `13_interaction3d/03_gizmo.rs` 收归）——
//!   - [`Axis`]：三轴枚举（X 红 / Y 绿 / Z 蓝）、单位向量、下标与轴名；
//!   - [`ring_points`]：绕指定轴、以 `center` 为圆心的圆环采样点（世界坐标，含首尾闭合点）。
//!
//! 参数和返回：`ring_points(center, radius, axis, segments) -> Vec<Point3D>`（段数至少 3，返回 `segments + 1` 个点）。
//! 一般用法：`for pair in ring_points(center, 1.0, Axis::Y, 48).windows(2) { 投影到屏幕画线 }`。

use geom23_contracts::base::{Point3D, Vector3};
use geom23_math::mat;

/// 把手轴。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    /// X 轴（红）。
    X,
    /// Y 轴（绿，世界上方向）。
    Y,
    /// Z 轴（蓝）。
    Z,
}

impl Axis {
    /// 全部三轴（画把手顺序：X、Y、Z）。
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// 轴下标（0 = X、1 = Y、2 = Z）。
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }

    /// 单位方向向量（世界 / 局部系同向，Y 上）。
    #[must_use]
    pub fn vector(self) -> [f64; 3] {
        match self {
            Self::X => [1.0, 0.0, 0.0],
            Self::Y => [0.0, 1.0, 0.0],
            Self::Z => [0.0, 0.0, 1.0],
        }
    }

    /// 轴名。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    /// 线性颜色（X 红 / Y 绿 / Z 蓝）。
    #[must_use]
    pub fn color(self) -> [f32; 3] {
        match self {
            Self::X => [1.0, 0.16, 0.16],
            Self::Y => [0.2, 0.86, 0.25],
            Self::Z => [0.25, 0.48, 1.0],
        }
    }
}

/// 绕轴圆环采样点（世界坐标）：`segments` 段至少 3，返回 `segments + 1` 个点（末点与首点重合，直接 `windows(2)` 成闭合折线）。
///
/// 局部圆平面：X 轴用 YZ 平面、Y 轴用 XZ 平面、Z 轴用 XY 平面；`radius` 取绝对值，非有限返回空表。
#[must_use]
pub fn ring_points(center: Point3D, radius: f64, axis: Axis, segments: usize) -> Vec<Point3D> {
    if !(radius.is_finite() && center.x.is_finite() && center.y.is_finite() && center.z.is_finite())
        || radius <= 0.0
    {
        return Vec::new();
    }
    let segments = segments.max(3);
    let mut points = Vec::with_capacity(segments + 1);
    for step in 0..segments {
        let angle = std::f64::consts::TAU * step as f64 / segments as f64;
        let (sin, cos) = angle.sin_cos();
        let (dx, dy, dz) = match axis {
            Axis::X => (0.0, cos * radius, sin * radius),
            Axis::Y => (cos * radius, 0.0, sin * radius),
            Axis::Z => (cos * radius, sin * radius, 0.0),
        };
        points.push(Point3D {
            x: center.x + dx,
            y: center.y + dy,
            z: center.z + dz,
        });
    }
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

/// 与 `axis` 正交的一对单位向量（保证右手系；零轴按 +Y 兜底）。
#[must_use]
pub fn orthonormal_basis(axis: Vector3) -> (Vector3, Vector3) {
    let n = mat::normalize(axis).unwrap_or(Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });
    let seed = if n.x.abs() < 0.9 {
        Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    } else {
        Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        }
    };
    let u = mat::normalize(mat::cross(n, seed)).unwrap_or(Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    });
    let v = mat::normalize(mat::cross(n, u)).unwrap_or(Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });
    (u, v)
}

/// 绕任意 `axis` 的圆环 / 虚线环折线段：每 `on + off` 段里画 `on` 段（`off = 0` 即实线）。
#[must_use]
pub fn ring_segments(
    center: Point3D,
    axis: Vector3,
    radius: f64,
    segments: usize,
    on: usize,
    off: usize,
) -> Vec<(Point3D, Point3D)> {
    let segments = segments.max(3);
    let (u, v) = orthonormal_basis(axis);
    let step = on + off;
    let mut lines = Vec::with_capacity(segments);
    for i in 0..segments {
        if off > 0 && step > 0 && i % step >= on {
            continue;
        }
        let t0 = i as f64 / segments as f64 * std::f64::consts::TAU;
        let t1 = (i + 1) as f64 / segments as f64 * std::f64::consts::TAU;
        let point = |t: f64| {
            let (sin, cos) = (t.sin(), t.cos());
            Point3D {
                x: center.x + ((u.x * cos) + (v.x * sin)) * radius,
                y: center.y + ((u.y * cos) + (v.y * sin)) * radius,
                z: center.z + ((u.z * cos) + (v.z * sin)) * radius,
            }
        };
        lines.push((point(t0), point(t1)));
    }
    lines
}

/// 等距虚线：把 `a → b` 切成 `on + off` 段，只留前 `on` 段。
#[must_use]
pub fn dashed_segment(
    a: Point3D,
    b: Point3D,
    on: usize,
    off: usize,
) -> Vec<(Point3D, Point3D)> {
    let total = (on + off).max(2);
    let inv = 1.0 / total as f64;
    let step = Vector3 {
        x: (b.x - a.x) * inv,
        y: (b.y - a.y) * inv,
        z: (b.z - a.z) * inv,
    };
    let mut lines = Vec::with_capacity(on);
    for i in 0..total {
        if i % total >= on {
            continue;
        }
        let point = |k: f64| Point3D {
            x: a.x + step.x * k,
            y: a.y + step.y * k,
            z: a.z + step.z * k,
        };
        lines.push((point(i as f64), point((i + 1) as f64)));
    }
    lines
}

/// 线锥（底圈 + 母线）：`base` 是底面圆心，`dir` 指向尖端；母线根数 `segments.clamp(3, 4)`。
#[must_use]
pub fn cone_segments(
    base: Point3D,
    dir: Vector3,
    length: f64,
    radius: f64,
    segments: usize,
) -> Vec<(Point3D, Point3D)> {
    let axis = mat::normalize(dir).unwrap_or(Vector3 {
        x: 0.0,
        y: 0.0,
        z: -1.0,
    });
    let tip = Point3D {
        x: base.x + axis.x * length,
        y: base.y + axis.y * length,
        z: base.z + axis.z * length,
    };
    let mut lines = ring_segments(base, axis, radius, segments, 1, 0);
    let (u, v) = orthonormal_basis(axis);
    let spokes = segments.clamp(3, 4);
    for i in 0..spokes {
        let t = i as f64 / spokes as f64 * std::f64::consts::TAU;
        let (sin, cos) = (t.sin(), t.cos());
        let rim = Point3D {
            x: base.x + ((u.x * cos) + (v.x * sin)) * radius,
            y: base.y + ((u.y * cos) + (v.y * sin)) * radius,
            z: base.z + ((u.z * cos) + (v.z * sin)) * radius,
        };
        lines.push((rim, tip));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_ring_cone_and_dashed_segment_preserve_geometry() {
        let center = Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let axis = Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        };
        let ring = ring_segments(center, axis, 2.0, 8, 1, 0);
        assert_eq!(ring.len(), 8);
        for (a, b) in &ring {
            assert!((a.y).abs() < 1e-9 && (b.y).abs() < 1e-9);
        }
        let dashed = ring_segments(center, axis, 2.0, 8, 1, 1);
        assert_eq!(dashed.len(), 4);
        let segment = dashed_segment(
            center,
            Point3D {
                x: 2.0,
                y: 0.0,
                z: 0.0,
            },
            3,
            1,
        );
        assert_eq!(segment.len(), 3);
        assert!((segment[2].1.x - 1.5).abs() < 1e-9);
        let cone = cone_segments(center, axis, 3.0, 1.0, 8);
        assert_eq!(cone.len(), 12);
        assert!(cone.iter().any(|(_, b)| (b.y - 3.0).abs() < 1e-9));
    }

    #[test]
    fn ring_points_close_loop_in_plane_perpendicular_to_axis() {
        let center = Point3D {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let ring = ring_points(center, 2.0, Axis::Y, 12);
        assert_eq!(ring.len(), 13);
        assert_eq!(ring[0], ring[12], "首尾闭合");
        for p in &ring {
            assert!((p.y - center.y).abs() < 1e-9, "绕 Y 轴时 y 不变");
            let r = ((p.x - center.x).powi(2) + (p.z - center.z).powi(2)).sqrt();
            assert!((r - 2.0).abs() < 1e-9);
        }
        assert!(ring_points(center, 0.0, Axis::X, 12).is_empty());
        assert_eq!(Axis::Z.index(), 2);
        assert_eq!(Axis::X.vector(), [1.0, 0.0, 0.0]);
    }
}