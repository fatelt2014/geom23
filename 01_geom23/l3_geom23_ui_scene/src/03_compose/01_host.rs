//! 图层树宿主：实现契约 `layer::LayerHost`。
//!
//! 契约把图层树定成「**结构封闭、内容开放**」：结构只有组与叶两种，
//! 内容由 `dyn LayerContent` 决定（契约原话：「UI 与文档共用一棵合成树」）。
//! 本模块只做三件事：挂、卸、改样式 —— 不解释样式、不混合像素。
//!
//! 槽位数组存节点，节点号单调、删了不复用；`LayerNode` 在挂载时被递归摊平成槽位，
//! 这样之后每次改样式只查一次表，不用再走树。

use core::cmp::Ordering;

use geom23_contracts::base::{Point2D, Ray3D, Rect2D};
use geom23_contracts::frame::FrameCtx;
use geom23_contracts::hit::{Hit, RayOrPoint};
use geom23_contracts::layer::{
    BlendMode, LayerContent, LayerGroup, LayerHost, LayerNode, LayerPaint, LayerPoll, LayerStyle,
};
use geom23_contracts::space::AffineTransform;

use crate::error::UiSceneError;
use crate::rect;

/// 一个槽位：组或叶。
pub enum LayerSlot {
    /// 组：子节点 + 组样式。
    Group {
        /// 子节点号，按声明顺序。
        children: Vec<u64>,
        /// 组样式。
        style: LayerStyle,
    },
    /// 叶：一份内容 + 它的样式。
    Leaf {
        /// 内容。
        content: Box<dyn LayerContent>,
        /// 叶样式。
        style: LayerStyle,
    },
}

impl LayerSlot {
    /// 样式（组与叶都有）。
    pub fn style(&self) -> LayerStyle {
        match self {
            Self::Group { style, .. } | Self::Leaf { style, .. } => *style,
        }
    }

    /// 改样式。
    pub fn set_style(&mut self, next: LayerStyle) {
        match self {
            Self::Group { style, .. } | Self::Leaf { style, .. } => *style = next,
        }
    }

    /// 子节点号；叶返回空切片。
    pub fn children(&self) -> &[u64] {
        match self {
            Self::Group { children, .. } => children,
            Self::Leaf { .. } => &[],
        }
    }

    /// 是否组。
    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group { .. })
    }

    /// 内容标签：组为 `"group"`，叶交给内容自己。
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Group { .. } => "group",
            Self::Leaf { content, .. } => content.tag(),
        }
    }

    /// 内容；组没有内容。
    pub fn content(&self) -> Option<&dyn LayerContent> {
        match self {
            Self::Group { .. } => None,
            Self::Leaf { content, .. } => Some(content.as_ref()),
        }
    }

    /// 内容（可改）。
    pub fn content_mut(&mut self) -> Option<&mut Box<dyn LayerContent>> {
        match self {
            Self::Group { .. } => None,
            Self::Leaf { content, .. } => Some(content),
        }
    }
}

/// 一次图层命中：命中的节点 + 内容自己的命中结果。
#[derive(Clone, Debug, PartialEq)]
pub struct LayerHit {
    /// 命中节点号（总是叶）。
    pub node: u64,
    /// 内容给的命中信息。
    pub hit: Hit,
}

/// 图层树宿主。
#[derive(Default)]
pub struct LayerTree {
    slots: Vec<Option<LayerSlot>>,
    roots: Vec<u64>,
    problems: Vec<UiSceneError>,
}

impl LayerTree {
    /// 空树。
    pub fn new() -> Self {
        Self::default()
    }

    /// 默认样式：可见、完全不透明、常规混合、单位变换、不裁不蒙、不隔离。
    pub fn default_style() -> LayerStyle {
        LayerStyle {
            visible: true,
            opacity: 1.0,
            blend: BlendMode::NORMAL,
            transform: AffineTransform::IDENTITY,
            clip: None,
            mask: None,
            isolated: false,
            time: 0.0,
        }
    }

    /// 现存节点数（卸载后不算）。
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// 是否没有节点。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 根列表。
    pub fn roots(&self) -> &[u64] {
        &self.roots
    }

    /// 按号取。
    pub fn get(&self, node: u64) -> Option<&LayerSlot> {
        self.slots.get(node as usize).and_then(Option::as_ref)
    }

    /// 按号取（可改）。
    pub fn get_mut(&mut self, node: u64) -> Option<&mut LayerSlot> {
        self.slots.get_mut(node as usize).and_then(Option::as_mut)
    }

    /// 样式；号不存在返回 `None`。
    pub fn style(&self, node: u64) -> Option<LayerStyle> {
        self.get(node).map(LayerSlot::style)
    }

    /// 子节点号；叶或号不存在返回空切片。
    pub fn children(&self, node: u64) -> &[u64] {
        self.get(node).map_or(&[], LayerSlot::children)
    }

    /// 是否组。
    pub fn is_group(&self, node: u64) -> bool {
        self.get(node).is_some_and(LayerSlot::is_group)
    }

    /// 父节点号（根返回 `None`）。
    pub fn parent_of(&self, node: u64) -> Option<u64> {
        self.slots.iter().enumerate().find_map(|(index, slot)| {
            let slot = slot.as_ref()?;
            slot.children().contains(&node).then_some(index as u64)
        })
    }

    /// 取走累积的问题（父节点是叶等），取完即清。
    pub fn take_problems(&mut self) -> Vec<UiSceneError> {
        core::mem::take(&mut self.problems)
    }

    /// 前序遍历（先父后子，子按声明顺序）。合成顺序就按它。
    pub fn walk(&self, node: u64, visit: &mut impl FnMut(u64, &LayerSlot)) {
        let Some(slot) = self.get(node) else {
            return;
        };
        visit(node, slot);
        let children = slot.children().to_vec();
        for child in children {
            self.walk(child, visit);
        }
    }

    /// 按号取内容。
    pub fn content(&self, node: u64) -> Option<&dyn LayerContent> {
        self.get(node).and_then(LayerSlot::content)
    }

    /// 按号取内容（可改）。借出后就别再用 `self` 做别的查询，改完再放手。
    pub fn content_mut(&mut self, node: u64) -> Option<&mut Box<dyn LayerContent>> {
        self.get_mut(node).and_then(LayerSlot::content_mut)
    }

    /// 改裁剪矩形；号不存在时忽略。`None` 表示去掉裁剪。
    ///
    /// 裁剪矩形写的是**这一层的局部坐标**（原点左上，与本层 `transform` 同空间，契约
    /// `LayerStyle::clip` 注释）：图层级命中与 `LayerContent::hit` 的入参用同一套坐标，
    /// 不必两处各换算一次。
    pub fn set_clip(&mut self, node: u64, clip: Option<Rect2D>) {
        if let Some(slot) = self.get_mut(node) {
            let mut style = slot.style();
            style.clip = clip;
            slot.set_style(style);
        }
    }

    /// 改图层变换；号不存在时忽略。
    ///
    /// `LayerStyle::transform` 是**这一层局部 → 父层**的映射（行向量左乘，契约 §2.2），
    /// 合成端按它摆放这一层；命中端要反着走——进子节点前用逆矩阵把点变到子层空间。
    /// 组上的 `clip` 在这一层自己的空间里判（`ui场景.md` §4.6）。
    pub fn set_transform(&mut self, node: u64, transform: AffineTransform) {
        if let Some(slot) = self.get_mut(node) {
            let mut style = slot.style();
            style.transform = transform;
            slot.set_style(style);
        }
    }

    /// 子树的有序节点号（先父后子，子按声明顺序）。
    pub fn preorder(&self, node: u64) -> Vec<u64> {
        let mut ids = Vec::new();
        self.collect_preorder(node, &mut ids);
        ids
    }

    fn collect_preorder(&self, node: u64, ids: &mut Vec<u64>) {
        let Some(slot) = self.get(node) else {
            return;
        };
        ids.push(node);
        for child in slot.children().to_vec() {
            self.collect_preorder(child, ids);
        }
    }

    /// 整棵子树里最坏的那个脏状态：`Relayout` 压过 `Repaint`，`Repaint` 压过 `Clean`。
    pub fn poll(&mut self, root: u64) -> LayerPoll {
        let ids = self.preorder(root);
        let mut worst = LayerPoll::Clean;
        for id in ids {
            if let Some(content) = self.content_mut(id) {
                worst = worse(worst, content.poll());
            }
        }
        worst
    }

    /// 所有根合起来的最坏脏状态（一帧一次的入口）。
    pub fn poll_all(&mut self) -> LayerPoll {
        let roots = self.roots.clone();
        let mut worst = LayerPoll::Clean;
        for root in roots {
            worst = worse(worst, self.poll(root));
        }
        worst
    }

    /// 出图：按合成顺序（先父后子的前序）把可见叶画进 `frame`。
    ///
    /// 可见性沿继承：任一祖先 `visible == false`、或累计 `opacity` 不为正，
    /// 整棵子树都不画 —— 这与图层的「隔离组」语义一致，也免得把半透明 0 的层交给后端。
    ///
    /// 返回 `(画了几个叶, 被跳过的子树数)`。跳过的只按子树计一次，不逐个后代重复计。
    pub fn render_visible(&mut self, frame: &mut FrameCtx, root: u64) -> (usize, usize) {
        let mut plan = Vec::new();
        let mut skipped = 0;
        self.collect_visible(root, 1.0, &mut plan, &mut skipped);
        // 本层的变换与裁剪按契约 `LayerPaint` 逐层交给内容（2026-12-26 契约落 `render_with`
        // 后接通）：命中按逆变换找、出图按 `paint.transform` 压栈，两侧同一份视图，不再出现
        // 「画在一处、点得到另一处」。
        let mut rendered = 0;
        for id in plan {
            let Some(style) = self.get(id).map(|slot| slot.style()) else {
                continue;
            };
            let paint = LayerPaint::from(&style);
            if let Some(content) = self.content_mut(id) {
                content.render_with(frame, &paint);
                rendered += 1;
            }
        }
        (rendered, skipped)
    }

    fn collect_visible(&self, node: u64, inherited: f64, plan: &mut Vec<u64>, skipped: &mut usize) {
        let Some(slot) = self.get(node) else {
            *skipped += 1;
            return;
        };
        let style = slot.style();
        if !style.visible {
            *skipped += 1;
            return;
        }
        let opacity = inherited * f64::from(style.opacity);
        if opacity.partial_cmp(&0.0) != Some(Ordering::Greater) {
            *skipped += 1;
            return;
        }
        match slot {
            LayerSlot::Leaf { .. } => plan.push(node),
            LayerSlot::Group { children, .. } => {
                let children = children.clone();
                for child in children {
                    self.collect_visible(child, opacity, plan, skipped);
                }
            }
        }
    }

    /// 二维命中：`local` 是**这一层自己的局部坐标**（原点在本层左上，Y 向下）。
    ///
    /// 顺序与出图相反：后声明的兄弟盖在先声明的上面，所以从后往前问，先命中的就是最上层。
    /// 叶的命中先过三道门 —— `visible`、`bounds`、`clip`（都在叶的局部坐标里），
    /// 都过了才问 `LayerContent::hit`。
    ///
    /// 组上的 `clip` 按裁定（`ui场景.md` §4.6、契约 `LayerStyle::clip`）当作组局部坐标下的
    /// 硬裁剪：整棵子树的合成结果一起被裁，命中点出框就整组不中。
    ///
    /// 进子节点前先按子层 `LayerStyle::transform` 的**逆**把点变到子层空间（`transform` 是
    /// 「子层局部 → 本层」，命中要反着走）；逆不存在（奇异变换）的子树当作命中不到，
    /// 不猜一个假坐标。
    pub fn hit_point(&mut self, node: u64, local: Point2D) -> Option<LayerHit> {
        self.hit_point_inner(node, local)
    }

    fn hit_point_inner(&mut self, node: u64, local: Point2D) -> Option<LayerHit> {
        let (style, children) = {
            let slot = self.get(node)?;
            (slot.style(), slot.children().to_vec())
        };
        if !style.visible {
            return None;
        }
        if children.is_empty() {
            let content = self.content(node)?;
            let clipped = style.clip.is_some_and(|clip| !rect::contains(clip, local));
            if clipped {
                return None;
            }
            let inside = rect::contains(content.bounds(), local)
                || style.clip.is_some_and(|clip| rect::contains(clip, local));
            if !inside {
                return None;
            }
            let hit = content.hit(RayOrPoint::Point(local))?;
            return Some(LayerHit { node, hit });
        }
        // 组裁剪：整棵子树合成结果一起被裁，命中点出框就整组不中。
        if style.clip.is_some_and(|clip| !rect::contains(clip, local)) {
            return None;
        }
        for child in children.into_iter().rev() {
            let Some(child_local) = self.child_space(child, local) else {
                continue;
            };
            if let Some(found) = self.hit_point_inner(child, child_local) {
                return Some(found);
            }
        }
        None
    }

    /// 把本层空间的一点变到子层空间：`子层局部 = 本层点 × 子层 transform⁻¹`。
    ///
    /// 子节点不存在或变换奇异（不可逆）时给 `None`——那一支就当命中不到。
    fn child_space(&self, child: u64, point: Point2D) -> Option<Point2D> {
        let transform = self.get(child)?.style().transform;
        Some(transform.inverse()?.apply(point))
    }

    /// 三维命中：射线已经是视图空间，直接交给内容（内容自己接 scene3d 的场景）。
    ///
    /// 与二维一样从后往前问，跳过不可见的叶。
    pub fn hit_ray(&self, root: u64, ray: Ray3D) -> Option<LayerHit> {
        let ids = self.preorder(root);
        for id in ids.into_iter().rev() {
            let Some(slot) = self.get(id) else {
                continue;
            };
            if !slot.style().visible {
                continue;
            }
            if let Some(content) = slot.content() {
                if let Some(hit) = content.hit(RayOrPoint::Ray(ray)) {
                    return Some(LayerHit { node: id, hit });
                }
            }
        }
        None
    }

    /// 子树内容的外接矩形（各叶 `bounds` 求并；空子树给零矩形）。
    pub fn bounds(&self, root: u64) -> Rect2D {
        let ids = self.preorder(root);
        rect::union_all(ids.into_iter().filter_map(|id| {
            let slot = self.get(id)?;
            slot.content().map(LayerContent::bounds)
        }))
    }

    /// 摊平一棵 `LayerNode` 并分配节点号；递归处理组里的子节点。
    fn flatten(&mut self, node: LayerNode) -> u64 {
        let id = self.slots.len() as u64;
        self.slots.push(None);
        let slot = match node {
            LayerNode::Leaf(content) => LayerSlot::Leaf {
                content,
                style: Self::default_style(),
            },
            LayerNode::Group(group) => {
                let LayerGroup { children, style } = *group;
                let mut flattened = Vec::with_capacity(children.len());
                for child in children {
                    flattened.push(self.flatten(child));
                }
                LayerSlot::Group {
                    children: flattened,
                    style,
                }
            }
        };
        self.slots[id as usize] = Some(slot);
        id
    }

    /// 递归丢弃子树。
    fn forget(&mut self, node: u64) {
        let Some(slot) = self.slots.get_mut(node as usize).and_then(Option::take) else {
            return;
        };
        for child in slot.children() {
            self.forget(*child);
        }
    }
}

/// 两个脏状态取更坏的那个：`Relayout` > `Repaint` > `Clean`。
pub fn worse(a: LayerPoll, b: LayerPoll) -> LayerPoll {
    match (a, b) {
        (LayerPoll::Relayout, _) | (_, LayerPoll::Relayout) => LayerPoll::Relayout,
        (LayerPoll::Repaint, _) | (_, LayerPoll::Repaint) => LayerPoll::Repaint,
        _ => LayerPoll::Clean,
    }
}

impl LayerHost for LayerTree {
    /// 挂载子树。
    ///
    /// 契约签名没有错误通道，所以父节点不是组时**不 panic、也不静默丢弃**：
    /// 子树改挂到根列表，并把 [`UiSceneError::ParentIsLeaf`] 记进问题表，
    /// 由调用方 [`LayerTree::take_problems`] 取走。
    fn mount(&mut self, parent: Option<u64>, node: LayerNode) -> u64 {
        let id = self.flatten(node);
        match parent {
            None => self.roots.push(id),
            Some(parent) if self.is_group(parent) => {
                if let Some(LayerSlot::Group { children, .. }) = self.get_mut(parent) {
                    children.push(id);
                }
            }
            Some(parent) => {
                self.problems.push(UiSceneError::ParentIsLeaf(parent));
                self.roots.push(id);
            }
        }
        id
    }

    /// 卸载子树（连同所有后代）。
    fn unmount(&mut self, node: u64) {
        if self.get(node).is_none() {
            return;
        }
        self.roots.retain(|root| *root != node);
        if let Some(parent) = self.parent_of(node) {
            if let Some(LayerSlot::Group { children, .. }) = self.get_mut(parent) {
                children.retain(|child| *child != node);
            }
        }
        self.forget(node);
    }

    /// 改样式；号不存在时忽略（契约签名没有返回值）。
    fn restyle(&mut self, node: u64, style: LayerStyle) {
        if let Some(slot) = self.get_mut(node) {
            slot.set_style(style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::{Point3D, Vector3};

    /// 一个什么都不画的内容，占位用。
    struct VoidContent {
        tag: &'static str,
        size: Rect2D,
    }

    impl LayerContent for VoidContent {
        fn tag(&self) -> &'static str {
            self.tag
        }

        fn bounds(&self) -> Rect2D {
            self.size
        }

        fn poll(&mut self) -> LayerPoll {
            LayerPoll::Clean
        }

        fn render(&mut self, _frame: &mut FrameCtx) {}

        fn hit(&self, _at: RayOrPoint) -> Option<Hit> {
            None
        }
    }

    fn leaf(tag: &'static str) -> LayerNode {
        LayerNode::Leaf(Box::new(VoidContent {
            tag,
            size: Rect2D {
                x: 0.0,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
        }))
    }

    fn group(children: Vec<LayerNode>, style: LayerStyle) -> LayerNode {
        LayerNode::Group(Box::new(LayerGroup { children, style }))
    }

    #[test]
    fn mount_flattens_nested_group_and_keeps_declaration_order() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    leaf("a"),
                    group(vec![leaf("b"), leaf("c")], LayerTree::default_style()),
                ],
                LayerTree::default_style(),
            ),
        );
        assert_eq!(tree.len(), 5, "组 + 两个子 + 内层组 + 两个孙");
        assert_eq!(tree.roots(), &[root]);
        assert!(tree.is_group(root));
        let children = tree.children(root);
        assert_eq!(children.len(), 2);
        assert_eq!(tree.get(children[0]).map(LayerSlot::tag), Some("a"));
        let inner = children[1];
        assert_eq!(tree.children(inner).len(), 2);
        assert_eq!(
            tree.get(tree.children(inner)[1]).map(LayerSlot::tag),
            Some("c")
        );
        assert_eq!(tree.parent_of(inner), Some(root));
        assert_eq!(tree.parent_of(root), None);
    }

    #[test]
    fn mounted_leaves_get_the_default_style() {
        let mut tree = LayerTree::new();
        let id = tree.mount(None, leaf("a"));
        let style = tree.style(id).expect("刚挂的节点");
        assert!(style.visible);
        assert_eq!(style.opacity, 1.0);
        assert_eq!(style.blend, BlendMode::NORMAL);
        assert!(!style.isolated);
        assert!(style.clip.is_none());
    }

    #[test]
    fn restyle_only_touches_that_node() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(vec![leaf("a"), leaf("b")], LayerTree::default_style()),
        );
        let first = tree.children(root)[0];
        let mut hidden = LayerTree::default_style();
        hidden.visible = false;
        hidden.opacity = 0.5;
        tree.restyle(first, hidden);
        assert_eq!(tree.style(first).map(|style| style.opacity), Some(0.5));
        assert_eq!(tree.style(root).map(|style| style.opacity), Some(1.0));
        // 号不存在时静默忽略（契约无返回通道），不 panic
        tree.restyle(999, hidden);
    }

    #[test]
    fn unmount_drops_the_whole_subtree_and_detaches_from_parent() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    leaf("a"),
                    group(vec![leaf("b")], LayerTree::default_style()),
                ],
                LayerTree::default_style(),
            ),
        );
        let inner = tree.children(root)[1];
        tree.unmount(inner);
        assert_eq!(tree.len(), 2, "内层组与孩子一起没了，只剩根与第一个叶");
        assert_eq!(tree.children(root).len(), 1);
        assert!(tree.get(inner).is_none());

        tree.unmount(root);
        assert!(tree.roots().is_empty());
        assert!(tree.is_empty());
        // 重复卸载是空操作
        tree.unmount(root);
    }

    #[test]
    fn mounting_under_a_leaf_falls_back_to_root_and_reports() {
        let mut tree = LayerTree::new();
        let parent = tree.mount(None, leaf("leaf"));
        let child = tree.mount(Some(parent), leaf("child"));
        assert_eq!(tree.roots(), &[parent, child]);
        assert_eq!(
            tree.take_problems(),
            vec![UiSceneError::ParentIsLeaf(parent)]
        );
        // 问题取走即清
        assert!(tree.take_problems().is_empty());
    }

    #[test]
    fn walk_visits_preorder() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    leaf("a"),
                    group(vec![leaf("b")], LayerTree::default_style()),
                ],
                LayerTree::default_style(),
            ),
        );
        let mut tags = Vec::new();
        tree.walk(root, &mut |_id, slot| tags.push(slot.tag()));
        assert_eq!(tags, vec!["group", "a", "group", "b"]);
    }

    /// 可配置的探针内容：能报脏、能被命中，并可选地记下每次出图收到的 [`LayerPaint`]。
    struct Probe {
        tag: &'static str,
        size: Rect2D,
        poll: LayerPoll,
        hits: bool,
        /// 记「这次出图拿到的本层视图」，用于断言变换/裁剪真的交到了内容手上。
        paints: Option<std::rc::Rc<std::cell::RefCell<Vec<LayerPaint>>>>,
    }

    impl Probe {
        fn new(tag: &'static str, size: Rect2D, hits: bool) -> Self {
            Self {
                tag,
                size,
                poll: LayerPoll::Clean,
                hits,
                paints: None,
            }
        }

        fn with_poll(mut self, poll: LayerPoll) -> Self {
            self.poll = poll;
            self
        }

        /// 同时记下收到的 `LayerPaint`（测试侧从返回的 `Rc` 读）。
        fn recording(mut self) -> (Self, std::rc::Rc<std::cell::RefCell<Vec<LayerPaint>>>) {
            let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            self.paints = Some(std::rc::Rc::clone(&log));
            (self, log)
        }
    }

    impl LayerContent for Probe {
        fn tag(&self) -> &'static str {
            self.tag
        }

        fn bounds(&self) -> Rect2D {
            self.size
        }

        fn poll(&mut self) -> LayerPoll {
            self.poll
        }

        fn render(&mut self, _frame: &mut FrameCtx) {}

        fn render_with(&mut self, frame: &mut FrameCtx, paint: &LayerPaint) {
            if let Some(log) = &self.paints {
                log.borrow_mut().push(*paint);
            }
            self.render(frame);
        }

        fn hit(&self, at: RayOrPoint) -> Option<Hit> {
            if !self.hits {
                return None;
            }
            Some(Hit {
                instance_id: geom23_contracts::hit::InstanceId(7),
                depth: match at {
                    RayOrPoint::Point(_) => 0.0,
                    RayOrPoint::Ray(_) => 3.0,
                },
                uv: Point2D { x: 0.5, y: 0.5 },
                extra: 0,
            })
        }
    }

    fn probe_node(tag: &'static str, size: Rect2D, hits: bool) -> LayerNode {
        LayerNode::Leaf(Box::new(Probe::new(tag, size, hits)))
    }

    fn square(size: f64) -> Rect2D {
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: size,
            height: size,
        }
    }

    fn frame() -> FrameCtx {
        FrameCtx {
            frame_index: 0,
            time: 0.0,
            delta_time: 0.0,
            dirty: geom23_contracts::frame::DirtySet::empty(),
            ticket: None,
        }
    }

    #[test]
    fn set_clip_writes_a_local_rect_and_can_be_cleared() {
        let mut tree = LayerTree::new();
        let id = tree.mount(None, leaf("a"));
        assert!(tree.style(id).expect("在").clip.is_none());
        tree.set_clip(id, Some(square(4.0)));
        assert_eq!(tree.style(id).expect("在").clip, Some(square(4.0)));
        tree.set_clip(id, None);
        assert!(tree.style(id).expect("在").clip.is_none());
        // 号不存在时静默忽略，不 panic
        tree.set_clip(999, Some(square(1.0)));
    }

    #[test]
    fn poll_reports_the_worst_state_of_the_subtree() {
        let mut tree = LayerTree::new();
        let clean = tree.mount(None, probe_node("clean", square(2.0), false));
        assert_eq!(tree.poll(clean), LayerPoll::Clean);
        // 脏状态由内容给：换一个会报脏的叶来验
        let repainted = tree.mount(
            None,
            LayerNode::Leaf(Box::new(
                Probe::new("dirty", square(2.0), false).with_poll(LayerPoll::Repaint),
            )),
        );
        assert_eq!(tree.poll(repainted), LayerPoll::Repaint);
        assert_eq!(tree.poll_all(), LayerPoll::Repaint, "所有根取最坏");

        let relayout = tree.mount(
            None,
            LayerNode::Leaf(Box::new(
                Probe::new("layout", square(2.0), false).with_poll(LayerPoll::Relayout),
            )),
        );
        assert_eq!(tree.poll(relayout), LayerPoll::Relayout);
        assert_eq!(
            worse(LayerPoll::Relayout, LayerPoll::Repaint),
            LayerPoll::Relayout
        );
        assert_eq!(
            worse(LayerPoll::Clean, LayerPoll::Repaint),
            LayerPoll::Repaint
        );
        assert_eq!(worse(LayerPoll::Clean, LayerPoll::Clean), LayerPoll::Clean);
    }

    #[test]
    fn render_visible_skips_hidden_subtrees_and_counts_them_once() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    probe_node("a", square(10.0), false),
                    group(
                        vec![probe_node("b", square(10.0), false)],
                        LayerTree::default_style(),
                    ),
                    probe_node("c", square(10.0), false),
                ],
                LayerTree::default_style(),
            ),
        );
        let mut ctx = frame();
        let (rendered, skipped) = tree.render_visible(&mut ctx, root);
        assert_eq!((rendered, skipped), (3, 0));

        // 把内层组藏起来：整棵子树算一次跳过，孙节点不单独计
        let inner = tree.children(root)[1];
        let mut hidden = LayerTree::default_style();
        hidden.visible = false;
        tree.restyle(inner, hidden);
        let (rendered, skipped) = tree.render_visible(&mut ctx, root);
        assert_eq!((rendered, skipped), (2, 1));

        // 组半透明到 0 也一样不画
        let mut transparent = LayerTree::default_style();
        transparent.opacity = 0.0;
        tree.restyle(inner, transparent);
        assert_eq!(tree.render_visible(&mut ctx, root), (2, 1));
    }

    #[test]
    fn hit_point_prefers_the_topmost_sibling_and_respects_clip() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    probe_node("lower", square(10.0), true),
                    probe_node("upper", square(10.0), true),
                ],
                LayerTree::default_style(),
            ),
        );
        let hits = tree
            .hit_point(root, Point2D { x: 5.0, y: 5.0 })
            .expect("两个叶都命中，后者在上");
        assert_eq!(
            tree.get(hits.node).map(LayerSlot::tag),
            Some("upper"),
            "后声明的兄弟在上"
        );

        // 上层被裁掉一半，点落在裁剪外就退给下层
        let upper = hits.node;
        tree.set_clip(
            upper,
            Some(Rect2D {
                x: 0.0,
                y: 8.0,
                width: 10.0,
                height: 2.0,
            }),
        );
        let hits = tree
            .hit_point(root, Point2D { x: 5.0, y: 5.0 })
            .expect("下层接住");
        assert_eq!(tree.get(hits.node).map(LayerSlot::tag), Some("lower"));

        // 点出界：没人命中
        assert!(tree.hit_point(root, Point2D { x: 50.0, y: 50.0 }).is_none());
    }

    #[test]
    fn group_clip_rejects_the_whole_subtree_by_the_same_rect() {
        let mut tree = LayerTree::new();
        let mut styled = LayerTree::default_style();
        // 组被裁成左上 10×10，两片叶各自更大：出框的点整组不中。
        styled.clip = Some(square(10.0));
        let root = tree.mount(
            None,
            group(
                vec![
                    probe_node("wide", square(40.0), true),
                    probe_node("narrow", square(6.0), true),
                ],
                styled,
            ),
        );
        let hits = tree
            .hit_point(root, Point2D { x: 4.0, y: 4.0 })
            .expect("框内命中");
        assert_eq!(tree.get(hits.node).map(LayerSlot::tag), Some("narrow"));
        assert!(
            tree.hit_point(root, Point2D { x: 20.0, y: 20.0 }).is_none(),
            "框外的点即便落在宽叶里也被组裁剪拒绝"
        );
        assert!(
            tree.take_problems().is_empty(),
            "组裁剪已按同一矩形生效，不再报 Unsupported"
        );

        // 组不裁时同一位置照旧命中。
        let mut open = LayerTree::new();
        let root = open.mount(
            None,
            group(
                vec![probe_node("wide", square(40.0), true)],
                LayerTree::default_style(),
            ),
        );
        assert!(open.hit_point(root, Point2D { x: 20.0, y: 20.0 }).is_some());
    }

    /// 平移矩阵：行向量左乘口径，平移写最后一行（契约 §2.2）。
    fn translated(dx: f64, dy: f64) -> AffineTransform {
        AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [dx, dy, 0.0, 1.0],
        ])
    }

    #[test]
    fn hit_point_maps_the_point_into_each_child_space() {
        let mut tree = LayerTree::new();
        let (probe, paints) = Probe::new("moved", square(10.0), true).recording();
        let root = tree.mount(
            None,
            group(
                vec![LayerNode::Leaf(Box::new(probe))],
                LayerTree::default_style(),
            ),
        );
        let moved = tree.children(root)[0];
        tree.set_transform(moved, translated(100.0, 0.0));

        // 本层 (105, 5) 变到子层局部 (5, 5)：命中
        assert_eq!(
            tree.hit_point(root, Point2D { x: 105.0, y: 5.0 })
                .map(|hit| hit.node),
            Some(moved)
        );
        // 子层原位 (5, 5) 现在对应本层 (105, 5)，本层点 (5, 5) 落在子层之外
        assert!(tree.hit_point(root, Point2D { x: 5.0, y: 5.0 }).is_none());

        // 奇异变换（退化到零）：不猜位置，整支命中不到
        let flat = AffineTransform::from_rows([[0.0; 4]; 4]);
        tree.set_transform(moved, flat);
        assert!(tree.hit_point(root, Point2D { x: 0.0, y: 0.0 }).is_none());

        // 合成端把本层变换按 `LayerPaint` 交给内容：出图与命中共用同一份视图
        let mut ctx = frame();
        tree.render_visible(&mut ctx, root);
        assert!(
            tree.take_problems().is_empty(),
            "变换通道已接通，不再报 Unsupported"
        );
        assert_eq!(paints.borrow().len(), 1, "内容收到一次视图");
        assert_eq!(
            paints.borrow()[0].transform,
            flat,
            "拿到的就是本层（最后一次设的）变换"
        );
    }

    #[test]
    fn group_clip_is_judged_in_the_groups_own_space() {
        let mut tree = LayerTree::new();
        let mut styled = LayerTree::default_style();
        styled.clip = Some(square(50.0)); // 组局部坐标：左上 50×50
        let root = tree.mount(
            None,
            group(
                vec![group(vec![probe_node("wide", square(200.0), true)], styled)],
                LayerTree::default_style(),
            ),
        );
        let inner = tree.children(root)[0];
        tree.set_transform(inner, translated(100.0, 0.0)); // 组整体右移 100

        // 本层 (105, 5) → 组局部 (5, 5)：框内命中
        assert!(
            tree.hit_point(root, Point2D { x: 105.0, y: 5.0 }).is_some(),
            "裁剪是在组的局部坐标里判的，不是父层坐标"
        );
        // 本层 (5, 5) → 组局部 (-95, 5)：框外整组不中（叶自己铺满 200×200 也接不住）
        assert!(tree.hit_point(root, Point2D { x: 5.0, y: 5.0 }).is_none());
    }

    #[test]
    fn hit_ray_asks_contents_and_can_miss() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    probe_node("cold", square(10.0), false),
                    probe_node("hot", square(10.0), true),
                ],
                LayerTree::default_style(),
            ),
        );
        let ray = Ray3D {
            origin: Point3D::default(),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        };
        let hits = tree.hit_ray(root, ray).expect("热叶命中");
        assert_eq!(tree.get(hits.node).map(LayerSlot::tag), Some("hot"));
        assert_eq!(hits.hit.depth, 3.0, "射线命中的深度来自内容");

        let mut blind = LayerTree::new();
        let cold = blind.mount(None, probe_node("cold", square(10.0), false));
        assert!(blind.hit_ray(cold, ray).is_none());
    }

    #[test]
    fn bounds_unions_leaf_bounds_and_is_empty_for_an_empty_tree() {
        let mut tree = LayerTree::new();
        let root = tree.mount(
            None,
            group(
                vec![
                    probe_node("a", square(10.0), false),
                    probe_node(
                        "b",
                        Rect2D {
                            x: 20.0,
                            y: 5.0,
                            width: 4.0,
                            height: 4.0,
                        },
                        false,
                    ),
                ],
                LayerTree::default_style(),
            ),
        );
        assert_eq!(
            tree.bounds(root),
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 24.0,
                height: 10.0,
            }
        );
        assert_eq!(tree.bounds(999), Rect2D::default());
        assert_eq!(tree.preorder(root).len(), 3);
    }
}
