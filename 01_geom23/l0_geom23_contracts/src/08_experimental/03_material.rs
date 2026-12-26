//! 材质契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：对齐 `UsdShade`；render 负责编译，契约层只描述「哪个输入接什么」。

use crate::base::Color4;
use crate::error::Result;
use crate::gpu_resource::TextureHandle;

/// 一个着色器输入的实际取值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShaderInput {
    /// 标量。
    Scalar(f64),
    /// 线性 RGBA 非预乘（§2.3）。
    Color(Color4),
    /// 浮点向量。
    Vector([f64; 3]),
    /// 纹理。
    Texture(TextureHandle),
}

/// 输入名 → 取值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialBinding {
    /// 输入名（USD 风格，如 `diffuseColor`、`metallic`）。
    pub name: &'static str,
    /// 取值。
    pub input: ShaderInput,
}

/// 材质描述。
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDesc {
    /// 表面着色器 id（对齐 UsdShade 的 shader 名）。
    pub surface_shader: &'static str,
    /// 输入绑定。
    pub bindings: Vec<MaterialBinding>,
}

/// 编译后的着色器程序句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShaderProgram(pub u32);

/// 材质编译：只在 render 侧实现。
pub trait MaterialCompiler {
    /// 编译；缺必需输入或后端不支持时返回 `Unsupported`。
    fn compile(&mut self, desc: &MaterialDesc) -> Result<ShaderProgram>;
}

/// `UsdPreviewSurface` 的 shader 标识（`MaterialDesc::surface_shader` 取这个值）。
pub const PREVIEW_SURFACE_SHADER: &str = "UsdPreviewSurface";

/// `UsdPreviewSurface` 的规范输入名（USD 原样拼写，别在别处自造同义名）。
///
/// 前 10 条是光栅与路径追踪共同要消费的交集；后 4 条只有部分执行链实现，
/// 暂不支持的必须显式记 `Unsupported` 或按文档写明忽略规则，**不得静默改色**。
pub const PREVIEW_SURFACE_INPUTS: [&str; 14] = [
    "diffuseColor",
    "emissiveColor",
    "metallic",
    "roughness",
    "clearcoat",
    "clearcoatRoughness",
    "opacity",
    "opacityThreshold",
    "occlusion",
    "normal",
    "specularColor",
    "useSpecularWorkflow",
    "ior",
    "displacement",
];

/// 纹理取色通道：打包图（如 ORM 合图）取哪一路。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureChannel {
    /// 取 RGB 三通道（颜色图）。
    Rgb,
    /// 取红通道（如 occlusion 塞在 R）。
    R,
    /// 取绿通道（如 roughness 塞在 G）。
    G,
    /// 取蓝通道（如 metallic 塞在 B）。
    B,
    /// 取 alpha 通道（如 opacity 塞在 A）。
    A,
}

/// 纹理像素的色彩空间（`UsdPreviewSurface` 的 `sourceColorSpace`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceColorSpace {
    /// sRGB 编码（基础色、自发光、镜面色这类颜色图，采样后解码到线性）。
    Srgb,
    /// raw（法线、粗糙度、金属度这类数据图，不做色彩解码）。
    Raw,
    /// 线性（已经是线性值）。
    Linear,
}

/// 纹理绑定：句柄 + 通道取路 + 色彩空间。
///
/// 一个通道要带图，就必须能表达「取哪一路」与「什么色彩空间」——否则 ORM 合图与
/// sRGB/raw 之别在契约层就丢了（对齐 `UsdPreviewSurface` 的 `sourceColorSpace` 与
/// 打包图取路）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureBinding {
    /// 纹理句柄（由 `GpuResources::upload_texture` 分配）。
    pub texture: TextureHandle,
    /// 取哪一路。
    pub channel: TextureChannel,
    /// 像素色彩空间。
    pub color_space: SourceColorSpace,
}

impl TextureBinding {
    /// 颜色图的默认绑定：取 RGB、按 sRGB 解码。
    pub const fn rgb(texture: TextureHandle) -> Self {
        Self {
            texture,
            channel: TextureChannel::Rgb,
            color_space: SourceColorSpace::Srgb,
        }
    }

    /// 数据图绑定：取单通道、按 raw 不解码。
    pub const fn raw(texture: TextureHandle, channel: TextureChannel) -> Self {
        Self {
            texture,
            channel,
            color_space: SourceColorSpace::Raw,
        }
    }
}

/// `UsdPreviewSurface` 的一份规范输入（纯数据，默认值取 USD 官方默认）。
///
/// 为什么收在契约：`geom23_render` 的 `PreviewSurface` 与 `geom23_soft` 的 `SurfaceMaterial`
/// 曾各写一份同义字段（§10-12 一个名词一处定义）。现在真值只在这里，两侧改为引用或单向适配。
///
/// 法线的一处口径：常量法线用 `normal`（向量），法线贴图用 `normal_texture`（纹理绑定），
/// **不是**两个 bool 或两种 Option 语义——「绑定是向量还是纹理」就是二者的区别。
/// 同理每个可贴图通道都是「数值 + 可选纹理覆写」一对字段；纹理一律是
/// [`TextureBinding`]（句柄 + 通道取路 + 色彩空间），共 13 个纹理位
/// （`PREVIEW_SURFACE_INPUTS` 14 条里 `useSpecularWorkflow` 是标量不是纹理，除外）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewSurfaceInputs {
    /// 基础色（线性 RGB + alpha，非预乘）。
    pub base_color: Color4,
    /// 基础色贴图；`Some` 时按纹理逐像素取，`base_color` 作缺省。
    pub base_color_texture: Option<TextureBinding>,
    /// 自发光色。
    pub emissive_color: Color4,
    /// 自发光贴图。
    pub emissive_color_texture: Option<TextureBinding>,
    /// 金属度 `0..=1`。
    pub metallic: f64,
    /// 金属度贴图。
    pub metallic_texture: Option<TextureBinding>,
    /// 粗糙度 `0..=1`。
    pub roughness: f64,
    /// 粗糙度贴图。
    pub roughness_texture: Option<TextureBinding>,
    /// 清漆层强度 `0..=1`。
    pub clearcoat: f64,
    /// 清漆层强度贴图。
    pub clearcoat_texture: Option<TextureBinding>,
    /// 清漆层粗糙度 `0..=1`。
    pub clearcoat_roughness: f64,
    /// 清漆层粗糙度贴图。
    pub clearcoat_roughness_texture: Option<TextureBinding>,
    /// 不透明度 `0..=1`。
    pub opacity: f64,
    /// 不透明度贴图。
    pub opacity_texture: Option<TextureBinding>,
    /// 不透明度阈值：`> 0` 时低于它的片元直接丢弃（硬边）。
    pub opacity_threshold: f64,
    /// 不透明度阈值贴图。
    pub opacity_threshold_texture: Option<TextureBinding>,
    /// 环境光遮蔽 `0..=1`，无贴图时是全局乘子。
    pub occlusion: f64,
    /// 环境光遮蔽贴图。
    pub occlusion_texture: Option<TextureBinding>,
    /// 常量法线（切线空间）。
    pub normal: [f64; 3],
    /// 法线贴图；`Some` 时替代 `normal`。
    pub normal_texture: Option<TextureBinding>,
    /// 镜面反射色（`use_specular_workflow` 为真时生效）。
    pub specular_color: Color4,
    /// 镜面反射色贴图。
    pub specular_color_texture: Option<TextureBinding>,
    /// 是否走旧式镜面工作流（真 = 用 `specular_color`，假 = 走金属/粗糙度）。
    pub use_specular_workflow: bool,
    /// 折射率，默认 `1.5`。
    pub ior: f64,
    /// 折射率贴图。
    pub ior_texture: Option<TextureBinding>,
    /// 置换（暂只有部分执行链支持；不支持须显式记 `Unsupported`）。
    pub displacement: [f64; 3],
    /// 置换贴图。
    pub displacement_texture: Option<TextureBinding>,
}

impl Default for PreviewSurfaceInputs {
    /// USD 官方默认值：`diffuseColor 0.18 灰`、`roughness 0.5`、`ior 1.5`、
    /// `clearcoatRoughness 0.01`、`opacity 1`、`occlusion 1`、其余 0。
    fn default() -> Self {
        Self {
            base_color: Color4 {
                r: 0.18,
                g: 0.18,
                b: 0.18,
                a: 1.0,
            },
            base_color_texture: None,
            emissive_color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            emissive_color_texture: None,
            metallic: 0.0,
            metallic_texture: None,
            roughness: 0.5,
            roughness_texture: None,
            clearcoat: 0.0,
            clearcoat_texture: None,
            clearcoat_roughness: 0.01,
            clearcoat_roughness_texture: None,
            opacity: 1.0,
            opacity_texture: None,
            opacity_threshold: 0.0,
            opacity_threshold_texture: None,
            occlusion: 1.0,
            occlusion_texture: None,
            normal: [0.0, 0.0, 1.0],
            normal_texture: None,
            specular_color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            specular_color_texture: None,
            use_specular_workflow: false,
            ior: 1.5,
            ior_texture: None,
            displacement: [0.0, 0.0, 0.0],
            displacement_texture: None,
        }
    }
}

impl PreviewSurfaceInputs {
    /// 13 个纹理位逐一列出（顺序 = `PREVIEW_SURFACE_INPUTS` 去掉标量 `useSpecularWorkflow`）。
    ///
    /// 返回 `(USD 输入名, 是否接了贴图)`：消费方与契约单测按它核对「13 位一一对应」。
    pub fn texture_slots(&self) -> [(&'static str, Option<TextureBinding>); 13] {
        [
            ("diffuseColor", self.base_color_texture),
            ("emissiveColor", self.emissive_color_texture),
            ("metallic", self.metallic_texture),
            ("roughness", self.roughness_texture),
            ("clearcoat", self.clearcoat_texture),
            ("clearcoatRoughness", self.clearcoat_roughness_texture),
            ("opacity", self.opacity_texture),
            ("opacityThreshold", self.opacity_threshold_texture),
            ("occlusion", self.occlusion_texture),
            ("normal", self.normal_texture),
            ("specularColor", self.specular_color_texture),
            ("ior", self.ior_texture),
            ("displacement", self.displacement_texture),
        ]
    }
}

/// 纹理采样能力（契约入口）：入参是 [`TextureBinding`]（句柄 + 通道取路 + 色彩空间），
/// 出参是**线性、非预乘**的 RGBA（`Color4`）。
///
/// 实现方归 `l1_geom23_image`（像素域能力，不属共用内核数学，不进「只依赖契约」的例外）；
/// 由上层（l4 / 产品壳）以 `&dyn TextureSampler` 注入 `geom23_render` / `geom23_soft`，
/// 两边只依赖契约、互不依赖。句柄未登记 / 已驱逐时返回 `None`——调用方须显式
/// `Unsupported` 并指名缺哪条通道（或按已裁口径回退常量色），不静默出常数。
pub trait TextureSampler: Send + Sync {
    /// 在 `uv`（`0..1`，左上原点、v 向下）按绑定采样一条纹理；取路与色彩空间解码都在实现里。
    ///
    /// 出参约定：线性、非预乘；`channel` 不是 [`TextureChannel::Rgb`] 时，选中通道的值
    /// **复制到 `r`/`g`/`b` 三路**（`a` 原样保留）——标量通道直接取 `.r`，颜色通道取 `.r/.g/.b`。
    fn sample_binding(&self, binding: &TextureBinding, uv: [f32; 2]) -> Option<Color4>;

    /// 该绑定当前可采样吗（句柄未登记 / 已驱逐 → `false`）。
    ///
    /// 默认实现用 `(0,0)` 探一次；实现方若知道句柄表，可覆写为纯查表。
    fn is_bound(&self, binding: &TextureBinding) -> bool {
        self.sample_binding(binding, [0.0, 0.0]).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_surface_defaults_are_the_usd_ones() {
        let p = PreviewSurfaceInputs::default();
        assert_eq!(p.base_color.r, 0.18);
        assert_eq!(p.base_color.a, 1.0);
        assert_eq!(p.metallic, 0.0);
        assert_eq!(p.roughness, 0.5);
        assert_eq!(p.clearcoat, 0.0);
        assert_eq!(p.clearcoat_roughness, 0.01);
        assert_eq!(p.opacity, 1.0);
        assert_eq!(p.opacity_threshold, 0.0);
        assert_eq!(p.occlusion, 1.0);
        assert_eq!(p.normal, [0.0, 0.0, 1.0]);
        assert!(!p.use_specular_workflow);
        assert_eq!(p.ior, 1.5);
        assert_eq!(p.displacement, [0.0, 0.0, 0.0]);
        // 默认一个贴图都没接，消费方据此回退常量色，不许伪造纹理。
        assert!(p.texture_slots().iter().all(|(_, slot)| slot.is_none()));
    }

    #[test]
    fn input_names_are_the_usd_spelling() {
        assert_eq!(PREVIEW_SURFACE_SHADER, "UsdPreviewSurface");
        assert_eq!(PREVIEW_SURFACE_INPUTS.len(), 14);
        // 大小写敏感：USD 是 camelCase，别写成 snake_case。
        assert!(PREVIEW_SURFACE_INPUTS.contains(&"clearcoatRoughness"));
        assert!(PREVIEW_SURFACE_INPUTS.contains(&"opacityThreshold"));
        assert!(PREVIEW_SURFACE_INPUTS.contains(&"useSpecularWorkflow"));
        assert!(!PREVIEW_SURFACE_INPUTS.contains(&"diffuse_color"));
    }

    #[test]
    fn thirteen_texture_slots_cover_every_input_except_the_scalar() {
        let p = PreviewSurfaceInputs::default();
        let slots = p.texture_slots();
        assert_eq!(
            slots.len(),
            13,
            "14 条规范输入去掉标量 useSpecularWorkflow = 13 个纹理位"
        );
        for (name, _) in slots {
            assert!(
                PREVIEW_SURFACE_INPUTS.contains(&name),
                "{name} 必须是 UsdPreviewSurface 的规范输入名"
            );
        }
        // 13 位互不重复，且没有把 useSpecularWorkflow 当纹理位。
        let mut names: Vec<&str> = slots.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 13);
        assert!(!names.contains(&"useSpecularWorkflow"));
    }

    #[test]
    fn binding_expresses_packed_channel_and_color_space() {
        let orm = TextureBinding::raw(TextureHandle(3), TextureChannel::G);
        assert_eq!(orm.channel, TextureChannel::G);
        assert_eq!(orm.color_space, SourceColorSpace::Raw);
        let albedo = TextureBinding::rgb(TextureHandle(1));
        assert_eq!(albedo.channel, TextureChannel::Rgb);
        assert_eq!(albedo.color_space, SourceColorSpace::Srgb);

        let p = PreviewSurfaceInputs {
            roughness_texture: Some(orm),
            base_color_texture: Some(albedo),
            clearcoat_texture: Some(TextureBinding::raw(TextureHandle(5), TextureChannel::R)),
            opacity_texture: Some(TextureBinding::raw(TextureHandle(6), TextureChannel::A)),
            ..PreviewSurfaceInputs::default()
        };
        let bound: Vec<&str> = p
            .texture_slots()
            .iter()
            .filter(|(_, s)| s.is_some())
            .map(|(n, _)| *n)
            .collect();
        assert_eq!(
            bound,
            vec!["diffuseColor", "roughness", "clearcoat", "opacity"]
        );
    }
}
