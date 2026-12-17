// USD 符合性待核：未过契约 §21 三闸
//! Blender 口径的 USDA 体检：只根据文本判断「这份交换文件交给 Blender 的 USD 导入器会不会
//! 直接失败 / 丢材质」，不改文件、不造场景，也不依赖 OpenUSD 运行时。
//!
//! 检查项来自一次真实的加载失败（`03_geom23_demo/usd/demo_usd.usda`）：
//! `rel material:binding` 元数据里的 `strength = 0` 被 OpenUSD 的 usda 解析器判为语法错误，
//! 整层直接拒绝；此外 `token outputs:surface` / `float3 outputs:rgb` 未声明时
//! `UsdShade.Material.ComputeSurfaceSource()` 与贴图连接都取不到来源，Blender 里就是灰模。
//!
//! 规范落点：`03_geom23 USD 规范.md` §8（材质节点树）/ §9（绑定）/ §27.9（Blender ↔ USD 对照）。

use std::collections::HashSet;

use crate::{AdapterReport, DccKind, Finding};
use geom23_usd::usd;

/// 一次扫描里记住的 prim 帧（用于拼 SdfPath、认 Shader 类型）。
#[derive(Default)]
struct Frame {
    name: String,
    type_name: String,
    shader_id: Option<String>,
    implementation_source: bool,
}

impl Frame {
    fn new(type_name: &str, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            type_name: type_name.to_owned(),
            shader_id: None,
            implementation_source: false,
        }
    }
}

fn current_path(stack: &[Frame]) -> String {
    let mut out = String::from("/");
    for (i, f) in stack.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(&f.name);
    }
    out
}

/// 取 `def Xform "World"` / `over Xform "Looks"` / `class ...` 里的类型与名字。
fn prim_decl(line: &str) -> Option<(String, String)> {
    let t = line.trim_start();
    let rest = t
        .strip_prefix("def ")
        .or_else(|| t.strip_prefix("over "))
        .or_else(|| t.strip_prefix("class "))?;
    let a = rest.find('"')?;
    let b = rest[a + 1..].find('"')? + a + 1;
    let name = &rest[a + 1..b];
    let type_name = rest[..a].trim().split_whitespace().next().unwrap_or("");
    Some((type_name.to_owned(), name.to_owned()))
}

/// 取 `<...>` 里的连接目标。
fn path_target(line: &str) -> Option<&str> {
    let a = line.find('<')?;
    let b = line[a + 1..].find('>')? + a + 1;
    Some(line[a + 1..b].trim())
}

/// 取属性声明行里的 `outputs:xxx`（`token outputs:surface` / `float3 outputs:rgb`）。
fn output_name(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let a = t.find("outputs:")?;
    let rest = &t[a..];
    Some(rest.split_whitespace().next().unwrap_or(rest))
}

fn is_preview_surface(frame: &Frame) -> bool {
    frame.shader_id.as_deref() == Some("UsdPreviewSurface")
}

/// 体检一份 USDA 文本，返回带行号的结论表。
pub fn validate_usda(text: &str) -> AdapterReport {
    let mut findings: Vec<Finding> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut declared: HashSet<String> = HashSet::new();
    let mut connects: Vec<(usize, String)> = Vec::new();
    let mut preview_seen = false;

    if !text.starts_with("#usda 1.0") {
        findings.push(Finding::fatal("usda.header", 1, "不是 #usda 1.0 文本层"));
    }
    if !text.contains("defaultPrim") {
        findings.push(Finding::warning(
            "usd.stage.defaultPrim",
            1,
            "缺 defaultPrim，Blender 导入后可能没有默认选中根",
        ));
    }
    if !text.contains("upAxis = \"Z\"") {
        findings.push(Finding::warning(
            "usd.stage.upAxis",
            1,
            "本仓恒 Z-up；upAxis 不是 Z 时与 §27.9 的 Blender 对照口径不符",
        ));
    }
    if !text.contains("metersPerUnit = 1") {
        findings.push(Finding::warning(
            "usd.stage.metersPerUnit",
            1,
            "本仓 1 unit = 1 m；metersPerUnit 不是 1 时与 §27.9 不符",
        ));
    }

    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let t = raw.trim();

        if let Some((ty, name)) = prim_decl(t) {
            stack.push(Frame::new(&ty, &name));
        }

        // 元数据 / prim 类型信息：只在当前 prim 帧上记，不跨帧。
        if t.starts_with("uniform token info:id =") {
            if let Some(id) = t.split('"').nth(1) {
                if let Some(f) = stack.last_mut() {
                    f.shader_id = Some(id.to_owned());
                }
                if id == "UsdPreviewSurface" {
                    preview_seen = true;
                }
            }
        }
        if t.starts_with("uniform token info:implementationSource =") {
            if let Some(f) = stack.last_mut() {
                f.implementation_source = true;
            }
        }
        if let Some(out) = output_name(t) {
            if !t.contains(".connect") {
                declared.insert(format!("{}.{}", current_path(&stack), out));
            }
        }
        if t.contains(".connect") {
            if let Some(target) = path_target(t) {
                if target.contains(".outputs:") {
                    connects.push((line, target.to_owned()));
                }
            }
        }

        // 逐行口径检查。
        if t.starts_with("rel ") && t.contains('(') && t.contains(", ") {
            findings.push(Finding::fatal(
                "usda.syntax.meta.separator",
                line,
                "关系元数据用逗号分隔：OpenUSD/Blender 的 usda 解析器只接受空白或换行，会整层拒绝",
            ));
        }
        if t.contains("inputs:geom23:") {
            findings.push(Finding::fatal(
                "usd.input.nonstandard",
                line,
                "自造 `inputs:geom23:*` 输入不是 UsdPreviewSurface 标准输入，应改 customData（§8）",
            ));
        }
        if t.contains("bool inputs:useSpecularWorkflow") {
            findings.push(Finding::fatal(
                "usd.input.type.useSpecularWorkflow",
                line,
                "UsdPreviewSurface 的 useSpecularWorkflow 是 int，写 bool 与 Sdr 定义不符",
            ));
        }
        if t.starts_with("renderCamera =") || t.starts_with("renderResolution =") {
            findings.push(Finding::fatal(
                "usd.stage.renderSettings.misplaced",
                line,
                "出图设置写在层元数据里：USD 层没有这两个字段，OpenUSD 会静默丢弃，出图设置等于没导出",
            ));
        }
        if t.contains("inputs:occlusionStrength =") {
            findings.push(Finding::warning(
                "usd.input.occlusionStrength",
                line,
                "occlusionStrength 无标准输入，按 §8 写进 Shader 的 customData",
            ));
        }
        let uv_tex = stack.last().map(|f| f.shader_id.as_deref() == Some("UsdUVTexture")).unwrap_or(false);
        if uv_tex && (t.contains("float inputs:scale =") || t.contains("float inputs:bias =")) {
            findings.push(Finding::warning(
                "usd.input.type.uvtexture",
                line,
                "UsdUVTexture 的 scale/bias 是 float4，标量写法 Blender 侧不会按四通道解读",
            ));
        }
        if t.starts_with("asset inputs:file = @") {
            if let Some(p) = t.split('@').nth(1) {
                if p.starts_with('/') || p.contains(":\\") || p.starts_with("\\\\") {
                    findings.push(Finding::warning(
                        "usd.asset.path.absolute",
                        line,
                        "贴图资产是绝对路径，Blender 换机后取不到图；应写相对 @path@",
                    ));
                }
            }
        }

        // 花括号净变化：同一行里的 `{ ... }` 字典净值为 0，不影响 prim 栈。
        let net = raw.chars().fold(0i32, |n, c| match c {
            '{' => n + 1,
            '}' => n - 1,
            _ => n,
        });
        for _ in 0..(-net).max(0) {
            let path = current_path(&stack);
            if let Some(frame) = stack.pop() {
                if frame.type_name == "Shader" && is_preview_surface(&frame) {
                    if !declared.contains(&format!("{path}.outputs:surface")) {
                        findings.push(Finding::fatal(
                            "usd.shader.output.surface",
                            line,
                            "UsdPreviewSurface 未声明 token outputs:surface，Material 的 outputs:surface.connect 取不到来源",
                        ));
                    }
                    if !frame.implementation_source {
                        findings.push(Finding::warning(
                            "usd.shader.implementationSource",
                            line,
                            "缺 uniform token info:implementationSource = \"id\"（§8 M3）",
                        ));
                    }
                }
            }
        }
    }

    for (line, target) in &connects {
        if target.starts_with('/') && !declared.contains(target) {
            findings.push(Finding::fatal(
                "usd.shader.output.missing",
                *line,
                format!("连接目标 `{target}` 的 output 没有声明，Blender 侧会丢这条贴图/材质连接"),
            ));
        }
    }
    // 出图设置必须落在 `/World/Render` 这个 `RenderSettings` prim 上（§12 / §13）。
    if !text.contains(&format!("def {} \"RenderSettings\"", usd::TYPE_RENDER_SETTINGS)) {
        findings.push(Finding::warning(
            "usd.renderSettings.missing",
            1,
            "没有 `RenderSettings` prim：出图设置（相机关系 / 分辨率）无处落地",
        ));
    }
    if !preview_seen {
        findings.push(Finding::warning(
            "usd.material.previewSurface",
            1,
            "文档里没有 UsdPreviewSurface，Blender 的 USD 导入器不会产出 Principled BSDF",
        ));
    }

    AdapterReport { kind: DccKind::Blender, findings }
}
