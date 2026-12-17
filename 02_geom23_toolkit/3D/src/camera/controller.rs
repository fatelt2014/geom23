// USD 符合性待核：未过契约 §21 三闸
//! 是什么：相机控制器：手势到相机状态的一次调用。
//! 参数和返回：输入像素增量，输出相机变化；模式为轨道或飞行。
//! 一般用法：调用方只管把事件增量交给它。
//! 用在案例：3D 案例 的拖拽旋转

use geom23_core::math::{Perspective, Vec3};
use geom23_render::camera::{DEFAULT_FOV_Y, DEFAULT_ZFAR, DEFAULT_ZNEAR};
use geom23_render::Camera;

use super::nav::OrbitNav;
use super::nav::VerticalDrag;
use super::nav::{NavPrefs, Sense};

// Toolkit-3d：轨道相机的「一次操作 + 调用方边界」（状态定义仍在 `camera::nav::orbit`）。

/// 轨道相机的操作边界。全部由调用方给：本类型没有默认值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitLimits {
    /// 俯仰绝对值上限（弧度）。`OrbitNav` 的脸面默认是 ±89°，这里按应用口味夹。
    pub pitch_limit_rad: f32,
    /// 最近距离（米）。
    pub distance_min: f32,
    /// 最远距离（米）。
    pub distance_max: f32,
}

impl OrbitLimits {
    pub const fn new(pitch_limit_rad: f32, distance_min: f32, distance_max: f32) -> Self {
        Self {
            pitch_limit_rad,
            distance_min,
            distance_max,
        }
    }

    /// 边界本身是否可用：俯仰限为正且有限、距离区间有限且 `min <= max`。
    pub fn is_valid(&self) -> bool {
        self.pitch_limit_rad.is_finite()
            && self.pitch_limit_rad > 0.0
            && self.distance_min.is_finite()
            && self.distance_max.is_finite()
            && self.distance_min > 0.0
            && self.distance_min <= self.distance_max
    }
}

/// 轨道相机控制器：持有一个 `OrbitNav`，外加调用方给的边界。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitController {
    nav: OrbitNav,
    limits: OrbitLimits,
}

impl OrbitController {
    /// 用现成的 `OrbitNav` 与边界构造。边界非法时退化成「不夹」：
    /// 俯仰取 `OrbitNav` 自己的 ±89°，距离区间取 `nav` 当前值的两侧无穷——
    /// 宁可少夹一层，也不 panic（相机状态不该因为一个配置数字非法而崩）。
    pub fn new(nav: OrbitNav, limits: OrbitLimits) -> Self {
        let limits = if limits.is_valid() {
            limits
        } else {
            OrbitLimits::new(
                super::nav::orbit::PITCH_LIMIT_RAD,
                f32::MIN_POSITIVE,
                f32::MAX,
            )
        };
        let mut me = Self { nav, limits };
        me.clamp();
        me
    }

    /// 从「枢轴 + 距离 + 两个角」构造（与案例初始化同一形状）。
    pub fn from_angles(
        target: Vec3,
        distance: f32,
        yaw: f32,
        pitch: f32,
        limits: OrbitLimits,
    ) -> Self {
        let mut nav = OrbitNav::new(target, distance);
        nav.set(target, distance, yaw, pitch);
        Self::new(nav, limits)
    }

    pub fn limits(&self) -> OrbitLimits {
        self.limits
    }

    /// 换边界并立刻重夹一次：设置面板改「能转多低 / 能靠近多远」走这里。
    ///
    /// 非法边界（见 [`OrbitLimits::is_valid`]）直接忽略，保留上一份——
    /// 面板上输入到一半的 `0` 不该把机位弹飞。
    pub fn set_limits(&mut self, limits: OrbitLimits) {
        if limits.is_valid() {
            self.limits = limits;
            self.clamp();
        }
    }

    /// 底层状态机（要用 `pan` / `dolly_to` 等未包装的操作时取它）。
    pub fn nav(&self) -> &OrbitNav {
        &self.nav
    }

    pub fn eye(&self) -> Vec3 {
        self.nav.eye()
    }

    pub fn target(&self) -> Vec3 {
        self.nav.target()
    }

    pub fn yaw(&self) -> f32 {
        self.nav.yaw()
    }

    pub fn pitch(&self) -> f32 {
        self.nav.pitch()
    }

    pub fn distance(&self) -> f32 {
        self.nav.distance()
    }

    /// 一次旋转拖动（像素增量）。灵敏度走 `nav::radians_per_pixel`（拖满高度 ≈ 180°），
    /// 改完立刻按调用方的 `pitch_limit_rad` 夹。
    pub fn rotate(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        self.nav.orbit(dx, dy, viewport_height);
        self.clamp();
    }

    /// 当前「上下拖」的方向偏好（各家软件不一样，见 [`VerticalDrag`]）。
    pub fn vertical_drag(&self) -> VerticalDrag {
        self.nav.vertical_drag()
    }

    /// 设置「上下拖」的方向偏好。用户偏好，不是代码常量：案例 / 设置面板 / 调试台都可以切，
    /// 切换只改之后怎么读 `dy`，不动机位当前那张快照。
    pub fn set_vertical_drag(&mut self, vertical: VerticalDrag) {
        self.nav.set_vertical_drag(vertical);
    }

    /// 在两档之间翻一次（绑一个键用）。
    pub fn toggle_vertical_drag(&mut self) -> VerticalDrag {
        let next = self.nav.vertical_drag().flipped();
        self.nav.set_vertical_drag(next);
        next
    }

    /// 整套五轴方向偏好（水平旋转 / 上下旋转 / 平移两轴 / 缩放）。
    pub fn prefs(&self) -> NavPrefs {
        self.nav.prefs()
    }

    /// 整体换一套方向偏好：面板 / 配置文件只跟这一个结构体打交道。
    pub fn set_prefs(&mut self, prefs: NavPrefs) {
        self.nav.set_prefs(prefs);
    }

    /// 旋转灵敏度：拖满视口高转多少弧度（默认 π）。
    pub fn turn_rad(&self) -> f32 {
        self.nav.turn_rad()
    }

    /// 设旋转灵敏度（拖满视口高的转角）。
    pub fn set_turn_rad(&mut self, turn_rad: f32) {
        self.nav.set_turn_rad(turn_rad);
    }

    /// 一次平移拖动（像素增量）：目标与相机一起平移，朝向与距离不变。
    ///
    /// 视场角用与 [`Self::camera`] 同一份 `DEFAULT_FOV_Y`，所以「屏幕上拖一格 = 内容移动一格」，
    /// 换成别的投影就会漂。改完按边界夹（target 不夹，只夹距离/俯仰）。
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        self.pan_at(DEFAULT_FOV_Y, dx, dy, viewport_height);
    }

    /// 同上，但视场角由调用方给：**必须与 [`Self::camera_at`] 用同一个 fov**，
    /// 否则「拖一格」和「看到一格」不是同一格（平移会漂）。
    pub fn pan_at(&mut self, fov_y_rad: f32, dx: f32, dy: f32, viewport_height: f32) {
        if !dx.is_finite() || !dy.is_finite() || viewport_height <= 0.0 {
            return;
        }
        self.nav.pan(dx, dy, fov_y_rad, viewport_height);
        self.clamp();
    }

    /// 只转 `yaw` 一个角（弧度增量）。自动旋转 / 脚本动画用：它们没有像素增量可给。
    pub fn turn_yaw(&mut self, radians: f32) {
        if !radians.is_finite() {
            return;
        }
        let (target, distance, yaw, pitch) = (
            self.nav.target(),
            self.nav.distance(),
            self.nav.yaw(),
            self.nav.pitch(),
        );
        self.nav.set(target, distance, yaw + radians, pitch);
    }

    /// 按**倍数**推拉：`factor < 1` 拉近、`> 1` 推远；改完按 `distance_min..=distance_max` 夹。
    ///
    /// 倍数由调用方算（滚轮一格对应多少倍是手感，见 `nav::dolly` 的步长说明）。
    /// 非有限或非正的倍数忽略，不把 `NaN` 写进相机。
    ///
    /// 方向由 `prefs().zoom` 决定：`Natural` = 倍数原样生效；`Inverted` 时取倒数
    /// （`1/factor`），所以「滚轮向前 = 靠近」变成「向前 = 远离」，而对称性不变。
    pub fn zoom_by(&mut self, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let factor = match self.nav.prefs().zoom {
            Sense::Natural => factor,
            Sense::Inverted => 1.0 / factor,
        };
        let (target, yaw, pitch) = (self.nav.target(), self.nav.yaw(), self.nav.pitch());
        self.nav
            .set(target, self.nav.distance() * factor, yaw, pitch);
        self.clamp();
    }

    /// 直接设状态（重置视角 / 脚本落位）：枢轴、距离、两个角一次给全，改完按边界夹。
    ///
    /// 「重置」只在这里有一份：散在键位分支里逐个改字段，迟早会出现「R 键只归位两个角、
    /// 距离还是上次的」这种半重置。
    pub fn set_state(&mut self, target: Vec3, distance: f32, yaw: f32, pitch: f32) {
        self.nav.set(target, distance, yaw, pitch);
        self.clamp();
    }

    /// 把当前状态夹回边界（`OrbitNav::set` 会顺手把角度卷到 `[-π, π]`）。
    /// 单独暴露是因为「改边界 / 外部直接改了 nav」之后需要重夹一次；
    /// `rotate` / `zoom_by` 内部已经调过，不必再调。
    pub fn clamp(&mut self) {
        let (target, distance, yaw, pitch) = (
            self.nav.target(),
            self.nav.distance(),
            self.nav.yaw(),
            self.nav.pitch(),
        );
        let distance = distance.clamp(self.limits.distance_min, self.limits.distance_max);
        let pitch = pitch.clamp(-self.limits.pitch_limit_rad, self.limits.pitch_limit_rad);
        self.nav.set(target, distance, yaw, pitch);
    }

    /// 拼一台 `render::Camera`（矩阵与投影的唯一定义在 `render` 侧）。
    ///
    /// 视场/远近平面取 `render::camera` 的默认值（与案例原来 `Camera::from_eye_target`
    /// 完全同一条路径）；要自定义投影时直接用 `nav().to_camera(&perspective)`。
    pub fn camera(&self, aspect: f32, up: Vec3) -> Camera {
        self.camera_at(DEFAULT_FOV_Y, aspect, up)
    }

    /// 同上，但垂直视场角由调用方给（案例 / 面板可调）；远近平面仍取默认。
    /// 平移要用同一个 fov 调 [`Self::pan_at`]，两处 fov 必须是一份值。
    pub fn camera_at(&self, fov_y_rad: f32, aspect: f32, up: Vec3) -> Camera {
        let perspective = Perspective::new(fov_y_rad, aspect, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        Camera::from_look_at(self.nav.eye(), self.nav.target(), up, &perspective)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 案例的口味：pitch ±1.4 rad、距离 2..16 m。**测试用它，SDK 不预设。**
    fn limits() -> OrbitLimits {
        OrbitLimits::new(1.4, 2.0, 16.0)
    }

    fn controller() -> OrbitController {
        OrbitController::from_angles(Vec3::new(0.0, 1.0, 0.0), 5.6, 0.6, 0.35, limits())
    }

    #[test]
    fn from_angles_sets_eye_like_spherical_coords() {
        let ctl = controller();
        assert!((ctl.target() - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-6);
        // `11` §二：`yaw` 自 `+X` 绕 `+Z` 正转、`pitch` 是仰角。
        let cp = 0.35_f32.cos();
        let expected = Vec3::new(
            5.6 * cp * 0.6_f32.cos(),
            5.6 * cp * 0.6_f32.sin() + 1.0,
            5.6 * 0.35_f32.sin(),
        );
        assert!((ctl.eye() - expected).length() < 1e-4, "eye={:?}", ctl.eye());
        // 枢轴仍被相机看住。
        let ndc = ctl
            .camera(4.0 / 3.0, Vec3::Z)
            .world_to_ndc(ctl.target())
            .unwrap();
        assert!(ndc.x.abs() < 1e-4 && ndc.y.abs() < 1e-4, "ndc={ndc:?}");
    }

    #[test]
    fn rotate_clamps_pitch_to_callers_limit_not_sdk_default() {
        let mut ctl = controller();
        let height = 600.0_f32;
        // 往上/下猛拖：夹在调用方的 1.4，而不是 OrbitNav 自己的 ±1.553。
        // 往上拖（`dy < 0`）= 相机下压（仰看），所以先撞的是 **−**1.4。
        ctl.rotate(0.0, -10_000.0, height);
        assert!((ctl.pitch() + 1.4).abs() < 1e-5, "pitch={}", ctl.pitch());
        ctl.rotate(0.0, 10_000.0, height);
        assert!((ctl.pitch() - 1.4).abs() < 1e-5, "pitch={}", ctl.pitch());
        // 视口高度为 0 / 非有限增量：不动。
        let before = ctl.pitch();
        ctl.rotate(f32::NAN, 1.0, height);
        ctl.rotate(1.0, 1.0, 0.0);
        assert_eq!(ctl.pitch(), before);
    }

    #[test]
    fn rotate_half_viewport_height_turns_a_quarter_turn() {
        // 灵敏度走 `nav::radians_per_pixel`：拖满高 ≈ π，半屏 = π/2。
        // 用 yaw 验（pitch 会先被 SDK 的 ±89° 夹住，验不到 90°）。
        let mut ctl = orbit_free_pitch();
        ctl.rotate(300.0, 0.0, 600.0);
        assert!(
            (ctl.yaw() + core::f32::consts::FRAC_PI_2).abs() < 1e-4,
            "yaw={}",
            ctl.yaw()
        );
    }

    fn orbit_free_pitch() -> OrbitController {
        OrbitController::from_angles(
            Vec3::ZERO,
            5.0,
            0.0,
            0.0,
            OrbitLimits::new(1.6, 1.0, 100.0),
        )
    }

    #[test]
    fn zoom_by_clamps_distance_into_callers_range() {
        let mut ctl = controller();
        // 连续拉近：落到 2.0 为止，不会变成 0。
        for _ in 0..40 {
            ctl.zoom_by(0.9);
        }
        assert!((ctl.distance() - 2.0).abs() < 1e-5, "distance={}", ctl.distance());
        // 连续推远：落到 16.0 为止。
        for _ in 0..80 {
            ctl.zoom_by(1.1);
        }
        assert!((ctl.distance() - 16.0).abs() < 1e-5, "distance={}", ctl.distance());
        // 非法倍数忽略。
        let before = ctl.distance();
        ctl.zoom_by(f32::NAN);
        ctl.zoom_by(0.0);
        ctl.zoom_by(-1.0);
        assert_eq!(ctl.distance(), before);
    }

    #[test]
    fn turn_yaw_rotates_only_the_horizontal_angle() {
        let mut ctl = orbit_free_pitch();
        let (eye0, distance0, pitch0) = (ctl.eye(), ctl.distance(), ctl.pitch());
        ctl.turn_yaw(0.5);
        assert!((ctl.distance() - distance0).abs() < 1e-6);
        assert!((ctl.pitch() - pitch0).abs() < 1e-6);
        // yaw 变了 → 眼睛换了位置，但到枢轴的距离不变。
        assert!((ctl.eye() - eye0).length() > 1e-3);
        assert!(((ctl.eye() - ctl.target()).length() - distance0).abs() < 1e-4);
        ctl.turn_yaw(f32::NAN);
        assert!((ctl.distance() - distance0).abs() < 1e-6);
    }

    #[test]
    fn invalid_limits_fall_back_without_panicking() {
        for bad in [
            OrbitLimits::new(f32::NAN, 1.0, 10.0),
            OrbitLimits::new(1.0, 10.0, 1.0),
            OrbitLimits::new(1.0, 0.0, 10.0),
            OrbitLimits::new(1.0, f32::NEG_INFINITY, 10.0),
        ] {
            assert!(!bad.is_valid());
            let ctl = OrbitController::new(OrbitNav::new(Vec3::ZERO, 5.0), bad);
            assert!(ctl.eye().is_finite());
            assert!(ctl.limits().is_valid(), "退化后的边界必须自洽");
        }
    }

    #[test]
    fn camera_matches_from_eye_target_defaults() {
        let ctl = controller();
        let camera = ctl.camera(4.0 / 3.0, Vec3::Y);
        let same = Camera::from_eye_target(ctl.eye(), ctl.target(), Vec3::Y, 4.0 / 3.0);
        assert!((camera.eye() - same.eye()).length() < 1e-6);
        assert!((camera.eye() - ctl.eye()).length() < 1e-6);
        // 两者的视锥同口径：枢轴投影到同一个 NDC。
        let a = camera.world_to_ndc(ctl.target()).unwrap();
        let b = same.world_to_ndc(ctl.target()).unwrap();
        assert!((a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6);
    }
}
