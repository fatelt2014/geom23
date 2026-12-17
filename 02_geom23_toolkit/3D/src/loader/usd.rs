// 部分符合USD标准：差在 §8 的材质图往返（图降维成 `RawMaterial`：常量 + 第一张贴图，图结构与绑定不保留）与 §22 的实例（只认 `NodeKind::Mesh`，不保留 `instanceable` / `references`）
// 见 00_doc/00_必读/03_geom23 USD 规范.md §7（几何）/ §8（材质节点树）/ §22（实例与集合）/ §27（方向契约）
//! 是什么：USD（`usda` / `usdz`）与格式中立网格 `RawMesh` 的互转（toolkit 层）。
//! 参数和返回：`import(&Path) -> Result<RawMesh, String>`；`export(&RawMesh, &Path) -> Result<usize, String>`。
//! 一般用法：由 `loader::{import, import_as, export}` 按 `ModelFormat::Usd` 分派；场景级（Stage）读写直接用
//!   `geom23_usd_io::{file, usda, usdz}`，本模块只做「场景里的网格 → 三角网格」与反向。
//! 用在案例：暂无。
//!
//! 方向契约（`03_geom23 USD 规范` §27）：USD 恒 Z-up、`metersPerUnit = 1`、UV 左下原点。
//! 本模块**不做任何轴交换**（不经过 `normalize_import`/`normalize_export` 的 Y-up 变换），
//! 只由 `loader` 的唯一转换点处理 UV 的 V 翻转（USD V 向上 ↔ toolkit 内部 V 向下）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use geom23_core::math::{Mat3, Vec3};
use geom23_render::material::texture::Image as TextureImage;
use geom23_usd::geom::{
    ElementType, MeshAsset, Primvar, PrimvarValues, Subset, Topology,
};
use geom23_usd::material::{
    Channel, ColorSpace, ImageRef, MaterialAsset, Source, Surface, TextureAsset, UvTransform,
};
use geom23_usd::{
    AssetPath, Binding, ColorLinear, ForwardCache, Limits, MaterialId, MeshId, Node, NodeKind, Point3,
    Purpose, ScenePath, Stage, Token, Xform,
};
use geom23_usd_io::{file, };

use super::{
    MeshPart, RawMaterial, RawMesh, UpAxis, texture_from_rgba8, texture_from_rgba8_linear,
    texture_to_rgba8, texture_to_rgba8_linear,
};

fn sanitize(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("Item");
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, '_');
    }
    out
}

fn sp(s: &str) -> Result<ScenePath, String> {
    ScenePath::parse(s).map_err(|e| format!("场景路径 `{s}` 非法：{e:?}"))
}

/// 从材质图里找第一张贴图（深度优先，供 RawMaterial 取基色贴图）。
fn first_texture(src: &Source) -> Option<geom23_usd::TextureId> {
    match src {
        Source::Tex { texture, .. } => Some(*texture),
        Source::Mul(a, b) | Source::Add(a, b) => first_texture(a).or_else(|| first_texture(b)),
        Source::Mix(a, b, c) => first_texture(a)
            .or_else(|| first_texture(b))
            .or_else(|| first_texture(c)),
        Source::NormalMap { map, .. } => first_texture(map),
        _ => None,
    }
}

/// 把 USD `TextureAsset` 的像素搬进 toolkit 贴图。
///
/// 两边行序**同口径**：`ImageRef` 与 `TextureImage` 都是「第 0 行 = `V = 0` 的底行」（§8 / §27.5），
/// 所以这里不翻行——翻行只在解码 / 编码两个边界（`loader::texture_from_bytes` / `texture_to_rgba8`）。
///
/// `linear` 决定色彩口径：颜色贴图（基色 / 自发光）走 sRGB→线性；法线 / 遮蔽 / 清漆修为线性数据贴图。
fn texture_from_ref(img: &ImageRef, linear: bool) -> Option<Arc<TextureImage>> {
    if !img.is_valid() || img.width == 0 || img.height == 0 {
        return None;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let tex = if linear {
        texture_from_rgba8_linear(w, h, &img.rgba)
    } else {
        texture_from_rgba8(w, h, &img.rgba)
    };
    Some(Arc::new(tex))
}

/// 把 toolkit 贴图编成 `ImageRef`（第 0 行 = `V = 0` 底行）；`linear` 选编码口径。
fn texture_to_ref(img: &TextureImage, linear: bool) -> ImageRef {
    let w = img.w;
    let h = img.h;
    // `texture_to_rgba8(_linear)` 给的是「顶行在前」（PNG 口径），`ImageRef` 要「`V = 0` 在前」。
    let top_first = if linear {
        texture_to_rgba8_linear(img)
    } else {
        texture_to_rgba8(img)
    };
    let mut bottom_first = top_first;
    for y in 0..h / 2 {
        let (a, b) = (y * w * 4, (h - 1 - y) * w * 4);
        for k in 0..w * 4 {
            bottom_first.swap(a + k, b + k);
        }
    }
    ImageRef::new(w as u32, h as u32, bottom_first)
}

fn color_of(src: &Source) -> Option<[f32; 3]> {
    src.const_color().map(|c| c.0)
}

/// 从标量输入拆出显式系数：`Const(v)` 或 `Mul(图, Const(v))` / `Mul(Const(v), 图)` → `Some(v)`。
/// 纯图（无显式系数）返回 `None`，由调用方按槽位默认补（通常是 1.0）。
fn source_factor(src: &Source) -> Option<f32> {
    match src {
        Source::Const(v) => Some(*v),
        Source::Mul(a, b) => match (a.const_scalar(), b.const_scalar()) {
            (Some(v), None) | (None, Some(v)) => Some(v),
            (Some(x), Some(y)) => Some(x * y),
            _ => None,
        },
        _ => None,
    }
}

/// 从颜色输入拆出显式因子：`ConstColor(c)` / `Const(v)` 或 `Mul(图, ConstColor(c))` → `Some(c)`。
fn color_factor(src: &Source) -> Option<[f32; 3]> {
    if let Some(c) = src.const_color() {
        return Some(c.0);
    }
    if let Source::Mul(a, b) = src {
        return match (a.const_color(), b.const_color()) {
            (Some(c), None) | (None, Some(c)) => Some(c.0),
            (Some(x), Some(y)) => Some([x.0[0] * y.0[0], x.0[1] * y.0[1], x.0[2] * y.0[2]]),
            _ => None,
        };
    }
    None
}

/// 导入 USD 文件中的全部可见网格（应用世界变换后合并成一份 `RawMesh`）。
///
/// - 坐标：舞台本身是 Z-up / 米，`up_axis = Z`（唯一转换点不会做轴交换）。
/// - UV：USD 是左下原点，**原样上报、不翻 V**（§27.5 `st_never_flipped`）；内部 `st` 就是这个口径。
/// - 材质：按节点/子集绑定取有效材质；基色贴图若在磁盘上能找到并解码则内嵌。
/// - 非网格 prim（灯、相机、空组）不进入 `RawMesh`（场景级请走 `geom23_usd_io`）。
pub fn import(path: &Path) -> Result<RawMesh, String> {
    let loaded = file::load(path, &Limits::DEFAULT).map_err(|e| format!("USD 导入失败：{e}"))?;
    let stage = &loaded.stage;
    let base_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();

    let mut cache = ForwardCache::new(stage.nodes.len());
    cache.update(&stage.nodes, stage.meta.start_time_code);

    let mut raw = RawMesh::default();
    raw.name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("usd")
        .to_string();
    raw.up_axis = UpAxis::Z;

    // USD 材质下标 → RawMesh 材质下标。
    let mut mat_map: Vec<(usize, usize)> = Vec::new();
    let mut tri_by_mat: Vec<(usize, Vec<u32>)> = Vec::new(); // (RawMesh 材质下标, 索引缓冲)

    for (ni, node) in stage.nodes.iter().enumerate() {
        let NodeKind::Mesh(mesh_id) = &node.payload else {
            continue;
        };
        if !cache.resolved(ni).visible {
            continue;
        }
        let Some(mesh) = stage.meshes.get(mesh_id.index()) else {
            continue;
        };
        let Some(points) = mesh.points() else {
            continue;
        };
        let world = cache.xform.world(ni as u32);
        let normal_mat = Mat3::normal_matrix(&world);
        let base = raw.positions.len() as u32;
        for p in points {
            let w = world.transform_point3(p.0);
            raw.positions.push([w.x, w.y, w.z]);
        }
        let normals = match mesh.primvar("normals").map(|pv| &pv.values) {
            Some(PrimvarValues::Normal(v)) if v.len() == points.len() => {
                let mut out = Vec::with_capacity(v.len());
                for n in v {
                    let t = normal_mat.mul_vec3(n.0);
                    let len = t.length();
                    out.push(if len > 1e-12 {
                        [t.x / len, t.y / len, t.z / len]
                    } else {
                        [0.0, 0.0, 1.0]
                    });
                }
                out
            }
            _ => vec![[0.0, 0.0, 0.0]; points.len()],
        };
        raw.normals.extend(normals);
        let uvs = match mesh.primvar("st").map(|pv| &pv.values) {
            Some(PrimvarValues::TexCoord(v)) if v.len() == points.len() => {
                v.iter().map(|t| t.0).collect::<Vec<[f32; 2]>>()
            }
            _ => vec![[0.0, 0.0]; points.len()],
        };
        raw.uvs.extend(uvs);

        // 材质：每个面先按子集归属，再退回节点有效绑定。
        let mut face_mat: Vec<Option<MaterialId>> = vec![None; mesh.topology.face_count()];
        for s in &mesh.subsets {
            if s.element_type != ElementType::Face {
                continue;
            }
            let m = geom23_usd::resolve_binding(node, Some(s), stage, Purpose::Default);
            for &fi in &s.indices {
                if let Some(slot) = face_mat.get_mut(fi as usize) {
                    *slot = m;
                }
            }
        }
        let node_default = geom23_usd::resolve_binding(node, None, stage, Purpose::Default);
        let topology = &mesh.topology;
        for face in 0..topology.face_count() {
            let start = topology.offsets[face] as usize;
            let count = topology.face_vertex_counts[face] as usize;
            if count < 3 || start + count > topology.face_vertex_indices.len() {
                continue;
            }
            let mat = face_mat[face].or(node_default);
            let raw_mat_idx = match mat {
                Some(mid) => material_to_raw(stage, mid, base_dir.as_path(), &mut mat_map, &mut raw),
                None => default_raw_material(&mut raw),
            };
            let slot = match tri_by_mat.iter().position(|(m, _)| *m == raw_mat_idx) {
                Some(p) => p,
                None => {
                    tri_by_mat.push((raw_mat_idx, Vec::new()));
                    tri_by_mat.len() - 1
                }
            };
            let tris = &mut tri_by_mat[slot].1;
            for k in 1..count - 1 {
                tris.push(base + topology.face_vertex_indices[start]);
                tris.push(base + topology.face_vertex_indices[start + k]);
                tris.push(base + topology.face_vertex_indices[start + k + 1]);
            }
        }
    }

    if raw.positions.is_empty() {
        return Err(format!("USD 文件里没有可导入的网格：{}", path.display()));
    }
    // 组装索引与子网格（按材质切段）。
    for (mat_idx, tris) in &tri_by_mat {
        let index_start = raw.indices.len();
        raw.indices.extend_from_slice(tris);
        raw.parts.push(MeshPart {
            index_start,
            index_count: tris.len(),
            material: *mat_idx,
        });
    }
    if raw.materials.is_empty() {
        raw.materials.push(RawMaterial::default());
    }
    raw.validate()?;
    Ok(raw)
}

fn default_raw_material(raw: &mut RawMesh) -> usize {
    if let Some(pos) = raw.materials.iter().position(|m| m.name == "default") {
        return pos;
    }
    raw.materials.push(RawMaterial::default());
    raw.materials.len() - 1
}

/// 把舞台里的第 `mid` 个材质转成 `RawMaterial`（带缓存）。
fn material_to_raw(
    stage: &Stage,
    mid: MaterialId,
    base_dir: &Path,
    mat_map: &mut Vec<(usize, usize)>,
    raw: &mut RawMesh,
) -> usize {
    if let Some(&(_, idx)) = mat_map.iter().find(|(usd, _)| *usd == mid.0 as usize) {
        return idx;
    }
    let Some(m) = stage.materials.get(mid.index()) else {
        return default_raw_material(raw);
    };
    let surface = &m.surface;
    let name = m
        .path
        .name()
        .map(|t| t.name().to_string())
        .unwrap_or_else(|| "material".to_string());

    let alpha = surface
        .opacity
        .const_scalar()
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    // 按贴图 id 取图；`linear` 选线性数据贴图或 sRGB 颜色贴图。
    let fetch_tid = |tid: geom23_usd::TextureId, linear: bool| -> Option<Arc<TextureImage>> {
        let tex = stage.textures.get(tid.index())?;
        // 优先磁盘贴图文件（toolkit 自己解码，能拿到完整分辨率）；否则用舞台内的像素。
        let disk_path = base_dir.join(tex.path.as_str());
        if let Ok(bytes) = std::fs::read(&disk_path) {
            let decoded = if linear {
                super::texture_from_bytes_linear(&bytes)
            } else {
                super::texture_from_bytes(&bytes)
            };
            if let Ok(t) = decoded {
                return Some(t);
            }
        }
        texture_from_ref(&tex.image, linear)
    };
    // 从材质图的 `Source` 取第一张贴图。
    let fetch_tex = |src: &Source, linear: bool| -> Option<Arc<TextureImage>> {
        fetch_tid(first_texture(src)?, linear)
    };
    let mut diffuse_color = color_of(&surface.diffuse_color).map(|c| [c[0], c[1], c[2], alpha]);
    let texture = fetch_tex(&surface.diffuse_color, false);
    if texture.is_some() && diffuse_color.is_none() {
        diffuse_color = Some([1.0, 1.0, 1.0, alpha]);
    }
    let (normal_texture, normal_scale) = match &surface.normal {
        Some(Source::NormalMap { map, scale }) => (fetch_tex(map, true), *scale),
        Some(other) => (fetch_tex(other, true), 1.0),
        None => (None, 1.0),
    };
    let occlusion_texture = fetch_tex(&surface.occlusion, true);
    let occlusion_strength = source_factor(&surface.occlusion_strength).unwrap_or(1.0);
    let emissive_texture = fetch_tex(&surface.emissive_color, false);
    let emissive_color = color_factor(&surface.emissive_color).unwrap_or(if emissive_texture.is_some() {
        [1.0; 3]
    } else {
        [0.0; 3]
    });
    let clearcoat_texture = fetch_tex(&surface.clearcoat, true);
    let clearcoat = match source_factor(&surface.clearcoat) {
        Some(v) => v,
        None if clearcoat_texture.is_some() => 1.0,
        None => 0.0,
    };
    let clearcoat_roughness_texture = fetch_tex(&surface.clearcoat_roughness, true);
    let clearcoat_roughness = match source_factor(&surface.clearcoat_roughness) {
        Some(v) => v,
        None if clearcoat_roughness_texture.is_some() => 1.0,
        None => 0.01,
    };
    // 金属/粗糙：USD 分开存；两者引用同一张贴图时还原成 glTF 的打包槽位。
    let mr_tex_id = match (first_texture(&surface.metallic), first_texture(&surface.roughness)) {
        (Some(a), Some(b)) if a == b => Some(a),
        _ => None,
    };
    let metallic_roughness_texture = mr_tex_id.and_then(|tid| fetch_tid(tid, true));
    let metallic = match source_factor(&surface.metallic) {
        Some(v) => v,
        None if first_texture(&surface.metallic).is_some() => 1.0,
        None => 0.0,
    };
    let roughness = match source_factor(&surface.roughness) {
        Some(v) => v,
        None if first_texture(&surface.roughness).is_some() => 1.0,
        None => 0.5,
    };
    let rm = RawMaterial {
        name,
        diffuse_color: diffuse_color.unwrap_or([0.8, 0.8, 0.8, alpha]),
        metallic,
        roughness,
        diffuse_color_texture: texture,
        metallic_roughness_texture,
        normal_texture,
        normal_scale,
        occlusion_texture,
        occlusion_strength,
        emissive_color,
        emissive_texture,
        emissive_strength: source_factor(&surface.emissive_strength).unwrap_or(1.0),
        clearcoat,
        clearcoat_roughness,
        clearcoat_texture,
        clearcoat_roughness_texture,
        // USD `UsdPreviewSurface` 没有独立清漆法线输入，不伪造槽位。
        clearcoat_normal_texture: None,
        clearcoat_normal_scale: 1.0,
    };
    let idx = raw.add_material(rm);
    mat_map.push((mid.0 as usize, idx));
    idx
}

/// 线性颜色是否为纯白（=1 时不额外乘 factor，直接返回贴图源）。
fn is_white(c: ColorLinear) -> bool {
    c.0.iter().all(|v| (*v - 1.0).abs() < 1e-6)
}

/// 把一张 toolkit 贴图写到 `base_dir/file_name`（PNG），并在舞台贴图池登记，返回 `TextureId`。
///
/// `linear` 决定编码口径：颜色贴图按 sRGB 编码；法线 / 遮蔽 / 清漆粗糙度等数据贴图线性原样
/// （USD规范要求：数据贴图 `ColorSpace::Linear`，禁止走 gamma，§2 / M15）。
fn add_usd_texture(
    stage: &mut Stage,
    base_dir: &Path,
    file_name: &str,
    tex: &TextureImage,
    linear: bool,
) -> Result<geom23_usd::TextureId, String> {
    let rgba = if linear {
        texture_to_rgba8_linear(tex)
    } else {
        texture_to_rgba8(tex)
    };
    let png = geom23_2d::image::png::encode::encode_rgba(tex.w, tex.h, &rgba);
    let full = base_dir.join(file_name);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("USD 导出：建贴图目录失败：{e}"))?;
    }
    std::fs::write(&full, &png).map_err(|e| format!("USD 导出：写贴图失败：{e}"))?;
    let asset_path = AssetPath::new(file_name)
        .ok_or_else(|| format!("USD 导出：资源路径非法 `{file_name}`"))?;
    let space = if linear {
        ColorSpace::Linear
    } else {
        ColorSpace::Srgb
    };
    let tid = geom23_usd::TextureId(stage.textures.len() as u32);
    stage.textures.push(TextureAsset::new(
        asset_path,
        texture_to_ref(tex, linear),
        space,
    ));
    Ok(tid)
}

/// 导出 `RawMesh` 为单层 `.usda`（必要时同目录写 `textures/*.png` 贴图文件）。
///
/// 输入 `mesh` 是 toolkit 内部约定：位置已是世界 Z-up / 米，UV 为「V 向下」；
/// 本函数只把 UV 翻回 USD 的左下原点，**不做轴交换**，舞台恒 `upAxis = Z` / `metersPerUnit = 1`。
pub fn export(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
    mesh.validate()?;
    let tri_count = mesh.indices.len() / 3;
    if tri_count == 0 {
        return Err("USD 导出：网格没有三角形".into());
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Mesh");
    let mesh_name = sanitize(stem);
    let base_dir: PathBuf = path.parent().map(Path::to_path_buf).unwrap_or_default();

    let mut stage = Stage::new();
    let world = sp("/World")?;
    let assets = sp("/World/Assets")?;
    let looks = sp("/World/Looks")?;
    let mesh_path = sp(&format!("/World/Assets/{mesh_name}"))?;
    stage.nodes.push(Node::group(world, None));
    stage.nodes.push(Node::group(assets.clone(), Some(0)));
    stage.nodes.push(Node::group(looks.clone(), Some(0)));

    // ---- 网格 ----
    let pv_points: Vec<Point3> = mesh
        .positions
        .iter()
        .map(|p| Point3(Vec3::new(p[0], p[1], p[2])))
        .collect();
    let mut primvars = vec![Primvar {
        name: Token::intern("points"),
        role: geom23_usd::Role::Point,
        interpolation: geom23_usd::Interpolation::Vertex,
        values: PrimvarValues::Point(pv_points),
        indices: None,
    }];
    if mesh.normals.len() == mesh.positions.len() {
        primvars.push(Primvar {
            name: Token::intern("normals"),
            role: geom23_usd::Role::Normal,
            interpolation: geom23_usd::Interpolation::Vertex,
            values: PrimvarValues::Normal(
                mesh.normals
                    .iter()
                    .map(|n| geom23_usd::Normal3(Vec3::new(n[0], n[1], n[2])))
                    .collect(),
            ),
            indices: None,
        });
    }
    if mesh.uvs.len() == mesh.positions.len() {
        // `st` 原样写出：USD 与内部都是左下原点、`V` 向上（§27.5），导出不是转换点。
        primvars.push(Primvar {
            name: Token::intern("st"),
            role: geom23_usd::Role::TexCoord,
            interpolation: geom23_usd::Interpolation::Vertex,
            values: PrimvarValues::TexCoord(
                mesh.uvs.iter().map(|uv| geom23_usd::TexCoord2([uv[0], uv[1]])).collect(),
            ),
            indices: None,
        });
    }
    let topology = Topology::new(vec![3u32; tri_count], mesh.indices.clone())
        .map_err(|e| format!("USD 导出：拓扑非法：{e}"))?;
    let mut mesh_asset = MeshAsset::new(mesh_path.clone(), topology, primvars);

    // ---- 材质 + 贴图 ----
    let mats = if mesh.materials.is_empty() {
        vec![RawMaterial::default()]
    } else {
        mesh.materials.clone()
    };
    let mut mat_ids: Vec<MaterialId> = Vec::with_capacity(mats.len());
    for (i, m) in mats.iter().enumerate() {
        let mname = format!("{}_{}", sanitize(&m.name), i);
        let mpath = sp(&format!("/World/Looks/{mname}"))?;
        let mut surface = Surface::default();

        // 基色：颜色贴图（sRGB）乘 factor；无贴图走常量。
        let base_factor = ColorLinear([m.diffuse_color[0], m.diffuse_color[1], m.diffuse_color[2]]);
        if let Some(tex) = &m.diffuse_color_texture {
            let file_name = format!("textures/{mname}.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, false)?;
            let tex_src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::Rgb,
                space: ColorSpace::Srgb,
            };
            surface.diffuse_color = if is_white(base_factor) {
                tex_src
            } else {
                Source::Mul(Box::new(tex_src), Box::new(Source::ConstColor(base_factor)))
            };
        } else {
            surface.diffuse_color = Source::ConstColor(base_factor);
        }
        if let Some(tex) = &m.metallic_roughness_texture {
            // glTF 打包贴图：B=金属度、G=粗糙度；USD 拆成两个通道引用同一贴图。
            let file_name = format!("textures/{mname}_metallic_roughness.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, true)?;
            let metal_src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::B,
                space: ColorSpace::Linear,
            };
            surface.metallic = if (m.metallic - 1.0).abs() < 1e-6 {
                metal_src
            } else {
                Source::Mul(Box::new(metal_src), Box::new(Source::Const(m.metallic)))
            };
            let rough_src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::G,
                space: ColorSpace::Linear,
            };
            surface.roughness = if (m.roughness - 1.0).abs() < 1e-6 {
                rough_src
            } else {
                Source::Mul(Box::new(rough_src), Box::new(Source::Const(m.roughness)))
            };
        } else {
            surface.metallic = Source::Const(m.metallic);
            surface.roughness = Source::Const(m.roughness);
        }
        surface.opacity = Source::Const(m.diffuse_color[3]);

        // 法线：`Source::NormalMap`（切线空间，线性数据贴图）。
        if let Some(tex) = &m.normal_texture {
            let file_name = format!("textures/{mname}_normal.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, true)?;
            let map = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::Rgb,
                space: ColorSpace::Linear,
            };
            surface.normal = Some(Source::NormalMap {
                map: Box::new(map),
                scale: m.normal_scale,
            });
        }
        // 遮蔽：贴图（R 通道，线性）与强度。
        if let Some(tex) = &m.occlusion_texture {
            let file_name = format!("textures/{mname}_occlusion.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, true)?;
            surface.occlusion = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::R,
                space: ColorSpace::Linear,
            };
        }
        surface.occlusion_strength = Source::Const(m.occlusion_strength);

        // 自发光：颜色（线性）与贴图（sRGB）相乘，再带强度。
        let emissive_factor = ColorLinear(m.emissive_color);
        if let Some(tex) = &m.emissive_texture {
            let file_name = format!("textures/{mname}_emissive.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, false)?;
            let emissive_src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::Rgb,
                space: ColorSpace::Srgb,
            };
            surface.emissive_color = if is_white(emissive_factor) {
                emissive_src
            } else {
                Source::Mul(
                    Box::new(emissive_src),
                    Box::new(Source::ConstColor(emissive_factor)),
                )
            };
        } else {
            surface.emissive_color = Source::ConstColor(emissive_factor);
        }
        surface.emissive_strength = Source::Const(m.emissive_strength);

        // 清漆：强度（R 通道）与粗糙度（G 通道）贴图可走图，系数与贴图相乘。
        surface.clearcoat = if let Some(tex) = &m.clearcoat_texture {
            let file_name = format!("textures/{mname}_clearcoat.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, true)?;
            let src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::R,
                space: ColorSpace::Linear,
            };
            if (m.clearcoat - 1.0).abs() < 1e-6 {
                src
            } else {
                Source::Mul(Box::new(src), Box::new(Source::Const(m.clearcoat)))
            }
        } else {
            Source::Const(m.clearcoat)
        };
        surface.clearcoat_roughness = if let Some(tex) = &m.clearcoat_roughness_texture {
            let file_name = format!("textures/{mname}_clearcoat_roughness.png");
            let tid = add_usd_texture(&mut stage, &base_dir, &file_name, tex, true)?;
            let src = Source::Tex {
                texture: tid,
                uv: UvTransform::default(),
                channel: Channel::G,
                space: ColorSpace::Linear,
            };
            if (m.clearcoat_roughness - 1.0).abs() < 1e-6 {
                src
            } else {
                Source::Mul(Box::new(src), Box::new(Source::Const(m.clearcoat_roughness)))
            }
        } else {
            Source::Const(m.clearcoat_roughness)
        };
        let id = MaterialId(stage.materials.len() as u32);
        stage.materials.push(MaterialAsset::new(mpath, surface));
        mat_ids.push(id);
    }

    // 按子网格给面分组（USD 子集），整块网格兜底绑定材质 0。
    let mut node = Node::with_payload(
        mesh_path.clone(),
        Some(1),
        Xform::identity(),
        NodeKind::Mesh(MeshId(0)),
    );
    node.bindings
        .push(Binding::weaker(mat_ids[0], Purpose::Default));
    if !mesh.parts.is_empty() {
        let mut grouped: Vec<(usize, Vec<u32>)> = Vec::new(); // (MaterialId 下标, 面下标)
        for p in &mesh.parts {
            if p.index_start % 3 != 0 || p.index_count % 3 != 0 {
                continue;
            }
            let mi = p.material.min(mat_ids.len() - 1);
            let faces = (p.index_start / 3)..((p.index_start + p.index_count) / 3);
            match grouped.iter_mut().find(|(m, _)| *m == mi) {
                Some((_, v)) => v.extend(faces.map(|f| f as u32)),
                None => grouped.push((mi, faces.map(|f| f as u32).collect())),
            }
        }
        for (k, (mi, faces)) in grouped.into_iter().enumerate() {
            let mut sub = Subset::material_bind(
                &format!("subset_{k}"),
                ElementType::Face,
                faces,
            );
            sub.material = Some(mat_ids[mi]);
            mesh_asset.subsets.push(sub);
        }
    }
    stage.meshes.push(mesh_asset);
    stage.nodes.push(node);

    // 出图设置：不强制指定相机（保持层默认）；分辨率不写即用默认。

    // 写出：`.usdz` → zip 归档（内含 `<stem>.usda`）；其余（`.usda` / `.usd`）→ 单层 usda 文本。
    let is_usdz = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("usdz"));
    let saved = if is_usdz {
        file::save_usdz(path, &stage, None)
    } else {
        file::save(path, &stage, None)
    }
    .map_err(|e| format!("USD 导出失败：{e}"))?;
    Ok(saved.bytes)
}

/// 舞台里是否存在指定路径的节点（导出后自检辅助，测试用）。
pub fn stage_has_mesh(stage: &Stage, name: &str) -> bool {
    stage
        .nodes
        .iter()
        .any(|n| matches!(n.payload, NodeKind::Mesh(_)) && n.path.as_str().ends_with(name))
}
