// 代码风格鸿蒙化
// USD 未涉及：把舞台 Model 折成渲染会话的场景包（几何 + 材质 + 灯 + 常量环境），不读写 USD。
//! 光追 CPU 01 折取场景（迁自 V2 `raytrace/render/raytrace_pass.rs` 的场景折取口径，V3 版）：
//! 把舞台 [`Model`] 的网格三角化成 `geom23_soft::path::Surface` 表、材质全通道（UsdPreviewSurface
//! 14 输入）直投 [`SurfaceMaterial`]、灯按强度排成主光 + 附加平行光 → [`TraceScene`]。
//!
//! # 渲染口径（与 `03_3d/00_stage/05_view.rs` 阶段说明同源，已挪到渲染器侧）
//!
//! - 几何：每个实体的网格按面扇形三角化成 `Surface`（世界 = 局部 + 平移）；
//! - 材质：`base_color / metallic / roughness / opacity / emissive / occlusion / clearcoat /
//!   clearcoat_roughness / opacity_threshold / normal / specular_color / use_specular_workflow /
//!   ior` 直投；着色器写法（`.sdr`）的材质在 `Model` 里已折好；13 个贴图槽按契约
//!   `PreviewSurfaceInputs::texture_slots()` 位次挂 `TextureBinding`（句柄 = 材质下标 × 16 + 槽 + 1），
//!   并把网格 UV（`Vertex` 插值，缺省按 `[0,0]`）逐三角带进 [`Surface::uvs`]；置换（`displacement`）
//!   在折取时按面角逐顶点烘进几何：局部点 = 原顶点 + 常量位移 + 置换贴图采样 `(r,g,b)·2−1`
//!   （沿局部轴向，单位与场景一致），再绕 Y 旋转 + 平移；烘完清掉材质上的置换常量与槽 12，
//!   避免着色端重复位移；有置换贴图但网格没 UV 或缺采样器显式报错；
//! - 动画：实体当前帧绕 +Y 轴角度（[`crate::stage::Entity::rotation_deg`]）在折取时作用到点与
//!   法线上（`(x, z) → (x cosθ + z sinθ, −x sinθ + z cosθ)`，右手定则绕 +Y）；
//! - 平滑法线：网格自带 `Vertex` 插值的 `primvars:normals` 就用它；没有就按几何现算面积加权
//!   顶点法线（球这类解析曲面由此光滑着色）；自带别的口径（如 `Uniform` 面法线）尊重作者 → 平面着色；
//! - 灯：穹顶灯折成常量环境项与背景色（[`DOME_AMBIENT_GAIN`] / [`DOME_BACKGROUND_GAIN`]，
//!   不参与主光排序）；平行光里最亮的当主光（`Lighting::direction/color`），其余进
//!   `Lighting::extra_lights`；球 / 矩形 / 圆盘 / 柱面灯原样进 `TraceScene::area_lights`
//!   （SDK NEE 按 V2 `light.rs` 口径做真物理采样，不再折等效平行光）；强度按
//!   [`LIGHT_GAIN`] 折到路径追踪的能量刻度（光源辐照度取 π）。

use geom23_contracts::base::{Color4, Point3D, Vector3};
use geom23_contracts::material::{
    SourceColorSpace, TextureBinding, TextureChannel, TextureSampler,
};
use geom23_soft::lights::{AreaLight, AreaLightKind, LightCone};
use geom23_soft::path::{DirectionalLight, Lighting, Surface, SurfaceMaterial, TraceScene};

use crate::error::StudioError;
use crate::renderer::texture::{
    handle_of_slot, SLOT_BASE_COLOR, SLOT_CLEARCOAT, SLOT_CLEARCOAT_ROUGHNESS, SLOT_DISPLACEMENT,
    SLOT_EMISSIVE, SLOT_IOR, SLOT_METALLIC, SLOT_NORMAL, SLOT_OCCLUSION, SLOT_OPACITY,
    SLOT_OPACITY_THRESHOLD, SLOT_ROUGHNESS, SLOT_SPECULAR_COLOR,
};
use crate::stage::model::{
    CachedEntityGeometry, GeometryCache, LightItem, MaterialTextures, Model,
};
use crate::stage::types::{Color, Vec3, Vec3Ops};

/// 阶段光强刻度 → 路径追踪能量刻度（路径追踪把光源辐照度取 π，颜色 1 即把白墙照到 1；
/// V2 的 3.2 光强 × 0.3 ≈ 0.96 到接近全亮）。
pub const LIGHT_GAIN: f32 = 0.3;
/// 常量环境项（补金属球背光面的可见度）。
pub const AMBIENT: f32 = 0.03;
/// 深炭底（线性 sRGB ≈ #2A2A2D）。
pub const BACKGROUND: Color = Color::new(0.020, 0.020, 0.024);
/// 穹顶灯折成常量环境项的系数：`ambient += 穹顶色 × 强度 × LIGHT_GAIN × 该系数`。
pub const DOME_AMBIENT_GAIN: f32 = 0.25;
/// 穹顶灯折成背景色的系数：`background += 穹顶色 × 强度 × LIGHT_GAIN × 该系数`。
pub const DOME_BACKGROUND_GAIN: f32 = 0.4;

/// 顶点法线 `[f64; 3]` → `Surface` 的 `[f32; 3]`（归一化由 SDK 着色时做）。
fn narrow_normal(normal: &[f64; 3]) -> [f32; 3] {
    [normal[0] as f32, normal[1] as f32, normal[2] as f32]
}

/// 按预计算的 `cos/sin` 绕 +Y 旋转局部点，再加上实例平移。
fn rotate_y_point(point: [f64; 3], cos: f64, sin: f64, translation: Vec3) -> Point3D {
    let rotated = geom23_math::quat3::rotate_y_cos_sin(
        Vector3 {
            x: point[0],
            y: point[1],
            z: point[2],
        },
        cos,
        sin,
    );
    Vec3::new(rotated.x, rotated.y, rotated.z)
        .add(translation)
        .to_point()
}

/// 按预计算的 `cos/sin` 旋转面角法线；法线不随平移改变（公式归 SDK `quat3::rotate_y_cos_sin`）。
fn rotate_y_normal(normal: [f64; 3], cos: f64, sin: f64) -> [f64; 3] {
    let rotated = geom23_math::quat3::rotate_y_cos_sin(
        Vector3 {
            x: normal[0],
            y: normal[1],
            z: normal[2],
        },
        cos,
        sin,
    );
    [rotated.x, rotated.y, rotated.z]
}

/// 切线的 `xyz` 与法线同变换，`w` 是手性符号，保持不变。
fn rotate_y_tangent(tangent: [f32; 4], cos: f32, sin: f32) -> [f32; 4] {
    let rotated = geom23_math::quat3::rotate_y_cos_sin(
        Vector3 {
            x: f64::from(tangent[0]),
            y: f64::from(tangent[1]),
            z: f64::from(tangent[2]),
        },
        f64::from(cos),
        f64::from(sin),
    );
    [
        rotated.x as f32,
        rotated.y as f32,
        rotated.z as f32,
        tangent[3],
    ]
}

/// 取网格 `primvars:displayColor` 的逐顶点颜色（线性 RGB，如 `geom23_viz` 映射出的标量色）。
///
/// 只认 `Vertex` 插值 + `color4f`（数量必须等于顶点数）；其它写法显式报错，不静默忽略也不伪造颜色。
fn mesh_display_colors(
    mesh: &geom23_contracts::mesh::Mesh,
    entity_name: &str,
) -> Result<Option<Vec<[f32; 3]>>, StudioError> {
    use geom23_contracts::mesh::{Interpolation, PrimvarValues};
    let Some(primvar) = mesh
        .primvars
        .iter()
        .find(|primvar| primvar.name == "primvars:displayColor")
    else {
        return Ok(None);
    };
    if primvar.interpolation != Interpolation::Vertex {
        return Err(StudioError::new(format!(
            "三维舞台：网格「{entity_name}」的 primvars:displayColor 只支持 Vertex 插值（收到 {}）",
            primvar.interpolation.usd_token()
        )));
    }
    let PrimvarValues::Color(colors) = &primvar.values else {
        return Err(StudioError::new(format!(
            "三维舞台：网格「{entity_name}」的 primvars:displayColor 值域必须是 color4f"
        )));
    };
    if colors.len() != mesh.points.len() {
        return Err(StudioError::new(format!(
            "三维舞台：网格「{entity_name}」的 primvars:displayColor 数量（{}）与顶点数（{}）不符",
            colors.len(),
            mesh.points.len()
        )));
    }
    Ok(Some(
        colors
            .iter()
            .map(|color| [color.r, color.g, color.b])
            .collect(),
    ))
}

/// 判断模型的静态网格、材质和实例顺序是否仍与几何缓存一致。
fn geometry_cache_fresh(model: &Model, material_indices: &[usize], cache: &GeometryCache) -> bool {
    cache.entities.len() == model.entities().len()
        && model
            .entities()
            .iter()
            .zip(cache.entities.iter())
            .zip(material_indices.iter())
            .all(|((entity, cached), &material_index)| {
                cached.name == entity.name()
                    && cached.material_index == material_index
                    && cached.values == entity.values
                    && cached.textures == entity.textures
                    && cached.mesh == entity.mesh
            })
}

/// 缓存命中时只做当前帧的刚体变换与 `Surface` 组装；不再三角化、展开 UV、采样置换或算切线。
fn build_cached_surfaces(
    model: &Model,
    cached_entities: &[CachedEntityGeometry],
    displacement_sampler: Option<&dyn TextureSampler>,
) -> Result<Vec<Surface>, StudioError> {
    let mut surfaces = Vec::new();
    for (entity, cached) in model.entities().iter().zip(cached_entities.iter()) {
        if cached.has_displacement_map && displacement_sampler.is_none() {
            return Err(StudioError::new(format!(
                "三维舞台：实体「{}」有置换贴图，但场景折取未注入纹理采样器",
                entity.name()
            )));
        }
        let angle = entity.rotation_deg();
        let radians = angle.to_radians();
        let cos = radians.cos();
        let sin = radians.sin();
        let translation = entity.translation();
        surfaces.reserve(cached.local_positions.len());
        for triangle_index in 0..cached.local_positions.len() {
            let local = cached.local_positions[triangle_index];
            let pa = rotate_y_point(local[0], cos, sin, translation);
            let pb = rotate_y_point(local[1], cos, sin, translation);
            let pc = rotate_y_point(local[2], cos, sin, translation);
            let mut surface = Surface::new(pa, pb, pc, cached.material);
            if let Some(normals) = cached.normals[triangle_index] {
                let normals = [
                    narrow_normal(&rotate_y_normal(normals[0], cos, sin)),
                    narrow_normal(&rotate_y_normal(normals[1], cos, sin)),
                    narrow_normal(&rotate_y_normal(normals[2], cos, sin)),
                ];
                surface = surface.with_normals(normals);
            }
            if let Some(uvs) = cached.uvs[triangle_index] {
                surface = surface.with_uvs(uvs);
            }
            if let Some(tangents) = cached.tangents[triangle_index] {
                let tangents = [
                    rotate_y_tangent(tangents[0], cos as f32, sin as f32),
                    rotate_y_tangent(tangents[1], cos as f32, sin as f32),
                    rotate_y_tangent(tangents[2], cos as f32, sin as f32),
                ];
                surface = surface.with_tangents(tangents);
            }
            if let Some(colors) = cached.colors[triangle_index] {
                surface = surface.with_vertex_colors(colors);
            }
            surfaces.push(surface);
        }
    }
    Ok(surfaces)
}

/// 刚体帧增量更新的派生数据策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RigidAcceleration {
    /// 光栅方向光主阴影由渲染器内的光空间 2D 候选网格处理：只并行写世界顶点与面角
    /// 法线，不重算包围盒、紧凑阴影边与世界 BVH。若出现有限距离物理灯阴影或网格
    /// 回退，`TraceScene` 会因 BVH 标记为脏而自动改走线性精确求交，保证不丢遮挡。
    VerticesOnly,
    /// 光追后端或存在有限距离物理灯（点/面/聚光等）：同步包围盒、f32 阴影边并
    /// 自底向上 refit 世界 BVH。
    Full,
}

/// 单个实体在当前刚体帧的变换参数与共享局部几何。
struct RigidEntityPlan<'a> {
    start: usize,
    cos: f64,
    sin: f64,
    translation: Vec3,
    cached: &'a CachedEntityGeometry,
}

/// 按全局三角形下标写入一个刚体变换后的世界顶点与面角法线；UV/切线/材质保持不变。
#[inline]
fn write_rigid_vertex(global_index: usize, surface: &mut Surface, plans: &[RigidEntityPlan<'_>]) {
    // 实体按三角形连续排布；二分定位，实体数量很少（通常 1～数个）。
    let entity_index = plans
        .partition_point(|plan| plan.start <= global_index)
        .saturating_sub(1);
    let plan = &plans[entity_index];
    let triangle_index = global_index - plan.start;
    let local = plan.cached.local_positions[triangle_index];

    surface.a = rotate_y_point(local[0], plan.cos, plan.sin, plan.translation);
    surface.b = rotate_y_point(local[1], plan.cos, plan.sin, plan.translation);
    surface.c = rotate_y_point(local[2], plan.cos, plan.sin, plan.translation);
    surface.normals = plan.cached.normals[triangle_index].map(|normals| {
        [
            narrow_normal(&rotate_y_normal(normals[0], plan.cos, plan.sin)),
            narrow_normal(&rotate_y_normal(normals[1], plan.cos, plan.sin)),
            narrow_normal(&rotate_y_normal(normals[2], plan.cos, plan.sin)),
        ]
    });
}

/// 动画逐帧的刚体增量更新：缓存拓扑、材质与静态属性都未变时，只把世界顶点和面角法线
/// 旋转/平移到当前帧，并让场景刷新包围盒、紧凑阴影边与 BVH 重拟合。
///
/// 与 [`compile_scene_with_bvh_and_sampler`] 相比，本路径**不**复制材质、UV、切线，也不重新
/// 三角化/排序建树（LBVH/SAH 都跳过）；这些数据在 [`CachedEntityGeometry`] 里跨帧共享。
///
/// 返回 `Ok(true)` 表示原地更新并通过 BVH 重拟合，调用方无需重建；返回 `Ok(false)` 表示
/// 缓存失效（网格/材质/实体顺序/三角数量变化等）或 BVH 拓扑不一致，调用方必须走完整编译并
/// 整体替换场景。出错（如材质索引解析失败）仍返回 `Err`，由调用方按原错误口径处理。
pub fn update_rigid_scene(
    scene: &mut TraceScene,
    model: &Model,
    acceleration: RigidAcceleration,
) -> Result<bool, StudioError> {
    let materials = model.materials();
    let material_indices = model
        .entities()
        .iter()
        .map(|entity| {
            materials
                .iter()
                .position(|known| known.name == entity.material())
                .ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：实体「{}」的材质「{}」不在材质表里",
                        entity.name(),
                        entity.material()
                    ))
                })
        })
        .collect::<Result<Vec<usize>, StudioError>>()?;

    let geometry_cache = model
        .geometry_cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !geometry_cache_fresh(model, &material_indices, &geometry_cache) {
        return Ok(false);
    }

    let triangle_count: usize = geometry_cache
        .entities
        .iter()
        .map(|cached| cached.local_positions.len())
        .sum();
    if scene.surfaces().len() != triangle_count {
        return Ok(false);
    }

    // 每实体的刚体参数与连续三角形区间；两种更新模式共用。
    let mut plans: Vec<RigidEntityPlan<'_>> = Vec::with_capacity(geometry_cache.entities.len());
    let mut triangle_offset = 0;
    for (entity, cached) in model.entities().iter().zip(geometry_cache.entities.iter()) {
        let angle = entity.rotation_deg();
        let radians = angle.to_radians();
        plans.push(RigidEntityPlan {
            start: triangle_offset,
            cos: radians.cos(),
            sin: radians.sin(),
            translation: entity.translation(),
            cached,
        });
        triangle_offset += cached.local_positions.len();
    }

    if acceleration == RigidAcceleration::VerticesOnly {
        // 方向光阴影由渲染器内的光空间网格按当前 `surfaces()` 自建候选；这里不写
        // bounds/shadow，也不 refit 世界 BVH。三角形互不重叠，按连续区间并行变换。
        let thread_count = if triangle_count >= 8_192 {
            std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(4)
                .clamp(2, 16)
        } else {
            1
        };
        let surfaces = scene.surfaces_mut();
        if thread_count == 1 {
            for (index, surface) in surfaces.iter_mut().enumerate() {
                write_rigid_vertex(index, surface, &plans);
            }
        } else {
            let chunk_size = (triangle_count + thread_count - 1) / thread_count;
            std::thread::scope(|scope| {
                let mut global_start = 0;
                for chunk in surfaces.chunks_mut(chunk_size) {
                    let start = global_start;
                    global_start += chunk.len();
                    let plans = &plans;
                    scope.spawn(move || {
                        for (local_index, surface) in chunk.iter_mut().enumerate() {
                            write_rigid_vertex(start + local_index, surface, plans);
                        }
                    });
                }
            });
        }
        // 派生 BVH/阴影边仍为上一帧（或空）数据；标记脏后，任何 BVH 查询走线性兜底。
        scene.mark_geometry_dirty();
        drop(geometry_cache);
        return Ok(true);
    }

    let mut full_offset = 0;
    for (entity, cached) in model.entities().iter().zip(geometry_cache.entities.iter()) {
        let angle = entity.rotation_deg();
        let radians = angle.to_radians();
        let cos = radians.cos();
        let sin = radians.sin();
        let translation = entity.translation();
        for triangle_index in 0..cached.local_positions.len() {
            let local = cached.local_positions[triangle_index];
            // 一次写入同时刷新世界顶点、面角法线、包围盒与阴影紧凑边，避免二次遍历。
            scene.update_rigid_triangle(
                full_offset + triangle_index,
                rotate_y_point(local[0], cos, sin, translation),
                rotate_y_point(local[1], cos, sin, translation),
                rotate_y_point(local[2], cos, sin, translation),
                match cached.normals[triangle_index] {
                    Some(normals) => Some([
                        narrow_normal(&rotate_y_normal(normals[0], cos, sin)),
                        narrow_normal(&rotate_y_normal(normals[1], cos, sin)),
                        narrow_normal(&rotate_y_normal(normals[2], cos, sin)),
                    ]),
                    None => None,
                },
            );
        }
        full_offset += cached.local_positions.len();
    }
    drop(geometry_cache);

    // 包围盒/阴影边已随顶点同步；这里只做拓扑不变的 BVH 自底向上重拟合。
    Ok(scene.refit_bvh())
}

/// 把模型编成路径追踪场景（BVH 取缺省 [`geom23_math::bvh::Opts::default`]）。
pub fn compile_scene(model: &Model) -> Result<TraceScene, StudioError> {
    compile_scene_with_bvh(model, geom23_math::bvh::Opts::default())
}

/// 同 [`compile_scene`]，但由调用方指定 BVH 构建选项（引擎参数表 `BVH_*` 常量经此接通）。
///
/// 场景里有置换贴图时内部临时建一份 [`crate::renderer::texture::TextureBank`] 采样；
/// 渲染器已持有 `TextureBank` 时请走 [`compile_scene_with_bvh_and_sampler`] 复用，不重复解码。
pub fn compile_scene_with_bvh(
    model: &Model,
    bvh_opts: geom23_math::bvh::Opts,
) -> Result<TraceScene, StudioError> {
    if model
        .entities()
        .iter()
        .any(|e| e.textures.displacement.is_some())
    {
        let textures = crate::renderer::texture::TextureBank::from_model(model)?;
        compile_scene_with_bvh_and_sampler(model, bvh_opts, Some(&textures))
    } else {
        compile_scene_with_bvh_and_sampler(model, bvh_opts, None)
    }
}

/// 同 [`compile_scene_with_bvh`]，并显式传入置换贴图采样器（`None` = 场景里不允许有置换贴图）。
pub fn compile_scene_with_bvh_and_sampler(
    model: &Model,
    bvh_opts: geom23_math::bvh::Opts,
    displacement_sampler: Option<&dyn TextureSampler>,
) -> Result<TraceScene, StudioError> {
    let materials = model.materials();
    let material_indices = model
        .entities()
        .iter()
        .map(|entity| {
            materials
                .iter()
                .position(|known| known.name == entity.material())
                .ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：实体「{}」的材质「{}」不在材质表里",
                        entity.name(),
                        entity.material()
                    ))
                })
        })
        .collect::<Result<Vec<usize>, StudioError>>()?;

    let mut geometry_cache = model
        .geometry_cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let cache_hit = geometry_cache_fresh(model, &material_indices, &geometry_cache);
    let mut surfaces: Vec<Surface> = Vec::new();
    let mut rebuilt_geometry: Option<Vec<CachedEntityGeometry>> = if cache_hit {
        surfaces = build_cached_surfaces(model, &geometry_cache.entities, displacement_sampler)?;
        None
    } else {
        Some(Vec::with_capacity(model.entities().len()))
    };

    if !cache_hit {
        for (entity_index, entity) in model.entities().iter().enumerate() {
            let values = entity.values;
            let mut material = SurfaceMaterial {
                base_color: values.base_color.to_color4(),
                metallic: values.metallic,
                roughness: values.roughness,
                opacity: values.opacity,
                emissive: values.emissive.to_color4(),
                occlusion: values.occlusion,
                clearcoat: values.clearcoat,
                clearcoat_roughness: values.clearcoat_roughness,
                opacity_threshold: values.opacity_threshold,
                specular_color: values.specular_color.to_color4(),
                use_specular_workflow: values.use_specular_workflow,
                ior: values.ior,
                normal: (values.normal != [0.0, 0.0, 1.0]).then(|| Vector3 {
                    x: f64::from(values.normal[0]),
                    y: f64::from(values.normal[1]),
                    z: f64::from(values.normal[2]),
                }),
                ..SurfaceMaterial::default()
            };
            let has_textures = !entity.textures.is_empty();
            let material_index = material_indices[entity_index];
            if has_textures {
                material.textures = texture_bindings(&entity.textures, material_index);
            }
            let displacement_constant = values.displacement;
            let displacement_binding = material.textures[SLOT_DISPLACEMENT];
            if displacement_binding.is_some() && entity.mesh.uvs.is_none() {
                return Err(StudioError::new(format!(
                    "三维舞台：实体「{}」有置换贴图，但网格没有 UV（不伪造 UV）",
                    entity.name()
                )));
            }
            // 置换在下面按面角顶点烘进几何；着色端不再重复位移 / 采样。
            material.displacement = [0.0; 3];
            material.textures[SLOT_DISPLACEMENT] = None;
            let points = &entity.mesh.points;
            let translation = entity.translation;
            let rotation = entity.rotation_deg();
            let rotation_radians = rotation.to_radians();
            let rotation_cos = rotation_radians.cos();
            let rotation_sin = rotation_radians.sin();
            // 光滑着色法线：网格自带 `Vertex` 插值的 `primvars:normals` 就用它；没有就按几何现算
            // 面积加权顶点法线（球这类解析曲面由此光滑着色，不再一圈圈平面棱）；自带别的口径
            // （如 `Uniform` 面法线）尊重作者 → 平面着色。取舍口径归 SDK `normal::shading_normals`。
            let smooth_normals: Option<Vec<[f64; 3]>> = geom23_mesh::normal::shading_normals(
                &entity.mesh,
                geom23_mesh::normal::NormalWeight::Area,
            );
            let vertex_normal = |index: u32| -> Option<[f64; 3]> {
                smooth_normals
                    .as_ref()
                    .and_then(|values| values.get(index as usize))
                    .copied()
            };
            // UV：按网格契约的任意插值口径取面角 UV（球是 FaceVarying、立方体是 Vertex，
            // 统一走 SDK `uv::uv_at`，缺 UV 就不带，绝不伪造）。USD `primvars:st` 是 v 向上
            // （v=0 在底边）；`TextureSampler` 契约的 uv 是 v 向下（左上原点），这里统一翻 v。
            let flip_v = |uv: [f64; 2]| -> [f32; 2] { [uv[0] as f32, (1.0 - uv[1]) as f32] };
            let local_point =
                |index: u32, displacement: [f32; 3]| -> Result<[f64; 3], StudioError> {
                    let point = points.get(index as usize).ok_or_else(|| {
                        StudioError::new(format!(
                            "三维舞台：网格「{}」的面顶点下标 {index} 越界（共 {} 个顶点）",
                            entity.name(),
                            points.len()
                        ))
                    })?;
                    Ok([
                        point[0] + f64::from(displacement[0]),
                        point[1] + f64::from(displacement[1]),
                        point[2] + f64::from(displacement[2]),
                    ])
                };
            // 面内逆时针（V3 网格契约）：扇形三角化归 SDK `geom23_mesh::triangulate::fan_triangles`
            // （绕序不变，越界/长度不符由 SDK 报错后折成舞台错误）。
            let triangles =
                geom23_mesh::triangulate::fan_triangles(&entity.mesh).map_err(|error| {
                    StudioError::new(format!(
                        "三维舞台：网格「{}」的面数据非法：{error}",
                        entity.name()
                    ))
                })?;
            // 每个扇形三角形的三个面角 UV（与 `fan_triangles` 的 `[v0, vi, i+1]` 顺序一一对应）；
            // 没 UV 的网格整列 None。
            let mut triangle_uvs: Vec<Option<[[f32; 2]; 3]>> = Vec::with_capacity(triangles.len());
            if entity.mesh.uvs.is_some() {
                for (face, &count) in entity.mesh.face_vertex_counts.iter().enumerate() {
                    let count = count as usize;
                    if count < 3 {
                        continue;
                    }
                    for corner in 1..count - 1 {
                        let uv_err = |error: geom23_mesh::error::MeshError| {
                            StudioError::new(format!(
                                "三维舞台：网格「{}」取 UV 失败：{error}",
                                entity.name()
                            ))
                        };
                        let u0 =
                            geom23_mesh::uv::uv_at(&entity.mesh, face as u32, 0).map_err(uv_err)?;
                        let u1 = geom23_mesh::uv::uv_at(&entity.mesh, face as u32, corner)
                            .map_err(uv_err)?;
                        let u2 = geom23_mesh::uv::uv_at(&entity.mesh, face as u32, corner + 1)
                            .map_err(uv_err)?;
                        triangle_uvs.push(Some([flip_v(u0), flip_v(u1), flip_v(u2)]));
                    }
                }
            } else {
                triangle_uvs.resize(triangles.len(), None);
            }
            if triangle_uvs.len() != triangles.len() {
                return Err(StudioError::new(format!(
                    "三维舞台：网格「{}」三角化与面角 UV 数量不符（{} ≠ {}）",
                    entity.name(),
                    triangle_uvs.len(),
                    triangles.len()
                )));
            }
            // 逐面角顶点置换：常量向量 + 置换贴图采样 `(r,g,b)·2−1`（局部空间、沿局部轴向），
            // 位移后再绕 Y 旋转 + 平移。
            let corner_offset = |uv: Option<[f32; 2]>| -> Result<[f32; 3], StudioError> {
                let mut offset = displacement_constant;
                if let Some(binding) = displacement_binding {
                    let Some(sampler) = displacement_sampler else {
                        return Err(StudioError::new(format!(
                            "三维舞台：实体「{}」有置换贴图，但场景折取未注入纹理采样器",
                            entity.name()
                        )));
                    };
                    let Some(uv) = uv else {
                        return Err(StudioError::new(format!(
                            "三维舞台：实体「{}」的置换贴图取不到面角 UV",
                            entity.name()
                        )));
                    };
                    let color = sampler.sample_binding(&binding, uv).ok_or_else(|| {
                        StudioError::new(format!(
                            "三维舞台：实体「{}」置换贴图采样失败（句柄未登记或已驱逐）",
                            entity.name()
                        ))
                    })?;
                    offset[0] += color.r * 2.0 - 1.0;
                    offset[1] += color.g * 2.0 - 1.0;
                    offset[2] += color.b * 2.0 - 1.0;
                }
                Ok(offset)
            };
            let mut triangle_positions: Vec<[Point3D; 3]> = Vec::with_capacity(triangles.len());
            let mut triangle_local_positions: Vec<[[f64; 3]; 3]> =
                Vec::with_capacity(triangles.len());
            let mut triangle_corner_normals: Vec<Option<[[f64; 3]; 3]>> =
                Vec::with_capacity(triangles.len());
            let mut triangle_corner_tangents: Vec<Option<[[f32; 4]; 3]>> =
                Vec::with_capacity(triangles.len());
            let mut triangle_corner_colors: Vec<Option<[[f32; 3]; 3]>> =
                Vec::with_capacity(triangles.len());
            let vertex_colors = mesh_display_colors(&entity.mesh, entity.name())?;
            for (tri_index, &[a, b, c]) in triangles.iter().enumerate() {
                let mut positions = [Point3D {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                }; 3];
                let mut local_positions = [[0.0; 3]; 3];
                for (slot, vertex) in [a, b, c].into_iter().enumerate() {
                    let uv = triangle_uvs[tri_index].map(|uvs| uvs[slot]);
                    let displacement = corner_offset(uv)?;
                    let local = local_point(vertex, displacement)?;
                    local_positions[slot] = local;
                    positions[slot] =
                        rotate_y_point(local, rotation_cos, rotation_sin, translation);
                }
                triangle_local_positions.push(local_positions);
                triangle_positions.push(positions);
            }
            for (tri_index, [a, b, c]) in triangles.into_iter().enumerate() {
                let [pa, pb, pc] = triangle_positions[tri_index];
                let local_points = triangle_local_positions[tri_index]
                    .map(|point| Vec3::new(point[0], point[1], point[2]).to_point());
                let corner_normals = match (vertex_normal(a), vertex_normal(b), vertex_normal(c)) {
                    (Some(na), Some(nb), Some(nc)) => Some([na, nb, nc]),
                    _ => None,
                };
                let uv_triplet = triangle_uvs[tri_index];
                let corner_tangents = match (uv_triplet, material.textures[SLOT_NORMAL].is_some()) {
                    (Some(uvs), true) => triangle_tangents(local_points, uvs),
                    _ => None,
                };
                triangle_corner_normals.push(corner_normals);
                triangle_corner_tangents.push(corner_tangents);
                let corner_colors = vertex_colors
                    .as_ref()
                    .map(|colors| [colors[a as usize], colors[b as usize], colors[c as usize]]);
                triangle_corner_colors.push(corner_colors);

                let mut surface = Surface::new(pa, pb, pc, material);
                if let Some(normals) = corner_normals {
                    let normals = [
                        narrow_normal(&normals[0]),
                        narrow_normal(&normals[1]),
                        narrow_normal(&normals[2]),
                    ];
                    surface = surface.with_normals(normals);
                }
                if let Some(uvs) = uv_triplet {
                    surface = surface.with_uvs(uvs);
                }
                if let Some(tangents) = corner_tangents {
                    surface = surface.with_tangents(tangents);
                }
                if let Some(colors) = corner_colors {
                    surface = surface.with_vertex_colors(colors);
                }
                surfaces.push(surface);
            }
            if let Some(cached_entities) = rebuilt_geometry.as_mut() {
                cached_entities.push(CachedEntityGeometry {
                    name: entity.name.clone(),
                    mesh: entity.mesh.clone(),
                    material_index,
                    values,
                    textures: entity.textures.clone(),
                    material,
                    local_positions: triangle_local_positions,
                    normals: triangle_corner_normals,
                    uvs: triangle_uvs,
                    tangents: triangle_corner_tangents,
                    colors: triangle_corner_colors,
                    has_displacement_map: entity.textures.displacement.is_some(),
                });
            }
        }
        if let Some(cached_entities) = rebuilt_geometry.take() {
            geometry_cache.entities = cached_entities;
        }
    }

    let mut domes: Vec<&LightItem> = Vec::new();
    let mut distant: Vec<&LightItem> = Vec::new();
    let mut area_items: Vec<&LightItem> = Vec::new();
    for light in model.lights() {
        match light.kind() {
            crate::stage::LightKind::Dome => domes.push(light),
            crate::stage::LightKind::Distant => distant.push(light),
            _ => area_items.push(light),
        }
    }
    if distant.is_empty() && area_items.is_empty() {
        return Err(StudioError::new(
            "三维舞台：至少需要一盏非穹顶灯（穹顶灯只折环境项）",
        ));
    }
    let scaled = |color: Color, intensity: f32| -> Color4 {
        color.scaled(intensity * LIGHT_GAIN).to_color4()
    };
    // 平行光：最亮者当主光（Lighting::direction/color），其余进 extra_lights。
    let mut entries: Vec<(Vector3, Color4, f32)> = Vec::with_capacity(distant.len());
    for light in &distant {
        let direction = light.to_light().ok_or_else(|| {
            StudioError::new(format!(
                "三维舞台：灯「{}」的位置与照向点重合，方向无定义",
                light.name()
            ))
        })?;
        let color = scaled(light.color(), light.effective_intensity());
        let luminance = geom23_math::color::linear_luminance([
            f64::from(color.r),
            f64::from(color.g),
            f64::from(color.b),
        ]) as f32;
        entries.push((direction.to_vector(), color, luminance));
    }
    entries.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let (primary_direction, primary_color, extra_lights): (Vector3, Color4, Vec<DirectionalLight>) =
        if entries.is_empty() {
            (
                Vector3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                Vec::new(),
            )
        } else {
            let primary = entries[0];
            let extra = entries[1..]
                .iter()
                .map(|&(direction, color, _)| DirectionalLight { direction, color })
                .collect();
            (primary.0, primary.1, extra)
        };
    // 物理灯（V2 `light.rs` 六种灯里除 Distant / Dome 外的四种）：原样进 SDK 面积光表，
    // 由 NEE 按形状采样（球光 delta 点光 + Shaping 锥；矩形 / 圆盘 / 柱面面积采样）。
    let mut area_lights: Vec<AreaLight> = Vec::with_capacity(area_items.len());
    for light in &area_items {
        let center = Point3D {
            x: light.position().x,
            y: light.position().y,
            z: light.position().z,
        };
        let travel = light.travel().ok_or_else(|| {
            StudioError::new(format!(
                "三维舞台：灯「{}」的位置与照向点重合，方向无定义",
                light.name()
            ))
        })?;
        let travel = Vector3 {
            x: travel.x,
            y: travel.y,
            z: travel.z,
        };
        let kind = match light.kind() {
            crate::stage::LightKind::Sphere => AreaLightKind::Sphere {
                center,
                radius: light.radius(),
                travel,
            },
            crate::stage::LightKind::Rect => AreaLightKind::Rect {
                center,
                travel,
                width: light.width(),
                height: light.height(),
            },
            crate::stage::LightKind::Disk => AreaLightKind::Disk {
                center,
                travel,
                radius: light.radius(),
            },
            crate::stage::LightKind::Cylinder => AreaLightKind::Cylinder {
                center,
                travel,
                radius: light.radius(),
                height: light.height(),
            },
            crate::stage::LightKind::Distant | crate::stage::LightKind::Dome => continue,
        };
        area_lights.push(AreaLight {
            kind,
            color: scaled(light.color(), light.effective_intensity()),
            diffuse: f64::from(light.diffuse()),
            specular: f64::from(light.specular()),
            shaping: light
                .shaping()
                .map(|shaping| LightCone::new(f64::from(shaping.cone_angle_deg))),
        });
    }
    let mut ambient = AMBIENT;
    let mut background = BACKGROUND.to_color4();
    for dome in domes {
        let color = dome.color().scaled(dome.effective_intensity() * LIGHT_GAIN);
        let luminance = geom23_math::color::linear_luminance([
            f64::from(color.r),
            f64::from(color.g),
            f64::from(color.b),
        ]) as f32;
        ambient += luminance * DOME_AMBIENT_GAIN;
        background.r += color.r * DOME_BACKGROUND_GAIN;
        background.g += color.g * DOME_BACKGROUND_GAIN;
        background.b += color.b * DOME_BACKGROUND_GAIN;
    }
    let lighting = Lighting {
        direction: primary_direction,
        color: primary_color,
        extra_lights,
        ambient,
        background,
    };
    Ok(TraceScene::new_with_bvh(surfaces, lighting, bvh_opts).with_area_lights(area_lights))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview};
    use crate::stage::Stage;

    fn cube_model() -> Model {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        cube.material.bind("M");
        let key = stage.light("Key", Light::distant(1.0));
        key.edit.translate(0.0, 4.0, 0.0);
        key.edit.look_at(Vec3::ZERO);
        let cam = stage.camera("Cam", Camera::perspective(60.0, 0.1, 100.0));
        cam.edit.translate(0.0, 0.0, 8.0);
        cam.edit.look_at(Vec3::ZERO);
        stage.build().expect("cube 舞台可建")
    }

    #[test]
    fn constant_displacement_bakes_into_geometry_and_clears_material_channel() {
        let baseline = compile_scene(&cube_model()).expect("基线折取");
        let mut model = cube_model();
        model.entities[0].values.displacement = [0.5, 0.0, 0.0];
        let displaced = compile_scene(&model).expect("常量置换可折取");
        assert_eq!(displaced.surfaces().len(), baseline.surfaces().len());
        let a0 = baseline.surfaces()[0].a;
        let a1 = displaced.surfaces()[0].a;
        assert!(
            (a1.x - a0.x - 0.5).abs() < 1e-9
                && (a1.y - a0.y).abs() < 1e-9
                && (a1.z - a0.z).abs() < 1e-9,
            "顶点沿 +X 平移 0.5 m：{a0:?} → {a1:?}"
        );
        assert_eq!(
            displaced.surfaces()[0].material.displacement,
            [0.0; 3],
            "置换已烘进几何，着色端不再重复位移"
        );
        assert!(displaced.surfaces()[0].material.textures[SLOT_DISPLACEMENT].is_none());
    }

    #[test]
    fn rigid_frame_update_matches_full_recompile() {
        let mut model = cube_model();
        // 首帧（0°）全量编译，同时填充模型级几何缓存。
        let mut scene = compile_scene(&model).expect("首帧编译");
        assert_eq!(scene.surfaces().len(), 12);

        // 动画旋转 + 平移后走增量路径；逐三角形顶点/法线应与重新全量折取完全一致。
        model.entities[0].rotation_deg = 45.0;
        model.entities[0].translation = crate::stage::types::Vec3::new(1.5, -0.25, 0.75);
        assert!(
            update_rigid_scene(&mut scene, &model, RigidAcceleration::Full,).expect("刚体增量更新"),
            "几何/材质未变时应走原地 refit"
        );
        let reference = compile_scene(&model).expect("旋转后全量编译");
        assert_eq!(
            scene.surfaces(),
            reference.surfaces(),
            "刚体原地更新的 Surface 必须与全量编译逐位一致"
        );
        assert_eq!(scene.surface_bounds(), reference.surface_bounds());

        // 再转一帧（缓存仍命中、拓扑不变），同样一致。
        model.entities[0].rotation_deg = 137.0;
        assert!(
            update_rigid_scene(&mut scene, &model, RigidAcceleration::Full)
                .expect("第二帧增量更新")
        );
        let reference2 = compile_scene(&model).expect("第二帧全量编译");
        assert_eq!(scene.surfaces(), reference2.surfaces());
    }

    #[test]
    fn vertices_only_rigid_update_keeps_surfaces_and_exact_shadow_fallback() {
        let mut model = cube_model();
        let mut scene = compile_scene(&model).expect("首帧编译");
        model.entities[0].rotation_deg = 45.0;
        model.entities[0].translation = Vec3::new(1.5, -0.25, 0.75);
        assert!(
            update_rigid_scene(&mut scene, &model, RigidAcceleration::VerticesOnly,)
                .expect("快速刚体更新"),
            "顶点更新不应要求 refit"
        );
        let reference = compile_scene(&model).expect("参考全量编译");
        assert_eq!(scene.surfaces(), reference.surfaces());

        // BVH/包围盒故意保持上一帧（脏），有限/无限阴影查询必须线性精确兜底。
        let hit = geom23_contracts::base::Ray3D {
            origin: Point3D {
                x: 1.5,
                y: 6.0,
                z: 0.75,
            },
            direction: Vector3 {
                x: 0.0,
                y: -1.0,
                z: 0.0,
            },
        };
        let miss = geom23_contracts::base::Ray3D {
            origin: Point3D {
                x: 10.0,
                y: 6.0,
                z: 10.0,
            },
            direction: Vector3 {
                x: 0.0,
                y: -1.0,
                z: 0.0,
            },
        };
        assert_eq!(scene.occluded(&hit, 1e-4), reference.occluded(&hit, 1e-4));
        assert!(scene.occluded(&hit, 1e-4), "穿过立方体的阴影射线应被遮挡");
        assert_eq!(scene.occluded(&miss, 1e-4), false);
    }

    #[test]
    fn rigid_update_falls_back_when_topology_changes() {
        let mut model = cube_model();
        let mut scene = compile_scene(&model).expect("首帧编译");
        let original_count = scene.surfaces().len();
        // 网格修订变化（顶点移动并升修订号）会让静态缓存失效：增量应报告 false。
        model.entities[0].mesh.points[0][0] += 0.1;
        model.entities[0].mesh.revision += 1;
        assert!(
            !update_rigid_scene(&mut scene, &model, RigidAcceleration::Full,)
                .expect("缓存失效不算错误"),
            "拓扑/几何修订变化时必须退回全量编译"
        );
        // 全量编译后数量不变（仍是同一立方体），但位置已更新。
        let rebuilt = compile_scene(&model).expect("失效后重建");
        assert_eq!(rebuilt.surfaces().len(), original_count);
    }

    #[test]
    fn displacement_map_without_uv_is_reported() {
        let mut model = cube_model();
        model.entities[0].mesh.uvs = None;
        model.entities[0].textures.displacement = Some(
            "05_example/09_performance_test/06_shader/07_assets/glow_displacement.png".to_string(),
        );
        let error = compile_scene(&model).expect_err("无 UV 的置换贴图必须显式报错");
        assert!(error.to_string().contains("没有 UV"), "{error}");
    }
}

/// 场景灯光能量重标：光照表折成光栅化用的 `(方向→光源, 光色)` 列表（主光在前，附加光在后）。
#[must_use]
pub fn light_list(scene: &TraceScene) -> Vec<(Vector3, Color4)> {
    let lighting = scene.lighting();
    let mut lights = Vec::with_capacity(1 + lighting.extra_lights.len());
    lights.push((lighting.direction, lighting.color));
    for extra in &lighting.extra_lights {
        lights.push((extra.direction, extra.color));
    }
    lights
}

/// 材质多通道贴图 → SDK `SurfaceMaterial::textures` 13 槽（与契约 `PreviewSurfaceInputs::texture_slots()`
/// 位次一一对应）。
fn texture_bindings(
    textures: &MaterialTextures,
    material_index: usize,
) -> [Option<TextureBinding>; 13] {
    let mut out = [None; 13];
    // 颜色图：文件已线性化，绑定标 `Linear`，避免采样器按 `Srgb` 二次解码。
    let linear_rgb = |slot: usize| TextureBinding {
        texture: handle_of_slot(material_index, slot),
        channel: TextureChannel::Rgb,
        color_space: SourceColorSpace::Linear,
    };
    let raw = |slot: usize, channel: TextureChannel| {
        TextureBinding::raw(handle_of_slot(material_index, slot), channel)
    };
    if textures.base_color.is_some() {
        out[SLOT_BASE_COLOR] = Some(linear_rgb(SLOT_BASE_COLOR));
    }
    if textures.emissive.is_some() {
        out[SLOT_EMISSIVE] = Some(linear_rgb(SLOT_EMISSIVE));
    }
    if textures.metal_rough.is_some() {
        out[SLOT_METALLIC] = Some(raw(SLOT_METALLIC, TextureChannel::R));
        out[SLOT_ROUGHNESS] = Some(raw(SLOT_ROUGHNESS, TextureChannel::G));
    } else {
        if textures.metallic.is_some() {
            out[SLOT_METALLIC] = Some(raw(SLOT_METALLIC, TextureChannel::R));
        }
        if textures.roughness.is_some() {
            out[SLOT_ROUGHNESS] = Some(raw(SLOT_ROUGHNESS, TextureChannel::R));
        }
    }
    if textures.clearcoat.is_some() {
        out[SLOT_CLEARCOAT] = Some(raw(SLOT_CLEARCOAT, TextureChannel::R));
        out[SLOT_CLEARCOAT_ROUGHNESS] = Some(raw(SLOT_CLEARCOAT_ROUGHNESS, TextureChannel::G));
    } else if textures.clearcoat_roughness.is_some() {
        out[SLOT_CLEARCOAT_ROUGHNESS] = Some(raw(SLOT_CLEARCOAT_ROUGHNESS, TextureChannel::R));
    }
    if textures.opacity.is_some() {
        out[SLOT_OPACITY] = Some(raw(SLOT_OPACITY, TextureChannel::R));
        out[SLOT_OPACITY_THRESHOLD] = Some(raw(SLOT_OPACITY_THRESHOLD, TextureChannel::G));
    } else if textures.opacity_threshold.is_some() {
        out[SLOT_OPACITY_THRESHOLD] = Some(raw(SLOT_OPACITY_THRESHOLD, TextureChannel::R));
    }
    if textures.occlusion.is_some() {
        out[SLOT_OCCLUSION] = Some(raw(SLOT_OCCLUSION, TextureChannel::R));
    }
    if textures.normal.is_some() {
        out[SLOT_NORMAL] = Some(TextureBinding {
            texture: handle_of_slot(material_index, SLOT_NORMAL),
            channel: TextureChannel::Rgb,
            color_space: SourceColorSpace::Raw,
        });
    }
    if textures.specular_color.is_some() {
        out[SLOT_SPECULAR_COLOR] = Some(linear_rgb(SLOT_SPECULAR_COLOR));
    }
    if textures.ior.is_some() {
        out[SLOT_IOR] = Some(raw(SLOT_IOR, TextureChannel::R));
    }
    if textures.displacement.is_some() {
        out[SLOT_DISPLACEMENT] = Some(TextureBinding {
            texture: handle_of_slot(material_index, SLOT_DISPLACEMENT),
            channel: TextureChannel::Rgb,
            color_space: SourceColorSpace::Raw,
        });
    }
    out
}

/// 由三角面世界坐标与 UV 推逐顶点切线基（`w = 1`，手性 +1）；UV 退化返回 `None`。
fn triangle_tangents(points: [Point3D; 3], uvs: [[f32; 2]; 3]) -> Option<[[f32; 4]; 3]> {
    let to_xyz = |point: Point3D| [point.x, point.y, point.z];
    let to_uv = |uv: [f32; 2]| [f64::from(uv[0]), f64::from(uv[1])];
    let tangent = geom23_mesh::tangent::unit_tangent(
        to_xyz(points[0]),
        to_xyz(points[1]),
        to_xyz(points[2]),
        to_uv(uvs[0]),
        to_uv(uvs[1]),
        to_uv(uvs[2]),
    )?;
    let unit = [tangent[0] as f32, tangent[1] as f32, tangent[2] as f32, 1.0];
    Some([unit, unit, unit])
}
