//! 命中测试契约（Stable）。
//!
//! 2D 与 3D 共用一套返回结构：射线或点进去，命中列表出来。

use crate::base::{Point2D, Ray3D};

/// 命中查询的输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RayOrPoint {
    /// 2D 画布内的点。
    Point(Point2D),
    /// 3D 视口内的射线。
    Ray(Ray3D),
}

/// 命中层过滤。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitFilter {
    /// 只命中工具层（Overlay、gizmo）。
    ToolLayer,
    /// 只命中场景层（图元、几何）。
    SceneLayer,
}

/// 实例标识，由实现方分配、跨帧稳定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InstanceId(pub u64);

/// 一条命中结果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// 命中实例。
    pub instance_id: InstanceId,
    /// 深度：2D 为层内 z，3D 为沿射线距离。
    pub depth: f64,
    /// 命中处的 uv / 局部参数。
    pub uv: Point2D,
    /// 图层自定义载荷（工具私有，契约不解释）。
    pub extra: u64,
}

/// 命中测试。
pub trait HitTest {
    /// 按 `filter` 返回按 `depth` 升序的命中列表。
    fn hit(&self, at: RayOrPoint, filter: HitFilter) -> Vec<Hit>;
}
