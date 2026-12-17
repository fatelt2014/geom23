// USD 符合性待核：未过契约 §21 三闸
//! 是什么：灯光标记：把光源方位画在视口里。
//! 参数和返回：绘制方向与位置的标记线。
//! 一般用法：调参数时必须有屏幕参照。
//! 用在案例：3D 案例 的灯光可视化

use geom23_core::math::{Color, Mat4, Vec3};
use geom23_render::soft::SoftRenderer;

// Toolkit-3d：太阳方向标记（十字 + 选中射线），尺寸由调用方给（来源：geometry 案例 `draw_sun_markers`）。

/// 标记的几何尺寸。全部由调用方给。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunMarkerStyle {
    /// 标记中心离枢轴的距离（沿「指向光源」方向）。
    pub distance: f32,
    /// 未选中那盏的十字臂长。
    pub arm: f32,
    /// 当前选中那盏的十字臂长（通常比 `arm` 大一号，肉眼才分得出谁被选中）。
    pub selected_arm: f32,
    /// 选中时沿方向拉的那条短线的半长；0 表示不画。
    pub ray_half_len: f32,
    /// 标记中心的**最低高度**（世界 `z`，米）；`0` 表示不加限制。
    /// 仰角低时太阳标记会贴到地面甚至钻进地面——抬高它靠「沿方向多走一段」，
    /// 不是直接改 `z`，否则标记就偏离太阳真实方位了。
    pub min_z: f32,
}

impl SunMarkerStyle {
    pub const fn new(distance: f32, arm: f32, selected_arm: f32, ray_half_len: f32) -> Self {
        Self {
            distance,
            arm,
            selected_arm,
            ray_half_len,
            min_z: 0.0,
        }
    }

    /// 尺寸是否可用：距离与臂长必须为正且有限，否则标记画在枢轴上或根本看不见。
    pub fn is_visible(&self) -> bool {
        let ok = |v: f32| v.is_finite() && v > 0.0;
        ok(self.distance) && ok(self.arm) && ok(self.selected_arm)
    }

    /// 是什么：按相机距离算「天球半径」——标记摆在以枢轴为心、半径随相机缩放的天球上。
    /// 参数：`eye_distance` = 相机到枢轴的距离；`min` / `max` 半径上下限（米）。
    /// 返回：该用的 `distance`；输入非有限时退回 `self.distance`。
    /// 公式：`clamp(0.6 × eye_distance, min, max)`——0.6 让标记落在枢轴与相机之间偏相机一侧，
    ///   相机拉远拉近时标记跟着走，永远在画面里、也不至于糊到脸上。
    /// 为什么不用常数：常数距离在仰角低（5°）时标记只有 `sin(5°) × d ≈ 0.09d` 高，
    ///   相机一拉近就贴地、一拉远就出画——「太阳位置看着不对」有一半是这件事。
    pub fn distance_for_eye(&self, eye_distance: f32, min: f32, max: f32) -> f32 {
        if !eye_distance.is_finite() || eye_distance <= 0.0 {
            return self.distance;
        }
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        (eye_distance * 0.6).clamp(lo, hi)
    }

    /// 是什么：拿一份「同参数、只换距离」的样式（天球半径按相机算出来之后用）。
    /// 参数：`distance` 新的标记距离。
    /// 返回：新样式，其余三个字段逐字照抄。
    /// 用在哪：案例每帧画标记前——`let style = SUN_MARKER.distance_for_eye(..)` 的落地形式。
    pub fn with_distance(&self, distance: f32) -> Self {
        Self {
            distance,
            ..*self
        }
    }
}

/// 画一盏太阳的标记：三轴十字（`+X` / `+Y` / `+Z` 各一条穿过标记中心）+ 选中时的方向短线。
///
/// `toward_light` 是「从表面指向光源」的方向（不必归一化，内部归一化）；
/// 零向量或非有限时静默不画（灯没有方向，画出来只会误导）。
// 方向与符号约定：`toward_light` 是**指向光源**的单位向量，标记沿它摆在光源那一侧；
// 传进来之前不要取负（`DirLight.dir`、`Light::direction_from` 都是这个方向，`11` §二）。
pub fn draw_sun_marker(
    soft: &mut SoftRenderer,
    view_projection: &Mat4,
    pivot: Vec3,
    toward_light: Vec3,
    color: Color,
    selected: bool,
    style: &SunMarkerStyle,
) {
    if !style.is_visible() {
        return;
    }
    let Some(dir) = toward_light.try_normalized() else {
        return;
    };
    // 天球半径 + 最低高度：都是**沿太阳方向**调整距离，方位角/仰角不被改写。
    let mut distance = style.distance;
    if style.min_z.is_finite() && style.min_z > pivot.z && dir.z > 1.0e-4 {
        distance = distance.max((style.min_z - pivot.z) / dir.z);
    }
    let center = pivot + dir * distance;
    let arm = if selected { style.selected_arm } else { style.arm };
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        soft.draw_line3(
            center - axis * arm,
            center + axis * arm,
            &Mat4::IDENTITY,
            view_projection,
            color,
        );
    }
    if selected && style.ray_half_len.is_finite() && style.ray_half_len > 0.0 {
        soft.draw_line3(
            center - dir * style.ray_half_len,
            center + dir * style.ray_half_len,
            &Mat4::IDENTITY,
            view_projection,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;
    use geom23_render::Camera;

    fn style() -> SunMarkerStyle {
        SunMarkerStyle::new(3.4, 0.126, 0.18, 0.3)
    }

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 1.0, 6.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::Y,
            &Perspective::new(60.0_f32.to_radians(), 1.0, 0.1, 100.0),
        )
    }

    fn drawn(selected: bool) -> u64 {
        let mut soft = SoftRenderer::new(128, 128);
        soft.begin_frame(Color::BLACK);
        let toward = Vec3::new(0.6, 0.8, 0.1);
        draw_sun_marker(
            &mut soft,
            camera().view_projection(),
            Vec3::new(0.0, 1.0, 0.0),
            toward,
            Color::WHITE,
            selected,
            &style(),
        );
        soft.stats().pixels
    }

    #[test]
    fn marker_draws_pixels_and_selection_draws_more() {
        let plain = drawn(false);
        let selected = drawn(true);
        assert!(plain > 0, "十字标记一个像素都没画");
        assert!(selected > plain, "选中那盏带方向短线，像素应更多：{selected} vs {plain}");
    }

    #[test]
    fn zero_or_non_finite_direction_draws_nothing() {
        for toward in [Vec3::ZERO, Vec3::new(f32::NAN, 0.0, 0.0)] {
            let mut soft = SoftRenderer::new(64, 64);
            soft.begin_frame(Color::BLACK);
            draw_sun_marker(
                &mut soft,
                camera().view_projection(),
                Vec3::ZERO,
                toward,
                Color::WHITE,
                true,
                &style(),
            );
            assert_eq!(soft.stats().pixels, 0);
        }
    }

    #[test]
    fn invisible_styles_draw_nothing() {
        let mut bad = style();
        bad.distance = 0.0;
        assert!(!bad.is_visible());
        bad = style();
        bad.arm = f32::NAN;
        assert!(!bad.is_visible());
        let mut soft = SoftRenderer::new(32, 32);
        soft.begin_frame(Color::BLACK);
        draw_sun_marker(
            &mut soft,
            camera().view_projection(),
            Vec3::ZERO,
            Vec3::Y,
            Color::WHITE,
            true,
            &bad,
        );
        assert_eq!(soft.stats().pixels, 0);
    }

    #[test]
    fn marker_distance_follows_the_camera_within_limits() {
        let s = style();
        // 相机 3 m：0.6 × 3 = 1.8 → 夹到下限 2.0；相机 20 m：12 → 夹到上限 8。
        assert!((s.distance_for_eye(3.0, 2.0, 8.0) - 2.0).abs() < 1e-6);
        assert!((s.distance_for_eye(20.0, 2.0, 8.0) - 8.0).abs() < 1e-6);
        assert!((s.distance_for_eye(6.0, 2.0, 8.0) - 3.6).abs() < 1e-6);
        // 非法输入退回样式自带距离，不画到枢轴上。
        assert!((s.distance_for_eye(f32::NAN, 2.0, 8.0) - s.distance).abs() < 1e-6);
        assert!((s.distance_for_eye(-1.0, 2.0, 8.0) - s.distance).abs() < 1e-6);
        // 上下限写反也不 panic。
        assert!((s.distance_for_eye(6.0, 8.0, 2.0) - 3.6).abs() < 1e-6);
    }

    #[test]
    fn low_sun_still_draws_above_the_min_height() {
        // 仰角 5° 的太阳：常数 3.4 m 时标记只有 0.30 m 高，贴地；min_z 沿方向抬高它。
        let mut flat = style();
        flat.min_z = 1.2;
        let mut low = style();
        low.min_z = 0.0;
        let toward = Vec3::new(0.0, 0.9962, 0.0872);
        let mut a = SoftRenderer::new(256, 256);
        a.begin_frame(Color::BLACK);
        let mut b = SoftRenderer::new(256, 256);
        b.begin_frame(Color::BLACK);
        let cam = camera();
        let vp = *cam.view_projection();
        draw_sun_marker(&mut a, &vp, Vec3::ZERO, toward, Color::WHITE, true, &low);
        draw_sun_marker(&mut b, &vp, Vec3::ZERO, toward, Color::WHITE, true, &flat);
        assert_ne!(a.stats().pixels, 0);
        assert_ne!(a.stats().pixels, b.stats().pixels, "抬高之后屏幕位置应当变了");
    }
}