// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §11 相机：`Lens` / `Projection` / `CameraAsset`。
//! 参数和返回：`Lens` 的真相是焦距 + 片基，FOV 是派生量（`fov_y_rad` / `fov_x_rad`）。
//! 一般用法：局部轴：视线 −Z、上 +Y、右 +X（与 USD 一致，禁止照抄 glTF）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§11（11.1–11.3）、§18 相机对照。

use crate::types::{ScenePath, Xform};

// `Lens` 与镜头默认常量已下沉到 `geom23-core::math`：渲染侧（`geom23-render`）
// 不依赖 `geom23-usd`，却同样要以焦距 + 片基为唯一视场真值（§11.1）。
// 这里原样再导出，`geom23_usd::camera::Lens` / `geom23_usd::Lens` 及各常量路径不变，
// usd_io、3D、demo 等既有 import 无需改动。
pub use geom23_core::math::{
    DEFAULT_CLIPPING, DEFAULT_FOCAL_LENGTH, DEFAULT_H_APERTURE, DEFAULT_V_APERTURE, Lens,
};

/// 投影类型。USD: `projection`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

/// 相机资产。局部轴：视线 −Z、上 +Y、右 +X（与 USD 一致，禁止照抄 glTF）。
#[derive(Clone, Debug, PartialEq)]
pub struct CameraAsset {
    /// 稳定路径。
    pub path: ScenePath,
    /// 位姿。USD 相机局部轴：视线 −Z、上 +Y、右 +X；视图矩阵 = 世界矩阵的逆。
    pub xform: Xform,
    /// 镜头。
    pub lens: Lens,
    /// 近/远裁剪面，米。默认 (0.1, 1000)。
    pub clipping: (f32, f32),
    /// 投影类型。
    pub projection: Projection,
}

impl CameraAsset {
    pub fn new(path: ScenePath, xform: Xform) -> Self {
        Self {
            path,
            xform,
            lens: Lens::default(),
            clipping: DEFAULT_CLIPPING,
            projection: Projection::Perspective,
        }
    }
}
