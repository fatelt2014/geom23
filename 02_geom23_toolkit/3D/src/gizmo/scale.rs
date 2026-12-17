// USD 符合性待核：未过契约 §21 三闸
//! 是什么：缩放把手。
//! 参数和返回：单轴与等比缩放的求解。
//! 一般用法：缩放用比例而非增量，避免零缩放。
//! 用在案例：暂无

use geom23_core::math::{Mat4, Vec3};
use geom23_render::soft::SoftRenderer;
use geom23_render::Camera;

use super::{cube_frame, line, square_frame, view_dir, widget_world_len, GizmoStyle, TIP_SIZE};

// Toolkit-3d：缩放把手的绘制（解算在 `gizmo::Drag`）。

/// 画缩放把手：三根轴线 + 末端方块 + 平面方块 + 中心方块。
pub fn draw_scale(
    soft: &mut SoftRenderer,
    origin: Vec3,
    basis: [Vec3; 3],
    size_px: f32,
    cam: &Camera,
    vp: &Mat4,
    style: &GizmoStyle,
) {
    let height = soft.target().height() as f32;
    let len = widget_world_len(size_px, origin, cam, height);
    let width = widget_world_len(style.width_px, origin, cam, height);
    if len <= 0.0 {
        return;
    }
    let view = view_dir(origin, cam);
    if view == Vec3::ZERO {
        return;
    }

    let mut axes = [Vec3::ZERO; 3];
    for (slot, b) in axes.iter_mut().zip(basis) {
        let unit = b.normalized_or_zero();
        if unit == Vec3::ZERO {
            return;
        }
        *slot = unit;
    }

    let half = len * TIP_SIZE * 0.5;
    for i in 0..3 {
        let axis = axes[i];
        let tip = origin + axis * (len - half);
        let color = style.axis_colors[i];
        line(soft, vp, origin, tip, color, width, view);
        cube_frame(soft, vp, tip, half, color, width, view);
    }

    for (k, i, j) in [(0usize, 0usize, 1usize), (1, 1, 2), (2, 0, 2)] {
        square_frame(
            soft,
            vp,
            origin,
            axes[i],
            axes[j],
            len,
            style.plane_colors[k],
            width,
            view,
        );
    }

    // 中心方块 = 等比缩放（比末端块大一圈，才好点）
    cube_frame(soft, vp, origin, half * 1.4, style.center_color, width, view);
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Color, Perspective, Ray, Transform};
    use geom23_render::Camera;

    use crate::gizmo::{Drag, GizmoMode, Part};

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(core::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 100.0),
        )
    }

    fn style() -> GizmoStyle {
        GizmoStyle {
            axis_colors: [Color::RED, Color::GREEN, Color::BLUE],
            plane_colors: [Color::WHITE, Color::WHITE, Color::WHITE],
            ring_colors: [Color::WHITE, Color::WHITE, Color::WHITE],
            view_ring_color: Color::WHITE,
            center_color: Color::WHITE,
            width_px: 2.0,
        }
    }

    #[test]
    fn draw_scale_draws_boxes_at_the_tips() {
        let cam = camera();
        let mut soft = SoftRenderer::new(320, 240);
        draw_scale(
            &mut soft,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            100.0,
            &cam,
            cam.view_projection(),
            &style(),
        );
        assert!(soft.stats().pixels > 0);
    }

    #[test]
    fn drag_scale_multiplies_only_the_axis_being_dragged() {
        let cam = camera();
        let size = super::widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        // 沿 Y 从 0.5 轴长拖到 0.75 轴长：比例 1.5，只改 sy。
        let start = Ray::new(cam.eye(), (Vec3::Y * (size * 0.5) - cam.eye()).normalized());
        let mut drag = Drag::begin(
            GizmoMode::Scale,
            Part::AxisY,
            start,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Transform::IDENTITY,
            size,
        )
        .expect("从把手外侧可以起拖");
        let moved = Ray::new(cam.eye(), (Vec3::Y * (size * 0.75) - cam.eye()).normalized());
        let transform: Transform = drag.update(moved);
        assert!((transform.scale.y - 1.5).abs() < 0.05, "{:?}", transform.scale);
        assert_eq!(transform.scale.x, 1.0, "X 不该被这拖动影响");
        assert_eq!(transform.scale.z, 1.0, "Z 不该被这拖动影响");
        assert_eq!(transform.translation, Vec3::ZERO);
        assert_eq!(transform.rotation, geom23_core::math::Quat::IDENTITY);

        // 从起始缩放 2.0 出发：终点应当是 3.0（比例作用在**起始值**上，不是叠加上一帧）。
        let mut from_two = Drag::begin(
            GizmoMode::Scale,
            Part::AxisY,
            start,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Transform::from_scale(Vec3::new(2.0, 2.0, 2.0)),
            size,
        )
        .expect("可以起拖");
        let scaled = from_two.update(moved);
        assert!((scaled.scale.y - 3.0).abs() < 0.1, "{:?}", scaled.scale);
        assert!((scaled.scale.x - 2.0).abs() < 1e-6);
    }

    #[test]
    fn uniform_scale_from_the_center_block_scales_all_axes() {
        let cam = camera();
        let size = super::widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        // 中心块：视平面上离原点 0.3 个轴长处起拖，拖到 0.6 → 比例 2，三轴同时变。
        let grab = Vec3::new(size * 0.3, 0.0, 0.0);
        let start = Ray::new(cam.eye(), (grab - cam.eye()).normalized());
        let mut drag = Drag::begin(
            GizmoMode::Scale,
            Part::Center,
            start,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Transform::IDENTITY,
            size,
        )
        .expect("中心块可以起拖");
        let moved = Ray::new(cam.eye(), (Vec3::new(size * 0.6, 0.0, 0.0) - cam.eye()).normalized());
        let transform = drag.update(moved);
        let expected = transform.scale.x;
        assert!((expected - 2.0).abs() < 0.1, "{:?}", transform.scale);
        assert!((transform.scale.y - expected).abs() < 0.1);
        assert!((transform.scale.z - expected).abs() < 0.1);
        assert_eq!(transform.translation, Vec3::ZERO, "等比缩放不该动位置");
    }
}