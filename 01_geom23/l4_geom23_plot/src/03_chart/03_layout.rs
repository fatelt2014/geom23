//! 画布布局（内部）：标题行、图例（自动换行）、轴标题与自适应边距，算出绘图区矩形。
//!
//! 布局只用刻度标签 / 标题 / 图例文字估宽（走 `geom23_text::text_measure::TextMeasurer`
//! 的无字体估算路径，本层不自持系数），不依赖比例尺的像素域；像素域在绘图区确定后由
//! `Axis::with_range` 补上。

use geom23_contracts::base::{Color4, Point2D, Rect2D};
use geom23_contracts::text::{TextMeasure, TextStyle};
use geom23_text::text_measure::TextMeasurer;

use crate::axis::Axis;
use crate::error::{PlotError, Result};
use crate::scene::LegendEntry;
use crate::theme::{ChartOptions, Margin};

/// 布局结果：绘图区、标题位置与文字、图例条目（都已落到画布像素坐标）。
pub(crate) struct Layout {
    /// 绘图区矩形。
    pub plot: Rect2D,
    /// 标题锚点（居中，垂直居中锚点）；无标题为 `None`。
    pub title_position: Option<Point2D>,
    /// 标题文字（去过首尾空白）；无标题为 `None`。
    pub title_text: Option<String>,
    /// 图例条目（含色块位置）。
    pub legend: Vec<LegendEntry>,
}

/// 可见的标题文字（`None` 或纯空白视为无标题）。
pub(crate) fn visible_title(options: &ChartOptions) -> Option<&str> {
    options
        .title
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// 估算文本宽度（像素）：转发 `geom23_text` 的无字体估算（与全仓排版度量同口径）。
pub(crate) fn estimate_text_width(text: &str, font_size: f64) -> f64 {
    let style = TextStyle::new(font_size as f32, TextStyle::REGULAR);
    f64::from(
        TextMeasurer::estimate_only()
            .measure(text, &style, 0.0)
            .advance,
    )
}

/// 计算布局：标题、图例、轴标题占位与边距，得到绘图区矩形。
pub(crate) fn layout_chart(
    options: &ChartOptions,
    x: &Axis,
    y: &Axis,
    y_right: Option<&Axis>,
    legend_items: &[(usize, String, Color4)],
) -> Result<Layout> {
    let theme = &options.theme;
    let width = options.width;
    let height = options.height;
    let padding = theme.padding;

    // 1) 标题行
    let title_text = visible_title(options).map(str::to_string);
    let mut cursor_y = padding;
    let title_position = title_text.as_ref().map(|_| {
        let position = Point2D {
            x: width / 2.0,
            y: cursor_y + theme.title_size / 2.0,
        };
        cursor_y += theme.title_size + 10.0;
        position
    });

    // 2) 图例：按可用宽度贪心换行，每行居中
    let mut legend = Vec::new();
    if options.legend && !legend_items.is_empty() {
        let row_height = theme.legend_size + 6.0;
        let marker = theme.legend_marker_size;
        let marker_gap = theme.legend_marker_gap;
        let item_gap = theme.legend_item_gap;
        let available = width - 2.0 * padding;
        if available <= 0.0 {
            return Err(PlotError::BadLayout("canvas is too narrow for the legend"));
        }

        struct Pending {
            series_index: usize,
            name: String,
            color: Color4,
            width: f64,
        }
        let mut rows: Vec<Vec<Pending>> = Vec::new();
        let mut current: Vec<Pending> = Vec::new();
        let mut current_width = 0.0;
        for (series_index, name, color) in legend_items {
            let item_width = marker + marker_gap + estimate_text_width(name, theme.legend_size);
            let extra = if current.is_empty() {
                item_width
            } else {
                item_gap + item_width
            };
            if !current.is_empty() && current_width + extra > available {
                rows.push(std::mem::take(&mut current));
                current_width = 0.0;
            }
            let extra = if current.is_empty() {
                item_width
            } else {
                item_gap + item_width
            };
            current_width += extra;
            current.push(Pending {
                series_index: *series_index,
                name: name.clone(),
                color: *color,
                width: item_width,
            });
        }
        if !current.is_empty() {
            rows.push(current);
        }

        for row in &rows {
            let row_width: f64 = row.iter().map(|item| item.width).sum::<f64>()
                + item_gap * row.len().saturating_sub(1) as f64;
            let mut x_cursor = (width - row_width) / 2.0;
            let center_y = cursor_y + row_height / 2.0;
            for item in row {
                let swatch = Rect2D {
                    x: x_cursor,
                    y: center_y - marker / 2.0,
                    width: marker,
                    height: marker,
                };
                legend.push(LegendEntry {
                    series_index: item.series_index,
                    name: item.name.clone(),
                    color: item.color,
                    swatch,
                });
                x_cursor += item.width + item_gap;
            }
            cursor_y += row_height;
        }
        cursor_y += 6.0;
    }

    // 3) 自动边距：按刻度标签 / 轴标题 / 标题图例占位留白
    let y_title_block = if y.title.is_some() || y_right.is_some_and(|axis| axis.title.is_some()) {
        theme.axis_title_size + 6.0
    } else {
        0.0
    };
    let max_y_label_width = y
        .ticks
        .labels
        .iter()
        .map(|label| estimate_text_width(label, theme.tick_label_size))
        .fold(0.0_f64, f64::max);
    let last_x_label_width = x
        .ticks
        .labels
        .last()
        .map(|label| estimate_text_width(label, theme.tick_label_size))
        .unwrap_or(0.0);
    let auto_left = padding + max_y_label_width + theme.tick_length + theme.label_gap;
    let x_right_room = padding.max(last_x_label_width / 2.0 + padding * 0.5);
    // 双纵轴：右侧还要给右轴刻度线 + 刻度标签留白。
    let auto_right = match y_right {
        Some(right) => {
            let max_right_label_width = right
                .ticks
                .labels
                .iter()
                .map(|label| estimate_text_width(label, theme.tick_label_size))
                .fold(0.0_f64, f64::max);
            x_right_room.max(padding + max_right_label_width + theme.tick_length + theme.label_gap)
        }
        None => x_right_room,
    };
    let auto_top = cursor_y + y_title_block;
    let auto_bottom = theme.tick_length
        + theme.label_gap
        + theme.tick_label_size
        + if x.title.is_some() {
            6.0 + theme.axis_title_size
        } else {
            0.0
        }
        + padding;

    let margin = match options.margin {
        Some(margin) => {
            if margin.top + f64::EPSILON < cursor_y + y_title_block {
                return Err(PlotError::BadLayout(
                    "margin top is too small for the title, legend and axis title",
                ));
            }
            margin
        }
        None => Margin {
            left: auto_left,
            right: auto_right,
            top: auto_top,
            bottom: auto_bottom,
        },
    };

    let plot = Rect2D {
        x: margin.left,
        y: margin.top,
        width: width - margin.left - margin.right,
        height: height - margin.top - margin.bottom,
    };
    if !plot.width.is_finite()
        || !plot.height.is_finite()
        || plot.width <= 0.0
        || plot.height <= 0.0
    {
        return Err(PlotError::BadLayout(
            "canvas is too small for the chart margins",
        ));
    }

    Ok(Layout {
        plot,
        title_position,
        title_text,
        legend,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_width_counts_ascii_narrower_than_cjk() {
        let ascii = estimate_text_width("1234", 10.0);
        let cjk = estimate_text_width("一二三四", 10.0);
        // geom23_text 无字体估算：ASCII 0.55 em、CJK 1.0 em。
        assert!((ascii - 22.0).abs() < 1e-4);
        assert!((cjk - 40.0).abs() < 1e-4);
    }

    #[test]
    fn visible_title_trims_and_drops_blank() {
        let blank = ChartOptions::new(100.0, 100.0).title("   ");
        assert_eq!(visible_title(&blank), None);
        let titled = ChartOptions::new(100.0, 100.0).title(" 销量 ");
        assert_eq!(visible_title(&titled), Some("销量"));
    }
}
