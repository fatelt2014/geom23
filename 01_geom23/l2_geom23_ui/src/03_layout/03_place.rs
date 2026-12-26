//! 排布（`ui.md` §7 的第二个签名）：先测量、后排布；支持主轴与交叉轴对齐、
//! 弹性权重、自身对齐、相对父组件的偏移。
//!
//! 输入是 [`crate::measure::SizeCache`] 里的测量结果，本文件不自己量；
//! 输出是一张前序的位置表（父在子前），绘制与命中都照它的顺序走。
//!
//! `Scroll` 按 `Column` / `Row` 排布并在排布时扣除 [`crate::flow::LayoutSpec`] 上的
//! `scroll_offset`（只移子组件、不改测量高；偏移上限与裁剪由调用方按视口约束）。
//! `List` 仍按 `Column` 排；`Flex` / `Grid` 按 `Stack` 排，二期按 ArkUI 规则补齐。

use geom23_contracts::base::{Point2D, Rect2D};

use crate::flow::{CrossAxisAlign, MainAxisAlign};
use crate::geom::{Axis, InsetsLayoutExt, Size};
use crate::id::NodeId;
use crate::measure::SizeCache;
use crate::tree::{ComponentTree, NodeKind};

/// 一个组件的最终位置（逻辑单位、Y 向下，`00_doc/00_契约.md` §2.6）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// 节点号。
    pub id: NodeId,
    /// 相对窗口客户区的位置与尺寸。
    pub rect: Rect2D,
}

impl Placement {
    /// 点是否落在本组件内（左闭右开，与 ArkUI 的命中口径一致）。
    pub fn contains(&self, point: Point2D) -> bool {
        let rect = self.rect;
        point.x >= rect.x
            && point.x < rect.x + rect.width
            && point.y >= rect.y
            && point.y < rect.y + rect.height
    }

    /// 包围盒面积，用于命中时挑最上层的最小节点。
    pub fn area(&self) -> f64 {
        self.rect.width.max(0.0) * self.rect.height.max(0.0)
    }
}

/// 排布一棵子树，返回前序位置表。
///
/// `origin` 是子树左上角在窗口客户区里的位置，`size` 是它在测量阶段定下的尺寸。
pub fn place_tree(
    tree: &ComponentTree,
    root: NodeId,
    origin: Point2D,
    size: Size,
    cache: &SizeCache,
) -> Vec<Placement> {
    let mut out = Vec::with_capacity(tree.len());
    place_node(tree, root, origin, size, cache, &mut out);
    out
}

fn place_node(
    tree: &ComponentTree,
    id: NodeId,
    origin: Point2D,
    size: Size,
    cache: &SizeCache,
    out: &mut Vec<Placement>,
) {
    let Some(node) = tree.node(id) else {
        return;
    };
    out.push(Placement {
        id,
        rect: Rect2D {
            x: origin.x,
            y: origin.y,
            width: size.width as f64,
            height: size.height as f64,
        },
    });
    if node.children.is_empty() {
        return;
    }

    let padding = node.attrs.padding;
    let mut content_origin = Point2D {
        x: origin.x + padding.left as f64 + node.attrs.offset.0 as f64,
        y: origin.y + padding.top as f64 + node.attrs.offset.1 as f64,
    };
    if node.kind == NodeKind::Scroll {
        let offset = f64::from(node.layout.scroll_offset.max(0.0));
        match node.layout.scroll_axis {
            Axis::Vertical => content_origin.y -= offset,
            Axis::Horizontal => content_origin.x -= offset,
        }
    }
    let content = Size::new(
        (size.width - padding.horizontal()).max(0.0),
        (size.height - padding.vertical()).max(0.0),
    );

    match node.kind {
        NodeKind::Row => place_line(
            tree,
            node,
            Axis::Horizontal,
            content_origin,
            content,
            cache,
            out,
        ),
        NodeKind::Column | NodeKind::List | NodeKind::Scroll => place_line(
            tree,
            node,
            Axis::Vertical,
            content_origin,
            content,
            cache,
            out,
        ),
        NodeKind::Stack | NodeKind::Flex | NodeKind::Grid | NodeKind::Custom(_) => {
            place_stack(tree, node, content_origin, content, cache, out)
        }
        // 叶子没有子组件，前面已经返回
        NodeKind::Text | NodeKind::Button | NodeKind::Image | NodeKind::TextInput => {}
    }
}

/// 一行 / 一列：先按权重分剩余主轴，再按主轴对齐摆位置、按交叉轴对齐摆交叉位置。
fn place_line(
    tree: &ComponentTree,
    node: &crate::tree::UiNode,
    axis: Axis,
    origin: Point2D,
    content: Size,
    cache: &SizeCache,
    out: &mut Vec<Placement>,
) {
    let count = node.children.len();
    if count == 0 {
        return;
    }
    let spacing = node.layout.spacing as f64;
    let content_main = axis.main_of(content) as f64;
    let content_cross = axis.cross_of(content) as f64;
    let avail_main = (content_main - spacing * (count as f64 - 1.0)).max(0.0);

    let mut sizes: Vec<Size> = Vec::with_capacity(count);
    let mut fixed_main = 0.0f64;
    let mut total_weight = 0.0f64;
    for child in &node.children {
        let measured = cache.get(*child).unwrap_or(Size::ZERO);
        sizes.push(measured);
        match tree.node(*child).map(|node| node.layout.weight) {
            Some(weight) if !weight.is_none() => total_weight += weight.0 as f64,
            _ => fixed_main += axis.main_of(measured) as f64,
        }
    }

    // 弹性子吃剩余主轴；显式交叉轴拉满的按内容交叉轴排。
    let free = (avail_main - fixed_main).max(0.0);
    for (index, child) in node.children.iter().enumerate() {
        let Some(child_node) = tree.node(*child) else {
            continue;
        };
        let weight = child_node.layout.weight;
        if !weight.is_none() && total_weight > 0.0 {
            let main = (free * weight.0 as f64 / total_weight) as f32;
            match axis {
                Axis::Horizontal => sizes[index].width = main,
                Axis::Vertical => sizes[index].height = main,
            }
        }
        if node.layout.align_for_child(&child_node.layout) == CrossAxisAlign::Stretch {
            match axis {
                Axis::Horizontal => sizes[index].height = content.height,
                Axis::Vertical => sizes[index].width = content.width,
            }
        }
    }

    let used: f64 = sizes
        .iter()
        .map(|size| axis.main_of(*size) as f64)
        .sum::<f64>()
        + spacing * (count as f64 - 1.0);
    let leftover = (content_main - used).max(0.0);
    let (start, extra_gap) = match node.layout.main_align {
        MainAxisAlign::Start => (0.0, 0.0),
        MainAxisAlign::Center => (leftover / 2.0, 0.0),
        MainAxisAlign::End => (leftover, 0.0),
        MainAxisAlign::SpaceBetween => {
            let gap = if count > 1 {
                leftover / (count as f64 - 1.0)
            } else {
                0.0
            };
            (0.0, gap)
        }
        MainAxisAlign::SpaceAround => {
            let gap = leftover / count as f64;
            (gap / 2.0, gap)
        }
        MainAxisAlign::SpaceEvenly => {
            let gap = leftover / (count as f64 + 1.0);
            (gap, gap)
        }
    };

    let base_main = match axis {
        Axis::Horizontal => origin.x,
        Axis::Vertical => origin.y,
    };
    let base_cross = match axis {
        Axis::Horizontal => origin.y,
        Axis::Vertical => origin.x,
    };
    let mut cursor = base_main + start;
    for (index, child) in node.children.iter().enumerate() {
        let size = sizes[index];
        let align = tree
            .node(*child)
            .map(|child_node| node.layout.align_for_child(&child_node.layout))
            .unwrap_or(CrossAxisAlign::Start);
        let cross_extent = axis.cross_of(size) as f64;
        let cross_offset = match align {
            CrossAxisAlign::Start | CrossAxisAlign::Stretch => 0.0,
            CrossAxisAlign::Center => (content_cross - cross_extent) / 2.0,
            CrossAxisAlign::End => content_cross - cross_extent,
        };
        let cross_pos = base_cross + cross_offset;
        let (x, y) = match axis {
            Axis::Horizontal => (cursor, cross_pos),
            Axis::Vertical => (cross_pos, cursor),
        };
        place_node(tree, *child, Point2D { x, y }, size, cache, out);
        cursor += axis.main_of(size) as f64 + spacing + extra_gap;
    }
}

/// 叠放：每个子按容器的主轴 / 交叉轴对齐落在内容区里。
fn place_stack(
    tree: &ComponentTree,
    node: &crate::tree::UiNode,
    origin: Point2D,
    content: Size,
    cache: &SizeCache,
    out: &mut Vec<Placement>,
) {
    for child in &node.children {
        let size = cache.get(*child).unwrap_or(Size::ZERO);
        let x = origin.x
            + match node.layout.cross_align {
                CrossAxisAlign::Start | CrossAxisAlign::Stretch => 0.0,
                CrossAxisAlign::Center => (content.width - size.width) as f64 / 2.0,
                CrossAxisAlign::End => (content.width - size.width) as f64,
            };
        let y = origin.y
            + match node.layout.main_align {
                MainAxisAlign::Start
                | MainAxisAlign::SpaceBetween
                | MainAxisAlign::SpaceAround
                | MainAxisAlign::SpaceEvenly => 0.0,
                MainAxisAlign::Center => (content.height - size.height) as f64 / 2.0,
                MainAxisAlign::End => (content.height - size.height) as f64,
            };
        place_node(tree, *child, Point2D { x, y }, size, cache, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::text::{TextMeasure, TextMetrics, TextStyle};

    use crate::attr::CommonAttrs;
    use crate::flow::LayoutSpec;
    use crate::geom::{Insets, SizeConstraint};
    use crate::measure::measure_node;
    use crate::tree::TextRun;

    struct StubText;

    impl TextMeasure for StubText {
        fn measure(&self, text: &str, style: &TextStyle, max_width: f32) -> TextMetrics {
            let advance = text.chars().count() as f32 * style.size * 0.5;
            TextMetrics {
                advance: advance.min(max_width),
                ascent: style.size * 0.8,
                descent: style.size * 0.2,
                line_count: 1,
            }
        }
    }

    fn style() -> TextStyle {
        TextStyle::new(10.0, 400)
    }

    fn leaf(tree: &mut ComponentTree, parent: NodeId) -> NodeId {
        tree.insert_with(
            Some(parent),
            NodeKind::Text,
            CommonAttrs::default(),
            LayoutSpec::default(),
            Some(TextRun::new("一二", style())),
        )
        .unwrap()
    }

    #[test]
    fn column_stacks_children_in_declaration_order_with_padding_and_spacing() {
        let mut tree = ComponentTree::new();
        let column = tree
            .insert_with(
                None,
                NodeKind::Column,
                CommonAttrs::default()
                    .with_padding(Insets::all(10.0))
                    .with_size(Some(100.0), Some(100.0)),
                LayoutSpec {
                    spacing: 4.0,
                    ..LayoutSpec::default()
                },
                None,
            )
            .unwrap();
        let first = leaf(&mut tree, column);
        let second = leaf(&mut tree, column);

        let mut cache = SizeCache::new();
        let root_size = measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        let placements = place_tree(&tree, column, Point2D { x: 0.0, y: 0.0 }, root_size, &cache);

        assert_eq!(placements.len(), 3);
        assert_eq!(
            placements[0].rect,
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0
            }
        );
        assert_eq!(placements[1].id, first);
        assert_eq!(
            placements[1].rect,
            Rect2D {
                x: 10.0,
                y: 10.0,
                width: 10.0,
                height: 10.0
            }
        );
        assert_eq!(placements[2].id, second);
        assert_eq!(
            placements[2].rect,
            Rect2D {
                x: 10.0,
                y: 24.0,
                width: 10.0,
                height: 10.0
            }
        );
    }

    #[test]
    fn scroll_offset_shifts_children_without_changing_measured_size() {
        let mut tree = ComponentTree::new();
        let root = tree.insert(None, NodeKind::Column).unwrap();
        let scroll = crate::scroll::Scroll::new()
            .with_offset(30.0)
            .with_attrs(CommonAttrs::default().with_size(Some(100.0), Some(40.0)))
            .build(&mut tree, Some(root))
            .unwrap();
        let first = leaf(&mut tree, scroll);
        let second = leaf(&mut tree, scroll);

        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            root,
            SizeConstraint::loose(Size::new(100.0, 40.0)),
            &StubText,
            &mut cache,
        );
        assert_eq!(size, Size::new(100.0, 40.0), "测量不扣滚动偏移");
        let placements = place_tree(&tree, root, Point2D { x: 5.0, y: 10.0 }, size, &cache);
        let first_rect = placements.iter().find(|p| p.id == first).unwrap().rect;
        let second_rect = placements.iter().find(|p| p.id == second).unwrap().rect;
        assert_eq!((first_rect.x, first_rect.y), (5.0, -20.0));
        assert_eq!((second_rect.x, second_rect.y), (5.0, -10.0));
    }

    #[test]
    fn center_and_end_align_shift_along_main_axis() {
        let build = |align: MainAxisAlign| {
            let mut tree = ComponentTree::new();
            let row = tree
                .insert_with(
                    None,
                    NodeKind::Row,
                    CommonAttrs::default().with_size(Some(100.0), Some(20.0)),
                    LayoutSpec {
                        main_align: align,
                        cross_align: CrossAxisAlign::Center,
                        ..LayoutSpec::default()
                    },
                    None,
                )
                .unwrap();
            leaf(&mut tree, row);
            let mut cache = SizeCache::new();
            let size = measure_node(&tree, row, SizeConstraint::UNBOUNDED, &StubText, &mut cache);
            place_tree(&tree, row, Point2D { x: 0.0, y: 0.0 }, size, &cache)
        };

        let centered = build(MainAxisAlign::Center);
        assert_eq!(centered[1].rect.x, 45.0);
        assert_eq!(centered[1].rect.y, 5.0);

        let ended = build(MainAxisAlign::End);
        assert_eq!(ended[1].rect.x, 90.0);
    }

    #[test]
    fn weighted_child_takes_the_remaining_main_axis() {
        let mut tree = ComponentTree::new();
        let row = tree
            .insert_with(
                None,
                NodeKind::Row,
                CommonAttrs::default().with_size(Some(100.0), Some(20.0)),
                LayoutSpec::default(),
                None,
            )
            .unwrap();
        leaf(&mut tree, row); // 10 宽，固定
        let flexible = tree
            .insert_with(
                Some(row),
                NodeKind::Text,
                CommonAttrs::default(),
                LayoutSpec {
                    weight: crate::flow::FlexWeight::new(1.0),
                    ..LayoutSpec::default()
                },
                Some(TextRun::new("一二", style())),
            )
            .unwrap();

        let mut cache = SizeCache::new();
        let size = measure_node(&tree, row, SizeConstraint::UNBOUNDED, &StubText, &mut cache);
        let placements = place_tree(&tree, row, Point2D { x: 0.0, y: 0.0 }, size, &cache);
        let flexible_rect = placements
            .iter()
            .find(|placement| placement.id == flexible)
            .unwrap()
            .rect;
        assert_eq!(flexible_rect.x, 10.0);
        assert_eq!(flexible_rect.width, 90.0);
    }

    #[test]
    fn placement_hit_test_is_half_open() {
        let placement = Placement {
            id: NodeId::new(1),
            rect: Rect2D {
                x: 10.0,
                y: 10.0,
                width: 20.0,
                height: 20.0,
            },
        };
        assert!(placement.contains(Point2D { x: 10.0, y: 10.0 }));
        assert!(placement.contains(Point2D { x: 29.9, y: 29.9 }));
        assert!(!placement.contains(Point2D { x: 30.0, y: 20.0 }));
        assert_eq!(placement.area(), 400.0);
    }
}
