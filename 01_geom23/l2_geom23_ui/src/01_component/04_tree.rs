//! 组件树：组件的新增、删除、更新与遍历（`ui.md` §5 `component`）。
//!
//! 树用槽位数组存节点（`Vec<Option<UiNode>>`），下标就是 [`NodeId`] 的裸值：
//! 删除只清槽位、不搬动其它节点，所以节点号跨帧稳定，绘制列表与刷新位图都能直接用它对齐。
//!
//! 结构上只做「树」，不做「排布」与「画」：测量在 [`crate::measure`]，
//! 位置在 [`crate::place`]，绘制列表在 [`crate::record`]。

use geom23_contracts::base::Color4;
use geom23_contracts::text::TextStyle;

use crate::attr::{Border, CommonAttrs};
use crate::error::{Result, UiError};
use crate::flow::LayoutSpec;
use crate::geom::Axis;
use crate::id::{IdGen, NodeId};
use crate::op::ImageRef;

/// 组件种类，名称与嵌套规则照 ArkUI（`ui.md` §6.1）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// 纵向排布容器（ArkUI `Column`）。
    Column,
    /// 横向排布容器（ArkUI `Row`）。
    Row,
    /// 叠放容器（ArkUI `Stack`）。
    Stack,
    /// 弹性容器（ArkUI `Flex`）。
    Flex,
    /// 网格容器（ArkUI `Grid`）。
    Grid,
    /// 列表容器（ArkUI `List`）。
    List,
    /// 滚动容器（ArkUI `Scroll`）。
    Scroll,
    /// 文字。
    Text,
    /// 按钮。
    Button,
    /// 图片。
    Image,
    /// 输入框。
    TextInput,
    /// 产品侧 / 插件扩展的组件，字符串是标签（`00_doc/00_契约.md` §7 `plugin`）。
    Custom(&'static str),
}

impl NodeKind {
    /// 是否容器：能挂子组件。
    pub const fn is_container(self) -> bool {
        matches!(
            self,
            Self::Column
                | Self::Row
                | Self::Stack
                | Self::Flex
                | Self::Grid
                | Self::List
                | Self::Scroll
        )
    }

    /// 是否叶子：自带内容、不挂子组件。
    pub const fn is_leaf(self) -> bool {
        !self.is_container()
    }

    /// 是否文字类（文字、按钮、输入框都排一段文字）。
    pub const fn has_text(self) -> bool {
        matches!(self, Self::Text | Self::Button | Self::TextInput)
    }

    /// 标签，用于绘制分派、命中与调试输出（与 `LayerContent::tag` 同口径）。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Column => "column",
            Self::Row => "row",
            Self::Stack => "stack",
            Self::Flex => "flex",
            Self::Grid => "grid",
            Self::List => "list",
            Self::Scroll => "scroll",
            Self::Text => "text",
            Self::Button => "button",
            Self::Image => "image",
            Self::TextInput => "text_input",
            Self::Custom(tag) => tag,
        }
    }

    /// 排布主轴；`Stack` / `Flex` / `Grid` 这类没有单一主轴的返回 `None`。
    pub const fn axis(self) -> Option<Axis> {
        match self {
            Self::Column | Self::List | Self::Scroll => Some(Axis::Vertical),
            Self::Row => Some(Axis::Horizontal),
            Self::Stack
            | Self::Flex
            | Self::Grid
            | Self::Text
            | Self::Button
            | Self::Image
            | Self::TextInput
            | Self::Custom(_) => None,
        }
    }
}

/// 一段文字与它的样式：文字尺寸由 `geom23_text` 排，本层只带样式
/// （`00_doc/00_契约.md` §6 `text::TextStyle`）。
///
/// 文字色也在这里（裁定 2026-12-25）：`color` 是**文字自己的**颜色，`None` 表示沿用主题
/// `ColorRole::TextPrimary`。主按钮白字、链接强调色、次级文字都靠它落到指令上——颜色属状态，
/// 必须在树上；不让调用方另存一张 `NodeId → Color4` 表（那会与树、导出、命中脱节）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// 文本内容。
    pub text: String,
    /// 样式（回退链、字号、行高、字重）。
    pub style: TextStyle,
    /// 文字色；`None` 沿用主题 `TextPrimary`。
    pub color: Option<Color4>,
}

impl TextRun {
    /// 构造（不带颜色，按主题 `TextPrimary` 上色）。
    pub fn new(text: impl Into<String>, style: TextStyle) -> Self {
        Self {
            text: text.into(),
            style,
            color: None,
        }
    }

    /// 指定文字色。
    pub fn with_color(mut self, color: Color4) -> Self {
        self.color = Some(color);
        self
    }
}

/// 一个组件节点。
#[derive(Clone, Debug)]
pub struct UiNode {
    /// 节点号。
    pub id: NodeId,
    /// 组件种类。
    pub kind: NodeKind,
    /// 视觉与内边距属性。
    pub attrs: CommonAttrs,
    /// 排布参数。
    pub layout: LayoutSpec,
    /// 文字内容；只有 [`NodeKind::has_text`] 的组件会带。
    pub text: Option<TextRun>,
    /// 图片句柄；只有 [`NodeKind::Image`] 会带，像素与解码归 `geom23_image`。
    pub image: Option<ImageRef>,
    /// 父节点；根为 `None`。
    pub parent: Option<NodeId>,
    /// 子节点，顺序即声明顺序（焦点链与绘制顺序都用它）。
    pub children: Vec<NodeId>,
}

impl UiNode {
    /// 组件种类标签。
    pub fn tag(&self) -> &'static str {
        self.kind.tag()
    }

    /// 背景色（没有就是 `None`，绘制阶段不画）。
    pub fn background(&self) -> Option<Color4> {
        self.attrs.background
    }

    /// 边框（没有就是 `None`）。
    pub fn border(&self) -> Option<Border> {
        self.attrs.border
    }
}

/// 组件树。
///
/// 一个文档 / 页面一棵树；多窗口就是多棵树，互不共享节点号（各自一个 [`IdGen`]）。
#[derive(Clone, Debug, Default)]
pub struct ComponentTree {
    slots: Vec<Option<UiNode>>,
    roots: Vec<NodeId>,
    ids: IdGen,
}

impl ComponentTree {
    /// 空树。
    pub fn new() -> Self {
        Self::default()
    }

    /// 挂一个只有默认属性的组件。
    pub fn insert(&mut self, parent: Option<NodeId>, kind: NodeKind) -> Result<NodeId> {
        self.insert_with(
            parent,
            kind,
            CommonAttrs::default(),
            LayoutSpec::default(),
            None,
        )
    }

    /// 挂一个带属性、排布参数与文字的组件。
    pub fn insert_with(
        &mut self,
        parent: Option<NodeId>,
        kind: NodeKind,
        attrs: CommonAttrs,
        layout: LayoutSpec,
        text: Option<TextRun>,
    ) -> Result<NodeId> {
        if let Some(parent_id) = parent {
            let node = self
                .node(parent_id)
                .ok_or(UiError::MissingNode(parent_id.raw()))?;
            if !node.kind.is_container() {
                return Err(UiError::NotAContainer(parent_id.raw()));
            }
        }
        let id = self.ids.next_id();
        debug_assert_eq!(id.raw() as usize, self.slots.len());
        self.slots.push(Some(UiNode {
            id,
            kind,
            attrs,
            layout,
            text,
            image: None,
            parent,
            children: Vec::new(),
        }));
        match parent {
            Some(parent_id) => {
                if let Some(node) = self.node_mut(parent_id) {
                    node.children.push(id);
                }
            }
            None => self.roots.push(id),
        }
        Ok(id)
    }

    /// 取节点。
    pub fn node(&self, id: NodeId) -> Option<&UiNode> {
        self.slots.get(id.raw() as usize)?.as_ref()
    }

    /// 取节点（可变）。
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut UiNode> {
        self.slots.get_mut(id.raw() as usize)?.as_mut()
    }

    /// 节点是否还在树上。
    pub fn contains(&self, id: NodeId) -> bool {
        self.node(id).is_some()
    }

    /// 改视觉属性；节点不存在返回 `false`。
    pub fn update_attrs(&mut self, id: NodeId, apply: impl FnOnce(&mut CommonAttrs)) -> bool {
        match self.node_mut(id) {
            Some(node) => {
                apply(&mut node.attrs);
                true
            }
            None => false,
        }
    }

    /// 改排布参数；节点不存在返回 `false`。
    pub fn update_layout(&mut self, id: NodeId, apply: impl FnOnce(&mut LayoutSpec)) -> bool {
        match self.node_mut(id) {
            Some(node) => {
                apply(&mut node.layout);
                true
            }
            None => false,
        }
    }

    /// 改文字内容；节点不存在返回 `false`。
    pub fn update_text(&mut self, id: NodeId, run: Option<TextRun>) -> bool {
        match self.node_mut(id) {
            Some(node) => {
                node.text = run;
                true
            }
            None => false,
        }
    }

    /// 改图片句柄；节点不存在返回 `false`。
    pub fn update_image(&mut self, id: NodeId, image: Option<ImageRef>) -> bool {
        match self.node_mut(id) {
            Some(node) => {
                node.image = image;
                true
            }
            None => false,
        }
    }

    /// 删除一个节点连同整棵子树；节点不存在返回 `false`。
    pub fn remove(&mut self, id: NodeId) -> bool {
        let Some(parent) = self.node(id).and_then(|node| node.parent) else {
            if self.node(id).is_none() {
                return false;
            }
            self.roots.retain(|root| *root != id);
            self.remove_subtree(id);
            return true;
        };
        if let Some(node) = self.node_mut(parent) {
            node.children.retain(|child| *child != id);
        }
        self.remove_subtree(id);
        true
    }

    /// 清空整棵子树：槽位置 `None`，节点号不复用。
    fn remove_subtree(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(current) = stack.pop() {
            let slot = self.slots.get_mut(current.raw() as usize);
            if let Some(slot) = slot {
                if let Some(node) = slot.take() {
                    stack.extend(node.children);
                }
            }
        }
    }

    /// 存活节点数。
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// 是否空树。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 根节点，声明顺序。
    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    /// 子节点，声明顺序。
    pub fn children(&self, id: NodeId) -> Option<&[NodeId]> {
        Some(self.node(id)?.children.as_slice())
    }

    /// 父节点。
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id)?.parent
    }

    /// 前序遍历（先父后子，子按声明顺序）。绘制顺序与焦点链都按它。
    pub fn walk(&self, root: NodeId, visit: &mut impl FnMut(&UiNode)) {
        let Some(node) = self.node(root) else {
            return;
        };
        visit(node);
        let children = node.children.clone();
        for child in children {
            self.walk(child, visit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> TextStyle {
        TextStyle::new(14.0, 400)
    }

    fn sample_tree() -> (ComponentTree, NodeId, NodeId, NodeId) {
        let mut tree = ComponentTree::new();
        let column = tree.insert(None, NodeKind::Column).unwrap();
        let row = tree.insert(Some(column), NodeKind::Row).unwrap();
        let text = tree
            .insert_with(
                Some(row),
                NodeKind::Text,
                CommonAttrs::default(),
                LayoutSpec::default(),
                Some(TextRun::new("你好", style())),
            )
            .unwrap();
        (tree, column, row, text)
    }

    #[test]
    fn insert_keeps_parent_and_declaration_order() {
        let (tree, column, row, text) = sample_tree();
        assert_eq!(tree.len(), 3);
        assert_eq!(tree.roots(), &[column]);
        assert_eq!(tree.children(column).unwrap(), &[row]);
        assert_eq!(tree.children(row).unwrap(), &[text]);
        assert_eq!(tree.parent(text), Some(row));
        assert_eq!(tree.node(text).unwrap().tag(), "text");
        assert!(tree.node(text).unwrap().kind.has_text());
    }

    #[test]
    fn leaf_cannot_take_children() {
        let (mut tree, _, _, text) = sample_tree();
        let error = tree.insert(Some(text), NodeKind::Text).unwrap_err();
        assert_eq!(error, UiError::NotAContainer(text.raw()));
        assert_eq!(tree.len(), 3);
    }

    #[test]
    fn remove_drops_whole_subtree_and_never_reuses_ids() {
        let (mut tree, column, row, text) = sample_tree();
        assert!(tree.remove(row));
        assert_eq!(tree.len(), 1);
        assert!(!tree.contains(row));
        assert!(!tree.contains(text));
        assert!(tree.children(column).unwrap().is_empty());

        // 节点号不复用：新节点拿到的是更大的号
        let fresh = tree.insert(Some(column), NodeKind::Text).unwrap();
        assert_ne!(fresh, row);
        assert_ne!(fresh, text);
        assert_eq!(fresh.raw(), 3);

        assert!(!tree.remove(text), "已经删掉的节点返回 false");
    }

    #[test]
    fn remove_root_clears_roots_list() {
        let (mut tree, column, _, _) = sample_tree();
        assert!(tree.remove(column));
        assert!(tree.is_empty());
        assert!(tree.roots().is_empty());
    }

    #[test]
    fn update_helpers_report_missing_nodes() {
        let (mut tree, column, _, text) = sample_tree();
        assert!(tree.update_attrs(column, |attrs| attrs.radius = 8.0));
        assert_eq!(tree.node(column).unwrap().attrs.radius, 8.0);
        assert!(tree.update_layout(column, |layout| layout.spacing = 4.0));
        assert_eq!(tree.node(column).unwrap().layout.spacing, 4.0);
        assert!(tree.update_text(text, None));
        assert!(tree.node(text).unwrap().text.is_none());

        let ghost = NodeId::new(99);
        assert!(!tree.update_attrs(ghost, |_| {}));
        assert!(!tree.update_layout(ghost, |_| {}));
        assert!(!tree.update_text(ghost, None));
    }

    #[test]
    fn walk_visits_preorder() {
        let (tree, column, row, text) = sample_tree();
        let mut seen = Vec::new();
        tree.walk(column, &mut |node| seen.push(node.id));
        assert_eq!(seen, vec![column, row, text]);
    }
}
