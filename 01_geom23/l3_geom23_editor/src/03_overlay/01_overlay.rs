// 代码风格鸿蒙化
// USD 未涉及：编辑辅助叠加树只处理 2D 屏幕矩形、选中把手与参考线。
//! 2D 编辑辅助叠加树（`2d场景.md` §12 / §14）：选中包围框、8 个把手与参考线的独立显示树。
//!
//! 这里保存**世界坐标**的选中框与参考线，不碰产品文档，也不直接落像素；
//! 绘制前由 [`OverlayTree::build`] 按当前视图矩阵折算成屏幕空间有序的 [`OverlayItem`] 列表：
//! 1. 可见参考线（竖线 / 横线，贯穿视口）；
//! 2. 选中包围框四条边（线宽按屏幕像素，至少 1 px）；
//! 3. 8 个拉伸把手方块（NW / N / NE / E / SE / S / SW / W）。
//!
//! 8 个把手的几何与拾取口径在 `geom23_geom2d::handle`，本模块只负责把它按视图折成
//! 叠加树；产品侧（引擎 / 2D 产品）只按 [`OverlayItem`] 的矩形和颜色落笔。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::space::AffineTransform;
use geom23_geom2d::handle::{anchors, Handle};

/// 选中包围框与把手的默认颜色（蓝，sRGB `#2D8CFF`）。
pub const SELECTION_COLOR: u32 = 0x2D_8CFF;

/// 选中包围框默认线宽（屏幕像素）。
pub const SELECTION_BOX_WIDTH: f64 = 1.5;

/// 选中把手方块默认边长（屏幕像素）。
pub const HANDLE_SIDE: f64 = 8.0;

/// 参考线默认颜色（青，sRGB `#00AEEF`）。
pub const GUIDE_COLOR: u32 = 0x00_AE_EF;

/// 参考线默认线宽（屏幕像素）。
pub const GUIDE_WIDTH: f64 = 1.0;

/// 叠加树样式：颜色为 sRGB `#RRGGBB`，尺寸为屏幕像素。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayStyle {
    /// 选中包围框颜色。
    pub selection_color: u32,
    /// 选中包围框线宽（屏幕像素）。
    pub box_width: f64,
    /// 选中把手方块边长（屏幕像素）。
    pub handle_side: f64,
    /// 参考线颜色。
    pub guide_color: u32,
    /// 参考线线宽（屏幕像素）。
    pub guide_width: f64,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            selection_color: SELECTION_COLOR,
            box_width: SELECTION_BOX_WIDTH,
            handle_side: HANDLE_SIDE,
            guide_color: GUIDE_COLOR,
            guide_width: GUIDE_WIDTH,
        }
    }
}

/// 参考线方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuideAxis {
    /// 竖直参考线，`position` 是世界坐标 x。
    Vertical,
    /// 水平参考线，`position` 是世界坐标 y。
    Horizontal,
}

/// 一条参考线（世界坐标，不随选择集变化）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// 竖直 / 水平。
    pub axis: GuideAxis,
    /// 世界坐标位置（竖线取 x，横线取 y）。
    pub position: f64,
    /// 是否显示。
    pub visible: bool,
}

impl Guide {
    /// 竖直参考线（默认显示）。
    #[must_use]
    pub const fn vertical(x: f64) -> Self {
        Self {
            axis: GuideAxis::Vertical,
            position: x,
            visible: true,
        }
    }

    /// 水平参考线（默认显示）。
    #[must_use]
    pub const fn horizontal(y: f64) -> Self {
        Self {
            axis: GuideAxis::Horizontal,
            position: y,
            visible: true,
        }
    }

    /// 设置是否显示。
    #[must_use]
    pub const fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

/// 一个叠加项的来源，便于产品侧按类型区分（画法相同，都是实心矩形）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayKind {
    /// 选中包围框的一条边。
    SelectionBorder,
    /// 选中把手中的一个（中心在边 / 角上）。
    SelectionHandle(Handle),
    /// 一条参考线。
    Guide(GuideAxis),
}

/// 屏幕空间叠加项：矩形 + sRGB 颜色；按列表顺序画即为正确层级（参考线在下、把手在上）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayItem {
    /// 来源类型。
    pub kind: OverlayKind,
    /// 屏幕空间矩形（像素，原点左上、y 向下）。
    pub rect: Rect2D,
    /// sRGB `#RRGGBB` 颜色。
    pub color: u32,
}

/// 2D 编辑辅助叠加树：独立于文档节点树的选中框与参考线集合。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverlayTree {
    selection: Option<Rect2D>,
    guides: Vec<Guide>,
}

impl OverlayTree {
    /// 空叠加树。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置 / 清除当前选中框（世界坐标）；`None` 表示没有选中项。
    pub fn set_selection(&mut self, frame: Option<Rect2D>) {
        self.selection = frame;
    }

    /// 当前选中框（世界坐标）。
    #[must_use]
    pub fn selection(&self) -> Option<Rect2D> {
        self.selection
    }

    /// 添加一条参考线。
    pub fn add_guide(&mut self, guide: Guide) {
        self.guides.push(guide);
    }

    /// 替换全部参考线。
    pub fn set_guides(&mut self, guides: impl IntoIterator<Item = Guide>) {
        self.guides = guides.into_iter().collect();
    }

    /// 当前参考线（声明顺序）。
    #[must_use]
    pub fn guides(&self) -> &[Guide] {
        &self.guides
    }

    /// 移除与给定方向与位置相同的参考线；移除成功返回 `true`。
    pub fn remove_guide(&mut self, axis: GuideAxis, position: f64) -> bool {
        let before = self.guides.len();
        self.guides.retain(|guide| {
            guide.axis != axis
                || !guide.position.is_finite()
                || (guide.position - position).abs() > 1e-9
        });
        self.guides.len() != before
    }

    /// 清空全部参考线。
    pub fn clear_guides(&mut self) {
        self.guides.clear();
    }

    /// 是否既无选中框也无参考线。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.selection.is_none() && self.guides.is_empty()
    }

    /// 按当前视图折算成屏幕空间叠加项。
    ///
    /// `view` 是设计稿世界坐标 → 输出像素的仿射矩阵，`viewport` 是输出缓冲的像素范围
    /// （原点左上、y 向下）。参考线贯穿整个 `viewport`；隐藏或非有限位置的参考线跳过。
    /// 选中框经 `view` 投影为屏幕轴对齐矩形（与既有产品侧包围框口径一致）。
    #[must_use]
    pub fn build(
        &self,
        view: &AffineTransform,
        viewport: Rect2D,
        style: &OverlayStyle,
    ) -> Vec<OverlayItem> {
        let mut items = Vec::new();
        let guide_width = style.guide_width.max(1.0);
        for guide in &self.guides {
            if !guide.visible || !guide.position.is_finite() {
                continue;
            }
            let rect = match guide.axis {
                GuideAxis::Vertical => {
                    let x = view
                        .apply(Point2D {
                            x: guide.position,
                            y: 0.0,
                        })
                        .x;
                    Rect2D {
                        x: x - guide_width * 0.5,
                        y: viewport.y,
                        width: guide_width,
                        height: viewport.height,
                    }
                }
                GuideAxis::Horizontal => {
                    let y = view
                        .apply(Point2D {
                            x: 0.0,
                            y: guide.position,
                        })
                        .y;
                    Rect2D {
                        x: viewport.x,
                        y: y - guide_width * 0.5,
                        width: viewport.width,
                        height: guide_width,
                    }
                }
            };
            items.push(OverlayItem {
                kind: OverlayKind::Guide(guide.axis),
                rect,
                color: style.guide_color,
            });
        }
        if let Some(frame) = self.selection {
            let p0 = view.apply(Point2D {
                x: frame.x,
                y: frame.y,
            });
            let p1 = view.apply(Point2D {
                x: frame.x + frame.width,
                y: frame.y + frame.height,
            });
            let screen = Rect2D {
                x: p0.x.min(p1.x),
                y: p0.y.min(p1.y),
                width: (p1.x - p0.x).abs(),
                height: (p1.y - p0.y).abs(),
            };
            let thickness = style.box_width.max(1.0);
            let x0 = screen.x;
            let y0 = screen.y;
            let x1 = screen.x + screen.width;
            let y1 = screen.y + screen.height;
            // 四条边：中心线沿屏幕框，矩形范围与既有像素落笔口径一致。
            for rect in [
                Rect2D {
                    x: x0,
                    y: y0 - thickness * 0.5,
                    width: x1 - x0,
                    height: thickness,
                },
                Rect2D {
                    x: x0,
                    y: y1 - thickness * 0.5,
                    width: x1 - x0,
                    height: thickness,
                },
                Rect2D {
                    x: x0 - thickness * 0.5,
                    y: y0,
                    width: thickness,
                    height: y1 - y0,
                },
                Rect2D {
                    x: x1 - thickness * 0.5,
                    y: y0,
                    width: thickness,
                    height: y1 - y0,
                },
            ] {
                items.push(OverlayItem {
                    kind: OverlayKind::SelectionBorder,
                    rect,
                    color: style.selection_color,
                });
            }
            let half = style.handle_side.max(0.0) * 0.5;
            for (handle, anchor) in anchors(screen) {
                items.push(OverlayItem {
                    kind: OverlayKind::SelectionHandle(handle),
                    rect: Rect2D {
                        x: anchor.x - half,
                        y: anchor.y - half,
                        width: half * 2.0,
                        height: half * 2.0,
                    },
                    color: style.selection_color,
                });
            }
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_geom2d::handle::Handle;

    fn view() -> AffineTransform {
        // 世界 10×10 区域平移到屏幕 (100, 50)，缩放 2 倍：世界 (0,0) → (100,50)。
        AffineTransform::from_rows([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [100.0, 50.0, 0.0, 1.0],
        ])
    }

    fn viewport() -> Rect2D {
        Rect2D {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        }
    }

    #[test]
    fn selection_builds_four_borders_and_eight_handles() {
        let mut tree = OverlayTree::new();
        assert!(tree.is_empty());
        tree.set_selection(Some(Rect2D {
            x: 0.0,
            y: 0.0,
            width: 20.0,
            height: 10.0,
        }));
        assert!(!tree.is_empty());
        let items = tree.build(&view(), viewport(), &OverlayStyle::default());
        assert_eq!(items.len(), 12);
        let borders = items
            .iter()
            .filter(|item| item.kind == OverlayKind::SelectionBorder)
            .count();
        let handles = items
            .iter()
            .filter(|item| matches!(item.kind, OverlayKind::SelectionHandle(_)))
            .count();
        assert_eq!((borders, handles), (4, 8));
        // 屏幕框：世界 (0,0)-(20,10) → (100,50)-(140,70)。
        let top = items[0];
        assert_eq!(top.rect.x, 100.0);
        assert_eq!(top.rect.width, 40.0);
        assert!((top.rect.y + top.rect.height * 0.5 - 50.0).abs() < 1e-9);
        // 8 个把手覆盖 8 个方向，中心落在屏幕框角 / 边中点。
        let first_handle = items[4];
        assert_eq!(first_handle.kind, OverlayKind::SelectionHandle(Handle::Nw));
        assert!(first_handle.rect.x <= 100.0 && first_handle.rect.y <= 50.0);
        assert_eq!(
            items[11].kind,
            OverlayKind::SelectionHandle(Handle::W),
            "顺序与 geom2d handle::anchors 一致"
        );
    }

    #[test]
    fn guides_are_drawn_first_full_viewport_and_can_be_removed() {
        let mut tree = OverlayTree::new();
        tree.add_guide(Guide::vertical(10.0));
        tree.add_guide(Guide::horizontal(5.0).with_visible(false));
        tree.add_guide(Guide::vertical(f64::NAN));
        tree.set_selection(Some(Rect2D {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 2.0,
        }));
        let items = tree.build(&view(), viewport(), &OverlayStyle::default());
        // 一条可见竖线 + 4 边 + 8 把手；隐藏 / NaN 参考线被跳过。
        assert_eq!(items.len(), 13);
        let guide = items[0];
        assert_eq!(guide.kind, OverlayKind::Guide(GuideAxis::Vertical));
        assert_eq!(guide.color, GUIDE_COLOR);
        assert_eq!(guide.rect.x, 120.0 - GUIDE_WIDTH * 0.5);
        assert_eq!(guide.rect.y, 0.0);
        assert_eq!(guide.rect.height, 600.0);
        assert_eq!(tree.guides().len(), 3);
        assert!(tree.remove_guide(GuideAxis::Vertical, 10.0));
        assert_eq!(tree.guides().len(), 2);
        tree.clear_guides();
        tree.set_selection(None);
        assert!(tree.is_empty());
    }
}