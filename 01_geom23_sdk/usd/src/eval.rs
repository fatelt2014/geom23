// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §15 装配态（派生，不是真值）与 §16 求值顺序。
//! 参数和返回：`DrawScene` / `DrawItem` / `GpuLight` / `Camera` / `EnvBinding` / `SurfaceConst`；
//! `evaluate_stage(stage, time, diags) -> Option<DrawScene>`。
//! 一般用法：渲染器只吃 `DrawScene`；`Stage` 单向派生，禁止回写（§15 / J18）。
//! 用在案例：暂无。
//!
//! 求值顺序（§16）：
//! 1. 建树：nodes 拓扑排序（父先于子）
//! 2. 一次前向遍历：算 W[i]、有效 visible、有效 purpose
//! 3. 按 purpose + visible 过滤 → 候选绘制集
//! 4. 每个候选：解析有效材质绑定（子集 > 自身 > 父链）
//! 5. 材质图求值：贴图采样用第 channel 套 UV（缺则回退）
//! 6. 产出 DrawScene

use crate::binding::resolve_binding;
use crate::camera::Projection;
use crate::diag::Diagnostics;
use crate::light::{LightKind, LightParams};
use crate::material::{Source, Surface};
use crate::stage::{ForwardCache, NodeKind, Stage};
use crate::types::{
    CameraId, ColorLinear, LightId, MaterialId, MeshId, NodeId, Point3, ScenePath, TextureId,
    Vector3,
};
use geom23_core::math::{Mat4, Vec3};

/// GGX 粗糙度 → α：`α = roughness²`，冻结，不许改成 `α = r`（§8.4 / §19）。
pub fn ggx_alpha(roughness: f32) -> f32 {
    roughness * roughness
}

/// 常量折叠后的表面参数（§8.4.4：整棵树是常量 → 无贴图快路径）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceConst {
    pub diffuse_color: ColorLinear,
    pub metallic: f32,
    pub roughness: f32,
    pub specular_color: ColorLinear,
    pub use_specular_workflow: bool,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub ior: f32,
    pub opacity: f32,
    pub opacity_threshold: f32,
    pub occlusion: ColorLinear,
    pub occlusion_strength: f32,
    pub emissive_color: ColorLinear,
    pub emissive_strength: f32,
}

impl Default for SurfaceConst {
    fn default() -> Self {
        Self {
            diffuse_color: ColorLinear([0.18, 0.18, 0.18]),
            metallic: 0.0,
            roughness: 0.5,
            specular_color: ColorLinear([0.5, 0.5, 0.5]),
            use_specular_workflow: false,
            clearcoat: 0.0,
            clearcoat_roughness: 0.01,
            ior: 1.5,
            opacity: 1.0,
            opacity_threshold: 0.0,
            occlusion: ColorLinear([1.0, 1.0, 1.0]),
            occlusion_strength: 1.0,
            emissive_color: ColorLinear([0.0, 0.0, 0.0]),
            emissive_strength: 1.0,
        }
    }
}

/// 把 `Surface` 折叠成常量；任何输入不是常量则返回 `None`（走图求值路径）。
pub fn fold_surface(surface: &Surface) -> Option<SurfaceConst> {
    let scalar = |s: &Source| s.const_scalar();
    Some(SurfaceConst {
        diffuse_color: surface.diffuse_color.const_color()?,
        metallic: scalar(&surface.metallic)?,
        roughness: scalar(&surface.roughness)?,
        specular_color: surface.specular_color.const_color()?,
        use_specular_workflow: surface.use_specular_workflow,
        clearcoat: scalar(&surface.clearcoat)?,
        clearcoat_roughness: scalar(&surface.clearcoat_roughness)?,
        ior: scalar(&surface.ior)?,
        opacity: scalar(&surface.opacity)?,
        opacity_threshold: scalar(&surface.opacity_threshold)?,
        occlusion: surface.occlusion.const_color()?,
        occlusion_strength: scalar(&surface.occlusion_strength)?,
        emissive_color: surface.emissive_color.const_color()?,
        emissive_strength: scalar(&surface.emissive_strength)?,
    })
}

/// 一条绘制项：已 AoS 打包语义上的单个 draw（世界矩阵已算、材质已解析）。
#[derive(Clone, Debug, PartialEq)]
pub struct DrawItem {
    pub node: NodeId,
    pub path: ScenePath,
    pub mesh: MeshId,
    /// 世界矩阵（由 `XformCache` 前向遍历得到）。
    pub world: Mat4,
    /// 有效材质（`None` = 无绑定，已记 `usd.warn.material.missing`）。
    pub material: Option<MaterialId>,
    /// 常量折叠后的表面参数；`None` 表示需要图求值（贴图/非常量）。
    pub surface: Option<SurfaceConst>,
}

/// GPU 灯参数（已按 normalize/exposure 折算）。
#[derive(Clone, Debug, PartialEq)]
pub struct GpuLight {
    pub node: NodeId,
    pub light: LightId,
    pub kind: LightKind,
    pub position: Point3,
    /// 发射方向：局部 −Z 经世界矩阵变换（USD 灯沿 −Z 发射）。
    pub direction: Vector3,
    pub color: ColorLinear,
    pub intensity: f32,
}

/// 当前相机（视角矩阵 + 派生 FOV）。渲染器私有深度口径不进这里（§11.3）。
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    pub camera: CameraId,
    /// 视图矩阵 = 相机世界矩阵的逆。
    pub view: Mat4,
    pub fov_y_rad: f32,
    pub fov_x_rad: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub projection: Projection,
}

/// 环境绑定：dome 灯或纯色（10.4：环境照明必须是 Dome，没有场景级 ambient 标量）。
#[derive(Clone, Debug, PartialEq)]
pub struct EnvBinding {
    pub color: ColorLinear,
    pub texture: Option<TextureId>,
    pub intensity: f32,
}

/// 渲染器只吃这份。由 `Stage` 单向派生，禁止回写、禁止成为真值（§15 / J18）。
#[derive(Clone, Debug, PartialEq)]
pub struct DrawScene {
    pub draws: Vec<DrawItem>,
    pub lights: Vec<GpuLight>,
    pub camera: Camera,
    pub env: EnvBinding,
}

/// 求值上下文（可选参数，留给装配层扩展）。
#[derive(Clone, Copy, Debug, Default)]
pub struct BuildContext {
    /// 目标时间码。
    pub time: f64,
}

/// 按 §16 六步求值，产出 `DrawScene`。`None` 表示无法继续（已写 Fatal 诊断）。
pub fn evaluate_stage(stage: &Stage, time: f64, diags: &mut Diagnostics) -> Option<DrawScene> {
    if !stage.is_topo_ordered() {
        diags.fatal(
            "usd.err.tree.order",
            "/",
            "nodes must be topologically ordered (parent < self) before evaluation",
        );
        return None;
    }

    // 第 2 步：一次前向遍历同时算 W[i]、有效 visible、有效 purpose（16.1 / 16.2）。
    let mut fc = ForwardCache::new(stage.nodes.len());
    fc.update(&stage.nodes, time);

    // 相机：Rel camera 优先，否则第一台池中相机。
    let cam_id = stage
        .render
        .camera
        .or_else(|| (!stage.cameras.is_empty()).then_some(CameraId(0)));
    let cam_id = match cam_id {
        Some(id) if stage.cameras.get(id.index()).is_some() => id,
        _ => {
            diags.recoverable(
                "usd.warn.camera.missing",
                "/World/Render",
                "no camera in render settings or camera pool",
            );
            return None;
        }
    };
    let cam_asset = &stage.cameras[cam_id.index()];
    let cam_node = stage
        .nodes
        .iter()
        .enumerate()
        .find(|(_, n)| matches!(&n.payload, NodeKind::Camera(id) if *id == cam_id));
    let camera_world = match cam_node {
        Some((i, _)) => fc.xform.world(i as u32) * cam_asset.xform.matrix_at(time),
        None => cam_asset.xform.matrix_at(time),
    };
    let view = camera_world.inverse().unwrap_or(Mat4::IDENTITY);
    let lens = cam_asset.lens;
    let aspect = stage.render.aspect();
    // 11.2：宽高比唯一来源是 resolution；镜头片基比例不一致时按分辨率裁并诊断。
    if lens.v_aperture > 0.0 {
        let lens_aspect = lens.h_aperture / lens.v_aperture;
        if (lens_aspect - aspect).abs() > 1e-2 * aspect.max(1.0) {
            diags.recoverable(
                "usd.warn.aspect.mismatch",
                cam_asset.path.as_str(),
                format!(
                    "lens aperture aspect {lens_aspect:.4} != resolution aspect {aspect:.4}; cropped to resolution"
                ),
            );
        }
    }
    let camera = Camera {
        camera: cam_id,
        view,
        fov_y_rad: lens.fov_y_rad(),
        fov_x_rad: lens.fov_x_rad(),
        aspect,
        near: cam_asset.clipping.0,
        far: cam_asset.clipping.1,
        projection: cam_asset.projection,
    };

    // 第 3–5 步：过滤并解析材质绑定（16.3：绑定在装配层做，渲染器不查父链）。
    let mut draws = Vec::new();
    let mut lights = Vec::new();
    let mut env: Option<EnvBinding> = None;

    for (i, node) in stage.nodes.iter().enumerate() {
        if !fc.visible[i] {
            continue; // 不可见不入 DrawScene，但变换/用途已算（16.2）。
        }
        let purpose = fc.purpose[i];
        if !purpose.is_renderable() {
            continue; // V3：只取 default + render。
        }
        match &node.payload {
            NodeKind::Mesh(mesh_id) => {
                if stage.meshes.get(mesh_id.index()).is_none() {
                    diags.recoverable(
                        "usd.err.index.oob",
                        node.path.as_str(),
                        format!("mesh id {} out of range", mesh_id.0),
                    );
                    continue;
                }
                let binding = resolve_binding(node, None, stage, purpose);
                if binding.is_none() {
                    diags.recoverable(
                        "usd.warn.material.missing",
                        node.path.as_str(),
                        "no material binding; default material used",
                    );
                }
                let surface = binding.and_then(|m| {
                    stage
                        .materials
                        .get(m.index())
                        .and_then(|mat| fold_surface(&mat.surface))
                });
                draws.push(DrawItem {
                    node: NodeId(i as u32),
                    path: node.path.clone(),
                    mesh: *mesh_id,
                    world: fc.xform.world(i as u32),
                    material: binding,
                    surface,
                });
            }
            NodeKind::Light(light_id) => {
                let Some(light) = stage.lights.get(light_id.index()) else {
                    diags.recoverable(
                        "usd.err.index.oob",
                        node.path.as_str(),
                        format!("light id {} out of range", light_id.0),
                    );
                    continue;
                };
                let world = fc.xform.world(i as u32);
                let position = Point3::from_vec3(world.transform_point3(Vec3::new(0.0, 0.0, 0.0)));
                // USD 灯在局部空间沿 −Z 发射（§10 条 10.1）。
                let dir = world.transform_dir3(Vec3::new(0.0, 0.0, -1.0));
                let direction = Vector3::from_vec3(dir).normalized();
                let intensity = light.effective_intensity(time);
                let color = light.color.eval(time);
                if light.kind == LightKind::Dome {
                    if let LightParams::Dome { texture, color: dome_color } = &light.params {
                        env = Some(EnvBinding {
                            color: if color.0 == [0.0, 0.0, 0.0] {
                                *dome_color
                            } else {
                                color
                            },
                            texture: *texture,
                            intensity,
                        });
                    }
                }
                lights.push(GpuLight {
                    node: NodeId(i as u32),
                    light: *light_id,
                    kind: light.kind,
                    position,
                    direction,
                    color,
                    intensity,
                });
            }
            _ => {}
        }
    }

    let env = env.unwrap_or(EnvBinding {
        color: ColorLinear::BLACK,
        texture: None,
        intensity: 0.0,
    });

    Some(DrawScene {
        draws,
        lights,
        camera,
        env,
    })
}

impl Stage {
    /// 便捷入口：按 §16 求值（等价于 `evaluate_stage(self, time, diags)`）。
    pub fn evaluate(&self, time: f64, diags: &mut Diagnostics) -> Option<DrawScene> {
        evaluate_stage(self, time, diags)
    }
}

