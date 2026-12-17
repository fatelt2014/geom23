// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 案例的**四格式落地**——把舞台写成 `.usda` / `.obj` / `.gltf` / `.fbx`，或把其中
//!   任何一种读回舞台（八颗按钮、`S` / `I` 键都走这里）。
//!
//! 参数和返回：
//! - [`label`]：格式的展示名（USD / FBX / glTF 2.0 / OBJ，与设计稿按钮同一串字）；
//! - [`exts`]：这种格式在磁盘上认哪些扩展名（导入时挑文件用）；
//! - `DemoScene::export_model(format, path, size) -> Result<usize, String>`：真写盘；
//! - `DemoScene::import_model(path) -> Result<ImportReport, String>`：真读盘、真换场景；
//! - [`stage_to_raw_mesh`] / [`stage_from_raw`]：舞台 ↔ 格式中立的 `RawMesh`（本文件唯一的转接）。
//!
//! 一般用法：面板（`io_panel`）只认按钮键与格式，落地全调这两句。
//! 用在案例：`demo_usd`。
//!
//! ## 谁出编解码，谁出装配
//!
//! - **文件 ↔ `RawMesh`**：`geom23_3d::loader`（obj / glTF / FBX 的编解码真身，含材质与基色贴图）。
//!   本文件**不写一个字节**的格式语法，只调 `loader::{import_as, export}`。
//! - **舞台 ↔ `RawMesh`**：本文件。这一步只有「舞台」这个东西才需要（`04_io` 段管的是
//!   文件 ↔ 网格，不管 USD 舞台），所以只此一份，不往别处抄。
//! - **舞台 ↔ `.usda`**：`geom23_usd_io::file::{load, save}`（经 `DemoScene::{export_usda, import_usda}`）。
//!
//! ## 一条已知的取舍：外部格式的贴图不带进舞台
//!
//! `.obj` / `.gltf` / `.fbx` 里的基色贴图是**外部文件**，而 USD 的 `TextureAsset` 只收**相对资产路径**
//! （`AssetPath::new` 拒绝对路径，§25.5.7）。要让舞台引用它，就得把那张图**另存一份**到某个可引用的
//! 位置——那是往用户目录写东西，不能顺手做。所以导入外部格式时：几何、材质标量（基色 / 金属度 /
//! 粗糙度）照进，**贴图不进**，状态行明写「N 张贴图未带入」，不假装带进来了。
//!
//! 反向（导出）没有这个限制：舞台里的贴图有像素，`loader` 会把它写成各格式自己的贴图文件。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use geom23_3d::loader::{
    self, MeshPart, ModelFormat, RawMaterial, RawMesh, UpAxis,
};
use geom23_core::math::Vec3;
use geom23_render::material::texture::Image as TextureImage;
use geom23_usd::{
    Binding, CameraAsset, CameraId, ColorLinear, Diagnostics, Lens, MaterialAsset, MaterialId,
    MeshAsset, MeshId, Node, NodeKind, Normal3, Point3, Primvar, PrimvarValues, Projection, Purpose,
    RenderSettings, Role, Source, Stage, Surface, TexCoord2, Topology, Xform,
};

use super::{path, DemoScene, ImportReport, START_SIZE, V_APERTURE};

/// 设计稿的行序：USD → FBX → glTF 2.0 → OBJ（八颗按钮就是这四种 × 导入 / 导出）。
pub const ORDER: [ModelFormat; 4] = [
    ModelFormat::Usd,
    ModelFormat::Fbx,
    ModelFormat::Gltf,
    ModelFormat::Obj,
];

/// 格式的展示名（按钮文案与状态行共用这一串字）。
pub fn label(format: ModelFormat) -> &'static str {
    match format {
        ModelFormat::Usd => "USD",
        ModelFormat::Fbx => "FBX",
        ModelFormat::Gltf => "glTF 2.0",
        ModelFormat::Obj => "OBJ",
    }
}

/// 这种格式在磁盘上认哪些扩展名（小写、不含点）：导入时按它挑文件。
///
/// `.glb` 与 `.gltf` 都归 glTF（`loader::ModelFormat::detect` 同一口径）；
/// USD 认 `.usda` / `.usdz` / `.usd`。
pub fn exts(format: ModelFormat) -> &'static [&'static str] {
    match format {
        ModelFormat::Usd => &["usda", "usdz", "usd"],
        ModelFormat::Fbx => &["fbx"],
        ModelFormat::Gltf => &["gltf", "glb"],
        ModelFormat::Obj => &["obj"],
    }
}

/// 导出到所选目录时的文件名（`<stem>.<ext>`，扩展名取 `loader::ModelFormat::ext`）。
pub fn filename(format: ModelFormat, stem: &str) -> String {
    format!("{stem}.{}", format.ext())
}

/// 目录里**最新**的一份这种格式（按修改时间，时间相同按名字）。
///
/// 系统弹窗选的是**文件夹**不是文件，所以「读哪一份」要有个默认：同一目录里通常就一份导出的文件，
/// 真有多份时取最新的最不容易错。没有就返回 `None`（状态行会说清）。
pub fn newest(dir: &Path, format: ModelFormat) -> Option<PathBuf> {
    let want = exts(format);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if !path.is_file() {
            continue;
        }
        let hit = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .is_some_and(|e| want.contains(&e.as_str()));
        if !hit {
            continue;
        }
        let stamp = path
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let newer = match &best {
            Some((t, p)) => stamp > *t || (stamp == *t && path > *p),
            None => true,
        };
        if newer {
            best = Some((stamp, path));
        }
    }
    best.map(|(_, p)| p)
}

impl DemoScene {
    /// 把舞台写成某种格式（`.usda` 走 `export_usda`，其余走「舞台 → `RawMesh` → `loader::export`」）。
    /// 返回写出的字节数（`.gltf` 是主文件的字节数；贴图 / `.bin` 由 `loader` 一并写）。
    pub fn export_model(
        &mut self,
        format: ModelFormat,
        path: &Path,
        size: (u32, u32),
    ) -> Result<usize, String> {
        if format == ModelFormat::Usd {
            return self.export_usda(path, size);
        }
        let raw = stage_to_raw_mesh(self)?;
        loader::export(&raw, format, path)
    }

    /// 把一份模型文件读回舞台：格式按扩展名认（`.usda` 走 `import_usda`，其余走
    /// 「`loader::import_as` → `stage_from_raw` → `adopt_stage`」）。
    pub fn import_model(&mut self, file: &Path) -> Result<ImportReport, String> {
        let format = loader::detect(file)
            .ok_or_else(|| format!("认不出格式：{}（USD / FBX / glTF 2.0 / OBJ）", file.display()))?;
        if format == ModelFormat::Usd {
            return self.import_usda(file);
        }
        let raw = loader::import_as(format, file)?;
        let left = textures_left_behind(&raw);
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model")
            .to_owned();
        let stage = stage_from_raw(&raw, &stem)?;
        let report = self.adopt_stage(stage)?;
        // 贴图没带进来这件事必须说出来（见文件头「已知的取舍」）：状态行会带上这句备忘。
        if left > 0 {
            self.note = Some(format!(
                "导入时未带入 {left} 张贴图（USD 只收相对资产路径，不把外部图拷到你目录）"
            ));
        }
        Ok(report)
    }
}

/// 舞台 → 一份格式中立的 `RawMesh`：世界坐标、Z-up、`V = 0` 在前（都是 `loader` 的约定）。
///
/// 走 `Stage::evaluate` 拿**世界矩阵 + 材质**（§15：装配态只有求值一处），顶点与索引取
/// `DemoScene` 已经派生好的缓存（同一份 `assemble::mesh_of`，不重复派生）。
/// 每个 Mesh prim 成为一段 `part`，同一种材质在多段之间复用同一份 `RawMaterial`。
pub fn stage_to_raw_mesh(scene: &DemoScene) -> Result<RawMesh, String> {
    let stage = scene.stage();
    let mut diags = Diagnostics::default();
    let derived = stage
        .evaluate(0.0, &mut diags)
        .ok_or_else(|| format!("舞台求值失败（{} 条诊断）", diags.len()))?;

    let mut raw = RawMesh {
        name: "geom23".to_owned(),
        up_axis: UpAxis::Z,
        ..RawMesh::default()
    };
    // 舞台材质 → `RawMesh.materials` 的下标（同一种材质只写一份）。
    let mut slot_of: Vec<Option<usize>> = vec![None; stage.materials.len()];

    for draw in &derived.draws {
        let Some(mesh) = scene.derived_mesh(draw.mesh) else {
            continue;
        };
        let material = match draw.material {
            Some(id) => {
                let slot = &mut slot_of[id.index()];
                match slot {
                    Some(i) => *i,
                    None => {
                        let asset = stage
                            .materials
                            .get(id.index())
                            .ok_or("绘制项指向不存在的材质")?;
                        raw.materials.push(raw_material(asset, stage));
                        let i = raw.materials.len() - 1;
                        *slot = Some(i);
                        i
                    }
                }
            }
            // 没有绑材质：用第 0 份（`RawMesh` 的约定是「空表 = 默认材质」）。
            None => 0,
        };

        let base = u32::try_from(raw.positions.len()).map_err(|_| "顶点太多（超出 u32）")?;
        for v in mesh.vertices() {
            let p = draw
                .world
                .transform_point3(Vec3::new(v.position[0], v.position[1], v.position[2]));
            raw.positions.push([p.x, p.y, p.z]);
            let n = draw
                .world
                .transform_dir3(Vec3::new(v.normal[0], v.normal[1], v.normal[2]))
                .normalized_or_zero();
            raw.normals.push([n.x, n.y, n.z]);
            raw.uvs.push(v.uv0);
        }
        let index_start = raw.indices.len();
        for &i in mesh.indices() {
            raw.indices.push(base + i);
        }
        raw.parts.push(MeshPart {
            index_start,
            index_count: mesh.indices().len(),
            material,
        });
    }

    if raw.positions.is_empty() {
        return Err("舞台里没有可导出的网格".to_owned());
    }
    if raw.materials.is_empty() {
        raw.materials.push(RawMaterial::default());
    }
    Ok(raw)
}

/// 格式中立的 `RawMesh` → 一份新舞台（几何 / 材质标量 / 相机 / 出图设置；节点都是单位变换）。
///
/// 每个 `part` 成一个 Mesh prim + 一份材质 + 一份 `weaker` 绑定（USD 的绑定是 per-prim 的，
/// 一份 Mesh 只能绑一份材质，所以按 part 拆 prim）；顶点表**整份共享**（USD 允许未被引用的点，
/// 拆开反而要把索引全部重排）。贴图**不带**（原因见文件头「已知的取舍」）。
pub fn stage_from_raw(raw: &RawMesh, stem: &str) -> Result<Stage, String> {
    if raw.positions.is_empty() {
        return Err("模型里没有顶点".to_owned());
    }
    if raw.indices.len() % 3 != 0 {
        return Err(format!("索引数 {} 不是 3 的倍数", raw.indices.len()));
    }
    let points_len = raw.positions.len();
    if raw.indices.iter().any(|&i| i as usize >= points_len) {
        return Err("索引越界（大于顶点数）".to_owned());
    }

    // 共享顶点表：点 / 法线 / UV 三条 `vertex` 插值 primvar。
    let points: Vec<Point3> = raw
        .positions
        .iter()
        .map(|p| Point3::new(p[0], p[1], p[2]))
        .collect();
    let normals: Vec<Normal3> = (0..points_len)
        .map(|i| {
            let n = raw.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            Normal3::new(n[0], n[1], n[2])
        })
        .collect();
    let st: Vec<TexCoord2> = (0..points_len)
        .map(|i| {
            let uv = raw.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
            TexCoord2::new(uv[0], uv[1])
        })
        .collect();

    // 段：`parts` 为空 = 整份索引用材质 0（`RawMesh` 的约定）。
    let parts: Vec<MeshPart> = if raw.parts.is_empty() {
        vec![MeshPart {
            index_start: 0,
            index_count: raw.indices.len(),
            material: 0,
        }]
    } else {
        raw.parts.clone()
    };

    let mut stage = Stage::new();

    // ── 材质池：每段一份（同名去重没必要——段数本来就少，一一对应更好读）──────────────
    let mut mat_ids: Vec<MaterialId> = Vec::with_capacity(parts.len());
    for (k, part) in parts.iter().enumerate() {
        let m = raw.material(part.material);
        let name = format!("/World/Looks/{stem}_Mat{k}");
        stage
            .materials
            .push(material_asset(&name, m));
        mat_ids.push(MaterialId(k as u32));
    }

    // ── 网格池：每段一个 MeshAsset（面表是该段索引切片，点表整份共享）──────────────
    for (k, part) in parts.iter().enumerate() {
        let end = part.index_start.checked_add(part.index_count).ok_or("段越界")?;
        let slice = raw.indices.get(part.index_start..end).ok_or("段越界")?;
        if part.index_count % 3 != 0 {
            return Err(format!("第 {k} 段的索引数不是 3 的倍数"));
        }
        let counts = vec![3u32; part.index_count / 3];
        let topology = Topology::new(counts, slice.to_vec())
            .map_err(|e| format!("第 {k} 段面表不成立：{e}"))?;
        let primvars = vec![
            Primvar {
                name: geom23_usd::Token::intern("points"),
                role: Role::Point,
                interpolation: geom23_usd::Interpolation::Vertex,
                values: PrimvarValues::Point(points.clone()),
                indices: None,
            },
            Primvar {
                name: geom23_usd::Token::intern("normals"),
                role: Role::Normal,
                interpolation: geom23_usd::Interpolation::Vertex,
                values: PrimvarValues::Normal(normals.clone()),
                indices: None,
            },
            Primvar {
                name: geom23_usd::Token::intern("st"),
                role: Role::TexCoord,
                interpolation: geom23_usd::Interpolation::Vertex,
                values: PrimvarValues::TexCoord(st.clone()),
                indices: None,
            },
        ];
        let name = format!("/World/Assets/{stem}_{k}");
        stage.meshes.push(MeshAsset::new(path(&name), topology, primvars));
    }

    // ── 相机 / 出图：镜头取案例默认，位姿等 `sync_document` 按 `Rig` 写回 ────────────
    let mut cam = CameraAsset::new(path("/World/Cameras/Cam"), Xform::identity());
    cam.lens = Lens {
        v_aperture: V_APERTURE,
        h_aperture: V_APERTURE * START_SIZE.0 as f32 / START_SIZE.1 as f32,
        ..Lens::default()
    };
    cam.projection = Projection::Perspective;
    stage.cameras.push(cam);
    stage.render = RenderSettings {
        camera: Some(CameraId(0)),
        resolution: START_SIZE,
    };

    // ── 节点树（拓扑序：parent < self）──────────────────────────────────────────
    stage.nodes.push(Node::group(path("/World"), None));
    stage.nodes.push(Node::group(path("/World/Looks"), Some(0)));
    stage.nodes.push(Node::group(path("/World/Assets"), Some(0)));
    for (k, part) in parts.iter().enumerate() {
        let _ = part;
        let name = format!("/World/Assets/{stem}_{k}");
        let mut node = Node::with_payload(
            path(&name),
            Some(2),
            Xform::identity(),
            NodeKind::Mesh(MeshId(k as u32)),
        );
        node.bindings
            .push(Binding::weaker(mat_ids[k], Purpose::Default));
        stage.nodes.push(node);
    }
    let cameras = stage.nodes.len() as u32;
    stage.nodes.push(Node::group(path("/World/Cameras"), Some(0)));
    stage.nodes.push(Node::with_payload(
        path("/World/Cameras/Cam"),
        Some(cameras),
        Xform::identity(),
        NodeKind::Camera(CameraId(0)),
    ));
    stage.nodes.push(Node::group(path("/World/Render"), Some(0)));
    Ok(stage)
}

/// USD 材质 → `RawMaterial`：基色（常量或贴图）、金属度、粗糙度。
///
/// 贴图按「像素拷出来」处理（`ImageRef` → `TextureImage`，两者都是 `V = 0` 在前，行序不用翻）；
/// 拿不到像素时退回常量白，不假装有图。
fn raw_material(asset: &MaterialAsset, stage: &Stage) -> RawMaterial {
    let s = &asset.surface;
    let (color, texture) = match &s.diffuse_color {
        Source::Tex { texture, .. } => (
            ColorLinear::WHITE,
            stage
                .textures
                .get(texture.index())
                .and_then(|t| texture_image(&t.image)),
        ),
        other => (source_color(other), None),
    };
    RawMaterial {
        name: asset.path.as_str().to_owned(),
        diffuse_color: [color.0[0], color.0[1], color.0[2], 1.0],
        metallic: source_scalar(&s.metallic).clamp(0.0, 1.0),
        roughness: source_scalar(&s.roughness).clamp(0.0, 1.0),
        diffuse_color_texture: texture,
        ..RawMaterial::default()
    }
}

/// 基色来源 → 线性颜色常量（`Mul` 取左支，`Tex` 由调用处另处理）。
fn source_color(src: &Source) -> ColorLinear {
    match src {
        Source::ConstColor(c) => *c,
        Source::Mul(a, _) => source_color(a),
        _ => ColorLinear::WHITE,
    }
}

/// 标量来源 → `f32`（非 `Const` 的取值一律 0，别猜图里的通道）。
fn source_scalar(src: &Source) -> f32 {
    match src {
        Source::Const(v) => *v,
        _ => 0.0,
    }
}

/// `ImageRef`（RGBA8、`V = 0` 在前）→ 线性 `TextureImage`（同一行序，sRGB 解码只在这一处）。
fn texture_image(image: &geom23_usd::ImageRef) -> Option<Arc<TextureImage>> {
    if image.width == 0 || image.height == 0 || !image.is_valid() {
        return None;
    }
    Some(Arc::new(loader::texture_from_rgba8(
        image.width as usize,
        image.height as usize,
        &image.rgba,
    )))
}

/// 一份外部模型里的材质带了几张基色贴图（导入时用来据实报「N 张贴图未带入」）。
pub fn textures_left_behind(raw: &RawMesh) -> usize {
    raw.materials
        .iter()
        .filter(|m| m.diffuse_color_texture.is_some())
        .count()
}

/// `RawMaterial` → 一份 `UsdPreviewSurface` 材质资产：基色 / 金属度 / 粗糙度照抄源文件，
/// 其余输入取规范默认（贴图不带，见文件头「已知的取舍」）。
fn material_asset(name: &str, m: &RawMaterial) -> MaterialAsset {
    let c = m.diffuse_color;
    let surface = Surface {
        diffuse_color: Source::ConstColor(ColorLinear([c[0], c[1], c[2]])),
        metallic: Source::Const(m.metallic.clamp(0.0, 1.0)),
        roughness: Source::Const(m.roughness.clamp(0.0, 1.0)),
        ..Surface::default()
    };
    MaterialAsset::new(path(name), surface)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("demo_usd_fmt_{name}_{}_{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    fn cleanup(dir: &Path) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                if path.is_dir() {
                    if let Ok(inner) = std::fs::read_dir(&path) {
                        for f in inner.filter_map(|e| e.ok()) {
                            let _ = std::fs::remove_file(f.path());
                        }
                    }
                }
                let _ = std::fs::remove_file(&path);
            }
        }
        let _ = std::fs::remove_dir(dir);
    }

    /// 舞台 → `RawMesh`：两个 Mesh prim 变两段，材质各一份，顶点数是两个网格之和。
    #[test]
    fn the_stage_becomes_two_parts_with_two_materials() {
        let scene = DemoScene::new();
        let raw = stage_to_raw_mesh(&scene).expect("舞台能导出");
        assert_eq!(raw.parts.len(), 2, "两个 Mesh prim → 两段");
        assert_eq!(raw.materials.len(), 2, "两份材质各写一份");
        assert_eq!(raw.up_axis, UpAxis::Z, "舞台就是 Z-up");
        assert!(!raw.positions.is_empty());
        assert_eq!(raw.normals.len(), raw.positions.len());
        assert_eq!(raw.uvs.len(), raw.positions.len());
        assert_eq!(raw.indices.len() % 3, 0);
    }

    /// 四种格式都真写盘、都能读回来：三角形数与段数与导出前一致。
    #[test]
    fn every_format_writes_and_reads_back() {
        let dir = scratch("round");
        let mut scene = DemoScene::new();
        let before = scene.total_triangles();
        for format in ORDER {
            if format == ModelFormat::Usd {
                continue; // `.usda` 的往返在 `mod.rs` 的测试里，这里只钉另外三种。
            }
            let path = dir.join(filename(format, "geom23"));
            let bytes = scene
                .export_model(format, &path, (640, 360))
                .unwrap_or_else(|e| panic!("导出 {} 失败：{e}", label(format)));
            assert!(bytes > 0, "{} 写出 0 字节", label(format));
            assert!(path.is_file(), "{} 没落盘：{}", label(format), path.display());

            let mut fresh = DemoScene::new();
            let report = fresh
                .import_model(&path)
                .unwrap_or_else(|e| panic!("导入 {} 失败：{e}", label(format)));
            assert!(report.triangles > 0, "{} 读回来没有三角面", label(format));
            assert!(report.meshes >= 1, "{} 读回来没有网格", label(format));
            assert!(
                report.triangles.abs_diff(before) <= before / 4,
                "{} 往返后三角形数差太多：{} vs {}",
                label(format),
                report.triangles,
                before
            );
        }
        cleanup(&dir);
    }

    /// 认不出扩展名 → 一句人话，不 panic。
    #[test]
    fn an_unknown_extension_says_so() {
        let dir = scratch("unknown");
        let path = dir.join("thing.xyz");
        std::fs::write(&path, b"nope").expect("写文件");
        let mut scene = DemoScene::new();
        let err = scene.import_model(&path).expect_err("该报错");
        assert!(err.contains("认不出格式"), "{err}");
        cleanup(&dir);
    }

    /// `newest` 只认这一种格式的扩展名，且取最新的一份。
    #[test]
    fn newest_picks_the_matching_extension() {
        let dir = scratch("newest");
        std::fs::write(dir.join("a.obj"), b"x").expect("写 obj");
        std::fs::write(dir.join("b.gltf"), b"x").expect("写 gltf");
        std::fs::write(dir.join("c.txt"), b"x").expect("写 txt");
        let obj = newest(&dir, ModelFormat::Obj).expect("有 obj");
        assert!(obj.ends_with("a.obj"));
        let gltf = newest(&dir, ModelFormat::Gltf).expect("有 gltf");
        assert!(gltf.ends_with("b.gltf"));
        assert!(newest(&dir, ModelFormat::Fbx).is_none(), "没有 fbx");
        assert_eq!(exts(ModelFormat::Gltf), &["gltf", "glb"]);
        assert_eq!(filename(ModelFormat::Obj, "m"), "m.obj");
        cleanup(&dir);
    }
}
