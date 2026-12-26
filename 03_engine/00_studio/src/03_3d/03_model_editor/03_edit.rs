// 代码风格鸿蒙化
// USD 未涉及：编辑模式的网格选取与几何编辑，只对舞台 Model 的实体网格调 geom23_mesh，不碰 USD 文件。
//! 是什么：模型编辑器**编辑模式**的网格操作底座——
//!   - 拾取：屏幕最近顶点 [`pick_vertex`]、屏幕最近边 [`pick_edge`]、射线最近面 [`pick_face`]
//!     （实体局部点先经 `rotY(rotation) + translation` 折成世界点，再投影 / 求交）；
//!   - 变换：生产路径走 [`apply_xform_delta_to_selection`]（Blender 口径绝对增量 + 顶点快照，
//!     物体模式与编辑模式共用 `blender_gizmo`）；`translate_selection` / `rotate_selection` /
//!     `scale_selection` 为按单轴增量的底层函数，仅保留给单测验证 `geom23_mesh::transform` 口径；
//!   - 一键操作 [`run_operator`]：挤出 / 内插 / 倒角 / 细分 / 删除，全部转调 `geom23_mesh` 的建模工具，
//!     产物只记编号日志，失败保持网格原样（工具本身保证）。

use geom23_contracts::base::{Point2D, Point3D, Ray3D, Vector3};
use geom23_math::bbox;
use geom23_math::quat3;
use geom23_mesh::bevel::{Bevel, BevelParams, BevelTarget, BevelWidthMode};
use geom23_mesh::delete::{Delete, DeleteParams};
use geom23_mesh::extrude::{Extrude, ExtrudeParams};
use geom23_mesh::inset::{Inset, InsetParams};
use geom23_mesh::merge::{Merge, MergeParams};
use geom23_mesh::mesh::{Interpolation, Mesh, Normals};
use geom23_mesh::select::{SelectMode, SelectOp, Selection};
use geom23_mesh::subdiv::{subdivide, SubdivisionScheme};
use geom23_mesh::tool::{MeshTool, ToolResult};
use geom23_mesh::topology::HalfedgeMesh;
use geom23_mesh::transform;
#[cfg(test)]
use geom23_mesh::transform_op::{TransformOp, TransformSpace};
#[cfg(test)]
use geom23_mesh::validate;
use geom23_scene2d::simplify::distance_to_segment;

use crate::stage::vec::{add, dot, mul, sub};

use crate::interaction3d::blender_gizmo::{GizmoFrame, XformDelta};
use crate::interaction3d::pick::{self, ViewCamera};
use crate::stage::model::Entity;

use super::state::{EditOperator, ElementMode};

/// 点选顶点的屏幕容差（逻辑 pt）。
pub(crate) const VERTEX_PICK_PX: f64 = 10.0;
/// 点选边的屏幕容差（逻辑 pt）。
pub(crate) const EDGE_PICK_PX: f64 = 8.0;
/// 挤出默认距离（米）。
const EXTRUDE_DISTANCE: f64 = 0.3;
/// 内插默认收缩宽度（米）。
const INSET_THICKNESS: f64 = 0.15;
/// 倒角默认宽度（米）。
const BEVEL_WIDTH: f64 = 0.15;

/// 点选最近的顶点：投影到屏幕，取 `VERTEX_PICK_PX` 内最近的一颗。
#[must_use]
pub(crate) fn pick_vertex(camera: &ViewCamera, entity: &Entity, pointer: [f64; 2]) -> Option<u32> {
    let mut best: Option<(u32, f64)> = None;
    for (index, &local) in entity.mesh.points.iter().enumerate() {
        let Some(screen) = camera.project(pick::entity_point(entity, local)) else {
            continue;
        };
        let dx = screen[0] - pointer[0];
        let dy = screen[1] - pointer[1];
        let distance = (dx * dx + dy * dy).sqrt();
        if distance <= VERTEX_PICK_PX && best.is_none_or(|(_, best_d)| distance < best_d) {
            best = Some((index as u32, distance));
        }
    }
    best.map(|(index, _)| index)
}

/// 点选最近的边：边号取半边结构 `HalfedgeMesh::edge_vertices`，屏幕距离取 SDK `distance_to_segment`。
#[must_use]
pub(crate) fn pick_edge(
    hmesh: &HalfedgeMesh,
    camera: &ViewCamera,
    entity: &Entity,
    pointer: [f64; 2],
) -> Option<u32> {
    let p = Point2D {
        x: pointer[0],
        y: pointer[1],
    };
    let mut best: Option<(u32, f64)> = None;
    for edge in 0..hmesh.edge_count() as u32 {
        let Some((from, to)) = hmesh.edge_vertices(edge) else {
            continue;
        };
        let (Some(&a), Some(&b)) = (
            entity.mesh.points.get(from as usize),
            entity.mesh.points.get(to as usize),
        ) else {
            continue;
        };
        let (Some(sa), Some(sb)) = (
            camera.project(pick::entity_point(entity, a)),
            camera.project(pick::entity_point(entity, b)),
        ) else {
            continue;
        };
        let distance = distance_to_segment(
            p,
            Point2D { x: sa[0], y: sa[1] },
            Point2D { x: sb[0], y: sb[1] },
        );
        if distance <= EDGE_PICK_PX && best.is_none_or(|(_, best_d)| distance < best_d) {
            best = Some((edge, distance));
        }
    }
    best.map(|(edge, _)| edge)
}

/// 点选最近的面：屏幕射线（双面）逐面三角求交，取最近命中（与实体点选同口径）。
#[must_use]
pub(crate) fn pick_face(camera: &ViewCamera, entity: &Entity, pointer: [f64; 2]) -> Option<u32> {
    let (origin, direction) = camera.screen_ray(pointer[0], pointer[1]);
    let ray = Ray3D {
        origin: Point3D {
            x: origin[0],
            y: origin[1],
            z: origin[2],
        },
        direction: Vector3 {
            x: direction[0],
            y: direction[1],
            z: direction[2],
        },
    };
    let mesh = &entity.mesh;
    let mut best: Option<(u32, f64)> = None;
    let mut cursor = 0usize;
    for (face, &count) in mesh.face_vertex_counts.iter().enumerate() {
        let count = count as usize;
        if count < 3 || cursor + count > mesh.face_vertex_indices.len() {
            cursor += count;
            continue;
        }
        let first = mesh.face_vertex_indices[cursor] as usize;
        for corner in 1..count - 1 {
            let second = mesh.face_vertex_indices[cursor + corner] as usize;
            let third = mesh.face_vertex_indices[cursor + corner + 1] as usize;
            let corners = [first, second, third].map(|index| {
                mesh.points
                    .get(index)
                    .map(|&local| pick::entity_point(entity, local))
            });
            if let [Some(a), Some(b), Some(c)] = corners {
                let to_point = |p: [f64; 3]| Point3D {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                };
                if let Some(distance) =
                    bbox::ray_triangle(&ray, to_point(a), to_point(b), to_point(c))
                {
                    if distance > 1e-9 && best.is_none_or(|(_, best_d)| distance < best_d) {
                        best = Some((face as u32, distance));
                    }
                }
            }
        }
        cursor += count;
    }
    best.map(|(face, _)| face)
}

/// 选中元素的世界中心（把手原点）：局部选择中心经实体变换到世界。
#[must_use]
pub(crate) fn selection_center_world(
    mesh: &Mesh,
    selection: &Selection,
    entity: &Entity,
) -> Option<[f64; 3]> {
    let center = transform::selection_center(mesh, selection).ok()?;
    Some(pick::entity_point(entity, center))
}

/// 进入编辑模式前把重合顶点焊成一个（硬边立方体 24 点 → 8 点，点 / 线 / 面才是连通的流形）：
/// 转调 `geom23_mesh::merge::Merge`（距离 ≤ 1e-6 m 合并）；本来就连通时不动网格返回 `None`；
/// 焊完面数变了（可能删掉重叠面）视为失败并还原原网格。返回 `Some((焊前点数, 焊后点数))`。
pub(crate) fn weld_for_edit(mesh: &mut Mesh) -> Option<(usize, usize)> {
    let before_vertices = mesh.vertex_count();
    let before_faces = mesh.face_count();
    let before_revision = mesh.revision;
    let snapshot = mesh.clone();
    let Ok(result) = Merge.apply(
        mesh,
        &Selection::new(),
        &MergeParams {
            threshold: 1e-6,
            selected_only: false,
        },
    ) else {
        *mesh = snapshot;
        return None;
    };
    if result.is_empty()
        || mesh.face_count() != before_faces
        || mesh.vertex_count() >= before_vertices
    {
        *mesh = snapshot;
        return None;
    }
    after_edit(mesh, before_revision);
    Some((before_vertices, mesh.vertex_count()))
}

/// 编辑后收尾：修订号必须前进一（缓存失效），并写 **uniform 面法线**（平面着色，Blender 编辑模式同口径）：
/// 焊点后的流形顶点是共享的，清空法线会让渲染层按面积加权平滑法线把立方体拉成跨面渐变；
/// 写非 `Vertex` 口径的面法线，着色端（`geom23_mesh::normal::shading_normals`）就按几何面法线画。
pub(crate) fn after_edit(mesh: &mut Mesh, before_revision: u64) {
    if mesh.revision <= before_revision {
        mesh.touch();
    }
    match geom23_mesh::normal::face_normals(mesh) {
        Ok(values) => {
            mesh.normals = Some(Normals {
                name: "primvars:normals".to_string(),
                values,
                interpolation: Interpolation::Uniform,
            });
        }
        Err(_) => mesh.normals = None,
    }
}

/// 沿世界轴平移选中元素 `world_distance` 米（世界位移按实体 `rotation_deg` 逆转到局部）。
/// 仅测试使用：生产路径走 [`apply_xform_delta_to_selection`]。
#[cfg(test)]
pub(crate) fn translate_selection(
    mesh: &mut Mesh,
    selection: &Selection,
    world_axis: [f64; 3],
    world_distance: f64,
    rotation_deg: f64,
) -> bool {
    let world = [
        world_axis[0] * world_distance,
        world_axis[1] * world_distance,
        world_axis[2] * world_distance,
    ];
    let local = pick::rotate_y(world, -rotation_deg);
    let before = mesh.revision;
    if transform::transform(
        mesh,
        selection,
        TransformSpace::Local,
        &TransformOp::Translate(local),
    )
    .is_err()
    {
        return false;
    }
    after_edit(mesh, before);
    true
}

/// 绕世界轴旋转选中元素 `angle_deg` 度（轴按实体 `rotation_deg` 逆转到局部）。
/// 仅测试使用：生产路径走 [`apply_xform_delta_to_selection`]。
#[cfg(test)]
pub(crate) fn rotate_selection(
    mesh: &mut Mesh,
    selection: &Selection,
    world_axis: [f64; 3],
    rotation_deg: f64,
    angle_deg: f64,
) -> bool {
    let Ok(pivot) = transform::selection_center(mesh, selection) else {
        return false;
    };
    let local_axis = pick::rotate_y(world_axis, -rotation_deg);
    let op = TransformOp::Rotate {
        pivot,
        axis: local_axis,
        angle_deg,
    };
    let before = mesh.revision;
    if transform::transform(mesh, selection, TransformSpace::Local, &op).is_err() {
        return false;
    }
    after_edit(mesh, before);
    true
}

/// 沿世界轴缩放选中元素 `factor` 倍（绕选择中心、按局部轴；`TransformOp::Scale` 只吃对角倍率，
/// 实体被绕 Y 转过时世界轴不是局部坐标轴，这里直接按「沿单位轴缩放」公式改受影响顶点）。
/// 仅测试使用：生产路径走 [`apply_xform_delta_to_selection`]。
#[cfg(test)]
pub(crate) fn scale_selection(
    mesh: &mut Mesh,
    selection: &Selection,
    world_axis: [f64; 3],
    rotation_deg: f64,
    factor: f64,
) -> bool {
    if !factor.is_finite() || factor <= 0.0 {
        return false;
    }
    let local_axis = pick::rotate_y(world_axis, -rotation_deg);
    let Ok(vertices) = transform::affected_vertices(mesh, selection) else {
        return false;
    };
    if vertices.is_empty() {
        return false;
    }
    let Ok(pivot) = transform::selection_center(mesh, selection) else {
        return false;
    };
    let before = mesh.revision;
    let snapshot = mesh.points.clone();
    for vertex in &vertices {
        let Some(point) = mesh.points.get_mut(*vertex as usize) else {
            mesh.points = snapshot;
            return false;
        };
        let offset = [
            point[0] - pivot[0],
            point[1] - pivot[1],
            point[2] - pivot[2],
        ];
        let along =
            (offset[0] * local_axis[0] + offset[1] * local_axis[1] + offset[2] * local_axis[2])
                * (factor - 1.0);
        *point = [
            pivot[0] + offset[0] + local_axis[0] * along,
            pivot[1] + offset[1] + local_axis[1] * along,
            pivot[2] + offset[2] + local_axis[2] * along,
        ];
    }
    if validate::validate(mesh).is_err() {
        mesh.points = snapshot;
        return false;
    }
    mesh.touch();
    after_edit(mesh, before);
    true
}

/// 按 Blender 口径的绝对增量变换选中顶点（基于拖动开始时的顶点快照，逐帧无漂移）。
///
/// 先把快照里的局部点折到世界，依次施加平移 / 绕世界轴旋转 / 沿标架轴缩放，再逆回局部；
/// 未选中的顶点保持快照原值。
#[must_use]
pub(crate) fn apply_xform_delta_to_selection(
    mesh: &Mesh,
    snapshot: &[[f64; 3]],
    selection: &Selection,
    entity: &Entity,
    frame: &GizmoFrame,
    delta: &XformDelta,
) -> Option<Vec<[f64; 3]>> {
    let vertices = transform::affected_vertices(mesh, selection).ok()?;
    let angle = entity.rotation_deg();
    let translation = [
        entity.translation().x,
        entity.translation().y,
        entity.translation().z,
    ];
    let pivot = frame.origin;
    let mut points = snapshot.to_vec();
    for vertex in vertices {
        let &local = snapshot.get(vertex as usize)?;
        let mut world = add(pick::rotate_y(local, angle), translation);
        world = add(world, delta.translate);
        if let Some((axis, degrees)) = delta.rotate_axis {
            let offset = sub(world, pivot);
            let rotated = quat3::rotate_axis(
                Vector3 {
                    x: offset[0],
                    y: offset[1],
                    z: offset[2],
                },
                Vector3 {
                    x: axis[0],
                    y: axis[1],
                    z: axis[2],
                },
                degrees,
            );
            world = add(pivot, [rotated.x, rotated.y, rotated.z]);
        }
        for axis in 0..3 {
            let factor = delta.scale[axis] - 1.0;
            if factor.abs() > 1e-9 {
                let along = dot(sub(world, pivot), frame.axes[axis]) * factor;
                world = add(world, mul(frame.axes[axis], along));
            }
        }
        points[vertex as usize] = pick::rotate_y(sub(world, translation), -angle);
    }
    Some(points)
}

/// 工具产物 → 新选择集：清空后把新建的面（没有就新建的点）选进对应集合。
fn select_created(selection: &mut Selection, result: &ToolResult) {
    selection.clear();
    if !result.created_faces.is_empty() {
        selection.apply(SelectMode::Face, SelectOp::Set, &result.created_faces);
    } else if !result.created_vertices.is_empty() {
        selection.apply(SelectMode::Vertex, SelectOp::Set, &result.created_vertices);
    }
}

/// 在当前选择上执行一键操作；成功返回中文结果说明并已更新网格 / 选择集，失败返回中文原因且网格不变。
pub(crate) fn run_operator(
    operator: EditOperator,
    element: ElementMode,
    mesh: &mut Mesh,
    selection: &mut Selection,
) -> Result<String, String> {
    match operator {
        EditOperator::Extrude => {
            if selection.faces.is_empty() && selection.edges.is_empty() {
                return Err("挤出：先在「面」模式选中要挤出的面（或「线」模式选边界边）".to_owned());
            }
            let before = mesh.revision;
            let result = Extrude
                .apply(
                    mesh,
                    selection,
                    &ExtrudeParams {
                        distance: EXTRUDE_DISTANCE,
                        along_normal: true,
                        direction: [0.0, 1.0, 0.0],
                    },
                )
                .map_err(|error| format!("挤出失败：{error}"))?;
            if result.is_empty() {
                return Err("挤出：当前选择没有可挤出的面".to_owned());
            }
            select_created(selection, &result);
            after_edit(mesh, before);
            Ok(format!(
                "挤出完成：新建 {} 面 / {} 点，共 {} 面",
                result.created_faces.len(),
                result.created_vertices.len(),
                mesh.face_count()
            ))
        }
        EditOperator::Inset => {
            if selection.faces.is_empty() {
                return Err("内插：先切到「面」模式选中面".to_owned());
            }
            let before = mesh.revision;
            let result = Inset
                .apply(
                    mesh,
                    selection,
                    &InsetParams {
                        thickness: INSET_THICKNESS,
                        depth: 0.0,
                        individual: true,
                    },
                )
                .map_err(|error| format!("内插失败：{error}"))?;
            if result.is_empty() {
                return Err("内插：当前选择没有可内插的面".to_owned());
            }
            select_created(selection, &result);
            after_edit(mesh, before);
            Ok(format!(
                "内插完成：新建 {} 面 / {} 点，共 {} 面",
                result.created_faces.len(),
                result.created_vertices.len(),
                mesh.face_count()
            ))
        }
        EditOperator::Bevel => {
            let target = match element {
                ElementMode::Vertex => BevelTarget::Vertices,
                ElementMode::Edge => BevelTarget::Edges,
                ElementMode::Face => {
                    return Err("倒角：先切到「点」或「线」模式选中元素".to_owned())
                }
            };
            let empty = match target {
                BevelTarget::Vertices => selection.vertices.is_empty(),
                BevelTarget::Edges => selection.edges.is_empty(),
            };
            if empty {
                return Err("倒角：先在当前元素模式选中点或边".to_owned());
            }
            let before = mesh.revision;
            let result = Bevel
                .apply(
                    mesh,
                    selection,
                    &BevelParams {
                        width: BEVEL_WIDTH,
                        segments: 1,
                        profile: 0.5,
                        width_mode: BevelWidthMode::Offset,
                        target,
                    },
                )
                .map_err(|error| format!("倒角失败：{error}"))?;
            if result.is_empty() {
                return Err("倒角：当前选择没有可倒角的元素".to_owned());
            }
            select_created(selection, &result);
            after_edit(mesh, before);
            Ok(format!(
                "倒角完成：新建 {} 面 / {} 点，共 {} 面",
                result.created_faces.len(),
                result.created_vertices.len(),
                mesh.face_count()
            ))
        }
        EditOperator::Subdivide => {
            let before = mesh.revision;
            let mut next = subdivide(mesh, SubdivisionScheme::CatmullClark, 1)
                .map_err(|error| format!("细分失败：{error}"))?;
            next.revision = before;
            next.touch();
            *mesh = next;
            selection.clear();
            after_edit(mesh, before);
            Ok(format!(
                "细分完成（Catmull-Clark ×1）：{} 点 / {} 面",
                mesh.vertex_count(),
                mesh.face_count()
            ))
        }
        EditOperator::Delete => {
            let target = element.select_mode();
            if selection.ids(target).is_empty() {
                return Err(format!("删除：先在「{}」模式选中元素", element.label()));
            }
            let before = mesh.revision;
            let result = Delete
                .apply(
                    mesh,
                    selection,
                    &DeleteParams {
                        target,
                        cleanup: true,
                    },
                )
                .map_err(|error| format!("删除失败：{error}"))?;
            selection.clear();
            after_edit(mesh, before);
            Ok(format!(
                "删除完成：删 {} 面 / {} 点，剩 {} 点 / {} 面",
                result.removed_faces.len(),
                result.removed_vertices.len(),
                mesh.vertex_count(),
                mesh.face_count()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::model::Model;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview, Vec3};
    use crate::stage::Stage;
    use geom23_contracts::base::Point3D;
    use geom23_scene3d::orbit::Orbit;

    /// 1 m 硬边立方体舞台（24 点 / 6 四边面），灯光与相机够建 Model 即可。
    fn cube_model() -> Model {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        cube.material.bind("M");
        let key = stage.light("Key", Light::distant(0.53));
        key.edit.translate(4.5, 6.0, 7.5);
        key.edit.look_at(Vec3::ZERO);
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
        camera.edit.translate(0.0, 2.1, 11.3);
        camera.edit.look_at(Vec3::ZERO);
        stage.build().expect("立方体舞台可建")
    }

    /// 800×600 逻辑画幅、从 +Z 正对原点的测试相机（yaw = pitch = 0）。
    fn camera() -> ViewCamera {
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
        ViewCamera::from_orbit(&orbit, 800.0, 600.0).expect("相机可建")
    }

    /// 焊接后的 8 点 / 6 面立方体（编辑模式的口径）：通过公开入口 `weld_for_edit` 焊。
    fn welded_cube() -> Model {
        let mut model = cube_model();
        let welded =
            weld_for_edit(&mut model.entities[0].mesh).expect("24 点硬边立方体应可焊成 8 点");
        assert_eq!(welded, (24, 8));
        model
    }

    #[test]
    fn pick_vertex_edge_face_on_welded_cube() {
        let model = welded_cube();
        let entity = &model.entities()[0];
        let cam = camera();
        let mesh = entity.mesh.clone();
        let hmesh = HalfedgeMesh::build(&mesh).expect("半边结构可建");
        // 取最靠近相机（z 最大）的正面顶点：按它的投影位置点选必须命中自己。
        let (front, screen) = mesh
            .points
            .iter()
            .enumerate()
            .map(|(index, &local)| {
                let world = pick::entity_point(entity, local);
                (index as u32, world[2])
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| {
                let screen = cam
                    .project(pick::entity_point(entity, mesh.points[index as usize]))
                    .expect("正面顶点可投影");
                (index, screen)
            })
            .expect("立方体有顶点");
        assert_eq!(pick_vertex(&cam, entity, screen), Some(front));
        // 取以 `front` 为端点的一条边：在它投影中点处点选必须命中它。
        let edge = (0..hmesh.edge_count() as u32)
            .find(|&edge| {
                matches!(hmesh.edge_vertices(edge), Some((a, b)) if a == front || b == front)
            })
            .expect("正面顶点有邻边");
        let (a, b) = hmesh.edge_vertices(edge).expect("边有两端点");
        let sa = cam
            .project(pick::entity_point(entity, mesh.points[a as usize]))
            .expect("端点可投影");
        let sb = cam
            .project(pick::entity_point(entity, mesh.points[b as usize]))
            .expect("端点可投影");
        let midpoint = [(sa[0] + sb[0]) * 0.5, (sa[1] + sb[1]) * 0.5];
        assert_eq!(pick_edge(&hmesh, &cam, entity, midpoint), Some(edge));
        // 屏幕中心正对立方体：射线应打到朝前的一个面。
        let face = pick_face(&cam, entity, [400.0, 300.0]).expect("屏幕中心应打到面");
        assert!((face as usize) < mesh.face_count());
    }

    #[test]
    fn gizmo_ops_move_rotate_scale_selected_vertices() {
        let mut model = welded_cube();
        let cam = camera();
        let face = pick_face(&cam, &model.entities()[0], [400.0, 300.0]).expect("命中面");
        let mesh = &mut model.entities[0].mesh;
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, &[face]);
        let before = mesh.clone();
        assert!(translate_selection(
            mesh,
            &selection,
            [1.0, 0.0, 0.0],
            0.5,
            0.0
        ));
        assert!(mesh.revision > before.revision);
        let moved = transform::selection_center(mesh, &selection).unwrap();
        let initial = transform::selection_center(&before, &selection).unwrap();
        assert!(
            (moved[0] - initial[0] - 0.5).abs() < 1e-9,
            "沿 +X 平移 0.5 m"
        );
        assert!(rotate_selection(
            mesh,
            &selection,
            [0.0, 1.0, 0.0],
            0.0,
            45.0
        ));
        assert!(scale_selection(mesh, &selection, [1.0, 0.0, 0.0], 0.0, 2.0));
        let normals = mesh.normals.as_ref().expect("改完写平面法线");
        assert_eq!(
            normals.interpolation,
            Interpolation::Uniform,
            "平面着色：uniform 面法线"
        );
        assert_eq!(normals.len(), mesh.face_count(), "每面一条法线");
        validate::validate(mesh).expect("网格仍然合法");
    }

    #[test]
    fn operators_extrude_inset_bevel_subdivide_delete_work_on_cube() {
        let mut model = welded_cube();
        let cam = camera();
        let face = pick_face(&cam, &model.entities()[0], [400.0, 300.0]).expect("命中面");
        let mesh = &mut model.entities[0].mesh;

        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, SelectOp::Set, &[face]);
        let before_faces = mesh.face_count();
        run_operator(
            EditOperator::Extrude,
            ElementMode::Face,
            mesh,
            &mut selection,
        )
        .expect("挤出应成功");
        assert!(mesh.face_count() > before_faces);

        selection.apply(SelectMode::Face, SelectOp::Set, &[0]);
        run_operator(EditOperator::Inset, ElementMode::Face, mesh, &mut selection)
            .expect("内插应成功");

        let hmesh = HalfedgeMesh::build(mesh).expect("挤出 / 内插后的半边结构可建");
        let bevel_edge = (0..hmesh.edge_count() as u32)
            .find(|&edge| {
                matches!(
                    geom23_mesh::adjacency::edge_faces(&hmesh, edge),
                    Ok([Some(_), Some(_)])
                )
            })
            .expect("应有两侧都带面的内部边");
        let mut edge_selection = Selection::new();
        edge_selection.apply(SelectMode::Edge, SelectOp::Set, &[bevel_edge]);
        run_operator(
            EditOperator::Bevel,
            ElementMode::Edge,
            mesh,
            &mut edge_selection,
        )
        .expect("倒角应成功");

        let faces_before = mesh.face_count();
        run_operator(
            EditOperator::Subdivide,
            ElementMode::Vertex,
            mesh,
            &mut selection,
        )
        .expect("细分应成功");
        assert!(mesh.face_count() > faces_before);

        selection.apply(SelectMode::Face, SelectOp::Set, &[0]);
        run_operator(
            EditOperator::Delete,
            ElementMode::Face,
            mesh,
            &mut selection,
        )
        .expect("删除应成功");
        validate::validate(mesh).expect("操作后网格仍然合法");
    }
}
