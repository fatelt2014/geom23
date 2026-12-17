// USD 符合性待核：未过契约 §21 三闸
//! 是什么：射线与平面及常用相交测试。
//! 参数和返回：Ray { origin, direction }，direction 恒归一化；intersect_plane/intersect_aabb/intersect_triangle -> Option<f32>。
//! 一般用法：屏幕点转射线做拾取，返回的 t 乘方向就是命中点。
//! 用在案例：暂无
//! 公式：p(t) = o + t·d（‖d‖ = 1 时 t 即距离）；平面 (p−p0)·n = 0 推出 t = ((p0−o)·n)/(d·n)；球 ‖o + t·d − c‖² = r²
//! 符号：o 射线起点；d 单位方向；t 射线参数；p0 平面上一点；n 平面法线；c 球心；r 半径
//! 核心思想：AABB 用 slab 法逐轴求参数区间交集，三角形用 Möller–Trumbore 以重心坐标 (u,v) 判内外；命中取最小 t，双面可命中以适配未统一朝向的模型

use super::bounds::Aabb3;
use super::mat::Mat4;
use super::vec::Vec3;

/// 射线：起点 + 单位方向。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    /// 构造时会归一化方向。零方向退回 `-Z`（相机默认朝向）。
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self {
            origin,
            direction: direction.try_normalized().unwrap_or(Vec3::new(0.0, 0.0, -1.0)),
        }
    }

    /// 射线上参数为 `t` 的点。
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.direction * t
    }

    /// 用矩阵变换射线。方向只受线性部分影响，且会重新归一化。
    pub fn transform(&self, m: &Mat4) -> Self {
        Self {
            origin: m.transform_point3(self.origin),
            direction: m
                .transform_dir3(self.direction)
                .try_normalized()
                .unwrap_or(self.direction),
        }
    }

    /// 射线与轴对齐包围盒求交（slab 算法）。返回进入距离；起点在盒内时返回 `0`。
    pub fn intersects_aabb(&self, aabb: &Aabb3) -> Option<f32> {
        if aabb.is_empty() {
            return None;
        }

        let mut t_min = 0.0_f32;
        let mut t_max = f32::INFINITY;

        // 逐轴处理；方向分量为 0 时退化为「起点是否在 slab 内」。
        let axes = [
            (self.origin.x, self.direction.x, aabb.min.x, aabb.max.x),
            (self.origin.y, self.direction.y, aabb.min.y, aabb.max.y),
            (self.origin.z, self.direction.z, aabb.min.z, aabb.max.z),
        ];

        for (o, d, lo, hi) in axes {
            if d.abs() < 1.0e-12 {
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let mut t0 = (lo - o) * inv;
                let mut t1 = (hi - o) * inv;
                if t0 > t1 {
                    core::mem::swap(&mut t0, &mut t1);
                }
                t_min = t_min.max(t0);
                t_max = t_max.min(t1);
                if t_min > t_max {
                    return None;
                }
            }
        }

        Some(t_min)
    }

    /// 射线与球求交。返回最近的正距离。
    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> Option<f32> {
        let oc = self.origin - center;
        let b = oc.dot(self.direction);
        let c = oc.dot(oc) - radius * radius;
        let disc = b * b - c;
        if disc < 0.0 {
            return None;
        }
        let sqrt_d = disc.sqrt();
        let t0 = -b - sqrt_d;
        let t1 = -b + sqrt_d;
        if t0 >= 0.0 {
            Some(t0)
        } else if t1 >= 0.0 {
            Some(t1)
        } else {
            None
        }
    }

    /// 射线与平面求交。平行（含共面）时返回 `None`。
    pub fn intersects_plane(&self, plane: &Plane) -> Option<f32> {
        let denom = plane.normal.dot(self.direction);
        if denom.abs() < 1.0e-8 {
            return None;
        }
        let t = -(plane.normal.dot(self.origin) + plane.d) / denom;
        if t >= 0.0 { Some(t) } else { None }
    }

    /// 射线与三角形求交（Möller–Trumbore）。双面判定，不做背面剔除。
    pub fn intersects_triangle(&self, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
        const EPS: f32 = 1.0e-7;
        let edge1 = b - a;
        let edge2 = c - a;
        let h = self.direction.cross(edge2);
        let det = edge1.dot(h);
        if det.abs() < EPS {
            return None;
        }
        let inv_det = 1.0 / det;
        let s = self.origin - a;
        let u = s.dot(h) * inv_det;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(edge1);
        let v = self.direction.dot(q) * inv_det;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = edge2.dot(q) * inv_det;
        if t >= 0.0 { Some(t) } else { None }
    }
}

/// 平面：`normal·p + d = 0`，`normal` 为单位向量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub normal: Vec3,
    pub d: f32,
}

impl Plane {
    /// 由「过点 + 法线」构造。法线会归一化，`d` 随之缩放。
    pub fn from_point_normal(point: Vec3, normal: Vec3) -> Self {
        match normal.try_normalized() {
            Some(n) => Self {
                normal: n,
                d: -n.dot(point),
            },
            None => Self {
                normal: Vec3::new(0.0, 1.0, 0.0),
                d: 0.0,
            },
        }
    }

    /// 由三点构造，法线方向按右手定则 `(b - a) × (c - a)`。三点共线时退化为默认平面。
    pub fn from_three_points(a: Vec3, b: Vec3, c: Vec3) -> Self {
        Self::from_point_normal(a, (b - a).cross(c - a))
    }

    /// 点到平面的有符号距离：正数在法线一侧。
    pub fn distance_to_point(&self, p: Vec3) -> f32 {
        self.normal.dot(p) + self.d
    }

    /// 把点投影到平面上。
    pub fn project_point(&self, p: Vec3) -> Vec3 {
        p - self.normal * self.distance_to_point(p)
    }

    /// 平面朝向与 `p` 相反（让 `p` 落在正侧）。用于把视锥平面统一朝向内部。
    pub fn oriented_towards(mut self, p: Vec3) -> Self {
        if self.distance_to_point(p) < 0.0 {
            self.normal = -self.normal;
            self.d = -self.d;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_normalizes_direction() {
        let r = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -5.0));
        assert!((r.direction.length() - 1.0).abs() < 1e-6);
        // 零方向不能产生 NaN。
        let r = Ray::new(Vec3::ZERO, Vec3::ZERO);
        assert_eq!(r.direction, Vec3::new(0.0, 0.0, -1.0));
    }

    #[test]
    fn aabb_hit_and_miss() {
        let aabb = Aabb3::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        let hit = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!((hit.intersects_aabb(&aabb).unwrap() - 4.0).abs() < 1e-5);

        let miss = Ray::new(Vec3::new(5.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(miss.intersects_aabb(&aabb).is_none());

        // 起点在盒内：进入距离为 0。
        let inside = Ray::new(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(inside.intersects_aabb(&aabb), Some(0.0));

        // 方向和某一轴平行且落在 slab 外。
        let parallel = Ray::new(Vec3::new(2.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(parallel.intersects_aabb(&aabb).is_none());
    }

    #[test]
    fn sphere_hits_front_surface() {
        let r = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let t = r.intersects_sphere(Vec3::ZERO, 1.0).unwrap();
        assert!((t - 4.0).abs() < 1e-5);
        // 背后的球不算命中。
        assert!(r.intersects_sphere(Vec3::new(0.0, 0.0, 10.0), 1.0).is_none());
    }

    #[test]
    fn plane_distance_and_projection() {
        let p = Plane::from_point_normal(Vec3::new(0.0, 2.0, 0.0), Vec3::Y);
        assert!((p.distance_to_point(Vec3::new(0.0, 5.0, 0.0)) - 3.0).abs() < 1e-6);
        let proj = p.project_point(Vec3::new(4.0, 5.0, 0.0));
        assert_eq!(proj, Vec3::new(4.0, 2.0, 0.0));

        // 三点构造的法线朝向符合右手定则。
        let p = Plane::from_three_points(Vec3::ZERO, Vec3::X, Vec3::Y);
        assert!((p.normal - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn ray_plane_intersection() {
        let plane = Plane::from_point_normal(Vec3::ZERO, Vec3::Y);
        let r = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, -1.0, 0.0));
        assert!((r.intersects_plane(&plane).unwrap() - 3.0).abs() < 1e-5);

        // 平行不交。
        let parallel = Ray::new(Vec3::new(0.0, 3.0, 0.0), Vec3::X);
        assert!(parallel.intersects_plane(&plane).is_none());
    }

    #[test]
    fn triangle_intersection_is_two_sided() {
        let a = Vec3::new(-1.0, -1.0, 0.0);
        let b = Vec3::new(1.0, -1.0, 0.0);
        let c = Vec3::new(0.0, 1.0, 0.0);

        let front = Ray::new(Vec3::new(0.0, 0.0, 2.0), Vec3::new(0.0, 0.0, -1.0));
        assert!((front.intersects_triangle(a, b, c).unwrap() - 2.0).abs() < 1e-5);

        let back = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 1.0));
        assert!(back.intersects_triangle(a, b, c).is_some());

        let outside = Ray::new(Vec3::new(5.0, 5.0, 2.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(outside.intersects_triangle(a, b, c).is_none());
    }
}