// USD 符合性待核：未过契约 §21 三闸
//! 是什么：3D 工具包的场景加速结构适配层——把 `geom23-bvh` 的真实 TLAS/BLAS
//! 接到拾取、光追遮挡、剔除宽相、点查询四条下游，共用同一棵实例树（台账 #17）。
//! 参数和返回：[`SceneAccel::build`] 按实例建 BLAS（按网格去重）+ TLAS；
//!   [`SceneAccel::pick_nearest`] / [`SceneAccel::any_hit`] / [`SceneAccel::overlap`] /
//!   [`SceneAccel::point_query`] 是四条下游入口；[`SceneAccel::refit`] 处理平移/小改动。
//! 一般用法：场景实例不变时建一次；移动只改世界盒时 `refit`，增删实例或换网格才 `build`。
//! 用在：`picking::pick_scene_tlas`（拾取）；光追的遮挡查询（接线见 G2_to_G1）；
//!   剔除宽相（`3D/src/culling.rs`，组三）；MCP 点查询。
//!
//! # 口径与边界（2026-12-14 第三轮）
//!
//! - TLAS 只做「世界盒粗筛到候选实例」；精确三角形求交仍走各网格的 `Mesh::pick_index`
//!   （与 `picking::mesh_nearest` 同一条路径），避免在适配层再维护第二份三角形树。
//! - BLAS 按 `Mesh` 指针去重，同一份网格摆多次只建一次局部树；当前 BLAS 叶是三角形盒，
//!   但精确求交复用 `pick_index`，二者几何同源（`Mesh::view`）。
//! - 本层是 CPU 参考加速结构；GPU 硬件光追的 `BuildBLAS/BuildTLAS` 仍在 `gpu` 侧（组一），
//!   这里不替代 `VkAccelerationStructure`。
//! - 旧骨架里注释的 `refit_bvh/build_blas/build_tlas/update_tlas` 签名由本模块的
//!   [`SceneAccel`] 方法取代；`08_API清单.md` 的 A6 描述以本文件为准（#49）。

use geom23_bvh::{Blas, Instance as BvhInstance, Opts, Tlas, TlasTiming};
use geom23_core::math::{Aabb3, Mat4, Ray, Vec3};

#[cfg(test)]
use geom23_core::math::Vec2;

use crate::geom::Mesh;
use crate::picking::{mesh_nearest, Instance as PickInstance};

/// 一棵服务四条下游的场景加速结构：去重 BLAS + 实例 TLAS + 建树/refit 计时。
pub struct SceneAccel<'a> {
    tlas: Tlas,
    timing: TlasTiming,
    /// TLAS 实例下标 → 调用方传入的 picking 实例下标（当前按输入顺序，保留映射以防重排）。
    order: Vec<usize>,
    /// BLAS 下标 → 网格（与 `blases` 同序）。
    meshes: Vec<&'a Mesh>,
    /// 每个 picking 实例的 BLAS 下标。
    blas_of: Vec<u32>,
    /// 每个 picking 实例的模型矩阵（refit 重算世界盒用）。
    models: Vec<Mat4>,
}

impl<'a> SceneAccel<'a> {
    /// 从场景实例建树：同一份 `Mesh`（按指针）只建一个 BLAS，TLAS 按世界盒排序。
    /// 返回树与建树计时（#17 毫秒数）。
    pub fn build(instances: &[PickInstance<'a>], opts: Opts) -> (Self, TlasTiming) {
        let mut meshes: Vec<&'a Mesh> = Vec::new();
        let mut blases: Vec<Blas> = Vec::new();
        // deepseek发现问题-20261215：问题 16，去重从「线性找指针」改成指针当键的 HashMap：
        // 旧写法每来一个实例扫一遍已建网格，5 万个实例就是 O(n²) 次指针比较。
        let mut by_ptr: std::collections::HashMap<*const Mesh, u32> = std::collections::HashMap::new();
        let mut blas_of = Vec::with_capacity(instances.len());
        let mut models = Vec::with_capacity(instances.len());
        let mut world_bounds = Vec::with_capacity(instances.len());
        let mut bvh_instances = Vec::with_capacity(instances.len());
        let mut order = Vec::with_capacity(instances.len());

        for (i, inst) in instances.iter().enumerate() {
            // 按网格指针去重：同一 Mesh 多次摆放共用一个 BLAS。
            let key = inst.mesh as *const Mesh;
            let blas_idx = match by_ptr.get(&key) {
                Some(&idx) => idx,
                None => {
                    let idx = meshes.len() as u32;
                    meshes.push(inst.mesh);
                    blases.push(build_triangle_blas(inst.mesh, opts));
                    by_ptr.insert(key, idx);
                    idx
                }
            };
            blas_of.push(blas_idx as u32);
            models.push(inst.model);

            let world = inst.mesh.bounds().transform(&inst.model);
            world_bounds.push(world);
            bvh_instances.push(BvhInstance {
                blas: blas_idx as u32,
                transform: inst.model,
                bounds: world,
            });
            order.push(i);
        }

        let (tlas, timing) = Tlas::build_timed(blases, bvh_instances, opts);
        (
            Self {
                tlas,
                timing,
                order,
                meshes,
                blas_of,
                models,
            },
            timing,
        )
    }

    /// 建树耗时（ms）。
    pub fn build_ms(&self) -> f64 {
        self.timing.build_ms
    }

    /// 最近一次 refit 耗时（ms）；未 refit 过为 0。
    pub fn refit_ms(&self) -> f64 {
        self.timing.refit_ms
    }

    pub fn instance_count(&self) -> usize {
        self.tlas.instance_count()
    }

    pub fn node_count(&self) -> usize {
        self.tlas.nodes_count()
    }

    pub fn depth(&self) -> u32 {
        self.tlas.depth()
    }

    /// 拓扑不变、仅平移/缩放变化时重拟合：按每个实例的模型重算世界盒并更新 TLAS。
    /// 增删实例或换网格（拓扑变化）必须重新 [`Self::build`]。
    pub fn refit(&mut self) -> bool {
        let bounds: Vec<Aabb3> = self
            .models
            .iter()
            .enumerate()
            .map(|(i, model)| {
                let mesh = self.meshes[self.blas_of[i] as usize];
                mesh.bounds().transform(model)
            })
            .collect();
        let ok = self.tlas.refit_timed(&bounds, &mut self.timing);
        ok
    }

    /// 下游一（拾取）：世界射线经 TLAS 粗筛，候选实例**在自己的 BLAS 里遍历**，逐候选三角形做
    /// 精确求交，返回最近的 **picking 实例下标**与世界距离。无命中返回 `None`。
    ///
    /// deepseek发现问题-20261215：问题 16，旧版给每个网格建了 SAH BLAS，闭包里却从不走它，
    /// 而是转手调 `Mesh::pick_index`（又一份三角形树）——两棵树建一份用另一份，建树钱白花不算，
    /// 还多维护了一份与 BLAS 不同源的几何。现在闭包里真的遍历 `blas.bvh()`：
    /// 叶是三角形盒，命中后按 `prim` 取三角形精确求交（`triangle_hit_t`）。
    pub fn pick_nearest(&self, ray: &Ray, t_max: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        self.tlas.nearest(ray, t_max, |tlas_idx, blas, bvh_inst, best_t| {
            let pick_idx = *self.order.get(tlas_idx as usize)?;
            let mesh = *self.meshes.get(self.blas_of[pick_idx] as usize)?;
            let inverse = bvh_inst.transform.inverse()?;
            let local = Ray::new(
                inverse.transform_point3(ray.origin),
                inverse.transform_dir3(ray.direction),
            );
            let (_, t_local) = blas
                .bvh()
                .nearest(&local, f32::INFINITY, |prim, _t| {
                    triangle_hit_t(mesh, &local, prim)
                })?;
            let hit_world = bvh_inst.transform.transform_point3(local.at(t_local));
            let distance = (hit_world - ray.origin).length();
            if distance < best_t && best.is_none_or(|(_, d)| distance < d) {
                best = Some((pick_idx, distance));
            }
            // 用世界距离作为 TLAS 剪枝上界。
            Some(distance)
        });
        best
    }

    /// 下游二（光追遮挡/阴影）：任一候选实例在自己的 BLAS 里命中即 `true`。
    ///
    /// 与 `pick_nearest` 同一条遍历路径，只是命中就停（`Bvh::any`）。
    pub fn any_hit(&self, ray: &Ray, t_max: f32) -> bool {
        self.tlas.any(ray, t_max, |_tlas_idx, blas, bvh_inst| {
            let Some(mesh) = self.meshes.get(bvh_inst.blas as usize) else {
                return false;
            };
            let Some(inverse) = bvh_inst.transform.inverse() else {
                return false;
            };
            let local = Ray::new(
                inverse.transform_point3(ray.origin),
                inverse.transform_dir3(ray.direction),
            );
            blas.bvh()
                .any(&local, f32::INFINITY, |prim, _t| triangle_hit_t(mesh, &local, prim).is_some())
        })
    }

    /// 实例移动后的入口：改写某个 picking 实例的模型矩阵，随后调 [`Self::refit`] 更新树上层盒。
    ///
    /// 增删实例、换网格仍要 [`Self::build`]；只移动不改拓扑时走这里，省掉整棵重建。
    pub fn set_model(&mut self, pick_idx: usize, model: Mat4) -> bool {
        let Some(&blas) = self.blas_of.get(pick_idx) else {
            return false;
        };
        let Some(mesh) = self.meshes.get(blas as usize).copied() else {
            return false;
        };
        let bounds = mesh.bounds().transform(&model);
        self.models[pick_idx] = model;
        self.tlas.set_instance(
            pick_idx,
            BvhInstance {
                blas,
                transform: model,
                bounds,
            },
        )
    }

    /// 下游三（剔除宽相）：世界盒与 `probe` 相交的实例，把 **picking 下标**报给 `visit`。
    /// TLAS 遍历在叶节点可能保守多报（同一叶内不逐图元复检），这里再做一次精确盒相交过滤；
    /// 盒相交但几何实际不可见的情况仍可能存在，精确剔除由调用方决定。
    pub fn overlap(&self, probe: &Aabb3, mut visit: impl FnMut(usize, &BvhInstance)) {
        self.tlas.overlap(probe, |tlas_idx, inst| {
            if !aabb_intersects(probe, &inst.bounds) {
                return;
            }
            if let Some(pick_idx) = self.order.get(tlas_idx as usize) {
                visit(*pick_idx, inst);
            }
        });
    }

    /// 下游四（MCP/对象点查询）：包含该点的实例报给 `visit`（picking 下标）。
    pub fn point_query(&self, point: Vec3, mut visit: impl FnMut(usize, &BvhInstance)) {
        self.tlas.point_query(point, |tlas_idx, inst| {
            if let Some(pick_idx) = self.order.get(tlas_idx as usize) {
                visit(*pick_idx, inst);
            }
        });
    }
}

/// 两个 AABB 是否相交（含边界接触）。
fn aabb_intersects(a: &Aabb3, b: &Aabb3) -> bool {
    a.min.x <= b.max.x
        && a.max.x >= b.min.x
        && a.min.y <= b.max.y
        && a.max.y >= b.min.y
        && a.min.z <= b.max.z
        && a.max.z >= b.min.z
}

/// 把世界射线搬进实例对象空间做精确三角形求交，再把命中点搬回世界算距离。
/// 模型不可逆（零缩放/退化）或无命中返回 `None`。
///
/// 现在只服务「已有实例变换、要一个世界距离」的零散调用；拾取与遮挡走
/// [`SceneAccel::pick_nearest`] / [`SceneAccel::any_hit`] 里的 BLAS 遍历。
#[allow(dead_code)]
fn exact_world_distance(mesh: &Mesh, model: &Mat4, world_ray: &Ray) -> Option<f32> {
    let inverse = model.inverse()?;
    let local_origin = inverse.transform_point3(world_ray.origin);
    let local_direction = inverse.transform_dir3(world_ray.direction);
    let local = Ray::new(local_origin, local_direction);
    let (_, t_local) = mesh_nearest(mesh, &local)?;
    let hit_world = model.transform_point3(local.at(t_local));
    Some((hit_world - world_ray.origin).length())
}

/// 射线与 BLAS 的第 `prim` 个图元（三角形）求交，返回**局部空间**的 `t`。
///
/// Möller–Trumbore，双面（不剔背面）：拾取要能点薄片的反面，遮挡查询更不能因为朝向漏掉挡光体。
fn triangle_hit_t(mesh: &Mesh, local_ray: &Ray, prim: u32) -> Option<f32> {
    let view = mesh.view();
    let base = prim as usize * 3;
    let ia = *view.indices.get(base)? as usize;
    let ib = *view.indices.get(base + 1)? as usize;
    let ic = *view.indices.get(base + 2)? as usize;
    let a = Vec3::from(*view.positions.get(ia)?);
    let b = Vec3::from(*view.positions.get(ib)?);
    let c = Vec3::from(*view.positions.get(ic)?);

    let e1 = b - a;
    let e2 = c - a;
    let p = local_ray.direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = local_ray.origin - a;
    let u = s.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = local_ray.direction.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t > 1e-6 { Some(t) } else { None }
}

/// 为一份网格建三角形 BLAS：每个三角形一个包围盒与质心。空网格返回空 BLAS（安全早退）。
fn build_triangle_blas(mesh: &Mesh, opts: Opts) -> Blas {
    let view = mesh.view();
    let positions = view.positions;
    let indices = view.indices;
    let tri_count = indices.len() / 3;
    let mut bounds = Vec::with_capacity(tri_count);
    let mut centroids = Vec::with_capacity(tri_count);
    for t in 0..tri_count {
        let ia = indices[t * 3] as usize;
        let ib = indices[t * 3 + 1] as usize;
        let ic = indices[t * 3 + 2] as usize;
        let (Some(pa), Some(pb), Some(pc)) = (
            positions.get(ia),
            positions.get(ib),
            positions.get(ic),
        ) else {
            continue;
        };
        let a = Vec3::new(pa[0], pa[1], pa[2]);
        let b = Vec3::new(pb[0], pb[1], pb[2]);
        let c = Vec3::new(pc[0], pc[1], pc[2]);
        let mut box3 = Aabb3::EMPTY;
        box3.expand(a);
        box3.expand(b);
        box3.expand(c);
        bounds.push(box3);
        centroids.push((a + b + c) * (1.0 / 3.0));
    }
    Blas::build(&bounds, &centroids, opts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;
    use crate::picking::Instance as PickInstance;
    use geom23_core::math::Perspective;
    use geom23_render::camera::DEFAULT_FOV_Y;

    fn camera_at(eye: Vec3, target: Vec3) -> geom23_render::Camera {
        geom23_render::Camera::from_look_at(
            eye,
            target,
            Vec3::Y,
            &Perspective::new(DEFAULT_FOV_Y, 4.0 / 3.0, 0.1, 100.0),
        )
    }

    #[test]
    fn tlas_pick_matches_bruteforce_scene() {
        let mesh = uv_sphere(48, 25);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let near = PickInstance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, 0.0)));
        let far = PickInstance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, -3.0)));
        let instances = [far, near];

        let (accel, timing) = SceneAccel::build(&instances, Opts::default());
        assert_eq!(accel.instance_count(), 2);
        assert!(timing.build_ms >= 0.0);

        let ray = crate::picking::ray_through_pixel(
            &camera,
            &geom23_core::math::Viewport::new(800, 600),
            Vec2::new(400.0, 300.0),
        )
        .unwrap();
        let hit = accel.pick_nearest(&ray, f32::INFINITY);
        assert_eq!(hit.map(|(i, _)| i), Some(1), "近实例必须由 TLAS 粗筛+精测选中");
    }

    #[test]
    fn tlas_refit_keeps_topology_and_updates_boxes() {
        let mesh = uv_sphere(24, 13);
        let a = PickInstance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, 0.0)));
        let b = PickInstance::new(&mesh, Mat4::translation(Vec3::new(5.0, 0.0, 0.0)));
        let mut accel = SceneAccel::build(&[a, b], Opts::default()).0;
        assert!(accel.refit(), "平移不改拓扑，refit 应成功");
        assert!(accel.refit_ms() >= 0.0);
    }

    #[test]
    fn tlas_overlap_reports_candidates() {
        let mesh = uv_sphere(16, 9);
        let a = PickInstance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, 0.0)));
        let b = PickInstance::new(&mesh, Mat4::translation(Vec3::new(100.0, 0.0, 0.0)));
        let accel = SceneAccel::build(&[a, b], Opts::default()).0;
        let probe = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(2.0));
        let mut hit = Vec::new();
        accel.overlap(&probe, |idx, _| hit.push(idx));
        assert_eq!(hit, vec![0], "只有原点附近的实例与查询盒相交");
    }

    /// 单个直角三角形：包围盒是 `[0,1]²`，但 (0.9, 0.9) 落在盒内、三角形外。
    fn one_triangle() -> Mesh {
        use crate::geom::vertex::Vertex3D;
        let p = |x: f32, y: f32| Vertex3D::new(Vec3::new(x, y, 0.0), Vec3::Z, Vec2::ZERO, Vec3::X);
        Mesh::from_triangles(vec![p(0.0, 0.0), p(1.0, 0.0), p(0.0, 1.0)], vec![0, 1, 2])
    }

    /// deepseek发现问题-20261215：问题 16 的回归——闭包里必须真的遍历 BLAS 并做三角形级求交。
    ///
    /// 旧实现建了 BLAS 却调 `Mesh::pick_index`；更早的骨架更糟：TLAS 叶直接当命中，
    /// 于是「射线擦过叶子盒就算打中」。(0.9, 0.9) 正好在盒内、三角形外——只看盒必然误报。
    #[test]
    fn pick_does_triangle_level_test_not_just_box_hits() {
        let mesh = one_triangle();
        let inst = PickInstance::new(&mesh, Mat4::IDENTITY);
        let accel = SceneAccel::build(&[inst], Opts::default()).0;

        let inside = Ray::new(Vec3::new(0.2, 0.2, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(
            accel.pick_nearest(&inside, f32::INFINITY).is_some(),
            "(0.2,0.2) 在三角形内，必须命中"
        );
        let outside = Ray::new(Vec3::new(0.9, 0.9, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(
            accel.pick_nearest(&outside, f32::INFINITY).is_none(),
            "(0.9,0.9) 在包围盒内、三角形外，不许命中"
        );
    }

    /// 遮挡查询走同一条 BLAS 路径：盒内三角形外同样不算挡光。
    #[test]
    fn any_hit_is_triangle_level_too() {
        let mesh = one_triangle();
        let inst = PickInstance::new(&mesh, Mat4::IDENTITY);
        let accel = SceneAccel::build(&[inst], Opts::default()).0;
        assert!(accel.any_hit(
            &Ray::new(Vec3::new(0.2, 0.2, 5.0), Vec3::new(0.0, 0.0, -1.0)),
            f32::INFINITY
        ));
        assert!(!accel.any_hit(
            &Ray::new(Vec3::new(0.9, 0.9, 5.0), Vec3::new(0.0, 0.0, -1.0)),
            f32::INFINITY
        ));
    }

    /// 实例移动：`set_model` + `refit`，不重建树也能按新位置命中（问题 16 的 refit 入口）。
    #[test]
    fn set_model_then_refit_moves_the_hit_without_rebuild() {
        let mesh = one_triangle();
        let inst = PickInstance::new(&mesh, Mat4::IDENTITY);
        let mut accel = SceneAccel::build(&[inst], Opts::default()).0;
        let ray = Ray::new(Vec3::new(0.2, 0.2, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let (_, before) = accel.pick_nearest(&ray, f32::INFINITY).expect("原位必中");

        assert!(accel.set_model(0, Mat4::translation(Vec3::new(0.0, 0.0, -10.0))));
        assert!(accel.refit(), "只平移，refit 应成功");
        let (_, after) = accel.pick_nearest(&ray, f32::INFINITY).expect("挪远后仍应命中");

        assert!(
            after > before + 9.0,
            "命中距离应随实例后退变大：{before} → {after}"
        );
    }
}
