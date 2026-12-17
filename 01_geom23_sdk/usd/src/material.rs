// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §8 材质节点树（UsdShade）：`UvTransform` / `TextureAsset` / `Source` 树 /
//! `Surface`（UsdPreviewSurface 16 字段）/ `MaterialAsset` / `ShadingContext`。
//! 参数和返回：材质是「一个带输出的子图」，参数在 `Source` 上；求值唯一入口在 `eval`。
//! 一般用法：`Source` 由 USD Shader 图读入时化简而来；导出时展开成真实 Shader 图。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§8（8.1–8.4 / 条款 8.4.1–8.4.6）、§9（B1–B6）、§17 J13。

use crate::types::{
    AssetPath, ColorLinear, Normal3, Point3, ScenePath, TexCoord2, TextureId, Vector3,
};
use geom23_core::math::Vec2;

/// 图像色彩空间。决定解码后是否做 sRGB→线性（§2 / M15）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    /// sRGB 编码。基色、自发光、AO 用它。
    Srgb,
    /// 线性数据。法线、粗糙度、金属度、置换必须用它，禁止走 gamma。
    Linear,
    /// 原样，不做任何转换。
    Raw,
}

/// 采样越界行为。四档全支持（§2 / M14）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapMode {
    Repeat,
    Mirror,
    Clamp,
    Black,
}

impl WrapMode {
    /// 由 USD `wrapS`/`wrapT` 的 token 字符串解析；认不出按 `Repeat` 但返回 `None` 由调用方记诊断。
    pub fn from_token(s: &str) -> Option<Self> {
        match s {
            "repeat" => Some(Self::Repeat),
            "mirror" => Some(Self::Mirror),
            "clamp" => Some(Self::Clamp),
            "black" => Some(Self::Black),
            _ => None,
        }
    }

    pub fn as_token(self) -> &'static str {
        match self {
            Self::Repeat => "repeat",
            Self::Mirror => "mirror",
            Self::Clamp => "clamp",
            Self::Black => "black",
        }
    }
}

/// UV 变换。绕 UV 中心 (0.5, 0.5) 旋转，再平铺，再平移（§8.4）。
/// `p' = R(θ)(p − 0.5) ⊙ t + 0.5 + o`；导出到 USD 的 `UsdTransform2D`（绕原点）须折算：
/// `τ = o + t ⊙ R(θ)(0.5, 0.5) − (0.5, 0.5)`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvTransform {
    /// 平移，UV 空间（1 = 一整张贴图）。
    pub offset: Vec2,
    /// 平铺倍率，每轴独立。
    pub tiling: Vec2,
    /// 旋转角，度，绕 UV 中心。
    pub rotation_deg: f32,
    /// 使用第几套 UV（0 = `st`，1 = `st1`）。
    pub channel: u8,
}

impl Default for UvTransform {
    fn default() -> Self {
        Self {
            offset: Vec2::new(0.0, 0.0),
            tiling: Vec2::new(1.0, 1.0),
            rotation_deg: 0.0,
            channel: 0,
        }
    }
}

impl UvTransform {
    /// 对 UV 应用变换（绕中心）。
    pub fn apply(&self, st: TexCoord2) -> [f32; 2] {
        let [u, v] = st.0;
        let cu = u - 0.5;
        let cv = v - 0.5;
        let rad = self.rotation_deg.to_radians();
        let (s, c) = rad.sin_cos();
        let ru = c * cu - s * cv;
        let rv = s * cu + c * cv;
        [
            ru * self.tiling.x + 0.5 + self.offset.x,
            rv * self.tiling.y + 0.5 + self.offset.y,
        ]
    }
}

/// 解码后的像素。`px[0]` 必须是 V=0 那一行（底行）；翻行只发生在解码处（§8.4 / §16.4）。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageRef {
    pub width: u32,
    pub height: u32,
    /// RGBA8，行优先，第 0 行 = V=0（底行）。
    pub rgba: Vec<u8>,
}

impl ImageRef {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.rgba.len() == self.width as usize * self.height as usize * 4
    }

    /// 取 (x, y) 像素；越过边界返回 `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height || !self.is_valid() {
            return None;
        }
        let i = ((y as usize) * (self.width as usize) + x as usize) * 4;
        Some([
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ])
    }
}

/// 贴图资产（§8.4）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextureAsset {
    /// 相对资源路径。USD: `UsdUVTexture.inputs:file`。
    pub path: AssetPath,
    /// 解码后的像素。`px[0]` 必须是 V=0 那一行（底行）。
    pub image: ImageRef,
    /// 色彩空间。法线/粗糙度等必须 `Raw`。
    pub space: ColorSpace,
    /// U/V 两轴的越界行为。
    pub wrap: [WrapMode; 2],
    /// 采样失败时的回退值。
    pub fallback: [f32; 4],
    /// 采样结果乘数。USD: `inputs:scale`。
    pub scale: f32,
    /// 采样结果偏置。USD: `inputs:bias`。
    pub bias: f32,
}

impl TextureAsset {
    pub fn new(path: AssetPath, image: ImageRef, space: ColorSpace) -> Self {
        Self {
            path,
            image,
            space,
            wrap: [WrapMode::Repeat, WrapMode::Repeat],
            fallback: [0.0, 0.0, 0.0, 1.0],
            scale: 1.0,
            bias: 0.0,
        }
    }
}

/// 取哪个通道。粗糙度常只取 G（§8.4）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    R,
    G,
    B,
    A,
    Rgb,
}

/// 材质图节点。叶子是常量或贴图，内部节点是运算（§8.4）。
/// 求值只有一个入口：`eval`。
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// 标量常量。
    Const(f32),
    /// 线性颜色常量。
    ConstColor(ColorLinear),
    /// 贴图采样；UV 先经 `uv` 变换，再按 `channel` 取通道。
    Tex {
        texture: TextureId,
        uv: UvTransform,
        channel: Channel,
        space: ColorSpace,
    },
    /// 逐通道相乘，即图里的「贴图 × 颜色」。
    Mul(Box<Source>, Box<Source>),
    /// 逐通道相加。
    Add(Box<Source>, Box<Source>),
    /// 线性混合：t=0 取 a，t=1 取 b。
    Mix(Box<Source>, Box<Source>, Box<Source>),
    /// 点积。
    Dot(Normal3, Normal3),
    /// 法线贴图解码（切线空间 → 世界）。缺切线时不可用。
    NormalMap { map: Box<Source>, scale: f32 },
}

impl Source {
    /// 图深度（用于 §8.4.3 上限 32 与 J13）。
    pub fn depth(&self) -> u32 {
        match self {
            Self::Const(_) | Self::ConstColor(_) | Self::Tex { .. } | Self::Dot(_, _) => 1,
            Self::Mul(a, b) | Self::Add(a, b) => 1 + a.depth().max(b.depth()),
            Self::Mix(a, b, c) => 1 + a.depth().max(b.depth()).max(c.depth()),
            Self::NormalMap { map, .. } => 1 + map.depth(),
        }
    }

    /// 节点数（用于 §25.5 `graph_nodes` 上限）。
    pub fn node_count(&self) -> usize {
        match self {
            Self::Const(_) | Self::ConstColor(_) | Self::Tex { .. } | Self::Dot(_, _) => 1,
            Self::Mul(a, b) | Self::Add(a, b) => 1 + a.node_count() + b.node_count(),
            Self::Mix(a, b, c) => 1 + a.node_count() + b.node_count() + c.node_count(),
            Self::NormalMap { map, .. } => 1 + map.node_count(),
        }
    }

    /// 整棵树是否不含贴图（无贴图快路径，§8.4.4）。
    pub fn is_untextured(&self) -> bool {
        match self {
            Self::Const(_) | Self::ConstColor(_) | Self::Dot(_, _) => true,
            Self::Tex { .. } | Self::NormalMap { .. } => false,
            Self::Mul(a, b) | Self::Add(a, b) => a.is_untextured() && b.is_untextured(),
            Self::Mix(a, b, c) => a.is_untextured() && b.is_untextured() && c.is_untextured(),
        }
    }

    /// 常量标量折叠；不是常量返回 `None`。
    pub fn const_scalar(&self) -> Option<f32> {
        match self {
            Self::Const(v) => Some(*v),
            _ => None,
        }
    }

    /// 常量颜色折叠；`Const` 标量按灰度展开。
    pub fn const_color(&self) -> Option<ColorLinear> {
        match self {
            Self::ConstColor(c) => Some(*c),
            Self::Const(v) => Some(ColorLinear([*v, *v, *v])),
            _ => None,
        }
    }

    /// 校验 §8.4.3 / J13 的图深度上限与节点数上限。
    pub fn within_limits(&self, max_depth: u32, max_nodes: usize) -> bool {
        self.depth() <= max_depth && self.node_count() <= max_nodes
    }
}

/// 表面模型，对应 USD `UsdPreviewSurface` 的 15 个输入 + 1 个工作流开关（§8.4）。
/// 每个输入既可以是常量也可以是图；16 个字段必须齐备（§8.4.6）。
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// 漫反射基色，线性。USD: `inputs:diffuseColor`。
    pub diffuse_color: Source,
    /// 金属度 0..1。USD: `inputs:metallic`。
    pub metallic: Source,
    /// 粗糙度 0..1。GGX 的 α = roughness²（冻结，不许改成 α = r）。
    pub roughness: Source,
    /// 介质镜面颜色；`use_specular_workflow` 为真时生效。默认 0.5 ⇒ F0 = 0.08 × 0.5 = 0.04。
    pub specular_color: Source,
    /// 是否使用镜面颜色工作流。USD: `inputs:useSpecularWorkflow`。
    pub use_specular_workflow: bool,
    /// 清漆强度。USD: `inputs:clearcoat`。
    pub clearcoat: Source,
    /// 清漆粗糙度。USD: `inputs:clearcoatRoughness`。
    pub clearcoat_roughness: Source,
    /// 折射率，默认 1.5。USD: `inputs:ior`。
    pub ior: Source,
    /// 不透明度 0..1（1 = 不透明）。语义是镂空/透明，**不是**界面透射。
    /// USD: `inputs:opacity`；禁止用 refraction 冒充。
    pub opacity: Source,
    /// 不透明度阈值。USD: `inputs:opacityThreshold`。
    pub opacity_threshold: Source,
    /// 法线（切线空间）。无切线时跳过并记诊断。USD: `inputs:normal`。
    pub normal: Option<Source>,
    /// 环境光遮蔽。USD: `inputs:occlusion`。
    pub occlusion: Source,
    /// 遮蔽强度。无标准输入时写 `customData`。
    pub occlusion_strength: Source,
    /// 置换。只存储，不参与求值。USD: `inputs:displacement`。
    pub displacement: Option<Source>,
    /// 自发光颜色，线性。USD: `inputs:emissiveColor`。
    pub emissive_color: Source,
    /// 自发光强度。USD: `inputs:emissiveStrength`。
    pub emissive_strength: Source,
}

impl Default for Surface {
    /// UsdPreviewSurface 的默认值（USD 规范回退值）。
    fn default() -> Self {
        Self {
            diffuse_color: Source::ConstColor(ColorLinear([0.18, 0.18, 0.18])),
            metallic: Source::Const(0.0),
            roughness: Source::Const(0.5),
            specular_color: Source::Const(0.5),
            use_specular_workflow: false,
            clearcoat: Source::Const(0.0),
            clearcoat_roughness: Source::Const(0.01),
            ior: Source::Const(1.5),
            opacity: Source::Const(1.0),
            opacity_threshold: Source::Const(0.0),
            normal: None,
            occlusion: Source::ConstColor(ColorLinear([1.0, 1.0, 1.0])),
            occlusion_strength: Source::Const(1.0),
            displacement: None,
            emissive_color: Source::ConstColor(ColorLinear([0.0, 0.0, 0.0])),
            emissive_strength: Source::Const(1.0),
        }
    }
}

impl Surface {
    /// 无贴图快路径：所有输入都可常量折叠（§8.4.4）。
    pub fn is_untextured(&self) -> bool {
        self.diffuse_color.is_untextured()
            && self.metallic.is_untextured()
            && self.roughness.is_untextured()
            && self.specular_color.is_untextured()
            && self.clearcoat.is_untextured()
            && self.clearcoat_roughness.is_untextured()
            && self.ior.is_untextured()
            && self.opacity.is_untextured()
            && self.opacity_threshold.is_untextured()
            && self.normal.as_ref().is_none_or(|s| s.is_untextured())
            && self.occlusion.is_untextured()
            && self.occlusion_strength.is_untextured()
            && self.emissive_color.is_untextured()
            && self.emissive_strength.is_untextured()
    }

    /// 图深度（取所有输入的最大值；含 `normal`/`displacement`）。
    pub fn max_depth(&self) -> u32 {
        let mut d = 0;
        for s in [
            &self.diffuse_color,
            &self.metallic,
            &self.roughness,
            &self.specular_color,
            &self.clearcoat,
            &self.clearcoat_roughness,
            &self.ior,
            &self.opacity,
            &self.opacity_threshold,
            &self.occlusion,
            &self.occlusion_strength,
            &self.emissive_color,
            &self.emissive_strength,
        ] {
            d = d.max(s.depth());
        }
        if let Some(s) = &self.normal {
            d = d.max(s.depth());
        }
        if let Some(s) = &self.displacement {
            d = d.max(s.depth());
        }
        d
    }

    /// 校验 J13：深度 ≤ 32，节点数 ≤ 4096。
    pub fn validate(&self, max_depth: u32, max_nodes: usize) -> bool {
        self.max_depth() <= max_depth && self.total_nodes() <= max_nodes
    }

    pub fn total_nodes(&self) -> usize {
        let mut n = 0;
        for s in [
            &self.diffuse_color,
            &self.metallic,
            &self.roughness,
            &self.specular_color,
            &self.clearcoat,
            &self.clearcoat_roughness,
            &self.ior,
            &self.opacity,
            &self.opacity_threshold,
            &self.occlusion,
            &self.occlusion_strength,
            &self.emissive_color,
            &self.emissive_strength,
        ] {
            n += s.node_count();
        }
        if let Some(s) = &self.normal {
            n += s.node_count();
        }
        if let Some(s) = &self.displacement {
            n += s.node_count();
        }
        n
    }
}

/// 材质资产（§8.4）。
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialAsset {
    /// 稳定路径，导出写在 `/World/Looks/` 下。
    pub path: ScenePath,
    /// 表面模型。
    pub surface: Surface,
}

impl MaterialAsset {
    pub fn new(path: ScenePath, surface: Surface) -> Self {
        Self { path, surface }
    }
}

/// 求值上下文。切线缺失时 `normal` 输入必须跳过并记诊断（§8.4）。
pub struct ShadingContext<'a> {
    /// 表面点（世界空间）。
    pub point: Point3,
    /// 表面法线（世界空间）。
    pub normal: Normal3,
    /// 指向观察者的方向（已在世界空间归一）。
    pub view: Vector3,
    /// 可用 UV 套数；0 表示没有 `st`，贴图必须回退。
    pub uv_sets: u8,
    /// 贴图池。
    pub textures: &'a [TextureAsset],
}

