// 代码风格鸿蒙化
// USD 未涉及：字形图集只是二维文字覆盖率位图，不碰 USD 场景。
//! 字形覆盖率图集：[`GlyphAtlas`] 把字形编号栅格化成覆盖率位图并按字形缓存，再按基线混到目标缓冲上。
//!
//! # 分工
//!
//! - 轮廓取 `geom23_text::outline::glyph_outline`（本层不解析字体表）；
//! - 一个字形所有轮廓合成一条 `NonZero` 路径（外环 + 内孔一起判定绕数），交
//!   [`crate::raster::rasterize_paths`] 按 [`GlyphAtlas::new`] 的采样档位出覆盖率（取 alpha 通道）；
//! - 落像素走 [`over_pixel`]（非预乘「源压目标」），本层不写混合公式；
//! - 排版（折行 / 基线 / 推进量）归 `geom23_text`，调用方按 `Layout` 给每个字形的笔位与本层基线的差。
//!
//! # 口径
//!
//! - 位图宽 = `ceil(advance) + 2·pad`、高 = `ascent_px + descent_px + 1`，左上角相对笔位基线偏移
//!   `(-pad, -ascent_px)`：负数左偏 / 上伸都装得下，字形内部按 `translation(pad, ascent_px)` 落位；
//! - 空白字形 / 轮廓失败 / 推进量非正给空位图（推进量照 hmtx 取，不编造字形）；
//! - 缺字落到 0 号 `.notdef` 是排版侧（`geom23_text`）的口径；本层按传入字形编号画。

use std::collections::HashMap;

use geom23_contracts::base::{Color4, Extent2D, Rect2D};
use geom23_contracts::curve::{FillRule, PathDesc};
use geom23_image::blend::over_pixel;
use geom23_image::buffer::ImageBuffer;
use geom23_text::fontdata::FontData;
use geom23_text::line::Line;
use geom23_text::outline::glyph_outline;

use crate::raster::{rasterize_paths, StyledPath};
use crate::transform::translation;

/// 字形位图左右各留的出血（px，装负左偏 / 右伸）。
const GLYPH_PAD: u32 = 2;

/// 一个字的覆盖率位图（图集里一项）。
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphBitmap {
    /// 笔位推进量（px）。
    pub advance: f32,
    /// 位图宽（px）。
    pub width: u32,
    /// 位图高（px）。
    pub height: u32,
    /// 位图左上角相对「笔位 x、基线 y」的偏移（px；x 负、y 负）。
    pub offset_x: f32,
    /// 位图左上角的 y 偏移（相对基线，负 = 基线之上）。
    pub offset_y: f32,
    /// 覆盖率（0..1），行优先，宽 × 高；空位图为空 `Vec`。
    pub coverage: Vec<f32>,
}

impl GlyphBitmap {
    /// 是否为空位图（空白字 / 轮廓失败）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.coverage.is_empty()
    }
}

/// 字形图集：一份字体 + 一档字号 + 一档超采样，按字形编号缓存覆盖率位图。
#[derive(Clone, Debug)]
pub struct GlyphAtlas {
    font: FontData,
    size: f64,
    ascent_px: f32,
    descent_px: f32,
    samples: u32,
    glyphs: HashMap<u32, GlyphBitmap>,
}

impl GlyphAtlas {
    /// 建图集：字号非正 / 非有限时按 12 pt 兜底，采样档位至少 1。
    ///
    /// `ascent_px` = 向上取整到整像素的 ascent（位图里基线的 y），`descent_px` = 向下取整的 descent。
    #[must_use]
    pub fn new(font: FontData, size: f64, samples: u32) -> Self {
        let size = if size.is_finite() && size > 0.0 {
            size
        } else {
            12.0
        };
        let (ascent, descender, _line_gap) = font.scaled_metrics(size);
        Self {
            font,
            size,
            ascent_px: ascent.ceil().max(1.0) as f32,
            descent_px: (-descender).max(0.0).ceil() as f32,
            samples: samples.max(1),
            glyphs: HashMap::new(),
        }
    }

    /// 字体字节。
    #[must_use]
    pub fn font(&self) -> &FontData {
        &self.font
    }

    /// 字号（pt）。
    #[must_use]
    pub fn size(&self) -> f64 {
        self.size
    }

    /// 基线之上的整像素高度（位图里基线的 y）。
    #[must_use]
    pub fn ascent_px(&self) -> f32 {
        self.ascent_px
    }

    /// 基线之下的整像素深度。
    #[must_use]
    pub fn descent_px(&self) -> f32 {
        self.descent_px
    }

    /// 取某字形的位图；缓存里没有就现建（轮廓 → 一条 NonZero 路径 → 覆盖率位图）。
    pub fn glyph(&mut self, glyph_id: u32) -> &GlyphBitmap {
        if !self.glyphs.contains_key(&glyph_id) {
            let built = self.build_glyph(glyph_id);
            self.glyphs.insert(glyph_id, built);
        }
        &self.glyphs[&glyph_id]
    }

    /// 把某字形按覆盖率混到 `target`（非预乘源压目标）：位图左上角对齐
    /// `(pen_x + offset_x, baseline + offset_y)`，只改 `clip` 内的像素（`None` = 整幅）。
    ///
    /// 返回是否真的写入了至少一个像素（空位图 / 完全落在裁剪区外 / `alpha <= 0` 为 `false`）。
    pub fn draw_glyph(
        &mut self,
        target: &mut ImageBuffer,
        glyph_id: u32,
        pen_x: f32,
        baseline: f32,
        color: Color4,
        clip: Option<Rect2D>,
    ) -> bool {
        if !color.a.is_finite() || color.a <= 0.0 {
            return false;
        }
        let _ = self.glyph(glyph_id);
        let glyph = &self.glyphs[&glyph_id];
        if glyph.is_empty() {
            return false;
        }
        let target_w = target.width() as i32;
        let target_h = target.height() as i32;
        let left = (pen_x + glyph.offset_x).round() as i32;
        let top = (baseline + glyph.offset_y).round() as i32;
        let (mut clip_x0, mut clip_y0, mut clip_x1, mut clip_y1) = (0_i32, 0_i32, target_w, target_h);
        if let Some(rect) = clip {
            clip_x0 = clip_x0.max(rect.x.ceil() as i32);
            clip_y0 = clip_y0.max(rect.y.ceil() as i32);
            clip_x1 = clip_x1.min((rect.x + rect.width).floor() as i32);
            clip_y1 = clip_y1.min((rect.y + rect.height).floor() as i32);
        }
        let rgb = [color.r, color.g, color.b];
        let mut any = false;
        for gy in 0..glyph.height as i32 {
            let py = top + gy;
            if py < clip_y0 || py >= clip_y1 {
                continue;
            }
            for gx in 0..glyph.width as i32 {
                let px = left + gx;
                if px < clip_x0 || px >= clip_x1 {
                    continue;
                }
                let coverage = glyph.coverage[(gy * glyph.width as i32 + gx) as usize];
                if coverage <= 0.0 {
                    continue;
                }
                let alpha = (coverage * color.a).clamp(0.0, 1.0);
                if over_pixel(target, px as u32, py as u32, rgb, alpha) {
                    any = true;
                }
            }
        }
        any
    }

    /// 把字形按覆盖率混到**不透明**目标（目标 alpha 恒为 1）。
    ///
    /// 与 [`GlyphAtlas::draw_glyph`] 的像素公式相同，但省去每像素的 alpha 除法、越界检查和
    /// 目标 alpha 回算；面板 / UI 画布先铺不透明底色，文字落笔时满足该前提。
    pub fn draw_glyph_opaque(
        &mut self,
        target: &mut ImageBuffer,
        glyph_id: u32,
        pen_x: f32,
        baseline: f32,
        color: Color4,
        clip: Option<Rect2D>,
    ) -> bool {
        if !color.a.is_finite() || color.a <= 0.0 {
            return false;
        }
        let _ = self.glyph(glyph_id);
        let glyph = &self.glyphs[&glyph_id];
        if glyph.is_empty() {
            return false;
        }

        let target_w = target.width() as i32;
        let target_h = target.height() as i32;
        let left = (pen_x + glyph.offset_x).round() as i32;
        let top = (baseline + glyph.offset_y).round() as i32;
        let mut clip_x0 = 0_i32;
        let mut clip_y0 = 0_i32;
        let mut clip_x1 = target_w;
        let mut clip_y1 = target_h;
        if let Some(rect) = clip {
            clip_x0 = clip_x0.max(rect.x.ceil() as i32);
            clip_y0 = clip_y0.max(rect.y.ceil() as i32);
            clip_x1 = clip_x1.min((rect.x + rect.width).floor() as i32);
            clip_y1 = clip_y1.min((rect.y + rect.height).floor() as i32);
        }
        if clip_x0 >= clip_x1 || clip_y0 >= clip_y1 {
            return false;
        }

        let data = target.data_mut();
        let row_stride = target_w as usize * 4;
        let mut any = false;
        for gy in 0..glyph.height as i32 {
            let py = top + gy;
            if py < clip_y0 || py >= clip_y1 {
                continue;
            }
            let source_row = (gy * glyph.width as i32) as usize;
            let destination_row = (py as usize) * row_stride;
            for gx in 0..glyph.width as i32 {
                let px = left + gx;
                if px < clip_x0 || px >= clip_x1 {
                    continue;
                }
                let coverage = glyph.coverage[source_row + gx as usize];
                if coverage <= 0.0 {
                    continue;
                }
                let source_alpha = (coverage * color.a).clamp(0.0, 1.0);
                let keep = 1.0 - source_alpha;
                let index = destination_row + (px as usize) * 4;
                data[index] = color.r * source_alpha + data[index] * keep;
                data[index + 1] = color.g * source_alpha + data[index + 1] * keep;
                data[index + 2] = color.b * source_alpha + data[index + 2] * keep;
                data[index + 3] = 1.0;
                any = true;
            }
        }
        any
    }

    /// 把 `geom23_text` 排好的一行（[`Line`] 的各 run / 字形）按基线混到 `target`：
    /// 行原点 `(origin_x, baseline)` 加上每个 run / 字形的偏移与推进量，逐字转调 [`draw_glyph`](Self::draw_glyph)。
    ///
    /// 一行内 `run.origin` / 字形 `offset` 与 `advance` 全在此处统一累加，调用方（UI 表面、性能面板等）
    /// 不再各自复制「行 → run → 字形」循环；返回该行是否至少写入了一个像素。
    pub fn draw_line(
        &mut self,
        target: &mut ImageBuffer,
        line: &Line,
        origin_x: f64,
        baseline: f64,
        color: Color4,
        clip: Option<Rect2D>,
    ) -> bool {
        self.draw_line_impl(target, line, origin_x, baseline, color, clip, false)
    }

    /// 同 [`GlyphAtlas::draw_line`]，但目标画布的 alpha 已为 1（面板 / UI 不透明底色）。
    pub fn draw_line_opaque(
        &mut self,
        target: &mut ImageBuffer,
        line: &Line,
        origin_x: f64,
        baseline: f64,
        color: Color4,
        clip: Option<Rect2D>,
    ) -> bool {
        self.draw_line_impl(target, line, origin_x, baseline, color, clip, true)
    }

    fn draw_line_impl(
        &mut self,
        target: &mut ImageBuffer,
        line: &Line,
        origin_x: f64,
        baseline: f64,
        color: Color4,
        clip: Option<Rect2D>,
        opaque: bool,
    ) -> bool {
        let mut any = false;
        for placed in &line.runs {
            let mut pen_x = origin_x + placed.origin[0];
            let baseline_y = baseline + placed.origin[1];
            for glyph in &placed.run.glyphs {
                let glyph_x = (pen_x + glyph.offset[0]) as f32;
                let glyph_y = (baseline_y + glyph.offset[1]) as f32;
                any |= if opaque {
                    self.draw_glyph_opaque(target, glyph.glyph_id, glyph_x, glyph_y, color, clip)
                } else {
                    self.draw_glyph(target, glyph.glyph_id, glyph_x, glyph_y, color, clip)
                };
                pen_x += glyph.advance[0];
            }
        }
        any
    }

    /// 现建一个字的覆盖率位图。空白字 / 缺字 / 轮廓失败都给空位图（推进量照字体表，不编造字形）。
    fn build_glyph(&self, glyph_id: u32) -> GlyphBitmap {
        let advance = self.font.advance(glyph_id, self.size) as f32;
        let empty = GlyphBitmap {
            advance,
            width: 0,
            height: 0,
            offset_x: 0.0,
            offset_y: 0.0,
            coverage: Vec::new(),
        };
        if advance <= 0.0 {
            return empty;
        }
        let Ok(contours) = glyph_outline(&self.font, glyph_id, self.size, 0.0) else {
            return empty;
        };
        // 一个字形所有轮廓合成一条路径：NonZero 绕数直接出洞（口 / 目 / o 的洞）。
        let mut segments = Vec::new();
        for contour in contours {
            segments.extend(contour.segments);
        }
        if segments.is_empty() {
            return empty;
        }
        let path = PathDesc {
            segments,
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        };
        let width = (advance.ceil() as u32).max(1) + 2 * GLYPH_PAD;
        let height = self.ascent_px as u32 + self.descent_px as u32 + 1;
        let styled = [StyledPath::new(
            path,
            Color4 {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        )];
        let transform = translation(f64::from(GLYPH_PAD), f64::from(self.ascent_px));
        let Ok(buffer) = rasterize_paths(
            &styled,
            Extent2D { width, height },
            &transform,
            self.samples,
        ) else {
            return empty;
        };
        let coverage: Vec<f32> = buffer.data().chunks_exact(4).map(|px| px[3]).collect();
        GlyphBitmap {
            advance,
            width,
            height,
            offset_x: -(GLYPH_PAD as f32),
            offset_y: -self.ascent_px,
            coverage,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_text::tests_support::tiny_font;

    /// 黑底不透明目标缓冲（4 通道 RGBA 线性）。
    fn black_target(width: u32, height: u32) -> ImageBuffer {
        crate::composite::blank(
            Extent2D { width, height },
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        )
    }

    #[test]
    fn glyph_bitmap_covers_square_and_stays_empty_for_blank_glyph() {
        let mut atlas = GlyphAtlas::new(tiny_font(), 10.0, 4);
        assert!(atlas.ascent_px() > 0.0, "ascent 向上取整至少 1 像素");
        assert!(atlas.descent_px() >= 0.0);
        // 夹具字形 0 是空字形，字形 1 是 (0,0)-(100,100) 的正方形（unitsPerEm = 100）。
        let empty = atlas.glyph(0);
        assert!(empty.is_empty(), "空字形不出覆盖率");
        let square = atlas.glyph(1);
        assert!(!square.is_empty());
        assert!(square.coverage.iter().any(|c| *c > 0.9), "实心字形应有满覆盖像素");
    }

    #[test]
    fn draw_glyph_blends_inside_clip_and_ignores_outside() {
        let mut atlas = GlyphAtlas::new(tiny_font(), 10.0, 4);
        let mut target = black_target(32, 32);
        let white = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        // 笔位 (4, 12)、基线 12：正方形占 x ∈ [4, 14)、y ∈ [2, 12)。
        let drawn = atlas.draw_glyph(&mut target, 1, 4.0, 12.0, white, None);
        assert!(drawn, "应写入像素");
        let inside = target.pixel(8, 6).expect("像素").to_vec();
        assert!((inside[0] - 1.0).abs() < 1e-6, "字形内应为白：{inside:?}");
        assert_eq!(target.pixel(20, 20).expect("像素")[0], 0.0, "字形外不动");

        // 裁剪区只留左上 5×5：字形落在 [4,14)×[2,12) 的部分里只有 x<5 能写。
        let mut clipped = black_target(32, 32);
        let clip = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 5.0,
            height: 32.0,
        };
        let drawn = atlas.draw_glyph(&mut clipped, 1, 4.0, 12.0, white, Some(clip));
        assert!(drawn);
        assert!(clipped.pixel(4, 6).expect("像素")[0] > 0.5, "裁剪区内应画");
        assert_eq!(clipped.pixel(8, 6).expect("像素")[0], 0.0, "裁剪区外不画");
    }

    #[test]
    fn empty_glyph_or_zero_alpha_draws_nothing() {
        let mut atlas = GlyphAtlas::new(tiny_font(), 10.0, 4);
        let mut target = black_target(16, 16);
        let white = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        assert!(!atlas.draw_glyph(&mut target, 0, 4.0, 12.0, white, None));
        let transparent = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.0,
        };
        assert!(!atlas.draw_glyph(&mut target, 1, 4.0, 12.0, transparent, None));
    }
}