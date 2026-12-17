// USD 符合性待核：未过契约 §21 三闸
//! 是什么：FBX 导入：ASCII 7.x 与二进制 7.x 的几何子集（Vertices / PolygonVertexIndex / Normals / UV），
//!   以及全局轴与单位、材质与贴图（二进制走完整节点树解析，见 `binary.rs`）。
//! 参数和返回：is_fbx_binary(bytes)；import(path) -> Result<RawMesh, String>。
//! 一般用法：二进制读 GlobalSettings（UpAxis / UnitScaleFactor）、Objects（Geometry / Material / Texture）与 Connections，
//!   属性数组 encoding==1 走 zlib 解压；ASCII 读 `UpAxis` / `UnitScaleFactor`、`Material` `DiffuseColor` 与 `Texture` 贴图。
//! 用在案例：geom23-demo-model-io
// 2026-12-15 20:55 扩展：多材质/贴图（ASCII）、UV 逐顶点或逐角映射、按源轴上报 UpAxis、按 UnitScaleFactor 归一到米。
// 2026-12-16 补：二进制不再走「只解几何」的启发式，改为节点树解析并读全轴/单位/材质/贴图/连接。

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::super::{MeshPart, RawMaterial, RawMesh, UpAxis, load_texture_file};

/// 文件头是否为二进制 FBX。
pub fn is_fbx_binary(bytes: &[u8]) -> bool {
    bytes.starts_with(b"Kaydara FBX Binary")
}

/// 从标记后定位第一个 `a:` 数组体（到 `}`），按逗号/空白切成 token。
fn find_array(text: &str, marker: &str) -> Option<Vec<String>> {
    let at = text.find(marker)?;
    let a = text[at..].find("a:")? + at + 2; // 跳过 "a:" 本身
    let end = text[a..].find('}')? + a;
    Some(
        text[a..end]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_owned())
            .collect(),
    )
}

/// 读 GlobalSettings 里的 `UpAxis`（0=X、1=Y、2=Z）与 `UnitScaleFactor`（1 单位 = factor 厘米）。
fn parse_ascii_globals(text: &str) -> (UpAxis, f32) {
    let mut up = UpAxis::Y;
    let mut unit_scale = 1.0f32;
    for raw in text.lines() {
        let line = raw.trim();
        if !line.starts_with("P:") {
            continue;
        }
        if line.contains("\"UpAxis\"") {
            if let Some(v) = line.rsplit(',').next().and_then(|s| s.trim().parse::<i64>().ok()) {
                up = match v {
                    0 => UpAxis::X,
                    2 => UpAxis::Z,
                    _ => UpAxis::Y,
                };
            }
        } else if line.contains("\"UnitScaleFactor\"") {
            if let Some(v) = line.rsplit(',').next().and_then(|s| s.trim().parse::<f32>().ok()) {
                // UnitScaleFactor=100 → 1 单位 = 100cm = 1m；缺省 1 表示源已是米时不能乱缩。
                unit_scale = v / 100.0;
            }
        }
    }
    (up, unit_scale)
}

/// 从 `start` 行开始（该行含 `{`）收集块体，返回（结束行下标，块内各行，不含首尾）。
fn collect_block<'a>(lines: &[&'a str], start: usize) -> (usize, Vec<&'a str>) {
    let mut depth = 0i32;
    let mut body = Vec::new();
    for (i, raw) in lines.iter().enumerate().skip(start) {
        let line = raw.trim();
        let opens = line.matches('{').count() as i32;
        let closes = line.matches('}').count() as i32;
        let before = depth;
        depth += opens - closes;
        if i == start {
            if depth <= 0 {
                return (i, body);
            }
            continue;
        }
        if before >= 1 && depth <= 0 {
            return (i, body); // 块头对应的收尾 `}`
        }
        body.push(line);
    }
    (lines.len().saturating_sub(1), body)
}

/// 解析 ASCII 的 Material / Texture / Connections，并给出几何体连接的材质顺序。
///
/// 返回 `(材质表, 几何体 id → 材质下标顺序, 贴图 id → 贴图路径)`。
fn parse_ascii_materials(
    lines: &[&str],
    dir: &Path,
) -> (HashMap<i64, RawMaterial>, HashMap<i64, Vec<i64>>, HashMap<i64, String>, Vec<i64>) {
    let mut mats: HashMap<i64, RawMaterial> = HashMap::new();
    let mut mat_order: Vec<i64> = Vec::new();
    let mut tex_path: HashMap<i64, String> = HashMap::new();
    let mut geom_of_material: Vec<(i64, i64)> = Vec::new(); // (material_id, parent_id)
    let mut tex_of_material: Vec<(i64, i64, String)> = Vec::new(); // (tex_id, mat_id, prop)

    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i].trim();
        if let Some(rest) = line.strip_prefix("Material:") {
            let (end, body) = collect_block(lines, i);
            let mut parts = rest.split(',');
            let id: i64 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            let raw_name = parts
                .next()
                .map(|s| s.trim().trim_matches('"').to_owned())
                .unwrap_or_default();
            let name = raw_name.strip_prefix("Material::").unwrap_or(&raw_name).to_owned();
            let mut m = RawMaterial { name: if name.is_empty() { "material".into() } else { name }, ..RawMaterial::default() };
            for l in &body {
                if l.starts_with("P: \"DiffuseColor\"") {
                    let nums: Vec<f32> = l
                        .split(',')
                        .filter_map(|s| s.trim().trim_matches('"').parse::<f32>().ok())
                        .collect();
                    // 常见形式 "A",0.8,0.8,0.8：取最后三个当 RGB。
                    if nums.len() >= 3 {
                        let n = nums.len();
                        m.diffuse_color[0] = nums[n - 3].clamp(0.0, 1.0);
                        m.diffuse_color[1] = nums[n - 2].clamp(0.0, 1.0);
                        m.diffuse_color[2] = nums[n - 1].clamp(0.0, 1.0);
                    }
                } else if l.starts_with("P: \"TransparencyFactor\"") {
                    if let Some(v) = l.rsplit(',').next().and_then(|s| s.trim().parse::<f32>().ok()) {
                        m.diffuse_color[3] = (1.0 - v).clamp(0.0, 1.0);
                    }
                } else if l.starts_with("P: \"Opacity\"") {
                    if let Some(v) = l.rsplit(',').next().and_then(|s| s.trim().parse::<f32>().ok()) {
                        m.diffuse_color[3] = v.clamp(0.0, 1.0);
                    }
                } else if l.starts_with("P: \"Shininess\"") {
                    if let Some(v) = l.rsplit(',').next().and_then(|s| s.trim().parse::<f32>().ok()) {
                        // 0..100 的老 FBX Phong 指数：只作粗糙度兜底。
                        m.roughness = (1.0 - (v / 100.0).sqrt()).clamp(0.04, 1.0);
                    }
                }
            }
            mats.insert(id, m);
            mat_order.push(id);
            i = end;
        } else if let Some(rest) = line.strip_prefix("Texture:") {
            let (end, body) = collect_block(lines, i);
            let id: i64 = rest
                .splitn(2, ',')
                .next()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            let mut rel: Option<String> = None;
            let mut abs: Option<String> = None;
            for l in &body {
                if let Some(v) = l.strip_prefix("RelativeFilename:") {
                    rel = Some(v.trim().trim_matches('"').replace('\\', "/"));
                } else if let Some(v) = l.strip_prefix("FileName:") {
                    abs = Some(v.trim().trim_matches('"').replace('\\', "/"));
                }
            }
            if let Some(p) = rel.or(abs) {
                tex_path.insert(id, p);
            }
            i = end;
        } else if let Some(rest) = line.strip_prefix("C:") {
            let toks: Vec<String> = rest
                .split(',')
                .map(|s| s.trim().trim_matches('"').to_owned())
                .collect();
            // C: "OP", child, parent, "Property" / C: "OO", child, parent
            if toks.len() >= 3 {
                let kind = toks[0].as_str();
                let child: i64 = toks[1].parse().unwrap_or(0);
                let parent: i64 = toks[2].parse().unwrap_or(0);
                if kind == "OO" {
                    geom_of_material.push((child, parent));
                } else if kind == "OP" && toks.len() >= 4 {
                    let prop = toks[3].clone();
                    if mats.contains_key(&parent) || tex_path.contains_key(&child) {
                        tex_of_material.push((child, parent, prop));
                    }
                }
            }
            i += 1;
        } else {
            i += 1;
        }
    }

    // 贴图 → 材质：优先 DiffuseColor（基色）。
    for (tex_id, mat_id, prop) in &tex_of_material {
        if prop != "DiffuseColor" {
            continue;
        }
        if let (Some(path), Some(mat)) = (tex_path.get(tex_id), mats.get_mut(mat_id)) {
            let p = dir.join(path);
            if let Some(tex) = load_texture_file(&p) {
                mat.diffuse_color_texture = Some(tex);
            }
        }
    }
    // 兜底：没连到 DiffuseColor 的贴图，给同材质补上（只影响显示，不让贴图白丢）。
    for (tex_id, mat_id, _) in &tex_of_material {
        if let (Some(path), Some(mat)) = (tex_path.get(tex_id), mats.get_mut(mat_id)) {
            if mat.diffuse_color_texture.is_none() {
                if let Some(tex) = load_texture_file(&dir.join(path)) {
                    mat.diffuse_color_texture = Some(tex);
                }
            }
        }
    }

    // 几何体 id → 连接到的材质 id 列表（保持 Connections 顺序）。
    let mut geom_mats: HashMap<i64, Vec<i64>> = HashMap::new();
    let mat_ids: std::collections::HashSet<i64> = mat_order.iter().copied().collect();
    for (child, parent) in geom_of_material {
        if mat_ids.contains(&child) {
            geom_mats.entry(parent).or_default().push(child);
        }
    }
    (mats, geom_mats, tex_path, mat_order)
}

/// ASCII 导入：几何 + GlobalSettings + 材质。
fn import_ascii(text: &str, dir: &Path) -> Result<RawMesh, String> {
    let (up_axis, unit_scale) = parse_ascii_globals(text);
    let pos = find_array(text, "Vertices:").ok_or("ASCII FBX 缺 Vertices")?;
    let idxraw = find_array(text, "PolygonVertexIndex:").ok_or("ASCII FBX 缺 PolygonVertexIndex")?;
    let mut positions = Vec::with_capacity(pos.len() / 3);
    for c in pos.chunks(3) {
        if c.len() == 3 {
            positions.push([
                c[0].parse::<f32>().map_err(|_| "顶点坐标非法")? * unit_scale,
                c[1].parse::<f32>().map_err(|_| "顶点坐标非法")? * unit_scale,
                c[2].parse::<f32>().map_err(|_| "顶点坐标非法")? * unit_scale,
            ]);
        }
    }
    // 多边形：末索引为 -(idx+1)；同时展开成「角」列表（逐角属性按它对齐）。
    let mut polys: Vec<Vec<u32>> = Vec::new();
    let mut poly: Vec<u32> = Vec::new();
    for s in &idxraw {
        let v: i64 = s.parse().map_err(|_| "索引非法")?;
        if v < 0 {
            poly.push((-(v + 1)) as u32);
            polys.push(std::mem::take(&mut poly));
        } else {
            poly.push(v as u32);
        }
    }
    let corners_pos: Vec<u32> = polys.iter().flatten().copied().collect();
    let corner_count = corners_pos.len();

    // 法线：长度等于顶点数 → ByVertice；等于角数 → ByPolygonVertex；否则缺失（零向量由入口补）。
    let corner_normals: Vec<Option<[f32; 3]>> = match find_array(text, "Normals:") {
        Some(v) => {
            let mut nlist = Vec::with_capacity(v.len() / 3);
            for c in v.chunks(3) {
                if c.len() == 3 {
                    nlist.push([
                        c[0].parse().unwrap_or(0.0),
                        c[1].parse().unwrap_or(0.0),
                        c[2].parse().unwrap_or(0.0),
                    ]);
                }
            }
            if nlist.len() == positions.len() {
                corners_pos.iter().map(|&p| Some(nlist[p as usize])).collect()
            } else if nlist.len() == corner_count {
                nlist.into_iter().map(Some).collect()
            } else {
                vec![None; corner_count]
            }
        }
        None => vec![None; corner_count],
    };

    // UV：可能带 UVIndex（IndexToDirect）；否则按长度判断 ByPolygonVertex / ByVertice。
    let uv_raw: Vec<[f32; 2]> = find_array(text, "UV:")
        .map(|v| {
            v.chunks(2)
                .filter(|c| c.len() == 2)
                .map(|c| [c[0].parse().unwrap_or(0.0), c[1].parse().unwrap_or(0.0)])
                .collect()
        })
        .unwrap_or_default();
    let uv_index: Option<Vec<usize>> = find_array(text, "UVIndex:").map(|v| {
        v.iter().filter_map(|s| s.parse::<usize>().ok()).collect()
    });
    let corner_uv: Vec<Option<[f32; 2]>> = if uv_raw.is_empty() {
        vec![None; corner_count]
    } else if let Some(ui) = uv_index {
        if ui.len() == corner_count {
            ui.iter()
                .map(|&k| uv_raw.get(k).copied())
                .collect()
        } else if uv_raw.len() == positions.len() {
            corners_pos.iter().map(|&p| uv_raw.get(p as usize).copied()).collect()
        } else if uv_raw.len() == corner_count {
            uv_raw.iter().copied().map(Some).collect()
        } else {
            vec![None; corner_count]
        }
    } else if uv_raw.len() == corner_count {
        uv_raw.iter().copied().map(Some).collect()
    } else if uv_raw.len() == positions.len() {
        corners_pos.iter().map(|&p| uv_raw.get(p as usize).copied()).collect()
    } else {
        vec![None; corner_count]
    };

    // 材质：读 Material / Texture / Connections；几何体 id 取自 `Geometry:` 行。
    let lines: Vec<&str> = text.lines().collect();
    let (mat_map, geom_mats, _tex, mat_order) = parse_ascii_materials(&lines, dir);
    let geom_id: Option<i64> = lines
        .iter()
        .find_map(|l| l.trim().strip_prefix("Geometry:"))
        .and_then(|rest| rest.split(',').next().and_then(|s| s.trim().parse().ok()));
    let mut connected: Vec<i64> = geom_id
        .and_then(|g| geom_mats.get(&g).cloned())
        .unwrap_or_default();
    if connected.is_empty() {
        // 标准 FBX 把材质连到 Model 而不是 Geometry；本文件没建完整场景图，退回全部材质。
        connected = mat_order;
    }
    // 材质表按连接顺序排；未连接则退回空（由下面补默认）。
    let mut mat_list: Vec<RawMaterial> = Vec::new();
    let mut mat_remap: Vec<usize> = Vec::new();
    for id in &connected {
        mat_remap.push(mat_list.len());
        mat_list.push(mat_map.get(id).cloned().unwrap_or_else(RawMaterial::default));
    }
    // 逐多边形材质下标：LayerElementMaterial 的 Materials 数组（长度=多边形数）或全 0。
    let poly_materials: Vec<usize> = {
        let has_layer = text.contains("LayerElementMaterial:");
        let arr = if has_layer {
            find_array(text, "Materials:").unwrap_or_default()
        } else {
            Vec::new()
        };
        let idxs: Vec<usize> = arr.iter().filter_map(|s| s.parse::<usize>().ok()).collect();
        if idxs.len() == polys.len() {
            idxs.into_iter()
                .map(|k| mat_remap.get(k).copied().unwrap_or(0))
                .collect()
        } else {
            vec![0; polys.len()]
        }
    };

    // 输出顶点按 (position, uv, normal) 三元组去重；UV/法线缺失用 0 占位。
    let mut key_map: HashMap<(u32, u64, u64), u32> = HashMap::new();
    let mut out_positions: Vec<[f32; 3]> = Vec::new();
    let mut out_normals: Vec<[f32; 3]> = Vec::new();
    let mut out_uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut parts: Vec<MeshPart> = Vec::new();
    let mut corner = 0usize;
    for (pi, p) in polys.iter().enumerate() {
        let mat = poly_materials.get(pi).copied().unwrap_or(0);
        let mut local: Vec<u32> = Vec::with_capacity(p.len());
        for k in 0..p.len() {
            let vi = p[k];
            let uv = corner_uv.get(corner + k).copied().flatten();
            let nrm = corner_normals.get(corner + k).copied().flatten();
            let uv_bits = uv.map(|u| (u[0].to_bits() as u64) << 32 | u[1].to_bits() as u64).unwrap_or(0);
            let nrm_bits = nrm.map(|n| (n[0].to_bits() as u64) << 32 | n[1].to_bits() as u64).unwrap_or(0);
            let key = (vi, uv_bits, nrm_bits);
            let id = if let Some(&id) = key_map.get(&key) {
                id
            } else {
                let id = out_positions.len() as u32;
                key_map.insert(key, id);
                out_positions.push(positions.get(vi as usize).copied().unwrap_or([0.0; 3]));
                out_uvs.push(uv.unwrap_or([0.0; 2]));
                out_normals.push(nrm.unwrap_or([0.0; 3]));
                id
            };
            local.push(id);
        }
        corner += p.len();
        // 扇形三角化，按材质切段（相邻同材质合并）。
        for t in 1..local.len().saturating_sub(1) {
            let tri = [local[0], local[t], local[t + 1]];
            if let Some(last) = parts.last_mut()
                && last.material == mat
            {
                last.index_count += 3;
            } else {
                parts.push(MeshPart { index_start: indices.len(), index_count: 3, material: mat });
            }
            indices.extend_from_slice(&tri);
        }
    }
    if mat_list.is_empty() {
        mat_list.push(RawMaterial::default());
    }
    if parts.is_empty() {
        parts.push(MeshPart { index_start: 0, index_count: indices.len(), material: 0 });
    }
    Ok(RawMesh {
        name: "fbx".into(),
        positions: out_positions,
        normals: out_normals,
        uvs: out_uvs,
        indices,
        materials: mat_list,
        parts,
        up_axis,
    })
}

/// 导入：按文件头区分 ASCII / 二进制。
pub fn import(path: &Path) -> Result<RawMesh, String> {
    let bytes = fs::read(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mesh = if is_fbx_binary(&bytes) {
        super::binary::import_binary(&bytes, dir)?
    } else {
        let text = String::from_utf8(bytes).map_err(|e| format!("FBX 非 UTF-8：{e}"))?;
        import_ascii(&text, dir)?
    };
    mesh.validate()?;
    Ok(mesh)
}
