//! 渲染数据（`3d场景.md` §10）：按相机整理出「画什么」，不含绘制。
//!
//! `RenderView` 只有相机、可见对象的网格引用 / 世界变换 / 材质与灯光列表；
//! 相机外参取自场景里的第一台可见相机节点（相机局部看向 −Z，`00_doc/00_契约.md` §2.1），
//! 内参（fov / 裁剪范围）来自 [`CameraParams`]。
//!
//! 三步：可见性（自身与祖先都可见）→ 世界包围盒对六平面视锥裁剪 → 按材质名稳定分组。

use geom23_contracts::base::{BBox3D, Color4};
use geom23_contracts::camera::{CameraParams, Projection};
use geom23_contracts::light::{LightIntensity, LightKind};
use geom23_contracts::space::AffineTransform;
use geom23_math::mat::{Mat4, DEG_TO_RAD};
use geom23_math::projection;

use crate::binding::{MaterialRef, MeshRef};
use crate::bounds;
use crate::error::{Result, SceneError};
use crate::node::{NodeId, NodeKind};
use crate::pick::Viewport;
use crate::scene::Scene3d;
use crate::world;

/// 一个待绘制的网格对象。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewItem {
    /// 场景节点。
    pub node: NodeId,
    /// 网格引用（不复制几何，绘制时再用）。
    pub mesh: MeshRef,
    /// 世界变换。
    pub world: AffineTransform,
    /// 材质引用。
    pub material: Option<MaterialRef>,
}

/// 一盏待绘制的灯。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightItem {
    /// 场景节点。
    pub node: NodeId,
    /// 灯光类型。
    pub kind: LightKind,
    /// 强度与曝光。
    pub intensity: LightIntensity,
    /// 颜色（线性、非预乘）。
    pub color: Color4,
    /// 世界变换。
    pub world: AffineTransform,
}

/// 一帧的渲染数据（交给 `render`）。
#[derive(Clone, Debug, PartialEq)]
pub struct RenderView {
    /// 本帧相机。
    pub camera: CameraParams,
    /// 本帧视口。
    pub viewport: Viewport,
    /// 可见网格（已裁剪、按材质分组）。
    pub items: Vec<ViewItem>,
    /// 可见灯光。
    pub lights: Vec<LightItem>,
}

impl RenderView {
    /// 没有可绘制对象。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 网格对象数。
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// 灯光数。
    #[must_use]
    pub fn light_count(&self) -> usize {
        self.lights.len()
    }
}

/// 相机节点的世界变换（场景里第一台可见相机，`3d场景.md` §6）。
pub fn camera_world(scene: &Scene3d) -> Result<Option<AffineTransform>> {
    match scene.first_camera() {
        Some(node) => Ok(Some(world::world_transform(scene, node)?)),
        None => Ok(None),
    }
}

/// 视图矩阵（世界 → 相机）：相机世界变换的逆。
pub fn view_matrix(camera_world: &AffineTransform) -> Result<Mat4> {
    Mat4::from_rows(camera_world.rows())
        .inverse()
        .ok_or(SceneError::InvalidParam(
            "camera world transform is not invertible",
        ))
}

/// 投影矩阵（相机 → NDC `[-1, 1]`）。
///
/// 透视直接用 `horizontal_fov_deg`；正交没有单独的宽度字段，按 `horizontal_fov_deg`
/// 在 `focus_distance` 处的视锥宽度换算（口径写在这里，不在调用点各猜一次）。
pub fn projection_matrix(camera: &CameraParams, viewport: &Viewport) -> Result<Mat4> {
    let (near, far) = camera.clipping_range;
    let matrix = match camera.projection {
        Projection::Perspective => projection::perspective(
            camera.horizontal_fov_deg,
            viewport.aspect_ratio(),
            near,
            far,
        ),
        Projection::Orthographic => {
            let half_angle = camera.horizontal_fov_deg * DEG_TO_RAD * 0.5;
            let width = 2.0 * camera.focus_distance * half_angle.tan();
            let height = width / viewport.aspect_ratio();
            projection::orthographic(width, height, near, far)
        }
    };
    matrix.ok_or(SceneError::InvalidParam(
        "camera parameters cannot build a projection matrix",
    ))
}

/// 整理渲染数据：可见性、世界变换、视锥体裁剪、按材质分组（`3d场景.md` §10）。
pub fn build_view(
    scene: &Scene3d,
    camera: &CameraParams,
    viewport: &Viewport,
) -> Result<RenderView> {
    let world_matrix =
        camera_world(scene)?.ok_or(SceneError::InvalidParam("scene has no visible camera node"))?;
    let planes = frustum_planes(&projection::view_projection(
        &view_matrix(&world_matrix)?,
        &projection_matrix(camera, viewport)?,
    ));

    let mut items = Vec::new();
    let mut lights = Vec::new();
    for (node, data) in scene.iter() {
        if !scene.is_visible_in_hierarchy(node) {
            continue;
        }
        let world = world::world_transform(scene, node)?;
        match &data.kind {
            NodeKind::Mesh(binding) => {
                // 空网格没有盒可裁，照样交给 render（它自己会画不出东西）
                if let Some(bounds) = bounds::world_bounds(scene, node)? {
                    if !aabb_visible(&planes, &bounds) {
                        continue;
                    }
                }
                items.push(ViewItem {
                    node,
                    mesh: binding.mesh.clone(),
                    world,
                    material: binding.material.clone(),
                });
            }
            NodeKind::Light(binding) => lights.push(LightItem {
                node,
                kind: binding.kind,
                intensity: binding.intensity,
                color: binding.color,
                world,
            }),
            NodeKind::Xform(_) | NodeKind::Camera(_) | NodeKind::Group => {}
        }
    }

    // 按材质名分组：稳定排序（同材质内保持场景遍历顺序），无材质排在最前
    items.sort_by_cached_key(|item| {
        (
            item.material
                .as_ref()
                .map(|material| material.name.clone())
                .unwrap_or_default(),
            item.node.index(),
        )
    });

    Ok(RenderView {
        camera: *camera,
        viewport: *viewport,
        items,
        lights,
    })
}

/// 六平面视锥（行向量口径：`p' = p * VP`，列即系数）。
///
/// 平面顺序：左、右、下、上、近、远；每平面满足 `dot(p, plane) >= 0` 即在视锥内。
#[must_use]
pub fn frustum_planes(view_projection: &Mat4) -> [[f64; 4]; 6] {
    let column = |index: usize| {
        [
            view_projection.rows[0][index],
            view_projection.rows[1][index],
            view_projection.rows[2][index],
            view_projection.rows[3][index],
        ]
    };
    let [x, y, z, w] = [column(0), column(1), column(2), column(3)];
    let add = |lhs: [f64; 4], rhs: [f64; 4]| {
        [
            lhs[0] + rhs[0],
            lhs[1] + rhs[1],
            lhs[2] + rhs[2],
            lhs[3] + rhs[3],
        ]
    };
    let sub = |lhs: [f64; 4], rhs: [f64; 4]| {
        [
            lhs[0] - rhs[0],
            lhs[1] - rhs[1],
            lhs[2] - rhs[2],
            lhs[3] - rhs[3],
        ]
    };
    [
        add(w, x),
        sub(w, x),
        add(w, y),
        sub(w, y),
        add(w, z),
        sub(w, z),
    ]
}

/// 轴对齐包围盒是否与视锥相交（`false` = 完全在外，可裁）。
#[must_use]
pub fn aabb_visible(planes: &[[f64; 4]; 6], bounds: &BBox3D) -> bool {
    planes.iter().all(|plane| {
        // 取该平面方向上最远的角点：它都在外，整个盒就在外
        let x = if plane[0] >= 0.0 {
            bounds.max.x
        } else {
            bounds.min.x
        };
        let y = if plane[1] >= 0.0 {
            bounds.max.y
        } else {
            bounds.min.y
        };
        let z = if plane[2] >= 0.0 {
            bounds.max.z
        } else {
            bounds.min.z
        };
        plane[0] * x + plane[1] * y + plane[2] * z + plane[3] >= 0.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::MeshBinding;
    use crate::xform_op::{XformOp, XformOps};
    use geom23_contracts::base::{Point3D, Vector3};
    use geom23_contracts::mesh::Mesh;

    fn camera() -> CameraParams {
        CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 60.0,
            clipping_range: (0.1, 100.0),
            focus_distance: 5.0,
            f_stop: 0.0,
        }
    }

    fn cube(points: Vec<[f64; 3]>) -> NodeKind {
        NodeKind::mesh(MeshBinding::new(Mesh {
            points,
            ..Mesh::new()
        }))
    }

    /// 相机放在 +Z 10 处、朝 −Z 看（默认朝向就是 −Z）
    fn scene_with_camera() -> (Scene3d, NodeId) {
        let mut scene = Scene3d::new();
        let node = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 10.0,
                })])),
            )
            .unwrap();
        scene.add_child(node, NodeKind::Camera(camera())).unwrap();
        (scene, node)
    }

    #[test]
    fn view_helpers_report_what_is_inside() {
        let viewport = Viewport::new(640.0, 480.0).unwrap();
        let empty = RenderView {
            camera: camera(),
            viewport,
            items: Vec::new(),
            lights: Vec::new(),
        };
        assert!(empty.is_empty());
        assert_eq!(empty.item_count(), 0);
        assert_eq!(empty.light_count(), 0);
        assert_eq!(empty.viewport, viewport);
    }

    #[test]
    fn view_matrix_puts_the_camera_at_the_origin() {
        let (scene, _) = scene_with_camera();
        let world = camera_world(&scene).unwrap().unwrap();
        let view = view_matrix(&world).unwrap();
        let eye = view.mul_point(Point3D {
            x: 0.0,
            y: 0.0,
            z: 10.0,
        });
        assert!(eye.x.abs() < 1e-12 && eye.y.abs() < 1e-12 && eye.z.abs() < 1e-12);
        assert!(scene_without_camera_has_no_world());
    }

    fn scene_without_camera_has_no_world() -> bool {
        let scene = Scene3d::new();
        camera_world(&scene).unwrap().is_none()
    }

    #[test]
    fn items_keep_only_what_the_camera_can_see() {
        let (mut scene, _) = scene_with_camera();
        let in_front = scene
            .add_child(scene.root, cube(vec![[-1.0, -1.0, 0.0], [1.0, 1.0, 0.0]]))
            .unwrap();
        let behind = scene
            .add_child(scene.root, cube(vec![[-1.0, -1.0, 20.0], [1.0, 1.0, 20.0]]))
            .unwrap();
        let hidden = scene
            .add_child(scene.root, cube(vec![[-1.0, -1.0, 0.0], [1.0, 1.0, 0.0]]))
            .unwrap();
        scene.set_visible(hidden, false).unwrap();

        let view = build_view(&scene, &camera(), &Viewport::new(1600.0, 900.0).unwrap()).unwrap();
        assert_eq!(view.item_count(), 1);
        assert_eq!(view.items[0].node, in_front);
        assert!(!view.items.iter().any(|item| item.node == behind));
        assert!(!view.items.iter().any(|item| item.node == hidden));
    }

    #[test]
    fn items_are_grouped_by_material_name() {
        let (mut scene, _) = scene_with_camera();
        let plain = scene
            .add_child(scene.root, cube(vec![[0.0; 3], [0.5, 0.5, 0.5]]))
            .unwrap();
        let red = scene
            .add_child(scene.root, cube(vec![[0.0; 3], [0.5, 0.5, 0.5]]))
            .unwrap();
        let blue = scene
            .add_child(scene.root, cube(vec![[0.0; 3], [0.5, 0.5, 0.5]]))
            .unwrap();
        crate::object::set_material(&mut scene, red, Some(MaterialRef::new("Red"))).unwrap();
        crate::object::set_material(&mut scene, blue, Some(MaterialRef::new("Blue"))).unwrap();

        let view = build_view(&scene, &camera(), &Viewport::new(1600.0, 900.0).unwrap()).unwrap();
        let order: Vec<NodeId> = view.items.iter().map(|item| item.node).collect();
        assert_eq!(order, vec![plain, blue, red], "无材质在前，其余按材质名");
    }

    #[test]
    fn lights_are_carried_with_their_world_transform() {
        let (mut scene, _) = scene_with_camera();
        let lamp = scene
            .add_child(
                scene.root,
                NodeKind::Light(crate::binding::LightBinding {
                    kind: LightKind::Distant,
                    ..Default::default()
                }),
            )
            .unwrap();
        let view = build_view(&scene, &camera(), &Viewport::new(800.0, 600.0).unwrap()).unwrap();
        assert_eq!(view.light_count(), 1);
        assert_eq!(view.lights[0].node, lamp);
        assert_eq!(view.lights[0].kind, LightKind::Distant);
    }

    #[test]
    fn build_view_needs_a_camera_node() {
        let scene = Scene3d::new();
        assert!(matches!(
            build_view(&scene, &camera(), &Viewport::new(800.0, 600.0).unwrap()),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn bad_camera_parameters_are_rejected() {
        let (scene, _) = scene_with_camera();
        let broken = CameraParams {
            horizontal_fov_deg: 0.0,
            ..camera()
        };
        assert!(matches!(
            build_view(&scene, &broken, &Viewport::new(800.0, 600.0).unwrap()),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn orthographic_projection_uses_the_declared_fov_width() {
        let camera = CameraParams {
            projection: Projection::Orthographic,
            ..camera()
        };
        let matrix = projection_matrix(&camera, &Viewport::new(400.0, 400.0).unwrap()).unwrap();
        // focus_distance = 5、fov = 60° → 宽 2*5*tan30° ≈ 5.7735，边缘 x = ±宽/2 → NDC ±1
        let half = 5.0 * 30.0_f64.to_radians().tan();
        let edge = matrix.mul_point(Point3D {
            x: half,
            y: 0.0,
            z: -5.0,
        });
        assert!((edge.x - 1.0).abs() < 1e-9, "x = {}", edge.x);
    }
}
