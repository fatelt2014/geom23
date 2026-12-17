// 部分符合USD标准：差在 §8（材质图不在本层：只取常量与基色贴图，降维成 `RawMaterial`）与 §5（网格级交换不带 `xformOpOrder`，变换归 `Stage`）
// 见 00_doc/00_必读/03_geom23 USD 规范.md §7（几何）/ §8（材质节点树）/ §27（方向契约）
//! 是什么：模型加载入口：格式识别、格式中立网格（几何 + 材质 + 贴图）与四格式（OBJ / glTF 2.0 / FBX / USD）导入导出分派。
//! 参数和返回：`ModelFormat::{ALL, ext, detect}`；`RawMesh::{from_sdk, to_sdk, triangle_count, validate}`；`RawMaterial` / `MeshPart`；`detect(path)`；`import(path)`；`import_as(format, path)`；`export(mesh, format, path)`；`texture_from_bytes` / `texture_from_rgba8` / `texture_to_rgba8` / `load_texture_file`（数据贴图线性版：`texture_from_bytes_linear` / `texture_from_rgba8_linear` / `texture_to_rgba8_linear` / `load_texture_file_linear`）。
//! 一般用法：扩展名识别格式再分派 obj / gltf / fbx / usd；UV 在导入边界翻 `V`、Y-up 源做 Y-up→Z-up。
//! USD规范要求：USD 导入导出不做轴交换（恒 Z-up、metersPerUnit=1，§27），只由唯一转换点处理 UV 的 V（§27.7-1/2）。
//! 用在案例：geom23-demo-model-io
// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `toolkit/` 收入 geom23-3d。
// 2026-12-15 20:24 修：补 `11` §七 唯一转换点（Y-up→Z-up、UV 翻 V、补缺失法线）并新增 `import_as`。
// 2026-12-15 20:45 扩展：加材质 / 贴图（`RawMaterial` / `MeshPart` / 三格式读材质与 PNG·JPEG 贴图）。
// 2026-12-15 20:55 坐标轴对齐：`UpAxis` 随 `RawMesh` 上报源文件上轴（OBJ/glTF 恒 Y，FBX 读 GlobalSettings），
//   只在 `normalize_import` 唯一转换点统一到 Z-up；导出恒写 Y-up。

pub mod fbx;
pub mod gltf;
pub mod obj;
pub mod usd;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use geom23_core::math::color::Rgba;
use geom23_core::math::{Color, Vec2, Vec3};
use geom23_render::material::texture::Image as TextureImage;

use crate::geom::mesh::Mesh;
use crate::geom::vertex::Vertex3D;

/// 支持的模型格式：USD（usda / usdz）、FBX、glTF 2.0（.gltf / .glb）、OBJ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelFormat {
    Obj,
    Gltf,
    Fbx,
    /// USD：`usda` 文本 / `usdz` 归档（场景真值格式，导出恒 Z-up / 米）。
    Usd,
}

impl ModelFormat {
    pub const ALL: [ModelFormat; 4] = [
        ModelFormat::Obj,
        ModelFormat::Gltf,
        ModelFormat::Fbx,
        ModelFormat::Usd,
    ];

    /// 文件扩展名（不含点）。
    pub fn ext(self) -> &'static str {
        match self {
            ModelFormat::Obj => "obj",
            ModelFormat::Gltf => "gltf",
            ModelFormat::Fbx => "fbx",
            ModelFormat::Usd => "usda",
        }
    }

    /// 由路径扩展名识别格式，大小写不敏感；`.glb` 归到 glTF，`.usd` / `.usda` / `.usdz` 归到 USD。
    pub fn detect(path: &str) -> Option<ModelFormat> {
        let ext = path.rsplit('.').next()?.to_ascii_lowercase();
        match ext.as_str() {
            "obj" => Some(ModelFormat::Obj),
            "gltf" | "glb" => Some(ModelFormat::Gltf),
            "fbx" => Some(ModelFormat::Fbx),
            "usd" | "usda" | "usdz" => Some(ModelFormat::Usd),
            _ => None,
        }
    }
}

/// 一份材质（格式中立）：按 USD `UsdPreviewSurface` 输入命名（规范 §8 / §18）。
///
/// 已落地的槽位：
/// - 基色：`diffuse_color`（线性 RGBA）/ `diffuse_color_texture`（sRGB 贴图）；
/// - PBR 标量：`metallic` / `roughness`（可带 `metallic_roughness_texture` 打包贴图，G=粗糙度、B=金属度）；
/// - 法线：`normal_texture` + `normal_scale`（线性数据贴图，禁走 sRGB 解码）；
/// - 遮蔽：`occlusion_texture` + `occlusion_strength`（线性数据贴图）；
/// - 自发光：`emissive_color` + `emissive_texture`（sRGB 贴图）+ `emissive_strength`；
/// - 清漆：`clearcoat` / `clearcoat_roughness` + 强度 / 粗糙度 / 法线贴图
///   （glTF `KHR_materials_clearcoat` 与 `UsdPreviewSurface` 清漆输入对应）。
///
/// `diffuse_color` / `emissive_color` 是**线性**值；贴图统一「`V = 0` 在前（底行在前）」，颜色贴图在解码时做
/// sRGB→线性，数据贴图（法线 / 遮蔽 / 清漆）按原始线性数值存放（`texture_from_bytes_linear`）。
#[derive(Clone, Debug, PartialEq)]
pub struct RawMaterial {
    pub name: String,
    pub diffuse_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// 基色贴图（sRGB→线性 RGBA）；`None` = 纯色。
    pub diffuse_color_texture: Option<Arc<TextureImage>>,
    /// 金属度（B 通道）/ 粗糙度（G 通道）打包贴图（线性数据，glTF `metallicRoughnessTexture`）；`None` = 纯标量。
    pub metallic_roughness_texture: Option<Arc<TextureImage>>,
    /// 法线贴图（切线空间，线性数据）；`None` = 无法线。
    pub normal_texture: Option<Arc<TextureImage>>,
    /// 法线强度（对应 USD `NormalMap.scale` / glTF `normalTexture.scale`）；默认 1。
    pub normal_scale: f32,
    /// 环境光遮蔽贴图（线性数据）；`None` = 无遮蔽贴图。
    pub occlusion_texture: Option<Arc<TextureImage>>,
    /// 遮蔽强度（对应 USD `inputs:occlusion` 配套强度 / glTF `occlusionTexture.strength`）；默认 1。
    pub occlusion_strength: f32,
    /// 自发光颜色（线性 RGB）；默认黑。
    pub emissive_color: [f32; 3],
    /// 自发光贴图（sRGB→线性 RGBA）；`None` = 纯色。
    pub emissive_texture: Option<Arc<TextureImage>>,
    /// 自发光强度（USD `inputs:emissiveStrength` / glTF `KHR_materials_emissive_strength`）；默认 1。
    pub emissive_strength: f32,
    /// 清漆强度（USD `inputs:clearcoat` / glTF `clearcoatFactor`）；默认 0。
    pub clearcoat: f32,
    /// 清漆粗糙度（USD `inputs:clearcoatRoughness` / glTF `clearcoatRoughnessFactor`）；默认 0。
    pub clearcoat_roughness: f32,
    /// 清漆强度贴图（线性数据，取 R 通道）；`None` = 纯系数。
    pub clearcoat_texture: Option<Arc<TextureImage>>,
    /// 清漆粗糙度贴图（线性数据，取 G 通道）；`None` = 纯系数。
    pub clearcoat_roughness_texture: Option<Arc<TextureImage>>,
    /// 清漆法线贴图（切线空间，线性数据）；`None` = 无。
    pub clearcoat_normal_texture: Option<Arc<TextureImage>>,
    /// 清漆法线强度（glTF `clearcoatNormalTexture.scale`）；默认 1。
    pub clearcoat_normal_scale: f32,
}

impl Default for RawMaterial {
    fn default() -> Self {
        Self {
            name: String::from("default"),
            diffuse_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.6,
            diffuse_color_texture: None,
            metallic_roughness_texture: None,
            normal_texture: None,
            normal_scale: 1.0,
            occlusion_texture: None,
            occlusion_strength: 1.0,
            emissive_color: [0.0, 0.0, 0.0],
            emissive_texture: None,
            emissive_strength: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
            clearcoat_texture: None,
            clearcoat_roughness_texture: None,
            clearcoat_normal_texture: None,
            clearcoat_normal_scale: 1.0,
        }
    }
}

/// 一个子网格（按材质切段）：指向 `RawMesh::indices` 的一段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshPart {
    pub index_start: usize,
    pub index_count: usize,
    pub material: usize,
}

/// 源模型的上轴：导入边界上报，`normalize_import` 据此转到世界 Z-up。
///
/// OBJ / glTF 规范固定 Y-up；FBX 从 `GlobalSettings.UpAxis` 读（0=X、1=Y、2=Z）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpAxis {
    X,
    #[default]
    Y,
    Z,
}

/// 格式中立的网格：位置 / 法线 / UV / 三角索引 + 材质 + 按材质切段的子网格。
///
/// 三格式各自翻译这份结构；骨骼 / 动画 / 蒙皮等不认识的属性一律丢弃，不假装支持。
/// `positions` / `normals` / `uvs` 仍是**源文件坐标系**（`up_axis` 所述），
/// 由 [`import_as`] 在唯一转换点转到世界 Z-up。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawMesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// 三角索引，长度是 3 的倍数。
    pub indices: Vec<u32>,
    /// 材质表；空 = 一份 `RawMaterial::default()`。
    pub materials: Vec<RawMaterial>,
    /// 按材质切段的子网格；空 = 整份 `indices` 用材质 0。
    pub parts: Vec<MeshPart>,
    /// 源文件上轴（默认 Y-up）；只影响 `normalize_import` 的轴向选择。
    pub up_axis: UpAxis,
}

fn default_material_ref() -> &'static RawMaterial {
    static DEFAULT: OnceLock<RawMaterial> = OnceLock::new();
    DEFAULT.get_or_init(RawMaterial::default)
}

impl RawMesh {
    /// 从 SDK 网格取一份中立副本。
    pub fn from_sdk(name: impl Into<String>, mesh: &Mesh) -> Self {
        let positions = mesh.vertices().iter().map(|v| v.position).collect();
        let normals = mesh.vertices().iter().map(|v| v.normal).collect();
        let uvs = mesh.vertices().iter().map(|v| v.uv0).collect();
        Self {
            name: name.into(),
            positions,
            normals,
            uvs,
            indices: mesh.indices().to_vec(),
            materials: vec![RawMaterial::default()],
            parts: Vec::new(),
            // SDK 网格就是世界坐标系（Z-up，§3）：从 `Mesh` 抄出来的 `RawMesh` 直接声明 `Z`，
            // 别再报 `Y`——导出侧会据 `up_axis` 判断要不要转 Y，报错轴会把 Z 坐标写进 Y-up 文件。
            up_axis: UpAxis::Z,
        }
    }

    /// 取第 `i` 份材质；越界 / 空表落回默认材质。
    pub fn material(&self, i: usize) -> &RawMaterial {
        self.materials.get(i).unwrap_or_else(|| default_material_ref())
    }

    /// 遍历子网格：`(索引区间, 材质)`；`parts` 为空时给整份 `indices` + 材质 0。
    ///
    /// 返回 `Vec` 是静态数据量小（一般 1–10 段）；索引切片直接从 `self.indices` 取，
    /// 不复制几何。
    pub fn part_slices(&self) -> Vec<(&[u32], &RawMaterial)> {
        if self.parts.is_empty() || self.materials.is_empty() {
            return vec![(self.indices.as_slice(), self.material(0))];
        }
        self.parts
            .iter()
            .filter_map(|p| {
                let end = p.index_start.checked_add(p.index_count)?;
                let s = self.indices.get(p.index_start..end)?;
                Some((s, self.material(p.material)))
            })
            .collect()
    }

    /// 追加一份材质并返回下标。
    pub fn add_material(&mut self, m: RawMaterial) -> usize {
        self.materials.push(m);
        self.materials.len() - 1
    }

    /// 交回 SDK 网格（只调 `Vertex3D::new` / `Mesh::from_triangles`）。
    ///
    /// 切线一律取 +X：三格式都不携带切线，缺失时由 `Vertex3D::new` 归一化兜底。
    pub fn to_sdk(&self) -> Mesh {
        let vertices = self
            .positions
            .iter()
            .zip(self.normals.iter().zip(self.uvs.iter()))
            .map(|(p, (n, uv))| {
                Vertex3D::new(
                    Vec3::new(p[0], p[1], p[2]),
                    Vec3::new(n[0], n[1], n[2]),
                    Vec2::new(uv[0], uv[1]),
                    Vec3::X,
                )
            })
            .collect();
        Mesh::from_triangles(vertices, self.indices.clone())
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// 结构是否自洽：索引落在顶点范围内、长度是 3 的倍数、子网格区间与材质下标合法。
    pub fn validate(&self) -> Result<(), String> {
        if !self.indices.len().is_multiple_of(3) {
            return Err(format!("索引数 {} 不是 3 的倍数", self.indices.len()));
        }
        for &i in &self.indices {
            if i as usize >= self.positions.len() {
                return Err(format!("索引 {i} 越界（顶点 {} 个）", self.positions.len()));
            }
        }
        for (k, p) in self.parts.iter().enumerate() {
            if p.index_start % 3 != 0 || p.index_count % 3 != 0 {
                return Err(format!("子网格 {k} 索引区间未按三角形对齐"));
            }
            if p.index_start + p.index_count > self.indices.len() {
                return Err(format!("子网格 {k} 索引区间越界"));
            }
            if !self.materials.is_empty() && p.material >= self.materials.len() {
                return Err(format!("子网格 {k} 材质下标 {} 越界", p.material));
            }
        }
        Ok(())
    }
}

/// 把 RGBA8（sRGB，未预乘）转成线性 RGBA 浮点贴图。
///
/// 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §一/§二——颜色贴图按 sRGB 解码进线性空间再参与乘加。
///
/// **行序**：入参是 `ImageRef` 口径——**第 0 行 = `V = 0` 的底行**（§8 / §27.5）。
/// 「解码器给的顶行在前」只在 [`texture_from_bytes`] 一处翻行，采样器不再翻 V。
pub fn texture_from_rgba8(width: usize, height: usize, rgba: &[u8]) -> TextureImage {
    let w = width.max(1);
    let h = height.max(1);
    let mut out = TextureImage::new(w, h);
    for i in 0..w.min(width) * h.min(height) {
        let o = i * 4;
        let c = Color::rgba(
            rgba.get(o).copied().unwrap_or(0),
            rgba.get(o + 1).copied().unwrap_or(0),
            rgba.get(o + 2).copied().unwrap_or(0),
            rgba.get(o + 3).copied().unwrap_or(255),
        );
        let lin = Rgba::from_srgb8(c);
        out.px[i] = [lin.r, lin.g, lin.b, lin.a];
    }
    out
}

/// 把线性 RGBA 浮点贴图编回 RGBA8（sRGB，未预乘）——导出 glTF 内嵌 PNG 用。
///
/// 行序与 [`texture_from_rgba8`] 相反：贴图内是 `V = 0` 在前，编码成 PNG 要「顶行在前」，
/// 因此这里翻一次行。翻行与解码那次成对，`px[0]` 的口径不动。
pub fn texture_to_rgba8(img: &TextureImage) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.w * img.h * 4);
    for p in &img.px {
        let c = Rgba::new(p[0], p[1], p[2], p[3]).to_srgb8();
        out.extend_from_slice(&[c.r, c.g, c.b, c.a]);
    }
    flip_rows(&mut out, img.w, img.h);
    out
}

/// 把 RGBA8 **数据贴图**字节（法线 / 遮蔽 / 清漆等线性数据）原样转成浮点贴图。
///
/// USD规范要求：法线、遮蔽、粗糙度等数据贴图禁止走 sRGB 解码（§2 / M15），
/// 只有颜色贴图才经 [`texture_from_rgba8`] 做 sRGB→线性。
pub fn texture_from_rgba8_linear(width: usize, height: usize, rgba: &[u8]) -> TextureImage {
    let w = width.max(1);
    let h = height.max(1);
    let mut out = TextureImage::new(w, h);
    for i in 0..w.min(width) * h.min(height) {
        let o = i * 4;
        let b = |k: usize, fallback: u8| rgba.get(o + k).copied().unwrap_or(fallback) as f32 / 255.0;
        out.px[i] = [b(0, 0), b(1, 0), b(2, 0), b(3, 255)];
    }
    out
}

/// 把线性 RGBA 浮点数据贴图编回 RGBA8（**不做**线性→sRGB）——导出数据贴图用。
///
/// 行序与 [`texture_to_rgba8`] 同口径：翻成「顶行在前」再交给 PNG 编码器。
pub fn texture_to_rgba8_linear(img: &TextureImage) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.w * img.h * 4);
    for p in &img.px {
        for &v in p {
            out.push((v * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    flip_rows(&mut out, img.w, img.h);
    out
}

/// 上下翻行（RGBA8，`stride = w * 4`）。
///
/// 只在两处调用：解码进贴图（顶行在前 → `V = 0` 在前）与编码出 PNG（反方向）。
/// 全仓只有这一份翻行实现，别处不许各写一份。
fn flip_rows(rgba: &mut [u8], w: usize, h: usize) {
    let stride = w * 4;
    if stride == 0 || rgba.len() < stride * h {
        return;
    }
    for y in 0..h / 2 {
        let (top, bottom) = (y * stride, (h - 1 - y) * stride);
        for k in 0..stride {
            rgba.swap(top + k, bottom + k);
        }
    }
}

/// 从图像字节（PNG / JPEG）解出线性贴图（颜色贴图：字节是 sRGB，解码时转线性）。
///
/// // 唯一转换点：图像解码翻行（顶行在前 → `V = 0` 在前），全仓仅此一处（§27.5 / §27.7-4）。
pub fn texture_from_bytes(bytes: &[u8]) -> Result<Arc<TextureImage>, String> {
    let img = geom23_2d::image::decode(bytes)?;
    let mut rgba = img.rgba;
    flip_rows(&mut rgba, img.width, img.height);
    Ok(Arc::new(texture_from_rgba8(img.width, img.height, &rgba)))
}

/// 从图像字节（PNG / JPEG）解出数据贴图（法线 / 遮蔽等：字节已是线性数据，原样收下）。
///
/// 行序与 [`texture_from_bytes`] 同一处翻转规则（同为解码边界）。
pub fn texture_from_bytes_linear(bytes: &[u8]) -> Result<Arc<TextureImage>, String> {
    let img = geom23_2d::image::decode(bytes)?;
    let mut rgba = img.rgba;
    flip_rows(&mut rgba, img.width, img.height);
    Ok(Arc::new(texture_from_rgba8_linear(img.width, img.height, &rgba)))
}

/// 读磁盘贴图文件（PNG / JPEG，颜色贴图 sRGB→线性）；读不到或解码失败返回 `None`。
pub fn load_texture_file(path: &Path) -> Option<Arc<TextureImage>> {
    let bytes = std::fs::read(path).ok()?;
    texture_from_bytes(&bytes).ok()
}

/// 读磁盘数据贴图文件（PNG / JPEG，线性数据原样）；读不到或解码失败返回 `None`。
pub fn load_texture_file_linear(path: &Path) -> Option<Arc<TextureImage>> {
    let bytes = std::fs::read(path).ok()?;
    texture_from_bytes_linear(&bytes).ok()
}

/// 按路径扩展名识别格式。
pub fn detect(path: &Path) -> Option<ModelFormat> {
    ModelFormat::detect(&path.to_string_lossy())
}

/// 按扩展名选格式并导入；无法识别或结构不自洽返回 `Err`。
pub fn import(path: &Path) -> Result<RawMesh, String> {
    let format = detect(path).ok_or_else(|| format!("无法识别模型格式：{}", path.display()))?;
    import_as(format, path)
}

/// 按指定格式导入（不看扩展名）；与 [`import`] 共用同一处坐标系 / UV 转换与补法线。
///
/// **USD 走独立分支**：它已经是 Z-up / 米 / `st` 左下原点（§3 / §27.5），
/// 再走一遍 `normalize_import` 会把它翻成「V 向下」，与规范差一次翻转（`st_never_flipped`）。
pub fn import_as(format: ModelFormat, path: &Path) -> Result<RawMesh, String> {
    let mut mesh = match format {
        ModelFormat::Obj => obj::import::import(path)?,
        ModelFormat::Gltf => gltf::import::import(path)?,
        ModelFormat::Fbx => fbx::import::import(path)?,
        // USD 已是 Z-up / 米（方向契约 §27），`import` 直接给世界坐标，无需轴交换。
        ModelFormat::Usd => usd::import(path)?,
    };
    mesh.validate()?;
    match format {
        ModelFormat::Usd => {
            // 上轴收口到 `Z`（§3 单一上轴）：USD 源即 Z-up，转完仍是 `Z`。
            mesh.up_axis = UpAxis::Z;
            fill_missing_normals(&mut mesh);
        }
        _ => normalize_import(&mut mesh),
    }
    Ok(mesh)
}

/// // 唯一转换点：模型导入 Y-up→Z-up `(x,y,z)→(x,−z,y)` 与 UV 翻 `V`，全仓仅此一处（`11` §七-1）。
///
/// 只服务 OBJ / glTF / FBX 三种「Y 或 X 上轴、`V` 向下」的源格式；USD 不走这里
/// （见 [`import_as`]）。转完 `up_axis` 一律收窄为 `Z`——单一上轴，导出侧不再反推源轴。
///
/// 顺带补缺失法线：源文件没带法线时各格式先填零向量，这里按三角面面积加权求顶点法线
/// （否则常量 `+Z` 在 Z-up 场景里会让背面 / 侧面一片死黑）。
fn normalize_import(mesh: &mut RawMesh) {
    // // 唯一转换点：模型导入各源上轴→世界 Z-up，全仓仅此一处（`11` §七-1）。
    //   Y-up（OBJ/glTF）：`(x,y,z)→(x,−z,y)`；Z-up（FBX Z-up）：原样；
    //   X-up（FBX X-up）：绕 Y 转 −90° 抬正，`(x,y,z)→(−z,y,x)`。
    match mesh.up_axis {
        UpAxis::Y => {
            for p in &mut mesh.positions {
                let [x, y, z] = *p;
                *p = [x, -z, y];
            }
            for n in &mut mesh.normals {
                let [x, y, z] = *n;
                *n = [x, -z, y];
            }
        }
        UpAxis::Z => {}
        UpAxis::X => {
            for p in &mut mesh.positions {
                let [x, y, z] = *p;
                *p = [-z, y, x];
            }
            for n in &mut mesh.normals {
                let [x, y, z] = *n;
                *n = [-z, y, x];
            }
        }
    }
    // UV：三格式（OBJ/glTF/FBX）的 `st` 是左上原点（V 向下），本仓 `st` 与 `Image::sample`
    // 都是左下原点（V 向上）→ 导入翻一次。只有这里翻一次（§27.5），USD 分支不经过这一行。
    for uv in &mut mesh.uvs {
        uv[1] = 1.0 - uv[1];
    }
    // 单一上轴（§3 / §27）：转换完成后这一步恒为 `Z`；字段随后只作为「这份网格当前所在上轴」的读物，
    // 不再承担「还记得源文件是什么轴」的职责（导出侧按它决定要不要转回 Y）。
    mesh.up_axis = UpAxis::Z;
    fill_missing_normals(mesh);
}

/// 导出坐标系转换：与导入相反，`(x,y,z)→(x,z,−y)` 并翻回 `V`。
///
/// // 唯一转换点：模型导出 Z-up→Y-up `(x,y,z)→(x,z,−y)` 与 UV 翻 `V`，全仓仅此一处（`11` §七-2）。
fn normalize_export(mesh: &mut RawMesh) {
    for p in &mut mesh.positions {
        let [x, y, z] = *p;
        *p = [x, z, -y];
    }
    for n in &mut mesh.normals {
        let [x, y, z] = *n;
        *n = [x, z, -y];
    }
    for uv in &mut mesh.uvs {
        uv[1] = 1.0 - uv[1];
    }
}

/// 零向量 / 缺失法线按面积加权重建（非零法线保持源值）。
fn fill_missing_normals(mesh: &mut RawMesh) {
    let n = mesh.positions.len();
    if mesh.normals.len() != n {
        mesh.normals.resize(n, [0.0; 3]);
    }
    let missing: Vec<bool> = mesh
        .normals
        .iter()
        .map(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2] < 1.0e-12)
        .collect();
    if !missing.iter().any(|&m| m) {
        return;
    }
    let mut acc = vec![[0.0f32; 3]; n];
    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= n || ib >= n || ic >= n {
            continue;
        }
        let a = mesh.positions[ia];
        let b = mesh.positions[ib];
        let c = mesh.positions[ic];
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cr = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for &i in &[ia, ib, ic] {
            if missing[i] {
                acc[i][0] += cr[0];
                acc[i][1] += cr[1];
                acc[i][2] += cr[2];
            }
        }
    }
    for i in 0..n {
        if missing[i] {
            let v = acc[i];
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            mesh.normals[i] = if len > 1.0e-12 {
                [v[0] / len, v[1] / len, v[2] / len]
            } else {
                [0.0, 0.0, 1.0]
            };
        }
    }
}

/// 按指定格式导出到 `path`（父目录不存在会先建），返回写出的字节数。
pub fn export(mesh: &RawMesh, format: ModelFormat, path: &Path) -> Result<usize, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
        }
    }
    let mut out = mesh.clone();
    match format {
        ModelFormat::Obj => {
            normalize_export(&mut out);
            obj::export::export(&out, path)
        }
        ModelFormat::Gltf => {
            normalize_export(&mut out);
            gltf::export::export(&out, path)
        }
        ModelFormat::Fbx => {
            normalize_export(&mut out);
            fbx::export::export(&out, path)
        }
        // USD 规范 §27 方向契约：导出恒 Z-up、metersPerUnit=1，**不做轴交换**；
        // `st` 两边都是左下原点，**不翻 V**（§27.5）。
        ModelFormat::Usd => usd::export(&out, path),
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    /// 1×1 不透明红 PNG（单测共用，不读磁盘素材）。
    pub fn tiny_red_png() -> Vec<u8> {
        geom23_2d::image::png::encode::encode_rgba(1, 1, &[255, 0, 0, 255])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_formats_case_insensitively() {
        assert_eq!(ModelFormat::detect("a.obj"), Some(ModelFormat::Obj));
        assert_eq!(ModelFormat::detect("A.OBJ"), Some(ModelFormat::Obj));
        assert_eq!(ModelFormat::detect("a.gltf"), Some(ModelFormat::Gltf));
        assert_eq!(ModelFormat::detect("a.GLB"), Some(ModelFormat::Gltf));
        assert_eq!(ModelFormat::detect("a.fbx"), Some(ModelFormat::Fbx));
        assert_eq!(ModelFormat::detect("a.txt"), None);
        assert_eq!(ModelFormat::detect("noext"), None);
    }

    #[test]
    fn sdk_round_trip_keeps_geometry() {
        let raw = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        raw.validate().unwrap();
        let mesh = raw.to_sdk();
        assert_eq!(mesh.triangle_count(), raw.triangle_count());
        let back = RawMesh::from_sdk("cube", &mesh);
        assert_eq!(back.positions.len(), raw.positions.len());
        assert_eq!(back.indices, raw.indices);
    }

    #[test]
    fn validate_rejects_bad_indices() {
        let mut raw = RawMesh::default();
        raw.positions.push([0.0; 3]);
        raw.indices = vec![0, 1];
        assert!(raw.validate().is_err());
    }

    /// `11` §七-1：源 (1,2,3) → 世界 (1,−3,2)，UV 的 V 翻面；零法线补成面法线。
    #[test]
    fn import_converts_y_up_to_z_up_and_flips_v() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_axis_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tri.obj");
        std::fs::write(
            &path,
            "v 1 2 3\nv 1 3 3\nv 2 2 3\nvt 0.25 0.75\nvt 0.5 0.75\nvt 0.75 0.75\nf 1/1 2/2 3/3\n",
        )
        .unwrap();
        let mesh = import(&path).unwrap();
        assert!((mesh.positions[0][0] - 1.0).abs() < 1e-6);
        assert!((mesh.positions[0][1] + 3.0).abs() < 1e-6);
        assert!((mesh.positions[0][2] - 2.0).abs() < 1e-6);
        assert!((mesh.uvs[0][1] - 0.25).abs() < 1e-6);
        let n = mesh.normals[0];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-5, "缺失法线必须归一化补齐：{n:?}");

        // 导出回到源坐标系：(1,−3,2) → (1,2,3)。
        let out = dir.join("back.obj");
        export(&mesh, ModelFormat::Obj, &out).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("v 1 2 3"), "导出未反向转换：{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 四格式识别：USD 认 `.usd` / `.usda` / `.usdz`。
    #[test]
    fn detect_usd_variants() {
        assert_eq!(ModelFormat::detect("scene.usda"), Some(ModelFormat::Usd));
        assert_eq!(ModelFormat::detect("scene.USD"), Some(ModelFormat::Usd));
        assert_eq!(ModelFormat::detect("scene.usdz"), Some(ModelFormat::Usd));
        assert!(ModelFormat::ALL.contains(&ModelFormat::Usd));
    }

    /// USD 导出再导入：几何（Z-up 不变、UV 翻回）、材质与贴图往返。
    #[test]
    fn usd_round_trip_mesh_material_and_texture() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_usd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 2×2 贴图（PNG 编码 → 线性贴图）。
        let png = geom23_2d::image::encode(
            &geom23_2d::image::Image {
                width: 2,
                height: 2,
                rgba: vec![
                    255, 0, 0, 255, 0, 255, 0, 255, //
                    0, 0, 255, 255, 255, 255, 0, 255,
                ],
            },
            geom23_2d::image::ImageFormat::Png,
        );
        let tex = texture_from_bytes(&png).unwrap();

        let mut raw = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        raw.materials = vec![RawMaterial {
            name: "Check".to_string(),
            diffuse_color: [0.8, 0.6, 0.4, 1.0],
            metallic: 0.25,
            roughness: 0.4,
            diffuse_color_texture: Some(tex),
            ..RawMaterial::default()
        }];
        raw.parts.clear();
        let originals = raw.indices.clone();
        let orig_uvs = raw.uvs.clone();
        let orig_pos = raw.positions.clone();

        let usd_path = dir.join("out.usda");
        let written = export(&raw, ModelFormat::Usd, &usd_path).unwrap();
        assert!(written > 0);
        let text = std::fs::read_to_string(&usd_path).unwrap();
        assert!(text.contains("upAxis = \"Z\""), "USD 导出必须 Z-up：\n{text}");
        assert!(text.contains("metersPerUnit = 1"));
        assert!(text.contains("UsdPreviewSurface"), "材质图缺失：\n{text}");
        assert!(text.contains("UsdUVTexture"), "贴图节点缺失：\n{text}");
        assert!(text.contains("def Mesh"), "网格缺失：\n{text}");
        // 贴图文件写到同目录 textures/ 下。
        let tex_files: Vec<_> = std::fs::read_dir(dir.join("textures"))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(tex_files.len(), 1, "应写出 1 张贴图 PNG");

        let back = import(&usd_path).unwrap();
        assert_eq!(back.positions.len(), orig_pos.len());
        for (a, b) in back.positions.iter().zip(orig_pos.iter()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4, "位置往返偏差：{a:?} vs {b:?}");
            }
        }
        assert_eq!(back.indices.len(), originals.len());
        for (a, b) in back.uvs.iter().zip(orig_uvs.iter()) {
            for k in 0..2 {
                assert!((a[k] - b[k]).abs() < 1e-4, "UV 往返偏差：{a:?} vs {b:?}");
            }
        }
        assert_eq!(back.materials.len(), 1);
        let m = &back.materials[0];
        assert!((m.metallic - 0.25).abs() < 1e-4);
        assert!((m.roughness - 0.4).abs() < 1e-4);
        assert!(m.diffuse_color_texture.is_some(), "基色贴图往返丢失");

        // usdz 归档同样可导入。
        let usdz_path = dir.join("pack.usdz");
        export(&raw, ModelFormat::Usd, &usdz_path).unwrap();
        let head = std::fs::read(&usdz_path).unwrap();
        assert_eq!(&head[..2], b"PK");
        let from_usdz = import(&usdz_path).unwrap();
        assert_eq!(from_usdz.positions.len(), orig_pos.len());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// USD 往返：法线 / 遮蔽 / 自发光 / 清漆槽位经 `UsdPreviewSurface` 写回再读回；
    /// 数据贴图线性口径，自发光贴图 sRGB 口径；清漆法线在 USD 无独立输入，保持 `None`。
    #[test]
    fn usd_round_trip_extra_material_channels() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_usd_pbr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let png = geom23_2d::image::png::encode::encode_rgba(1, 1, &[128, 64, 192, 255]);
        let color_tex = texture_from_bytes(&png).unwrap();
        let data_tex = texture_from_bytes_linear(&png).unwrap();
        let mut raw = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        raw.materials = vec![RawMaterial {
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
        }];
        raw.parts.clear();
        let path = dir.join("coated.usda");
        export(&raw, ModelFormat::Usd, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for key in ["UsdPreviewSurface", "clearcoat", "emissiveStrength", "occlusion"] {
            assert!(text.contains(key), "USD 材质图缺 {key}：\n{text}");
        }
        let back = import(&path).unwrap();
        let m = &back.materials[0];
        assert!((m.metallic - 0.5).abs() < 1e-4);
        assert!((m.roughness - 0.25).abs() < 1e-4);
        assert!((m.normal_scale - 0.8).abs() < 1e-4);
        assert!((m.occlusion_strength - 0.6).abs() < 1e-4);
        assert!((m.emissive_color[0] - 0.1).abs() < 1e-4);
        assert!((m.emissive_color[2] - 0.3).abs() < 1e-4);
        assert!((m.emissive_strength - 3.0).abs() < 1e-4);
        assert!((m.clearcoat - 0.7).abs() < 1e-4);
        assert!((m.clearcoat_roughness - 0.25).abs() < 1e-4);
        for (name, got) in [
            ("metallic_roughness", &m.metallic_roughness_texture),
            ("normal", &m.normal_texture),
            ("occlusion", &m.occlusion_texture),
            ("clearcoat", &m.clearcoat_texture),
            ("clearcoat_roughness", &m.clearcoat_roughness_texture),
        ] {
            let tex = got.as_ref().unwrap_or_else(|| panic!("{name} 贴图往返丢失"));
            let p = tex.px[0];
            assert!(
                (p[0] - 128.0 / 255.0).abs() < 1e-3,
                "{name} 数据贴图应按线性口径写回：{p:?}"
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
        assert!(
            m.clearcoat_normal_texture.is_none(),
            "USD 没有清漆法线输入，不伪造数据"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// §27.5 `st_never_flipped`：USD 的 `st` 是左下原点，导入不翻 V、导出不翻回。
    ///
    /// 反例：旧实现在 `normalize_import` 与 `usd::export` 各翻一次，文件层面「往返相等」但
    /// 内部口径变成「V 向下」，与规范差一次翻转——这里直接盯文本里的数值。
    #[test]
    fn usd_import_export_keeps_st_verbatim() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_st_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut raw = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        raw.parts.clear();
        // 明确写几个非对称值：任一侧翻 V 都会看出来。
        for (i, uv) in raw.uvs.iter_mut().enumerate() {
            *uv = [0.125 + i as f32 * 0.125, 0.75];
        }
        let src = raw.uvs.clone();

        let path = dir.join("st.usda");
        export(&raw, ModelFormat::Usd, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("0.75"),
            "导出没有把 V=0.75 原样写出（被翻成 0.25？）：\n{text}"
        );
        assert!(
            !text.contains("texCoord2f[] primvars:st = [(0.125, 0.25)"),
            "导出把 V 翻成 0.25——USD 导出不该翻 V：\n{text}"
        );

        let back = import(&path).unwrap();
        assert_eq!(back.uvs.len(), src.len());
        for (a, b) in back.uvs.iter().zip(src.iter()) {
            assert!(
                (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
                "st 往返必须逐值相等：{a:?} vs {b:?}"
            );
        }
        // 导入后的上轴声明为 `Z`（§3 单一上轴）。
        assert_eq!(back.up_axis, UpAxis::Z);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
