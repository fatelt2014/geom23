// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §10 光：`LightKind`（六种）/ `Shaping` / `LightParams` / `LightAsset`。
//! 参数和返回：纯数据结构；`LightAsset::effective_intensity` 做归一化与曝光折算。
//! 一般用法：朝向只由 `xform` + 局部 `−Z` 决定，禁止另设 `dir` 字段（10.1）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§10（10.1–10.4）、§18 光照对照。

use crate::types::{Animated, ColorLinear, ScenePath, TextureId, Xform};

/// 物理亮度 → 线性亮度的唯一换算常量（10.3）。
pub const LIGHT_INTENSITY_SCALE: f32 = 1.0 / 50_000.0;

/// 锥形整形默认半角（度）：90 = 半球，不收缩（10.2）。
pub const DEFAULT_CONE_ANGLE_DEG: f32 = 90.0;

/// `inputs:diffuse` / `inputs:specular` 默认值：USD 规范两路默认都收（1.0）。
pub const DEFAULT_LIGHT_DIFFUSE: f32 = 1.0;
/// 见 [`DEFAULT_LIGHT_DIFFUSE`]。
pub const DEFAULT_LIGHT_SPECULAR: f32 = 1.0;

/// 灯的种类。六种，与 USD 一一对应（§10）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    /// 平行光。USD: `DistantLight`。参数：`angle_deg`（角直径，默认 0.53）。
    Distant,
    /// 球光。USD: `SphereLight`。参数：`radius`（发光球半径，不是衰减参考半径）。
    Sphere,
    /// 矩形面光。USD: `RectLight`。参数：`width`/`height`（全长）。
    Rect,
    /// 圆盘面光。USD: `DiskLight`。
    Disk,
    /// 柱面光。USD: `CylinderLight`。
    Cylinder,
    /// 穹顶环境光。USD: `DomeLight`。极轴 +Z。
    Dome,
}

/// 锥形整形。任何灯都能挂，不再有单独的「聚光灯」类型（§10）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// 锥半角，度，从轴量起。默认 90（= 半球，不收缩）。禁止当全角用。
    pub cone_angle_deg: f32,
    /// 边缘软化 0..1。内角 = 外角 × (1 − softness)。
    pub cone_softness: f32,
    /// 强度衰减焦距（可选）。
    pub focus: Option<f32>,
}

impl Default for Shaping {
    fn default() -> Self {
        Self {
            cone_angle_deg: DEFAULT_CONE_ANGLE_DEG,
            cone_softness: 0.0,
            focus: None,
        }
    }
}

impl Shaping {
    /// 内角（度）：`outer × (1 − softness)`（§10 验收 `cone_angle_is_half_angle`）。
    pub fn inner_angle_deg(&self) -> f32 {
        self.cone_angle_deg * (1.0 - self.cone_softness)
    }
}

/// 灯的专属参数，按种类取用（§10）。
#[derive(Clone, Debug, PartialEq)]
pub enum LightParams {
    Distant {
        /// 角直径，度，默认 0.53。
        angle_deg: f32,
    },
    /// `radius` 是发光体半径（米），不是衰减参考半径。
    Sphere { radius: f32, treat_as_point: bool },
    Rect { width: f32, height: f32 },
    Disk { radius: f32 },
    Cylinder { radius: f32, height: f32 },
    Dome {
        texture: Option<TextureId>,
        color: ColorLinear,
    },
}

impl LightParams {
    /// 与 `LightKind` 是否配套（防止 `Distant` 灯挂 `Rect` 参数）。
    pub fn matches(&self, kind: LightKind) -> bool {
        matches!(
            (self, kind),
            (Self::Distant { .. }, LightKind::Distant)
                | (Self::Sphere { .. }, LightKind::Sphere)
                | (Self::Rect { .. }, LightKind::Rect)
                | (Self::Disk { .. }, LightKind::Disk)
                | (Self::Cylinder { .. }, LightKind::Cylinder)
                | (Self::Dome { .. }, LightKind::Dome)
        )
    }

    /// 该种类的 USD schema 类型名（§18）。
    pub fn usd_type_name(kind: LightKind) -> &'static str {
        match kind {
            LightKind::Distant => "DistantLight",
            LightKind::Sphere => "SphereLight",
            LightKind::Rect => "RectLight",
            LightKind::Disk => "DiskLight",
            LightKind::Cylinder => "CylinderLight",
            LightKind::Dome => "DomeLight",
        }
    }
}

/// 灯资产（§10）。
#[derive(Clone, Debug, PartialEq)]
pub struct LightAsset {
    /// 稳定路径。
    pub path: ScenePath,
    /// 种类。
    pub kind: LightKind,
    /// 位姿。USD 灯沿局部 −Z 发射；朝向只由 `xform`（`xformOpOrder`）决定，禁止另设 `dir` 字段。
    pub xform: Xform,
    /// 颜色，线性。
    pub color: Animated<ColorLinear>,
    /// 强度。含义由 `normalize` 决定：true 时 1.0 = 满档；false 时是物理亮度（尼特）。
    pub intensity: Animated<f32>,
    /// 曝光指数，实际亮度再乘 2^exposure。
    pub exposure: f32,
    /// 强度是否归一化。决定 intensity 是相对还是物理；两种都要实现（10.3）。
    pub normalize: bool,
    /// USD `inputs:diffuse`（0..1，默认 1.0）：漫反射项是否吃这盏灯。
    pub diffuse: f32,
    /// USD `inputs:specular`（0..1，默认 1.0）：镜面项是否吃这盏灯。
    pub specular: f32,
    /// 锥形整形，`None` = 不收缩。
    pub shaping: Option<Shaping>,
    /// 种类专属参数。
    pub params: LightParams,
}

impl LightAsset {
    /// 在给定时刻的有效强度（线性）：归一化时直接取 intensity，否则乘 `1/50_000`；
    /// 再乘 `2^exposure`（10.3）。
    pub fn effective_intensity(&self, time: f64) -> f32 {
        let base = self.intensity.eval(time);
        let scaled = if self.normalize {
            base
        } else {
            base * LIGHT_INTENSITY_SCALE
        };
        scaled * 2.0_f32.powf(self.exposure)
    }

    /// 形状参数与种类是否一致。
    pub fn is_consistent(&self) -> bool {
        self.params.matches(self.kind)
    }
}
