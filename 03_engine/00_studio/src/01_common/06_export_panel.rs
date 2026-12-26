// 代码风格鸿蒙化
// USD 未涉及：导出按钮面板只往最终帧缓冲上落底板与字形；真正的 USD 落盘在 `stage::write_usda`。
//! 三维案例的「导出 USD 场景…」按钮面板（`.with_export_panel(默认文件名)` 声明后才有）。
//!
//! 迁自 V2 `02_import_modle` 的 `ExportPanel`（一扇带模型来源的业务面板 + 一颗导出按钮）：
//! - 版面：贴视口右上角（距右 / 上各 [`PANEL_MARGIN`] pt），一块圆角感的暗色按钮
//!   「导出 USD 场景…」（宽 [`BUTTON_WIDTH_PT`] pt、高 [`BUTTON_HEIGHT_PT`] pt、字 [`FONT_PT`] pt）；
//! - 落笔：底板 / 边框走 `geom23_image::blend::{fill_rect_px, stroke_line_px}`（线性颜色经
//!   `Rgba::from_hex` 从 sRGB 色值折线性），文字走 `geom23_text`（整形 + 排版）+
//!   `geom23_scene2d::glyph::GlyphAtlas`（字形覆盖率混色）——与性能面板 / 模型编辑器面板同一套 SDK 文字栈；
//! - 命中：上一帧落笔时记下的逻辑 pt 矩形（[`ExportPanel::hits`]）；点中由引擎帧循环唤起系统
//!   「另存为」（`geom23_platform::dialogs::save_file_detailed`）→ `stage::write_usda` 写整份舞台。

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

/// 面板距视口右边 / 上边（pt）。
pub const PANEL_MARGIN: f32 = 10.0;
/// 按钮宽（pt）。
pub const BUTTON_WIDTH_PT: f32 = 176.0;
/// 按钮高（pt）。
pub const BUTTON_HEIGHT_PT: f32 = 32.0;
/// 按钮文字（与 V2 `ExportPanel` 同字）。
pub const BUTTON_LABEL: &str = "导出 USD 场景…";
/// 按钮字号（pt）。
const FONT_PT: f32 = 13.0;
/// 面板字体的环境变量名（与性能面板 / 模型编辑器面板同名，可覆盖）。
const FONT_ENV: &str = "GEOM23_PANEL_FONT";

/// 排版缓存键：文本 + 排版宽（bit）+ 像素字号（bit）。
type LayoutCache = Mutex<HashMap<(String, u64, u64), Arc<Layout>>>;

/// 导出按钮面板的落笔器：字体 + 整形器 + 字形图集 + 上一帧按钮矩形（逻辑 pt，命中用）。
pub struct ExportPanel {
    /// 原始字体（DPI 变化时按新像素字号重建图集）。
    font: FontData,
    /// 逻辑 pt → 物理 px 的像素密度。
    scale: f32,
    shaper: FontShaper,
    atlas: GlyphAtlas,
    /// 上一帧落笔的按钮矩形 `[x, y, w, h]`（逻辑 pt；命中测试用）。
    rect: [f32; 4],
    /// 跨帧排版缓存。
    cache: LayoutCache,
}

impl ExportPanel {
    /// 建面板落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。
    ///
    /// # Errors
    ///
    /// 找不到 / 解析不了任何字体时返回错误（不画无字底板充数）。
    pub fn new() -> Result<Self, StudioError> {
        if let Ok(font) = FontData::parse(bundled_ui_font_bytes().to_vec()) {
            return Ok(Self::with_font(font));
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
                    Ok(font) => return Ok(Self::with_font(font)),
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
    #[must_use]
    pub fn with_font(font: FontData) -> Self {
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
            rect: [0.0; 4],
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// 设定逻辑 pt → 物理 px 的像素密度（DPI / 96）：变了就按新像素字号重建图集并清排版缓存。
    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if (self.scale - scale).abs() <= 1e-4 {
            return;
        }
        self.scale = scale;
        if let Ok(mut guard) = self.cache.lock() {
            guard.clear();
        }
        self.atlas = GlyphAtlas::new(
            self.font.clone(),
            f64::from(FONT_PT) * f64::from(scale),
            panel_glyph_samples(),
        );
    }

    /// 当前像素密度。
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// 上一帧落笔的按钮矩形（逻辑 pt）。
    #[must_use]
    pub fn rect(&self) -> [f32; 4] {
        self.rect
    }

    /// 命中测试：逻辑 pt `(x, y)` 是否落在按钮上。
    #[must_use]
    pub fn hits(&self, pos: [f64; 2]) -> bool {
        let [x, y, w, h] = self.rect;
        pos[0] >= f64::from(x)
            && pos[0] < f64::from(x + w)
            && pos[1] >= f64::from(y)
            && pos[1] < f64::from(y + h)
    }

    /// 取（或排版并缓存）按钮文字的 `Layout`（像素字号 = 13 pt × 密度）。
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

    /// 落笔整块面板（底板 + 边框 + 居中文字），并记下按钮矩形供下一帧命中。
    ///
    /// `logical` 是当前逻辑画幅（pt）；落笔前统一乘像素密度换成物理像素（与性能面板同口径）。
    pub fn paint(&mut self, target: &mut ImageBuffer, logical: (f32, f32)) {
        let scale = f64::from(self.scale);
        let (logical_w, _) = (f64::from(logical.0), f64::from(logical.1));
        let x = (logical_w - f64::from(PANEL_MARGIN + BUTTON_WIDTH_PT)).max(0.0);
        let y = f64::from(PANEL_MARGIN);
        self.rect = [x as f32, y as f32, BUTTON_WIDTH_PT, BUTTON_HEIGHT_PT];
        let (x0, y0) = (x * scale, y * scale);
        let (x1, y1) = (
            (x + f64::from(BUTTON_WIDTH_PT)) * scale,
            (y + f64::from(BUTTON_HEIGHT_PT)) * scale,
        );
        // 底板：Ant Design 主色蓝（#1668DC）+ 亮边（#3C89E8）+ 白字。
        let background = Rgba::from_hex(0x16_68_DC);
        fill_rect_px(
            target,
            x0,
            y0,
            x1,
            y1,
            [background.r, background.g, background.b],
            1.0,
        );
        let border = Rgba::from_hex(0x3C_89_E8);
        stroke_line_px(
            target,
            [x0, y0],
            [x1, y0],
            [border.r, border.g, border.b],
            1.0,
        );
        stroke_line_px(
            target,
            [x1, y0],
            [x1, y1],
            [border.r, border.g, border.b],
            1.0,
        );
        stroke_line_px(
            target,
            [x1, y1],
            [x0, y1],
            [border.r, border.g, border.b],
            1.0,
        );
        stroke_line_px(
            target,
            [x0, y1],
            [x0, y0],
            [border.r, border.g, border.b],
            1.0,
        );

        let laid = self.layout_text(BUTTON_LABEL, (x1 - x0).max(1.0));
        let text_w = laid.lines.first().map_or(0.0, |line| line.width);
        let line_h = f64::from(FONT_PT) * scale * 1.25;
        let text_x = x0 + ((x1 - x0) - text_w) * 0.5;
        let text_top = y0 + ((y1 - y0) - line_h) * 0.5;
        let ascent = f64::from(self.atlas.ascent_px());
        let fill = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        for line in &laid.lines {
            let baseline = text_top + line.top + ascent;
            let _ = self
                .atlas
                .draw_line(target, line, text_x, baseline, fill, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    #[test]
    fn button_rect_sits_at_top_right_and_hits_inside_only() {
        let mut panel = ExportPanel::with_font(geom23_text::tests_support::tiny_font());
        let extent = Extent2D {
            width: 800,
            height: 600,
        };
        let mut target =
            ImageBuffer::from_vec(extent, 4, vec![0.0; 800 * 600 * 4]).expect("帧缓冲");
        panel.paint(&mut target, (800.0, 600.0));
        let [x, y, w, h] = panel.rect();
        assert!((x + w - (800.0 - PANEL_MARGIN)).abs() < 1e-3);
        assert!((y - PANEL_MARGIN).abs() < 1e-3);
        assert!(panel.hits([f64::from(x + w * 0.5), f64::from(y + h * 0.5)]));
        assert!(!panel.hits([f64::from(x - 5.0), f64::from(y + h * 0.5)]));
    }
}
