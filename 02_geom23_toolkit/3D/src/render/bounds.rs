// USD 符合性待核：未过契约 §21 三闸
//! 是什么：选中包围盒线框。
//! 参数和返回：生成 12 条棱的线段。
//! 一般用法：选中态画线框，不要改物体本身。
//! 用在案例：3D 案例 的选中框

use geom23_core::math::{Color, Mat4, Vec3};
use geom23_render::soft::SoftRenderer;

// Toolkit-3d：包围盒 12 条棱的世界空间端点（来源：geometry 案例 `draw_bounds`）。

/// 画一个轴对齐立方体线框：中心 `center`、半边长 `half`、颜色 `color`。
///
/// `view_projection` 是世界 → 裁剪；投影与深度交给 `render::soft` 的同一条线通路
/// （与网格、太阳标记一致，遮挡关系才对得上）。
///
/// 非有限中心 / 非正半边长时什么都不画：`half = 0` 会把 12 条线叠成一个点，
/// 看起来像「盒子没画出来」，不如直接跳过。
pub fn draw(
    soft: &mut SoftRenderer,
    view_projection: &Mat4,
    center: Vec3,
    half: f32,
    color: Color,
) {
    if !center.is_finite() || !half.is_finite() || half <= 0.0 {
        return;
    }
    let h = half;
    let signs = [-1.0f32, 1.0];
    // 沿 X 的 4 条：y、z 取四个角。
    for &sy in &signs {
        for &sz in &signs {
            let (y, z) = (center.y + sy * h, center.z + sz * h);
            soft.draw_line3(
                Vec3::new(center.x - h, y, z),
                Vec3::new(center.x + h, y, z),
                &Mat4::IDENTITY,
                view_projection,
                color,
            );
        }
    }
    // 沿 Y 的 4 条。
    for &sx in &signs {
        for &sz in &signs {
            let (x, z) = (center.x + sx * h, center.z + sz * h);
            soft.draw_line3(
                Vec3::new(x, center.y - h, z),
                Vec3::new(x, center.y + h, z),
                &Mat4::IDENTITY,
                view_projection,
                color,
            );
        }
    }
    // 沿 Z 的 4 条。
    for &sx in &signs {
        for &sy in &signs {
            let (x, y) = (center.x + sx * h, center.y + sy * h);
            soft.draw_line3(
                Vec3::new(x, y, center.z - h),
                Vec3::new(x, y, center.z + h),
                &Mat4::IDENTITY,
                view_projection,
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;
    use geom23_render::Camera;

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 2.0, 6.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(60.0_f32.to_radians(), 1.0, 0.1, 100.0),
        )
    }

    fn drawn(center: Vec3, half: f32) -> u64 {
        let mut soft = SoftRenderer::new(128, 128);
        soft.begin_frame(Color::BLACK);
        draw(
            &mut soft,
            camera().view_projection(),
            center,
            half,
            Color::WHITE,
        );
        soft.stats().pixels
    }

    #[test]
    fn box_draws_pixels_and_bigger_box_draws_more() {
        let small = drawn(Vec3::ZERO, 0.5);
        let big = drawn(Vec3::ZERO, 1.5);
        assert!(small > 0, "包围盒一条棱都没画出来");
        assert!(big > small, "盒子变大应覆盖更多像素：{big} vs {small}");
    }

    #[test]
    fn degenerate_or_non_finite_input_draws_nothing() {
        assert_eq!(drawn(Vec3::ZERO, 0.0), 0);
        assert_eq!(drawn(Vec3::ZERO, -1.0), 0);
        assert_eq!(drawn(Vec3::ZERO, f32::NAN), 0);
        assert_eq!(drawn(Vec3::new(f32::NAN, 0.0, 0.0), 1.0), 0);
        assert_eq!(drawn(Vec3::new(0.0, 0.0, f32::INFINITY), 1.0), 0);
    }

    #[test]
    fn box_off_screen_draws_nothing() {
        // 相机看向 -Z、视野 60°：放到 6 单位之外的侧后方，整盒都在视锥外。
        assert_eq!(drawn(Vec3::new(0.0, 0.0, 40.0), 1.0), 0);
    }
}