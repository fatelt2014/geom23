// USD 符合性待核：未过契约 §21 三闸
//! 是什么：旋转把手。
//! 参数和返回：三个环与视平面环的角度求解。
//! 一般用法：按角度增量累加，避免跳变。
//! 用在案例：暂无

use geom23_core::math::{Mat4, Vec3};
use geom23_render::soft::SoftRenderer;
use geom23_render::Camera;

use super::{
    line, ring_basis, ring_point, view_dir, widget_world_len, GizmoStyle, RING_SEGMENTS,
};

// Toolkit-3d：旋转把手的绘制（解算在 `gizmo::Drag`）。

/// 画旋转把手：XY / YZ / XZ 三个环 + 绕视线的屏幕环。
pub fn draw_rotate(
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

    // 三个环：法线分别是 Z / X / Y（与 pick 的 RingXY / RingYZ / RingXZ 对应）
    for (k, normal) in [(0usize, axes[2]), (1, axes[0]), (2, axes[1])] {
        let (u, v) = ring_basis(normal);
        let mut previous = ring_point(origin, u, v, len, 0, RING_SEGMENTS);
        for index in 1..=RING_SEGMENTS {
            let next = ring_point(origin, u, v, len, index % RING_SEGMENTS, RING_SEGMENTS);
            line(
                soft,
                vp,
                previous,
                next,
                style.ring_colors[k],
                width,
                view,
            );
            previous = next;
        }
    }

    // 屏幕环：法线是视线，绕它转 = 「在屏幕上转一下」
    let (u, v) = ring_basis(view);
    let mut previous = ring_point(origin, u, v, len, 0, RING_SEGMENTS);
    for index in 1..=RING_SEGMENTS {
        let next = ring_point(origin, u, v, len, index % RING_SEGMENTS, RING_SEGMENTS);
        line(
            soft,
            vp,
            previous,
            next,
            style.view_ring_color,
            width,
            view,
        );
        previous = next;
    }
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
            ring_colors: [Color::RED, Color::GREEN, Color::BLUE],
            view_ring_color: Color::WHITE,
            center_color: Color::WHITE,
            width_px: 1.0,
        }
    }

    #[test]
    fn draw_rotate_draws_the_rings() {
        let cam = camera();
        let mut soft = SoftRenderer::new(320, 240);
        draw_rotate(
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
    fn rotation_accumulates_across_the_wrap_point() {
        // 从 +X 拖到 179°，再拖到 181°（即 −179°）：第二帧的增量必须是 +2°，不是 −358°。
        // 判据：累计超过 180° 后，四元数的轴翻到 −Z（`Quat::angle()` 本身被折回 [0, π]，
        // 单看角度分不出「+181°」和「−179°」）。
        let cam = camera();
        let size = super::widget_world_len(100.0, Vec3::ZERO, &cam, 720.0);
        let cy = |deg: f32| -> Vec3 {
            let rad = deg.to_radians();
            Vec3::new(rad.cos(), rad.sin(), 0.0) * (size * 0.7)
        };
        let aim = |point: Vec3| Ray::new(cam.eye(), (point - cam.eye()).normalized());

        let mut drag = Drag::begin(
            GizmoMode::Rotate,
            Part::RingXY,
            aim(cy(0.0)),
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            Transform::IDENTITY,
            size,
        )
        .expect("环上一点");

        let at_179 = drag.update(aim(cy(179.0)));
        assert!(
            at_179.rotation.dot(geom23_core::math::Quat::IDENTITY) > 0.0,
            "还没过 180°：四元数实部该为正"
        );

        let at_181 = drag.update(aim(cy(181.0)));
        let w = at_181.rotation.dot(geom23_core::math::Quat::IDENTITY);
        assert!(
            w < 0.0,
            "过了 180° 实部变负，说明累计是 +181° 而不是 −179°（{w}）"
        );
        assert_eq!(at_181.translation, Vec3::ZERO, "旋转不该改位置");
    }
}