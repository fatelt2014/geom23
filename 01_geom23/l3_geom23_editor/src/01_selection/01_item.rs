//! 选择集元素：把「选中了什么」表达成一组可比较、可去重的稳定标识。
//!
//! # 为什么这里自己定 `NodeRef` 而不用各层的 `NodeId`
//!
//! `编辑.md` §5 用的是 `NodeId`，但契约层没有节点标识：`geom23_scene2d` 与
//! `geom23_scene3d` 各有一份 `NodeId`（都是私有字段 + `from_index` / `index`），
//! 而 §11 明确本层**不依赖 scene2d / scene3d**。所以这里定一个中性的
//! [`NodeRef`]`（文档 id + 节点序号）`，上层把自己的 `NodeId` 折成序号填进来，
//! 本层只负责按它去重、排序、给命令读。
//!
//! # 命名口径：`ElementMode` 而不是 `SelectionMode`
//!
//! `编辑.md` §5 把「对象 / 点 / 线 / 面」叫 `SelectionMode`，但契约
//! `05_interaction/02_selection.rs` 已经占用了 `SelectionMode` 这个名字表示
//! 「替换 / 加 / 减 / 切换」（即 §5 的 `SelectOp`）。按「以契约为准、一个名词一处定义」：
//! 契约那份保持 `SelectionMode`，本层「选什么」改称 [`ElementMode`]，「怎么改集合」
//! 直接用契约 `SelectionMode`，不再自造 `SelectOp`。

use geom23_contracts::document::DocumentId;
use geom23_contracts::hit::InstanceId;
use geom23_contracts::selection::SelectId;

/// 中性节点引用：哪份文档里的哪个节点。
///
/// `node` 是上层（`scene2d` / `scene3d`）`NodeId` 的序号；`document` 区分多文档，
/// 免得两份文档的同号节点互相顶掉。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeRef {
    /// 文档标识（契约 `DocumentId`）。
    pub document: DocumentId,
    /// 节点序号（上层 `NodeId::index()`）。
    pub node: u32,
}

impl NodeRef {
    /// 新建。
    pub const fn new(document: DocumentId, node: u32) -> Self {
        Self { document, node }
    }
}

/// 选择模式：选的是对象，还是某个网格元素（`编辑.md` §5）。
///
/// 默认 `Object`（§10「3D 初始选择模式 对象」）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ElementMode {
    /// 对象模式：选图层或对象。
    #[default]
    Object,
    /// 点模式：选网格顶点。
    Vertex,
    /// 线模式：选网格边。
    Edge,
    /// 面模式：选网格面。
    Face,
}

impl ElementMode {
    /// 是否元素级（点 / 线 / 面）。
    pub const fn is_element(self) -> bool {
        !matches!(self, Self::Object)
    }

    /// 模式名，用于错误文案与界面显示。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Object => "object",
            Self::Vertex => "vertex",
            Self::Edge => "edge",
            Self::Face => "face",
        }
    }
}

/// 选择集中的一项（`编辑.md` §5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SelectItem {
    /// 图层（2D：图层就是节点）。
    Layer(NodeRef),
    /// 对象（3D：场景树节点）。
    Object(NodeRef),
    /// 网格元素：`object` 的 `index` 号点 / 线 / 面（含义由当前 [`ElementMode`] 决定）。
    Element {
        /// 所属对象。
        object: NodeRef,
        /// 元素号（点 / 边 / 面按当前模式解释）。
        index: u32,
    },
}

impl SelectItem {
    /// 所属节点。
    pub const fn node(&self) -> NodeRef {
        match self {
            Self::Layer(node) | Self::Object(node) => *node,
            Self::Element { object, .. } => *object,
        }
    }

    /// 是否为元素级项。
    pub const fn is_element(&self) -> bool {
        matches!(self, Self::Element { .. })
    }

    /// 类别名（错误文案与界面显示用）。
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Layer(_) => "layer",
            Self::Object(_) => "object",
            Self::Element { .. } => "element",
        }
    }

    /// 是否属于某个模式（`编辑.md` §5：对象模式选对象，点 / 线 / 面模式选元素）。
    pub const fn fits(self, mode: ElementMode) -> bool {
        match mode {
            ElementMode::Object => !self.is_element(),
            _ => self.is_element(),
        }
    }

    /// 折成契约 `SelectId`：对象 / 图层是「整个实例」（`sub == 0`），
    /// 元素用 `sub = index + 1`（契约规定 `0` 留给整个实例，元素号 0 与它相撞）。
    pub const fn contract_id(self, instance: InstanceId) -> SelectId {
        match self {
            Self::Element { index, .. } => SelectId {
                instance,
                sub: index + 1,
            },
            Self::Layer(_) | Self::Object(_) => SelectId::whole(instance),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: DocumentId = DocumentId(7);

    fn node(n: u32) -> NodeRef {
        NodeRef::new(DOC, n)
    }

    #[test]
    fn default_mode_is_object_and_only_object_is_not_element() {
        assert_eq!(ElementMode::default(), ElementMode::Object);
        assert!(!ElementMode::Object.is_element());
        for m in [ElementMode::Vertex, ElementMode::Edge, ElementMode::Face] {
            assert!(m.is_element());
        }
        assert_eq!(ElementMode::Face.as_str(), "face");
    }

    #[test]
    fn items_fit_their_mode_only() {
        let obj = SelectItem::Object(node(1));
        let layer = SelectItem::Layer(node(2));
        let elem = SelectItem::Element {
            object: node(1),
            index: 3,
        };
        assert!(obj.fits(ElementMode::Object));
        assert!(layer.fits(ElementMode::Object));
        assert!(!elem.fits(ElementMode::Object));
        assert!(elem.fits(ElementMode::Vertex));
        assert!(!obj.fits(ElementMode::Vertex));
        assert_eq!(elem.node(), node(1));
        assert_eq!(layer.node(), node(2));
    }

    #[test]
    fn contract_id_keeps_zero_for_whole_and_offsets_elements() {
        let instance = InstanceId(9);
        assert_eq!(
            SelectItem::Object(node(1)).contract_id(instance),
            SelectId::whole(instance)
        );
        assert_eq!(
            SelectItem::Element {
                object: node(1),
                index: 0
            }
            .contract_id(instance)
            .sub,
            1,
            "元素 0 不能与「整个实例」的 sub=0 相撞"
        );
        assert_eq!(
            SelectItem::Element {
                object: node(1),
                index: 4
            }
            .contract_id(instance)
            .sub,
            5
        );
    }
}
