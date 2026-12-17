// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OBJ 导入：位置 / 法线 / UV 与面解析，扇形三角化；读 `mtllib` / `usemtl` / MTL（Kd / d / Pr / Pm / map_Kd）。
//! 参数和返回：`import(path) -> Result<RawMesh, String>`。
//! 一般用法：面索引按「位置/UV/法线」三元组去重，支持负索引与 n 边形；材质按 `usemtl` 切子网格（`MeshPart`）。
//! 用在案例：geom23-demo-model-io
//! 规范：OBJ/MTL 为 Wavefront 约定（Y-up、右手）；`map_Kd` 走 `geom23_2d::image` 解码 PNG/JPEG（2026-12-15 20:45 加材质与贴图）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::super::{MeshPart, RawMaterial, RawMesh, UpAxis, load_texture_file};

/// 解析 MTL 文本，填进 `out`（同名覆盖）。
fn parse_mtl(text: &str, mtl_path: &Path, out: &mut HashMap<String, RawMaterial>) {
    let dir = mtl_path.parent().unwrap_or_else(|| Path::new("."));
    let mut cur_name: Option<String> = None;
    let mut cur = RawMaterial::default();
    let flush = |name: Option<String>, cur: &mut RawMaterial, out: &mut HashMap<String, RawMaterial>| {
        if let Some(n) = name {
            out.insert(n.clone(), RawMaterial { name: n, ..cur.clone() });
        }
        *cur = RawMaterial::default();
    };
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let tag = it.next().unwrap_or("");
        match tag {
            "newmtl" => {
                flush(cur_name.take(), &mut cur, out);
                let name = line[6..].trim().to_owned();
                cur_name = Some(if name.is_empty() { "material".into() } else { name });
            }
            "Kd" => {
                let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if v.len() >= 3 {
                    cur.diffuse_color[0] = v[0].clamp(0.0, 1.0);
                    cur.diffuse_color[1] = v[1].clamp(0.0, 1.0);
                    cur.diffuse_color[2] = v[2].clamp(0.0, 1.0);
                }
            }
            "d" => {
                if let Some(a) = it.next().and_then(|s| s.parse::<f32>().ok()) {
                    cur.diffuse_color[3] = a.clamp(0.0, 1.0);
                }
            }
            "Tr" => {
                if let Some(t) = it.next().and_then(|s| s.parse::<f32>().ok()) {
                    cur.diffuse_color[3] = (1.0 - t).clamp(0.0, 1.0);
                }
            }
            "Pr" => {
                if let Some(r) = it.next().and_then(|s| s.parse::<f32>().ok()) {
                    cur.roughness = r.clamp(0.0, 1.0);
                }
            }
            "Pm" => {
                if let Some(m) = it.next().and_then(|s| s.parse::<f32>().ok()) {
                    cur.metallic = m.clamp(0.0, 1.0);
                }
            }
            "Ns" => {
                // Blinn–Phong 高光指数粗略折成粗糙度（Ns 越大越光滑），只为没有 Pr 的老 MTL 兜底。
                if (cur.roughness - RawMaterial::default().roughness).abs() < 1e-6
                    && let Some(ns) = it.next().and_then(|s| s.parse::<f32>().ok())
                {
                    cur.roughness = (1.0 - (ns / 1000.0).sqrt()).clamp(0.04, 1.0);
                }
            }
            "map_Kd" => {
                let rest = line[6..].trim();
                if rest.is_empty() {
                    continue;
                }
                let candidate = map_path(rest);
                let p: PathBuf = dir.join(candidate);
                if let Some(tex) = load_texture_file(&p) {
                    cur.diffuse_color_texture = Some(tex);
                }
            }
            _ => {}
        }
    }
    flush(cur_name.take(), &mut cur, out);
}

/// `map_Kd` 的路径参数：带 `-选项 值` 时取最后一个非选项 token，否则取整段（允许空格）。
fn map_path(rest: &str) -> String {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if tokens.len() <= 1 || !tokens[0].starts_with('-') {
        return rest.trim_matches('"').to_owned();
    }
    let mut last: Option<&str> = None;
    let mut i = 0usize;
    while i < tokens.len() {
        let t = tokens[i];
        if t.starts_with('-') {
            // 多数选项带一个参数（如 -s 1 1 1）；跳过这个选项后面的一个 token。
            i += 2;
        } else {
            last = Some(t);
            i += 1;
        }
    }
    last.unwrap_or_default().trim_matches('"').to_owned()
}

/// 从 OBJ 读回几何与材质。面按「位置/UV/法线」三元组去重。
pub fn import(path: &Path) -> Result<RawMesh, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut materials: Vec<RawMaterial> = Vec::new();
    let mut parts: Vec<MeshPart> = Vec::new();
    let mut mat_names: HashMap<String, usize> = HashMap::new();
    let mut mtl_defs: HashMap<String, RawMaterial> = HashMap::new();
    let mut current_material = 0usize;
    let mut has_material = false;
    // 三元组 -> 新顶点下标；UV/法线缺项时用 0 / 零向量兜底（零法线由 loader 入口按面重建）。
    let mut seen: HashMap<(usize, usize, usize), u32> = HashMap::new();
    let mut out_positions: Vec<[f32; 3]> = Vec::new();
    let mut out_normals: Vec<[f32; 3]> = Vec::new();
    let mut out_uvs: Vec<[f32; 2]> = Vec::new();
    let mut name = String::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let tag = it.next().unwrap_or("");
        match tag {
            "o" | "g" => {
                if name.is_empty() {
                    name = it.collect::<Vec<_>>().join(" ");
                }
            }
            "mtllib" => {
                let files: Vec<String> = it.map(|s| s.trim_matches('"').to_owned()).collect();
                for f in files {
                    let p = dir.join(&f);
                    if let Ok(txt) = fs::read_to_string(&p) {
                        parse_mtl(&txt, &p, &mut mtl_defs);
                    }
                }
            }
            "usemtl" => {
                let mname = if line.len() > 6 { line[6..].trim().to_owned() } else { String::new() };
                let idx = if let Some(&i) = mat_names.get(&mname) {
                    i
                } else {
                    let m = mtl_defs.get(&mname).cloned().unwrap_or_else(|| RawMaterial {
                        name: mname.clone(),
                        ..RawMaterial::default()
                    });
                    let i = materials.len();
                    materials.push(m);
                    mat_names.insert(mname, i);
                    i
                };
                current_material = idx;
                has_material = true;
            }
            "v" => {
                let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if v.len() >= 3 {
                    positions.push([v[0], v[1], v[2]]);
                }
            }
            "vn" => {
                let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if v.len() >= 3 {
                    normals.push([v[0], v[1], v[2]]);
                }
            }
            "vt" => {
                let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if v.len() >= 2 {
                    uvs.push([v[0], v[1]]);
                }
            }
            "f" => {
                let mut corner = Vec::new();
                for token in it {
                    let parts_t: Vec<&str> = token.split('/').collect();
                    let p = parts_t.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
                    // 缺 UV / 法线时用 0 占位：resolve 返回 None，顶点回退缺省值。
                    let t_key = parts_t.get(1).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    let n_key = parts_t.get(2).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
                    // OBJ 索引 1-based；负数表示从末尾倒数。
                    let resolve = |i: i64, len: usize| -> Option<usize> {
                        if i == 0 {
                            return None;
                        }
                        let k = if i < 0 { len as i64 + i } else { i - 1 };
                        if k < 0 || k as usize >= len { None } else { Some(k as usize) }
                    };
                    let key = (
                        resolve(p, positions.len()).unwrap_or(0),
                        resolve(t_key, uvs.len()).map(|v| v + 1).unwrap_or(0),
                        resolve(n_key, normals.len()).map(|v| v + 1).unwrap_or(0),
                    );
                    let idx = if let Some(&idx) = seen.get(&key) {
                        idx
                    } else {
                        let idx = out_positions.len() as u32;
                        out_positions.push(positions.get(key.0).copied().unwrap_or([0.0; 3]));
                        out_uvs.push(if key.1 > 0 { uvs[key.1 - 1] } else { [0.0; 2] });
                        out_normals.push(if key.2 > 0 { normals[key.2 - 1] } else { [0.0; 3] });
                        seen.insert(key, idx);
                        idx
                    };
                    corner.push(idx);
                }
                // 扇形三角化（OBJ 允许 n 边形）。
                let start = indices.len();
                for k in 1..corner.len().saturating_sub(1) {
                    indices.push(corner[0]);
                    indices.push(corner[k]);
                    indices.push(corner[k + 1]);
                }
                let added = indices.len() - start;
                if added > 0 {
                    let mat = if has_material { current_material } else { 0 };
                    if let Some(last) = parts.last_mut()
                        && last.material == mat
                        && last.index_start + last.index_count == start
                    {
                        last.index_count += added;
                    } else {
                        parts.push(MeshPart {
                            index_start: start,
                            index_count: added,
                            material: mat,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    if name.is_empty() {
        name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("obj").to_owned();
    }
    if parts.is_empty() {
        parts.push(MeshPart {
            index_start: 0,
            index_count: indices.len(),
            material: 0,
        });
    }
    if materials.is_empty() {
        materials.push(RawMaterial::default());
    }
    Ok(RawMesh {
        name,
        positions: out_positions,
        normals: out_normals,
        uvs: out_uvs,
        indices,
        materials,
        parts,
        up_axis: UpAxis::Y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulates_quad_face() {
        let dir = std::env::temp_dir().join("geom23_3d_obj_quad");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("quad.obj");
        std::fs::write(&path, "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n").unwrap();
        let mesh = import(&path).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_mtl_material_and_texture() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_obj_mtl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = crate::loader::tests_support::tiny_red_png();
        std::fs::write(dir.join("tex.png"), png).unwrap();
        std::fs::write(
            dir.join("m.mtl"),
            "newmtl paint\nKd 0.2 0.4 0.6\nd 0.5\nPr 0.3\nPm 0.8\nmap_Kd tex.png\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("m.obj"),
            "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nusemtl paint\nf 1/1 2/2 3/3\n",
        )
        .unwrap();
        let mesh = import(&dir.join("m.obj")).unwrap();
        assert_eq!(mesh.materials.len(), 1);
        let m = &mesh.materials[0];
        assert_eq!(m.name, "paint");
        assert!((m.diffuse_color[0] - 0.2).abs() < 1e-6);
        assert!((m.diffuse_color[3] - 0.5).abs() < 1e-6);
        assert!((m.roughness - 0.3).abs() < 1e-6);
        assert!((m.metallic - 0.8).abs() < 1e-6);
        assert!(m.diffuse_color_texture.is_some(), "map_Kd 未加载");
        assert_eq!(mesh.parts.len(), 1);
        assert_eq!(mesh.parts[0].material, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
