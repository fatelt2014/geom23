// 代码风格鸿蒙化
// USD 未涉及：三维视口拾取（针孔相机射线求交），只读模型几何，不碰 USD 文件。
//! 是什么：三维**视口拾取**（迁自 V2 `02_engine/3d/input/picking.rs` + `handle/geometry.rs`）——
//!   - [`ViewCamera`]：SDK `geom23_scene3d::pick::ViewCamera` 再导出（从轨道相机 `Orbit` 按视口像素尺寸建针孔相机基）；
//!   - `screen_ray(x, y)`：屏幕像素 → 世界射线（近平面起、方向单位化）；
//!   - `project(p)`：世界点 → 屏幕像素（在相机背后返回 `None`）；
//!   - [`pick_entity`]：对模型里每个实体的世界网格做 Möller–Trumbore 射线求交，返回最近命中
//!     （双面求交，不剔背面）；
//!   - [`entity_bounds`]：实体世界轴对齐包围盒（顶点经 `rotY(rotation_deg) + translation`）。
//!
//! 参数和返回：`ViewCamera::from_orbit(orbit, width, height)`；`screen_ray(x, y) -> ([f64;3], [f64;3])`；
//!   `project([f64;3]) -> Option<[f64;2]>`；`pick_entity(model, &camera, x, y) -> Option<EntityPick>`。
//!
//! 用在：`06_studio` 三维运行时（点选实体）与 [`super::gizmo`]（三轴把手屏幕投影）。

use geom23_contracts::base::{Point3D, Ray3D, Vector3};
use geom23_math::bbox;

use crate::stage::model::Model;

/// 一次实体命中：命中的实体下标、世界命中点、沿射线的距离。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityPick {
    /// 实体在 `model.entities()` 里的下标。
    pub entity: usize,
    /// 世界命中点。
    pub point: [f64; 3],
    /// 射线参数（近平面起算的距离，越小越近）。
    pub distance: f64,
}

pub use geom23_scene3d::pick::ViewCamera;

/// 实体局部点 → 世界点：先绕 +Y 转 `rotation_deg`（右手定则，与渲染器 `rotate_y` 同口径），再加平移。
#[must_use]
pub fn entity_point(entity: &crate::stage::model::Entity, local: [f64; 3]) -> [f64; 3] {
    let rotated = rotate_y(local, entity.rotation_deg());
    [
        rotated[0] + entity.translation().x,
        rotated[1] + entity.translation().y,
        rotated[2] + entity.translation().z,
    ]
}

/// 绕 +Y 轴旋转（度，右手定则：+X → −Z）：公式归 `geom23_math::quat3::rotate_y`，
/// 数组折返走 [`crate::stage::types::rotate_y_array`]（与渲染折取共用）。
#[must_use]
pub fn rotate_y(vector: [f64; 3], degrees: f64) -> [f64; 3] {
    crate::stage::types::rotate_y_array(vector, degrees)
}

/// 实体世界轴对齐包围盒：`(最小角, 最大角)`；实体无顶点或下标越界返回 `None`。
///
/// 顶点经实体变换到世界坐标后，包围盒由 `geom23_math::bbox::from_points` 统一求（全仓一份）。
#[must_use]
pub fn entity_bounds(model: &Model, index: usize) -> Option<([f64; 3], [f64; 3])> {
    let entity = model.entities().get(index)?;
    let world: Vec<Point3D> = entity
        .mesh
        .points
        .iter()
        .map(|&point| {
            let moved = entity_point(entity, point);
            Point3D {
                x: moved[0],
                y: moved[1],
                z: moved[2],
            }
        })
        .collect();
    let bounds = bbox::from_points(&world)?;
    Some((
        [bounds.min.x, bounds.min.y, bounds.min.z],
        [bounds.max.x, bounds.max.y, bounds.max.z],
    ))
}

/// 点选实体：从相机打一条射线穿过屏幕像素 `(x, y)`，求交全部实体网格三角形，返回最近命中。
#[must_use]
pub fn pick_entity(model: &Model, camera: &ViewCamera, x: f64, y: f64) -> Option<EntityPick> {
    let (origin, direction) = camera.screen_ray(x, y);
    let mut best: Option<EntityPick> = None;
    for (index, entity) in model.entities().iter().enumerate() {
        let mesh = &entity.mesh;
        let world: Vec<[f64; 3]> = mesh
            .points
            .iter()
            .map(|&point| entity_point(entity, point))
            .collect();
        let mut cursor = 0usize;
        for &count in &mesh.face_vertex_counts {
            let count = count as usize;
            if count < 3 || cursor + count > mesh.face_vertex_indices.len() {
                cursor += count;
                continue;
            }
            let first = mesh.face_vertex_indices[cursor] as usize;
            for corner in 1..count - 1 {
                let second = mesh.face_vertex_indices[cursor + corner] as usize;
                let third = mesh.face_vertex_indices[cursor + corner + 1] as usize;
                if let (Some(&a), Some(&b), Some(&c)) =
                    (world.get(first), world.get(second), world.get(third))
                {
                    if let Some(distance) = ray_triangle(origin, direction, a, b, c) {
                        if distance > 1e-9 && best.is_none_or(|hit| distance < hit.distance) {
                            best = Some(EntityPick {
                                entity: index,
                                point: [
                                    origin[0] + direction[0] * distance,
                                    origin[1] + direction[1] * distance,
                                    origin[2] + direction[2] * distance,
                                ],
                                distance,
                            });
                        }
                    }
                }
            }
            cursor += count;
        }
    }
    best
}

/// 射线三角形求交（双面）：求交数值核归 `geom23_math::bbox::ray_triangle`，这里只做数组折返。
fn ray_triangle(
    origin: [f64; 3],
    direction: [f64; 3],
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
) -> Option<f64> {
    let ray = Ray3D {
        origin: Point3D {
            x: origin[0],
            y: origin[1],
            z: origin[2],
        },
        direction: to_vector(direction),
    };
    bbox::ray_triangle(
        &ray,
        Point3D {
            x: a[0],
            y: a[1],
            z: a[2],
        },
        Point3D {
            x: b[0],
            y: b[1],
            z: b[2],
        },
        Point3D {
            x: c[0],
            y: c[1],
            z: c[2],
        },
    )
}

fn to_vector(a: [f64; 3]) -> Vector3 {
    Vector3 {
        x: a[0],
        y: a[1],
        z: a[2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::model::Model;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview, Vec3, Vec3Ops};
    use crate::stage::Stage;
    use geom23_scene3d::orbit::Orbit;

    fn one_cube() -> Model {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        cube.material.bind("M");
        let key = stage.light("Key", Light::distant(0.5));
        key.edit.translate(3.0, 4.0, 5.0);
        key.edit.look_at(Vec3::new(0.0, 0.0, 0.0));
        let camera = stage.camera("Cam", Camera::perspective(45.0, 0.1, 100.0));
        camera.edit.translate(0.0, 0.0, 5.0);
        camera.edit.look_at(Vec3::new(0.0, 0.0, 0.0));
        stage.build().expect("模型可建")
    }

    #[test]
    fn screen_center_ray_hits_cube_and_projects_back() {
        let model = one_cube();
        let orbit = Orbit::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            5.0,
            0.0,
            0.0,
            45.0,
        );
        let camera = ViewCamera::from_orbit(&orbit, 800.0, 600.0).expect("相机可建");
        let hit = pick_entity(&model, &camera, 400.0, 300.0).expect("屏幕中心应打到立方体");
        assert_eq!(hit.entity, 0);
        assert!(
            (hit.distance - 4.5).abs() < 0.2,
            "命中距离约 4.5m：{}",
            hit.distance
        );
        let projected = camera.project([0.0, 0.0, 0.5]).expect("在相机前方");
        assert!((projected[0] - 400.0).abs() < 1e-6);
        assert!((projected[1] - 300.0).abs() < 1e-6);
        // 左上角应打空
        assert!(pick_entity(&model, &camera, 5.0, 5.0).is_none());
    }

    #[test]
    fn bounds_and_edits_follow_translation_rotation_scale() {
        let mut model = one_cube();
        let (min, max) = entity_bounds(&model, 0).expect("有包围盒");
        assert!((max[0] - min[0] - 1.0).abs() < 1e-6, "立方体边长 1");
        assert!(model.translate_entity(0, 1.0, 2.0, 3.0));
        let (min, max) = entity_bounds(&model, 0).expect("有包围盒");
        assert!((min[0] + max[0]) * 0.5 - 1.0 < 1e-6);
        assert!(model.scale_entity_axis(0, 0, 2.0));
        let (min, max) = entity_bounds(&model, 0).expect("有包围盒");
        assert!(
            max[0] - min[0] > 1.5,
            "X 轴缩放 2 倍后更宽：{}",
            max[0] - min[0]
        );
        assert!(model.rotate_entity(0, 1, 90.0));
        assert!((model.entities()[0].rotation_deg() - 90.0).abs() < 1e-9);
    }
}
