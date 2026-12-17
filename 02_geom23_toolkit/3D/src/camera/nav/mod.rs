// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视口导航入口：三种基本操作的算法。
//! 参数和返回：无导出函数；转发 orbit、pan、dolly。
//! 一般用法：控制器决定手势分给哪个操作。
//! 用在案例：暂无

pub mod dolly;
pub mod orbit;
pub mod pan;
pub mod prefs;

pub use dolly::DollyNav;
pub use orbit::{OrbitNav, VerticalDrag};
pub use pan::PanNav;
pub use prefs::{NavPrefs, Sense};

// ---------------------------------------------------------------------------
// 共享换算：全仓唯一实现
// ---------------------------------------------------------------------------

/// 透视投影下，距相机 `distance` 处「一个屏幕像素」对应的世界长度（米/像素）。
///
/// `2·d·tan(fov/2)` 是目标深度上视口对应的**世界高度**，除以像素高度得到米/像素。
///
/// **这一份是全仓唯一的实现**：`nav::pan` 的平移与 `render::outline` 的法线外扩
/// 都从这里取数，不许各写一遍 `2·d·tan(fov/2)/h`——两份写法迟早会在
/// 「用高度还是宽度」「fov 是垂直还是水平」上分叉（口径：
/// `00_doc/00_必读/04_架构与依赖规则.md`「同一换算只允许一处实现」）。
///
/// 视口高度为 0（窗口最小化）、距离或 fov 非有限时返回 `0.0`：调用方据此
/// 跳过本帧的平移/描边，而不是把 NaN 写进相机与顶点。
pub fn world_per_pixel(distance: f32, fov_y_rad: f32, viewport_height: f32) -> f32 {
    if !viewport_height.is_finite() || viewport_height <= 0.0 {
        return 0.0;
    }
    if !distance.is_finite() || !fov_y_rad.is_finite() {
        return 0.0;
    }
    let world_height = 2.0 * distance * (fov_y_rad * 0.5).tan();
    (world_height / viewport_height).abs()
}

/// 旋转灵敏度：拖过整个视口高度 ≈ π（约 180°）。
///
/// 按视口高度归一化，而不是固定 `rad/px`——固定系数在 4K 屏上会「转得慢」，
/// 在小窗口里会「一碰就飞」。视口高度非法时返回 `0.0`。
pub fn radians_per_pixel(viewport_height: f32) -> f32 {
    radians_per_pixel_turn(viewport_height, core::f32::consts::PI)
}

/// 同上，但「拖满视口高转多少弧度」由调用方给（默认 π = 180°，见 [`radians_per_pixel`]）。
///
/// 灵敏度是**参数**不是常数：有人喜欢拖满一屏只转 90°，有人喜欢 270°；
/// `turn_rad` 非法（0 / NaN）时返回 `0.0`，调用方据此跳过本帧旋转。
pub fn radians_per_pixel_turn(viewport_height: f32, turn_rad: f32) -> f32 {
    if !viewport_height.is_finite() || viewport_height <= 0.0 {
        return 0.0;
    }
    if !turn_rad.is_finite() || turn_rad == 0.0 {
        return 0.0;
    }
    turn_rad / viewport_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_per_pixel_matches_viewport_world_height() {
        let (distance, fov, height) = (10.0_f32, core::f32::consts::FRAC_PI_3, 800.0_f32);
        let expected = 2.0 * distance * (fov * 0.5).tan() / height;
        assert!((world_per_pixel(distance, fov, height) - expected).abs() < 1e-6);
        // 拖满整个视口高度 = 正好移动一屏的世界高度。
        assert!((world_per_pixel(distance, fov, height) * height - 2.0 * distance * (fov * 0.5).tan()).abs() < 1e-4);
    }

    #[test]
    fn world_per_pixel_is_linear_in_distance() {
        let fov = core::f32::consts::FRAC_PI_3;
        let near = world_per_pixel(1.0, fov, 600.0);
        let far = world_per_pixel(100.0, fov, 600.0);
        assert!((far - near * 100.0).abs() < 1e-4);
    }

    #[test]
    fn invalid_inputs_yield_zero_not_nan() {
        let fov = core::f32::consts::FRAC_PI_3;
        assert_eq!(world_per_pixel(1.0, fov, 0.0), 0.0);
        assert_eq!(world_per_pixel(f32::NAN, fov, 600.0), 0.0);
        assert_eq!(world_per_pixel(1.0, f32::NAN, 600.0), 0.0);
        assert_eq!(world_per_pixel(1.0, fov, f32::INFINITY), 0.0);
    }

    #[test]
    fn radians_per_pixel_turns_half_pi_per_quarter_height() {
        let height = 1000.0_f32;
        assert!((radians_per_pixel(height) * height - core::f32::consts::PI).abs() < 1e-5);
        assert_eq!(radians_per_pixel(0.0), 0.0);
    }
}