// 代码风格鸿蒙化
// USD 未涉及：颜色条图例只往最终帧缓冲上落底板、色块与字形，不碰 USD 场景。
//! 是什么：三维案例的**颜色条图例叠加层**——贴视口右侧的一块竖直色条（底板 + 标题 + 渐变色块 + 刻度值），
//!   用于 `geom23_viz` 的可视化案例（模型按数值着色）把「数据名称 + 数值范围 + 颜色对应」画在视口旁边。
//!
//! 分工：案例只交 [`ColorBarSpec`]（标题 / 自下而上的颜色 / 刻度文字，通常由 `geom23_viz::lut::ColorBar` 折算）；
//!   版面、落笔（`geom23_image::blend::{fill_rect_px, stroke_line_px}` + `geom23_text` 排版 + 字形图集）、
//!   DPI 换算全在这里，与模型编辑器左侧面板同一套 SDK 文字栈。
//!
//! 落笔：底板 `#141414` 不透明（叠加层每帧重画在同一帧缓冲上，不透明底不会层层叠深），左沿一条 `#424242`
//!   分隔线；色块按 `colors` 自下而上分段线性插值；刻度文字按等间隔排在色块右侧。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use geom23_contracts::base::Color4;
use geom23_contracts::font::FaceId;
use geom23_image::blend::{fill_rect_px, stroke_line_px};
use geom23_image::buffer::ImageBuffer;
use geom23_platform::fonts::{bundled_ui_font_bytes, font_candidates, read_font_bytes};
use geom23_scene2d::glyph::GlyphAtlas;
use geom23_text::face::FontFaceRef;
use geom23_text::fontdata::FontData;
use geom23_text::layout;
use geom23_text::line::Layout;
use geom23_text::shaping::FontShaper;
use geom23_text::style::{CharStyle, LineHeight, ParagraphStyle};

use crate::error::StudioError;
use crate::renderer::antialias::panel_glyph_samples;
use crate::style::Rgba;

/// 颜色条声明（案例侧填；颜色自下而上：下标 0 = 最小值处，末位 = 最大值处）。
#[derive(Clone, Debug, PartialEq)]
pub struct ColorBarSpec {
    /// 数据名称（图例标题，例如 `height`）。
    pub title: String,
    /// 色块颜色（线性 RGBA，非预乘；自下而上排列，至少 2 个）。
    pub colors: Vec<[f32; 4]>,
    /// 刻度文字（按数值升序，与色块自上而下等间隔对应；通常 2..=11 条）。
    pub tick_labels: Vec<String>,
}

/// 面板宽（逻辑 pt）。
const PANEL_WIDTH_PT: f32 = 132.0;
/// 面板内左右留白（pt）。
const PAD_X: f32 = 14.0;
/// 面板顶部留白（pt）。
const PAD_TOP: f32 = 14.0;
/// 面板统一字号（pt）。
const FONT_PT: f32 = 13.0;
/// 色块宽（pt）。
const BAR_WIDTH_PT: f32 = 22.0;
/// 标题块高（pt）与色块上沿距面板顶的距离（pt）。
const BAR_TOP_PT: f32 = 44.0;
/// 色块下沿距面板底的距离（pt，给最下面的刻度文字留位置）。
const BAR_BOTTOM_PT: f32 = 34.0;
/// 色块与刻度文字的间距（pt）。
const LABEL_GAP_PT: f32 = 10.0;
/// 面板字体的环境变量名（与性能面板同名，可覆盖）。
const FONT_ENV: &str = "GEOM23_PANEL_FONT";

/// 排版缓存键：文本 + 排版宽（bit）+ 像素字号（bit）。
type LayoutCache = Mutex<HashMap<(String, u64, u64), Arc<Layout>>>;

/// 颜色条图例落笔器：字体 + 整形器 + 字形图集 + 声明 + 上一帧像素密度。
pub(crate) struct ColorBarPainter {
    /// 原始字体（DPI 变化时按新像素字号重建图集）。
    font: FontData,
    /// 逻辑 pt → 物理 px 的像素密度。
    scale: f32,
    shaper: FontShaper,
    atlas: GlyphAtlas,
    /// 声明（只读）。
    spec: ColorBarSpec,
    /// 跨帧排版缓存。
    cache: LayoutCache,
}

impl ColorBarPainter {
    /// 建落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。
    pub(crate) fn new(spec: ColorBarSpec) -> Result<Self, StudioError> {
        if spec.colors.len() < 2 {
            return Err(StudioError::new(
                "颜色条：colors 至少需要 2 个颜色（自下而上）",
            ));
        }
        if let Ok(font) = FontData::parse(bundled_ui_font_bytes().to_vec()) {
            return Ok(Self::with_font(font, spec));
        }
        let candidates = font_candidates(Some(FONT_ENV));
        if candidates.is_empty() {
            return Err(StudioError::new(
                "找不到可用字体：请设置环境变量 GEOM23_PANEL_FONT 指向一份 TrueType（.ttf）",
            ));
        }
        let mut failures = Vec::new();
        for path in &candidates {
            match read_font_bytes(path) {
                Ok(bytes) => match FontData::parse(bytes) {
                    Ok(font) => return Ok(Self::with_font(font, spec)),
                    Err(error) => failures.push(format!("{}（解析失败：{error}）", path.display())),
                },
                Err(error) => failures.push(format!("{}（读取失败：{error}）", path.display())),
            }
        }
        Err(StudioError::new(format!(
            "没有可解析的面板字体：{}",
            failures.join("；")
        )))
    }

    /// 用给定字体建落笔器（测试夹具 / `new` 共用）。
    pub(crate) fn with_font(font: FontData, spec: ColorBarSpec) -> Self {
        let face = FontFaceRef {
            face: FaceId(0),
            family: String::new(),
        };
        let shaper = FontShaper::new(font.clone(), face);
        let atlas = GlyphAtlas::new(font.clone(), f64::from(FONT_PT), panel_glyph_samples());
        Self {
            font,
            scale: 1.0,
            shaper,
            atlas,
            spec,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// 设置逻辑 pt → 物理 px 的像素密度；字号变了就按新像素字号重建字形图集并清排版缓存。
    pub(crate) fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if (scale - self.scale).abs() < 1.0e-6 {
            return;
        }
        self.scale = scale;
        self.atlas = GlyphAtlas::new(
            self.font.clone(),
            f64::from(FONT_PT) * f64::from(scale),
            panel_glyph_samples(),
        );
        if let Ok(mut guard) = self.cache.lock() {
            guard.clear();
        }
    }

    /// 取（或首次排版并写入）一段文字的 `Layout`（像素字号 = 13 pt × 密度）。
    fn layout_text(&self, text: &str, max_width_px: f64) -> Arc<Layout> {
        let size = f64::from(FONT_PT) * f64::from(self.scale);
        let key = (text.to_owned(), max_width_px.to_bits(), size.to_bits());
        if let Some(layout) = self
            .cache
            .lock()
            .ok()
            .and_then(|guard| guard.get(&key).map(Arc::clone))
        {
            return layout;
        }
        let paragraph = ParagraphStyle {
            line_height: LineHeight::Absolute(size * 1.25),
            max_width: max_width_px.is_finite().then_some(max_width_px),
            ..ParagraphStyle::default()
        };
        let laid = layout::layout_with(&self.shaper, text, &paragraph, &CharStyle::new(size))
            .unwrap_or_else(|_| Layout::from_lines(Vec::new()));
        let laid = Arc::new(laid);
        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(key, Arc::clone(&laid));
        }
        laid
    }

    /// 把一份 `Layout` 混到目标帧上：`x_px` 是左沿、`top_px` 是文字块上沿（基线按图集 ascent）。
    fn draw_layout(
        &mut self,
        target: &mut ImageBuffer,
        laid: &Layout,
        x_px: f64,
        top_px: f64,
        fill: Color4,
    ) {
        let ascent = f64::from(self.atlas.ascent_px());
        for line in &laid.lines {
            let baseline = top_px + line.top + ascent;
            let _ = self
                .atlas
                .draw_line(target, line, x_px, baseline, fill, None);
        }
    }

    /// 按 `t`（`0..=1`，自下而上）在 `colors` 上分段线性取色（线性 RGB）。
    fn sample_rgb(&self, t: f64) -> [f32; 3] {
        let colors = &self.spec.colors;
        let last = colors.len() - 1;
        let position = t.clamp(0.0, 1.0) * last as f64;
        let lower = (position.floor() as usize).min(last);
        let upper = (lower + 1).min(last);
        let frac = (position - lower as f64) as f32;
        let a = colors[lower];
        let b = colors[upper];
        [
            a[0] + (b[0] - a[0]) * frac,
            a[1] + (b[1] - a[1]) * frac,
            a[2] + (b[2] - a[2]) * frac,
        ]
    }

    /// 落笔整条图例：右侧底板 + 标题 + 渐变色块（带边框）+ 刻度文字。
    pub(crate) fn paint(&mut self, target: &mut ImageBuffer) {
        let scale = f64::from(self.scale);
        let width_px = f64::from(target.width());
        let height_px = f64::from(target.height());
        let panel_w_px = f64::from(PANEL_WIDTH_PT) * scale;
        let x_panel = (width_px - panel_w_px).max(0.0);
        let height_pt = height_px / scale;

        // 底板 + 左沿分隔线（不透明，每帧重画不会叠深）。
        let (bg, _) = rgb_alpha(0x14_14_14, 1.0);
        fill_rect_px(target, x_panel, 0.0, width_px, height_px, bg, 1.0);
        let (border, _) = rgb_alpha(0x42_42_42, 1.0);
        stroke_line_px(target, [x_panel, 0.0], [x_panel, height_px], border, 1.0);

        // 标题。
        let line_h = f64::from(FONT_PT) * scale * 1.25;
        let title_max = f64::from(PANEL_WIDTH_PT - 2.0 * PAD_X) * scale;
        let title = self.spec.title.clone();
        let laid = self.layout_text(&title, title_max);
        self.draw_layout(
            target,
            &laid,
            x_panel + f64::from(PAD_X) * scale,
            f64::from(PAD_TOP) * scale,
            color4(0xFF_FF_FF, 0.96),
        );

        // 色块几何（物理像素）：上沿在标题下方，下沿给最底刻度留位置；面板太矮时压缩。
        let bar_x0 = x_panel + f64::from(PAD_X) * scale;
        let bar_x1 = bar_x0 + f64::from(BAR_WIDTH_PT) * scale;
        let top_pt = f64::from(BAR_TOP_PT);
        let bottom_pt = (height_pt - f64::from(BAR_BOTTOM_PT)).max(top_pt + 24.0);
        let bar_top = top_pt * scale;
        let bar_bottom = bottom_pt * scale;
        let span = (bar_bottom - bar_top).max(1.0);

        // 渐变色块：逐物理像素行填色（自下而上取色）。
        let start = bar_top.floor() as i64;
        let end = bar_bottom.ceil() as i64;
        for row in start..end {
            let y0 = (row as f64).max(bar_top);
            let y1 = ((row + 1) as f64).min(bar_bottom);
            if y1 <= y0 {
                continue;
            }
            let mid = 0.5 * (y0 + y1);
            let t = (bar_bottom - mid) / span;
            let rgb = self.sample_rgb(t);
            fill_rect_px(target, bar_x0, y0, bar_x1, y1, rgb, 1.0);
        }
        let (bar_border, _) = rgb_alpha(0x8C_8C_8C, 1.0);
        stroke_line_px(
            target,
            [bar_x0, bar_top],
            [bar_x1, bar_top],
            bar_border,
            1.0,
        );
        stroke_line_px(
            target,
            [bar_x0, bar_bottom],
            [bar_x1, bar_bottom],
            bar_border,
            1.0,
        );
        stroke_line_px(
            target,
            [bar_x0, bar_top],
            [bar_x0, bar_bottom],
            bar_border,
            1.0,
        );
        stroke_line_px(
            target,
            [bar_x1, bar_top],
            [bar_x1, bar_bottom],
            bar_border,
            1.0,
        );

        // 刻度文字：自下而上等间隔排在色块右侧（下标 0 = 最小值的刻度）。
        let count = self.spec.tick_labels.len();
        let label_max = (x_panel + panel_w_px - (bar_x1 + f64::from(LABEL_GAP_PT) * scale))
            .max(f64::from(FONT_PT) * scale);
        let labels = self.spec.tick_labels.clone();
        for (index, label) in labels.iter().enumerate() {
            let t = if count <= 1 {
                0.0
            } else {
                index as f64 / (count - 1) as f64
            };
            let center_y = bar_bottom - t * span;
            let laid = self.layout_text(label, label_max);
            self.draw_layout(
                target,
                &laid,
                bar_x1 + f64::from(LABEL_GAP_PT) * scale,
                center_y - line_h * 0.5,
                color4(0xE6_E6_E6, 1.0),
            );
        }
    }
}

/// sRGB 十六进制色 → 线性 RGB 三通道 + 透明度（走 [`crate::style::Rgba::from_hex`]）。
fn rgb_alpha(hex: u32, alpha: f32) -> ([f32; 3], f32) {
    let color = Rgba::from_hex(hex);
    ([color.r, color.g, color.b], alpha)
}

/// 线性 RGB + 透明度 → 契约颜色（字形混色用）。
fn color4(hex: u32, alpha: f32) -> Color4 {
    let (rgb, alpha) = rgb_alpha(hex, alpha);
    Color4 {
        r: rgb[0],
        g: rgb[1],
        b: rgb[2],
        a: alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    fn blue_red_spec() -> ColorBarSpec {
        ColorBarSpec {
            title: "height".into(),
            colors: vec![
                [0.0, 0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0, 1.0],
                [1.0, 0.0, 0.0, 1.0],
            ],
            tick_labels: vec!["-1.000".into(), "0.000".into(), "1.000".into()],
        }
    }

    fn blank(width: u32, height: u32) -> ImageBuffer {
        ImageBuffer::new(geom23_image::buffer::ImageDesc::new(
            Extent2D { width, height },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        ))
    }

    fn pixel(image: &ImageBuffer, x: u32, y: u32) -> [f32; 4] {
        let at = (y as usize * image.width() as usize + x as usize) * 4;
        let data = image.data();
        [data[at], data[at + 1], data[at + 2], data[at + 3]]
    }

    #[test]
    fn sample_walks_colours_bottom_up() {
        let painter = ColorBarPainter::with_font(
            FontData::parse(bundled_ui_font_bytes().to_vec()).unwrap(),
            blue_red_spec(),
        );
        let low = painter.sample_rgb(0.0);
        assert!((low[2] - 1.0).abs() < 1e-6 && low[0].abs() < 1e-6);
        let mid = painter.sample_rgb(0.5);
        assert!((mid[1] - 1.0).abs() < 1e-6 && mid[0].abs() < 1e-6);
        let high = painter.sample_rgb(1.0);
        assert!((high[0] - 1.0).abs() < 1e-6 && high[2].abs() < 1e-6);
    }

    #[test]
    fn paint_puts_blue_at_bottom_red_at_top_and_panel_on_the_right() {
        let mut painter = ColorBarPainter::with_font(
            FontData::parse(bundled_ui_font_bytes().to_vec()).unwrap(),
            blue_red_spec(),
        );
        let mut image = blank(400, 320);
        painter.paint(&mut image);

        // 色块中心列：右侧面板 x0 = 400 - 132 = 268，色块 x ∈ [282, 304)
        let bar_x = 293;
        let bottom = pixel(&image, bar_x, 305);
        assert!(
            bottom[2] > 0.95 && bottom[0] < 0.05,
            "bottom should be blue: {bottom:?}"
        );
        let top = pixel(&image, bar_x, 52);
        assert!(top[0] > 0.95 && top[2] < 0.05, "top should be red: {top:?}");
        // 左侧视口区域不动（仍为全 0）
        let untouched = pixel(&image, 10, 10);
        assert_eq!(untouched, [0.0, 0.0, 0.0, 0.0]);
        // 面板底板为不透明深灰
        let panel_bg = pixel(&image, 270, 10);
        assert!(panel_bg[3] > 0.99 && panel_bg[0] < 0.05);
    }

    #[test]
    fn rejects_spec_with_fewer_than_two_colours() {
        let bad = ColorBarSpec {
            title: "t".into(),
            colors: vec![[0.0, 0.0, 1.0, 1.0]],
            tick_labels: vec!["0".into()],
        };
        assert!(ColorBarPainter::new(bad).is_err());
    }
}
