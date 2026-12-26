//! 录制（`ui.md` §9）：把位置表 + 组件属性翻成绘制列表，并给出挂进合成树的那一层
//! [`UiLayer`]（实现契约 `layer::LayerContent`）。
//!
//! 顺序与 `ui.md` §9 一致：裁剪 → 背景 → 边框 → 图片 → 文字。父在子前，后画的盖先画的。
//!
//! TODO(四期)：出现 / 消失过渡（[`crate::transition`]）还没在录制里生效，
//! 生效后要按补间值改写 `opacity` 与位置，再进列表。

use geom23_contracts::base::{Color4, Point2D, Rect2D};
use geom23_contracts::frame::FrameCtx;
use geom23_contracts::hit::{Hit, InstanceId, RayOrPoint};
use geom23_contracts::layer::{LayerContent, LayerPoll};
use geom23_contracts::theme::{ColorRole, ColorScheme, Theme};

use crate::display_list::DisplayList;
use crate::geom::Size;
use crate::id::NodeId;
use crate::op::DrawOp;
use crate::place::Placement;
use crate::tree::{ComponentTree, NodeKind};

/// 主题里查不到颜色时用的兜底：暗色面板底色（与 `ColorScheme::Dark` 的意图一致，数值由应用侧覆盖）。
pub const FALLBACK_SURFACE: Color4 = Color4 {
    r: 0.12,
    g: 0.12,
    b: 0.14,
    a: 1.0,
};

/// 录制器。
pub struct Recorder<'a> {
    theme: &'a Theme,
}

impl<'a> Recorder<'a> {
    /// 由主题构造（`ui.md` §12：主题数值只由应用侧给，UI 只管用）。
    pub fn new(theme: &'a Theme) -> Self {
        Self { theme }
    }

    /// 取一个颜色令牌；主题里没有这个令牌就退回兜底色。
    ///
    /// 查色与「缺角色」的判定只有契约 `Theme::color_or` 一处，本层只给兜底常量。
    pub fn color(&self, role: ColorRole) -> Color4 {
        self.theme.color_or(role, FALLBACK_SURFACE)
    }

    /// 当前方案。
    pub fn scheme(&self) -> ColorScheme {
        self.theme.scheme
    }

    /// 单节点录制：与 [`Recorder::record`] 同一顺序（裁剪 → 底 → 框 → 图 → 字）。
    ///
    /// 给「自己决定谁来画某个节点」的消费方用：product 壳对 `ant:*` 叶子走自己的绘制分派，
    /// 对原生节点回落到这里，两边顺序与配方都不另写一份。
    /// 不可见或透明度为 0 直接给空表。
    pub fn record_node(&self, node: &crate::tree::UiNode, rect: Rect2D) -> Vec<DrawOp> {
        let mut out = Vec::new();
        if !node.attrs.visible || node.attrs.opacity <= 0.0 {
            return out;
        }
        if node.attrs.clip {
            out.push(DrawOp::Clip { rect });
        }
        if let Some(color) = self.background_of(node) {
            if node.attrs.radius > 0.0 {
                out.push(DrawOp::RoundRect {
                    rect,
                    radius: node.attrs.radius,
                    color,
                });
            } else {
                out.push(DrawOp::Rect { rect, color });
            }
        }
        if let Some(border) = node.attrs.border {
            out.push(DrawOp::Border {
                rect,
                radius: node.attrs.radius,
                border,
            });
        }
        if let Some(image) = node.image {
            out.push(DrawOp::Image {
                rect: content_box(node, rect),
                image,
            });
        }
        // 有文字就出文字指令：不按 `NodeKind::has_text` 卡（那只涵盖原生 `Text` / `Button` /
        // `TextInput`）。product 的 `ant:*` 叶子是 `Custom`，文字同样要画，卡了就等于让
        // product 侧再写一份配方（2026-12-26 收口）。
        if let Some(run) = node.text.clone() {
            // `run.color`（`None` 沿用主题 `TextPrimary`）原样带进指令，
            // 上色在 render / soft 的文字光栅一侧（裁定 2026-12-25）。
            out.push(DrawOp::Text {
                rect: content_box(node, rect),
                run,
            });
        }
        out
    }

    /// 按位置表录制：位置表是前序（父在子前），因此绘制顺序天然正确。
    pub fn record(&self, tree: &ComponentTree, placements: &[Placement]) -> DisplayList {
        let mut list = DisplayList::new();
        for placement in placements {
            let Some(node) = tree.node(placement.id) else {
                continue;
            };
            // 单节点配方只有 `record_node` 一份，这里只负责按前序拼起来。
            for op in self.record_node(node, placement.rect) {
                list.push(op);
            }
        }
        list
    }

    /// 背景色：显式背景优先，按钮没给背景就用强调色（`ui.md` §6.1 的组件默认外观）。
    fn background_of(&self, node: &crate::tree::UiNode) -> Option<Color4> {
        node.attrs.background.or(match node.kind {
            NodeKind::Button => Some(self.color(ColorRole::Accent)),
            NodeKind::TextInput => Some(self.color(ColorRole::SurfaceAlt)),
            _ => None,
        })
    }
}

/// 内容盒：抠掉内边距（缩没了就退化成零尺寸，不给负数）。
///
/// 文字与图像落在内容盒里，底色与边框占整个盒——这是全仓唯一一份口径，
/// product 的 `ant:*` 绘制分派也转发这里，不再自己写一遍（2026-12-26 收口）。
pub fn content_box(node: &crate::tree::UiNode, rect: Rect2D) -> Rect2D {
    let padding = node.attrs.padding;
    Rect2D {
        x: rect.x + f64::from(padding.left),
        y: rect.y + f64::from(padding.top),
        width: (rect.width - f64::from(padding.left + padding.right)).max(0.0),
        height: (rect.height - f64::from(padding.top + padding.bottom)).max(0.0),
    }
}

/// 挂进合成树的一层 UI 内容（`00_doc/00_契约.md` §6 `layer::LayerContent`）。
///
/// 绘制列表由 [`Recorder::record`] 生成后经 [`UiLayer::refresh`] 交进来；
/// `render` 阶段本层只对齐帧号并把「有新列表」这一事实传出去，真正的像素归 `geom23_render`。
pub struct UiLayer {
    root: NodeId,
    size: Size,
    list: DisplayList,
    placements: Vec<Placement>,
    frames: u64,
    dirty: bool,
}

impl UiLayer {
    /// 由根节点与内容区尺寸构造。
    pub fn new(root: NodeId, size: Size) -> Self {
        Self {
            root,
            size,
            list: DisplayList::new(),
            placements: Vec::new(),
            frames: 0,
            dirty: true,
        }
    }

    /// 换一份绘制列表与位置表（一帧一次）。
    pub fn refresh(&mut self, list: DisplayList, placements: Vec<Placement>) {
        self.list = list;
        self.placements = placements;
        self.dirty = true;
    }

    /// 根节点。
    pub fn root(&self) -> NodeId {
        self.root
    }

    /// 当前绘制列表。
    pub fn list(&self) -> &DisplayList {
        &self.list
    }

    /// 当前位置表。
    pub fn placements(&self) -> &[Placement] {
        &self.placements
    }

    /// 已渲染帧数。
    pub fn frames(&self) -> u64 {
        self.frames
    }
}

impl LayerContent for UiLayer {
    fn tag(&self) -> &'static str {
        "ui"
    }

    fn bounds(&self) -> Rect2D {
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: self.size.width as f64,
            height: self.size.height as f64,
        }
    }

    fn poll(&mut self) -> LayerPoll {
        if std::mem::take(&mut self.dirty) {
            LayerPoll::Repaint
        } else {
            LayerPoll::Clean
        }
    }

    fn render(&mut self, _frame: &mut FrameCtx) {
        self.frames += 1;
    }

    fn hit(&self, at: RayOrPoint) -> Option<Hit> {
        let RayOrPoint::Point(point) = at else {
            // UI 是 2D 层，射线不参与命中（3D 命中归 scene3d）
            return None;
        };
        let placement = self
            .placements
            .iter()
            .rev()
            .find(|placement| placement.contains(point))?;
        Some(Hit {
            instance_id: InstanceId(placement.id.raw()),
            depth: 0.0,
            uv: Point2D {
                x: point.x - placement.rect.x,
                y: point.y - placement.rect.y,
            },
            extra: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::text::{TextMeasure, TextMetrics, TextStyle};
    use geom23_contracts::window::Insets;

    use crate::attr::CommonAttrs;
    use crate::flow::LayoutSpec;
    use crate::geom::SizeConstraint;
    use crate::measure::{measure_node, SizeCache};
    use crate::place::place_tree;
    use crate::tree::TextRun;

    struct StubText;

    impl TextMeasure for StubText {
        fn measure(&self, text: &str, style: &TextStyle, _max_width: f32) -> TextMetrics {
            TextMetrics {
                advance: text.chars().count() as f32 * style.size,
                ascent: style.size * 0.8,
                descent: style.size * 0.2,
                line_count: 1,
            }
        }
    }

    fn style() -> TextStyle {
        TextStyle::new(10.0, 400)
    }

    fn theme() -> Theme {
        Theme {
            scheme: ColorScheme::Dark,
            colors: vec![
                geom23_contracts::theme::ThemeColor {
                    role: ColorRole::Accent,
                    color: Color4 {
                        r: 0.0,
                        g: 0.4,
                        b: 1.0,
                        a: 1.0,
                    },
                },
                geom23_contracts::theme::ThemeColor {
                    role: ColorRole::Surface,
                    color: FALLBACK_SURFACE,
                },
            ],
            typography: Default::default(),
            shape: Default::default(),
            spacing: Default::default(),
        }
    }

    fn build() -> (ComponentTree, NodeId) {
        let mut tree = ComponentTree::new();
        let column = tree
            .insert_with(
                None,
                NodeKind::Column,
                CommonAttrs::default()
                    .with_size(Some(100.0), Some(50.0))
                    .with_background(Color4 {
                        r: 0.2,
                        g: 0.2,
                        b: 0.2,
                        a: 1.0,
                    }),
                LayoutSpec::default(),
                None,
            )
            .unwrap();
        tree.insert_with(
            Some(column),
            NodeKind::Button,
            CommonAttrs::default().with_radius(4.0),
            LayoutSpec::default(),
            Some(TextRun::new("确定", style())),
        )
        .unwrap();
        (tree, column)
    }

    #[test]
    fn record_emits_background_then_text_in_draw_order() {
        let (tree, column) = build();
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        let placements = place_tree(&tree, column, Point2D { x: 0.0, y: 0.0 }, size, &cache);

        let theme = theme();
        let list = Recorder::new(&theme).record(&tree, &placements);
        // 列背景 → 按钮圆角底（强调色） → 按钮文字
        assert_eq!(list.len(), 3);
        assert!(matches!(list.ops()[0], DrawOp::Rect { .. }));
        assert!(matches!(list.ops()[1], DrawOp::RoundRect { .. }));
        assert!(matches!(list.ops()[2], DrawOp::Text { .. }));
        let bounds = list.bounds().unwrap();
        assert_eq!(bounds.width, 100.0);
    }

    #[test]
    fn text_color_travels_into_the_draw_op_untouched() {
        let (mut tree, column) = build();
        let painted = Color4 {
            r: 0.9,
            g: 0.1,
            b: 0.2,
            a: 1.0,
        };
        // 按钮文字改成显式红色（主按钮白字那一类），列里的文字保持不写色
        let button = tree.children(column).expect("有子节点")[0];
        tree.update_text(
            button,
            Some(TextRun::new("删除", style()).with_color(painted)),
        );
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        let placements = place_tree(&tree, column, Point2D { x: 0.0, y: 0.0 }, size, &cache);
        let theme = theme();
        let list = Recorder::new(&theme).record(&tree, &placements);
        let colors: Vec<Option<Color4>> = list
            .ops()
            .iter()
            .filter_map(|op| match op {
                DrawOp::Text { run, .. } => Some(run.color),
                _ => None,
            })
            .collect();
        assert_eq!(colors, vec![Some(painted)], "显式色原样进指令");
    }

    #[test]
    fn text_without_color_stays_none_for_the_theme_to_fill() {
        let (tree, column) = build();
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        let placements = place_tree(&tree, column, Point2D { x: 0.0, y: 0.0 }, size, &cache);
        let theme = theme();
        let list = Recorder::new(&theme).record(&tree, &placements);
        let run = list
            .ops()
            .iter()
            .find_map(|op| match op {
                DrawOp::Text { run, .. } => Some(run),
                _ => None,
            })
            .expect("有文字指令");
        assert_eq!(run.color, None, "不写色即 None，交给主题 TextPrimary");
    }

    /// `Custom` 叶子（product 的 `ant:*`）带文字也要出文字指令，且落在内容盒里：
    /// 这是 product 绘制分派能整体转发 `record_node` 的前提（2026-12-26 收口）。
    #[test]
    fn custom_leaf_with_text_paints_into_the_content_box() {
        let theme = theme();
        let recorder = Recorder::new(&theme);
        let mut tree = ComponentTree::new();
        let id = tree
            .insert_with(
                None,
                NodeKind::Custom("ant:button"),
                CommonAttrs::default()
                    .with_size(Some(100.0), Some(40.0))
                    .with_padding(Insets {
                        left: 4.0,
                        top: 2.0,
                        right: 6.0,
                        bottom: 8.0,
                    })
                    .with_background(Color4::WHITE)
                    .with_radius(6.0),
                crate::flow::LayoutSpec::default(),
                Some(TextRun::new("文字", style())),
            )
            .unwrap();
        let ops = recorder.record_node(
            tree.node(id).unwrap(),
            Rect2D {
                x: 10.0,
                y: 20.0,
                width: 100.0,
                height: 40.0,
            },
        );
        assert_eq!(ops.len(), 2, "底 + 字");
        assert!(matches!(ops[0], DrawOp::RoundRect { radius: 6.0, .. }));
        match &ops[1] {
            DrawOp::Text { rect, run } => {
                assert_eq!(
                    *rect,
                    Rect2D {
                        x: 14.0,
                        y: 22.0,
                        width: 90.0,
                        height: 30.0,
                    }
                );
                assert_eq!(run.text, "文字");
            }
            other => panic!("第二块该是文字：{other:?}"),
        }
    }

    #[test]
    fn theme_miss_falls_back_to_surface_color() {
        let theme = theme();
        let recorder = Recorder::new(&theme);
        assert_eq!(recorder.color(ColorRole::Accent).b, 1.0);
        assert_eq!(recorder.color(ColorRole::Danger), FALLBACK_SURFACE);
        assert_eq!(recorder.scheme(), ColorScheme::Dark);
    }

    #[test]
    fn ui_layer_polls_repaint_once_then_clean_and_hits_topmost() {
        let (tree, column) = build();
        let mut cache = SizeCache::new();
        let size = measure_node(
            &tree,
            column,
            SizeConstraint::UNBOUNDED,
            &StubText,
            &mut cache,
        );
        let placements = place_tree(&tree, column, Point2D { x: 0.0, y: 0.0 }, size, &cache);

        let mut layer = UiLayer::new(column, size);
        layer.refresh(DisplayList::new(), placements.clone());
        assert_eq!(layer.tag(), "ui");
        assert_eq!(layer.poll(), LayerPoll::Repaint);
        assert_eq!(layer.poll(), LayerPoll::Clean);
        assert_eq!(layer.bounds().width, 100.0);

        // 后画的按钮盖在列上面：点按钮区域命中按钮，点列空白处命中列
        let on_button = layer
            .hit(RayOrPoint::Point(Point2D { x: 5.0, y: 5.0 }))
            .unwrap();
        assert_eq!(on_button.instance_id, InstanceId(1));
        assert_eq!(on_button.uv, Point2D { x: 5.0, y: 5.0 });
        let on_column = layer
            .hit(RayOrPoint::Point(Point2D { x: 80.0, y: 40.0 }))
            .unwrap();
        assert_eq!(on_column.instance_id, InstanceId(column.raw()));
        assert_eq!(
            layer.hit(RayOrPoint::Point(Point2D { x: 500.0, y: 500.0 })),
            None
        );

        let mut frame = FrameCtx {
            frame_index: 1,
            time: 0.0,
            delta_time: 0.016,
            dirty: geom23_contracts::frame::DirtySet::empty(),
            ticket: None,
        };
        layer.render(&mut frame);
        assert_eq!(layer.frames(), 1);
    }
}
