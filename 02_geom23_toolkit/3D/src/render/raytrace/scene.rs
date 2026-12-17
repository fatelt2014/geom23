// USD 符合性待核：未过契约 §21 三闸
//! 是什么：光追场景：几何 / 材质 / 灯 / 环境四池 + SDK BVH 构树与指纹重拟合（SceneV2 / Primitive）。
//! 参数和返回：Primitive；SceneV2::{new, rebuild_tree, refresh, occluded, material}。
//! 一般用法：每帧先 refresh（可见性 / 包围盒指纹变了才重建或 refit），再把场景交积分器 trace。
//! 用在案例：geom23-3d::render::raytrace::{accum, integrator}；geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 命名：SceneV2 / Primitive 为扩展；BVH 用 SDK geom23_bvh::Bvh；
// 公式：SAH BVH 构建 → 依据 `12` 第三编 §三；可见性 / 包围盒指纹重拟合 → 依据 `12` 第三编 §十九（扩展）。

use std::sync::Arc;

use geom23_bvh::{Bvh as SdkBvh, Build, Opts as BvhOpts};
use geom23_core::math::{Aabb3, Ray};

use crate::render::raytrace::geometry::{Geometry, Hit};
use crate::render::raytrace::light::Environment;

/// 场景里的一个图元：几何 + 材质下标。
pub struct Primitive {
    pub geom: Box<dyn Geometry>,
    pub material: usize,
    /// 是否参与 BVH（false = 隐藏，不进树）。
    pub visible: bool,
}

/// 完整路径追踪用的场景（几何 / 材质 / 灯光 / 环境四池分离）。
pub struct SceneV2 {
    pub prims: Vec<Primitive>,
    pub materials: Vec<Arc<dyn crate::render::raytrace::material::Material>>,
    pub lamps: Vec<Arc<dyn crate::render::raytrace::light::Emitter>>,
    pub env: Environment,
    /// 承接面高度（兜底地面：图元池外单独追，避免无限平面进树溢出）。
    pub ground_z: f32,
    pub ground_material: usize,
    pub has_ground: bool,
    /// BVH 缓存。
    tree: SdkBvh,
    /// BVH 叶子对应的图元下标（树 id → prim index）。
    ids: Vec<u32>,
    /// 上次建树的图元数。
    built_len: usize,
    /// 上次建树的可见性指纹：任一 visible 位变就重建。
    vis_fp: u64,
    /// 上次建树的包围盒指纹：几何漂移超阈值也重建。
    box_fp: u64,
    /// 环境光（Dome/环境闭包）的 `inputs:diffuse` 权重（USD §10；默认 1.0）。
    pub env_diff_w: f32,
    /// 环境光（Dome/环境闭包）的 `inputs:specular` 权重（USD §10；默认 1.0）。
    pub env_spec_w: f32,
}

impl SceneV2 {
    /// 建场景并构树。地面作为一只特殊图元放在池尾（`GroundPlane` 的 bounds 为空，不进树）。
    pub fn new(
        prims: Vec<Primitive>,
        materials: Vec<Arc<dyn crate::render::raytrace::material::Material>>,
        lamps: Vec<Arc<dyn crate::render::raytrace::light::Emitter>>,
        env: Environment,
        ground_z: f32,
        ground_material: usize,
        has_ground: bool,
    ) -> Self {
        let mut s = Self {
            prims,
            materials,
            lamps,
            env,
            ground_z,
            ground_material,
            has_ground,
            tree: SdkBvh::default(),
            ids: Vec::new(),
            built_len: 0,
            vis_fp: u64::MAX,
            box_fp: u64::MAX,
            env_diff_w: 1.0,
            env_spec_w: 1.0,
        };
        s.rebuild_tree();
        s
    }

    /// 可见性指纹：把每个 visible 位折叠进 u64（按位或移位），配合数量一起防错位。
    fn visibility_fingerprint(&self) -> u64 {
        let mut h = 0x9e37_79b9_7f4a_7c15u64;
        for (i, p) in self.prims.iter().enumerate() {
            if p.visible {
                h ^= (i as u64).wrapping_mul(0x9e37_79b9).wrapping_add(1);
                h = h.rotate_left(7);
            }
        }
        h ^ (self.prims.len() as u64).wrapping_mul(0x7f4a_7c15)
    }

    /// 包围盒指纹：用 box 的 min/max 位型折叠，检测几何漂移（refit 前先判）。
    fn bounds_fingerprint(&self) -> u64 {
        let mut h = 0x243f_6a88_85a3_08d3u64;
        for p in self.prims.iter().filter(|p| p.visible) {
            let b = p.geom.bounds();
            for v in [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z] {
                h ^= (v.to_bits() as u64).wrapping_mul(0x9e37_79b9);
                h = h.rotate_left(13);
            }
        }
        h
    }

    /// 构树：只把 bounds 非空的可见图元放进树。
    pub fn rebuild_tree(&mut self) {
        let opts = BvhOpts {
            leaf: 4,
            max_depth: 32,
            ordered: true,
            build: Build::Sah { bins: 16 },
        };
        let mut bounds = Vec::new();
        let mut cents = Vec::new();
        let mut ids = Vec::new();
        for (i, p) in self.prims.iter().enumerate() {
            if !p.visible {
                continue;
            }
            let b = p.geom.bounds();
            if b.is_empty() {
                continue;
            }
            bounds.push(b);
            cents.push(p.geom.center());
            ids.push(i as u32);
        }
        self.tree = SdkBvh::build_with(&bounds, &cents, opts);
        self.ids = ids;
        self.built_len = self.prims.len();
        self.vis_fp = self.visibility_fingerprint();
        self.box_fp = self.bounds_fingerprint();
    }

    /// 每帧调：拓扑或包围盒变了才重建，否则 refit（表格「加速·BVH」P1）。
    pub fn refresh(&mut self) -> bool {
        let vf = self.visibility_fingerprint();
        let bf = self.bounds_fingerprint();
        if vf != self.vis_fp || self.prims.len() != self.built_len {
            self.rebuild_tree();
            return true;
        }
        if bf != self.box_fp {
            // 盒漂移：先 refit；若 SDK 拒绝（尺寸不匹配）就兜底重建。
            let bounds: Vec<Aabb3> = self
                .ids
                .iter()
                .map(|&id| self.prims[id as usize].geom.bounds())
                .collect();
            if !self.tree.refit(&bounds) {
                self.rebuild_tree();
                return true;
            }
            self.box_fp = bf;
        }
        false
    }

    /// 最近命中：BVH 找候选，逐图元求交；地面单独解析求交后取更近的。
    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut best_t = t_max;
        if !self.tree.is_empty() {
            // 一次 nearest：闭包里既更新 best（拿完整 Hit），又返回 t 给 BVH 剪枝。
            self.tree.nearest(ray, best_t, |id, cur| {
                let pi = *self.ids.get(id as usize)?;
                let p = &self.prims[pi as usize];
                if !p.visible {
                    return None;
                }
                let h = p.geom.intersect(ray, t_min, cur, pi)?;
                if h.t < best_t {
                    best_t = h.t;
                    best = Some(h);
                }
                Some(h.t)
            });
        }
        // 地面（不进树）。
        if self.has_ground && self.ground_material < self.materials.len() {
            let g = crate::render::raytrace::geometry::GroundPlane { z: self.ground_z };
            if let Some(h) = g.intersect(ray, t_min, best_t, u32::MAX) {
                best = Some(h);
            }
        }
        best
    }

    /// 遮挡查询（阴影射线）：命中即停，比 `hit` 便宜。
    pub fn occluded(&self, ray: &Ray, t_max: f32) -> bool {
        if !self.tree.is_empty()
            && self.tree.any(ray, t_max, |id, _cur| {
                let Some(&pi) = self.ids.get(id as usize) else {
                    return false;
                };
                let p = &self.prims[pi as usize];
                p.visible && p.geom.intersect(ray, 1.0e-4, t_max, pi).is_some()
            })
        {
            return true;
        }
        if self.has_ground && ray.direction.z < -1.0e-9 {
            let t = (self.ground_z - ray.origin.z) / ray.direction.z;
            if t > 1.0e-4 && t < t_max {
                return true;
            }
        }
        false
    }

    pub fn material(&self, prim: u32) -> &dyn crate::render::raytrace::material::Material {
        let idx = if prim == u32::MAX {
            self.ground_material
        } else {
            self.prims
                .get(prim as usize)
                .map(|p| p.material)
                .unwrap_or(self.ground_material)
        };
        self.materials
            .get(idx)
            .map(|m| m.as_ref())
            .unwrap_or_else(|| self.materials.first().map(|m| m.as_ref()).unwrap())
    }

    /// 场景三角形数（面板读数）。
    pub fn triangle_count(&self) -> usize {
        self.prims.len()
    }

    pub fn is_empty(&self) -> bool {
        self.prims.is_empty() && !self.has_ground
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;
    use crate::render::raytrace::geometry::{Hit, Sphere};
    use crate::render::raytrace::material::{Material, Surface};
    use std::sync::Arc;

    fn mat() -> Arc<dyn Material> {
        Arc::new(Surface::new(geom23_render::pbr::Material::default()))
    }

    fn scene_with(visible: [bool; 2]) -> SceneV2 {
        let prims = vec![
            Primitive {
                geom: Box::new(Sphere::new(Vec3::new(-2.0, 0.0, 0.0), 0.5)),
                material: 0,
                visible: visible[0],
            },
            Primitive {
                geom: Box::new(Sphere::new(Vec3::new(2.0, 0.0, 0.0), 0.5)),
                material: 0,
                visible: visible[1],
            },
        ];
        SceneV2::new(
            prims,
            vec![mat()],
            vec![],
            Environment {
                radiance: Box::new(|_| [0.0; 3]),
                strength: 0.0,
                importance: false,
            },
            0.0,
            0,
            false,
        )
    }

    #[test]
    fn visibility_swap_forces_rebuild() {
        let mut s = scene_with([true, false]);
        assert!(!s.refresh(), "没变不该重建");
        s.prims[0].visible = false;
        s.prims[1].visible = true;
        assert!(s.refresh(), "隐藏/显示互换必须重建（V1 在这里错位）");
        // 互换后打到原第二颗球（x=2）应命中。
        let ray = Ray::new(Vec3::new(2.0, 0.0, 5.0), -Vec3::Z);
        let h = s.hit(&ray, 0.0, 100.0).unwrap();
        assert!((h.p.x - 2.0).abs() < 0.6);
    }

    #[test]
    fn hit_finds_nearest() {
        let s = scene_with([true, true]);
        let ray = Ray::new(Vec3::new(-2.0, 0.0, 5.0), -Vec3::Z);
        let h: Hit = s.hit(&ray, 0.0, 100.0).unwrap();
        assert!(h.t > 0.0);
    }

    #[test]
    fn material_lookup_uses_primitive_material_index() {
        // 图元 → 材质必须走 `Primitive::material`，不是拿图元下标当材质下标。
        let m0 = Arc::new(Surface::new(geom23_render::pbr::Material::new([0.1; 3], 0.0, 0.5)))
            as Arc<dyn Material>;
        let m1 = Arc::new(Surface::new(geom23_render::pbr::Material::new([0.9; 3], 1.0, 0.2)))
            as Arc<dyn Material>;
        let m2 = Arc::new(Surface::new(geom23_render::pbr::Material::new([0.3; 3], 0.0, 0.7)))
            as Arc<dyn Material>;
        let s = SceneV2::new(
            vec![Primitive {
                geom: Box::new(Sphere::new(Vec3::ZERO, 1.0)),
                material: 2,
                visible: true,
            }],
            vec![m0, m1, m2],
            vec![],
            Environment { radiance: Box::new(|_| [0.0; 3]), strength: 0.0, importance: false },
            0.0,
            0,
            false,
        );
        let p = s.material(0).params([0.0, 0.0]);
        assert!((p.diffuse_color[0] - 0.3).abs() < 1.0e-6, "图元 0 应取材质 2，而不是材质 0");
    }
}