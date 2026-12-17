// USD 符合性待核：未过契约 §21 三闸
//! 是什么：屏幕射线拾取。
//! 参数和返回：pick(scene, camera, screen) -> Option<PickResult>；PickResult{node, distance, point}。
//! 一般用法：鼠标点击先拾取再判定语义，不要遍历所有节点算距离。
//! 用在案例：3D 案例 的选中
//! 公式：Möller–Trumbore：e1 = v1 − v0，e2 = v2 − v0，pvec = d×e2，det = e1·pvec，t = ((o − v0)·e2)/det；命中取最小 t
//! 符号：o 射线起点；d 单位方向；v0、v1、v2 三角形顶点；e1、e2 边向量；det 行列式（近 0 即视线与三角面平行）；t 命中距离
//! 核心思想：屏幕点先反投影成射线，再「BVH 粗筛 → 三角形精测」两级求交，取最小 t 那个；不做全场景逐三角形遍历
//!
//! ## 为什么从「逐三角形」改成「BVH」
//!
//! 实测（10 万面球网格、本机 release）：逐三角形单实例 **0.71 ms**、30 个实例（早期案例 的球表）
//! **14.97 ms/次点击** —— 一次点击吃掉整帧预算。树建一次（`Mesh::pick_index` 惰性缓存，
//! 顶点一动就作废重建），之后每次点击只付树遍历。

use geom23_core::math::{Mat4, Ray, Vec2, Vec3, Viewport};
use geom23_render::Camera;

use crate::geom::Mesh;

/// 一次命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshHit {
    /// 命中的三角形序号（`mesh.triangle(triangle)` 可直接取回来）。
    pub triangle: u32,
    /// 沿射线的距离（方向已归一化，所以 `t` 就是米）。
    pub distance: f32,
    /// 世界坐标命中点。
    pub point: Vec3,
}

/// 屏幕像素 → 世界射线。像素坐标原点在视口左上角、Y 向下（与 `platform` 事件一致）。
///
/// 视口尺寸为 0、相机矩阵奇异时返回 `None`：调用方据此跳过本帧拾取。
pub fn ray_through_pixel(camera: &Camera, viewport: &Viewport, pixel: Vec2) -> Option<Ray> {
    if !pixel.is_finite() {
        return None;
    }
    // 深度用哪个 z 都不影响方向（`screen_ray` 内部固定取近/远两点），传 0 只为满足签名。
    let ndc = viewport.pixel_to_ndc(pixel, 0.0);
    camera.screen_ray(Vec2::new(ndc.x, ndc.y))
}

/// 单网格拾取：走网格自己的 BVH，返回**最近**的一次命中。
///
/// 双面判定（不做背面剔除）：双面材质、薄片、翻错面的模型也要能选中。
pub fn pick_mesh(mesh: &Mesh, camera: &Camera, viewport: &Viewport, pixel: Vec2) -> Option<MeshHit> {
    if mesh.is_empty() {
        return None;
    }
    let ray = ray_through_pixel(camera, viewport, pixel)?;
    // 整网格盒粗筛：连盒都没进就直接回 None，省掉一次树遍历（悬停拾取会调得很频繁）。
    ray.intersects_aabb(&mesh.bounds())?;
    let (triangle, distance) = mesh_nearest(mesh, &ray)?;
    Some(MeshHit {
        triangle,
        distance,
        point: ray.at(distance),
    })
}

/// 一次「射线 vs 单网格」的最近命中，返回 `(三角形序号, 沿射线的 t)`。
///
/// 射线是**对象空间**的（世界射线经逆模型搬进来）：`t` 只在对象空间有意义，
/// 命中点用 `ray.at(t)` 取，搬回世界后距离要按世界尺度重算（见 `pick_scene`）。
pub(crate) fn mesh_nearest(mesh: &Mesh, ray: &Ray) -> Option<(u32, f32)> {
    let view = mesh.view();
    let hit = mesh
        .pick_index()
        .nearest(ray, view.positions, view.indices, f32::INFINITY)?;
    Some((hit.tri, hit.t))
}

/// 一个待拾取实例：一份网格 + 一个模型矩阵（`Mat4::from_trs(..)` 即可造）。
///
/// 不在本类型上挂 `PartialEq` / `Debug`：`Mesh` 两者都不实现，挂了会把「能不能比、能不能打」
/// 变成 `Mesh` 的义务；需要比较的场景比的是实例下标，不是实例本身。
#[derive(Clone, Copy)]
pub struct Instance<'a> {
    pub mesh: &'a Mesh,
    /// 对象空间 → 世界空间。
    pub model: Mat4,
}

impl<'a> Instance<'a> {
    pub const fn new(mesh: &'a Mesh, model: Mat4) -> Self {
        Self { mesh, model }
    }
}

/// 场景级拾取：同一份网格按不同模型矩阵摆多次时，返回**最近**命中的实例下标。
///
/// 做法：世界射线用 `model` 的逆矩阵搬进对象空间逐三角形求交，再把命中点变换回世界算距离。
/// 距离必须按世界尺度比较——各实例半径/缩放不同，直接比对象空间的 `t`，小球会永远更「近」。
///
/// 模型矩阵不可逆（零缩放/退化）的实例跳过，不 panic；全都没命中返回 `None`。
pub fn pick_scene(
    instances: &[Instance<'_>],
    camera: &Camera,
    viewport: &Viewport,
    pixel: Vec2,
) -> Option<usize> {
    let ray = ray_through_pixel(camera, viewport, pixel)?;
    let mut best: Option<(usize, f32)> = None;
    for (index, instance) in instances.iter().enumerate() {
        if instance.mesh.is_empty() {
            continue;
        }
        // sdk · Mat4::inverse(&self) -> Option<Mat4>｜来源 01_geom23_sdk/core/src/math/mat.rs
        let Some(inverse) = instance.model.inverse() else {
            continue;
        };
        // sdk · Mat4::transform_point3(&self, p: Vec3) -> Vec3｜来源 01_geom23_sdk/core/src/math/mat.rs
        let local_origin = inverse.transform_point3(ray.origin);
        // sdk · Mat4::transform_dir3(&self, d: Vec3) -> Vec3｜来源 01_geom23_sdk/core/src/math/mat.rs
        //   只吃方向、不吃平移：逆模型把射线方向缩到对象空间尺度，长度变化由 `t` 吸收
        let local_direction = inverse.transform_dir3(ray.direction);
        // sdk · Ray::new(origin: Vec3, direction: Vec3) -> Ray｜来源 01_geom23_sdk/core/src/math/ray.rs
        let local = Ray::new(local_origin, local_direction);
        let Some((_, t_local)) = mesh_nearest(instance.mesh, &local) else {
            continue;
        };
        // sdk · Ray::at(&self, t: f32) -> Vec3｜来源 01_geom23_sdk/core/src/math/ray.rs
        let hit_world = instance.model.transform_point3(local.at(t_local));
        let distance = (hit_world - ray.origin).length();
        if best.is_none_or(|(_, bt)| distance < bt) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

/// 走共享 TLAS 的场景拾取（台账 #17）：实例层先由 TLAS 粗筛，候选再由各自的 BLAS 精确求交。
///
/// **一次性**：每次点击都 `build`。生产路径请持 [`PickAccel`]（同一份实例数组只建一次树，
/// 移动实例先 `set_model` 再 `refit`）。保留本函数只为「点一下就走」的脚本方便。
pub fn pick_scene_tlas(
    instances: &[Instance<'_>],
    camera: &Camera,
    viewport: &Viewport,
    pixel: Vec2,
) -> Option<usize> {
    let ray = ray_through_pixel(camera, viewport, pixel)?;
    let (accel, _timing) =
        crate::render::raytrace::accel::SceneAccel::build(instances, geom23_bvh::Opts::default());
    accel.pick_nearest(&ray, f32::INFINITY).map(|(index, _)| index)
}

/// 长期持有的拾取加速器（deepseek发现问题-20261215：问题 16）。
///
/// 为什么要它：`pick_scene_tlas` 每点一次就把整棵 TLAS + 每个网格的 BLAS 重建一遍，
/// 5 万面的场景单次点击是几十毫秒起——「拾取」本该是一次遍历，不是一次建树。
/// 这里按「实例数组指针 + 长度 + 模型矩阵摘要」认场景：同一份场景连点只遍历，不重建。
///
/// 拓扑变了（增删实例、换网格）自动重建；只移动实例用 [`PickAccel::refit`]。
#[derive(Default)]
pub struct PickAccel<'a> {
    accel: Option<crate::render::raytrace::accel::SceneAccel<'a>>,
    key: Option<(usize, usize, u64)>,
}

impl<'a> PickAccel<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    fn key_of(instances: &[Instance<'a>]) -> (usize, usize, u64) {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for inst in instances {
            for col in &inst.model.cols {
                for f in col {
                    h ^= f.to_bits() as u64;
                    h = h.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
        (instances.as_ptr() as usize, instances.len(), h)
    }

    /// 取（必要时建）树。`instances` 换了或模型动了才会重建。
    pub fn accel(&mut self, instances: &[Instance<'a>]) -> &crate::render::raytrace::accel::SceneAccel<'a> {
        let key = Self::key_of(instances);
        if self.key != Some(key) || self.accel.is_none() {
            let (accel, _timing) = crate::render::raytrace::accel::SceneAccel::build(
                instances,
                geom23_bvh::Opts::default(),
            );
            self.accel = Some(accel);
            self.key = Some(key);
        }
        self.accel.as_ref().expect("刚建过")
    }

    /// 拾取：返回实例下标（与 `instances` 同序）。
    pub fn pick(
        &mut self,
        instances: &[Instance<'a>],
        camera: &Camera,
        viewport: &Viewport,
        pixel: Vec2,
    ) -> Option<usize> {
        let ray = ray_through_pixel(camera, viewport, pixel)?;
        self.accel(instances)
            .pick_nearest(&ray, f32::INFINITY)
            .map(|(index, _)| index)
    }

    /// 实例移动后：重算世界盒并 `refit`（不重建 BLAS）。返回 `false` 表示需要 `build`。
    pub fn refit(&mut self) -> bool {
        match self.accel.as_mut() {
            Some(accel) => accel.refit(),
            None => false,
        }
    }

    /// 实例移动后：先改模型矩阵，再 `refit`。
    pub fn set_model(&mut self, index: usize, model: geom23_core::math::Mat4) -> bool {
        let Some(accel) = self.accel.as_mut() else {
            return false;
        };
        accel.set_model(index, model) && accel.refit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;
    use geom23_core::math::Perspective;
    use geom23_render::camera::DEFAULT_FOV_Y;

    fn camera_at(eye: Vec3, target: Vec3) -> Camera {
        Camera::from_look_at(eye, target, Vec3::Y, &Perspective::new(DEFAULT_FOV_Y, 4.0 / 3.0, 0.1, 100.0))
    }

    fn viewport() -> Viewport {
        Viewport::new(800, 600)
    }

    fn quad_at(z: f32) -> Mesh {
        use crate::geom::vertex::Vertex3D;
        let p = |x: f32, y: f32| Vertex3D::new(Vec3::new(x, y, z), Vec3::Z, Vec2::ZERO, Vec3::X);
        let vertices = vec![p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)];
        Mesh::from_triangles(vertices, vec![0, 1, 2, 0, 2, 3])
    }

    #[test]
    fn center_pixel_hits_sphere_front_face() {
        let mesh = uv_sphere(120, 61);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let hit = pick_mesh(&mesh, &camera, &viewport(), Vec2::new(400.0, 300.0)).unwrap();
        // 射线起点在近平面上（znear = 0.1），所以沿射线的距离是 5 − 0.1 − 1 = 3.9。
        assert!((hit.distance - 3.9).abs() < 0.01, "distance={}", hit.distance);
        assert!((hit.point - Vec3::new(0.0, 0.0, 1.0)).length() < 0.01, "point={:?}", hit.point);
    }

    #[test]
    fn corner_pixel_and_behind_camera_miss() {
        let mesh = uv_sphere(120, 61);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        assert!(pick_mesh(&mesh, &camera, &viewport(), Vec2::new(1.0, 1.0)).is_none());

        let behind = camera_at(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -10.0));
        assert!(pick_mesh(&mesh, &behind, &viewport(), Vec2::new(400.0, 300.0)).is_none());
    }

    #[test]
    fn nearest_of_two_quads_wins() {
        use crate::geom::vertex::Vertex3D;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (i, z) in [0.0_f32, -2.0].into_iter().enumerate() {
            let base = (i * 4) as u32;
            let p = |x: f32, y: f32| Vertex3D::new(Vec3::new(x, y, z), Vec3::Z, Vec2::ZERO, Vec3::X);
            vertices.extend([p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)]);
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let mesh = Mesh::from_triangles(vertices, indices);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let hit = pick_mesh(&mesh, &camera, &viewport(), Vec2::new(400.0, 300.0)).unwrap();
        // z = 0 的那一片：距近平面 5 − 0.1 = 4.9；z = −2 的那片更远，不该被选中。
        assert!((hit.distance - 4.9).abs() < 1e-4, "distance={}", hit.distance);
        assert!(hit.triangle < 2);
    }

    #[test]
    fn empty_mesh_and_degenerate_viewport_are_safe() {
        let empty = Mesh::empty();
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        assert!(pick_mesh(&empty, &camera, &viewport(), Vec2::new(400.0, 300.0)).is_none());

        let mesh = quad_at(0.0);
        let zero = Viewport::new(0, 0);
        // 视口为 0 时 NDC 退化成 (0, 0)，射线仍然有限，不 panic。
        let hit = pick_mesh(&mesh, &camera, &zero, Vec2::new(0.0, 0.0));
        assert!(hit.is_none() || hit.unwrap().point.is_finite());
    }

    #[test]
    fn ray_through_pixel_center_points_forward() {
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let ray = ray_through_pixel(&camera, &viewport(), Vec2::new(400.0, 300.0)).unwrap();
        assert!((ray.direction - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4);
    }

    #[test]
    fn pick_scene_returns_nearest_instance_and_skips_singular_models() {
        let mesh = uv_sphere(60, 31);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let far = Instance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, -3.0)));
        let near = Instance::new(&mesh, Mat4::translation(Vec3::new(0.0, 0.0, 0.0)));
        assert_eq!(
            pick_scene(&[far, near], &camera, &viewport(), Vec2::new(400.0, 300.0)),
            Some(1),
            "近的那个实例必须赢"
        );

        // 零缩放模型不可逆：跳过它，不能让一个坏实例废掉整次拾取。
        let singular = Instance::new(&mesh, Mat4::scale(0.0));
        assert_eq!(
            pick_scene(&[singular, near], &camera, &viewport(), Vec2::new(400.0, 300.0)),
            Some(1)
        );
    }

    #[test]
    fn pick_scene_compares_world_distance_not_object_space_t() {
        use geom23_core::math::Quat;
        // 小球在相机前、大球在后：世界距离近的小球必须赢。
        // 若拿对象空间的 t 直接比，缩放 0.2 的小球 t≈18 会被误判成「更远」。
        let mesh = uv_sphere(60, 31);
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        let big = Instance::new(
            &mesh,
            Mat4::from_trs(
                Vec3::new(0.0, 0.0, -1.0),
                Quat::IDENTITY,
                Vec3::new(1.0, 1.0, 1.0),
            ),
        );
        let small = Instance::new(
            &mesh,
            Mat4::from_trs(
                Vec3::new(0.0, 0.0, 1.2),
                Quat::IDENTITY,
                Vec3::new(0.2, 0.2, 0.2),
            ),
        );
        assert_eq!(
            pick_scene(&[big, small], &camera, &viewport(), Vec2::new(400.0, 300.0)),
            Some(1)
        );
    }

    #[test]
    fn non_finite_pixel_is_rejected() {
        let camera = camera_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        assert!(ray_through_pixel(&camera, &viewport(), Vec2::new(f32::NAN, 0.0)).is_none());
    }
}