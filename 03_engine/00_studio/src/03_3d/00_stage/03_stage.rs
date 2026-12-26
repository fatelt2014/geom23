// 代码风格鸿蒙化
// USD 未涉及：舞台构造器只做声明收集（网格 / 材质 / 灯 / 相机 + 位姿），不读写 USD；导出在 `06_usd.rs`。
//! 三维舞台构造器（`Stage::new(..).mesh().generate(..)` / `.material(..)` / `.light(..)` / `.camera(..)`
//! 与 V2 案例写法同形）：只收集声明，不产像素；`Stage::build` 落成不可变
//! [`Model`](crate::stage::Model)。
//!
//! 句柄可随意传着改（`actor.material.bind(..)` / `.edit.translate(..)` / `.edit.look_at(..)`）；
//! 声明期的错误（半径非法、同名材质、未绑材质、缺灯缺相机……）全部攒到 `build` 时以
//! [`StudioError`] 一次报出，不在声明期崩溃、不静默补默认。

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use geom23_contracts::mesh::Mesh;
use geom23_mesh::plane::{build as build_plane, PlaneSpec};
use geom23_mesh::sphere::{build as build_sphere, SphereSpec};

use crate::stage::model::{MaterialTextures, MaterialValues};
use crate::stage::types::{Camera, Displacement, Geom, Light, Surface, Vec3, Vec3Ops};

/// 绕 Y 轴旋转关键帧（`edit.rotate_y_samples(&times, &degrees)`）：时间码（帧）与角度（度）
/// 一一对应；`Model` 按帧线性插值，帧外取端点值。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RotationSamples {
    /// 时间码（帧，升序）。
    pub times: Vec<f64>,
    /// 绕 +Y 轴的角度（度，右手定则）。
    pub degrees: Vec<f64>,
}

/// 一条网格声明（生成好的局部网格 + 平移 + 材质名 + 旋转关键帧）。
pub(crate) struct MeshDecl {
    /// 网格名（USD prim 名）。
    pub name: String,
    /// 局部网格（球心 / 体心在原点）。
    pub mesh: Mesh,
    /// 世界平移（米）。
    pub translation: Vec3,
    /// 绑定的材质名（`build` 时必须已声明）。
    pub material: Option<String>,
    /// 绕 Y 轴旋转关键帧（`None` = 静态）。
    pub rotation: Option<RotationSamples>,
}

/// 一条材质声明的写法：预览 / 着色器定义（`Surface`），或导入装配直接给出的参数 + 贴图表
/// （外部模型自带 PBR 材质，不经 `.sdr` 定义）。
pub(crate) enum MaterialBody {
    /// `stage.material(名, 表面, ..)` 的写法（预览或 `.sdr` 定义 id / 产物路径）。
    Surface(Surface),
    /// 导入装配的写法：数值参数 + 多通道贴图路径表（贴图路径相对仓库根）。
    Imported {
        /// 折好的材质数值参数。
        values: MaterialValues,
        /// 多通道贴图路径表。
        textures: MaterialTextures,
    },
}

/// 一条材质声明（名字 + 写法）。
pub(crate) struct MaterialDecl {
    /// 材质名（唯一）。
    pub name: String,
    /// 材质写法。
    pub body: MaterialBody,
}

/// 一盏灯的声明。
pub(crate) struct LightDecl {
    /// 灯名。
    pub name: String,
    /// 灯的色调 / 强度 / 角半径。
    pub light: Light,
    /// 世界位置（米）。
    pub position: Vec3,
    /// 照向的点（`None` = 没声明，`build` 报错）。
    pub look_at: Option<Vec3>,
}

/// 相机的声明。
pub(crate) struct CameraDecl {
    /// 相机名。
    pub name: String,
    /// 镜头参数。
    pub camera: Camera,
    /// 世界位置（米）。
    pub position: Vec3,
    /// 看向的点（`None` = 没声明，`build` 报错）。
    pub look_at: Option<Vec3>,
}

/// 舞台构造器内部状态。
#[derive(Default)]
pub(crate) struct StageData {
    /// 根 prim 名（`/名`）。
    pub root: String,
    /// 网格清单。
    pub meshes: Vec<MeshDecl>,
    /// 材质清单（名 + 写法；声明顺序保留）。
    pub materials: Vec<MaterialDecl>,
    /// 灯清单。
    pub lights: Vec<LightDecl>,
    /// 相机清单（可声明多台，`active_camera` 选活动机位；没选时第一台当活动机位）。
    pub cameras: Vec<CameraDecl>,
    /// 活动相机名（`stage.active_camera("Cam")`）。
    pub active_camera: Option<String>,
    /// 舞台时间范围（帧，`stage.time_range(起, 止)`；导出 USD 的 `startTimeCode/endTimeCode`）。
    pub time_range: Option<(f64, f64)>,
    /// 声明期攒下的错误（`build` 时统一报）。
    pub errors: Vec<String>,
}

/// 三维舞台构造器（`let stage = Stage::new("Scene");`——不需要 `mut`，内部共享）。
#[derive(Clone)]
pub struct Stage {
    pub(crate) inner: Rc<RefCell<StageData>>,
}

impl Stage {
    /// 新建空舞台：根 prim 名 `root`（导出 USD 时落在 `/<root>`）。
    #[must_use]
    pub fn new(root: impl Into<String>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(StageData {
                root: root.into(),
                ..StageData::default()
            })),
        }
    }

    /// 根 prim 名。
    #[must_use]
    pub fn root(&self) -> String {
        self.inner.borrow().root.clone()
    }

    /// 网格入口（`stage.mesh().generate(名, Geom::sphere(半径))`）。
    #[must_use]
    pub fn mesh(&self) -> Meshes {
        Meshes {
            stage: self.clone(),
        }
    }

    /// 声明一份材质：`surface` 可以是内置 [`Preview`](crate::stage::Preview) 或着色器写法
    /// （产物路径 / 定义 id，参数来自 `defs/*.sdr`）；`displacement` 只为与 V2 签名对齐，
    /// 传 `Some(..)` 会在 `build` 时显式报「不支持置换」。
    pub fn material(
        &self,
        name: &str,
        surface: impl Into<Surface>,
        displacement: Option<Displacement>,
    ) {
        let mut data = self.inner.borrow_mut();
        if displacement.is_some() {
            data.errors.push(format!(
                "三维舞台：材质「{name}」声明了位移（displacement），V3 引擎不支持置换"
            ));
        }
        if data.materials.iter().any(|known| known.name == name) {
            data.errors
                .push(format!("三维舞台：材质名「{name}」重复声明"));
            return;
        }
        data.materials.push(MaterialDecl {
            name: name.to_string(),
            body: MaterialBody::Surface(surface.into()),
        });
    }

    /// 导入装配用：直接登记一份「数值 + 贴图表」的材质（不经 `.sdr` 定义；同名报声明错误）。
    ///
    /// 只供 `Stage::import`（`07_import.rs`）调用，案例侧不直接用它——案例只说 `stage.import(..)`。
    pub(crate) fn material_imported(
        &self,
        name: &str,
        values: MaterialValues,
        textures: MaterialTextures,
    ) {
        let mut data = self.inner.borrow_mut();
        if data.materials.iter().any(|known| known.name == name) {
            data.errors
                .push(format!("三维舞台：材质名「{name}」重复声明"));
            return;
        }
        data.materials.push(MaterialDecl {
            name: name.to_string(),
            body: MaterialBody::Imported { values, textures },
        });
    }

    /// 声明一盏灯（UsdLux 六种：`Light::distant(角直径°) / sphere(半径) / rect(宽, 高) / disk(半径) /
    /// cylinder(半径, 高) / dome()`，再 `.color(..).intensity(..).shaping(..)`），位置 / 朝向用 `.edit` 摆。
    #[must_use]
    pub fn light(&self, name: &str, light: Light) -> LightActor {
        let mut data = self.inner.borrow_mut();
        let index = data.lights.len();
        data.lights.push(LightDecl {
            name: name.to_string(),
            light,
            position: Vec3::ZERO,
            look_at: None,
        });
        LightActor {
            edit: Edit {
                stage: self.clone(),
                slot: Slot::Light(index),
            },
        }
    }

    /// 声明相机（`Camera::perspective(视场角°, 近, 远)`；可声明多台，用 [`active_camera`](Self::active_camera)
    /// 选活动机位，没选时第一台当活动机位）。
    #[must_use]
    pub fn camera(&self, name: &str, camera: Camera) -> CameraActor {
        let mut data = self.inner.borrow_mut();
        let index = data.cameras.len();
        data.cameras.push(CameraDecl {
            name: name.to_string(),
            camera,
            position: Vec3::ZERO,
            look_at: None,
        });
        CameraActor {
            edit: Edit {
                stage: self.clone(),
                slot: Slot::Camera(index),
            },
        }
    }

    /// 选活动相机（`stage.active_camera("Cam")`；名字找不到时 `build` 报错）。
    pub fn active_camera(&self, name: &str) {
        self.inner.borrow_mut().active_camera = Some(name.to_string());
    }

    /// 声明舞台时间范围（帧）：`(起, 止)`（`stage.time_range(0.0, 288.0)`）。
    pub fn time_range(&self, start: f64, end: f64) {
        self.inner.borrow_mut().time_range = Some((start, end));
    }

    /// 只读借用舞台声明（`build` 用）。
    pub(crate) fn data(&self) -> Ref<'_, StageData> {
        self.inner.borrow()
    }
}

/// 网格入口（`stage.mesh()` 的返回值）。
pub struct Meshes {
    stage: Stage,
}

impl Meshes {
    /// 按 [`Geom`] 生成网格（球：`geom23_mesh::sphere::build`，32 段 × 16 环 UV 球；立方体：
    /// `geom23_mesh::textured_cube::build`，硬边 UV 立方体；平面：`geom23_mesh::plane::build`，
    /// XZ 平面上的 `2 × half_size` 见方网格，法线 +Y），登记到舞台并返回句柄
    /// （`.material.bind(材质名)` / `.edit.translate(x, y, z)`）。
    ///
    /// 参数非法时不当场崩：记进声明错误表，`Stage::build` 时以 `StudioError` 报出。
    #[must_use]
    pub fn generate(&self, name: &str, geom: Geom) -> MeshActor {
        let built = match geom {
            Geom::Sphere { radius } => build_sphere(&SphereSpec {
                radius,
                ..SphereSpec::default()
            })
            .map_err(|error| format!("三维舞台：生成球网格「{name}」失败：{error}")),
            Geom::Cube { size } => geom23_mesh::textured_cube::build(size)
                .map_err(|error| format!("三维舞台：生成立方体网格「{name}」失败：{error}")),
            Geom::Plane { half_size, cells } => {
                let segments = cells.max(1);
                build_plane(&PlaneSpec {
                    width: 2.0 * half_size,
                    depth: 2.0 * half_size,
                    segments: [segments, segments],
                })
                .map_err(|error| format!("三维舞台：生成平面网格「{name}」失败：{error}"))
            }
        };
        let mut data = self.stage.inner.borrow_mut();
        let mesh = match built {
            Ok(mesh) => mesh,
            Err(message) => {
                data.errors.push(message);
                Mesh::default()
            }
        };
        let index = data.meshes.len();
        data.meshes.push(MeshDecl {
            name: name.to_string(),
            mesh,
            translation: Vec3::ZERO,
            material: None,
            rotation: None,
        });
        drop(data);
        MeshActor {
            material: MaterialBind {
                stage: self.stage.clone(),
                index,
            },
            ops: MeshOps {
                stage: self.stage.clone(),
                index,
            },
            edit: Edit {
                stage: self.stage.clone(),
                slot: Slot::Mesh(index),
            },
        }
    }
}

impl Meshes {
    /// 直接登记一份契约网格（例如 `geom23_viz` 映射出的显示网格）：网格自带
    /// `primvars:displayColor`（`Vertex` 插值，color4f）时，渲染时把它按顶点插值后乘到材质基色上
    /// （材质基色白 = 原样出顶点色）。其余写法与 [`Self::generate`] 同（`.material.bind(..)` / `.edit.`）。
    #[must_use]
    pub fn from_mesh(&self, name: &str, mesh: Mesh) -> MeshActor {
        let mut data = self.stage.inner.borrow_mut();
        let index = data.meshes.len();
        data.meshes.push(MeshDecl {
            name: name.to_string(),
            mesh,
            translation: Vec3::ZERO,
            material: None,
            rotation: None,
        });
        drop(data);
        MeshActor {
            material: MaterialBind {
                stage: self.stage.clone(),
                index,
            },
            ops: MeshOps {
                stage: self.stage.clone(),
                index,
            },
            edit: Edit {
                stage: self.stage.clone(),
                slot: Slot::Mesh(index),
            },
        }
    }
}

/// 句柄指向舞台里的哪张表。
#[derive(Clone, Copy)]
enum Slot {
    Mesh(usize),
    Light(usize),
    Camera(usize),
}

/// 网格句柄：`actor.material.bind("Logo")` + `actor.edit.translate(..)` / `actor.ops.subdivide(..)`。
#[derive(Clone)]
pub struct MeshActor {
    /// 材质绑定位。
    pub material: MaterialBind,
    /// 网格运算位（细分等）。
    pub ops: MeshOps,
    /// 位姿编辑位。
    pub edit: Edit,
}

/// 网格运算位（`actor.ops.subdivide(格数)`）：面内网格细分，保 UV 与法线。
#[derive(Clone)]
pub struct MeshOps {
    stage: Stage,
    index: usize,
}

impl MeshOps {
    /// 把每面切成 `cells × cells` 格（如 `Geom::cube` 6 面 × `cells²` 格 → 三角数 = 12 × cells²）；
    /// `cells ≤ 1` 不变。失败记进声明错误表，`Stage::build` 报出。
    pub fn subdivide(&self, cells: u32) {
        let mut data = self.stage.inner.borrow_mut();
        let index = self.index;
        let result = geom23_mesh::grid::subdivide_grid(&data.meshes[index].mesh, cells);
        match result {
            Ok(mesh) => data.meshes[index].mesh = mesh,
            Err(error) => {
                let name = data.meshes[index].name.clone();
                data.errors
                    .push(format!("三维舞台：细分网格「{name}」失败：{error}"));
            }
        }
    }
}

/// 材质绑定位（`actor.material.bind(名)`）。
#[derive(Clone)]
pub struct MaterialBind {
    stage: Stage,
    index: usize,
}

impl MaterialBind {
    /// 绑定舞台里已声明的材质名（`build` 时找不到会报错）。
    pub fn bind(&self, material: impl Into<String>) {
        let mut data = self.stage.inner.borrow_mut();
        data.meshes[self.index].material = Some(material.into());
    }
}

/// 灯句柄。
#[derive(Clone)]
pub struct LightActor {
    /// 位姿编辑位。
    pub edit: Edit,
}

/// 相机句柄。
#[derive(Clone)]
pub struct CameraActor {
    /// 位姿编辑位。
    pub edit: Edit,
}

/// 位姿编辑位（网格 / 灯 / 相机共用）：`translate(x, y, z)` / `look_at(目标点)`。
#[derive(Clone)]
pub struct Edit {
    stage: Stage,
    slot: Slot,
}

impl Edit {
    /// 设置世界位置（米；Y 上）。重复调用取最后一次。
    pub fn translate(&self, x: f64, y: f64, z: f64) -> &Self {
        let position = Vec3::new(x, y, z);
        let mut data = self.stage.inner.borrow_mut();
        match self.slot {
            Slot::Mesh(index) => data.meshes[index].translation = position,
            Slot::Light(index) => data.lights[index].position = position,
            Slot::Camera(index) => data.cameras[index].position = position,
        }
        self
    }

    /// 设置看向的目标点（灯 / 相机用；网格没有朝向，调用无效果）。
    pub fn look_at(&self, target: Vec3) -> &Self {
        let mut data = self.stage.inner.borrow_mut();
        match self.slot {
            Slot::Mesh(_) => {}
            Slot::Light(index) => data.lights[index].look_at = Some(target),
            Slot::Camera(index) => data.cameras[index].look_at = Some(target),
        }
        self
    }

    /// 声明绕 Y 轴旋转关键帧（`rotate_y_samples(&times, &degrees)`）：`times` 是时间码（帧）、
    /// `degrees` 是绕 +Y 轴角度（度，右手定则），两表等长且时间严格递增；只对网格有效
    /// （灯 / 相机调用无效果）。形状不合法时记进声明错误表，`Stage::build` 报出。
    pub fn rotate_y_samples(&self, times: &[f64], degrees: &[f64]) -> &Self {
        let Slot::Mesh(index) = self.slot else {
            return self;
        };
        let mut data = self.stage.inner.borrow_mut();
        let name = data.meshes[index].name.clone();
        if times.len() != degrees.len() || times.is_empty() {
            data.errors.push(format!(
                "三维舞台：网格「{name}」的旋转关键帧时间码与角度张数不一致或为空"
            ));
            return self;
        }
        let monotonic = times.iter().all(|value| value.is_finite())
            && times.windows(2).all(|pair| pair[1] > pair[0])
            && degrees.iter().all(|value| value.is_finite());
        if !monotonic {
            data.errors.push(format!(
                "三维舞台：网格「{name}」的旋转关键帧要求时间码有限且严格递增、角度有限"
            ));
            return self;
        }
        data.meshes[index].rotation = Some(RotationSamples {
            times: times.to_vec(),
            degrees: degrees.to_vec(),
        });
        self
    }
}
