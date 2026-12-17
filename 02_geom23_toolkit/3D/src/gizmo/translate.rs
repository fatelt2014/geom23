// USD 符合性待核：未过契约 §21 三闸
//! 是什么：平移把手。
//! 参数和返回：轴、平面与中心三种部件的拖拽求解。
//! 一般用法：拖动时把屏幕增量投影到世界轴。
//! 用在案例：暂无

use geom23_core::math::{Mat4, Vec3};
use geom23_render::soft::SoftRenderer;
use geom23_render::Camera;

use super::{
    cube_frame, line, square_frame, view_dir, widget_world_len, GizmoStyle, TIP_SIZE,
};

// Toolkit-3d：平移把手的绘制（解算在 `gizmo::Drag`）。

/// 画平移把手：三根带箭头的轴 + 三个平面方块。
///
/// `basis` 是把手坐标系（Global / Local / View 只换这三根向量，几何不重建）。
pub fn draw_translate(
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
            return; // 基退化：整把手不画，而不是画一半
        }
        *slot = unit;
    }

    // 轴 + 箭头（箭头两笔由「轴向退回 TIP 长度 + 侧向偏移」构成）
    for i in 0..3 {
        let axis = axes[i];
        let tip = origin + axis * len;
        let color = style.axis_colors[i];
        line(soft, vp, origin, tip, color, width, view);
        let side = axis.cross(view).normalized_or_zero();
        if side != Vec3::ZERO {
            let arm = len * TIP_SIZE;
            let back = tip - axis * arm;
            line(soft, vp, tip, back + side * (arm * 0.5), color, width, view);
            line(soft, vp, tip, back - side * (arm * 0.5), color, width, view);
        }
    }

    // 平面块（与 pick 的 (XY:0,1) (YZ:1,2) (XZ:0,2) 完全一致）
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

    // 中心：小方块（平移模式下它表示「视平面自由拖动」）
    let half = len * TIP_SIZE * 0.5;
    cube_frame(soft, vp, origin, half, style.center_color, width, view);
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Color, Perspective};
    use geom23_render::Camera;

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
            width_px: 1.0,
        }
    }

    #[test]
    fn draw_translate_emits_pixels_and_is_safe_for_degenerate_input() {
        let cam = camera();
        let mut soft = SoftRenderer::new(320, 240);
        draw_translate(
            &mut soft,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            100.0,
            &cam,
            cam.view_projection(),
            &style(),
        );
        assert!(soft.stats().pixels > 0, "把手必须真的画出像素");

        // 基退化 / 尺寸为 0 / 相机穿进把手：不 panic、不改统计。
        let before = soft.stats().pixels;
        draw_translate(
            &mut soft,
            Vec3::ZERO,
            [Vec3::X, Vec3::ZERO, Vec3::Z],
            100.0,
            &cam,
            cam.view_projection(),
            &style(),
        );
        draw_translate(
            &mut soft,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            0.0,
            &cam,
            cam.view_projection(),
            &style(),
        );
        let mut inside = cam.clone();
        inside.set_view(Mat4::IDENTITY, Vec3::ZERO);
        draw_translate(
            &mut soft,
            Vec3::ZERO,
            [Vec3::X, Vec3::Y, Vec3::Z],
            100.0,
            &inside,
            inside.view_projection(),
            &style(),
        );
        assert_eq!(soft.stats().pixels, before);
    }
}