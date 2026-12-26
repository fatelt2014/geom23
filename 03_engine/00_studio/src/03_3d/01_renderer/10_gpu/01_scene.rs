// 代码风格鸿蒙化
// USD 未涉及：把已编译的舞台 Model 折成 GPU 场景提交数据（网格 / 实例 / 灯表），不读写 USD。
//! 是什么：V3 `Model` → `geom23_gpu::scene` 的适配层（V2 `viewport/src/gpu/02_instances.rs`、
//! `06_frame_state.rs`、`90_look.rs` 的 V3 口径）。
//! 口径：矩阵沿契约 §2.2 行主序、行向量左乘 `p' = p * M` 计算，上传 GPU 前转列主序；
//! 投影取反向 Z（近 1 / 远 0）；Vulkan 裁剪空间 +Y 向下翻 Y，GLES NDC +Y 向上不翻。

use geom23_contracts::base::Extent2D;
use geom23_contracts::mesh::{Interpolation, Mesh};
use geom23_gpu::scene::{
    GpuLight, LightTable, PushConstants, SceneInstance, SceneMesh, LIGHT_KIND_CYLINDER,
    LIGHT_KIND_DISK, LIGHT_KIND_DISTANT, LIGHT_KIND_RECT, LIGHT_KIND_SPHERE,
};
use geom23_math::mat::Mat4;
use geom23_soft::path::PinholeCamera;

use crate::error::StudioError;
use crate::renderer::raytrace::pack::{
    AMBIENT, BACKGROUND, DOME_AMBIENT_GAIN, DOME_BACKGROUND_GAIN, LIGHT_GAIN,
};
use crate::renderer::RenderView;
use crate::stage::model::Model;
use crate::stage::types::LightKind;
use crate::stage::vec::normalize_f32_or;

/// 一份可直接提交给 `geom23_gpu::presenter::Presenter::drawSceneCapture` 的 GPU 场景。
#[derive(Clone)]
pub struct GpuScene {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    instances: Vec<SceneInstance>,
    lights: LightTable,
    /// 与 CPU 基线同口径的背景色（线性 RGBA）：穹顶灯折进底色，无穹顶为深炭底。
    background: [f32; 4],
    /// 提交的三角形总数（诊断面板「三角形」读数）。
    triangles: u64,
}

impl GpuScene {
    /// 从舞台模型与当前视图折出 GPU 场景；空网格返回明确错误，不静默出黑屏。
    ///
    /// `texture_slots` 与 `model.entities()` 一一对应：`0` = 无贴图（走数值材质，rawMode 位），
    /// `> 0` = `Presenter::setTextures` 表里的 2×2 全通道图集槽位（基色/金属粗糙/法线/自发光等）。
    ///
    /// `palette_entities` 与 `model.entities()` 一一对应：`true` = 该实体的图集槽位是**顶点色图集**
    /// （`primvars:displayColor` 烘成 Q0 色格，见 `gpu_exec::bake_palette_atlas`），UV 改由顶点号换算
    /// （[`palette_uv`]），不再使用网格自带 UV；`false` = 照旧用网格 UV（贴图 / 默认白）。
    pub fn from_model(
        model: &Model,
        view: &RenderView,
        flip_y: bool,
        texture_slots: &[u32],
        palette_entities: &[bool],
    ) -> Result<Self, StudioError> {
        let vp = view_projection(&view.camera, view.extent, flip_y);
        let eye = [
            view.camera.origin.x as f32,
            view.camera.origin.y as f32,
            view.camera.origin.z as f32,
        ];
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut uvs = Vec::new();
        let mut indices = Vec::new();
        let mut instances = Vec::new();

        // 环境项 / 背景色与 `raytrace::pack` 同式：穹顶灯按增益折进常量环境与底色。
        let mut ambient = AMBIENT;
        let mut background = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b];
        for dome in model.lights().iter().filter(|light| light.is_dome()) {
            let gain = dome.effective_intensity() * LIGHT_GAIN;
            let color = dome.color();
            let (r, g, b) = (color.r * gain, color.g * gain, color.b * gain);
            let luminance = geom23_math::color::linear_luminance([
                f64::from(r),
                f64::from(g),
                f64::from(b),
            ]) as f32;
            ambient += luminance * DOME_AMBIENT_GAIN;
            background[0] += r * DOME_BACKGROUND_GAIN;
            background[1] += g * DOME_BACKGROUND_GAIN;
            background[2] += b * DOME_BACKGROUND_GAIN;
        }
        let main_is_distant = model
            .lights()
            .iter()
            .any(|light| matches!(light.kind(), LightKind::Distant));

        for (entity_index, entity) in model.entities().iter().enumerate() {
            let mesh = &entity.mesh;
            let base = entity.values.base_color;
            let first_index = indices.len() as u32;
            let palette = palette_entities.get(entity_index).copied().unwrap_or(false);
            let faces = triangle_mesh(
                mesh,
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
                palette,
            );
            if faces == 0 {
                continue;
            }
            let angle_deg = entity.rotation_deg() + entity.rotation_edit_deg;
            let model_mat = entity_matrix(entity.translation(), angle_deg);
            let mvp = model_mat.mul(&vp);
            let nmat = normal_matrix(&model_mat);
            // 推送常量布局以迁入的 SPIR-V / GLES 着色器为准：
            //   light = [ior, emissive.rgb]；base = [rgb, metallic]；
            //   params = [ambient, dome 漫反射权重, opacity, linearFlag]（0 = 着色器输出 sRGB 编码，读回再解码）；
            //   extra = [roughness, eye.xyz]；sky = [地平色, 编码位]；nmat 行 w 分量 = 天顶色。
            let emissive = entity.values.emissive;
            let texture = texture_slots.get(entity_index).copied().unwrap_or(0);
            let textured = texture != 0;
            // 无贴图：rawMode 位（128）走推送常量数值材质；有贴图：走 2×2 全通道图集，
            // 打包图集自身按 ClampToEdge 绑定，着色器按 wrapCode=5（U/V 都夹取）在四象限内取样。
            let sky_flag = PushConstants::skyFlagFull(
                main_is_distant,
                false,
                entity.values.use_specular_workflow,
                if textured { 5 } else { 0 },
                !textured,
            );
            let push = PushConstants {
                mvp: transpose_rows(&mvp),
                light: [entity.values.ior, emissive.r, emissive.g, emissive.b],
                base: [base.r, base.g, base.b, entity.values.metallic],
                params: [ambient, 1.0, entity.values.opacity, 0.0],
                extra: [entity.values.roughness, eye[0], eye[1], eye[2]],
                anim: [0.0; 4],
                model: [
                    row_f32(&model_mat.rows[0]),
                    row_f32(&model_mat.rows[1]),
                    row_f32(&model_mat.rows[2]),
                ],
                nmat: [
                    row_f32(&nmat.rows[0]),
                    row_f32(&nmat.rows[1]),
                    row_f32(&nmat.rows[2]),
                ],
                sky: [0.0, 0.0, 0.0, sky_flag],
            };
            instances.push(SceneInstance {
                push,
                // 索引已写成全局绝对下标（`first_vertex` 起），所以顶点基址偏移必须为 0；
                // 本实体的下标从 `first_index` 开始、共 `faces * 3` 个。
                firstIndex: first_index,
                index_count: faces as u32 * 3,
                vertexOffset: 0,
                twoSided: false,
                specular_color: [
                    entity.values.specular_color.r,
                    entity.values.specular_color.g,
                    entity.values.specular_color.b,
                ],
                texture,
                emissive: [
                    emissive.r,
                    emissive.g,
                    emissive.b,
                    if textured && (emissive.r > 0.0 || emissive.g > 0.0 || emissive.b > 0.0) {
                        1.0
                    } else {
                        0.0
                    },
                ],
            });
        }
        if instances.is_empty() {
            return Err(StudioError::new("GPU 场景：舞台没有可提交的三角形"));
        }
        let triangles = indices.len() as u64 / 3;
        Ok(Self {
            positions,
            normals,
            uvs,
            indices,
            instances,
            lights: light_table(model),
            background: [background[0], background[1], background[2], 1.0],
            triangles,
        })
    }

    /// 相机 / 实体变换变化时只刷新逐实例动态推送常量（MVP / 模型 / 法线 / 眼位），
    /// 不重摊网格顶点与索引（动画立方体 5 万三角每帧重摊的 4~5 ms 省掉）。
    pub fn update_view(
        &mut self,
        model: &Model,
        view: &RenderView,
        flip_y: bool,
    ) -> Result<(), StudioError> {
        if self.instances.len() != model.entities().len() {
            return Err(StudioError::new("GPU 场景：实例数与实体数不一致"));
        }
        let vp = view_projection(&view.camera, view.extent, flip_y);
        let eye = [
            view.camera.origin.x as f32,
            view.camera.origin.y as f32,
            view.camera.origin.z as f32,
        ];
        for (instance, entity) in self.instances.iter_mut().zip(model.entities().iter()) {
            let angle_deg = entity.rotation_deg() + entity.rotation_edit_deg;
            let model_mat = entity_matrix(entity.translation(), angle_deg);
            let mvp = model_mat.mul(&vp);
            let nmat = normal_matrix(&model_mat);
            instance.push.mvp = transpose_rows(&mvp);
            instance.push.extra[1] = eye[0];
            instance.push.extra[2] = eye[1];
            instance.push.extra[3] = eye[2];
            instance.push.model = [
                row_f32(&model_mat.rows[0]),
                row_f32(&model_mat.rows[1]),
                row_f32(&model_mat.rows[2]),
            ];
            instance.push.nmat = [
                row_f32(&nmat.rows[0]),
                row_f32(&nmat.rows[1]),
                row_f32(&nmat.rows[2]),
            ];
        }
        Ok(())
    }

    /// 与 CPU 基线同口径的场景背景色（线性 RGBA）。
    pub fn background(&self) -> [f32; 4] {
        self.background
    }

    /// 已折入的三角形总数。
    pub fn triangle_count(&self) -> u64 {
        self.triangles
    }

    /// 合并后的场景网格视图（顶点位置 / 法线 / UV + 索引），直接交给 `Presenter::drawSceneCapture`。
    pub fn mesh(&self) -> SceneMesh<'_> {
        SceneMesh {
            positions: &self.positions,
            normals: &self.normals,
            uvs: &self.uvs,
            indices: &self.indices,
        }
    }

    /// 每个可绘制实体一条实例记录（含推送常量、材质与索引区间）。
    pub fn instances(&self) -> &[SceneInstance] {
        &self.instances
    }

    /// 折好的 GPU 灯表（UsdLux 六类，Dome 已折进实例环境项）。
    pub fn lights(&self) -> &LightTable {
        &self.lights
    }
}

/// 把 v3 的六类 UsdLux 灯折成 GPU 灯表（`Dome` 折进实例环境项，不占槽位）。
fn light_table(model: &Model) -> LightTable {
    let mut table = LightTable::new();
    for light in model.lights() {
        let kind = match light.kind() {
            LightKind::Distant => LIGHT_KIND_DISTANT,
            LightKind::Sphere => LIGHT_KIND_SPHERE,
            LightKind::Rect => LIGHT_KIND_RECT,
            LightKind::Disk => LIGHT_KIND_DISK,
            LightKind::Cylinder => LIGHT_KIND_CYLINDER,
            LightKind::Dome => continue,
        };
        let dir = normalize_f32_or(
            [
                (light.position.x - light.look_at.x) as f32,
                (light.position.y - light.look_at.y) as f32,
                (light.position.z - light.look_at.z) as f32,
            ],
            [0.0, 1.0, 0.0],
        );
        let intensity = light.effective_intensity();
        let place = if light.kind() == LightKind::Distant {
            [dir[0], dir[1], dir[2], kind]
        } else {
            [
                light.position.x as f32,
                light.position.y as f32,
                light.position.z as f32,
                kind,
            ]
        };
        let axis_num = match light.kind() {
            LightKind::Sphere => [
                -dir[0],
                -dir[1],
                -dir[2],
                (light.radius * light.radius) as f32,
            ],
            LightKind::Rect => [
                -dir[0],
                -dir[1],
                -dir[2],
                (light.width * light.height / std::f64::consts::PI) as f32,
            ],
            LightKind::Disk => [
                -dir[0],
                -dir[1],
                -dir[2],
                (light.radius * light.radius) as f32,
            ],
            LightKind::Cylinder => [
                -dir[0],
                -dir[1],
                -dir[2],
                (2.0 * light.radius * light.height) as f32,
            ],
            _ => [0.0; 4],
        };
        // 面光（矩形 / 圆盘 / 柱面）要乘发光面朝向因子；带 Shaping 的灯再折算外 / 内锥余弦。
        let face_flag = if matches!(
            light.kind(),
            LightKind::Rect | LightKind::Disk | LightKind::Cylinder
        ) {
            1.0
        } else {
            0.0
        };
        let mut cone_flags = [0.0, 0.0, face_flag, 0.0];
        if let Some(shaping) = light.shaping() {
            let outer_deg = shaping.cone_angle_deg.clamp(0.01, 180.0);
            let inner_deg = outer_deg * (1.0 - shaping.cone_softness.clamp(0.0, 1.0));
            cone_flags[0] = outer_deg.to_radians().cos();
            cone_flags[1] = inner_deg.clamp(0.01, 180.0).to_radians().cos();
            cone_flags[3] = 1.0;
        }
        table.push(GpuLight {
            placeKind: place,
            colorInt: [light.color.r, light.color.g, light.color.b, intensity],
            axisNum: axis_num,
            coneFlags: cone_flags,
            diffuseSpecular: [light.diffuse(), light.specular(), 0.0, 0.0],
        });
    }
    table
}

/// 取网格 `primvars:displayColor` 的逐顶点颜色（`Vertex` 插值、`color4f`、数量等于顶点数）；
/// 没有或口径不符返回 `None`（GPU 侧退回普通材质，不猜颜色）。
pub(crate) fn display_colors(mesh: &Mesh) -> Option<Vec<[f32; 3]>> {
    use geom23_contracts::mesh::PrimvarValues;
    let primvar = mesh
        .primvars
        .iter()
        .find(|primvar| primvar.name == "primvars:displayColor")?;
    if primvar.interpolation != Interpolation::Vertex {
        return None;
    }
    let PrimvarValues::Color(colors) = &primvar.values else {
        return None;
    };
    if colors.len() != mesh.points.len() {
        return None;
    }
    Some(
        colors
            .iter()
            .map(|color| [color.r, color.g, color.b])
            .collect(),
    )
}

/// 顶点色图集（Q0 象限 256×256 格）里第 `vertex` 个顶点的 UV：格子 `(vertex % 256, vertex / 256)` 的中心。
///
/// 图集按着色器的 `texQuad` 采样：`px = 0.5 + local · (qsize − 1)`，所以 `local = cell / 255`
/// 正好落在该格中心 `(cell + 0.5)`。顶点号 ≥ 65536 无法落格，返回 `None`。
#[must_use]
pub(crate) fn palette_uv(vertex: usize) -> Option<[f32; 2]> {
    if vertex >= 256 * 256 {
        return None;
    }
    Some([
        (vertex % 256) as f32 / 255.0,
        (vertex / 256) as f32 / 255.0,
    ])
}

/// 三角化网格并按面展开顶点（每个三角形 3 个独立顶点，法线 / UV 按插值口径取值）。
/// `palette = true` 时 UV 换成顶点色图集的格心（[`palette_uv`]）。返回生成的面数（0 = 没有合法三角形）。
fn triangle_mesh(
    mesh: &Mesh,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
    palette: bool,
) -> usize {
    let mut cursor = 0usize;
    let mut faces = 0usize;
    for (face, &count) in mesh.face_vertex_counts.iter().enumerate() {
        let count = count as usize;
        if count < 3 || cursor + count > mesh.face_vertex_indices.len() {
            cursor += count;
            continue;
        }
        let corners: Vec<usize> = mesh.face_vertex_indices[cursor..cursor + count]
            .iter()
            .map(|&index| index as usize)
            .collect();
        for corner in 1..count - 1 {
            let tri = [corners[0], corners[corner], corners[corner + 1]];
            // 三个角点在原面内的序号：扇心 0、第 corner 个、第 corner+1 个（FaceVarying 下标用）。
            let face_corners = [0usize, corner, corner + 1];
            let geom_normal = face_normal(mesh, &tri);
            let mut tri_normals = [[0.0_f32; 3]; 3];
            for (slot, &vertex) in tri.iter().enumerate() {
                let p = mesh.points.get(vertex).copied().unwrap_or([0.0; 3]);
                positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
                tri_normals[slot] =
                    vertex_normal(mesh, face, vertex, cursor + face_corners[slot], geom_normal);
            }
            for (slot, &vertex) in tri.iter().enumerate() {
                if palette {
                    uvs.push(palette_uv(vertex).unwrap_or([0.0, 0.0]));
                } else {
                    let uv = vertex_uv(mesh, face, vertex, cursor, face_corners[slot]);
                    // 与 CPU 基线 `raytrace::pack::flip_v` 同口径：网格 `primvars:st` 是 V 向上，
                    // GPU 纹理（及本站烘的图集）按 V 向下采样，提交前翻一次 V。
                    uvs.push([uv[0] as f32, (1.0 - uv[1]) as f32]);
                }
            }
            let base = positions.len() as u32 - 3;
            indices.extend_from_slice(&[base, base + 1, base + 2]);
            normals.extend_from_slice(&tri_normals);
            faces += 1;
        }
        cursor += count;
    }
    faces
}

fn face_normal(mesh: &Mesh, tri: &[usize; 3]) -> [f32; 3] {
    let (Some(&a), Some(&b), Some(&c)) = (
        mesh.points.get(tri[0]),
        mesh.points.get(tri[1]),
        mesh.points.get(tri[2]),
    ) else {
        return [0.0, 1.0, 0.0];
    };
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    normalize_f32_or(
        [
            (u[1] * v[2] - u[2] * v[1]) as f32,
            (u[2] * v[0] - u[0] * v[2]) as f32,
            (u[0] * v[1] - u[1] * v[0]) as f32,
        ],
        [0.0, 1.0, 0.0],
    )
}

fn vertex_normal(
    mesh: &Mesh,
    face: usize,
    vertex: usize,
    face_corner: usize,
    fallback: [f32; 3],
) -> [f32; 3] {
    let Some(attr) = mesh.normals.as_ref() else {
        return fallback;
    };
    let index = match attr.interpolation {
        Interpolation::Constant => 0,
        Interpolation::Uniform => face,
        Interpolation::Vertex => vertex,
        Interpolation::FaceVarying | Interpolation::FaceVaryingLinear => face_corner,
    };
    attr.values
        .get(index)
        .map(|n| {
            normalize_f32_or(
                [n[0] as f32, n[1] as f32, n[2] as f32],
                [0.0, 1.0, 0.0],
            )
        })
        .unwrap_or(fallback)
}

fn vertex_uv(
    mesh: &Mesh,
    face: usize,
    vertex: usize,
    face_cursor: usize,
    corner_cursor: usize,
) -> [f64; 2] {
    let Some(attr) = mesh.uvs.as_ref() else {
        return [0.0; 2];
    };
    let index = match attr.interpolation {
        Interpolation::Constant => 0,
        Interpolation::Uniform => face,
        Interpolation::Vertex => vertex,
        // FaceVarying 的下标是「面起点 + 面内角点序号」，不是单纯的面内序号。
        Interpolation::FaceVarying | Interpolation::FaceVaryingLinear => {
            face_cursor + corner_cursor
        }
    };
    attr.values.get(index).copied().unwrap_or([0.0; 2])
}

/// 实体模型矩阵：平移 + 绕 +Y 轴旋转（与 CPU 基线及 USD 导出同口径）。
fn entity_matrix(translation: crate::stage::types::Vec3, angle_deg: f64) -> Mat4 {
    let (sin, cos) = (angle_deg.to_radians().sin(), angle_deg.to_radians().cos());
    Mat4::from_rows([
        [cos, 0.0, -sin, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [sin, 0.0, cos, 0.0],
        [translation.x, translation.y, translation.z, 1.0],
    ])
}

/// 逆转置法线矩阵（行向量口径；奇异时退回单位阵）。
fn normal_matrix(model: &Mat4) -> Mat4 {
    let mut m3 = geom23_math::mat::Mat3::from_rows([
        [model.rows[0][0], model.rows[0][1], model.rows[0][2]],
        [model.rows[1][0], model.rows[1][1], model.rows[1][2]],
        [model.rows[2][0], model.rows[2][1], model.rows[2][2]],
    ]);
    let Some(inv) = m3.inverse() else {
        return Mat4::identity();
    };
    // 行向量约定 `p' = p·M`：列形式线性映射是 `Mᵀ`，法线取 `(Mᵀ)⁻ᵀ = M⁻¹`（旋转下即 Mᵀ）。
    m3 = inv;
    Mat4::from_rows([
        [m3.rows[0][0], m3.rows[0][1], m3.rows[0][2], 0.0],
        [m3.rows[1][0], m3.rows[1][1], m3.rows[1][2], 0.0],
        [m3.rows[2][0], m3.rows[2][1], m3.rows[2][2], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// 由针孔相机构造 Vulkan 口径的视图投影矩阵（行向量左乘，Y 翻转 + 反向 Z）。
fn view_projection(camera: &PinholeCamera, extent: Extent2D, flip_y: bool) -> Mat4 {
    let origin = [camera.origin.x, camera.origin.y, camera.origin.z];
    let vec = |v: geom23_contracts::base::Vector3| [v.x, v.y, v.z];
    let right = vec(camera.right);
    let up = vec(camera.up);
    let forward = vec(camera.forward);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // 行向量 `p_view = p · V`：三列分别是相机右 / 上 / 前向（`z_view > 0` 在前方）。
    let view = Mat4::from_rows([
        [right[0], up[0], forward[0], 0.0],
        [right[1], up[1], forward[1], 0.0],
        [right[2], up[2], forward[2], 0.0],
        [
            -dot(right, origin),
            -dot(up, origin),
            -dot(forward, origin),
            1.0,
        ],
    ]);
    let aspect = (extent.width.max(1) as f64) / (extent.height.max(1) as f64);
    let fx = 1.0 / (camera.horizontal_fov_deg.to_radians() * 0.5).tan();
    let fy = fx * aspect;
    // Vulkan 裁剪空间 +Y 向下需翻 Y；GLES NDC +Y 向上与 CPU 契约同向，不翻。
    let signed_fy = if flip_y { -fy } else { fy };
    let near = 0.1_f64;
    // 行向量 `p_clip = p_view · P`：w = z_view；X 按右向、Y 取负（Vulkan 帧缓冲 Y 向下）；
    // 深度用反向 Z `near / z_view`（近 → 1、远 → 0，管线 GreaterOrEqual + 清 0）。
    let proj = Mat4::from_rows([
        [fx, 0.0, 0.0, 0.0],
        [0.0, signed_fy, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, near, 0.0],
    ]);
    view.mul(&proj)
}

/// 行向量矩阵 `p' = p·M` → 着色器 `mat4` 推送常量（GLSL 列主序内存）。
///
/// GLSL 的 `M * v` 是列向量左乘，要还原行向量口径 `p·M` 必须传入 `Mᵀ`；而 `Mᵀ` 的列主序
/// 排布恰好就是行主序 `M` 的顺序摊平（`out[i*4+j] = M[i][j]`）。
fn transpose_rows(m: &Mat4) -> [f32; 16] {
    let mut out = [0.0_f32; 16];
    for row in 0..4 {
        for col in 0..4 {
            out[row * 4 + col] = m.rows[row][col] as f32;
        }
    }
    out
}

fn row_f32(row: &[f64; 4]) -> [f32; 4] {
    [row[0] as f32, row[1] as f32, row[2] as f32, row[3] as f32]
}

