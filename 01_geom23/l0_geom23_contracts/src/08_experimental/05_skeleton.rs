//! 骨骼契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：对齐 `UsdSkel`；蒙皮求值与 IK 留在 `geom23_3d`，契约只交换层级、姿态与权重口径。

use crate::space::AffineTransform;

/// 关节标识，`Skeleton::joints` 的下标语义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JointId(pub u32);

/// 一个关节。
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    /// 名字（对齐 UsdSkel 的 joint 名）。
    pub name: String,
    /// 父关节；根为 `None`。
    pub parent: Option<JointId>,
    /// 绑定姿态，行向量左乘（§2.2）。
    pub rest: AffineTransform,
}

/// 骨架层级。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    /// 关节表，`JointId(i)` 即下标 `i`。
    pub joints: Vec<Joint>,
}

/// 单个顶点影响。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkelInfluence {
    /// 关节。
    pub joint: JointId,
    /// 权重，同顶点权重和归一到 1。
    pub weight: f32,
}

/// 蒙皮绑定：每顶点固定影响数，便于 GPU 定长布局。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkelBinding {
    /// 每顶点影响数（UsdSkel 常用 4 / 8）。
    pub influences_per_vertex: u8,
}

/// 求值后的关节矩阵来源。
pub trait SkelDeformer {
    /// 关节矩阵表，长度等于 `Skeleton::joints`。
    fn joint_matrices(&self) -> &[AffineTransform];
}
