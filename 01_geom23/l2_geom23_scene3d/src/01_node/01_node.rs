//! 节点（`3d场景.md` §5 `Node` / `NodeKind`）：节点编号、种类、父子里表与 USD 对应。
//!
//! 节点是纯数据：几何在 `geom23_mesh`，变换求值在 [`crate::world`]，包围盒在
//! [`crate::bounds`]，这里只存结构与属性。

use geom23_contracts::camera::CameraParams;
use geom23_usd::path::SdfPath;

use crate::binding::{LightBinding, MeshBinding};
use crate::xform_op::XformOps;

/// 节点编号（`NodeStore` 里的槽位，删掉后槽位不复用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId {
    index: u32,
}

impl NodeId {
    /// 由槽位下标构造；只给 store 用。
    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        Self { index }
    }

    /// 槽位下标。
    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }
}

/// 与 USD 节点的对应关系（`3d场景.md` §11）：路径 + 原类型名。
///
/// `type_name` 保留原样，是为了「本层暂不支持的节点类型保存时原样写回」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsdPrimRef {
    /// USD 节点路径。
    pub path: SdfPath,
    /// USD 的类型名（`Xform` / `Mesh` / 其它）。
    pub type_name: Option<String>,
}

impl UsdPrimRef {
    /// 只要路径。
    #[must_use]
    pub fn new(path: SdfPath) -> Self {
        Self {
            path,
            type_name: None,
        }
    }

    /// 带类型名。
    #[must_use]
    pub fn with_type(path: SdfPath, type_name: impl Into<String>) -> Self {
        Self {
            path,
            type_name: Some(type_name.into()),
        }
    }
}

/// 节点种类（`3d场景.md` §5）。
///
/// 网格绑定装箱：一份 `Mesh` 带着几十万个点，直接内联会把每个节点都撑大，
/// 变换 / 相机这类小节点也跟着付内存（clippy `large_enum_variant`）。
#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// 变换节点：一组有序变换操作。
    Xform(XformOps),
    /// 网格节点：网格 + 材质绑定。
    Mesh(Box<MeshBinding>),
    /// 相机节点。
    Camera(CameraParams),
    /// 灯光节点。
    Light(LightBinding),
    /// 分组节点（无自身数据）。
    Group,
}

impl NodeKind {
    /// 造一个网格节点（自动装箱）。
    #[must_use]
    pub fn mesh(binding: MeshBinding) -> Self {
        Self::Mesh(Box::new(binding))
    }

    /// USD 侧的对应类型名（`Group` 对应 `Scope`）。
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Xform(_) => "Xform",
            Self::Mesh(_) => "Mesh",
            Self::Camera(_) => "Camera",
            Self::Light(_) => "Light",
            Self::Group => "Scope",
        }
    }

    /// 是否参与包围盒（相机与灯光不参与，`3d场景.md` §8）。
    #[must_use]
    pub fn affects_bounds(&self) -> bool {
        matches!(self, Self::Xform(_) | Self::Mesh(_) | Self::Group)
    }
}

/// 一个节点。
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// 父节点；根为 `None`。
    pub parent: Option<NodeId>,
    /// 直接子节点（顺序即显示顺序）。
    pub children: Vec<NodeId>,
    /// 节点种类与自身数据。
    pub kind: NodeKind,
    /// 是否可见。
    pub visible: bool,
    /// 与 USD 节点的对应；新建且未保存的场景为 `None`。
    pub source: Option<UsdPrimRef>,
}

impl Node {
    /// 新节点（无父、无子、可见、未绑定 USD）。
    #[must_use]
    pub fn new(kind: NodeKind) -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            kind,
            visible: true,
            source: None,
        }
    }

    /// 是否可见且所有祖先都可见（只看自身这一级，祖先由场景走）。
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 类型名。
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        self.kind.type_name()
    }

    /// 变换操作（非变换节点返回 `None`）。
    #[must_use]
    pub fn xform_ops(&self) -> Option<&XformOps> {
        match &self.kind {
            NodeKind::Xform(ops) => Some(ops),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::MeshRef;
    use geom23_contracts::mesh::Mesh;

    #[test]
    fn ids_compare_by_index() {
        assert_eq!(NodeId::from_index(2).index(), 2);
        assert!(NodeId::from_index(1) < NodeId::from_index(2));
    }

    #[test]
    fn kind_names_and_bounds_participation() {
        let group = Node::new(NodeKind::Group);
        assert_eq!(group.type_name(), "Scope");
        assert!(group.is_visible());
        assert_eq!(group.parent, None);
        assert!(group.xform_ops().is_none());
        assert!(NodeKind::Group.affects_bounds());
        assert!(NodeKind::Xform(XformOps::new()).affects_bounds());
        assert!(!NodeKind::Light(LightBinding::default()).affects_bounds());
        assert!(!NodeKind::Camera(camera()).affects_bounds());

        let mesh = NodeKind::mesh(MeshBinding {
            mesh: MeshRef::new(Mesh::new()),
            material: None,
        });
        assert_eq!(mesh.type_name(), "Mesh");
        assert!(mesh.affects_bounds());
    }

    #[test]
    fn usd_source_keeps_type_name_verbatim() {
        let path = SdfPath::parse("/World/Cube").unwrap();
        let bare = UsdPrimRef::new(path.clone());
        assert_eq!(bare.type_name, None);
        let typed = UsdPrimRef::with_type(path, "UnknownThing");
        assert_eq!(typed.type_name.as_deref(), Some("UnknownThing"));
    }

    fn camera() -> CameraParams {
        CameraParams {
            projection: geom23_contracts::camera::Projection::Perspective,
            horizontal_fov_deg: 50.0,
            clipping_range: (0.1, 1000.0),
            focus_distance: 10.0,
            f_stop: 0.0,
        }
    }
}
