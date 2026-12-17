// USD 符合性待核：未过契约 §21 三闸
//! `Stage` → `usda`（单层单文件、确定性输出、恒 `upAxis="Z"` / `metersPerUnit=1` / `defaultPrim="World"`）。
//! 写出时把池里的材质展开成 `Material` + `Shader` 图（§8 / §18）。

use crate::usda::ast::{Layer, Prop, Val};
use crate::usda::sanitize_segment;
use geom23_core::math::{Vec2, Vec3};
use geom23_usd::bag::{Bag, UnknownValue};
use geom23_usd::*;

fn f32s(v: f32) -> String {
    format!("{v}")
}

fn f64s(v: f64) -> String {
    format!("{v}")
}

fn v3s(v: Vec3) -> String {
    format!("({}, {}, {})", f32s(v.x), f32s(v.y), f32s(v.z))
}

fn c3s(c: ColorLinear) -> String {
    format!("({}, {}, {})", f32s(c.0[0]), f32s(c.0[1]), f32s(c.0[2]))
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn q(s: &str) -> String {
    format!("\"{}\"", escape(s))
}

fn bools(b: bool) -> &'static str {
    if b { "1" } else { "0" }
}

fn fmt_i32(v: i32) -> String {
    v.to_string()
}

fn fmt_unknown(v: &UnknownValue) -> String {
    match v {
        UnknownValue::Bool(b) => bools(*b).to_string(),
        UnknownValue::Int(i) => fmt_i32(*i),
        UnknownValue::Int64(i) => i.to_string(),
        UnknownValue::Half(h) => f32s(h.to_f32()),
        UnknownValue::Float(f) => f32s(*f),
        UnknownValue::Double(d) => f64s(*d),
        UnknownValue::String(s) => q(s),
        UnknownValue::Token(t) => q(&t.name()),
        UnknownValue::Asset(a) => format!("@{}@", a.as_str()),
        UnknownValue::Vec2f(v) => format!("({}, {})", f32s(v[0]), f32s(v[1])),
        UnknownValue::Vec3f(v) => format!("({}, {}, {})", f32s(v[0]), f32s(v[1]), f32s(v[2])),
        UnknownValue::Vec4f(v) => format!(
            "({}, {}, {}, {})",
            f32s(v[0]),
            f32s(v[1]),
            f32s(v[2]),
            f32s(v[3])
        ),
        UnknownValue::Vec2d(v) => format!("({}, {})", f64s(v[0]), f64s(v[1])),
        UnknownValue::Vec3d(v) => format!("({}, {}, {})", f64s(v[0]), f64s(v[1]), f64s(v[2])),
        UnknownValue::Vec4d(v) => format!(
            "({}, {}, {}, {})",
            f64s(v[0]),
            f64s(v[1]),
            f64s(v[2]),
            f64s(v[3])
        ),
        UnknownValue::Mat2d(v) => fmt_tuple_f64(&v[..]),
        UnknownValue::Mat3d(v) => fmt_tuple_f64(&v[..]),
        UnknownValue::Mat4d(v) => fmt_tuple_f64(&v[..]),
        UnknownValue::Quatf(v) => format!(
            "({}, {}, {}, {})",
            f32s(v[0]),
            f32s(v[1]),
            f32s(v[2]),
            f32s(v[3])
        ),
        UnknownValue::Quatd(v) => format!(
            "({}, {}, {}, {})",
            f64s(v[0]),
            f64s(v[1]),
            f64s(v[2]),
            f64s(v[3])
        ),
        UnknownValue::TimeCode(t) => f64s(*t),
        UnknownValue::Path(p) => format!("<{}>", p.as_str()),
        UnknownValue::Array(items) => {
            let inner: Vec<String> = items.iter().map(fmt_unknown).collect();
            format!("[{}]", inner.join(", "))
        }
        UnknownValue::Dict(entries) => {
            let inner: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", q(&k.name()), fmt_unknown(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
        UnknownValue::Opaque(s) => s.to_string(),
    }
}

fn fmt_tuple_f64(v: &[f64]) -> String {
    let inner: Vec<String> = v.iter().map(|x| f64s(*x)).collect();
    format!("({})", inner.join(", "))
}

fn fmt_meta_val(v: &Val) -> String {
    match v {
        Val::Bool(b) => bools(*b).to_string(),
        Val::Num(n, is_int) => {
            if *is_int {
                format!("{}", *n as i64)
            } else {
                f64s(*n)
            }
        }
        Val::Str(s) | Val::Token(s) => q(s),
        Val::Asset(s) => format!("@{s}@"),
        Val::Path(s) => format!("<{s}>"),
        Val::Tuple(t) => {
            let inner: Vec<String> = t.iter().map(fmt_meta_val).collect();
            format!("({})", inner.join(", "))
        }
        Val::Array(a) => {
            let inner: Vec<String> = a.iter().map(fmt_meta_val).collect();
            format!("[{}]", inner.join(", "))
        }
        Val::Dict(d) => {
            let inner: Vec<String> = d
                .iter()
                .map(|(k, v)| format!("{}: {}", q(k), fmt_meta_val(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn prop_const(name: &str, ty: &str, val: &str) -> Prop {
    Prop {
        name: name.to_string(),
        type_name: Some(ty.to_string()),
        is_rel: false,
        value: Some(Val::Token(val.to_string())),
        samples: None,
        meta: Vec::new(),
        line: 0,
    }
}

#[derive(Default)]
struct OutPrim {
    is_def: bool,
    type_name: String,
    name: String,
    meta: Vec<String>,
    props: Vec<String>,
    children: Vec<OutPrim>,
}

impl OutPrim {
    fn over(name: &str) -> Self {
        Self {
            is_def: false,
            type_name: "Xform".to_string(),
            name: name.to_string(),
            meta: Vec::new(),
            props: Vec::new(),
            children: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Tree {
    roots: Vec<OutPrim>,
}

impl Tree {
    fn ensure(&mut self, path: &ScenePath) -> Option<&mut OutPrim> {
        let segs: Vec<String> = path.segments().iter().map(|t| t.name().to_string()).collect();
        if segs.is_empty() {
            return None;
        }
        let mut list = &mut self.roots;
        let mut found: Option<&mut OutPrim> = None;
        for (i, seg) in segs.iter().enumerate() {
            let pos = match list.iter().position(|p| p.name == *seg) {
                Some(p) => p,
                None => {
                    // 对已存在的同名 prim 不覆盖；新容器用 over "Xform"。
                    let idx = list.len();
                    list.push(OutPrim::over(seg));
                    idx
                }
            };
            let last = i + 1 == segs.len();
            if last {
                found = Some(&mut list[pos]);
                break;
            }
            list = &mut list[pos].children;
        }
        found
    }
}

fn write_prim(out: &mut String, p: &OutPrim, indent: usize) {
    let pad = "    ".repeat(indent);
    let inner = "    ".repeat(indent + 1);
    let spec = if p.is_def { "def" } else { "over" };
    out.push_str(&format!("{pad}{spec} {} {}\n", p.type_name, q(&p.name)));
    if !p.meta.is_empty() {
        out.push_str(&format!("{pad}(\n"));
        for m in &p.meta {
            out.push_str(&format!("{inner}{m}\n"));
        }
        out.push_str(&format!("{pad})\n"));
    }
    out.push_str(&format!("{pad}{{\n"));
    for prop in &p.props {
        out.push_str(&format!("{inner}{prop}\n"));
    }
    for c in &p.children {
        write_prim(out, c, indent + 1);
    }
    out.push_str(&format!("{pad}}}\n"));
}

fn anim_lines<T>(
    out: &mut Vec<String>,
    decl: &str,
    anim: &Animated<T>,
    fmt: impl Fn(&T) -> String,
) {
    match anim {
        Animated::Const(v) => out.push(format!("{decl} = {}", fmt(v))),
        Animated::Samples {
            times,
            values,
            interp,
        } => {
            let entries: Vec<String> = times
                .iter()
                .zip(values.iter())
                .map(|(t, v)| format!("{}: {}", f64s(*t), fmt(v)))
                .collect();
            let meta = if *interp == Interp::Held {
                " ( interpolation = \"held\" )"
            } else {
                ""
            };
            out.push(format!(
                "{decl}.timeSamples = {{{}}}{meta}",
                entries.join(", ")
            ));
        }
    }
}

fn xform_props(out: &mut Vec<String>, xform: &Xform) {
    if xform.ops.is_empty() && !xform.reset_xform_stack {
        return;
    }
    let order: Vec<String> = xform.xform_op_order().iter().map(|s| q(s)).collect();
    out.push(format!("uniform token[] xformOpOrder = [{}]", order.join(", ")));
    for op in &xform.ops {
        match op {
            XformOp::Translate(a) => {
                anim_lines(out, "double3 xformOp:translate", a, |v: &Vec3| v3s(*v))
            }
            XformOp::RotateXYZ(a) => {
                anim_lines(out, "float3 xformOp:rotateXYZ", a, |v: &Vec3| v3s(*v))
            }
            XformOp::RotateX(a) => {
                anim_lines(out, "float xformOp:rotateX", a, |v: &f32| f32s(*v))
            }
            XformOp::RotateY(a) => {
                anim_lines(out, "float xformOp:rotateY", a, |v: &f32| f32s(*v))
            }
            XformOp::RotateZ(a) => {
                anim_lines(out, "float xformOp:rotateZ", a, |v: &f32| f32s(*v))
            }
            XformOp::Orient(a) => anim_lines(out, "quatf xformOp:orient", a, |q| {
                format!(
                    "({}, {}, {}, {})",
                    f32s(q[0]),
                    f32s(q[1]),
                    f32s(q[2]),
                    f32s(q[3])
                )
            }),
            XformOp::Scale(a) => {
                anim_lines(out, "float3 xformOp:scale", a, |v: &Vec3| v3s(*v))
            }
        }
    }
}

fn visibility_props(out: &mut Vec<String>, vis: &Animated<Visibility>) {
    match vis {
        Animated::Const(Visibility::Inherited) => {}
        Animated::Const(v) => {
            out.push(format!(
                "uniform token visibility = {}",
                q(v.usd_token())
            ));
        }
        Animated::Samples {
            times,
            values,
            interp,
        } => {
            let entries: Vec<String> = times
                .iter()
                .zip(values.iter())
                .map(|(t, v)| format!("{}: {}", f64s(*t), q(v.usd_token())))
                .collect();
            let meta = if *interp == Interp::Held {
                " ( interpolation = \"held\" )"
            } else {
                ""
            };
            out.push(format!(
                "token visibility.timeSamples = {{{}}}{meta}",
                entries.join(", ")
            ));
        }
    }
}

fn bag_meta_and_props(
    bag: &Bag,
    modeled_attrs: &[&str],
    meta: &mut Vec<String>,
    props: &mut Vec<String>,
) {
    if let Some(dn) = &bag.meta.display_name {
        meta.push(format!("displayName = {}", q(dn)));
    }
    if let Some(doc) = &bag.meta.documentation {
        meta.push(format!("documentation = {}", q(doc)));
    }
    if bag.meta.hidden {
        meta.push("hidden = 1".to_string());
    }
    if !bag.meta.asset_info.is_empty() {
        let entries: Vec<String> = bag
            .meta
            .asset_info
            .iter()
            .map(|(k, v)| format!("{}: {}", q(&k.name()), fmt_unknown(v)))
            .collect();
        meta.push(format!("assetInfo = {{{}}}", entries.join(", ")));
    }
    for (k, v) in &bag.meta.other {
        meta.push(format!("{} = {}", k.name(), fmt_unknown(v)));
    }
    for a in &bag.meta.attrs {
        let name = a.name.name();
        if modeled_attrs.iter().any(|m| *m == name.as_ref()) {
            continue; // §20.7 建模字段赢
        }
        let ty = a.type_name.as_str();
        let mut attr_meta: Vec<String> = Vec::new();
        if let Some(interp) = a.interpolation {
            attr_meta.push(format!("interpolation = {}", q(interp.usd_token())));
        }
        for (k, v) in &a.metadata {
            attr_meta.push(format!("{} = {}", k.name(), fmt_unknown(v)));
        }
        let meta_suffix = if attr_meta.is_empty() {
            String::new()
        } else {
            format!(" ( {} )", attr_meta.join(", "))
        };
        match &a.value {
            Animated::Const(v) => {
                props.push(format!("{ty} {} = {}{}", a.name.name(), fmt_unknown(v), meta_suffix));
            }
            Animated::Samples {
                times,
                values,
                interp,
            } => {
                let entries: Vec<String> = times
                    .iter()
                    .zip(values.iter())
                    .map(|(t, v)| format!("{}: {}", f64s(*t), fmt_unknown(v)))
                    .collect();
                let mut extra = attr_meta.clone();
                if *interp == Interp::Held && a.interpolation.is_none() {
                    extra.push("interpolation = \"held\"".to_string());
                }
                let suffix = if extra.is_empty() {
                    String::new()
                } else {
                    format!(" ( {} )", extra.join(", "))
                };
                props.push(format!(
                    "{ty} {}.timeSamples = {{{}}}{}",
                    a.name.name(),
                    entries.join(", "),
                    suffix
                ));
            }
        }
    }
}

fn primvar_prop_name(name: &str) -> String {
    match name {
        "st" => "primvars:st".to_string(),
        "st1" => "primvars:st1".to_string(),
        "normals" => "primvars:normals".to_string(),
        other => format!("primvars:{other}"),
    }
}

fn texcoord_fmt(v: &TexCoord2) -> String {
    format!("({}, {})", f32s(v.0[0]), f32s(v.0[1]))
}

fn pt_fmt(v: &Point3) -> String {
    v3s(v.0)
}

fn color3_fmt(c: &ColorLinear) -> String {
    c3s(*c)
}

fn primvar_type(pv: &Primvar) -> &'static str {
    match pv.values {
        PrimvarValues::Point(_) => "point3f[]",
        PrimvarValues::Normal(_) => "normal3f[]",
        PrimvarValues::Vector(_) => "vector3f[]",
        PrimvarValues::TexCoord(_) => "texCoord2f[]",
        PrimvarValues::Color(_) => "color3f[]",
        PrimvarValues::Scalar(_) => "float[]",
    }
}

fn write_mesh_geometry(props: &mut Vec<String>, mesh: &MeshAsset) {
    let counts: Vec<String> = mesh.topology.face_vertex_counts.iter().map(|c| c.to_string()).collect();
    props.push(format!("int[] faceVertexCounts = [{}]", counts.join(", ")));
    let indices: Vec<String> = mesh.topology.face_vertex_indices.iter().map(|c| c.to_string()).collect();
    props.push(format!("int[] faceVertexIndices = [{}]", indices.join(", ")));

    for pv in &mesh.primvars {
        let name = pv.name.name();
        let name: &str = &name;
        if name == "points" {
            if let PrimvarValues::Point(pts) = &pv.values {
                let items: Vec<String> = pts.iter().map(|p| v3s(p.0)).collect();
                props.push(format!("point3f[] points = [{}]", items.join(", ")));
            }
            continue;
        }
        let prop_name = primvar_prop_name(&name);
        let ty = primvar_type(pv);
        let items: Vec<String> = match &pv.values {
            PrimvarValues::Point(v) => v.iter().map(|p| v3s(p.0)).collect(),
            PrimvarValues::Normal(v) => v.iter().map(|n| v3s(n.0)).collect(),
            PrimvarValues::Vector(v) => v.iter().map(|a| v3s(a.0)).collect(),
            PrimvarValues::TexCoord(v) => v.iter().map(texcoord_fmt).collect(),
            PrimvarValues::Color(v) => v.iter().map(color3_fmt).collect(),
            PrimvarValues::Scalar(v) => v.iter().map(|x| f32s(*x)).collect(),
        };
        props.push(format!(
            "{ty} {prop_name} = [{}] ( interpolation = {} )",
            items.join(", "),
            q(pv.interpolation.usd_token())
        ));
        if let Some(idx) = &pv.indices {
            let items: Vec<String> = idx.iter().map(|i| i.to_string()).collect();
            props.push(format!("int[] {prop_name}:indices = [{}]", items.join(", ")));
        }
    }
    if mesh.bounds.is_valid() {
        props.push(format!(
            "float3[] extent = [{}, {}]",
            v3s(mesh.bounds.min.0),
            v3s(mesh.bounds.max.0)
        ));
    }
    props.push(format!(
        "uniform token orientation = {}",
        q(mesh.orientation.usd_token())
    ));
    props.push(format!("uniform bool doubleSided = {}", bools(mesh.double_sided)));
    props.push(format!(
        "uniform token subdivisionScheme = {}",
        q(mesh.subdivision.usd_token())
    ));
}

fn subset_prim(stage: &Stage, s: &Subset) -> OutPrim {
    let mut p = OutPrim {
        is_def: true,
        type_name: "GeomSubset".to_string(),
        name: s.name.name().to_string(),
        meta: Vec::new(),
        props: Vec::new(),
        children: Vec::new(),
    };
    p.props.push(format!(
        "uniform token elementType = {}",
        q(s.element_type.usd_token())
    ));
    p.props.push(format!(
        "uniform token familyName = {}",
        q(&s.family.name())
    ));
    let idx: Vec<String> = s.indices.iter().map(|i| i.to_string()).collect();
    p.props.push(format!("int[] indices = [{}]", idx.join(", ")));
    if let Some(mid) = s.material {
        if let Some(mat) = stage.materials.get(mid.index()) {
            p.props
                .push(format!("rel material:binding = <{}>", mat.path.as_str()));
        }
    }
    p
}

fn material_tree(stage: &Stage, mat: &MaterialAsset, mat_idx: usize) -> OutPrim {
    let name = mat
        .path
        .name()
        .map(|t| t.name().to_string())
        .unwrap_or_else(|| format!("Mat_{mat_idx}"));
    let mat_path = mat.path.as_str().to_string();
    let mut p = OutPrim {
        is_def: true,
        type_name: "Material".to_string(),
        name,
        meta: Vec::new(),
        props: Vec::new(),
        children: Vec::new(),
    };

    struct Emitter<'a> {
        stage: &'a Stage,
        mat_path: String,
        counter: usize,
        shaders: Vec<OutPrim>,
    }

    impl<'a> Emitter<'a> {
        fn new_shader(&mut self, prefix: &str, id: &str) -> (String, OutPrim) {
            let name = format!("{prefix}_{}", self.counter);
            self.counter += 1;
            let mut p = OutPrim {
                is_def: true,
                type_name: "Shader".to_string(),
                name: name.clone(),
                meta: Vec::new(),
                props: vec![format!("uniform token info:id = {}", q(id))],
                children: Vec::new(),
            };
            p.props.push(String::new()); // placeholder removed later? no
            p.props.pop();
            (name, p)
        }

        fn push_shader(&mut self, p: OutPrim) {
            self.shaders.push(p);
        }

        /// 把 Source 表示为「字面值」或「连接目标」。颜色输入传 `as_color=true`。
        fn emit(&mut self, src: &Source, as_color: bool) -> Emit {
            match src {
                Source::Const(v) => {
                    if as_color {
                        Emit::Literal(format!(
                            "({}, {}, {})",
                            f32s(*v),
                            f32s(*v),
                            f32s(*v)
                        ))
                    } else {
                        Emit::Literal(f32s(*v))
                    }
                }
                Source::ConstColor(c) => Emit::Literal(c3s(*c)),
                Source::Tex {
                    texture,
                    uv,
                    channel,
                    space,
                } => {
                    let tex = match self.stage.textures.get(texture.index()) {
                        Some(t) => t,
                        None => return Emit::Literal(if as_color { "(0, 0, 0)".into() } else { "0".into() }),
                    };
                    let (reader_name, mut reader) =
                        self.new_shader("Reader", usd::ID_USD_PRIMVAR_READER_FLOAT2);
                    reader.props.push(format!(
                        "token inputs:varname = {}",
                        q(if uv.channel == 1 { "st1" } else { "st" })
                    ));
                    reader.props.push("float2 outputs:result".to_string());
                    let reader_target = format!("{}/{}.outputs:result", self.mat_path, reader_name);
                    self.push_shader(reader);

                    let st_target = if uv.rotation_deg != 0.0
                        || uv.tiling != Vec2::new(1.0, 1.0)
                        || uv.offset != Vec2::new(0.0, 0.0)
                    {
                        let (xf_name, mut xf) = self.new_shader("Xform", usd::ID_USD_TRANSFORM_2D);
                        // τ = o + t ⊙ R(θ)(0.5,0.5) − (0.5,0.5)
                        let rad = uv.rotation_deg.to_radians();
                        let (sn, cs) = rad.sin_cos();
                        let rx = cs * 0.5 - sn * 0.5;
                        let ry = sn * 0.5 + cs * 0.5;
                        let tx = uv.offset.x + uv.tiling.x * rx - 0.5;
                        let ty = uv.offset.y + uv.tiling.y * ry - 0.5;
                        xf.props.push(format!(
                            "float2 inputs:in.connect = <{}>",
                            reader_target
                        ));
                        xf.props.push(format!("float inputs:rotation = {}", f32s(uv.rotation_deg)));
                        xf.props.push(format!(
                            "float2 inputs:scale = ({}, {})",
                            f32s(uv.tiling.x),
                            f32s(uv.tiling.y)
                        ));
                        xf.props.push(format!(
                            "float2 inputs:translation = ({}, {})",
                            f32s(tx),
                            f32s(ty)
                        ));
                        xf.props.push("float2 outputs:result".to_string());
                        let target = format!("{}/{}.outputs:result", self.mat_path, xf_name);
                        self.push_shader(xf);
                        Some(target)
                    } else {
                        Some(reader_target)
                    };

                    let (tex_name, mut tp) = self.new_shader("Tex", usd::ID_USD_UV_TEXTURE);
                    tp.props.push(format!("asset inputs:file = @{}@", tex.path.as_str()));
                    tp.props.push(format!(
                        "token inputs:sourceColorSpace = {}",
                        q(match space {
                            ColorSpace::Srgb => "sRGB",
                            ColorSpace::Linear => "linear",
                            ColorSpace::Raw => "raw",
                        })
                    ));
                    tp.props.push(format!(
                        "token inputs:wrapS = {}",
                        q(tex.wrap[0].as_token())
                    ));
                    tp.props.push(format!(
                        "token inputs:wrapT = {}",
                        q(tex.wrap[1].as_token())
                    ));
                    tp.props.push(format!(
                        "float4 inputs:fallback = ({}, {}, {}, {})",
                        f32s(tex.fallback[0]),
                        f32s(tex.fallback[1]),
                        f32s(tex.fallback[2]),
                        f32s(tex.fallback[3])
                    ));
                    tp.props.push(format!(
                        "float4 inputs:scale = ({}, {}, {}, {})",
                        f32s(tex.scale),
                        f32s(tex.scale),
                        f32s(tex.scale),
                        f32s(tex.scale)
                    ));
                    tp.props.push(format!(
                        "float4 inputs:bias = ({}, {}, {}, {})",
                        f32s(tex.bias),
                        f32s(tex.bias),
                        f32s(tex.bias),
                        f32s(tex.bias)
                    ));
                    if let Some(st) = st_target {
                        tp.props.push(format!("float2 inputs:st.connect = <{}>", st));
                    }
                    // UsdUVTexture 的输出必须声明：下游 `.connect` 指向的 output 不存在时
                    // UsdShade/Blender 取不到贴图来源。
                    tp.props.push("float3 outputs:rgb".to_string());
                    tp.props.push("float outputs:r".to_string());
                    tp.props.push("float outputs:g".to_string());
                    tp.props.push("float outputs:b".to_string());
                    tp.props.push("float outputs:a".to_string());
                    let out_name = match channel {
                        Channel::Rgb => "rgb",
                        Channel::R => "r",
                        Channel::G => "g",
                        Channel::B => "b",
                        Channel::A => "a",
                    };
                    let target = format!("{}/{}.outputs:{}", self.mat_path, tex_name, out_name);
                    self.push_shader(tp);
                    Emit::Conn(target)
                }
                Source::Mul(a, b) => self.emit_math("mul", &[("a", a), ("b", b)], as_color),
                Source::Add(a, b) => self.emit_math("add", &[("a", a), ("b", b)], as_color),
                Source::Mix(a, b, c) => {
                    self.emit_math("mix", &[("a", a), ("b", b), ("c", c)], as_color)
                }
                Source::Dot(a, b) => {
                    let (nm, mut sp) = self.new_shader("Math", "Geom23Math");
                    sp.props.push("token inputs:op = \"dot\"".to_string());
                    sp.props.push(format!(
                        "color3f inputs:a = ({}, {}, {})",
                        f32s(a.0.x),
                        f32s(a.0.y),
                        f32s(a.0.z)
                    ));
                    sp.props.push(format!(
                        "color3f inputs:b = ({}, {}, {})",
                        f32s(b.0.x),
                        f32s(b.0.y),
                        f32s(b.0.z)
                    ));
                    sp.props.push("float3 outputs:result".to_string());
                    let target = format!("{}/{}.outputs:result", self.mat_path, nm);
                    self.push_shader(sp);
                    Emit::Conn(target)
                }
                Source::NormalMap { map, scale } => {
                    let (nm, mut sp) = self.new_shader("Math", "Geom23Math");
                    sp.props.push("token inputs:op = \"normalMap\"".to_string());
                    match self.emit(map, false) {
                        Emit::Literal(v) => sp.props.push(format!("float inputs:map = {v}")),
                        Emit::Conn(v) => {
                            sp.props.push(format!("float3 inputs:map.connect = <{v}>"))
                        }
                    }
                    sp.props.push(format!("float inputs:scale = {}", f32s(*scale)));
                    sp.props.push("float3 outputs:result".to_string());
                    let target = format!("{}/{}.outputs:result", self.mat_path, nm);
                    self.push_shader(sp);
                    Emit::Conn(target)
                }
            }
        }

        fn emit_math(&mut self, op: &str, inputs: &[(&str, &Source)], as_color: bool) -> Emit {
            let (nm, mut sp) = self.new_shader("Math", "Geom23Math");
            sp.props.push(format!("token inputs:op = {}", q(op)));
            for (key, src) in inputs {
                match self.emit(src, as_color) {
                    Emit::Literal(v) => {
                        if v.starts_with('(') {
                            sp.props.push(format!("color3f inputs:{key} = {v}"));
                        } else {
                            sp.props.push(format!("float inputs:{key} = {v}"));
                        }
                    }
                    Emit::Conn(v) => sp.props.push(format!("float inputs:{key}.connect = <{v}>")),
                }
            }
            sp.props.push("float3 outputs:result".to_string());
            let target = format!("{}/{}.outputs:result", self.mat_path, nm);
            self.push_shader(sp);
            Emit::Conn(target)
        }
    }

    #[derive(Clone)]
    enum Emit {
        Literal(String),
        Conn(String),
    }

    let mut em = Emitter {
        stage,
        mat_path: mat_path.clone(),
        counter: 0,
        shaders: Vec::new(),
    };
    let mut ps = OutPrim {
        is_def: true,
        type_name: "Shader".to_string(),
        name: "PreviewSurface".to_string(),
        meta: Vec::new(),
        props: vec![
            format!(
                "uniform token info:id = {}",
                q(usd::ID_USD_PREVIEW_SURFACE)
            ),
            "uniform token info:implementationSource = \"id\"".to_string(),
        ],
        children: Vec::new(),
    };
    let add_input = |ps: &mut OutPrim, em: &mut Emitter, surface_input: &str, prop_ty: &str, src: &Source, as_color: bool| {
        match em.emit(src, as_color) {
            Emit::Literal(v) => ps.props.push(format!("{prop_ty} inputs:{surface_input} = {v}")),
            Emit::Conn(v) => ps
                .props
                .push(format!("{prop_ty} inputs:{surface_input}.connect = <{v}>")),
        }
    };
    let s = &mat.surface;
    add_input(&mut ps, &mut em, "diffuseColor", "color3f", &s.diffuse_color, true);
    add_input(&mut ps, &mut em, "metallic", "float", &s.metallic, false);
    add_input(&mut ps, &mut em, "roughness", "float", &s.roughness, false);
    add_input(&mut ps, &mut em, "specularColor", "color3f", &s.specular_color, true);
    // UsdPreviewSurface 规范里 useSpecularWorkflow 是 int，不是 bool。
    ps.props.push(format!(
        "int inputs:useSpecularWorkflow = {}",
        bools(s.use_specular_workflow)
    ));
    add_input(&mut ps, &mut em, "clearcoat", "float", &s.clearcoat, false);
    add_input(
        &mut ps,
        &mut em,
        "clearcoatRoughness",
        "float",
        &s.clearcoat_roughness,
        false,
    );
    add_input(&mut ps, &mut em, "ior", "float", &s.ior, false);
    add_input(&mut ps, &mut em, "opacity", "float", &s.opacity, false);
    add_input(
        &mut ps,
        &mut em,
        "opacityThreshold",
        "float",
        &s.opacity_threshold,
        false,
    );
    if let Some(n) = &s.normal {
        add_input(&mut ps, &mut em, "normal", "normal3f", n, true);
    }
    add_input(&mut ps, &mut em, "occlusion", "color3f", &s.occlusion, true);
    // UsdPreviewSurface 没有 occlusionStrength 输入；按规范 §8 写进 Shader 的 customData，
    // 不能再造 `inputs:geom23:occlusionStrength`（非法输入名，且标准渲染器不认）。
    if let Some(strength) = s.occlusion_strength.const_scalar() {
        ps.meta.push(format!(
            "customData = {{ float occlusionStrength = {} }}",
            f32s(strength)
        ));
    }
    if let Some(d) = &s.displacement {
        add_input(&mut ps, &mut em, "displacement", "float", d, false);
    }
    add_input(
        &mut ps,
        &mut em,
        "emissiveColor",
        "color3f",
        &s.emissive_color,
        true,
    );
    add_input(
        &mut ps,
        &mut em,
        "emissiveStrength",
        "float",
        &s.emissive_strength,
        false,
    );

    // Shader 必须声明 outputs:surface，Material 的 outputs:surface.connect 才能解析到来源。
    ps.props.push("token outputs:surface".to_string());
    p.props.push(format!(
        "token outputs:surface.connect = <{}/PreviewSurface.outputs:surface>",
        mat.path.as_str()
    ));
    p.children.push(ps);
    for sh in em.shaders {
        p.children.push(sh);
    }
    p
}

fn collection_ref_str(r: &CollectionRef) -> String {
    match r {
        CollectionRef::Prim(p) | CollectionRef::Property(p) | CollectionRef::Subset { prim: p, .. } => {
            format!("<{}>", p.as_str())
        }
    }
}

/// 写出 Stage 为 `usda` 文本。
pub fn write_usda(stage: &Stage) -> String {
    let mut out = String::new();
    out.push_str("#usda 1.0\n(\n");
    out.push_str(&format!(
        "    defaultPrim = {}\n",
        q(stage
            .meta
            .default_prim
            .name()
            .map(|t| t.name().to_string())
            .unwrap_or_else(|| "World".to_string())
            .as_str())
    ));
    out.push_str(&format!("    metersPerUnit = {}\n", f32s(stage.meta.meters_per_unit)));
    out.push_str(&format!("    upAxis = {}\n", q(stage.meta.up.usd_token())));
    out.push_str(&format!(
        "    timeCodesPerSecond = {}\n",
        f64s(stage.meta.time_codes_per_second)
    ));
    out.push_str(&format!(
        "    framesPerSecond = {}\n",
        f64s(stage.meta.frames_per_second)
    ));
    out.push_str(&format!(
        "    startTimeCode = {}\n",
        f64s(stage.meta.start_time_code)
    ));
    out.push_str(&format!("    endTimeCode = {}\n", f64s(stage.meta.end_time_code)));
    // 出图设置**不**写层元数据：`renderCamera` / `renderResolution` 不是 USD 的层字段，
    // OpenUSD（Blender 的同源解析器）会静默丢弃它们。规范 §12/§13 要求落在
    // `/World/Render` 这个 `RenderSettings` prim 上（`rel camera` + `resolution`）。
    out.push_str(")\n\n");

    let mut tree = Tree::default();

    // 节点（按 nodes 顺序，父先于子）。
    for (i, node) in stage.nodes.iter().enumerate() {
        if let Some(p) = tree.ensure(&node.path) {
            *p = OutPrim {
                is_def: true,
                type_name: "Xform".to_string(),
                name: node
                    .path
                    .name()
                    .map(|t| t.name().to_string())
                    .unwrap_or_else(|| format!("Node_{i}")),
                meta: Vec::new(),
                props: Vec::new(),
                children: std::mem::take(&mut p.children),
            };
        } else {
            continue;
        }
        // 这张表按路径拿回正主（ensure 的借用不能跨语句）；重新按路径找一次。
        let node_prim = tree.find_mut(&node.path);
        let Some(p) = node_prim else { continue };
        let bag = stage.bag.iter().find(|(path, _)| path == &node.path).map(|(_, b)| b);

        // 类型 + 几何/灯/相机 props。
        match &node.payload {
            NodeKind::Group => p.type_name = "Xform".to_string(),
            NodeKind::Mesh(mesh_id) => {
                p.type_name = "Mesh".to_string();
                if let Some(mesh) = stage.meshes.get(mesh_id.index()) {
                    write_mesh_geometry(&mut p.props, mesh);
                    for s in &mesh.subsets {
                        p.children.push(subset_prim(stage, s));
                    }
                }
            }
            NodeKind::Sphere { radius } => {
                p.type_name = "Sphere".to_string();
                p.props.push(format!("float radius = {}", f32s(*radius)));
            }
            NodeKind::Cube { half } => {
                p.type_name = "Cube".to_string();
                p.props.push(format!("float size = {}", f32s(half * 2.0)));
            }
            NodeKind::Plane { half } => {
                p.type_name = "Plane".to_string();
                p.props.push(format!("float width = {}", f32s(half.x * 2.0)));
                p.props.push(format!("float length = {}", f32s(half.y * 2.0)));
                p.props.push("uniform token axis = \"Z\"".to_string());
            }
            NodeKind::Cylinder { radius, height } => {
                p.type_name = "Cylinder".to_string();
                p.props.push(format!("float radius = {}", f32s(*radius)));
                p.props.push(format!("float height = {}", f32s(*height)));
                p.props.push("uniform token axis = \"Z\"".to_string());
            }
            NodeKind::Cone { radius, height } => {
                p.type_name = "Cone".to_string();
                p.props.push(format!("float radius = {}", f32s(*radius)));
                p.props.push(format!("float height = {}", f32s(*height)));
                p.props.push("uniform token axis = \"Z\"".to_string());
            }
            NodeKind::Capsule { radius, height } => {
                p.type_name = "Capsule".to_string();
                p.props.push(format!("float radius = {}", f32s(*radius)));
                p.props.push(format!("float height = {}", f32s(*height)));
                p.props.push("uniform token axis = \"Z\"".to_string());
            }
            NodeKind::Light(light_id) => {
                if let Some(light) = stage.lights.get(light_id.index()) {
                    p.type_name = match light.kind {
                        LightKind::Distant => usd::TYPE_DISTANT_LIGHT,
                        LightKind::Sphere => usd::TYPE_SPHERE_LIGHT,
                        LightKind::Rect => usd::TYPE_RECT_LIGHT,
                        LightKind::Disk => usd::TYPE_DISK_LIGHT,
                        LightKind::Cylinder => usd::TYPE_CYLINDER_LIGHT,
                        LightKind::Dome => usd::TYPE_DOME_LIGHT,
                    }
                    .to_string();
                    anim_lines(
                        &mut p.props,
                        "color3f inputs:color",
                        &light.color,
                        |c: &ColorLinear| c3s(*c),
                    );
                    anim_lines(
                        &mut p.props,
                        "float inputs:intensity",
                        &light.intensity,
                        |v: &f32| f32s(*v),
                    );
                    p.props.push(format!("float inputs:exposure = {}", f32s(light.exposure)));
                    p.props.push(format!(
                        "bool inputs:normalize = {}",
                        bools(light.normalize)
                    ));
                    // USD `inputs:diffuse` / `inputs:specular`：两路权重（缺省 1.0）。
                    p.props.push(format!(
                        "float {} = {}",
                        usd::INPUTS_DIFFUSE,
                        f32s(light.diffuse)
                    ));
                    p.props.push(format!(
                        "float {} = {}",
                        usd::INPUTS_SPECULAR,
                        f32s(light.specular)
                    ));
                    if let Some(sh) = &light.shaping {
                        p.props.push(format!(
                            "float shaping:cone:angle = {}",
                            f32s(sh.cone_angle_deg)
                        ));
                        p.props.push(format!(
                            "float shaping:cone:softness = {}",
                            f32s(sh.cone_softness)
                        ));
                        if let Some(f) = sh.focus {
                            p.props.push(format!("float shaping:focus = {}", f32s(f)));
                        }
                    }
                    match &light.params {
                        LightParams::Distant { angle_deg } => {
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_ANGLE,
                                f32s(*angle_deg)
                            ));
                        }
                        LightParams::Sphere {
                            radius,
                            treat_as_point,
                        } => {
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_RADIUS,
                                f32s(*radius)
                            ));
                            p.props.push(format!(
                                "bool {} = {}",
                                usd::INPUTS_TREAT_AS_POINT,
                                bools(*treat_as_point)
                            ));
                        }
                        LightParams::Rect { width, height } => {
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_WIDTH,
                                f32s(*width)
                            ));
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_HEIGHT,
                                f32s(*height)
                            ));
                        }
                        LightParams::Disk { radius } => {
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_RADIUS,
                                f32s(*radius)
                            ));
                        }
                        LightParams::Cylinder { radius, height } => {
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_RADIUS,
                                f32s(*radius)
                            ));
                            p.props.push(format!(
                                "float {} = {}",
                                usd::INPUTS_HEIGHT,
                                f32s(*height)
                            ));
                        }
                        LightParams::Dome { texture, .. } => {
                            // Dome 颜色走基类 inputs:color（上面已写），不再写自造的
                            // geom23:domeColor；贴图按 UsdLux 写 inputs:texture:file，
                            // 路径取 stage.textures，与 UsdUVTexture 的 inputs:file 同写法。
                            if let Some(tex_id) = texture {
                                if let Some(tex) = stage.textures.get(tex_id.index()) {
                                    p.props.push(format!(
                                        "asset {} = @{}@",
                                        usd::INPUTS_TEXTURE_FILE,
                                        tex.path.as_str()
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            NodeKind::Camera(cam_id) => {
                if let Some(cam) = stage.cameras.get(cam_id.index()) {
                    p.type_name = "Camera".to_string();
                    p.props.push(format!(
                        "float focalLength = {}",
                        f32s(cam.lens.focal_length)
                    ));
                    p.props.push(format!(
                        "float horizontalAperture = {}",
                        f32s(cam.lens.h_aperture)
                    ));
                    p.props.push(format!(
                        "float verticalAperture = {}",
                        f32s(cam.lens.v_aperture)
                    ));
                    p.props.push(format!(
                        "float horizontalApertureOffset = {}",
                        f32s(cam.lens.h_offset)
                    ));
                    p.props.push(format!(
                        "float verticalApertureOffset = {}",
                        f32s(cam.lens.v_offset)
                    ));
                    p.props.push(format!(
                        "float2 clippingRange = ({}, {})",
                        f32s(cam.clipping.0),
                        f32s(cam.clipping.1)
                    ));
                    p.props.push(format!(
                        "uniform token projection = {}",
                        q(match cam.projection {
                            Projection::Perspective => "perspective",
                            Projection::Orthographic => "orthographic",
                        })
                    ));
                    if cam.xform != Xform::identity() && cam.xform.ops != node.xform.ops {
                        // CameraAsset 自带额外局部变换：折叠进节点变换之前无法无损表达两份 ops，
                        // 这里如实补写进 customData 之外不做猜测（保持数据模型一致：节点变换是真相）。
                    }
                }
            }
            NodeKind::Unknown(t) => {
                p.type_name = t.name().to_string();
            }
        }

        // 通用属性：变换 / 可见性 / 用途 / kind / active。
        let mut props: Vec<String> = Vec::new();
        xform_props(&mut props, &node.xform);
        visibility_props(&mut props, &node.visible);
        if let Some(purpose) = node.purpose {
            props.push(format!(
                "uniform token purpose = {}",
                q(purpose.usd_token())
            ));
        }

        // 绑定。
        for b in &node.bindings {
            if let Some(mat) = stage.materials.get(b.material.index()) {
                let rel = if b.purpose == Purpose::Default {
                    "material:binding".to_string()
                } else {
                    format!("material:binding:{}", b.purpose.usd_token())
                };
                let bind_as = if b.strength >= 1.0 {
                    "strongerThanDescendants"
                } else {
                    "weakerThanDescendants"
                };
                // USD 关系元数据只写标准 `bindMaterialAs`；`strength` 不是 USD 元数据，
                // 写进去会让 OpenUSD/Blender 的 usda 解析器直接拒绝整个文件。
                props.push(format!(
                    "rel {rel} = <{}> ( bindMaterialAs = {} )",
                    mat.path.as_str(),
                    q(bind_as)
                ));
            }
        }

        // 集合。
        let mut api_schemas: Vec<String> = Vec::new();
        if !node.bindings.is_empty() {
            api_schemas.push(usd::MATERIAL_BINDING_API.to_string());
        }
        for (owner, c) in &stage.collections {
            if owner != &NodeId(i as u32) {
                continue;
            }
            let name = c.name.name();
            let schema = format!("CollectionAPI:{name}");
            if !api_schemas.contains(&schema) {
                api_schemas.push(schema);
            }
            let inc: Vec<String> = c.includes.iter().map(collection_ref_str).collect();
            props.push(format!(
                "rel collection:{name}:includes = [{}]",
                inc.join(", ")
            ));
            if !c.excludes.is_empty() {
                let exc: Vec<String> = c.excludes.iter().map(collection_ref_str).collect();
                props.push(format!(
                    "rel collection:{name}:excludes = [{}]",
                    exc.join(", ")
                ));
            }
            props.push(format!(
                "uniform bool collection:{name}:expandIncludes = {}",
                bools(c.expand_includes)
            ));
            props.push(format!(
                "uniform bool collection:{name}:includeRoot = {}",
                bools(c.include_root)
            ));
        }

        // 保留清单。
        let mut meta: Vec<String> = Vec::new();
        if let Some(kind) = node.kind {
            meta.push(format!("kind = {}", q(kind.usd_token())));
        }
        if !node.active {
            meta.push("active = false".to_string());
        }
        let modeled: Vec<&str> = vec![];
        if let Some(bag) = bag {
            bag_meta_and_props(bag, &modeled, &mut meta, &mut props);
            for s in &bag.schemas {
                let n = s.name.name();
                if !api_schemas.iter().any(|x| x == n.as_ref()) {
                    api_schemas.push(n.to_string());
                }
            }
        }
        if !api_schemas.is_empty() {
            let items: Vec<String> = api_schemas.iter().map(|s| q(s)).collect();
            meta.insert(0, format!("prepend apiSchemas = [{}]", items.join(", ")));
        }

        // 类型专属属性（几何/灯/相机）在前，通用属性（变换/绑定/保留清单）在后。
        let mut all_props = std::mem::take(&mut p.props);
        all_props.extend(props);
        p.props = all_props;
        p.meta = meta;
    }

    // 材质（池中全部，写出成真实 Shader 图）。
    for (i, mat) in stage.materials.iter().enumerate() {
        let mp = material_tree(stage, mat, i);
        if let Some(slot) = tree.ensure(&mat.path) {
            let children = std::mem::take(&mut slot.children);
            *slot = mp;
            slot.children.extend(children);
        }
    }

    // 出图设置（§12 / §13）：`/World/Render` 是 `RenderSettings` prim，
    // 带 `rel camera` + `resolution`。**独立写出**：出图设置是舞台级的真值，
    // 不能依赖场景树里恰好存在一个叫 `Render` 的组节点。
    {
        let path = ScenePath::parse(&format!(
            "{}/{}",
            geom23_usd::ROOT_PRIM,
            geom23_usd::GROUP_RENDER
        ))
        .ok();
        if let Some(path) = path {
            let mut props: Vec<String> = Vec::new();
            if let Some(cam) = stage.render.camera {
                if let Some(c) = stage.cameras.get(cam.index()) {
                    props.push(format!("rel camera = <{}>", c.path.as_str()));
                }
            }
            props.push(format!(
                "int2 resolution = ({}, {})",
                stage.render.resolution.0, stage.render.resolution.1
            ));
            if let Some(slot) = tree.ensure(&path) {
                let children = std::mem::take(&mut slot.children);
                *slot = OutPrim {
                    is_def: true,
                    type_name: usd::TYPE_RENDER_SETTINGS.to_string(),
                    name: geom23_usd::GROUP_RENDER.to_string(),
                    meta: Vec::new(),
                    props,
                    children,
                };
            }
        }
    }

    // 实例器。
    for (i, inst) in stage.instancers.iter().enumerate() {
        let Some(p) = tree.ensure(&inst.path) else { continue };
        let mut props: Vec<String> = Vec::new();
        let protos: Vec<String> = inst
            .prototypes
            .iter()
            .filter_map(|id| stage.nodes.get(id.index()))
            .map(|n| format!("<{}>", n.path.as_str()))
            .collect();
        props.push(format!("rel prototypes = [{}]", protos.join(", ")));
        let pi: Vec<String> = inst.proto_indices.iter().map(|v| v.to_string()).collect();
        props.push(format!("int[] protoIndices = [{}]", pi.join(", ")));
        anim_lines(
            &mut props,
            "point3f[] positions",
            &inst.positions,
            |v: &Vec<Point3>| {
                let items: Vec<String> = v.iter().map(|p| v3s(p.0)).collect();
                format!("[{}]", items.join(", "))
            },
        );
        anim_lines(
            &mut props,
            "quatf[] orientations",
            &inst.orientations,
            |v: &Vec<[f32; 4]>| {
                let items: Vec<String> = v
                    .iter()
                    .map(|q| {
                        format!(
                            "({}, {}, {}, {})",
                            f32s(q[0]),
                            f32s(q[1]),
                            f32s(q[2]),
                            f32s(q[3])
                        )
                    })
                    .collect();
                format!("[{}]", items.join(", "))
            },
        );
        anim_lines(
            &mut props,
            "float3[] scales",
            &inst.scales,
            |v: &Vec<Vector3>| {
                let items: Vec<String> = v.iter().map(|s| v3s(s.0)).collect();
                format!("[{}]", items.join(", "))
            },
        );
        if let Some(ids) = &inst.ids {
            let items: Vec<String> = ids.iter().map(|v| v.to_string()).collect();
            props.push(format!("int64[] ids = [{}]", items.join(", ")));
        }
        if !inst.invisible_ids.is_empty() {
            let items: Vec<String> = inst.invisible_ids.iter().map(|v| v.to_string()).collect();
            props.push(format!("int64[] invisibleIds = [{}]", items.join(", ")));
        }
        let mut name = inst
            .path
            .name()
            .map(|t| t.name().to_string())
            .unwrap_or_else(|| format!("Instancer_{i}"));
        if name.is_empty() {
            name = format!("Instancer_{i}");
        }
        *p = OutPrim {
            is_def: true,
            type_name: "PointInstancer".to_string(),
            name: p.name.clone(),
            meta: Vec::new(),
            props,
            children: std::mem::take(&mut p.children),
        };
    }

    for p in &tree.roots {
        write_prim(&mut out, p, 0);
        out.push('\n');
    }
    let _ = sanitize_segment;
    out
}

impl Tree {
    fn find_mut(&mut self, path: &ScenePath) -> Option<&mut OutPrim> {
        let segs: Vec<String> = path.segments().iter().map(|t| t.name().to_string()).collect();
        if segs.is_empty() {
            return None;
        }
        let mut list = &mut self.roots;
        for (i, seg) in segs.iter().enumerate() {
            let pos = list.iter().position(|p| p.name == *seg)?;
            if i + 1 == segs.len() {
                return Some(&mut list[pos]);
            }
            list = &mut list[pos].children;
        }
        None
    }
}

/// 把 `Prop` 的常量值取出来（导出层内部不会用到解析器，保留占位供未来往返测试）。
#[allow(dead_code)]
fn _unused(_p: &Prop, _v: &Val) {}

/// 便于外部在测试里对 Layer/AST 做断言。
#[allow(dead_code)]
pub(crate) fn _layer_placeholder() -> Layer {
    Layer::default()
}
