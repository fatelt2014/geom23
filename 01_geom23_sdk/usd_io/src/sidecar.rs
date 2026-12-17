// USD 符合性待核：未过契约 §21 三闸
//! sidecar 文本 JSON（§24）：`x.geom23.json`，只放 USD 语义之外的东西，绑定 USD 内容哈希。
//! 键序固定、输出确定性；哈希不符拒绝加载 + 诊断（§24.2）。

use crate::IoError;
use crate::sha256;
use geom23_core::json::parse::parse as json_parse;
use geom23_core::json::value::{Num, Object, Value};
use geom23_core::json::write::to_pretty;
use geom23_usd::bag::UnknownValue;
use geom23_usd::time::{EditMode, ElemKind, NavState, Pick, Sidecar, Tool};
use geom23_usd::{AssetPath, Diagnostics, ScenePath, Token};
use std::sync::Arc;

fn n_f64(v: f64) -> Value {
    Value::Num(Num::F64(v))
}

fn n_u64(v: u64) -> Value {
    Value::Num(Num::U64(v))
}

fn n_i64(v: i64) -> Value {
    Value::Num(Num::I64(v))
}

fn unknown_to_json(v: &UnknownValue) -> Value {
    match v {
        UnknownValue::Bool(b) => Value::Bool(*b),
        UnknownValue::Int(i) => n_i64(*i as i64),
        UnknownValue::Int64(i) => n_i64(*i),
        UnknownValue::Half(h) => n_f64(h.to_f32() as f64),
        UnknownValue::Float(f) => n_f64(*f as f64),
        UnknownValue::Double(d) => n_f64(*d),
        UnknownValue::String(s) => Value::Str(s.to_string()),
        UnknownValue::Token(t) => Value::Str(t.name().to_string()),
        UnknownValue::Asset(a) => Value::Str(a.as_str().to_string()),
        UnknownValue::Vec2f(a) => Value::Arr(a.iter().map(|x| n_f64(*x as f64)).collect()),
        UnknownValue::Vec3f(a) => Value::Arr(a.iter().map(|x| n_f64(*x as f64)).collect()),
        UnknownValue::Vec4f(a) => Value::Arr(a.iter().map(|x| n_f64(*x as f64)).collect()),
        UnknownValue::Vec2d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Vec3d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Vec4d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Mat2d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Mat3d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Mat4d(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::Quatf(a) => Value::Arr(a.iter().map(|x| n_f64(*x as f64)).collect()),
        UnknownValue::Quatd(a) => Value::Arr(a.iter().map(|x| n_f64(*x)).collect()),
        UnknownValue::TimeCode(t) => n_f64(*t),
        UnknownValue::Path(p) => Value::Str(p.as_str().to_string()),
        UnknownValue::Array(items) => Value::Arr(items.iter().map(unknown_to_json).collect()),
        UnknownValue::Dict(entries) => {
            let mut o = Object::new();
            for (k, val) in entries {
                o.insert(k.name().to_string(), unknown_to_json(val));
            }
            Value::Obj(o)
        }
        UnknownValue::Opaque(s) => Value::Str(s.to_string()),
    }
}

fn json_to_unknown(v: &Value) -> UnknownValue {
    match v {
        Value::Null => UnknownValue::String(Arc::from("")),
        Value::Bool(b) => UnknownValue::Bool(*b),
        Value::Num(n) => {
            if n.is_integer() {
                if let Some(i) = n.as_i64() {
                    UnknownValue::Int64(i)
                } else if let Some(u) = n.as_u64() {
                    UnknownValue::Int64(u as i64)
                } else {
                    UnknownValue::Double(n.as_f64())
                }
            } else {
                UnknownValue::Double(n.as_f64())
            }
        }
        Value::Str(s) => UnknownValue::String(Arc::from(s.as_str())),
        Value::Arr(items) => UnknownValue::Array(items.iter().map(json_to_unknown).collect()),
        Value::Obj(o) => UnknownValue::Dict(
            o.iter()
                .map(|(k, val)| (Token::intern(k), json_to_unknown(val)))
                .collect(),
        ),
    }
}

fn pairs_to_obj(pairs: &[(Token, UnknownValue)]) -> Value {
    let mut o = Object::new();
    for (k, v) in pairs {
        o.insert(k.name().to_string(), unknown_to_json(v));
    }
    Value::Obj(o)
}

fn obj_to_pairs(v: Option<&Value>) -> Vec<(Token, UnknownValue)> {
    match v {
        Some(Value::Obj(o)) => o
            .iter()
            .map(|(k, val)| (Token::intern(k), json_to_unknown(val)))
            .collect(),
        _ => Vec::new(),
    }
}

fn edit_mode_token(m: EditMode) -> &'static str {
    match m {
        EditMode::Object => "object",
        EditMode::Vertex => "vertex",
        EditMode::Edge => "edge",
        EditMode::Face => "face",
    }
}

fn parse_edit_mode(s: &str) -> EditMode {
    match s {
        "vertex" => EditMode::Vertex,
        "edge" => EditMode::Edge,
        "face" => EditMode::Face,
        _ => EditMode::Object,
    }
}

fn tool_token(t: Tool) -> &'static str {
    match t {
        Tool::Move => "move",
        Tool::Rotate => "rotate",
        Tool::Scale => "scale",
    }
}

fn parse_tool(s: &str) -> Tool {
    match s {
        "rotate" => Tool::Rotate,
        "scale" => Tool::Scale,
        _ => Tool::Move,
    }
}

fn elem_token(e: ElemKind) -> &'static str {
    match e {
        ElemKind::Vertex => "vertex",
        ElemKind::Edge => "edge",
        ElemKind::Face => "face",
        ElemKind::Object => "object",
    }
}

fn parse_elem(s: &str) -> Option<ElemKind> {
    match s {
        "vertex" => Some(ElemKind::Vertex),
        "edge" => Some(ElemKind::Edge),
        "face" => Some(ElemKind::Face),
        "object" => Some(ElemKind::Object),
        _ => None,
    }
}

/// 写 sidecar 为确定性 JSON 文本。
pub fn write(sc: &Sidecar) -> String {
    let mut root = Object::new();
    root.insert("version", n_u64(sc.version as u64));
    let mut usd = Object::new();
    usd.insert("path", Value::Str(sc.usd.0.as_str().to_string()));
    usd.insert("sha256", Value::Str(sha256::hex(&sc.usd.1)));
    root.insert("usd", Value::Obj(usd));

    let sel: Vec<Value> = sc
        .selection
        .iter()
        .map(|p| {
            let mut o = Object::new();
            o.insert("path", Value::Str(p.path.as_str().to_string()));
            if let Some(e) = p.elem {
                o.insert("elem", Value::Str(elem_token(e).to_string()));
            }
            if let Some(idx) = p.idx {
                o.insert(
                    "idx",
                    Value::Arr(vec![n_u64(idx[0] as u64), n_u64(idx[1] as u64)]),
                );
            }
            Value::Obj(o)
        })
        .collect();
    root.insert("selection", Value::Arr(sel));

    let mut mode = Object::new();
    mode.insert("edit", Value::Str(edit_mode_token(sc.mode.0).to_string()));
    mode.insert("tool", Value::Str(tool_token(sc.mode.1).to_string()));
    root.insert("mode", Value::Obj(mode));

    let mut nav = Object::new();
    nav.insert(
        "pivot",
        Value::Arr(sc.nav.pivot.iter().map(|x| n_f64(*x as f64)).collect()),
    );
    nav.insert("distance", n_f64(sc.nav.distance as f64));
    nav.insert("yawDeg", n_f64(sc.nav.yaw_deg as f64));
    nav.insert("pitchDeg", n_f64(sc.nav.pitch_deg as f64));
    root.insert("nav", Value::Obj(nav));

    root.insert("post", pairs_to_obj(&sc.post));
    root.insert("render", pairs_to_obj(&sc.render));
    let comp: Vec<Value> = sc
        .composition
        .iter()
        .map(|(p, set, var)| {
            let mut o = Object::new();
            o.insert("prim", Value::Str(p.as_str().to_string()));
            o.insert("set", Value::Str(set.name().to_string()));
            o.insert("variant", Value::Str(var.name().to_string()));
            Value::Obj(o)
        })
        .collect();
    root.insert("composition", Value::Arr(comp));
    to_pretty(&Value::Obj(root)).unwrap_or_else(|_| "{}".to_string())
}

/// 解析 sidecar 文本（不校验哈希；校验用 [`parse_checked`]）。
pub fn parse(text: &str) -> Result<Sidecar, IoError> {
    let v = json_parse(text).map_err(|e| IoError::new("usd.err.sidecar.json", format!("{e:?}")))?;
    let root = v
        .as_obj()
        .ok_or_else(|| IoError::new("usd.err.sidecar.json", "sidecar root is not an object"))?;
    let version = root
        .get("version")
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as u32;
    let usd_obj = root.get("usd").and_then(|v| v.as_obj());
    let usd_path_str = usd_obj
        .and_then(|o| o.get("path"))
        .and_then(|v| v.as_str())
        .unwrap_or("./scene.usda");
    let usd_path = AssetPath::new(usd_path_str).unwrap_or_else(|| AssetPath::verbatim(usd_path_str));
    let hash = usd_obj
        .and_then(|o| o.get("sha256"))
        .and_then(|v| v.as_str())
        .and_then(sha256::from_hex)
        .unwrap_or([0u8; 32]);
    let mut sc = Sidecar::new(usd_path, hash);
    sc.version = version;
    if let Some(arr) = root.get("selection").and_then(|v| v.as_arr()) {
        for it in arr {
            let Some(o) = it.as_obj() else { continue };
            let Some(path) = o.get("path").and_then(|v| v.as_str()) else {
                continue;
            };
            let Ok(sp) = ScenePath::parse(path) else {
                continue;
            };
            let elem = o.get("elem").and_then(|v| v.as_str()).and_then(parse_elem);
            let idx = o
                .get("idx")
                .and_then(|v| v.as_arr())
                .filter(|a| a.len() == 2)
                .and_then(|a| Some([a[0].as_u64()? as u32, a[1].as_u64()? as u32]));
            sc.selection.push(Pick {
                path: sp,
                elem,
                idx,
            });
        }
    }
    if let Some(m) = root.get("mode").and_then(|v| v.as_obj()) {
        let edit = m
            .get("edit")
            .and_then(|v| v.as_str())
            .map(parse_edit_mode)
            .unwrap_or_default();
        let tool = m
            .get("tool")
            .and_then(|v| v.as_str())
            .map(parse_tool)
            .unwrap_or_default();
        sc.mode = (edit, tool);
    }
    if let Some(n) = root.get("nav").and_then(|v| v.as_obj()) {
        let mut nav = NavState::default();
        if let Some(p) = n.get("pivot").and_then(|v| v.as_arr()).filter(|a| a.len() == 3) {
            nav.pivot = [
                p[0].as_f64().unwrap_or(0.0) as f32,
                p[1].as_f64().unwrap_or(0.0) as f32,
                p[2].as_f64().unwrap_or(0.0) as f32,
            ];
        }
        nav.distance = n.get("distance").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32;
        nav.yaw_deg = n.get("yawDeg").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        nav.pitch_deg = n.get("pitchDeg").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        sc.nav = nav;
    }
    sc.post = obj_to_pairs(root.get("post"));
    sc.render = obj_to_pairs(root.get("render"));
    if let Some(arr) = root.get("composition").and_then(|v| v.as_arr()) {
        for it in arr {
            let Some(o) = it.as_obj() else { continue };
            let (Some(p), Some(set), Some(var)) = (
                o.get("prim").and_then(|v| v.as_str()),
                o.get("set").and_then(|v| v.as_str()),
                o.get("variant").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            if let Ok(sp) = ScenePath::parse(p) {
                sc.composition
                    .push((sp, Token::intern(set), Token::intern(var)));
            }
        }
    }
    Ok(sc)
}

/// 解析并校验哈希：不符则拒绝加载 + 诊断（§24.2），返回 `None`。
pub fn parse_checked(
    text: &str,
    usd_hash: &[u8; 32],
    diags: &mut Diagnostics,
) -> Result<Sidecar, IoError> {
    let sc = parse(text)?;
    if !sc.matches_usd(usd_hash) {
        diags.recoverable(
            "usd.warn.sidecar.hash_mismatch",
            "/",
            "sidecar hash does not match USD content; sidecar rejected",
        );
        return Err(IoError::new(
            "usd.warn.sidecar.hash_mismatch",
            "sidecar hash does not match USD content",
        ));
    }
    Ok(sc)
}
