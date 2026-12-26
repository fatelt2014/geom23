//! 动画通道契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 只覆盖「取某时刻的值」；骨骼、IK、约束留在 `geom23_3d`。

use crate::base::{Color4, Quat};

/// 通道值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChannelValue {
    /// 标量（opacity、fov 等）。
    Scalar(f64),
    /// 三维向量（位置、缩放、欧拉角，角度制见 §2.2）。
    Vec3([f64; 3]),
    /// 四元数 (w, x, y, z)，Hamilton（§2.2）。
    Quat(Quat),
    /// 颜色，线性 RGBA 非预乘（§2.3）。
    Color(Color4),
}

/// 时间区间，秒（§2.5）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeRange {
    /// 起点。
    pub start: f64,
    /// 终点。
    pub end: f64,
}

/// 一条可采样轨道。
pub trait TrackSource {
    /// 在 `time` 处求值；区间外返回 `None`（是否外插由实现方策略决定）。
    fn sample(&self, time: f64) -> Option<ChannelValue>;

    /// 是否可编辑；只读轨道（导入、烘焙结果）返回 `false`。
    fn editable(&self) -> bool;
}
