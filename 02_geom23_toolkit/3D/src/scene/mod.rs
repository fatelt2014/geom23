// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景树（USD 适配层）。真值在 `geom23-usd` 的 `Stage`，本模块只做 3D toolkit 侧入口。
//! 参数和返回：`Stage` / `Node` / `NodeKind` / `Xform` / `XformOp` / `Purpose` / `Visibility` 等
//! 直接来自 `geom23_usd`；`hierarchy` 与 `visibility` 是薄封装。
//! 一般用法：`use geom23_3d::scene::{Stage, Node, NodeKind};`——字段与语义见
//! `00_doc/00_必读/03_geom23 USD 规范.md`（§4 场景树 / §5 变换树 / §6 可见性）。
//! 用在案例：暂无（模块五接入）。
//!
//! 依据：《03_geom23 USD 规范》§3–§6 / §13；三棵树与方向契约一律 USD 原生定义，不自造语义。

/// 重新导出 USD 场景数据层，供上层直接使用（唯一真值）。
pub use geom23_usd;

pub use geom23_usd::{
    Animated, AssetPath, Binding, CameraAsset, CameraId, ColorLinear, ColorLinearA, Diagnostic,
    Diagnostics, DrawScene, ForwardCache, Interp, Interpolation, Kind, Lens, LightAsset,
    LightId, LightKind, LightParams, MaterialId, MeshId, Node, NodeId, NodeKind, Orientation,
    Point3, Projection, Purpose, Resolved, Role, ScenePath, Severity, Shaping, Stage, StageMeta,
    Surface, TextureId, Token, UpAxis, Vector3, Visibility, Xform, XformOp, XformOpKind,
};

pub mod envmap;
pub mod hierarchy;
pub mod node;
pub mod visibility;

pub use hierarchy::{
    ancestors, children, depth, is_ancestor, world_matrices,
};
pub use visibility::{effective_visible, is_visible};
