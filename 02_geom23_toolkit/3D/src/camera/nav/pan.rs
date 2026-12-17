// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视口平移。
//! 参数和返回：PanNav::drag(dx, dy, cam, viewport)。
//! 一般用法：按像素增量换算世界位移，与距离相关。
//! 用在案例：3D 案例

use geom23_core::math::Vec3;

use super::world_per_pixel;

/// 一次拖动对应的**世界位移**（相机与 target 都要加这个量）。
///
/// ```text
/// delta_world = -dx · world_per_px · right  +  dy · world_per_px · up
/// ```
///
/// 符号：鼠标往右拖（`dx > 0`），相机的 target 往左走，画面内容跟着手往右走；
/// 鼠标往下拖（`dy > 0`，屏幕坐标 Y 向下），target 往上走。这是「抓住画面拖」的语义。
///
/// `right` / `up` 必须来自**相机自身**（`OrbitNav::right/up`），不能用世界 X/Y：
/// 相机转到侧面时世界 X 在屏幕上是斜的，往右拖会变成往右上角走。
pub fn pan_offset(
    dx: f32,
    dy: f32,
    distance: f32,
    fov_y_rad: f32,
    viewport_height: f32,
    right: Vec3,
    up: Vec3,
) -> Vec3 {
    if !dx.is_finite() || !dy.is_finite() {
        return Vec3::ZERO;
    }
    let per_px = world_per_pixel(distance, fov_y_rad, viewport_height);
    if per_px == 0.0 {
        return Vec3::ZERO;
    }
    (-right * dx + up * dy) * per_px
}

/// 拖动累积器：把「绝对光标位置」变成「本帧增量」。
///
/// 只管状态，不做换算——换算在 [`pan_offset`] 里，唯一一份。
#[derive(Clone, Copy, Debug, Default)]
pub struct PanNav {
    drag_last: Option<(f32, f32)>,
}

impl PanNav {
    pub fn new() -> Self {
        Self::default()
    }

    /// 按下：记住起点，返回 `false` 表示坐标非法、本次拖动被忽略。
    pub fn begin(&mut self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        self.drag_last = Some((x, y));
        true
    }

    /// 移动：返回相对上一次的像素增量；未在拖动中时返回 `(0, 0)`。
    pub fn drag(&mut self, x: f32, y: f32) -> (f32, f32) {
        let Some((last_x, last_y)) = self.drag_last else {
            return (0.0, 0.0);
        };
        if !x.is_finite() || !y.is_finite() {
            return (0.0, 0.0);
        }
        self.drag_last = Some((x, y));
        (x - last_x, y - last_y)
    }

    /// 松开。
    pub fn end(&mut self) {
        self.drag_last = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.drag_last.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_render::camera::DEFAULT_FOV_Y;

    #[test]
    fn full_height_drag_moves_one_screen_of_world() {
        let offset = pan_offset(0.0, 800.0, 10.0, DEFAULT_FOV_Y, 800.0, Vec3::X, Vec3::Y);
        let world_height = 2.0 * 10.0 * (DEFAULT_FOV_Y * 0.5).tan();
        assert!((offset.length() - world_height).abs() < 1e-4);
        // 往下拖，target 往上。
        assert!(offset.dot(Vec3::Y) > 0.0);
    }

    #[test]
    fn horizontal_drag_uses_camera_right_and_flips_sign() {
        let right = Vec3::new(0.0, 0.0, 1.0);
        let offset = pan_offset(50.0, 0.0, 5.0, DEFAULT_FOV_Y, 600.0, right, Vec3::Y);
        assert!(offset.dot(right) < 0.0);
        assert!((offset.dot(Vec3::Y)).abs() < 1e-6);
    }

    #[test]
    fn zero_viewport_or_nan_yields_zero() {
        assert_eq!(pan_offset(10.0, 10.0, 5.0, DEFAULT_FOV_Y, 0.0, Vec3::X, Vec3::Y), Vec3::ZERO);
        assert_eq!(pan_offset(f32::NAN, 0.0, 5.0, DEFAULT_FOV_Y, 600.0, Vec3::X, Vec3::Y), Vec3::ZERO);
    }

    #[test]
    fn pan_nav_turns_positions_into_deltas() {
        let mut nav = PanNav::new();
        assert!(!nav.is_dragging());
        assert_eq!(nav.drag(10.0, 10.0), (0.0, 0.0));

        assert!(nav.begin(100.0, 100.0));
        assert!(nav.is_dragging());
        assert_eq!(nav.drag(130.0, 90.0), (30.0, -10.0));
        assert_eq!(nav.drag(130.0, 90.0), (0.0, 0.0));

        nav.end();
        assert!(!nav.is_dragging());
        assert_eq!(nav.drag(200.0, 200.0), (0.0, 0.0));
    }

    #[test]
    fn pan_nav_rejects_non_finite_begin() {
        let mut nav = PanNav::new();
        assert!(!nav.begin(f32::NAN, 0.0));
        assert!(!nav.is_dragging());
    }
}
