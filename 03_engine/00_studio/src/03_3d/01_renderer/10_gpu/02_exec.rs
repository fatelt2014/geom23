// 代码风格鸿蒙化
// USD 未涉及：GPU 执行体只消费已折好的舞台 Model 与渲染视图，不读写 USD。

//! 是什么：三维渲染器的**原生 GPU 执行体**——把 `Model` 折成 [`GpuScene`]，带贴图材质按
//! 13 贴图槽烘成 2×2 全通道图集（基色/不透明度、金属/粗糙/遮蔽/清漆、法线/清漆粗糙度、
//! 自发光/阈值）上传 `setTextures`，交给 `geom23_gpu` 的离屏场景管线
//! （Vulkan `presenter::Presenter` / GLES `gles::GlesPresenter`）光栅化并读回，转成引擎统一的
//! 线性 f32 RGBA [`ImageBuffer`]。
//! 参数和返回：[`GpuExecutor::new`] 选链；[`GpuExecutor::step`] 视图键没变返回 `None`（复用上一帧），
//! 变了才提交一帧并返回线性图像与步骤耗时。
//! 一般用法：由 [`super::Renderer`] 在 Vulkan / GLES 链下持有；初始化或派发失败由上层回落 CPU。
//! 用在案例：所有三维案例的 Vulkan / GLES 执行链（`06_shader`、`01_animation`、模型编辑器等）。

use std::sync::OnceLock;
use std::time::Instant;

use geom23_contracts::base::{Color4, Extent2D};
use geom23_contracts::fs::FileSystem;
use geom23_contracts::material::{
    SourceColorSpace, TextureBinding, TextureChannel, TextureSampler,
};
use geom23_platform::fs::SandboxFs;
use geom23_gpu::gles::GlesPresenter;
use geom23_gpu::presenter::GpuPresenter;
use geom23_gpu::scene::TextureSource;
use geom23_gpu::texture::AddressMode;
use geom23_image::buffer::ImageBuffer;
use geom23_image::transfer::{linear_to_srgb, srgb_to_linear};

use crate::error::StudioError;
use crate::renderer::texture::{
    handle_of_slot, TextureBank, SLOT_BASE_COLOR, SLOT_CLEARCOAT, SLOT_CLEARCOAT_ROUGHNESS,
    SLOT_EMISSIVE, SLOT_METALLIC, SLOT_NORMAL, SLOT_OCCLUSION, SLOT_OPACITY,
    SLOT_OPACITY_THRESHOLD, SLOT_ROUGHNESS,
};
use crate::stage::model::{MaterialTextures, MaterialValues, Model};

use super::gpu::GpuScene;
use super::viewport::VIEWPORT_BACKGROUND;
use super::{Chain, Choice, RenderView, StepTime, ViewKey};

/// 顶点色图集（`primvars:displayColor`）单象限边长（像素）：256×256 格可放 65536 个顶点。
const ATLAS_RES: usize = 256;
/// 材质图集单象限边长上限（像素）：按材质贴图原始尺寸取（导入模型 1024² 保持 1:1，不再统一压到
/// 256² 导致放大后糊成色块）；超过上限才降采样，控制单张图集内存（2048² RGBA）。
const MAX_ATLAS_QUAD: usize = 1024;

/// 一张烘好的 2×2 全通道材质图集（行 0 = V=0；布局同 GPU 场景着色器的 `texQuad`：
/// 左上 Q0 基色+不透明度、右上 Q1 金属/粗糙/遮蔽/清漆、左下 Q2 法线+清漆粗糙度、右下 Q3 自发光+阈值）。
struct GpuAtlas {
    side: u32,
    px: Vec<[f32; 4]>,
}

/// 材质图集缓存键：材质名 + 标量参数 + 贴图路径表；任一变化才重读 PNG 重烘图集。
type AtlasKey = Vec<(String, MaterialValues, MaterialTextures)>;

fn build_atlas_key(model: &Model) -> AtlasKey {
    model
        .materials()
        .iter()
        .map(|material| {
            (
                material.name().to_string(),
                material.values,
                material.textures.clone(),
            )
        })
        .collect()
}

/// 零分配比较当前材质表与缓存键：动画帧只改实体旋转，材质键逐帧相同。
fn materials_match(model: &Model, key: &AtlasKey) -> bool {
    model.materials().len() == key.len()
        && model
            .materials()
            .iter()
            .zip(key.iter())
            .all(|(material, (name, values, textures))| {
                material.name() == name
                    && material.values == *values
                    && material.textures == *textures
            })
}

/// 几何 / 材质 / 灯的静态签名：相同则复用已摊平的 GPU 网格与材质推送常量，只刷新视图动态量。
#[derive(Default, PartialEq)]
struct SceneSig {
    flip_y: bool,
    entities: Vec<EntitySig>,
    lights: Vec<LightSig>,
}

#[derive(PartialEq)]
struct EntitySig {
    revision: u64,
    points: usize,
    face_counts: usize,
    face_indices: usize,
    normals: usize,
    uvs: usize,
    material: String,
    /// 顶点色摘要（0 = 没有 `primvars:displayColor`；非 0 = 有，变了就重烘色格图集并重折场景）。
    colors: u64,
}

#[derive(PartialEq)]
struct LightSig {
    kind: u8,
    color: [u32; 3],
    intensity: u32,
    position: [u64; 3],
    look_at: [u64; 3],
    radius: u64,
    width: u64,
    height: u64,
    angle: u64,
    diffusion: [u32; 2],
    shaping: Option<[u32; 3]>,
}

fn light_kind_code(kind: crate::stage::LightKind) -> u8 {
    use crate::stage::LightKind;
    match kind {
        LightKind::Distant => 0,
        LightKind::Sphere => 1,
        LightKind::Rect => 2,
        LightKind::Disk => 3,
        LightKind::Cylinder => 4,
        LightKind::Dome => 5,
    }
}

/// 单个实体顶点色的 FNV-1a 摘要：没有 `primvars:displayColor` 为 0；有则非 0（末位或 1 保证）。
fn entity_color_hash(entity: &crate::stage::Entity) -> u64 {
    let Some(colors) = super::gpu::display_colors(&entity.mesh) else {
        return 0;
    };
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ colors.len() as u64;
    for color in &colors {
        for channel in color {
            hash ^= u64::from(channel.to_bits());
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash | 1
}

/// 全模型逐实体顶点色摘要（与 `model.entities()` 对齐）。
fn color_key(model: &Model) -> Vec<u64> {
    model.entities().iter().map(entity_color_hash).collect()
}

fn scene_signature(model: &Model, flip_y: bool) -> SceneSig {
    let entities = model
        .entities()
        .iter()
        .map(|entity| {
            let mesh = &entity.mesh;
            EntitySig {
                revision: mesh.revision,
                points: mesh.points.len(),
                face_counts: mesh.face_vertex_counts.len(),
                face_indices: mesh.face_vertex_indices.len(),
                normals: mesh.normals.as_ref().map_or(0, |normals| normals.len()),
                uvs: mesh.uvs.as_ref().map_or(0, |uvs| uvs.len()),
                material: entity.material().to_owned(),
                colors: entity_color_hash(entity),
            }
        })
        .collect();
    let lights = model
        .lights()
        .iter()
        .map(|light| {
            let color = light.color();
            let position = light.position();
            let look_at = light.look_at();
            LightSig {
                kind: light_kind_code(light.kind()),
                color: [color.r.to_bits(), color.g.to_bits(), color.b.to_bits()],
                intensity: light.effective_intensity().to_bits(),
                position: [position.x.to_bits(), position.y.to_bits(), position.z.to_bits()],
                look_at: [look_at.x.to_bits(), look_at.y.to_bits(), look_at.z.to_bits()],
                radius: light.radius().to_bits(),
                width: light.width().to_bits(),
                height: light.height().to_bits(),
                angle: light.angle_deg().to_bits(),
                diffusion: [light.diffuse().to_bits(), light.specular().to_bits()],
                shaping: light.shaping().map(|shaping| {
                    [
                        shaping.cone_angle_deg.to_bits(),
                        shaping.cone_softness.to_bits(),
                        shaping.focus.map_or(0, f32::to_bits),
                    ]
                }),
            }
        })
        .collect();
    SceneSig {
        flip_y,
        entities,
        lights,
    }
}

/// 按 13 贴图槽口径从 `TextureBank` 取一个通道（颜色图已线性化，数据图 raw）。
fn sample_slot(
    bank: &TextureBank,
    material_index: usize,
    slot: usize,
    channel: TextureChannel,
    color_space: SourceColorSpace,
    uv: [f32; 2],
) -> Option<Color4> {
    let binding = TextureBinding {
        texture: handle_of_slot(material_index, slot),
        channel,
        color_space,
    };
    bank.sample_binding(&binding, uv)
}

/// 把一份材质的全部已声明贴图烘成一张 2×2 图集（未声明的通道取标量参数兜底）。
fn bake_atlas(
    bank: &TextureBank,
    material_index: usize,
    values: &MaterialValues,
    textures: &MaterialTextures,
    q: usize,
) -> GpuAtlas {
    let side = q * 2;
    let inv_q = 1.0 / q as f32;
    let mut px = vec![[0.0_f32; 4]; side * side];
    let mut put = |qx: usize, qy: usize, x: usize, y: usize, value: [f32; 4]| {
        px[(qy * q + y) * side + qx * q + x] = value;
    };
    for y in 0..q {
        let v = (y as f32 + 0.5) * inv_q;
        for x in 0..q {
            let u = (x as f32 + 0.5) * inv_q;
            let uv = [u, v];
            let linear_rgb = |slot: usize| {
                sample_slot(
                    bank,
                    material_index,
                    slot,
                    TextureChannel::Rgb,
                    SourceColorSpace::Linear,
                    uv,
                )
            };
            let raw_r = |slot: usize| {
                sample_slot(
                    bank,
                    material_index,
                    slot,
                    TextureChannel::R,
                    SourceColorSpace::Raw,
                    uv,
                )
            };
            let raw_g = |slot: usize| {
                sample_slot(
                    bank,
                    material_index,
                    slot,
                    TextureChannel::G,
                    SourceColorSpace::Raw,
                    uv,
                )
            };
            let raw_rgb = |slot: usize| {
                sample_slot(
                    bank,
                    material_index,
                    slot,
                    TextureChannel::Rgb,
                    SourceColorSpace::Raw,
                    uv,
                )
            };

            let base = match textures.base_color {
                Some(_) => linear_rgb(SLOT_BASE_COLOR).map_or(
                    [
                        values.base_color.r,
                        values.base_color.g,
                        values.base_color.b,
                    ],
                    |c| [c.r, c.g, c.b],
                ),
                None => [
                    values.base_color.r,
                    values.base_color.g,
                    values.base_color.b,
                ],
            };
            let emissive = match textures.emissive {
                Some(_) => linear_rgb(SLOT_EMISSIVE).map_or(
                    [values.emissive.r, values.emissive.g, values.emissive.b],
                    |c| [c.r, c.g, c.b],
                ),
                None => [values.emissive.r, values.emissive.g, values.emissive.b],
            };
            let (metallic, roughness) = if textures.metal_rough.is_some() {
                (
                    raw_r(SLOT_METALLIC).map_or(values.metallic, |c| c.r),
                    raw_g(SLOT_ROUGHNESS).map_or(values.roughness, |c| c.g),
                )
            } else {
                (
                    if textures.metallic.is_some() {
                        raw_r(SLOT_METALLIC).map_or(values.metallic, |c| c.r)
                    } else {
                        values.metallic
                    },
                    if textures.roughness.is_some() {
                        raw_r(SLOT_ROUGHNESS).map_or(values.roughness, |c| c.r)
                    } else {
                        values.roughness
                    },
                )
            };
            let occlusion = if textures.occlusion.is_some() {
                raw_r(SLOT_OCCLUSION).map_or(values.occlusion, |c| c.r)
            } else {
                values.occlusion
            };
            let (clearcoat, clearcoat_roughness) = if textures.clearcoat.is_some() {
                (
                    raw_r(SLOT_CLEARCOAT).map_or(values.clearcoat, |c| c.r),
                    raw_g(SLOT_CLEARCOAT_ROUGHNESS).map_or(values.clearcoat_roughness, |c| c.g),
                )
            } else if textures.clearcoat_roughness.is_some() {
                (
                    values.clearcoat,
                    raw_r(SLOT_CLEARCOAT_ROUGHNESS).map_or(values.clearcoat_roughness, |c| c.r),
                )
            } else {
                (values.clearcoat, values.clearcoat_roughness)
            };
            let (opacity, opacity_threshold) = if textures.opacity.is_some() {
                (
                    raw_r(SLOT_OPACITY).map_or(values.opacity, |c| c.r),
                    raw_g(SLOT_OPACITY_THRESHOLD).map_or(values.opacity_threshold, |c| c.g),
                )
            } else if textures.opacity_threshold.is_some() {
                (
                    values.opacity,
                    raw_r(SLOT_OPACITY_THRESHOLD).map_or(values.opacity_threshold, |c| c.r),
                )
            } else {
                (values.opacity, values.opacity_threshold)
            };
            let normal = if textures.normal.is_some() {
                raw_rgb(SLOT_NORMAL).map_or(
                    [
                        values.normal[0] * 0.5 + 0.5,
                        values.normal[1] * 0.5 + 0.5,
                        values.normal[2] * 0.5 + 0.5,
                    ],
                    |c| [c.r, c.g, c.b],
                )
            } else {
                [
                    values.normal[0] * 0.5 + 0.5,
                    values.normal[1] * 0.5 + 0.5,
                    values.normal[2] * 0.5 + 0.5,
                ]
            };
            let clamp1 = |value: f32| value.clamp(0.0, 1.0);
            put(
                0,
                0,
                x,
                y,
                [
                    clamp1(base[0]),
                    clamp1(base[1]),
                    clamp1(base[2]),
                    clamp1(opacity),
                ],
            );
            put(
                1,
                0,
                x,
                y,
                [
                    clamp1(metallic),
                    clamp1(roughness).max(0.04),
                    clamp1(occlusion),
                    clamp1(clearcoat),
                ],
            );
            put(
                0,
                1,
                x,
                y,
                [
                    clamp1(normal[0]),
                    clamp1(normal[1]),
                    clamp1(normal[2]),
                    clamp1(clearcoat_roughness),
                ],
            );
            put(
                1,
                1,
                x,
                y,
                [
                    clamp1(emissive[0]),
                    clamp1(emissive[1]),
                    clamp1(emissive[2]),
                    clamp1(opacity_threshold),
                ],
            );
        }
    }
    GpuAtlas {
        side: side as u32,
        px,
    }
}

/// 读 PNG 并烘出全部带贴图材质的图集；同时给出与 `model.entities()` 对齐的贴图槽位（0 = 默认白）。
fn material_texture_paths(textures: &MaterialTextures) -> Vec<(usize, &str)> {
    let mut out: Vec<(usize, &str)> = Vec::new();
    let slots: [(usize, Option<&str>); 14] = [
        (SLOT_BASE_COLOR, textures.base_color.as_deref()),
        (SLOT_EMISSIVE, textures.emissive.as_deref()),
        (SLOT_METALLIC, textures.metallic.as_deref()),
        (SLOT_ROUGHNESS, textures.roughness.as_deref()),
        (4, textures.metal_rough.as_deref()),
        (SLOT_OCCLUSION, textures.occlusion.as_deref()),
        (SLOT_NORMAL, textures.normal.as_deref()),
        (6, textures.clearcoat.as_deref()),
        (7, textures.clearcoat_roughness.as_deref()),
        (SLOT_OPACITY, textures.opacity.as_deref()),
        (SLOT_OPACITY_THRESHOLD, textures.opacity_threshold.as_deref()),
        (10, textures.specular_color.as_deref()),
        (11, textures.ior.as_deref()),
        (12, textures.displacement.as_deref()),
    ];
    for (slot, path) in slots {
        if let Some(path) = path {
            out.push((slot, path));
        }
    }
    out
}

/// 读 PNG 宽高（宽高解析归 `geom23_io::image_io::png_file_dimensions`，本层只提供文件系统）。
fn png_size(path: &str) -> Option<(u32, u32)> {
    let fs = SandboxFs::new("").ok()?;
    geom23_io::image_io::png_file_dimensions(&fs, &crate::stage::resolve_path(path).to_string_lossy())
}

/// 文件内容指纹（长度 + FNV-1a 64）：导入模型每个部件各存一份内容完全相同的派生贴图，
/// 用它把内容一致的材质合并到同一张图集槽位，避免重复烘焙与重复占显存。
fn file_fingerprint(path: &str) -> (u64, u64) {
    let Ok(fs) = SandboxFs::new("") else {
        return (0, 0);
    };
    let Ok(bytes) = fs.read(&crate::stage::resolve_path(path).to_string_lossy()) else {
        return (0, 0);
    };
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in &bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (bytes.len() as u64, hash)
}

/// 图集单象限边长：取该材质全部贴图的最大边（上限 [`MAX_ATLAS_QUAD`]），保持原始分辨率。
fn atlas_quadrant_size(textures: &MaterialTextures) -> usize {
    let mut max_dim = 0_u32;
    for (_, path) in material_texture_paths(textures) {
        if let Some((width, height)) = png_size(path) {
            max_dim = max_dim.max(width).max(height);
        }
    }
    if max_dim == 0 {
        return ATLAS_RES;
    }
    (max_dim as usize).clamp(1, MAX_ATLAS_QUAD)
}

fn bake_atlases(model: &Model) -> Result<(Vec<GpuAtlas>, Vec<u32>), StudioError> {
    let bank = TextureBank::from_model(model)?;
    let mut material_slots = vec![0_u32; model.materials().len()];
    let mut atlases: Vec<GpuAtlas> = Vec::new();
    let mut dedupe: Vec<((MaterialValues, Vec<(usize, u64, u64)>), u32)> = Vec::new();
    for (index, material) in model.materials().iter().enumerate() {
        if material.textures.is_empty() {
            continue;
        }
        let signature = material_texture_paths(&material.textures)
            .into_iter()
            .map(|(slot, path)| {
                let (len, hash) = file_fingerprint(path);
                (slot, len, hash)
            })
            .collect::<Vec<_>>();
        let signature = (material.values, signature);
        if let Some((_, slot)) = dedupe.iter().find(|(known, _)| *known == signature) {
            material_slots[index] = *slot;
            continue;
        }
        let q = atlas_quadrant_size(&material.textures);
        atlases.push(bake_atlas(
            &bank,
            index,
            &material.values,
            &material.textures,
            q,
        ));
        let slot = atlases.len() as u32;
        material_slots[index] = slot;
        dedupe.push((signature, slot));
    }
    let entity_slots = model
        .entities()
        .iter()
        .map(|entity| {
            model
                .materials()
                .iter()
                .position(|material| material.name() == entity.material())
                .map_or(0, |index| material_slots[index])
        })
        .collect();
    Ok((atlases, entity_slots))
}

/// 把一份网格的顶点色（`primvars:displayColor`，线性 RGB）烘成一张 2×2 全通道图集：
///
/// - Q0（左上 256×256）：第 `i` 个顶点放格 `(i % 256, i / 256)`（`gpu::palette_uv` 取格心），
///   其余格填材质基色；alpha = 材质不透明度；
/// - Q1 / Q2 / Q3：按材质标量参数兜底（金属度 / 粗糙度 / 遮蔽 / 清漆、法线中性 `(0.5, 0.5, 1)` + 清漆粗糙度、
///   自发光 + 不透明度阈值），与 `bake_atlas` 同一口径。
///
/// 顶点数超过 65536（256×256 格放不下）时显式报错，交上层回落 CPU 光栅基线，不静默丢色。
fn bake_palette_atlas(values: &MaterialValues, colors: &[[f32; 3]]) -> Result<GpuAtlas, StudioError> {
    let q = ATLAS_RES;
    if colors.len() > q * q {
        return Err(StudioError::new(format!(
            "GPU 顶点色图集：实体顶点数 {} 超过 {}（256×256 格），无法用颜色图集表达",
            colors.len(),
            q * q
        )));
    }
    let clamp1 = |value: f32| value.clamp(0.0, 1.0);
    let side = q * 2;
    let opacity = clamp1(values.opacity);
    let mut px = vec![[
        values.base_color.r,
        values.base_color.g,
        values.base_color.b,
        opacity,
    ]; side * side];
    let q1 = [
        clamp1(values.metallic),
        clamp1(values.roughness).max(0.04),
        clamp1(values.occlusion),
        clamp1(values.clearcoat),
    ];
    let q2 = [0.5, 0.5, 1.0, clamp1(values.clearcoat_roughness)];
    let q3 = [
        clamp1(values.emissive.r),
        clamp1(values.emissive.g),
        clamp1(values.emissive.b),
        clamp1(values.opacity_threshold),
    ];
    for y in 0..q {
        for x in 0..q {
            let put = |qx: usize, qy: usize, value: [f32; 4], px: &mut Vec<[f32; 4]>| {
                px[(qy * q + y) * side + qx * q + x] = value;
            };
            put(1, 0, q1, &mut px);
            put(0, 1, q2, &mut px);
            put(1, 1, q3, &mut px);
        }
    }
    for (index, color) in colors.iter().enumerate() {
        let cx = index % q;
        let cy = index / q;
        px[(cy * side) + cx] = [
            clamp1(color[0]),
            clamp1(color[1]),
            clamp1(color[2]),
            opacity,
        ];
    }
    Ok(GpuAtlas {
        side: side as u32,
        px,
    })
}

/// 烘出全部 GPU 图集：带贴图的材质照旧（`bake_atlases`），无材质贴图但带 `primvars:displayColor`
/// 的实体另烘一张顶点色图集。返回（图集表，逐实体贴图槽位，逐实体是否走顶点色图集）。
fn bake_gpu_atlases(model: &Model) -> Result<(Vec<GpuAtlas>, Vec<u32>, Vec<bool>), StudioError> {
    let (mut atlases, mut entity_textures) = bake_atlases(model)?;
    let mut palette_entities = vec![false; model.entities().len()];
    for (index, entity) in model.entities().iter().enumerate() {
        if !entity.textures.is_empty() {
            continue;
        }
        let Some(colors) = super::gpu::display_colors(&entity.mesh) else {
            continue;
        };
        atlases.push(bake_palette_atlas(&entity.values, &colors)?);
        entity_textures[index] = atlases.len() as u32;
        palette_entities[index] = true;
    }
    Ok((atlases, entity_textures, palette_entities))
}

/// 当前驻留的 GPU 离屏链路。
enum Surface {
    /// Vulkan：`geom23_gpu::presenter::Presenter`（隐藏宿主窗口 + 交换链离屏读回）。
    Vulkan(GpuPresenter),
    /// GLES：`geom23_gpu::gles::GlesPresenter`（ANGLE ES 3.0 离屏 FBO + `glReadPixels`）。
    Gles(GlesPresenter),
}

impl Surface {
    /// 面板 / 日志里的后端名。
    fn backend_note(&self) -> &'static str {
        match self {
            Self::Vulkan(_) => "geom23_gpu Vulkan 原生（SPIR-V 场景管线）",
            Self::Gles(_) => "geom23_gpu GLES 原生（ES 3.0 场景管线）",
        }
    }
}

/// 8 位 sRGB 字节 → 线性 f32 的 256 项查表（与 `geom23_image::transfer::srgb_to_linear` 同式）。
fn srgb_byte_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            *slot = srgb_to_linear(index as f32 / 255.0);
        }
        table
    })
}

/// 原生 GPU 执行体：一条链 + 一台渲染器档位，离屏画布与折好的场景跨帧复用。
pub(crate) struct GpuExecutor {
    chain: Chain,
    choice: Choice,
    surface: Option<Surface>,
    /// 当前离屏画幅（像素；变化时 resize 或重建链路）。
    extent: (u32, u32),
    /// 最近一帧折好的 GPU 场景（灯表已绑进 presenter）。
    scene: Option<GpuScene>,
    /// 当前舞台模型（`set_model` 换新；`step` 时按需重折场景）。
    model: Model,
    /// 已烘好的 2×2 全通道图集（材质图集 + 顶点色图集；`Presenter::setTextures` 表的 1.. 槽位；0 恒为默认白）。
    atlases: Vec<GpuAtlas>,
    /// 与 `model.entities()` 对齐的贴图槽位（0 = 默认白 / 数值材质）。
    entity_textures: Vec<u32>,
    /// 与 `model.entities()` 对齐：该实体的图集槽位是否为顶点色图集（UV 改走格心）。
    entity_colored: Vec<bool>,
    /// 当前图集对应的材质缓存键。
    atlas_key: AtlasKey,
    /// 当前图集对应的逐实体顶点色摘要（变了就重烘顶点色图集）。
    color_key: Vec<u64>,
    /// 最近一次重建场景时的几何 / 灯静态签名。
    scene_sig: SceneSig,
    /// GPU 几何缓存键（传给 `drawSceneCaptureKeyed`；仅重折场景时递增，动画 / 相机移动复用已上传网格）。
    mesh_key: u64,
    /// 最近一次成功出图对应的视图键；相同则直接复用上一帧。
    last_key: Option<ViewKey>,
    /// 读回缓冲（跨帧复用容量）。
    capture: Vec<u8>,
    /// 最近一帧提交的三角形数（诊断面板读数）。
    triangles: u64,
}

impl GpuExecutor {
    /// 建执行体（链路在首帧 `step` 时按画幅懒建，失败由 [`super::Renderer`] 回落 CPU）。
    pub(crate) fn new(chain: Chain, choice: Choice, model: &Model) -> Self {
        Self {
            chain,
            choice,
            surface: None,
            extent: (0, 0),
            scene: None,
            model: model.clone(),
            atlases: Vec::new(),
            entity_textures: Vec::new(),
            entity_colored: Vec::new(),
            atlas_key: Vec::new(),
            color_key: Vec::new(),
            scene_sig: SceneSig::default(),
            mesh_key: 0,
            last_key: None,
            capture: Vec::new(),
            triangles: 0,
        }
    }

    /// 换舞台模型（动画帧 / 模型编辑）：只记新模型并清视图键；下一帧 `step` 用静态签名
    /// 判断是仅刷新实例变换（动画 / 相机移动）还是重折网格（几何 / 材质 / 灯变化）。
    pub(crate) fn update_model(&mut self, model: &Model) {
        self.model = model.clone();
        self.last_key = None;
    }

    /// 当前舞台模型（失败回落 CPU 时用它建 CPU 后端）。
    pub(crate) fn model(&self) -> &Model {
        &self.model
    }

    /// 最近一次实际使用的链上后端文案（面板「链上后端」行）。
    pub(crate) fn backend_note(&self) -> &'static str {
        self.surface.as_ref().map_or(
            if self.chain == Chain::Gles {
                "geom23_gpu GLES 原生（ES 3.0 场景管线）"
            } else {
                "geom23_gpu Vulkan 原生（SPIR-V 场景管线）"
            },
            Surface::backend_note,
        )
    }

    /// 清缓存（强制下一帧重画）：保留已折场景，只清视图键。
    pub(crate) fn reset(&mut self) {
        self.last_key = None;
    }

    /// 确保离屏链路存在且画幅匹配；首次按链名建，之后只 resize。
    fn ensure_surface(&mut self, width: u32, height: u32) -> Result<(), StudioError> {
        let target = (width.max(1), height.max(1));
        if self.surface.is_some() && self.extent == target {
            return Ok(());
        }
        match self.surface.as_mut() {
            Some(Surface::Vulkan(presenter)) => {
                presenter.resize(target.0, target.1).map_err(|error| {
                    StudioError::new(format!("GPU Vulkan 离屏画幅调整失败：{error}"))
                })?
            }
            Some(Surface::Gles(presenter)) => presenter
                .resize(target.0, target.1)
                .map_err(|error| StudioError::new(format!("GPU GLES 离屏画幅调整失败：{error}")))?,
            None => {
                let surface = match self.chain {
                    Chain::Gles => {
                        let mut presenter = GlesPresenter::forOffscreen(target.0, target.1)
                            .map_err(|error| {
                                StudioError::new(format!("GPU GLES 离屏链路初始化失败：{error}"))
                            })?;
                        // GLES 的 0 号「默认白」贴图只在首次 setTextures 时创建；未调用时
                        // 采样器绑 0 号纹理会读到黑色，把全部无贴图材质乘成纯黑。
                        presenter.setTextures(&[]).map_err(|error| {
                            StudioError::new(format!("GPU GLES 默认白贴图初始化失败：{error}"))
                        })?;
                        // 半透明材质（opacity < 1 / 不透明度贴图）走标准 alpha 混合。
                        presenter.setSceneBlend(true);
                        Surface::Gles(presenter)
                    }
                    _ => GpuPresenter::forOffscreen(target.0, target.1)
                        .map(Surface::Vulkan)
                        .map_err(|error| {
                            StudioError::new(format!("GPU Vulkan 离屏链路初始化失败：{error}"))
                        })?,
                };
                self.surface = Some(surface);
            }
        }
        self.extent = target;
        self.scene = None;
        Ok(())
    }

    /// 推进一帧：视图键没变返回 `None`；变了把场景提交 GPU 并读回为线性 f32 图像。
    ///
    /// 返回 `(新图, 步骤耗时, 三角形数, 覆盖像素数, 本轮渲染耗时 ms)`。
    ///
    /// `本轮渲染耗时` 只计 GPU 提交 + 读回解码（稳态单帧成本），不含图集烘焙 / 管线编译等一次性初始化。
    /// 失败返回明确错误（上层据此回落 CPU 并如实标注）。
    pub(crate) fn step(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
    ) -> Result<(Option<ImageBuffer>, Vec<StepTime>, u64, u64, f64), StudioError> {
        if self.last_key == Some(view.key) && self.surface.is_some() && self.scene.is_some() {
            return Ok((None, Vec::new(), self.triangles, 0, 0.0));
        }
        let mut steps: Vec<StepTime> = Vec::new();
        let (prep_name, draw_name, landing_name) = match self.choice {
            Choice::Viewport => ("视口 02 清屏", "视口 04 光栅化", "视口 05 落图"),
            _ => ("光栅 02 天空清屏", "光栅 04 光栅化", "光栅 05 落图"),
        };

        // ① 离屏链路 + 材质图集 + 场景折取。
        let started = Instant::now();
        self.ensure_surface(extent.width, extent.height)?;
        // 材质贴图只在材质内容变化时重读 PNG / 重烘 2×2 图集（动画帧 / 相机移动不重烘）；
        // 顶点色（`primvars:displayColor`）同理：逐实体摘要变了才重烘顶点色图集。
        let materials_changed = !materials_match(&self.model, &self.atlas_key);
        let colors_changed = self.color_key != color_key(&self.model);
        if materials_changed || colors_changed {
            let (atlases, entity_textures, entity_colored) = bake_gpu_atlases(&self.model)?;
            self.atlases = atlases;
            self.entity_textures = entity_textures;
            self.entity_colored = entity_colored;
            self.atlas_key = build_atlas_key(&self.model);
            self.color_key = color_key(&self.model);
        }
        // Vulkan 裁剪空间 Y 向下要翻 Y，GLES NDC +Y 向上不翻。
        let flip_y = matches!(self.surface, Some(Surface::Vulkan(_)));
        let sig = scene_signature(&self.model, flip_y);
        let rebuild_scene = self.scene.is_none() || materials_changed || sig != self.scene_sig;
        if rebuild_scene {
            let scene = GpuScene::from_model(
                &self.model,
                view,
                flip_y,
                &self.entity_textures,
                &self.entity_colored,
            )?;
            self.triangles = scene.triangle_count();
            self.mesh_key = self.mesh_key.wrapping_add(1).max(1);
            self.scene = Some(scene);
            self.scene_sig = sig;
        } else if let Some(scene) = self.scene.as_mut() {
            // 几何 / 材质 / 灯都没变：只刷新逐实例 MVP / 模型阵 / 法线阵 / 眼位，不重摊网格。
            scene.update_view(&self.model, view, flip_y)?;
        }
        let scene = self.scene.as_ref().expect("上面已保证 GPU 场景存在");
        {
            let lights = Some(scene.lights().clone());
            // 2×2 图集整表上 GPU（默认白由 Presenter 的 0 号槽承担）；只在场景重建 / 画幅重建后上传。
            let sources: Vec<TextureSource<'_>> = if rebuild_scene {
                self.atlases
                    .iter()
                    .map(|atlas| TextureSource {
                        width: atlas.side,
                        height: atlas.side,
                        px: &atlas.px,
                        linear8: None,
                        wrap: [AddressMode::ClampToEdge; 2],
                    })
                    .collect()
            } else {
                Vec::new()
            };
            match self
                .surface
                .as_mut()
                .expect("ensure_surface 刚保证链路存在")
            {
                Surface::Vulkan(presenter) => {
                    presenter.setSky(None);
                    presenter.setLights(lights);
                    if !sources.is_empty() {
                        presenter.setTextures(&sources).map_err(|error| {
                            StudioError::new(format!("GPU Vulkan 材质图集上传失败：{error}"))
                        })?;
                    }
                }
                Surface::Gles(presenter) => {
                    presenter.setSky(None);
                    presenter.setLights(lights);
                    if !sources.is_empty() {
                        presenter.setTextures(&sources).map_err(|error| {
                            StudioError::new(format!("GPU GLES 材质图集上传失败：{error}"))
                        })?;
                    }
                }
            }
        }
        steps.push(StepTime {
            name: prep_name,
            ms: started.elapsed().as_secs_f64() * 1e3,
        });

        // ② 提交 GPU：清屏色按 sRGB 编码写入 UNORM 目标（着色器输出同样编码）。
        let draw_started = Instant::now();
        let background = if self.choice == Choice::Viewport {
            [
                VIEWPORT_BACKGROUND.r as f32,
                VIEWPORT_BACKGROUND.g as f32,
                VIEWPORT_BACKGROUND.b as f32,
                1.0,
            ]
        } else {
            scene.background()
        };
        let clear = [
            linear_to_srgb(background[0].clamp(0.0, 1.0)),
            linear_to_srgb(background[1].clamp(0.0, 1.0)),
            linear_to_srgb(background[2].clamp(0.0, 1.0)),
            1.0,
        ];
        self.capture.clear();
        let result = match self
            .surface
            .as_mut()
            .expect("ensure_surface 刚保证链路存在")
        {
            Surface::Vulkan(presenter) => presenter
                .drawSceneCaptureKeyed(
                    clear,
                    &scene.mesh(),
                    scene.instances(),
                    self.mesh_key,
                    &mut self.capture,
                )
                .map_err(|error| StudioError::new(format!("GPU Vulkan 场景提交失败：{error}"))),
            Surface::Gles(presenter) => presenter
                .drawSceneCaptureKeyed(
                    clear,
                    &scene.mesh(),
                    scene.instances(),
                    Some(self.mesh_key),
                    &mut self.capture,
                )
                .map_err(|error| StudioError::new(format!("GPU GLES 场景提交失败：{error}"))),
        };
        result?;
        let draw_ms = draw_started.elapsed().as_secs_f64() * 1e3;
        steps.push(StepTime {
            name: draw_name,
            ms: draw_ms,
        });

        // ③ 读回字节（Vulkan 多为 BGRA8，GLES 为 RGBA8）→ 线性 f32 RGBA。
        //    覆盖像素按「读回像素 ≠ 清屏色」统计，片元数取覆盖像素（GPU 无逐片元计数，不再填 0 或整幅像素）。
        let landing_started = Instant::now();
        let bg = [
            (clear[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (clear[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (clear[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        let (image, covered) = self.decode_capture(extent, bg)?;
        let landing_ms = landing_started.elapsed().as_secs_f64() * 1e3;
        steps.push(StepTime {
            name: landing_name,
            ms: landing_ms,
        });

        self.last_key = Some(view.key);
        Ok((Some(image), steps, self.triangles, covered, draw_ms + landing_ms))
    }

    /// 把读回的 8 位 sRGB 字节转成引擎统一的线性 f32 RGBA；Vulkan 的 B8G8R8A8 交换 R/B。
    fn decode_capture(
        &self,
        extent: Extent2D,
        bg: [u8; 3],
    ) -> Result<(ImageBuffer, u64), StudioError> {
        let width = extent.width.max(1);
        let height = extent.height.max(1);
        let pixels = width as usize * height as usize;
        if self.capture.len() != pixels * 4 {
            return Err(StudioError::new(format!(
                "GPU 读回长度不符（{} ≠ {}）",
                self.capture.len(),
                pixels * 4
            )));
        }
        let swap_rb = matches!(
            self.surface.as_ref(),
            Some(Surface::Vulkan(presenter)) if presenter.formatName().contains("B8G8R8A8")
        );
        let lut = srgb_byte_lut();
        let mut texels = vec![0.0_f32; pixels * 4];
        let workers = if pixels >= 65_536 {
            std::thread::available_parallelism()
                .map_or(1, std::num::NonZeroUsize::get)
                .clamp(1, 16)
                .min(pixels)
        } else {
            1
        };
        let covered = if workers > 1 {
            let chunk_elems = pixels.div_ceil(workers) * 4;
            std::thread::scope(|scope| {
                let handles: Vec<_> = texels
                    .chunks_mut(chunk_elems)
                    .enumerate()
                    .map(|(index, out_chunk)| {
                        let start = index * chunk_elems;
                        let end = start + out_chunk.len();
                        let src_chunk = &self.capture[start..end];
                        scope.spawn(move || decode_pixels(src_chunk, out_chunk, lut, swap_rb, bg))
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|handle| handle.join().unwrap_or(0))
                    .sum()
            })
        } else {
            decode_pixels(&self.capture, &mut texels, lut, swap_rb, bg)
        };
        // 零拷贝：`from_texels` 会再 `to_vec()` 复制 30 MB，这里直接移交解码好的缓冲。
        let image = ImageBuffer::from_vec(extent, 4, texels)
            .map_err(|error| StudioError::new(format!("GPU 读回转图像失败：{error}")))?;
        Ok((image, covered))
    }
}

/// 把 8 位 sRGB 读回像素解码成线性 f32 RGBA：`swap_rb` 用于 Vulkan B8G8R8A8；
/// 返回与清屏色 `bg` 不同的像素数（= 实际覆盖像素）。
fn decode_pixels(
    src: &[u8],
    dst: &mut [f32],
    lut: &[f32; 256],
    swap_rb: bool,
    bg: [u8; 3],
) -> u64 {
    let mut covered = 0_u64;
    if swap_rb {
        for (out, pixel) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let (r, g, b) = (pixel[2], pixel[1], pixel[0]);
            if r != bg[0] || g != bg[1] || b != bg[2] {
                covered += 1;
            }
            out[0] = lut[usize::from(r)];
            out[1] = lut[usize::from(g)];
            out[2] = lut[usize::from(b)];
            out[3] = 1.0;
        }
    } else {
        for (out, pixel) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
            if r != bg[0] || g != bg[1] || b != bg[2] {
                covered += 1;
            }
            out[0] = lut[usize::from(r)];
            out[1] = lut[usize::from(g)];
            out[2] = lut[usize::from(b)];
            out[3] = 1.0;
        }
    }
    covered
}

impl Drop for GpuExecutor {
    fn drop(&mut self) {
        match self.surface.take() {
            Some(Surface::Vulkan(presenter)) => presenter.destroy(),
            Some(Surface::Gles(mut presenter)) => presenter.destroy(),
            None => {}
        }
    }
}
