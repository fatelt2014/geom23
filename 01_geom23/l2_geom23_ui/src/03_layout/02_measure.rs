//! 测量（`ui.md` §7 的第一个签名）：按父给的限制算自身大小，只走发生变化的分支。
//!
//! 文字尺寸只经契约 `text::TextMeasure` 拿（`00_doc/00_契约.md` §6 `text`）：
//! 本层不碰字体、整形与字形缓存（那是 `geom23_text` 的事）。
//!
//! TODO(二期)：`Scroll` / `List` 现在按 `Column` 量、`Flex` / `Grid` 按 `Stack` 量，
//! 差异（滚动容器的主轴无界、`Flex` 的换行、`Grid` 的列宽分配）二期按 ArkUI 规则补齐。

use geom23_contracts::text::TextMeasure;

use crate::geom::{Axis, InsetsLayoutExt, Size, SizeConstraint};
use crate::id::NodeId;
use crate::image_source::ImageStore;
use crate::tree::{ComponentTree, NodeKind, UiNode};

/// 行高兜底倍率：样式的 `line_height` 为 0 时按「字号 × 本值」折算。
pub const FALLBACK_LINE_HEIGHT: f32 = 1.4;

/// 测量入口（`ui.md` §7）：按父给的限制算自身大小。
pub trait Measure {
    /// 测量自身。
    fn measure(&mut self, constraint: &SizeConstraint) -> Size;
}

/// 尺寸缓存，按节点号下标。
///
/// 骨架期的失效粒度是「整枝」：约束变了就 [`SizeCache::invalidate`] 那一枝，
/// 与 `ui.md` §7「只测量发生变化的分支」一致。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SizeCache {
    sizes: Vec<Option<Size>>,
}

impl SizeCache {
    /// 空缓存。
    pub fn new() -> Self {
        Self::default()
    }

    /// 取某节点的测量结果。
    pub fn get(&self, id: NodeId) -> Option<Size> {
        self.sizes.get(id.raw() as usize).copied().flatten()
    }

    /// 记某节点的测量结果。
    pub fn set(&mut self, id: NodeId, size: Size) {
        let index = id.raw() as usize;
        if self.sizes.len() <= index {
            self.sizes.resize(index + 1, None);
        }
        self.sizes[index] = Some(size);
    }

    /// 已缓存节点数。
    pub fn len(&self) -> usize {
        self.sizes.iter().filter(|slot| slot.is_some()).count()
    }

    /// 是否没有任何缓存。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 全清。
    pub fn clear(&mut self) {
        self.sizes.clear();
    }

    /// 作废一整枝（含 `root`）：父改尺寸、字体换了、文字改了都走它。
    pub fn invalidate(&mut self, tree: &ComponentTree, root: NodeId) {
        let mut stack = vec![root];
        while let Some(current) = stack.pop() {
            let index = current.raw() as usize;
            if let Some(slot) = self.sizes.get_mut(index) {
                *slot = None;
            }
            if let Some(node) = tree.node(current) {
                stack.extend(node.children.iter().copied());
            }
        }
    }
}

/// 以某棵子树为根的单点测量器：把「树 + 根 + 度量入口 + 缓存」包成 [`Measure`]。
pub struct NodeMeasurer<'a> {
    tree: &'a ComponentTree,
    root: NodeId,
    text: &'a dyn TextMeasure,
    cache: &'a mut SizeCache,
}

impl<'a> NodeMeasurer<'a> {
    /// 构造。
    pub fn new(
        tree: &'a ComponentTree,
        root: NodeId,
        text: &'a dyn TextMeasure,
        cache: &'a mut SizeCache,
    ) -> Self {
        Self {
            tree,
            root,
            text,
            cache,
        }
    }
}

impl Measure for NodeMeasurer<'_> {
    fn measure(&mut self, constraint: &SizeConstraint) -> Size {
        measure_node(self.tree, self.root, *constraint, self.text, self.cache)
    }
}

/// 量一个节点（命中缓存就直接夹约束返回）。
///
/// 图片没有像素来源时按零固有尺寸兜底（显式宽高仍由 [`CommonAttrs::resolve`] 生效）；
/// 需要按图片句柄取固有尺寸请用 [`measure_node_with_images`]。
pub fn measure_node(
    tree: &ComponentTree,
    id: NodeId,
    constraint: SizeConstraint,
    text: &dyn TextMeasure,
    cache: &mut SizeCache,
) -> Size {
    measure_node_inner(tree, id, constraint, text, cache, None)
}

/// 带图片像素表的单点测量：`NodeKind::Image` 节点按句柄查 [`ImageStore`] 的宽高作固有尺寸。
pub fn measure_node_with_images(
    tree: &ComponentTree,
    id: NodeId,
    constraint: SizeConstraint,
    text: &dyn TextMeasure,
    cache: &mut SizeCache,
    images: &ImageStore,
) -> Size {
    measure_node_inner(tree, id, constraint, text, cache, Some(images))
}

fn measure_node_inner(
    tree: &ComponentTree,
    id: NodeId,
    constraint: SizeConstraint,
    text: &dyn TextMeasure,
    cache: &mut SizeCache,
    images: Option<&ImageStore>,
) -> Size {
    if let Some(cached) = cache.get(id) {
        return constraint.constrain(cached);
    }
    let Some(node) = tree.node(id) else {
        return constraint.constrain(Size::ZERO);
    };
    let inner = constraint.shrink(node.attrs.padding);
    let intrinsic = match node.kind {
        NodeKind::Text | NodeKind::Button | NodeKind::TextInput => measure_text(node, inner, text),
        NodeKind::Image => measure_image(node, images),
        NodeKind::Row => measure_line(tree, node, inner, Axis::Horizontal, text, cache, images),
        NodeKind::Column | NodeKind::List | NodeKind::Scroll => {
            measure_line(tree, node, inner, Axis::Vertical, text, cache, images)
        }
        NodeKind::Stack | NodeKind::Flex | NodeKind::Grid => {
            measure_stack(tree, node, inner, text, cache, images)
        }
        // 产品侧的自定义身份（`ant:*`）是叶子，但**带文字**：按文字量，否则按钮宽度永远是 0。
        NodeKind::Custom(_) if node.text.is_some() => measure_text(node, inner, text),
        NodeKind::Custom(_) => Size::ZERO,
    };
    let padding = node.attrs.padding;
    let padded = Size::new(
        intrinsic.width + padding.horizontal(),
        intrinsic.height + padding.vertical(),
    );
    let resolved = node.attrs.resolve(padded, constraint);
    cache.set(id, resolved);
    resolved
}

/// 文字类叶子：推进量给宽，行数 × 行高给高。
fn measure_text(node: &UiNode, inner: SizeConstraint, text: &dyn TextMeasure) -> Size {
    let Some(run) = node.text.as_ref() else {
        return Size::ZERO;
    };
    let metrics = text.measure(&run.text, &run.style, inner.max.width);
    let width = metrics.advance.min(inner.max.width);
    let line_height = if run.style.line_height > 0.0 {
        run.style.line_height
    } else {
        run.style.size * FALLBACK_LINE_HEIGHT
    };
    // 契约只给「首行 ascent + 末行 descent」：单行就是两者之和，
    // 多行再加上中间几行的行高（行盒逐行位置要等契约补入口，见 lib.rs 交接提醒第 2 条）。
    let height = if metrics.line_count <= 1 {
        metrics.ascent + metrics.descent
    } else {
        (metrics.line_count as f32 - 1.0) * line_height + metrics.ascent + metrics.descent
    };
    Size::new(width, height)
}

/// 图片：按句柄从 [`ImageStore`] 取像素宽高作固有尺寸；没登记或没给表就是 0，
/// 显式宽高仍由 [`CommonAttrs::resolve`] 兜。
fn measure_image(node: &UiNode, images: Option<&ImageStore>) -> Size {
    node.image
        .and_then(|reference| images?.intrinsic_size(reference))
        .unwrap_or(Size::ZERO)
}

/// 一行 / 一列：主轴累加、交叉轴取大；弹性子不参与主轴累加（它吃剩余空间）。
#[allow(clippy::too_many_arguments)]
fn measure_line(
    tree: &ComponentTree,
    node: &UiNode,
    inner: SizeConstraint,
    axis: Axis,
    text: &dyn TextMeasure,
    cache: &mut SizeCache,
    images: Option<&ImageStore>,
) -> Size {
    let mut main = 0.0f32;
    let mut cross = 0.0f32;
    for (index, child) in node.children.iter().enumerate() {
        let child_size = measure_node_inner(tree, *child, inner, text, cache, images);
        let weighted = tree
            .node(*child)
            .map(|node| !node.layout.weight.is_none())
            .unwrap_or(false);
        if weighted {
            continue;
        }
        if index > 0 {
            main += node.layout.spacing;
        }
        main += axis.main_of(child_size);
        cross = cross.max(axis.cross_of(child_size));
    }
    match axis {
        Axis::Horizontal => Size::new(main, cross),
        Axis::Vertical => Size::new(cross, main),
    }
}

/// 叠放：取子组件的最大外包。
fn measure_stack(
    tree: &ComponentTree,
    node: &UiNode,
    inner: SizeConstraint,
    text: &dyn TextMeasure,
    cache: &mut SizeCache,
    images: Option<&ImageStore>,
) -> Size {
    let mut size = Size::ZERO;
    for child in &node.children {
        let child_size = measure_node_inner(tree, *child, inner, text, cache, images);
        size.width = size.width.max(child_size.width);
        size.height = size.height.max(child_size.height);
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::text::{TextMetrics, TextStyle};

    use crate::attr::CommonAttrs;
    use crate::flow::LayoutSpec;
    use crate::tree::TextRun;

    /// 固定度量的桩：每字 0.5 字号宽，ascent 0.8 / descent 0.2 字号高。
    struct StubText;

    impl TextMeasure for StubText {
        fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> TextMetrics {
            let advance = text.chars().count() as f32 * style.size * 0.5;
            let line_count = if max_width > 0.0 && advance > max_width {
                (advance / max_width).ceil() as u32
            } else {
                1
            };
            TextMetrics {
                advance,
                ascent: style.size * 0.8,
                descent: style.size * 0.2,
                line_count,
            }
        }
    }

    fn style(size: f32) -> TextStyle {
        TextStyle::new(size, 400)
    }

    /// 产品侧身份（`ant:*`）是叶子但带文字：必须按文字量，否则按钮宽度永远是 0。
    #[test]
    fn custom_leaf_with_text_measures_by_its_text() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let labelled = tree
            .insert_with(
                Some(root),
                NodeKind::Custom("ant:button"),
                CommonAttrs::default(),
                LayoutSpec::default(),
                Some(TextRun::new("确定", style(10.0))),
            )
            .unwrap();
        let textless = tree
            .insert_with(
                Some(root),
                NodeKind::Custom("ant:icon"),
                CommonAttrs::default(),
                LayoutSpec::default(),
                None,
            )
            .unwrap();
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            labelled,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        assert_eq!(size.width, 10.0, "两字 × 10 × 0.5");
        assert!((size.height - 10.0).abs() < 1e-6, "ascent + descent");
        let mut cache = SizeCache::new();
        let empty = measure_node(
            &tree,
            textless,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        assert_eq!(empty, Size::ZERO, "没文字的图标仍不给固有大小的猜测");
    }

    fn text_node(tree: &mut ComponentTree, parent: NodeId, content: &str) -> NodeId {
        tree.insert_with(
            Some(parent),
            NodeKind::Text,
            CommonAttrs::default(),
            LayoutSpec::default(),
            Some(TextRun::new(content, style(10.0))),
        )
        .unwrap()
    }

    #[test]
    fn text_leaf_measures_by_advance_and_line_height() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let text_id = text_node(&mut tree, root, "三四"); // 2 字 × 10 × 0.5 = 10 宽
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            text_id,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        assert_eq!(size, Size::new(10.0, 10.0));
        assert_eq!(cache.get(text_id), Some(size));
    }

    #[test]
    fn wrapped_text_adds_middle_lines() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let text_id = text_node(&mut tree, root, "一二三四"); // 宽 20，限宽 10 → 两行
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            text_id,
            SizeConstraint::loose(Size::new(10.0, 100.0)),
            &StubText,
            &mut cache,
        );
        // 宽夹到 10；高 = 1 行行高(10 × 1.4) + ascent 8 + descent 2
        assert_eq!(size.width, 10.0);
        assert!((size.height - 24.0).abs() < 1e-4);
    }

    #[test]
    fn row_and_column_accumulate_main_axis_with_padding() {
        let mut tree = ComponentTree::new();
        let row = tree
            .insert_with(
                None,
                NodeKind::Row,
                CommonAttrs::default().with_padding(crate::geom::Insets::all(5.0)),
                LayoutSpec {
                    spacing: 4.0,
                    ..LayoutSpec::default()
                },
                None,
            )
            .unwrap();
        text_node(&mut tree, row, "一二"); // 10 × 10
        text_node(&mut tree, row, "三四"); // 10 × 10

        let mut cache = SizeCache::new();
        let size = measure_node(&tree, row, SizeConstraint::UNBOUNDED, &StubText, &mut cache);
        assert_eq!(size, Size::new(34.0, 20.0)); // 10 + 4 + 10 + 内边距 10
    }

    #[test]
    fn invalidate_drops_a_whole_branch() {
        let mut tree = ComponentTree::new();
        let column = tree.insert(None, NodeKind::Column).unwrap();
        let text_id = text_node(&mut tree, column, "一二");
        let mut cache = SizeCache::new();
        measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        assert_eq!(cache.len(), 2);

        cache.invalidate(&tree, column);
        assert!(cache.is_empty());
        assert_eq!(cache.get(text_id), None);
    }

    #[test]
    fn measurer_trait_matches_free_function() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let text_id = text_node(&mut tree, root, "一二三四五"); // 25 宽
        let mut cache = SizeCache::new();
        let mut measurer = NodeMeasurer::new(&tree, text_id, &StubText, &mut cache);
        assert_eq!(
            measurer.measure(&SizeConstraint::UNBOUNDED),
            Size::new(25.0, 10.0)
        );
    }

    #[test]
    fn image_node_uses_store_pixels_as_intrinsic_size() {
        let mut store = ImageStore::new();
        let desc = geom23_image::buffer::ImageDesc::new(
            geom23_contracts::base::Extent2D {
                width: 320,
                height: 180,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        );
        let reference = store.add(geom23_image::buffer::ImageBuffer::new(desc));
        let mut tree = ComponentTree::new();
        let image = tree.insert(None, NodeKind::Image).unwrap();
        assert!(tree.update_image(image, Some(reference)));
        let mut cache = SizeCache::new();
        let size = measure_node_with_images(
            &tree,
            image,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
            &store,
        );
        assert_eq!(size, Size::new(320.0, 180.0));
        // 没给像素表时仍退回零固有尺寸，不改变既有调用方口径。
        cache.clear();
        assert_eq!(
            measure_node(
                &tree,
                image,
                SizeConstraint::UNBOUNDED,
                &StubText,
                &mut cache
            ),
            Size::ZERO
        );
        // 显式宽高优先。
        tree.update_attrs(image, |attrs| attrs.width = Some(100.0));
        cache.clear();
        assert_eq!(
            measure_node_with_images(
                &tree,
                image,
                SizeConstraint::UNBOUNDED,
                &StubText,
                &mut cache,
                &store
            ),
            Size::new(100.0, 180.0)
        );
    }
}
