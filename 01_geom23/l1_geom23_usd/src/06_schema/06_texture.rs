//! 贴图节点（`usd.md` §5 `schema`：材质读写里的「图从哪来」）。
//!
//! 对齐 UsdPreview Material 家族的读图三件套：
//!
//! | `info:id` | 作用 | 本模块怎么读 |
//! | --- | --- | --- |
//! | `UsdUVTexture` | 唯一读图节点 | `file` / `st` / `wrapS` / `wrapT` / `scale` / `bias` / `fallback` / `sourceColorSpace` |
//! | `UsdPrimvarReader_float2` | 提供 st | `varname` → UV 集名 |
//! | `UsdTransform2d` | UV 的 SRT | 只记节点路径，SRT 数值暂不展开（⛔ 见看板） |
//!
//! 通道口径：USD 侧是 `UsdPreviewSurface` 的一组输入名，本项目侧是 7 条材质通道
//! （另加置换）。两者用 [`TextureChannel`] 对齐，**不给 USD 改名**。

use crate::error::{Result, UsdError};
use crate::material;
use crate::path::SdfPath;
use crate::prim::Prim;
use crate::value::Value;

/// `UsdUVTexture` 的 `info:id`。
pub const UV_TEXTURE_ID: &str = "UsdUVTexture";
/// `UsdPrimvarReader_float2` 的 `info:id`。
pub const PRIMVAR_READER_FLOAT2_ID: &str = "UsdPrimvarReader_float2";
/// `UsdPrimvarReader` 的公共前缀（`_float` / `_float3` / `_normal` … 同族）。
pub const PRIMVAR_READER_PREFIX: &str = "UsdPrimvarReader";
/// `UsdTransform2d` 的 `info:id`。
pub const TRANSFORM_2D_ID: &str = "UsdTransform2d";

/// 环绕方式（`inputs:wrapS` / `inputs:wrapT`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapMode {
    /// 单元方格外返回透明白。
    Black,
    /// 拉伸边缘。
    Clamp,
    /// 平铺重复。
    Repeat,
    /// 镜像重复。
    Mirror,
    /// 用文件自带元数据，缺省按 `Black`（USD 规定）。
    #[default]
    UseMetadata,
}

impl WrapMode {
    /// 由 USD token 解析；未知 token 返回 `None`。
    #[must_use]
    pub fn from_token(text: &str) -> Option<Self> {
        match text {
            "black" => Some(Self::Black),
            "clamp" => Some(Self::Clamp),
            "repeat" => Some(Self::Repeat),
            "mirror" => Some(Self::Mirror),
            "useMetadata" => Some(Self::UseMetadata),
            _ => None,
        }
    }

    /// 回到 USD token。
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::Clamp => "clamp",
            Self::Repeat => "repeat",
            Self::Mirror => "mirror",
            Self::UseMetadata => "useMetadata",
        }
    }
}

/// 源图色彩空间（`inputs:sourceColorSpace`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureColorSpace {
    /// 按文件原样使用（法线图必须走这一档）。
    Raw,
    /// 按 sRGB 传输曲线解码。
    Srgb,
    /// 看文件元数据，缺省时 8 位 3/4 通道按 sRGB。
    #[default]
    Auto,
}

impl TextureColorSpace {
    /// 由 USD token 解析。
    #[must_use]
    pub fn from_token(text: &str) -> Option<Self> {
        match text {
            "raw" => Some(Self::Raw),
            "sRGB" => Some(Self::Srgb),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    /// 回到 USD token。
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Srgb => "sRGB",
            Self::Auto => "auto",
        }
    }
}

/// 本项目侧的材质通道（7 条通道 + 置换）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextureChannel {
    /// 底色（`diffuseColor`）。
    BaseColor,
    /// 金属度 + 粗糙度（`metallic` / `roughness`）。
    MetalRough,
    /// 切线空间法线（`normal`）。
    Normal,
    /// 环境遮蔽（`occlusion`）。
    Occlusion,
    /// 自发光（`emissiveColor`）。
    Emissive,
    /// 清漆（`clearcoat` / `clearcoatRoughness`）。
    Clearcoat,
    /// 不透明度（`opacity`，阈值 `opacityThreshold` 同通道）。
    Opacity,
    /// 置换（`displacement`）。
    Displacement,
}

impl TextureChannel {
    /// 全部通道（固定顺序，便于稳定输出）。
    pub const ALL: [Self; 8] = [
        Self::BaseColor,
        Self::MetalRough,
        Self::Normal,
        Self::Occlusion,
        Self::Emissive,
        Self::Clearcoat,
        Self::Opacity,
        Self::Displacement,
    ];

    /// 该通道对应的 `UsdPreviewSurface` 输入名。
    #[must_use]
    pub fn surface_inputs(self) -> &'static [&'static str] {
        match self {
            Self::BaseColor => &["diffuseColor"],
            Self::MetalRough => &["metallic", "roughness"],
            Self::Normal => &["normal"],
            Self::Occlusion => &["occlusion"],
            Self::Emissive => &["emissiveColor"],
            Self::Clearcoat => &["clearcoat", "clearcoatRoughness"],
            Self::Opacity => &["opacity"],
            Self::Displacement => &["displacement"],
        }
    }

    /// 由 USD 输入名反查通道；不属于任何通道返回 `None`。
    #[must_use]
    pub fn from_surface_input(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|channel| channel.surface_inputs().contains(&name))
    }

    /// 中文名（报告与面板用）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::BaseColor => "底色",
            Self::MetalRough => "金属粗糙",
            Self::Normal => "法线",
            Self::Occlusion => "遮蔽",
            Self::Emissive => "自发光",
            Self::Clearcoat => "清漆",
            Self::Opacity => "不透明",
            Self::Displacement => "置换",
        }
    }
}

/// 一张 `UsdUVTexture` 读出来的东西。
#[derive(Clone, Debug, PartialEq)]
pub struct TextureNode {
    /// 贴图节点自己的 prim 路径。
    pub path: SdfPath,
    /// 源图（`inputs:file`，可能是 `@a/b.<UDIM>.png@` 形式）。
    pub file: String,
    /// 消费者接下的是哪一路输出（`outputs:rgb` / `outputs:r` / `outputs:a` …）。
    pub output: String,
    /// UV 集名（`st` 经 `UsdPrimvarReader_float2.varname` 得到；`None` 表示没接线）。
    pub uv_set: Option<String>,
    /// `st` 上游若是 `UsdTransform2d`，记它的节点路径（SRT 数值未展开）。
    pub uv_transform: Option<SdfPath>,
    /// 横向环绕。
    pub wrap_s: WrapMode,
    /// 纵向环绕。
    pub wrap_t: WrapMode,
    /// 源图色彩空间。
    pub color_space: TextureColorSpace,
    /// 乘子（`output = texture * scale + bias`）。
    pub scale: Option<[f64; 4]>,
    /// 偏置。
    pub bias: Option<[f64; 4]>,
    /// 读图失败时的兜底值。
    pub fallback: Option<[f64; 4]>,
}

impl TextureNode {
    /// 是否需要按 UDIM 分块解析。
    #[must_use]
    pub fn has_udim(&self) -> bool {
        self.file.contains("<UDIM>")
    }

    /// 法线图的 USD 约定：8 位图必须 `sourceColorSpace=raw` 且 `scale/bias` 归一到 [-1,1]。
    #[must_use]
    pub fn is_tangent_space_normal(&self) -> bool {
        self.color_space == TextureColorSpace::Raw
            && self.scale == Some([2.0, 2.0, 2.0, 1.0])
            && self.bias == Some([-1.0, -1.0, -1.0, 0.0])
    }
}

/// 一个表面输入上的绑定：通道 + 输入名 + 贴图或常量值。
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelBinding {
    /// 归属通道；`None` 表示该输入不对应 7 条通道之一。
    pub channel: Option<TextureChannel>,
    /// `UsdPreviewSurface` 的输入名（`diffuseColor` 等，不带 `inputs:`）。
    pub input: String,
    /// 接在这条输入上的贴图；`None` 表示没接线。
    pub texture: Option<TextureNode>,
    /// 作者写的常量值（有贴图时按 USD 规则无意义）。
    pub value: Option<Value>,
}

/// 一份 `UsdPreviewSurface` 网络的读入结果。
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewSurface {
    /// 表面着色器的 prim 路径。
    pub path: SdfPath,
    /// `info:id`（正常是 `UsdPreviewSurface`；别的实现如实报出，通道表为空）。
    pub shader_id: String,
    /// 全部输入（按通道顺序，再按输入名）。
    pub bindings: Vec<ChannelBinding>,
}

impl PreviewSurface {
    /// 某条通道的绑定（同通道两个输入时取第一个）。
    #[must_use]
    pub fn channel(&self, channel: TextureChannel) -> Option<&ChannelBinding> {
        self.bindings
            .iter()
            .find(|binding| binding.channel == Some(channel))
    }

    /// 某条通道上的贴图。
    #[must_use]
    pub fn texture(&self, channel: TextureChannel) -> Option<&TextureNode> {
        self.channel(channel)
            .and_then(|binding| binding.texture.as_ref())
    }

    /// 接了贴图的通道（按 [`TextureChannel::ALL`] 顺序）。
    #[must_use]
    pub fn textured_channels(&self) -> Vec<TextureChannel> {
        TextureChannel::ALL
            .into_iter()
            .filter(|channel| self.texture(*channel).is_some())
            .collect()
    }

    /// 既没贴图也没常量值的输入名（默认值生效的输入）。
    #[must_use]
    pub fn defaulted_inputs(&self) -> Vec<&str> {
        self.bindings
            .iter()
            .filter(|binding| binding.texture.is_none() && binding.value.is_none())
            .map(|binding| binding.input.as_str())
            .collect()
    }
}

/// 读一个材质的预览表面网络（`Material.outputs:surface` → `UsdPreviewSurface`）。
pub fn preview_surface(material_prim: &Prim) -> Result<PreviewSurface> {
    let shader_path = material::surface_shader(material_prim)?;
    let shader = material_prim
        .lookup(&shader_path)?
        .ok_or_else(|| UsdError::NotFound(format!("surface shader {shader_path}")))?;
    let shader_id = material::shader_id(&shader).unwrap_or_default();

    let mut bindings = Vec::new();
    if shader_id == material::PREVIEW_SURFACE_ID {
        for name in material::inputs(&shader)? {
            let source = material::input_source(&shader, &name)?;
            let texture = match &source {
                Some(source) => Some(texture_node(&shader, source)?),
                None => None,
            };
            let value = shader.attr(&material::input_attr(&name)).get().ok();
            bindings.push(ChannelBinding {
                channel: TextureChannel::from_surface_input(&name),
                input: name,
                texture,
                value,
            });
        }
        // 通道在前、按通道与输入名稳定排序；未归属通道的输入排后面。
        bindings.sort_by(|a, b| {
            let key = |binding: &ChannelBinding| {
                (
                    binding
                        .channel
                        .and_then(|channel| {
                            TextureChannel::ALL.iter().position(|item| *item == channel)
                        })
                        .unwrap_or(usize::MAX),
                    binding.input.clone(),
                )
            };
            key(a).cmp(&key(b))
        });
    }

    Ok(PreviewSurface {
        path: shader_path,
        shader_id,
        bindings,
    })
}

/// 顺着一条输入连接读到 `UsdUVTexture` 节点。
fn texture_node(consumer: &Prim, source: &SdfPath) -> Result<TextureNode> {
    let node_path = source.prim_path();
    let node = consumer
        .lookup(&node_path)?
        .ok_or_else(|| UsdError::NotFound(format!("texture node {node_path}")))?;
    if !material::is_shader_of(&node, UV_TEXTURE_ID) {
        return Err(UsdError::Unsupported(
            "texture: 输入连接的着色器不是 UsdUVTexture（其余贴图实现未接通）",
        ));
    }
    let file = match node.attr("inputs:file").get()? {
        Value::Asset(path) | Value::String(path) => path,
        other => {
            return Err(UsdError::TypeMismatch {
                expected: "asset".to_string(),
                got: other.type_name().to_string(),
            });
        }
    };
    if file.is_empty() {
        return Err(UsdError::InvalidValue("texture: inputs:file 为空"));
    }
    let (uv_set, uv_transform) = uv_of(&node)?;
    Ok(TextureNode {
        path: node_path,
        file,
        output: source.property().unwrap_or_default().to_string(),
        uv_set,
        uv_transform,
        wrap_s: wrap_mode(&node, "inputs:wrapS")?,
        wrap_t: wrap_mode(&node, "inputs:wrapT")?,
        color_space: color_space(&node, "inputs:sourceColorSpace")?,
        scale: vec4(&node, "inputs:scale")?,
        bias: vec4(&node, "inputs:bias")?,
        fallback: vec4(&node, "inputs:fallback")?,
    })
}

/// `st` 上游：UV 集名与（可选的）`UsdTransform2d` 节点。
fn uv_of(node: &Prim) -> Result<(Option<String>, Option<SdfPath>)> {
    let Some(source) = material::input_source(node, "st")? else {
        return Ok((None, None));
    };
    let upstream_path = source.prim_path();
    let Some(upstream) = node.lookup(&upstream_path)? else {
        return Err(UsdError::NotFound(format!("st reader {upstream_path}")));
    };
    let id = material::shader_id(&upstream).unwrap_or_default();
    if id == TRANSFORM_2D_ID {
        // 变换节点的上游还是 primvar 读取器：继续往 `in` 追。
        let (uv_set, _) = uv_of_named(&upstream, "in")?;
        return Ok((uv_set, Some(upstream_path)));
    }
    if id.starts_with(PRIMVAR_READER_PREFIX) {
        let name = match upstream.attr("inputs:varname").get() {
            Ok(Value::Token(name) | Value::String(name)) => name,
            _ => return Ok((None, None)),
        };
        let name = name.trim_start_matches("primvars:").to_string();
        return Ok((Some(name), None));
    }
    Err(UsdError::Unsupported(
        "texture: st 上游不是 UsdPrimvarReader / UsdTransform2d",
    ))
}

/// 从某个节点的指定输入继续向上追 UV 集名。
fn uv_of_named(node: &Prim, input: &str) -> Result<(Option<String>, Option<SdfPath>)> {
    let Some(source) = material::input_source(node, input)? else {
        return Ok((None, None));
    };
    let reader_path = source.prim_path();
    let Some(reader) = node.lookup(&reader_path)? else {
        return Err(UsdError::NotFound(format!("st reader {reader_path}")));
    };
    let name = match reader.attr("inputs:varname").get() {
        Ok(Value::Token(name) | Value::String(name)) => name,
        _ => return Ok((None, None)),
    };
    Ok((
        Some(name.trim_start_matches("primvars:").to_string()),
        Some(reader_path),
    ))
}

/// 读一个 token 型的环绕方式，缺省 `useMetadata`。
fn wrap_mode(node: &Prim, attr: &str) -> Result<WrapMode> {
    let Ok(Value::Token(token) | Value::String(token)) = node.attr(attr).get() else {
        return Ok(WrapMode::default());
    };
    WrapMode::from_token(&token).ok_or(UsdError::InvalidValue("texture: 未知的环绕方式"))
}

/// 读一个 token 型的色彩空间，缺省 `auto`。
fn color_space(node: &Prim, attr: &str) -> Result<TextureColorSpace> {
    let Ok(Value::Token(token) | Value::String(token)) = node.attr(attr).get() else {
        return Ok(TextureColorSpace::default());
    };
    TextureColorSpace::from_token(&token).ok_or(UsdError::InvalidValue("texture: 未知的源色彩空间"))
}

/// 读一个 float4 型参数。
fn vec4(node: &Prim, attr: &str) -> Result<Option<[f64; 4]>> {
    match node.attr(attr).get() {
        Ok(Value::Vec4(values)) => Ok(Some(values)),
        Ok(_) | Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::parse;
    use crate::stage::Stage;

    /// `/W/Looks/Mat` → `PS`；`diffuseColor` 接 `UV`、`normal` 接 `NRM`，
    /// `UV.st` 接 `stReader`（`with_transform` 时中间多一层 `UVT`）。
    fn build(with_transform: bool) -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/W", "Xform").unwrap();
        let material = stage.define_prim("/W/Looks/Mat", "Material").unwrap();
        material
            .attr("outputs:surface")
            .connect_to(&parse("/W/Looks/Mat/PS.outputs:surface").unwrap())
            .unwrap();
        let ps = stage.define_prim("/W/Looks/Mat/PS", "Shader").unwrap();
        ps.attr("info:id")
            .set(&Value::Token(material::PREVIEW_SURFACE_ID.to_string()))
            .unwrap();
        ps.attr("inputs:ior").set(&Value::Float(1.5)).unwrap();
        // 只声明不给值：应当出现在 `defaulted_inputs()` 里。
        ps.attr("inputs:roughness").declare("float").unwrap();
        ps.attr("inputs:diffuseColor")
            .connect_to(&parse("/W/Looks/Mat/UV.outputs:rgb").unwrap())
            .unwrap();
        ps.attr("inputs:normal")
            .connect_to(&parse("/W/Looks/Mat/NRM.outputs:rgb").unwrap())
            .unwrap();

        let reader = stage
            .define_prim("/W/Looks/Mat/stReader", "Shader")
            .unwrap();
        reader
            .attr("info:id")
            .set(&Value::Token(PRIMVAR_READER_FLOAT2_ID.to_string()))
            .unwrap();
        reader
            .attr("inputs:varname")
            .set(&Value::Token("st".to_string()))
            .unwrap();

        let uv = stage.define_prim("/W/Looks/Mat/UV", "Shader").unwrap();
        uv.attr("info:id")
            .set(&Value::Token(UV_TEXTURE_ID.to_string()))
            .unwrap();
        uv.attr("inputs:file")
            .set(&Value::Asset("tex/base.<UDIM>.png".to_string()))
            .unwrap();
        uv.attr("inputs:wrapS")
            .set(&Value::Token("repeat".to_string()))
            .unwrap();
        uv.attr("inputs:sourceColorSpace")
            .set(&Value::Token("sRGB".to_string()))
            .unwrap();

        if with_transform {
            let tf = stage.define_prim("/W/Looks/Mat/UVT", "Shader").unwrap();
            tf.attr("info:id")
                .set(&Value::Token(TRANSFORM_2D_ID.to_string()))
                .unwrap();
            tf.attr("inputs:rotation").set(&Value::Float(90.0)).unwrap();
            tf.attr("inputs:in")
                .connect_to(&parse("/W/Looks/Mat/stReader.outputs:result").unwrap())
                .unwrap();
            uv.attr("inputs:st")
                .connect_to(&parse("/W/Looks/Mat/UVT.outputs:result").unwrap())
                .unwrap();
        } else {
            uv.attr("inputs:st")
                .connect_to(&parse("/W/Looks/Mat/stReader.outputs:result").unwrap())
                .unwrap();
        }

        let nrm = stage.define_prim("/W/Looks/Mat/NRM", "Shader").unwrap();
        nrm.attr("info:id")
            .set(&Value::Token(UV_TEXTURE_ID.to_string()))
            .unwrap();
        nrm.attr("inputs:file")
            .set(&Value::Asset("tex/n.png".to_string()))
            .unwrap();
        nrm.attr("inputs:sourceColorSpace")
            .set(&Value::Token("raw".to_string()))
            .unwrap();
        nrm.attr("inputs:scale")
            .set(&Value::Vec4([2.0, 2.0, 2.0, 1.0]))
            .unwrap();
        nrm.attr("inputs:bias")
            .set(&Value::Vec4([-1.0, -1.0, -1.0, 0.0]))
            .unwrap();
        stage
    }

    fn sample() -> Stage {
        build(false)
    }

    #[test]
    fn channel_table_matches_the_usd_surface_inputs() {
        assert_eq!(
            TextureChannel::from_surface_input("diffuseColor"),
            Some(TextureChannel::BaseColor)
        );
        assert_eq!(
            TextureChannel::from_surface_input("roughness"),
            Some(TextureChannel::MetalRough)
        );
        assert_eq!(
            TextureChannel::from_surface_input("clearcoatRoughness"),
            Some(TextureChannel::Clearcoat)
        );
        assert_eq!(TextureChannel::from_surface_input("ior"), None);
        assert_eq!(TextureChannel::BaseColor.surface_inputs(), ["diffuseColor"]);
        assert_eq!(WrapMode::from_token("mirror"), Some(WrapMode::Mirror));
        assert!(WrapMode::from_token("warp").is_none());
        assert_eq!(
            TextureColorSpace::from_token("raw"),
            Some(TextureColorSpace::Raw)
        );
        assert_eq!(WrapMode::default().token(), "useMetadata");
    }

    #[test]
    fn preview_surface_reads_textures_and_uv_sets() {
        let stage = sample();
        let material = stage.prim_at("/W/Looks/Mat").unwrap();
        let surface = preview_surface(&material).unwrap();
        assert_eq!(surface.shader_id, material::PREVIEW_SURFACE_ID);
        assert_eq!(surface.path, parse("/W/Looks/Mat/PS").unwrap());

        let base = surface.texture(TextureChannel::BaseColor).unwrap();
        assert_eq!(base.file, "tex/base.<UDIM>.png");
        assert!(base.has_udim());
        assert_eq!(base.uv_set.as_deref(), Some("st"));
        assert_eq!(base.wrap_s, WrapMode::Repeat);
        assert_eq!(base.wrap_t, WrapMode::UseMetadata);
        assert_eq!(base.color_space, TextureColorSpace::Srgb);
        assert_eq!(base.output, "outputs:rgb");

        let normal = surface.texture(TextureChannel::Normal).unwrap();
        assert!(normal.is_tangent_space_normal());
        assert_eq!(normal.uv_set, None);

        assert_eq!(
            surface.textured_channels(),
            [TextureChannel::BaseColor, TextureChannel::Normal]
        );
        // `ior` 有值不归通道；`roughness` 等没写 → 用默认值。
        assert!(surface
            .bindings
            .iter()
            .any(|binding| binding.input == "ior" && binding.channel.is_none()));
        assert!(surface.defaulted_inputs().contains(&"roughness"));
    }

    #[test]
    fn transform2d_upstream_is_recorded_and_still_finds_the_uv_set() {
        let stage = build(true);
        let material = stage.prim_at("/W/Looks/Mat").unwrap();
        let surface = preview_surface(&material).unwrap();
        let base = surface.texture(TextureChannel::BaseColor).unwrap();
        assert_eq!(base.uv_transform, Some(parse("/W/Looks/Mat/UVT").unwrap()));
        assert_eq!(base.uv_set.as_deref(), Some("st"));
    }

    #[test]
    fn non_preview_surface_shaders_are_reported_without_channels() {
        let stage = sample();
        let ps = stage.prim_at("/W/Looks/Mat/PS").unwrap();
        ps.attr("info:id")
            .set(&Value::Token("GLSLFX".to_string()))
            .unwrap();
        let material = stage.prim_at("/W/Looks/Mat").unwrap();
        let surface = preview_surface(&material).unwrap();
        assert_eq!(surface.shader_id, "GLSLFX");
        assert!(surface.bindings.is_empty());
        assert!(surface.textured_channels().is_empty());
    }

    #[test]
    fn non_uv_texture_sources_are_reported_as_unsupported() {
        let stage = sample();
        let ps = stage.prim_at("/W/Looks/Mat/PS").unwrap();
        ps.attr("inputs:emissiveColor")
            .connect_to(&parse("/W/Looks/Mat/PS.outputs:surface").unwrap())
            .unwrap();
        let material = stage.prim_at("/W/Looks/Mat").unwrap();
        assert!(matches!(
            preview_surface(&material),
            Err(UsdError::Unsupported(_))
        ));
    }
}
