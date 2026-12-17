// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**灯光系统插件**——太阳光（连带大气与环境光/DomeLight）与 USD 六种灯，全仓库只有这一份装配点。
//! 参数和返回：`Lighting`（一份参数真值）→ `apply(&mut Scene)` **先把灯写进自己的 USD 舞台**
//!   （[`Lighting::stage`]，`/World/Lights`），再由 `Stage::evaluate` + 装配层 `light_of` 读回渲染侧
//!   `Scene.lights`，并回读 `FrameLighting`；
//!   `spec() -> Vec<Section>` 交出面板的**纯数据**（不含任何 UI 类型），`apply_actions(&[Action])` 把动作写回真值；
//!   `fold(&[Light])` 是**唯一一次折算**（场景灯表 → 软光栅口径），
//!   `dir_lights(&Scene)` 只取其中太阳那一条（光追 / 阴影的平行光入口）；
//!   `lamp_handles()` 交出灯位图形的几何（USD 六种灯，形状归 `demo_handler::light`），由案例自己叠进把手层。
//! 一般用法：
//! ```ignore
//! let mut light = Lighting::new();          // 45°/305°，球光/锥光/矩形光三盏各就位
//! let frame_lighting = light.apply(&mut scene);   // 场景的 lights/sky/DomeLight 一次写完
//! let sections = light.spec();              // 面板数据：交给 demo_ui 统一画（无 egui 类型）
//! ```
//! 用在案例：**只是接口，不含案例**——本段不带机位、不带网格、不开窗、不画一帧。
//!   谁想看到灯就用 `Lighting::apply` + `spec()` 装进自己的视口与自己的面板（`example/demo_mini` 是最小样子）。
//!   任何案例接入灯光都走这里，`geom23-pipeline`（`01_renderer`）例外（它是渲染器）。**案例里不许再写第二份灯**——`04_必读/05_AI代理规则契约` §一。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（太阳/大气/DomeLight 的唯一公式）、
//!   `00_doc/00_必读/03_geom23 USD 规范.md`（两份灯类型并存，进软光栅前折算一次）、
//!   `00_doc/00_必读/03_geom23 USD 规范.md` §10（USD 六种灯 + `Shaping`）、`09_问题清单`「两份灯类型并存」。
//!
//! 为什么灯光要独立成一个插件：`demo_min` 与 早期案例 各自写过一套太阳与补光，同一份 SDK 出两种画面；
//! 天光那套参数更是在两个案例里各抄了 23 行滑条。灯光是**场景的真值**，真值只该有一份。

pub mod color;
pub mod params;

pub use color::{parse_hex, to_hex, HexEdit};
pub use params::{GROUPS, Group, LampField, Param};

use std::collections::HashSet;

use geom23_3d::render::assemble::light_of;
use geom23_core::math::{Color, Rgba, Vec3};
use geom23_demo_ui::{Action, Choice, Panel, Row, Section};
use geom23_render::light::{Distant, Light, Shaping};
// 六种灯的 `render::light` 形状只在测试里用（生产路径走 `LightAsset` → `lamp_asset`）。
#[cfg(test)]
use geom23_render::light::{Cylinder, Disk, Dome, Rect, Sphere};
use geom23_render::sky::{FrameLighting, SkyLight};
use geom23_render::Scene;
use geom23_usd::stage::{GROUP_LIGHTS, ROOT_PRIM};
use geom23_usd::{
    Animated, ColorLinear, Diagnostics, LightAsset, LightId, LightKind, LightParams, Node,
    NodeKind, ScenePath, Shaping as UsdShaping, Stage, Xform, XformOp,
};

use crate::model::Aim;

// ── 面板数据键（回写靠它们对齐；改文案不改键，`00_doc/00_必读/03_geom23 USD 规范.md` §五）──────────
/// 天空系统总开关（`Row::Toggle`）。
pub const K_SKY_ON: &str = "lt.sky";
/// 加一盏灯（`Row::Choices`，六颗 = USD 六种灯 `LampKind::ALL`）。
pub const K_ADD: &str = "lt.add";
/// 删掉当前选中那盏。
pub const K_DEL: &str = "lt.del";
/// 灯列表（`Row::Choices`，第 i 颗 = 第 i 盏）。
pub const K_PICK: &str = "lt.pick";
/// 色值输入框。
pub const K_HEX: &str = "lt.hex";
/// 色块（只显示，点了不改值）。
pub const K_COLOR: &str = "lt.color";
/// 参数行前缀（后面接 `Param::key`：`sky.<名>` / `lamp.<下标>.<字段键>`）。
pub const K_PARAM: &str = "lt.p.";

/// 太阳照度折算成软光栅强度的系数（`00_doc/00_必读/03_geom23 USD 规范.md` 的「唯一一次折算」）。
///
/// 天光写进场景的太阳强度是「照度 / 120000」，而软光栅的 `1.0` 是「满」，两者差一个 π：
/// 半球积分的余弦权重平均下来是 π 分之一。这一折算**只在本插件的 `fold` / `dir_lights` 出口做一次**，
/// 案例里出现第二处（包括渲染器内部）就是「两份折算」——面板一拖就与光追对不上。
pub const SUN_TO_SOFT: f32 = std::f32::consts::PI;

/// 天空暖调权重 `sky_tint` 的中性值（口径见 `00_doc/00_必读/03_geom23 USD 规范.md` 的 DomeLight 节）。
///
/// **为什么住在这儿**：`SkyGradient::from_scene` 要两个输入——场景里的两色（真值）与这个权重
/// （渲染侧的口径）。权重归天空光照系统，因为它将来要随太阳高度角一起算（黄昏偏暖那一档）；
/// 把它写在某个案例文件里，第二个案例要中性值就得再抄一遍，而抄的那份迟早和天空系统走岔。
///
/// 案例只**引用**它，不自己定义；要暖调就改太阳高度角，而不是在案例里加一个常量（`00_必读/11` 条 6）。
pub const SKY_TINT_NEUTRAL: f32 = 0.0;

/// USD 六种灯（规范 §10）：`Distant / Sphere / Rect / Disk / Cylinder / Dome`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LampKind {
    Distant,
    Sphere,
    Rect,
    Disk,
    Cylinder,
    Dome,
}

impl LampKind {
    pub const ALL: [LampKind; 6] = [
        LampKind::Distant,
        LampKind::Sphere,
        LampKind::Rect,
        LampKind::Disk,
        LampKind::Cylinder,
        LampKind::Dome,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            LampKind::Distant => "平行光",
            LampKind::Sphere => "球光",
            LampKind::Rect => "矩形光",
            LampKind::Disk => "圆盘光",
            LampKind::Cylinder => "柱面光",
            LampKind::Dome => "穹顶光",
        }
    }

    /// 对应的 USD schema 类型名（规范 §18）。
    pub const fn usd_type(self) -> &'static str {
        match self {
            LampKind::Distant => "DistantLight",
            LampKind::Sphere => "SphereLight",
            LampKind::Rect => "RectLight",
            LampKind::Disk => "DiskLight",
            LampKind::Cylinder => "CylinderLight",
            LampKind::Dome => "DomeLight",
        }
    }
}

/// 一盏附加灯（USD 灯参数的并集）。
///
/// USD规范要求：朝向只由节点变换 `xformOp:rotateXYZ` 决定（规范 §10.1），不再另设朝向字段；
/// `rotate_deg` 就是 `xformOp:rotateXYZ`（度，`Rz·Ry·Rx`），灯沿局部 `−Z` 发射；
/// `Shaping` 是锥形整形（§10.2，不是独立灯种）；矩形面光 `width`/`height` 为**全长**（§10）。
#[derive(Clone, Debug)]
pub struct Lamp {
    name: String,
    kind: LampKind,
    enabled: bool,
    intensity: f32,
    /// USD `inputs:radius`（发光体半径，米），也是把手尺寸基准。
    radius: f32,
    pos: Vec3,
    /// 线性颜色，`0..=1`。
    color: [f32; 3],
    /// USD `xformOp:rotateXYZ`（度）：灯沿局部 `−Z` 发射。
    rotate_deg: Vec3,
    /// USD `Shaping`（锥形整形，§10.2）；`None` = 不收缩。
    shaping: Option<Shaping>,
    /// USD `RectLight.inputs:width`（全长，米）。
    width: f32,
    /// USD `RectLight/CylinderLight.inputs:height`（全长，米）。
    height: f32,
    /// USD `inputs:diffuse`（0..1，默认 1.0）：漫反射项权重。
    diffuse: f32,
    /// USD `inputs:specular`（0..1，默认 1.0）：镜面项权重。
    specular: f32,
}

impl Lamp {
    /// 面板滑杆量程：**只给滑条用**，不是数据定义域。
    ///
    /// 为什么要分两层：USD 里 `intensity` 可以是 50、`radius` 可以是 30 米，那是合法数据；
    /// 拿滑杆的上限去 `clamp` 就等于把导入的合法值悄悄改掉。滑杆停在哪一档是界面的事
    /// （`03` §10：「面板滑杆上限不属于这里」），setter 只拒定义域外与非有限值。
    pub const UI_INTENSITY: (f32, f32) = (0.0, 4.0);
    /// 半径滑杆（米）。定义域只是「必须 > 0」。
    pub const UI_RADIUS: (f32, f32) = (0.5, 12.0);
    pub const UI_POS_X: (f32, f32) = (-10.0, 10.0);
    pub const UI_POS_Y: (f32, f32) = (-10.0, 10.0);
    pub const UI_POS_Z: (f32, f32) = (0.0, 10.0);
    /// `Shaping.cone_angle_deg` 滑杆量程（度，半角）；定义域 `0 < x ≤ 90`。
    pub const UI_CONE_ANGLE: (f32, f32) = (1.0, 90.0);
    /// `Shaping.cone_softness` 滑杆量程；定义域 `0..=1`（USD 就是这个区间）。
    pub const UI_CONE_SOFTNESS: (f32, f32) = (0.0, 1.0);
    /// `xformOp:rotateXYZ` 每轴滑杆量程（度）。
    pub const UI_ROT: (f32, f32) = (-180.0, 180.0);
    /// `width`/`height` 滑杆量程（全长，米）；定义域只是「必须 > 0」。
    pub const UI_SIZE: (f32, f32) = (0.2, 10.0);

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            self.name = trimmed.to_owned();
        }
    }

    pub fn kind(&self) -> LampKind {
        self.kind
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn intensity(&self) -> f32 {
        self.intensity
    }

    /// 写强度。定义域：有限且 `≥ 0`（`normalize = false` 时是尼特，上限由曝光与场景定，
    /// 写死 4 等于替用户改数）。返回是否接受；被拒时值不变，由调用方记诊断。
    pub fn set_intensity(&mut self, intensity: f32) -> bool {
        if !intensity.is_finite() || intensity < 0.0 {
            return false;
        }
        self.intensity = intensity;
        true
    }

    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// 写半径。定义域：有限且 `> 0`（`UsdLux` 的 `inputs:radius` 没有上限）。
    pub fn set_radius(&mut self, radius: f32) -> bool {
        if !radius.is_finite() || radius <= 0.0 {
            return false;
        }
        self.radius = radius;
        true
    }

    pub fn pos(&self) -> Vec3 {
        self.pos
    }

    /// 写位置。定义域只是「有限」：舞台上的灯可以在任何坐标，滑杆的 ±10 是界面的事。
    pub fn set_pos(&mut self, pos: Vec3) -> bool {
        if !pos.is_finite() {
            return false;
        }
        self.pos = pos;
        true
    }

    pub fn color(&self) -> [f32; 3] {
        self.color
    }

    /// 写颜色（线性 RGB）。定义域：每通道有限且 `≥ 0`；**没有上限**——USD 的
    /// `inputs:color` 允许 HDR（> 1），滑条停 1 档是界面的事。
    pub fn set_color(&mut self, color: [f32; 3]) -> bool {
        if !color.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return false;
        }
        self.color = color;
        true
    }

    /// USD `xformOp:rotateXYZ`（度）。
    pub fn rotation_deg(&self) -> Vec3 {
        self.rotate_deg
    }

    /// 写 `xformOp:rotateXYZ`（度）。定义域：有限；每轴按 360° 归一到 `(-180, 180]`，
    /// 这是角度自身的周期，不是滑杆的量程（`UI_ROT` 只管滑条停在哪）。
    pub fn set_rotation_deg(&mut self, r: Vec3) -> bool {
        if !r.is_finite() {
            return false;
        }
        fn wrap(deg: f32) -> f32 {
            let d = deg % 360.0;
            if d > 180.0 {
                d - 360.0
            } else if d <= -180.0 {
                d + 360.0
            } else {
                d
            }
        }
        self.rotate_deg = Vec3::new(wrap(r.x), wrap(r.y), wrap(r.z));
        true
    }

    /// `Shaping.cone_angle_deg`（半角，度）；无整形时是 90（不收缩）。
    pub fn cone_angle_deg(&self) -> f32 {
        self.shaping
            .map(|s| s.cone_angle_deg)
            .unwrap_or(geom23_render::light::DEFAULT_CONE_ANGLE_DEG)
    }

    /// 写锥角（半角，度）。定义域 `0 < deg ≤ 90`（USD 的 `inputs:shaping:cone:angle`）。
    pub fn set_cone_angle_deg(&mut self, deg: f32) -> bool {
        if !deg.is_finite() || deg <= 0.0 || deg > 90.0 {
            return false;
        }
        let mut s = self.shaping.unwrap_or_default();
        s.cone_angle_deg = deg;
        self.shaping = Some(s);
        true
    }

    /// `Shaping.cone_softness`（0..1）。
    pub fn cone_softness(&self) -> f32 {
        self.shaping.map(|s| s.cone_softness).unwrap_or(0.0)
    }

    /// 写锥柔化。定义域 `0..=1`（USD 就是这个区间，越界不是「取端点」而是错数据）。
    pub fn set_cone_softness(&mut self, v: f32) -> bool {
        if !v.is_finite() || !(0.0..=1.0).contains(&v) {
            return false;
        }
        let mut s = self.shaping.unwrap_or_default();
        s.cone_softness = v;
        self.shaping = Some(s);
        true
    }

    /// USD `width`（全长，米）。
    pub fn width(&self) -> f32 {
        self.width
    }

    /// 写 `width`。定义域：有限且 `> 0`（没有上限——10 米是滑杆的事）。
    pub fn set_width(&mut self, width: f32) -> bool {
        if !width.is_finite() || width <= 0.0 {
            return false;
        }
        self.width = width;
        true
    }

    /// USD `height`（全长，米）。
    pub fn height(&self) -> f32 {
        self.height
    }

    /// 写 `height`。定义域同 `width`。
    pub fn set_height(&mut self, height: f32) -> bool {
        if !height.is_finite() || height <= 0.0 {
            return false;
        }
        self.height = height;
        true
    }

    pub fn shaping(&self) -> Option<Shaping> {
        self.shaping
    }

    /// 某一类灯的默认档。
    pub fn new(kind: LampKind) -> Self {
        match kind {
            LampKind::Distant => Self::distant(),
            LampKind::Sphere => Self::sphere(),
            LampKind::Rect => Self::rect(),
            LampKind::Disk => Self::disk(),
            LampKind::Cylinder => Self::cylinder(),
            LampKind::Dome => Self::dome(),
        }
    }

    /// 由「发射方向 `(高度角, 方位角)`」反算 `xformOp:rotateXYZ` 初值：
    /// `rx = 90° + el`、`ry = 0`、`rz = az − 90°`，满足 `Rz·Ry·Rx·(0,0,-1) = travel`。
    fn rotation_for_travel(elev_deg: f32, azim_deg: f32) -> Vec3 {
        Vec3::new(90.0 + elev_deg, 0.0, azim_deg - 90.0)
    }

    pub fn sphere() -> Self {
        Self {
            name: "球光".to_owned(),
            kind: LampKind::Sphere,
            enabled: true,
            intensity: 1.1,
            radius: 4.0,
            pos: Vec3::new(0.0, 0.0, 4.4),
            color: [1.0, 0.90, 0.78],
            rotate_deg: Vec3::ZERO,
            shaping: None,
            width: 1.0,
            height: 1.0,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    /// 球光 + `Shaping`（USD 的「聚光」不是独立灯种，§10.2）。
    pub fn cone() -> Self {
        let mut l = Self::sphere();
        l.name = "聚光灯".to_owned();
        l.intensity = 1.4;
        l.radius = 6.0;
        l.pos = Vec3::new(3.4, -2.8, 4.2);
        l.color = [0.86, 0.92, 1.0];
        l.rotate_deg = Self::rotation_for_travel(-55.0, 315.0);
        l.shaping = Some(Shaping {
            cone_angle_deg: 26.0,
            cone_softness: 0.5,
            focus: None,
        });
        l
    }

    pub fn rect() -> Self {
        Self {
            name: "矩形光".to_owned(),
            kind: LampKind::Rect,
            enabled: true,
            intensity: 0.9,
            radius: 5.0,
            pos: Vec3::new(-4.6, 0.4, 3.2),
            color: [0.82, 0.90, 1.0],
            rotate_deg: Self::rotation_for_travel(-24.0, 20.0),
            shaping: None,
            width: 3.2,
            height: 2.4,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    pub fn disk() -> Self {
        Self {
            name: "圆盘光".to_owned(),
            kind: LampKind::Disk,
            enabled: true,
            intensity: 0.8,
            radius: 1.2,
            pos: Vec3::new(2.2, 2.4, 3.6),
            color: [1.0, 0.95, 0.88],
            rotate_deg: Self::rotation_for_travel(-45.0, 230.0),
            shaping: None,
            width: 1.0,
            height: 1.0,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    pub fn cylinder() -> Self {
        Self {
            name: "柱面光".to_owned(),
            kind: LampKind::Cylinder,
            enabled: true,
            intensity: 0.8,
            radius: 0.6,
            pos: Vec3::new(-2.4, 2.2, 3.8),
            color: [0.90, 0.96, 1.0],
            rotate_deg: Self::rotation_for_travel(-40.0, 120.0),
            shaping: None,
            width: 1.0,
            height: 2.0,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    pub fn distant() -> Self {
        Self {
            name: "平行光".to_owned(),
            kind: LampKind::Distant,
            enabled: true,
            intensity: 0.9,
            radius: 1.0,
            pos: Vec3::ZERO,
            color: [1.0, 1.0, 1.0],
            rotate_deg: Self::rotation_for_travel(45.0, 305.0),
            shaping: None,
            width: 1.0,
            height: 1.0,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    pub fn dome() -> Self {
        Self {
            name: "穹顶光".to_owned(),
            kind: LampKind::Dome,
            enabled: true,
            intensity: 0.3,
            radius: 1.0,
            pos: Vec3::ZERO,
            color: [1.0, 1.0, 1.0],
            rotate_deg: Vec3::ZERO,
            shaping: None,
            width: 1.0,
            height: 1.0,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    fn to_color(&self) -> Color {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color::rgb(q(self.color[0]), q(self.color[1]), q(self.color[2]))
    }

    /// 发射方向 `t`：节点变换 `xformOp:rotateXYZ` 把局部 `−Z` 转过去（§10.1）。
    fn travel(&self) -> Vec3 {
        let r = self.rotate_deg * (std::f32::consts::PI / 180.0);
        let q = geom23_core::math::Quat::from_euler(geom23_core::math::EulerOrder::Xyz, r.x, r.y, r.z);
        q.rotate_vec3(Vec3::new(0.0, 0.0, -1.0))
    }

    /// 测试用的旧直转：面板字段 → `render::Light`。
    ///
    /// 生产路径已改为「面板 → `LightAsset`（`lamp_asset`）→ `Stage::evaluate`
    /// → `assemble::light_of`」，这里只留给仍在断言旧字段映射的单测。
    #[cfg(test)]
    fn to_light(&self) -> Light {
        let color = self.to_color();
        let travel = self.travel();
        match self.kind {
            LampKind::Distant => {
                let mut l = Distant::new(-travel, color, self.intensity);
                l.shaping = self.shaping;
                Light::Distant(l)
            }
            LampKind::Sphere => {
                let mut l = Sphere::new(self.pos, self.radius, color, self.intensity);
                l.travel = travel;
                l.shaping = self.shaping;
                Light::Sphere(l)
            }
            LampKind::Rect => {
                let mut l = Rect::new(
                    self.pos,
                    travel,
                    self.width,
                    self.height,
                    color,
                    self.intensity,
                );
                l.shaping = self.shaping;
                Light::Rect(l)
            }
            LampKind::Disk => {
                let mut l = Disk::new(self.pos, travel, self.radius, color, self.intensity);
                l.shaping = self.shaping;
                Light::Disk(l)
            }
            LampKind::Cylinder => {
                let mut l = Cylinder::new(
                    self.pos,
                    travel,
                    self.radius,
                    self.height,
                    color,
                    self.intensity,
                );
                l.shaping = self.shaping;
                Light::Cylinder(l)
            }
            LampKind::Dome => Light::Dome(Dome::new(color, self.intensity)),
        }
    }
}

/// 灯光系统：**一份真值**——天光**只有一套**（太阳 + 大气 + 环境光），点/聚/面是**一个列表**。
#[derive(Clone, Debug)]
pub struct Lighting {
    /// 天光：太阳曲线 + 大气 + 环境光。`drive_sun` 恒为 `true`——
    /// 太阳灯由曲线写，插件之外没有第二个人碰它。
    ///
    /// 为什么是单个字段而不是列表：太阳只有一个、大气只有一层、环境光只有一层，
    /// 这是物理事实。给它做成列表就等于允许「两个太阳」，那正是 `07` 号清单里「两份灯」的前身。
    sky: SkyLight,
    /// 点 / 聚 / 面 —— **可以有任意多盏**，顺序就是创建顺序（面板列表的顺序）。
    lamps: Vec<Lamp>,
    /// 灯的 USD 舞台真值：只有 `/World` 与 `/World/Lights` 两支分组，太阳 / 穹顶 / 每盏启用的灯
    /// 都在这里落成 `LightAsset` + 节点 prim。`apply` 每次重建灯子树（幂等），渲染侧只从它读回。
    light_stage: Stage,
    /// 面板上正在编辑哪一盏（`lamps` 的下标；Blender 的灯数据块：一次编辑一个对象）。
    /// 这是**界面状态**，不是场景真值——它不参与 `apply`，只决定面板画哪一盏。
    selected: usize,
    /// 面板上「色值」输入框的编辑缓冲（同样是界面状态）。
    hex: HexEdit,
    /// **天空系统总开关**：关掉 = 太阳 / 大气 / 环境光全部不参与照明，只剩点·聚·面。
    ///
    /// 为什么要有总开关：其他案例接这套灯光时，常见诉求是「先只留一盏点光看造型」，
    /// 挨个把太阳压到地平线、环境光拧到 0 既费事又容易忘回去。总开关一句话解决，
    /// 且**画面必须真的变**（太阳不进场景、环境光归零、案例那边也不铺天空）。
    sky_on: bool,
    /// 浮窗的位置、尺寸与开关（界面状态）。**类型是 `demo_ui::Panel`**：纯数据、后端中立，
    /// 案例拿它判命中、绑「叫回面板」的键，拖动与拉伸由覆盖层写回来。
    window: Panel,
    /// 最近被拒的写入（诊断）：值落在定义域外时记一条，面板上照实写出来。
    ///
    /// 为什么要记：setter 不再 `clamp`，被拒就是**真值没变**；不写出来用户会以为滑条坏了。
    rejects: Vec<String>,
}

/// 出厂默认的白天：给定太阳高度角 / 方位角，返回一条**会写太阳灯**的曲线。
///
/// 为什么要有它：`SkyLight::from_sun_angles` 默认 `drive_sun = false`（纯配色表用法），
/// 少打这一下就会出现「调高度角画面不动」。全仓原来有三处各写一遍
/// `from_sun_angles(45.0, 305.0)` 再手动 `drive_sun = true`（本文件、`02_post`、`demo_perf`），
/// 于是「默认白天」这个事实散在三处。现在只有这一处出口。
pub fn daylight(elevation_deg: f32, azimuth_deg: f32) -> SkyLight {
    let mut sky = SkyLight::from_sun_angles(elevation_deg, azimuth_deg);
    sky.drive_sun = true;
    sky
}

/// 灯舞台的初始形状：`/World` 与 `/World/Lights` 两支分组（USD 规范 §10）。
///
/// 灯节点每次 `apply` 都在这两支分组之下整体重建，所以这里只放分组、不放灯。
fn empty_light_stage() -> Stage {
    let mut stage = Stage::new();
    let world = ScenePath::parse(ROOT_PRIM).expect("ROOT_PRIM 是合法路径");
    let lights = world
        .child(GROUP_LIGHTS)
        .expect("GROUP_LIGHTS 是合法路径段");
    stage.nodes = vec![
        Node::group(world, None),
        Node::group(lights, Some(0)),
    ];
    stage
}

/// 把灯名洗成合法路径段并在同一父组内去重：首个用洗后的名字，重名从 `_2` 起加序号。
///
/// 清洗规则与模型舞台 [`crate::model::stage::sanitize`] 是同一份（USD 段名只认
/// `[A-Za-z_][A-Za-z0-9_]*`），不另立第二套。
fn unique_light_segment(taken: &mut HashSet<String>, base: &str) -> String {
    let clean = crate::model::stage::sanitize(base);
    if taken.insert(clean.clone()) {
        return clean;
    }
    for k in 2..10_000 {
        let seg = format!("{clean}_{k}");
        if taken.insert(seg.clone()) {
            return seg;
        }
    }
    format!("{clean}_dup")
}

impl Lighting {
    /// 默认档：45°/305°（与 `demo_min` 同一读数 `102500 lx · 5850 K · 0.19`）
    /// + 点/聚/面各一盏（这三盏是「示例灯」，删掉也不影响天光）。
    pub fn new() -> Self {
        Self {
            sky: daylight(45.0, 305.0),
            lamps: vec![Lamp::sphere(), Lamp::cone(), Lamp::rect()],
            light_stage: empty_light_stage(),
            // 开机编辑第一盏（点光）：它没有锥、没有面，是三盏里最「中性」的那个，先教读者怎么调。
            selected: 0,
            hex: HexEdit::default(),
            sky_on: true,
            // 默认落在右上角，宽 372（天光行名最长 5 字 + 190 轨道 + 值列），高 620（滚动看剩下的）。
            // 位置只是初值：覆盖层每帧把它夹进屏幕，用户拖到哪就存在哪。
            window: Panel::sized([880.0, 24.0], [372.0, 620.0]),
            rejects: Vec::new(),
        }
    }

    /// 天光整份（太阳曲线 + 大气 + 环境光）。
    ///
    /// 只读返回引用：`SkyLight` 自己的每个参数都有 get / set（`00_必读/11`），
    /// 想改某一项就进到里面去改，不要把整份换掉——换掉会连 `drive_sun` 一起丢。
    pub fn sky_light(&self) -> &SkyLight {
        &self.sky
    }

    /// 整份换天光（换场景时用）。这里**顺手把 `drive_sun` 打开**：
    /// `SkyLight::from_sun_angles` 默认是关的，少了这一下就是「调高度角画面不动」的假旋钮。
    pub fn set_sky_light(&mut self, mut sky: SkyLight) {
        sky.drive_sun = true;
        self.sky = sky;
    }

    /// 灯的 USD 舞台真值（只读）：`/World/Lights` 下的太阳 / 穹顶 / 各盏灯 prim。
    ///
    /// 每次 [`Self::apply`] 都会按当前参数重建这份舞台（幂等）；`ModelStage::write_lights`
    /// 导出前把它并进模型舞台。渲染侧 `Scene.lights` 只是它经装配层派生的视图。
    pub fn stage(&self) -> &Stage {
        &self.light_stage
    }

    /// 灯列表（只读）：顺序就是创建顺序，也就是面板列表的顺序。
    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    /// 灯列表（可写）：增删请走 [`Self::add`] / [`Self::remove`] / [`Self::clear_lamps`]，
    /// 这里只给「逐盏批处理」（比如整队挪位置）用——绕过 `add` 就等于绕过重名与错位规则。
    pub fn lamps_mut(&mut self) -> &mut Vec<Lamp> {
        &mut self.lamps
    }

    /// 清空灯表（选中项一并归零）。
    ///
    /// 为什么单独给一个口：案例接这套灯光时第一件事几乎都是「先清掉示例灯」，
    /// 而清完之后 `selected` 必须跟着收敛，两件事写在一处才不会有人只做前一半。
    pub fn clear_lamps(&mut self) {
        self.lamps.clear();
        self.selected = 0;
    }

    /// 面板正在编辑第几盏。
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// 切到第几盏：夹到列表范围内（列表空时归 0），不会 panic。
    pub fn set_selected(&mut self, index: usize) {
        self.selected = index.min(self.lamps.len().saturating_sub(1));
    }

    /// 色值输入框的编辑缓冲（界面状态，不是场景真值）。
    pub fn hex(&self) -> &HexEdit {
        &self.hex
    }

    /// 改色值缓冲（`apply_actions` 里那套「输到一半不算数」的规则在 `HexEdit` 自己身上）。
    pub fn hex_mut(&mut self) -> &mut HexEdit {
        &mut self.hex
    }

    /// 浮窗（位置 / 尺寸 / 折叠）。
    pub fn window(&self) -> &Panel {
        &self.window
    }

    /// 改浮窗（覆盖层拖完写回来）。
    pub fn window_mut(&mut self) -> &mut Panel {
        &mut self.window
    }

    /// 第 `i` 盏（越界返回 `None`：面板类 UI 会有一帧「列表比选中项短」，不该 panic）。
    pub fn lamp(&self, i: usize) -> Option<&Lamp> {
        self.lamps.get(i)
    }

    pub fn lamp_mut(&mut self, i: usize) -> Option<&mut Lamp> {
        self.lamps.get_mut(i)
    }

    /// 当前面板在编辑的那一盏（列表空时为 `None`）。
    pub fn selected_lamp(&self) -> Option<&Lamp> {
        self.lamps.get(self.selected).or_else(|| self.lamps.first())
    }

    /// 加一盏 `kind` 类型的灯，返回它的下标（面板随即切过去编辑它）。
    ///
    /// 名字按 Blender 的规则唯一化（`点光` / `点光.001`），位置从该类灯的默认档**错开一点**，
    /// 否则新灯和默认那盏完全重合，看起来像「加了但没加」。
    pub fn add(&mut self, kind: LampKind) -> usize {
        let mut lamp = Lamp::new(kind);
        // 新灯按**类型**起名（`点光` / `点光.001`），不沿用示例灯的小名（顶灯/台灯/窗光）：
        // 列表里「点光 顶灯」「点光 点光.001」混着两种命名风格，谁也看不出哪个是刚加的。
        lamp.name = self.unique_name(kind.name());
        let same = self.lamps.iter().filter(|l| l.kind == kind).count();
        if same > 0 {
            // 沿着 +X 依次挪开 1.2 米一圈：能看见多盏，也不会飞出场地。
            lamp.pos.x += 1.2 * same as f32;
            lamp.pos.y -= 0.8 * same as f32;
        }
        self.lamps.push(lamp);
        self.lamps.len() - 1
    }

    /// 删掉第 `i` 盏；选中项跟着收敛（删的正是当前那盏就落到相邻一盏，列表空了就是 0）。
    pub fn remove(&mut self, i: usize) {
        if i < self.lamps.len() {
            self.lamps.remove(i);
        }
        if self.selected >= self.lamps.len() {
            self.selected = self.lamps.len().saturating_sub(1);
        }
    }

    /// 同名的第 2 盏起加 `​.001`/`.002`…（Blender 的命名习惯，一眼看出是复制出来的）。
    fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.lamps.iter().any(|l| l.name == n);
        if !taken(base) {
            return base.to_owned();
        }
        let stem = base.split('.').next().unwrap_or(base);
        (1..)
            .map(|i| format!("{stem}.{i:03}"))
            .find(|n| !taken(n))
            .expect("总有一个空名字")
    }

    /// 把整份真值写进场景，回读本帧光照。**场景的 `lights` 由这里重写**，
    /// 调用方不要在别处 `push` 灯：那会造出第二份真值（`07` 号清单里点名的那个问题）。
    ///
    /// 唯一通路是「先写舞台、渲染侧从舞台读回」：
    /// 1. 太阳 / 穹顶 / 启用的灯写进 [`Self::stage`] 的 `/World/Lights`（每次重建，幂等）；
    /// 2. `Stage::evaluate` 校验后，逐盏用装配层 [`light_of`] 从 `LightAsset` 派生渲染灯填进
    ///    `scene.lights`（灯节点不在 `draws` 里，世界矩阵取资产自身 xform）；
    /// 3. 天空两色只经 [`Scene::set_sky`] 挂到 Dome 的 `sky` sidecar，不另造第二份天空色。
    pub fn apply(&mut self, scene: &mut Scene) -> FrameLighting {
        // 太阳只能由曲线写。外部若整块换过 `sky`（`SkyLight::from_sun_angles` 默认 `drive_sun = false`）
        // 而忘了打开，太阳会停在默认方向上——调高度角画面不动，正是「假旋钮」。
        self.sky.drive_sun = true;
        let frame = self.sky.frame();

        // ① 先写 USD 舞台真值（连调两次灯表 / 灯 prim 都不涨：灯子树整体重建）。
        self.rebuild_light_stage(&frame);

        // ② 渲染侧从舞台读回。`evaluate` 主要做诊断 / 求值；本舞台没有相机，返回 `None` 是
        //    可恢复的「缺相机」告警，灯的世界矩阵直接取 `asset.xform`（分组为单位变换）。
        let mut diags = Diagnostics::default();
        let _evaluated = self.light_stage.evaluate(0.0, &mut diags);
        scene.lights.clear();
        for node in &self.light_stage.nodes {
            let NodeKind::Light(id) = &node.payload else { continue };
            let Some(asset) = self.light_stage.lights.get(id.index()) else { continue };
            let world = asset.xform.matrix_at(0.0);
            if let Some(light) = light_of(asset, world, 0.0) {
                scene.lights.push(light);
            }
        }

        // ③ 天空两色挂到 Dome 的 `sky` sidecar（唯一现成口子）。关天空时舞台里没有 Dome，
        //    这里也不写；`scene.lights` 已清空，`Scene::sky()` 自然回到 `Sky::NONE`。
        if self.sky_on {
            scene.set_sky(frame.atmosphere.to_scene_sky());
        }

        if !self.sky_on {
            // 总开关关掉：舞台不写太阳 / Dome（见 `rebuild_light_stage`），读数也归零。
            // 不是把强度拧到 0 的太阳——那还是一条灯，归档光栅仍会按它算一遍；
            // 这里要的是「天光不存在」。
            let mut f = frame;
            // 读数也照实说：HUD 写着「天空 关」时，照度不该还是 102500 lx。
            f.sun.illuminance = 0.0;
            f.dome.irradiance = [0.0, 0.0, 0.0];
            return f;
        }
        frame
    }

    /// 按天空开关与灯表重建 `/World/Lights` 下的灯 prim（拓扑序：父组在前、灯依次追加）。
    ///
    /// 开天空：先太阳（方向 / 颜色 / 强度取 `frame`），再各盏启用灯；没有用户的穹顶光时
    /// 末尾补一盏 `SkyDome`（天空辐照），有的话不再补——穹顶光只允许一盏，用户那盏自己说话。
    /// 关天空：不写太阳，也不补 `SkyDome`；用户灯表里的灯照写（点 / 聚 / 面 / 平行 / 穹顶都算）。
    fn rebuild_light_stage(&mut self, frame: &FrameLighting) {
        let world = ScenePath::parse(ROOT_PRIM).expect("ROOT_PRIM 是合法路径");
        let lights_group = world
            .child(GROUP_LIGHTS)
            .expect("GROUP_LIGHTS 是合法路径段");

        // 只保留 `/World` 与 `/World/Lights` 两支分组；灯池与灯节点全部重建。
        self.light_stage.nodes = vec![
            Node::group(world, None),
            Node::group(lights_group.clone(), Some(0)),
        ];
        self.light_stage.lights.clear();
        let parent = self
            .light_stage
            .nodes
            .iter()
            .position(|n| n.path == lights_group)
            .map(|i| i as u32)
            .unwrap_or(1);

        // 第一阶段：只做不可变读取，把要写的 (节点名, 资产) 先攒齐——
        // 不能在遍历 `self.lamps` 的同时可变写 `self.light_stage`（借用冲突）。
        let sky_on = self.sky_on;
        let mut entries: Vec<(String, LightAsset)> = Vec::new();
        if sky_on {
            entries.push(("Sun".to_owned(), self.sun_asset(frame)));
        }

        let mut has_user_dome = false;
        for lamp in &self.lamps {
            if !lamp.enabled {
                continue;
            }
            // 关天空只掐「天光派生」的那两盏（太阳在上面按 `sky_on` 才写，天空 Dome 在下面
            // 按 `sky_on` 才补）：用户自己 `add` 进来的平行光 / 穹顶光仍在灯表里，照常进舞台——
            // 关的是天空，不是别人的灯。
            if lamp.kind == LampKind::Dome {
                // 用户自己的穹顶光：参数（颜色 / 强度）归它自己。天空辐照只写下面那盏
                // `SkyDome`；谁改用户的灯，面板上那根强度条就成假旋钮。
                has_user_dome = true;
            }
            entries.push((lamp.name.clone(), self.lamp_asset(lamp)));
        }

        // 有用户的 Dome 就不再补 `SkyDome`：穹顶光**只允许一盏**（两个 Dome 相加会把环境
        // 亮度悄悄翻倍），天空的两色仍经 `scene.set_sky` 挂到这一盏的 sidecar 上。
        if sky_on && !has_user_dome {
            entries.push(("SkyDome".to_owned(), self.dome_asset(frame)));
        }

        // 第二阶段：命名去重并按拓扑序追加（父组在前，灯依次在后）。
        let mut taken = HashSet::new();
        for (base, asset) in entries {
            let seg = unique_light_segment(&mut taken, &base);
            let path = lights_group
                .child(&seg)
                .expect("清洗后的段名合法");
            self.push_light_prim(parent, path, asset);
        }
    }

    /// 把一份灯资产挂成 `/World/Lights` 下的节点 prim；节点 xform 与资产 xform 保持一致
    /// （导出写节点变换，装配层 `light_of` 读资产变换）。
    fn push_light_prim(&mut self, parent: u32, path: ScenePath, mut asset: LightAsset) {
        asset.path = path.clone();
        let xform = asset.xform.clone();
        let id = LightId(self.light_stage.lights.len() as u32);
        self.light_stage.lights.push(asset);
        self.light_stage.nodes.push(Node::with_payload(
            path,
            Some(parent),
            xform,
            NodeKind::Light(id),
        ));
    }

    /// 天空太阳的 `DistantLight` 资产：方向 / 颜色 / 强度全部取自 `SkyLight::frame()`。
    ///
    /// `frame.sun.direction` 是**指向光源**的方向（渲染侧 `Distant.dir`）；USD 灯沿局部 −Z
    /// 发射，所以让局部 −Z 指向 `−direction`（发射方向 `travel`），节点 +Z 即光源方向。
    fn sun_asset(&self, frame: &FrameLighting) -> LightAsset {
        let travel = -frame.sun.direction;
        let xform = match Aim::look_at_quat(travel) {
            Some(q) => Xform::from_ops(vec![
                XformOp::translate(Vec3::ZERO),
                // USD `quatf` 顺序 `(w, x, y, z)`。
                XformOp::Orient(Animated::Const([q.w, q.x, q.y, q.z])),
            ]),
            None => Xform::identity(),
        };
        let color = ColorLinear(frame.sun.color);
        // 与旧 `apply_scene` 同一归一化：照度 / 120000 后夹到 0..=1；normalize=true、exposure=0。
        let intensity = (frame.sun.illuminance / 120_000.0).clamp(0.0, 1.0);
        LightAsset {
            path: ScenePath::parse(ROOT_PRIM).expect("占位路径，写入时覆盖"),
            kind: LightKind::Distant,
            xform,
            color: Animated::Const(color),
            intensity: Animated::Const(intensity),
            exposure: 0.0,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
            params: LightParams::Distant {
                angle_deg: Distant::new(Vec3::Z, Color::WHITE, 1.0).angle_deg,
            },
        }
    }

    /// 天空环境的 `DomeLight` 资产：颜色取 `frame.dome.irradiance`（线性），强度 1.0。
    /// 天空两色不在这里，而由 `Scene::set_sky` 写到渲染 Dome 的 `sky` sidecar。
    fn dome_asset(&self, frame: &FrameLighting) -> LightAsset {
        let color = ColorLinear(frame.dome.irradiance);
        LightAsset {
            path: ScenePath::parse(ROOT_PRIM).expect("占位路径，写入时覆盖"),
            kind: LightKind::Dome,
            xform: Xform::identity(),
            color: Animated::Const(color),
            intensity: Animated::Const(1.0),
            exposure: 0.0,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
            params: LightParams::Dome {
                texture: None,
                color,
            },
        }
    }

    /// 一盏用户灯的 `LightAsset`：面板字段摊成 USD 六种灯之一。
    ///
    /// 颜色口径：`Lamp::to_color` 把面板浮点按 sRGB 字节量化，这里先 `from_srgb8` 转回线性
    /// 再写 `color3f`；装配层 `color_of_linear` 会编码回同一字节，画面与旧 `to_light` 一致。
    /// 强度本就是归一化值，统一 `normalize=true / exposure=0`，`effective_intensity` 不变。
    fn lamp_asset(&self, lamp: &Lamp) -> LightAsset {
        let srgb = lamp.to_color();
        let linear = Rgba::from_srgb8(srgb);
        let color = ColorLinear([linear.r, linear.g, linear.b]);
        let xform = Xform::from_ops(vec![
            XformOp::translate(lamp.pos),
            XformOp::rotate_xyz(lamp.rotate_deg),
        ]);
        let kind = match lamp.kind {
            LampKind::Distant => LightKind::Distant,
            LampKind::Sphere => LightKind::Sphere,
            LampKind::Rect => LightKind::Rect,
            LampKind::Disk => LightKind::Disk,
            LampKind::Cylinder => LightKind::Cylinder,
            LampKind::Dome => LightKind::Dome,
        };
        let params = match lamp.kind {
            LampKind::Distant => LightParams::Distant {
                angle_deg: Distant::new(Vec3::Z, Color::WHITE, 1.0).angle_deg,
            },
            LampKind::Sphere => LightParams::Sphere {
                radius: lamp.radius,
                // 渲染侧 `Sphere` 没有「点光源」开关；USD 该布尔默认 false。
                treat_as_point: false,
            },
            LampKind::Rect => LightParams::Rect {
                width: lamp.width,
                height: lamp.height,
            },
            LampKind::Disk => LightParams::Disk {
                radius: lamp.radius,
            },
            LampKind::Cylinder => LightParams::Cylinder {
                radius: lamp.radius,
                height: lamp.height,
            },
            LampKind::Dome => LightParams::Dome {
                texture: None,
                color,
            },
        };
        let shaping = lamp.shaping.map(|s: Shaping| UsdShaping {
            cone_angle_deg: s.cone_angle_deg,
            cone_softness: s.cone_softness,
            focus: s.focus,
        });
        LightAsset {
            path: ScenePath::parse(ROOT_PRIM).expect("占位路径，写入时覆盖"),
            kind,
            xform,
            color: Animated::Const(color),
            intensity: Animated::Const(lamp.intensity),
            exposure: 0.0,
            normalize: true,
            diffuse: lamp.diffuse,
            specular: lamp.specular,
            shaping,
            params,
        }
    }

    /// 案例要不要铺天空（`Plan.skylight`）。总开关关掉就不铺——否则画面上一片天光，
    /// 面板却说「天空关」，那就是第二个假旋钮。
    pub fn sky_on(&self) -> bool {
        self.sky_on
    }

    /// 开关天空环境：关掉 = 太阳 / 大气 / 环境光**全不进场景**，只剩点·聚·面。
    /// 下一帧 `apply()` 才会真正写场景——切换本身不碰渲染状态。
    pub fn set_sky_on(&mut self, on: bool) {
        self.sky_on = on;
    }

    /// 本帧光照（不写场景）。面板读数与 HUD 都读这一份，不另算。
    pub fn frame(&self) -> FrameLighting {
        self.sky.frame()
    }

    /// 本帧的**灯位把手**（3D 视口里的灯外观）。
    ///
    /// 几何只有一份：`demo_handler::light::LampHandles`。这里只干一件事——
    /// 把灯的参数摊成「形状 + 尺寸」，尺寸全部取自灯自己：
    /// 点 / 聚的 `radius`（衰减参考半径 = 圈半径 / 锥长），面光的半宽半高。
    /// 所以拖「半径 / 外锥 / 半宽」，视口里的线框**当场**跟着变，不是一张固定图标。
    ///
    /// 选中那盏走 `active` 橙，关掉的灯压暗一档（`dimmed`）——面板一关，视口立刻能看出来。
    pub fn lamp_handles(&self) -> Vec<geom23_handler::light::LampHandles> {
        use geom23_handler::light::{LampHandles, LampShape};
        self.lamps
            .iter()
            .enumerate()
            .map(|(i, lamp)| {
                // USD规范要求：灯朝向 = 局部 −Z（规范 §10.1 / §27.2）；把手按 USD 六种灯画。
                let travel = lamp.travel();
                let (shape, size) = match lamp.kind {
                    LampKind::Distant => (
                        LampShape::Distant { dir: -travel },
                        (0.5 * lamp.radius).clamp(0.2, 5.0),
                    ),
                    LampKind::Sphere => (
                        LampShape::Sphere { radius: lamp.radius, shaping: lamp.shaping },
                        lamp.radius.clamp(0.05, 12.0),
                    ),
                    LampKind::Rect => (
                        LampShape::Rect {
                            travel,
                            width: lamp.width,
                            height: lamp.height,
                        },
                        (0.5 * (lamp.width + lamp.height)).clamp(0.2, 5.0),
                    ),
                    LampKind::Disk => (
                        LampShape::Disk { travel, radius: lamp.radius },
                        lamp.radius.clamp(0.05, 12.0),
                    ),
                    LampKind::Cylinder => (
                        LampShape::Cylinder {
                            travel,
                            radius: lamp.radius,
                            height: lamp.height,
                        },
                        lamp.radius.clamp(0.05, 12.0),
                    ),
                    LampKind::Dome => (LampShape::Dome, 1.0),
                };
                LampHandles::new(lamp.pos, shape, size)
                    .selected(i == self.selected)
                    .dimmed(!lamp.enabled)
            })
            .collect()
    }

    /// **唯一一次折算**：场景灯表 → 装配点口径。
    ///
    /// 案例把它交给 `Plan::lights` / `Input.lights`，渲染器内部**不再乘任何系数**：
    /// - 太阳：强度补回 \(\pi\)（`SUN_TO_SOFT`），颜色与方向原样；
    /// - 点 / 聚 / 面：强度本来就是线性口径，**原样透传**（只有平行光要做半球积分补偿）。
    ///
    /// 为什么不返回插件自己的迭代器或私有 DTO：`Plan.lights` 要 `&[Light]`、光追的 `Params.sun`
    /// 要 `Light::Distant`。返回 `Vec<Light>` 才能一条直路接下去——上一版返回私有 `DirLight`，
    /// 案例只好各写一份 `Light -> Light` 转换，于是折算点就有三处（`07` 清单「π 折算点」）。
    pub fn fold(lights: &[Light]) -> Vec<Light> {
        lights
            .iter()
            .map(|l| match l {
                Light::Distant(s) => Light::Distant(Distant {
                    intensity: s.intensity * SUN_TO_SOFT,
                    ..*s
                }),
                other => *other,
            })
            .collect()
    }

    /// 只取太阳那一条（阴影 / 光追要的「平行光那一侧」），值已经是 `fold` 折过的。
    ///
    /// 点 / 聚 / 面不进这一路：方向光表里放一盏点光，光追会把它当平行光算。
    pub fn dir_lights(scene: &Scene) -> Vec<Light> {
        Self::fold(&scene.lights)
            .into_iter()
            .filter(|l| matches!(l, Light::Distant(_)))
            .collect()
    }

    // ── 面板：纯数据进、动作出（后端无关，`00_doc/00_必读/03_geom23 USD 规范.md` §三）────────────────
    //
    // 本插件**不画像素**：它把「有哪些开关、哪些灯、哪些参数」摊成分段数据，
    // 由案例并进自己那**一扇**面板（demo_ui 画）；用户改了什么，按稳定键交回来落地。

    /// 本插件的面板数据：天空总开关 → 灯列表 → 选中那盏 → 天光三组。
    ///
    /// 顺序为「灯在前、天光在后」：天光 23 行摊开就顶掉一屏，而加灯 / 拖灯是天天干的事。
    /// 总开关关掉时天光三组整块不出——留着几十行拖不动的滑条就是假旋钮。
    pub fn spec(&self) -> Vec<Section> {
        let mut out = Vec::new();

        // 1) 天空系统总开关。
        let note = if self.sky_on {
            "太阳 / 大气 / 环境光：三组参数在面板最下面。"
        } else {
            "天空关：太阳、大气、环境光都不参与照明，只剩点 / 聚 / 面灯。"
        };
        out.push(
            Section::new("天空系统")
                .row(Row::Toggle {
                    key: K_SKY_ON.to_owned(),
                    label: "总开关".to_owned(),
                    on: self.sky_on,
                })
                .row(Row::Note(note.to_owned())),
        );

        // 2) 灯列表：六颗加灯块 + 删除 + 一盏一行。
        let adds = [
            "+ 平行光",
            "+ 球光",
            "+ 矩形光",
            "+ 圆盘光",
            "+ 柱面光",
            "+ 穹顶光",
        ];
        let items: Vec<Choice> = adds
            .iter()
            .map(|t| Choice::new(*t, *t, false))
            .collect();
        let mut lamps = Section::new(format!("灯光（{} 盏 · USD 六种灯）", self.lamps.len()))
            .row(Row::Choices {
                key: K_ADD.to_owned(),
                items,
                cols: 3,
            })
            .row(Row::WideButton {
                key: K_DEL.to_owned(),
                label: "删除这盏".to_owned(),
                width: 96.0,
            });
        let list: Vec<Choice> = self
            .lamps
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let tag = if l.enabled { "" } else { "（关）" };
                Choice::new(
                    i.to_string(),
                    format!("{}  {}{}", l.kind.name(), l.name, tag),
                    i == self.selected,
                )
            })
            .collect();
        lamps = lamps.row(Row::Choices {
            key: K_PICK.to_owned(),
            items: list,
            cols: 1,
        });
        if self.lamps.is_empty() {
            lamps = lamps.row(Row::Note(
                "列表是空的：上面点「+ 平行光 / + 球光 / + 矩形光 / + 圆盘光 / + 柱面光 / + 穹顶光」加一盏。"
                    .to_owned(),
            ));
        }
        // 被拒的写入照实写出来：被拒 = 真值没动，不写用户会以为滑条坏了。
        for msg in &self.rejects {
            lamps = lamps.row(Row::Note(msg.clone()));
        }
        out.push(lamps);

        // 3) 数据块：只画选中的那一盏（列表为空时整块不出，下标收敛到范围内）。
        let index = self.selected.min(self.lamps.len().saturating_sub(1));
        if let Some(lamp) = self.lamps.get(index) {
            let mut section = Section::new(format!("{} · {}", lamp.kind.name(), lamp.name));
            for field in params::lamp_fields(lamp.kind) {
                // 分段标题：朝向 / 锥形整形 / 发光面尺寸，与 USD 字段组对齐。
                let header = match field {
                    LampField::RotX => Some("朝向（xformOp:rotateXYZ）"),
                    LampField::ConeAngle => Some("锥形整形（Shaping）"),
                    LampField::Width => Some("发光面尺寸（width / height）"),
                    _ => None,
                };
                if let Some(title) = header {
                    section = section.row(Row::Header(title.to_owned()));
                }
                section = section.row(param_row(
                    Param::Lamp {
                        lamp: index,
                        field: *field,
                    },
                    self,
                ));
                // 颜色三行走完补一条「色块 + 色值」：三个滑条调不出 `#8B95FF` 这种准确值，
                // 而灯色常常是从设计稿 / 材质表里抄过来的。
                if *field == LampField::B {
                    let now = color::to_hex(color::rgb8(lamp.color));
                    // 文本框走**缓冲**（`HexEdit`）：同一盏灯就回缓冲里那份原文，
                    // 用户打到一半的 `#FF0` 才不会被下一帧现算出来的 `#8B95FF` 冲掉。
                    let input = self.hex.text_for(index, lamp.color);
                    section = section
                        .row(Row::Color {
                            key: K_COLOR.to_owned(),
                            label: "颜色".to_owned(),
                            hex: now,
                        })
                        .row(Row::TextField {
                            key: K_HEX.to_owned(),
                            label: "色值（#RRGGBB）".to_owned(),
                            text: input,
                            hint: None,
                        });
                }
            }
            out.push(section);
        }

        // 4) 天光三组（太阳 / 大气 / 环境光）：总开关关掉就整块不出。
        if self.sky_on {
            for group in &GROUPS {
                let mut section = Section::new(group.title);
                for p in group.params {
                    section = section.row(param_row(*p, self));
                }
                out.push(section);
            }
        }
        out
    }

    /// 把用户动作落地。只认本插件的键（`lt.*`）；别的段是案例自己的，安静跳过。
    pub fn apply_actions(&mut self, acts: &[Action]) {
        for act in acts {
            match act {
                Action::Toggle { key, on } if key == K_SKY_ON => self.sky_on = *on,
                Action::Pick { key, index } if key == K_ADD => {
                    if let Some(kind) = LampKind::ALL.get(*index) {
                        self.selected = self.add(*kind);
                    }
                }
                Action::Pick { key, index } if key == K_PICK => {
                    if *index < self.lamps.len() {
                        self.selected = *index;
                    }
                }
                Action::Click { key } if key == K_DEL => self.remove(self.selected),
                Action::Slider { key, value } => {
                    if let Some(rest) = key.strip_prefix(K_PARAM)
                        && let Some(p) = Param::from_key(rest)
                    {
                        let accepted = p.set(self, *value);
                        let live = p.get(self);
                        // 被拒就记一条：`set` 不夹值，真值保持原样，读数会停在上一个合法值上。
                        self.note_reject(p, *value, accepted, live);
                    }
                }
                // 色值输入框：文本永远先记进缓冲（用户打到一半也得留着），
                // 解析成功才写回真值——写错就整条丢掉，真值不被半个错的色值改坏。
                Action::Text { key, text } if key == K_HEX => {
                    let selected = self.selected;
                    if let Some(c) = self.hex.accept(selected, text)
                        && let Some(lamp) = self.lamps.get_mut(selected)
                    {
                        lamp.color = c;
                    }
                }
                _ => {}
            }
        }
        // 本批动作里真值可能被改过（拖 RGB 滑条、换灯、加灯）：把缓冲对齐到新真值，
        // 下一帧 `spec()` 那一行就是新的 `#RRGGBB`。用户正在打的半截文本不会被冲掉——
        // `sync` 只在「换了灯」或「颜色真的变了」时重填。
        self.sync_hex();
    }

    /// 记一条「被拒」诊断（只留最近 3 条，别把面板刷满）。
    ///
    /// 参数：`p` 是哪个参数、`wanted` 用户想写的值、`accepted` setter 收没收、
    /// `live` 现在真值是多少（被拒时它就是上一个合法值）。
    fn note_reject(&mut self, p: Param, wanted: f32, accepted: bool, live: f32) {
        if accepted {
            return;
        }
        self.rejects
            .push(format!("{} 拒收 {wanted}（超出定义域），真值仍为 {live}", p.label()));
        while self.rejects.len() > 3 {
            self.rejects.remove(0);
        }
    }

    /// 最近被拒的写入（诊断文案，面板照实画）。
    pub fn rejects(&self) -> &[String] {
        &self.rejects
    }

    /// 把色值缓冲对齐到当前选中的那盏灯（没有灯就什么都不做）。
    fn sync_hex(&mut self) {
        if let Some(lamp) = self.lamps.get(self.selected) {
            let rgb = lamp.color;
            self.hex.sync(self.selected, rgb);
        }
    }

    /// 指针（pt）是否落在本插件的面板上。案例拿它决定「这一下点击 / 这一格滚轮归面板还是归相机」。
    ///
    /// 必须是**查询**而不是案例自己算矩形：面板能被拖动、能被拉伸、能被 × 关掉，
    /// 位置与尺寸只有覆盖层知道（它每帧把最新的矩形写回 `self.window`）。
    pub fn panel_hit(&self, x_pt: f32, y_pt: f32) -> bool {
        self.window.hit(x_pt, y_pt)
    }

    /// 最小化 ↔ 还原（案例绑一个键即可；没有「关死面板」这一态，不然就没法调灯了）。
    pub fn toggle_panel(&mut self) {
        self.window.toggle();
    }

    /// 左上角读数：三行，和 `demo_min` 的读数同口径（同一套公式算出来的）。
    pub fn hud(&self, f: &FrameLighting) -> Vec<String> {
        let lit = self.lamps.iter().filter(|l| l.enabled).count();
        if !self.sky_on {
            // 关掉时前两行不能还报 102500 lx / 天顶 #0E0F1C：那等于读数在撒谎。
            return vec![
                "天空 关 · 太阳 / 大气 / DomeLight 都不参与照明".to_owned(),
                format!("附加灯 {} 盏", lit),
            ];
        }
        vec![
            format!(
                "太阳 {:.1}° / {:.1}° · {:.0} lx · {:.0} K",
                f.sun_state.elevation_deg, f.sun_state.azimuth_deg, f.sun.illuminance, f.sun.color_temp
            ),
            format!(
                "大气 {} · 天顶 {} · 地平 {} · 暖调 {:.2}",
                if self.sky.atmosphere.enabled { "开" } else { "关" },
                hex(f.atmosphere.zenith),
                hex(f.atmosphere.horizon),
                f.atmosphere.tint
            ),
            format!("DomeLight {:.2} · 附加灯 {} 盏", lum(f.dome.irradiance), lit),
        ]
    }
}

impl Default for Lighting {
    fn default() -> Self {
        Self::new()
    }
}

fn hex(rgb: [f32; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8
    )
}

fn lum(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// 一参数一行数据：量程、格式全从 `Param` 取，面板里没有第二份数字。
/// 天光 23 行与灯的那 9/13 行共用这一条（键 = `lt.p.` + `Param::key`）。
fn param_row(p: Param, me: &Lighting) -> Row {
    let (min, max) = p.range();
    Row::slider(
        format!("{K_PARAM}{}", p.key()),
        p.label(),
        p.get(me),
        min,
        max,
        p.value_text(me),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene::empty()
    }

    #[test]
    fn the_sun_lamp_is_the_one_written_by_the_sky_curves() {
        let mut light = Lighting::new();
        let mut s = scene();
        let f = light.apply(&mut s);
        let sun = s.lights.iter().find_map(|l| match l {
            Light::Distant(s) => Some(*s),
            _ => None,
        });
        let sun = sun.expect("场景里必须有且只有一盏太阳灯");
        let (elev, azim) = sun.angles();
        assert!((elev - 45.0).abs() < 1e-3, "太阳高度角该由天光写进灯里");
        assert!((azim - 305.0).abs() < 1e-3);
        assert_eq!(s.lights.iter().filter(|l| matches!(l, Light::Distant(_))).count(), 1);
        // 环境照明只能来自 `DomeLight`（§10.4），且与天空读数同源。
        let dome = s.dome().expect("场景里必须有一盏 DomeLight");
        assert!((lum(dome.irradiance()) - lum(f.dome.irradiance).clamp(0.0, 1.0)).abs() < 1e-2);
    }

    #[test]
    fn the_sky_switch_takes_the_sun_and_ambient_out_entirely() {
        let mut light = Lighting::new();
        let mut s = scene();
        assert!(light.sky_on(), "默认开着：案例要铺天空");
        light.apply(&mut s);
        assert!(s.lights.iter().any(|l| matches!(l, Light::Distant(_))));
        assert!(s.dome().is_some(), "环境照明由 DomeLight 提供");

        light.sky_on = false;
        let f = light.apply(&mut s);
        assert!(!light.sky_on(), "关掉之后案例不该再铺天空");
        // 关键：太阳是**不存在**，不是强度 0 的一盏灯（后者归档光栅还会按它算一遍）。
        assert!(!s.lights.iter().any(|l| matches!(l, Light::Distant(_))));
        assert!(s.dome().is_none(), "环境照明只能来自 DomeLight，关掉天空就既没有 Dome 也没有标量 ambient");
        assert_eq!(s.sky(), geom23_render::Sky::NONE, "没有穹顶灯就没有天空两色");
        assert_eq!(s.sky().zenith, [0.0; 3]);
        assert_eq!(s.sky().horizon, [0.0; 3]);
        // 读数照实说：不能一边写「天空 关」一边报 102500 lx。
        assert_eq!(f.sun.illuminance, 0.0);
        assert_eq!(f.dome.irradiance, [0.0; 3]);
        // 点 / 聚 / 面不受总开关牵连。
        let lamps = light.lamps.iter().filter(|l| l.enabled).count();
        assert_eq!(s.lights.len(), lamps);
    }

    #[test]
    fn panel_hit_follows_the_window_it_was_dragged_to() {
        let mut light = Lighting::new();
        assert!(light.window.minimized, "默认最小化在底部停靠条");
        light.toggle_panel(); // F1 还原
        let inside = (light.window.pos[0] + 40.0, light.window.pos[1] + 40.0);
        assert!(light.panel_hit(inside.0, inside.1));
        assert!(!light.panel_hit(inside.0 - 2000.0, inside.1), "窗外不该吃点击");
        // 拖走之后命中区跟着走：案例不能自己算矩形（算的那份一定会和窗漂开）。
        light.window.move_to([60.0, 60.0]);
        assert!(!light.panel_hit(inside.0, inside.1));
        assert!(light.panel_hit(70.0, 70.0));
        // 最小化之后窗原位置整块都不吃事件（否则「看不见却挡住拖动」）。
        light.window.minimize();
        assert!(!light.panel_hit(70.0, 70.0));
        light.toggle_panel();
        assert!(light.panel_hit(70.0, 70.0), "F1 要能把面板叫回来");
    }

    #[test]
    fn every_enabled_lamp_lands_in_the_scene_and_none_more() {
        let mut light = Lighting::new();
        let mut s = scene();
        light.apply(&mut s);
        assert_eq!(s.lights.len(), 5, "太阳 + 三盏灯 + DomeLight");
        light.lamps[1].enabled = false;
        light.apply(&mut s);
        assert_eq!(s.lights.len(), 4, "关掉的灯不该留在场景里");
        assert!(matches!(s.lights[1], Light::Sphere(_)));
        assert!(matches!(s.lights[2], Light::Rect(_)), "球光之后直接是矩形光，带 Shaping 的球光已消失");
    }

    #[test]
    fn apply_twice_does_not_grow_the_light_list() {
        let mut light = Lighting::new();
        let mut s = scene();
        light.apply(&mut s);
        light.apply(&mut s);
        assert_eq!(s.lights.len(), 5, "`apply` 必须先清空再写，否则每帧多一盏");
    }

    /// 渲染灯的种类标签（与 USD `LightKind` 对齐，用于顺序比对）。
    fn render_kind_tag(l: &Light) -> &'static str {
        match l {
            Light::Distant(_) => "distant",
            Light::Sphere(_) => "sphere",
            Light::Rect(_) => "rect",
            Light::Disk(_) => "disk",
            Light::Cylinder(_) => "cylinder",
            Light::Dome(_) => "dome",
        }
    }

    #[test]
    fn apply_twice_does_not_grow_the_stage_light_prims() {
        let mut light = Lighting::new();
        let mut s = scene();
        light.apply(&mut s);
        let nodes1 = light.stage().nodes.len();
        let assets1 = light.stage().lights.len();
        light.apply(&mut s);
        assert_eq!(
            light.stage().nodes.len(),
            nodes1,
            "连调两次，舞台灯节点不许涨（灯子树每次整体重建）"
        );
        assert_eq!(
            light.stage().lights.len(),
            assets1,
            "连调两次，灯资产池不许涨"
        );
        // 拓扑序：每个灯节点的父组都排在自己前面（parent < self）。
        for (i, n) in light.stage().nodes.iter().enumerate() {
            if let Some(p) = n.parent {
                assert!((p as usize) < i, "节点必须保持 parent < self 的拓扑序");
            }
        }
    }

    #[test]
    fn applied_scene_lights_correspond_one_to_one_with_stage_prims() {
        let mut light = Lighting::new();
        let mut s = scene();
        light.apply(&mut s);

        let stage = light.stage();
        let stage_kinds: Vec<&'static str> = stage
            .nodes
            .iter()
            .filter_map(|n| match &n.payload {
                NodeKind::Light(id) => stage.lights.get(id.index()).map(|a| match a.kind {
                    LightKind::Distant => "distant",
                    LightKind::Sphere => "sphere",
                    LightKind::Rect => "rect",
                    LightKind::Disk => "disk",
                    LightKind::Cylinder => "cylinder",
                    LightKind::Dome => "dome",
                }),
                _ => None,
            })
            .collect();
        let scene_kinds: Vec<&'static str> = s.lights.iter().map(render_kind_tag).collect();

        assert_eq!(
            s.lights.len(),
            stage.lights.len(),
            "scene.lights 数量必须与舞台灯 prim 一一对应"
        );
        assert_eq!(
            stage_kinds, scene_kinds,
            "scene.lights 与舞台灯 prim 的种类 / 顺序必须一致"
        );
    }

    #[test]
    fn cone_is_shaping_on_a_sphere_light_not_a_separate_kind() {
        // USD 没有独立聚光灯类型：是任意灯 + `Shaping { cone_angle_deg, cone_softness }`（§10.2）。
        let mut light = Lighting::new();
        light.lamps[1].set_cone_angle_deg(500.0);
        let l = light.lamps[1].to_light();
        match l {
            Light::Sphere(s) => {
                let sh = s.shaping.expect("带锥的球光必须带 Shaping");
                assert!(sh.cone_angle_deg <= Lamp::UI_CONE_ANGLE.1, "锥角过半角上限就是越界");
                assert!(sh.cone_angle_deg >= Lamp::UI_CONE_ANGLE.0);
            }
            _ => panic!("带 Shaping 的灯仍然是 SphereLight"),
        }
    }

    #[test]
    fn dir_lights_folds_the_sun_once() {
        let mut light = Lighting::new();
        let mut s = scene();
        let f = light.apply(&mut s);
        let dirs = Lighting::dir_lights(&s);
        assert_eq!(dirs.len(), 1, "只有太阳是方向光，点/聚/面不进这一路");
        let expect = f.sun.illuminance / 120_000.0 * SUN_TO_SOFT;
        let got = match dirs[0] {
            Light::Distant(sun) => sun.intensity,
            _ => panic!("方向光表里出现了非太阳的灯"),
        };
        assert!((got - expect).abs() < 1e-3, "折算系数只许乘一次");
    }

    #[test]
    fn fold_keeps_the_whole_table_and_only_touches_the_sun() {
        // 整表传：太阳折 π，点 / 聚 / 面原样，一盏都不许丢。
        let mut light = Lighting::new();
        let mut s = scene();
        light.apply(&mut s);
        let folded = Lighting::fold(&s.lights);
        assert_eq!(folded.len(), s.lights.len(), "折算不许改变灯表的条数");
        for (before, after) in s.lights.iter().zip(folded.iter()) {
            match (before, after) {
                (Light::Distant(a), Light::Distant(b)) => {
                    assert!((b.intensity - a.intensity * SUN_TO_SOFT).abs() < 1e-4)
                }
                (Light::Sphere(_), Light::Sphere(_))
                | (Light::Rect(_), Light::Rect(_))
                | (Light::Disk(_), Light::Disk(_))
                | (Light::Cylinder(_), Light::Cylinder(_))
                | (Light::Dome(_), Light::Dome(_)) => {}
                _ => panic!("折算改变了灯的类型顺序"),
            }
        }
    }

    #[test]
    fn panel_covers_every_parameter_exactly_once() {
        let all: Vec<Param> = params::params().collect();
        let mut seen = all.clone();
        seen.sort_by_key(|p| format!("{p:?}"));
        seen.dedup();
        assert_eq!(seen.len(), all.len(), "同一项参数在面板上出现了两次");
        assert_eq!(all.len(), 39, "天光 23 + 灯字段 16");
        // 天光那 23 项必须与参数表字段一一对上。
        let sky = GROUPS[0].params.len() + GROUPS[1].params.len() + GROUPS[2].params.len();
        assert_eq!(sky, 23);
    }

    #[test]
    fn each_lamp_block_only_edits_its_own_rows() {
        // Blender 式「一次编辑一盏」：字段表跟着类型走，谁的表里混进别的类型专属字段，
        // 拖一盏的滑条就会改到一个用不上的字段——面板上看着有反应、画面不动，就是假旋钮。
        for kind in LampKind::ALL {
            for f in params::lamp_fields(kind) {
                assert!(f.belongs_to(kind), "{:?} 跑到「{}」的行表里了", f, kind.name());
            }
        }
        assert_eq!(params::lamp_fields(LampKind::Distant).len(), 10);
        assert_eq!(params::lamp_fields(LampKind::Sphere).len(), 14);
        assert_eq!(params::lamp_fields(LampKind::Rect).len(), 15, "含全长 width/height");
        assert_eq!(params::lamp_fields(LampKind::Disk).len(), 14);
        assert_eq!(params::lamp_fields(LampKind::Cylinder).len(), 15);
        assert_eq!(params::lamp_fields(LampKind::Dome).len(), 5, "Dome 只有颜色与强度");
        // 六种灯都必须有开关 / 强度 / 颜色三项（USD `inputs:intensity` / `inputs:color`）。
        for k in LampKind::ALL {
            let fields = params::lamp_fields(k);
            for f in [
                LampField::Enabled,
                LampField::Intensity,
                LampField::R,
                LampField::G,
                LampField::B,
            ] {
                assert!(fields.contains(&f), "{} 缺了 {:?}", k.name(), f);
            }
        }
    }

    #[test]
    fn sky_is_single_but_lamps_are_many() {
        let mut light = Lighting::new();
        assert_eq!(light.lamps.len(), 3, "默认点/聚/面各一盏");
        // 天光只有一套：`sky` 是单个字段，加多少盏灯它都不变（结构上就存不下第二个太阳）。
        let i = light.add(LampKind::Disk);
        assert_eq!(i, 3);
        assert_eq!(light.lamps.len(), 4);
        assert_eq!(light.lamps[3].name, "圆盘光", "圆盘光这一类还没有过，名字不用加序号");
        assert_eq!(light.selected, 0, "`add` 不改选中项，由面板决定跳不跳过去");
        let j = light.add(LampKind::Disk);
        assert_eq!(light.lamps[j].name, "圆盘光.001", "同名的第 2 盏要有序号");
        // 新灯要挪开一点，否则和默认那盏完全重合，看不出「加了」。
        assert!(light.lamps[j].pos.x != light.lamps[0].pos.x);
        // 删灯：长度与选中项都要收敛，不能留下越界下标。
        light.selected = j;
        light.remove(j);
        assert_eq!(light.lamps.len(), 4);
        assert!(light.selected < light.lamps.len(), "选中项要落到列表长度以内");
        while !light.lamps.is_empty() {
            light.remove(0);
        }
        assert_eq!(light.selected, 0);
        assert!(light.selected_lamp().is_none(), "列表空了就没有「当前这盏」");
    }

    #[test]
    fn every_lamp_lands_in_the_scene_in_order() {
        let mut light = Lighting::new();
        light.add(LampKind::Disk);
        let mut s = scene();
        light.apply(&mut s);
        assert_eq!(s.lights.len(), 6, "太阳 + 4 盏灯 + DomeLight");
        assert!(matches!(s.lights[1], Light::Sphere(_)));
        assert!(matches!(s.lights[2], Light::Sphere(_)), "带 Shaping 的灯仍是 SphereLight");
        assert!(matches!(s.lights[3], Light::Rect(_)));
        assert!(matches!(s.lights[4], Light::Disk(_)), "后加的那盏排在列表末尾");
    }

    #[test]
    fn every_param_round_trips_through_set_and_get() {
        let mut light = Lighting::new();
        // 灯的下标要用第 0 盏：`params()` 把字段挂在第 0 盏上（字段与「第几盏」无关）。
        for p in params::params() {
            let (lo, hi) = p.range();
            // 开关型只有 0/1 两个落点：取 1 才有意义（`> 0.5` 才算开）。
            let toggle = matches!(
                p,
                Param::AtmoEnabled | Param::SunDisk | Param::AmbientRotate
            ) || matches!(p, Param::Lamp { field, .. } if field.is_switch());
            let v = if toggle { 1.0 } else { (lo + hi) * 0.5 };
            p.set(&mut light, v);
            assert!((p.get(&light) - v).abs() <= (hi - lo) * 1e-3, "{:?} 写不回去", p);
        }
    }

    /// 规范验收第 4 项：**逐项 get / set 往返**（`00_必读/11` §验收）。
    ///
    /// 面板那条往返测试只证明「经 `params` 走一遍能回来」，这条证明 `Lamp` 自己的
    /// 11 组访问器每一组都不掉值——外壳（面板）坏了还能定位到是壳的问题。
    #[test]
    fn every_lamp_accessor_round_trips() {
        let mut lamp = Lamp::sphere();
        lamp.set_name("测试灯");
        lamp.set_enabled(false);
        lamp.set_intensity(2.5);
        lamp.set_radius(7.25);
        lamp.set_pos(Vec3::new(-3.5, 8.0, 1.75));
        lamp.set_color([0.25, 0.5, 0.75]);
        lamp.set_rotation_deg(Vec3::new(-37.0, 12.0, 128.0));
        lamp.set_cone_angle_deg(18.0);
        lamp.set_cone_softness(0.4);
        lamp.set_width(2.0);
        lamp.set_height(3.5);

        assert_eq!(lamp.name(), "测试灯");
        assert!(!lamp.enabled());
        assert_eq!(lamp.intensity(), 2.5);
        assert_eq!(lamp.radius(), 7.25);
        assert_eq!(lamp.pos(), Vec3::new(-3.5, 8.0, 1.75));
        assert_eq!(lamp.color(), [0.25, 0.5, 0.75]);
        assert_eq!(lamp.rotation_deg(), Vec3::new(-37.0, 12.0, 128.0));
        assert_eq!(lamp.cone_angle_deg(), 18.0);
        assert_eq!(lamp.cone_softness(), 0.4);
        assert_eq!(lamp.width(), 2.0);
        assert_eq!(lamp.height(), 3.5);
        // `kind` 只读：灯型不支持中途改（几何与锥/面参数含义都跟着变）。
        assert_eq!(lamp.kind(), LampKind::Sphere);
    }

    /// 数据定义域：**只拒不可能的值，不替面板夹量程**（USD 合法值必须原样留住）。
    #[test]
    fn lamp_setters_reject_out_of_domain_and_keep_the_old_value() {
        let mut lamp = Lamp::cone();
        let start = (lamp.intensity(), lamp.radius(), lamp.width(), lamp.cone_angle_deg());

        // 定义域外（负数强度、零半径、零锥角、>1 的柔化、零尺寸）：拒收，原值不动。
        assert!(!lamp.set_intensity(-5.0));
        assert_eq!(lamp.intensity(), start.0);
        assert!(!lamp.set_radius(0.0));
        assert_eq!(lamp.radius(), start.1);
        assert!(!lamp.set_cone_angle_deg(0.0));
        assert!(!lamp.set_cone_angle_deg(120.0));
        assert!(!lamp.set_cone_softness(5.0));
        assert!(!lamp.set_width(0.0));
        assert_eq!(lamp.width(), start.2);

        // 定义域内、只是超出滑杆档位的合法值：必须原样收下（上限 4 是滑条的事）。
        assert!(lamp.set_intensity(50.0));
        assert_eq!(lamp.intensity(), 50.0);
        assert!(lamp.set_radius(999.0));
        assert_eq!(lamp.radius(), 999.0);
        assert!(lamp.set_width(99.0));
        assert_eq!(lamp.width(), 99.0);
        assert!(lamp.set_cone_angle_deg(30.0));
        assert_eq!(lamp.cone_angle_deg(), 30.0);
        assert!(lamp.set_cone_softness(0.25));
        assert_eq!(lamp.cone_softness(), 0.25);

        // 非有限：整次拒收，灯不许被写成空值。
        let before = (
            lamp.intensity(),
            lamp.pos(),
            lamp.color(),
            lamp.rotation_deg(),
            lamp.width(),
        );
        assert!(!lamp.set_intensity(f32::NAN));
        assert!(!lamp.set_radius(f32::NAN));
        assert!(!lamp.set_pos(Vec3::new(f32::NAN, 1.0, 1.0)));
        assert!(!lamp.set_color([f32::NAN, 0.5, 0.5]));
        assert!(!lamp.set_rotation_deg(Vec3::new(f32::NAN, 10.0, 0.0)));
        assert!(!lamp.set_width(f32::NAN));
        assert!(!lamp.set_cone_angle_deg(f32::NAN));
        let after = (
            lamp.intensity(),
            lamp.pos(),
            lamp.color(),
            lamp.rotation_deg(),
            lamp.width(),
        );
        assert_eq!(before, after, "NaN 不许改动真值");

        // 颜色：HDR 允许（> 1 收下），负通道整条拒收。
        assert!(lamp.set_color([2.0, 0.5, 0.5]));
        assert_eq!(lamp.color(), [2.0, 0.5, 0.5]);
        assert!(!lamp.set_color([2.0, -1.0, 0.5]));
        assert_eq!(lamp.color(), [2.0, 0.5, 0.5], "负通道拒收后整组不变");

        // 旋转：按 360° 周期归一（这是角度自己的周期，不是滑杆量程）。
        assert!(lamp.set_rotation_deg(Vec3::new(-300.0, 405.0, 0.0)));
        assert_eq!(lamp.rotation_deg(), Vec3::new(60.0, 45.0, 0.0));
    }

    /// 面板滑杆被拖到定义域外时，真值不动、面板照实写出「拒收」。
    #[test]
    fn a_rejected_slider_write_is_reported_and_the_value_stays() {
        let mut light = Lighting::new();
        light.selected = 0;
        let lamp = light.lamps.get(0).expect("默认档有灯").clone();
        let key = format!("{K_PARAM}{}", Param::Lamp { lamp: 0, field: params::LampField::Radius }.key());
        light.apply_actions(&[Action::Slider { key, value: -3.0 }]);
        assert_eq!(light.lamps[0].radius(), lamp.radius(), "拒收时半径保持原值");
        assert_eq!(light.rejects().len(), 1, "拒收要留一条诊断");
        assert!(light.rejects()[0].contains("半径"));

        // 合法值：写进去，且不再添新诊断。
        let key = format!("{K_PARAM}{}", Param::Lamp { lamp: 0, field: params::LampField::Radius }.key());
        light.apply_actions(&[Action::Slider { key, value: 7.5 }]);
        assert_eq!(light.lamps[0].radius(), 7.5);
        assert_eq!(light.rejects().len(), 1, "收下的写入不产生诊断");
    }

    /// 单测要验着色，也**走货架的内置视口渲染器**（`Plan` + CPU 链），不自己开软光栅。
    ///
    /// 为什么：插件里一旦自己开软光栅、自己逐网格着色，就等于开了第二条着色路径，
    /// 于是「面板拖了、画面对了」只在这条私路上成立（`demo_render` 对接要求第 2 条）。
    /// `force_empty_lights` 传真 = 把灯表换成空切片，用来证明「灯清空后画面只剩 ambient」。
    fn render_with(light: &mut Lighting, dome_only: bool) -> Vec<u32> {
        use geom23_3d::uv_sphere_with;
        use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind, Plan};
        use geom23_render::pipeline::SurfaceParams;
        use geom23_render::soft::Cull;

        let mut scene = Scene::empty();
        light.apply(&mut scene);
        let (w, h) = (160u32, 120u32);
        let mut view = BuiltinViewport::new(Kind::Cpu, (w, h));
        let ball = uv_sphere_with(32, 24);
        let cam = geom23_render::Camera::from_eye_target(
            Vec3::new(0.0, -4.0, 1.8),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            w as f32 / h as f32,
        );
        let items = [Item {
            mesh: ball.view(),
            // 球放大到几乎占满画面：整幅均亮里背景占比一高，灯开灯灭的差别就被稀释成噪声。
            model: geom23_core::math::Mat4::from_trs(
                Vec3::new(0.0, 0.0, 0.0),
                geom23_core::math::Quat::IDENTITY,
                Vec3::new(2.2, 2.2, 2.2),
            ),
            // 中灰而不是近白：灯一翻倍就顶到 255 的话，下面比亮度的断言会失去分辨力。
            base: Color::from_hex(0x9A9A9A),
            surface: SurfaceParams::default(),
            texture: None,
            tint: [1.0, 1.0, 1.0],
        }];
        let domes: Vec<Light> = scene
            .lights
            .iter()
            .copied()
            .filter(|l| matches!(l, Light::Dome(_)))
            .collect();
        let f = light.frame();
        let plan = Plan {
            cam: &cam,
            render: (w, h),
            view: None,
            viewport: (w, h),
            items: &items,
            sky: f.atmosphere,
            sky_tint: None,
            // 不铺天空：底色纯黑，亮起来的部分只可能来自灯与环境光。
            skylight: false,
            // USD规范要求：环境照明只来自灯表里的 `DomeLight`（§10.4）；只要 Dome 就是「只剩环境」的那一档。
            lights: if dome_only { &domes } else { &scene.lights },
            // 球要两面都画，否则半球内壁被剔掉、比亮度会被几何缺块影响。
            cull: Some(Cull::None),
            // 把手层：本案例当前不画（demo_handler 已接入视口，接线逐案例落）。
            handles: None,
            handles_on_top: false,
        };
        view.draw_cpu_only(&plan);
        view.target().pixels().to_vec()
    }

    fn mean(px: &[u32]) -> f32 {
        let sum: u64 = px
            .iter()
            .map(|p| ((p >> 16) & 0xFF) as u64 + ((p >> 8) & 0xFF) as u64 + (p & 0xFF) as u64)
            .sum();
        sum as f32 / (px.len().max(1) as f32 * 3.0)
    }

    /// 上半 / 下半屏的平均亮度。像素是行优先，所以前半段就是上半屏。
    /// 顶灯在球正上方，被它照到的是球的上半 → 「被照那侧」= 上半屏。
    fn halves(px: &[u32]) -> (f32, f32) {
        let mid = px.len() / 2;
        (mean(&px[..mid]), mean(&px[mid..]))
    }

    /// 只留点光的档：太阳压到地平线下、另两盏关掉，这样亮度的差别全归点光。
    ///
    /// 点光强度提到 4.0：默认 1.1 摆在 4.4 m 高处，平方衰减后只剩 0.09 量级，
    /// 比环境光还弱，「开灯 / 关灯」的差别会淹在噪声里——那是测试台的问题，不是灯的问题。
    fn only_point_lamp() -> Lighting {
        let mut light = Lighting::new();
        light.sky.state = geom23_render::sky::SunState::from_angles(-8.0, 305.0);
        light.lamps[0].intensity = 4.0;
        light.lamps[1].enabled = false;
        light.lamps[2].enabled = false;
        light
    }

    /// 滑条不是摆设：关掉点光，同一颗球必须**真的**变暗。
    ///
    /// 这条拦的是「面板能拖、画面不动」的假旋钮（`07` 号清单里最招人恨的那一类）。
    #[test]
    fn switching_a_lamp_off_darkens_the_picture() {
        let mut light = only_point_lamp();
        let on = mean(&render_with(&mut light, false));
        light.lamps[0].enabled = false;
        let off = mean(&render_with(&mut light, false));
        println!("点光 开 {on:.2} / 关 {off:.2}");
        // 阈值口径：货架的视口底色是深灰、环境光又把球整面照亮，所以关灯后**不会**掉到黑，
        // 亮度不可能再翻倍（旧版自己开软光栅、底色纯黑，才有 2× 那种读数）。
        // 这里要拦的是「拖了没反应」：开灯必须让整幅均亮涨三成以上、且绝对值涨够 3 级。
        assert!(
            on > off * 1.25 + 0.1 && on - off > 3.0,
            "关掉点光画面必须明显变暗（开 {on:.2} / 关 {off:.2}）"
        );
    }

    /// 验收：**灯都关掉后画面只剩 DomeLight 的环境照明**。
    ///
    /// 两件事一起验：灯都关掉渲染出来的像素，必须与「灯表只留 DomeLight」逐像素等同
    /// （没有任何一盏直射灯还在偷偷参与着色）；而画面又不是全黑（`DomeLight` 还在）。
    #[test]
    fn clearing_every_lamp_leaves_only_dome_light() {
        let mut light = only_point_lamp();
        for lamp in &mut light.lamps {
            lamp.enabled = false;
        }
        let ambient_only = render_with(&mut light, false);
        let cleared = render_with(&mut light, true);
        let worst = ambient_only
            .iter()
            .zip(&cleared)
            .map(|(a, b)| {
                (0..3)
                    .map(|s| {
                        let shift = 16 - s * 8;
                        (((a >> shift) & 0xFF) as i32 - ((b >> shift) & 0xFF) as i32).abs()
                    })
                    .max()
                    .unwrap_or(0)
            })
            .max()
            .unwrap_or(0);
        assert!(worst <= 2, "灯都关掉之后必须与空灯表一致（最大差 {worst}）");
        assert!(mean(&ambient_only) > 0.5, "环境光该把球照出来，不该是一片全黑");
    }

    /// 验收：**某盏灯强度翻倍时，被它照的那一侧变亮**。
    ///
    /// 顶灯在球正上方 → 上半屏变亮；同时下半屏不该跟着一样亮（否则说明是整体提亮，
    /// 比如有人偷偷动了 ambient 或天空，而不是这盏灯在起作用）。
    #[test]
    fn doubling_a_lamp_brightens_the_side_it_lights() {
        let mut light = only_point_lamp();
        let (top0, bottom0) = halves(&render_with(&mut light, false));
        light.lamps[0].intensity *= 2.0;
        let (top1, bottom1) = halves(&render_with(&mut light, false));
        println!("上半 {top0:.2} → {top1:.2} / 下半 {bottom0:.2} → {bottom1:.2}");
        assert!(top1 > top0 * 1.08, "强度翻倍，被照那侧必须明显变亮：{top0:.2} → {top1:.2}");
        assert!(
            (bottom1 - bottom0).abs() < (top1 - top0) * 0.8,
            "背光那侧不该跟着一样亮：下半 {bottom0:.2} → {bottom1:.2}，上半 +{:.2}",
            top1 - top0
        );
    }

    /// 面板是**数据**：灯列表每一行都在，点第 i 行就选中第 i 盏，参数键跟着换命名空间。
    ///
    /// 这条替代了原来「真跑一遍 egui 再往行上按鼠标」的测试：现在面板只交键与值，
    /// 回写路径就是 `apply_actions`，不需要窗口、不需要字体、不需要像素。
    #[test]
    fn picking_a_lamp_row_selects_it_and_the_keys_follow() {
        let mut light = Lighting::new();
        let rows = |l: &Lighting| -> Vec<(String, bool)> {
            l.spec()
                .iter()
                .flat_map(|s| s.rows.iter())
                .find_map(|r| match r {
                    Row::Choices { key, items, .. } if key == K_PICK => {
                        Some(items.iter().map(|c| (c.key.clone(), c.selected)).collect())
                    }
                    _ => None,
                })
                .unwrap_or_default()
        };
        let list = rows(&light);
        assert_eq!(list.len(), 3, "默认三盏灯各一行");
        assert!(list[0].1, "开机编辑第一盏");

        light.apply_actions(&[Action::Pick {
            key: K_PICK.to_owned(),
            index: 1,
        }]);
        assert_eq!(light.selected, 1);
        let list = rows(&light);
        assert!(list[1].1 && !list[0].1, "选中标记必须跟着走");

        // 参数行的键带上「第几盏」：换盏之后同一行滑条写到另一盏上。
        light.apply_actions(&[Action::Slider {
            key: format!("{K_PARAM}lamp.1.intensity"),
            value: 2.5,
        }]);
        assert!((light.lamps[1].intensity - 2.5).abs() < 1e-6);
        assert!((light.lamps[0].intensity - 2.5).abs() > 1e-6, "不许写到别的灯上");
    }

    /// 色值输入框写对了就落地，写错了整条丢掉（真值不被半个错的色值改坏）。
    #[test]
    fn only_a_valid_hex_changes_the_lamp_color() {
        let mut light = Lighting::new();
        let before = light.lamps[0].color;
        light.apply_actions(&[Action::Text {
            key: K_HEX.to_owned(),
            text: "#zz".to_owned(),
        }]);
        assert_eq!(light.lamps[0].color, before);
        light.apply_actions(&[Action::Text {
            key: K_HEX.to_owned(),
            text: "#8B95FF".to_owned(),
        }]);
        assert_ne!(light.lamps[0].color, before);
    }

    /// 色值框走**缓冲**：打到一半的文本必须活到下一帧，真值变了才刷新。
    ///
    /// 这条守的是「面板每帧现算文本」那个坑：`spec()` 若每帧从 `lamp.color` 生成 `#RRGGBB`，
    /// 用户敲的 `#FF0` 会被下一帧整条冲掉，框里永远输不完一个色值。
    #[test]
    fn the_hex_field_keeps_half_typed_text_until_the_color_changes() {
        let mut light = Lighting::new();
        let shown = |l: &Lighting| -> String {
            l.spec()
                .into_iter()
                .flat_map(|s| s.rows)
                .find_map(|r| match r {
                    Row::TextField { key, text, .. } if key == K_HEX => Some(text),
                    _ => None,
                })
                .expect("选中的灯应有色值行")
        };
        assert!(shown(&light).starts_with('#'), "一开始显示当前色值");
        // 打到一半：解析不出来，但这一帧之后框里必须还是它。
        light.apply_actions(&[Action::Text {
            key: K_HEX.to_owned(),
            text: "#FF0".to_owned(),
        }]);
        assert_eq!(shown(&light), "#FF0", "半截文本不能被下一帧现算的值冲掉");
        // 真值被别处改（RGB 滑条 / 换灯）→ 缓冲必须跟上，否则框里显示的是旧色。
        let selected = light.selected;
        light.lamps[selected].color = [0.0, 0.5, 1.0];
        light.apply_actions(&[]);
        assert_eq!(shown(&light), "#0080FF", "真值变了，框里要跟着变");
    }

    /// 总开关关掉时天光三组整块不出（不留拖不动的假旋钮），三组在开的时候必须都在。
    #[test]
    fn the_sky_groups_disappear_when_the_master_switch_is_off() {
        let mut light = Lighting::new();
        let titles = |l: &Lighting| -> Vec<String> {
            l.spec().into_iter().map(|s| s.title).collect()
        };
        let on = titles(&light);
        for group in &GROUPS {
            assert!(on.iter().any(|t| t == group.title), "缺了 {} 这一组", group.title);
        }
        light.apply_actions(&[Action::Toggle {
            key: K_SKY_ON.to_owned(),
            on: false,
        }]);
        assert!(!light.sky_on);
        let off = titles(&light);
        for group in &GROUPS {
            assert!(!off.iter().any(|t| t == group.title), "关掉之后不该还有 {}", group.title);
        }
    }
}
