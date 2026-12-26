//! 画布与样式：画布选项 [`ChartOptions`]、边距 [`Margin`]、主题 [`Theme`]（调色板 / 文字 / 轴线配色 / 尺寸）。
//!
//! 颜色一律用契约 `base::Color4`（线性 RGBA、非预乘）；[`srgb_hex`] 把常见的 sRGB 十六进制色
//! 转成线性值，默认调色板取 ECharts 5 的九色循环。

use geom23_contracts::base::Color4;

use crate::error::{PlotError, Result};

/// 画布四周边距（像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margin {
    /// 左边距。
    pub left: f64,
    /// 右边距。
    pub right: f64,
    /// 上边距。
    pub top: f64,
    /// 下边距。
    pub bottom: f64,
}

/// 主题：颜色与排版尺寸。
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// 画布背景色（alpha 为 0 时不画背景矩形）。
    pub background: Color4,
    /// 刻度标签 / 轴标题 / 图例文字颜色。
    pub text_color: Color4,
    /// 图表标题颜色。
    pub title_color: Color4,
    /// 坐标轴线与刻度线颜色。
    pub axis_color: Color4,
    /// 网格线颜色。
    pub grid_color: Color4,
    /// 坐标区细边框颜色；`None` = 不画边框（默认）。
    pub border_color: Option<Color4>,
    /// 系列调色板（按系列序号循环取色；不得为空）。
    pub palette: Vec<Color4>,
    /// 标题字号。
    pub title_size: f64,
    /// 轴标题字号。
    pub axis_title_size: f64,
    /// 刻度标签字号。
    pub tick_label_size: f64,
    /// 图例文字字号。
    pub legend_size: f64,
    /// 刻度线长度（像素）。
    pub tick_length: f64,
    /// 刻度线与标签的间距（像素）。
    pub label_gap: f64,
    /// 画布内边距（像素）。
    pub padding: f64,
    /// 图例色块边长（像素）。
    pub legend_marker_size: f64,
    /// 图例色块与文字的间距（像素）。
    pub legend_marker_gap: f64,
    /// 图例项之间的间距（像素）。
    pub legend_item_gap: f64,
    /// 面积系列填充的不透明度倍率（`0..=1`，乘在系列色 alpha 上）。
    pub area_opacity: f32,
}

impl Theme {
    /// MATLAB 对照主题：白底、深灰文字 / 轴线，系列色序换成 MATLAB（R2014b+）默认七色
    /// `#0072BD #D95319 #EDB120 #7E2F8E #77AC30 #4DBEEE #A2142F`，其余尺寸同默认主题。
    ///
    /// 用于与 MATLAB 的 `plot` / `scatter` / `bar` / `semilogy` 导出图逐色对照；库默认主题仍是 ECharts 口径。
    #[must_use]
    pub fn matlab() -> Self {
        Self {
            text_color: srgb_hex(0x262626),
            title_color: srgb_hex(0x262626),
            axis_color: srgb_hex(0x262626),
            palette: vec![
                srgb_hex(0x0072BD),
                srgb_hex(0xD95319),
                srgb_hex(0xEDB120),
                srgb_hex(0x7E2F8E),
                srgb_hex(0x77AC30),
                srgb_hex(0x4DBEEE),
                srgb_hex(0xA2142F),
            ],
            ..Self::default()
        }
    }

    /// 按系列序号从调色板取色（循环取模；调色板为空时退回白色，装配阶段会先拒绝空调色板）。
    #[must_use]
    pub fn series_color(&self, index: usize) -> Color4 {
        if self.palette.is_empty() {
            return Color4::WHITE;
        }
        self.palette[index % self.palette.len()]
    }

    /// 校验主题：调色板非空、尺寸为正、间距非负、面积倍率在 `0..=1`。
    pub(crate) fn validate(&self) -> Result<()> {
        if self.palette.is_empty() {
            return Err(PlotError::BadLayout("theme palette must not be empty"));
        }
        let sizes = [
            self.title_size,
            self.axis_title_size,
            self.tick_label_size,
            self.legend_size,
            self.legend_marker_size,
        ];
        if sizes
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
        {
            return Err(PlotError::BadLayout(
                "theme font and marker sizes must be positive and finite",
            ));
        }
        let lengths = [
            self.tick_length,
            self.label_gap,
            self.padding,
            self.legend_marker_gap,
            self.legend_item_gap,
        ];
        if lengths
            .iter()
            .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(PlotError::BadLayout(
                "theme lengths must be finite and non-negative",
            ));
        }
        if !self.area_opacity.is_finite() || !(0.0..=1.0).contains(&self.area_opacity) {
            return Err(PlotError::BadLayout(
                "theme area_opacity must be within 0..=1",
            ));
        }
        Ok(())
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: Color4::WHITE,
            text_color: srgb_hex(0x333333),
            title_color: srgb_hex(0x333333),
            axis_color: srgb_hex(0x6E7079),
            grid_color: srgb_hex(0xE0E6F1),
            border_color: None,
            palette: vec![
                srgb_hex(0x5470C6),
                srgb_hex(0x91CC75),
                srgb_hex(0xFAC858),
                srgb_hex(0xEE6666),
                srgb_hex(0x73C0DE),
                srgb_hex(0x3BA272),
                srgb_hex(0xFC8452),
                srgb_hex(0x9A60B4),
                srgb_hex(0xEA7CCC),
            ],
            title_size: 18.0,
            axis_title_size: 12.0,
            tick_label_size: 12.0,
            legend_size: 12.0,
            tick_length: 4.0,
            label_gap: 4.0,
            padding: 12.0,
            legend_marker_size: 12.0,
            legend_marker_gap: 5.0,
            legend_item_gap: 18.0,
            area_opacity: 0.3,
        }
    }
}

/// 把 sRGB 十六进制色（`0xRRGGBB`）转成线性 RGBA（`a = 1`）。
///
/// 契约 `base::Color4` 存的是线性值（sRGB 只在 io / Present 边界出现），换算走
/// `geom23_math::transfer::srgb_to_linear`，本层不自留传递函数。
#[must_use]
pub fn srgb_hex(hex: u32) -> Color4 {
    geom23_math::color::srgb_hex(hex)
}

/// 画布与装配选项。
#[derive(Clone, Debug, PartialEq)]
pub struct ChartOptions {
    /// 画布宽（像素，正有限）。
    pub width: f64,
    /// 画布高（像素，正有限）。
    pub height: f64,
    /// 标题；`None` 或纯空白不出标题。
    pub title: Option<String>,
    /// 是否显示图例（默认显示；单条系列可用 `SeriesSpec::without_legend` 单独关闭）。
    pub legend: bool,
    /// 显式边距；`None` 按刻度标签 / 标题 / 图例自动留白。
    pub margin: Option<Margin>,
    /// 主题。
    pub theme: Theme,
}

impl ChartOptions {
    /// 指定画布宽高，其余取默认（无标题、显示图例、自动边距、默认主题）。
    #[must_use]
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            title: None,
            legend: true,
            margin: None,
            theme: Theme::default(),
        }
    }

    /// 设标题。
    #[must_use]
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = Some(text.into());
        self
    }

    /// 开关图例。
    #[must_use]
    pub fn legend(mut self, show: bool) -> Self {
        self.legend = show;
        self
    }

    /// 指定显式边距（不再自动留白）。
    #[must_use]
    pub fn margin(mut self, margin: Margin) -> Self {
        self.margin = Some(margin);
        self
    }

    /// 替换主题。
    #[must_use]
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// 校验画布宽高、主题与显式边距。
    pub(crate) fn validate(&self) -> Result<()> {
        if !self.width.is_finite()
            || !self.height.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return Err(PlotError::BadLayout(
                "canvas width and height must be positive and finite",
            ));
        }
        self.theme.validate()?;
        if let Some(margin) = self.margin {
            let values = [margin.left, margin.right, margin.top, margin.bottom];
            if values
                .iter()
                .any(|value| !value.is_finite() || *value < 0.0)
            {
                return Err(PlotError::BadLayout(
                    "margin values must be finite and non-negative",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_hex_converts_to_linear() {
        let white = srgb_hex(0xFFFFFF);
        assert!((white.r - 1.0).abs() < 1e-6);
        assert!((white.g - 1.0).abs() < 1e-6);
        assert!((white.b - 1.0).abs() < 1e-6);
        assert_eq!(white.a, 1.0);

        let black = srgb_hex(0x000000);
        assert_eq!(black.r, 0.0);
        assert_eq!(black.b, 0.0);

        // sRGB 0x80 ≈ 0.50196 → 线性 ≈ 0.21586
        let gray = srgb_hex(0x808080);
        assert!((gray.r - 0.215_86).abs() < 1e-4, "r = {}", gray.r);
        // 深色走线性段：0x0A = 10/255 = 0.0392 → /12.92 ≈ 0.00304
        let dark = srgb_hex(0x0A0A0A);
        assert!((dark.r - 0.003_035).abs() < 1e-5, "r = {}", dark.r);
    }

    #[test]
    fn default_theme_is_valid_and_cycles_palette() {
        let theme = Theme::default();
        assert!(theme.validate().is_ok());
        assert_eq!(theme.palette.len(), 9);
        assert_eq!(theme.series_color(0), theme.palette[0]);
        assert_eq!(theme.series_color(9), theme.palette[0]);
        assert_eq!(theme.series_color(10), theme.palette[1]);
    }

    #[test]
    fn matlab_theme_uses_seven_colour_order() {
        let theme = Theme::matlab();
        assert!(theme.validate().is_ok());
        assert_eq!(theme.palette.len(), 7);
        // 调色板回写 sRGB 十六进制应与 MATLAB 默认色序一致（取色误差 0）
        let hex: Vec<String> = theme
            .palette
            .iter()
            .map(|color| crate::svg::color_to_hex(*color))
            .collect();
        assert_eq!(
            hex,
            vec!["#0072BD", "#D95319", "#EDB120", "#7E2F8E", "#77AC30", "#4DBEEE", "#A2142F"]
        );
        assert_eq!(theme.series_color(7), theme.palette[0]);
    }

    #[test]
    fn invalid_theme_values_are_rejected() {
        let no_palette = Theme {
            palette: Vec::new(),
            ..Theme::default()
        };
        assert!(matches!(
            no_palette.validate(),
            Err(PlotError::BadLayout(_))
        ));

        let zero_title = Theme {
            title_size: 0.0,
            ..Theme::default()
        };
        assert!(matches!(
            zero_title.validate(),
            Err(PlotError::BadLayout(_))
        ));

        let negative_padding = Theme {
            padding: -1.0,
            ..Theme::default()
        };
        assert!(matches!(
            negative_padding.validate(),
            Err(PlotError::BadLayout(_))
        ));

        let bad_area = Theme {
            area_opacity: 1.5,
            ..Theme::default()
        };
        assert!(matches!(bad_area.validate(), Err(PlotError::BadLayout(_))));
    }

    #[test]
    fn options_builder_and_validation() {
        let options = ChartOptions::new(640.0, 400.0)
            .title("销量")
            .legend(false)
            .margin(Margin {
                left: 40.0,
                right: 20.0,
                top: 30.0,
                bottom: 30.0,
            });
        assert_eq!(options.width, 640.0);
        assert_eq!(options.title.as_deref(), Some("销量"));
        assert!(!options.legend);
        assert!(options.margin.is_some());
        assert!(options.validate().is_ok());

        assert!(matches!(
            ChartOptions::new(0.0, 10.0).validate(),
            Err(PlotError::BadLayout(_))
        ));
        assert!(matches!(
            ChartOptions::new(f64::NAN, 10.0).validate(),
            Err(PlotError::BadLayout(_))
        ));
        let bad_margin = ChartOptions::new(100.0, 100.0).margin(Margin {
            left: -1.0,
            right: 0.0,
            top: 0.0,
            bottom: 0.0,
        });
        assert!(matches!(
            bad_margin.validate(),
            Err(PlotError::BadLayout(_))
        ));
    }
}
