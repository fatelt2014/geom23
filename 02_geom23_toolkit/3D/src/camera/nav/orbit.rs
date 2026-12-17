// USD 符合性待核：未过契约 §21 三闸
//! 是什么：轨道旋转。
//! 参数和返回：OrbitNav 的 drag、eye_position、set_view。
//! 一般用法：绕目标点转，含极角限制。
//! 用在案例：3D 案例
//! 公式：eye = target + r·(cosφ·cosθ, cosφ·sinθ, sinφ)；φ = clamp(φ, φmin, φmax)
//! 符号：target 轨道中心；r 距离；θ 方位角（自 `+X` 绕 `+Z` 正转）；φ 仰角（自 `XY` 平面向 `+Z` 为正）
//! 核心思想：球坐标绕目标点公转；俯仰做限位，避免极点处视图矩阵退化；拖拽像素量按灵敏度换算成角度增量，与分辨率无关

use core::f32::consts::PI;

use geom23_core::math::{Perspective, Vec3};
use geom23_render::Camera;

use super::dolly::{self, MAX_DISTANCE, MIN_DISTANCE};
use super::pan;
use super::prefs::NavPrefs;
use super::radians_per_pixel_turn;

/// 俯仰上限：89°。留 1° 余量让视图矩阵始终良态（见模块头）。
pub const PITCH_LIMIT_RAD: f32 = 1.553_343;
/// 距离小于这个值时视为「相机在 target 上」，反解角度无意义。
const MIN_RESOLVABLE_DISTANCE: f32 = 1.0e-6;

/// 竖直拖动的方向约定：**各家软件不一样，所以这是用户偏好，不是真理**。
///
/// 3ds Max / Maya / Unity / Blender / 草图大师 / 各家 CAD 的「上下拖」约定分成两派，
/// 而且同一个软件改版也可能改。所以这里**不钉死**，只给一个默认档 + 一个切换口：
/// 谁觉得别扭就翻一次，翻的是配置，不是代码。
///
/// 变体名直接描述**相机怎么动**，不描述抽象的前后——「前 / 后」在不同人嘴里正好相反，
/// 而「相机抬高 / 下压」在屏幕上没有歧义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VerticalDrag {
    /// 往上拖 = **相机往下压**（pitch 变小、仰看），往下拖 = 相机抬起（俯看）。
    ///
    /// 默认档，口径来自用户：**往上拖 = 物体向后倒**（看到的是它底面那一侧），
    /// 等价于把相机压到它下面去。
    #[default]
    UpLowersCamera,
    /// 往上拖 = **相机抬起**（pitch 变大、俯看），往下拖 = 相机下压（仰看）。
    UpRaisesCamera,
}

impl VerticalDrag {
    /// `pitch` 增量相对 `dy` 的符号：屏幕 `y` 向下（往下拖为正）。
    pub const fn sign(self) -> f32 {
        match self {
            // 往上拖（`dy < 0`）× `+1` ⇒ `pitch` 变小 ⇒ 相机下压。
            VerticalDrag::UpLowersCamera => 1.0,
            VerticalDrag::UpRaisesCamera => -1.0,
        }
    }

    /// 另一档（切换用）。
    pub const fn flipped(self) -> Self {
        match self {
            VerticalDrag::UpLowersCamera => VerticalDrag::UpRaisesCamera,
            VerticalDrag::UpRaisesCamera => VerticalDrag::UpLowersCamera,
        }
    }

    /// 面板 / 启动日志上的读数。
    pub const fn label(self) -> &'static str {
        match self {
            VerticalDrag::UpLowersCamera => "往上拖=相机下压（仰看）",
            VerticalDrag::UpRaisesCamera => "往上拖=相机抬起（俯看）",
        }
    }
}

/// 轨道相机状态：绕 `target` 的球面坐标。
///
/// 位置由 `target + distance × (cos pitch · cos yaw, cos pitch · sin yaw, sin pitch)` 算出，
/// 相机永远看向 `target`，`up` 恒为世界 `+Z`。
// 方向与符号约定（`11` §一、§二）：`yaw` 绕**世界上方向 `+Z`** 正转（`0° = +X`、`90° = +Y`）、
// `pitch` 是仰角；`up` 写死在世界轴，不在相机空间翻（`11` §七「禁止在相机/投影里改 up」）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitNav {
    target: Vec3,
    distance: f32,
    yaw: f32,
    pitch: f32,
    /// 五轴的方向偏好（`NavPrefs`）：状态里带着，切换不必重建相机。
    prefs: NavPrefs,
    /// 旋转灵敏度：拖满视口高转多少弧度（默认 π = 180°）。
    turn_rad: f32,
}

impl OrbitNav {
    /// 从 target 与距离构造，角度归零（Front 视图）。
    pub fn new(target: Vec3, distance: f32) -> Self {
        Self {
            target,
            distance: clamp_distance(distance),
            yaw: 0.0,
            pitch: 0.0,
            prefs: NavPrefs::NATURAL,
            turn_rad: PI,
        }
    }

    /// 从眼睛位置反解。`eye == target` 时角度归零、距离落到下限（不产生 NaN）。
    pub fn from_eye(eye: Vec3, target: Vec3) -> Self {
        let delta = eye - target;
        let distance = delta.length();
        if !distance.is_finite() || distance < MIN_RESOLVABLE_DISTANCE {
            return Self::new(target, MIN_DISTANCE);
        }
        Self {
            target,
            distance: clamp_distance(distance),
            yaw: wrap_angle(delta.y.atan2(delta.x)),
            pitch: (delta.z / distance).clamp(-1.0, 1.0).asin().clamp(-PITCH_LIMIT_RAD, PITCH_LIMIT_RAD),
            prefs: NavPrefs::NATURAL,
            turn_rad: PI,
        }
    }

    pub fn target(&self) -> Vec3 {
        self.target
    }

    pub fn distance(&self) -> f32 {
        self.distance
    }

    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// 一次旋转拖动（像素增量）。`yaw ∓ dx/h·turn`、`pitch ± dy/h·turn`，pitch 夹在 ±89°。
    ///
    /// 两个符号都**不在这里钉死**，由 [`OrbitNav::prefs`] 决定：`prefs.yaw` 管水平、
    /// `prefs.vertical` 管上下（默认「往上拖 = 向后旋转（相机抬高、俯视）」）。
    /// 灵敏度 `prefs` 之外还有 [`OrbitNav::turn_rad`]（拖满视口高转多少度）。
    /// 唯一的要求：**符号只在这一处生效**，调用处不许再翻 `dx` / `dy`。
    pub fn orbit(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let per_px = radians_per_pixel_turn(viewport_height, self.turn_rad);
        if per_px == 0.0 {
            return;
        }
        self.yaw = wrap_angle(self.yaw - dx * per_px * self.prefs.yaw.sign());
        let d_pitch = dy * per_px * self.prefs.vertical.sign();
        self.pitch = (self.pitch + d_pitch).clamp(-PITCH_LIMIT_RAD, PITCH_LIMIT_RAD);
    }

    /// 整套方向偏好。
    pub fn prefs(&self) -> NavPrefs {
        self.prefs
    }

    /// 换一整套方向偏好（不动机位本身，只改之后怎么解读增量）。
    pub fn set_prefs(&mut self, prefs: NavPrefs) {
        self.prefs = prefs;
    }

    /// 旋转灵敏度：拖满视口高转多少弧度。
    pub fn turn_rad(&self) -> f32 {
        self.turn_rad
    }

    /// 设旋转灵敏度（`0` / `NaN` 视为非法，忽略）。
    pub fn set_turn_rad(&mut self, turn_rad: f32) {
        if turn_rad.is_finite() && turn_rad != 0.0 {
            self.turn_rad = turn_rad.abs();
        }
    }

    /// 当前上下拖动的方向偏好（等价 `prefs().vertical`，留一个短名字）。
    pub fn vertical_drag(&self) -> VerticalDrag {
        self.prefs.vertical
    }

    /// 切换上下拖动的方向偏好。
    pub fn set_vertical_drag(&mut self, vertical: VerticalDrag) {
        self.prefs.vertical = vertical;
    }

    /// 一次平移拖动（像素增量）。**target 与相机同时移动**，距离与朝向不变。
    ///
    /// 两轴符号分别由 `prefs.pan_x` / `prefs.pan_y` 决定（默认「抓住画面拖」）。
    pub fn pan(&mut self, dx: f32, dy: f32, fov_y_rad: f32, viewport_height: f32) {
        let (dx, dy) = (dx * self.prefs.pan_x.sign(), dy * self.prefs.pan_y.sign());
        let offset = pan::pan_offset(dx, dy, self.distance, fov_y_rad, viewport_height, self.right(), self.up());
        self.target += offset;
    }

    /// 推拉若干档（`distance *= 0.9^steps`，可在锚点上做）。
    ///
    /// 方向由 `prefs.zoom` 决定：`Natural` = 正 `steps` 靠近。
    pub fn dolly(&mut self, steps: f32) {
        self.distance = dolly::distance_after(self.distance, steps * self.prefs.zoom.sign());
    }

    /// 以 `anchor`（光标射线命中点）为锚推拉：target 朝锚点走，锚点在屏幕上尽量不动。
    pub fn dolly_to(&mut self, anchor: Vec3, steps: f32) {
        dolly::zoom_toward(&mut self.target, &mut self.distance, anchor, steps * self.prefs.zoom.sign());
    }

    /// 眼睛位置。
    pub fn eye(&self) -> Vec3 {
        self.target + self.direction_from_target() * self.distance
    }

    /// 视线方向（单位向量，指向 target）。
    pub fn forward(&self) -> Vec3 {
        -self.direction_from_target()
    }

    /// 相机右方向（世界 `+Z` 为 up 求出）。
    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Z).try_normalized().unwrap_or(Vec3::Y)
    }

    /// 相机上方向。
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).try_normalized().unwrap_or(Vec3::Z)
    }

    /// 拼一个 `render::Camera`（矩阵与视锥的唯一定义在那一侧）。
    pub fn to_camera(&self, perspective: &Perspective) -> Camera {
        Camera::from_look_at(self.eye(), self.target, Vec3::Z, perspective)
    }

    /// 直接设状态（重置视角、案例初始化用）。非法值按同一套规则夹紧。
    pub fn set(&mut self, target: Vec3, distance: f32, yaw: f32, pitch: f32) {
        self.target = target;
        self.distance = clamp_distance(distance);
        self.yaw = wrap_angle(yaw);
        self.pitch = pitch.clamp(-PITCH_LIMIT_RAD, PITCH_LIMIT_RAD);
    }

    /// target → eye 的单位方向。
    fn direction_from_target(&self) -> Vec3 {
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        Vec3::new(cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch)
    }
}

fn clamp_distance(distance: f32) -> f32 {
    if distance.is_finite() {
        distance.clamp(MIN_DISTANCE, MAX_DISTANCE)
    } else {
        MIN_DISTANCE
    }
}

/// 把角度卷到 `[-π, π]`，`yaw` 拖多圈也不会累积成很大的数。
fn wrap_angle(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let two_pi = 2.0 * PI;
    let mut a = angle % two_pi;
    if a > PI {
        a -= two_pi;
    } else if a < -PI {
        a += two_pi;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_render::camera::DEFAULT_FOV_Y;

    fn nav() -> OrbitNav {
        OrbitNav::new(Vec3::ZERO, 5.0)
    }

    fn perspective() -> Perspective {
        Perspective::new(DEFAULT_FOV_Y, 16.0 / 9.0, 0.1, 1000.0)
    }

    #[test]
    fn front_view_looks_down_negative_x() {
        // `11` §二：`yaw = 0` 落在 `+X` 轴上，视线指向 `−X`，屏幕右是 `+Y`、上是 `+Z`。
        let nav = nav();
        assert!((nav.eye() - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-6, "eye={:?}", nav.eye());
        assert!((nav.forward() - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-6);
        assert!((nav.right() - Vec3::Y).length() < 1e-6);
        assert!((nav.up() - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn from_eye_round_trips() {
        let eye = Vec3::new(3.0, 4.0, 5.0);
        let target = Vec3::new(1.0, -1.0, 2.0);
        let nav = OrbitNav::from_eye(eye, target);
        assert!((nav.eye() - eye).length() < 1e-4, "eye={:?}", nav.eye());
        assert!((nav.distance() - (eye - target).length()).abs() < 1e-4);
    }

    #[test]
    fn from_eye_degenerate_does_not_produce_nan() {
        let nav = OrbitNav::from_eye(Vec3::ZERO, Vec3::ZERO);
        assert!(nav.eye().is_finite() && nav.yaw().is_finite() && nav.pitch().is_finite());
        assert_eq!(nav.distance(), MIN_DISTANCE);
    }

    #[test]
    fn orbit_half_viewport_height_turns_quarter_turn() {
        let mut nav = nav();
        // 往上拖（`dy < 0`）= 物体向后倒 = 相机下压（仰看）：pitch 变小，到 −89° 夹住。
        nav.orbit(0.0, -400.0, 800.0);
        assert!((nav.pitch() + PI * 0.5).abs() < 1e-5 || (nav.pitch() + PITCH_LIMIT_RAD).abs() < 1e-5);
        // 夹紧后不会到 −90°。
        assert!(nav.pitch().abs() <= PITCH_LIMIT_RAD);
    }

    #[test]
    fn orbit_clamps_pitch_and_wraps_yaw() {
        let mut nav = nav();
        for _ in 0..20 {
            // 往上拖 → 相机下压 → 撞 −89°。
            nav.orbit(0.0, -400.0, 800.0);
        }
        assert!((nav.pitch() + PITCH_LIMIT_RAD).abs() < 1e-6);
        for _ in 0..20 {
            nav.orbit(0.0, 400.0, 800.0);
        }
        assert!((nav.pitch() - PITCH_LIMIT_RAD).abs() < 1e-6);

        nav.orbit(10_000.0, 0.0, 800.0);
        assert!(nav.yaw() >= -PI && nav.yaw() <= PI);
    }

    #[test]
    fn pan_moves_target_and_eye_together() {
        let mut nav = OrbitNav::from_eye(Vec3::new(0.0, 1.0, 5.0), Vec3::ZERO);
        let (target0, eye0, distance0, forward0) = (nav.target(), nav.eye(), nav.distance(), nav.forward());
        nav.pan(100.0, 0.0, DEFAULT_FOV_Y, 800.0);
        let moved_target = nav.target() - target0;
        let moved_eye = nav.eye() - eye0;
        assert!((moved_target - moved_eye).length() < 1e-5);
        assert!(moved_target.length() > 0.0);
        assert!((nav.distance() - distance0).abs() < 1e-6);
        assert!((nav.forward() - forward0).length() < 1e-6);
        // 往右拖，target 往左走（画面跟着手走）。
        assert!(moved_target.dot(nav.right()) < 0.0);
    }

    #[test]
    fn pan_is_one_viewport_height_per_full_height_drag() {
        let mut nav = OrbitNav::new(Vec3::ZERO, 10.0);
        let height = 800.0_f32;
        nav.pan(0.0, height, DEFAULT_FOV_Y, height);
        let world_height = 2.0 * 10.0 * (DEFAULT_FOV_Y * 0.5).tan();
        assert!((nav.target().length() - world_height).abs() < 1e-4, "moved {}", nav.target().length());
    }

    #[test]
    fn dolly_uses_logarithmic_steps_and_clamps() {
        let mut nav = OrbitNav::new(Vec3::ZERO, 10.0);
        nav.dolly(1.0);
        assert!((nav.distance() - 9.0).abs() < 1e-5);
        nav.dolly(-1.0);
        assert!((nav.distance() - 10.0).abs() < 1e-4);

        nav.dolly(-1.0e4);
        assert_eq!(nav.distance(), MAX_DISTANCE);
        nav.dolly(1.0e4);
        assert_eq!(nav.distance(), MIN_DISTANCE);
    }

    #[test]
    fn dolly_to_anchor_pulls_target_toward_it() {
        let mut nav = OrbitNav::new(Vec3::ZERO, 10.0);
        let anchor = Vec3::new(0.0, 0.0, 4.0);
        let before = nav.target().distance(anchor);
        nav.dolly_to(anchor, 1.0);
        assert!(nav.distance() < 10.0);
        // target 朝锚点走了一档（10%）的距离：先算到锚点的距离，再看它变短。
        assert!(nav.target().distance(anchor) < before - 0.3, "target={:?}", nav.target());
        assert!((nav.target() - anchor * 0.1).length() < 1e-4);
    }

    #[test]
    fn to_camera_centers_target() {
        let nav = OrbitNav::from_eye(Vec3::new(2.0, 3.0, 6.0), Vec3::new(-1.0, 0.5, 0.0));
        let camera = nav.to_camera(&perspective());
        assert!((camera.eye() - nav.eye()).length() < 1e-5);
        let ndc = camera.world_to_ndc(nav.target()).unwrap();
        assert!(ndc.x.abs() < 1e-4 && ndc.y.abs() < 1e-4, "ndc={ndc:?}");
    }

    #[test]
    fn set_clamps_everything() {
        let mut nav = nav();
        nav.set(Vec3::X, f32::NAN, 9.0 * PI, 3.0);
        assert!(nav.distance() >= MIN_DISTANCE);
        assert!(nav.yaw() >= -PI && nav.yaw() <= PI);
        assert!((nav.pitch() - PITCH_LIMIT_RAD).abs() < 1e-6);
    }

    /// 每一个轴翻过来都要真的反过来：方向是配置，不是常量。
    #[test]
    fn prefs_flip_every_axis() {
        // 水平旋转。
        let (mut a, mut b) = (nav(), nav());
        a.orbit(100.0, 0.0, 800.0);
        b.set_prefs(b.prefs().all_flipped());
        b.orbit(100.0, 0.0, 800.0);
        assert!((a.yaw() + b.yaw()).abs() < 1e-5, "{} vs {}", a.yaw(), b.yaw());

        // 上下旋转。
        let (mut a, mut b) = (nav(), nav());
        a.orbit(0.0, -100.0, 800.0);
        b.set_prefs(b.prefs().all_flipped());
        b.orbit(0.0, -100.0, 800.0);
        assert!((a.pitch() + b.pitch()).abs() < 1e-5, "{} vs {}", a.pitch(), b.pitch());

        // 平移两轴。
        let (mut a, mut b) = (nav(), nav());
        a.pan(60.0, 40.0, DEFAULT_FOV_Y, 800.0);
        b.set_prefs(b.prefs().all_flipped());
        b.pan(60.0, 40.0, DEFAULT_FOV_Y, 800.0);
        assert!((a.target() + b.target()).length() < 1e-5, "{:?} vs {:?}", a.target(), b.target());

        // 缩放：同一 symbol 一个靠近、一个远离。
        let (mut a, mut b) = (nav(), nav());
        a.dolly(1.0);
        b.set_prefs(b.prefs().all_flipped());
        b.dolly(1.0);
        assert!(a.distance() < 5.0 && b.distance() > 5.0, "{} / {}", a.distance(), b.distance());
    }

    /// 灵敏度也是参数：拖满一屏转多少度由 `turn_rad` 决定，默认 180°。
    #[test]
    fn turn_rad_scales_the_drag() {
        let mut nav = nav();
        assert!((nav.turn_rad() - PI).abs() < 1e-6);
        // 用 45°（在 ±89° 限位以内）验证「拖满一屏 = turn」：90° 会先撞限位，
        // 那验的是 clamp 而不是灵敏度。往上拖 ⇒ 相机下压 ⇒ pitch 变负。
        nav.set_turn_rad(PI * 0.25);
        nav.orbit(0.0, -800.0, 800.0);
        assert!((nav.pitch() + PI * 0.25).abs() < 1e-4, "pitch={}", nav.pitch());

        // 90° 那一档：拖满一屏到头，被限位夹在 −89°，不是 −90°。
        nav.set_turn_rad(PI * 0.5);
        nav.set(Vec3::ZERO, 5.0, 0.0, 0.0);
        nav.orbit(0.0, -800.0, 800.0);
        assert!((nav.pitch() + PITCH_LIMIT_RAD).abs() < 1e-5, "pitch={}", nav.pitch());

        nav.set_turn_rad(f32::NAN); // 非法值忽略，保留上一档
        assert!((nav.turn_rad() - PI * 0.5).abs() < 1e-6);
    }
}
