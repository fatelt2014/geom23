// 代码风格鸿蒙化
// USD 未涉及：三维变换把手（Blender 口径：轴箭头 / 平面块 / 视向把手 + 射线 1:1 快照变换）。
//! 是什么：**三维选中态 + Blender 风格变换把手** [`Selection3d`]——
//!   选中实体后按**物体原点**（Blender `object_to_world().location()`）画三轴把手与橙色选中包围盒：
//!   - [`GizmoMode::Move`]：轴箭头 / 平面块 / 视向圆点，射线—轴最近点 / 射线—平面交点 1:1 跟手；
//!   - [`GizmoMode::Rotate`]：三轴圆环 + 外侧视向环，射线—旋转平面交点算绕轴转角（斜视也准）；
//!   - [`GizmoMode::Scale`]：轴方块 / 平面块 / 视向均匀环，按射线投影距离比缩放；
//!   - 支持 [`TransformOrientation::Global`] / [`Local`]（Blender 的全局 / 局部坐标系），悬停高亮，
//!     拖动期间按**初始快照**算绝对增量（逐帧不漂移），实体改完由 `StageRuntime::sync_model` 重建。
//!
//! 参数和返回：`Selection3d::{new, entity, select, clear, mode, set_mode, cycle_mode,
//! orientation, set_orientation, pick_at, pick_handle, begin_drag_handle, begin_drag, drag,
//! end_drag, hover_at, is_dragging, draw}`；`pick_at` 走 [`super::pick::pick_entity`]，
//! 把手几何与射线增量走 [`super::blender_gizmo`]。
//!
//! 用在：`06_studio` 三维运行时与 3D 案例（`01_animation` / `06_shader`），以及模型编辑器物体模式。

use geom23_contracts::base::{BBox3D, Point3D};
use geom23_image::buffer::ImageBuffer;
use geom23_math::{bbox, quat3};
use geom23_mesh::mesh::Mesh;

use crate::stage::model::Model;
use crate::stage::types::{Vec3, Vec3Ops};
use crate::stage::vec::{add, dot, from_vec, mul, sub, to_vec};

use super::blender_gizmo::{self, GizmoFrame, XformDrag, XformHandle};
use super::pick::{self, ViewCamera};

/// 把手臂长（屏幕像素；再导出供外部标架复用）。
pub const ARM_PX: f64 = blender_gizmo::ARM_PX;
/// 把手拾取半径（屏幕像素）。
pub const PICK_RADIUS_PX: f64 = blender_gizmo::PICK_RADIUS_PX;

/// 三维把手模式（V2 `handle::Mode` 三档同名）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GizmoMode {
    /// 移动：沿轴 / 平面 / 视向拖改世界平移（默认）。
    #[default]
    Move,
    /// 旋转：绕轴 / 视向拖改实体朝向。
    Rotate,
    /// 缩放：沿轴 / 平面 / 视向拖缩放实体网格顶点。
    Scale,
}

impl GizmoMode {
    /// 中文短名（面板 / 标题用）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "移动",
            Self::Rotate => "旋转",
            Self::Scale => "缩放",
        }
    }

    /// 循环切到下一个模式：`Move → Rotate → Scale → Move`（`Tab` 循环）。
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Move => Self::Rotate,
            Self::Rotate => Self::Scale,
            Self::Scale => Self::Move,
        }
    }
}

pub use geom23_scene3d::gizmo::Axis;

/// 变换坐标系（Blender 的 Global / Local）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TransformOrientation {
    /// 世界轴（Blender 默认）。
    #[default]
    Global,
    /// 实体局部轴（随实体绕 Y 旋转）。
    Local,
}

impl TransformOrientation {
    /// 中文短名（面板按钮文字）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Global => "全局",
            Self::Local => "局部",
        }
    }

    /// 切换全局 / 局部。
    #[must_use]
    pub fn toggle(self) -> Self {
        match self {
            Self::Global => Self::Local,
            Self::Local => Self::Global,
        }
    }
}

/// 拖动开始时实体的完整快照（Blender `TransInfo` 的原始数据，保证每帧增量不累积漂移）。
#[derive(Clone, Debug)]
struct EntitySnapshot {
    translation: [f64; 3],
    rotation_deg: f64,
    rotation_edit_deg: f64,
    mesh: Mesh,
}

/// 一次把手拖动会话（固定标架 + 射线拖动 + 实体快照 + 相机）。
#[derive(Clone, Debug)]
struct GizmoDrag {
    entity: usize,
    xform: XformDrag,
    snapshot: EntitySnapshot,
    camera: ViewCamera,
}

/// 三维选中态 + Blender 风格把手。
#[derive(Clone, Debug, Default)]
pub struct Selection3d {
    entity: Option<usize>,
    mode: GizmoMode,
    orientation: TransformOrientation,
    drag: Option<GizmoDrag>,
    hover: Option<XformHandle>,
}

impl Selection3d {
    /// 空选中态（`Move` 模式、全局坐标）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前选中实体下标。
    #[must_use]
    pub fn entity(&self) -> Option<usize> {
        self.entity
    }

    /// 当前把手模式。
    #[must_use]
    pub fn mode(&self) -> GizmoMode {
        self.mode
    }

    /// 当前变换坐标系（全局 / 局部）。
    #[must_use]
    pub fn orientation(&self) -> TransformOrientation {
        self.orientation
    }

    /// 设变换坐标系（切换时结束进行中的拖动）。
    pub fn set_orientation(&mut self, orientation: TransformOrientation) {
        if self.orientation != orientation {
            self.drag = None;
            self.orientation = orientation;
        }
    }

    /// 设把手模式（模式变了会结束进行中的拖动）。
    pub fn set_mode(&mut self, mode: GizmoMode) {
        if self.mode != mode {
            self.drag = None;
            self.mode = mode;
        }
    }

    /// 模式循环切到下一档。
    pub fn cycle_mode(&mut self) {
        self.set_mode(self.mode.next());
    }

    /// 选中实体（`None` 清空）。
    pub fn select(&mut self, entity: Option<usize>) {
        if self.entity != entity {
            self.drag = None;
            self.hover = None;
            self.entity = entity;
        }
    }

    /// 清空选中态。
    pub fn clear(&mut self) {
        self.select(None);
    }

    /// 是否正在拖把手。
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// 当前正在拖的把手（用于高亮）。
    #[must_use]
    pub fn active_handle(&self) -> Option<XformHandle> {
        self.drag.as_ref().map(|drag| drag.xform.handle)
    }

    /// 当前悬停的把手（用于高亮）。
    #[must_use]
    pub fn hover_handle(&self) -> Option<XformHandle> {
        self.hover
    }

    /// 点选：命中实体就选中它（返回命中的实体下标）；打空清空选中态并返回 `None`。
    pub fn pick_at(
        &mut self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
    ) -> Option<usize> {
        let hit = pick::pick_entity(model, camera, pointer[0], pointer[1]);
        self.select(hit.map(|pick| pick.entity));
        hit.map(|pick| pick.entity)
    }

    /// 当前选中实体的把手标架（枢轴 = 物体原点，轴 = 全局 / 局部）。
    #[must_use]
    pub fn gizmo_frame(&self, model: &Model, camera: &ViewCamera) -> Option<GizmoFrame> {
        let entity = model.entities().get(self.entity?)?;
        let origin = [
            entity.translation().x,
            entity.translation().y,
            entity.translation().z,
        ];
        let axes = match self.orientation {
            TransformOrientation::Global => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            TransformOrientation::Local => {
                let angle = entity.rotation_deg();
                [
                    pick::rotate_y([1.0, 0.0, 0.0], angle),
                    pick::rotate_y([0.0, 1.0, 0.0], angle),
                    pick::rotate_y([0.0, 0.0, 1.0], angle),
                ]
            }
        };
        GizmoFrame::new(camera, origin, axes)
    }

    /// 指针落在哪个把手上（含轴 / 平面 / 视向把手）。
    #[must_use]
    pub fn pick_handle(
        &self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
    ) -> Option<XformHandle> {
        let frame = self.gizmo_frame(model, camera)?;
        blender_gizmo::pick_handle(camera, &frame, self.mode, pointer)
    }

    /// 指针落在哪根单轴把手上（兼容旧调用；平面 / 视向把手请走 [`Self::pick_handle`]）。
    #[must_use]
    pub fn pick_axis(&self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> Option<Axis> {
        match self.pick_handle(model, camera, pointer)? {
            XformHandle::Axis(0) => Some(Axis::X),
            XformHandle::Axis(1) => Some(Axis::Y),
            XformHandle::Axis(2) => Some(Axis::Z),
            _ => None,
        }
    }

    /// 更新悬停把手；返回悬停是否变化（供调用方决定是否重画）。
    pub fn hover_at(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool {
        if self.drag.is_some() {
            return false;
        }
        let next = self.pick_handle(model, camera, pointer);
        if next == self.hover {
            false
        } else {
            self.hover = next;
            true
        }
    }

    /// 在 `pointer` 按下开始拖指定把手；失败返回 `false`。
    pub fn begin_drag_handle(
        &mut self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
        handle: XformHandle,
    ) -> bool {
        let Some(entity_index) = self.entity.filter(|i| *i < model.entities().len()) else {
            return false;
        };
        let Some(frame) = self.gizmo_frame(model, camera) else {
            return false;
        };
        let Some(xform) = XformDrag::begin(camera, &frame, self.mode, handle, pointer) else {
            return false;
        };
        let entity = &model.entities()[entity_index];
        let translation = entity.translation();
        self.drag = Some(GizmoDrag {
            entity: entity_index,
            xform,
            snapshot: EntitySnapshot {
                translation: [translation.x, translation.y, translation.z],
                rotation_deg: entity.rotation_deg(),
                rotation_edit_deg: entity.rotation_edit_deg,
                mesh: entity.mesh.clone(),
            },
            camera: *camera,
        });
        self.hover = Some(handle);
        true
    }

    /// 在 `pointer` 按下开始拖某根单轴把手（兼容旧调用）。
    pub fn begin_drag(
        &mut self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
        axis: Axis,
    ) -> bool {
        self.begin_drag_handle(model, camera, pointer, XformHandle::Axis(axis.index()))
    }

    /// 拖动到 `pointer`：按初始快照重算实体变换，返回本次是否改了模型。
    pub fn drag(&mut self, model: &mut Model, pointer: [f64; 2]) -> bool {
        let Some(drag) = self.drag.as_ref() else {
            return false;
        };
        let Some(delta) = drag.xform.delta(&drag.camera, pointer) else {
            return false;
        };
        if delta.is_identity() {
            return false;
        }
        let entity = &mut model.entities[drag.entity];
        let base = &drag.snapshot;
        let pivot = drag.xform.frame.origin;
        // 绕 Y 轴、枢轴在物体原点时直接改实体旋转角（渲染器原生支持，保留 Y 旋转语义）。
        let y_only_rotation = match delta.rotate_axis {
            Some((axis, degrees)) => {
                (axis[1].abs() - 1.0).abs() < 1e-6
                    && (pivot[0] - base.translation[0]).abs() < 1e-6
                    && (pivot[2] - base.translation[2]).abs() < 1e-6
                    && !delta.translate.iter().any(|v| v.abs() > 1e-9)
                    && delta.scale.iter().all(|v| (v - 1.0).abs() < 1e-6)
                    && degrees.is_finite()
            }
            None => false,
        };
        if y_only_rotation {
            let degrees = delta.rotate_axis.expect("已判定有 Y 旋转").1;
            entity.rotation_edit_deg = base.rotation_edit_deg + degrees;
            entity.rotation_deg = base.rotation_deg + degrees;
            let translation = base.translation;
            entity.translation = Vec3::new(translation[0], translation[1], translation[2]);
            entity.mesh = base.mesh.clone();
            return true;
        }

        let translation = add(base.translation, delta.translate);
        let world_rotation = delta.rotate_axis;
        let world_scale = delta.scale;
        let axes = drag.xform.frame.axes;
        let new_points: Vec<[f64; 3]> = base
            .mesh
            .points
            .iter()
            .map(|&local| {
                let mut world = add(pick::rotate_y(local, base.rotation_deg), base.translation);
                world = add(world, delta.translate);
                if let Some((axis, degrees)) = world_rotation {
                    let offset = sub(world, pivot);
                    let rotated = quat3::rotate_axis(to_vec(offset), to_vec(axis), degrees);
                    world = add(pivot, from_vec(rotated));
                }
                for i in 0..3 {
                    let factor = world_scale[i] - 1.0;
                    if factor.abs() > 1e-9 {
                        let along = dot(sub(world, pivot), axes[i]) * factor;
                        world = add(world, mul(axes[i], along));
                    }
                }
                pick::rotate_y(sub(world, translation), -base.rotation_deg)
            })
            .collect();
        if let Some(normals) = &mut entity.mesh.normals {
            for normal in &mut normals.values {
                let mut world = pick::rotate_y(*normal, base.rotation_deg);
                if let Some((axis, degrees)) = world_rotation {
                    world = from_vec(quat3::rotate_axis(to_vec(world), to_vec(axis), degrees));
                }
                *normal = pick::rotate_y(world, -base.rotation_deg);
            }
        }
        entity.translation = Vec3::new(translation[0], translation[1], translation[2]);
        entity.mesh.points = new_points;
        entity.mesh.revision = base.mesh.revision + 1;
        true
    }

    /// 松开把手（结束拖动）。
    pub fn end_drag(&mut self) {
        self.drag = None;
    }

    /// 把选中包围盒 + Blender 风格把手叠到渲染结果上（屏幕像素口径）。
    pub fn draw(&self, target: &mut ImageBuffer, camera: &ViewCamera, model: &Model) {
        let Some(entity) = self.entity else {
            return;
        };
        let Some(frame) = self.gizmo_frame(model, camera) else {
            return;
        };
        // 选中包围盒：Blender 橙色 12 条棱。
        if let Some((min, max)) = pick::entity_bounds(model, entity) {
            let color = crate::style::Rgba::from_hex(0xFF_8C_1A);
            let rgb = [color.r, color.g, color.b];
            let bounds = BBox3D {
                min: Point3D {
                    x: min[0],
                    y: min[1],
                    z: min[2],
                },
                max: Point3D {
                    x: max[0],
                    y: max[1],
                    z: max[2],
                },
            };
            for (a, b) in bbox::edges(&bounds) {
                let pa = camera.project([a.x, a.y, a.z]);
                let pb = camera.project([b.x, b.y, b.z]);
                if let (Some(pa), Some(pb)) = (pa, pb) {
                    geom23_image::blend::stroke_line_px(target, pa, pb, rgb, 1.4);
                }
            }
        }
        blender_gizmo::draw_gizmo(
            target,
            camera,
            &frame,
            self.mode,
            self.active_handle(),
            self.hover_handle(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview, Vec3, Vec3Ops};
    use crate::stage::Stage;
    use geom23_contracts::base::Point3D;
    use geom23_scene3d::orbit::Orbit;

    fn cube_model() -> Model {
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

    #[test]
    fn pick_select_drag_move_translates_entity() {
        let mut model = cube_model();
        let camera = camera();
        let mut selection = Selection3d::new();
        assert_eq!(selection.pick_at(&model, &camera, [400.0, 300.0]), Some(0));
        assert_eq!(selection.entity(), Some(0));
        let frame = selection.gizmo_frame(&model, &camera).expect("有把手标架");
        let tip = frame.axis_tip_screen(&camera, 0).expect("端点可投影");
        let mid = [
            (frame.screen_origin[0] + tip[0]) * 0.5,
            frame.screen_origin[1],
        ];
        assert_eq!(selection.pick_axis(&model, &camera, mid), Some(Axis::X));
        assert!(selection.begin_drag(&model, &camera, mid, Axis::X));
        assert!(selection.drag(&mut model, [mid[0] + 40.0, mid[1]]));
        selection.end_drag();
        assert!(
            model.entities()[0].translation().x > 0.05,
            "X 轴拖动后实体应沿 +X 平移"
        );
        assert!(!selection.is_dragging());
    }

    #[test]
    fn mode_cycles_and_rotate_scale_mutate_model() {
        let mut mode = GizmoMode::default();
        assert_eq!(mode, GizmoMode::Move);
        mode = mode.next();
        assert_eq!(mode, GizmoMode::Rotate);
        mode = mode.next();
        assert_eq!(mode, GizmoMode::Scale);
        assert_eq!(mode.next(), GizmoMode::Move);

        let mut model = cube_model();
        let camera = camera();
        let mut selection = Selection3d::new();
        selection.select(Some(0));
        selection.set_mode(GizmoMode::Rotate);
        selection.begin_drag(&model, &camera, [460.0, 300.0], Axis::Y);
        assert!(selection.drag(&mut model, [460.0, 360.0]));
        selection.end_drag();
        assert!(
            model.entities()[0].rotation_deg().abs() > 1.0,
            "旋转把手应改实体角度"
        );

        selection.set_mode(GizmoMode::Scale);
        let desc = geom23_image::buffer::ImageDesc::new(
            geom23_contracts::base::Extent2D {
                width: 800,
                height: 600,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        );
        let mut image = ImageBuffer::new(desc);
        selection.draw(&mut image, &camera, &model);
        selection.begin_drag(&model, &camera, [460.0, 300.0], Axis::X);
        assert!(selection.drag(&mut model, [500.0, 300.0]));
        selection.end_drag();
    }

    #[test]
    fn rotate_and_scale_axis_methods_transform_local_mesh() {
        let mut model = cube_model();
        assert!(model.rotate_entity(0, 0, 90.0));
        assert!(model.scale_entity_axis(0, 2, 2.0));
        let (min, max) = pick::entity_bounds(&model, 0).expect("有包围盒");
        assert!((max[2] - min[2] - 2.0).abs() < 1e-6, "Z 轴缩放 2 倍");
        assert!(!model.translate_entity(99, 1.0, 0.0, 0.0));
    }
}
