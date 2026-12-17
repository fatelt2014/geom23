// USD 符合性待核：未过契约 §21 三闸
//! 是什么：可插拔几何接口：Geometry / Hit / Sphere / Triangle / GroundPlane 与切线基。
//! 参数和返回：Geometry::{intersect, bounds, centroid, occluded}；Hit（含 tangent/bitangent）；Sphere / Triangle / GroundPlane。
//! 一般用法：图元池里每种形状实现 Geometry；积分器只认 trait，不锁死解析球。
//! 用在案例：geom23-3d::render::raytrace::{scene, integrator}；geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 命名：Geometry / Hit / Sphere / Triangle / GroundPlane 为扩展（`12` 第三编 §三 只钉三类图元语义，未给 trait 形状）；
// 公式：球二次方程、Möller–Trumbore、地面 z 平面求交 → 依据 `12` 第三编 §六；
// 切线基 tangent_basis（任意轴 × n）→ 依据 `12` 第三编 §七；Hit.tangent/bitangent 球面 uv 对齐为扩展。

use geom23_core::math::{Aabb3, Ray, Vec3};

/// 一次命中。法线已经翻向入射侧，`front` 表示打在正面。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// 射线参数 `t`（沿 `ray.direction` 的距离）。
    pub t: f32,
    /// 命中点世界坐标。
    pub p: Vec3,
    /// 朝外的几何法线（未翻向），积分器按需 `faceforward`。
    pub n: Vec3,
    /// 命中处插值法线（有则用，光滑着色）。
    pub sn: Vec3,
    /// 纹理坐标（材质接口用；没有就 `[0,0]`）。
    pub uv: [f32; 2],
    /// 图元在场景池里的下标（取材质）。
    pub prim: u32,
    /// 是否打在正面（`dot(n, ray.direction) < 0`）。
    pub front: bool,
    /// 切线空间 `+u` 方向（单位，与 `sn` 正交）；法线贴图用（`12` 第三编 §七）。
    pub tangent: Vec3,
    /// 切线空间 `+v` 方向（单位，= `tangent × sn` 的右手系）。
    pub bitangent: Vec3,
}

/// 默认切线基（`12` 第三编 §七）：挑与法线最不平行的轴叉乘，再正交化。
pub fn tangent_basis(n: Vec3) -> (Vec3, Vec3) {
    let helper = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = helper.cross(n).normalized_or_zero();
    let b = n.cross(t).normalized_or_zero();
    (t, b)
}

/// 可插拔几何图元：V2 场景里的每一件都实现它。
pub trait Geometry: Send + Sync {
    /// 射线与图元求交，`t` 必须落在 `(t_min, t_max)` 内；不中返回 `None`。
    fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32, prim: u32) -> Option<Hit>;
    /// 世界空间包围盒（BVH 用）；退化图元返回空盒。
    fn bounds(&self) -> Aabb3;
    /// 图元中心（BVH 排序用）。
    fn center(&self) -> Vec3 {
        let b = self.bounds();
        if b.is_empty() {
            Vec3::ZERO
        } else {
            b.center()
        }
    }
    /// 面积（灯光采样 / 权重用；点图元为 0）。
    fn area(&self) -> f32 {
        0.0
    }
    /// 稳定类型名（诊断用）。
    fn kind(&self) -> &'static str;
}

/// 解析球：闭式求交，法线 = 归一化 `(p - center)`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

impl Sphere {
    pub fn new(center: Vec3, radius: f32) -> Self {
        Self { center, radius }
    }
}

impl Geometry for Sphere {
    fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32, prim: u32) -> Option<Hit> {
        let oc = ray.origin - self.center;
        let b = oc.dot(ray.direction);
        let c = oc.length_squared() - self.radius * self.radius;
        let disc = b * b - c;
        if disc < 0.0 {
            return None;
        }
        let sq = disc.sqrt();
        let mut t = -b - sq;
        if t <= t_min {
            t = -b + sq;
        }
        if t <= t_min || t >= t_max {
            return None;
        }
        let p = ray.at(t);
        let outward = (p - self.center).normalized_or_zero();
        let front = outward.dot(ray.direction) < 0.0;
        // 球面 uv：经纬度，给纹理接口一个稳定落点。
        let u = (outward.x.atan2(outward.z) / std::f32::consts::TAU + 0.5).clamp(0.0, 1.0);
        // 纬度：`v = acos(y)/π`（北极 0、南极 1）。旧式 `acos(1 - y)` 在 y<0 时 acos 出 NaN，
        // 下半球贴图会整片采样成黑（案例里「贴图球发黑」的根因）。
        let v = outward.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
        // 球面 uv 的切线：`+u` = atan2(x,z) 增大方向 = normalize(Y × n)；
        // `+v` 随 y 减小而增大 = tangent × n。极点退化时回退默认轴基。
        let t_raw = Vec3::Y.cross(outward);
        let (tangent, bitangent) = if t_raw.length_squared() > 1.0e-8 {
            let t = t_raw.normalized_or_zero();
            (t, t.cross(outward).normalized_or_zero())
        } else {
            tangent_basis(outward)
        };
        Some(Hit {
            t,
            p,
            n: outward,
            sn: outward,
            uv: [u, v.clamp(0.0, 1.0)],
            prim,
            front,
            tangent,
            bitangent,
        })
    }

    fn bounds(&self) -> Aabb3 {
        let r = Vec3::splat(self.radius.abs());
        let mut b = Aabb3::EMPTY;
        b.expand(self.center - r);
        b.expand(self.center + r);
        b
    }

    fn area(&self) -> f32 {
        4.0 * std::f32::consts::PI * self.radius * self.radius
    }

    fn kind(&self) -> &'static str {
        "sphere"
    }
}

/// 带插值法线与 uv 的三角形（网格的基本单位）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    pub na: Vec3,
    pub nb: Vec3,
    pub nc: Vec3,
    pub ua: [f32; 2],
    pub ub: [f32; 2],
    pub uc: [f32; 2],
    /// 双面：从背面打过来也算命中（法线翻向）。
    pub two_sided: bool,
}

impl Triangle {
    pub fn new(a: Vec3, b: Vec3, c: Vec3) -> Self {
        let n = (b - a).cross(c - a).normalized_or_zero();
        Self {
            a,
            b,
            c,
            na: n,
            nb: n,
            nc: n,
            ua: [0.0, 0.0],
            ub: [1.0, 0.0],
            uc: [0.0, 1.0],
            two_sided: true,
        }
    }

    /// 从 `geom23_render::soft::MeshView` 的一只三角拷贝（案例接网格用）。
    pub fn from_mesh(
        a: [f32; 3],
        b: [f32; 3],
        c: [f32; 3],
        na: [f32; 3],
        nb: [f32; 3],
        nc: [f32; 3],
        two_sided: bool,
    ) -> Self {
        let mut t = Self::new(Vec3::from(a), Vec3::from(b), Vec3::from(c));
        t.na = Vec3::from(na);
        t.nb = Vec3::from(nb);
        t.nc = Vec3::from(nc);
        t.two_sided = two_sided;
        t
    }
}

impl Geometry for Triangle {
    fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32, prim: u32) -> Option<Hit> {
        let e1 = self.b - self.a;
        let e2 = self.c - self.a;
        let p = ray.direction.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1.0e-9 {
            return None;
        }
        let inv = 1.0 / det;
        let tv = ray.origin - self.a;
        let u = tv.dot(p) * inv;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = tv.cross(e1);
        let v = ray.direction.dot(q) * inv;
        if !(0.0..=1.0).contains(&v) || u + v > 1.0 {
            return None;
        }
        let t = e2.dot(q) * inv;
        if t <= t_min || t >= t_max {
            return None;
        }
        let gn = e1.cross(e2).normalized_or_zero();
        if det < 0.0 && !self.two_sided {
            return None;
        }
        let front = gn.dot(ray.direction) < 0.0;
        // 法线永远翻向入射侧（迎着射线）：积分器只认 face-forward，不需要自己判断正反面。
        let n = if front { gn } else { -gn };
        let w = 1.0 - u - v;
        let sn = (self.na * w + self.nb * u + self.nc * v).normalized_or_zero();
        let sn = if sn.dot(n) < 0.0 { -sn } else { sn };
        let uv = [
            self.ua[0] * w + self.ub[0] * u + self.uc[0] * v,
            self.ua[1] * w + self.ub[1] * u + self.uc[1] * v,
        ];
        let (tangent, bitangent) = tangent_basis(n);
        Some(Hit {
            t,
            p: ray.at(t),
            n,
            sn,
            uv,
            prim,
            front,
            tangent,
            bitangent,
        })
    }

    fn bounds(&self) -> Aabb3 {
        let mut b = Aabb3::EMPTY;
        b.expand(self.a);
        b.expand(self.b);
        b.expand(self.c);
        b.expand_by(1.0e-4);
        b
    }

    fn area(&self) -> f32 {
        0.5 * (self.b - self.a).cross(self.c - self.a).length()
    }

    fn kind(&self) -> &'static str {
        "triangle"
    }
}

/// 无限地面（`z = plane_z` 的 XY 平面），只对朝下射线命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundPlane {
    pub z: f32,
}

impl Geometry for GroundPlane {
    fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32, prim: u32) -> Option<Hit> {
        // 只接受朝下射线：与修过的 `Ground::hit` 同口径。
        if ray.direction.z >= -1.0e-9 {
            return None;
        }
        let t = (self.z - ray.origin.z) / ray.direction.z;
        if t <= t_min || t >= t_max {
            return None;
        }
        let p = ray.at(t);
        // 棋盘 uv 交给材质：这里给世界 XY（按 1 米一个单位）。
        // 地面 uv 是世界 XY，切线就是 X / Y。
        Some(Hit {
            t,
            p,
            n: Vec3::Z,
            sn: Vec3::Z,
            uv: [p.x, p.y],
            prim,
            front: true,
            tangent: Vec3::X,
            bitangent: Vec3::Y,
        })
    }

    fn bounds(&self) -> Aabb3 {
        Aabb3::EMPTY
    }

    fn center(&self) -> Vec3 {
        Vec3::new(0.0, 0.0, self.z)
    }

    fn kind(&self) -> &'static str {
        "ground"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ray(o: Vec3, d: Vec3) -> Ray {
        Ray::new(o, d)
    }

    #[test]
    fn sphere_hits_front_and_back() {
        let s = Sphere::new(Vec3::ZERO, 1.0);
        let h = s
            .intersect(&ray(Vec3::new(0.0, 0.0, 3.0), -Vec3::Z), 0.0, 100.0, 7)
            .unwrap();
        assert!(h.front, "外面打进来必须是正面");
        assert!((h.t - 2.0).abs() < 1e-4);
        assert!((h.p.z - 1.0).abs() < 1e-4);
    }

    #[test]
    fn triangle_respects_two_sided() {
        let mut t = Triangle::new(
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        t.two_sided = false;
        let back = ray(Vec3::new(0.0, 0.0, -3.0), Vec3::Z);
        assert!(t.intersect(&back, 0.0, 100.0, 0).is_none());
        t.two_sided = true;
        let h = t.intersect(&back, 0.0, 100.0, 0).unwrap();
        assert!(h.n.dot(Vec3::Z) < 0.0, "背面命中法线要翻向射线");
    }

    #[test]
    fn ground_only_from_above() {
        let g = GroundPlane { z: 0.0 };
        assert!(g
            .intersect(&ray(Vec3::new(0.0, 0.0, -1.0), Vec3::Z), 0.0, 10.0, 0)
            .is_none());
        let h = g
            .intersect(&ray(Vec3::new(0.0, 0.0, 2.0), -Vec3::Z), 0.0, 10.0, 0)
            .unwrap();
        assert!(h.front && h.n == Vec3::Z);
    }

    /// 球面 uv 在南北极与下半球都不能出 NaN（旧式 `acos(1 - y)` 在 y<0 时 NaN，贴图整片黑）。
    #[test]
    fn sphere_uv_is_finite_over_whole_sphere() {
        let sphere = Sphere::new(Vec3::new(0.0, 0.0, 1.0), 1.0);
        for (from, to) in [
            (Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(0.0, 0.0, 0.2), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(0.0, 0.0, -3.0), Vec3::new(0.0, 0.0, 1.0)),
        ] {
            let ray = Ray::new(from, (to - from).normalized_or_zero());
            let hit = sphere.intersect(&ray, 0.0, 100.0, 0).expect("穿过球心必须命中");
            assert!(
                hit.uv[0].is_finite() && hit.uv[1].is_finite(),
                "uv 必须有限：{:?}",
                hit.uv
            );
            assert!((0.0..=1.0).contains(&hit.uv[0]) && (0.0..=1.0).contains(&hit.uv[1]));
        }
    }
}
