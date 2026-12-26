// 代码风格鸿蒙化
// USD 未涉及：本文件只是三维舞台的声明值（坐标 / 颜色 / 几何 / 相机 / 灯 / 材质口径），
// 不直接读写 USD 场景；USD 落盘在 `06_usd.rs`。
//! 三维舞台声明值（V2 `geom23_3d` 的 `Stage / Geom / Preview / Light / Camera / Color` 同形）：
//!
//! - 坐标口径：**V3 契约 §2.1**——右手系、**Y 上**、正面 +Z、单位米（V2 的三维舞台是 Z 上；
//!   迁过来的案例按 `(x, y, z)_V2 → (x, z, −y)_V3` 旋转一次，形状与相对位置不变）。
//! - 颜色口径：线性、非预乘 RGB（[`Color`] 三通道，与 [`crate::perf`] 面板的线性色同源）。

use geom23_contracts::base::{Color4, Point3D, Vector3};

/// 三维点（世界坐标，Y 上，单位米）：V3 契约 [`Point3D`] 的引擎别名，不再另造结构。
pub type Vec3 = Point3D;

/// 引擎内部给 [`Vec3`] 的向量运算便捷入口；点积 / 长度 / 单位化委托 `geom23_math::mat`。
pub(crate) trait Vec3Ops: Sized {
    /// 点 `(x, y, z)`。
    fn new(x: f64, y: f64, z: f64) -> Self;

    /// 转契约三维点（别名下即自身）。
    fn to_point(self) -> Point3D;

    /// 转契约三维向量。
    fn to_vector(self) -> Vector3;

    /// 向量差 `self − rhs`。
    fn sub(self, rhs: Self) -> Self;

    /// 向量和 `self + rhs`。
    fn add(self, rhs: Self) -> Self;

    /// 长度（委托 `geom23_math::mat::length`）。
    fn length(self) -> f64;

    /// 单位化（委托 `geom23_math::mat::normalize`）；零向量返回 `None`。
    fn normalize(self) -> Option<Self>;

    /// 点积（委托 `geom23_math::mat::dot`）。
    fn dot(self, rhs: Self) -> f64;
}

impl Vec3Ops for Vec3 {
    fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    fn to_point(self) -> Point3D {
        self
    }

    fn to_vector(self) -> Vector3 {
        Vector3 {
            x: self.x,
            y: self.y,
            z: self.z,
        }
    }

    fn sub(self, rhs: Self) -> Self {
        let value = geom23_math::mat::sub(self.to_vector(), rhs.to_vector());
        Self::new(value.x, value.y, value.z)
    }

    fn add(self, rhs: Self) -> Self {
        let value = geom23_math::mat::add(self.to_vector(), rhs.to_vector());
        Self::new(value.x, value.y, value.z)
    }

    fn length(self) -> f64 {
        geom23_math::mat::length(self.to_vector())
    }

    fn normalize(self) -> Option<Self> {
        let unit = geom23_math::mat::normalize(self.to_vector())?;
        Some(Self::new(unit.x, unit.y, unit.z))
    }

    fn dot(self, rhs: Self) -> f64 {
        geom23_math::mat::dot(self.to_vector(), rhs.to_vector())
    }
}
/// 定长三维数组绕指定轴旋转（度，右手定则）：公式归 `geom23_math::quat3::rotate_axis`，
/// 这里只做 `[f64; 3]` ↔ 契约 `Vector3` 的折返适配（渲染折取、视口拾取、实体旋转共用）。
pub(crate) fn rotate_axis_array(vector: [f64; 3], axis: Vector3, degrees: f64) -> [f64; 3] {
    if degrees == 0.0 {
        return vector;
    }
    let rotated = geom23_math::quat3::rotate_axis(
        Vector3 {
            x: vector[0],
            y: vector[1],
            z: vector[2],
        },
        axis,
        degrees,
    );
    [rotated.x, rotated.y, rotated.z]
}

/// 定长三维数组绕 +Y 轴旋转（度，右手定则）；
/// 公式归 `geom23_math::quat3::rotate_y`，数组折返走 [`rotate_axis_array`]。
pub(crate) fn rotate_y_array(vector: [f64; 3], degrees: f64) -> [f64; 3] {
    rotate_axis_array(
        vector,
        Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        },
        degrees,
    )
}

/// 线性、非预乘 RGB 颜色（`f32`；`Color::new(r, g, b)` 与 V2 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// 红（线性）。
    pub r: f32,
    /// 绿（线性）。
    pub g: f32,
    /// 蓝（线性）。
    pub b: f32,
}

impl Color {
    /// 线性 RGB（不折传递函数）。
    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    /// 黑色。
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0);

    /// 白色。
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0);

    /// 转契约色（alpha = 1，非预乘）。
    #[must_use]
    pub(crate) const fn to_color4(self) -> Color4 {
        Color4 {
            r: self.r,
            g: self.g,
            b: self.b,
            a: 1.0,
        }
    }

    /// 乘一个标量（光强换算用）。
    #[must_use]
    pub(crate) fn scaled(self, factor: f32) -> Self {
        Self::new(self.r * factor, self.g * factor, self.b * factor)
    }
}

/// 几何体声明（`Geom::sphere(半径)` / `Geom::cube(边长)` / `Geom::plane(半边, 格数)`，与 V2 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geom {
    /// 球：半径（米，正数）。
    Sphere {
        /// 半径。
        radius: f64,
    },
    /// 立方体：边长（米，正数；中心在原点、轴对齐、硬边、每面 UV 0..1 满铺）。
    Cube {
        /// 边长。
        size: f64,
    },
    /// 地面平面：躺在 XZ 平面、以原点为中心、法线 +Y（`half_size` 是半边，边长 = 2 × `half_size`；
    /// `cells` 是每边分段数，与 V2 `Geom::plane(8.0, 32)` 同口径：16 m 见方、每格 0.5 m）。
    Plane {
        /// 半边长（米，正数）。
        half_size: f64,
        /// 每边分段数（≥ 1）。
        cells: u32,
    },
}

impl Geom {
    /// 球（半径，米）。
    #[must_use]
    pub const fn sphere(radius: f64) -> Self {
        Self::Sphere { radius }
    }

    /// 立方体（边长，米）。
    #[must_use]
    pub const fn cube(size: f64) -> Self {
        Self::Cube { size }
    }

    /// 地面平面：`half_size` 半边长（米）、`cells` 每边分段数（中心在原点、法线 +Y）。
    #[must_use]
    pub const fn plane(half_size: f64, cells: u32) -> Self {
        Self::Plane { half_size, cells }
    }
}

/// 外部模型格式（`stage.import(kind, asset, extent)` 的第一参）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    /// glTF 2.0（`.gltf` / `.glb`；几何、节点层级、PBR 材质与贴图）。
    Gltf,
}

impl ModelKind {
    /// 格式名（日志 / 错误口径用）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gltf => "glTF 2.0",
        }
    }
}

/// 相机声明（`Camera::perspective(视场角°, 近, 远)` 与 V2 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    fov_deg: f64,
    near: f64,
    far: f64,
}

impl Camera {
    /// 透视相机：水平视场角 `fov_deg`（角度制）、近 / 远裁剪面（场景单位）。
    #[must_use]
    pub const fn perspective(fov_deg: f64, near: f64, far: f64) -> Self {
        Self { fov_deg, near, far }
    }

    /// 水平视场角（度）。
    #[must_use]
    pub const fn fov_deg(&self) -> f64 {
        self.fov_deg
    }

    /// 近裁剪面。
    #[must_use]
    pub const fn near(&self) -> f64 {
        self.near
    }

    /// 远裁剪面。
    #[must_use]
    pub const fn far(&self) -> f64 {
        self.far
    }
}

/// 灯的种类（UsdLux 六种灯，迁自 V2 `01_sdk/l1_geom23_3d/renderer/01_usd_view/05_light.rs`：
/// `Distant / Sphere / Rect / Disk / Cylinder / Dome`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightKind {
    /// 平行光（UsdLux `DistantLight`）：位置 + 照向点决定方向；`angle_deg` 是光源角直径（度）。
    #[default]
    Distant,
    /// 球光（UsdLux `SphereLight`）：`radius` 是发光球半径（米）；可挂 `Shaping` 当聚光。
    Sphere,
    /// 矩形面光（UsdLux `RectLight`）：`width` / `height` 是全长（米），沿照向方向发射。
    Rect,
    /// 圆盘面光（UsdLux `DiskLight`）：`radius` 是圆盘半径（米）。
    Disk,
    /// 柱面光（UsdLux `CylinderLight`）：`radius` 柱半径、`height` 全长（米），从侧面发射。
    Cylinder,
    /// 穹顶灯（UsdLux `DomeLight`，环境项）：没有位置 / 朝向，折进环境项与背景色。
    Dome,
}

/// 锥形整形（USD `Shaping`：任何灯都能挂，没有独立的「聚光灯」种类；迁自 V2 `Shaping`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// 锥半角（度，从灯轴量起），默认 90（半球，不收缩）。
    pub cone_angle_deg: f32,
    /// 边缘软化 0..1：内角 = 外角 × (1 − softness)。
    pub cone_softness: f32,
    /// 强度衰减焦距（可选）。
    pub focus: Option<f32>,
}

impl Default for Shaping {
    fn default() -> Self {
        Self {
            cone_angle_deg: 90.0,
            cone_softness: 0.0,
            focus: None,
        }
    }
}

impl Shaping {
    /// 内锥半角（度）：`cone_angle_deg × (1 − cone_softness)`。
    #[must_use]
    pub fn inner_angle_deg(&self) -> f32 {
        self.cone_angle_deg * (1.0 - self.cone_softness)
    }

    /// 给定发射方向与指向着色点方向的夹角余弦时的锥权重 0..1（内外锥之间 smoothstep）。
    #[must_use]
    pub fn weight(&self, cos_theta: f32) -> f32 {
        let outer = self.cone_angle_deg.clamp(0.0, 180.0).to_radians().cos();
        let inner = self.inner_angle_deg().clamp(0.0, 180.0).to_radians().cos();
        let t = ((cos_theta - outer) / (inner - outer).max(1.0e-6)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// 灯声明（UsdLux 六种灯 + 公共输入，迁自 V2 `stage::light::Light` / `05_light.rs`）：
/// `Light::distant(角直径°) / sphere(半径) / rect(宽, 高) / disk(半径) / cylinder(半径, 高) / dome()`，
/// 再 `.color(..)` / `.intensity(..)` / `.shaping(..)` / `.exposure(..)` / `.normalize(..)` /
/// `.diffuse(..)` / `.specular(..)` 收口；色默认白、强度默认 1、曝光 0、归一开、漫反/镜面 1。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    kind: LightKind,
    radius: f64,
    width: f64,
    height: f64,
    angle_deg: f64,
    shaping: Option<Shaping>,
    color: Color,
    intensity: f32,
    exposure: f32,
    normalize: bool,
    diffuse: f32,
    specular: f32,
}

impl Light {
    /// 公共缺省：白、强度 1、曝光 0、归一、漫反/镜面 1。
    const fn base(kind: LightKind) -> Self {
        Self {
            kind,
            radius: 0.0,
            width: 0.0,
            height: 0.0,
            angle_deg: 0.0,
            shaping: None,
            color: Color::WHITE,
            intensity: 1.0,
            exposure: 0.0,
            normalize: true,
            diffuse: 1.0,
            specular: 1.0,
        }
    }

    /// 平行光：`angle_deg` 是光源角直径（度；物理太阳 0.53，USD `inputs:angle`）。
    #[must_use]
    pub const fn distant(angle_deg: f64) -> Self {
        let mut light = Self::base(LightKind::Distant);
        light.angle_deg = angle_deg;
        light
    }

    /// 球光：`radius` 是发光球半径（米，USD `inputs:radius`），不是衰减参考半径。
    #[must_use]
    pub const fn sphere(radius: f64) -> Self {
        let mut light = Self::base(LightKind::Sphere);
        light.radius = radius;
        light
    }

    /// 矩形面光：`width` / `height` 是全长（米，USD `inputs:width/height`）。
    #[must_use]
    pub const fn rect(width: f64, height: f64) -> Self {
        let mut light = Self::base(LightKind::Rect);
        light.width = width;
        light.height = height;
        light
    }

    /// 圆盘面光：`radius` 是圆盘半径（米，USD `inputs:radius`）。
    #[must_use]
    pub const fn disk(radius: f64) -> Self {
        let mut light = Self::base(LightKind::Disk);
        light.radius = radius;
        light
    }

    /// 柱面光：`radius` 柱半径、`height` 全长（米，USD `inputs:radius/height`）。
    #[must_use]
    pub const fn cylinder(radius: f64, height: f64) -> Self {
        let mut light = Self::base(LightKind::Cylinder);
        light.radius = radius;
        light.height = height;
        light
    }

    /// 穹顶灯（环境项）：色默认白、强度默认 1；不需要 `edit.translate / look_at`。
    #[must_use]
    pub const fn dome() -> Self {
        Self::base(LightKind::Dome)
    }

    /// 灯的种类。
    #[must_use]
    pub const fn kind(&self) -> LightKind {
        self.kind
    }

    /// 是否穹顶灯。
    #[must_use]
    pub const fn is_dome(&self) -> bool {
        matches!(self.kind, LightKind::Dome)
    }

    /// 换光色（线性）。
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// 换强度（V2 刻度：约 1 把白漫反射照到半亮，3 上下到全亮）。
    #[must_use]
    pub const fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity;
        self
    }

    /// 挂锥形整形（USD `Shaping`：任何灯都能挂）。
    #[must_use]
    pub const fn shaping(mut self, shaping: Shaping) -> Self {
        self.shaping = Some(shaping);
        self
    }

    /// 曝光档位（`2^exposure` 倍）。
    #[must_use]
    pub const fn exposure(mut self, exposure: f32) -> Self {
        self.exposure = exposure;
        self
    }

    /// 归一化开关（`normalize = true` 时强度按相对档位）。
    #[must_use]
    pub const fn normalize(mut self, normalize: bool) -> Self {
        self.normalize = normalize;
        self
    }

    /// 漫反射权重 0..1（USD `inputs:diffuse`）。
    #[must_use]
    pub const fn diffuse(mut self, diffuse: f32) -> Self {
        self.diffuse = diffuse;
        self
    }

    /// 镜面权重 0..1（USD `inputs:specular`）。
    #[must_use]
    pub const fn specular(mut self, specular: f32) -> Self {
        self.specular = specular;
        self
    }

    /// 形状半径（球 / 圆盘 / 柱面，米）；其它灯型为 0。
    #[must_use]
    pub const fn radius(&self) -> f64 {
        self.radius
    }

    /// 矩形面光全宽（米）；其它灯型为 0。
    #[must_use]
    pub const fn width(&self) -> f64 {
        self.width
    }

    /// 矩形面光全高（米）；其它灯型为 0。
    #[must_use]
    pub const fn height(&self) -> f64 {
        self.height
    }

    /// 平行光角直径（度）；其它灯型为 0。
    #[must_use]
    pub const fn angle_deg(&self) -> f64 {
        self.angle_deg
    }

    /// 锥形整形（`None` = 不收缩）。
    #[must_use]
    pub const fn shaping_value(&self) -> Option<Shaping> {
        self.shaping
    }

    /// 光色（线性）。
    #[must_use]
    pub const fn color_value(&self) -> Color {
        self.color
    }

    /// 强度（V2 刻度）。
    #[must_use]
    pub const fn intensity_value(&self) -> f32 {
        self.intensity
    }

    /// 曝光档位。
    #[must_use]
    pub const fn exposure_value(&self) -> f32 {
        self.exposure
    }

    /// 是否归一化。
    #[must_use]
    pub const fn normalize_value(&self) -> bool {
        self.normalize
    }

    /// 漫反射权重。
    #[must_use]
    pub const fn diffuse_value(&self) -> f32 {
        self.diffuse
    }

    /// 镜面权重。
    #[must_use]
    pub const fn specular_value(&self) -> f32 {
        self.specular
    }
}

/// 内置预览材质（`Preview::pbr / lambert / emissive` 与 V2 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preview {
    /// PBR：基色 + 金属度 + 粗糙度（USD `UsdPreviewSurface` 口径）。
    Pbr {
        /// 基色（线性）。
        color: Color,
        /// 金属度 0..=1。
        metallic: f32,
        /// 粗糙度 0..=1。
        roughness: f32,
    },
    /// 朗伯漫反射：只有基色，金属度 0、粗糙度 1。
    Lambert {
        /// 基色（线性）。
        color: Color,
    },
    /// 自发光：基色黑 + 自发光色。
    Emissive {
        /// 自发光色（线性）。
        color: Color,
    },
}

impl Preview {
    /// PBR 预览材质。
    #[must_use]
    pub const fn pbr(color: Color, metallic: f32, roughness: f32) -> Self {
        Self::Pbr {
            color,
            metallic,
            roughness,
        }
    }

    /// 朗伯预览材质。
    #[must_use]
    pub const fn lambert(color: Color) -> Self {
        Self::Lambert { color }
    }

    /// 自发光预览材质。
    #[must_use]
    pub const fn emissive(color: Color) -> Self {
        Self::Emissive { color }
    }
}

/// 表面写法（`stage.material(名, 表面, None)` 第二参）：内置预览，或着色器产物路径 / 定义 id
/// （V2 `Surface::File / Id` 同义；V3 引擎从 `defs/*.sdr` 读参数，读法见 `02_sdr.rs`）。
#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// 内置预览材质。
    Preview(Preview),
    /// 着色器：产物路径（如 `05_example/09_performance_test/06_shader/shader/geom23Glow.frag`）或定义 id（如
    /// `geom23Glow`）；引擎按文件名 / id 在 `defs/*.sdr` 里找定义。
    Shader(String),
}

impl From<Preview> for Surface {
    fn from(preview: Preview) -> Self {
        Self::Preview(preview)
    }
}

impl From<&str> for Surface {
    fn from(target: &str) -> Self {
        Self::Shader(target.to_string())
    }
}

impl From<String> for Surface {
    fn from(target: String) -> Self {
        Self::Shader(target)
    }
}

/// 位移占位（与 V2 `stage.material(.., Option<Displacement>)` 的签名对齐）。
///
/// V3 引擎不支持置换：声明了 `Some(..)` 在 `Stage::build` 时显式报错，不静默忽略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Displacement;
