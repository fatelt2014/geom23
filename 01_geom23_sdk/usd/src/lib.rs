// USD 符合性待核：未过契约 §21 三闸
//! 是什么：geom23 的场景数据层（crate `geom23-usd`）——按《03_geom23 USD 规范》
//! （`00_doc/00_必读/03_geom23 USD 规范.md`，v5.2）自研的 USD 语义数据模型。
//! 参数和返回：无导出函数；对外是 `types` / `usd` / `stage` / `geom` / `material` / `binding` /
//! `light` / `camera` / `render` / `diag` / `limits` / `eval` / `bag` / `composition` /
//! `instancing` / `time` 十六个模块。
//! 一般用法：`Stage` 是场景唯一真值；渲染器只吃由 `Stage::evaluate` 单向派生的 `DrawScene`。
//! 用在案例：暂无（模块五接入）。
//!
//! 规范依据（逐章对应）：
//! - §1–§2 基础类型与值容器 → `types`
//! - §3–§6 舞台、场景树、变换树、可见性/用途 → `stage`（xformOpOrder 在 `types::Xform`）
//! - §7 几何 → `geom`
//! - §8 材质节点树 → `material`
//! - §9 绑定 → `binding`
//! - §10 光 → `light`
//! - §11 相机 → `camera`
//! - §12 出图 → `render`
//! - §13 场景根 → `stage::Stage`
//! - §14 诊断 → `diag`
//! - §15–§16 装配态与求值顺序 → `eval`
//! - §17 不变式 → 各模块 `validate` + `tests/acceptance.rs`
//! - §18 属性对照 → `usd`（USD 词汇表）+ 各结构注释
//! - §20 保留清单 → `bag`
//! - §21 组合与层 → `composition`
//! - §22 实例与集合 → `instancing`
//! - §23 时间与烘焙 / §24 边界与并置文件 → `time`
//! - §25 安全性检查（`Limits`、零执行）→ `limits`
//!
//! 实现约定：
//! - **语义层一切以 USD 为准**：三棵树（场景树 / 变换树 / 材质节点树）与方向契约
//!   （相机局部 −Z 前 +Y 上 +X 右、灯沿局部 −Z 发射、`xformOpOrder` 逐 op 采样、
//!   `rotateXYZ = Rz·Ry·Rx`、法线 `(M⁻¹)ᵀ`）全部使用 USD 原生定义与 token，不自造语义。
//! - 本 crate 只做数据与求值，不解析 `usda`、不读写文件、不链接 libusd（§25.2.1）。
//! - 零第三方依赖：只依赖 `geom23-core`。

#![forbid(unsafe_code)]

pub mod bag;
pub mod binding;
pub mod camera;
pub mod composition;
pub mod diag;
pub mod eval;
pub mod geom;
pub mod instancing;
pub mod light;
pub mod limits;
pub mod material;
pub mod render;
pub mod stage;
pub mod time;
pub mod types;
pub mod usd;

pub use bag::{
    ApiSchema, Bag, Meta, TypeName, UnknownAttr, UnknownValue, BAG_MAX_ARRAY_LEN, BAG_MAX_BYTES,
    BAG_MAX_PROPS_PER_PRIM,
};
pub use binding::{resolve_binding, Binding};
pub use camera::{CameraAsset, Lens, Projection};
pub use composition::{Arc, ArcKind, Layer, LayerOffset, Provenance};
pub use diag::{Diagnostic, Diagnostics, Severity};
pub use eval::{
    evaluate_stage, fold_surface, ggx_alpha, BuildContext, Camera, DrawItem, DrawScene, EnvBinding,
    GpuLight, SurfaceConst,
};
pub use geom::{
    Bounds3, ElementType, MeshAsset, Orientation, Primvar, PrimvarValues, Subdivision, Subset,
    Topology,
};
pub use instancing::{Collection, CollectionRef, Instancer, Instancing, PROTOTYPES_ROOT};
pub use light::{
    LightAsset, LightKind, LightParams, Shaping, DEFAULT_LIGHT_DIFFUSE, DEFAULT_LIGHT_SPECULAR,
    LIGHT_INTENSITY_SCALE,
};
pub use limits::Limits;
pub use material::{
    Channel, ColorSpace, ImageRef, MaterialAsset, ShadingContext, Source, Surface, TextureAsset,
    WrapMode, UvTransform,
};
pub use geom23_core::math::{Vec2, Vec3};
pub use render::RenderSettings;
pub use stage::{
    ForwardCache, Node, NodeKind, Resolved, Stage, StageMeta, XformCache, GROUP_ASSETS,
    GROUP_CAMERAS, GROUP_LIGHTS, GROUP_LOOKS, GROUP_RENDER, ROOT_PRIM,
};
pub use time::{
    wave_sample_step, BakePolicy, EditMode, ElemKind, NavState, Pick, Sidecar, Tool,
    SAMPLES_PER_PERIOD,
};
pub use types::{
    is_valid_segment, Animated, AssetPath, CameraId, ColorLinear, ColorLinearA, InstancerId,
    Interp, Interpolation, Kind, LayerId, Lerp, LightId, MaterialId, MeshId, NodeId, Normal3,
    Point3, Purpose, Role, ScenePath, ScenePathError, TexCoord2, TextureId, Token, UpAxis,
    Vector3, Visibility, Xform, XformOp, XformOpKind, RESET_XFORM_STACK,
};
