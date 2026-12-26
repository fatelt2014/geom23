// 代码风格鸿蒙化
// USD 未涉及：性能面板只往最终帧缓冲上落字与底板，不碰 USD 场景。
//! 性能面板落笔（CPU 像素层）：把行清单画成左上角一块圆角暗色板子（Ant Design 暗黑默认样式）。
//!
//! 迁自 V2 `02_engine/perf/common/src/{ui/style.rs, ui/layout.rs}`——**只留样式数值与版面常量**，
//! 通用能力一律走 SDK（本文件不再自写折行 / 字形轮廓 / 覆盖率位图 / 混色 / 圆角抗锯齿）：
//! - **样式**：距视口左上 [`PANEL_MARGIN`] pt、宽 [`PANEL_WIDTH`] pt、字 [`ROW_FONT`] pt、
//!   行距 [`ROW_GAP`] pt（行高 [`ROW_HEIGHT`] pt）；底 `#141414` 92%、边 `#424242` 1 px、圆角 8；
//!   文字档位：正文白 70%、提示白 40%；
//! - **行排版与滚动**：固定标签、冒号和动态值分别缓存排版；只有标签与值确实折行时才回退整行排版。
//!   行盒高统一为 [`ROW_HEIGHT`] pt，按滚动偏移和裁剪区域绘制可见行；
//! - **字形与落像素**：`geom23_scene2d::glyph::GlyphAtlas`（字形轮廓合并 NonZero → 覆盖率位图 + 缓存，
//!   不透明目标走逐像素快速混合）；
//! - **底板**：物理尺寸变化时按圆角矩形栅格化并预乘缓存，`geom23_geom2d::basic::rect_path` 建路径，
//!   `geom23_scene2d::paint::fill_path` 抗锯齿填充；
//! - **字体查找与读盘**：`geom23_platform::fonts::{font_candidates, read_font_bytes}`（环境变量
//!   `GEOM23_PANEL_FONT` 覆盖优先，其次系统字体目录候选；解析归 `geom23_text::fontdata::FontData`）。
//!
//! 版面（距左/上各 2 pt、宽 350 pt）是 V2 源码里调过的最终值（V2 `ui/style.rs` 常量即 2 / 350）。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use geom23_contracts::base::{Color4, Extent2D, Rect2D};
use geom23_contracts::font::FaceId;
use geom23_geom2d::basic;
use geom23_image::buffer::{copy_region, ImageBuffer};
use geom23_image::premultiply::premultiply;
use geom23_platform::fonts::{bundled_ui_font_bytes, font_candidates, read_font_bytes};
use geom23_scene2d::glyph::GlyphAtlas;
use geom23_scene2d::paint::fill_path;
use geom23_text::face::FontFaceRef;
use geom23_text::fontdata::FontData;
use geom23_text::layout;
use geom23_text::line::Layout;
use geom23_text::shaping::FontShaper;
use geom23_text::style::{CharStyle, LineHeight, ParagraphStyle};
use geom23_ui::antd::{AntColor, DARK};

use crate::error::StudioError;
use crate::perf::rows::{Row, Tone};
use crate::perf::{Recorder, PANEL_MARGIN, PANEL_WIDTH, ROW_FONT};
use crate::style::Rgba;

/// 面板圆角（pt）：Ant Design `borderRadiusLG` = 8。
pub const BOARD_RADIUS: f32 = 8.0;
/// 面板边框线宽（pt）。
pub const BOARD_BORDER: f32 = 1.0;
/// 板内左右留白（pt）。
pub const BOARD_PADDING_X: f32 = 12.0;
/// 板内上下留白（pt）。
pub const BOARD_PADDING_Y: f32 = 8.0;
/// 一行文本的视觉行盒高（pt）：V2 从 32 收到 24 的那一档。
pub const ROW_HEIGHT: f32 = 24.0;
/// 行内基线位置（pt，从行盒顶算）：12 pt 字在 24 pt 行盒里视觉居中。
pub const ROW_BASELINE: f32 = 17.0;
/// 一次滚轮（一格）滚几行。
pub const SCROLL_LINES_PER_NOTCH: f32 = 3.0;
/// 面板字形 / 底板抗锯齿采样档位统一见 `renderer::antialias`（`03_3d/01_renderer/02_antialias.rs`）。
/// 面板字体的环境变量名（换字用，见 `geom23_platform::fonts::font_candidates`）。
const PANEL_FONT_ENV: &str = "GEOM23_PANEL_FONT";

/// 面板上一块轴对齐矩形（逻辑像素）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelRect {
    /// 左上角 x。
    pub x: f32,
    /// 左上角 y。
    pub y: f32,
    /// 宽。
    pub width: f32,
    /// 高。
    pub height: f32,
}

impl PanelRect {
    /// 点 `(x, y)` 是否落在矩形内（左闭右开）。
    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// Ant Design token（sRGB）→ 线性非预乘 `Rgba`，按面板需要覆盖不透明度（转线性走 SDK `to_color4`）。
fn antd_rgba(color: AntColor, alpha: f32) -> Rgba {
    let linear = color.to_color4();
    Rgba::new(linear.r, linear.g, linear.b, alpha)
}

/// 板底色：Ant Design 暗黑 `colorBgContainer` `#141414`，92% 不透明（盖住底下画格又不全遮死）。
fn board_bg() -> Rgba {
    antd_rgba(DARK.color_bg_container, 0.92)
}

/// 边框色：Ant Design 暗黑 `colorBorder` `#424242`。
fn board_border() -> Rgba {
    antd_rgba(DARK.color_border, 1.0)
}

/// 文字档位 → 颜色（V2 `hud::Tone` 同口径：正文档白 70%，提示档白 40%）。
fn tone_color(tone: Tone) -> Rgba {
    match tone {
        Tone::Weak => Rgba::new(1.0, 1.0, 1.0, 0.40),
        Tone::Strong => Rgba::new(1.0, 1.0, 1.0, 0.70),
    }
}

/// `Rgba` → 契约 `Color4`（SDK 光栅 / 混色口径）。
fn color4(color: Rgba) -> Color4 {
    Color4 {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

/// `geom23_ui` 面板的文本度量适配：`NodeMeasurer` 只认契约 `TextMeasure`，
/// 断行与字形推进仍归 `geom23_text::layout_with`；行盒高统一折成 [`ROW_HEIGHT`]，
/// 使 SDK 量出的每段高 = 折行数 × 24 pt，与面板滚动的行高口径一致。
/// 面板文字排版缓存的键：文本 + 折行宽（bit） + 像素字号（bit）。
type LayoutCache = Mutex<HashMap<(String, u64, u64), Arc<Layout>>>;

/// 取（或首次排版并写入）缓存：同一帧里「量高 / 录制 / 落笔」三次对同一行只排版一次。
fn cached_layout(
    cache: &LayoutCache,
    shaper: &FontShaper,
    text: &str,
    paragraph: &ParagraphStyle,
    size: f64,
) -> Arc<Layout> {
    let max_width = paragraph.max_width.unwrap_or(f64::INFINITY);
    let key = (text.to_owned(), max_width.to_bits(), size.to_bits());
    if let Some(layout) = cache
        .lock()
        .ok()
        .and_then(|guard| guard.get(&key).map(Arc::clone))
    {
        return layout;
    }
    let laid = layout::layout_with(shaper, text, paragraph, &CharStyle::new(size))
        .unwrap_or_else(|_| Layout::from_lines(Vec::new()));
    let laid = Arc::new(laid);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, Arc::clone(&laid));
    }
    laid
}

/// 性能面板的落笔器：整形器 + 字形图集 + 滚动状态 + 上一帧板子位置（命中测试用）。
///
/// 一扇面板一个，由引擎每帧调 [`PanelUi::paint`] 把行清单画到最终帧缓冲上。
pub struct PanelUi {
    /// 原始字体（缩放变化时按新像素字号重建图集）。
    font: FontData,
    /// 逻辑 pt → 物理 px 的像素密度（Windows DPI / 96）。
    scale: f32,
    shaper: FontShaper,
    atlas: GlyphAtlas,
    scroll: f32,
    board: PanelRect,
    content_height: f32,
    painted: bool,
    /// 底板缓存：`(宽, 高, 预乘 RGBA 的 f32 像素)`；板子尺寸不变时不再每帧重跑 4× 超采样圆角填充（原 ~18 ms/帧）。
    board_cache: Option<(u32, u32, Vec<f32>)>,
    /// 面板底板下方原始视口像素缓冲：`(x0, y0, 底图)`；底图与面板矩形同尺寸，跨帧复用一个 SDK 图像缓冲。
    raw_backup: Option<(u32, u32, ImageBuffer)>,
    /// 光追原地脏行增量刷新是否启用；只有该路径会在落笔前更新底图。
    /// 每帧完整换新的 2D 合成路径不需要备份，避免整板拷贝。
    incremental_underlay: bool,
    /// 跨帧文字排版缓存：性能读数里不变的静态行直接复用 Layout，不再每帧重新整形。
    layout_cache: LayoutCache,
    /// W3_TEMP_PROBE：临时帧序号，交付前随探针一起删除。
    probe_frame: u64,
}

impl PanelUi {
    /// 建面板落笔器：按候选路径找一份可解析的字体（TrueType / TTC 合集均可；找不到显式报错，不画无字底板充数）。
    ///
    /// 候选顺序与环境变量 `GEOM23_PANEL_FONT` 的规则归 `geom23_platform::fonts::font_candidates`；
    /// `.ttc` 合集（msyh.ttc / simsun.ttc）由 `geom23_text::fontdata::FontData::parse` 取第 0 个面解析。
    pub fn new() -> Result<Self, StudioError> {
        // V2 同口径：面板文字与 UI 共用随 SDK 内置的 HarmonyOS Sans SC Regular。
        if let Ok(font) = FontData::parse(bundled_ui_font_bytes().to_vec()) {
            return Ok(Self::with_font(font));
        }
        let candidates = font_candidates(Some(PANEL_FONT_ENV));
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
    ///
    /// 整形器与字形图集各持一份字体字节（`FontData` 是 `Arc` 语义的浅拷贝）。
    #[must_use]
    pub fn with_font(font: FontData) -> Self {
        let face = FontFaceRef {
            face: FaceId(0),
            family: String::new(),
        };
        let shaper = FontShaper::new(font.clone(), face);
        let atlas = GlyphAtlas::new(
            font.clone(),
            f64::from(ROW_FONT),
            crate::renderer::antialias::panel_glyph_samples(),
        );
        let mut ui = Self {
            font,
            scale: 1.0,
            shaper,
            atlas,
            scroll: 0.0,
            board: PanelRect::default(),
            content_height: 0.0,
            painted: false,
            board_cache: None,
            raw_backup: None,
            incremental_underlay: false,
            layout_cache: LayoutCache::new(std::collections::HashMap::new()),
            probe_frame: 0,
        };
        ui.warmup();
        ui
    }

    /// 用默认面板行预热整形、字形光栅化、排版与底板缓存。
    ///
    /// 预热发生在引擎启动 / DPI 切换的初始化阶段；即使实际首帧数值变长导致板高变化，
    /// 昂贵的中文字形与固定标签排版也已进入各自缓存。预热失败只意味着首帧走原惰性路径。
    fn warmup(&mut self) {
        let width = (PANEL_WIDTH * self.scale).ceil().max(1.0) as u32;
        let height = (720.0 * self.scale).ceil().max(1.0) as u32;
        let pixel_count = width as usize * height as usize * 4;
        let Ok(mut scratch) =
            ImageBuffer::from_vec(Extent2D { width, height }, 4, vec![0.0_f32; pixel_count])
        else {
            return;
        };
        let rows = Recorder::new().panel_rows();
        self.paint_into(&mut scratch, &rows, true);
    }

    /// 设定逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）。
    ///
    /// 面板仍按 pt 声明版面（宽 350 pt、12 pt 字、24 pt 行高），落笔前统一乘密度换成物理像素：
    /// 底板、边框、圆角、文字与行盒都在物理像素上重新排版与栅格化，再 1:1 上屏，避免逻辑画幅被拉伸发虚。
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
        self.layout_cache.lock().map(|mut guard| guard.clear()).ok();
        self.atlas = GlyphAtlas::new(
            self.font.clone(),
            f64::from(ROW_FONT) * f64::from(scale),
            crate::renderer::antialias::panel_glyph_samples(),
        );
        self.board = PanelRect::default();
        self.content_height = 0.0;
        self.painted = false;
        self.board_cache = None;
        self.raw_backup = None;
        self.incremental_underlay = false;
        self.scroll = 0.0;
        self.warmup();
    }

    /// 当前像素密度（逻辑 pt → 物理 px）。
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// 增量刷新面板下方原始视口像素：只把 `rows`（原始像素行号）里落在面板矩形内的行拷进底图。
    ///
    /// 光追原地写回时画布只更新了这些脏行（其余行还是上一帧面板像素），因此只读这些行即可保持底图最新。
    pub fn update_underlay_rows(&mut self, target: &ImageBuffer, rows: &[std::ops::Range<u32>]) {
        self.incremental_underlay = true;
        let Some((x0, y0, backup)) = self.raw_backup.as_mut() else {
            return;
        };
        let (x0, y0) = (*x0, *y0);
        let w = backup.width();
        let h = backup.height();
        let band_end = y0.saturating_add(h).min(target.height());
        if w == 0 || x0 >= target.width() {
            return;
        }
        for range in rows {
            let start = range.start.max(y0).min(band_end);
            let end = range.end.max(start).min(band_end);
            if end <= start {
                continue;
            }
            let _ = copy_region(target, [x0, start], backup, [0, start - y0], w, end - start);
        }
    }

    /// 把面板底图（原始视口像素）写回画布，抹掉上一帧落笔的面板。
    fn restore_underlay(&self, target: &mut ImageBuffer) {
        let Some((x0, y0, backup)) = self.raw_backup.as_ref() else {
            return;
        };
        let _ = copy_region(
            backup,
            [0, 0],
            target,
            [*x0, *y0],
            backup.width(),
            backup.height(),
        );
    }

    /// 从原始视口画布截取面板矩形底图（换新帧或面板矩形变化时调用，落笔前完成）。
    fn capture_underlay(&mut self, target: &ImageBuffer, x0: u32, y0: u32, w: u32, h: u32) {
        let view_w = target.width();
        let view_h = target.height();
        let copy_w = w.min(view_w.saturating_sub(x0));
        let copy_h = h.min(view_h.saturating_sub(y0));
        if copy_w == 0 || copy_h == 0 {
            self.raw_backup = None;
            return;
        }
        let mut desc = *target.desc();
        desc.size = Extent2D {
            width: copy_w,
            height: copy_h,
        };
        let mut backup = ImageBuffer::new(desc);
        if copy_region(target, [x0, y0], &mut backup, [0, 0], copy_w, copy_h).is_ok() {
            self.raw_backup = Some((x0, y0, backup));
        } else {
            self.raw_backup = None;
        }
    }

    /// 上一帧画出的底板矩形（命中测试 / 验证用）。
    #[must_use]
    pub fn board(&self) -> PanelRect {
        self.board
    }

    /// 当前滚动量（px，从内容顶往下滚了多少）。
    #[must_use]
    pub fn scroll_offset(&self) -> f32 {
        self.scroll
    }

    /// 当前内容总高（px，全部折行之后）。
    #[must_use]
    pub fn content_height(&self) -> f32 {
        self.content_height
    }

    /// 指针 `(x, y)`（逻辑像素）是否落在面板底板上（按上一帧画出的板子位置）。
    #[must_use]
    pub fn hits(&self, x: f32, y: f32) -> bool {
        self.painted && self.board.contains(x * self.scale, y * self.scale)
    }

    /// 滚轮滚面板：`lines` 与契约 `PointerEvent.wheel_delta.y` 同号（正 = 向上滚 = 看更上面）。
    /// 返回面板是否真的滚动了（内容没超过板高时滚不动，调用方据此决定要不要让视口缩放）。
    pub fn scroll_by(&mut self, lines: f32) -> bool {
        if !self.painted || !lines.is_finite() {
            return false;
        }
        let viewport_h = (self.board.height - 2.0 * BOARD_PADDING_Y * self.scale).max(0.0);
        let max_scroll = (self.content_height - viewport_h).max(0.0);
        if max_scroll <= 0.0 {
            return false;
        }
        let before = self.scroll;
        self.scroll = (self.scroll - lines * SCROLL_LINES_PER_NOTCH * ROW_HEIGHT * self.scale)
            .clamp(0.0, max_scroll);
        (self.scroll - before).abs() > f32::EPSILON
    }

    /// 把 `rows` 画到 `target`（最终帧缓冲，线性非预乘 RGBA `f32`，逻辑像素 1:1）。
    ///
    /// 先排版算版面（`geom23_text` 折行）→ 画底板（圆角 + 1 px 边）→ 逐可见行交图集混字形覆盖率。
    /// 每帧全量重画（行内读数每帧都在变）。
    pub fn paint(&mut self, target: &mut ImageBuffer, rows: &[Row]) {
        self.paint_into(target, rows, true);
    }

    /// 同 [`paint`](Self::paint)，但可说明 `target` 当前是不是刚换上的原始视口帧：
    ///
    /// - `raw_fresh = true`：画布是原始视口（新帧 / 首帧）→ 先截取面板矩形底图，再落笔；
    /// - `raw_fresh = false`：画布仍是上一帧落好面板的帧 → 先把底图写回抹掉旧面板，再落笔；
    ///   底图脏行由 [`update_underlay_rows`](Self::update_underlay_rows) 提前增量刷新。
    pub fn paint_into(&mut self, target: &mut ImageBuffer, rows: &[Row], raw_fresh: bool) {
        let view_w = target.width() as f32;
        let view_h = target.height() as f32;
        if view_w <= 0.0 || view_h <= 0.0 {
            return;
        }
        if !raw_fresh {
            self.restore_underlay(target);
        }
        let w3_probe = W3_PANEL_PROBE.get_or_init(|| {
            std::env::var_os("GEOM23_W3_PROBE").is_some_and(|v| !v.is_empty() && v != "0")
        });
        let w3_total = Instant::now();
        let mut w3_layout_ns = 0_u128;
        let mut w3_board_ns = 0_u128;
        let mut w3_capture_ns = 0_u128;
        let mut w3_blit_ns = 0_u128;
        let mut w3_text_ns = 0_u128;
        let mut w3_fallback_rows = 0_usize;
        let mut w3_value_chars = 0_usize;
        self.probe_frame = self.probe_frame.saturating_add(1);
        let scale = self.scale;
        let pad_x = BOARD_PADDING_X * scale;
        let pad_y = BOARD_PADDING_Y * scale;
        let row_height = ROW_HEIGHT * scale;
        let content_width = ((PANEL_WIDTH - 2.0 * BOARD_PADDING_X) * scale).max(0.0);
        let paragraph = ParagraphStyle {
            line_height: LineHeight::Absolute(f64::from(row_height)),
            max_width: Some(f64::from(content_width)),
            ..ParagraphStyle::default()
        };
        let font_size = f64::from(ROW_FONT * scale);

        // 1) 行排版：固定标签与动态读数分开缓存。读数变化只重新整形值段，标签命中 Arc 缓存；
        //    只有标签+值确实折行（罕见的长执行链 / 步骤行）时才回退整行排版。
        struct PreparedRow {
            prefix: Arc<Layout>,
            value: Option<Arc<Layout>>,
            value_x: f32,
            line_count: usize,
        }
        let mut prepared = Vec::with_capacity(rows.len());
        let mut content_height = 0.0_f32;
        for row in rows {
            let w3_row_start = Instant::now();
            let prefix_text = if row.value.is_empty() {
                row.label.clone()
            } else {
                format!("{}：", row.label)
            };
            let prefix = cached_layout(
                &self.layout_cache,
                &self.shaper,
                &prefix_text,
                &paragraph,
                font_size,
            );
            let value = if row.value.is_empty() {
                None
            } else {
                Some(cached_layout(
                    &self.layout_cache,
                    &self.shaper,
                    &row.value,
                    &paragraph,
                    font_size,
                ))
            };

            let prefix_width = prefix.bounds.width as f32;
            let value_width = value
                .as_ref()
                .map(|layout| layout.bounds.width as f32)
                .unwrap_or(0.0);
            let single_line = prefix.lines.len() == 1
                && value
                    .as_ref()
                    .map_or(true, |layout| layout.lines.len() == 1);
            let fits = single_line && prefix_width + value_width <= content_width + 0.5;

            let (prefix, value, value_x, line_count) = if fits {
                let line_count = prefix.lines.len().max(1);
                (prefix, value, prefix_width, line_count)
            } else {
                let full_text = row.text();
                w3_fallback_rows += 1;
                let full = cached_layout(
                    &self.layout_cache,
                    &self.shaper,
                    &full_text,
                    &paragraph,
                    font_size,
                );
                let line_count = full.lines.len().max(1);
                (full, None, 0.0, line_count)
            };

            content_height += line_count as f32 * row_height;
            w3_layout_ns = w3_layout_ns.saturating_add(w3_row_start.elapsed().as_nanos());
            w3_value_chars = w3_value_chars.saturating_add(row.value.chars().count());
            prepared.push(PreparedRow {
                prefix,
                value,
                value_x,
                line_count,
            });
        }
        self.content_height = content_height;

        let max_board_h = (view_h - 2.0 * PANEL_MARGIN * scale).max(0.0);
        let board_h = (2.0 * pad_y + content_height).min(max_board_h);
        let viewport_h = (board_h - 2.0 * pad_y).max(0.0);
        let max_scroll = (content_height - viewport_h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max_scroll);

        let board_x = PANEL_MARGIN * scale;
        let board_y = PANEL_MARGIN * scale;
        let board_w = PANEL_WIDTH * scale;
        let board = PanelRect {
            x: board_x,
            y: board_y,
            width: board_w,
            height: board_h,
        };
        self.board = board;
        self.painted = true;

        // 2) 底板按物理尺寸一次性栅格化；只有板高 / DPI 变化时重建。
        let cache_w = board_w.ceil().max(0.0) as u32;
        let cache_h = board_h.ceil().max(0.0) as u32;
        let cache_miss = self
            .board_cache
            .as_ref()
            .map_or(true, |(w, h, _)| *w != cache_w || *h != cache_h);
        let w3_board_start = Instant::now();
        if cache_miss && cache_w > 0 && cache_h > 0 {
            if let Some(pixels) = render_panel_board_cache(cache_w, cache_h, scale) {
                self.board_cache = Some((cache_w, cache_h, pixels));
            }
        }
        w3_board_ns += w3_board_start.elapsed().as_nanos();

        let x0 = board_x.floor().max(0.0) as u32;
        let y0 = board_y.floor().max(0.0) as u32;
        let rect = (x0, y0, cache_w, cache_h);
        let raw_stale = self.raw_backup.as_ref().map_or(true, |(bx, by, backup)| {
            (*bx, *by, backup.width(), backup.height()) != rect
        });
        let w3_capture_start = Instant::now();
        if raw_fresh {
            if self.incremental_underlay {
                self.capture_underlay(target, x0, y0, cache_w, cache_h);
            } else {
                // 完整新帧本身就是面板底图；只有增量脏行路径才需要跨帧备份。
                self.raw_backup = None;
            }
        } else if raw_stale {
            self.capture_underlay(target, x0, y0, cache_w, cache_h);
        }
        w3_capture_ns += w3_capture_start.elapsed().as_nanos();
        let w3_blit_start = Instant::now();
        if let Some((w, h, cache)) = self.board_cache.as_ref() {
            blend_panel_board(target, x0, y0, *w, *h, cache);
        }
        w3_blit_ns += w3_blit_start.elapsed().as_nanos();

        // 3) 只画滚动视口内的行；标签与动态值均使用缓存排版，字形走不透明目标快速混合。
        let w3_text_start = Instant::now();
        if viewport_h <= 0.0 {
            if *w3_probe {
                eprintln!(
                    "W3_PANEL_PROBE frame={} rows={} visible=0 fallback={} value_chars={} layout={:.3}ms board={:.3}ms capture={:.3}ms blit={:.3}ms text={:.3}ms total={:.3}ms",
                    self.probe_frame,
                    rows.len(),
                    w3_fallback_rows,
                    w3_value_chars,
                    w3_layout_ns as f64 / 1e6,
                    w3_board_ns as f64 / 1e6,
                    w3_capture_ns as f64 / 1e6,
                    w3_blit_ns as f64 / 1e6,
                    0.0,
                    w3_total.elapsed().as_secs_f64() * 1e3,
                );
            }
            return;
        }
        let clip = Rect2D {
            x: f64::from(board_x + pad_x),
            y: f64::from(board_y + pad_y),
            width: f64::from(content_width),
            height: f64::from(viewport_h),
        };
        let content_top = board_y + pad_y - self.scroll;
        let mut cursor_y = 0.0_f32;
        for (row, prepared_row) in rows.iter().zip(prepared.iter()) {
            let row_top = content_top + cursor_y;
            let row_h = prepared_row.line_count as f32 * row_height;
            cursor_y += row_h;
            if row_top + row_h < clip.y as f32 || row_top > (clip.y + clip.height) as f32 {
                continue;
            }

            let color = color4(tone_color(row.tone));
            for line in &prepared_row.prefix.lines {
                let baseline = row_top + line.top as f32 + ROW_BASELINE * scale;
                let _ = self.atlas.draw_line_opaque(
                    target,
                    line,
                    f64::from(board_x + pad_x),
                    f64::from(baseline),
                    color,
                    Some(clip),
                );
            }
            if let Some(value) = prepared_row.value.as_ref() {
                for line in &value.lines {
                    let baseline = row_top + line.top as f32 + ROW_BASELINE * scale;
                    let _ = self.atlas.draw_line_opaque(
                        target,
                        line,
                        f64::from(board_x + pad_x + prepared_row.value_x),
                        f64::from(baseline),
                        color,
                        Some(clip),
                    );
                }
            }
        }
        w3_text_ns += w3_text_start.elapsed().as_nanos();
        if *w3_probe {
            eprintln!(
                "W3_PANEL_PROBE frame={} rows={} visible_rows={} fallback={} value_chars={} layout={:.3}ms board={:.3}ms capture={:.3}ms blit={:.3}ms text={:.3}ms total={:.3}ms",
                self.probe_frame,
                rows.len(),
                prepared.iter().filter(|r| r.line_count > 0).count(),
                w3_fallback_rows,
                w3_value_chars,
                w3_layout_ns as f64 / 1e6,
                w3_board_ns as f64 / 1e6,
                w3_capture_ns as f64 / 1e6,
                w3_blit_ns as f64 / 1e6,
                w3_text_ns as f64 / 1e6,
                w3_total.elapsed().as_secs_f64() * 1e3,
            );
        }
    }
}
static W3_PANEL_PROBE: OnceLock<bool> = OnceLock::new();
/// 面板底板专用的不透明目标预乘混合：与 `blit_premultiplied_rgba` 同公式，
/// 但去掉逐像素 `alpha <= 0` 分支。底板约 96% 像素的 alpha 相同，分支会阻碍向量化；
/// 全透明角像素的源 RGB 已预乘为 0，乘 `1-alpha` 后结果保持不变。
fn blend_panel_board(
    dst: &mut ImageBuffer,
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    source: &[f32],
) -> bool {
    if dst.channels() != 4 || width == 0 || height == 0 {
        return false;
    }
    let required = width as usize * height as usize * 4;
    if source.len() < required {
        return false;
    }
    let copy_w = width.min(dst.width().saturating_sub(x0)) as usize;
    let copy_h = height.min(dst.height().saturating_sub(y0)) as usize;
    if copy_w == 0 || copy_h == 0 {
        return true;
    }

    let stride = dst.width() as usize * 4;
    let data = dst.data_mut();
    for row in 0..copy_h {
        let target_start = (y0 as usize + row) * stride + x0 as usize * 4;
        let source_start = row * width as usize * 4;
        let target_row = &mut data[target_start..target_start + copy_w * 4];
        let source_row = &source[source_start..source_start + copy_w * 4];
        for (dst_pixel, src_pixel) in target_row
            .chunks_exact_mut(4)
            .zip(source_row.chunks_exact(4))
        {
            let keep = 1.0 - src_pixel[3];
            dst_pixel[0] = src_pixel[0] + dst_pixel[0] * keep;
            dst_pixel[1] = src_pixel[1] + dst_pixel[1] * keep;
            dst_pixel[2] = src_pixel[2] + dst_pixel[2] * keep;
        }
    }
    true
}

/// 把面板底板按物理像素栅格化成预乘 RGBA：先画 1 px 边框，再画 92% 不透明内底。
fn render_panel_board_cache(width: u32, height: u32, scale: f32) -> Option<Vec<f32>> {
    let pixel_count = width as usize * height as usize * 4;
    let mut cache =
        ImageBuffer::from_vec(Extent2D { width, height }, 4, vec![0.0_f32; pixel_count]).ok()?;
    let border_width = f64::from(BOARD_BORDER * scale);
    let radius = f64::from(BOARD_RADIUS * scale);
    let outer = Rect2D {
        x: 0.0,
        y: 0.0,
        width: f64::from(width),
        height: f64::from(height),
    };
    fill_board_rect(&mut cache, outer, radius, color4(board_border()));

    let inner = Rect2D {
        x: border_width,
        y: border_width,
        width: (f64::from(width) - 2.0 * border_width).max(0.0),
        height: (f64::from(height) - 2.0 * border_width).max(0.0),
    };
    if inner.width > 0.0 && inner.height > 0.0 {
        fill_board_rect(
            &mut cache,
            inner,
            (radius - border_width).max(0.0),
            color4(board_bg()),
        );
    }
    premultiply(&mut cache).ok()?;
    Some(cache.data().to_vec())
}
/// 填一块圆角矩形：`geom23_geom2d::basic::rect_path` 建路径 → `geom23_scene2d::paint::fill_path` 抗锯齿落笔。
fn fill_board_rect(target: &mut ImageBuffer, rect: Rect2D, radius: f64, fill: Color4) {
    let Ok(path) = basic::rect_path(rect, radius) else {
        return;
    };
    let Ok(mut descs) = path.to_descs(None) else {
        return;
    };
    if descs.len() != 1 {
        return;
    }
    let _ = fill_path(
        target,
        &descs.remove(0),
        fill,
        crate::renderer::antialias::panel_board_samples(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_text::tests_support::tiny_font;

    /// 黑底全不透明的目标帧缓冲。
    fn black_target(width: u32, height: u32) -> ImageBuffer {
        geom23_scene2d::composite::blank(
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
    fn paint_draws_board_and_text_inside_the_panel_only() {
        // 测试夹具字体（`tiny_font`）只有 'A' 一个真字形（12 pt 下是一个方块）。
        let mut ui = PanelUi::with_font(tiny_font());
        let rows = vec![Row::label("AAAAAA"), Row::label("AA").value("AA")];
        let mut target = black_target(640, 360);
        ui.paint(&mut target, &rows);

        // 板子：左上 (2,2) 宽 350；内容矮 → 板高 = 2 行 × 24 + 上下留白 16 = 64。
        let board = ui.board();
        assert!((board.x - PANEL_MARGIN).abs() < 1e-6);
        assert!((board.width - PANEL_WIDTH).abs() < 1e-6);
        assert!((board.height - (2.0 * ROW_HEIGHT + 2.0 * BOARD_PADDING_Y)).abs() < 1e-6);
        assert!(ui.hits(10.0, 10.0), "板内命中");
        assert!(!ui.hits(400.0, 10.0), "板右在外");
        assert!(!ui.hits(10.0, 200.0), "板下在外");

        // 板内像素被抬亮（底 92% 的 #141414 ≈ 0.011 线性），板外仍是纯黑。
        // 取右半边空白处（文字从左边 14 px 起排，'A' 方块只占前几十像素）。
        let inside = target.pixel(320, 30).expect("板内像素").to_vec();
        assert!(
            inside[0] > 0.005 && inside[0] < 0.05,
            "板内空白处应是暗底（不是文字亮白也不是纯黑）：{inside:?}"
        );
        let outside = target.pixel(500, 200).expect("板外像素").to_vec();
        assert_eq!(outside, vec![0.0, 0.0, 0.0, 1.0], "板外不应被动");
        // 边框像素比底色亮（#424242 线性 ≈ 0.055）。
        let border = target.pixel(2, 30).expect("左边框像素").to_vec();
        assert!(
            border[0] > inside[0],
            "边框应亮于底色：{border:?} vs {inside:?}"
        );
        // 文字：板内出现亮白像素（≥ 0.5）。
        let brightest = target
            .data()
            .chunks_exact(4)
            .map(|p| p[0])
            .fold(0.0_f32, f32::max);
        assert!(brightest > 0.5, "行文字应画出亮像素：{brightest}");
    }

    #[test]
    fn long_rows_wrap_and_overflow_scrolls() {
        let mut ui = PanelUi::with_font(tiny_font());
        // 40 行短文字 + 1 行超宽（120 个 'A'，远超内容宽 326 px → 折成多行）。
        let mut rows: Vec<Row> = (0..40).map(|_| Row::label("AAAA").value("AA")).collect();
        rows.push(Row::label("A".repeat(120)));
        let mut target = black_target(640, 360);
        ui.paint(&mut target, &rows);

        let board = ui.board();
        assert!(
            (board.height - (360.0 - 2.0 * PANEL_MARGIN)).abs() < 1e-6,
            "行多时板顶到底：{}",
            board.height
        );
        let lines = (ui.content_height() / ROW_HEIGHT).round() as usize;
        assert!(
            lines > 41,
            "超宽行要折行：显示行数 {lines}（41 行原行 + 至少 1 行折出来的续行）"
        );
        assert!(
            ui.content_height() > board.height,
            "内容高于板高才滚得动：内容 {} 板 {}",
            ui.content_height(),
            board.height
        );
        assert_eq!(ui.scroll_offset(), 0.0);
        assert!(ui.scroll_by(-1.0), "向下滚一格应动");
        assert!(ui.scroll_offset() > 0.0);
        assert!(ui.scroll_by(-1000.0), "滚到底应动");
        let viewport_h = board.height - 2.0 * BOARD_PADDING_Y;
        assert!(
            (ui.scroll_offset() - (ui.content_height() - viewport_h)).abs() < 1e-3,
            "滚到底 = 内容高 − 内容区高：{} vs {}",
            ui.scroll_offset(),
            ui.content_height() - viewport_h
        );
        assert!(!ui.scroll_by(-1.0), "到底后再往下滚不动");
        assert!(ui.scroll_by(1000.0), "滚回顶应动");
        assert_eq!(ui.scroll_offset(), 0.0);
        assert!(!ui.scroll_by(1.0), "到顶后再往上滚不动");
    }

    #[test]
    fn short_content_does_not_scroll_and_wheel_falls_through() {
        let mut ui = PanelUi::with_font(tiny_font());
        let mut target = black_target(640, 360);
        ui.paint(&mut target, &[Row::label("A")]);
        assert!(!ui.scroll_by(-1.0), "内容没超高就不该吃滚轮");
    }

    #[test]
    fn dpi_scale_extents_panel_and_keeps_hit_test_in_logical_pt() {
        let mut ui = PanelUi::with_font(tiny_font());
        ui.set_scale(1.5);
        let rows = vec![Row::label("AAAAAA"), Row::label("AA").value("AA")];
        let mut target = black_target(960, 540);
        ui.paint(&mut target, &rows);
        let board = ui.board();
        // 350 pt × 1.5 = 525 px，左边距 2 pt × 1.5 = 3 px。
        assert!((board.x - PANEL_MARGIN * 1.5).abs() < 1e-4, "x={}", board.x);
        assert!(
            (board.width - PANEL_WIDTH * 1.5).abs() < 1e-4,
            "w={}",
            board.width
        );
        assert!(
            (board.height - (2.0 * ROW_HEIGHT + 2.0 * BOARD_PADDING_Y) * 1.5).abs() < 1e-4,
            "h={}",
            board.height
        );
        assert!(ui.hits(10.0, 10.0), "逻辑 pt 命中");
        assert!(!ui.hits(360.0, 10.0), "逻辑 360 pt 超出 350 pt 板宽");
        assert!(!ui.hits(10.0, 80.0), "逻辑 80 pt 超出 64 pt 板高");
    }

    #[test]
    fn system_font_draws_chinese_glyphs_when_available() {
        // 本机有可解析的 TrueType 中文字体时：含汉字的行应画出亮像素；没有字体则跳过（`new()` 显式报错）。
        let Ok(mut ui) = PanelUi::new() else {
            return;
        };
        let mut target = black_target(640, 360);
        ui.paint(
            &mut target,
            &[
                Row::label("性能参数"),
                Row::label("帧率：60.0 FPS ｜ 00 / 00"),
            ],
        );
        assert!(ui.content_height() >= ROW_HEIGHT, "两行文字应排出至少一行");
        let brightest = target
            .data()
            .chunks_exact(4)
            .map(|p| p[0])
            .fold(0.0_f32, f32::max);
        // 字形按显示参考空间（sRGB）混覆盖率：这里按显示亮度判断，别把线性值当 sRGB。
        let shown = geom23_image::transfer::linear_to_srgb(brightest);
        assert!(
            shown > 0.5,
            "中文行文字应画出亮像素：线性 {brightest} / 显示 {shown}"
        );
    }
}
