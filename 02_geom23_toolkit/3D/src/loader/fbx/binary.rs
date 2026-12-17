// USD 符合性待核：未过契约 §21 三闸
//! 是什么：FBX 二进制（7.x）导入：完整节点树解析（GlobalSettings 轴/单位 + Geometry + Material + Texture + Connections）。
//! 参数和返回：`import_binary(bytes, dir) -> Result<RawMesh, String>`。
//! 一般用法：按 FBX 二进制记录头（32/64 位偏移由版本 7500 分界）递归读节点，属性数组 `encoding==1` 走 zlib 解压；
//!   材料按 Connections（Geometry/Model ↔ Material ↔ Texture）关联，逐多边形材质走 `LayerElementMaterial`。
//! 用在案例：geom23-demo-model-io
//! 规范：FBX 属性命名与材质口径对齐 `UsdPreviewSurface`（§18）；数据贴图按线性解码，颜色贴图 sRGB→线性。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use geom23_core::codec::inflate;
use geom23_render::material::texture::Image as TextureImage;

use super::super::{
    MeshPart, RawMaterial, RawMesh, UpAxis, load_texture_file, load_texture_file_linear,
    texture_from_bytes, texture_from_bytes_linear,
};

/// FBX 二进制属性值（按类型码解码后的中立形态）。
enum Prop {
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    Raw(Vec<u8>),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
}

impl Prop {
    fn as_i64(&self) -> Option<i64> {
        match self {
            Prop::I16(v) => Some(*v as i64),
            Prop::I32(v) => Some(*v as i64),
            Prop::I64(v) => Some(*v),
            Prop::F32(v) => Some(*v as i64),
            Prop::F64(v) => Some(*v as i64),
            Prop::Bool(v) => Some(*v as i64),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Prop::F32(v) => Some(*v as f64),
            Prop::F64(v) => Some(*v),
            Prop::I16(v) => Some(*v as f64),
            Prop::I32(v) => Some(*v as f64),
            Prop::I64(v) => Some(*v as f64),
            Prop::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Prop::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_ints(&self) -> Option<&[i64]> {
        match self {
            Prop::Ints(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    fn as_floats(&self) -> Option<&[f64]> {
        match self {
            Prop::Floats(v) => Some(v.as_slice()),
            _ => None,
        }
    }
}

/// FBX 二进制节点：名字 + 属性 + 子节点。
struct Node {
    name: String,
    props: Vec<Prop>,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|n| n.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |n| n.name == name)
    }

    /// 深度优先找第一个同名后代（含直接子节点）。
    fn find(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    fn first_str(&self) -> Option<&str> {
        self.props.first().and_then(|p| p.as_str())
    }
}

/// 二进制读取游标。
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("FBX 二进制长度溢出")?;
        if end > self.bytes.len() {
            return Err("FBX 二进制越界".into());
        }
        let s = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn i16(&mut self) -> Result<i16, String> {
        let b = self.take(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    fn i64(&mut self) -> Result<i64, String> {
        Ok(self.u64()? as i64)
    }

    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_bits(self.u64()?))
    }

    fn string(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        let b = self.take(len)?;
        Ok(String::from_utf8_lossy(b).into_owned())
    }

    fn blob(&mut self) -> Result<Vec<u8>, String> {
        let len = self.u32()? as usize;
        Ok(self.take(len)?.to_vec())
    }
}

fn read_prop(r: &mut Reader) -> Result<Prop, String> {
    let code = r.u8()?;
    match code {
        b'Y' => Ok(Prop::I16(r.i16()?)),
        b'C' => Ok(Prop::Bool(r.u8()? != 0)),
        b'I' => Ok(Prop::I32(r.i32()?)),
        b'F' => Ok(Prop::F32(r.f32()?)),
        b'D' => Ok(Prop::F64(r.f64()?)),
        b'L' => Ok(Prop::I64(r.i64()?)),
        b'S' => Ok(Prop::Str(r.string()?)),
        b'R' => Ok(Prop::Raw(r.blob()?)),
        b'f' | b'd' | b'l' | b'i' | b'b' => {
            let count = r.u32()? as usize;
            let encoding = r.u32()?;
            let byte_len = r.u32()? as usize;
            let raw = r.take(byte_len)?;
            let width = match code {
                b'f' | b'i' => 4usize,
                b'd' | b'l' => 8,
                b'b' => 1,
                _ => unreachable!(),
            };
            let need = count
                .checked_mul(width)
                .ok_or("FBX 属性数组长度溢出")?;
            let data: Vec<u8> = if encoding == 0 {
                if raw.len() < need {
                    return Err("FBX 属性数组长度不足".into());
                }
                raw[..need].to_vec()
            } else if encoding == 1 {
                let out = inflate::inflate_zlib(raw, need)?;
                if out.len() < need {
                    return Err("FBX 属性数组解压长度不足".into());
                }
                out[..need].to_vec()
            } else {
                return Err(format!("不支持的 FBX 属性压缩编码 {encoding}"));
            };
            match code {
                b'f' => Ok(Prop::Floats(
                    data.chunks_exact(4)
                        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64)
                        .collect(),
                )),
                b'd' => Ok(Prop::Floats(
                    data.chunks_exact(8)
                        .map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
                        .collect(),
                )),
                b'l' => Ok(Prop::Ints(
                    data.chunks_exact(8)
                        .map(|c| i64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
                        .collect(),
                )),
                b'i' => Ok(Prop::Ints(
                    data.chunks_exact(4)
                        .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64)
                        .collect(),
                )),
                b'b' => Ok(Prop::Ints(data.iter().map(|&b| if b != 0 { 1 } else { 0 }).collect())),
                _ => unreachable!(),
            }
        }
        other => Err(format!("未知 FBX 属性类型码 0x{other:02X}")),
    }
}

/// 读一个节点记录；空记录（end_offset==0）返回 `None`。
fn read_node(r: &mut Reader, wide: bool, depth: usize) -> Result<Option<Node>, String> {
    if depth > 128 {
        return Err("FBX 二进制节点嵌套过深".into());
    }
    let end_offset = if wide {
        r.u64()?
    } else {
        r.u32()? as u64
    };
    let num_props = if wide {
        r.u64()?
    } else {
        r.u32()? as u64
    };
    let prop_len = if wide {
        r.u64()?
    } else {
        r.u32()? as u64
    };
    let name_len = r.u8()? as usize;
    if end_offset == 0 && num_props == 0 && prop_len == 0 && name_len == 0 {
        return Ok(None);
    }
    let name = String::from_utf8_lossy(r.take(name_len)?).into_owned();
    let prop_start = r.pos;
    let mut props = Vec::new();
    let count = usize::try_from(num_props).map_err(|_| "FBX 节点属性过多数")?;
    if count > 1_000_000 {
        return Err("FBX 节点属性过多数".into());
    }
    props.try_reserve(count).map_err(|_| "FBX 节点属性分配失败".to_string())?;
    for _ in 0..count {
        props.push(read_prop(r)?);
    }
    let consumed = r.pos - prop_start;
    if consumed as u64 != prop_len {
        // 部分写出器会补齐对齐字节；这里只要不越界就按实际读取位置继续。
        if consumed as u64 > prop_len {
            return Err("FBX 节点属性长度与记录不符".into());
        }
        let pad = (prop_len - consumed as u64) as usize;
        r.take(pad)?;
    }
    let end = end_offset as usize;
    if end > r.bytes.len() || end < r.pos {
        return Err("FBX 节点结束偏移越界".into());
    }
    let mut children = Vec::new();
    while r.pos < end {
        match read_node(r, wide, depth + 1)? {
            Some(n) => children.push(n),
            None => break,
        }
    }
    if r.pos > end {
        return Err("FBX 子节点越过父节点结束偏移".into());
    }
    if r.pos < end {
        r.pos = end; // 记录内允许对齐填充
    }
    Ok(Some(Node { name, props, children }))
}

/// 连接记录：`C: kind, child, parent[, property]`。
struct Conn {
    kind: String,
    child: i64,
    parent: i64,
    prop: String,
}

/// 贴图节点：外部文件名或内嵌 `Video.Content` 字节。
struct FbxTexture {
    file: Option<String>,
    content: Option<Vec<u8>>,
}

fn normalize_fbx_path(p: &str) -> String {
    p.replace('\\', "/")
}

/// 从 GlobalSettings 读 `UpAxis`（0=X、1=Y、2=Z）与 `UnitScaleFactor`（1 单位 = factor 厘米）。
fn parse_binary_globals(doc: &Node) -> (UpAxis, f32) {
    let mut up = UpAxis::Y;
    let mut unit_scale = 1.0f32;
    let Some(gs) = doc.child("GlobalSettings") else {
        return (up, unit_scale);
    };
    let Some(p70) = gs.child("Properties70") else {
        return (up, unit_scale);
    };
    for p in p70.children_named("P") {
        let Some(name) = p.props.first().and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(v) = p.props.get(4).and_then(|v| v.as_f64()) else {
            continue;
        };
        match name {
            "UpAxis" => {
                up = match v.round() as i64 {
                    0 => UpAxis::X,
                    2 => UpAxis::Z,
                    _ => UpAxis::Y,
                };
            }
            "UnitScaleFactor" => {
                // UnitScaleFactor=100 → 1 单位 = 100cm = 1m；缺省 1 表示源是厘米，缩到米。
                unit_scale = (v as f32) / 100.0;
            }
            _ => {}
        }
    }
    (up, unit_scale)
}

fn parse_binary_material(node: &Node) -> (i64, RawMaterial) {
    let id = node.props.first().and_then(|p| p.as_i64()).unwrap_or(0);
    let raw_name = node.props.get(1).and_then(|p| p.as_str()).unwrap_or("material");
    let name = raw_name.strip_prefix("Material::").unwrap_or(raw_name);
    let mut m = RawMaterial {
        name: if name.is_empty() { "material".into() } else { name.to_owned() },
        ..RawMaterial::default()
    };
    if let Some(p70) = node.child("Properties70") {
        for p in p70.children_named("P") {
            let Some(pname) = p.props.first().and_then(|v| v.as_str()) else {
                continue;
            };
            match pname {
                "DiffuseColor" => {
                    if let (Some(r), Some(g), Some(b)) = (
                        p.props.get(4).and_then(|v| v.as_f64()),
                        p.props.get(5).and_then(|v| v.as_f64()),
                        p.props.get(6).and_then(|v| v.as_f64()),
                    ) {
                        m.diffuse_color[0] = (r as f32).clamp(0.0, 1.0);
                        m.diffuse_color[1] = (g as f32).clamp(0.0, 1.0);
                        m.diffuse_color[2] = (b as f32).clamp(0.0, 1.0);
                    }
                }
                "TransparencyFactor" => {
                    if let Some(v) = p.props.get(4).and_then(|v| v.as_f64()) {
                        m.diffuse_color[3] = (1.0 - v as f32).clamp(0.0, 1.0);
                    }
                }
                "Opacity" => {
                    if let Some(v) = p.props.get(4).and_then(|v| v.as_f64()) {
                        m.diffuse_color[3] = (v as f32).clamp(0.0, 1.0);
                    }
                }
                "Shininess" => {
                    if let Some(v) = p.props.get(4).and_then(|v| v.as_f64()) {
                        // 0..100 的老 FBX Phong 指数：只作粗糙度兜底。
                        m.roughness = (1.0 - (v as f32 / 100.0).sqrt()).clamp(0.04, 1.0);
                    }
                }
                "EmissiveColor" => {
                    if let (Some(r), Some(g), Some(b)) = (
                        p.props.get(4).and_then(|v| v.as_f64()),
                        p.props.get(5).and_then(|v| v.as_f64()),
                        p.props.get(6).and_then(|v| v.as_f64()),
                    ) {
                        m.emissive_color = [r as f32, g as f32, b as f32];
                    }
                }
                _ => {}
            }
        }
    }
    (id, m)
}

fn parse_binary_texture(node: &Node) -> (i64, FbxTexture) {
    let id = node.props.first().and_then(|p| p.as_i64()).unwrap_or(0);
    let rel = node
        .child("RelativeFilename")
        .and_then(|n| n.first_str())
        .map(normalize_fbx_path);
    let abs = node
        .child("FileName")
        .and_then(|n| n.first_str())
        .map(normalize_fbx_path);
    let content = node
        .find("Content")
        .and_then(|n| {
            n.props.iter().find_map(|p| match p {
                Prop::Raw(b) => Some(b.clone()),
                _ => None,
            })
        });
    (
        id,
        FbxTexture {
            file: rel.or(abs),
            content,
        },
    )
}

fn load_fbx_texture(tex: &FbxTexture, dir: &Path, linear: bool) -> Option<Arc<TextureImage>> {
    if let Some(bytes) = &tex.content {
        let decoded = if linear {
            texture_from_bytes_linear(bytes)
        } else {
            texture_from_bytes(bytes)
        };
        if let Ok(t) = decoded {
            return Some(t);
        }
    }
    let file = tex.file.as_ref()?;
    let mut candidates = Vec::new();
    candidates.push(dir.join(file));
    if let Some(base) = Path::new(file).file_name() {
        candidates.push(dir.join(base));
    }
    candidates.push(Path::new(file).to_path_buf());
    for path in candidates {
        let loaded = if linear {
            load_texture_file_linear(&path)
        } else {
            load_texture_file(&path)
        };
        if loaded.is_some() {
            return loaded;
        }
    }
    None
}

/// 把法线层解成逐角法线（`ByVertice` / `ByPolygonVertex` × `Direct` / `IndexToDirect`）。
fn layer_normals(
    layer: Option<&Node>,
    corners_pos: &[u32],
    vertex_count: usize,
    corner_count: usize,
) -> Vec<Option<[f32; 3]>> {
    let Some(layer) = layer else {
        return vec![None; corner_count];
    };
    let mapping = layer
        .child("MappingInformationType")
        .and_then(|n| n.first_str())
        .unwrap_or("ByPolygonVertex");
    let values: Vec<[f32; 3]> = layer
        .child("Normals")
        .and_then(|n| n.props.first())
        .and_then(|p| p.as_floats())
        .map(|v| {
            v.chunks_exact(3)
                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
                .collect()
        })
        .unwrap_or_default();
    if let Some(idx) = layer
        .child("NormalsIndex")
        .and_then(|n| n.props.first())
        .and_then(|p| p.as_ints())
        .filter(|v| v.len() == corner_count)
    {
        return idx
            .iter()
            .map(|&k| values.get(k.max(0) as usize).copied())
            .collect();
    }
    let by_vertex = mapping.eq_ignore_ascii_case("ByVertice")
        || mapping.eq_ignore_ascii_case("ByVertex");
    if by_vertex {
        if values.len() == vertex_count {
            corners_pos
                .iter()
                .map(|&p| values.get(p as usize).copied())
                .collect()
        } else {
            vec![None; corner_count]
        }
    } else if values.len() >= corner_count {
        (0..corner_count).map(|k| values.get(k).copied()).collect()
    } else {
        vec![None; corner_count]
    }
}

/// 把 UV 层解成逐角 UV（口径同 [`layer_normals`]）。
fn layer_uvs(
    layer: Option<&Node>,
    corners_pos: &[u32],
    vertex_count: usize,
    corner_count: usize,
) -> Vec<Option<[f32; 2]>> {
    let Some(layer) = layer else {
        return vec![None; corner_count];
    };
    let mapping = layer
        .child("MappingInformationType")
        .and_then(|n| n.first_str())
        .unwrap_or("ByPolygonVertex");
    let values: Vec<[f32; 2]> = layer
        .child("UV")
        .and_then(|n| n.props.first())
        .and_then(|p| p.as_floats())
        .map(|v| {
            v.chunks_exact(2)
                .map(|c| [c[0] as f32, c[1] as f32])
                .collect()
        })
        .unwrap_or_default();
    if let Some(idx) = layer
        .child("UVIndex")
        .and_then(|n| n.props.first())
        .and_then(|p| p.as_ints())
        .filter(|v| v.len() == corner_count)
    {
        return idx
            .iter()
            .map(|&k| values.get(k.max(0) as usize).copied())
            .collect();
    }
    let by_vertex = mapping.eq_ignore_ascii_case("ByVertice")
        || mapping.eq_ignore_ascii_case("ByVertex");
    if by_vertex {
        if values.len() == vertex_count {
            corners_pos
                .iter()
                .map(|&p| values.get(p as usize).copied())
                .collect()
        } else {
            vec![None; corner_count]
        }
    } else if values.len() >= corner_count {
        (0..corner_count).map(|k| values.get(k).copied()).collect()
    } else {
        vec![None; corner_count]
    }
}

/// 逐多边形材质下标（`LayerElementMaterial.Materials`，`ByPolygon` / `AllSame`）。
fn layer_polygon_materials(layer: Option<&Node>, poly_count: usize) -> Vec<usize> {
    let Some(layer) = layer else {
        return vec![0; poly_count];
    };
    let mapping = layer
        .child("MappingInformationType")
        .and_then(|n| n.first_str())
        .unwrap_or("ByPolygon");
    let mats: Vec<usize> = layer
        .child("Materials")
        .and_then(|n| n.props.first())
        .and_then(|p| p.as_ints())
        .map(|v| v.iter().map(|&x| x.max(0) as usize).collect())
        .unwrap_or_default();
    if mapping.eq_ignore_ascii_case("AllSame") {
        vec![mats.first().copied().unwrap_or(0); poly_count]
    } else if mats.len() == poly_count {
        mats
    } else {
        vec![0; poly_count]
    }
}

/// 解析二进制 FBX，输出格式中立网格（含 GlobalSettings 轴/单位、材质、贴图、逐多边形材质）。
pub(super) fn import_binary(bytes: &[u8], dir: &Path) -> Result<RawMesh, String> {
    if bytes.len() < 27 || !bytes.starts_with(b"Kaydara FBX Binary") {
        return Err("不是 FBX 二进制文件".into());
    }
    let version = u32::from_le_bytes([bytes[23], bytes[24], bytes[25], bytes[26]]);
    let wide = version >= 7500;
    let mut r = Reader { bytes, pos: 27 };
    let mut roots = Vec::new();
    while r.pos + 1 < bytes.len() {
        match read_node(&mut r, wide, 0)? {
            Some(n) => roots.push(n),
            None => break,
        }
    }
    let doc = Node {
        name: String::new(),
        props: Vec::new(),
        children: roots,
    };

    let (up_axis, unit_scale) = parse_binary_globals(&doc);

    // 顶层 Objects / Connections。
    let objects = doc.child("Objects");
    let connections_node = doc.child("Connections");

    let mut mat_ids_in_order: Vec<i64> = Vec::new();
    let mut mat_by_id: HashMap<i64, RawMaterial> = HashMap::new();
    let mut tex_by_id: HashMap<i64, FbxTexture> = HashMap::new();
    let mut geometries: Vec<(i64, &Node)> = Vec::new();
    if let Some(objects) = objects {
        for n in &objects.children {
            match n.name.as_str() {
                "Material" => {
                    let (id, m) = parse_binary_material(n);
                    mat_by_id.insert(id, m);
                    mat_ids_in_order.push(id);
                }
                "Texture" => {
                    let (id, t) = parse_binary_texture(n);
                    tex_by_id.insert(id, t);
                }
                "Geometry" => {
                    let id = n.props.first().and_then(|p| p.as_i64()).unwrap_or(0);
                    geometries.push((id, n));
                }
                _ => {}
            }
        }
    }
    if geometries.is_empty() {
        return Err("FBX 二进制里没有 Geometry".into());
    }

    let mut connections: Vec<Conn> = Vec::new();
    if let Some(cn) = connections_node {
        for c in cn.children_named("C") {
            let Some(kind) = c.props.first().and_then(|p| p.as_str()) else {
                continue;
            };
            let Some(child) = c.props.get(1).and_then(|p| p.as_i64()) else {
                continue;
            };
            let Some(parent) = c.props.get(2).and_then(|p| p.as_i64()) else {
                continue;
            };
            let prop = c
                .props
                .get(3)
                .and_then(|p| p.as_str())
                .unwrap_or("")
                .to_owned();
            connections.push(Conn {
                kind: kind.to_owned(),
                child,
                parent,
                prop,
            });
        }
    }

    // 贴图 → 材质（OP 连接，按属性槽位归位）。
    for conn in connections.iter().filter(|c| c.kind == "OP") {
        let Some(tex) = tex_by_id.get(&conn.child) else {
            continue;
        };
        let Some(mat) = mat_by_id.get_mut(&conn.parent) else {
            continue;
        };
        match conn.prop.as_str() {
            "DiffuseColor" | "Diffuse" => {
                if mat.diffuse_color_texture.is_none() {
                    mat.diffuse_color_texture = load_fbx_texture(tex, dir, false);
                }
            }
            "NormalMap" => {
                if mat.normal_texture.is_none() {
                    mat.normal_texture = load_fbx_texture(tex, dir, true);
                }
            }
            "EmissiveColor" => {
                if mat.emissive_texture.is_none() {
                    mat.emissive_texture = load_fbx_texture(tex, dir, false);
                }
            }
            _ => {}
        }
    }

    let mat_id_set: HashSet<i64> = mat_ids_in_order.iter().copied().collect();
    let mut raw = RawMesh {
        name: "fbx".into(),
        up_axis,
        ..RawMesh::default()
    };
    let mut fbx_mat_to_raw: HashMap<i64, usize> = HashMap::new();
    let mut default_raw_mat: Option<usize> = None;

    for (gid, geom) in &geometries {
        // Geometry 顶点数组（double / float 均可）。
        let Some(vertices) = geom
            .child("Vertices")
            .and_then(|n| n.props.first())
            .and_then(|p| p.as_floats())
        else {
            return Err("FBX 二进制 Geometry 缺 Vertices".into());
        };
        let positions: Vec<[f32; 3]> = vertices
            .chunks_exact(3)
            .map(|c| {
                [
                    c[0] as f32 * unit_scale,
                    c[1] as f32 * unit_scale,
                    c[2] as f32 * unit_scale,
                ]
            })
            .collect();
        let Some(idata) = geom
            .child("PolygonVertexIndex")
            .and_then(|n| n.props.first())
            .and_then(|p| p.as_ints())
        else {
            return Err("FBX 二进制 Geometry 缺 PolygonVertexIndex".into());
        };
        let mut polys: Vec<Vec<u32>> = Vec::new();
        let mut poly: Vec<u32> = Vec::new();
        for &v in idata {
            if v < 0 {
                poly.push((-(v + 1)) as u32);
                polys.push(std::mem::take(&mut poly));
            } else {
                poly.push(v as u32);
            }
        }
        let corners_pos: Vec<u32> = polys.iter().flatten().copied().collect();
        let corner_count = corners_pos.len();
        let vertex_count = positions.len();

        let corner_normals = layer_normals(
            geom.child("LayerElementNormal"),
            &corners_pos,
            vertex_count,
            corner_count,
        );
        let corner_uv = layer_uvs(
            geom.child("LayerElementUV"),
            &corners_pos,
            vertex_count,
            corner_count,
        );
        let local_poly_mats = layer_polygon_materials(geom.child("LayerElementMaterial"), polys.len());

        // 当前 Geometry 连接到的材质（标准 FBX：Geometry→Model、Material→Model；
        // 也兼容直接连到 Geometry 的写法），找不到则退回全部材质。
        let model_ids: Vec<i64> = connections
            .iter()
            .filter(|c| c.kind == "OO" && c.child == *gid)
            .map(|c| c.parent)
            .collect();
        let mut connected_ids: Vec<i64> = Vec::new();
        for c in connections.iter().filter(|c| c.kind == "OO") {
            if mat_id_set.contains(&c.child)
                && (c.parent == *gid || model_ids.contains(&c.parent))
                && !connected_ids.contains(&c.child)
            {
                connected_ids.push(c.child);
            }
        }
        if connected_ids.is_empty() {
            connected_ids = mat_ids_in_order.clone();
        }
        let mut local_to_raw: Vec<usize> = Vec::with_capacity(connected_ids.len());
        for mid in &connected_ids {
            let idx = if let Some(&idx) = fbx_mat_to_raw.get(mid) {
                idx
            } else {
                let m = mat_by_id.get(mid).cloned().unwrap_or_default();
                let idx = raw.add_material(m);
                fbx_mat_to_raw.insert(*mid, idx);
                idx
            };
            local_to_raw.push(idx);
        }
        if local_to_raw.is_empty() {
            let d = *default_raw_mat.get_or_insert_with(|| raw.add_material(RawMaterial::default()));
            local_to_raw.push(d);
        }
        let poly_mats: Vec<usize> = local_poly_mats
            .iter()
            .map(|&k| {
                local_to_raw
                    .get(k)
                    .copied()
                    .unwrap_or(local_to_raw[0])
            })
            .collect();

        let mut key_map: HashMap<(u32, u64, u64), u32> = HashMap::new();
        let mut corner = 0usize;
        for (pi, p) in polys.iter().enumerate() {
            let mat = poly_mats.get(pi).copied().unwrap_or(local_to_raw[0]);
            let mut local: Vec<u32> = Vec::with_capacity(p.len());
            for k in 0..p.len() {
                let vi = p[k];
                let uv = corner_uv.get(corner + k).copied().flatten();
                let nrm = corner_normals.get(corner + k).copied().flatten();
                let uv_bits = uv
                    .map(|u| (u[0].to_bits() as u64) << 32 | u[1].to_bits() as u64)
                    .unwrap_or(0);
                let nrm_bits = nrm
                    .map(|n| (n[0].to_bits() as u64) << 32 | n[1].to_bits() as u64)
                    .unwrap_or(0);
                let key = (vi, uv_bits, nrm_bits);
                let id = if let Some(&id) = key_map.get(&key) {
                    id
                } else {
                    let id = raw.positions.len() as u32;
                    key_map.insert(key, id);
                    raw.positions
                        .push(positions.get(vi as usize).copied().unwrap_or([0.0; 3]));
                    raw.uvs.push(uv.unwrap_or([0.0; 2]));
                    raw.normals.push(nrm.unwrap_or([0.0; 3]));
                    id
                };
                local.push(id);
            }
            corner += p.len();
            for t in 1..local.len().saturating_sub(1) {
                let tri = [local[0], local[t], local[t + 1]];
                if let Some(last) = raw.parts.last_mut()
                    && last.material == mat
                    && last.index_start + last.index_count == raw.indices.len()
                {
                    last.index_count += 3;
                } else {
                    raw.parts.push(MeshPart {
                        index_start: raw.indices.len(),
                        index_count: 3,
                        material: mat,
                    });
                }
                raw.indices.extend_from_slice(&tri);
            }
        }
    }

    if raw.materials.is_empty() {
        raw.materials.push(RawMaterial::default());
    }
    if raw.parts.is_empty() {
        raw.parts.push(MeshPart {
            index_start: 0,
            index_count: raw.indices.len(),
            material: 0,
        });
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用 FBX 节点树（节点记录 32 位偏移，对应版本 7400）。
    struct TNode {
        name: &'static str,
        props: Vec<Vec<u8>>,
        children: Vec<TNode>,
    }

    fn t(name: &'static str, props: Vec<Vec<u8>>, children: Vec<TNode>) -> TNode {
        TNode { name, props, children }
    }

    fn prop_str(s: &str) -> Vec<u8> {
        let mut o = vec![b'S'];
        o.extend_from_slice(&(s.len() as u32).to_le_bytes());
        o.extend_from_slice(s.as_bytes());
        o
    }

    fn prop_i32(v: i32) -> Vec<u8> {
        let mut o = vec![b'I'];
        o.extend_from_slice(&v.to_le_bytes());
        o
    }

    fn prop_i64(v: i64) -> Vec<u8> {
        let mut o = vec![b'L'];
        o.extend_from_slice(&v.to_le_bytes());
        o
    }

    fn prop_f64(v: f64) -> Vec<u8> {
        let mut o = vec![b'D'];
        o.extend_from_slice(&v.to_le_bytes());
        o
    }

    fn array_prop(code: u8, count: usize, encoding: u32, data: &[u8]) -> Vec<u8> {
        let mut o = vec![code];
        o.extend_from_slice(&(count as u32).to_le_bytes());
        o.extend_from_slice(&encoding.to_le_bytes());
        o.extend_from_slice(&(data.len() as u32).to_le_bytes());
        o.extend_from_slice(data);
        o
    }

    fn prop_i32_array(vals: &[i32]) -> Vec<u8> {
        let mut raw = Vec::with_capacity(vals.len() * 4);
        for &v in vals {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        array_prop(b'i', vals.len(), 0, &raw)
    }

    fn prop_f64_array(vals: &[f64], compressed: bool) -> Vec<u8> {
        let mut raw = Vec::with_capacity(vals.len() * 8);
        for &v in vals {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        if compressed {
            let data = zlib_stored(&raw);
            array_prop(b'd', vals.len(), 1, &data)
        } else {
            array_prop(b'd', vals.len(), 0, &raw)
        }
    }

    /// 合法 zlib 流：只含一个 stored（未压缩）deflate 块，用来测 `encoding==1` 解压分支。
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01, 0x01];
        let len = data.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(data);
        let (mut a, mut b) = (1u32, 0u32);
        for &x in data {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }

    fn p_node(name: &str, ty: &str, label: &str, flags: &str, values: Vec<Vec<u8>>) -> TNode {
        let mut props = vec![
            prop_str(name),
            prop_str(ty),
            prop_str(label),
            prop_str(flags),
        ];
        props.extend(values);
        t("P", props, vec![])
    }

    fn p_int(name: &str, v: i32) -> TNode {
        p_node(name, "int", "Integer", "", vec![prop_i32(v)])
    }

    fn p_f64(name: &str, v: f64) -> TNode {
        p_node(name, "double", "Number", "", vec![prop_f64(v)])
    }

    fn p_color(name: &str, rgb: [f64; 3]) -> TNode {
        p_node(
            name,
            "Color",
            "",
            "A",
            vec![prop_f64(rgb[0]), prop_f64(rgb[1]), prop_f64(rgb[2])],
        )
    }

    fn p70(props: Vec<TNode>) -> TNode {
        t("Properties70", vec![], props)
    }

    fn conn(kind: &str, child: i64, parent: i64, prop: Option<&str>) -> TNode {
        let mut props = vec![prop_str(kind), prop_i64(child), prop_i64(parent)];
        if let Some(p) = prop {
            props.push(prop_str(p));
        }
        t("C", props, vec![])
    }

    fn emit(out: &mut Vec<u8>, n: &TNode) {
        let start = out.len();
        out.extend_from_slice(&[0u8; 12]); // end_offset / num_props / prop_len 占位
        out.push(n.name.len() as u8);
        out.extend_from_slice(n.name.as_bytes());
        let prop_len: usize = n.props.iter().map(|p| p.len()).sum();
        for p in &n.props {
            out.extend_from_slice(p);
        }
        for c in &n.children {
            emit(out, c);
        }
        if !n.children.is_empty() {
            out.extend_from_slice(&[0u8; 13]); // 子节点结束的空记录
        }
        let end = out.len() as u32;
        out[start..start + 4].copy_from_slice(&end.to_le_bytes());
        out[start + 4..start + 8].copy_from_slice(&(n.props.len() as u32).to_le_bytes());
        out[start + 8..start + 12].copy_from_slice(&(prop_len as u32).to_le_bytes());
    }

    /// 最小二进制 FBX 7.4：Z-up、厘米单位、两材质、两多边形、贴图连到 paint。
    fn build_test_fbx(compressed_vertices: bool) -> Vec<u8> {
        let global = t(
            "GlobalSettings",
            vec![],
            vec![p70(vec![
                p_int("UpAxis", 2),
                p_f64("UnitScaleFactor", 1.0),
            ])],
        );
        let geom = t(
            "Geometry",
            vec![prop_i64(100), prop_str("Geometry::bin"), prop_str("Mesh")],
            vec![
                t(
                    "Vertices",
                    vec![prop_f64_array(
                        &[
                            0.0, 0.0, 0.0, //
                            100.0, 0.0, 0.0, //
                            100.0, 100.0, 0.0, //
                            0.0, 100.0, 0.0,
                        ],
                        compressed_vertices,
                    )],
                    vec![],
                ),
                t(
                    "PolygonVertexIndex",
                    vec![prop_i32_array(&[0, 1, -3, 0, 2, -4])],
                    vec![],
                ),
                t(
                    "LayerElementNormal",
                    vec![],
                    vec![
                        t("MappingInformationType", vec![prop_str("ByVertice")], vec![]),
                        t("ReferenceInformationType", vec![prop_str("Direct")], vec![]),
                        t(
                            "Normals",
                            vec![prop_f64_array(
                                &[
                                    0.0, 0.0, 1.0, 0.0, 0.0, 1.0, //
                                    0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
                                ],
                                false,
                            )],
                            vec![],
                        ),
                    ],
                ),
                t(
                    "LayerElementUV",
                    vec![],
                    vec![
                        t("MappingInformationType", vec![prop_str("ByVertice")], vec![]),
                        t("ReferenceInformationType", vec![prop_str("Direct")], vec![]),
                        t(
                            "UV",
                            vec![prop_f64_array(
                                &[
                                    0.0, 0.0, 1.0, 0.0, //
                                    1.0, 1.0, 0.0, 1.0,
                                ],
                                false,
                            )],
                            vec![],
                        ),
                    ],
                ),
                t(
                    "LayerElementMaterial",
                    vec![],
                    vec![
                        t(
                            "MappingInformationType",
                            vec![prop_str("ByPolygon")],
                            vec![],
                        ),
                        t(
                            "ReferenceInformationType",
                            vec![prop_str("IndexToDirect")],
                            vec![],
                        ),
                        t("Materials", vec![prop_i32_array(&[0, 1])], vec![]),
                    ],
                ),
            ],
        );
        let paint = t(
            "Material",
            vec![prop_i64(1000), prop_str("Material::paint"), prop_str("")],
            vec![p70(vec![
                p_color("DiffuseColor", [0.2, 0.4, 0.6]),
                p_f64("Opacity", 0.5),
                p_f64("Shininess", 64.0),
            ])],
        );
        let metal = t(
            "Material",
            vec![prop_i64(1001), prop_str("Material::metal"), prop_str("")],
            vec![p70(vec![p_color("DiffuseColor", [0.9, 0.9, 0.9])])],
        );
        let model = t(
            "Model",
            vec![prop_i64(200), prop_str("Model::bin"), prop_str("Mesh")],
            vec![],
        );
        let texture = t(
            "Texture",
            vec![prop_i64(2000), prop_str("Texture::tex"), prop_str("")],
            vec![
                t("RelativeFilename", vec![prop_str("tex.png")], vec![]),
                t("FileName", vec![prop_str("tex.png")], vec![]),
            ],
        );
        let objects = t(
            "Objects",
            vec![],
            vec![geom, paint, metal, model, texture],
        );
        let connections = t(
            "Connections",
            vec![],
            vec![
                conn("OO", 100, 200, None),
                conn("OO", 200, 0, None),
                conn("OO", 1000, 200, None),
                conn("OO", 1001, 200, None),
                conn("OP", 2000, 1000, Some("DiffuseColor")),
            ],
        );

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"Kaydara FBX Binary  \x00\x1a\x00");
        bytes.extend_from_slice(&7400u32.to_le_bytes());
        emit(&mut bytes, &global);
        emit(&mut bytes, &objects);
        emit(&mut bytes, &connections);
        bytes.extend_from_slice(&[0u8; 13]); // 顶层结束记录
        bytes
    }

    #[test]
    fn binary_reads_globals_materials_textures_and_connections() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_fbx_bin_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = crate::loader::tests_support::tiny_red_png();
        std::fs::write(dir.join("tex.png"), png).unwrap();

        for compressed in [false, true] {
            let bytes = build_test_fbx(compressed);
            let path = dir.join(if compressed { "packed.fbx" } else { "plain.fbx" });
            std::fs::write(&path, &bytes).unwrap();
            let raw = super::super::import::import(&path).unwrap();

            // 轴与单位来自 GlobalSettings（不再是默认值）。
            assert_eq!(raw.up_axis, UpAxis::Z, "二进制应读 GlobalSettings.UpAxis");
            assert_eq!(raw.positions.len(), 4);
            assert!(
                (raw.positions[1][0] - 1.0).abs() < 1e-5,
                "UnitScaleFactor=1（厘米）的 100 单位应归到 1 米：{:?}",
                raw.positions[1]
            );

            // 几何：两多边形两三角，按 LayerElementMaterial 切成两段。
            assert_eq!(raw.indices.len(), 6);
            assert_eq!(raw.parts.len(), 2, "逐多边形材质应切成两段");
            assert_eq!(raw.parts[0].material, 0);
            assert_eq!(raw.parts[1].material, 1);
            assert!((raw.normals[0][2] - 1.0).abs() < 1e-6, "法线层应读回");
            assert!((raw.uvs[1][0] - 1.0).abs() < 1e-6, "UV 层应读回");

            // 材质：读 Properties70 的 DiffuseColor / Opacity，并经 Connections 取到材质与贴图。
            assert_eq!(raw.materials.len(), 2);
            assert_eq!(raw.materials[0].name, "paint");
            assert!((raw.materials[0].diffuse_color[0] - 0.2).abs() < 1e-5);
            assert!((raw.materials[0].diffuse_color[2] - 0.6).abs() < 1e-5);
            assert!((raw.materials[0].diffuse_color[3] - 0.5).abs() < 1e-5);
            assert!(
                raw.materials[0].diffuse_color_texture.is_some(),
                "二进制 Texture + Connections 应关联到 paint 的基色贴图"
            );
            assert_eq!(raw.materials[1].name, "metal");
            assert!((raw.materials[1].diffuse_color[0] - 0.9).abs() < 1e-5);
            assert!(raw.materials[1].diffuse_color_texture.is_none());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
