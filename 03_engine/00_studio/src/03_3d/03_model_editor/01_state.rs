// 代码风格鸿蒙化
// USD 未涉及：本文件只是编辑器状态枚举与中文标签，不碰场景与文件。
//! 模型编辑器的状态枚举：模式（物体 / 编辑）、元素（点 / 线 / 面）、工具（选择 / 移动 / 旋转 / 缩放）、
//! 一键操作（挤出 / 内插 / 倒角 / 细分 / 删除）。

use geom23_mesh::select::SelectMode;

use crate::interaction3d::GizmoMode;

/// 编辑器模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorMode {
    /// 物体模式：点选实体，三轴把手移动 / 旋转 / 缩放整个实体。
    #[default]
    Object,
    /// 编辑模式：在选中实体的网格上编辑点 / 线 / 面。
    Edit,
}

impl EditorMode {
    /// 中文短名（面板按钮文字）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Object => "物体模式",
            Self::Edit => "编辑模式",
        }
    }
}

/// 编辑模式的元素类型。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElementMode {
    /// 点。
    #[default]
    Vertex,
    /// 线（边）。
    Edge,
    /// 面。
    Face,
}

impl ElementMode {
    /// 中文短名（面板按钮文字）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Vertex => "点",
            Self::Edge => "线",
            Self::Face => "面",
        }
    }

    /// 对应的 SDK 选择模式。
    #[must_use]
    pub fn select_mode(self) -> SelectMode {
        match self {
            Self::Vertex => SelectMode::Vertex,
            Self::Edge => SelectMode::Edge,
            Self::Face => SelectMode::Face,
        }
    }
}

/// 编辑工具的常驻档位（可连续操作，选中高亮）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditTool {
    /// 选择：点击拾取点 / 线 / 面（Shift + 点击加选 / 反选）。
    #[default]
    Select,
    /// 移动：拖三轴把手平移选中元素。
    Move,
    /// 旋转：拖三轴环把手绕轴旋转选中元素。
    Rotate,
    /// 缩放：拖三轴把手缩放选中元素。
    Scale,
}

impl EditTool {
    /// 中文短名（面板按钮文字）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "选择",
            Self::Move => "移动",
            Self::Rotate => "旋转",
            Self::Scale => "缩放",
        }
    }

    /// 对应的三轴把手模式；选择工具没有把手，返回 `None`。
    #[must_use]
    pub fn gizmo_mode(self) -> Option<GizmoMode> {
        match self {
            Self::Select => None,
            Self::Move => Some(GizmoMode::Move),
            Self::Rotate => Some(GizmoMode::Rotate),
            Self::Scale => Some(GizmoMode::Scale),
        }
    }

    /// 三轴把手模式 → 对应的常驻工具（物体模式面板高亮用）。
    #[must_use]
    pub fn from_gizmo(mode: GizmoMode) -> Self {
        match mode {
            GizmoMode::Move => Self::Move,
            GizmoMode::Rotate => Self::Rotate,
            GizmoMode::Scale => Self::Scale,
        }
    }

    /// 下一个常驻工具（`Tab` 循环：选择 → 移动 → 旋转 → 缩放 → 选择）。
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Select => Self::Move,
            Self::Move => Self::Rotate,
            Self::Rotate => Self::Scale,
            Self::Scale => Self::Select,
        }
    }
}

/// 编辑模式的一键操作（点按钮立即在当前选择上执行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOperator {
    /// 挤出选中的面（或边界边）。
    Extrude,
    /// 内插选中的面。
    Inset,
    /// 倒角选中的点或边。
    Bevel,
    /// 整网格 Catmull-Clark 细分一级。
    Subdivide,
    /// 删除选中的点 / 线 / 面。
    Delete,
}

impl EditOperator {
    /// 中文短名（面板按钮文字）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Extrude => "挤出",
            Self::Inset => "内插",
            Self::Bevel => "倒角",
            Self::Subdivide => "细分",
            Self::Delete => "删除",
        }
    }
}
