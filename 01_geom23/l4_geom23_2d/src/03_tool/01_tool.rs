//! 2D 工具流程：`2d.md` §4.4 的七类工具与 §3 的操作六步。
//!
//! 工具只算预览、出结果，不直接改文档（十行提醒 2、3）；落数据走 `geom23_editor`
//! 的 `commit`。各工具的算法在下层：选区走 `geom23_image` / `geom23_num`、
//! 绘制走 `geom23_image`、矢量走 `geom23_svg` + `geom23_scene2d`、文字走 `geom23_text`。

use crate::error::{Error2d, Result};

/// 工具大类（`2d.md` §4.4 的七行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolGroup {
    /// 选区。
    Selection,
    /// 绘制。
    Paint,
    /// 矢量。
    Vector,
    /// 文字。
    Text,
    /// 变换。
    Transform,
    /// 裁剪。
    Crop,
    /// 辅助。
    Auxiliary,
}

/// 选区形状（`2d.md` §4.4「选区」一行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectKind {
    /// 矩形选区。
    Rect,
    /// 椭圆选区。
    Ellipse,
    /// 套索。
    Lasso,
    /// 魔棒。
    MagicWand,
    /// 快速选择。
    QuickSelect,
}

/// 2D 工具（逐项对应 `2d.md` §4.4 的工具表）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// 矩形选区。
    RectSelect,
    /// 椭圆选区。
    EllipseSelect,
    /// 套索。
    Lasso,
    /// 魔棒。
    MagicWand,
    /// 快速选择。
    QuickSelect,
    /// 画笔。
    Brush,
    /// 铅笔。
    Pencil,
    /// 橡皮。
    Eraser,
    /// 仿制图章。
    CloneStamp,
    /// 渐变。
    Gradient,
    /// 填充。
    Fill,
    /// 钢笔。
    Pen,
    /// 形状：矩形。
    ShapeRect,
    /// 形状：椭圆。
    ShapeEllipse,
    /// 形状：多边形。
    ShapePolygon,
    /// 形状：直线。
    ShapeLine,
    /// 文字：横排。
    TextHorizontal,
    /// 文字：竖排。
    TextVertical,
    /// 变换：移动。
    Move,
    /// 变换：旋转。
    Rotate,
    /// 变换：缩放。
    Scale,
    /// 变换：斜切。
    Skew,
    /// 变换：扭曲。
    Distort,
    /// 变换：透视。
    Perspective,
    /// 裁剪。
    Crop,
    /// 切片。
    Slice,
    /// 吸管。
    Eyedropper,
    /// 缩放视图。
    Zoom,
    /// 抓手。
    Hand,
}

impl ToolKind {
    /// 所属大类。
    pub fn group(self) -> ToolGroup {
        match self {
            Self::RectSelect
            | Self::EllipseSelect
            | Self::Lasso
            | Self::MagicWand
            | Self::QuickSelect => ToolGroup::Selection,
            Self::Brush
            | Self::Pencil
            | Self::Eraser
            | Self::CloneStamp
            | Self::Gradient
            | Self::Fill => ToolGroup::Paint,
            Self::Pen
            | Self::ShapeRect
            | Self::ShapeEllipse
            | Self::ShapePolygon
            | Self::ShapeLine => ToolGroup::Vector,
            Self::TextHorizontal | Self::TextVertical => ToolGroup::Text,
            Self::Move
            | Self::Rotate
            | Self::Scale
            | Self::Skew
            | Self::Distort
            | Self::Perspective => ToolGroup::Transform,
            Self::Crop | Self::Slice => ToolGroup::Crop,
            Self::Eyedropper | Self::Zoom | Self::Hand => ToolGroup::Auxiliary,
        }
    }

    /// 选区类工具对应的选区形状；非选区工具返回 `None`。
    pub fn select_kind(self) -> Option<SelectKind> {
        match self {
            Self::RectSelect => Some(SelectKind::Rect),
            Self::EllipseSelect => Some(SelectKind::Ellipse),
            Self::Lasso => Some(SelectKind::Lasso),
            Self::MagicWand => Some(SelectKind::MagicWand),
            Self::QuickSelect => Some(SelectKind::QuickSelect),
            _ => None,
        }
    }

    /// 该工具是否只影响视图（缩放 / 抓手 / 吸管不写文档）。
    pub fn is_view_only(self) -> bool {
        matches!(self.group(), ToolGroup::Auxiliary)
    }
}

/// 操作阶段（`2d.md` §3 六步在本层可见的四态）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolPhase {
    /// 未开始。
    Idle,
    /// 拖动中：只有预览，文档不变。
    Preview,
    /// 松开后已出结果，等待 `commit`。
    Finished,
    /// 已取消（Esc），预览清除、文档不变。
    Cancelled,
}

/// 一次工具会话：阶段迁移只走这里，会话本身不碰文档。
#[derive(Clone, Debug)]
pub struct ToolSession {
    /// 当前工具。
    pub tool: ToolKind,
    /// 当前阶段。
    pub phase: ToolPhase,
    points: Vec<[f64; 2]>,
}

impl ToolSession {
    /// 操作开始（`2d.md` §3 第 1–2 步）：进入预览态，尚无落点。
    pub fn begin(tool: ToolKind) -> Result<Self> {
        Ok(Self {
            tool,
            phase: ToolPhase::Preview,
            points: Vec::new(),
        })
    }

    /// 拖动过程：只累积预览落点，不写文档（`2d.md` §3 第 3 步）。
    pub fn drag(&mut self, point: [f64; 2]) -> Result<()> {
        if self.phase != ToolPhase::Preview {
            return Err(Error2d::InvalidParam("tool: drag outside preview"));
        }
        if !(point[0].is_finite() && point[1].is_finite()) {
            return Err(Error2d::InvalidParam("tool: non-finite pointer"));
        }
        self.points.push(point);
        Ok(())
    }

    /// 松开鼠标生成最终结果（`2d.md` §3 第 4 步）。
    pub fn finish(&mut self) -> Result<ToolResult> {
        if self.phase != ToolPhase::Preview {
            return Err(Error2d::InvalidParam("tool: finish outside preview"));
        }
        if self.points.is_empty() {
            return Err(Error2d::InvalidParam("tool: finish without any point"));
        }
        self.phase = ToolPhase::Finished;
        Ok(ToolResult {
            tool: self.tool,
            bounds: self.bounds(),
        })
    }

    /// Esc：清预览，文档不变（`2d.md` §3）。
    pub fn cancel(&mut self) -> Result<()> {
        self.points.clear();
        self.phase = ToolPhase::Cancelled;
        Ok(())
    }

    /// 已经累积的落点（套索 / 钢笔需要原始点列）。
    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    /// 预览态的落点包围盒 `[x, y, width, height]`（像素，左上原点）。
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut iter = self.points.iter();
        let first = iter.next()?;
        let (mut min_x, mut max_x) = (first[0], first[0]);
        let (mut min_y, mut max_y) = (first[1], first[1]);
        for point in iter {
            min_x = min_x.min(point[0]);
            max_x = max_x.max(point[0]);
            min_y = min_y.min(point[1]);
            max_y = max_y.max(point[1]);
        }
        Some([min_x, min_y, max_x - min_x, max_y - min_y])
    }
}

/// 工具的最终结果：交给 `geom23_editor::commit` 落盘。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolResult {
    /// 出结果的工具。
    pub tool: ToolKind,
    /// 落点包围盒；选区类工具就是新建选区范围。
    pub bounds: Option<[f64; 4]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_lands_in_exactly_one_group() {
        use ToolGroup::*;
        assert_eq!(ToolKind::RectSelect.group(), Selection);
        assert_eq!(ToolKind::Brush.group(), Paint);
        assert_eq!(ToolKind::Pen.group(), Vector);
        assert_eq!(ToolKind::TextVertical.group(), Text);
        assert_eq!(ToolKind::Perspective.group(), Transform);
        assert_eq!(ToolKind::Slice.group(), Crop);
        assert_eq!(ToolKind::Hand.group(), Auxiliary);
    }

    #[test]
    fn only_selection_tools_carry_a_select_kind() {
        assert_eq!(ToolKind::Lasso.select_kind(), Some(SelectKind::Lasso));
        assert_eq!(ToolKind::Brush.select_kind(), None);
    }

    #[test]
    fn session_walks_preview_then_finish() {
        let mut session = ToolSession::begin(ToolKind::RectSelect).unwrap();
        assert_eq!(session.phase, ToolPhase::Preview);
        session.drag([10.0, 20.0]).unwrap();
        session.drag([30.0, 5.0]).unwrap();
        let outcome = session.finish().unwrap();
        assert_eq!(session.phase, ToolPhase::Finished);
        assert_eq!(outcome.bounds, Some([10.0, 5.0, 20.0, 15.0]));
    }

    #[test]
    fn cancel_clears_the_preview_and_leaves_no_outcome() {
        let mut session = ToolSession::begin(ToolKind::Brush).unwrap();
        session.drag([1.0, 2.0]).unwrap();
        session.cancel().unwrap();
        assert_eq!(session.phase, ToolPhase::Cancelled);
        assert_eq!(session.bounds(), None);
        assert!(matches!(session.finish(), Err(Error2d::InvalidParam(_))));
    }

    #[test]
    fn finishing_without_dragging_is_rejected() {
        let mut session = ToolSession::begin(ToolKind::Pen).unwrap();
        assert!(matches!(session.finish(), Err(Error2d::InvalidParam(_))));
    }

    #[test]
    fn auxiliary_tools_are_view_only() {
        assert!(ToolKind::Zoom.is_view_only());
        assert!(!ToolKind::Crop.is_view_only());
    }
}
