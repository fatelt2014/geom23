//! 节点图契约（Experimental，`00_doc/00_契约.md` §7）。
//!
//! 要点：端口 / 连接 / 类型；材质编辑器与合成器共用。
//! 连接必须类型相容，否则返回 `Unsupported`，不做隐式转换。

use crate::error::Result;

/// 端口方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortDir {
    /// 输入。
    In,
    /// 输出。
    Out,
}

/// 端口类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortType {
    /// 标量。
    Scalar,
    /// 二维向量。
    Vec2,
    /// 三维向量。
    Vec3,
    /// 颜色。
    Color,
    /// 纹理。
    Texture,
    /// 几何。
    Geometry,
}

/// 端口标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PortId {
    /// 所属节点。
    pub node: u32,
    /// 端口序号。
    pub index: u16,
    /// 方向。
    pub dir: PortDir,
}

/// 一个节点的声明。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeDesc {
    /// 节点号。
    pub id: u32,
    /// 节点种类（着色器名 / 合成算子名）。
    pub kind: &'static str,
    /// 输入端口类型表。
    pub inputs: Vec<PortType>,
    /// 输出端口类型表。
    pub outputs: Vec<PortType>,
}

/// 一条连接。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Connection {
    /// 输出端。
    pub from: PortId,
    /// 输入端。
    pub to: PortId,
}

/// 节点图。
pub trait NodeGraph {
    /// 节点表。
    fn nodes(&self) -> &[NodeDesc];

    /// 连接表。
    fn connections(&self) -> &[Connection];

    /// 连接；方向或类型不符返回 `Unsupported`。
    fn connect(&mut self, connection: Connection) -> Result<()>;

    /// 断开；不存在返回 `false`。
    fn disconnect(&mut self, connection: Connection) -> bool;
}
