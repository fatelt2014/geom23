//! 曲线契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 要点：参数化路径段 + 填充规则 + stroke 描述。
//! 与 `svg` 的路径模型、2D 画布的图元树共用这一套段与填充规则。

use crate::base::Point2D;

/// 一个路径段，端点为绝对坐标。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    /// 直线。
    Line {
        /// 起点。
        a: Point2D,
        /// 终点。
        b: Point2D,
    },
    /// 二次贝塞尔。
    Quad {
        /// 起点。
        a: Point2D,
        /// 控制点。
        c: Point2D,
        /// 终点。
        b: Point2D,
    },
    /// 三次贝塞尔。
    Cubic {
        /// 起点。
        a: Point2D,
        /// 第一控制点。
        c1: Point2D,
        /// 第二控制点。
        c2: Point2D,
        /// 终点。
        b: Point2D,
    },
}

/// 填充规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    /// 非零绕数。
    NonZero,
    /// 奇偶。
    EvenOdd,
}

/// 线帽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapStyle {
    /// 平头。
    Butt,
    /// 圆头。
    Round,
    /// 方头。
    Square,
}

/// 拐角连接。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinStyle {
    /// 尖角。
    Miter,
    /// 圆角。
    Round,
    /// 斜切。
    Bevel,
}

/// 描边样式。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    /// 线宽。
    pub width: f32,
    /// 线帽。
    pub cap: CapStyle,
    /// 拐角。
    pub join: JoinStyle,
    /// 尖角上限，`join == Miter` 生效。
    pub miter_limit: f32,
}

/// 一条完整路径。
#[derive(Clone, Debug, PartialEq)]
pub struct PathDesc {
    /// 段序列。
    pub segments: Vec<Segment>,
    /// 是否闭合。
    pub closed: bool,
    /// 填充规则。
    pub fill: FillRule,
    /// 描边；`None` 表示只填充。
    pub stroke: Option<StrokeStyle>,
}
