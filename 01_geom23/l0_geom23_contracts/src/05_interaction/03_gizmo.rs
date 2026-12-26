//! 操纵器契约（Provisional，`00_doc/00_契约.md` §6 交互与文档）。
//!
//! 要点：平移 / 旋转 / 缩放操纵器接口，作为 Overlay 图层挂载。
//! 只产出「本帧增量」，由调用方合成成 `edit::Command` 落到选择集上。

use crate::base::Point2D;
use crate::space::AffineTransform;

/// 操纵器种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoKind {
    /// 平移。
    Translate,
    /// 旋转。
    Rotate,
    /// 缩放。
    Scale,
}

/// 受约束的轴。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoAxis {
    /// X 轴。
    X,
    /// Y 轴。
    Y,
    /// Z 轴。
    Z,
    /// 屏幕平面内自由拖动。
    Screen,
    /// 各向同性。
    Uniform,
}

/// 一次拖动的相位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GizmoDrag {
    /// 开始拖动，锁定轴。
    Start {
        /// 轴。
        axis: GizmoAxis,
        /// 起始点，逻辑单位、Y 向下。
        at: Point2D,
    },
    /// 拖动中。
    Update {
        /// 当前点。
        at: Point2D,
    },
    /// 结束。
    End {
        /// 是否取消（Esc / 焦点丢失）；取消则不产生增量。
        cancelled: bool,
    },
}

/// 操纵器。
pub trait Gizmo {
    /// 种类。
    fn kind(&self) -> GizmoKind;

    /// 吃一个拖动相位。
    fn drag(&mut self, phase: GizmoDrag);

    /// 本帧增量，行向量左乘（§2.2）；未拖动或无增量返回 `None`。
    fn delta(&self) -> Option<AffineTransform>;

    /// 归零，拖动结束后由宿主调用。
    fn reset(&mut self);

    /// 当前受约束轴。
    fn active_axis(&self) -> Option<GizmoAxis>;
}
