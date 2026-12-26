// 代码风格鸿蒙化
// USD 未涉及：Sdr-lite 定义（`*.sdr`）是着色器声明的输入表，不读写 USD 场景。
//! Sdr-lite 着色器定义读取：解析 `*.sdr` 文本 → [`ShaderDef`]（缺省值取 USD `UsdPreviewSurface` 默认），
//! 按文件名排序去重加载，并按 id / 产物路径 / 文件名查找定义。
//!
//! 只认 `[inputs]` 段里的 `UsdPreviewSurface` 全量 14 条输入：13 条贴图通道
//! （`base_color_map / emissive_map / metallic_map / roughness_map / metal_rough_map / occlusion_map /
//! normal_map / clearcoat_map / clearcoat_roughness_map / opacity_map / opacity_threshold_map /
//! specular_color_map / ior_map / displacement_map`，`asset "路径"`）与数值输入
//! （颜色 `color3f`：`base_color / emissive / specular_color`；标量 `float`：`opacity / metallic /
//! roughness / occlusion / clearcoat / clearcoat_roughness / opacity_threshold / ior /
//! use_specular_workflow`；向量 `vector3f`：`displacement`；`normal` 常量法线 `vector3f`）；
//! 别的键原样忽略，不当错误。`id` / `sourceAsset` 是顶层键（引号字符串）。

use std::path::{Path, PathBuf};

use geom23_contracts::base::Color4;
use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::fs::FileSystem;

/// 一份着色器定义折出来的材质参数（缺省值取 USD `UsdPreviewSurface` 默认）。
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderDef {
    /// 实现 id（`id = "geom23Glow"`）。
    pub id: String,
    /// 产物路径（`sourceAsset = "..."`，用来按文件路径对上号）。
    pub source_asset: String,
    /// 基色（线性、非预乘）。
    pub base_color: Color4,
    /// 自发光色（线性；黑 = 不自发光）。
    pub emissive: Color4,
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 金属度 0..=1。
    pub metallic: f32,
    /// 粗糙度 0..=1。
    pub roughness: f32,
    /// 基色贴图（`base_color_map = asset "路径"`；`None` = 纯数值基色）。
    pub base_color_map: Option<String>,
    /// 自发光贴图（`emissive_map`，sRGB 颜色图，已线性化）。
    pub emissive_map: Option<String>,
    /// 金属度贴图（`metallic_map`，取 R 通道）。
    pub metallic_map: Option<String>,
    /// 粗糙度贴图（`roughness_map`，取 R 通道）。
    pub roughness_map: Option<String>,
    /// 金属粗糙度打包图（`metal_rough_map`：r = metallic、g = roughness）。
    pub metal_rough_map: Option<String>,
    /// 环境遮蔽贴图（`occlusion_map`，取 R 通道）。
    pub occlusion_map: Option<String>,
    /// 法线贴图（`normal_map`，RGB 编码切线空间法线）。
    pub normal_map: Option<String>,
    /// 清漆打包图（`clearcoat_map`：r = clearcoat、g = clearcoatRoughness）。
    pub clearcoat_map: Option<String>,
    /// 清漆粗糙度贴图（`clearcoat_roughness_map`，取 R 通道）。
    pub clearcoat_roughness_map: Option<String>,
    /// 不透明度打包图（`opacity_map`：r = opacity、g = opacityThreshold）。
    pub opacity_map: Option<String>,
    /// 不透明度阈值贴图（`opacity_threshold_map`，取 R 通道）。
    pub opacity_threshold_map: Option<String>,
    /// 环境遮蔽标量（`occlusion`，默认 1.0）。
    pub occlusion: f32,
    /// 清漆强度标量（`clearcoat`，默认 0.0）。
    pub clearcoat: f32,
    /// 清漆粗糙度标量（`clearcoat_roughness` / `clearcoatRoughness`，默认 0.01）。
    pub clearcoat_roughness: f32,
    /// 不透明度阈值标量（`opacity_threshold` / `opacityThreshold`，默认 0.0）。
    pub opacity_threshold: f32,
    /// 镜面反射色（`specular_color` / `specularColor`，`use_specular_workflow` 为真时当 F0）。
    pub specular_color: Color4,
    /// 是否走旧式「镜面色 + 光泽度」工作流（`use_specular_workflow`，默认 false）。
    pub use_specular_workflow: bool,
    /// 折射率（`ior`，默认 1.5；必须 >= 1）。
    pub ior: f32,
    /// 常量置换（`displacement`，`vector3f (x, y, z)`，默认 (0, 0, 0)）。
    pub displacement: [f32; 3],
    /// 常量法线（`normal`，切线空间 `vector3f (x, y, z)`，默认 (0, 0, 1) 不扰动）。
    pub normal: [f32; 3],
    /// 镜面反射色贴图（`specular_color_map`，sRGB 颜色图）。
    pub specular_color_map: Option<String>,
    /// 折射率贴图（`ior_map`，取 R 通道）。
    pub ior_map: Option<String>,
    /// 置换贴图（`displacement_map`，RGB 编码向量）。
    pub displacement_map: Option<String>,
}

impl Default for ShaderDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            source_asset: String::new(),
            base_color: Color4 {
                r: 0.18,
                g: 0.18,
                b: 0.18,
                a: 1.0,
            },
            emissive: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 1.0,
            metallic: 0.0,
            roughness: 0.5,
            base_color_map: None,
            emissive_map: None,
            metallic_map: None,
            roughness_map: None,
            metal_rough_map: None,
            occlusion_map: None,
            normal_map: None,
            clearcoat_map: None,
            clearcoat_roughness_map: None,
            opacity_map: None,
            opacity_threshold_map: None,
            occlusion: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.01,
            opacity_threshold: 0.0,
            specular_color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            use_specular_workflow: false,
            ior: 1.5,
            displacement: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            specular_color_map: None,
            ior_map: None,
            displacement_map: None,
        }
    }
}

/// 解析一份 Sdr-lite 文本。
pub fn parse(text: &str) -> Result<ShaderDef> {
    let mut def = ShaderDef::default();
    let mut in_inputs = false;
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_inputs = line == "[inputs]";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(parse_error(format!(
                "第 {} 行不是「键 = 值」：{line}",
                number + 1
            )));
        };
        let key = key.trim();
        let value = value.trim();
        if !in_inputs {
            match key {
                "id" => def.id = quoted(value, number)?,
                "sourceAsset" => def.source_asset = quoted(value, number)?,
                _ => {}
            }
            continue;
        }
        let bad = |what: &str| {
            parse_error(format!(
                "第 {} 行 {key} 要 {what}，读到：{value}",
                number + 1
            ))
        };
        match key {
            "base_color" => {
                def.base_color = color3f(value).ok_or_else(|| bad("color3f (r, g, b)"))?
            }
            "emissive" => def.emissive = color3f(value).ok_or_else(|| bad("color3f (r, g, b)"))?,
            "opacity" => {
                def.opacity = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0)
            }
            "metallic" => {
                def.metallic = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0)
            }
            "roughness" => {
                def.roughness = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0)
            }
            "base_color_map"
            | "emissive_map"
            | "metallic_map"
            | "roughness_map"
            | "metal_rough_map"
            | "occlusion_map"
            | "normal_map"
            | "clearcoat_map"
            | "clearcoat_roughness_map"
            | "opacity_map"
            | "opacity_threshold_map"
            | "specular_color_map"
            | "ior_map"
            | "displacement_map" => {
                let path = asset_value(value).ok_or_else(|| bad("asset \"路径\""))?;
                if path.is_empty() {
                    return Err(bad("非空 asset 路径"));
                }
                let slot = match key {
                    "base_color_map" => &mut def.base_color_map,
                    "emissive_map" => &mut def.emissive_map,
                    "metallic_map" => &mut def.metallic_map,
                    "roughness_map" => &mut def.roughness_map,
                    "metal_rough_map" => &mut def.metal_rough_map,
                    "occlusion_map" => &mut def.occlusion_map,
                    "normal_map" => &mut def.normal_map,
                    "clearcoat_map" => &mut def.clearcoat_map,
                    "clearcoat_roughness_map" => &mut def.clearcoat_roughness_map,
                    "opacity_map" => &mut def.opacity_map,
                    "opacity_threshold_map" => &mut def.opacity_threshold_map,
                    "specular_color_map" => &mut def.specular_color_map,
                    "ior_map" => &mut def.ior_map,
                    _ => &mut def.displacement_map,
                };
                *slot = Some(path);
            }
            "occlusion" => {
                def.occlusion = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0);
            }
            "clearcoat" => {
                def.clearcoat = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0);
            }
            "clearcoat_roughness" | "clearcoatRoughness" => {
                def.clearcoat_roughness = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0);
            }
            "opacity_threshold" | "opacityThreshold" => {
                def.opacity_threshold = float_value(value)
                    .ok_or_else(|| bad("float x（0..=1）"))?
                    .clamp(0.0, 1.0);
            }
            "specular_color" | "specularColor" => {
                def.specular_color = color3f(value).ok_or_else(|| bad("color3f (r, g, b)"))?
            }
            "use_specular_workflow" | "useSpecularWorkflow" => {
                def.use_specular_workflow =
                    bool_value(value).ok_or_else(|| bad("bool / float 0..=1"))?;
            }
            "ior" => {
                let ior = float_value(value).ok_or_else(|| bad("float x（>= 1）"))?;
                if !ior.is_finite() || ior < 1.0 {
                    return Err(bad("float x（>= 1）"));
                }
                def.ior = ior;
            }
            "displacement" => {
                def.displacement = vec3f(value).ok_or_else(|| bad("vector3f (x, y, z)"))?
            }
            "normal" => def.normal = vec3f(value).ok_or_else(|| bad("vector3f (x, y, z)"))?,
            _ => {}
        }
    }
    if def.id.is_empty() {
        return Err(parse_error("缺少顶层 id".to_string()));
    }
    Ok(def)
}

/// 读一批 `*.sdr` 文件（经契约 [`FileSystem::read`]）：按路径排序，同名 id 先到先得
/// （解析错误带上文件名）。
pub fn load_files(fs: &dyn FileSystem, files: &[PathBuf]) -> Result<Vec<ShaderDef>> {
    let mut sorted: Vec<PathBuf> = files.to_vec();
    sorted.sort();
    let mut defs: Vec<ShaderDef> = Vec::new();
    for path in sorted {
        let bytes = fs.read(&path.to_string_lossy()).map_err(|error| {
            ContractError::Io(format!("读着色器定义 {} 失败：{error}", path.display()))
        })?;
        let text = String::from_utf8(bytes).map_err(|error| {
            ContractError::Io(format!("着色器定义 {} 非 UTF-8：{error}", path.display()))
        })?;
        let def = parse(&text)
            .map_err(|error| ContractError::Io(format!("{}：{error}", file_label(&path))))?;
        if !defs.iter().any(|known| known.id == def.id) {
            defs.push(def);
        }
    }
    Ok(defs)
}

/// 在定义表里找一份：先按 id 精确对，再按 `sourceAsset` 全串 / 后缀对，再按产物文件名对，
/// 最后按「文件名去扩展名 = id」对。
#[must_use]
pub fn find_def<'a>(defs: &'a [ShaderDef], target: &str) -> Option<&'a ShaderDef> {
    let file_name = target.rsplit(['/', '\\']).next().unwrap_or(target);
    let stem = file_name.split('.').next().unwrap_or(file_name);
    defs.iter()
        .find(|def| def.id == target)
        .or_else(|| {
            defs.iter().find(|def| {
                def.source_asset == target
                    || (!target.is_empty() && def.source_asset.ends_with(target))
            })
        })
        .or_else(|| {
            defs.iter().find(|def| {
                def.source_asset.rsplit(['/', '\\']).next() == Some(file_name)
                    && !file_name.is_empty()
            })
        })
        .or_else(|| defs.iter().find(|def| def.id == stem))
}

fn parse_error(detail: String) -> ContractError {
    ContractError::Io(format!("着色器定义{detail}"))
}

fn quoted(value: &str, number: usize) -> Result<String> {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
        .ok_or_else(|| parse_error(format!("第 {} 行要引号字符串，读到：{value}", number + 1)))
}

fn color3f(value: &str) -> Option<Color4> {
    let rest = value.strip_prefix("color3f")?.trim();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    let items: Vec<f32> = inner
        .split(',')
        .map(|item| item.trim().parse::<f32>())
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    match items.as_slice() {
        [r, g, b] => Some(Color4 {
            r: *r,
            g: *g,
            b: *b,
            a: 1.0,
        }),
        _ => None,
    }
}

/// `vector3f (x, y, z)`（`float3` / `point3f` / `color3f` 别名同收）。
fn vec3f(value: &str) -> Option<[f32; 3]> {
    let rest = ["vector3f", "float3", "point3f", "color3f"]
        .iter()
        .find_map(|prefix| value.strip_prefix(prefix))?
        .trim();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    let items: Vec<f32> = inner
        .split(',')
        .map(|item| item.trim().parse::<f32>())
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    match items.as_slice() {
        [x, y, z] => Some([*x, *y, *z]),
        _ => None,
    }
}

/// 布尔值：`true` / `false` / `float 0|1`（`useSpecularWorkflow` 在 USD 是 0/1 开关）。
fn bool_value(value: &str) -> Option<bool> {
    let text = value.trim();
    if text.eq_ignore_ascii_case("true") {
        return Some(true);
    }
    if text.eq_ignore_ascii_case("false") {
        return Some(false);
    }
    let number = float_value(text)?;
    (number == 0.0 || number == 1.0).then_some(number != 0.0)
}

fn float_value(value: &str) -> Option<f32> {
    let rest = value.strip_prefix("float").unwrap_or(value);
    rest.trim().parse::<f32>().ok()
}

/// `asset "路径"`（`asset` 关键字可省，纯引号字符串也收）。
fn asset_value(value: &str) -> Option<String> {
    let rest = value.strip_prefix("asset").unwrap_or(value).trim();
    rest.strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .map(str::to_string)
}

fn file_label(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# 注释
id = "geom23Glow"
sourceAsset = "05_example/06_shader/shader/geom23Glow.frag"
subIdentifier = "frag"

[inputs]
base_color = color3f (0.04, 0.35, 0.45)
emissive = color3f (0, 0.45, 0.58)
opacity = float 0.5
metallic = float 0
roughness = float 0.25
base_color_map = asset "05_example/01_animation/07_assets/logotexture.png"
opacityThreshold = float 0.0
"#;

    fn color(r: f32, g: f32, b: f32) -> Color4 {
        Color4 { r, g, b, a: 1.0 }
    }

    #[test]
    fn parses_inputs_and_top_level_keys() {
        let def = parse(SAMPLE).expect("样例可解析");
        assert_eq!(def.id, "geom23Glow");
        assert_eq!(
            def.source_asset,
            "05_example/06_shader/shader/geom23Glow.frag"
        );
        assert_eq!(def.base_color, color(0.04, 0.35, 0.45));
        assert_eq!(def.emissive, color(0.0, 0.45, 0.58));
        assert!((def.opacity - 0.5).abs() < 1e-6);
        assert!((def.metallic - 0.0).abs() < 1e-6);
        assert!((def.roughness - 0.25).abs() < 1e-6);
        assert_eq!(
            def.base_color_map.as_deref(),
            Some("05_example/01_animation/07_assets/logotexture.png")
        );
    }

    #[test]
    fn malformed_base_color_map_is_reported() {
        assert!(parse("id = \"x\"\n[inputs]\nbase_color_map = asset 123\n").is_err());
        assert!(parse("id = \"x\"\n[inputs]\nbase_color_map = asset \"\"\n").is_err());
    }

    #[test]
    fn missing_defaults_fall_back_to_preview_surface_defaults() {
        let def = parse("id = \"onlyId\"\n[inputs]\n").expect("只有 id 也行");
        assert_eq!(def.base_color, color(0.18, 0.18, 0.18));
        assert_eq!(def.emissive, color(0.0, 0.0, 0.0));
        assert!((def.opacity - 1.0).abs() < 1e-6);
        assert!((def.roughness - 0.5).abs() < 1e-6);
    }

    #[test]
    fn malformed_lines_are_reported_not_ignored() {
        assert!(parse("[inputs]\nbase_color = color3f (1, 2)\n").is_err());
        assert!(parse("id = \"x\"\n[inputs]\nopacity = float abc\n").is_err());
        assert!(parse("sourceAsset = \"a.frag\"\n").is_err(), "缺 id 要报错");
        assert!(parse("this is not a pair\n").is_err());
    }

    #[test]
    fn parses_all_material_texture_channels_and_scalars() {
        let def = parse(
            r#"
id = "allMaps"
[inputs]
normal_map = asset "n.png"
metal_rough_map = asset "mr.png"
occlusion_map = asset "ao.png"
emissive_map = asset "e.png"
clearcoat_map = asset "cc.png"
opacity_map = asset "op.png"
occlusion = float 0.8
clearcoat = float 0.3
clearcoatRoughness = float 0.05
opacityThreshold = float 0.25
"#,
        )
        .expect("全通道可解析");
        assert_eq!(def.normal_map.as_deref(), Some("n.png"));
        assert_eq!(def.metal_rough_map.as_deref(), Some("mr.png"));
        assert_eq!(def.occlusion_map.as_deref(), Some("ao.png"));
        assert_eq!(def.emissive_map.as_deref(), Some("e.png"));
        assert_eq!(def.clearcoat_map.as_deref(), Some("cc.png"));
        assert_eq!(def.opacity_map.as_deref(), Some("op.png"));
        assert!((def.occlusion - 0.8).abs() < 1e-6);
        assert!((def.clearcoat - 0.3).abs() < 1e-6);
        assert!((def.clearcoat_roughness - 0.05).abs() < 1e-6);
        assert!((def.opacity_threshold - 0.25).abs() < 1e-6);
    }

    #[test]
    fn parses_specular_ior_displacement_and_normal_channels() {
        let def = parse(
            r#"
id = "specularAll"
[inputs]
specular_color = color3f (0.2, 0.4, 0.6)
use_specular_workflow = float 1
ior = float 1.33
displacement = vector3f (0.1, 0.2, 0.3)
normal = vector3f (0.1, 0.2, 0.97)
specular_color_map = asset "spec.png"
ior_map = asset "ior.png"
displacement_map = asset "disp.png"
useSpecularWorkflow = true
"#,
        )
        .expect("全 14 输入可解析");
        assert_eq!(def.specular_color, color(0.2, 0.4, 0.6));
        assert!(def.use_specular_workflow, "true 与 float 1 都收");
        assert!((def.ior - 1.33).abs() < 1e-6);
        assert_eq!(def.displacement, [0.1, 0.2, 0.3]);
        assert!((def.normal[2] - 0.97).abs() < 1e-6);
        assert_eq!(def.specular_color_map.as_deref(), Some("spec.png"));
        assert_eq!(def.ior_map.as_deref(), Some("ior.png"));
        assert_eq!(def.displacement_map.as_deref(), Some("disp.png"));
        // 缺省值按 UsdPreviewSurface。
        let defaults = parse("id = \"d\"\n[inputs]\n").unwrap();
        assert!((defaults.ior - 1.5).abs() < 1e-6);
        assert!(!defaults.use_specular_workflow);
        assert_eq!(defaults.normal, [0.0, 0.0, 1.0]);
        assert_eq!(defaults.displacement, [0.0, 0.0, 0.0]);
        assert_eq!(defaults.specular_color, color(0.0, 0.0, 0.0));
        // ior < 1 报错。
        assert!(parse("id = \"x\"\n[inputs]\nior = float 0.5\n").is_err());
    }

    #[test]
    fn find_matches_by_id_asset_path_or_file_name() {
        let def = parse(SAMPLE).unwrap();
        let defs = [def];
        for target in [
            "geom23Glow",
            "05_example/06_shader/shader/geom23Glow.frag",
            "shader/geom23Glow.frag",
            "geom23Glow.frag",
        ] {
            assert_eq!(
                find_def(&defs, target).map(|d| d.id.as_str()),
                Some("geom23Glow"),
                "target = {target}"
            );
        }
        assert!(find_def(&defs, "geom23Custom").is_none());
        assert!(find_def(&defs, "").is_none());
    }
}
