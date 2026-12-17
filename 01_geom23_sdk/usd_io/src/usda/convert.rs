// USD 符合性待核：未过契约 §21 三闸
//! 语法树 → `Stage`：按 USD 原生属性名还原三棵树、几何、材质、灯、相机、实例、集合与保留清单。

use super::ast::{Layer, Prim, Prop, Val};
use crate::usda::sanitize_segment;
use crate::IoError;
use geom23_usd::bag::{ApiSchema, Bag, TypeName, UnknownAttr, UnknownValue};
use geom23_usd::*;
use geom23_core::math::{Vec2, Vec3};
use std::sync::Arc;

const TYPE_GEOM_SUBSET: &str = "GeomSubset";
const TYPE_POINT_INSTANCER: &str = "PointInstancer";
const ID_MATH: &str = "Geom23Math";

struct PendingBinding {
    node: usize,
    target: String,
    purpose: Purpose,
    strength: f32,
}

struct PendingSubset {
    mesh: usize,
    subset: usize,
    target: String,
}

struct PendingInstancer {
    inst: usize,
    proto_paths: Vec<String>,
}

struct Builder<'a> {
    stage: Stage,
    diags: &'a mut Diagnostics,
    _limits: &'a Limits,
    render_camera: Option<String>,
    render_resolution: Option<(u32, u32)>,
    material_paths: Vec<(ScenePath, MaterialId)>,
    node_paths: Vec<(ScenePath, NodeId)>,
    pending_bindings: Vec<PendingBinding>,
    pending_subsets: Vec<PendingSubset>,
    pending_instancers: Vec<PendingInstancer>,
}

fn val_num(v: &Val) -> Option<f64> {
    match v {
        Val::Num(n, _) => Some(*n),
        _ => None,
    }
}

fn val_f32(v: &Val) -> Option<f32> {
    val_num(v).map(|n| n as f32)
}

fn val_bool(v: &Val) -> Option<bool> {
    match v {
        Val::Bool(b) => Some(*b),
        Val::Num(n, _) => Some(*n != 0.0),
        _ => None,
    }
}

fn val_str(v: &Val) -> Option<&str> {
    match v {
        Val::Str(s) | Val::Token(s) => Some(s.as_str()),
        _ => None,
    }
}

fn val_tuple(v: &Val) -> Option<&[Val]> {
    match v {
        Val::Tuple(items) => Some(items.as_slice()),
        _ => None,
    }
}

fn val_array(v: &Val) -> Option<&[Val]> {
    match v {
        Val::Array(items) => Some(items.as_slice()),
        _ => None,
    }
}

fn val_vec2(v: &Val) -> Option<Vec2> {
    let t = val_tuple(v)?;
    if t.len() != 2 {
        return None;
    }
    Some(Vec2::new(val_f32(&t[0])?, val_f32(&t[1])?))
}

fn val_vec3(v: &Val) -> Option<Vec3> {
    let t = val_tuple(v)?;
    if t.len() != 3 {
        return None;
    }
    Some(Vec3::new(
        val_f32(&t[0])?,
        val_f32(&t[1])?,
        val_f32(&t[2])?,
    ))
}

fn val_color(v: &Val) -> Option<ColorLinear> {
    let v3 = val_vec3(v)?;
    Some(ColorLinear([v3.x, v3.y, v3.z]))
}

fn parse_interp(prop: &Prop) -> Interp {
    for (k, v) in &prop.meta {
        if k == "interpolation" {
            if val_str(v) == Some("held") {
                return Interp::Held;
            }
        }
    }
    Interp::Linear
}

fn number_tuple4(v: &Val) -> Option<[f32; 4]> {
    let t = val_tuple(v)?;
    if t.len() != 4 {
        return None;
    }
    Some([
        val_f32(&t[0])?,
        val_f32(&t[1])?,
        val_f32(&t[2])?,
        val_f32(&t[3])?,
    ])
}

fn prop_animated_f32(prop: &Prop) -> Option<Animated<f32>> {
    if let Some(samples) = &prop.samples {
        let mut times = Vec::with_capacity(samples.len());
        let mut values = Vec::with_capacity(samples.len());
        for (t, v) in samples {
            times.push(*t);
            values.push(val_f32(v)?);
        }
        return Some(Animated::Samples {
            times,
            values,
            interp: parse_interp(prop),
        });
    }
    prop.value.as_ref().and_then(val_f32).map(Animated::Const)
}

fn prop_animated_vec3(prop: &Prop) -> Option<Animated<Vec3>> {
    if let Some(samples) = &prop.samples {
        let mut times = Vec::with_capacity(samples.len());
        let mut values = Vec::with_capacity(samples.len());
        for (t, v) in samples {
            times.push(*t);
            values.push(val_vec3(v)?);
        }
        return Some(Animated::Samples {
            times,
            values,
            interp: parse_interp(prop),
        });
    }
    prop.value.as_ref().and_then(val_vec3).map(Animated::Const)
}

fn prop_animated_quat(prop: &Prop) -> Option<Animated<[f32; 4]>> {
    if let Some(samples) = &prop.samples {
        let mut times = Vec::with_capacity(samples.len());
        let mut values = Vec::with_capacity(samples.len());
        for (t, v) in samples {
            times.push(*t);
            values.push(number_tuple4(v)?);
        }
        return Some(Animated::Samples {
            times,
            values,
            interp: parse_interp(prop),
        });
    }
    prop.value.as_ref().and_then(number_tuple4).map(Animated::Const)
}

fn prop_animated_color(prop: &Prop) -> Option<Animated<ColorLinear>> {
    if let Some(samples) = &prop.samples {
        let mut times = Vec::with_capacity(samples.len());
        let mut values = Vec::with_capacity(samples.len());
        for (t, v) in samples {
            times.push(*t);
            values.push(val_color(v)?);
        }
        return Some(Animated::Samples {
            times,
            values,
            interp: parse_interp(prop),
        });
    }
    prop.value.as_ref().and_then(val_color).map(Animated::Const)
}

fn prop_animated_tokens(prop: &Prop) -> Option<Animated<Token>> {
    let conv = |v: &Val| val_str(v).map(Token::intern);
    if let Some(samples) = &prop.samples {
        let mut times = Vec::with_capacity(samples.len());
        let mut values = Vec::with_capacity(samples.len());
        for (t, v) in samples {
            times.push(*t);
            values.push(conv(v)?);
        }
        return Some(Animated::Samples {
            times,
            values,
            interp: parse_interp(prop),
        });
    }
    prop.value.as_ref().and_then(conv).map(Animated::Const)
}

fn singles<'a>(props: &'a [Prop], name: &str) -> Option<&'a Prop> {
    props.iter().find(|p| p.name == name && p.samples.is_none())
}

fn any<'a>(props: &'a [Prop], name: &str) -> Option<&'a Prop> {
    props.iter().find(|p| p.name == name)
}

fn rel_targets(prop: &Prop) -> Vec<String> {
    match prop.value.as_ref() {
        Some(Val::Path(s)) => vec![s.clone()],
        Some(Val::Array(items)) => items
            .iter()
            .filter_map(|v| match v {
                Val::Path(s) => Some(s.clone()),
                Val::Str(s) | Val::Token(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        Some(Val::Str(s)) | Some(Val::Token(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn meta_val<'a>(meta: &'a [(String, Val)], key: &str) -> Option<&'a Val> {
    meta.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn meta_has(meta: &[(String, Val)], key: &str) -> bool {
    meta.iter().any(|(k, _)| k == key)
}

fn parse_purpose(s: &str) -> Option<Purpose> {
    match s {
        "default" => Some(Purpose::Default),
        "render" => Some(Purpose::Render),
        "proxy" => Some(Purpose::Proxy),
        "guide" => Some(Purpose::Guide),
        _ => None,
    }
}

fn parse_visibility(s: &str) -> Option<Visibility> {
    match s {
        "inherited" => Some(Visibility::Inherited),
        "invisible" => Some(Visibility::Invisible),
        _ => None,
    }
}

/// `type_name` 推断 `UnknownValue` 形状。
fn ast_to_unknown(val: &Val, ty: &str, diags: &mut Diagnostics, path: &str) -> UnknownValue {
    if let Some(elem_ty) = ty.strip_suffix("[]") {
        if let Val::Array(items) = val {
            return UnknownValue::Array(
                items
                    .iter()
                    .map(|v| ast_to_unknown(v, elem_ty, diags, path))
                    .collect(),
            );
        }
    }
    match ty {
        "bool" => UnknownValue::Bool(val_bool(val).unwrap_or(false)),
        "int" => UnknownValue::Int(
            val_num(val)
                .map(|n| n as i32)
                .unwrap_or_default(),
        ),
        "int64" => UnknownValue::Int64(
            val_num(val)
                .map(|n| n as i64)
                .unwrap_or_default(),
        ),
        "float" | "half" => match val {
            Val::Num(n, _) => UnknownValue::Float(*n as f32),
            _ => UnknownValue::Float(0.0),
        },
        "double" => match val {
            Val::Num(n, _) => UnknownValue::Double(*n),
            _ => UnknownValue::Double(0.0),
        },
        "string" => UnknownValue::String(Arc::from(val_str(val).unwrap_or(""))),
        "token" => UnknownValue::Token(Token::intern(val_str(val).unwrap_or(""))),
        "asset" => {
            let raw = match val {
                Val::Asset(s) | Val::Str(s) | Val::Token(s) => s.clone(),
                _ => String::new(),
            };
            match AssetPath::new(&raw) {
                Some(a) => UnknownValue::Asset(a),
                None => {
                    diags.recoverable(
                        "usd.err.security.path",
                        path,
                        format!("asset path `{raw}` is not relative; kept verbatim"),
                    );
                    UnknownValue::Asset(AssetPath::verbatim(raw))
                }
            }
        }
        "path" => match val {
            Val::Path(s) => match ScenePath::parse(s) {
                Ok(p) => UnknownValue::Path(p),
                Err(_) => UnknownValue::String(Arc::from(s.as_str())),
            },
            Val::Str(s) => UnknownValue::String(Arc::from(s.as_str())),
            _ => UnknownValue::String(Arc::from("")),
        },
        "float2" | "texCoord2f" | "point2f" | "vector2f" | "normal2f" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_f32).unwrap_or(0.0);
            UnknownValue::Vec2f([get(0), get(1)])
        }
        "float3" | "point3f" | "vector3f" | "normal3f" | "color3f" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_f32).unwrap_or(0.0);
            UnknownValue::Vec3f([get(0), get(1), get(2)])
        }
        "float4" | "point4f" | "vector4f" | "color4f" | "color4h" | "half4" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_f32).unwrap_or(0.0);
            UnknownValue::Vec4f([get(0), get(1), get(2), get(3)])
        }
        "double2" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
            UnknownValue::Vec2d([get(0), get(1)])
        }
        "double3" | "point3d" | "vector3d" | "normal3d" | "color3d" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
            UnknownValue::Vec3d([get(0), get(1), get(2)])
        }
        "double4" | "point4d" | "vector4d" | "color4d" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
            UnknownValue::Vec4d([get(0), get(1), get(2), get(3)])
        }
        "quatf" | "quath" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_f32).unwrap_or(0.0);
            UnknownValue::Quatf([get(0), get(1), get(2), get(3)])
        }
        "quatd" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let get = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
            UnknownValue::Quatd([get(0), get(1), get(2), get(3)])
        }
        "matrix2d" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let mut out = [0.0; 4];
            for (i, o) in out.iter_mut().enumerate() {
                *o = t.get(i).and_then(val_num).unwrap_or(0.0);
            }
            UnknownValue::Mat2d(out)
        }
        "matrix3d" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let mut out = [0.0; 9];
            for (i, o) in out.iter_mut().enumerate() {
                *o = t.get(i).and_then(val_num).unwrap_or(0.0);
            }
            UnknownValue::Mat3d(out)
        }
        "matrix4d" => {
            let t = val_tuple(val).unwrap_or(&[]);
            let mut out = [0.0; 16];
            for (i, o) in out.iter_mut().enumerate() {
                *o = t.get(i).and_then(val_num).unwrap_or(0.0);
            }
            UnknownValue::Mat4d(out)
        }
        "dictionary" => match val {
            Val::Dict(entries) => UnknownValue::Dict(
                entries
                    .iter()
                    .map(|(k, v)| (Token::intern(k), ast_to_unknown(v, "auto", diags, path)))
                    .collect(),
            ),
            _ => UnknownValue::Dict(Vec::new()),
        },
        "auto" | "" => match val {
            Val::Bool(b) => UnknownValue::Bool(*b),
            Val::Num(n, is_int) => {
                if *is_int {
                    UnknownValue::Int64(*n as i64)
                } else {
                    UnknownValue::Double(*n)
                }
            }
            Val::Str(s) => UnknownValue::String(Arc::from(s.as_str())),
            Val::Token(s) => UnknownValue::Token(Token::intern(s)),
            Val::Asset(s) => match AssetPath::new(s) {
                Some(a) => UnknownValue::Asset(a),
                None => {
                    diags.recoverable(
                        "usd.err.security.path",
                        path,
                        format!("asset path `{s}` is not relative; kept verbatim"),
                    );
                    UnknownValue::Asset(AssetPath::verbatim(s.clone()))
                }
            },
            Val::Path(s) => match ScenePath::parse(s) {
                Ok(p) => UnknownValue::Path(p),
                Err(_) => UnknownValue::String(Arc::from(s.as_str())),
            },
            Val::Tuple(t) => match t.len() {
                2 => {
                    let g = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
                    UnknownValue::Vec2d([g(0), g(1)])
                }
                3 => {
                    let g = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
                    UnknownValue::Vec3d([g(0), g(1), g(2)])
                }
                4 => {
                    let g = |i: usize| t.get(i).and_then(val_num).unwrap_or(0.0);
                    UnknownValue::Vec4d([g(0), g(1), g(2), g(3)])
                }
                _ => UnknownValue::Array(
                    t.iter()
                        .map(|v| ast_to_unknown(v, "auto", diags, path))
                        .collect(),
                ),
            },
            Val::Array(a) => UnknownValue::Array(
                a.iter()
                    .map(|v| ast_to_unknown(v, "auto", diags, path))
                    .collect(),
            ),
            Val::Dict(d) => UnknownValue::Dict(
                d.iter()
                    .map(|(k, v)| (Token::intern(k), ast_to_unknown(v, "auto", diags, path)))
                    .collect(),
            ),
        },
        _ => match val {
            Val::Bool(b) => UnknownValue::Bool(*b),
            Val::Num(n, is_int) => {
                if *is_int {
                    UnknownValue::Int(*n as i32)
                } else {
                    UnknownValue::Float(*n as f32)
                }
            }
            Val::Str(s) => UnknownValue::String(Arc::from(s.as_str())),
            Val::Token(s) => UnknownValue::Token(Token::intern(s)),
            Val::Asset(s) => UnknownValue::Asset(AssetPath::verbatim(s.clone())),
            Val::Path(s) => match ScenePath::parse(s) {
                Ok(p) => UnknownValue::Path(p),
                Err(_) => UnknownValue::String(Arc::from(s.as_str())),
            },
            Val::Tuple(t) => UnknownValue::Array(
                t.iter()
                    .map(|v| ast_to_unknown(v, "double", diags, path))
                    .collect(),
            ),
            Val::Array(a) => UnknownValue::Array(
                a.iter()
                    .map(|v| ast_to_unknown(v, "double", diags, path))
                    .collect(),
            ),
            Val::Dict(d) => UnknownValue::Dict(
                d.iter()
                    .map(|(k, v)| (Token::intern(k), ast_to_unknown(v, "auto", diags, path)))
                    .collect(),
            ),
        },
    }
}

impl<'a> Builder<'a> {
    fn new(limits: &'a Limits, diags: &'a mut Diagnostics) -> Self {
        Self {
            stage: Stage::new(),
            diags,
            _limits: limits,
            render_camera: None,
            render_resolution: None,
            material_paths: Vec::new(),
            node_paths: Vec::new(),
            pending_bindings: Vec::new(),
            pending_subsets: Vec::new(),
            pending_instancers: Vec::new(),
        }
    }

    fn node_id(&self, path: &ScenePath) -> Option<NodeId> {
        self.node_paths
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, id)| *id)
    }

    fn material_lookup(&self, path: &str) -> Option<MaterialId> {
        self.material_paths
            .iter()
            .find(|(p, _)| p.as_str() == path)
            .map(|(_, id)| *id)
    }

    fn build_layer_meta(&mut self, layer: &Layer) -> Result<(), IoError> {
        let meta = &layer.meta;
        let mut m = StageMeta::default();
        if let Some(v) = meta_val(meta, usd::UP_AXIS) {
            match val_str(v) {
                Some("Z") => m.up = UpAxis::Z,
                Some("Y") => m.up = UpAxis::Y,
                other => {
                    return Err(IoError::new(
                        "usd.err.meta.up_axis",
                        format!("unsupported upAxis {other:?}"),
                    ));
                }
            }
        }
        if let Some(v) = meta_val(meta, usd::METERS_PER_UNIT) {
            m.meters_per_unit = val_f32(v).unwrap_or(1.0);
        }
        if let Some(v) = meta_val(meta, usd::TIME_CODES_PER_SECOND) {
            m.time_codes_per_second = val_num(v).unwrap_or(24.0);
        }
        if let Some(v) = meta_val(meta, usd::FRAMES_PER_SECOND) {
            m.frames_per_second = val_num(v).unwrap_or(m.time_codes_per_second);
        } else {
            m.frames_per_second = m.time_codes_per_second;
        }
        if let Some(v) = meta_val(meta, usd::START_TIME_CODE) {
            m.start_time_code = val_num(v).unwrap_or(0.0);
        }
        if let Some(v) = meta_val(meta, usd::END_TIME_CODE) {
            m.end_time_code = val_num(v).unwrap_or(0.0);
        }
        if let Some(v) = meta_val(meta, usd::DEFAULT_PRIM) {
            if let Some(s) = val_str(v) {
                let path = if s.starts_with('/') {
                    format!("/{}", sanitize_segment(s.trim_start_matches('/')))
                } else {
                    format!("/{}", sanitize_segment(s))
                };
                if let Ok(p) = ScenePath::parse(&path) {
                    m.default_prim = p;
                }
            }
        }
        if let Some(v) = meta_val(meta, "renderCamera") {
            let raw = match v {
                Val::Path(s) | Val::Str(s) | Val::Token(s) => Some(s.clone()),
                _ => None,
            };
            if let Some(raw) = raw {
                // 允许写成 </World/Camera> 或 /World/Camera；统一带前导 /。
                let p = if raw.starts_with('/') { raw } else { format!("/{raw}") };
                self.render_camera = Some(p);
            }
        }
        if let Some(Val::Tuple(t)) = meta_val(meta, "renderResolution") {
            if t.len() == 2 {
                if let (Some(w), Some(h)) = (val_num(&t[0]), val_num(&t[1])) {
                    if w > 0.0 && h > 0.0 {
                        self.render_resolution = Some((w as u32, h as u32));
                    }
                }
            }
        }
        self.stage.meta = m;
        Ok(())
    }

    fn parse_xform(&self, props: &[Prop]) -> Xform {
        let mut found: Vec<(XformOpKind, XformOp)> = Vec::new();
        for p in props {
            if let Some(tok) = p.name.strip_prefix("xformOp:") {
                let Some(kind) = XformOpKind::from_usd_token(&format!("xformOp:{tok}")) else {
                    continue;
                };
                let op = match kind {
                    XformOpKind::Translate => prop_animated_vec3(p).map(XformOp::Translate),
                    XformOpKind::RotateXYZ => prop_animated_vec3(p).map(XformOp::RotateXYZ),
                    XformOpKind::RotateX => prop_animated_f32(p).map(XformOp::RotateX),
                    XformOpKind::RotateY => prop_animated_f32(p).map(XformOp::RotateY),
                    XformOpKind::RotateZ => prop_animated_f32(p).map(XformOp::RotateZ),
                    XformOpKind::Orient => prop_animated_quat(p).map(XformOp::Orient),
                    XformOpKind::Scale => prop_animated_vec3(p).map(XformOp::Scale),
                };
                if let Some(op) = op {
                    found.push((kind, op));
                }
            }
        }
        let mut ops = Vec::new();
        let mut reset = false;
        if let Some(order) = any(props, usd::XFORM_OP_ORDER) {
            let items: &[Val] = match order.value.as_ref() {
                Some(Val::Array(v)) => v.as_slice(),
                _ => &[],
            };
            for it in items {
                let Some(tok) = val_str(it) else { continue };
                if tok == usd::RESET_XFORM_STACK {
                    reset = true;
                    continue;
                }
                if let Some(kind) = XformOpKind::from_usd_token(tok) {
                    if let Some((_, op)) = found.iter().find(|(k, _)| *k == kind) {
                        ops.push(op.clone());
                    }
                }
            }
        } else {
            for (_, op) in &found {
                ops.push(op.clone());
            }
        }
        Xform {
            ops,
            reset_xform_stack: reset,
        }
    }

    fn parse_visibility(&mut self, props: &[Prop], path: &str) -> Animated<Visibility> {
        let Some(p) = any(props, usd::VISIBILITY) else {
            return Animated::Const(Visibility::Inherited);
        };
        let conv = |v: &Val| -> Option<Visibility> {
            val_str(v).and_then(parse_visibility)
        };
        if let Some(samples) = &p.samples {
            let mut times = Vec::new();
            let mut values = Vec::new();
            let mut ok = true;
            for (t, v) in samples {
                match conv(v) {
                    Some(vis) => {
                        times.push(*t);
                        values.push(vis);
                    }
                    None => ok = false,
                }
            }
            if ok && !times.is_empty() {
                return Animated::Samples {
                    times,
                    values,
                    interp: parse_interp(p),
                };
            }
        }
        if let Some(v) = p.value.as_ref() {
            if let Some(vis) = conv(v) {
                return Animated::Const(vis);
            }
            self.diags.recoverable(
                "usd.warn.visibility.token",
                path,
                "unknown visibility token; treated as inherited",
            );
        }
        Animated::Const(Visibility::Inherited)
    }

    fn parse_collections(&mut self, prim: &Prim, owner: NodeId) {
        let mut names: Vec<String> = Vec::new();
        if let Some(schemas) = meta_val(&prim.meta, "apiSchemas") {
            if let Some(items) = val_array(schemas) {
                for it in items {
                    if let Some(s) = val_str(it) {
                        if let Some(rest) = s.strip_prefix("CollectionAPI:") {
                            if !names.iter().any(|n| n == rest) {
                                names.push(rest.to_string());
                            }
                        }
                    }
                }
            }
        }
        for name in names {
            let mut c = Collection::new(&name);
            let inc = format!("collection:{name}:includes");
            let exc = format!("collection:{name}:excludes");
            let exp = format!("collection:{name}:expandIncludes");
            let root = format!("collection:{name}:includeRoot");
            if let Some(p) = any(&prim.props, &inc) {
                for raw in rel_targets(p) {
                    c.includes.push(collection_ref_from(&raw));
                }
            }
            if let Some(p) = any(&prim.props, &exc) {
                for raw in rel_targets(p) {
                    c.excludes.push(collection_ref_from(&raw));
                }
            }
            if let Some(p) = singles(&prim.props, &exp) {
                c.expand_includes = p.value.as_ref().and_then(val_bool).unwrap_or(false);
            }
            if let Some(p) = singles(&prim.props, &root) {
                c.include_root = p.value.as_ref().and_then(val_bool).unwrap_or(false);
            }
            self.stage.collections.push((owner, c));
        }
    }

    fn collect_bag(
        &mut self,
        prim: &Prim,
        path: &str,
        consumed: &[&str],
        consumed_prefixes: &[&str],
    ) {
        let mut bag = Bag::new();
        for p in &prim.props {
            let known = consumed.iter().any(|c| *c == p.name)
                || consumed_prefixes.iter().any(|pre| p.name.starts_with(pre));
            if known {
                continue;
            }
            if p.is_rel {
                // 未消费的关系：保留到 bag（以属性形式，值按 path/数组）。
                let attr_name = Token::intern(&p.name);
                let ty = TypeName::new("rel");
                let value = match p.value.as_ref() {
                    Some(Val::Path(s)) => UnknownValue::String(Arc::from(s.as_str())),
                    Some(Val::Array(items)) => UnknownValue::Array(
                        items
                            .iter()
                            .map(|v| match v {
                                Val::Path(s) => UnknownValue::String(Arc::from(s.as_str())),
                                _ => ast_to_unknown(v, "string", self.diags, path),
                            })
                            .collect(),
                    ),
                    _ => UnknownValue::String(Arc::from("")),
                };
                bag.push_attr(
                    UnknownAttr {
                        name: attr_name,
                        type_name: ty,
                        role: None,
                        interpolation: None,
                        value: Animated::Const(value),
                        metadata: Vec::new(),
                    },
                    path,
                    self._limits,
                    self.diags,
                );
                continue;
            }
            let ty = p.type_name.clone().unwrap_or_else(|| "token".to_string());
            let value = if let Some(samples) = &p.samples {
                let mut times = Vec::new();
                let mut values = Vec::new();
                for (t, v) in samples {
                    times.push(*t);
                    values.push(ast_to_unknown(v, &ty, self.diags, path));
                }
                Animated::Samples {
                    times,
                    values,
                    interp: parse_interp(p),
                }
            } else if let Some(v) = p.value.as_ref() {
                Animated::Const(ast_to_unknown(v, &ty, self.diags, path))
            } else {
                Animated::Const(UnknownValue::String(Arc::from("")))
            };
            let mut metadata = Vec::new();
            for (k, v) in &p.meta {
                if k == "interpolation" {
                    continue;
                }
                metadata.push((
                    Token::intern(k),
                    ast_to_unknown(v, "auto", self.diags, path),
                ));
            }
            let interpolation = p
                .meta
                .iter()
                .find(|(k, _)| k == "interpolation")
                .and_then(|(_, v)| val_str(v))
                .and_then(parse_interpolation);
            bag.push_attr(
                UnknownAttr {
                    name: Token::intern(&p.name),
                    type_name: TypeName::new(&ty),
                    role: None,
                    interpolation,
                    value,
                    metadata,
                },
                path,
                self._limits,
                self.diags,
            );
        }
        // 元数据：高频四项单独字段，其余（含 customData）进 other。
        for (k, v) in &prim.meta {
            match k.as_str() {
                "apiSchemas" | "kind" | "active" | "instanceable" | "displayName"
                | "documentation" | "hidden" | "assetInfo" => {
                    if k == "displayName" {
                        if let Some(s) = val_str(v) {
                            bag.meta.display_name = Some(Arc::from(s));
                        }
                    } else if k == "documentation" {
                        if let Some(s) = val_str(v) {
                            bag.meta.documentation = Some(Arc::from(s));
                        }
                    } else if k == "hidden" {
                        bag.meta.hidden = val_bool(v).unwrap_or(false);
                    } else if k == "assetInfo" {
                        if let Val::Dict(entries) = v {
                            bag.meta.asset_info = entries
                                .iter()
                                .map(|(k, v)| {
                                    (Token::intern(k), ast_to_unknown(v, "auto", self.diags, path))
                                })
                                .collect();
                        }
                    }
                }
                _ => {
                    let val = match v {
                        Val::Dict(entries) => UnknownValue::Dict(
                            entries
                                .iter()
                                .map(|(k, v)| {
                                    (Token::intern(k), ast_to_unknown(v, "auto", self.diags, path))
                                })
                                .collect(),
                        ),
                        other => ast_to_unknown(other, "auto", self.diags, path),
                    };
                    bag.push_other(k, val);
                }
            }
        }
        if let Some(schemas) = meta_val(&prim.meta, "apiSchemas") {
            if let Some(items) = val_array(schemas) {
                for it in items {
                    if let Some(s) = val_str(it) {
                        if s == usd::MATERIAL_BINDING_API || s.starts_with("CollectionAPI:") {
                            continue;
                        }
                        bag.push_schema(ApiSchema::unknown(s));
                    }
                }
            }
        }
        if !bag.is_empty() {
            self.stage.bag.push((ScenePath::parse(path).unwrap(), bag));
        }
    }

    fn parse_binding_rels(&mut self, props: &[Prop], node: usize, path: &str) {
        for p in props {
            if !p.is_rel {
                continue;
            }
            let Some(rest) = p.name.strip_prefix("material:binding") else {
                continue;
            };
            let purpose = if rest.is_empty() {
                Purpose::Default
            } else if let Some(tok) = rest.strip_prefix(':') {
                parse_purpose(tok).unwrap_or_else(|| {
                    self.diags.recoverable(
                        "usd.warn.binding.purpose",
                        path,
                        format!("unknown binding purpose `{tok}`; treated as default"),
                    );
                    Purpose::Default
                })
            } else {
                continue;
            };
            let mut strength: Option<f32> = None;
            for (k, v) in &p.meta {
                if k == "strength" {
                    strength = val_f32(v);
                } else if k == "bindMaterialAs" {
                    match val_str(v) {
                        Some("strongerThanDescendants") => {
                            strength = Some(strength.unwrap_or(1.0).max(1.0));
                        }
                        Some("weakerThanDescendants") => {
                            if strength.is_none() {
                                strength = Some(0.0);
                            }
                        }
                        Some("weakerThanDescendantsAndSiblings") => {
                            strength = Some(0.0);
                        }
                        _ => {}
                    }
                }
            }
            let strength = strength.unwrap_or(0.0);
            for target in rel_targets(p) {
                self.pending_bindings.push(PendingBinding {
                    node,
                    target,
                    purpose,
                    strength,
                });
            }
        }
    }

    fn parse_mesh(&mut self, prim: &Prim, path: &ScenePath) -> Result<MeshId, IoError> {
        let props = &prim.props;
        let counts_prop = any(props, usd::FACE_VERTEX_COUNTS)
            .ok_or_else(|| IoError::new("usd.err.topology.count", "mesh has no faceVertexCounts"))?;
        let indices_prop = any(props, usd::FACE_VERTEX_INDICES)
            .ok_or_else(|| IoError::new("usd.err.topology.count", "mesh has no faceVertexIndices"))?;
        let arr_i32 = |p: &Prop| -> Result<Vec<u32>, IoError> {
            match p.value.as_ref() {
                Some(Val::Array(items)) => items
                    .iter()
                    .map(|v| {
                        val_num(v)
                            .map(|n| n as u32)
                            .ok_or_else(|| IoError::new("usd.err.syntax.number", "expected integer array"))
                    })
                    .collect(),
                _ => Err(IoError::new("usd.err.syntax.array", "expected array")),
            }
        };
        let counts = arr_i32(counts_prop)?;
        let indices = arr_i32(indices_prop)?;
        let topology = Topology::new(counts, indices)
            .map_err(|e| IoError::new("usd.err.topology.count", e))?;

        let points_prop = any(props, usd::POINTS)
            .ok_or_else(|| IoError::new("usd.err.geom.points", "mesh has no `points`"))?;
        let points: Vec<Point3> = match points_prop.value.as_ref() {
            Some(Val::Array(items)) => items
                .iter()
                .map(|v| {
                    val_vec3(v)
                        .map(Point3)
                        .ok_or_else(|| IoError::new("usd.err.geom.points", "bad point tuple"))
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(IoError::new("usd.err.geom.points", "points must be an array")),
        };
        let mut primvars: Vec<Primvar> = Vec::new();
        primvars.push(Primvar {
            name: Token::intern("points"),
            role: Role::Point,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Point(points),
            indices: None,
        });

        // 几何 type 映射：按 type_name 前缀判 role。
        for p in props {
            if p.name == usd::POINTS || p.name == usd::FACE_VERTEX_COUNTS || p.name == usd::FACE_VERTEX_INDICES
            {
                continue;
            }
            if let Some(rest) = p.name.strip_prefix("primvars:") {
                if rest.ends_with(":indices") {
                    continue;
                }
                let ty = p.type_name.as_deref().unwrap_or("");
                let Some(role) = role_from_type(ty) else {
                    continue;
                };
                let Some(items) = p.value.as_ref().and_then(val_array) else {
                    continue;
                };
                let values = parse_primvar_values(items, role, ty)?;
                let interp = p
                    .meta
                    .iter()
                    .find(|(k, _)| k == "interpolation")
                    .and_then(|(_, v)| val_str(v))
                    .and_then(parse_interpolation)
                    .unwrap_or(Interpolation::Vertex);
                let idx_name = format!("primvars:{rest}:indices");
                let indices = any(props, &idx_name)
                    .map(|ip| arr_i32(ip).map(Some).unwrap_or(None))
                    .unwrap_or(None);
                primvars.push(Primvar {
                    name: Token::intern(rest),
                    role,
                    interpolation: interp,
                    values,
                    indices,
                });
            } else if p.name == usd::NORMALS {
                if let Some(items) = p.value.as_ref().and_then(val_array) {
                    let ty = p.type_name.as_deref().unwrap_or("normal3f[]");
                    let values = parse_primvar_values(items, Role::Normal, ty)?;
                    let interp = p
                        .meta
                        .iter()
                        .find(|(k, _)| k == "interpolation")
                        .and_then(|(_, v)| val_str(v))
                        .and_then(parse_interpolation)
                        .unwrap_or(Interpolation::Vertex);
                    primvars.push(Primvar {
                        name: Token::intern("normals"),
                        role: Role::Normal,
                        interpolation: interp,
                        values,
                        indices: None,
                    });
                }
            }
        }

        let mut mesh = MeshAsset::new(path.clone(), topology, primvars);
        if let Some(p) = singles(props, usd::ORIENTATION) {
            if let Some(s) = p.value.as_ref().and_then(val_str) {
                mesh.orientation = match s {
                    "leftHanded" => Orientation::LeftHanded,
                    _ => Orientation::RightHanded,
                };
            }
        }
        if let Some(p) = singles(props, usd::DOUBLE_SIDED) {
            mesh.double_sided = p.value.as_ref().and_then(val_bool).unwrap_or(false);
        }
        if let Some(p) = singles(props, usd::SUBDIVISION_SCHEME) {
            if let Some(s) = p.value.as_ref().and_then(val_str) {
                mesh.subdivision = match s {
                    "catmullClark" => Subdivision::CatmullClark,
                    "loop" => Subdivision::Loop,
                    "bilinear" => Subdivision::Bilinear,
                    _ => Subdivision::None,
                };
            }
        }
        // 子集（GeomSubset）。
        let mesh_idx = self.stage.meshes.len();
        for child in &prim.children {
            if child.type_name.as_deref() != Some(TYPE_GEOM_SUBSET) {
                continue;
            }
            let Some(idx_prop) = any(&child.props, "indices") else {
                continue;
            };
            let idx = arr_i32(idx_prop)?;
            let element = singles(&child.props, usd::GEOM_SUBSET_ELEMENT_TYPE)
                .and_then(|p| p.value.as_ref())
                .and_then(val_str)
                .unwrap_or("face");
            let family = singles(&child.props, usd::GEOM_SUBSET_FAMILY)
                .and_then(|p| p.value.as_ref())
                .and_then(val_str)
                .unwrap_or("materialBind");
            let subset_index = mesh.subsets.len();
            let subset = Subset {
                name: Token::intern(&child.name),
                family: Token::intern(family),
                element_type: if element == "point" {
                    ElementType::Point
                } else {
                    ElementType::Face
                },
                indices: idx,
                material: None,
            };
            if let Some(rel) = child
                .props
                .iter()
                .find(|p| p.is_rel && p.name == usd::MATERIAL_BINDING)
            {
                if let Some(t) = rel_targets(rel).first() {
                    self.pending_subsets.push(PendingSubset {
                        mesh: mesh_idx,
                        subset: subset_index,
                        target: t.clone(),
                    });
                }
            }
            mesh.subsets.push(subset);
        }
        mesh.validate(self.diags);
        let id = MeshId(self.stage.meshes.len() as u32);
        self.stage.meshes.push(mesh);
        Ok(id)
    }

    fn parse_material(&mut self, prim: &Prim, path: ScenePath) {
        struct ShNode {
            path: String,
            id: String,
            literals: Vec<(String, Val)>,
            conns: Vec<(String, String)>,
            /// `customData.occlusionStrength`（UsdPreviewSurface 没有标准输入，规范 §8 写这里）。
            custom_occlusion_strength: Option<f32>,
        }
        let mut nodes: Vec<ShNode> = Vec::new();
        for child in &prim.children {
            if child.type_name.as_deref() != Some(usd::TYPE_SHADER) {
                continue;
            }
            let spath = format!("{path}/{}", child.name);
            let mut id = String::new();
            let mut literals = Vec::new();
            let mut conns = Vec::new();
            let custom_occlusion_strength = child
                .meta
                .iter()
                .find(|(k, _)| k == "customData")
                .and_then(|(_, v)| match v {
                    Val::Dict(entries) => entries
                        .iter()
                        .find(|(k, _)| k == "occlusionStrength")
                        .and_then(|(_, v)| val_f32(v)),
                    _ => None,
                });
            for p in &child.props {
                if p.name == usd::INFO_ID {
                    if let Some(v) = p.value.as_ref() {
                        id = val_str(v).unwrap_or("").to_string();
                    }
                    continue;
                }
                if p.name.starts_with("outputs:") {
                    continue;
                }
                let (base, is_connect) = match p.name.strip_suffix(".connect") {
                    Some(b) => (b, true),
                    None => (p.name.as_str(), false),
                };
                let key = base.strip_prefix("inputs:").unwrap_or(base).to_string();
                // 兼容 `geom23:occlusionStrength`
                let key = if key == "geom23:occlusionStrength" {
                    "occlusionStrength".to_string()
                } else {
                    key
                };
                if is_connect {
                    if let Some(Val::Path(t)) = p.value.as_ref() {
                        conns.push((key, t.clone()));
                    }
                } else {
                    let val = if let Some(samples) = &p.samples {
                        if !samples.is_empty() {
                            self.diags.recoverable(
                                "usd.warn.anim.degraded",
                                &spath,
                                format!("animated shader input `{base}` degraded to first sample"),
                            );
                        }
                        samples.first().map(|(_, v)| v.clone())
                    } else {
                        p.value.clone()
                    };
                    if let Some(v) = val {
                        literals.push((key, v));
                    }
                }
            }
            nodes.push(ShNode {
                path: spath,
                id,
                literals,
                conns,
                custom_occlusion_strength,
            });
        }
        if nodes.is_empty() {
            let id = MaterialId(self.stage.materials.len() as u32);
            self.stage.materials.push(MaterialAsset::new(path.clone(), Surface::default()));
            self.material_paths.push((path, id));
            return;
        }

        struct Resolver<'b> {
            nodes: &'b [ShNode],
            textures: Vec<TextureAsset>,
            diags: &'b mut Diagnostics,
            visiting: Vec<String>,
            depth: u32,
        }

        impl<'b> Resolver<'b> {
            fn shader_by_path(&self, p: &str) -> Option<usize> {
                self.nodes.iter().position(|n| n.path == p)
            }

            fn resolve_output(&mut self, shader_path: &str, output: &str) -> Option<Source> {
                if self.visiting.iter().any(|p| p == shader_path) {
                    self.diags.recoverable(
                        "usd.warn.graph.cycle",
                        shader_path,
                        "material graph cycle; edge falls back to constant",
                    );
                    return None;
                }
                if self.depth > 32 {
                    self.diags.recoverable(
                        "usd.warn.graph.unsupported",
                        shader_path,
                        "material graph depth exceeds 32",
                    );
                    return None;
                }
                let Some(idx) = self.shader_by_path(shader_path) else {
                    self.diags.recoverable(
                        "usd.warn.graph.unsupported",
                        shader_path,
                        "connection target shader does not exist",
                    );
                    return None;
                };
                let id = self.nodes[idx].id.clone();
                self.visiting.push(shader_path.to_string());
                self.depth += 1;
                let out = match id.as_str() {
                    usd::ID_USD_UV_TEXTURE => self.build_texture(idx, output),
                    ID_MATH => self.build_math(idx),
                    _ => {
                        self.diags.recoverable(
                            "usd.warn.shader.unknown",
                            shader_path,
                            format!("unrecognized shader id `{id}`; input falls back to constant"),
                        );
                        None
                    }
                };
                self.depth -= 1;
                self.visiting.pop();
                out
            }

            fn input_source(&mut self, node_idx: usize, key: &str) -> Source {
                let conn = self.nodes[node_idx]
                    .conns
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, t)| t.clone());
                if let Some(target) = conn {
                    if let Some((spath, out)) = split_target(&target) {
                        if let Some(src) = self.resolve_output(&spath, &out) {
                            return src;
                        }
                    }
                }
                self.nodes[node_idx]
                    .literals
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| literal_source_static(v, ""))
                    .unwrap_or(Source::Const(0.0))
            }

            fn build_math(&mut self, idx: usize) -> Option<Source> {
                let op = self.nodes[idx]
                    .literals
                    .iter()
                    .find(|(k, _)| k == "op")
                    .and_then(|(_, v)| val_str(v))
                    .unwrap_or("")
                    .to_string();
                let src = match op.as_str() {
                    "mul" => {
                        let a = self.input_source(idx, "a");
                        let b = self.input_source(idx, "b");
                        Source::Mul(Box::new(a), Box::new(b))
                    }
                    "add" => {
                        let a = self.input_source(idx, "a");
                        let b = self.input_source(idx, "b");
                        Source::Add(Box::new(a), Box::new(b))
                    }
                    "mix" => {
                        let a = self.input_source(idx, "a");
                        let b = self.input_source(idx, "b");
                        let c = self.input_source(idx, "c");
                        Source::Mix(Box::new(a), Box::new(b), Box::new(c))
                    }
                    "dot" => {
                        let a = self.input_source(idx, "a").const_color().unwrap_or(ColorLinear::WHITE);
                        let b = self.input_source(idx, "b").const_color().unwrap_or(ColorLinear::WHITE);
                        Source::Dot(
                            Normal3(Vec3::new(a.0[0], a.0[1], a.0[2])),
                            Normal3(Vec3::new(b.0[0], b.0[1], b.0[2])),
                        )
                    }
                    "normalMap" => {
                        let map = self.input_source(idx, "map");
                        let scale = self.input_source(idx, "scale").const_scalar().unwrap_or(1.0);
                        Source::NormalMap {
                            map: Box::new(map),
                            scale,
                        }
                    }
                    _ => {
                        self.diags.recoverable(
                            "usd.warn.graph.unsupported",
                            &self.nodes[idx].path,
                            format!("unknown Geom23Math op `{op}`; falls back to constant"),
                        );
                        Source::Const(0.0)
                    }
                };
                Some(src)
            }

            fn literal(&self, idx: usize, key: &str) -> Option<Val> {
                self.nodes[idx]
                    .literals
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            }

            fn build_texture(&mut self, idx: usize, output: &str) -> Option<Source> {
                let shader_path = self.nodes[idx].path.clone();
                let file = match self.literal(idx, "file") {
                    Some(Val::Asset(s)) => s,
                    Some(Val::Str(s)) | Some(Val::Token(s)) => s,
                    _ => String::new(),
                };
                let path = match AssetPath::new(&file) {
                    Some(p) => p,
                    None => {
                        self.diags.recoverable(
                            "usd.err.security.path",
                            &shader_path,
                            format!("texture asset path `{file}` rejected; not loaded as texture"),
                        );
                        return None;
                    }
                };
                let space = match self.literal(idx, "sourceColorSpace").as_ref().and_then(val_str) {
                    Some("raw") => ColorSpace::Raw,
                    Some("linear") => ColorSpace::Linear,
                    _ => ColorSpace::Srgb,
                };
                let ws = self.literal(idx, "wrapS");
                let wt = self.literal(idx, "wrapT");
                let wrap_one = |s: Option<&str>| -> WrapMode {
                    s.and_then(WrapMode::from_token).unwrap_or(WrapMode::Repeat)
                };
                let wrap = [
                    wrap_one(ws.as_ref().and_then(val_str)),
                    wrap_one(wt.as_ref().and_then(val_str)),
                ];
                let fallback = self
                    .literal(idx, "fallback")
                    .and_then(|v| match v {
                        Val::Tuple(t) if t.len() == 4 => Some([
                            val_f32(&t[0])?,
                            val_f32(&t[1])?,
                            val_f32(&t[2])?,
                            val_f32(&t[3])?,
                        ]),
                        _ => None,
                    })
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let uniform_f32 = |v: &Val| -> Option<f32> {
                    match v {
                        Val::Tuple(t) => t.first().and_then(val_f32),
                        other => val_f32(other),
                    }
                };
                let scale = self
                    .literal(idx, "scale")
                    .and_then(|v| uniform_f32(&v))
                    .unwrap_or(1.0);
                let bias = self
                    .literal(idx, "bias")
                    .and_then(|v| uniform_f32(&v))
                    .unwrap_or(0.0);
                let uv = self.resolve_uv(idx);
                let channel = match output {
                    "r" | "R" => Channel::R,
                    "g" | "G" => Channel::G,
                    "b" | "B" => Channel::B,
                    "a" | "A" => Channel::A,
                    _ => Channel::Rgb,
                };
                let asset = TextureAsset {
                    path,
                    image: ImageRef::new(0, 0, Vec::new()),
                    space,
                    wrap,
                    fallback,
                    scale,
                    bias,
                };
                let tex_id = match self.textures.iter().position(|t| *t == asset) {
                    Some(i) => TextureId(i as u32),
                    None => {
                        let i = self.textures.len();
                        self.textures.push(asset);
                        TextureId(i as u32)
                    }
                };
                Some(Source::Tex {
                    texture: tex_id,
                    uv,
                    channel,
                    space,
                })
            }

            fn resolve_uv(&mut self, tex_idx: usize) -> UvTransform {
                let mut uv = UvTransform::default();
                let conn = self.nodes[tex_idx]
                    .conns
                    .iter()
                    .find(|(k, _)| k == "st")
                    .map(|(_, t)| t.clone());
                let Some(target) = conn else { return uv };
                let Some((spath, _)) = split_target(&target) else {
                    return uv;
                };
                self.walk_uv_shader(&spath, &mut uv, 0);
                uv
            }

            fn walk_uv_shader(&mut self, shader_path: &str, uv: &mut UvTransform, depth: u32) {
                if depth > 32 {
                    return;
                }
                let Some(idx) = self.shader_by_path(shader_path) else {
                    return;
                };
                let id = self.nodes[idx].id.clone();
                if id == usd::ID_USD_PRIMVAR_READER_FLOAT2 {
                    if let Some(vn) = self.literal(idx, "varname").as_ref().and_then(val_str) {
                        uv.channel = if vn == "st1" { 1 } else { 0 };
                    }
                } else if id == usd::ID_USD_TRANSFORM_2D {
                    let rot = self.literal(idx, "rotation").and_then(|v| val_f32(&v)).unwrap_or(0.0);
                    uv.rotation_deg = rot;
                    if let Some(s) = self.literal(idx, "scale") {
                        if let Some(v2) = val_vec2(&s) {
                            uv.tiling = v2;
                        }
                    }
                    if let Some(t) = self.literal(idx, "translation") {
                        if let Some(tau) = val_vec2(&t) {
                            let rad = rot.to_radians();
                            let (sn, cs) = rad.sin_cos();
                            let rx = cs * 0.5 - sn * 0.5;
                            let ry = sn * 0.5 + cs * 0.5;
                            uv.offset = Vec2::new(
                                tau.x - uv.tiling.x * rx + 0.5,
                                tau.y - uv.tiling.y * ry + 0.5,
                            );
                        }
                    }
                    let conn = self.nodes[idx]
                        .conns
                        .iter()
                        .find(|(k, _)| k == "in")
                        .map(|(_, t)| t.clone());
                    if let Some(t) = conn {
                        if let Some((sp, _)) = split_target(&t) {
                            self.walk_uv_shader(&sp, uv, depth + 1);
                        }
                    }
                }
            }
        }

        let preview_idx = nodes
            .iter()
            .position(|n| n.id == usd::ID_USD_PREVIEW_SURFACE);
        let mut surface = Surface::default();
        let mut resolver = Resolver {
            nodes: &nodes,
            textures: Vec::new(),
            diags: self.diags,
            visiting: Vec::new(),
            depth: 0,
        };
        if let Some(pi) = preview_idx {
            let node = &nodes[pi];
            let lit_key = |key: &str| -> Option<Val> {
                node.literals.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
            };
            let conn_key = |key: &str| -> Option<String> {
                node.conns.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
            };
            let scalar = |resolver: &mut Resolver, key: &str, default: f32| -> Source {
                if let Some(t) = conn_key(key) {
                    if let Some((sp, out)) = split_target(&t) {
                        if let Some(s) = resolver.resolve_output(&sp, &out) {
                            return s;
                        }
                    }
                }
                if let Some(v) = lit_key(key) {
                    return literal_source_static(&v, "");
                }
                Source::Const(default)
            };
            let color = |resolver: &mut Resolver, key: &str, default: ColorLinear| -> Source {
                if let Some(t) = conn_key(key) {
                    if let Some((sp, out)) = split_target(&t) {
                        if let Some(s) = resolver.resolve_output(&sp, &out) {
                            return s;
                        }
                    }
                }
                if let Some(v) = lit_key(key) {
                    return literal_source_static(&v, "color3f");
                }
                Source::ConstColor(default)
            };
            surface.diffuse_color = color(&mut resolver, "diffuseColor", ColorLinear([0.18, 0.18, 0.18]));
            surface.metallic = scalar(&mut resolver, "metallic", 0.0);
            surface.roughness = scalar(&mut resolver, "roughness", 0.5);
            surface.specular_color = color(&mut resolver, "specularColor", ColorLinear([0.5, 0.5, 0.5]));
            if let Some(v) = lit_key("useSpecularWorkflow") {
                surface.use_specular_workflow = val_bool(&v).unwrap_or(false);
            }
            surface.clearcoat = scalar(&mut resolver, "clearcoat", 0.0);
            surface.clearcoat_roughness = scalar(&mut resolver, "clearcoatRoughness", 0.01);
            surface.ior = scalar(&mut resolver, "ior", 1.5);
            surface.opacity = scalar(&mut resolver, "opacity", 1.0);
            surface.opacity_threshold = scalar(&mut resolver, "opacityThreshold", 0.0);
            surface.normal = {
                let mut out = None;
                if let Some(t) = conn_key("normal") {
                    if let Some((sp, o)) = split_target(&t) {
                        out = resolver.resolve_output(&sp, &o);
                    }
                } else if let Some(v) = lit_key("normal") {
                    out = Some(literal_source_static(&v, "color3f"));
                }
                out
            };
            surface.occlusion = color(&mut resolver, "occlusion", ColorLinear([1.0, 1.0, 1.0]));
            let occ_strength_literal = lit_key("occlusionStrength");
            let occ_strength_conn = conn_key("occlusionStrength");
            surface.occlusion_strength = match (occ_strength_literal, occ_strength_conn) {
                (Some(_), _) | (_, Some(_)) => scalar(&mut resolver, "occlusionStrength", 1.0),
                _ => Source::Const(node.custom_occlusion_strength.unwrap_or(1.0)),
            };
            surface.displacement = {
                let mut out = None;
                if let Some(t) = conn_key("displacement") {
                    if let Some((sp, o)) = split_target(&t) {
                        out = resolver.resolve_output(&sp, &o);
                    }
                } else if let Some(v) = lit_key("displacement") {
                    out = Some(literal_source_static(&v, ""));
                }
                out
            };
            surface.emissive_color = color(&mut resolver, "emissiveColor", ColorLinear([0.0, 0.0, 0.0]));
            surface.emissive_strength = scalar(&mut resolver, "emissiveStrength", 1.0);
        }
        let local_textures = std::mem::take(&mut resolver.textures);
        // 本地贴图 → 全局池（内容相等合并），同时重映射 Surface 中所有 TextureId。
        let mut map: Vec<TextureId> = Vec::with_capacity(local_textures.len());
        for t in local_textures {
            let gid = match self.stage.textures.iter().position(|x| *x == t) {
                Some(i) => TextureId(i as u32),
                None => {
                    let i = self.stage.textures.len();
                    self.stage.textures.push(t);
                    TextureId(i as u32)
                }
            };
            map.push(gid);
        }
        remap_surface_textures(&mut surface, &map);
        let id = MaterialId(self.stage.materials.len() as u32);
        self.stage.materials.push(MaterialAsset::new(path.clone(), surface));
        self.material_paths.push((path, id));
    }

    fn run(&mut self, layer: Layer) -> Result<(), IoError> {
        self.build_layer_meta(&layer)?;
        // 材质单独挂起贴图池的处理：见 parse_material（走 Builder::textures_offset 方案）。
        for prim in &layer.prims {
            self.walk_prim(prim, None, None)?;
        }
        // 解析待定绑定与子集材质。
        for b in std::mem::take(&mut self.pending_bindings) {
            if let Some(m) = self.material_lookup(&b.target) {
                if let Some(node) = self.stage.nodes.get_mut(b.node) {
                    node.bindings.push(Binding {
                        material: m,
                        purpose: b.purpose,
                        strength: b.strength,
                    });
                }
            } else {
                self.diags.recoverable(
                    "usd.warn.arc.missing",
                    format!("/{}", b.target),
                    "material binding target does not exist",
                );
            }
        }
        for s in std::mem::take(&mut self.pending_subsets) {
            if let Some(m) = self.material_lookup(&s.target) {
                if let Some(mesh) = self.stage.meshes.get_mut(s.mesh) {
                    if let Some(sub) = mesh.subsets.get_mut(s.subset) {
                        sub.material = Some(m);
                    }
                }
            }
        }
        for p in std::mem::take(&mut self.pending_instancers) {
            let mut prototypes = Vec::new();
            for raw in &p.proto_paths {
                let path = match ScenePath::parse(raw) {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                if let Some(id) = self.node_id(&path) {
                    prototypes.push(id);
                } else {
                    self.diags.recoverable(
                        "usd.warn.instance.prototype_missing",
                        raw,
                        "instancer prototype path does not exist",
                    );
                }
            }
            if let Some(inst) = self.stage.instancers.get_mut(p.inst) {
                inst.prototypes = prototypes;
            }
        }
        // 渲染设置来自层元数据（避免虚构节点）：camera 按相机路径解析成池下标。
        if let Some(res) = self.render_resolution {
            self.stage.render.resolution = res;
        }
        if let Some(cam_path) = self.render_camera.take() {
            if let Some((idx, _)) = self
                .stage
                .cameras
                .iter()
                .enumerate()
                .find(|(_, c)| c.path.as_str() == cam_path)
            {
                self.stage.render.camera = Some(CameraId(idx as u32));
            } else {
                self.diags.recoverable(
                    "usd.warn.camera.missing",
                    &cam_path,
                    "renderCamera target does not exist; render settings left without camera",
                );
            }
        }
        Ok(())
    }

    /// `RenderSettings.resolution`（int2）——宽高比的唯一来源（§11.2 / §12）。
    fn parse_resolution(&self, prim: &Prim) -> Option<(u32, u32)> {
        let p = singles(&prim.props, "resolution")?;
        let v = p.value.as_ref()?;
        let t = match v {
            Val::Tuple(items) => items,
            _ => return None,
        };
        if t.len() != 2 {
            return None;
        }
        let (w, h) = (val_num(&t[0])?, val_num(&t[1])?);
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        Some((w as u32, h as u32))
    }

    /// `RenderSettings.camera`（`rel camera`）——目标路径，统一带前导 `/`。
    fn parse_render_camera(&self, prim: &Prim) -> Option<String> {
        let p = prim
            .props
            .iter()
            .find(|p| p.is_rel && p.name == "camera")?;
        let raw = rel_targets(p).into_iter().next()?;
        if raw.starts_with('/') {
            Some(raw)
        } else {
            Some(format!("/{raw}"))
        }
    }

    fn walk_prim(
        &mut self,
        prim: &Prim,
        parent_path: Option<&ScenePath>,
        parent_node: Option<u32>,
    ) -> Result<(), IoError> {
        let base = parent_path.cloned().unwrap_or_else(ScenePath::root);
        let seg = sanitize_segment(&prim.name);
        let path = base.child(&seg).ok_or_else(|| {
            IoError::new("usd.err.path.invalid", format!("invalid prim path `{}`", prim.name))
        })?;
        let path_str = path.as_str().to_string();
        let type_name = prim.type_name.clone().unwrap_or_default();

        // `over` / `class` 不创建节点（容器或类定义）。
        if prim.spec != "def" {
            for child in &prim.children {
                self.walk_prim(child, Some(&path), parent_node)?;
            }
            return Ok(());
        }

        match type_name.as_str() {
            usd::TYPE_MATERIAL => {
                self.parse_material(prim, path.clone());
                return Ok(());
            }
            TYPE_GEOM_SUBSET | usd::TYPE_SHADER => {
                // 子集/着色器由父 prim 处理；这里只防止误当节点。
                return Ok(());
            }
            TYPE_POINT_INSTANCER => {
                self.parse_instancer(prim, path.clone())?;
                return Ok(());
            }
            _ => {}
        }

        let xform = self.parse_xform(&prim.props);
        let visible = self.parse_visibility(&prim.props, &path_str);
        let mut purpose = None;
        if let Some(p) = any(&prim.props, usd::PURPOSE) {
            if let Some(s) = p.value.as_ref().and_then(val_str) {
                purpose = parse_purpose(s);
            }
        }
        let mut kind = None;
        if let Some(v) = meta_val(&prim.meta, "kind") {
            kind = parse_kind(val_str(v).unwrap_or(""));
        } else if let Some(p) = any(&prim.props, usd::KIND) {
            if let Some(s) = p.value.as_ref().and_then(val_str) {
                kind = parse_kind(s);
            }
        }
        let active = match meta_val(&prim.meta, "active") {
            Some(v) => val_bool(v).unwrap_or(true),
            None => true,
        };

        let mut node = Node::group(path.clone(), parent_node);
        node.xform = xform.clone();
        node.visible = visible;
        node.purpose = purpose;
        node.kind = kind;
        node.active = active;

        let mut consumed: Vec<&str> = vec![
            usd::VISIBILITY,
            usd::PURPOSE,
            usd::KIND,
            usd::ACTIVE,
            usd::XFORM_OP_ORDER,
        ];
        let consumed_prefixes: Vec<&str> = vec!["xformOp:"];

        match type_name.as_str() {
            usd::TYPE_MESH => {
                let mesh_id = self.parse_mesh(prim, &path)?;
                node.payload = NodeKind::Mesh(mesh_id);
                consumed.extend_from_slice(&[
                    usd::FACE_VERTEX_COUNTS,
                    usd::FACE_VERTEX_INDICES,
                    usd::POINTS,
                    usd::NORMALS,
                    usd::EXTENT,
                    usd::ORIENTATION,
                    usd::DOUBLE_SIDED,
                    usd::SUBDIVISION_SCHEME,
                ]);
            }
            usd::TYPE_RENDER_SETTINGS => {
                // 规范 §12：出图设置在 `RenderSettings` prim 上（`rel camera` + `resolution`）。
                // 这不是普通节点：只把相机关系与分辨率摘出来，节点本身仍是一个组。
                if let Some((w, h)) = self.parse_resolution(prim) {
                    self.stage.render.resolution = (w, h);
                }
                if let Some(cam_path) = self.parse_render_camera(prim) {
                    self.render_camera = Some(cam_path);
                }
                consumed.push("resolution");
                consumed.push("camera");
            }
            usd::TYPE_SPHERE => {
                let radius = singles(&prim.props, "radius")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(1.0);
                consumed.push("radius");
                node.payload = NodeKind::Sphere { radius };
            }
            usd::TYPE_CUBE => {
                let size = singles(&prim.props, "size")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(2.0);
                consumed.push("size");
                node.payload = NodeKind::Cube { half: size * 0.5 };
            }
            usd::TYPE_PLANE => {
                let width = singles(&prim.props, "width")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(2.0);
                let length = singles(&prim.props, "length")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(2.0);
                consumed.extend_from_slice(&["width", "length", "axis"]);
                node.payload = NodeKind::Plane {
                    half: Vec2::new(width * 0.5, length * 0.5),
                };
            }
            usd::TYPE_CYLINDER | usd::TYPE_CONE | usd::TYPE_CAPSULE => {
                let radius = singles(&prim.props, "radius")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(1.0);
                let height = singles(&prim.props, "height")
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(2.0);
                consumed.extend_from_slice(&["radius", "height", "axis"]);
                node.payload = match type_name.as_str() {
                    usd::TYPE_CYLINDER => NodeKind::Cylinder { radius, height },
                    usd::TYPE_CONE => NodeKind::Cone { radius, height },
                    _ => NodeKind::Capsule { radius, height },
                };
            }
            usd::TYPE_CAMERA => {
                let mut cam = CameraAsset::new(path.clone(), Xform::identity());
                cam.lens.focal_length = singles(&prim.props, usd::FOCAL_LENGTH)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(DEFAULT_FOCAL_LENGTH_FALLBACK);
                cam.lens.h_aperture = singles(&prim.props, usd::HORIZONTAL_APERTURE)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(20.955);
                cam.lens.v_aperture = singles(&prim.props, usd::VERTICAL_APERTURE)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(15.29);
                cam.lens.h_offset = singles(&prim.props, usd::HORIZONTAL_APERTURE_OFFSET)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(0.0);
                cam.lens.v_offset = singles(&prim.props, usd::VERTICAL_APERTURE_OFFSET)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_f32)
                    .unwrap_or(0.0);
                if let Some(cr) = singles(&prim.props, usd::CLIPPING_RANGE)
                    .and_then(|p| p.value.as_ref())
                    .and_then(|v| val_tuple(v))
                {
                    if cr.len() == 2 {
                        let near = val_f32(&cr[0]).unwrap_or(0.1);
                        let far = val_f32(&cr[1]).unwrap_or(1000.0);
                        cam.clipping = (near, far);
                    }
                }
                if let Some(pr) = singles(&prim.props, usd::PROJECTION)
                    .and_then(|p| p.value.as_ref())
                    .and_then(val_str)
                {
                    cam.projection = if pr == "orthographic" {
                        Projection::Orthographic
                    } else {
                        Projection::Perspective
                    };
                }
                consumed.extend_from_slice(&[
                    usd::FOCAL_LENGTH,
                    usd::HORIZONTAL_APERTURE,
                    usd::VERTICAL_APERTURE,
                    usd::HORIZONTAL_APERTURE_OFFSET,
                    usd::VERTICAL_APERTURE_OFFSET,
                    usd::CLIPPING_RANGE,
                    usd::PROJECTION,
                ]);
                let id = CameraId(self.stage.cameras.len() as u32);
                self.stage.cameras.push(cam);
                node.payload = NodeKind::Camera(id);
            }
            t if is_light_type(t) => {
                let light = parse_light(
                    &mut self.diags,
                    &mut self.stage.textures,
                    prim,
                    path.clone(),
                    xform,
                );
                consumed.extend_from_slice(&[
                    "inputs:intensity",
                    "inputs:exposure",
                    "inputs:normalize",
                    "inputs:color",
                    usd::INPUTS_DIFFUSE,
                    usd::INPUTS_SPECULAR,
                    "inputs:enableColorTemperature",
                    "inputs:colorTemperature",
                    "shaping:cone:angle",
                    "shaping:cone:softness",
                    "shaping:focus",
                    // UsdLux 新口径（inputs: 命名空间）。
                    usd::INPUTS_ANGLE,
                    usd::INPUTS_RADIUS,
                    usd::INPUTS_WIDTH,
                    usd::INPUTS_HEIGHT,
                    usd::INPUTS_TREAT_AS_POINT,
                    usd::INPUTS_TEXTURE_FILE,
                    // 旧无前缀名 / 自造 Dome 颜色：兼容读取一轮，仍须从 bag 剔除。
                    "angle",
                    "radius",
                    "width",
                    "height",
                    "length",
                    "treatAsPoint",
                    "texture:file",
                    "texture:format",
                    "geom23:domeColor",
                ]);
                let id = LightId(self.stage.lights.len() as u32);
                self.stage.lights.push(light);
                node.payload = NodeKind::Light(id);
            }
            other if other.is_empty() || other == "Xform" || other == "Scope" || other == "Group" => {
                node.payload = NodeKind::Group;
            }
            other => {
                node.payload = NodeKind::Unknown(Token::intern(other));
            }
        }

        let node_idx = self.stage.nodes.len();
        let node_id = NodeId(node_idx as u32);
        // mesh 子集材质的挂接：在 parse_mesh 内已记录 pending（下标待修）；这里统一在 run 前处理。
        self.stage.nodes.push(node);
        self.node_paths.push((path.clone(), node_id));

        // 材质绑定 rel + 集合。
        self.parse_binding_rels(&prim.props, node_idx, &path_str);
        self.parse_collections(prim, node_id);

        // 未消费属性 / 元数据 → 保留清单。
        let mut consumed_all = consumed.clone();
        if consumed_all.contains(&usd::FACE_VERTEX_INDICES) {
            // 几何 primvar 前缀由 consumed_prefixes 覆盖。
            consumed_prefixes_geom(&mut consumed_all);
        }
        let mut prefixes = consumed_prefixes.clone();
        if type_name == usd::TYPE_MESH {
            prefixes.push("primvars:");
        }
        if type_name == usd::TYPE_MATERIAL {
            prefixes.push("inputs:");
        }
        if is_light_type(&type_name) {
            // UsdLux 灯的尺寸/开关/贴图都在 inputs: 下；旧名已在 consumed 显式列出。
            prefixes.push("inputs:");
        }
        self.collect_bag(prim, &path_str, &consumed_all, &prefixes);
        // 绑定 rel / 集合 rel 属性不算未建模：从 bag 中剔除（collect_bag 不检查 rel 名）。
        if let Some(bag) = self.stage.bag.last_mut() {
            if bag.0 == path {
                bag.1.meta.attrs.retain(|a| {
                    !(a.name.name().as_ref().starts_with("material:binding")
                        || a.name.name().as_ref().starts_with("collection:"))
                });
                if bag.1.is_empty() {
                    self.stage.bag.pop();
                }
            }
        }

        if let Some(v) = meta_val(&prim.meta, "instanceable") {
            let _ = v;
        }

        for child in &prim.children {
            self.walk_prim(child, Some(&path), Some(node_idx as u32))?;
        }
        Ok(())
    }

    fn parse_instancer(&mut self, prim: &Prim, path: ScenePath) -> Result<(), IoError> {
        let arr_i32 = |p: &Prop| -> Vec<i64> {
            match p.value.as_ref() {
                Some(Val::Array(items)) => items
                    .iter()
                    .filter_map(|v| val_num(v).map(|n| n as i64))
                    .collect(),
                _ => Vec::new(),
            }
        };
        let positions = |p: &Prop| -> Animated<Vec<Point3>> {
            let conv = |v: &Val| -> Option<Vec<Point3>> {
                let items = val_array(v)?;
                items
                    .iter()
                    .map(|it| val_vec3(it).map(Point3))
                    .collect::<Option<Vec<_>>>()
            };
            if let Some(samples) = &p.samples {
                let mut times = Vec::new();
                let mut values = Vec::new();
                for (t, v) in samples {
                    if let Some(x) = conv(v) {
                        times.push(*t);
                        values.push(x);
                    }
                }
                Animated::Samples {
                    times,
                    values,
                    interp: parse_interp(p),
                }
            } else {
                p.value
                    .as_ref()
                    .and_then(conv)
                    .map(Animated::Const)
                    .unwrap_or(Animated::Const(Vec::new()))
            }
        };
        let orientations = |p: &Prop| -> Animated<Vec<[f32; 4]>> {
            let conv = |v: &Val| -> Option<Vec<[f32; 4]>> {
                let items = val_array(v)?;
                items.iter().map(number_tuple4).collect::<Option<Vec<_>>>()
            };
            if let Some(samples) = &p.samples {
                let mut times = Vec::new();
                let mut values = Vec::new();
                for (t, v) in samples {
                    if let Some(x) = conv(v) {
                        times.push(*t);
                        values.push(x);
                    }
                }
                Animated::Samples {
                    times,
                    values,
                    interp: parse_interp(p),
                }
            } else {
                p.value
                    .as_ref()
                    .and_then(conv)
                    .map(Animated::Const)
                    .unwrap_or(Animated::Const(Vec::new()))
            }
        };
        let scales = |p: &Prop| -> Animated<Vec<Vector3>> {
            let conv = |v: &Val| -> Option<Vec<Vector3>> {
                let items = val_array(v)?;
                items
                    .iter()
                    .map(|it| val_vec3(it).map(Vector3))
                    .collect::<Option<Vec<_>>>()
            };
            if let Some(samples) = &p.samples {
                let mut times = Vec::new();
                let mut values = Vec::new();
                for (t, v) in samples {
                    if let Some(x) = conv(v) {
                        times.push(*t);
                        values.push(x);
                    }
                }
                Animated::Samples {
                    times,
                    values,
                    interp: parse_interp(p),
                }
            } else {
                p.value
                    .as_ref()
                    .and_then(conv)
                    .map(Animated::Const)
                    .unwrap_or(Animated::Const(Vec::new()))
            }
        };
        let proto_indices = any(&prim.props, "protoIndices")
            .map(|p| {
                match p.value.as_ref() {
                    Some(Val::Array(items)) => items
                        .iter()
                        .filter_map(|v| val_num(v).map(|n| n as u32))
                        .collect(),
                    _ => Vec::new(),
                }
            })
            .unwrap_or_default();
        let positions_v = any(&prim.props, "positions")
            .map(positions)
            .unwrap_or(Animated::Const(Vec::new()));
        let orientations_v = any(&prim.props, "orientations")
            .map(orientations)
            .unwrap_or(Animated::Const(Vec::new()));
        let scales_v = any(&prim.props, "scales")
            .map(scales)
            .unwrap_or(Animated::Const(Vec::new()));
        let ids = any(&prim.props, "ids").map(|p| {
            match p.value.as_ref() {
                Some(Val::Array(items)) => items
                    .iter()
                    .filter_map(|v| val_num(v).map(|n| n as i64))
                    .collect::<Vec<i64>>(),
                _ => Vec::new(),
            }
        });
        let invisible_ids = any(&prim.props, "invisibleIds")
            .map(|p| {
                match p.value.as_ref() {
                    Some(Val::Array(items)) => items
                        .iter()
                        .filter_map(|v| val_num(v).map(|n| n as i64))
                        .collect(),
                    _ => Vec::new(),
                }
            })
            .unwrap_or_default();
        let proto_paths = any(&prim.props, "prototypes")
            .map(rel_targets)
            .unwrap_or_default();
        let inst = Instancer {
            path,
            prototypes: Vec::new(),
            proto_indices,
            positions: positions_v,
            orientations: orientations_v,
            scales: scales_v,
            ids,
            invisible_ids,
        };
        let inst_idx = self.stage.instancers.len();
        self.stage.instancers.push(inst);
        self.pending_instancers.push(PendingInstancer {
            inst: inst_idx,
            proto_paths,
        });
        Ok(())
    }
}

const DEFAULT_FOCAL_LENGTH_FALLBACK: f32 = 50.0;

fn prim_subsets_len(mesh: &MeshAsset) -> usize {
    mesh.subsets.len()
}

fn consumed_prefixes_geom(v: &mut Vec<&'static str>) {
    let _ = v;
}

fn split_target(target: &str) -> Option<(String, String)> {
    let dot = target.rfind('.')?;
    Some((target[..dot].to_string(), target[dot + 1..].to_string()))
}

fn literal_source_static(v: &Val, ty: &str) -> Source {
    if ty == "color3f" || matches!(v, Val::Tuple(t) if t.len() == 3) {
        if let Some(c) = val_color(v) {
            return Source::ConstColor(c);
        }
    }
    if let Some(f) = val_f32(v) {
        return Source::Const(f);
    }
    Source::Const(0.0)
}

fn parse_kind(s: &str) -> Option<Kind> {
    match s {
        "assembly" => Some(Kind::Assembly),
        "component" => Some(Kind::Component),
        "group" => Some(Kind::Group),
        _ => None,
    }
}

fn parse_interpolation(s: &str) -> Option<Interpolation> {
    match s {
        "constant" => Some(Interpolation::Constant),
        "uniform" => Some(Interpolation::Uniform),
        "vertex" => Some(Interpolation::Vertex),
        "faceVarying" => Some(Interpolation::FaceVarying),
        _ => None,
    }
}

fn role_from_type(ty: &str) -> Option<Role> {
    let base = ty.strip_suffix("[]").unwrap_or(ty);
    match base {
        "point3f" | "point3d" => Some(Role::Point),
        "normal3f" | "normal3d" => Some(Role::Normal),
        "vector3f" | "vector3d" => Some(Role::Vector),
        "texCoord2f" | "float2" => Some(Role::TexCoord),
        "color3f" | "color3d" => Some(Role::Color),
        "float" | "double" | "half" => Some(Role::Scalar),
        _ => None,
    }
}

fn parse_primvar_values(
    items: &[Val],
    role: Role,
    ty: &str,
) -> Result<PrimvarValues, IoError> {
    let base = ty.strip_suffix("[]").unwrap_or(ty);
    let bad = || IoError::new("usd.err.primvar.value", "primvar value shape mismatch");
    match role {
        Role::Point => {
            let mut v = Vec::with_capacity(items.len());
            for it in items {
                v.push(Point3(val_vec3(it).ok_or_else(bad)?));
            }
            Ok(PrimvarValues::Point(v))
        }
        Role::Normal => {
            let mut v = Vec::with_capacity(items.len());
            for it in items {
                v.push(Normal3(val_vec3(it).ok_or_else(bad)?));
            }
            Ok(PrimvarValues::Normal(v))
        }
        Role::Vector => {
            let mut v = Vec::with_capacity(items.len());
            for it in items {
                v.push(Vector3(val_vec3(it).ok_or_else(bad)?));
            }
            Ok(PrimvarValues::Vector(v))
        }
        Role::TexCoord => {
            let mut v = Vec::with_capacity(items.len());
            for it in items {
                let t = val_tuple(it).ok_or_else(bad)?;
                if t.len() != 2 {
                    return Err(bad());
                }
                v.push(TexCoord2([
                    val_f32(&t[0]).ok_or_else(bad)?,
                    val_f32(&t[1]).ok_or_else(bad)?,
                ]));
            }
            Ok(PrimvarValues::TexCoord(v))
        }
        Role::Color => {
            let mut v = Vec::with_capacity(items.len());
            for it in items {
                v.push(val_color(it).ok_or_else(bad)?);
            }
            Ok(PrimvarValues::Color(v))
        }
        Role::Scalar => {
            let v = items
                .iter()
                .map(|it| val_f32(it).ok_or_else(bad))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PrimvarValues::Scalar(v))
        }
        _ => Err(bad()),
    }
    .map_err(|e: IoError| {
        IoError::new(e.code, format!("{} ({base})", e.message))
    })
}

fn collection_ref_from(raw: &str) -> CollectionRef {
    let prim_part = raw.split('.').next().unwrap_or(raw);
    match ScenePath::parse(prim_part) {
        Ok(p) => {
            if raw.contains('.') {
                CollectionRef::Property(p)
            } else {
                CollectionRef::Prim(p)
            }
        }
        Err(_) => CollectionRef::Prim(ScenePath::root()),
    }
}

fn is_light_type(t: &str) -> bool {
    matches!(
        t,
        usd::TYPE_DISTANT_LIGHT
            | usd::TYPE_SPHERE_LIGHT
            | usd::TYPE_RECT_LIGHT
            | usd::TYPE_DISK_LIGHT
            | usd::TYPE_CYLINDER_LIGHT
            | usd::TYPE_DOME_LIGHT
    )
}

fn parse_light(
    diags: &mut Diagnostics,
    textures: &mut Vec<TextureAsset>,
    prim: &Prim,
    path: ScenePath,
    xform: Xform,
) -> LightAsset {
    let type_name = prim.type_name.as_deref().unwrap_or("");
    let kind = match type_name {
        usd::TYPE_DISTANT_LIGHT => LightKind::Distant,
        usd::TYPE_SPHERE_LIGHT => LightKind::Sphere,
        usd::TYPE_RECT_LIGHT => LightKind::Rect,
        usd::TYPE_DISK_LIGHT => LightKind::Disk,
        usd::TYPE_CYLINDER_LIGHT => LightKind::Cylinder,
        _ => LightKind::Dome,
    };
    let f32_of = |name: &str| -> Option<f32> {
        singles(&prim.props, name)
            .and_then(|p| p.value.as_ref())
            .and_then(val_f32)
    };
    let color = any(&prim.props, "inputs:color")
        .and_then(prop_animated_color)
        .unwrap_or(Animated::Const(ColorLinear::WHITE));
    let intensity = any(&prim.props, "inputs:intensity")
        .and_then(prop_animated_f32)
        .unwrap_or(Animated::Const(1.0));
    let exposure = f32_of(usd::INPUTS_EXPOSURE).unwrap_or(0.0);
    // USD `inputs:diffuse` / `inputs:specular`：两路权重都是 0..1，缺省 1.0（两路都收）。
    let diffuse = f32_of(usd::INPUTS_DIFFUSE)
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or(geom23_usd::light::DEFAULT_LIGHT_DIFFUSE);
    let specular = f32_of(usd::INPUTS_SPECULAR)
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or(geom23_usd::light::DEFAULT_LIGHT_SPECULAR);
    let normalize = singles(&prim.props, usd::INPUTS_NORMALIZE)
        .and_then(|p| p.value.as_ref())
        .and_then(val_bool)
        .unwrap_or(true);
    let shaping = if any(&prim.props, usd::SHAPING_CONE_ANGLE).is_some()
        || any(&prim.props, usd::SHAPING_CONE_SOFTNESS).is_some()
    {
        Some(Shaping {
            cone_angle_deg: f32_of(usd::SHAPING_CONE_ANGLE).unwrap_or(90.0),
            cone_softness: f32_of(usd::SHAPING_CONE_SOFTNESS).unwrap_or(0.0),
            focus: f32_of("shaping:focus"),
        })
    } else if let Some(f) = f32_of("shaping:focus") {
        Some(Shaping {
            cone_angle_deg: 90.0,
            cone_softness: 0.0,
            focus: Some(f),
        })
    } else {
        None
    };
    let path_str = path.as_str();
    let params = match kind {
        LightKind::Distant => LightParams::Distant {
            angle_deg: light_f32_input(
                diags,
                prim,
                path_str,
                usd::INPUTS_ANGLE,
                "angle",
                0.53,
            ),
        },
        LightKind::Sphere => LightParams::Sphere {
            radius: light_f32_input(
                diags,
                prim,
                path_str,
                usd::INPUTS_RADIUS,
                "radius",
                0.5,
            ),
            treat_as_point: light_bool_input(
                diags,
                prim,
                path_str,
                usd::INPUTS_TREAT_AS_POINT,
                "treatAsPoint",
                false,
            ),
        },
        LightKind::Rect => LightParams::Rect {
            width: light_f32_input(diags,
                prim,
                path_str,
                usd::INPUTS_WIDTH,
                "width",
                1.0,
            ),
            height: light_f32_input(diags,
                prim,
                path_str,
                usd::INPUTS_HEIGHT,
                "height",
                1.0,
            ),
        },
        LightKind::Disk => LightParams::Disk {
            radius: light_f32_input(diags,
                prim,
                path_str,
                usd::INPUTS_RADIUS,
                "radius",
                0.5,
            ),
        },
        LightKind::Cylinder => LightParams::Cylinder {
            radius: light_f32_input(diags,
                prim,
                path_str,
                usd::INPUTS_RADIUS,
                "radius",
                0.5,
            ),
            height: light_f32_input(diags,
                prim,
                path_str,
                usd::INPUTS_HEIGHT,
                "height",
                1.0,
            ),
        },
        LightKind::Dome => {
            // 旧自造颜色 geom23:domeColor 兼容一轮；新口径是基类 inputs:color。
            if singles(&prim.props, "geom23:domeColor").is_some() {
                diags.recoverable(
                    "usd.warn.light.legacy",
                    path_str,
                    "用了旧属性 `geom23:domeColor`，新口径是基类 `inputs:color`；旧颜色仅兼容读取一轮",
                );
            }
            // 新口径：Dome 颜色就是基类 inputs:color（可能是时间采样，直接属性取不到时
            // 用已解析的 Animated 取 t=0）；旧 geom23:domeColor 仅作兼容回退。
            let dome_color = singles(&prim.props, "inputs:color")
                .and_then(|p| p.value.as_ref())
                .and_then(val_color)
                .or_else(|| {
                    singles(&prim.props, "geom23:domeColor")
                        .and_then(|p| p.value.as_ref())
                        .and_then(val_color)
                })
                .unwrap_or_else(|| color.eval(0.0));
            let texture = parse_dome_texture(diags, textures, prim, path_str);
            LightParams::Dome {
                texture,
                color: dome_color,
            }
        }
    };
    LightAsset {
        path,
        kind,
        xform,
        color,
        intensity,
        exposure,
        normalize,
        diffuse,
        specular,
        shaping,
        params,
    }
}

/// 读灯的浮点尺寸/角度输入：优先 UsdLux 新名（`inputs:*`），旧无前缀名仅兼容一轮。
/// 只要旧名仍出现在 prim 上就记一条 `usd.warn.light.legacy`（即使新名同时存在）。
fn light_f32_input(
    diags: &mut Diagnostics,
    prim: &Prim,
    path: &str,
    new_name: &str,
    old_name: &str,
    default: f32,
) -> f32 {
    if singles(&prim.props, old_name).is_some() {
        diags.recoverable(
            "usd.warn.light.legacy",
            path,
            format!(
                "用了旧属性 `{old_name}`，新口径是 `{new_name}`；旧名仅兼容读取一轮，下次导出将改写为新名"
            ),
        );
    }
    if let Some(v) = singles(&prim.props, new_name)
        .and_then(|p| p.value.as_ref())
        .and_then(val_f32)
    {
        return v;
    }
    if let Some(v) = singles(&prim.props, old_name)
        .and_then(|p| p.value.as_ref())
        .and_then(val_f32)
    {
        return v;
    }
    default
}

/// 读灯的布尔开关输入（如 `treatAsPoint`），兼容规则同 [`light_f32_input`]。
fn light_bool_input(
    diags: &mut Diagnostics,
    prim: &Prim,
    path: &str,
    new_name: &str,
    old_name: &str,
    default: bool,
) -> bool {
    if singles(&prim.props, old_name).is_some() {
        diags.recoverable(
            "usd.warn.light.legacy",
            path,
            format!(
                "用了旧属性 `{old_name}`，新口径是 `{new_name}`；旧名仅兼容读取一轮，下次导出将改写为新名"
            ),
        );
    }
    singles(&prim.props, new_name)
        .and_then(|p| p.value.as_ref())
        .and_then(val_bool)
        .or_else(|| {
            singles(&prim.props, old_name)
                .and_then(|p| p.value.as_ref())
                .and_then(val_bool)
        })
        .unwrap_or(default)
}

/// Dome 贴图：新名 `inputs:texture:file`，旧名 `texture:file` 兼容一轮。
/// 路径注册进 `stage.textures`（内容相等合并），返回全局 [`TextureId`]。
fn parse_dome_texture(
    diags: &mut Diagnostics,
    textures: &mut Vec<TextureAsset>,
    prim: &Prim,
    path: &str,
) -> Option<TextureId> {
    let old_name = "texture:file";
    if singles(&prim.props, old_name).is_some() {
        diags.recoverable(
            "usd.warn.light.legacy",
            path,
            format!(
                "用了旧属性 `{old_name}`，新口径是 `{}`；旧名仅兼容读取一轮",
                usd::INPUTS_TEXTURE_FILE
            ),
        );
    }
    let raw = singles(&prim.props, usd::INPUTS_TEXTURE_FILE)
        .or_else(|| singles(&prim.props, old_name))
        .and_then(|p| p.value.as_ref())
        .and_then(|v| match v {
            Val::Asset(s) => Some(s.clone()),
            Val::Str(s) | Val::Token(s) => Some(s.clone()),
            _ => None,
        })?;
    let asset_path = match AssetPath::new(&raw) {
        Some(p) => p,
        None => {
            diags.recoverable(
                "usd.err.security.path",
                path,
                format!("dome texture asset path `{raw}` rejected; not registered as texture"),
            );
            return None;
        }
    };
    let asset = TextureAsset::new(
        asset_path,
        ImageRef::new(0, 0, Vec::new()),
        ColorSpace::Srgb,
    );
    match textures.iter().position(|t| *t == asset) {
        Some(i) => Some(TextureId(i as u32)),
        None => {
            let i = textures.len();
            textures.push(asset);
            Some(TextureId(i as u32))
        }
    }
}


fn remap_source_textures(src: &mut Source, map: &[TextureId]) {
    match src {
        Source::Tex { texture, .. } => {
            if let Some(id) = map.get(texture.index()) {
                *texture = *id;
            }
        }
        Source::Mul(a, b) | Source::Add(a, b) => {
            remap_source_textures(a, map);
            remap_source_textures(b, map);
        }
        Source::Mix(a, b, c) => {
            remap_source_textures(a, map);
            remap_source_textures(b, map);
            remap_source_textures(c, map);
        }
        Source::NormalMap { map: inner, .. } => remap_source_textures(inner, map),
        Source::Const(_) | Source::ConstColor(_) | Source::Dot(_, _) => {}
    }
}

fn remap_surface_textures(s: &mut Surface, map: &[TextureId]) {
    for src in [
        &mut s.diffuse_color,
        &mut s.metallic,
        &mut s.roughness,
        &mut s.specular_color,
        &mut s.clearcoat,
        &mut s.clearcoat_roughness,
        &mut s.ior,
        &mut s.opacity,
        &mut s.opacity_threshold,
        &mut s.occlusion,
        &mut s.occlusion_strength,
        &mut s.emissive_color,
        &mut s.emissive_strength,
    ] {
        remap_source_textures(src, map);
    }
    if let Some(n) = &mut s.normal {
        remap_source_textures(n, map);
    }
    if let Some(d) = &mut s.displacement {
        remap_source_textures(d, map);
    }
}

/// 入口：把解析后的语法树构造成 `Stage`。
pub(crate) fn build_stage(
    layer: Layer,
    limits: &Limits,
    diags: &mut Diagnostics,
) -> Result<Stage, IoError> {
    let mut b = Builder::new(limits, diags);
    // parse_material 的贴图池：为了不引入额外偏移复杂度，这里先跑 run；
    // 贴图池的全局化由 parse_material 内部在追加时处理（见下方 patch 说明）。
    b.run(layer)?;
    normalize_world(&mut b);
    Ok(b.stage)
}

/// 导入边界把非 Z 上轴 / 非米单位转一次（§21.8 / §21.9 / §27.7-1）：
/// 校正变换（缩放 + Y-up→Z-up 的 `R_x(+90°)`）前置到根节点 `xformOpOrder`。
fn normalize_world(b: &mut Builder<'_>) {
    let up = b.stage.meta.up;
    let mpu = b.stage.meta.meters_per_unit;
    let need_scale = (mpu - 1.0).abs() > 1.0e-6;
    let need_rot = up != UpAxis::Z;
    if !need_scale && !need_rot {
        return;
    }
    if !(mpu.is_finite() && mpu > 0.0) {
        b.diags.fatal(
            "usd.err.meta.meters_per_unit",
            "/",
            format!("metersPerUnit must be positive and finite, got {mpu}"),
        );
        return;
    }
    let mut prefix: Vec<XformOp> = Vec::new();
    if need_scale {
        prefix.push(XformOp::scale(Vec3::splat(mpu)));
    }
    if need_rot {
        // USD规范要求：Y-up → Z-up 用 R_x(+90°)（规范 §27.7-1），只在此处转一次。
        prefix.push(XformOp::RotateX(Animated::Const(90.0)));
    }
    for node in &mut b.stage.nodes {
        if node.parent.is_none() {
            let mut ops = prefix.clone();
            ops.extend(node.xform.ops.iter().cloned());
            node.xform.ops = ops;
        }
    }
    if need_scale {
        b.diags.recoverable(
            "usd.info.meters_per_unit.converted",
            "/",
            format!("file metersPerUnit={mpu}; root xformOpOrder prepended scale to convert to meters (metersPerUnit=1)"),
        );
    }
    if need_rot {
        b.diags.recoverable(
            "usd.warn.up_axis.converted",
            "/",
            format!("file upAxis={up:?}; root xformOpOrder prepended R_x(+90) to convert to upAxis=Z"),
        );
    }
    b.stage.meta.up = UpAxis::Z;
    b.stage.meta.meters_per_unit = 1.0;
}
