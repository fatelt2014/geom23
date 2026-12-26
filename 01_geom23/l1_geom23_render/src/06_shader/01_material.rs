//! 材质编译（契约 `material::MaterialCompiler`；契约原文：**编译只在 render 侧实现**）。
//!
//! 对齐 `UsdShade` / `UsdPreviewSurface`：`MaterialDesc` 只描述「哪个输入接什么」，
//! 本模块把它折成两样东西——
//!
//! - 一个 [`ShaderProgram`] 句柄（同描述必须同句柄，缓存命中不重复编译）；
//! - 一份解析好的 [`PreviewSurface`]：每条输入的**实际取值**（没绑的取 USD 默认值）、
//!   以及哪几条通道接了纹理（纹理采样由后端做，本层拿不到像素）。
//!
//! # 校验口径
//!
//! - 表面着色器只认 `UsdPreviewSurface`（USD 里唯一的跨 DCC 预览表面约定），其它一律
//!   `Unsupported`，不猜、不静默降级；
//! - 必需输入缺一即编译不过；
//! - 输入名不在 [`PREVIEW_INPUTS`] 里 → `Unsupported`（USD 的 `UsdPreviewSurface` 没有这个输入，
//!   带名字报出来，方便调用方改绑定）；
//! - 类型要对得上（标量 / 颜色 / 向量），但**纹理可以接任何输入**（USD 的连接语义）；
//! - 标量按 USD 的值域校验（粗糙度、金属度、不透明度这些必须落在 `0..=1`）。
//!
//! # 缺口（已登记看板）
//!
//! 纹理输入只有 `TextureHandle`，本层拿不到「句柄是否驻留」（那是 `gpu_resource` 的事），
//! 所以只记录哪条通道接了纹理，不校验纹理可用性。

use geom23_contracts::base::Color4;
use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::material::{
    MaterialBinding, MaterialCompiler, MaterialDesc, PreviewSurfaceInputs, ShaderInput,
    ShaderProgram, TextureSampler,
};

/// 本期唯一支持的表面着色器（`UsdPreviewSurface`）。
pub const PREVIEW_SURFACE: &str = "UsdPreviewSurface";

/// `UsdPreviewSurface` 的必需输入：缺一个就编译不过。
pub const REQUIRED_INPUTS: [&str; 1] = ["diffuseColor"];

/// 输入的取值类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    /// 单标量。
    Scalar,
    /// 颜色（线性、非预乘）。
    Color,
    /// 浮点向量。
    Vector,
}

impl InputKind {
    /// 该类型是否接受这个取值（纹理对任何输入都合法，单独判）。
    #[must_use]
    pub fn accepts(self, input: ShaderInput) -> bool {
        matches!(
            (self, input),
            (Self::Scalar, ShaderInput::Scalar(_))
                | (Self::Color, ShaderInput::Color(_))
                | (Self::Vector, ShaderInput::Vector(_))
        )
    }

    /// 中文名（报错信息用）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Scalar => "标量",
            Self::Color => "颜色",
            Self::Vector => "向量",
        }
    }
}

/// 一条 `UsdPreviewSurface` 输入的规格。
///
/// 只留「名字 / 取值类型 / 值域」三件算法性元数据；**默认值不在这里**——按看板裁定，
/// 规范输入名与默认值的真值在契约 `PreviewSurfaceInputs`，本层从契约投影（见 [`default_input`]）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputSpec {
    /// 输入名（USD 风格，与 `MaterialBinding::name` 对齐）。
    pub name: &'static str,
    /// 取值类型。
    pub kind: InputKind,
    /// 标量的合法区间（闭区间）；`None` 表示不校验。
    pub range: Option<(f64, f64)>,
}

/// `UsdPreviewSurface` 的全部输入规格（名字、类型、值域）。
///
/// 值域依据 USD 规范：`metallic` / `roughness` / `clearcoat` / `clearcoatRoughness` /
/// `opacity` / `opacityThreshold` / `occlusion` 都在 `0..=1`，`ior` 从 1 起。
/// 名字集合必须与契约 `PREVIEW_SURFACE_INPUTS` 相同（有锚点测试锁住）。
pub const PREVIEW_INPUTS: [InputSpec; 14] = [
    InputSpec {
        name: "diffuseColor",
        kind: InputKind::Color,
        range: None,
    },
    InputSpec {
        name: "emissiveColor",
        kind: InputKind::Color,
        range: None,
    },
    InputSpec {
        name: "specularColor",
        kind: InputKind::Color,
        range: None,
    },
    InputSpec {
        name: "useSpecularWorkflow",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "metallic",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "roughness",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "clearcoat",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "clearcoatRoughness",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "opacity",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "opacityThreshold",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "ior",
        kind: InputKind::Scalar,
        range: Some((1.0, f64::MAX)),
    },
    InputSpec {
        name: "occlusion",
        kind: InputKind::Scalar,
        range: Some((0.0, 1.0)),
    },
    InputSpec {
        name: "displacement",
        kind: InputKind::Vector,
        range: None,
    },
    InputSpec {
        name: "normal",
        kind: InputKind::Vector,
        range: None,
    },
];

/// 未绑定时该输入的取值：**从契约默认值投影**，本层不再自存一份 USD 默认表。
#[must_use]
pub fn default_input(name: &str) -> Option<ShaderInput> {
    let inputs = PreviewSurfaceInputs::default();
    Some(match name {
        "diffuseColor" => ShaderInput::Color(inputs.base_color),
        "emissiveColor" => ShaderInput::Color(inputs.emissive_color),
        "specularColor" => ShaderInput::Color(inputs.specular_color),
        "useSpecularWorkflow" => ShaderInput::Scalar(if inputs.use_specular_workflow {
            1.0
        } else {
            0.0
        }),
        "metallic" => ShaderInput::Scalar(inputs.metallic),
        "roughness" => ShaderInput::Scalar(inputs.roughness),
        "clearcoat" => ShaderInput::Scalar(inputs.clearcoat),
        "clearcoatRoughness" => ShaderInput::Scalar(inputs.clearcoat_roughness),
        "opacity" => ShaderInput::Scalar(inputs.opacity),
        "opacityThreshold" => ShaderInput::Scalar(inputs.opacity_threshold),
        "ior" => ShaderInput::Scalar(inputs.ior),
        "occlusion" => ShaderInput::Scalar(inputs.occlusion),
        "displacement" => ShaderInput::Vector(inputs.displacement),
        "normal" => ShaderInput::Vector(inputs.normal),
        _ => return None,
    })
}

/// 解析后的一条 `UsdPreviewSurface` 取值：**直接持契约 `PreviewSurfaceInputs`**。
///
/// 不再另立 14 个同义字段（§10-12「一个名词一处定义」）：`diffuseColor` 对应
/// `base_color`、`normal` 对应常量法线 `normal`，法线贴图对应 `normal_texture`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewSurface {
    /// 契约规范输入（数值 + 可选纹理覆写）。
    pub inputs: PreviewSurfaceInputs,
}

impl PreviewSurface {
    /// 按 USD 默认值构造（未绑定任何输入时的取值，真值在契约）。
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            inputs: PreviewSurfaceInputs::default(),
        }
    }

    /// 由契约输入直接构造（单向适配：调用方已在契约侧备好数据时走这里）。
    #[must_use]
    pub const fn from_inputs(inputs: PreviewSurfaceInputs) -> Self {
        Self { inputs }
    }

    /// 基础色（线性、非预乘；alpha 也来自这里）。
    #[must_use]
    pub const fn base_color(&self) -> Color4 {
        self.inputs.base_color
    }

    /// 自发光色。
    #[must_use]
    pub const fn emissive_color(&self) -> Color4 {
        self.inputs.emissive_color
    }

    /// 镜面反射色（`use_specular_workflow = 1` 时才用）。
    #[must_use]
    pub const fn specular_color(&self) -> Color4 {
        self.inputs.specular_color
    }

    /// 是否走「镜面色 + 光泽度」的传统工作流。
    #[must_use]
    pub const fn use_specular_workflow(&self) -> bool {
        self.inputs.use_specular_workflow
    }

    /// 金属度。
    #[must_use]
    pub const fn metallic(&self) -> f64 {
        self.inputs.metallic
    }

    /// 粗糙度。
    #[must_use]
    pub const fn roughness(&self) -> f64 {
        self.inputs.roughness
    }

    /// 清漆层强度。
    #[must_use]
    pub const fn clearcoat(&self) -> f64 {
        self.inputs.clearcoat
    }

    /// 清漆层粗糙度。
    #[must_use]
    pub const fn clearcoat_roughness(&self) -> f64 {
        self.inputs.clearcoat_roughness
    }

    /// 不透明度。
    #[must_use]
    pub const fn opacity(&self) -> f64 {
        self.inputs.opacity
    }

    /// alpha 测试阈值（`opacity < 阈值` 的像素整块丢弃）。
    #[must_use]
    pub const fn opacity_threshold(&self) -> f64 {
        self.inputs.opacity_threshold
    }

    /// 折射率。
    #[must_use]
    pub const fn ior(&self) -> f64 {
        self.inputs.ior
    }

    /// 环境光遮蔽系数（1 = 不遮）。
    #[must_use]
    pub const fn occlusion(&self) -> f64 {
        self.inputs.occlusion
    }

    /// 常量法线（切线空间，`(0,0,1)` 即不扰动）。
    #[must_use]
    pub const fn normal(&self) -> [f64; 3] {
        self.inputs.normal
    }

    /// 位移量。
    #[must_use]
    pub const fn displacement(&self) -> [f64; 3] {
        self.inputs.displacement
    }

    /// 该表面是否完全不透明（`opacity >= 1`），后端可据此省掉混合。
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.inputs.opacity >= 1.0
    }

    /// 该表面是否会触发 alpha 测试。
    #[must_use]
    pub fn is_alpha_tested(&self) -> bool {
        self.inputs.opacity_threshold > 0.0
    }

    /// 这份材质接了哪些贴图通道（USD 规范输入名，按 `PREVIEW_SURFACE_INPUTS` 顺序；空 = 纯常量）。
    #[must_use]
    pub fn textured_slots(&self) -> Vec<&'static str> {
        self.inputs
            .texture_slots()
            .into_iter()
            .filter(|(_, binding)| binding.is_some())
            .map(|(name, _)| name)
            .collect()
    }

    /// CPU 执行链的采样注入口：`sampler` 是上层（l4 / 产品壳，实现方 `geom23_image`）注入的
    /// [`TextureSampler`]。接了贴图却没注入 → 显式 `Unsupported` 并**指名缺哪条通道**（不静默
    /// 回退常量值）；没接贴图时返回 `Ok` 原样。
    ///
    /// GPU 后端（Vulkan / GLES）直接对驻留贴图自采，不走这条注入口。
    pub fn require_sampler<'a>(
        &self,
        sampler: Option<&'a dyn TextureSampler>,
    ) -> core::result::Result<Option<&'a dyn TextureSampler>, ContractError> {
        let slots = self.textured_slots();
        match (slots.first(), sampler) {
            (None, _) => Ok(sampler),
            (Some(name), None) => Err(missing_sampler_error(name)),
            (Some(_), Some(injected)) => Ok(Some(injected)),
        }
    }

    /// 命中点逐像素采样（CPU 执行链）：把 13 个纹理位里已接的绑定按 `uv` 采样成一份常量取值。
    ///
    /// 通道取路与色彩空间解码归 [`TextureSampler`]（出参线性、非预乘）；标量通道取 `.r`，
    /// 颜色通道取 `.r/.g/.b`；法线贴图按切线空间 `(r,g,b)·2−1` 写进 `normal`；置换贴图取
    /// `(r,g,b)` 三路写进 `displacement`。采样结果写回后所有纹理位清空（已烘焙成常量）。
    /// 句柄未登记 / 已驱逐（取样返回 `None`）显式报错并指名通道。
    pub fn resolve_at(
        &self,
        uv: [f32; 2],
        sampler: &dyn TextureSampler,
    ) -> core::result::Result<Self, ContractError> {
        let mut out = self.inputs;
        let mut sampled: [Option<Color4>; 13] = [None; 13];
        for (slot, (name, binding)) in self.inputs.texture_slots().into_iter().enumerate() {
            if let Some(binding) = binding {
                let value = sampler.sample_binding(&binding, uv).ok_or_else(|| {
                    ContractError::Backend(format!(
                        "geom23_render: 贴图通道 {name} 的句柄未登记或已驱逐（TextureSampler 取不到像素）"
                    ))
                })?;
                sampled[slot] = Some(value);
            }
        }
        let scalar = |value: Option<Color4>, fallback: f64| -> f64 {
            value.map_or(fallback, |c| f64::from(c.r))
        };
        if let Some(c) = sampled[0] {
            out.base_color = Color4 {
                r: c.r,
                g: c.g,
                b: c.b,
                a: out.base_color.a,
            };
        }
        if let Some(c) = sampled[1] {
            out.emissive_color = Color4 {
                r: c.r,
                g: c.g,
                b: c.b,
                a: out.emissive_color.a,
            };
        }
        out.metallic = scalar(sampled[2], out.metallic);
        out.roughness = scalar(sampled[3], out.roughness);
        out.clearcoat = scalar(sampled[4], out.clearcoat);
        out.clearcoat_roughness = scalar(sampled[5], out.clearcoat_roughness);
        out.opacity = scalar(sampled[6], out.opacity);
        out.opacity_threshold = scalar(sampled[7], out.opacity_threshold);
        out.occlusion = scalar(sampled[8], out.occlusion);
        if let Some(c) = sampled[9] {
            out.normal = [
                f64::from(c.r) * 2.0 - 1.0,
                f64::from(c.g) * 2.0 - 1.0,
                f64::from(c.b) * 2.0 - 1.0,
            ];
        }
        if let Some(c) = sampled[10] {
            out.specular_color = Color4 {
                r: c.r,
                g: c.g,
                b: c.b,
                a: out.specular_color.a,
            };
        }
        out.ior = scalar(sampled[11], out.ior);
        if let Some(c) = sampled[12] {
            out.displacement = [f64::from(c.r), f64::from(c.g), f64::from(c.b)];
        }
        out.base_color_texture = None;
        out.emissive_color_texture = None;
        out.metallic_texture = None;
        out.roughness_texture = None;
        out.clearcoat_texture = None;
        out.clearcoat_roughness_texture = None;
        out.opacity_texture = None;
        out.opacity_threshold_texture = None;
        out.occlusion_texture = None;
        out.normal_texture = None;
        out.specular_color_texture = None;
        out.ior_texture = None;
        out.displacement_texture = None;
        Ok(Self { inputs: out })
    }
}

/// 缺注入采样器时的显式拒绝：逐通道静态文案（`ContractError::Unsupported` 只收 `&'static str`），
/// 文案里点名缺的是哪条 USD 输入。
fn missing_sampler_error(channel: &'static str) -> ContractError {
    match channel {
        "diffuseColor" => ContractError::Unsupported(
            "geom23_render: 贴图通道 diffuseColor 缺注入 &dyn TextureSampler",
        ),
        "emissiveColor" => ContractError::Unsupported(
            "geom23_render: 贴图通道 emissiveColor 缺注入 &dyn TextureSampler",
        ),
        "metallic" => ContractError::Unsupported(
            "geom23_render: 贴图通道 metallic 缺注入 &dyn TextureSampler",
        ),
        "roughness" => ContractError::Unsupported(
            "geom23_render: 贴图通道 roughness 缺注入 &dyn TextureSampler",
        ),
        "clearcoat" => ContractError::Unsupported(
            "geom23_render: 贴图通道 clearcoat 缺注入 &dyn TextureSampler",
        ),
        "clearcoatRoughness" => ContractError::Unsupported(
            "geom23_render: 贴图通道 clearcoatRoughness 缺注入 &dyn TextureSampler",
        ),
        "opacity" => {
            ContractError::Unsupported("geom23_render: 贴图通道 opacity 缺注入 &dyn TextureSampler")
        }
        "opacityThreshold" => ContractError::Unsupported(
            "geom23_render: 贴图通道 opacityThreshold 缺注入 &dyn TextureSampler",
        ),
        "occlusion" => ContractError::Unsupported(
            "geom23_render: 贴图通道 occlusion 缺注入 &dyn TextureSampler",
        ),
        "normal" => {
            ContractError::Unsupported("geom23_render: 贴图通道 normal 缺注入 &dyn TextureSampler")
        }
        "specularColor" => ContractError::Unsupported(
            "geom23_render: 贴图通道 specularColor 缺注入 &dyn TextureSampler",
        ),
        "ior" => {
            ContractError::Unsupported("geom23_render: 贴图通道 ior 缺注入 &dyn TextureSampler")
        }
        "displacement" => ContractError::Unsupported(
            "geom23_render: 贴图通道 displacement 缺注入 &dyn TextureSampler",
        ),
        _ => ContractError::Unsupported("geom23_render: 材质贴图缺注入 &dyn TextureSampler"),
    }
}

/// 一条已编译程序的缓存项：描述 + 句柄 + 解析后的取值 + 接了纹理的通道名。
#[derive(Clone, Debug, PartialEq)]
struct ProgramEntry {
    desc: MaterialDesc,
    program: ShaderProgram,
    surface: PreviewSurface,
    textured: Vec<&'static str>,
}

/// 材质缓存：描述 → 程序句柄 + 解析后的取值。
#[derive(Clone, Debug, Default)]
pub struct MaterialCache {
    programs: Vec<ProgramEntry>,
}

impl MaterialCache {
    /// 空缓存。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 已编译的程序数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.programs.len()
    }

    /// 是否还没编译过任何材质。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.programs.is_empty()
    }

    /// 查已编译的程序（不编译）。
    #[must_use]
    pub fn program_of(&self, desc: &MaterialDesc) -> Option<ShaderProgram> {
        self.programs
            .iter()
            .find(|entry| entry.desc == *desc)
            .map(|entry| entry.program)
    }

    /// 查程序对应的描述（诊断面板展示用）。
    #[must_use]
    pub fn desc_of(&self, program: ShaderProgram) -> Option<&MaterialDesc> {
        self.programs
            .iter()
            .find(|entry| entry.program == program)
            .map(|entry| &entry.desc)
    }

    /// 查程序解析出的取值（缺省已补齐）。
    #[must_use]
    pub fn surface_of(&self, program: ShaderProgram) -> Option<&PreviewSurface> {
        self.programs
            .iter()
            .find(|entry| entry.program == program)
            .map(|entry| &entry.surface)
    }

    /// 查程序里哪几条通道接了纹理（按绑定顺序，后端据此决定采样）。
    #[must_use]
    pub fn textured_of(&self, program: ShaderProgram) -> Option<&[&'static str]> {
        self.programs
            .iter()
            .find(|entry| entry.program == program)
            .map(|entry| entry.textured.as_slice())
    }

    /// 查一条输入的规格。
    #[must_use]
    pub fn spec(name: &str) -> Option<&'static InputSpec> {
        PREVIEW_INPUTS.iter().find(|spec| spec.name == name)
    }

    /// 校验一条绑定并返回它对应的（规格，取值）。
    fn check(binding: &MaterialBinding) -> Result<(&'static InputSpec, ShaderInput)> {
        let Some(spec) = Self::spec(binding.name) else {
            return Err(ContractError::Unsupported(
                "material: UsdPreviewSurface 没有这个输入（输入名拼错或不属于预览表面）",
            ));
        };
        // 纹理可以接任何输入（USD 的连接语义），其余类型必须严丝合缝。
        if !matches!(binding.input, ShaderInput::Texture(_)) && !spec.kind.accepts(binding.input) {
            return Err(ContractError::Unsupported(
                "material: 输入类型与 UsdPreviewSurface 规范不符（标量/颜色/向量对不上）",
            ));
        }
        if let (ShaderInput::Scalar(value), Some((low, high))) = (binding.input, spec.range) {
            if !value.is_finite() || value < low || value > high {
                return Err(ContractError::Unsupported(
                    "material: 标量输入超出 UsdPreviewSurface 的值域（如 roughness/opacity 须在 0..=1）",
                ));
            }
        }
        Ok((spec, binding.input))
    }

    /// 把绑定折成一份取值：未绑定的取 USD 默认值，纹理则先取默认值并记名。
    fn resolve(desc: &MaterialDesc) -> Result<(PreviewSurface, Vec<&'static str>)> {
        for required in REQUIRED_INPUTS {
            if !desc.bindings.iter().any(|binding| binding.name == required) {
                return Err(ContractError::Unsupported(
                    "material: UsdPreviewSurface 缺 diffuseColor 绑定",
                ));
            }
        }

        let mut surface = PreviewSurface::defaults();
        let mut textured = Vec::new();
        for binding in &desc.bindings {
            let (spec, input) = Self::check(binding)?;
            if matches!(input, ShaderInput::Texture(_)) {
                // 纹理采样归后端；本层只留「这条通道是纹理驱动」这一事实，取值退回默认值。
                if !textured.contains(&spec.name) {
                    textured.push(spec.name);
                }
                continue;
            }
            match spec.name {
                "diffuseColor" => {
                    if let ShaderInput::Color(value) = input {
                        surface.inputs.base_color = value;
                    }
                }
                "emissiveColor" => {
                    if let ShaderInput::Color(value) = input {
                        surface.inputs.emissive_color = value;
                    }
                }
                "specularColor" => {
                    if let ShaderInput::Color(value) = input {
                        surface.inputs.specular_color = value;
                    }
                }
                "useSpecularWorkflow" => surface.inputs.use_specular_workflow = scalar(input) > 0.5,
                "metallic" => surface.inputs.metallic = scalar(input),
                "roughness" => surface.inputs.roughness = scalar(input),
                "clearcoat" => surface.inputs.clearcoat = scalar(input),
                "clearcoatRoughness" => surface.inputs.clearcoat_roughness = scalar(input),
                "opacity" => surface.inputs.opacity = scalar(input),
                "opacityThreshold" => surface.inputs.opacity_threshold = scalar(input),
                "ior" => surface.inputs.ior = scalar(input),
                "occlusion" => surface.inputs.occlusion = scalar(input),
                "displacement" => {
                    if let ShaderInput::Vector(value) = input {
                        surface.inputs.displacement = value;
                    }
                }
                "normal" => {
                    if let ShaderInput::Vector(value) = input {
                        surface.inputs.normal = value;
                    }
                }
                other => {
                    debug_assert!(false, "PREVIEW_INPUTS 有未接线的输入：{other}");
                    return Err(ContractError::Unsupported(
                        "material: 输入已登记但本层未接线",
                    ));
                }
            }
        }
        Ok((surface, textured))
    }
}

/// 取标量值（调用前已按类型校验过）。
fn scalar(input: ShaderInput) -> f64 {
    match input {
        ShaderInput::Scalar(value) => value,
        _ => 0.0,
    }
}

impl MaterialCompiler for MaterialCache {
    fn compile(&mut self, desc: &MaterialDesc) -> Result<ShaderProgram> {
        if desc.surface_shader != PREVIEW_SURFACE {
            return Err(ContractError::Unsupported(
                "material: 只实现了 UsdPreviewSurface，其它表面着色器未接通",
            ));
        }
        let (surface, textured) = Self::resolve(desc)?;
        if let Some(program) = self.program_of(desc) {
            return Ok(program);
        }
        let program = ShaderProgram(self.programs.len() as u32 + 1);
        self.programs.push(ProgramEntry {
            desc: desc.clone(),
            program,
            surface,
            textured,
        });
        Ok(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::gpu_resource::TextureHandle;
    use geom23_contracts::material::PREVIEW_SURFACE_INPUTS;

    fn binding(name: &'static str, input: ShaderInput) -> MaterialBinding {
        MaterialBinding { name, input }
    }

    fn desc(bindings: Vec<MaterialBinding>) -> MaterialDesc {
        MaterialDesc {
            surface_shader: PREVIEW_SURFACE,
            bindings,
        }
    }

    fn basic() -> MaterialDesc {
        desc(vec![binding(
            "diffuseColor",
            ShaderInput::Color(Color4 {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            }),
        )])
    }

    #[test]
    fn same_description_reuses_the_program() {
        let mut cache = MaterialCache::new();
        let desc = basic();
        let first = cache.compile(&desc).unwrap();
        let second = cache.compile(&desc).unwrap();
        assert_eq!(first, second, "同描述必须同句柄");
        assert_eq!(cache.len(), 1, "缓存命中不再新增");
        assert_eq!(cache.desc_of(first), Some(&desc));
    }

    #[test]
    fn different_bindings_get_different_programs() {
        let mut cache = MaterialCache::new();
        let red = basic();
        let grey = desc(vec![binding(
            "diffuseColor",
            ShaderInput::Color(Color4::default()),
        )]);
        assert_ne!(cache.compile(&red).unwrap(), cache.compile(&grey).unwrap());
        assert_eq!(cache.len(), 2);
        assert!(cache.program_of(&red).is_some());
    }

    #[test]
    fn unbound_inputs_take_the_usd_defaults() {
        let mut cache = MaterialCache::new();
        let program = cache.compile(&basic()).unwrap();
        let surface = cache.surface_of(program).unwrap();
        assert!((surface.base_color().r - 1.0).abs() < 1e-6);
        assert!(
            (surface.roughness() - 0.5).abs() < 1e-6,
            "USD 默认粗糙度 0.5"
        );
        assert!((surface.ior() - 1.5).abs() < 1e-6);
        assert!((surface.opacity() - 1.0).abs() < 1e-6);
        assert!(surface.is_opaque() && !surface.is_alpha_tested());
        assert_eq!(surface.normal()[2], 1.0, "法线默认不扰动");
        assert_eq!(cache.textured_of(program), Some(&[][..]), "没接纹理");
    }

    #[test]
    fn seven_channels_are_all_wired() {
        let mut cache = MaterialCache::new();
        let full = desc(vec![
            binding(
                "diffuseColor",
                ShaderInput::Color(Color4 {
                    r: 0.2,
                    g: 0.4,
                    b: 0.6,
                    a: 0.8,
                }),
            ),
            binding("metallic", ShaderInput::Scalar(0.9)),
            binding("roughness", ShaderInput::Scalar(0.25)),
            binding("normal", ShaderInput::Vector([0.0, 1.0, 0.0])),
            binding("occlusion", ShaderInput::Scalar(0.5)),
            binding(
                "emissiveColor",
                ShaderInput::Color(Color4 {
                    r: 1.0,
                    g: 1.0,
                    b: 0.0,
                    a: 1.0,
                }),
            ),
            binding("clearcoat", ShaderInput::Scalar(0.7)),
            binding("opacity", ShaderInput::Scalar(0.3)),
            binding("opacityThreshold", ShaderInput::Scalar(0.2)),
        ]);
        let program = cache.compile(&full).unwrap();
        let surface = cache.surface_of(program).unwrap();
        assert!((surface.base_color().g - 0.4).abs() < 1e-6);
        assert!((surface.metallic() - 0.9).abs() < 1e-6);
        assert!((surface.roughness() - 0.25).abs() < 1e-6);
        assert_eq!(surface.normal()[1], 1.0);
        assert!((surface.occlusion() - 0.5).abs() < 1e-6);
        assert!((surface.emissive_color().r - 1.0).abs() < 1e-6);
        assert!((surface.clearcoat() - 0.7).abs() < 1e-6);
        assert!((surface.opacity() - 0.3).abs() < 1e-6);
        assert!(surface.is_alpha_tested() && !surface.is_opaque());
    }

    #[test]
    fn texture_channels_are_recorded_and_fall_back_to_defaults() {
        let mut cache = MaterialCache::new();
        let textured = desc(vec![
            binding("diffuseColor", ShaderInput::Texture(TextureHandle(3))),
            binding("roughness", ShaderInput::Texture(TextureHandle(4))),
        ]);
        let program = cache.compile(&textured).unwrap();
        assert_eq!(
            cache.textured_of(program),
            Some(&["diffuseColor", "roughness"][..])
        );
        let surface = cache.surface_of(program).unwrap();
        assert!(
            (surface.base_color().r - 0.18).abs() < 1e-6,
            "纹理通道取值退回默认"
        );
        assert!((surface.roughness() - 0.5).abs() < 1e-6);
    }

    struct FixedSampler;
    impl TextureSampler for FixedSampler {
        fn sample_binding(
            &self,
            binding: &geom23_contracts::material::TextureBinding,
            _uv: [f32; 2],
        ) -> Option<Color4> {
            match binding.texture.0 {
                1 => Some(Color4 {
                    r: 0.25,
                    g: 0.25,
                    b: 0.25,
                    a: 1.0,
                }),
                2 => Some(Color4 {
                    r: 0.5,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                }),
                _ => None,
            }
        }
    }

    #[test]
    fn textured_channels_need_an_injected_sampler_and_sample_by_binding() {
        use geom23_contracts::gpu_resource::TextureHandle;
        use geom23_contracts::material::{TextureBinding, TextureChannel};

        let base = PreviewSurface {
            inputs: PreviewSurfaceInputs {
                roughness_texture: Some(TextureBinding::raw(TextureHandle(1), TextureChannel::G)),
                normal_texture: Some(TextureBinding::rgb(TextureHandle(2))),
                ..PreviewSurfaceInputs::default()
            },
        };
        assert_eq!(base.textured_slots(), vec!["roughness", "normal"]);

        // 缺注入：显式 Unsupported 且指名缺哪条通道。
        let missing = base.require_sampler(None);
        let named =
            matches!(&missing, Err(ContractError::Unsupported(msg)) if msg.contains("roughness"));
        assert!(named, "缺注入要显式 Unsupported 并指名通道 roughness");

        // 注入了：逐像素采样，值写进常量位，纹理位清空（已烘成常量）。
        let injected = base
            .require_sampler(Some(&FixedSampler))
            .expect("有注入应通过")
            .expect("有注入");
        let resolved = base.resolve_at([0.25, 0.75], injected).expect("采样成功");
        assert_eq!(resolved.inputs.roughness, 0.25);
        assert_eq!(resolved.inputs.normal, [0.0, 1.0, 1.0]);
        assert!(resolved.textured_slots().is_empty());

        // 句柄查不到 → 显式报错并指名通道。
        struct EmptySampler;
        impl TextureSampler for EmptySampler {
            fn sample_binding(&self, _: &TextureBinding, _: [f32; 2]) -> Option<Color4> {
                None
            }
        }
        let err = base.resolve_at([0.0, 0.0], &EmptySampler).unwrap_err();
        assert!(
            matches!(&err, ContractError::Backend(msg) if msg.contains("roughness")),
            "查不到句柄要指名通道，实际：{err:?}"
        );

        // 纯常量材质不需要采样器。
        assert!(PreviewSurface::defaults()
            .require_sampler(None)
            .unwrap()
            .is_none());
    }

    #[test]
    fn unknown_surface_shader_is_unsupported() {
        let mut cache = MaterialCache::new();
        let bogus = MaterialDesc {
            surface_shader: "UsdMaterialX_bogus",
            bindings: vec![binding("diffuseColor", ShaderInput::Scalar(1.0))],
        };
        assert!(cache.is_empty());
        assert!(matches!(
            cache.compile(&bogus).unwrap_err(),
            ContractError::Unsupported(message) if message.contains("UsdPreviewSurface")
        ));
    }

    #[test]
    fn missing_required_input_is_unsupported() {
        let mut cache = MaterialCache::new();
        let error = cache
            .compile(&desc(vec![binding("roughness", ShaderInput::Scalar(0.4))]))
            .unwrap_err();
        assert!(matches!(
            error,
            ContractError::Unsupported(message) if message.contains("diffuseColor")
        ));
        assert_eq!(cache.len(), 0, "编译失败不许占句柄");
    }

    #[test]
    fn unknown_input_name_is_rejected_by_name() {
        let mut cache = MaterialCache::new();
        let error = cache
            .compile(&desc(vec![
                binding("diffuseColor", ShaderInput::Color(Color4::default())),
                binding("baseColor", ShaderInput::Color(Color4::default())),
            ]))
            .unwrap_err();
        assert!(matches!(
            error,
            ContractError::Unsupported(message) if message.contains("没有这个输入")
        ));
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn wrong_type_and_out_of_range_are_rejected() {
        let mut cache = MaterialCache::new();
        let wrong_type = desc(vec![
            binding("diffuseColor", ShaderInput::Color(Color4::default())),
            binding("metallic", ShaderInput::Color(Color4::default())),
        ]);
        assert!(matches!(
            cache.compile(&wrong_type).unwrap_err(),
            ContractError::Unsupported(message) if message.contains("类型")
        ));

        let out_of_range = desc(vec![
            binding("diffuseColor", ShaderInput::Color(Color4::default())),
            binding("roughness", ShaderInput::Scalar(2.0)),
        ]);
        assert!(matches!(
            cache.compile(&out_of_range).unwrap_err(),
            ContractError::Unsupported(message) if message.contains("值域")
        ));

        let bad_ior = desc(vec![
            binding("diffuseColor", ShaderInput::Color(Color4::default())),
            binding("ior", ShaderInput::Scalar(0.5)),
        ]);
        assert!(cache.compile(&bad_ior).is_err(), "ior 不得小于 1");
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn every_spec_default_comes_from_the_contract() {
        for spec in &PREVIEW_INPUTS {
            let default = default_input(spec.name).expect("每条规格都必须能从契约取到默认值");
            assert!(spec.kind.accepts(default), "{} 的默认值类型不对", spec.name);
            if let (ShaderInput::Scalar(value), Some((low, high))) = (default, spec.range) {
                assert!(value >= low && value <= high, "{} 默认值超值域", spec.name);
            }
        }
        assert!(
            default_input("baseColor").is_none(),
            "不存在的输入没有默认值"
        );
        assert_eq!(
            MaterialCache::spec("diffuseColor").map(|s| s.name),
            Some("diffuseColor")
        );
        assert!(MaterialCache::spec("baseColor").is_none());
    }

    #[test]
    fn preview_surface_holds_the_contract_inputs_and_names_match_the_contract() {
        // 注释锚点：取值真值就是契约 `PreviewSurfaceInputs`，本层只留名字/类型/值域。
        let surface = PreviewSurface::defaults();
        assert_eq!(
            surface.inputs,
            PreviewSurfaceInputs::default(),
            "兑现算默认值必须与契约同源，否则两处默认值会漂移"
        );
        let mut local: Vec<&str> = PREVIEW_INPUTS.iter().map(|spec| spec.name).collect();
        let mut contract: Vec<&str> = PREVIEW_SURFACE_INPUTS.to_vec();
        local.sort_unstable();
        contract.sort_unstable();
        assert_eq!(local, contract, "规范输入名一处定义（契约）");
    }
}
