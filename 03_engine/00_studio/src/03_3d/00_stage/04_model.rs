// 代码风格鸿蒙化
// USD 未涉及：本文件把舞台声明折成不可变的 `Model`（实体 / 材质参数 / 灯 / 相机），不读写 USD；
// USD 导出在 `06_usd.rs`，路径追踪在 `05_view.rs`。
//! 建好的三维场景模型：`Stage::build()` 把声明（网格 / 材质 / 灯 / 相机 + 位姿）折成不可变的
//! [`Model`]。着色器写法的材质在这里读 `defs/*.sdr`（[`crate::stage::sdr`]）折成具体参数；
//! 任何声明缺口（没绑材质、缺灯、缺相机、找不到定义……）都在这里以 [`StudioError`] 报出。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Vector3;
use geom23_contracts::mesh::Mesh;
use geom23_soft::path::SurfaceMaterial;

use crate::error::StudioError;
use crate::stage::builder::{RotationSamples, Stage};
use crate::stage::sdr::{find_def, load_defs, ShaderDef};
use crate::stage::types::{Color, LightKind, Preview, Shaping, Surface, Vec3, Vec3Ops};

/// 材质折出来的具体参数（路径追踪与 USD 导出共用同一份）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MaterialValues {
    /// 基色（线性）。
    pub base_color: Color,
    /// 自发光色（线性）。
    pub emissive: Color,
    /// 金属度 0..=1。
    pub metallic: f32,
    /// 粗糙度 0..=1。
    pub roughness: f32,
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 环境遮蔽 0..=1（1 = 完全可见）。
    pub occlusion: f32,
    /// 清漆强度 0..=1。
    pub clearcoat: f32,
    /// 清漆粗糙度 0..=1。
    pub clearcoat_roughness: f32,
    /// alpha 测试阈值 0..=1。
    pub opacity_threshold: f32,
    /// 镜面反射色（`specularColor`；`use_specular_workflow` 为真时当 F0）。
    pub specular_color: Color,
    /// 是否走旧式镜面色工作流（`useSpecularWorkflow`）。
    pub use_specular_workflow: bool,
    /// 折射率（`ior`，默认 1.5）。
    pub ior: f32,
    /// 常量法线（`normal`，切线空间，默认 (0, 0, 1) 不扰动）。
    pub normal: [f32; 3],
    /// 常量置换（`displacement`，默认 (0, 0, 0)）。
    pub displacement: [f32; 3],
}

/// 材质多通道贴图路径（`.sdr` 的全部贴图键；相对仓库根；`None` = 该槽走数值通道）。
///
/// 打包图口径沿用 V2 `TextureSet`：`metal_rough_map` 的 r = metallic、g = roughness；
/// `clearcoat_map` 的 r = clearcoat、g = clearcoatRoughness；`opacity_map` 的 r = opacity、
/// g = opacityThreshold。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MaterialTextures {
    /// 基色（`base_color_map`，sRGB 颜色图，读盘时线性化）。
    pub base_color: Option<String>,
    /// 自发光（`emissive_map`，sRGB 颜色图，读盘时线性化）。
    pub emissive: Option<String>,
    /// 金属度单通道（`metallic_map`，取 R）。
    pub metallic: Option<String>,
    /// 粗糙度单通道（`roughness_map`，取 R）。
    pub roughness: Option<String>,
    /// 金属粗糙度打包图（`metal_rough_map`，r = metallic、g = roughness）。
    pub metal_rough: Option<String>,
    /// 环境遮蔽（`occlusion_map`，取 R）。
    pub occlusion: Option<String>,
    /// 法线（`normal_map`，RGB 编码切线空间法线，raw 不解码）。
    pub normal: Option<String>,
    /// 清漆打包图（`clearcoat_map`，r = clearcoat、g = clearcoatRoughness）。
    pub clearcoat: Option<String>,
    /// 清漆粗糙度单通道（`clearcoat_roughness_map`，取 R）。
    pub clearcoat_roughness: Option<String>,
    /// 不透明度打包图（`opacity_map`，r = opacity、g = opacityThreshold）。
    pub opacity: Option<String>,
    /// 不透明度阈值单通道（`opacity_threshold_map`，取 R）。
    pub opacity_threshold: Option<String>,
    /// 镜面反射色（`specular_color_map`，sRGB 颜色图，读盘时线性化）。
    pub specular_color: Option<String>,
    /// 折射率（`ior_map`，取 R）。
    pub ior: Option<String>,
    /// 置换（`displacement_map`，RGB 编码向量，raw 不解码）。
    pub displacement: Option<String>,
}

impl MaterialTextures {
    /// 是否一张贴图都没声明。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.base_color.is_none()
            && self.emissive.is_none()
            && self.metallic.is_none()
            && self.roughness.is_none()
            && self.metal_rough.is_none()
            && self.occlusion.is_none()
            && self.normal.is_none()
            && self.clearcoat.is_none()
            && self.clearcoat_roughness.is_none()
            && self.opacity.is_none()
            && self.opacity_threshold.is_none()
            && self.specular_color.is_none()
            && self.ior.is_none()
            && self.displacement.is_none()
    }
}

/// 一份已解析的材质。
#[derive(Clone, Debug)]
pub struct Material {
    pub(crate) name: String,
    /// USD 着色器实现 id：内置预览 = `UsdPreviewSurface`；着色器写法 = 定义里的 `id`。
    pub(crate) shader_id: String,
    pub(crate) values: MaterialValues,
    /// 多通道贴图路径（`.sdr` 的 `*_map`；空 = 纯数值材质）。
    pub(crate) textures: MaterialTextures,
}

impl Material {
    /// 材质名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// USD 着色器实现 id（`UsdPreviewSurface` 或定义 id 如 `geom23Glow`）。
    #[must_use]
    pub fn shader_id(&self) -> &str {
        &self.shader_id
    }

    /// 不透明度（0..=1）。
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.values.opacity
    }

    /// 基色贴图路径（相对仓库根；`None` = 纯数值基色）。
    #[must_use]
    pub fn base_color_map(&self) -> Option<&str> {
        self.textures.base_color.as_deref()
    }

    /// 全通道贴图路径表。
    #[must_use]
    pub fn textures(&self) -> &MaterialTextures {
        &self.textures
    }
}

/// 一个实体在当前静态网格 / 材质口径下的逐三角形折取缓存。
///
/// 动画帧只改变实例平移与绕 Y 旋转；三角化、UV 展开、置换采样、法线计算、切线基和材质
/// 纹理句柄都不随角度变化。这里保存这些中间结果，渲染折取时只做刚体变换与 `Surface` 组装。
#[derive(Clone, Debug)]
pub(crate) struct CachedEntityGeometry {
    /// 实体名；实体顺序或名称变化时整体失效。
    pub(crate) name: String,
    /// 网格全量快照；`Mesh::revision` 与所有静态属性都参与比较，避免绕过修订号直接改数据时误用旧缓存。
    pub(crate) mesh: Mesh,
    /// 材质在模型材质表中的下标；材质重排会改变纹理句柄。
    pub(crate) material_index: usize,
    /// 折取时使用的实体材质参数。
    pub(crate) values: MaterialValues,
    /// 折取时使用的贴图路径。
    pub(crate) textures: MaterialTextures,
    /// 已完成纹理绑定、置换通道清空的材质；每个三角形复制一份。
    pub(crate) material: SurfaceMaterial,
    /// 置换烘焙后的局部顶点位置，顺序与三角形数组一致。
    pub(crate) local_positions: Vec<[[f64; 3]; 3]>,
    /// 每个三角形三个面角的局部法线；无可用法线时为 `None`。
    pub(crate) normals: Vec<Option<[[f64; 3]; 3]>>,
    /// 每个三角形三个面角的 UV；无 UV 的三角形为 `None`。
    pub(crate) uvs: Vec<Option<[[f32; 2]; 3]>>,
    /// 每个三角形三个面角的切线；无切线基时为 `None`。
    pub(crate) tangents: Vec<Option<[[f32; 4]; 3]>>,
    /// 每个三角形三个面角的顶点色（线性 RGB，源自 `Vertex` 插值的 `primvars:displayColor`）；
    /// 无顶点色的网格整列 `None`。
    pub(crate) colors: Vec<Option<[[f32; 3]; 3]>>,
    /// 是否存在置换贴图；采样器只在首次烘焙时需要，后续帧已把置换烘进局部位置。
    pub(crate) has_displacement_map: bool,
}

/// 模型级几何缓存。`Model` 逐帧克隆时共享同一份缓存，避免动画运行时重复展开静态网格。
#[derive(Clone, Debug, Default)]
pub(crate) struct GeometryCache {
    /// 与 `Model::entities` 一一对应的静态折取结果。
    pub(crate) entities: Vec<CachedEntityGeometry>,
}

/// 一个可渲染实体：局部网格 + 世界平移 + 材质参数 + 旋转关键帧。
#[derive(Clone, Debug)]
pub struct Entity {
    pub(crate) name: String,
    pub(crate) mesh: Mesh,
    pub(crate) translation: Vec3,
    pub(crate) material: String,
    pub(crate) values: MaterialValues,
    /// 绑定的材质的多通道贴图（与 [`Material::textures`] 同源）。
    pub(crate) textures: MaterialTextures,
    /// 原始旋转关键帧（时间码 + 角度）；`Model::apply_frame` 改的是 `rotation_deg`。
    pub(crate) rotation_samples: Option<RotationSamples>,
    /// 当前帧绕 +Y 轴角度（度，右手定则）；没动画就是 0。
    pub(crate) rotation_deg: f64,
    /// 三维把手（`03_3d/02_interaction3d` 旋转把手）叠加在动画之上的绕 Y 轴编辑角（度）；`apply_frame` 会把它加进去。
    pub(crate) rotation_edit_deg: f64,
}

impl Entity {
    /// 实体名（= 网格名）。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 绑定的材质名。
    #[must_use]
    pub fn material(&self) -> &str {
        &self.material
    }

    /// 世界平移。
    #[must_use]
    pub fn translation(&self) -> Vec3 {
        self.translation
    }

    /// 局部网格的顶点数。
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.mesh.points.len()
    }

    /// 当前帧绕 +Y 轴角度（度）。
    #[must_use]
    pub fn rotation_deg(&self) -> f64 {
        self.rotation_deg
    }

    /// 原始旋转关键帧（时间码表, 角度表）。
    pub(crate) fn rotation_samples(&self) -> Option<(&[f64], &[f64])> {
        self.rotation_samples
            .as_ref()
            .map(|samples| (samples.times.as_slice(), samples.degrees.as_slice()))
    }

    /// 按帧号线性插值角度（帧外取端点值；没关键帧就是编辑角 `rotation_edit_deg`）。
    ///
    /// 采样表线性插值归 `geom23_anim::curve::sample_linear`（全仓只此一份），这里只做取值转调。
    fn angle_at(&self, frame: f64) -> f64 {
        let Some((times, degrees)) = self.rotation_samples() else {
            return self.rotation_edit_deg;
        };
        geom23_anim::curve::sample_linear(times, degrees, frame) + self.rotation_edit_deg
    }
}

/// 一盏已解析的灯（UsdLux 六种灯：位置 + 照向点决定位姿，穹顶灯无位置方向）。
#[derive(Clone, Debug)]
pub struct LightItem {
    pub(crate) name: String,
    pub(crate) kind: LightKind,
    pub(crate) radius: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) angle_deg: f64,
    pub(crate) shaping: Option<Shaping>,
    pub(crate) color: Color,
    pub(crate) intensity: f32,
    pub(crate) exposure: f32,
    pub(crate) normalize: bool,
    pub(crate) diffuse: f32,
    pub(crate) specular: f32,
    pub(crate) position: Vec3,
    pub(crate) look_at: Vec3,
}

impl LightItem {
    /// 灯名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 强度（V2 刻度）。
    #[must_use]
    pub fn intensity(&self) -> f32 {
        self.intensity
    }

    /// 光色（线性）。
    #[must_use]
    pub fn color(&self) -> Color {
        self.color
    }

    /// 是否穹顶灯（环境项）。
    #[must_use]
    pub fn is_dome(&self) -> bool {
        matches!(self.kind, LightKind::Dome)
    }

    /// 光源位置（穹顶灯无名位置，仍返声明值）。
    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// 照向点（穹顶灯无目标）。
    #[must_use]
    pub fn look_at(&self) -> Vec3 {
        self.look_at
    }

    /// 形状半径（球 / 圆盘 / 柱面，米）；其它灯型为 0。
    #[must_use]
    pub fn radius(&self) -> f64 {
        self.radius
    }

    /// 矩形面光全宽（米）；其它灯型为 0。
    #[must_use]
    pub fn width(&self) -> f64 {
        self.width
    }

    /// 矩形面光全高（米）；其它灯型为 0。
    #[must_use]
    pub fn height(&self) -> f64 {
        self.height
    }

    /// 平行光角直径（度）；其它灯型为 0。
    #[must_use]
    pub fn angle_deg(&self) -> f64 {
        self.angle_deg
    }

    /// 锥形整形（`None` = 不收缩）。
    #[must_use]
    pub fn shaping(&self) -> Option<Shaping> {
        self.shaping
    }

    /// 曝光档位。
    #[must_use]
    pub fn exposure(&self) -> f32 {
        self.exposure
    }

    /// 归一化开关。
    #[must_use]
    pub fn normalize(&self) -> bool {
        self.normalize
    }

    /// 漫反射权重。
    #[must_use]
    pub fn diffuse(&self) -> f32 {
        self.diffuse
    }

    /// 镜面权重。
    #[must_use]
    pub fn specular(&self) -> f32 {
        self.specular
    }

    /// 灯类型（六种 UsdLux 灯）。
    #[must_use]
    pub fn kind(&self) -> LightKind {
        self.kind
    }

    /// 有效强度（`intensity × 2^exposure`；归一化关闭时再乘 V2 物理换算 1/50000）。
    #[must_use]
    pub fn effective_intensity(&self) -> f32 {
        let base = if self.normalize {
            self.intensity
        } else {
            self.intensity / 50_000.0
        };
        base * 2.0_f32.powf(self.exposure)
    }

    /// 指向光源的单位方向（仅平行光：`归一化(位置 − 照向点)`；其它灯型与穹顶灯返回 `None`）。
    pub(crate) fn to_light(&self) -> Option<Vec3> {
        if !matches!(self.kind, LightKind::Distant) {
            return None;
        }
        self.position.sub(self.look_at).normalize()
    }

    /// 灯的发射方向（沿局部 −Z：`归一化(照向点 − 位置)`；穹顶灯没有方向返回 `None`）。
    pub(crate) fn travel(&self) -> Option<Vec3> {
        if self.is_dome() {
            return None;
        }
        self.look_at.sub(self.position).normalize()
    }
}

/// 已解析的相机（透视）。
#[derive(Clone, Debug)]
pub struct CameraItem {
    pub(crate) name: String,
    pub(crate) fov_deg: f64,
    pub(crate) near: f64,
    pub(crate) far: f64,
    pub(crate) position: Vec3,
    pub(crate) look_at: Vec3,
}

impl CameraItem {
    /// 相机名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 水平视场角（度）。
    #[must_use]
    pub fn fov_deg(&self) -> f64 {
        self.fov_deg
    }

    /// 相机位置。
    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.position
    }
}

/// 建好的三维场景（不可变；动画由 [`apply_frame`](Model::apply_frame) 产生逐帧副本）。
#[derive(Clone, Debug)]
pub struct Model {
    pub(crate) root: String,
    pub(crate) entities: Vec<Entity>,
    pub(crate) materials: Vec<Material>,
    pub(crate) lights: Vec<LightItem>,
    /// 全部已声明相机（声明顺序）。
    pub(crate) cameras: Vec<CameraItem>,
    /// 活动相机在 `cameras` 里的下标。
    pub(crate) active_camera: usize,
    /// 舞台时间范围（帧）。
    pub(crate) time_range: Option<(f64, f64)>,
    /// 逐帧动画复用的静态几何折取缓存；克隆 `Model` 时共享。
    pub(crate) geometry_cache: Arc<Mutex<GeometryCache>>,
}

impl Model {
    /// 根 prim 名。
    #[must_use]
    pub fn root(&self) -> &str {
        &self.root
    }

    /// 实体清单（声明顺序）。
    #[must_use]
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    /// 可变实体清单（三维把手 / 撤销重做直接写回实体状态；改完必须调 `sync_model`）。
    pub(crate) fn entities_mut(&mut self) -> &mut [Entity] {
        &mut self.entities
    }

    /// 材质清单（声明顺序）。
    #[must_use]
    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    /// 灯清单（声明顺序；平行光里最亮的在渲染时当主光，穹顶灯折成环境项）。
    #[must_use]
    pub fn lights(&self) -> &[LightItem] {
        &self.lights
    }

    /// 活动相机。
    #[must_use]
    pub fn camera(&self) -> Option<&CameraItem> {
        self.cameras.get(self.active_camera)
    }

    /// 全部已声明相机（声明顺序）。
    #[must_use]
    pub fn cameras(&self) -> &[CameraItem] {
        &self.cameras
    }

    /// 舞台时间范围（帧）；没声明就是 `None`。
    #[must_use]
    pub fn time_range(&self) -> Option<(f64, f64)> {
        self.time_range
    }

    /// 有没有实体带旋转关键帧。
    #[must_use]
    pub fn has_animation(&self) -> bool {
        self.entities
            .iter()
            .any(|entity| entity.rotation_samples.is_some())
    }

    /// 动画时间范围（帧）：`time_range` 有声明就用它，否则取全部关键帧时间码的并集范围。
    #[must_use]
    pub fn animation_range(&self) -> Option<(f64, f64)> {
        if self.time_range.is_some() {
            return self.time_range;
        }
        let mut range: Option<(f64, f64)> = None;
        for entity in &self.entities {
            let Some((times, _)) = entity.rotation_samples() else {
                continue;
            };
            let (Some(&first), Some(&last)) = (times.first(), times.last()) else {
                continue;
            };
            range = Some(match range {
                Some((start, end)) => (start.min(first), end.max(last)),
                None => (first, last),
            });
        }
        range
    }

    /// 把全部带旋转关键帧（或带编辑角）的实体摆到 `frame` 帧（线性插值，帧外取端点值）。
    pub(crate) fn apply_frame(&mut self, frame: f64) {
        for entity in &mut self.entities {
            if entity.rotation_samples.is_some() || entity.rotation_edit_deg != 0.0 {
                entity.rotation_deg = entity.angle_at(frame);
            }
        }
    }

    /// 三维把手「移动」：给实体世界平移加 `(dx, dy, dz)`；下标越界返回 `false`。
    pub fn translate_entity(&mut self, index: usize, dx: f64, dy: f64, dz: f64) -> bool {
        if !(dx.is_finite() && dy.is_finite() && dz.is_finite()) {
            return false;
        }
        let Some(entity) = self.entities.get_mut(index) else {
            return false;
        };
        entity.translation.x += dx;
        entity.translation.y += dy;
        entity.translation.z += dz;
        true
    }

    /// 三维把手「旋转」：绕轴转 `degrees` 度（`axis`: 0 = X、1 = Y、2 = Z；右手定则）。
    ///
    /// Y 轴走实体自身的 `rotation_edit_deg`（渲染器原生支持）；X / Z 轴直接转局部网格顶点与自带法线
    /// （V3 实体变换只有 Y 旋转，绕 X / Z 的旋转折进网格几何并升修订号）。
    pub fn rotate_entity(&mut self, index: usize, axis: usize, degrees: f64) -> bool {
        if !degrees.is_finite() {
            return false;
        }
        let Some(entity) = self.entities.get_mut(index) else {
            return false;
        };
        if axis == 1 {
            entity.rotation_edit_deg += degrees;
            entity.rotation_deg += degrees;
            return true;
        }
        if axis != 0 && axis != 2 {
            return false;
        }
        let rotation_axis = match axis {
            0 => Vector3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            _ => Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        };
        let rotate = |vector: [f64; 3]| -> [f64; 3] {
            super::types::rotate_axis_array(vector, rotation_axis, degrees)
        };
        for point in &mut entity.mesh.points {
            *point = rotate(*point);
        }
        if let Some(normals) = &mut entity.mesh.normals {
            for normal in &mut normals.values {
                *normal = rotate(*normal);
            }
        }
        entity.mesh.revision += 1;
        true
    }

    /// 三维把手「缩放」：沿局部轴缩放实体网格顶点（`axis`: 0 = X、1 = Y、2 = Z，绕局部原点）；倍率钉在 ≥ 0.01。
    pub fn scale_entity_axis(&mut self, index: usize, axis: usize, factor: f64) -> bool {
        if !factor.is_finite() || axis > 2 {
            return false;
        }
        let factor = factor.max(0.01);
        let Some(entity) = self.entities.get_mut(index) else {
            return false;
        };
        for point in &mut entity.mesh.points {
            point[axis] *= factor;
        }
        entity.mesh.revision += 1;
        true
    }

    /// 当前活动相机下标。
    #[must_use]
    pub fn active_camera_index(&self) -> usize {
        self.active_camera
    }

    /// 切到第 `index` 台相机；越界返回 `false`。
    pub fn set_active_camera(&mut self, index: usize) -> bool {
        if index < self.cameras.len() {
            self.active_camera = index;
            true
        } else {
            false
        }
    }

    /// 切到下一台相机（多机位 rig 循环）；只有一台或没有返回 `None`，否则返回新下标。
    pub fn cycle_camera(&mut self) -> Option<usize> {
        if self.cameras.len() < 2 {
            return None;
        }
        self.active_camera = (self.active_camera + 1) % self.cameras.len();
        Some(self.active_camera)
    }

    /// 灯光个数。
    #[must_use]
    pub fn light_count(&self) -> usize {
        self.lights.len()
    }

    /// 平移第 `index` 盏灯的光源位置（方向由图层面位姿决定；穹顶灯无位置，返回 `false`）。
    pub fn translate_light(&mut self, index: usize, dx: f64, dy: f64, dz: f64) -> bool {
        let Some(light) = self.lights.get_mut(index) else {
            return false;
        };
        if light.is_dome() {
            return false;
        }
        light.position = Vec3::new(
            light.position.x + dx,
            light.position.y + dy,
            light.position.z + dz,
        );
        true
    }

    /// 把第 `index` 盏灯的光源点直接设到世界坐标（穹顶灯忽略，返回 `false`）。
    pub fn set_light_position(&mut self, index: usize, position: Vec3) -> bool {
        let Some(light) = self.lights.get_mut(index) else {
            return false;
        };
        if light.is_dome() {
            return false;
        }
        light.position = position;
        true
    }

    /// 把第 `index` 盏灯（非穹顶，且位置 ≠ 照向点）的发射方向转到 `travel`，照向距离保持不变
    /// （灯把手拖动方向箭头时用；零向量或退化灯返回 `false`）。
    pub fn set_light_travel(&mut self, index: usize, travel: Vec3) -> bool {
        let Some(light) = self.lights.get_mut(index) else {
            return false;
        };
        if light.is_dome() {
            return false;
        }
        let Some(direction) = travel.normalize() else {
            return false;
        };
        let distance = light.look_at.sub(light.position).length().max(0.01);
        light.look_at = light.position.add(Vec3::new(
            direction.x * distance,
            direction.y * distance,
            direction.z * distance,
        ));
        true
    }
}

/// 内置预览材质 → 具体参数（口径）：`Pbr` 原样；`Lambert` 金属度 0、粗糙度 1；`Emissive`
/// 基色黑 + 自发光色（V2 `Preview::emissive` 同口径）。
fn preview_values(preview: Preview) -> MaterialValues {
    let base = MaterialValues {
        base_color: Color::BLACK,
        emissive: Color::BLACK,
        metallic: 0.0,
        roughness: 0.5,
        opacity: 1.0,
        occlusion: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.01,
        opacity_threshold: 0.0,
        specular_color: Color::BLACK,
        use_specular_workflow: false,
        ior: 1.5,
        normal: [0.0, 0.0, 1.0],
        displacement: [0.0, 0.0, 0.0],
    };
    match preview {
        Preview::Pbr {
            color,
            metallic,
            roughness,
        } => MaterialValues {
            base_color: color,
            metallic: metallic.clamp(0.0, 1.0),
            roughness: roughness.clamp(0.0, 1.0),
            ..base
        },
        Preview::Lambert { color } => MaterialValues {
            base_color: color,
            roughness: 1.0,
            ..base
        },
        Preview::Emissive { color } => MaterialValues {
            emissive: color,
            ..base
        },
    }
}

/// 着色器定义 → 具体参数。
fn def_values(def: &ShaderDef) -> MaterialValues {
    MaterialValues {
        base_color: Color::new(def.base_color.r, def.base_color.g, def.base_color.b),
        emissive: Color::new(def.emissive.r, def.emissive.g, def.emissive.b),
        metallic: def.metallic,
        roughness: def.roughness,
        opacity: def.opacity,
        occlusion: def.occlusion,
        clearcoat: def.clearcoat,
        clearcoat_roughness: def.clearcoat_roughness,
        opacity_threshold: def.opacity_threshold,
        specular_color: Color::new(
            def.specular_color.r,
            def.specular_color.g,
            def.specular_color.b,
        ),
        use_specular_workflow: def.use_specular_workflow,
        ior: def.ior,
        normal: def.normal,
        displacement: def.displacement,
    }
}

/// 着色器定义 → 多通道贴图路径表。
fn def_textures(def: &ShaderDef) -> MaterialTextures {
    MaterialTextures {
        base_color: def.base_color_map.clone(),
        emissive: def.emissive_map.clone(),
        metallic: def.metallic_map.clone(),
        roughness: def.roughness_map.clone(),
        metal_rough: def.metal_rough_map.clone(),
        occlusion: def.occlusion_map.clone(),
        normal: def.normal_map.clone(),
        clearcoat: def.clearcoat_map.clone(),
        clearcoat_roughness: def.clearcoat_roughness_map.clone(),
        opacity: def.opacity_map.clone(),
        opacity_threshold: def.opacity_threshold_map.clone(),
        specular_color: def.specular_color_map.clone(),
        ior: def.ior_map.clone(),
        displacement: def.displacement_map.clone(),
    }
}

impl Stage {
    /// 把声明折成 [`Model`]：校验（声明错误 / 材质绑定 / 着色器定义 / 灯 / 相机）并解析参数。
    ///
    /// 错误以 [`StudioError`] 一次报清（多条用 `；` 连起来）。
    pub fn build(&self) -> Result<Model, StudioError> {
        let data = self.data();
        if !data.errors.is_empty() {
            return Err(StudioError::new(data.errors.join("；")));
        }
        if data.root.trim().is_empty() {
            return Err(StudioError::new("三维舞台：根 prim 名不能为空"));
        }
        let mut defs: Option<Vec<ShaderDef>> = None;
        let mut materials: Vec<Material> = Vec::with_capacity(data.materials.len());
        for decl in &data.materials {
            let name = &decl.name;
            let (shader_id, values, textures) = match &decl.body {
                crate::stage::builder::MaterialBody::Surface(Surface::Preview(preview)) => (
                    "UsdPreviewSurface".to_string(),
                    preview_values(*preview),
                    MaterialTextures::default(),
                ),
                crate::stage::builder::MaterialBody::Surface(Surface::Shader(target)) => {
                    if defs.is_none() {
                        defs = Some(load_defs()?);
                    }
                    let table = defs.as_deref().unwrap_or(&[]);
                    let def = find_def(table, target).ok_or_else(|| {
                        StudioError::new(format!(
                            "三维舞台：材质「{name}」的着色器「{target}」在 defs/*.sdr 里找不到定义\
                             （设 GEOM23_SHADER_DIR，或在案例目录下放 defs/）"
                        ))
                    })?;
                    (def.id.clone(), def_values(def), def_textures(def))
                }
                crate::stage::builder::MaterialBody::Imported { values, textures } => (
                    // 导入材质：`UsdPreviewSurface` 的 14 条输入直接给值，贴图走多通道槽位。
                    "UsdPreviewSurface".to_string(),
                    *values,
                    textures.clone(),
                ),
            };
            materials.push(Material {
                name: name.clone(),
                shader_id,
                values,
                textures,
            });
        }

        let mut entities: Vec<Entity> = Vec::with_capacity(data.meshes.len());
        for decl in &data.meshes {
            let material_name = decl.material.clone().ok_or_else(|| {
                StudioError::new(format!(
                    "三维舞台：网格「{}」没有绑定材质（actor.material.bind(..)）",
                    decl.name
                ))
            })?;
            let material = materials
                .iter()
                .find(|known| known.name == material_name)
                .ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：网格「{}」绑的材质「{material_name}」没有声明",
                        decl.name
                    ))
                })?;
            let rotation_deg = decl
                .rotation
                .as_ref()
                .and_then(|samples| samples.degrees.first().copied())
                .unwrap_or(0.0);
            entities.push(Entity {
                name: decl.name.clone(),
                mesh: decl.mesh.clone(),
                translation: decl.translation,
                material: material_name,
                values: material.values,
                textures: material.textures.clone(),
                rotation_samples: decl.rotation.clone(),
                rotation_deg,
                rotation_edit_deg: 0.0,
            });
        }

        if data.lights.is_empty() {
            return Err(StudioError::new(
                "三维舞台：至少需要一盏灯（stage.light(..)）",
            ));
        }
        let mut lights: Vec<LightItem> = Vec::with_capacity(data.lights.len());
        for decl in &data.lights {
            let light = decl.light;
            // 形状参数与公共输入校验（声明期报错，不静默兜底）。
            let finite_positive = |value: f64| value.is_finite() && value > 0.0;
            let shape_ok = match light.kind() {
                LightKind::Distant => light.angle_deg().is_finite() && light.angle_deg() >= 0.0,
                LightKind::Sphere | LightKind::Disk => finite_positive(light.radius()),
                LightKind::Rect => {
                    finite_positive(light.width()) && finite_positive(light.height())
                }
                LightKind::Cylinder => {
                    finite_positive(light.radius()) && finite_positive(light.height())
                }
                LightKind::Dome => true,
            };
            if !shape_ok {
                return Err(StudioError::new(format!(
                    "三维舞台：灯「{}」的形状参数非法（{:?}：半径/宽高/角直径要有限且满足范围）",
                    decl.name,
                    light.kind()
                )));
            }
            if !(light.intensity_value().is_finite() && light.exposure_value().is_finite()) {
                return Err(StudioError::new(format!(
                    "三维舞台：灯「{}」的强度或曝光不是有限数",
                    decl.name
                )));
            }
            let common = |position: Vec3, look_at: Vec3| LightItem {
                name: decl.name.clone(),
                kind: light.kind(),
                radius: light.radius(),
                width: light.width(),
                height: light.height(),
                angle_deg: light.angle_deg(),
                shaping: light.shaping_value(),
                color: light.color_value(),
                intensity: light.intensity_value(),
                exposure: light.exposure_value(),
                normalize: light.normalize_value(),
                diffuse: light.diffuse_value(),
                specular: light.specular_value(),
                position,
                look_at,
            };
            let item = if light.is_dome() {
                common(Vec3::ZERO, Vec3::ZERO)
            } else {
                let look_at = decl.look_at.ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：灯「{}」没设朝向（edit.look_at(目标点)）",
                        decl.name
                    ))
                })?;
                let item = common(decl.position, look_at);
                // 所有非穹顶灯都要求位置与照向点不重合（球光 / 面光的方向也由位置 → 照向点定义）。
                let _ = item.travel().ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：灯「{}」的位置与照向点重合，方向无定义",
                        decl.name
                    ))
                })?;
                item
            };
            lights.push(item);
        }
        if !lights.iter().any(|light| !light.is_dome()) {
            return Err(StudioError::new(
                "三维舞台：至少需要一盏非穹顶灯（穹顶灯只折环境项，不能单独担当主光）",
            ));
        }

        if data.cameras.is_empty() {
            return Err(StudioError::new("三维舞台：缺少相机（stage.camera(..)）"));
        }
        let mut cameras: Vec<CameraItem> = Vec::with_capacity(data.cameras.len());
        for camera_decl in &data.cameras {
            let look_at = camera_decl.look_at.ok_or_else(|| {
                StudioError::new(format!(
                    "三维舞台：相机「{}」没设朝向（camera.edit.look_at(目标点)）",
                    camera_decl.name
                ))
            })?;
            let camera = camera_decl.camera;
            if !(camera.fov_deg() > 0.0 && camera.fov_deg() < 180.0) {
                return Err(StudioError::new(format!(
                    "三维舞台：相机水平视场角要在 (0, 180) 度，读到 {}",
                    camera.fov_deg()
                )));
            }
            if !(camera.near() > 0.0 && camera.far() > camera.near()) {
                return Err(StudioError::new(format!(
                    "三维舞台：相机裁剪面要 0 < 近 < 远，读到 ({}, {})",
                    camera.near(),
                    camera.far()
                )));
            }
            if camera_decl.position.sub(look_at).length() <= 1.0e-9 {
                return Err(StudioError::new(format!(
                    "三维舞台：相机「{}」的位置与看向点重合",
                    camera_decl.name
                )));
            }
            cameras.push(CameraItem {
                name: camera_decl.name.clone(),
                fov_deg: camera.fov_deg(),
                near: camera.near(),
                far: camera.far(),
                position: camera_decl.position,
                look_at,
            });
        }
        let active_camera = match &data.active_camera {
            Some(name) => cameras
                .iter()
                .position(|camera| &camera.name == name)
                .ok_or_else(|| {
                    StudioError::new(format!(
                        "三维舞台：活动相机「{name}」没有声明（stage.camera(..)）"
                    ))
                })?,
            None => 0,
        };
        if let Some((start, end)) = data.time_range {
            if !(start.is_finite() && end.is_finite() && end >= start) {
                return Err(StudioError::new(format!(
                    "三维舞台：时间范围要 起 ≤ 止 且有限，读到 ({start}, {end})"
                )));
            }
        }

        Ok(Model {
            root: data.root.clone(),
            entities,
            materials,
            lights,
            cameras,
            active_camera,
            time_range: data.time_range,
            geometry_cache: Arc::new(Mutex::new(GeometryCache::default())),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::types::{Camera, Geom, Light};

    fn sample_stage() -> Stage {
        let stage = Stage::new("Scene");
        let ball = stage.mesh().generate("Ball", Geom::sphere(0.6));
        stage.material(
            "Metal",
            Preview::pbr(Color::new(0.86, 0.44, 0.3), 1.0, 0.28),
            None,
        );
        ball.material.bind("Metal");
        ball.edit.translate(-2.8, 0.0, 0.0);
        let key = stage.light(
            "Key",
            Light::distant(0.53)
                .color(Color::new(0.75, 0.95, 1.0))
                .intensity(3.2),
        );
        key.edit.translate(4.5, 6.0, 7.5);
        key.edit.look_at(Vec3::ZERO);
        let cam = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
        cam.edit.translate(0.0, 2.1, 11.3);
        cam.edit.look_at(Vec3::ZERO);
        stage
    }

    #[test]
    fn build_collects_entities_materials_lights_and_camera() {
        let model = sample_stage().build().expect("样例舞台可建");
        assert_eq!(model.root(), "Scene");
        assert_eq!(model.entities().len(), 1);
        let ball = &model.entities()[0];
        assert_eq!(ball.name(), "Ball");
        assert_eq!(ball.material(), "Metal");
        assert_eq!(ball.translation(), Vec3::new(-2.8, 0.0, 0.0));
        assert!(ball.vertex_count() > 0, "球网格真的生成了顶点");
        assert_eq!(model.materials().len(), 1);
        assert_eq!(model.materials()[0].shader_id(), "UsdPreviewSurface");
        assert!((model.materials()[0].values.metallic - 1.0).abs() < 1e-6);
        assert_eq!(model.lights().len(), 1);
        let key = &model.lights()[0];
        assert_eq!(key.name(), "Key");
        assert!((key.intensity() - 3.2).abs() < 1e-6);
        // 灯在 (4.5, 6.0, 7.5) 照向原点：指向光源的方向就是这个单位向量。
        let dir = key.to_light().expect("灯方向有定义");
        let len = (4.5f64 * 4.5 + 6.0 * 6.0 + 7.5 * 7.5).sqrt();
        assert!((dir.x - 4.5 / len).abs() < 1e-9);
        assert!((dir.y - 6.0 / len).abs() < 1e-9);
        let camera = model.camera().expect("有相机");
        assert_eq!(camera.name(), "Cam");
        assert!((camera.fov_deg() - 35.0).abs() < 1e-9);
        assert_eq!(camera.position(), Vec3::new(0.0, 2.1, 11.3));
    }

    #[test]
    fn preview_kinds_fold_to_preview_surface_values() {
        let stage = Stage::new("S");
        let ball = stage.mesh().generate("B", Geom::sphere(0.5));
        stage.material("L", Preview::lambert(Color::new(0.78, 0.75, 0.7)), None);
        stage.material("E", Preview::emissive(Color::new(0.25, 0.85, 1.0)), None);
        ball.material.bind("L");
        let light = stage.light("K", Light::distant(0.5));
        light.edit.translate(0.0, 1.0, 4.0);
        light.edit.look_at(Vec3::ZERO);
        let cam = stage.camera("C", Camera::perspective(35.0, 0.1, 100.0));
        cam.edit.translate(0.0, 0.0, 5.0);
        cam.edit.look_at(Vec3::ZERO);
        let model = stage.build().expect("可建");
        let lambert = model.materials().iter().find(|m| m.name() == "L").unwrap();
        assert!((lambert.values.metallic - 0.0).abs() < 1e-6);
        assert!((lambert.values.roughness - 1.0).abs() < 1e-6);
        assert_eq!(lambert.values.emissive, Color::BLACK);
        let emissive = model.materials().iter().find(|m| m.name() == "E").unwrap();
        assert_eq!(emissive.values.base_color, Color::BLACK);
        assert_eq!(emissive.values.emissive, Color::new(0.25, 0.85, 1.0));
        assert!((emissive.values.opacity - 1.0).abs() < 1e-6);
    }

    #[test]
    fn declaration_gaps_are_reported_at_build() {
        // 没绑材质。
        let stage = Stage::new("S");
        let _ = stage.mesh().generate("B", Geom::sphere(0.5));
        let light = stage.light("K", Light::distant(0.5));
        light.edit.translate(0.0, 1.0, 4.0);
        light.edit.look_at(Vec3::ZERO);
        let cam = stage.camera("C", Camera::perspective(35.0, 0.1, 100.0));
        cam.edit.translate(0.0, 0.0, 5.0);
        cam.edit.look_at(Vec3::ZERO);
        let error = stage.build().expect_err("缺材质绑定要报错");
        assert!(
            error.message().contains("没有绑定材质"),
            "{}",
            error.message()
        );

        // 半径非法（声明期不崩，build 报）。
        let bad = Stage::new("S");
        let _ = bad.mesh().generate("B", Geom::sphere(-1.0));
        let error = bad.build().expect_err("负半径要报错");
        assert!(
            error.message().contains("生成球网格"),
            "{}",
            error.message()
        );

        // 位移不支持。
        let displaced = sample_stage();
        displaced.material(
            "D",
            Preview::lambert(Color::WHITE),
            Some(crate::stage::Displacement),
        );
        let error = displaced.build().expect_err("位移要报错");
        assert!(
            error.message().contains("不支持置换"),
            "{}",
            error.message()
        );

        // 着色器定义找不到。
        let missing = sample_stage();
        missing.material("Ghost", "07_definitely_missing.frag", None);
        let error = missing.build().expect_err("找不到定义要报错");
        assert!(
            error.message().contains("找不到定义"),
            "{}",
            error.message()
        );

        // 缺灯 / 缺相机 / 相机没朝向。
        let no_light = Stage::new("S");
        let ball = no_light.mesh().generate("B", Geom::sphere(0.5));
        no_light.material("M", Preview::lambert(Color::WHITE), None);
        ball.material.bind("M");
        let error = no_light.build().expect_err("缺灯要报错");
        assert!(
            error.message().contains("至少需要一盏灯"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn textured_cube_stage_animates_rotation_switches_camera_and_marks_dome_light() {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
        cube.ops.subdivide(4);
        stage.material("Logo", Preview::lambert(Color::WHITE), None);
        cube.material.bind("Logo");
        cube.edit.rotate_y_samples(
            &[0.0, 72.0, 144.0, 216.0, 288.0],
            &[0.0, 90.0, 180.0, 270.0, 360.0],
        );

        let key = stage.light("Key", Light::distant(0.53));
        key.edit.translate(4.5, 9.0, 7.5);
        key.edit.look_at(Vec3::ZERO);
        let dome = stage.light("Dome", Light::dome());
        assert!(Light::dome().is_dome(), "穹顶灯应可识别");
        assert!(!Light::distant(0.5).is_dome(), "平行光不是穹顶灯");
        let _ = &dome;

        let cam = stage.camera("Cam", Camera::perspective(28.0, 0.1, 1000.0));
        cam.edit.translate(3.6, 3.4, 6.6);
        cam.edit.look_at(Vec3::ZERO);
        let close = stage.camera("Close", Camera::perspective(50.0, 0.1, 1000.0));
        close.edit.translate(1.2, 1.8, 2.4);
        close.edit.look_at(Vec3::ZERO);
        stage.active_camera("Close");
        stage.time_range(0.0, 288.0);

        let mut model = stage.build().expect("动画舞台可建");
        assert_eq!(model.cameras().len(), 2, "两台机位都要保留");
        assert_eq!(model.camera().expect("有活动相机").name(), "Close");
        assert!((model.camera().unwrap().fov_deg() - 50.0).abs() < 1e-9);
        assert_eq!(model.lights().len(), 2, "平行光 + 穹顶灯");
        let key = model.lights().iter().find(|l| !l.is_dome()).expect("主光");
        let dome = model.lights().iter().find(|l| l.is_dome()).expect("穹顶灯");
        assert!(key.to_light().is_some(), "平行光给方向");
        assert!(dome.to_light().is_none(), "穹顶灯不出平行光方向");
        assert!(model.has_animation());
        assert_eq!(model.time_range(), Some((0.0, 288.0)));
        assert_eq!(model.animation_range(), Some((0.0, 288.0)));
        assert_eq!(model.entities()[0].rotation_deg(), 0.0);

        model.apply_frame(36.0);
        assert!(
            (model.entities()[0].rotation_deg() - 45.0).abs() < 1e-9,
            "半格线性插值"
        );
        model.apply_frame(288.0);
        assert!(
            (model.entities()[0].rotation_deg() - 360.0).abs() < 1e-9,
            "末帧 360°"
        );
        model.apply_frame(400.0);
        assert!(
            (model.entities()[0].rotation_deg() - 360.0).abs() < 1e-9,
            "帧外取端点"
        );
    }
}
