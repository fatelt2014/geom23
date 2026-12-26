// 代码风格鸿蒙化
// USD 未涉及：数据绘图展示声明只有图表配置与数据，不碰 USD 场景。
//! 数据绘图展示声明（案例侧只写这一份值）：[`ChartShow`] → 若干 [`ChartCase`] → 每个案例若干 [`ChartView`]。
//!
//! 每个视图就是一张 `geom23_plot::Chart`（声明式图表值：数据 + 轴 + 系列 + 主题 + 标题）；
//! 引擎按窗口客户区尺寸重排并光栅化。同一案例的多个视图用 `空格` / `←` `→` 轮换
//! （如折线 → 散点 → 柱状、对数纵轴 → 固定纵轴范围）；`readout` 打开的视图支持鼠标悬停读取最近数据点。

use geom23_plot::{Chart, Color4};

/// 数据绘图展示声明：一个窗口里按顺序编号（1..）的全部案例。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartShow {
    /// 案例列表（至少 1 个；键盘 `1..=9` 直达，`[` / `]` 前后切换）。
    pub cases: Vec<ChartCase>,
}

impl ChartShow {
    /// 空声明（再 `.case(..)` 追加）。
    #[must_use]
    pub fn new() -> Self {
        Self { cases: Vec::new() }
    }

    /// 追加一个案例（顺序即编号 `1..`）。
    #[must_use]
    pub fn case(mut self, case: ChartCase) -> Self {
        self.cases.push(case);
        self
    }

    /// 校验：至少 1 个案例，每个案例至少 1 个视图，导出文件名非空且不含路径分隔符。
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.cases.is_empty() {
            return Err(String::from("charts 声明至少需要 1 个案例"));
        }
        for (case_index, case) in self.cases.iter().enumerate() {
            if case.name.trim().is_empty() {
                return Err(format!("charts 第 {} 个案例缺少名字", case_index + 1));
            }
            if case.views.is_empty() {
                return Err(format!("charts 案例「{}」至少需要 1 个视图", case.name));
            }
            for (view_index, view) in case.views.iter().enumerate() {
                if view.name.trim().is_empty() {
                    return Err(format!(
                        "charts 案例「{}」第 {} 个视图缺少名字",
                        case.name,
                        view_index + 1
                    ));
                }
                if let Some(file) = &view.file {
                    if file.trim().is_empty()
                        || file.contains('/')
                        || file.contains('\\')
                        || file.contains("..")
                    {
                        return Err(format!(
                            "charts 案例「{}」视图「{}」的导出文件名不合法：{file:?}",
                            case.name, view.name
                        ));
                    }
                }
                if let ChartViewContent::Composite(figure) = &view.content {
                    figure.validate(&case.name, &view.name)?;
                }
            }
        }
        Ok(())
    }
}

/// 一个案例：名字 + 至少一个视图（同一案例的多视图按顺序轮换）。
#[derive(Clone, Debug, PartialEq)]
pub struct ChartCase {
    /// 案例名（终端与底部状态条显示）。
    pub name: String,
    /// 视图列表（至少 1 个）。
    pub views: Vec<ChartView>,
}

impl ChartCase {
    /// 起一个案例（再 `.view(..)` 追加视图）。
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            views: Vec::new(),
        }
    }

    /// 追加一个视图（顺序即 `空格` 轮换顺序）。
    #[must_use]
    pub fn view(mut self, view: ChartView) -> Self {
        self.views.push(view);
        self
    }
}

/// 三维曲线声明（综合图的三维面板）：数据空间点列 `[x, y, z]`（z 向上），窗口里可鼠标拖动旋转。
#[derive(Clone, Debug, PartialEq)]
pub struct Curve3d {
    /// 点列 `[x, y, z]`（数据空间，全部有限，至少 2 个点）。
    pub points: Vec<[f64; 3]>,
    /// 曲线颜色（线性 RGBA）。
    pub color: Color4,
    /// 面板标题（画在格子上方居中）。
    pub title: String,
    /// 三个轴名 `[x, y, z]`（画在立方体对应轴的端部）。
    pub axis_labels: [String; 3],
}

impl Curve3d {
    /// 起一条三维曲线：点列 + 颜色 + 面板标题（轴名默认 `["x", "y", "z"]`）。
    #[must_use]
    pub fn new(points: Vec<[f64; 3]>, color: Color4, title: impl Into<String>) -> Self {
        Self {
            points,
            color,
            title: title.into(),
            axis_labels: [String::from("x"), String::from("y"), String::from("z")],
        }
    }

    /// 设三个轴名。
    #[must_use]
    pub fn axis_labels(
        mut self,
        x: impl Into<String>,
        y: impl Into<String>,
        z: impl Into<String>,
    ) -> Self {
        self.axis_labels = [x.into(), y.into(), z.into()];
        self
    }
}

/// 综合图里的一个面板（2×3 网格里的一个格子）。
#[derive(Clone, Debug, PartialEq)]
pub enum CompositePanel {
    /// 二维图表面板：一张 `Chart`（自带标题 / 轴 / 系列 / 标注 / 图例）；`readout` 控制是否参与鼠标读数。
    Chart {
        /// 图表声明。
        chart: Chart,
        /// 是否参与鼠标读数（悬停显示最近数据点的数值）。
        readout: bool,
    },
    /// 三维曲线面板（可拖动旋转；鼠标悬停也参与读数）。
    Curve3d(Curve3d),
}

impl CompositePanel {
    /// 二维图表面板（默认参与鼠标读数）。
    #[must_use]
    pub fn chart(chart: Chart) -> Self {
        Self::Chart {
            chart,
            readout: true,
        }
    }

    /// 二维图表面板（不参与鼠标读数）。
    #[must_use]
    pub fn chart_without_readout(chart: Chart) -> Self {
        Self::Chart {
            chart,
            readout: false,
        }
    }

    /// 三维曲线面板。
    #[must_use]
    pub fn curve3d(curve: Curve3d) -> Self {
        Self::Curve3d(curve)
    }
}

/// 综合图（多面板）声明：`rows × columns` 网格（行优先排面板），导出按 `width × height` 设计画幅。
#[derive(Clone, Debug, PartialEq)]
pub struct CompositeFigure {
    /// 图名（日志 / 调试用；面板标题在各自图表 / 三维曲线里）。
    pub name: String,
    /// 导出用设计画幅宽（像素，正有限）。
    pub width: f64,
    /// 导出用设计画幅高（像素，正有限）。
    pub height: f64,
    /// 行数（≥ 1）。
    pub rows: usize,
    /// 列数（≥ 1）。
    pub columns: usize,
    /// 面板间距（像素，非负有限）。
    pub gap: f64,
    /// 背景色。
    pub background: Color4,
    /// 面板（行优先，数量必须等于 `rows × columns`）。
    pub panels: Vec<CompositePanel>,
}

impl CompositeFigure {
    /// 起一张综合图：图名 + 设计画幅（导出 SVG / PNG 的像素尺寸）+ 行列数；默认间距 12、白底、无面板。
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        width: f64,
        height: f64,
        rows: usize,
        columns: usize,
    ) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            rows,
            columns,
            gap: 12.0,
            background: Color4::WHITE,
            panels: Vec::new(),
        }
    }

    /// 设面板间距（像素）。
    #[must_use]
    pub fn gap(mut self, gap: f64) -> Self {
        self.gap = gap;
        self
    }

    /// 设背景色。
    #[must_use]
    pub fn background(mut self, background: Color4) -> Self {
        self.background = background;
        self
    }

    /// 追加一个面板（顺序为行优先：第 1 行从左到右，再第 2 行……）。
    #[must_use]
    pub fn panel(mut self, panel: CompositePanel) -> Self {
        self.panels.push(panel);
        self
    }

    pub(crate) fn validate(&self, case_name: &str, view_name: &str) -> Result<(), String> {
        if self.rows == 0 || self.columns == 0 {
            return Err(format!(
                "charts 综合图「{} / {}」的行列数必须 ≥ 1",
                case_name, view_name
            ));
        }
        if self.panels.len() != self.rows * self.columns {
            return Err(format!(
                "charts 综合图「{} / {}」面板数 {} 与 {}×{} 不符",
                case_name,
                view_name,
                self.panels.len(),
                self.rows,
                self.columns
            ));
        }
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return Err(format!(
                "charts 综合图「{} / {}」设计画幅必须为正有限",
                case_name, view_name
            ));
        }
        if !self.gap.is_finite() || self.gap < 0.0 {
            return Err(format!(
                "charts 综合图「{} / {}」面板间距必须非负有限",
                case_name, view_name
            ));
        }
        for panel in &self.panels {
            if let CompositePanel::Curve3d(curve) = panel {
                if curve.points.len() < 2 {
                    return Err(format!(
                        "charts 综合图「{} / {}」的三维曲线至少需要 2 个点",
                        case_name, view_name
                    ));
                }
                if curve
                    .points
                    .iter()
                    .any(|point| point.iter().any(|value| !value.is_finite()))
                {
                    return Err(format!(
                        "charts 综合图「{} / {}」的三维曲线含非有限坐标",
                        case_name, view_name
                    ));
                }
            }
        }
        Ok(())
    }
}

/// 视图内容：一张图表，或一张综合图（多面板 + 3D）。
#[derive(Clone, Debug, PartialEq)]
pub enum ChartViewContent {
    /// 单张图表。
    Chart(Chart),
    /// 综合图（多面板）。
    Composite(CompositeFigure),
}

/// 一个视图：视图名 + 视图内容（单图 / 综合图）+ 导出文件名 + 读数开关。
#[derive(Clone, Debug, PartialEq)]
pub struct ChartView {
    /// 视图名（例如「折线」「散点」「对数纵轴」「2×3 综合图」）。
    pub name: String,
    /// 视图内容：单张图表或综合图。
    pub content: ChartViewContent,
    /// 导出文件名主干（不含扩展名；`None` 用 `案例号_视图号`，如 `03_02`）。
    pub file: Option<String>,
    /// 是否启用鼠标读数（单图视图用；悬停显示最近数据点的 `(x, y)`）。
    pub readout: bool,
}

impl ChartView {
    /// 声明一个单图视图：视图名 + 图表。
    #[must_use]
    pub fn new(name: impl Into<String>, chart: Chart) -> Self {
        Self {
            name: name.into(),
            content: ChartViewContent::Chart(chart),
            file: None,
            readout: false,
        }
    }

    /// 声明一个综合图视图：视图名 + 多面板综合图（读数按各面板 `readout` 开关）。
    #[must_use]
    pub fn composite(name: impl Into<String>, figure: CompositeFigure) -> Self {
        Self {
            name: name.into(),
            content: ChartViewContent::Composite(figure),
            file: None,
            readout: false,
        }
    }

    /// 指定导出文件名主干（不含扩展名）。
    #[must_use]
    pub fn file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    /// 打开鼠标读数（单图视图：悬停显示最近数据点）。
    #[must_use]
    pub fn readout(mut self) -> Self {
        self.readout = true;
        self
    }

    /// 单图视图的图表（综合图视图为 `None`）。
    #[must_use]
    pub fn chart(&self) -> Option<&Chart> {
        match &self.content {
            ChartViewContent::Chart(chart) => Some(chart),
            ChartViewContent::Composite(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use geom23_plot::{
        AxisSpec, Chart, ChartOptions, SeriesBinding, SeriesData, SeriesKind, SeriesSpec,
    };

    use super::*;

    fn chart() -> Chart {
        let data = SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap();
        let spec = SeriesSpec::new("线", SeriesKind::Line, 0, 1).unwrap();
        Chart::build(
            ChartOptions::new(300.0, 200.0).legend(false),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(spec, data)],
        )
        .unwrap()
    }

    #[test]
    fn declaration_builders_assemble_cases_and_views() {
        let show = ChartShow::new()
            .case(
                ChartCase::new("改变图表类型")
                    .view(ChartView::new("折线", chart()).file("03_line"))
                    .view(ChartView::new("散点", chart())),
            )
            .case(ChartCase::new("鼠标读取数值").view(ChartView::new("读数", chart()).readout()));
        assert_eq!(show.cases.len(), 2);
        assert_eq!(show.cases[0].views.len(), 2);
        assert_eq!(show.cases[0].views[0].file.as_deref(), Some("03_line"));
        assert_eq!(show.cases[0].views[1].file, None);
        assert!(!show.cases[0].views[0].readout);
        assert!(show.cases[1].views[0].readout);
        assert!(show.validate().is_ok());
    }

    #[test]
    fn validation_rejects_empty_or_unsafe_declarations() {
        assert!(ChartShow::new().validate().is_err());
        assert!(ChartShow::new()
            .case(ChartCase::new("空案例"))
            .validate()
            .is_err());
        assert!(ChartShow::new()
            .case(ChartCase::new("  ").view(ChartView::new("视图", chart())))
            .validate()
            .is_err());
        assert!(ChartShow::new()
            .case(ChartCase::new("案例").view(ChartView::new("视图", chart()).file("../逃逸")))
            .validate()
            .is_err());
    }
}
