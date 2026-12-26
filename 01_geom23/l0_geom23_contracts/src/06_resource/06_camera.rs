//! 相机契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 遵循 §2.1：相机看向 −Z、+Y 上、+X 右，水平视场角、角度制。
//! 参数与 `UsdGeomCamera` 的可写项一一对应，避免第二套语义。

/// 投影类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    /// 透视。
    Perspective,
    /// 正交。
    Orthographic,
}

/// 相机参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraParams {
    /// 投影类型。
    pub projection: Projection,
    /// 水平视场角，角度制。
    pub horizontal_fov_deg: f64,
    /// 近 / 远裁剪面，场景单位。
    pub clipping_range: (f64, f64),
    /// 对焦距离，场景单位。
    pub focus_distance: f64,
    /// 光圈 f 值；0 表示不启用景深。
    pub f_stop: f64,
}
