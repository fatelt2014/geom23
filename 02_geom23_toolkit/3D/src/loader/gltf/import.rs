// USD 符合性待核：未过契约 §21 三闸
//! 是什么：glTF 2.0 导入：.gltf（外链 .bin / data URI）与 .glb 容器，读场景节点层级、多 primitive、
//!   PBR 材质（基色 / 法线 / 遮蔽 / 自发光 / KHR_materials_clearcoat / KHR_materials_emissive_strength）与贴图。
//! 参数和返回：import(path) -> Result<RawMesh, String>。
//! 一般用法：按场景根节点递归摊平（节点 matrix 或 TRS 变换作用到顶点、逆转置矩阵作用到法线）；每个三角形 primitive 追加顶点并记一条 MeshPart；只支持 FLOAT 顶点分量与 8/16/32 位索引。
//! 用在案例：geom23-demo-model-io
// 2026-12-15 20:50 扩展：节点层级 / 多 primitive / 材质（baseColorFactor / metallic / roughness / baseColorTexture）。
// 2026-12-16 补：normalTexture / occlusionTexture / emissiveTexture / KHR_materials_clearcoat / KHR_materials_emissive_strength
//   → 中立层对应槽位（数据贴图按线性解码，颜色贴图按 sRGB→线性）。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use geom23_core::codec::base64;
use geom23_core::json::{parse, value::Value};
use geom23_core::math::{Mat3, Mat4, Quat, Vec3};
use geom23_render::material::texture::Image as TextureImage;

use super::super::{
    MeshPart, RawMaterial, RawMesh, texture_from_bytes, texture_from_bytes_linear,
};

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"（小端：0x42='B' 0x49='I' 0x4E='N'）

/// 读取（JSON 文本, BIN 字节）二元组：.glb 解容器，.gltf 取第一个 buffer（外链或 data URI）。
fn load_document(path: &Path) -> Result<(String, Vec<u8>), String> {
    let bytes = fs::read(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
    if bytes.len() >= 12 && u32::from_le_bytes(bytes[0..4].try_into().unwrap()) == GLB_MAGIC {
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if version != 2 {
            return Err(format!("GLB 版本 {version} 不支持（要 2）"));
        }
        let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if total > bytes.len() {
            return Err("GLB 声明长度超过文件".into());
        }
        let mut off = 12usize;
        let mut json = String::new();
        let mut bin = Vec::new();
        while off + 8 <= total {
            let len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
            let kind = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
            off += 8;
            if off + len > total {
                return Err("GLB chunk 越界".into());
            }
            match kind {
                CHUNK_JSON => {
                    json = String::from_utf8(bytes[off..off + len].to_vec())
                        .map_err(|e| format!("GLB JSON 非 UTF-8：{e}"))?;
                }
                CHUNK_BIN => bin.extend_from_slice(&bytes[off..off + len]),
                _ => {} // 未知 chunk 跳过（extensions 用）。
            }
            off += len;
        }
        return Ok((json, bin));
    }
    let json = String::from_utf8(bytes).map_err(|e| format!(".gltf 非 UTF-8：{e}"))?;
    let root = parse::parse(&json).map_err(|e| format!("glTF JSON 解析失败：{e}"))?;
    let mut bin = Vec::new();
    if let Some(buffers) = root.get("buffers").and_then(|v| v.as_arr()) {
        if let Some(buffer) = buffers.first() {
            if let Some(uri) = buffer.get("uri").and_then(|v| v.as_str()) {
                bin = load_uri(uri, path)?;
            }
        }
    }
    Ok((json, bin))
}

/// data URI（base64）或相对文件。
fn load_uri(uri: &str, doc: &Path) -> Result<Vec<u8>, String> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let comma = rest.find(',').ok_or("data URI 缺逗号")?;
        let meta = &rest[..comma];
        if !meta.ends_with(";base64") {
            return Err(format!("data URI 非 base64：{meta}"));
        }
        return base64::decode(&rest[comma + 1..]).map_err(|_| "data URI base64 非法".into());
    }
    let p = doc.parent().unwrap_or_else(|| Path::new(".")).join(uri);
    fs::read(&p).map_err(|e| format!("读资源 {} 失败：{e}", p.display()))
}

/// 从 accessor 读浮点元组；`n` 是分量数（VEC2=2, VEC3=3, VEC4=4）。
fn accessor_f32(root: &Value, bin: &[u8], index: usize, n: usize) -> Result<Vec<[f32; 4]>, String> {
    let acc = root
        .get("accessors")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(index))
        .ok_or_else(|| format!("缺 accessor {index}"))?;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or("accessor 缺 count")? as usize;
    let ctype = acc.get("componentType").and_then(|v| v.as_u64()).ok_or("accessor 缺 componentType")?;
    if ctype != 5126 {
        return Err(format!("只支持 FLOAT 顶点分量（componentType={ctype}）"));
    }
    let view_index = acc.get("bufferView").and_then(|v| v.as_u64()).ok_or("accessor 缺 bufferView")? as usize;
    let view = root
        .get("bufferViews")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(view_index))
        .ok_or_else(|| format!("缺 bufferView {view_index}"))?;
    let base = view.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = view.get("byteStride").and_then(|v| v.as_u64()).unwrap_or((n * 4) as u64) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base + i * stride;
        if off + n * 4 > bin.len() {
            return Err(format!("accessor {index} 第 {i} 项越界"));
        }
        let mut v = [0.0f32; 4];
        for k in 0..n {
            v[k] = f32::from_le_bytes(bin[off + k * 4..off + k * 4 + 4].try_into().unwrap());
        }
        out.push(v);
    }
    Ok(out)
}

/// 从 accessor 读索引（UNSIGNED_BYTE / SHORT / INT）。
fn accessor_indices(root: &Value, bin: &[u8], index: usize) -> Result<Vec<u32>, String> {
    let acc = root
        .get("accessors")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(index))
        .ok_or_else(|| format!("缺 accessor {index}"))?;
    let count = acc.get("count").and_then(|v| v.as_u64()).ok_or("accessor 缺 count")? as usize;
    let ctype = acc.get("componentType").and_then(|v| v.as_u64()).ok_or("缺 componentType")?;
    let view_index = acc.get("bufferView").and_then(|v| v.as_u64()).ok_or("缺 bufferView")? as usize;
    let view = root
        .get("bufferViews")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(view_index))
        .ok_or("缺 bufferView")?;
    let base = view.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize
        + acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let width = match ctype {
        5121 => 1usize,
        5123 => 2,
        5125 => 4,
        other => return Err(format!("不支持的索引 componentType={other}")),
    };
    let stride = view.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(width as u64) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base + i * stride;
        if off + width > bin.len() {
            return Err(format!("索引第 {i} 项越界"));
        }
        let v = match ctype {
            5121 => bin[off] as u32,
            5123 => u16::from_le_bytes(bin[off..off + 2].try_into().unwrap()) as u32,
            _ => u32::from_le_bytes(bin[off..off + 4].try_into().unwrap()),
        };
        out.push(v);
    }
    Ok(out)
}

/// 节点局部变换：`matrix`（列主序 16 个数）或 TRS（rotation 四元数 xyzw、translation、scale）。
fn node_matrix(node: &Value) -> Mat4 {
    if let Some(m) = node.get("matrix").and_then(|v| v.as_arr()) {
        if m.len() == 16 {
            let f: Vec<f32> = m.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
            // glTF matrix 是列主序：array[col*4 + row]，与 Mat4.cols 布局一致。
            return Mat4::from_cols(
                [f[0], f[1], f[2], f[3]],
                [f[4], f[5], f[6], f[7]],
                [f[8], f[9], f[10], f[11]],
                [f[12], f[13], f[14], f[15]],
            );
        }
    }
    let tr = node.get("translation").and_then(|v| v.as_arr()).map(|a| {
        Vec3::new(
            a.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
        )
    });
    let q = node.get("rotation").and_then(|v| v.as_arr()).map(|a| {
        Quat::new(
            a.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
            a.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
        )
    });
    let sc = node.get("scale").and_then(|v| v.as_arr()).map(|a| {
        Vec3::new(
            a.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
            a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
            a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
        )
    });
    if tr.is_none() && q.is_none() && sc.is_none() {
        return Mat4::IDENTITY;
    }
    // glTF 规范：TRS 组成顺序 M = T * R * S。
    let t = Mat4::translation(tr.unwrap_or(Vec3::ZERO));
    let r = Mat4::from_quat(q.unwrap_or(Quat::IDENTITY));
    let s = Mat4::scale_non_uniform(sc.unwrap_or(Vec3::ONE));
    t * r * s
}

/// 读一张贴图：`uri`（data URI / 外链文件）或 `bufferView`（GLB 内嵌字节）。
///
/// `linear` 决定解码口径：颜色贴图（基色 / 自发光）走 sRGB→线性；法线 / 遮蔽 / 清漆等
/// 数据贴图按原始线性数值读（USD规范要求：数据贴图禁止走 gamma，§2 / M15）。
fn load_image(
    root: &Value,
    bin: &[u8],
    doc_path: &Path,
    index: usize,
    linear: bool,
) -> Option<Arc<TextureImage>> {
    let img = root
        .get("images")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(index))?;
    let bytes: Vec<u8> = if let Some(uri) = img.get("uri").and_then(|v| v.as_str()) {
        if uri.starts_with("data:") {
            load_uri(uri, doc_path).ok()?
        } else {
            let p = doc_path.parent().unwrap_or_else(|| Path::new(".")).join(uri);
            fs::read(&p).ok()?
        }
    } else if let Some(view_index) = img.get("bufferView").and_then(|v| v.as_u64()) {
        let view = root
            .get("bufferViews")
            .and_then(|v| v.as_arr())
            .and_then(|a| a.get(view_index as usize))?;
        let off = view.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let len = view.get("byteLength").and_then(|v| v.as_u64())? as usize;
        bin.get(off..off.checked_add(len)?)?.to_vec()
    } else {
        return None;
    };
    if linear {
        texture_from_bytes_linear(&bytes).ok()
    } else {
        texture_from_bytes(&bytes).ok()
    }
}

/// 读 `textureInfo`（`{ index, ... }`）：`textures[index].source` → `images[source]`，
/// 缺 `source` 回落到同下标图片；`linear` 口径同 [`load_image`]。
fn load_texture_slot(
    root: &Value,
    bin: &[u8],
    doc_path: &Path,
    tex_info: &Value,
    linear: bool,
) -> Option<Arc<TextureImage>> {
    let ti = tex_info.get("index").and_then(|v| v.as_u64())? as usize;
    let source = root
        .get("textures")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(ti))
        .and_then(|t| t.get("source"))
        .and_then(|v| v.as_u64())
        .map(|s| s as usize)
        .unwrap_or(ti);
    load_image(root, bin, doc_path, source, linear)
}

/// 读一份材质：
/// - `pbrMetallicRoughness`：baseColorFactor / metallicFactor / roughnessFactor / baseColorTexture；
/// - `normalTexture`（+ `scale`）、`occlusionTexture`（+ `strength`）；
/// - `emissiveFactor` / `emissiveTexture` + `KHR_materials_emissive_strength.emissiveStrength`；
/// - `KHR_materials_clearcoat`：`clearcoatFactor` / `clearcoatTexture` /
///   `clearcoatRoughnessFactor` / `clearcoatRoughnessTexture` / `clearcoatNormalTexture`（+ `scale`）。
fn load_material(
    root: &Value,
    bin: &[u8],
    doc_path: &Path,
    index: usize,
) -> Option<RawMaterial> {
    let mat = root
        .get("materials")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(index))?;
    let name = mat
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("material")
        .to_owned();
    let mut out = RawMaterial { name, ..RawMaterial::default() };
    if let Some(pbr) = mat.get("pbrMetallicRoughness") {
        if let Some(bc) = pbr.get("baseColorFactor").and_then(|v| v.as_arr()) {
            if bc.len() == 4 {
                for k in 0..4 {
                    out.diffuse_color[k] = bc[k].as_f64().unwrap_or(out.diffuse_color[k] as f64) as f32;
                }
            }
        }
        if let Some(v) = pbr.get("metallicFactor").and_then(|v| v.as_f64()) {
            out.metallic = v as f32;
        }
        if let Some(v) = pbr.get("roughnessFactor").and_then(|v| v.as_f64()) {
            out.roughness = v as f32;
        }
        if let Some(tex_info) = pbr.get("baseColorTexture") {
            out.diffuse_color_texture = load_texture_slot(root, bin, doc_path, tex_info, false);
        }
        if let Some(tex_info) = pbr.get("metallicRoughnessTexture") {
            out.metallic_roughness_texture = load_texture_slot(root, bin, doc_path, tex_info, true);
        }
    }
    // 法线（切线空间数据贴图，线性解码）。
    if let Some(nt) = mat.get("normalTexture") {
        out.normal_texture = load_texture_slot(root, bin, doc_path, nt, true);
        if let Some(s) = nt.get("scale").and_then(|v| v.as_f64()) {
            out.normal_scale = s as f32;
        }
    }
    // 环境光遮蔽（线性数据贴图 + 强度）。
    if let Some(ot) = mat.get("occlusionTexture") {
        out.occlusion_texture = load_texture_slot(root, bin, doc_path, ot, true);
        if let Some(s) = ot.get("strength").and_then(|v| v.as_f64()) {
            out.occlusion_strength = s as f32;
        }
    }
    // 自发光：emissiveFactor（线性 RGB）+ emissiveTexture（sRGB 颜色贴图）。
    if let Some(ef) = mat.get("emissiveFactor").and_then(|v| v.as_arr()) {
        if ef.len() >= 3 {
            for k in 0..3 {
                out.emissive_color[k] = ef[k].as_f64().unwrap_or(0.0) as f32;
            }
        }
    }
    if let Some(tex_info) = mat.get("emissiveTexture") {
        out.emissive_texture = load_texture_slot(root, bin, doc_path, tex_info, false);
    }
    // KHR 扩展：emissive_strength 与 clearcoat。
    if let Some(ext) = mat.get("extensions") {
        if let Some(es) = ext.get("KHR_materials_emissive_strength") {
            if let Some(v) = es.get("emissiveStrength").and_then(|v| v.as_f64()) {
                out.emissive_strength = v as f32;
            }
        }
        if let Some(cc) = ext.get("KHR_materials_clearcoat") {
            if let Some(v) = cc.get("clearcoatFactor").and_then(|v| v.as_f64()) {
                out.clearcoat = v as f32;
            }
            if let Some(v) = cc.get("clearcoatRoughnessFactor").and_then(|v| v.as_f64()) {
                out.clearcoat_roughness = v as f32;
            }
            if let Some(tex_info) = cc.get("clearcoatTexture") {
                out.clearcoat_texture = load_texture_slot(root, bin, doc_path, tex_info, true);
            }
            if let Some(tex_info) = cc.get("clearcoatRoughnessTexture") {
                out.clearcoat_roughness_texture =
                    load_texture_slot(root, bin, doc_path, tex_info, true);
            }
            if let Some(tex_info) = cc.get("clearcoatNormalTexture") {
                out.clearcoat_normal_texture =
                    load_texture_slot(root, bin, doc_path, tex_info, true);
                if let Some(s) = tex_info.get("scale").and_then(|v| v.as_f64()) {
                    out.clearcoat_normal_scale = s as f32;
                }
            }
        }
    }
    Some(out)
}

/// 把一个 primitive 的三角几何追加进 `mesh`。
///
/// 返回 `Ok(false)` 表示非三角形（mode 非 4 或没有索引），调用方跳过；
/// 顶点全部乘 `world`，法线用逆转置矩阵并重新归一化；材质经 `mat_cache` 去重。
fn append_primitive(
    root: &Value,
    bin: &[u8],
    doc_path: &Path,
    prim: &Value,
    world: &Mat4,
    mesh: &mut RawMesh,
    mat_cache: &mut HashMap<usize, usize>,
    default_mat: &mut Option<usize>,
) -> Result<bool, String> {
    if let Some(mode) = prim.get("mode").and_then(|v| v.as_u64()) {
        if mode != 4 {
            return Ok(false); // 只收三角形；点/线/条带跳过。
        }
    }
    let attrs = prim.get("attributes").and_then(|v| v.as_obj()).ok_or("primitive 缺 attributes")?;
    let pidx = attrs.get("POSITION").and_then(|v| v.as_u64()).ok_or("primitive 缺 POSITION")? as usize;
    let positions = accessor_f32(root, bin, pidx, 3)?;
    let n = positions.len();
    if n == 0 {
        return Ok(false);
    }
    let indices = match prim.get("indices").and_then(|v| v.as_u64()) {
        Some(i) => accessor_indices(root, bin, i as usize)?,
        None => (0..n as u32).collect(),
    };
    if indices.len() < 3 {
        return Ok(false);
    }
    let base = mesh.positions.len() as u32;
    let normal_mat = Mat3::normal_matrix(world);
    for p in &positions {
        let v = world.transform_point3(Vec3::new(p[0], p[1], p[2]));
        mesh.positions.push([v.x, v.y, v.z]);
    }
    let normals = match attrs.get("NORMAL").and_then(|v| v.as_u64()) {
        Some(i) => accessor_f32(root, bin, i as usize, 3)?,
        None => vec![[0.0; 4]; n],
    };
    for nn in &normals {
        let raw = Vec3::new(nn[0], nn[1], nn[2]);
        let has = raw.x * raw.x + raw.y * raw.y + raw.z * raw.z > 1.0e-12;
        let v = if has {
            normal_mat.mul_vec3(raw).try_normalized().unwrap_or(Vec3::Z)
        } else {
            Vec3::ZERO
        };
        mesh.normals.push([v.x, v.y, v.z]);
    }
    let uvs = match attrs.get("TEXCOORD_0").and_then(|v| v.as_u64()) {
        Some(i) => accessor_f32(root, bin, i as usize, 2)?,
        None => vec![[0.0; 4]; n],
    };
    for uv in &uvs {
        mesh.uvs.push([uv[0], uv[1]]);
    }
    let index_start = mesh.indices.len();
    mesh.indices.extend(indices.iter().map(|&i| i + base));
    let index_count = mesh.indices.len() - index_start;

    // 材质：有 material 下标则缓存去重；没有则共用一份默认材质。
    let material = match prim.get("material").and_then(|v| v.as_u64()) {
        Some(mi) => {
            let mi = mi as usize;
            if let Some(&local) = mat_cache.get(&mi) {
                local
            } else {
                let mat = load_material(root, bin, doc_path, mi).unwrap_or_default();
                let local = mesh.add_material(mat);
                mat_cache.insert(mi, local);
                local
            }
        }
        None => *default_mat.get_or_insert_with(|| mesh.add_material(RawMaterial::default())),
    };
    mesh.parts.push(MeshPart { index_start, index_count, material });
    Ok(true)
}

/// 递归场景节点：把局部变换累乘到世界矩阵，再把节点挂的 mesh 各 primitive 摊平。
#[allow(clippy::too_many_arguments)]
fn visit_node(
    root: &Value,
    bin: &[u8],
    doc_path: &Path,
    node_index: usize,
    parent: &Mat4,
    mesh: &mut RawMesh,
    mat_cache: &mut HashMap<usize, usize>,
    default_mat: &mut Option<usize>,
    visited: &mut HashSet<usize>,
) -> Result<(), String> {
    if !visited.insert(node_index) {
        return Ok(()); // 防循环引用。
    }
    let Some(node) = root
        .get("nodes")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.get(node_index))
    else {
        return Ok(());
    };
    let world = *parent * node_matrix(node);
    if let Some(mesh_index) = node.get("mesh").and_then(|v| v.as_u64()) {
        if let Some(m) = root
            .get("meshes")
            .and_then(|v| v.as_arr())
            .and_then(|a| a.get(mesh_index as usize))
        {
            if let Some(prims) = m.get("primitives").and_then(|v| v.as_arr()) {
                for prim in prims {
                    append_primitive(root, bin, doc_path, prim, &world, mesh, mat_cache, default_mat)?;
                }
            }
        }
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_arr()) {
        for c in children {
            if let Some(ci) = c.as_u64() {
                visit_node(root, bin, doc_path, ci as usize, &world, mesh, mat_cache, default_mat, visited)?;
            }
        }
    }
    Ok(())
}

/// 导入：按场景根节点摊平所有 mesh 的三角形 primitive（含层级变换、材质与基色贴图）。
pub fn import(path: &Path) -> Result<RawMesh, String> {
    let (json, bin) = load_document(path)?;
    let root = parse::parse(&json).map_err(|e| format!("glTF JSON 解析失败：{e}"))?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("gltf").to_owned();
    let mut mesh = RawMesh { name, ..RawMesh::default() };
    let mut mat_cache: HashMap<usize, usize> = HashMap::new();
    let mut default_mat: Option<usize> = None;
    let mut visited: HashSet<usize> = HashSet::new();

    // 根节点：优先 scene.nodes；否则取所有未被 children 引用的节点。
    let mut roots: Vec<usize> = Vec::new();
    let scenes = root.get("scenes").and_then(|v| v.as_arr());
    let scene_idx = root.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    if let Some(scene) = scenes.and_then(|s| s.get(scene_idx)) {
        if let Some(nodes) = scene.get("nodes").and_then(|v| v.as_arr()) {
            roots.extend(nodes.iter().filter_map(|v| v.as_u64()).map(|v| v as usize));
        }
    }
    if roots.is_empty() {
        let nodes = root.get("nodes").and_then(|v| v.as_arr());
        if let Some(nodes) = nodes {
            let mut is_child = HashSet::new();
            for node in nodes {
                if let Some(ch) = node.get("children").and_then(|v| v.as_arr()) {
                    for c in ch {
                        if let Some(ci) = c.as_u64() {
                            is_child.insert(ci as usize);
                        }
                    }
                }
            }
            for i in 0..nodes.len() {
                if !is_child.contains(&i) {
                    roots.push(i);
                }
            }
        }
    }
    for r in roots {
        visit_node(&root, &bin, path, r, &Mat4::IDENTITY, &mut mesh, &mut mat_cache, &mut default_mat, &mut visited)?;
    }

    // 没有 nodes（或场景为空）的旧式文件：退回第一个 mesh 的全部 primitive。
    if mesh.indices.is_empty() {
        if let Some(prims) = root
            .get("meshes")
            .and_then(|v| v.as_arr())
            .and_then(|m| m.first())
            .and_then(|m| m.get("primitives"))
            .and_then(|v| v.as_arr())
        {
            for prim in prims {
                append_primitive(
                    &root,
                    &bin,
                    path,
                    prim,
                    &Mat4::IDENTITY,
                    &mut mesh,
                    &mut mat_cache,
                    &mut default_mat,
                )?;
            }
        }
    }
    if mesh.indices.is_empty() {
        return Err("glTF 没有可用的三角形 primitive".into());
    }
    if mesh.materials.is_empty() {
        mesh.materials.push(RawMaterial::default());
    }
    Ok(mesh)
}
