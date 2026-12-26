//! 屏幕拾取（`3d场景.md` §9）：屏幕坐标 → 世界射线 → 包围盒排除 → 三角形精确求交。
//!
//! 相机外参同样取自场景里第一台可见相机节点（[`crate::view::camera_world`]）；
//! 求交全部在世界空间做（顶点先经世界变换），这样非均匀缩放下法线也不会歪。
//! 求交数值核走 `geom23_math::bbox`（`ray_hit` / `ray_triangle`）。
//!
//! 只返回命中结果，不改选择；选择集与高亮属 `editor`（`3d场景.md` §9 §14）。

use geom23_contracts::base::{Point3D, Ray3D, Vector3};
use geom23_contracts::camera::{CameraParams, Projection};
use geom23_contracts::mesh::Mesh;
use geom23_contracts::space::AffineTransform;
use geom23_math::bbox;
use geom23_math::mat::{cross, dot, normalize, Mat4, DEG_TO_RAD};

use crate::error::{Result, SceneError};
use crate::orbit::Orbit;
use crate::node::{NodeId, NodeKind};
use crate::scene::Scene3d;

/// 视口尺寸（像素，左上角为原点，`00_doc/00_契约.md` §2.6）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// 宽，像素。
    pub width: f64,
    /// 高，像素。
    pub height: f64,
}

impl Viewport {
    /// 新建，宽高必须为正。
    pub fn new(width: f64, height: f64) -> Result<Self> {
        if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
            return Err(SceneError::InvalidParam("viewport size must be positive"));
        }
        Ok(Self { width, height })
    }

    /// 宽高比。
    #[must_use]
    pub fn aspect_ratio(self) -> f64 {
        self.width / self.height
    }

    /// 屏幕点是否落在视口内（含边界）。
    #[must_use]
    pub fn contains(self, point: [f64; 2]) -> bool {
        point[0] >= 0.0 && point[1] >= 0.0 && point[0] <= self.width && point[1] <= self.height
    }
}

/// 一条世界空间射线。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    /// 起点。
    pub origin: Point3D,
    /// 方向（应已归一）。
    pub direction: Vector3,
}

impl Ray {
    /// 由起点与方向构造。
    #[must_use]
    pub fn new(origin: Point3D, direction: Vector3) -> Self {
        Self { origin, direction }
    }

    /// 射线上参数 `t` 处的点。
    #[must_use]
    pub fn point_at(&self, t: f64) -> Point3D {
        Point3D {
            x: self.origin.x + self.direction.x * t,
            y: self.origin.y + self.direction.y * t,
            z: self.origin.z + self.direction.z * t,
        }
    }

    /// 换成契约层射线（给 `geom23_math` 的求交用）。
    #[must_use]
    pub fn as_ray3d(&self) -> Ray3D {
        Ray3D {
            origin: self.origin,
            direction: self.direction,
        }
    }
}

/// 由轨道相机与视口像素画幅建的**针孔视口相机**（Y 上、右手系、水平视场角）。
///
/// 与 [`screen_to_ray`] 遵循同一屏幕口径（原点左上、像素坐标）：`screen_ray` 给世界射线，
/// `project` 把世界点投回屏幕（相机背后返回 `None`），`depth` 给沿前向的深度。
/// 交互叠加层（把手 / 灯光图标）与点选共用这一份投影，不再各写一套针孔公式。
#[derive(Clone, Copy, Debug)]
pub struct ViewCamera {
    /// 相机位置。
    pub eye: [f64; 3],
    /// 相机右方向（单位）。
    pub right: [f64; 3],
    /// 相机上方向（单位，屏幕向上）。
    pub up: [f64; 3],
    /// 相机前方向（单位）。
    pub forward: [f64; 3],
    /// 水平半视场角正切。
    pub tan_x: f64,
    /// 垂直半视场角正切。
    pub tan_y: f64,
    /// 视口宽（像素）。
    pub width: f64,
    /// 视口高（像素）。
    pub height: f64,
}

impl ViewCamera {
    /// 由轨道相机与视口像素画幅建针孔相机基（`fov_deg` 为水平视场角）；尺寸 / 视场非法返回 `None`。
    #[must_use]
    pub fn from_orbit(orbit: &Orbit, width: f64, height: f64) -> Option<Self> {
        if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
            return None;
        }
        let eye_point = orbit.position();
        let target = orbit.target;
        let eye = [eye_point.x, eye_point.y, eye_point.z];
        let offset = Vector3 {
            x: target.x - eye[0],
            y: target.y - eye[1],
            z: target.z - eye[2],
        };
        let forward = normalize(offset)?;
        // 右方向 = 归一化(forward × 世界 up=(0,1,0))；forward 与 up 平行（俯仰 ±90°）时取 yaw 推出的水平右向。
        let right = match normalize(cross(forward, Vector3 { x: 0.0, y: 1.0, z: 0.0 })) {
            Some(value) => value,
            None => {
                let yaw = orbit.yaw_deg.to_radians();
                Vector3 {
                    x: yaw.cos(),
                    y: 0.0,
                    z: -yaw.sin(),
                }
            }
        };
        let up = normalize(cross(right, forward))?;
        let tan_x = (orbit.fov_deg.to_radians() * 0.5).tan();
        if !tan_x.is_finite() || tan_x <= 0.0 {
            return None;
        }
        let tan_y = tan_x * height / width;
        Some(Self {
            eye,
            right: [right.x, right.y, right.z],
            up: [up.x, up.y, up.z],
            forward: [forward.x, forward.y, forward.z],
            tan_x,
            tan_y,
            width,
            height,
        })
    }

    /// 屏幕像素 `(x, y)`（原点左上）→ 世界射线 `(起点, 单位方向)`。
    #[must_use]
    pub fn screen_ray(&self, x: f64, y: f64) -> ([f64; 3], [f64; 3]) {
        let ndc_x = 2.0 * x / self.width - 1.0;
        let ndc_y = 1.0 - 2.0 * y / self.height;
        let dir = [
            self.forward[0] + self.right[0] * ndc_x * self.tan_x + self.up[0] * ndc_y * self.tan_y,
            self.forward[1] + self.right[1] * ndc_x * self.tan_x + self.up[1] * ndc_y * self.tan_y,
            self.forward[2] + self.right[2] * ndc_x * self.tan_x + self.up[2] * ndc_y * self.tan_y,
        ];
        let dir = normalize(Vector3 {
            x: dir[0],
            y: dir[1],
            z: dir[2],
        })
        .map_or(self.forward, |v| [v.x, v.y, v.z]);
        (self.eye, dir)
    }

    /// 世界点 → 屏幕像素；在相机背后（深度 ≤ 0）返回 `None`。
    #[must_use]
    pub fn project(&self, point: [f64; 3]) -> Option<[f64; 2]> {
        let d = Vector3 {
            x: point[0] - self.eye[0],
            y: point[1] - self.eye[1],
            z: point[2] - self.eye[2],
        };
        let depth = dot(d, self.vec(self.forward));
        if depth <= 1e-9 {
            return None;
        }
        let cx = dot(d, self.vec(self.right)) / (depth * self.tan_x);
        let cy = dot(d, self.vec(self.up)) / (depth * self.tan_y);
        Some([
            (cx * 0.5 + 0.5) * self.width,
            (0.5 - cy * 0.5) * self.height,
        ])
    }

    /// 一点在相机坐标系里的深度（沿相机前方向的距离，单位米）。
    #[must_use]
    pub fn depth(&self, point: [f64; 3]) -> f64 {
        self.forward[0] * (point[0] - self.eye[0])
            + self.forward[1] * (point[1] - self.eye[1])
            + self.forward[2] * (point[2] - self.eye[2])
    }

    /// 相机深度 `depth`（米，必须为正的有限数）处，一个屏幕像素覆盖的世界长度：
    /// `2·depth·tan_x / width`；非法输入返回 `None`（不猜、不 panic）。
    #[must_use]
    pub fn world_per_pixel(&self, depth: f64) -> Option<f64> {
        if !depth.is_finite() || depth <= 0.0 || self.width <= 0.0 {
            return None;
        }
        let scale = 2.0 * depth * self.tan_x / self.width;
        (scale.is_finite() && scale > 0.0).then_some(scale)
    }

    fn vec(&self, value: [f64; 3]) -> Vector3 {
        Vector3 {
            x: value[0],
            y: value[1],
            z: value[2],
        }
    }
}

/// 一次拾取命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickHit {
    /// 命中的节点。
    pub node: NodeId,
    /// 沿射线的距离。
    pub distance: f64,
    /// 命中点（世界空间）。
    pub point: [f64; 3],
    /// 命中点法线（世界空间，已归一）。
    pub normal: [f64; 3],
}

/// 屏幕坐标 → 世界射线（相机看向 −Z，`00_doc/00_契约.md` §2.1）。
///
/// `camera_world` 是相机节点的世界变换；屏幕点允许落在视口外（透视下仍是合法射线），
/// 视口只用来定比例。
pub fn screen_to_ray(
    camera: &CameraParams,
    camera_world: &AffineTransform,
    viewport: &Viewport,
    point: [f64; 2],
) -> Result<Ray> {
    let fov = camera.horizontal_fov_deg;
    if !(fov > 0.0 && fov < 180.0) {
        return Err(SceneError::InvalidParam(
            "camera horizontal fov must be within (0, 180)",
        ));
    }
    let matrix = Mat4::from_rows(camera_world.rows());
    // 屏幕（左上原点）→ NDC：x 向右，y 向上
    let ndc_x = 2.0 * point[0] / viewport.width - 1.0;
    let ndc_y = 1.0 - 2.0 * point[1] / viewport.height;
    let aspect = viewport.aspect_ratio();
    let half = fov * DEG_TO_RAD * 0.5;

    let (origin, direction) = match camera.projection {
        Projection::Perspective => {
            let tan_horizontal = half.tan();
            let tan_vertical = tan_horizontal / aspect;
            (
                Point3D {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                Vector3 {
                    x: ndc_x * tan_horizontal,
                    y: ndc_y * tan_vertical,
                    z: -1.0,
                },
            )
        }
        Projection::Orthographic => {
            let width = 2.0 * camera.focus_distance * half.tan();
            let height = width / aspect;
            (
                Point3D {
                    x: ndc_x * width * 0.5,
                    y: ndc_y * height * 0.5,
                    z: -camera.clipping_range.0,
                },
                Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
            )
        }
    };

    let world_direction = normalize(matrix.mul_vector(direction)).ok_or(
        SceneError::InvalidParam("camera world transform collapses the ray direction"),
    )?;
    Ok(Ray::new(matrix.mul_point(origin), world_direction))
}

/// 射线 `origin + direction·t` 上离 `point` 最近的点（等价于过 `point`、正对射线的平面交点）。
///
/// `direction` 不必单位化（内部按 `dot(dir, dir)` 归一）；退化方向返回 `origin`。
#[must_use]
pub fn closest_point_on_ray(origin: Point3D, direction: Vector3, point: Point3D) -> Point3D {
    let denom = dot(direction, direction);
    if !denom.is_finite() || denom <= 1e-12 {
        return origin;
    }
    let delta = Vector3 {
        x: point.x - origin.x,
        y: point.y - origin.y,
        z: point.z - origin.z,
    };
    let t = dot(delta, direction) / denom;
    Point3D {
        x: origin.x + direction.x * t,
        y: origin.y + direction.y * t,
        z: origin.z + direction.z * t,
    }
}

/// 拾取：返回最近命中的对象与点（`3d场景.md` §9）。
pub fn pick(
    scene: &Scene3d,
    camera: &CameraParams,
    viewport: &Viewport,
    point: [f64; 2],
) -> Result<Option<PickHit>> {
    let camera_world = crate::view::camera_world(scene)?
        .ok_or(SceneError::InvalidParam("scene has no visible camera node"))?;
    let ray = screen_to_ray(camera, &camera_world, viewport, point)?;
    let ray3d = ray.as_ray3d();

    let mut nearest: Option<PickHit> = None;
    for (node, data) in scene.iter() {
        let NodeKind::Mesh(binding) = &data.kind else {
            continue;
        };
        if !scene.is_visible_in_hierarchy(node) {
            continue;
        }
        if let Some(bounds) = crate::bounds::world_bounds(scene, node)? {
            if bbox::ray_hit(&bounds, &ray3d).is_none() {
                continue;
            }
        }
        let world = Mat4::from_rows(crate::world::world_transform(scene, node)?.rows());
        if let Some(hit) = hit_mesh(node, &binding.mesh.mesh, &world, &ray)? {
            if nearest.is_none_or(|current| hit.distance < current.distance) {
                nearest = Some(hit);
            }
        }
    }
    Ok(nearest)
}

/// 一份网格对一条射线的最近命中（顶点先送到世界空间，再逐三角形求交）。
fn hit_mesh(node: NodeId, mesh: &Mesh, world: &Mat4, ray: &Ray) -> Result<Option<PickHit>> {
    let mut nearest: Option<PickHit> = None;
    let ray3d = ray.as_ray3d();
    for face in 0..mesh.face_count() {
        let Ok(face) = u32::try_from(face) else {
            break;
        };
        let indices = mesh.face(face)?;
        if indices.len() < 3 {
            continue;
        }
        let corner = |index: u32| -> Result<Point3D> {
            let point = mesh.point(index)?;
            Ok(world.mul_point(Point3D {
                x: point[0],
                y: point[1],
                z: point[2],
            }))
        };
        let first = corner(indices[0])?;
        for pair in 1..indices.len() - 1 {
            let second = corner(indices[pair])?;
            let third = corner(indices[pair + 1])?;
            let Some(distance) = bbox::ray_triangle(&ray3d, first, second, third) else {
                continue;
            };
            if nearest.is_some_and(|current| distance >= current.distance) {
                continue;
            }
            let normal = normalize(cross(
                Vector3 {
                    x: second.x - first.x,
                    y: second.y - first.y,
                    z: second.z - first.z,
                },
                Vector3 {
                    x: third.x - first.x,
                    y: third.y - first.y,
                    z: third.z - first.z,
                },
            ));
            let hit = ray.point_at(distance);
            nearest = Some(PickHit {
                node,
                distance,
                point: [hit.x, hit.y, hit.z],
                normal: normal.map_or([0.0, 0.0, 0.0], |n| [n.x, n.y, n.z]),
            });
        }
    }
    Ok(nearest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::MeshBinding;
    use crate::xform_op::{XformOp, XformOps};

    fn camera() -> CameraParams {
        CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 60.0,
            clipping_range: (0.1, 100.0),
            focus_distance: 5.0,
            f_stop: 0.0,
        }
    }

    /// 相机在 +Z 10、朝 −Z；一张 z = 0 的方形网格（x,y ∈ [-1, 1]）
    fn scene_with_quad() -> (Scene3d, NodeId, NodeId) {
        let mut scene = Scene3d::new();
        let camera_node = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 10.0,
                })])),
            )
            .unwrap();
        scene
            .add_child(camera_node, NodeKind::Camera(camera()))
            .unwrap();

        let quad = scene
            .add_child(
                scene.root,
                NodeKind::mesh(MeshBinding::new(Mesh {
                    points: vec![
                        [-1.0, -1.0, 0.0],
                        [1.0, -1.0, 0.0],
                        [1.0, 1.0, 0.0],
                        [-1.0, 1.0, 0.0],
                    ],
                    face_vertex_counts: vec![4],
                    face_vertex_indices: vec![0, 1, 2, 3],
                    ..Mesh::new()
                })),
            )
            .unwrap();
        (scene, camera_node, quad)
    }

    #[test]
    fn viewport_validates_and_reports_aspect() {
        let viewport = Viewport::new(1600.0, 900.0).unwrap();
        assert!((viewport.aspect_ratio() - 16.0 / 9.0).abs() < 1e-12);
        assert!(viewport.contains([0.0, 0.0]));
        assert!(viewport.contains([1600.0, 900.0]));
        assert!(!viewport.contains([-1.0, 10.0]));
        assert!(matches!(
            Viewport::new(0.0, 900.0),
            Err(SceneError::InvalidParam(_))
        ));
        assert!(matches!(
            Viewport::new(f64::INFINITY, 1.0),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn ray_walks_along_its_direction() {
        let ray = Ray::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        );
        assert_eq!(
            ray.point_at(2.0),
            Point3D {
                x: 0.0,
                y: 0.0,
                z: -2.0
            }
        );
    }

    #[test]
    fn screen_center_looks_straight_down_neg_z() {
        let camera_world = Mat4::translation(Vector3 {
            x: 0.0,
            y: 0.0,
            z: 10.0,
        });
        let ray = screen_to_ray(
            &camera(),
            &AffineTransform::from_rows(camera_world.rows),
            &Viewport::new(800.0, 600.0).unwrap(),
            [400.0, 300.0],
        )
        .unwrap();
        assert!(ray.direction.x.abs() < 1e-12);
        assert!(ray.direction.y.abs() < 1e-12);
        assert!((ray.direction.z + 1.0).abs() < 1e-12);
        assert!((ray.origin.z - 10.0).abs() < 1e-12);
    }

    #[test]
    fn screen_edges_spread_by_fov() {
        let camera_world = Mat4::translation(Vector3 {
            x: 0.0,
            y: 0.0,
            z: 10.0,
        });
        // 视口 800×800 → aspect 1；fov 60° → 屏幕右边缘水平张角正好 30°
        let ray = screen_to_ray(
            &camera(),
            &AffineTransform::from_rows(camera_world.rows),
            &Viewport::new(800.0, 800.0).unwrap(),
            [800.0, 400.0],
        )
        .unwrap();
        let slope = ray.direction.x / -ray.direction.z;
        assert!((slope - 30.0_f64.to_radians().tan()).abs() < 1e-9);
    }

    #[test]
    fn pick_hits_the_nearest_quad() {
        let (scene, _, quad) = scene_with_quad();
        let hit = pick(
            &scene,
            &camera(),
            &Viewport::new(800.0, 600.0).unwrap(),
            [400.0, 300.0],
        )
        .unwrap()
        .expect("射线穿过四边形中心");
        assert_eq!(hit.node, quad);
        assert!((hit.distance - 10.0).abs() < 1e-9, "d = {}", hit.distance);
        assert!(hit.point[2].abs() < 1e-9);
        assert!((hit.normal[2].abs() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pick_misses_outside_the_quad_and_ignores_hidden_nodes() {
        let (mut scene, _, quad) = scene_with_quad();
        let outside = pick(
            &scene,
            &camera(),
            &Viewport::new(800.0, 600.0).unwrap(),
            [20.0, 20.0],
        )
        .unwrap();
        assert!(outside.is_none(), "视口左上角看不到 z=0 的方块");

        scene.set_visible(quad, false).unwrap();
        let hidden = pick(
            &scene,
            &camera(),
            &Viewport::new(800.0, 600.0).unwrap(),
            [400.0, 300.0],
        )
        .unwrap();
        assert!(hidden.is_none());
    }

    #[test]
    fn pick_follows_the_object_through_its_world_transform() {
        let (mut scene, _, quad) = scene_with_quad();
        // 把网格往 +X 挪 5，屏幕中心就看不到了
        let holder = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 5.0,
                    y: 0.0,
                    z: 0.0,
                })])),
            )
            .unwrap();
        scene.reparent(quad, holder).unwrap();
        let center = pick(
            &scene,
            &camera(),
            &Viewport::new(800.0, 600.0).unwrap(),
            [400.0, 300.0],
        )
        .unwrap();
        assert!(center.is_none());

        // 射线通过世界变换后的位置才能命中，命中点要落在挪过去的方形里
        let shifted = scene.center_of_quad();
        let hit = pick(
            &scene,
            &camera(),
            &Viewport::new(800.0, 600.0).unwrap(),
            shifted,
        )
        .unwrap()
        .expect("对准挪过去的方块");
        assert!((hit.point[0] - 5.0).abs() < 1.0, "x = {}", hit.point[0]);
    }

    impl Scene3d {
        /// 测试用：把世界 (5,0,0) 投到屏幕像素上（相机在 +Z 10、fov 60、视口 800×600）。
        fn center_of_quad(&self) -> [f64; 2] {
            let world = crate::view::camera_world(self).unwrap().unwrap();
            let view = crate::view::view_matrix(&world).unwrap();
            let to_camera = view.mul_point(Point3D {
                x: 5.0,
                y: 0.0,
                z: 0.0,
            });
            let half = 30.0_f64.to_radians().tan();
            let ndc_x = (to_camera.x / -to_camera.z) / half;
            let ndc_y = (to_camera.y / -to_camera.z) / half;
            [800.0 * (ndc_x + 1.0) * 0.5, 600.0 * (1.0 - ndc_y) * 0.5]
        }
    }
}

#[cfg(test)]
mod view_camera_tests {
    use super::*;

    fn orbit() -> Orbit {
        Orbit::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            5.0,
            0.0,
            0.0,
            45.0,
        )
    }

    #[test]
    fn center_projects_to_viewport_center_and_ray_matches_forward() {
        let camera = ViewCamera::from_orbit(&orbit(), 800.0, 600.0).expect("相机可建");
        let screen = camera.project([0.0, 0.0, 0.0]).expect("中心可投影");
        assert!((screen[0] - 400.0).abs() < 1e-6 && (screen[1] - 300.0).abs() < 1e-6);
        assert!((camera.depth([0.0, 0.0, 0.0]) - 5.0).abs() < 1e-6);
        let (origin, dir) = camera.screen_ray(400.0, 300.0);
        assert!((origin[2] - 5.0).abs() < 1e-6);
        assert!(dir[2] < -0.99, "屏幕中心射线朝 −Z：{dir:?}");
        assert!(
            camera.project([0.0, 0.0, 10.0]).is_none(),
            "相机背后不可投影"
        );
        assert!(ViewCamera::from_orbit(&orbit(), 0.0, 600.0).is_none());
        // 深度 5 m 处每像素世界长度 = 2·5·tan(22.5°)/800；非正 / 非有限深度返回 None。
        let expected = 2.0 * 5.0 * 22.5_f64.to_radians().tan() / 800.0;
        let scale = camera.world_per_pixel(5.0).expect("正深度有像素尺度");
        assert!((scale - expected).abs() < 1e-12, "像素尺度：{scale}");
        assert!(camera.world_per_pixel(0.0).is_none());
        assert!(camera.world_per_pixel(-1.0).is_none());
        assert!(camera.world_per_pixel(f64::NAN).is_none());
    }

    #[test]
    fn closest_point_on_ray_keeps_depth_under_pointer() {
        let origin = Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let dir = Vector3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let hit = closest_point_on_ray(
            origin,
            dir,
            Point3D {
                x: 1.0,
                y: 2.0,
                z: -5.0,
            },
        );
        assert!(hit.x.abs() < 1e-9 && hit.y.abs() < 1e-9 && (hit.z + 5.0).abs() < 1e-9);
    }

    #[test]
    fn top_down_orbit_keeps_a_horizontal_right_vector() {
        let orbit = Orbit::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            5.0,
            30.0,
            90.0,
            60.0,
        );
        let camera = ViewCamera::from_orbit(&orbit, 400.0, 300.0).expect("俯视也可建");
        let right_len = camera.right.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!((right_len - 1.0).abs() < 1e-6);
        assert!(camera.right[1].abs() < 1e-6, "右向保持水平");
    }
}
