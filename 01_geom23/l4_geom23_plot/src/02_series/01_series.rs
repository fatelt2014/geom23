//! 系列声明：一种系列 = 形状 + 用到哪两列 + 样式（颜色 / 线宽 / 点半径）+ 是否进图例。
//!
//! 系列声明**不持有数据**：数据在 [`crate::data::SeriesData`] 里（可从契约 `data_table` 读出），
//! 声明只说「取哪两列、画成什么形状」。出图归 `l4_geom23_2d`，本层只产出可断言的描述结构。

use geom23_contracts::base::Color4;

use crate::error::{PlotError, Result};

/// 默认线宽（折线 / 面积上边界，像素）。
pub const DEFAULT_LINE_WIDTH: f64 = 2.0;
/// 默认散点半径（像素）。
pub const DEFAULT_POINT_RADIUS: f64 = 3.5;

/// 系列形状。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeriesKind {
    /// 折线。
    Line,
    /// 阶梯线（相邻两点先水平走到新 X、再竖直走到新 Y）。
    Step,
    /// 散点。
    Scatter,
    /// 柱。
    Bar,
    /// 面积。
    Area,
}

impl SeriesKind {
    /// 中文名（写进图例与错误信息）。
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Line => "折线",
            Self::Step => "阶梯",
            Self::Scatter => "散点",
            Self::Bar => "柱",
            Self::Area => "面积",
        }
    }

    /// 是否按 X 顺序连成路径。
    #[must_use]
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Line | Self::Step | Self::Area)
    }
}

/// 数据点标记形状（散点 / 折线 / 阶梯 / 面积系列可带；按系列序号做 [`Marker::cycle`] 循环）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    /// 圆。
    Circle,
    /// 方。
    Square,
    /// 三角（尖朝上）。
    Triangle,
    /// 菱形。
    Diamond,
}

impl Marker {
    /// 循环顺序：圆 → 方 → 三角 → 菱形（按序号取模）。
    #[must_use]
    pub fn cycle(index: usize) -> Self {
        match index % 4 {
            0 => Self::Circle,
            1 => Self::Square,
            2 => Self::Triangle,
            _ => Self::Diamond,
        }
    }

    /// 中文名。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Circle => "圆",
            Self::Square => "方",
            Self::Triangle => "三角",
            Self::Diamond => "菱形",
        }
    }
}

/// 系列挂在哪一根纵轴上（双纵轴图用；单纵轴图全是 [`AxisSide::Left`]）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AxisSide {
    /// 左纵轴（默认，主纵轴）。
    #[default]
    Left,
    /// 右纵轴（次纵轴，需用 [`crate::Chart::build_dual`] 声明右轴）。
    Right,
}

/// 一条系列声明。
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesSpec {
    /// 名字（图例显示）。
    pub name: String,
    /// 形状。
    pub kind: SeriesKind,
    /// X 数据列。
    pub x_field: u32,
    /// Y 数据列。
    pub y_field: u32,
    /// 挂在哪根纵轴上（默认左轴；右轴用于双纵轴图）。
    pub axis: AxisSide,
    /// 是否进图例。
    pub legend: bool,
    /// 系列颜色；`None` 用主题调色板按系列序号取色。
    pub color: Option<Color4>,
    /// 折线 / 面积上边界的线宽（像素，正有限）。
    pub line_width: f64,
    /// 散点半径（像素，正有限）。
    pub point_radius: f64,
    /// 数据点标记形状；`None` = 散点按系列序号循环（圆 / 方 / 三角 / 菱形），其余形状不画标记。
    pub marker: Option<Marker>,
}

impl SeriesSpec {
    /// 起一条声明；X / Y 不能是同一列，名字去空白后不能为空。
    ///
    /// 默认：进图例、颜色跟主题调色板、线宽 [`DEFAULT_LINE_WIDTH`]、点半径 [`DEFAULT_POINT_RADIUS`]。
    pub fn new(
        name: impl Into<String>,
        kind: SeriesKind,
        x_field: u32,
        y_field: u32,
    ) -> Result<Self> {
        if x_field == y_field {
            return Err(PlotError::BadDomain("x and y must be different columns"));
        }
        let name = name.into();
        if name.trim().is_empty() {
            return Err(PlotError::BadDomain("series name must not be empty"));
        }
        Ok(Self {
            name,
            kind,
            x_field,
            y_field,
            axis: AxisSide::Left,
            legend: true,
            color: None,
            line_width: DEFAULT_LINE_WIDTH,
            point_radius: DEFAULT_POINT_RADIUS,
            marker: None,
        })
    }

    /// 不进图例。
    #[must_use]
    pub fn without_legend(mut self) -> Self {
        self.legend = false;
        self
    }

    /// 指定系列挂哪根纵轴（双纵轴图用；右轴需配合 [`crate::Chart::build_dual`]）。
    #[must_use]
    pub fn with_axis(mut self, axis: AxisSide) -> Self {
        self.axis = axis;
        self
    }

    /// 挂到右纵轴（等价于 `with_axis(AxisSide::Right)`）。
    #[must_use]
    pub fn on_right_axis(mut self) -> Self {
        self.axis = AxisSide::Right;
        self
    }

    /// 指定系列颜色（不指定则用主题调色板按系列序号取色）。
    #[must_use]
    pub fn with_color(mut self, color: Color4) -> Self {
        self.color = Some(color);
        self
    }

    /// 设折线 / 面积上边界的线宽（像素）。
    #[must_use]
    pub fn with_line_width(mut self, width: f64) -> Self {
        self.line_width = width;
        self
    }

    /// 设散点半径（像素）。
    #[must_use]
    pub fn with_point_radius(mut self, radius: f64) -> Self {
        self.point_radius = radius;
        self
    }

    /// 指定数据点标记形状（散点 / 折线 / 阶梯 / 面积系列生效）。
    #[must_use]
    pub fn with_marker(mut self, marker: Marker) -> Self {
        self.marker = Some(marker);
        self
    }

    /// 装配期校验：名字非空、列不同、线宽与点半径为正有限。
    pub(crate) fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(PlotError::BadData("series name must not be empty"));
        }
        if self.x_field == self.y_field {
            return Err(PlotError::BadData("x and y must be different columns"));
        }
        if !self.line_width.is_finite() || self.line_width <= 0.0 {
            return Err(PlotError::BadData(
                "series line_width must be positive and finite",
            ));
        }
        if !self.point_radius.is_finite() || self.point_radius <= 0.0 {
            return Err(PlotError::BadData(
                "series point_radius must be positive and finite",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_and_connection_flags() {
        assert_eq!(SeriesKind::Line.label(), "折线");
        assert_eq!(SeriesKind::Scatter.label(), "散点");
        assert_eq!(SeriesKind::Bar.label(), "柱");
        assert_eq!(SeriesKind::Area.label(), "面积");
        assert!(SeriesKind::Line.is_connected());
        assert!(SeriesKind::Area.is_connected());
        assert!(!SeriesKind::Scatter.is_connected());
        assert!(!SeriesKind::Bar.is_connected());
    }

    #[test]
    fn series_holds_columns_not_data() {
        let series = SeriesSpec::new("温度", SeriesKind::Line, 0, 1).unwrap();
        assert_eq!(series.x_field, 0);
        assert_eq!(series.y_field, 1);
        assert!(series.legend);
        assert_eq!(series.color, None);
        assert_eq!(series.line_width, DEFAULT_LINE_WIDTH);
        assert_eq!(series.point_radius, DEFAULT_POINT_RADIUS);
        assert!(!series.without_legend().legend);
    }

    #[test]
    fn style_builders_override_defaults() {
        let color = Color4::new(1.0, 0.0, 0.0, 1.0);
        let series = SeriesSpec::new("销量", SeriesKind::Bar, 0, 1)
            .unwrap()
            .with_color(color)
            .with_line_width(3.0)
            .with_point_radius(6.0);
        assert_eq!(series.color, Some(color));
        assert_eq!(series.line_width, 3.0);
        assert_eq!(series.point_radius, 6.0);
        assert!(series.validate().is_ok());
    }

    #[test]
    fn same_column_and_blank_name_are_rejected() {
        assert!(matches!(
            SeriesSpec::new("a", SeriesKind::Bar, 2, 2),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            SeriesSpec::new("  ", SeriesKind::Bar, 0, 1),
            Err(PlotError::BadDomain(_))
        ));
    }

    #[test]
    fn invalid_style_is_rejected_at_validation() {
        let bad_width = SeriesSpec::new("a", SeriesKind::Line, 0, 1)
            .unwrap()
            .with_line_width(0.0);
        assert!(matches!(bad_width.validate(), Err(PlotError::BadData(_))));

        let bad_radius = SeriesSpec::new("a", SeriesKind::Scatter, 0, 1)
            .unwrap()
            .with_point_radius(f64::NAN);
        assert!(matches!(bad_radius.validate(), Err(PlotError::BadData(_))));
    }
}
