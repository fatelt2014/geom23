//! `.usda` 文本写出（`usd.md` §3 方案 B：自己序列化，不链接 OpenUSD）。
//!
//! 只写本 crate 建模的那一层：stage 元数据 → 节点树（`def` / `over` / `class`）→
//! 属性 / 关系。顺序一律稳定（stage 元数据固定序、节点与属性按名字排序），
//! 同一份数据写两遍字节完全相同，便于比对与版本管理。
//!
//! 浮点用 Rust `{}` 的最短往返表示（不是 `%f` 截断），16 位精度不丢；
//! 不建模的元数据项（[`crate::data::StageData::extra_metadata`] 等）原样照抄。

use crate::data::{AttrData, PrimData, StageData};
use crate::error::Result;
use crate::path::SdfPath;
use crate::value::Value;

/// 缩进单位。
const INDENT: &str = "    ";

/// 把 stage 数据写成 `.usda` 文本。
pub fn write_stage(data: &StageData, version: &str) -> Result<String> {
    let version = if version.is_empty() { "1.0" } else { version };
    let mut out = String::new();
    out.push_str(&format!("#usda {version}\n"));
    write_stage_metadata(&mut out, data);

    let root = SdfPath::root();
    for child in data.children(&root) {
        if let Some(prim) = data.prim(&child) {
            write_prim(&mut out, data, prim, &child, 0);
        }
    }
    Ok(out)
}

fn write_stage_metadata(out: &mut String, data: &StageData) {
    let mut lines: Vec<String> = Vec::new();
    if !data.sub_layers.is_empty() {
        let items: Vec<String> = data
            .sub_layers
            .iter()
            .map(|sub| {
                let asset = format!("@{}@", sub.asset);
                if (sub.offset - 0.0).abs() > f64::EPSILON || (sub.scale - 1.0).abs() > f64::EPSILON {
                    format!(
                        "{asset} (offset = {}; scale = {})",
                        format_f64(sub.offset),
                        format_f64(sub.scale)
                    )
                } else {
                    asset
                }
            })
            .collect();
        lines.push(format!("subLayers = [{}]", items.join(", ")));
    }
    if let Some(default_prim) = &data.default_prim {
        lines.push(format!("defaultPrim = {}", quote(default_prim)));
    }
    lines.push(format!(
        "upAxis = {}",
        quote(match data.metadata.up_axis {
            geom23_contracts::space::UpAxis::Y => "Y",
            geom23_contracts::space::UpAxis::Z => "Z",
        })
    ));
    lines.push(format!(
        "metersPerUnit = {}",
        format_f64(data.metadata.meters_per_unit)
    ));
    if (data.metadata.kilograms_per_unit - 1.0).abs() > f64::EPSILON {
        lines.push(format!(
            "kilogramsPerUnit = {}",
            format_f64(data.metadata.kilograms_per_unit)
        ));
    }
    lines.push(format!(
        "timeCodesPerSecond = {}",
        format_f64(data.metadata.time_codes_per_second)
    ));
    lines.push(format!(
        "framesPerSecond = {}",
        format_f64(data.metadata.frames_per_second)
    ));
    if let Some(start) = data.start_time_code {
        lines.push(format!("startTimeCode = {}", format_f64(start)));
    }
    if let Some(end) = data.end_time_code {
        lines.push(format!("endTimeCode = {}", format_f64(end)));
    }
    lines.extend(data.extra_metadata.iter().cloned());

    out.push_str("(\n");
    for line in lines {
        out.push_str(INDENT);
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str(")\n");
}

fn write_prim(out: &mut String, data: &StageData, prim: &PrimData, path: &SdfPath, depth: usize) {
    let pad = INDENT.repeat(depth);
    let name = path.name().unwrap_or_default();
    let type_part = if prim.type_name.is_empty() {
        String::new()
    } else {
        format!(" {}", prim.type_name)
    };
    out.push_str(&format!(
        "{pad}{}{type_part} {}\n",
        prim.kind.keyword(),
        quote(name)
    ));
    let meta = composition_metadata(prim);
    let mut meta = if prim.extra_metadata.is_empty() { meta } else { meta.into_iter().chain(prim.extra_metadata.clone()).collect() };
    if prim.has_active && prim.active {
        meta.push("active = true".to_string());
    }
    write_metadata_block(out, &meta, depth);
    out.push_str(&format!("{pad}{{\n"));
    if !prim.active {
        out.push_str(&format!("{pad}{INDENT}active = false\n"));
    }
    for (name, attr) in &prim.attrs {
        out.push_str(&format!("{pad}{INDENT}"));
        out.push_str(&attr_line(name, attr));
        out.push('\n');
        write_metadata_block(out, &attr.extra_metadata, depth + 1);
        if !attr.time_samples.is_empty() {
            write_time_samples(out, data, name, attr, depth + 1);
        }
    }
    for (name, targets) in &prim.relations {
        out.push_str(&format!("{pad}{INDENT}rel {name}"));
        if !targets.is_empty() {
            out.push_str(" = ");
            if targets.len() == 1 {
                out.push_str(&format!("<{}>", targets[0]));
            } else {
                let list: Vec<String> = targets.iter().map(|t| format!("<{t}>")).collect();
                out.push_str(&format!("[{}]", list.join(", ")));
            }
        }
        out.push('\n');
    }
    write_variant_sets(out, prim, &prim.variant_sets, depth + 1);
    for child in data.children(path) {
        if let Some(child_data) = data.prim(&child) {
            write_prim(out, data, child_data, &child, depth + 1);
        }
    }
    out.push_str(&format!("{pad}}}\n"));
}

fn reference_text(arc: &crate::data::ReferenceArc) -> String {
    match &arc.prim_path {
        Some(path) => format!("@{}@<{}>", arc.asset, path),
        None => format!("@{}@", arc.asset),
    }
}

fn reference_value(arcs: &[crate::data::ReferenceArc]) -> String {
    if arcs.len() == 1 {
        reference_text(&arcs[0])
    } else {
        let items: Vec<String> = arcs.iter().map(reference_text).collect();
        format!("[{}]", items.join(", "))
    }
}

fn path_list_value(paths: &[SdfPath]) -> String {
    if paths.len() == 1 {
        format!("<{}>", paths[0])
    } else {
        let items: Vec<String> = paths.iter().map(|p| format!("<{p}>")).collect();
        format!("[{}]", items.join(", "))
    }
}

fn composition_metadata(prim: &PrimData) -> Vec<String> {
    let mut lines = Vec::new();
    if !prim.references.is_empty() {
        lines.push(format!("references = {}", reference_value(&prim.references)));
    }
    if !prim.payloads.is_empty() {
        lines.push(format!("payload = {}", reference_value(&prim.payloads)));
    }
    if !prim.inherits.is_empty() {
        lines.push(format!("inherits = {}", path_list_value(&prim.inherits)));
    }
    if !prim.specializes.is_empty() {
        lines.push(format!("specializes = {}", path_list_value(&prim.specializes)));
    }
    if !prim.variant_sets.is_empty() {
        let names: Vec<String> = prim.variant_sets.keys().map(|k| quote(k)).collect();
        lines.push(format!("variantSets = [{}]", names.join(", ")));
    }
    if !prim.variant_selections.is_empty() {
        let items: Vec<String> = prim
            .variant_selections
            .iter()
            .map(|(set, selected)| format!("token {set} = {}", quote(selected)))
            .collect();
        lines.push(format!("variants = {{ {} }}", items.join(", ")));
    }
    lines
}

fn write_variant_sets(
    out: &mut String,
    prim: &PrimData,
    sets: &std::collections::BTreeMap<String, crate::data::VariantSetData>,
    depth: usize,
) {
    let pad = INDENT.repeat(depth);
    for (set_name, definition) in sets {
        let has_content = !definition.variants.is_empty();
        if !has_content && prim.variant_sets.contains_key(set_name) {
            continue;
        }
        out.push_str(&format!("{pad}variantSet {} = {{\n", quote(set_name)));
        for (variant_name, content) in &definition.variants {
            out.push_str(&format!("{pad}{INDENT}{} {{\n", quote(variant_name)));
            write_override_attrs(out, &content.owner, depth + 2);
            // 覆盖节点里，父路径不在覆盖表内的就是顶层。
            let owner = &SdfPath::root(); // 仅作占位；真实归属由路径父子关系判断
            let _ = owner;
            let top: Vec<&SdfPath> = content
                .overrides
                .keys()
                .filter(|path| {
                    path.parent()
                        .map(|parent| !content.overrides.contains_key(&parent))
                        .unwrap_or(true)
                })
                .collect();
            for path in top {
                write_override_prim(out, &content.overrides, path, depth + 2);
            }
            out.push_str(&format!("{pad}{INDENT}}}\n"));
        }
        out.push_str(&format!("{pad}}}\n"));
    }
}

fn write_override_attrs(out: &mut String, prim: &PrimData, depth: usize) {
    let pad = INDENT.repeat(depth);
    if !prim.active {
        out.push_str(&format!("{pad}active = false\n"));
    }
    for (name, attr) in &prim.attrs {
        out.push_str(&pad);
        out.push_str(&attr_line(name, attr));
        out.push('\n');
    }
    for (name, targets) in &prim.relations {
        out.push_str(&format!("{pad}rel {name}"));
        if !targets.is_empty() {
            let list: Vec<String> = targets.iter().map(|t| format!("<{t}>")).collect();
            out.push_str(&format!(" = [{}]", list.join(", ")));
        }
        out.push('\n');
    }
}

fn write_override_prim(
    out: &mut String,
    overrides: &std::collections::BTreeMap<SdfPath, PrimData>,
    path: &SdfPath,
    depth: usize,
) {
    let Some(prim) = overrides.get(path) else {
        return;
    };
    let pad = INDENT.repeat(depth);
    let name = path.name().unwrap_or_default();
    let type_part = if prim.type_name.is_empty() {
        String::new()
    } else {
        format!(" {}", prim.type_name)
    };
    out.push_str(&format!("{pad}{}{type_part} {}\n", prim.kind.keyword(), quote(name)));
    let meta = composition_metadata(prim);
    if !meta.is_empty() {
        write_metadata_block(out, &meta, depth);
    }
    out.push_str(&format!("{pad}{{\n"));
    write_override_attrs(out, prim, depth + 1);
    for child_path in overrides.keys() {
        if child_path.parent().as_ref() == Some(path) {
            write_override_prim(out, overrides, child_path, depth + 1);
        }
    }
    out.push_str(&format!("{pad}}}\n"));
}

fn write_metadata_block(out: &mut String, lines: &[String], depth: usize) {
    if lines.is_empty() {
        return;
    }
    let pad = INDENT.repeat(depth);
    out.push_str(&format!("{pad}(\n"));
    for line in lines {
        out.push_str(&format!("{pad}{INDENT}{line}\n"));
    }
    out.push_str(&format!("{pad})\n"));
}

/// 一行属性声明（不含缩进与元数据块）。
fn attr_line(name: &str, attr: &AttrData) -> String {
    let mut line = String::new();
    if attr.custom {
        line.push_str("custom ");
    }
    if attr.uniform {
        line.push_str("uniform ");
    }
    // USD 规范要求属性行带类型名；「只连了 connect、作者没声明类型」的属性（如着色器输出
    // `outputs:surface`）写出时必须兜底成 `token`，否则读回端（含本 crate 解析器）按无类型行报错。
    let type_name = if attr.type_name.is_empty() && !attr.connections.is_empty() {
        "token"
    } else {
        attr.type_name.as_str()
    };
    line.push_str(type_name);
    if !type_name.is_empty() {
        line.push(' ');
    }
    line.push_str(name);
    if let Some(value) = &attr.value {
        line.push_str(" = ");
        line.push_str(&format_value(value));
    }
    if !attr.connections.is_empty() {
        let list: Vec<String> = attr.connections.iter().map(|c| format!("<{c}>")).collect();
        line.push_str(&format!(" (connect = [{}])", list.join(", ")));
    }
    line
}

/// 写出一个属性的时间采样块：`类型 属性名.timeSamples = { timecode: 值, … }`。
///
/// 数据里时间统一存秒，写出时按 `timeCodesPerSecond` 从秒换算回 timecode（`usd.md` §2.5：
/// `秒 = timecode / timeCodesPerSecond` 只在边界换算一次）。
fn write_time_samples(
    out: &mut String,
    data: &StageData,
    name: &str,
    attr: &AttrData,
    depth: usize,
) {
    let pad = INDENT.repeat(depth);
    let tcps = data.metadata.time_codes_per_second;
    let type_name = if attr.type_name.is_empty() {
        "double"
    } else {
        attr.type_name.as_str()
    };
    out.push_str(&format!("{pad}{type_name} {name}.timeSamples = {{\n"));
    for (seconds, value) in &attr.time_samples {
        let time_code = if tcps != 0.0 { seconds * tcps } else { *seconds };
        out.push_str(&format!(
            "{pad}{INDENT}{}: {},\n",
            format_f64(time_code),
            format_value(value)
        ));
    }
    out.push_str(&format!("{pad}}}\n"));
}

/// 一个 USD 值的 `.usda` 文本形态。
#[must_use]
pub fn format_value(value: &Value) -> String {
    match value {
        Value::Bool(flag) => (if *flag { "true" } else { "false" }).to_string(),
        Value::Int(number) => number.to_string(),
        Value::Int64(number) => number.to_string(),
        Value::UInt(number) => number.to_string(),
        Value::UInt64(number) => number.to_string(),
        Value::Float(number) => format_f32(*number),
        Value::Double(number) => format_f64(*number),
        Value::TimeCode(seconds) => format_f64(*seconds),
        Value::Vec2(items) => tuple(items.iter().map(|v| format_f64(*v))),
        Value::Vec3(items) => tuple(items.iter().map(|v| format_f64(*v))),
        Value::Vec4(items) => tuple(items.iter().map(|v| format_f64(*v))),
        Value::Color3(items) => tuple(items.iter().map(|v| format_f64(*v))),
        Value::Color4(color) => tuple(
            [color.r, color.g, color.b, color.a]
                .into_iter()
                .map(format_f32),
        ),
        Value::Quat(quat) => tuple([quat.w, quat.x, quat.y, quat.z].into_iter().map(format_f64)),
        // `matrix4d` 的文本是 16 个数、按行主序排（`(m00, m01, m02, m03, m10, …)`）。
        Value::Matrix4d(rows) => tuple(rows.iter().flatten().copied().map(format_f64)),
        Value::String(text) => quote(text),
        Value::Token(text) => quote(text),
        Value::Asset(text) => format!("@{text}@"),
        Value::Path(path) => format!("<{path}>"),
        Value::IntArray(items) => array(items.iter().map(i32::to_string)),
        Value::FloatArray(items) => array(items.iter().map(|v| format_f32(*v))),
        Value::Vec2Array(items) => array(
            items
                .iter()
                .map(|item| tuple(item.iter().map(|v| format_f64(*v)))),
        ),
        Value::Vec3Array(items) => array(
            items
                .iter()
                .map(|item| tuple(item.iter().map(|v| format_f64(*v)))),
        ),
        Value::StringArray(items) => array(items.iter().map(|item| quote(item))),
        Value::TokenArray(items) => array(items.iter().map(|item| quote(item))),
    }
}

fn tuple(items: impl Iterator<Item = String>) -> String {
    format!("({})", items.collect::<Vec<_>>().join(", "))
}

fn array(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(", "))
}

/// 最短往返的浮点文本，且一定带小数点或指数（USD 认浮点字面量）。
#[must_use]
pub fn format_f64(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let text = format!("{value}");
    if text.contains('.') || text.contains('e') || text.contains('E') {
        text
    } else {
        format!("{text}.0")
    }
}

/// 同 [`format_f64`]，但按 `f32` 的最短往返表示。
#[must_use]
pub fn format_f32(value: f32) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let text = format!("{value}");
    if text.contains('.') || text.contains('e') || text.contains('E') {
        text
    } else {
        format!("{text}.0")
    }
}

/// 加引号并转义（USD 字符串字面量）。
#[must_use]
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{AttrData, PrimData};
    use crate::metadata::StageMetadata;
    use crate::path::parse;

    fn sample() -> StageData {
        let mut data = StageData::new();
        data.metadata = StageMetadata {
            meters_per_unit: 1.0,
            ..StageMetadata::default()
        };
        data.default_prim = Some("World".to_string());
        data.start_time_code = Some(0.0);
        data.end_time_code = Some(24.0);
        data.extra_metadata.push("customLayerData = {}".to_string());
        data.define(&parse("/World/Geom").unwrap(), "Xform");
        data.define(&parse("/World/Geom/Cube").unwrap(), "Mesh");
        let cube = parse("/World/Geom/Cube").unwrap();
        data.set_attr(&cube, "points", &Value::Vec3Array(vec![[0.0, 0.0, 0.0]]))
            .unwrap();
        data.set_attr(&cube, "size", &Value::Double(2.0)).unwrap();
        let mut token = AttrData::declared("token");
        token.value = Some(Value::Token("none".into()));
        token.uniform = true;
        data.prims
            .get_mut(&cube)
            .unwrap()
            .attrs
            .insert("subdivisionScheme".to_string(), token);
        data.relation_mut(&cube, "material:binding")
            .unwrap()
            .push(parse("/World/Looks/Mat").unwrap());
        data.prims.get_mut(&cube).unwrap().active = true;
        data
    }

    #[test]
    fn header_metadata_and_prims_are_written_in_stable_order() {
        let text = write_stage(&sample(), "1.0").unwrap();
        assert!(text.starts_with("#usda 1.0\n(\n"), "{text}");
        assert!(text.contains("    defaultPrim = \"World\"\n"), "{text}");
        assert!(text.contains("    metersPerUnit = 1.0\n"), "{text}");
        assert!(text.contains("    endTimeCode = 24.0\n"), "{text}");
        assert!(text.contains("    customLayerData = {}\n"), "{text}");
        assert!(text.contains("def Mesh \"Cube\"\n"), "{text}");
        assert!(
            text.contains("        uniform token subdivisionScheme = \"none\"\n"),
            "{text}"
        );
        assert!(
            text.contains("        float3[] points = [(0.0, 0.0, 0.0)]\n"),
            "{text}"
        );
        assert!(
            text.contains("        rel material:binding = </World/Looks/Mat>\n"),
            "{text}"
        );
        // 同样数据写两遍必须逐字相同
        assert_eq!(text, write_stage(&sample(), "1.0").unwrap());
    }

    #[test]
    fn values_use_shortest_roundtrip_floats() {
        assert_eq!(format_f64(0.1), "0.1");
        assert_eq!(format_f64(2.0), "2.0");
        assert_eq!(format_f64(-0.0), "-0.0");
        assert_eq!(format_f64(f64::NAN), "nan");
        assert_eq!(format_f64(f64::NEG_INFINITY), "-inf");
        assert_eq!(format_f32(0.1), "0.1");
        assert_eq!(format_f32(3.0), "3.0");
        assert_eq!(format_value(&Value::Bool(true)), "true");
        assert_eq!(format_value(&Value::Int(-3)), "-3");
        assert_eq!(format_value(&Value::Asset("a/b.png".into())), "@a/b.png@");
        assert_eq!(
            format_value(&Value::TokenArray(vec!["a".into(), "b".into()])),
            "[\"a\", \"b\"]"
        );
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(quote("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn inactive_and_over_prims_are_written() {
        let mut data = StageData::new();
        data.define(&parse("/World").unwrap(), "Xform");
        let world = parse("/World").unwrap();
        let mut over = PrimData::new(crate::data::PrimKind::Over, "");
        over.active = false;
        over.extra_metadata.push("kind = \"component\"".to_string());
        data.prims.insert(world, over.clone());
        let text = write_stage(&data, "1.0").unwrap();
        assert!(text.contains("over \"World\"\n"), "{text}");
        assert!(text.contains("(\n    kind = \"component\"\n)\n"), "{text}");
        assert!(text.contains("    active = false\n"), "{text}");
    }

    #[test]
    fn connect_only_attr_without_declared_type_falls_back_to_token() {
        let mut data = StageData::new();
        data.define(&parse("/World/Mat/PS").unwrap(), "Shader");
        let ps = parse("/World/Mat/PS").unwrap();
        // 模拟「只 connect、没 declare 类型」的输出属性：type_name 留空。
        let mut out_attr = AttrData::default();
        out_attr.connections.push(parse("/World/Mat/UV.outputs:rgb").unwrap());
        data.prims.get_mut(&ps).unwrap().attrs.insert("outputs:surface".to_string(), out_attr);
        let text = write_stage(&data, "1.0").unwrap();
        assert!(
            text.contains("        token outputs:surface (connect = [</World/Mat/UV.outputs:rgb>])\n"),
            "{text}"
        );
    }
}
