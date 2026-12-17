// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染求值层的 USD 灯光模型——**六种灯 + `Shaping`**，与 `geom23_usd::light` 同语义（规范 §10）。
//! 参数和返回：`Light`（`Distant / Sphere / Rect / Disk / Cylinder / Dome`）；`Light::irradiance` 出线性辐照度。
//! 命名（规范 §27.2）：`Distant.dir` 是指向光源的 `L`；其余灯的 `travel` 是灯局部 `−Z` 的发射方向 `t`；
//!   灯沿局部 `−Z` 发射（§10.1）；`Shaping` 是锥形整形（§10.2）；`radius` 是 USD `inputs:radius`（发光体半径）。
//! 一般用法：场景 `lights` 里放若干 `Light`（`Dome` 为环境照明，§10.4），三档渲染共用本文件的求值公式。

use geom23_core::math::{Color, Vec3};
use geom23_gpu::scene::{
    GpuLight, LightTable, LIGHT_KIND_CYLINDER, LIGHT_KIND_DISK, LIGHT_KIND_DISTANT, LIGHT_KIND_RECT,
    LIGHT_KIND_SPHERE,
};

/// 面板滑条的上限（相对强度）。案例把 `0..=INTENSITY_MAX` 折成线性值再交给灯。
pub const INTENSITY_MAX: f32 = 10.0;

/// 物理亮度 → 线性亮度的唯一换算常量（规范 §10.3）。
pub const LIGHT_INTENSITY_SCALE: f32 = 1.0 / 50_000.0;

/// 锥形整形默认半角（度）：90 = 半球，不收缩（§10.2）。
pub const DEFAULT_CONE_ANGLE_DEG: f32 = 90.0;

/// 锥形整形（规范 §10.2）。任何灯都能挂，不再有独立的「聚光灯」种类。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// 锥半角（度，从轴量起）；默认 90（不收缩）。**不是**全角。
    pub cone_angle_deg: f32,
    /// 边缘软化 0..1：内角 = 外角 × (1 − softness)。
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
    /// 内角（度）：`outer × (1 − softness)`。
    pub fn inner_angle_deg(&self) -> f32 {
        self.cone_angle_deg * (1.0 - self.cone_softness)
    }

    /// 给定 `cos_theta`（发射方向与指向该点方向的夹角余弦）的锥权重 0..1。
    fn weight(&self, cos_theta: f32) -> f32 {
        let outer = self.cone_angle_deg.clamp(0.0, 180.0).to_radians().cos();
        let inner = self.inner_angle_deg().clamp(0.0, 180.0).to_radians().cos();
        smoothstep(outer, inner, cos_theta)
    }
}

/// 有效强度：归一化时取 `intensity`，否则乘 `1/50_000`；再乘 `2^exposure`（§10.3）。
fn effective(intensity: f32, exposure: f32, normalize: bool) -> f32 {
    let base = if normalize {
        intensity
    } else {
        intensity * LIGHT_INTENSITY_SCALE
    };
    base * 2.0_f32.powf(exposure)
}

/// 平行光。USD: `DistantLight`。全场景同一方向、无衰减。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distant {
    /// 指向光源的单位向量 `L`（§27.2）；光沿 `−dir` 行进，即灯的局部 `−Z`。
    pub dir: Vec3,
    pub color: Color,
    /// 强度：`normalize = true` 时是相对档位，否则是物理亮度（尼特）。
    pub intensity: f32,
    /// 角直径（度），默认 0.53（USD `inputs:angle`）。
    pub angle_deg: f32,
    /// 曝光指数。
    pub exposure: f32,
    /// 强度是否归一化。
    pub normalize: bool,
    /// 锥形整形。
    pub shaping: Option<Shaping>,
    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1，默认 1.0）。
    pub diffuse: f32,
    /// 镜面贡献权重（USD `inputs:specular`，0..1，默认 1.0）。
    pub specular: f32,
}

impl Distant {
    pub const fn new(dir: Vec3, color: Color, intensity: f32) -> Self {
        Self {
            dir,
            color,
            intensity,
            angle_deg: 0.53,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    /// 仰角/方位 → 太阳，`dir` 是**指向光源**的单位向量 `L`（`+Z` 为上、方位从 `+X` 转向 `+Y`）。
    pub fn from_angles(elev_deg: f32, azim_deg: f32) -> Self {
        let e = elev_deg.clamp(-90.0, 90.0).to_radians();
        let a = azim_deg.to_radians();
        Self {
            dir: Vec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin()).normalized_or_zero(),
            ..Self::new(Vec3::Z, Color::WHITE, 1.0)
        }
    }

    /// `from_angles` 的逆：从 `dir` 取回 `(高度角, 方位角)`（度）。
    pub fn angles(&self) -> (f32, f32) {
        let d = self.dir.normalized_or_zero();
        let elev = d.z.clamp(-1.0, 1.0).asin().to_degrees();
        let azim = d.y.atan2(d.x).to_degrees().rem_euclid(360.0);
        (elev, azim)
    }

    /// 太阳圆盘的**半角**（弧度）：`angle_deg` 是 USD `inputs:angle`（度、**角直径**），
    /// 折半再转弧度。全仓唯一换算点（`00_doc/知识库/渲染基本公式.md` §16）。
    pub fn sun_radius_rad(&self) -> f32 {
        self.angle_deg.max(0.0).to_radians() * 0.5
    }
}

impl Default for Distant {
    fn default() -> Self {
        Self {
            dir: Vec3::new(0.4, 0.8, 0.45).normalized_or_zero(),
            color: Color::WHITE,
            intensity: 0.82,
            angle_deg: 0.53,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }
}

/// 球光。USD: `SphereLight`。`radius` 是发光球半径（米，`inputs:radius`），不是衰减参考半径。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    pub center: Vec3,
    /// 发光球半径（米，USD `inputs:radius`）。
    pub radius: f32,
    /// 灯局部 `−Z` 的发射方向（世界系）；默认 `(0, 0, -1)`。
    pub travel: Vec3,
    pub color: Color,
    pub intensity: f32,
    pub exposure: f32,
    pub normalize: bool,
    pub shaping: Option<Shaping>,
    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1，默认 1.0）。
    pub diffuse: f32,
    /// 镜面贡献权重（USD `inputs:specular`，0..1，默认 1.0）。
    pub specular: f32,
}

impl Sphere {
    pub const fn new(center: Vec3, radius: f32, color: Color, intensity: f32) -> Self {
        Self {
            center,
            radius,
            travel: Vec3::new(0.0, 0.0, -1.0),
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    /// 带锥形整形的球光（USD 的「聚光」= `SphereLight` + `Shaping`）。
    pub const fn spot(
        center: Vec3,
        travel: Vec3,
        radius: f32,
        cone_angle_deg: f32,
        cone_softness: f32,
        color: Color,
        intensity: f32,
    ) -> Self {
        Self {
            center,
            radius,
            travel,
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            shaping: Some(Shaping {
                cone_angle_deg,
                cone_softness,
                focus: None,
            }),
            diffuse: 1.0,
            specular: 1.0,
        }
    }
}

/// 矩形面光。USD: `RectLight`。`width`/`height` 是**全长**（米）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub center: Vec3,
    /// 灯局部 `−Z` 的发射方向（世界系）。
    pub travel: Vec3,
    /// 全宽（米，USD `inputs:width`）。
    pub width: f32,
    /// 全高（米，USD `inputs:height`）。
    pub height: f32,
    pub color: Color,
    pub intensity: f32,
    pub exposure: f32,
    pub normalize: bool,
    pub shaping: Option<Shaping>,
    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1，默认 1.0）。
    pub diffuse: f32,
    /// 镜面贡献权重（USD `inputs:specular`，0..1，默认 1.0）。
    pub specular: f32,
}

impl Rect {
    pub const fn new(
        center: Vec3,
        travel: Vec3,
        width: f32,
        height: f32,
        color: Color,
        intensity: f32,
    ) -> Self {
        Self {
            center,
            travel,
            width,
            height,
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }
}

/// 圆盘面光。USD: `DiskLight`。`radius` 是圆盘半径（米）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    pub center: Vec3,
    /// 灯局部 `−Z` 的发射方向（世界系）。
    pub travel: Vec3,
    /// 圆盘半径（米，USD `inputs:radius`）。
    pub radius: f32,
    pub color: Color,
    pub intensity: f32,
    pub exposure: f32,
    pub normalize: bool,
    pub shaping: Option<Shaping>,
    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1，默认 1.0）。
    pub diffuse: f32,
    /// 镜面贡献权重（USD `inputs:specular`，0..1，默认 1.0）。
    pub specular: f32,
}

impl Disk {
    pub const fn new(center: Vec3, travel: Vec3, radius: f32, color: Color, intensity: f32) -> Self {
        Self {
            center,
            travel,
            radius,
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }
}

/// 柱面光。USD: `CylinderLight`。`radius` 是柱半径、`height` 是全长（米）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    pub center: Vec3,
    /// 灯局部 `−Z` 的发射方向（世界系）。
    pub travel: Vec3,
    /// 柱半径（米，USD `inputs:radius`）。
    pub radius: f32,
    /// 柱全长（米，USD `inputs:height`）。
    pub height: f32,
    pub color: Color,
    pub intensity: f32,
    pub exposure: f32,
    pub normalize: bool,
    pub shaping: Option<Shaping>,
    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1，默认 1.0）。
    pub diffuse: f32,
    /// 镜面贡献权重（USD `inputs:specular`，0..1，默认 1.0）。
    pub specular: f32,
}

impl Cylinder {
    pub const fn new(
        center: Vec3,
        travel: Vec3,
        radius: f32,
        height: f32,
        color: Color,
        intensity: f32,
    ) -> Self {
        Self {
            center,
            travel,
            radius,
            height,
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            shaping: None,
            diffuse: 1.0,
            specular: 1.0,
        }
    }
}

/// 穹顶环境光。USD: `DomeLight`——环境照明的**唯一**来源（规范 §10.4），极轴 `+Z`。
///
/// `sky` 是它的程序化贴图参数（USD 的 `inputs:texture:file` 换成本仓的 sidecar，§10.4）：
/// 背景梯度与环境方向色都从这里取，场景里**没有**第二份天空字段。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dome {
    pub color: Color,
    pub intensity: f32,
    pub exposure: f32,
    pub normalize: bool,
    /// USD `inputs:diffuse`（0..1，默认 1.0）：穹顶收不收漫反射那一路。
    ///
    /// 六种灯**都有**这两个输入（`Distant` / `Sphere` / `Rect` / `Disk` / `Cylinder` 见各自结构体），
    /// 穹顶不许例外：它只是不进直接光表，进的是环境项（`diffuse_irradiance` / `specular_irradiance`）。
    pub diffuse: f32,
    /// USD `inputs:specular`（0..1，默认 1.0）：穹顶收不收镜面那一路。
    pub specular: f32,
    /// 程序化天空两色（天顶 / 地平，线性 RGB）。
    pub sky: crate::scene::Sky,
}

impl Dome {
    pub const fn new(color: Color, intensity: f32) -> Self {
        Self {
            color,
            intensity,
            exposure: 0.0,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
            sky: crate::scene::Sky::DEFAULT,
        }
    }

    /// 带天空参数的穹顶（`DomeLight` 的程序化贴图，sidecar）。
    pub const fn with_sky(mut self, sky: crate::scene::Sky) -> Self {
        self.sky = sky;
        self
    }

    /// 由旧的标量环境光值构造一盏等亮度的白色 Dome（迁移辅助）。
    pub fn from_ambient(level: f32) -> Self {
        Self::new(Color::WHITE, if level.is_finite() { level } else { 0.0 })
    }

    /// 线性辐照度（RGB）：均匀穹顶在漫反射面上的环境项。
    pub fn irradiance(&self) -> [f32; 3] {
        let i = effective(self.intensity, self.exposure, self.normalize);
        if !i.is_finite() || i <= 0.0 {
            return [0.0; 3];
        }
        let c = geom23_core::math::color::Rgba::from_srgb8(self.color);
        [c.r * i, c.g * i, c.b * i]
    }

    /// 漫反射那一路的环境辐照度（`irradiance × inputs:diffuse`）。
    pub fn diffuse_irradiance(&self) -> [f32; 3] {
        let e = self.irradiance();
        let d = clamp01(self.diffuse);
        [e[0] * d, e[1] * d, e[2] * d]
    }

    /// 镜面那一路的环境辐照度（`irradiance × inputs:specular`）。
    pub fn specular_irradiance(&self) -> [f32; 3] {
        let e = self.irradiance();
        let s = clamp01(self.specular);
        [e[0] * s, e[1] * s, e[2] * s]
    }
}

impl Default for Dome {
    fn default() -> Self {
        Self::new(Color::WHITE, 0.16)
    }
}

/// 一盏 USD 灯。六种种类与 USD 一一对应（规范 §10）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Distant(Distant),
    Sphere(Sphere),
    Rect(Rect),
    Disk(Disk),
    Cylinder(Cylinder),
    Dome(Dome),
}

impl Default for Light {
    fn default() -> Self {
        Self::Distant(Distant::default())
    }
}

impl Light {
    /// 光的颜色（六种灯都有）。
    pub fn color(&self) -> Color {
        match self {
            Self::Distant(l) => l.color,
            Self::Sphere(l) => l.color,
            Self::Rect(l) => l.color,
            Self::Disk(l) => l.color,
            Self::Cylinder(l) => l.color,
            Self::Dome(l) => l.color,
        }
    }

    /// 线性有效强度（含 `normalize` 与 `exposure` 折算）。
    pub fn intensity(&self) -> f32 {
        match self {
            Self::Distant(l) => effective(l.intensity, l.exposure, l.normalize),
            Self::Sphere(l) => effective(l.intensity, l.exposure, l.normalize),
            Self::Rect(l) => effective(l.intensity, l.exposure, l.normalize),
            Self::Disk(l) => effective(l.intensity, l.exposure, l.normalize),
            Self::Cylinder(l) => effective(l.intensity, l.exposure, l.normalize),
            Self::Dome(l) => effective(l.intensity, l.exposure, l.normalize),
        }
    }

    /// 平行光的方向（指向光源 `L`）。只有 `Distant` 有。
    pub fn distant_dir(&self) -> Option<Vec3> {
        match self {
            Self::Distant(l) => Some(l.dir.normalized_or_zero()),
            _ => None,
        }
    }

    /// 平行光的方向（指向光源 `L`）——兼容旧名 `sun_dir`。
    pub fn sun_dir(&self) -> Option<Vec3> {
        self.distant_dir()
    }

    /// 平行光的 `(高度角, 方位角)`。
    pub fn distant_angles(&self) -> Option<(f32, f32)> {
        match self {
            Self::Distant(l) => Some(l.angles()),
            _ => None,
        }
    }

    /// 平行光的 `(高度角, 方位角)`——兼容旧名 `sun_angles`。
    pub fn sun_angles(&self) -> Option<(f32, f32)> {
        self.distant_angles()
    }

    /// 改平行光朝向（保留颜色与强度）。
    pub fn set_distant_angles(&mut self, elev_deg: f32, azim_deg: f32) {
        if let Self::Distant(l) = self {
            l.dir = Distant::from_angles(elev_deg, azim_deg).dir;
        }
    }

    /// 兼容旧名 `set_sun_angles`。
    pub fn set_sun_angles(&mut self, elev_deg: f32, azim_deg: f32) {
        self.set_distant_angles(elev_deg, azim_deg);
    }

    /// 该灯的发射轴（灯局部 `−Z` 的世界方向）：`Distant` 取 `−dir`，其余取 `travel`；`Dome` 为 `None`。
    pub fn travel(&self) -> Option<Vec3> {
        match self {
            Self::Distant(l) => Some(-l.dir.normalized_or_zero()),
            Self::Sphere(l) => Some(l.travel.normalized_or_zero()),
            Self::Rect(l) => Some(l.travel.normalized_or_zero()),
            Self::Disk(l) => Some(l.travel.normalized_or_zero()),
            Self::Cylinder(l) => Some(l.travel.normalized_or_zero()),
            Self::Dome(_) => None,
        }
    }

    /// 漫反射贡献权重（USD `inputs:diffuse`，0..1）。六类灯都有，默认 1.0。
    pub fn diffuse(&self) -> f32 {
        clamp01(match self {
            Self::Distant(l) => l.diffuse,
            Self::Sphere(l) => l.diffuse,
            Self::Rect(l) => l.diffuse,
            Self::Disk(l) => l.diffuse,
            Self::Cylinder(l) => l.diffuse,
            Self::Dome(l) => l.diffuse,
        })
    }

    /// 镜面贡献权重（USD `inputs:specular`，0..1）。六类灯都有，默认 1.0。
    pub fn specular(&self) -> f32 {
        clamp01(match self {
            Self::Distant(l) => l.specular,
            Self::Sphere(l) => l.specular,
            Self::Rect(l) => l.specular,
            Self::Disk(l) => l.specular,
            Self::Cylinder(l) => l.specular,
            Self::Dome(l) => l.specular,
        })
    }

    /// 改 `inputs:diffuse`：夹到 0..1，`NaN` 忽略（保留上一档）。
    pub fn set_diffuse(&mut self, v: f32) {
        if v.is_finite() {
            match self {
                Self::Distant(l) => l.diffuse = v.clamp(0.0, 1.0),
                Self::Sphere(l) => l.diffuse = v.clamp(0.0, 1.0),
                Self::Rect(l) => l.diffuse = v.clamp(0.0, 1.0),
                Self::Disk(l) => l.diffuse = v.clamp(0.0, 1.0),
                Self::Cylinder(l) => l.diffuse = v.clamp(0.0, 1.0),
                Self::Dome(l) => l.diffuse = v.clamp(0.0, 1.0),
            }
        }
    }

    /// 改 `inputs:specular`：夹到 0..1，`NaN` 忽略（保留上一档）。
    pub fn set_specular(&mut self, v: f32) {
        if v.is_finite() {
            match self {
                Self::Distant(l) => l.specular = v.clamp(0.0, 1.0),
                Self::Sphere(l) => l.specular = v.clamp(0.0, 1.0),
                Self::Rect(l) => l.specular = v.clamp(0.0, 1.0),
                Self::Disk(l) => l.specular = v.clamp(0.0, 1.0),
                Self::Cylinder(l) => l.specular = v.clamp(0.0, 1.0),
                Self::Dome(l) => l.specular = v.clamp(0.0, 1.0),
            }
        }
    }

    /// 锥形整形参数（`Dome` 没有）。
    pub fn shaping(&self) -> Option<Shaping> {
        match self {
            Self::Distant(l) => l.shaping,
            Self::Sphere(l) => l.shaping,
            Self::Rect(l) => l.shaping,
            Self::Disk(l) => l.shaping,
            Self::Cylinder(l) => l.shaping,
            Self::Dome(_) => None,
        }
    }

    /// 从表面点指向光源的方向 + 该项的强度权重（衰减 × 锥形 × 立体角）。
    pub fn incident(&self, point: Vec3) -> (Vec3, f32) {
        match self {
            Self::Distant(l) => (l.dir.normalized_or_zero(), 1.0),
            Self::Sphere(l) => {
                let v = l.center - point;
                let d = v.length();
                if !d.is_finite() || d <= f32::EPSILON {
                    return (Vec3::ZERO, 0.0);
                }
                let to_light = v / d;
                let r = positive(l.radius);
                // 软球形式因子 r² / (r² + d²)：d = r 时正好 0.5。
                let mut weight = (r * r) / (r * r + d * d);
                if let Some(sh) = l.shaping {
                    let axis = l.travel.normalized_or_zero();
                    weight *= sh.weight((-to_light).dot(axis));
                }
                if weight <= 0.0 {
                    return (Vec3::ZERO, 0.0);
                }
                (to_light, weight)
            }
            Self::Rect(l) => {
                let v = l.center - point;
                let d = v.length();
                if !d.is_finite() || d <= f32::EPSILON {
                    return (Vec3::ZERO, 0.0);
                }
                let to_light = v / d;
                let axis = l.travel.normalized_or_zero();
                let facing = axis.dot(-to_light).max(0.0);
                if facing <= 0.0 {
                    return (Vec3::ZERO, 0.0);
                }
                let mut facing = facing;
                if let Some(sh) = l.shaping {
                    facing *= sh.weight((-to_light).dot(axis));
                }
                let area = l.width.abs() * l.height.abs();
                let solid = (area / (core::f32::consts::PI * d * d)).clamp(0.0, 1.0);
                (to_light, solid * facing)
            }
            Self::Disk(l) => {
                let v = l.center - point;
                let d = v.length();
                if !d.is_finite() || d <= f32::EPSILON {
                    return (Vec3::ZERO, 0.0);
                }
                let to_light = v / d;
                let axis = l.travel.normalized_or_zero();
                let facing = axis.dot(-to_light).max(0.0);
                if facing <= 0.0 {
                    return (Vec3::ZERO, 0.0);
                }
                let mut facing = facing;
                if let Some(sh) = l.shaping {
                    facing *= sh.weight((-to_light).dot(axis));
                }
                let r = l.radius.abs();
                let solid = (r * r / (d * d)).clamp(0.0, 1.0);
                (to_light, solid * facing)
            }
            Self::Cylinder(l) => {
                let v = l.center - point;
                let d = v.length();
                if !d.is_finite() || d <= f32::EPSILON {
                    return (Vec3::ZERO, 0.0);
                }
                let to_light = v / d;
                let axis = l.travel.normalized_or_zero();
                let facing = axis.dot(-to_light).max(0.0);
                if facing <= 0.0 {
                    return (Vec3::ZERO, 0.0);
                }
                let mut facing = facing;
                if let Some(sh) = l.shaping {
                    facing *= sh.weight((-to_light).dot(axis));
                }
                let area = 2.0 * core::f32::consts::PI * l.radius.abs() * l.height.abs();
                let solid = (area / (core::f32::consts::PI * d * d)).clamp(0.0, 1.0);
                (to_light, solid * facing)
            }
            Self::Dome(_) => (Vec3::ZERO, 0.0),
        }
    }

    /// 本灯的**漫反射项**（不含 Dome 环境项，环境项由 `irradiance` 加一次）。
    pub fn diffuse_irradiance(&self, point: Vec3, normal: Vec3, visibility: f32) -> [f32; 3] {
        if matches!(self, Self::Dome(_)) {
            return [0.0; 3];
        }
        let intensity = self.intensity();
        if !intensity.is_finite() || intensity <= 0.0 {
            return [0.0; 3];
        }
        let (to_light, weight) = self.incident(point);
        if weight <= 0.0 || !weight.is_finite() {
            return [0.0; 3];
        }
        let lambert = normal.dot(to_light).max(0.0) * visibility.clamp(0.0, 1.0);
        if lambert <= 0.0 {
            return [0.0; 3];
        }
        // `inputs:diffuse` 只收漫反射这一路（镜面在 BRDF 里按 `specular` 收）。
        let w = intensity * weight * lambert * self.diffuse();
        let c = geom23_core::math::color::Rgba::from_srgb8(self.color());
        [c.r * w, c.g * w, c.b * w]
    }

    /// 本灯的直接光 + 给定 Dome 的环境项（§10.4：环境照明来自 DomeLight）。
    pub fn irradiance(
        &self,
        point: Vec3,
        normal: Vec3,
        visibility: f32,
        dome: &Dome,
    ) -> [f32; 3] {
        let amb = dome.irradiance();
        let d = self.diffuse_irradiance(point, normal, visibility);
        [amb[0] + d[0], amb[1] + d[1], amb[2] + d[2]]
    }
}

/// 灯表里 `DomeLight` 的环境亮度：辐照度 Rec.709 加权后夹到 `0..=1`；没有 `Dome` 时为 0。
///
/// USD规范要求：环境照明只来自 `DomeLight`（规范 §10.4），标量口径一律由本函数派生。
pub fn environment_level(lights: &[Light]) -> f32 {    let e = lights
        .iter()
        .find_map(|l| match l {
            Light::Dome(d) => Some(d.irradiance()),
            _ => None,
        })
        .unwrap_or([0.0; 3]);
    (0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2]).clamp(0.0, 1.0)
}

/// 直接光的盏数（**`Dome` 不算**：它是环境项，不进直接光表）。
///
/// 用在哪：面板读数「灯表少 N 盏」的分子；与 [`gpu_light_table`] 同一个判据，
/// 免得读数说 5 盏、真正进 GPU 的却是别的数。
pub fn direct_light_count(lights: &[Light]) -> usize {
    lights
        .iter()
        .filter(|light| !matches!(light, Light::Dome(_)))
        .count()
}

impl Light {
    /// 折成一个 GPU 灯槽（`None` = `Dome`，它不进直接光表，走环境项）。
    ///
    /// **必须与 [`Light::incident`] 同式**：这里只折「跟点无关」的部分（半径²、面积/π、
    /// 2rh、锥角的余弦），点相关的距离/朝向/锥由着色器算。任何一处算错，
    /// 同一个场景在 CPU 档与 GPU 档就会是两个亮度（规范 §29 第 1 条）。
    pub fn gpu_slot(&self) -> Option<GpuLight> {
        let lin = geom23_core::math::color::Rgba::from_srgb8(self.color());
        let color_int = [lin.r, lin.g, lin.b, self.intensity()];
        // USD `inputs:diffuse` / `inputs:specular`（0..1）进灯表最后两个 vec4（`L_PARAM` 槽位）：
        // 光栅与光追共用同一张表（§29.3），着色器按 `param.diffuse` / `param.specular` 分别收两路。
        let ds = [self.diffuse(), self.specular(), 0.0, 0.0];
        // 锥角换算：着色器拿的是**余弦**，与 `Shaping::weight` 的 `outer/inner` 同一个取法。
        // `face` = 要不要乘面朝向（`axis·(−L)`）：只有面/盘/柱要。
        let flags = |shaping: Option<Shaping>, face: bool| -> [f32; 4] {
            let face_flag = if face { 1.0 } else { 0.0 };
            match shaping {
                Some(sh) => [
                    sh.cone_angle_deg.clamp(0.0, 180.0).to_radians().cos(),
                    sh.inner_angle_deg().clamp(0.0, 180.0).to_radians().cos(),
                    face_flag,
                    1.0,
                ],
                None => [0.0, 0.0, face_flag, 0.0],
            }
        };
        match self {
            // 环境项：不进直接光表。
            Self::Dome(_) => None,
            Self::Distant(l) => {
                let dir = l.dir.normalized_or_zero();
                Some(GpuLight {
                    place_kind: [dir.x, dir.y, dir.z, LIGHT_KIND_DISTANT],
                    color_int,
                    // 平行光无衰减；`num = 1` 让「分子/距离²」那条式子退化也不为 0。
                    axis_num: [0.0, 0.0, 0.0, 1.0],
                    // CPU `Distant::incident` **不吃 shaping**（恒 1），所以锥旗一律 0。
                    cone_flags: [0.0, 0.0, 0.0, 0.0],
                    diffuse_specular: ds,
                })
            }
            Self::Sphere(l) => {
                let r = positive(l.radius);
                let axis = l.travel.normalized_or_zero();
                Some(GpuLight {
                    place_kind: [l.center.x, l.center.y, l.center.z, LIGHT_KIND_SPHERE],
                    color_int,
                    axis_num: [axis.x, axis.y, axis.z, r * r],
                    cone_flags: flags(l.shaping, false),
                    diffuse_specular: ds,
                })
            }
            Self::Rect(l) => {
                let axis = l.travel.normalized_or_zero();
                let area = l.width.abs() * l.height.abs();
                Some(GpuLight {
                    place_kind: [l.center.x, l.center.y, l.center.z, LIGHT_KIND_RECT],
                    color_int,
                    axis_num: [axis.x, axis.y, axis.z, area / core::f32::consts::PI],
                    cone_flags: flags(l.shaping, true),
                    diffuse_specular: ds,
                })
            }
            Self::Disk(l) => {
                let axis = l.travel.normalized_or_zero();
                let r = l.radius.abs();
                Some(GpuLight {
                    place_kind: [l.center.x, l.center.y, l.center.z, LIGHT_KIND_DISK],
                    color_int,
                    axis_num: [axis.x, axis.y, axis.z, r * r],
                    cone_flags: flags(l.shaping, true),
                    diffuse_specular: ds,
                })
            }
            Self::Cylinder(l) => {
                let axis = l.travel.normalized_or_zero();
                // `solid = 2πrh / (πd²)` ⇒ 分子 `num = 2rh`。
                let num = 2.0 * l.radius.abs() * l.height.abs();
                Some(GpuLight {
                    place_kind: [l.center.x, l.center.y, l.center.z, LIGHT_KIND_CYLINDER],
                    color_int,
                    axis_num: [axis.x, axis.y, axis.z, num],
                    cone_flags: flags(l.shaping, true),
                    diffuse_specular: ds,
                })
            }
        }
    }
}

/// 把整张灯表折成 GPU 那一份（`Dome` 折进环境项，其余进灯槽；超 `LIGHT_CAP` 记进 `dropped`）。
///
/// 这是 CPU / GPU 灯表的**唯一**转换点：`Plan::env()` 的读数与 `GpuViewport` 上传的字节
/// 都从这里派生，两边不可能各数一遍（规范 §29.3）。
pub fn gpu_light_table(lights: &[Light]) -> LightTable {
    LightTable::from_slots(&lights.iter().filter_map(Light::gpu_slot).collect::<Vec<_>>())
}

/// GPU 侧灯表容量（= [`geom23_gpu::scene::LIGHT_CAP`]，8 槽）。
///
/// 为什么把常量转一次手：案例的面板读数要写「上限 N」，而 N 的唯一真源在 GPU 侧
/// 拉格（UBO 528 B / SPIR-V 8 段展开）。这里转一次，案例就不许自己写数字。
pub const GPU_LIGHT_CAP: usize = geom23_gpu::scene::LIGHT_CAP;

/// 灯表里 GPU **提交不了**的盏数（`0` = 整表都进去了）。
///
/// 与 [`gpu_light_table`] 同源：数的是真正被 `LIGHT_CAP` 截下来的盏，不是「减两盏」。
pub fn gpu_lights_dropped(lights: &[Light]) -> u32 {
    gpu_light_table(lights).dropped() as u32
}

/// 半径取正且有限，退化时按 1 米（不产生 NaN）。
fn positive(radius: f32) -> f32 {
    if radius.is_finite() && radius > f32::EPSILON {
        radius
    } else {
        1.0
    }
}

/// 平滑阶跃：`x <= lo` 给 0、`x >= hi` 给 1，中间三次曲线。
fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    if hi <= lo {
        return if x >= hi { 1.0 } else { 0.0 };
    }
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `0..=1` 夹紧；`NaN` 按 0（面板滑条 / USD `inputs:` 都可能给非有限值）。
fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::WHITE;

    #[test]
    fn distant_above_lights_a_floor_fully() {
        let sun = Light::Distant(Distant::new(Vec3::Y, WHITE, 1.0));
        let d = sun.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        assert!((d[0] - 1.0).abs() < 1e-6, "正上方、满强度 = 1：{:?}", d);
        let side = sun.diffuse_irradiance(Vec3::ZERO, Vec3::X, 1.0);
        assert_eq!(side, [0.0; 3]);
    }

    #[test]
    fn sphere_falls_off_to_half_at_the_radius() {
        let l = Light::Sphere(Sphere::new(Vec3::new(0.0, 2.0, 0.0), 2.0, WHITE, 1.0));
        let near = l.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        assert!(
            (near[0] - 0.5).abs() < 1e-6,
            "d = r 时衰减正好一半：{:?}",
            near
        );
        let far = l.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        assert!((far[0] - near[0]).abs() < 1e-6, "同一点同一结果（纯函数）");
    }

    #[test]
    fn shaping_cone_is_full_inside_the_inner_cone_and_dark_outside_the_outer() {
        // 球光在原点朝下，锥外半角 20°、softness 0.5 → 内半角 10°。
        let spot = Light::Sphere(Sphere::spot(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            10.0,
            20.0,
            0.5,
            WHITE,
            1.0,
        ));
        let inside = spot.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        assert!(inside[0] > 0.0, "锥内要有光：{:?}", inside);
        let outside = spot.diffuse_irradiance(Vec3::new(5.0, 0.0, 0.0), Vec3::Y, 1.0);
        assert_eq!(outside, [0.0; 3], "外锥之外不给光");
    }

    #[test]
    fn rect_light_is_single_sided() {
        let area = Light::Rect(Rect::new(
            Vec3::new(0.0, 3.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            2.0,
            2.0,
            WHITE,
            1.0,
        ));
        let below = area.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        assert!(below[0] > 0.0, "正面朝下照得到地面：{:?}", below);
        let above =
            area.diffuse_irradiance(Vec3::new(0.0, 6.0, 0.0), Vec3::new(0.0, -1.0, 0.0), 1.0);
        assert_eq!(above, [0.0; 3], "背面不发光");
    }

    #[test]
    fn dome_supplies_environment_irradiance() {
        let sun = Light::Distant(Distant::new(Vec3::Y, WHITE, 1.0));
        let dome = Dome::from_ambient(0.16);
        let t = sun.irradiance(Vec3::ZERO, Vec3::Y, 1.0, &dome);
        assert!((t[0] - 1.16).abs() < 1e-6, "{:?}", t);
        let huge = sun.irradiance(Vec3::ZERO, Vec3::Y, 1.0, &Dome::from_ambient(f32::NAN));
        assert!((huge[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn only_distant_exposes_a_parallel_direction() {
        assert!(Light::Distant(Distant::default()).distant_dir().is_some());
        let p = Light::Sphere(Sphere::new(Vec3::ZERO, 1.0, WHITE, 1.0));
        assert!(p.distant_dir().is_none());
    }

    #[test]
    fn six_usd_kinds_are_present() {
        let all = [
            Light::Distant(Distant::default()),
            Light::Sphere(Sphere::new(Vec3::ZERO, 1.0, WHITE, 1.0)),
            Light::Rect(Rect::new(Vec3::ZERO, -Vec3::Z, 1.0, 1.0, WHITE, 1.0)),
            Light::Disk(Disk::new(Vec3::ZERO, -Vec3::Z, 1.0, WHITE, 1.0)),
            Light::Cylinder(Cylinder::new(Vec3::ZERO, -Vec3::Z, 1.0, 1.0, WHITE, 1.0)),
            Light::Dome(Dome::default()),
        ];
        assert_eq!(all.len(), 6);
    }

    /// 着色器那一侧的衰减（GLSL / SPIR-V 逐字镜像，只用于把两套算式钉在一起）。
    ///
    /// 与 `scene.vert` 的 `emit_light`、`SCENE_VERT_GLSL` 的循环体同序：
    /// `kind → d² → 面朝向 → 种类衰减 → 锥`。任何一处改口径，这条测试必须跟着改，
    /// 否则 CPU（`Light::incident`）与 GPU（灯槽 + 着色器）会静默分叉。
    fn shader_weight(slot: &GpuLight, point: Vec3) -> f32 {
        let kind = slot.place_kind[3];
        let to_light = Vec3::new(
            slot.place_kind[0] - point.x,
            slot.place_kind[1] - point.y,
            slot.place_kind[2] - point.z,
        );
        let d2 = to_light.dot(to_light).max(1.0e-6);
        let neg_l = -to_light.normalized_or_zero();
        let axis = Vec3::new(slot.axis_num[0], slot.axis_num[1], slot.axis_num[2]);
        let num = slot.axis_num[3];
        let face_cos = axis.dot(neg_l).max(0.0);
        let soft = num.max(1.0e-6);
        let sphere_atten = (soft / (soft + d2)).clamp(0.0, 1.0);
        let body_atten = (num / d2).min(1.0) * if slot.cone_flags[2] > 0.5 { face_cos } else { 1.0 };
        let atten = if kind < 0.5 {
            1.0
        } else if kind < 1.5 {
            sphere_atten
        } else {
            body_atten
        };
        let gate = slot.cone_flags[3] * if kind > 0.5 { 1.0 } else { 0.0 };
        let span = (slot.cone_flags[1] - slot.cone_flags[0]).max(1.0e-6);
        let ct = ((face_cos - slot.cone_flags[0]) / span).clamp(0.0, 1.0);
        let cone = if gate > 0.0 { ct * ct * (3.0 - 2.0 * ct) } else { 1.0 };
        atten * cone
    }

    /// 规范 §29.3 的「CPU / GPU 同一个算式」：灯槽 `gpu_slot()` 交给着色器的衰减，
    /// 必须等于 CPU `incident()` 的权重（**逐盏**比，不看灯表顺序）。
    ///
    /// 为什么要有这条：`incident` 与着色器是两份代码，注释写「同式」不算证据。
    /// 这里把着色器算式照抄成 Rust，喂同一组灯同一批点，谁漂移谁红。
    #[test]
    fn gpu_slot_attenuation_matches_incident_for_every_kind() {
        let lamps = [
            Light::Distant(Distant::new(
                Vec3::new(0.3, 1.0, -0.2).normalized_or_zero(),
                WHITE,
                1.0,
            )),
            Light::Sphere(Sphere::new(Vec3::new(0.5, 2.0, 0.0), 1.5, WHITE, 1.0)),
            Light::Sphere(Sphere::new(Vec3::new(0.0, 3.0, 0.0), 2.0, WHITE, 1.0)),
            Light::Rect(Rect::new(
                Vec3::new(0.0, 2.5, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                2.0,
                1.5,
                WHITE,
                1.0,
            )),
            Light::Disk(Disk::new(
                Vec3::new(1.0, 2.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                1.0,
                WHITE,
                1.0,
            )),
            Light::Cylinder(Cylinder::new(
                Vec3::new(-1.0, 2.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                0.5,
                3.0,
                WHITE,
                1.0,
            )),
            // 带锥的聚光（球 + shaping）：锥内/锥外两段的权重也必须同一式。
            Light::Sphere(Sphere::spot(
                Vec3::new(0.0, 3.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                1.0,
                40.0,
                0.5,
                WHITE,
                1.0,
            )),
        ];
        // 两批点：轴上的、偏轴的（测面朝向与锥），全部在灯的下方半球。
        let points = [
            Vec3::ZERO,
            Vec3::new(0.2, 0.1, 0.3),
            Vec3::new(0.0, 0.0, 1.2),
            Vec3::new(-0.6, 0.05, -0.4),
        ];
        for lamp in &lamps {
            let slot = lamp.gpu_slot().expect("非 Dome 都必须折出灯槽");
            for p in points {
                let cpu = lamp.incident(p).1;
                let gpu = shader_weight(&slot, p);
                assert!(
                    (cpu - gpu).abs() <= 2.0e-4 * cpu.abs().max(1.0),
                    "{:?} 在 {:?}：CPU 权重 {cpu} ≠ 着色器权重 {gpu}",
                    core::mem::discriminant(lamp),
                    p
                );
            }
        }
    }

    /// 灯表整表：`Distant` / `Sphere` / `Rect` / `Disk` / `Cylinder` 全进槽，`Dome` 不进；
    /// 盏数与种类码逐槽对得上（这是「整表进 GPU」的数值证据，截图只管像素）。
    #[test]
    fn light_table_carries_every_direct_light_in_order() {
        let lamps = [
            Light::Distant(Distant::new(Vec3::Y, WHITE, 1.0)),
            Light::Dome(Dome::from_ambient(0.2)),
            Light::Sphere(Sphere::new(Vec3::Y * 3.0, 1.0, WHITE, 0.5)),
            Light::Disk(Disk::new(Vec3::Y * 2.0, -Vec3::Y, 1.0, WHITE, 0.4)),
        ];
        let table = gpu_light_table(&lamps);
        assert_eq!(table.len(), 3, "Dome 走环境项，不进直接光表");
        assert_eq!(table.dropped(), 0);
        assert_eq!(direct_light_count(&lamps), 3, "与灯表盏数同口径");
        let kinds: Vec<f32> = table.items().iter().map(|s| s.place_kind[3]).collect();
        assert_eq!(
            kinds,
            vec![LIGHT_KIND_DISTANT, LIGHT_KIND_SPHERE, LIGHT_KIND_DISK],
            "槽序 = 输入序（平行光 / 球 / 盘）"
        );
        assert_eq!(gpu_lights_dropped(&lamps), 0);
        assert_eq!(GPU_LIGHT_CAP, geom23_gpu::scene::LIGHT_CAP);
    }
}
