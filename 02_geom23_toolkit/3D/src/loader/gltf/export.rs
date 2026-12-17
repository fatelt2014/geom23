// USD 符合性待核：未过契约 §21 三闸
//! 是什么：glTF 2.0 导出：单文件 JSON，几何缓冲与贴图（PNG data URI）全部内联。
//! 参数和返回：export(&RawMesh, &Path) -> Result<usize, String>。
//! 一般用法：写 POSITION / NORMAL / TEXCOORD_0 + 每个子网格一份 indices；`materials` 带 baseColorFactor / metallicFactor / roughnessFactor / baseColorTexture，以及 normalTexture / occlusionTexture / emissiveFactor / emissiveTexture 与 KHR_materials_clearcoat / KHR_materials_emissive_strength 扩展（写 `extensionsUsed`）。
//! 用在案例：geom23-demo-model-io
// 2026-12-15 20:55 扩展：多 primitive（按子网格/材质切分）与 PBR 基色材质、内嵌 PNG 贴图。
// 2026-12-16 补：法线 / 遮蔽 / 自发光 / 清漆贴图与 KHR 扩展写回；数据贴图按线性编码，颜色贴图按 sRGB 编码。

use std::fs;
use std::path::Path;

use geom23_core::codec::base64;
use geom23_core::json::value::{Num, Object, Value};
use geom23_core::json::write;
use geom23_render::material::texture::Image as TextureImage;

use super::super::{RawMesh, texture_to_rgba8, texture_to_rgba8_linear};

/// 导出一个内联 buffer 的 .gltf（单文件，无外部依赖）。
pub fn export(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
    if !mesh.indices.len().is_multiple_of(3) {
        return Err("glTF 导出要求索引数是 3 的倍数".into());
    }
    let n = mesh.positions.len();
    let mut bin = Vec::with_capacity(n * 32 + mesh.indices.len() * 4);
    for p in &mesh.positions {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let off_pos = 0usize;
    let off_norm = bin.len();
    for v in &mesh.normals {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let off_uv = bin.len();
    for v in &mesh.uvs {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let off_idx_base = bin.len();

    let obj = |pairs: Vec<(&str, Value)>| -> Value {
        let mut o = Object::with_capacity(pairs.len());
        for (k, v) in pairs {
            o.insert(k, v);
        }
        Value::Obj(o)
    };
    let num = |v: f64| Value::Num(Num::F64(v));
    let arr_f32 = |vals: Vec<f32>| Value::Arr(vals.into_iter().map(|v| num(v as f64)).collect());

    // 子网格切片：与材质配对（parts 为空时整份 indices + 材质 0）。
    let slices: Vec<(&[u32], usize)> = if mesh.parts.is_empty() || mesh.materials.is_empty() {
        vec![(mesh.indices.as_slice(), 0)]
    } else {
        mesh.parts
            .iter()
            .filter_map(|p| {
                let end = p.index_start.checked_add(p.index_count)?;
                Some((mesh.indices.get(p.index_start..end)?, p.material))
            })
            .collect()
    };

    // 每个子网格一段索引缓冲 + bufferView + accessor。
    let mut index_sections: Vec<(usize, usize, usize)> = Vec::new(); // (offset, count, material)
    for (idx_slice, material) in &slices {
        let off = bin.len();
        for &i in *idx_slice {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        index_sections.push((off, idx_slice.len(), *material));
    }
    let _ = off_idx_base;

    // 材质数组：至少一份默认材质（与 parts 的 material 下标对齐）。
    let materials_src: Vec<super::super::RawMaterial> = if mesh.materials.is_empty() {
        vec![super::super::RawMaterial::default()]
    } else {
        mesh.materials.clone()
    };
    // 贴图：每份材质用到的贴图都内嵌成 PNG data URI（颜色贴图 sRGB 编码，数据贴图线性原样）。
    let mut images: Vec<Value> = Vec::new();
    let mut textures: Vec<Value> = Vec::new();
    let mut gltf_materials: Vec<Value> = Vec::new();
    let mut ext_emissive_strength = false;
    let mut ext_clearcoat = false;
    let mut add_texture = |tex: &TextureImage, linear: bool| -> u64 {
        let rgba = if linear {
            texture_to_rgba8_linear(tex)
        } else {
            texture_to_rgba8(tex)
        };
        let png = geom23_2d::image::png::encode::encode_rgba(tex.w, tex.h, &rgba);
        let uri = format!("data:image/png;base64,{}", base64::encode(&png));
        let img_index = images.len();
        images.push(obj(vec![("uri", Value::Str(uri))]));
        let tex_index = textures.len();
        textures.push(obj(vec![("source", Value::Num(Num::U64(img_index as u64)))]));
        tex_index as u64
    };
    for m in &materials_src {
        let mut pbr_pairs: Vec<(&str, Value)> = vec![
            (
                "baseColorFactor",
                Value::Arr(
                    m.diffuse_color
                        .iter()
                        .map(|&c| num(c as f64))
                        .collect(),
                ),
            ),
            ("metallicFactor", num(m.metallic as f64)),
            ("roughnessFactor", num(m.roughness as f64)),
        ];
        if let Some(tex) = &m.diffuse_color_texture {
            let ti = add_texture(tex, false);
            pbr_pairs.push((
                "baseColorTexture",
                obj(vec![("index", Value::Num(Num::U64(ti)))]),
            ));
        }
        if let Some(tex) = &m.metallic_roughness_texture {
            let ti = add_texture(tex, true);
            pbr_pairs.push((
                "metallicRoughnessTexture",
                obj(vec![("index", Value::Num(Num::U64(ti)))]),
            ));
        }
        let pbr = obj(pbr_pairs);
        let mut mat_pairs: Vec<(&str, Value)> = vec![
            ("name", Value::Str(m.name.clone())),
            ("pbrMetallicRoughness", pbr),
        ];
        if let Some(tex) = &m.normal_texture {
            let ti = add_texture(tex, true);
            let mut pairs = vec![("index", Value::Num(Num::U64(ti)))];
            if (m.normal_scale - 1.0).abs() > 1e-6 {
                pairs.push(("scale", num(m.normal_scale as f64)));
            }
            mat_pairs.push(("normalTexture", obj(pairs)));
        }
        if let Some(tex) = &m.occlusion_texture {
            let ti = add_texture(tex, true);
            let mut pairs = vec![("index", Value::Num(Num::U64(ti)))];
            if (m.occlusion_strength - 1.0).abs() > 1e-6 {
                pairs.push(("strength", num(m.occlusion_strength as f64)));
            }
            mat_pairs.push(("occlusionTexture", obj(pairs)));
        }
        if m.emissive_color.iter().any(|&v| v.abs() > 1e-6) || m.emissive_texture.is_some() {
            mat_pairs.push((
                "emissiveFactor",
                Value::Arr(m.emissive_color.iter().map(|&c| num(c as f64)).collect()),
            ));
        }
        if let Some(tex) = &m.emissive_texture {
            let ti = add_texture(tex, false);
            mat_pairs.push((
                "emissiveTexture",
                obj(vec![("index", Value::Num(Num::U64(ti)))]),
            ));
        }
        let mut ext_pairs: Vec<(&str, Value)> = Vec::new();
        if (m.emissive_strength - 1.0).abs() > 1e-6 {
            ext_emissive_strength = true;
            ext_pairs.push((
                "KHR_materials_emissive_strength",
                obj(vec![("emissiveStrength", num(m.emissive_strength as f64))]),
            ));
        }
        let has_clearcoat = m.clearcoat.abs() > 1e-6
            || m.clearcoat_roughness.abs() > 1e-6
            || m.clearcoat_texture.is_some()
            || m.clearcoat_roughness_texture.is_some()
            || m.clearcoat_normal_texture.is_some();
        if has_clearcoat {
            ext_clearcoat = true;
            let mut cc_pairs: Vec<(&str, Value)> = vec![
                ("clearcoatFactor", num(m.clearcoat as f64)),
                ("clearcoatRoughnessFactor", num(m.clearcoat_roughness as f64)),
            ];
            if let Some(tex) = &m.clearcoat_texture {
                let ti = add_texture(tex, true);
                cc_pairs.push((
                    "clearcoatTexture",
                    obj(vec![("index", Value::Num(Num::U64(ti)))]),
                ));
            }
            if let Some(tex) = &m.clearcoat_roughness_texture {
                let ti = add_texture(tex, true);
                cc_pairs.push((
                    "clearcoatRoughnessTexture",
                    obj(vec![("index", Value::Num(Num::U64(ti)))]),
                ));
            }
            if let Some(tex) = &m.clearcoat_normal_texture {
                let ti = add_texture(tex, true);
                let mut pairs = vec![("index", Value::Num(Num::U64(ti)))];
                if (m.clearcoat_normal_scale - 1.0).abs() > 1e-6 {
                    pairs.push(("scale", num(m.clearcoat_normal_scale as f64)));
                }
                cc_pairs.push(("clearcoatNormalTexture", obj(pairs)));
            }
            ext_pairs.push(("KHR_materials_clearcoat", obj(cc_pairs)));
        }
        if !ext_pairs.is_empty() {
            mat_pairs.push(("extensions", obj(ext_pairs)));
        }
        gltf_materials.push(obj(mat_pairs));
    }

    let buffer_uri = format!("data:application/octet-stream;base64,{}", base64::encode(&bin));
    let root = Value::Obj({
        let mut o = Object::new();
        o.insert("asset", obj(vec![("version", Value::Str("2.0".into())), ("generator", Value::Str("geom23".into()))]));
        o.insert("buffers", Value::Arr(vec![obj(vec![
            ("byteLength", Value::Num(Num::U64(bin.len() as u64))),
            ("uri", Value::Str(buffer_uri)),
        ])]));
        let view = |offset: usize, len: usize| obj(vec![
            ("buffer", Value::Num(Num::U64(0))),
            ("byteOffset", Value::Num(Num::U64(offset as u64))),
            ("byteLength", Value::Num(Num::U64(len as u64))),
        ]);
        let mut views = vec![
            view(off_pos, n * 12),
            view(off_norm, n * 12),
            view(off_uv, n * 8),
        ];
        for (i, (off, count, _)) in index_sections.iter().enumerate() {
            let _ = i;
            views.push(view(*off, count * 4));
        }
        let view_count = views.len();
        o.insert("bufferViews", Value::Arr(views));
        let acc = |view: u64, count: u64, ctype: u64, ty: &str| obj(vec![
            ("bufferView", Value::Num(Num::U64(view))),
            ("componentType", Value::Num(Num::U64(ctype))),
            ("count", Value::Num(Num::U64(count))),
            ("type", Value::Str(ty.into())),
        ]);
        // POSITION 的 min/max 是 glTF 规范必填项；按实际顶点算，不写死。
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut pos_acc = acc(0, n as u64, 5126, "VEC3");
        if let Value::Obj(ref mut o) = pos_acc {
            o.insert("min", arr_f32(lo.to_vec()));
            o.insert("max", arr_f32(hi.to_vec()));
        }
        let mut accessors = vec![
            pos_acc,
            acc(1, n as u64, 5126, "VEC3"),
            acc(2, n as u64, 5126, "VEC2"),
        ];
        for (i, (_, count, _)) in index_sections.iter().enumerate() {
            // 索引 accessor 紧跟在 pos/norm/uv 之后的 bufferView（下标 3 + i）。
            accessors.push(acc((3 + i) as u64, *count as u64, 5125, "SCALAR"));
        }
        o.insert("accessors", Value::Arr(accessors));

        let mut primitives = Vec::new();
        for (i, (_, count, material)) in index_sections.iter().enumerate() {
            let attributes = obj(vec![
                ("POSITION", Value::Num(Num::U64(0))),
                ("NORMAL", Value::Num(Num::U64(1))),
                ("TEXCOORD_0", Value::Num(Num::U64(2))),
            ]);
            let mat_index = (*material).min(materials_src.len().saturating_sub(1));
            let _ = count;
            primitives.push(obj(vec![
                ("attributes", attributes),
                ("indices", Value::Num(Num::U64((3 + i) as u64))),
                ("material", Value::Num(Num::U64(mat_index as u64))),
                ("mode", Value::Num(Num::U64(4))), // TRIANGLES
            ]));
        }
        let _ = view_count;
        o.insert("meshes", Value::Arr(vec![obj(vec![
            ("name", Value::Str(mesh.name.clone())),
            ("primitives", Value::Arr(primitives)),
        ])]));
        o.insert("materials", Value::Arr(gltf_materials));
        if !textures.is_empty() {
            o.insert("textures", Value::Arr(textures));
            o.insert("images", Value::Arr(images));
        }
        let mut used_ext: Vec<Value> = Vec::new();
        if ext_emissive_strength {
            used_ext.push(Value::Str("KHR_materials_emissive_strength".into()));
        }
        if ext_clearcoat {
            used_ext.push(Value::Str("KHR_materials_clearcoat".into()));
        }
        if !used_ext.is_empty() {
            o.insert("extensionsUsed", Value::Arr(used_ext));
        }
        let nodes = obj(vec![("mesh", Value::Num(Num::U64(0)))]);
        o.insert("nodes", Value::Arr(vec![nodes]));
        let scene_node = obj(vec![("nodes", Value::Arr(vec![Value::Num(Num::U64(0))]))]);
        o.insert("scenes", Value::Arr(vec![scene_node]));
        o.insert("scene", Value::Num(Num::U64(0)));
        o
    });
    let text = write::to_string(&root).map_err(|e| format!("glTF JSON 序列化失败：{e}"))?;
    fs::write(path, text.as_bytes()).map_err(|e| format!("写 {} 失败：{e}", path.display()))?;
    Ok(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_cube() {
        let dir = std::env::temp_dir().join("geom23_3d_gltf_test");
        std::fs::create_dir_all(&dir).unwrap();
        let mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        let path = dir.join("cube.gltf");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        assert_eq!(back.positions.len(), mesh.positions.len());
        assert_eq!(back.indices, mesh.indices);
        for (a, b) in back.positions.iter().zip(mesh.positions.iter()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-6);
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exports_materials_and_texture_round_trip() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_gltf_mat_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        let png = crate::loader::tests_support::tiny_red_png();
        mesh.materials[0] = super::super::super::RawMaterial {
            name: "paint".into(),
            diffuse_color: [0.2, 0.4, 0.6, 1.0],
            metallic: 0.7,
            roughness: 0.3,
            diffuse_color_texture: Some(super::super::super::texture_from_bytes(&png).unwrap()),
            ..super::super::super::RawMaterial::default()
        };
        let path = dir.join("m.gltf");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        let m = back.materials.first().expect("导出 glTF 应带材质");
        assert_eq!(m.name, "paint");
        assert!((m.diffuse_color[0] - 0.2).abs() < 1e-5);
        assert!((m.metallic - 0.7).abs() < 1e-5);
        assert!(m.diffuse_color_texture.is_some(), "导出内嵌 PNG 贴图没被读回");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 法线 / 遮蔽 / 自发光 / 清漆（KHR 扩展）整链往返：
    /// 标量、贴图槽位齐备；数据贴图按线性编解码，颜色贴图按 sRGB 编解码；导出写 `extensionsUsed`。
    #[test]
    fn round_trips_normal_occlusion_emissive_and_clearcoat_channels() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_gltf_pbr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        // 非 1.0 像素同时检验「线性数据 vs sRGB 颜色」两种解码口径。
        let png = geom23_2d::image::png::encode::encode_rgba(1, 1, &[128, 64, 192, 255]);
        let color_tex = super::super::super::texture_from_bytes(&png).unwrap();
        let data_tex = super::super::super::texture_from_bytes_linear(&png).unwrap();
        let m0 = super::super::super::RawMaterial {
            name: "coated".into(),
            diffuse_color: [0.3, 0.4, 0.5, 1.0],
            metallic: 0.5,
            roughness: 0.25,
            diffuse_color_texture: Some(color_tex.clone()),
            metallic_roughness_texture: Some(data_tex.clone()),
            normal_texture: Some(data_tex.clone()),
            normal_scale: 0.8,
            occlusion_texture: Some(data_tex.clone()),
            occlusion_strength: 0.6,
            emissive_color: [0.1, 0.2, 0.3],
            emissive_texture: Some(color_tex.clone()),
            emissive_strength: 3.0,
            clearcoat: 0.7,
            clearcoat_roughness: 0.25,
            clearcoat_texture: Some(data_tex.clone()),
            clearcoat_roughness_texture: Some(data_tex.clone()),
            clearcoat_normal_texture: Some(data_tex.clone()),
            clearcoat_normal_scale: 1.4,
            ..super::super::super::RawMaterial::default()
        };
        mesh.materials[0] = m0;
        let path = dir.join("coated.gltf");
        export(&mesh, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for key in [
            "metallicRoughnessTexture",
            "normalTexture",
            "occlusionTexture",
            "emissiveFactor",
            "emissiveTexture",
            "KHR_materials_clearcoat",
            "KHR_materials_emissive_strength",
            "clearcoatNormalTexture",
            "extensionsUsed",
        ] {
            assert!(text.contains(key), "导出 glTF 缺 {key}：\n{text}");
        }

        let back = super::super::import::import(&path).unwrap();
        let m = back.materials.first().expect("导出 glTF 应带材质");
        assert!((m.normal_scale - 0.8).abs() < 1e-5);
        assert!((m.occlusion_strength - 0.6).abs() < 1e-5);
        assert!((m.emissive_color[0] - 0.1).abs() < 1e-5);
        assert!((m.emissive_color[2] - 0.3).abs() < 1e-5);
        assert!((m.emissive_strength - 3.0).abs() < 1e-5);
        assert!((m.clearcoat - 0.7).abs() < 1e-5);
        assert!((m.clearcoat_roughness - 0.25).abs() < 1e-5);
        assert!((m.clearcoat_normal_scale - 1.4).abs() < 1e-5);
        for (name, got) in [
            ("metallic_roughness", &m.metallic_roughness_texture),
            ("normal", &m.normal_texture),
            ("occlusion", &m.occlusion_texture),
            ("clearcoat", &m.clearcoat_texture),
            ("clearcoat_roughness", &m.clearcoat_roughness_texture),
            ("clearcoat_normal", &m.clearcoat_normal_texture),
        ] {
            let tex = got.as_ref().unwrap_or_else(|| panic!("{name} 贴图往返丢失"));
            let p = tex.px[0];
            assert!(
                (p[0] - 128.0 / 255.0).abs() < 1e-3,
                "{name} 数据贴图应按线性解码（128 不能再做 sRGB 解码）：{p:?}"
            );
        }
        let emissive = m.emissive_texture.as_ref().expect("自发光贴图往返丢失");
        let original = color_tex.px[0];
        assert!(
            (emissive.px[0][0] - original[0]).abs() < 1e-3,
            "自发光颜色贴图应走 sRGB 往返：{:?} vs {:?}",
            emissive.px[0],
            original
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
