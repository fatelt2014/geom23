// 代码风格鸿蒙化
#![allow(clippy::needless_range_loop)] // 轴循环 x/y/z 显式展开更贴近 slab 公式

//! 包围盒与射线求交（三维变换的配套件）。BVH 已独立成 [super::bvh]（迁自 V2 l0_geom23_core::bvh）。
//!
//! `BBox3D / Point3D / Ray3D` 来自 `geom23_contracts::base`（一个名词一处定义，
//! `00_doc/00_契约.md` §10-12），这里只放算法。

use geom23_contracts::base::{BBox3D, Point3D, Ray3D, Vector3};

use crate::mat::{cross, dot, Mat4};

/// 空盒（min 为正无穷、max 为负无穷），用于从零累积。
pub fn empty() -> BBox3D {
    BBox3D {
        min: Point3D {
            x: f64::INFINITY,
            y: f64::INFINITY,
            z: f64::INFINITY,
        },
        max: Point3D {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
            z: f64::NEG_INFINITY,
        },
    }
}

/// 是否空盒。
pub fn is_empty(bounds: &BBox3D) -> bool {
    bounds.min.x > bounds.max.x || bounds.min.y > bounds.max.y || bounds.min.z > bounds.max.z
}

/// 由点集构造；空集返回 `None`。
pub fn from_points(points: &[Point3D]) -> Option<BBox3D> {
    let mut bounds = empty();
    let mut any = false;
    for point in points {
        bounds = union_point(&bounds, *point);
        any = true;
    }
    any.then_some(bounds)
}

/// 并入一个点。
pub fn union_point(bounds: &BBox3D, point: Point3D) -> BBox3D {
    BBox3D {
        min: Point3D {
            x: bounds.min.x.min(point.x),
            y: bounds.min.y.min(point.y),
            z: bounds.min.z.min(point.z),
        },
        max: Point3D {
            x: bounds.max.x.max(point.x),
            y: bounds.max.y.max(point.y),
            z: bounds.max.z.max(point.z),
        },
    }
}

/// 合并两个盒。
pub fn union(lhs: &BBox3D, rhs: &BBox3D) -> BBox3D {
    BBox3D {
        min: Point3D {
            x: lhs.min.x.min(rhs.min.x),
            y: lhs.min.y.min(rhs.min.y),
            z: lhs.min.z.min(rhs.min.z),
        },
        max: Point3D {
            x: lhs.max.x.max(rhs.max.x),
            y: lhs.max.y.max(rhs.max.y),
            z: lhs.max.z.max(rhs.max.z),
        },
    }
}

/// 中心。
pub fn center(bounds: &BBox3D) -> Point3D {
    Point3D {
        x: 0.5 * (bounds.min.x + bounds.max.x),
        y: 0.5 * (bounds.min.y + bounds.max.y),
        z: 0.5 * (bounds.min.z + bounds.max.z),
    }
}

/// 尺寸。
pub fn extent(bounds: &BBox3D) -> Vector3 {
    Vector3 {
        x: bounds.max.x - bounds.min.x,
        y: bounds.max.y - bounds.min.y,
        z: bounds.max.z - bounds.min.z,
    }
}

/// 表面积（空盒为 0）。
pub fn surface_area(bounds: &BBox3D) -> f64 {
    if is_empty(bounds) {
        return 0.0;
    }
    let size = extent(bounds);
    2.0 * (size.x * size.y + size.y * size.z + size.z * size.x)
}

/// 是否包含点（含边界）。
pub fn contains(bounds: &BBox3D, point: Point3D) -> bool {
    point.x >= bounds.min.x
        && point.x <= bounds.max.x
        && point.y >= bounds.min.y
        && point.y <= bounds.max.y
        && point.z >= bounds.min.z
        && point.z <= bounds.max.z
}

/// 包围盒 12 条棱（`(起点, 终点)` 对）：按 8 个角沿 X / Y / Z 正向各连一条，每条恰好出现一次。
pub fn edges(bounds: &BBox3D) -> [(Point3D, Point3D); 12] {
    let corner = |bits: usize| -> Point3D {
        Point3D {
            x: if bits & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            y: if bits & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            z: if bits & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        }
    };
    let mut edges = [(bounds.min, bounds.min); 12];
    let mut cursor = 0usize;
    for bits in 0..8usize {
        for axis_bit in [1usize, 2, 4] {
            if bits & axis_bit == 0 {
                edges[cursor] = (corner(bits), corner(bits | axis_bit));
                cursor += 1;
            }
        }
    }
    edges
}

/// 外扩 `margin`。
pub fn expand(bounds: &BBox3D, margin: f64) -> BBox3D {
    BBox3D {
        min: Point3D {
            x: bounds.min.x - margin,
            y: bounds.min.y - margin,
            z: bounds.min.z - margin,
        },
        max: Point3D {
            x: bounds.max.x + margin,
            y: bounds.max.y + margin,
            z: bounds.max.z + margin,
        },
    }
}

/// 两盒是否相交（含相切）。
pub fn intersects(lhs: &BBox3D, rhs: &BBox3D) -> bool {
    lhs.min.x <= rhs.max.x
        && lhs.max.x >= rhs.min.x
        && lhs.min.y <= rhs.max.y
        && lhs.max.y >= rhs.min.y
        && lhs.min.z <= rhs.max.z
        && lhs.max.z >= rhs.min.z
}

/// 用变换矩阵收紧包围盒：把 8 个角都变过去再重新包。
pub fn transformed(bounds: &BBox3D, matrix: &Mat4) -> BBox3D {
    let mut out = empty();
    for corner in 0..8 {
        let point = Point3D {
            x: if corner & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            y: if corner & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            z: if corner & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        };
        out = union_point(&out, matrix.mul_point(point));
    }
    out
}

/// 射线与盒求交（slab 法），返回进入参数 `t ≥ 0`；不相交返回 `None`。
pub fn ray_hit(bounds: &BBox3D, ray: &Ray3D) -> Option<f64> {
    let origin = [ray.origin.x, ray.origin.y, ray.origin.z];
    let dir = [ray.direction.x, ray.direction.y, ray.direction.z];
    let lo = [bounds.min.x, bounds.min.y, bounds.min.z];
    let hi = [bounds.max.x, bounds.max.y, bounds.max.z];
    let mut near = f64::NEG_INFINITY;
    let mut far = f64::INFINITY;
    for axis in 0..3 {
        if dir[axis].abs() < 1e-12 {
            if origin[axis] < lo[axis] || origin[axis] > hi[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[axis];
        let mut t1 = (lo[axis] - origin[axis]) * inv;
        let mut t2 = (hi[axis] - origin[axis]) * inv;
        if t1 > t2 {
            core::mem::swap(&mut t1, &mut t2);
        }
        near = near.max(t1);
        far = far.min(t2);
        if near > far {
            return None;
        }
    }
    if far < 0.0 {
        None
    } else {
        Some(near.max(0.0))
    }
}

/// 射线与三角形求交（Möller–Trumbore，双面），返回 `t`。
pub fn ray_triangle(ray: &Ray3D, a: Point3D, b: Point3D, c: Point3D) -> Option<f64> {
    let edge1 = Vector3 {
        x: b.x - a.x,
        y: b.y - a.y,
        z: b.z - a.z,
    };
    let edge2 = Vector3 {
        x: c.x - a.x,
        y: c.y - a.y,
        z: c.z - a.z,
    };
    let pvec = cross(ray.direction, edge2);
    let det = dot(edge1, pvec);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = Vector3 {
        x: ray.origin.x - a.x,
        y: ray.origin.y - a.y,
        z: ray.origin.z - a.z,
    };
    let u = dot(tvec, pvec) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = cross(tvec, edge1);
    let v = dot(ray.direction, qvec) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(edge2, qvec) * inv_det;
    (t > 1e-9).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    fn p(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    fn unit_box(offset: f64) -> BBox3D {
        BBox3D {
            min: p(offset, 0.0, 0.0),
            max: p(offset + 1.0, 1.0, 1.0),
        }
    }

    #[test]
    fn union_center_extent() {
        let a = unit_box(0.0);
        let b = unit_box(4.0);
        let joined = union(&a, &b);
        assert_eq!(extent(&joined).x, 5.0);
        assert_eq!(center(&joined).x, 2.5);
        assert!(approx_eq(surface_area(&unit_box(0.0)), 6.0));
        assert!(contains(&a, p(0.5, 0.5, 0.5)));
        assert!(!contains(&a, p(1.5, 0.5, 0.5)));
        assert!(is_empty(&empty()));
    }

    #[test]
    fn ray_hits_box_and_triangle() {
        let ray = Ray3D {
            origin: p(0.5, 0.5, -3.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        };
        let t = ray_hit(&unit_box(0.0), &ray).unwrap();
        assert!(approx_eq(t, 3.0), "t = {t}");

        let tri = (p(0.0, 0.0, 0.0), p(2.0, 0.0, 0.0), p(0.0, 2.0, 0.0));
        let hit = ray_triangle(&ray, tri.0, tri.1, tri.2).unwrap();
        assert!(approx_eq(hit, 3.0));
        let miss = Ray3D {
            origin: p(5.0, 5.0, -3.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        };
        assert!(ray_triangle(&miss, tri.0, tri.1, tri.2).is_none());
    }
}
