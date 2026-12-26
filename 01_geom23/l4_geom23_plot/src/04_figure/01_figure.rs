//! 多子图排版：把若干张 [`Chart`] 排成网格（每行 `columns` 个、自动换行），合并成一张 [`FigureScene`]。
//!
//! 每个子图按格子大小（`cell_w × cell_h`）重新布局出图（`Chart::render_sized`），再平移到它在总画布里的格子位置；
//! 子图自己的背景、标题、图例、轴标签都留在自己的格子里。总背景只填格子外/格子间的底。

use geom23_contracts::base::Color4;

use crate::chart::Chart;
use crate::error::{PlotError, Result};
use crate::scene::{ChartScene, Shape};

/// 多子图排版选项。
#[derive(Clone, Debug, PartialEq)]
pub struct FigureOptions {
    /// 总画布宽（像素，正有限）。
    pub width: f64,
    /// 总画布高（像素，正有限）。
    pub height: f64,
    /// 每行子图数（≥ 1）。
    pub columns: usize,
    /// 子图间距（像素，非负有限）。
    pub gap: f64,
    /// 总背景色（alpha 为 0 不画）。
    pub background: Color4,
}

impl FigureOptions {
    /// 指定总宽高与每行列数：默认子图间距 16 像素、白色总背景。
    #[must_use]
    pub fn new(width: f64, height: f64, columns: usize) -> Self {
        Self {
            width,
            height,
            columns,
            gap: 16.0,
            background: Color4::WHITE,
        }
    }

    /// 设子图间距（像素）。
    #[must_use]
    pub fn gap(mut self, gap: f64) -> Self {
        self.gap = gap;
        self
    }

    /// 设总背景色。
    #[must_use]
    pub fn background(mut self, background: Color4) -> Self {
        self.background = background;
        self
    }

    fn validate(&self) -> Result<()> {
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return Err(PlotError::BadLayout(
                "figure width and height must be positive and finite",
            ));
        }
        if self.columns == 0 {
            return Err(PlotError::BadLayout("figure needs at least one column"));
        }
        if !self.gap.is_finite() || self.gap < 0.0 {
            return Err(PlotError::BadLayout(
                "figure gap must be finite and non-negative",
            ));
        }
        Ok(())
    }
}

/// 多子图场景：各子图 [`ChartScene`] 已平移到各自格子位置并合并成一张画布。
#[derive(Clone, Debug, PartialEq)]
pub struct FigureScene {
    /// 总画布宽（像素）。
    pub width: f64,
    /// 总画布高（像素）。
    pub height: f64,
    /// 总背景色。
    pub background: Color4,
    /// 各子图（`plot_area`、轴像素域、图例、锚点与图元都已是总画布坐标）。
    pub panels: Vec<ChartScene>,
    /// 绘制顺序：总背景（alpha > 0 时在最前）+ 各子图的图元（按子图顺序）。
    pub shapes: Vec<Shape>,
}

impl FigureScene {
    /// 子图数。
    #[must_use]
    pub fn panel_count(&self) -> usize {
        self.panels.len()
    }

    /// 图元条数。
    #[must_use]
    pub fn shape_count(&self) -> usize {
        self.shapes.len()
    }

    /// 导出为 SVG 文本（整张多子图，像素坐标与 `ChartScene::to_svg` 同口径）。
    #[must_use]
    pub fn to_svg(&self) -> String {
        crate::svg::to_svg(self.width, self.height, &self.shapes)
    }
}

/// 多子图排版入口（无状态；只用关联函数）。
pub struct Figure;

impl Figure {
    /// 把 `charts` 按每行 `options.columns` 个排成网格；最后一个不满的行从左排起，右侧留空。
    ///
    /// 错误：选项非法 / 无子图 / 格子被间距挤成非正宽高 → `BadLayout`；某个子图自己的布局出错原样上抛。
    pub fn grid(options: FigureOptions, charts: Vec<Chart>) -> Result<FigureScene> {
        options.validate()?;
        if charts.is_empty() {
            return Err(PlotError::BadLayout("figure needs at least one chart"));
        }
        let columns = options.columns;
        let rows = charts.len().div_ceil(columns);
        let cell_w = (options.width - options.gap * (columns as f64 - 1.0)) / columns as f64;
        let cell_h = (options.height - options.gap * (rows as f64 - 1.0)) / rows as f64;
        if !cell_w.is_finite() || !cell_h.is_finite() || cell_w <= 0.0 || cell_h <= 0.0 {
            return Err(PlotError::BadLayout(
                "figure is too small for the grid gap and columns",
            ));
        }
        let mut panels = Vec::with_capacity(charts.len());
        let mut shapes = Vec::new();
        if options.background.a > 0.0 {
            shapes.push(Shape::Rect {
                x: 0.0,
                y: 0.0,
                width: options.width,
                height: options.height,
                fill: options.background,
            });
        }
        for (index, chart) in charts.iter().enumerate() {
            let column = index % columns;
            let row = index / columns;
            let dx = column as f64 * (cell_w + options.gap);
            let dy = row as f64 * (cell_h + options.gap);
            let scene = chart.render_sized(cell_w, cell_h)?;
            let scene = scene.translated(dx, dy);
            shapes.extend(scene.shapes.iter().cloned());
            panels.push(scene);
        }
        Ok(FigureScene {
            width: options.width,
            height: options.height,
            background: options.background,
            panels,
            shapes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::AxisSpec;
    use crate::data::{SeriesBinding, SeriesData};
    use crate::scene::ChartScene;
    use crate::series::{SeriesKind, SeriesSpec};
    use crate::theme::ChartOptions;

    fn chart(kind: SeriesKind) -> Chart {
        let data = SeriesData::from_xy(&[0.0, 1.0, 2.0], &[0.0, 2.0, 1.0]).unwrap();
        let spec = SeriesSpec::new("曲线", kind, 0, 1).unwrap();
        Chart::build(
            ChartOptions::new(300.0, 200.0).legend(false),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(spec, data)],
        )
        .unwrap()
    }

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn grid_places_panels_in_row_and_wraps() {
        let options = FigureOptions::new(500.0, 420.0, 2).gap(20.0);
        let figure = Figure::grid(
            options,
            vec![
                chart(SeriesKind::Line),
                chart(SeriesKind::Scatter),
                chart(SeriesKind::Bar),
            ],
        )
        .unwrap();
        assert_eq!(figure.panel_count(), 3);
        assert_eq!(figure.width, 500.0);
        assert_eq!(figure.height, 420.0);
        // 2 列 2 行：格子 240 × 200
        let first = &figure.panels[0];
        let second = &figure.panels[1];
        let third = &figure.panels[2];
        approx(first.plot_area.width, second.plot_area.width);
        approx(second.plot_area.x - first.plot_area.x, 260.0);
        approx(third.plot_area.x, first.plot_area.x);
        approx(third.plot_area.y - first.plot_area.y, 220.0);
        // 平移后轴像素域也跟着走
        approx(second.x_axis.range.0 - first.x_axis.range.0, 260.0);
        approx(third.y_axis.range.0 - first.y_axis.range.0, 220.0);
        // 总背景在最前，图元数 = 1 + 各子图图元数
        assert!(
            matches!(figure.shapes.first(), Some(Shape::Rect { width, height, .. }) if *width == 500.0 && *height == 420.0)
        );
        let panel_shapes: usize = figure.panels.iter().map(ChartScene::shape_count).sum();
        assert_eq!(figure.shapes.len(), panel_shapes + 1);
        // 锚点也平移了
        approx(
            second.anchors[0].position.x - first.anchors[0].position.x,
            260.0,
        );
        // 三种系列类型各自的图元都在
        assert!(figure.panels[0]
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Polyline { .. })));
        assert!(figure.panels[1]
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Circle { .. })));
        assert!(figure.panels[2]
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Rect { .. })));
    }

    #[test]
    fn figure_svg_has_one_root_and_all_panels() {
        let figure = Figure::grid(
            FigureOptions::new(600.0, 220.0, 2),
            vec![chart(SeriesKind::Line), chart(SeriesKind::Line)],
        )
        .unwrap();
        let svg = figure.to_svg();
        assert_eq!(svg.matches("<svg ").count(), 1);
        assert_eq!(svg.matches("</svg>").count(), 1);
        assert_eq!(svg.matches("<polyline ").count(), 2);
    }

    #[test]
    fn invalid_figure_options_are_rejected() {
        assert!(matches!(
            Figure::grid(
                FigureOptions::new(500.0, 200.0, 0),
                vec![chart(SeriesKind::Line)]
            ),
            Err(PlotError::BadLayout(_))
        ));
        assert!(matches!(
            Figure::grid(FigureOptions::new(500.0, 200.0, 2), Vec::new()),
            Err(PlotError::BadLayout(_))
        ));
        // 两个子图 + 间距 600 → 格子宽变负
        assert!(matches!(
            Figure::grid(
                FigureOptions::new(500.0, 200.0, 2).gap(600.0),
                vec![chart(SeriesKind::Line), chart(SeriesKind::Line)]
            ),
            Err(PlotError::BadLayout(_))
        ));
        assert!(matches!(
            Figure::grid(
                FigureOptions::new(500.0, 200.0, 2).gap(-1.0),
                vec![chart(SeriesKind::Line)]
            ),
            Err(PlotError::BadLayout(_))
        ));
    }
}
