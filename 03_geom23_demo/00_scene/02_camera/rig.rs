// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::02_camera::rig` —— **相机视窗操作**：左键旋转、右键平移、滚轮前后。
//!
//! 是什么：所有相机共用的一份导航。绑定与限位只有这里一处，案例只把「按下 / 移动 / 滚轮」的
//!   增量交给它，自己不留 `yaw` / `pitch` / `distance` 三个字段（
//!   案例不许第二份导航，与「案例里不许写第二份灯」并列）。
//! 参数和返回：[`Rig::new`] 给枢轴 / 距离 / 两个角 / 边界；`begin` / `drag_to` / `end` / `wheel`
//!   吃鼠标增量并返回「机位变了没」；`camera(aspect)` 交 SDK 相机；`shot()` 交出静态机位快照。
//!   全部可调参数收在 [`RigParams`] 里，**每个都有 get / set 一对**
//!   （见 [`Rig::params`] / [`Rig::set_params`] 与逐项 getter / setter）。
//! 一般用法：
//! ```ignore
//! // 壳里：事件 → 语义
//! MouseButton::Left  => rig.begin(Drag::Rotate, cursor_pt),
//! MouseButton::Right => rig.begin(Drag::Pan, cursor_pt),
//! MouseEvent::Moved { x_pt, y_pt, .. } => { rig.drag_to((x_pt, y_pt), viewport_h_pt); }
//! MouseEvent::Wheel { dy, lines, .. } => { rig.wheel(if lines { dy } else { dy / 120.0 }); }
//!
//! // 面板 / 配置文件：整份读、整份写
//! let p = rig.params();          // 几何 + 限位 + 手感 + 投影 + 方向
//! rig.set_params(p);             // 一次写回（内部会按新限位重夹）
//! ```
//! 边界：**不吃事件**（DPI 换算、面板命中、按住状态都在壳里）；不做拾取（`handler::pick`）；
//!   导出 / 帧动画用 [`Shot`]，不用本类型——导出没有鼠标。
//!
//! 数学全在 `geom23_3d::camera::{nav, controller}`，本文件只钉三件事：哪个键做什么、
//! 一格滚轮走多远、拖到边界怎么办。**这三件事里的每个数字都是参数**，不许在实现里写死：
//! 手感（灵敏度 / 滚轮步长）、投影（视场）、限位、方向（五轴）都能被案例、面板、配置文件改。

use geom23_core::math::{Lens, Mat4, Vec3, DEFAULT_LENS, DEFAULT_V_APERTURE};
use geom23_3d::camera::controller::{OrbitController, OrbitLimits};
use geom23_3d::camera::nav::orbit::VerticalDrag;
use geom23_3d::camera::nav::NavPrefs;
use geom23_render::camera::DEFAULT_FOV_Y;
use geom23_render::Camera;
use geom23_usd::{Animated, CameraAsset, Projection, ScenePath, Xform, XformOp};

use super::{Shot, UP};

/// 一次拖拽的语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    /// 左键：绕枢轴旋转（改 yaw / pitch，距离不变）。
    Rotate,
    /// 右键：平移枢轴与相机（改 target，朝向与距离不变）。
    Pan,
}

/// 默认旋转灵敏度：拖满视口高转 180°（与 SDK `radians_per_pixel` 同一口径）。
pub const DEFAULT_TURN_DEG: f32 = 180.0;

/// 默认滚轮步长（指数）：一格 ≈ 0.89 倍。
///
/// 手感口径：往前滚 = 靠近，往后滚 = 退远（`exp(-0.12 · 格数)`，正数靠近）；
/// 与 `02_post` / `01_light` 的历史手感一致。**方向**归 [`NavPrefs::zoom`]，
/// 这里只是步长。
pub const DEFAULT_WHEEL_STEP: f32 = -0.12;

/// 一份**完整**的相机参数：几何 + 限位 + 手感 + 投影 + 方向。
///
/// 为什么是一整份而不是十来个小参数：面板要读一屏、存盘要存一屏、案例初始化要写一屏。
/// 拆成散参数之后，每加一个「手感」开关就要改所有签名和所有调用处，而且很容易漏掉某处
/// 保持默认——这正是「案例里偷偷写死一个数」的来源。
///
/// 五个组分别是：
/// 1. **几何**（这一刻机位在哪）：`pivot` / `distance` / `yaw_deg` / `pitch_deg`。
/// 2. **限位**（能走到哪）：`pitch_limit_deg` / `distance_min` / `distance_max`。
/// 3. **手感**（一格动作走多远）：`turn_deg`（拖满屏转多少度）/ `wheel_step`（滚轮指数）。
/// 4. **投影**：`fov_y_deg`（垂直视场；平移与出图共用这一份，否则「拖一格≠看一格」）。
/// 5. **方向**（各家软件不一样，见 [`NavPrefs`]）：水平旋转 / 上下旋转 / 平移两轴 / 缩放。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigParams {
    /// 枢轴（相机看住的那一点，米）。
    pub pivot: Vec3,
    /// 眼睛到枢轴的距离（米）。
    pub distance: f32,
    /// 水平角（度，绕 `+Z`；`0` = 从 `+X` 方向看）。
    pub yaw_deg: f32,
    /// 俯仰角（度，向上为正）。
    pub pitch_deg: f32,
    /// 俯仰绝对值上限（度）。
    pub pitch_limit_deg: f32,
    /// 最近距离（米）。
    pub distance_min: f32,
    /// 最远距离（米）。
    pub distance_max: f32,
    /// 旋转灵敏度：拖满视口高转多少度。
    pub turn_deg: f32,
    /// 滚轮一格对应的推拉指数（负 = 往前滚靠近）。
    pub wheel_step: f32,
    /// 垂直视场角（度）。
    pub fov_y_deg: f32,
    /// 五轴方向偏好。
    pub prefs: NavPrefs,
}

impl RigParams {
    /// 用「几何 + 限位」建一份，其余取默认（手感 / 投影 / 方向都是标准档）。
    pub fn new(pivot: Vec3, distance: f32, yaw_deg: f32, pitch_deg: f32, limits: OrbitLimits) -> Self {
        Self {
            pivot,
            distance,
            yaw_deg,
            pitch_deg,
            pitch_limit_deg: limits.pitch_limit_rad.to_degrees(),
            distance_min: limits.distance_min,
            distance_max: limits.distance_max,
            turn_deg: DEFAULT_TURN_DEG,
            wheel_step: DEFAULT_WHEEL_STEP,
            fov_y_deg: DEFAULT_FOV_Y.to_degrees(),
            prefs: NavPrefs::NATURAL,
        }
    }

    /// 限位部分（转成 SDK 的形状）。非法值在 Controller 侧会被拒绝，不会 panic。
    pub fn limits(&self) -> OrbitLimits {
        OrbitLimits::new(
            self.pitch_limit_deg.to_radians(),
            self.distance_min,
            self.distance_max,
        )
    }

    /// 垂直视场（弧度）。
    pub fn fov_y_rad(&self) -> f32 {
        self.fov_y_deg.to_radians()
    }

    /// 一行读数：日志 / 面板 / 验收用（顺序：几何 / 限位 / 手感 / 投影 / 方向）。
    pub fn summary(&self) -> String {
        format!(
            "枢轴 {:?} · 距离 {:.3} m · yaw {:.1}° / pitch {:.1}°\n\
             限位 pitch ±{:.1}° · 距离 {:.2}..{:.2} m\n\
             手感 拖满屏 {:.0}° / 滚轮一格 {}\n\
             投影 fov {:.1}°（垂直）\n\
             方向 {}",
            self.pivot,
            self.distance,
            self.yaw_deg,
            self.pitch_deg,
            self.pitch_limit_deg,
            self.distance_min,
            self.distance_max,
            self.turn_deg,
            self.wheel_step,
            self.fov_y_deg,
            self.prefs.summary()
        )
    }
}

impl Default for RigParams {
    /// 「什么都没有」时的一份：原点、3 m、正前方、±89°、0.1..1000 m。
    ///
    /// 案例应当用 [`RigParams::new`] 给自己的几何；这一份只保证 `Default` 可用。
    fn default() -> Self {
        Self::new(
            Vec3::ZERO,
            3.0,
            0.0,
            0.0,
            OrbitLimits::new(89.0_f32.to_radians(), 0.1, 1000.0),
        )
    }
}

/// 可操作机位：一份导航 + 一份「开局状态」用于复位 + 手感 / 投影参数。
pub struct Rig {
    nav: OrbitController,
    /// 开局状态：枢轴 / 距离 / yaw / pitch（弧度）。`reset()` 一次全还原。
    ///
    /// 为什么存四个数而不是再建一台：`OrbitController::set_state` 就是「一次给全」的入口，
    /// 散在键位分支里逐个改字段，迟早出现「复位只回了两个角」这种半重置。
    ///
    /// **只存几何**：手感 / 投影 / 方向是用户的偏好，`R` 键不该把手感也一起清掉。
    home: (Vec3, f32, f32, f32),
    /// 旋转灵敏度：拖满视口高转多少弧度（[`RigParams::turn_deg`] 的弧度态）。
    turn_rad: f32,
    /// 滚轮一格的指数（[`RigParams::wheel_step`]）。
    wheel_step: f32,
    /// 镜头真值：焦距 + 片基（§11.1）。垂直 FOV 由它派生，`camera()` 与右键平移
    /// 都读 [`Rig::fov_y_rad`]，不再单独存一份可设置的 fov。
    lens: Lens,
    /// 正在进行的拖拽与上一次的指针位置（pt）。`None` = 没在拖。
    drag: Option<(Drag, (f32, f32))>,
}

impl Rig {
    /// 建一台：`yaw_deg` / `pitch_deg` 用**度**（案例侧可读），内部换算成弧度。
    ///
    /// 手感 / 投影 / 方向取标准档；要别的档用 [`Rig::set_params`] 整体写一份。
    pub fn new(
        pivot: Vec3,
        distance: f32,
        yaw_deg: f32,
        pitch_deg: f32,
        limits: OrbitLimits,
    ) -> Self {
        let params = RigParams::new(pivot, distance, yaw_deg, pitch_deg, limits);
        let mut me = Self {
            nav: OrbitController::from_angles(
                params.pivot,
                params.distance,
                params.yaw_deg.to_radians(),
                params.pitch_deg.to_radians(),
                params.limits(),
            ),
            home: (params.pivot, params.distance, 0.0, 0.0),
            turn_rad: params.turn_deg.to_radians(),
            wheel_step: params.wheel_step,
            // 片基取产品默认（USD 垂直片基 15.29），焦距由面板/存盘的 fov 反算；
            // 默认参数是 60°，结果即 DEFAULT_LENS 的焦距。
            lens: Lens {
                focal_length: Lens::focal_from_fov_y(
                    DEFAULT_LENS.v_aperture,
                    params.fov_y_rad(),
                ),
                ..DEFAULT_LENS
            },
            drag: None,
        };
        me.nav.clamp();
        me.nav.set_turn_rad(me.turn_rad);
        me.nav.set_prefs(params.prefs);
        // 夹过之后的真实值才是「开局」：写进 home 的不能是没夹过的输入。
        me.home = (me.nav.target(), me.nav.distance(), me.nav.yaw(), me.nav.pitch());
        me
    }

    // -----------------------------------------------------------------------
    // 参数：整份 + 逐项，每个 get 都有对应的 set
    // -----------------------------------------------------------------------

    /// 读一份完整参数（几何 + 限位 + 手感 + 投影 + 方向）。
    pub fn params(&self) -> RigParams {
        let (yaw, pitch) = self.yaw_pitch_deg();
        RigParams {
            pivot: self.nav.target(),
            distance: self.nav.distance(),
            yaw_deg: yaw,
            pitch_deg: pitch,
            pitch_limit_deg: self.nav.limits().pitch_limit_rad.to_degrees(),
            distance_min: self.nav.limits().distance_min,
            distance_max: self.nav.limits().distance_max,
            turn_deg: self.turn_rad.to_degrees(),
            wheel_step: self.wheel_step,
            fov_y_deg: self.fov_y_rad().to_degrees(),
            prefs: self.nav.prefs(),
        }
    }

    /// 一次写回一整份参数：几何 → 限位 → 手感 → 投影 → 方向，最后按新限位重夹。
    ///
    /// 先设限位再设几何：否则「距离 5 m、限位 1..2 m」会被旧限位先夹到 2 再落到新限位里，
    /// 顺序反了结果会不一样。
    pub fn set_params(&mut self, params: RigParams) {
        self.set_limits(params.limits());
        self.nav.set_state(
            params.pivot,
            params.distance,
            params.yaw_deg.to_radians(),
            params.pitch_deg.to_radians(),
        );
        self.set_turn_deg(params.turn_deg);
        self.set_wheel_step(params.wheel_step);
        self.set_fov_y_deg(params.fov_y_deg);
        self.set_prefs(params.prefs);
    }

    /// 枢轴（米）→ 见 [`Rig::set_target`]。
    pub fn target(&self) -> Vec3 {
        self.nav.target()
    }

    /// 眼睛到枢轴的距离（米）→ 见 [`Rig::set_distance`]。
    pub fn distance(&self) -> f32 {
        self.nav.distance()
    }

    /// 只改距离（不改朝向与枢轴），自动按限位夹；非有限值忽略。
    pub fn set_distance(&mut self, distance: f32) {
        if !distance.is_finite() {
            return;
        }
        self.nav
            .set_state(self.nav.target(), distance, self.nav.yaw(), self.nav.pitch());
    }

    /// `(yaw 度, pitch 度)`：面板读数与日志用 → 见 [`Rig::set_yaw_pitch_deg`]。
    pub fn yaw_pitch_deg(&self) -> (f32, f32) {
        (self.nav.yaw().to_degrees(), self.nav.pitch().to_degrees())
    }

    /// 只改两个角（度），自动夹俯仰、卷 yaw；任一非有限则整次忽略。
    pub fn set_yaw_pitch_deg(&mut self, yaw_deg: f32, pitch_deg: f32) {
        if !yaw_deg.is_finite() || !pitch_deg.is_finite() {
            return;
        }
        self.nav.set_state(
            self.nav.target(),
            self.nav.distance(),
            yaw_deg.to_radians(),
            pitch_deg.to_radians(),
        );
    }

    /// 操作边界（面板只读展示）→ 见 [`Rig::set_limits`]。
    pub fn limits(&self) -> OrbitLimits {
        self.nav.limits()
    }

    /// 换边界并重夹（非法边界忽略，保留上一份）。
    pub fn set_limits(&mut self, limits: OrbitLimits) {
        self.nav.set_limits(limits);
    }

    /// 旋转灵敏度（度 / 拖满视口高）。
    pub fn turn_deg(&self) -> f32 {
        self.turn_rad.to_degrees()
    }

    /// 设旋转灵敏度（非有限 / 非正数忽略）。
    pub fn set_turn_deg(&mut self, turn_deg: f32) {
        if turn_deg.is_finite() && turn_deg > 0.0 {
            self.turn_rad = turn_deg.to_radians();
            self.nav.set_turn_rad(self.turn_rad);
        }
    }

    /// 滚轮一格的指数（负 = 往前滚靠近）。
    pub fn wheel_step(&self) -> f32 {
        self.wheel_step
    }

    /// 设滚轮步长（有限且非零才生效；方向另由 `prefs.zoom` 决定）。
    pub fn set_wheel_step(&mut self, wheel_step: f32) {
        if wheel_step.is_finite() && wheel_step != 0.0 {
            self.wheel_step = wheel_step;
        }
    }

    /// 垂直视场角（度）：由镜头焦距 + 垂直片基派生（§11.1）。
    pub fn fov_y_deg(&self) -> f32 {
        self.fov_y_rad().to_degrees()
    }

    /// 垂直视场（弧度）：由 [`Rig::lens`] 派生，不是独立存的真值。
    pub fn fov_y_rad(&self) -> f32 {
        self.lens.fov_y_rad()
    }

    /// 设垂直视场角（度）：只接受 `(0, 180)`，其余忽略。
    ///
    /// FOV 是派生量：合法输入立即按当前垂直片基折算成焦距写进 [`Rig::lens`]，
    /// 片基保持不变；之后读回的 FOV 与输入一致。
    pub fn set_fov_y_deg(&mut self, fov_y_deg: f32) {
        if fov_y_deg.is_finite() && fov_y_deg > 0.0 && fov_y_deg < 180.0 {
            let fov_y_rad = fov_y_deg.to_radians();
            self.lens.focal_length =
                Lens::focal_from_fov_y(self.lens.v_aperture, fov_y_rad);
        }
    }

    /// 当前镜头（焦距 + 片基 + 移轴）。
    pub fn lens(&self) -> Lens {
        self.lens
    }

    /// 整体替换镜头；FOV 随之派生。
    pub fn set_lens(&mut self, lens: Lens) {
        self.lens = lens;
    }

    /// 当前焦距。
    pub fn focal_length(&self) -> f32 {
        self.lens.focal_length
    }

    /// 设焦距：非有限 / 非正数忽略（与 [`Rig::set_turn_deg`] 同口径）；片基不动。
    pub fn set_focal_length(&mut self, focal_length: f32) {
        if focal_length.is_finite() && focal_length > 0.0 {
            self.lens.focal_length = focal_length;
        }
    }

    /// 五轴方向偏好 → 见 [`Rig::set_prefs`]。
    pub fn prefs(&self) -> NavPrefs {
        self.nav.prefs()
    }

    /// 整体换一套方向偏好（不动机位状态）。
    pub fn set_prefs(&mut self, prefs: NavPrefs) {
        self.nav.set_prefs(prefs);
    }

    /// 当前「上下拖」的方向偏好，等价 `prefs().vertical`。
    pub fn vertical_drag(&self) -> VerticalDrag {
        self.nav.vertical_drag()
    }

    /// 设置「上下拖」的方向偏好：**这是用户偏好，不是代码真理**。
    ///
    /// 各家软件（Max / Maya / Unity / Blender / CAD）分两派，本段只给默认档 + 切换口；
    /// 将来的设置面板、每案例的配置都从这里进，别在壳里翻 `dy`。
    pub fn set_vertical_drag(&mut self, vertical: VerticalDrag) {
        self.nav.set_vertical_drag(vertical);
    }

    /// 翻一次（给壳绑一个键用），返回翻到的那一档。
    pub fn toggle_vertical_drag(&mut self) -> VerticalDrag {
        self.nav.toggle_vertical_drag()
    }


    /// 按下：左键 → [`Drag::Rotate`]，右键 → [`Drag::Pan`]。
    pub fn begin(&mut self, drag: Drag, cursor_pt: (f32, f32)) {
        self.drag = Some((drag, cursor_pt));
    }

    /// 拖动到新位置。返回 `true` = 机位真的变了（该重画）。
    ///
    /// 增量按「本次位置 − 上次位置」算，所以壳不必自己记上次坐标；
    /// `viewport_h_pt` 是视口高度（pt）——旋转灵敏度按「拖满高度 ≈ 180°」定，与像素无关。
    pub fn drag_to(&mut self, cursor_pt: (f32, f32), viewport_h_pt: f32) -> bool {
        let Some((drag, last)) = self.drag else {
            return false;
        };
        let (dx, dy) = (cursor_pt.0 - last.0, cursor_pt.1 - last.1);
        self.drag = Some((drag, cursor_pt));
        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
            return false;
        }
        match drag {
            Drag::Rotate => self.nav.rotate(dx, dy, viewport_h_pt),
            // 平移必须用**出图那一份 fov**，否则「拖一格」和「看到一格」不是同一格。
            // fov 由镜头派生，这里只是把它作为 nav 的入参（nav 不存镜头真值）。
            Drag::Pan => self.nav.pan_at(self.fov_y_rad(), dx, dy, viewport_h_pt),
        }
        true
    }

    /// 抬起：结束本次拖拽（任何键抬起都收，抓到一半松手不会卡住）。
    pub fn end(&mut self) {
        self.drag = None;
    }

    /// 是否正在拖。
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// 滚轮：`lines > 0` = 往前推；往前是靠近还是远离由 `prefs.zoom` 定（默认靠近）。
    /// 一格走多远由 [`Rig::set_wheel_step`] 定。返回 `true` = 机位变了。
    pub fn wheel(&mut self, lines: f32) -> bool {
        if !lines.is_finite() || lines == 0.0 {
            return false;
        }
        self.nav.zoom_by((lines * self.wheel_step).exp());
        true
    }

    /// 复位：回到开局那一份几何（枢轴 / 距离 / 两个角一次全给）。
    ///
    /// **只复几何**：手感（灵敏度 / 滚轮步长）、投影（fov）、方向偏好都是用户配置，
    /// 按一次 `R` 把它们也清回默认等于「顺手把设置面板重置了」，不该这样。
    pub fn reset(&mut self) {
        let (target, distance, yaw, pitch) = self.home;
        self.nav.set_state(target, distance, yaw, pitch);
    }

    /// 换枢轴（选中物体变了就调它），距离与两角保持不变。
    pub fn set_target(&mut self, pivot: Vec3) {
        self.nav
            .set_state(pivot, self.nav.distance(), self.nav.yaw(), self.nav.pitch());
    }

    /// 本帧渲染相机：机位/宽高比走 nav，镜头真值（焦距 + 片基）用 [`Rig::lens`] 盖回。
    ///
    /// `nav.camera_at` 只把 fov 当入参拼矩阵（nav 不持有镜头）；这里在它返回后
    /// `set_lens`，保证渲染相机与舞台 USD 相机是同一份 `Lens`（§11.1），
    /// 而不是「fov 折算一次、片基再默认一次」的两份近似值。
    pub fn camera(&self, aspect: f32) -> Camera {
        let mut camera = self.nav.camera_at(self.fov_y_rad(), aspect, UP);
        camera.set_lens(self.lens);
        camera
    }

    /// 静态机位快照：导出 / 帧动画要的是「这一刻的机位」，不要导航状态。
    pub fn shot(&self) -> Shot {
        Shot::new(self.nav.eye(), self.nav.target())
    }

    /// 把当前机位写成 USD 相机资产（路径由调用方给定，通常是 `/World/Cameras/Cam`）。
    ///
    /// 口径与 `03_geom23_demo/usd/example/demo_usd` 的 `sync_document` 一致：
    /// `xformOpOrder = translate + orient`（USD 相机局部轴：视线 −Z、上 +Y、右 +X，§11）；
    /// 焦距由垂直 FOV 反算、片基按视口宽高比（`v_aperture = DEFAULT_V_APERTURE`）；
    /// `projection = Perspective`，裁剪面取 USD 默认 (0.1, 1000)。
    pub fn camera_asset(&self, path: ScenePath, aspect: f32) -> CameraAsset {
        let mut cam = CameraAsset::new(path, self.camera_xform());
        let aspect = aspect.max(1e-6);
        cam.lens = Lens {
            focal_length: Lens::focal_from_fov_y(DEFAULT_V_APERTURE, self.fov_y_rad()),
            h_aperture: DEFAULT_V_APERTURE * aspect,
            v_aperture: DEFAULT_V_APERTURE,
            h_offset: 0.0,
            v_offset: 0.0,
        };
        cam.projection = Projection::Perspective;
        cam
    }

    /// 机位节点变换：`translate + orient`，正交基 `back = eye−target`、`right = up×back`、
    /// `up = back×right`（与 `demo_usd::sync_document` 同一套）。
    pub fn camera_xform(&self) -> Xform {
        let shot = self.shot();
        let back = (shot.eye - shot.target).normalized_or_zero();
        let right = shot.up.cross(back).normalized_or_zero();
        let up = back.cross(right);
        let world = Mat4::from_cols(
            [right.x, right.y, right.z, 0.0],
            [up.x, up.y, up.z, 0.0],
            [back.x, back.y, back.z, 0.0],
            [shot.eye.x, shot.eye.y, shot.eye.z, 1.0],
        );
        let (t, q, _scale) = world.decompose();
        Xform::from_ops(vec![
            XformOp::translate(t),
            // USD `quatf` 顺序 `(w, x, y, z)`，与 `Quat` 字段顺序不同，显式按 USD 序排。
            XformOp::Orient(Animated::Const([q.w, q.x, q.y, q.z])),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 最普通的开局：枢轴在立方体中心、3.5 m、偏右前上看。
    fn rig() -> Rig {
        Rig::new(
            Vec3::new(0.0, 0.0, 0.3),
            3.5,
            -50.0,
            26.0,
            OrbitLimits::new(89.0_f32.to_radians(), 0.8, 20.0),
        )
    }

    #[test]
    fn left_drag_rotates_and_keeps_the_distance() {
        let mut rig = rig();
        let before = rig.yaw_pitch_deg();
        let distance = rig.distance();

        rig.begin(Drag::Rotate, (100.0, 100.0));
        assert!(rig.drag_to((140.0, 100.0), 600.0), "拖动要报告机位变了");

        let after = rig.yaw_pitch_deg();
        assert!(
            (after.0 - before.0).abs() > 1.0,
            "左键横向拖动必须改 yaw：{before:?} → {after:?}"
        );
        assert!((rig.distance() - distance).abs() < 1e-4, "旋转不改距离");
    }

    #[test]
    fn dragging_up_lowers_the_camera() {
        // 默认档（`VerticalDrag::UpLowersCamera`）：**往上拖 = 物体向后倒**
        // ⇒ 相机往下压（pitch 变小、仰看）；**往下拖 = 物体向前倒** ⇒ 相机抬起（俯看）。
        // 壳传原始 `dy`（屏幕 y 向下，往上拖为负），符号只在 `nav::orbit` 里按偏好算一次，
        // 这里守的是「别在壳里又翻一遍」。
        let mut rig = rig();
        let before = rig.yaw_pitch_deg().1;

        rig.begin(Drag::Rotate, (100.0, 300.0));
        assert!(rig.drag_to((100.0, 200.0), 600.0));

        let after = rig.yaw_pitch_deg().1;
        assert!(after < before, "往上拖 = 相机下压，pitch 变小：{before} → {after}");

        rig.begin(Drag::Rotate, (100.0, 200.0));
        assert!(rig.drag_to((100.0, 300.0), 600.0));
        let back = rig.yaw_pitch_deg().1;
        assert!(back > after, "往下拖 = 相机抬起，pitch 变大：{after} → {back}");
    }

    #[test]
    fn vertical_drag_is_a_user_preference_not_a_constant() {
        // 各家软件方向不一致，所以这个方向必须**可配置**：切成 `UpRaisesCamera` 后，
        // 同一次「往上拖」要变成抬起机位。位置本身不动，只改怎么读 `dy`。
        let mut rig = rig();
        assert_eq!(rig.vertical_drag(), VerticalDrag::UpLowersCamera, "默认档");

        let distance = rig.distance();
        let pivot = rig.target();

        assert_eq!(rig.toggle_vertical_drag(), VerticalDrag::UpRaisesCamera);
        let before = rig.yaw_pitch_deg().1;
        rig.begin(Drag::Rotate, (100.0, 300.0));
        assert!(rig.drag_to((100.0, 200.0), 600.0), "往上拖");
        let after = rig.yaw_pitch_deg().1;
        assert!(after > before, "换档之后往上拖 = 相机抬起：{before} → {after}");

        // 切换只改解读方式，不该动机位状态。
        assert!((rig.distance() - distance).abs() < 1e-4, "换档不改距离");
        assert!(rig.target().distance(pivot) < 1e-6, "换档不改枢轴");

        // 再翻一次回到默认档。
        assert_eq!(rig.toggle_vertical_drag(), VerticalDrag::UpLowersCamera);
    }

    #[test]
    fn right_drag_pans_the_pivot_and_keeps_the_angles() {
        let mut rig = rig();
        let angles = rig.yaw_pitch_deg();
        let pivot = rig.target();

        rig.begin(Drag::Pan, (100.0, 100.0));
        assert!(rig.drag_to((160.0, 130.0), 600.0));

        assert!(
            rig.target().distance(pivot) > 1e-3,
            "右键拖动要挪枢轴：{:?} → {:?}",
            pivot,
            rig.target()
        );
        let after = rig.yaw_pitch_deg();
        assert!((after.0 - angles.0).abs() < 1e-3, "平移不改朝向");
        assert!((after.1 - angles.1).abs() < 1e-3, "平移不改俯仰");
    }

    #[test]
    fn wheel_forward_comes_closer_and_back_goes_further() {
        let mut rig = rig();
        let d0 = rig.distance();

        assert!(rig.wheel(1.0), "往前滚一格要报告机位变了");
        let d1 = rig.distance();
        assert!(d1 < d0, "往前滚 = 靠近：{d0} → {d1}");

        assert!(rig.wheel(-1.0));
        assert!(rig.distance() > d1, "往后滚 = 退远");
    }

    #[test]
    fn wheel_stops_at_the_limits() {
        let mut rig = rig();
        for _ in 0..200 {
            rig.wheel(1.0);
        }
        let limits = rig.limits();
        assert!(
            rig.distance() >= limits.distance_min - 1e-3,
            "推到最近也不能穿过去：{} < {}",
            rig.distance(),
            limits.distance_min
        );

        for _ in 0..400 {
            rig.wheel(-1.0);
        }
        assert!(rig.distance() <= limits.distance_max + 1e-3, "退到最远就停");
    }

    #[test]
    fn reset_restores_the_whole_opening_state() {
        let mut rig = rig();
        let opening = (rig.target(), rig.distance(), rig.yaw_pitch_deg());

        rig.begin(Drag::Rotate, (100.0, 100.0));
        rig.drag_to((260.0, 180.0), 600.0);
        rig.end();
        rig.wheel(3.0);
        assert_ne!(rig.distance(), opening.1, "先真的动过");

        rig.reset();
        let now = (rig.target(), rig.distance(), rig.yaw_pitch_deg());
        assert!((now.1 - opening.1).abs() < 1e-4, "距离要回原位");
        assert!((now.2 .0 - opening.2 .0).abs() < 1e-3, "yaw 要回原位");
        assert!((now.2 .1 - opening.2 .1).abs() < 1e-3, "pitch 要回原位");
        assert!(now.0.distance(opening.0) < 1e-4, "枢轴要回原位");
    }

    #[test]
    fn moving_without_pressing_does_nothing() {
        let mut rig = rig();
        let before = rig.distance();

        assert!(!rig.drag_to((400.0, 400.0), 600.0), "没按下就没有拖拽");
        assert!((rig.distance() - before).abs() < 1e-6);
        assert!(!rig.is_dragging());
    }

    #[test]
    fn shot_snapshots_the_current_eye_and_target() {
        let rig = rig();
        let shot = rig.shot();

        assert!(shot.eye.distance(rig.target()) > 0.0, "快照要有眼睛位置");
        assert!(shot.view_projection(1.5).is_finite_all(), "交给导出的矩阵要有限");
    }

    /// `Mat4` 没有现成的「全有限」判断：测试里补一条本地口径。
    trait FiniteMatrix {
        fn is_finite_all(&self) -> bool;
    }

    impl FiniteMatrix for geom23_core::math::Mat4 {
        fn is_finite_all(&self) -> bool {
            self.cols.iter().flatten().all(|v| v.is_finite())
        }
    }

    /// 每一项参数都要能读出来、写进去：读改一次再读，值要真的变了。
    #[test]
    fn every_parameter_round_trips() {
        let mut rig = rig();

        rig.set_distance(4.25);
        assert!((rig.distance() - 4.25).abs() < 1e-4);

        rig.set_yaw_pitch_deg(12.0, -7.0);
        let (yaw, pitch) = rig.yaw_pitch_deg();
        assert!((yaw - 12.0).abs() < 1e-3 && (pitch + 7.0).abs() < 1e-3);

        rig.set_turn_deg(90.0);
        assert!((rig.turn_deg() - 90.0).abs() < 1e-4);

        rig.set_wheel_step(-0.2);
        assert!((rig.wheel_step() + 0.2).abs() < 1e-6);

        rig.set_fov_y_deg(35.0);
        assert!((rig.fov_y_deg() - 35.0).abs() < 1e-4);

        rig.set_limits(OrbitLimits::new(60.0_f32.to_radians(), 1.0, 30.0));
        assert!((rig.limits().pitch_limit_rad - 60.0_f32.to_radians()).abs() < 1e-6);
        assert!((rig.limits().distance_max - 30.0).abs() < 1e-6);

        let mut prefs = rig.prefs();
        prefs.yaw = prefs.yaw.flipped();
        prefs.zoom = prefs.zoom.flipped();
        rig.set_prefs(prefs);
        assert_eq!(rig.prefs(), prefs);

        rig.set_target(Vec3::new(1.0, 2.0, 3.0));
        assert!(rig.target().distance(Vec3::new(1.0, 2.0, 3.0)) < 1e-6);
    }

    /// 非法值只被忽略，不会把相机写坏（面板上输到一半的数字）。
    #[test]
    fn invalid_parameter_values_are_ignored() {
        let mut rig = rig();
        let (distance, turn, wheel, fov) = (rig.distance(), rig.turn_deg(), rig.wheel_step(), rig.fov_y_deg());

        rig.set_distance(f32::NAN);
        rig.set_turn_deg(-10.0);
        rig.set_wheel_step(0.0);
        rig.set_fov_y_deg(0.0);
        rig.set_limits(OrbitLimits::new(0.0, 20.0, 1.0));

        assert!((rig.distance() - distance).abs() < 1e-6);
        assert!((rig.turn_deg() - turn).abs() < 1e-6);
        assert!((rig.wheel_step() - wheel).abs() < 1e-6);
        assert!((rig.fov_y_deg() - fov).abs() < 1e-6);
    }

    /// 整份写：`set_params(params())` 必须是不动点（内部重夹之后仍一致）。
    #[test]
    fn params_round_trip_is_a_fixed_point() {
        let mut rig = rig();
        let before = rig.params();
        rig.set_params(before);
        let after = rig.params();
        assert!((after.distance - before.distance).abs() < 1e-5);
        assert!((after.yaw_deg - before.yaw_deg).abs() < 1e-4);
        assert!((after.pitch_deg - before.pitch_deg).abs() < 1e-4);
        assert!((after.turn_deg - before.turn_deg).abs() < 1e-4);
        assert!((after.wheel_step - before.wheel_step).abs() < 1e-6);
        assert!((after.fov_y_deg - before.fov_y_deg).abs() < 1e-4);
        assert_eq!(after.prefs, before.prefs);
        assert!(after.summary().contains("方向"));
    }

    /// 复位只复几何：手感 / 投影 / 方向是用户配置，不该被 `R` 清掉。
    #[test]
    fn reset_keeps_the_user_feel() {
        let mut rig = rig();
        rig.set_turn_deg(90.0);
        rig.set_fov_y_deg(30.0);
        rig.set_wheel_step(-0.3);
        let mut prefs = rig.prefs();
        prefs.zoom = prefs.zoom.flipped();
        rig.set_prefs(prefs);

        rig.begin(Drag::Rotate, (100.0, 100.0));
        rig.drag_to((300.0, 260.0), 600.0);
        rig.end();
        rig.reset();

        assert!((rig.turn_deg() - 90.0).abs() < 1e-4);
        assert!((rig.fov_y_deg() - 30.0).abs() < 1e-4);
        assert!((rig.wheel_step() + 0.3).abs() < 1e-6);
        assert_eq!(rig.prefs(), prefs);
    }

    /// 灵敏度与滚轮步长都要真的影响动作：它们是参数，不是注释。
    #[test]
    fn feel_parameters_change_the_response() {
        let mut slow = rig();
        slow.set_turn_deg(45.0);
        slow.begin(Drag::Rotate, (100.0, 300.0));
        slow.drag_to((100.0, 200.0), 600.0);

        let mut fast = rig();
        fast.set_turn_deg(180.0);
        fast.begin(Drag::Rotate, (100.0, 300.0));
        fast.drag_to((100.0, 200.0), 600.0);

        let slow_delta = (slow.yaw_pitch_deg().1 - rig().yaw_pitch_deg().1).abs();
        let fast_delta = (fast.yaw_pitch_deg().1 - rig().yaw_pitch_deg().1).abs();
        assert!(fast_delta > slow_delta * 3.0, "拖满屏 180° 应比 45° 转得多：{slow_delta} vs {fast_delta}");

        let mut close = rig();
        close.set_wheel_step(-0.5);
        close.wheel(1.0);
        let mut gentle = rig();
        gentle.wheel(1.0);
        assert!(close.distance() < gentle.distance(), "步长大的要走得更远");
    }
}
