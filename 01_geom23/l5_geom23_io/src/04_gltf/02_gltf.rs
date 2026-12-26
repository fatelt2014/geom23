// 代码风格鸿蒙化
// USD 未涉及：glTF 2.0 导入只产出中立网格 / 材质 / 贴图像素，不读写 USD。
//! glTF 2.0 导入（迁自 V2 `l1_geom23_3d/io/src/loader/gltf/import.rs` + `loader/imported.rs` 的读入半）：
//!
//! - 容器：`.gltf`（外链 `.bin` / data URI）与 `.glb`（`glTF` 魔数 + JSON / BIN 两块）；
//! - 几何：场景根节点递归摊平（节点 `matrix` 或 TRS：`translation` / `rotation` xyzw / `scale`），
//!   每个三角形 primitive 成为一件 [`GltfPart`]（只收 `mode = 4` 三角形；FLOAT 顶点分量 + 8/16/32 位索引）；
//! - 材质（[`GltfMaterial`]）：`pbrMetallicRoughness`（baseColorFactor / metallicFactor / roughnessFactor /
//!   baseColorTexture / metallicRoughnessTexture）、`normalTexture`（+ `scale`）、`occlusionTexture`
//!   （+ `strength`）、`emissiveFactor` / `emissiveTexture` + `KHR_materials_emissive_strength`、
//!   `KHR_materials_clearcoat`、`KHR_materials_specular`；
//! - 贴图（[`GltfImage`]）：`uri`（data URI / 相对 `.gltf` 的外链文件）或 `bufferView`（GLB 内嵌），
//!   按字节头分派 JPG / PNG 解码，统一给 RGBA8（sRGB 编码、未预乘）。
//!
//! 坐标口径（V3 契约 +Y 上）：glTF 是 Y-up，**不做轴交换**；UV 在这里翻一次 `v → 1 − v`
//! （glTF 左上原点 → USD `primvars:st` 左下原点），全模块只此一行。
//! 缺法线的顶点按 `(0,0,1)` 占位（`Mesh::normals` 的约定是「有就用、零向量视为缺」）。
//!
//! 边界：本文件不做归一化缩放（归引擎舞台装配），不写盘，不碰渲染。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use geom23_contracts::base::{Point3D, Quat, Vector3};
use geom23_contracts::format::{FormatId, FormatRegistry};
use geom23_contracts::fs::FileSystem;
use geom23_contracts::mesh::{Interpolation, Mesh, Orientation, Primvar};
use geom23_math::mat::Mat4;
use geom23_math::quat3;

use super::json::{parse, Json};
use crate::format::FormatTable;

/// GLB 容器魔数（小端 `0x46546C67` = "glTF"）。
const GLB_MAGIC: u32 = 0x4654_6C67;
/// GLB 的 JSON 块类型。
const CHUNK_JSON: u32 = 0x4E4F_534A;
/// GLB 的 BIN 块类型。
const CHUNK_BIN: u32 = 0x004E_4942;

/// 导入上下文：一个契约文件系统 + 当前文档路径（外链 `.bin` / 贴图相对它解析）。
struct Document<'a> {
    fs: &'a dyn FileSystem,
    path: &'a Path,
}

impl Document<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.fs
            .read(path)
            .map_err(|error| format!("读 {path} 失败：{error}"))
    }

    /// 相对文档目录的路径（保持 `/` 分隔；交给 FileSystem）。
    fn resolve(&self, relative: &str) -> String {
        self.path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(relative)
            .to_string_lossy()
            .into_owned()
    }
}

/// 一张解出来的贴图：RGBA8（sRGB 编码、未预乘）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GltfImage {
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
    /// 每像素 4 字节：R, G, B, A。
    pub rgba: Vec<u8>,
}

/// 一份材质的整条贴图链（`None` = 该路没有贴图）。
#[derive(Clone, Debug, Default)]
pub struct GltfTextures {
    /// 基色（sRGB 颜色贴图）。
    pub base_color: Option<Arc<GltfImage>>,
    /// 法线（切线空间数据贴图；原始编码，不做 sRGB）。
    pub normal: Option<Arc<GltfImage>>,
    /// 金属度粗糙度打包图（glTF 口径：R = 遮蔽、G = 粗糙度、B = 金属度）。
    pub metal_rough: Option<Arc<GltfImage>>,
    /// 环境遮蔽（数据贴图，取 R）。
    pub occlusion: Option<Arc<GltfImage>>,
    /// 自发光（sRGB 颜色贴图）。
    pub emissive: Option<Arc<GltfImage>>,
    /// 清漆强度（R）。
    pub clearcoat: Option<Arc<GltfImage>>,
    /// 清漆粗糙度（G）。
    pub clearcoat_roughness: Option<Arc<GltfImage>>,
    /// 清漆法线（`UsdPreviewSurface` 无对应输入，只随资产留存）。
    pub clearcoat_normal: Option<Arc<GltfImage>>,
    /// 镜面色（`KHR_materials_specular`，sRGB 颜色贴图；rgb = 镜面色、a = 镜面强度）。
    pub specular: Option<Arc<GltfImage>>,
}

/// 一份材质（按 USD `UsdPreviewSurface` 输入命名，颜色为线性值）。
#[derive(Clone, Debug)]
pub struct GltfMaterial {
    /// 材质名（glTF `name`，缺省 `"material"`）。
    pub name: String,
    /// 基色因子（线性 RGBA；有基色贴图时乘在贴图之上）。
    pub base_color: [f32; 4],
    /// 金属度因子（glTF 缺省 1）。
    pub metallic: f32,
    /// 粗糙度因子（glTF 缺省 1）。
    pub roughness: f32,
    /// 法线强度（`normalTexture.scale`）。
    pub normal_scale: f32,
    /// 遮蔽强度（`occlusionTexture.strength`）。
    pub occlusion_strength: f32,
    /// 自发光色（线性 RGB）。
    pub emissive_color: [f32; 3],
    /// 自发光强度（`KHR_materials_emissive_strength`，缺省 1）。
    pub emissive_strength: f32,
    /// 清漆强度因子。
    pub clearcoat: f32,
    /// 清漆粗糙度因子。
    pub clearcoat_roughness: f32,
    /// 镜面色因子（线性 RGB）。
    pub specular_color_factor: [f32; 3],
    /// 镜面强度因子。
    pub specular_strength: f32,
    /// 整条贴图链。
    pub textures: GltfTextures,
}

impl Default for GltfMaterial {
    fn default() -> Self {
        Self {
            name: "material".to_owned(),
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 1.0,
            roughness: 1.0,
            normal_scale: 1.0,
            occlusion_strength: 1.0,
            emissive_color: [0.0; 3],
            emissive_strength: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
            specular_color_factor: [1.0; 3],
            specular_strength: 1.0,
            textures: GltfTextures::default(),
        }
    }
}

/// 一件导入网格：一个三角形 primitive 的几何 + 它的材质下标。
#[derive(Clone, Debug)]
pub struct GltfPart {
    /// 网格名（glTF `mesh.name`，缺省 `"mesh"`）。
    pub name: String,
    /// 网格（顶点 / 法线 / UV 为 `Interpolation::Vertex`；三角面；UV 已按 USD 口径翻 V）。
    pub mesh: Mesh,
    /// 材质在 [`GltfModel::materials`] 里的下标。
    pub material: usize,
}

/// 一份导入模型：按材质切好的若干件网格 + 材质表。
#[derive(Clone, Debug, Default)]
pub struct GltfModel {
    /// 各件网格（按场景遍历顺序）。
    pub parts: Vec<GltfPart>,
    /// 材质表。
    pub materials: Vec<GltfMaterial>,
}

impl GltfModel {
    /// 三角形总数。
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.parts
            .iter()
            .map(|part| part.mesh.face_vertex_indices.len() / 3)
            .sum()
    }

    /// 没有任何可画的件。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
}

/// 读一个 glTF 2.0 文件（`.gltf` 或 `.glb`）。
///
/// # Errors
///
/// 读盘失败 / JSON 非法 / 容器损坏 / accessor 越界 / 没有三角形 primitive 时返回原因串。
pub fn load(fs: &dyn FileSystem, path: &str) -> Result<GltfModel, String> {
    let document = Document {
        fs,
        path: Path::new(path),
    };
    let (json_text, bin) = load_document(&document)?;
    let root = parse(&json_text).map_err(|error| format!("glTF JSON 解析失败：{error}"))?;
    let mut model = GltfModel::default();
    let mut mat_cache: HashMap<usize, usize> = HashMap::new();
    let mut default_mat: Option<usize> = None;
    let mut visited: HashSet<usize> = HashSet::new();
    let mut cache = TextureCache::default();

    for root_index in scene_roots(&root) {
        visit_node(
            &root,
            &bin,
            &document,
            root_index,
            &Mat4::identity(),
            &mut model,
            &mut mat_cache,
            &mut default_mat,
            &mut visited,
            &mut cache,
        )?;
    }
    // 没有 nodes（或场景为空）的旧式文件：退回第一个 mesh 的全部 primitive。
    if model.parts.is_empty() {
        if let Some(prims) = root
            .get("meshes")
            .and_then(Json::as_array)
            .and_then(|meshes| meshes.first())
            .and_then(|mesh| mesh.get("primitives"))
            .and_then(Json::as_array)
        {
            for prim in prims {
                append_primitive(
                    &root,
                    &bin,
                    &document,
                    prim,
                    &Mat4::identity(),
                    "mesh",
                    &mut model,
                    &mut mat_cache,
                    &mut default_mat,
                    &mut cache,
                )?;
            }
        }
    }
    if model.parts.is_empty() {
        return Err("glTF 没有可用的三角形 primitive".to_owned());
    }
    if model.materials.is_empty() {
        model.materials.push(GltfMaterial::default());
    }
    Ok(model)
}

/// 读（JSON 文本, BIN 字节）二元组：`.glb` 解容器，`.gltf` 取第一个 buffer（外链或 data URI）。
fn load_document(document: &Document<'_>) -> Result<(String, Vec<u8>), String> {
    let path_text = document.path.to_string_lossy();
    let bytes = document.read(&path_text)?;
    let extension = document.path.extension().and_then(|extension| extension.to_str());
    let format = FormatTable::with_defaults().probe(&bytes, extension);
    if format == Some(FormatId::GLB) {
        if bytes.len() < 12
            || u32::from_le_bytes(bytes[0..4].try_into().unwrap_or([0; 4])) != GLB_MAGIC
        {
            return Err("GLB 签名不对（注册表判为 GLB）".to_owned());
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
        if version != 2 {
            return Err(format!("GLB 版本 {version} 不支持（要 2）"));
        }
        let total = u32::from_le_bytes(bytes[8..12].try_into().unwrap_or([0; 4])) as usize;
        if total > bytes.len() {
            return Err("GLB 声明长度超过文件".to_owned());
        }
        let mut off = 12usize;
        let mut json = String::new();
        let mut bin = Vec::new();
        while off + 8 <= total {
            let len = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap_or([0; 4])) as usize;
            let kind = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap_or([0; 4]));
            off += 8;
            if off + len > total {
                return Err("GLB chunk 越界".to_owned());
            }
            match kind {
                CHUNK_JSON => {
                    json = String::from_utf8(bytes[off..off + len].to_vec())
                        .map_err(|error| format!("GLB JSON 非 UTF-8：{error}"))?;
                }
                CHUNK_BIN => bin.extend_from_slice(&bytes[off..off + len]),
                _ => {} // 未知 chunk 跳过（extensions 用）。
            }
            off += len;
        }
        return Ok((json, bin));
    }
    if format != Some(FormatId::GLTF) {
        return Err("glTF 导入：注册表探测结果既不是 .gltf 也不是 .glb".to_owned());
    }
    let json = String::from_utf8(bytes).map_err(|error| format!(".gltf 非 UTF-8：{error}"))?;
    let root = parse(&json).map_err(|error| format!("glTF JSON 解析失败：{error}"))?;
    let mut bin = Vec::new();
    if let Some(uri) = root
        .get("buffers")
        .and_then(Json::as_array)
        .and_then(|buffers| buffers.first())
        .and_then(|buffer| buffer.get("uri"))
        .and_then(Json::as_str)
    {
        bin = load_uri(uri, document)?;
    }
    Ok((json, bin))
}

/// data URI（base64）或相对文件。
fn load_uri(uri: &str, document: &Document<'_>) -> Result<Vec<u8>, String> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let comma = rest.find(',').ok_or("data URI 缺逗号")?;
        let meta = &rest[..comma];
        if !meta.ends_with(";base64") {
            return Err(format!("data URI 非 base64：{meta}"));
        }
        return base64_decode(&rest[comma + 1..]);
    }
    let path = document.resolve(uri);
    document
        .read(&path)
        .map_err(|error| format!("读资源 {path} 失败：{error}"))
}

/// 标准 base64（`A–Z a–z 0–9 + /`，可带 `=` 填充，忽略空白）。
fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for &byte in text.as_bytes() {
        if byte == b'=' {
            break;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let Some(six) = value(byte) else {
            return Err("base64 含非法字符".to_owned());
        };
        buffer = (buffer << 6) | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// 场景根节点列表：`scenes[scene].nodes`；没有就取所有未被 `children` 引用的节点。
fn scene_roots(root: &Json) -> Vec<usize> {
    let mut roots: Vec<usize> = Vec::new();
    let scenes = root.get("scenes").and_then(Json::as_array);
    let scene_index = root.get("scene").and_then(Json::as_usize).unwrap_or(0);
    if let Some(nodes) = scenes
        .and_then(|scenes| scenes.get(scene_index))
        .and_then(|scene| scene.get("nodes"))
        .and_then(Json::as_array)
    {
        roots.extend(nodes.iter().filter_map(Json::as_usize));
    }
    if roots.is_empty() {
        if let Some(nodes) = root.get("nodes").and_then(Json::as_array) {
            let mut is_child = HashSet::new();
            for node in nodes {
                if let Some(children) = node.get("children").and_then(Json::as_array) {
                    for child in children {
                        if let Some(index) = child.as_usize() {
                            is_child.insert(index);
                        }
                    }
                }
            }
            for index in 0..nodes.len() {
                if !is_child.contains(&index) {
                    roots.push(index);
                }
            }
        }
    }
    roots
}

/// glTF 列主序 16 元数组 → 契约 `geom23_math::Mat4`（行主序、行向量左乘即列主序的转置）。
fn gltf_matrix(values: &[f64]) -> Mat4 {
    let mut rows = [[0.0f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            rows[r][c] = values[r * 4 + c];
        }
    }
    Mat4::from_rows(rows)
}

/// 变换点（适配数组 ↔ `Point3D`；公式归 `Mat4::mul_point`）。
fn mat_point(m: &Mat4, p: [f64; 3]) -> [f64; 3] {
    let out = m.mul_point(Point3D {
        x: p[0],
        y: p[1],
        z: p[2],
    });
    [out.x, out.y, out.z]
}

/// 变换法线：逆转置线性部分后归一化（公式归 `geom23_math::mat`）；退化时退回 `(0,0,1)`。
fn mat_normal(m: &Mat4, n: [f64; 3]) -> [f64; 3] {
    let normal_matrix = m
        .inverse()
        .map(|inverse| inverse.transpose())
        .unwrap_or(*m);
    let transformed = normal_matrix.mul_vector(Vector3 {
        x: n[0],
        y: n[1],
        z: n[2],
    });
    let unit = geom23_math::mat::normalize(transformed).unwrap_or(Vector3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    });
    [unit.x, unit.y, unit.z]
}

/// 节点局部变换：`matrix`（列主序 16 个数）或 TRS（rotation 四元数 xyzw、translation、scale；
/// M = T·R·S → 行向量口径 p' = p·S·R^T·T^T，公式归 `geom23_math::quat3` / `Mat4`）。
fn node_matrix(node: &Json) -> Mat4 {
    if let Some(values) = node.get("matrix").and_then(Json::as_f64_vec) {
        if values.len() == 16 {
            return gltf_matrix(&values);
        }
    }
    let translation = node
        .get("translation")
        .and_then(Json::as_f64_vec)
        .filter(|values| values.len() >= 3)
        .unwrap_or_else(|| vec![0.0, 0.0, 0.0]);
    let rotation = node
        .get("rotation")
        .and_then(Json::as_f64_vec)
        .filter(|values| values.len() >= 4)
        .unwrap_or_else(|| vec![0.0, 0.0, 0.0, 1.0]);
    let scale = node
        .get("scale")
        .and_then(Json::as_f64_vec)
        .filter(|values| values.len() >= 3)
        .unwrap_or_else(|| vec![1.0, 1.0, 1.0]);
    let rot = quat3::to_mat4(Quat {
        w: rotation[3],
        x: rotation[0],
        y: rotation[1],
        z: rotation[2],
    });
    let scaling = Mat4::scaling(Vector3 {
        x: scale[0],
        y: scale[1],
        z: scale[2],
    });
    let translate = Mat4::translation(Vector3 {
        x: translation[0],
        y: translation[1],
        z: translation[2],
    });
    scaling.mul(&rot).mul(&translate)
}

/// 从 accessor 读浮点元组；`n` 是分量数（VEC2=2, VEC3=3, VEC4=4），只支持 FLOAT（5126）。
fn accessor_f32(root: &Json, bin: &[u8], index: usize, n: usize) -> Result<Vec<[f32; 4]>, String> {
    let accessor = root
        .get("accessors")
        .and_then(Json::as_array)
        .and_then(|list| list.get(index))
        .ok_or_else(|| format!("缺 accessor {index}"))?;
    let count = accessor
        .get("count")
        .and_then(Json::as_usize)
        .ok_or("accessor 缺 count")?;
    let component_type = accessor
        .get("componentType")
        .and_then(Json::as_u64)
        .ok_or("accessor 缺 componentType")?;
    if component_type != 5126 {
        return Err(format!(
            "只支持 FLOAT 顶点分量（componentType={component_type}）"
        ));
    }
    let view_index = accessor
        .get("bufferView")
        .and_then(Json::as_usize)
        .ok_or("accessor 缺 bufferView")?;
    let view = root
        .get("bufferViews")
        .and_then(Json::as_array)
        .and_then(|list| list.get(view_index))
        .ok_or_else(|| format!("缺 bufferView {view_index}"))?;
    let base = view.get("byteOffset").and_then(Json::as_usize).unwrap_or(0)
        + accessor
            .get("byteOffset")
            .and_then(Json::as_usize)
            .unwrap_or(0);
    let stride = view
        .get("byteStride")
        .and_then(Json::as_usize)
        .unwrap_or(n * 4);
    let mut out = Vec::with_capacity(count);
    for item in 0..count {
        let offset = base + item * stride;
        if offset + n * 4 > bin.len() {
            return Err(format!("accessor {index} 第 {item} 项越界"));
        }
        let mut value = [0.0f32; 4];
        for k in 0..n {
            let at = offset + k * 4;
            value[k] = f32::from_le_bytes([bin[at], bin[at + 1], bin[at + 2], bin[at + 3]]);
        }
        out.push(value);
    }
    Ok(out)
}

/// 从 accessor 读索引（UNSIGNED_BYTE / UNSIGNED_SHORT / UNSIGNED_INT）。
fn accessor_indices(root: &Json, bin: &[u8], index: usize) -> Result<Vec<u32>, String> {
    let accessor = root
        .get("accessors")
        .and_then(Json::as_array)
        .and_then(|list| list.get(index))
        .ok_or_else(|| format!("缺 accessor {index}"))?;
    let count = accessor
        .get("count")
        .and_then(Json::as_usize)
        .ok_or("accessor 缺 count")?;
    let component_type = accessor
        .get("componentType")
        .and_then(Json::as_u64)
        .ok_or("accessor 缺 componentType")?;
    let view_index = accessor
        .get("bufferView")
        .and_then(Json::as_usize)
        .ok_or("accessor 缺 bufferView")?;
    let view = root
        .get("bufferViews")
        .and_then(Json::as_array)
        .and_then(|list| list.get(view_index))
        .ok_or("accessor 缺 bufferView")?;
    let base = view.get("byteOffset").and_then(Json::as_usize).unwrap_or(0)
        + accessor
            .get("byteOffset")
            .and_then(Json::as_usize)
            .unwrap_or(0);
    let width = match component_type {
        5121 => 1usize,
        5123 => 2,
        5125 => 4,
        other => return Err(format!("不支持的索引 componentType={other}")),
    };
    let stride = view
        .get("byteStride")
        .and_then(Json::as_usize)
        .unwrap_or(width);
    let mut out = Vec::with_capacity(count);
    for item in 0..count {
        let offset = base + item * stride;
        if offset + width > bin.len() {
            return Err(format!("索引第 {item} 项越界"));
        }
        let value = match component_type {
            5121 => u32::from(bin[offset]),
            5123 => u32::from(u16::from_le_bytes([bin[offset], bin[offset + 1]])),
            _ => u32::from_le_bytes([
                bin[offset],
                bin[offset + 1],
                bin[offset + 2],
                bin[offset + 3],
            ]),
        };
        out.push(value);
    }
    Ok(out)
}

/// 贴图缓存：同一张图（按 glTF `images` 下标）只解码一次。
#[derive(Default)]
struct TextureCache {
    images: HashMap<usize, Option<Arc<GltfImage>>>,
}

impl TextureCache {
    fn image(
        &mut self,
        root: &Json,
        bin: &[u8],
        document: &Document<'_>,
        index: usize,
    ) -> Option<Arc<GltfImage>> {
        if let Some(cached) = self.images.get(&index) {
            return cached.clone();
        }
        let decoded = load_image(root, bin, document, index).map(Arc::new);
        self.images.insert(index, decoded.clone());
        decoded
    }
}

/// 读一张贴图：`uri`（data URI / 外链文件）或 `bufferView`（GLB 内嵌字节），按字节头分派 JPG / PNG。
fn load_image(root: &Json, bin: &[u8], document: &Document<'_>, index: usize) -> Option<GltfImage> {
    let image = root
        .get("images")
        .and_then(Json::as_array)
        .and_then(|list| list.get(index))?;
    let bytes: Vec<u8> = if let Some(uri) = image.get("uri").and_then(Json::as_str) {
        if uri.starts_with("data:") {
            load_uri(uri, document).ok()?
        } else {
            let path = document.resolve(uri);
            document.read(&path).ok()?
        }
    } else if let Some(view_index) = image.get("bufferView").and_then(Json::as_usize) {
        let view = root
            .get("bufferViews")
            .and_then(Json::as_array)
            .and_then(|list| list.get(view_index))?;
        let offset = view.get("byteOffset").and_then(Json::as_usize).unwrap_or(0);
        let length = view.get("byteLength").and_then(Json::as_usize)?;
        bin.get(offset..offset.checked_add(length)?)?.to_vec()
    } else {
        return None;
    };
    decode_image_bytes(&bytes)
}

/// 按字节头分派解码：JPEG（`FF D8 FF`）走 `geom23_image::jpeg`，PNG（`89 50 4E 47`）走 `geom23_image::png`。
fn decode_image_bytes(bytes: &[u8]) -> Option<GltfImage> {
    if geom23_image::jpeg::is_jpeg(bytes) {
        let image = geom23_image::jpeg::decode_jpeg(bytes).ok()?;
        return Some(GltfImage {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        });
    }
    if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        let png = geom23_image::png::decode_png(bytes).ok()?;
        let channels = usize::from(png.channels());
        // 16 位样本（0..=65535）按 255/65535 = 1/257 折回 8 位。
        let div = if png.bit_depth == 16 {
            257.0f32
        } else {
            1.0f32
        };
        let width = png.width as usize;
        let height = png.height as usize;
        let mut rgba = vec![255u8; width * height * 4];
        for pixel in 0..width * height {
            let src = &png.samples[pixel * channels..(pixel + 1) * channels];
            let to_u8 =
                |value: u16| -> u8 { (f32::from(value) / div).round().clamp(0.0, 255.0) as u8 };
            let (r, g, b, a) = match channels {
                1 => (to_u8(src[0]), to_u8(src[0]), to_u8(src[0]), 255),
                2 => (to_u8(src[0]), to_u8(src[0]), to_u8(src[0]), to_u8(src[1])),
                3 => (to_u8(src[0]), to_u8(src[1]), to_u8(src[2]), 255),
                _ => (to_u8(src[0]), to_u8(src[1]), to_u8(src[2]), to_u8(src[3])),
            };
            rgba[pixel * 4..pixel * 4 + 4].copy_from_slice(&[r, g, b, a]);
        }
        return Some(GltfImage {
            width: png.width,
            height: png.height,
            rgba,
        });
    }
    None
}

/// 读 `textureInfo`（`{ index, ... }`）：`textures[index].source` → `images[source]`，
/// 缺 `source` 回落到同下标图片。
fn load_texture_slot(
    root: &Json,
    bin: &[u8],
    document: &Document<'_>,
    tex_info: &Json,
    cache: &mut TextureCache,
) -> Option<Arc<GltfImage>> {
    let texture_index = tex_info.get("index").and_then(Json::as_usize)?;
    let source = root
        .get("textures")
        .and_then(Json::as_array)
        .and_then(|list| list.get(texture_index))
        .and_then(|texture| texture.get("source"))
        .and_then(Json::as_usize)
        .unwrap_or(texture_index);
    cache.image(root, bin, document, source)
}

/// 读一份材质（见模块文档的槽位清单）。
fn load_material(
    root: &Json,
    bin: &[u8],
    document: &Document<'_>,
    index: usize,
    cache: &mut TextureCache,
) -> GltfMaterial {
    let Some(material) = root
        .get("materials")
        .and_then(Json::as_array)
        .and_then(|list| list.get(index))
    else {
        return GltfMaterial::default();
    };
    let mut out = GltfMaterial {
        name: material
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or("material")
            .to_owned(),
        ..GltfMaterial::default()
    };
    if let Some(pbr) = material.get("pbrMetallicRoughness") {
        if let Some(values) = pbr.get("baseColorFactor").and_then(Json::as_f64_vec) {
            if values.len() == 4 {
                for k in 0..4 {
                    out.base_color[k] = values[k] as f32;
                }
            }
        }
        if let Some(value) = pbr.get("metallicFactor").and_then(Json::as_f64) {
            out.metallic = value as f32;
        }
        if let Some(value) = pbr.get("roughnessFactor").and_then(Json::as_f64) {
            out.roughness = value as f32;
        }
        if let Some(tex_info) = pbr.get("baseColorTexture") {
            out.textures.base_color = load_texture_slot(root, bin, document, tex_info, cache);
        }
        if let Some(tex_info) = pbr.get("metallicRoughnessTexture") {
            out.textures.metal_rough = load_texture_slot(root, bin, document, tex_info, cache);
        }
    }
    if let Some(tex_info) = material.get("normalTexture") {
        out.textures.normal = load_texture_slot(root, bin, document, tex_info, cache);
        if let Some(value) = tex_info.get("scale").and_then(Json::as_f64) {
            out.normal_scale = value as f32;
        }
    }
    if let Some(tex_info) = material.get("occlusionTexture") {
        out.textures.occlusion = load_texture_slot(root, bin, document, tex_info, cache);
        if let Some(value) = tex_info.get("strength").and_then(Json::as_f64) {
            out.occlusion_strength = value as f32;
        }
    }
    if let Some(values) = material.get("emissiveFactor").and_then(Json::as_f64_vec) {
        if values.len() >= 3 {
            for k in 0..3 {
                out.emissive_color[k] = values[k] as f32;
            }
        }
    }
    if let Some(tex_info) = material.get("emissiveTexture") {
        out.textures.emissive = load_texture_slot(root, bin, document, tex_info, cache);
    }
    if let Some(extensions) = material.get("extensions") {
        if let Some(strength) = extensions
            .get("KHR_materials_emissive_strength")
            .and_then(|ext| ext.get("emissiveStrength"))
            .and_then(Json::as_f64)
        {
            out.emissive_strength = strength as f32;
        }
        if let Some(clearcoat) = extensions.get("KHR_materials_clearcoat") {
            if let Some(value) = clearcoat.get("clearcoatFactor").and_then(Json::as_f64) {
                out.clearcoat = value as f32;
            }
            if let Some(value) = clearcoat
                .get("clearcoatRoughnessFactor")
                .and_then(Json::as_f64)
            {
                out.clearcoat_roughness = value as f32;
            }
            if let Some(tex_info) = clearcoat.get("clearcoatTexture") {
                out.textures.clearcoat = load_texture_slot(root, bin, document, tex_info, cache);
            }
            if let Some(tex_info) = clearcoat.get("clearcoatRoughnessTexture") {
                out.textures.clearcoat_roughness =
                    load_texture_slot(root, bin, document, tex_info, cache);
            }
            if let Some(tex_info) = clearcoat.get("clearcoatNormalTexture") {
                out.textures.clearcoat_normal =
                    load_texture_slot(root, bin, document, tex_info, cache);
            }
        }
        if let Some(specular) = extensions.get("KHR_materials_specular") {
            if let Some(values) = specular
                .get("specularColorFactor")
                .and_then(Json::as_f64_vec)
            {
                for k in 0..3.min(values.len()) {
                    out.specular_color_factor[k] = values[k] as f32;
                }
            }
            if let Some(value) = specular.get("specularFactor").and_then(Json::as_f64) {
                out.specular_strength = value as f32;
            }
            if let Some(tex_info) = specular.get("specularTexture") {
                out.textures.specular = load_texture_slot(root, bin, document, tex_info, cache);
            }
        }
    }
    out
}

/// 把一个三角形 primitive 折成一件 [`GltfPart`] 追加进模型；非三角形（mode ≠ 4 / 不足 3 个索引）跳过。
#[allow(clippy::too_many_arguments)]
fn append_primitive(
    root: &Json,
    bin: &[u8],
    document: &Document<'_>,
    prim: &Json,
    world: &Mat4,
    mesh_name: &str,
    model: &mut GltfModel,
    mat_cache: &mut HashMap<usize, usize>,
    default_mat: &mut Option<usize>,
    cache: &mut TextureCache,
) -> Result<(), String> {
    if let Some(mode) = prim.get("mode").and_then(Json::as_u64) {
        if mode != 4 {
            return Ok(()); // 只收三角形；点 / 线 / 条带跳过。
        }
    }
    let attributes = prim.get("attributes").ok_or("primitive 缺 attributes")?;
    let position_index = attributes
        .get("POSITION")
        .and_then(Json::as_usize)
        .ok_or("primitive 缺 POSITION")?;
    let positions = accessor_f32(root, bin, position_index, 3)?;
    let vertex_count = positions.len();
    if vertex_count == 0 {
        return Ok(());
    }
    let indices = match prim.get("indices").and_then(Json::as_usize) {
        Some(index) => accessor_indices(root, bin, index)?,
        None => (0..vertex_count as u32).collect(),
    };
    if indices.len() < 3 {
        return Ok(());
    }
    let triangle_count = indices.len() / 3;
    // 几何：位置与法线都乘世界矩阵（法线走逆转置）；UV 在导入边界翻一次 V。
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(vertex_count);
    for p in &positions {
        let world_point = mat_point(world, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
        points.push(world_point);
    }
    let normals = match attributes.get("NORMAL").and_then(Json::as_usize) {
        Some(index) => {
            let raw = accessor_f32(root, bin, index, 3)?;
            let mut out: Vec<[f64; 3]> = Vec::with_capacity(vertex_count);
            for item in &raw {
                let n = [f64::from(item[0]), f64::from(item[1]), f64::from(item[2])];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len > 1.0e-12 {
                    out.push(mat_normal(world, n));
                } else {
                    out.push([0.0, 0.0, 1.0]);
                }
            }
            out
        }
        None => vec![[0.0, 0.0, 1.0]; vertex_count],
    };
    let uvs = match attributes.get("TEXCOORD_0").and_then(Json::as_usize) {
        Some(index) => {
            let raw = accessor_f32(root, bin, index, 2)?;
            // 唯一换算：glTF v 向下 → USD st v 向上（只此一行）。
            raw.iter()
                .map(|uv| [f64::from(uv[0]), 1.0 - f64::from(uv[1])])
                .collect()
        }
        None => vec![[0.0, 0.0]; vertex_count],
    };
    if normals.len() != vertex_count || uvs.len() != vertex_count {
        return Err("glTF primitive 的法线 / UV 数量与顶点数不一致".to_owned());
    }
    let material = match prim.get("material").and_then(Json::as_usize) {
        Some(index) => {
            if let Some(&local) = mat_cache.get(&index) {
                local
            } else {
                let material = load_material(root, bin, document, index, cache);
                let local = model.materials.len();
                model.materials.push(material);
                mat_cache.insert(index, local);
                local
            }
        }
        None => *default_mat.get_or_insert_with(|| {
            let local = model.materials.len();
            model.materials.push(GltfMaterial::default());
            local
        }),
    };
    let mesh = Mesh {
        points,
        face_vertex_counts: vec![3; triangle_count],
        face_vertex_indices: indices[..triangle_count * 3].to_vec(),
        orientation: Orientation::RightHanded,
        normals: Some(Primvar {
            name: "primvars:normals".to_owned(),
            values: normals,
            interpolation: Interpolation::Vertex,
        }),
        uvs: Some(Primvar {
            name: "primvars:st".to_owned(),
            values: uvs,
            interpolation: Interpolation::Vertex,
        }),
        ..Mesh::new()
    };
    model.parts.push(GltfPart {
        name: mesh_name.to_owned(),
        mesh,
        material,
    });
    Ok(())
}

/// 递归场景节点：局部变换累乘到世界矩阵，再把节点挂的 mesh 各 primitive 摊平。
#[allow(clippy::too_many_arguments)]
fn visit_node(
    root: &Json,
    bin: &[u8],
    document: &Document<'_>,
    node_index: usize,
    parent: &Mat4,
    model: &mut GltfModel,
    mat_cache: &mut HashMap<usize, usize>,
    default_mat: &mut Option<usize>,
    visited: &mut HashSet<usize>,
    cache: &mut TextureCache,
) -> Result<(), String> {
    if !visited.insert(node_index) {
        return Ok(()); // 防循环引用。
    }
    let Some(node) = root
        .get("nodes")
        .and_then(Json::as_array)
        .and_then(|list| list.get(node_index))
    else {
        return Ok(());
    };
    let world = parent.mul(&node_matrix(node));
    if let Some(mesh_index) = node.get("mesh").and_then(Json::as_usize) {
        if let Some(mesh) = root
            .get("meshes")
            .and_then(Json::as_array)
            .and_then(|list| list.get(mesh_index))
        {
            let mesh_name = mesh.get("name").and_then(Json::as_str).unwrap_or("mesh");
            if let Some(primitives) = mesh.get("primitives").and_then(Json::as_array) {
                for prim in primitives {
                    append_primitive(
                        root,
                        bin,
                        document,
                        prim,
                        &world,
                        mesh_name,
                        model,
                        mat_cache,
                        default_mat,
                        cache,
                    )?;
                }
            }
        }
    }
    if let Some(children) = node.get("children").and_then(Json::as_array) {
        for child in children {
            if let Some(index) = child.as_usize() {
                visit_node(
                    root,
                    bin,
                    document,
                    index,
                    &world,
                    model,
                    mat_cache,
                    default_mat,
                    visited,
                    cache,
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_with_padding_and_whitespace() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVs\nbG8=").unwrap(), b"hello");
        assert!(base64_decode("!!!!").is_err());
    }

    #[test]
    fn trs_matrix_applies_translation_rotation_and_scale() {
        let node = parse(r#"{"translation":[1,2,3],"rotation":[0,0,0,1],"scale":[2,2,2]}"#)
            .expect("节点 JSON");
        let matrix = node_matrix(&node);
        let p = mat_point(&matrix, [1.0, 0.0, 0.0]);
        assert!(
            (p[0] - 3.0).abs() < 1e-9 && (p[1] - 2.0).abs() < 1e-9 && (p[2] - 3.0).abs() < 1e-9
        );
        let n = mat_normal(&matrix, [0.0, 1.0, 0.0]);
        assert!((n[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_non_gltf_text_file() {
        struct MapFs(HashMap<String, Vec<u8>>);
        impl FileSystem for MapFs {
            fn root(&self) -> &str {
                ""
            }
            fn read(&self, path: &str) -> geom23_contracts::error::Result<Vec<u8>> {
                self.0
                    .get(path)
                    .cloned()
                    .ok_or_else(|| geom23_contracts::error::ContractError::Io("missing".into()))
            }
            fn write(&mut self, _path: &str, _bytes: &[u8]) -> geom23_contracts::error::Result<()> {
                Ok(())
            }
            fn exists(&self, path: &str) -> bool {
                self.0.contains_key(path)
            }
            fn canonicalize(&self, path: &str) -> geom23_contracts::error::Result<String> {
                Ok(path.to_owned())
            }
            fn list(
                &self,
                _dir: &str,
            ) -> geom23_contracts::error::Result<Vec<geom23_contracts::fs::FsEntry>> {
                Ok(Vec::new())
            }
            fn watch(
                &mut self,
                _path: &str,
            ) -> geom23_contracts::error::Result<geom23_contracts::fs::WatchId> {
                Err(geom23_contracts::error::ContractError::Unsupported("no watch"))
            }
            fn unwatch(&mut self, _watch: geom23_contracts::fs::WatchId) {}
            fn take_changes(
                &mut self,
                _watch: geom23_contracts::fs::WatchId,
            ) -> Vec<geom23_contracts::fs::FsChange> {
                Vec::new()
            }
        }
        let mut files = HashMap::new();
        files.insert("bad.gltf".to_owned(), b"not json".to_vec());
        let err = load(&MapFs(files), "bad.gltf").expect_err("不是 glTF 文件");
        assert!(err.contains("JSON") || err.contains("解析"), "{err}");
    }
}
