// 代码风格鸿蒙化
// USD 未涉及：界面排版与落笔只写二维像素缓冲，不碰 USD 场景。
//! 是什么：声明树（[`super::decl::Tree`]）→ 版面（[`UiSurface::layout`]）→ 像素（[`UiSurface::paint`]）
//! 加命中测试（点击 / 悬停 / 滚轮），迁自 V2 `geom23-ui-sdk` 的布局 / 样式 / 原光栅后端，落笔全部走 V3 SDK：
//! 圆角矩形用 `geom23_geom2d::basic::rect_path` + `geom23_scene2d::paint::fill_path`，
//! 折行排版用 `geom23_text::layout::layout_with`，字形用 `geom23_scene2d::glyph::GlyphAtlas`，
//! 视口槽位按矩形把下游画面（3D / 2D 视口）贴进来。
//!
//! 参数和返回：`UiSurface::new(theme)` 建面；每帧 `build(|| …) → layout() → paint(frame, images)`；
//! 输入 `click / hover / wheel` 改案例状态并返回是否可能有变化。
//! 边界：不持案例业务状态（状态由 `S` 传入回调）；不认识窗口 / 渲染器（展示层在 `01_common/05_showcase.rs`）。

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Instant;

use geom23_contracts::base::{Extent2D, Rect2D};
use geom23_contracts::font::FaceId;
use geom23_geom2d::basic;
use geom23_image::blend::{fill_rect_opaque_integer, fill_rect_px};
use geom23_image::buffer::ImageBuffer;
use geom23_platform::fonts::{bundled_ui_font_bytes, font_candidates, read_font_bytes};
use geom23_scene2d::glyph::GlyphAtlas;
use geom23_scene2d::paint::fill_path;
use geom23_text::face::FontFaceRef;
use geom23_text::fontdata::FontData;
use geom23_text::layout;
use geom23_text::line::Layout;
use geom23_text::shaping::FontShaper;
use geom23_text::style::{CharStyle, LineHeight, ParagraphStyle};

use super::antd::{
    background_layout, border, border_secondary, brand, font_primary, font_secondary,
    font_tertiary, tree_active_bg, tree_bg, tree_chevron, AntColor, ThemeColorMode,
    BUTTON_PADDING_INLINE, CONTROL_HEIGHT, FONT_SIZE_SM, LINE_WIDTH, MENU_GROUP_HEIGHT,
    MENU_ITEM_HEIGHT, RADIUS, RADIUS_SM, TABS_GUTTER, TABS_HEIGHT, TABS_INK_BAR,
};
use super::catalog::TreeItem;
use super::decl::{self, Node, NodeKind, TextAlign, Tree, ViewportConfig, ViewportPlacement};
use crate::error::StudioError;

const FONT_ENV: &str = "GEOM23_UI_FONT";
// 字形 / 矢量图形抗锯齿采样档位统一见 `renderer::antialias`（`03_3d/01_renderer/02_antialias.rs`）。
const CODE_FONT_SIZE: f32 = FONT_SIZE_SM;
const CODE_PADDING: f32 = 8.0;
const TEXT_LINE_GAP: f32 = 8.0;

// 本帧落笔的 DPI 渲染变换（逻辑 pt → 物理 px）。
//
// 版面仍按 pt 排（声明、命中、滚动全是逻辑坐标），只在像素落笔时统一乘这个密度：
// 所有矩形 / 圆角 / 边框 / 字形 / 视口贴图都在物理像素上重新栅格化，再由宿主 1:1 上屏。
// 等价于 V2 `native_host::scaleDisplay` 把整张逻辑绘制列表按 DPI 放大成物理画面的口径。
thread_local! {
    static RENDER_SCALE: Cell<f32> = const { Cell::new(1.0) };
    static RENDER_ORIGIN: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}
static W3_UI_PROBE: OnceLock<bool> = OnceLock::new();

fn render_scale() -> f32 {
    RENDER_SCALE.with(Cell::get)
}

fn render_origin() -> (f32, f32) {
    RENDER_ORIGIN.with(Cell::get)
}

struct RenderTransformGuard {
    scale: f32,
    origin: (f32, f32),
}

impl RenderTransformGuard {
    fn new(scale: f32, origin: (f32, f32)) -> Self {
        let previous_scale = RENDER_SCALE.with(|cell| cell.replace(scale));
        let previous_origin = RENDER_ORIGIN.with(|cell| cell.replace(origin));
        Self {
            scale: previous_scale,
            origin: previous_origin,
        }
    }
}

impl Drop for RenderTransformGuard {
    fn drop(&mut self) {
        RENDER_SCALE.with(|cell| cell.set(self.scale));
        RENDER_ORIGIN.with(|cell| cell.set(self.origin));
    }
}

/// 轴对齐矩形（逻辑点，左上原点）：实现归 SDK `geom23_ui::geom::Rect`（全仓一份）。
pub use geom23_ui::geom::Rect;

/// 视口槽位：布局阶段记下、展示层据此渲染下游画面（3D / 2D 视口）。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 声明该槽位的节点下标。
    pub node: usize,
    /// 槽位矩形（窗口逻辑点）。
    pub rect: Rect,
    /// 可视裁剪矩形（滚动内容被 Scroll 裁住）。
    pub clip: Rect,
    /// 视口配置（维度 + 摆放）。
    pub config: ViewportConfig,
}

/// 一块视口槽位可用的下游画面。
pub struct ViewportImages<'a> {
    /// 3D 视口画面（场景维度 = Scene3D 的槽位用）。
    pub scene3d: Option<&'a ImageBuffer>,
    /// 2D 视口画面（场景维度 = Scene2D 的槽位用）。
    pub scene2d: Option<&'a ImageBuffer>,
}

/// 一次排版 / 落笔的统计（顶部读数用）。
#[derive(Clone, Copy, Debug, Default)]
pub struct UiMetrics {
    /// 节点总数。
    pub nodes: usize,
    /// 排版耗时（ms）。
    pub layout_ms: f32,
    /// 落笔耗时（ms）。
    pub paint_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    id: usize,
    rect: Rect,
    clip: Rect,
}

/// 单个静态 UI 节点的物理像素补丁。透明区域不写目标，命中后可直接做源压目标混合。
struct NodeCache {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    pixels: Vec<f32>,
    last_used: u64,
}

/// 节点种类中影响像素、但不含交互回调的状态。回调只改变行为，不参与绘制。
fn node_kind_fingerprint(kind: &NodeKind) -> String {
    match kind {
        NodeKind::Root => "root".to_owned(),
        NodeKind::Column => "column".to_owned(),
        NodeKind::Row => "row".to_owned(),
        NodeKind::Scroll => "scroll".to_owned(),
        NodeKind::Text(text) => format!("text:{text}"),
        NodeKind::Button(text) => format!("button:{text}"),
        NodeKind::Code(code) => format!("code:{code}"),
        NodeKind::CopyButton { code, label } => format!("copy:{code}:{label}"),
        NodeKind::Sidebar {
            title,
            tree,
            selected,
            collapsed,
            ..
        } => format!("sidebar:{title}:{selected}:{collapsed:?}:{tree:?}",),
        NodeKind::TabBar { tabs, selected, .. } => {
            format!("tabs:{tabs:?}:{selected}")
        }
        NodeKind::Viewport(config) => format!("viewport:{config:?}"),
    }
}

fn node_cacheable(kind: &NodeKind, style: &super::decl::Style) -> bool {
    match kind {
        // 无底色的稀疏文本直接走字形覆盖率：整行补丁的透明像素扫描/拷贝通常比只画字形更贵。
        // 带底板的标签（Tag 等）仍按整块缓存。
        NodeKind::Text(_) => style.bg.is_some() && style.radius > 0.0,
        NodeKind::Button(_)
        | NodeKind::Code(_)
        | NodeKind::CopyButton { .. }
        | NodeKind::Sidebar { .. }
        | NodeKind::TabBar { .. } => true,
        NodeKind::Viewport(_) => false,
        _ => style.radius > 0.0 && style.bg.is_some(),
    }
}

fn node_cache_key(
    id: usize,
    rect: Rect,
    clip: Rect,
    scale: f32,
    target_width: u32,
    target_height: u32,
    sidebar_scroll: f32,
    hovered: bool,
    theme: ThemeColorMode,
    node: &Node,
) -> String {
    format!(
        "ui-node-v1|{id}|{:?}|{:?}|{}|{target_width}|{target_height}|{}|{hovered}|{theme:?}|{}|{:?}",
        [
            rect.x.to_bits(),
            rect.y.to_bits(),
            rect.w.to_bits(),
            rect.h.to_bits(),
        ],
        [
            clip.x.to_bits(),
            clip.y.to_bits(),
            clip.w.to_bits(),
            clip.h.to_bits(),
        ],
        scale.to_bits(),
        sidebar_scroll.to_bits(),
        node_kind_fingerprint(&node.kind),
        node.style,
    )
}

/// 把缓存节点的非透明像素按非预乘源压目标公式贴回帧缓冲。
fn blit_node_cache(target: &mut ImageBuffer, cache: &NodeCache) {
    let target_width = target.width() as usize;
    let target_height = target.height() as usize;
    let cache_width = cache.width as usize;
    let cache_height = cache.height as usize;
    if cache_width == 0 || cache_height == 0 {
        return;
    }

    let dst_x0 = cache.x.max(0) as usize;
    let dst_y0 = cache.y.max(0) as usize;
    let dst_x1 = (cache.x + cache.width as i32).clamp(0, target_width as i32) as usize;
    let dst_y1 = (cache.y + cache.height as i32).clamp(0, target_height as i32) as usize;
    if dst_x0 >= dst_x1 || dst_y0 >= dst_y1 {
        return;
    }
    let src_x0 = (dst_x0 as i32 - cache.x) as usize;
    let src_y0 = (dst_y0 as i32 - cache.y) as usize;
    let src_y1 = src_y0 + (dst_y1 - dst_y0);

    let data = target.data_mut();
    let copy_width = dst_x1 - dst_x0;
    for local_y in src_y0..src_y1 {
        let dst_y = cache.y as usize + local_y;
        let src_pixel = local_y * cache_width + src_x0;
        let dst_pixel = dst_y * target_width + dst_x0;
        let src_bytes = &cache.pixels[src_pixel * 4..(src_pixel + copy_width) * 4];
        let dst_bytes = &mut data[dst_pixel * 4..(dst_pixel + copy_width) * 4];

        let mut fully_opaque = true;
        for pixel in 0..copy_width {
            if src_bytes[pixel * 4 + 3] < 1.0 {
                fully_opaque = false;
                break;
            }
        }
        if fully_opaque {
            dst_bytes.copy_from_slice(src_bytes);
            continue;
        }

        for pixel in 0..copy_width {
            let index = pixel * 4;
            let source_alpha = src_bytes[index + 3];
            if source_alpha <= 0.0 {
                continue;
            }
            if source_alpha >= 1.0 {
                dst_bytes[index..index + 4].copy_from_slice(&src_bytes[index..index + 4]);
                continue;
            }
            let keep = 1.0 - source_alpha;
            dst_bytes[index] = src_bytes[index] * source_alpha + dst_bytes[index] * keep;
            dst_bytes[index + 1] =
                src_bytes[index + 1] * source_alpha + dst_bytes[index + 1] * keep;
            dst_bytes[index + 2] =
                src_bytes[index + 2] * source_alpha + dst_bytes[index + 2] * keep;
            dst_bytes[index + 3] = source_alpha + dst_bytes[index + 3] * keep;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum HitAction {
    Click(usize),
    SidebarRow { node: usize, label: String },
    SidebarGroup { node: usize, label: String },
    Tab { node: usize, index: usize },
}

#[derive(Clone, Debug)]
struct Hit {
    rect: Rect,
    clip: Rect,
    action: HitAction,
}

#[derive(Clone, Copy, Debug)]
struct ScrollRegion {
    scroll_id: usize,
    rect: Rect,
    content_height: f32,
}

struct LayoutOut {
    laid: Vec<Laid>,
    hits: Vec<Hit>,
    slots: Vec<Slot>,
    scrolls: Vec<ScrollRegion>,
    sidebar_rect: Option<Rect>,
    sidebar_content_h: f32,
    window: Rect,
}

struct FontStore {
    font: FontData,
    faces: HashMap<i32, (FontShaper, GlyphAtlas)>,
    /// 排版缓存：`字号 → 盒宽 → 文本` → 折行结果（同一帧反复量同一段文字不再重复整形）。
    layouts: HashMap<i32, HashMap<u32, HashMap<String, std::rc::Rc<Layout>>>>,
}

impl FontStore {
    fn load() -> Result<Self, StudioError> {
        // V2 同口径：优先用随 SDK 内置的 HarmonyOS Sans SC Regular，避免系统字体笔画偏细。
        if let Ok(font) = FontData::parse(bundled_ui_font_bytes().to_vec()) {
            return Ok(Self {
                font,
                faces: HashMap::new(),
                layouts: HashMap::new(),
            });
        }
        let candidates = font_candidates(Some(FONT_ENV));
        if candidates.is_empty() {
            return Err(StudioError::new(
                "找不到可用字体：请设置环境变量 GEOM23_UI_FONT 指向一份 TrueType（.ttf）",
            ));
        }
        let mut failures = Vec::new();
        for path in &candidates {
            match read_font_bytes(path) {
                Ok(bytes) => match FontData::parse(bytes) {
                    Ok(font) => {
                        return Ok(Self {
                            font,
                            faces: HashMap::new(),
                            layouts: HashMap::new(),
                        })
                    }
                    Err(error) => failures.push(format!("{}（解析失败：{error}）", path.display())),
                },
                Err(error) => failures.push(format!("{}（读取失败：{error}）", path.display())),
            }
        }
        Err(StudioError::new(format!(
            "没有可解析的界面字体：{}",
            failures.join("；")
        )))
    }

    fn face(&mut self, size: f32) -> &mut (FontShaper, GlyphAtlas) {
        let key = (size * 100.0).round() as i32;
        if !self.faces.contains_key(&key) {
            // 字号缓存未命中时才克隆字体数据（`FontData` 含整份字体字节，逐次克隆会拖慢每帧排版）。
            let font = self.font.clone();
            let face = FontFaceRef {
                face: FaceId(0),
                family: String::new(),
            };
            let pair = (
                FontShaper::new(font.clone(), face),
                GlyphAtlas::new(
                    font,
                    f64::from(size),
                    crate::renderer::antialias::ui_glyph_samples(),
                ),
            );
            self.faces.insert(key, pair);
        }
        self.faces.get_mut(&key).expect("刚插入的字号缓存")
    }

    fn layout(
        &mut self,
        text: &str,
        size: f32,
        max_width: f32,
        line_height: f32,
    ) -> std::rc::Rc<Layout> {
        let size_key = (size * 100.0).round() as i32;
        let width_key = (max_width.max(1.0) * 4.0).round().max(4.0) as u32;
        let cached = self
            .layouts
            .get(&size_key)
            .and_then(|widths| widths.get(&width_key))
            .and_then(|texts| texts.get(text));
        if let Some(hit) = cached {
            return std::rc::Rc::clone(hit);
        }
        if self
            .layouts
            .values()
            .flat_map(|widths| widths.values())
            .map(|texts| texts.len())
            .sum::<usize>()
            >= 4096
        {
            self.layouts.clear();
        }
        let paragraph = ParagraphStyle {
            line_height: LineHeight::Absolute(f64::from(line_height)),
            max_width: Some(f64::from(max_width.max(1.0))),
            ..ParagraphStyle::default()
        };
        let style = CharStyle::new(f64::from(size));
        let (shaper, _) = self.face(size);
        let laid = std::rc::Rc::new(
            layout::layout_with(shaper, text, &paragraph, &style)
                .unwrap_or_else(|_| Layout::from_lines(Vec::new())),
        );
        let widths = self.layouts.entry(size_key).or_default();
        let texts = widths.entry(width_key).or_default();
        texts.insert(text.to_owned(), std::rc::Rc::clone(&laid));
        laid
    }

    fn text_height(&mut self, text: &str, size: f32, max_width: f32) -> f32 {
        let line_height = line_height(size);
        let laid = self.layout(text, size, max_width, line_height);
        (laid.lines.len().max(1)) as f32 * line_height
    }

    fn text_width(&mut self, text: &str, size: f32) -> f32 {
        let line_height = line_height(size);
        let laid = self.layout(text, size, 1.0e6, line_height);
        laid.bounds.width as f32
    }

    /// 画一段自动折行文字，返回实际占高；`align` 管每行水平对齐。
    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        target: &mut ImageBuffer,
        text: &str,
        x: f32,
        y: f32,
        width: f32,
        size: f32,
        line_height: f32,
        color: AntColor,
        align: TextAlign,
        clip: Rect,
    ) -> f32 {
        let scale = render_scale();
        let (origin_x, origin_y) = render_origin();
        let laid = self.layout(text, size * scale, width * scale, line_height * scale);
        let fill = color.to_color4();
        let clip_x0 = clip.x * scale - origin_x;
        let clip_y0 = clip.y * scale - origin_y;
        let clip_x1 = (clip.x + clip.w) * scale - origin_x;
        let clip_y1 = (clip.y + clip.h) * scale - origin_y;
        let clip_rect = Rect2D {
            x: f64::from(clip_x0),
            y: f64::from(clip_y0),
            width: f64::from((clip_x1 - clip_x0).max(0.0)),
            height: f64::from((clip_y1 - clip_y0).max(0.0)),
        };
        let (_, atlas) = self.face(size * scale);
        let ascent = atlas.ascent_px();
        let descent = atlas.descent_px();
        let line_height = line_height * scale;
        let baseline_in_line = ((line_height - (ascent + descent)).max(0.0)) * 0.5 + ascent;
        let line_count = laid.lines.len().max(1);
        let x = x * scale - origin_x;
        let y = y * scale - origin_y;
        for (index, line) in laid.lines.iter().enumerate() {
            let top = y + index as f32 * line_height;
            if top + line_height <= clip_y0 || top >= clip_y1 {
                continue;
            }
            let line_x = x + match align {
                TextAlign::Start => 0.0,
                TextAlign::Center => ((width * scale - line.width as f32) * 0.5).max(0.0),
            };
            let baseline = top + baseline_in_line;
            let _ = atlas.draw_line(
                target,
                line,
                f64::from(line_x),
                f64::from(baseline),
                fill,
                Some(clip_rect),
            );
        }
        line_count as f32 * line_height
    }
}

fn line_height(size: f32) -> f32 {
    size + TEXT_LINE_GAP
}

fn to_rect2d(rect: Rect) -> Rect2D {
    Rect2D {
        x: f64::from(rect.x),
        y: f64::from(rect.y),
        width: f64::from(rect.w.max(0.0)),
        height: f64::from(rect.h.max(0.0)),
    }
}

/// 填一块抗锯齿圆角矩形（圆角半径按宽高夹住）。
fn fill_rect(target: &mut ImageBuffer, rect: Rect, radius: f32, color: AntColor) {
    if rect.w <= 0.0 || rect.h <= 0.0 || color.a == 0 {
        return;
    }
    let scale = render_scale();
    let (origin_x, origin_y) = render_origin();
    let rect = Rect::new(
        rect.x * scale - origin_x,
        rect.y * scale - origin_y,
        rect.w * scale,
        rect.h * scale,
    );
    let radius = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    let color4 = color.to_color4();

    // 直角矩形是 UI 背景 / 分割线 / 边框的主要开销：整数不透明边界直接覆盖，
    // 亚像素或半透明边缘走 SDK 已有的解析面积矩形混合，不再为它生成圆角路径。
    if radius == 0.0 {
        if fill_rect_opaque_integer(
            target,
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.x + rect.w),
            f64::from(rect.y + rect.h),
            [color4.r, color4.g, color4.b],
            color4.a,
        ) {
            return;
        }
        fill_rect_px(
            target,
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.x + rect.w),
            f64::from(rect.y + rect.h),
            [color4.r, color4.g, color4.b],
            color4.a,
        );
        return;
    }

    let Ok(path) = basic::rect_path(to_rect2d(rect), f64::from(radius)) else {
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
        color4,
        crate::renderer::antialias::ui_shape_samples(),
    );
}

/// 画一块带 1 pt 描边的圆角矩形（外圈描边色、内缩 1 pt 填底色）。
fn stroke_rect(target: &mut ImageBuffer, rect: Rect, radius: f32, fill: AntColor, line: AntColor) {
    fill_rect(target, rect, radius, line);
    let inset = LINE_WIDTH;
    let inner = Rect::new(
        rect.x + inset,
        rect.y + inset,
        (rect.w - 2.0 * inset).max(0.0),
        (rect.h - 2.0 * inset).max(0.0),
    );
    fill_rect(target, inner, (radius - inset).max(0.0), fill);
}

struct SidebarRow {
    offset_y: f32,
    depth: usize,
    text: String,
    label: &'static str,
    group: bool,
    open: bool,
    selected: bool,
}

fn walk_tree(
    items: &'static [TreeItem],
    depth: usize,
    selected: &str,
    collapsed: &[String],
    out: &mut Vec<SidebarRow>,
) {
    for item in items {
        let offset_y: f32 = out
            .last()
            .map_or(0.0, |row| row.offset_y + MENU_ITEM_HEIGHT);
        if item.children.is_empty() {
            out.push(SidebarRow {
                offset_y,
                depth,
                text: item.text.to_owned(),
                label: item.text,
                group: false,
                open: false,
                selected: item.text == selected,
            });
        } else {
            let open = !collapsed.iter().any(|title| title == item.text);
            let text = if item.count {
                format!("{}（{}）", item.text, item.children.len())
            } else {
                item.text.to_owned()
            };
            out.push(SidebarRow {
                offset_y,
                depth,
                text,
                label: item.text,
                group: true,
                open,
                selected: false,
            });
            if open {
                walk_tree(item.children, depth + 1, selected, collapsed, out);
            }
        }
    }
}

fn sidebar_rows(node: &Node) -> Vec<SidebarRow> {
    let NodeKind::Sidebar {
        tree,
        selected,
        collapsed,
        ..
    } = &node.kind
    else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    walk_tree(tree, 0, selected, collapsed, &mut rows);
    rows
}

fn sidebar_height(node: &Node) -> f32 {
    let rows = sidebar_rows(node);
    match rows.last() {
        Some(last) => MENU_GROUP_HEIGHT + last.offset_y + MENU_ITEM_HEIGHT,
        None => MENU_GROUP_HEIGHT,
    }
}

fn measure(font: &mut FontStore, tree: &Tree, id: usize, avail_w: f32) -> f32 {
    let node = &tree.nodes[id];
    if let Some(height) = node.style.height {
        return height;
    }
    match &node.kind {
        NodeKind::Root | NodeKind::Column => {
            let inner_w = (avail_w - 2.0 * node.style.padding).max(0.0);
            let mut sum = 0.0;
            for (index, child) in node.children.iter().enumerate() {
                if index > 0 {
                    sum += node.style.space;
                }
                sum += measure(font, tree, *child, inner_w);
            }
            sum + 2.0 * node.style.padding
        }
        NodeKind::Row => {
            let inner_w = (avail_w - 2.0 * node.style.padding).max(0.0);
            let mut tallest: f32 = 0.0;
            for child in &node.children {
                let h = measure(font, tree, *child, inner_w);
                tallest = tallest.max(h);
            }
            tallest + 2.0 * node.style.padding
        }
        NodeKind::Scroll => {
            let inner_w = (avail_w - 2.0 * node.style.padding).max(0.0);
            let mut sum = 0.0;
            for (index, child) in node.children.iter().enumerate() {
                if index > 0 {
                    sum += node.style.space;
                }
                sum += measure(font, tree, *child, inner_w);
            }
            sum + 2.0 * node.style.padding
        }
        NodeKind::Text(text) => font.text_height(text, node.style.font_size, avail_w),
        NodeKind::Button(label) => {
            CONTROL_HEIGHT.max(font.text_height(label, node.style.font_size, avail_w))
        }
        NodeKind::Code(code) => {
            font.text_height(
                code,
                CODE_FONT_SIZE,
                (avail_w - 2.0 * CODE_PADDING).max(1.0),
            ) + 2.0 * CODE_PADDING
        }
        NodeKind::CopyButton { label, .. } => {
            CONTROL_HEIGHT.max(font.text_height(label, node.style.font_size, avail_w))
        }
        NodeKind::Sidebar { .. } => sidebar_height(node),
        NodeKind::TabBar { .. } => TABS_HEIGHT,
        NodeKind::Viewport(config) => match config.placement {
            ViewportPlacement::Fixed { height, .. } => height,
            ViewportPlacement::Adaptive => 220.0,
        },
    }
}

fn intrinsic_width(font: &mut FontStore, tree: &Tree, id: usize, avail_w: f32) -> Option<f32> {
    let node = &tree.nodes[id];
    if let Some(width) = node.style.width {
        return Some(width);
    }
    if let Some(percent) = node.style.width_percent {
        return Some(avail_w * percent / 100.0);
    }
    match &node.kind {
        NodeKind::Button(label) | NodeKind::CopyButton { label, .. } => Some(
            (font.text_width(label, node.style.font_size) + 2.0 * BUTTON_PADDING_INLINE)
                .min(avail_w),
        ),
        NodeKind::Text(text) => Some(font.text_width(text, node.style.font_size).min(avail_w)),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn place(
    font: &mut FontStore,
    tree: &Tree,
    id: usize,
    x: f32,
    y: f32,
    avail_w: f32,
    forced_h: Option<f32>,
    clip: Rect,
    scroll_offsets: &HashMap<usize, f32>,
    sidebar_scroll: f32,
    out: &mut LayoutOut,
) {
    let node = &tree.nodes[id];
    let width = if let Some(width) = node.style.width {
        width
    } else if let Some(percent) = node.style.width_percent {
        avail_w * percent / 100.0
    } else {
        avail_w
    };
    let natural = measure(font, tree, id, width);
    let height = node.style.height.or(forced_h).unwrap_or(natural);
    let rect = Rect::new(x, y, width, height);
    out.laid.push(Laid { id, rect, clip });

    if node.on_click.is_some()
        || matches!(node.kind, NodeKind::Button(_) | NodeKind::CopyButton { .. })
    {
        out.hits.push(Hit {
            rect,
            clip,
            action: HitAction::Click(id),
        });
    }
    match &node.kind {
        NodeKind::Root | NodeKind::Column => {
            let padding = node.style.padding;
            let inner_x = x + padding;
            let inner_y = y + padding;
            let inner_w = (width - 2.0 * padding).max(0.0);
            let inner_h = (height - 2.0 * padding).max(0.0);
            let space = node.style.space;
            let mut naturals = Vec::with_capacity(node.children.len());
            let mut grow_sum: f32 = 0.0;
            let mut fixed_sum: f32 = 0.0;
            for (index, child) in node.children.iter().enumerate() {
                if index > 0 {
                    fixed_sum += space;
                }
                let child_h = measure(font, tree, *child, inner_w);
                naturals.push(child_h);
                let grow = tree.nodes[*child].style.flex_grow.max(0.0);
                grow_sum += grow;
                if grow <= 0.0 {
                    fixed_sum += child_h;
                }
            }
            // 吃剩余空间的子项按「父高 - 固定子项 - 间距」等分（可为 0，但不向外溢出）。
            let grow_share = (inner_h - fixed_sum).max(0.0);
            let mut cursor = inner_y;
            for (index, child) in node.children.iter().enumerate() {
                let grow = tree.nodes[*child].style.flex_grow.max(0.0);
                let child_h = if grow > 0.0 && grow_sum > 0.0 {
                    grow_share * grow / grow_sum
                } else {
                    naturals[index]
                };
                let child_w = match intrinsic_width(font, tree, *child, inner_w) {
                    Some(w) if grow <= 0.0 => w,
                    _ => inner_w,
                };
                place(
                    font,
                    tree,
                    *child,
                    inner_x,
                    cursor,
                    child_w,
                    Some(child_h),
                    clip,
                    scroll_offsets,
                    sidebar_scroll,
                    out,
                );
                cursor += child_h + space;
            }
        }
        NodeKind::Row => {
            let padding = node.style.padding;
            let inner_x = x + padding;
            let inner_y = y + padding;
            let inner_w = (width - 2.0 * padding).max(0.0);
            let inner_h = (height - 2.0 * padding).max(0.0);
            let space = node.style.space;
            let count = node.children.len();
            let spacing_total = if count > 1 {
                space * (count as f32 - 1.0)
            } else {
                0.0
            };
            let mut widths = Vec::with_capacity(count);
            let mut fixed_sum = 0.0;
            let mut grow_sum = 0.0;
            for child in &node.children {
                let grow = tree.nodes[*child].style.flex_grow.max(0.0);
                let width_opt = if grow > 0.0 {
                    None
                } else {
                    intrinsic_width(font, tree, *child, inner_w)
                };
                match width_opt {
                    Some(w) => {
                        fixed_sum += w;
                        widths.push(Some(w));
                        grow_sum += grow;
                    }
                    None => {
                        grow_sum += grow;
                        widths.push(None);
                    }
                }
            }
            let remaining = (inner_w - fixed_sum - spacing_total).max(0.0);
            let mut cursor = inner_x;
            for (index, child) in node.children.iter().enumerate() {
                let grow = tree.nodes[*child].style.flex_grow.max(0.0);
                let child_w = match widths[index] {
                    Some(w) => w,
                    None if grow_sum > 0.0 => remaining * grow / grow_sum,
                    None => remaining,
                };
                place(
                    font,
                    tree,
                    *child,
                    cursor,
                    inner_y,
                    child_w,
                    Some(inner_h),
                    clip,
                    scroll_offsets,
                    sidebar_scroll,
                    out,
                );
                cursor += child_w + space;
            }
        }
        NodeKind::Scroll => {
            let padding = node.style.padding;
            let inner_x = x + padding;
            let view_clip = clip.intersect(&rect);
            let inner_w = (width - 2.0 * padding - padding).max(0.0);
            // 滚动内容高度只量子项（不能用 Scroll 自己的显式高度）。
            let mut content_h = 0.0;
            for (index, child) in node.children.iter().enumerate() {
                if index > 0 {
                    content_h += node.style.space;
                }
                content_h += measure(font, tree, *child, inner_w);
            }
            out.scrolls.push(ScrollRegion {
                scroll_id: node.scroll_id,
                rect,
                content_height: content_h,
            });
            let offset = scroll_offsets.get(&node.scroll_id).copied().unwrap_or(0.0);
            let mut cursor = y + padding - offset;
            for child in &node.children {
                let child_h = measure(font, tree, *child, inner_w);
                place(
                    font,
                    tree,
                    *child,
                    inner_x,
                    cursor,
                    inner_w,
                    Some(child_h),
                    view_clip,
                    scroll_offsets,
                    sidebar_scroll,
                    out,
                );
                cursor += child_h + node.style.space;
            }
        }
        NodeKind::Text(_)
        | NodeKind::Button(_)
        | NodeKind::CopyButton { .. }
        | NodeKind::Code(_) => {}
        NodeKind::Sidebar { title, .. } => {
            let rows = sidebar_rows(node);
            let content_h = sidebar_height(node);
            let view_clip = clip.intersect(&rect);
            let row_x = rect.x;
            let row_w = rect.w;
            let _ = title;
            for row in &rows {
                let row_top = rect.y + MENU_GROUP_HEIGHT + row.offset_y - sidebar_scroll;
                let row_rect = Rect::new(row_x, row_top, row_w, MENU_ITEM_HEIGHT);
                if row_top + MENU_ITEM_HEIGHT <= view_clip.y || row_top >= view_clip.y + view_clip.h
                {
                    continue;
                }
                let action = if row.group {
                    HitAction::SidebarGroup {
                        node: id,
                        label: row.label.to_owned(),
                    }
                } else {
                    HitAction::SidebarRow {
                        node: id,
                        label: row.label.to_owned(),
                    }
                };
                out.hits.push(Hit {
                    rect: row_rect,
                    clip: view_clip,
                    action,
                });
            }
            out.sidebar_rect = Some(rect);
            out.sidebar_content_h = content_h;
        }
        NodeKind::TabBar { tabs, .. } => {
            let mut cursor = rect.x;
            for (index, label) in tabs.iter().enumerate() {
                let item_w = font.text_width(label, node.style.font_size) + TABS_GUTTER;
                out.hits.push(Hit {
                    rect: Rect::new(cursor, rect.y, item_w, rect.h),
                    clip,
                    action: HitAction::Tab { node: id, index },
                });
                cursor += item_w;
            }
        }
        NodeKind::Viewport(config) => {
            let (slot_rect, slot_clip) = match config.placement {
                ViewportPlacement::Adaptive => (rect, clip),
                ViewportPlacement::Fixed {
                    x: fx,
                    y: fy,
                    width: fw,
                    height: fh,
                } => (Rect::new(fx, fy, fw, fh), out.window),
            };
            out.slots.push(Slot {
                node: id,
                rect: slot_rect,
                clip: slot_clip,
                config: *config,
            });
        }
    }
}

fn hover_target(hit: &Hit) -> Option<usize> {
    match &hit.action {
        HitAction::Click(node) => Some(*node),
        HitAction::Tab { node, .. } => Some(*node),
        HitAction::SidebarRow { node, .. } | HitAction::SidebarGroup { node, .. } => Some(*node),
    }
}

/// 界面落笔面：持声明树、版面结果、滚动量、字体缓存与主题。
pub struct UiSurface {
    theme: ThemeColorMode,
    font: FontStore,
    tree: Option<Tree>,
    laid: Vec<Laid>,
    hits: Vec<Hit>,
    slots: Vec<Slot>,
    scrolls: Vec<ScrollRegion>,
    scroll_offsets: HashMap<usize, f32>,
    sidebar_rect: Option<Rect>,
    sidebar_content_h: f32,
    sidebar_scroll: f32,
    pointer: Option<(f32, f32)>,
    hover_node: Option<usize>,
    window: Rect,
    /// 逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）。
    scale: f32,
    /// 静态节点物理补丁缓存；几何、文字、主题、悬停或滚动状态变化时自动失效。
    node_caches: HashMap<String, NodeCache>,
    /// 已连续出现过一次的节点键；动态文本首帧只直绘，避免为每帧变化的内容分配补丁。
    cache_seen: HashSet<String>,
    /// 启动预热帧强制建立节点补丁，使首个统计帧直接命中。
    warmup_paint: bool,
    /// 缓存 LRU 时间戳（每帧递增）。
    cache_clock: u64,
    metrics: UiMetrics,
}

impl UiSurface {
    /// 建界面面：加载系统字体（`GEOM23_UI_FONT` 可覆盖）。
    pub fn new(theme: ThemeColorMode) -> Result<Self, StudioError> {
        Ok(Self {
            theme,
            font: FontStore::load()?,
            tree: None,
            laid: Vec::new(),
            hits: Vec::new(),
            slots: Vec::new(),
            scrolls: Vec::new(),
            scroll_offsets: HashMap::new(),
            sidebar_rect: None,
            sidebar_content_h: 0.0,
            sidebar_scroll: 0.0,
            pointer: None,
            hover_node: None,
            window: Rect::default(),
            scale: 1.0,
            node_caches: HashMap::new(),
            cache_seen: HashSet::new(),
            warmup_paint: false,
            cache_clock: 0,
            metrics: UiMetrics::default(),
        })
    }

    /// 设定逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）：版面、命中仍用 pt，落笔按物理像素栅格化。
    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        self.scale = scale;
        self.node_caches.clear();
        self.cache_seen.clear();
    }

    /// 当前主题。
    #[must_use]
    pub fn theme(&self) -> ThemeColorMode {
        self.theme
    }

    /// 切主题。
    pub fn set_theme(&mut self, theme: ThemeColorMode) {
        self.theme = theme;
        self.node_caches.clear();
        self.cache_seen.clear();
    }

    /// 设定本帧窗口逻辑尺寸（pt）。
    pub fn set_window(&mut self, width: f32, height: f32) {
        self.window = Rect::new(0.0, 0.0, width.max(1.0), height.max(1.0));
        self.node_caches.clear();
        self.cache_seen.clear();
    }

    /// 声明一帧界面：执行 `body` 收集整棵树。
    pub fn build(&mut self, body: impl FnOnce()) {
        decl::begin_frame(self.window.w, self.window.h);
        body();
        self.tree = Some(decl::finish_frame());
    }

    /// 排版：算每个节点矩形、命中区、滚动区、视口槽位。
    pub fn layout(&mut self) {
        let started = std::time::Instant::now();
        let Some(tree) = self.tree.as_ref() else {
            return;
        };
        let area = self.window;
        let mut out = LayoutOut {
            laid: Vec::new(),
            hits: Vec::new(),
            slots: Vec::new(),
            scrolls: Vec::new(),
            sidebar_rect: None,
            sidebar_content_h: 0.0,
            window: area,
        };
        place(
            &mut self.font,
            tree,
            0,
            0.0,
            0.0,
            area.w,
            Some(area.h),
            area,
            &self.scroll_offsets,
            self.sidebar_scroll,
            &mut out,
        );
        self.metrics.nodes = tree.len();
        self.laid = out.laid;
        self.hits = out.hits;
        self.slots = out.slots;
        self.scrolls = out.scrolls;
        self.sidebar_rect = out.sidebar_rect;
        self.sidebar_content_h = out.sidebar_content_h;
        self.metrics.layout_ms = started.elapsed().as_secs_f32() * 1000.0;
    }

    /// 当前排版得到的视口槽位。
    #[must_use]
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// 最近一次排版 / 落笔的统计。
    #[must_use]
    pub fn metrics(&self) -> UiMetrics {
        self.metrics
    }

    /// 启动预热帧强制建立节点补丁；预热结束后恢复稳态的“连续两帧才缓存”策略。
    pub(crate) fn set_warmup_paint(&mut self, warmup: bool) {
        self.warmup_paint = warmup;
    }

    /// 把界面画到 `target`（窗口逻辑点 1:1），视口槽位按提供的下游画面贴入。
    pub fn paint(&mut self, target: &mut ImageBuffer, images: ViewportImages<'_>) {
        let started = Instant::now();
        let w3_probe = W3_UI_PROBE.get_or_init(|| {
            std::env::var_os("GEOM23_W3_UI_PROBE").is_some_and(|v| !v.is_empty() && v != "0")
        });
        let mut w3_visited = 0_usize;
        let mut w3_skipped = 0_usize;
        let mut w3_cacheable = 0_usize;
        let mut w3_hits = 0_usize;
        let mut w3_direct = 0_usize;
        let mut w3_patch_builds = 0_usize;
        let mut w3_generic = 0_usize;
        let mut w3_clear_ns = 0_u128;
        let mut w3_key_ns = 0_u128;
        let mut w3_blit_ns = 0_u128;
        let mut w3_paint_ns = 0_u128;
        let mut w3_patch_ns = 0_u128;
        let theme = self.theme;
        let scale = self.scale;
        self.cache_clock = self.cache_clock.saturating_add(1);
        let _guard = RenderTransformGuard::new(scale, (0.0, 0.0));
        let w3_clear_start = Instant::now();
        fill_rect(
            target,
            Rect::new(
                0.0,
                0.0,
                target.width() as f32 / scale,
                target.height() as f32 / scale,
            ),
            0.0,
            background_layout(theme),
        );
        w3_clear_ns = w3_clear_start.elapsed().as_nanos();
        let Some(tree) = self.tree.as_ref() else {
            if *w3_probe {
                eprintln!(
                    "W3_UI_PROBE frame={} visited=0 skipped=0 cacheable=0 hits=0 direct=0 patches=0 generic=0 clear={:.3}ms key=0.000ms blit=0.000ms node_paint=0.000ms total={:.3}ms",
                    self.cache_clock,
                    w3_clear_ns as f64 / 1e6,
                    started.elapsed().as_secs_f64() * 1e3,
                );
            }
            return;
        };
        let hover_rect = self.hover_rect();
        let hovered_node = hover_rect.and(self.hover_node);
        for laid in &self.laid {
            w3_visited += 1;
            let node = tree.node(laid.id);
            let rect = laid.rect;
            let clip = laid.clip.intersect(&self.window);
            if rect.w <= 0.0 || rect.h <= 0.0 || clip.w <= 0.0 || clip.h <= 0.0 {
                w3_skipped += 1;
                continue;
            }
            let hovered = HoverCheck {
                hovered_node,
                hover_rect,
            }
            .is_over(laid.id);
            let cacheable = node_cacheable(&node.kind, &node.style);
            if cacheable {
                w3_cacheable += 1;
                let w3_key_start = Instant::now();
                let key = node_cache_key(
                    laid.id,
                    rect,
                    clip,
                    scale,
                    target.width(),
                    target.height(),
                    self.sidebar_scroll,
                    hovered,
                    theme,
                    node,
                );
                w3_key_ns = w3_key_ns.saturating_add(w3_key_start.elapsed().as_nanos());
                if let Some(cache) = self.node_caches.get_mut(&key) {
                    cache.last_used = self.cache_clock;
                    let w3_blit_start = Instant::now();
                    blit_node_cache(target, cache);
                    w3_blit_ns = w3_blit_ns.saturating_add(w3_blit_start.elapsed().as_nanos());
                    w3_hits += 1;
                    continue;
                }

                // 动态文本（每帧数值/时间变化）第一次出现时直接绘制，避免“渲染补丁 + 整幅拷贝”
                // 的额外成本；连续两帧稳定后才建立补丁。启动预热帧不受此限制。
                if !self.warmup_paint && !self.cache_seen.contains(&key) {
                    let w3_paint_start = Instant::now();
                    paint_node(
                        &mut self.font,
                        tree,
                        node,
                        rect,
                        clip,
                        theme,
                        target,
                        &images,
                        hovered,
                        self.sidebar_scroll,
                    );
                    w3_paint_ns = w3_paint_ns.saturating_add(w3_paint_start.elapsed().as_nanos());
                    w3_direct += 1;
                    self.cache_seen.insert(key);
                    continue;
                }

                let w3_patch_start = Instant::now();
                let visible = rect.intersect(&clip);
                let glyph_pad = 3.0_f32;
                let left = (visible.x * scale).floor() - glyph_pad;
                let top = (visible.y * scale).floor() - glyph_pad;
                let right = ((visible.x + visible.w) * scale).ceil() + glyph_pad;
                let bottom = ((visible.y + visible.h) * scale).ceil() + glyph_pad;
                let x = left as i32;
                let y = top as i32;
                let width = (right - left).max(1.0) as u32;
                let height = (bottom - top).max(1.0) as u32;
                let pixel_count = width as usize * height as usize * 4;
                if let Ok(mut patch) =
                    ImageBuffer::from_vec(Extent2D { width, height }, 4, vec![0.0_f32; pixel_count])
                {
                    let origin_guard = RenderTransformGuard::new(scale, (x as f32, y as f32));
                    let w3_node_start = Instant::now();
                    paint_node(
                        &mut self.font,
                        tree,
                        node,
                        rect,
                        clip,
                        theme,
                        &mut patch,
                        &images,
                        hovered,
                        self.sidebar_scroll,
                    );
                    drop(origin_guard);
                    w3_paint_ns = w3_paint_ns.saturating_add(w3_node_start.elapsed().as_nanos());
                    w3_patch_builds += 1;

                    if self.node_caches.len() >= 256 {
                        if let Some(old_key) = self
                            .node_caches
                            .iter()
                            .min_by_key(|(_, cache)| cache.last_used)
                            .map(|(key, _)| key.clone())
                        {
                            self.node_caches.remove(&old_key);
                            self.cache_seen.remove(&old_key);
                        }
                    }
                    if self.cache_seen.len() > 1024 {
                        self.cache_seen.clear();
                    }
                    let cache = NodeCache {
                        x,
                        y,
                        width,
                        height,
                        pixels: patch.data().to_vec(),
                        last_used: self.cache_clock,
                    };
                    let w3_blit_start = Instant::now();
                    blit_node_cache(target, &cache);
                    w3_blit_ns = w3_blit_ns.saturating_add(w3_blit_start.elapsed().as_nanos());
                    w3_patch_ns = w3_patch_ns.saturating_add(w3_patch_start.elapsed().as_nanos());
                    self.cache_seen.insert(key.clone());
                    self.node_caches.insert(key, cache);
                    continue;
                }
            }

            let w3_generic_start = Instant::now();
            paint_node(
                &mut self.font,
                tree,
                node,
                rect,
                clip,
                theme,
                target,
                &images,
                hovered,
                self.sidebar_scroll,
            );
            w3_paint_ns = w3_paint_ns.saturating_add(w3_generic_start.elapsed().as_nanos());
            w3_generic += 1;
        }
        self.metrics.paint_ms = started.elapsed().as_secs_f32() * 1000.0;
        if *w3_probe {
            eprintln!(
                "W3_UI_PROBE frame={} visited={} skipped={} cacheable={} hits={} direct={} patch_builds={} generic={} clear={:.3}ms key={:.3}ms blit={:.3}ms node_paint={:.3}ms patch_total={:.3}ms total={:.3}ms",
                self.cache_clock,
                w3_visited,
                w3_skipped,
                w3_cacheable,
                w3_hits,
                w3_direct,
                w3_patch_builds,
                w3_generic,
                w3_clear_ns as f64 / 1e6,
                w3_key_ns as f64 / 1e6,
                w3_blit_ns as f64 / 1e6,
                w3_paint_ns as f64 / 1e6,
                w3_patch_ns as f64 / 1e6,
                self.metrics.paint_ms,
            );
        }
    }

    fn hover_rect(&self) -> Option<Rect> {
        let (px, py) = self.pointer?;
        for hit in self.hits.iter().rev() {
            if hit.rect.contains(px, py) && hit.clip.contains(px, py) {
                return Some(hit.rect);
            }
        }
        None
    }

    /// 最近一次指针位置命中的点击目标（命中测试按上一帧版面）。
    fn hit_at(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(x, y) && hit.clip.contains(x, y))
    }

    /// 点击：命中最近落笔的控件并分发回调；返回是否有回调被调到。
    pub fn click<S: 'static>(&mut self, state: &mut S, x: f32, y: f32) -> bool {
        let Some(tree) = self.tree.as_ref() else {
            return false;
        };
        let Some(hit) = self.hit_at(x, y).cloned() else {
            return false;
        };
        let node = tree.node(match &hit.action {
            HitAction::Click(id) | HitAction::Tab { node: id, .. } => *id,
            HitAction::SidebarRow { node: id, .. } | HitAction::SidebarGroup { node: id, .. } => {
                *id
            }
        });
        match &hit.action {
            HitAction::Click(_) => decl::call_click(node, state),
            HitAction::SidebarRow { label, .. } => decl::call_sidebar_row(node, state, label),
            HitAction::SidebarGroup { label, .. } => decl::call_sidebar_group(node, state, label),
            HitAction::Tab { index, .. } => decl::call_tab(node, state, *index),
        }
    }

    /// 指针移动：更新悬停目标并分发 `onHover(entered)`；返回是否有回调被调到。
    pub fn hover<S: 'static>(&mut self, state: &mut S, x: f32, y: f32) -> bool {
        self.pointer = Some((x, y));
        let next = self.hit_at(x, y).and_then(hover_target);
        if next == self.hover_node {
            return false;
        }
        let mut called = false;
        let Some(tree) = self.tree.as_ref() else {
            self.hover_node = next;
            return false;
        };
        if let Some(previous) = self.hover_node {
            called |= decl::call_hover(tree.node(previous), state, false);
        }
        if let Some(current) = next {
            called |= decl::call_hover(tree.node(current), state, true);
        }
        self.hover_node = next;
        called
    }

    /// 记录指针位置但不分发回调（用于悬停高亮刷新）。
    pub fn set_pointer(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
    }

    /// 滚轮：指针在滚动区（或侧栏）内就滚它；`delta` 正 = 向上滚 = 看更上面（与 V2 `PointerEvent.wheel_delta.y` 同号）。
    pub fn wheel(&mut self, x: f32, y: f32, delta: f32) -> bool {
        if !delta.is_finite() || delta.abs() <= f32::EPSILON {
            return false;
        }
        let step = delta * 60.0;
        if let Some(rect) = self.sidebar_rect {
            if rect.contains(x, y) {
                let view_h = rect.h.max(0.0);
                let max_scroll = (self.sidebar_content_h - view_h).max(0.0);
                let before = self.sidebar_scroll;
                self.sidebar_scroll = (self.sidebar_scroll - step).clamp(0.0, max_scroll);
                return (self.sidebar_scroll - before).abs() > f32::EPSILON;
            }
        }
        let Some(region) = self
            .scrolls
            .iter()
            .rev()
            .find(|region| region.rect.contains(x, y))
            .copied()
        else {
            return false;
        };
        let max_scroll = (region.content_height - region.rect.h).max(0.0);
        if max_scroll <= 0.0 {
            return false;
        }
        let offset = self.scroll_offsets.entry(region.scroll_id).or_insert(0.0);
        let before = *offset;
        *offset = (*offset - step).clamp(0.0, max_scroll);
        (*offset - before).abs() > f32::EPSILON
    }

    /// 把内容区的滚动条拉回顶部（切换分类 / 组件详情时由展示层调）。
    pub fn reset_content_scroll(&mut self) {
        for offset in self.scroll_offsets.values_mut() {
            *offset = 0.0;
        }
    }
}

struct HoverCheck {
    hovered_node: Option<usize>,
    hover_rect: Option<Rect>,
}

impl HoverCheck {
    fn is_over(&self, id: usize) -> bool {
        self.hovered_node == Some(id) && self.hover_rect.is_some()
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_node(
    font: &mut FontStore,
    _tree: &Tree,
    node: &Node,
    rect: Rect,
    clip: Rect,
    theme: ThemeColorMode,
    target: &mut ImageBuffer,
    images: &ViewportImages<'_>,
    hovered: bool,
    sidebar_scroll: f32,
) {
    let style = &node.style;
    match &node.kind {
        NodeKind::Root => {}
        NodeKind::Column | NodeKind::Row | NodeKind::Scroll => {
            if let Some(bg) = style.bg {
                fill_rect(target, rect.intersect(&clip), style.radius, bg);
            }
        }
        NodeKind::Text(text) => {
            if text.is_empty() {
                return;
            }
            let color = style.font_color.unwrap_or_else(|| font_primary(theme));
            let lh = line_height(style.font_size);
            font.draw_text(
                target,
                text,
                rect.x,
                rect.y,
                rect.w,
                style.font_size,
                lh,
                color,
                style.text_align,
                clip,
            );
        }
        NodeKind::Button(label) | NodeKind::CopyButton { label, .. } => {
            let fill = style
                .bg
                .unwrap_or_else(|| super::antd::background_primary(theme));
            let line = if hovered {
                theme.palette().color_primary_hover
            } else {
                border(theme)
            };
            let bg = if hovered {
                theme.palette().color_bg_text_hover
            } else {
                fill
            };
            let radius = if style.radius > 0.0 {
                style.radius
            } else {
                RADIUS
            };
            let visible = rect.intersect(&clip);
            stroke_rect(target, visible, radius, bg, line);
            let color = if hovered {
                theme.palette().color_primary_hover
            } else {
                style.font_color.unwrap_or_else(|| font_primary(theme))
            };
            let size = style.font_size;
            let lh = line_height(size);
            let text_h =
                font.text_height(label, size, (rect.w - 2.0 * BUTTON_PADDING_INLINE).max(1.0));
            let top = rect.y + ((rect.h - text_h.min(lh)).max(0.0)) * 0.5;
            let inner = Rect::new(
                rect.x + BUTTON_PADDING_INLINE,
                rect.y,
                (rect.w - 2.0 * BUTTON_PADDING_INLINE).max(0.0),
                rect.h,
            );
            font.draw_text(
                target,
                label,
                inner.x,
                top,
                inner.w,
                size,
                lh,
                color,
                style.text_align,
                clip,
            );
        }
        NodeKind::Code(code) => {
            let bg = style.bg.unwrap_or_else(|| theme.palette().color_fill_alter);
            fill_rect(
                target,
                rect.intersect(&clip),
                style.radius.max(RADIUS_SM),
                bg,
            );
            let inner = Rect::new(
                rect.x + CODE_PADDING,
                rect.y + CODE_PADDING,
                (rect.w - 2.0 * CODE_PADDING).max(1.0),
                (rect.h - 2.0 * CODE_PADDING).max(1.0),
            );
            font.draw_text(
                target,
                code,
                inner.x,
                inner.y,
                inner.w,
                CODE_FONT_SIZE,
                line_height(CODE_FONT_SIZE),
                font_primary(theme),
                TextAlign::Start,
                clip,
            );
        }
        NodeKind::Sidebar { title, .. } => {
            let visible = rect.intersect(&clip);
            fill_rect(
                target,
                visible,
                style.radius,
                style.bg.unwrap_or_else(|| tree_bg(theme)),
            );
            let title_color = font_secondary(theme);
            font.draw_text(
                target,
                title,
                rect.x + 16.0,
                rect.y + (MENU_GROUP_HEIGHT - line_height(FONT_SIZE_SM)) * 0.5,
                (rect.w - 32.0).max(1.0),
                FONT_SIZE_SM,
                line_height(FONT_SIZE_SM),
                title_color,
                TextAlign::Start,
                visible,
            );
            let rows = sidebar_rows(node);
            for row in &rows {
                let row_top = rect.y + MENU_GROUP_HEIGHT + row.offset_y - sidebar_scroll;
                let row_rect = Rect::new(rect.x, row_top, rect.w, MENU_ITEM_HEIGHT);
                let row_clip = row_rect.intersect(&visible);
                if row_clip.h <= 0.0 {
                    continue;
                }
                if row.selected {
                    fill_rect(
                        target,
                        Rect::new(
                            row_rect.x + 4.0,
                            row_rect.y + 2.0,
                            row_rect.w - 8.0,
                            row_rect.h - 4.0,
                        )
                        .intersect(&visible),
                        8.0,
                        tree_active_bg(theme),
                    );
                }
                let indent = 16.0 + row.depth as f32 * 16.0;
                let marker = if row.group {
                    if row.open {
                        "- "
                    } else {
                        "+ "
                    }
                } else {
                    ""
                };
                let color = if row.selected {
                    brand(theme)
                } else {
                    font_primary(theme)
                };
                if row.group {
                    font.draw_text(
                        target,
                        marker,
                        rect.x + indent - 12.0,
                        row_rect.y + (MENU_ITEM_HEIGHT - line_height(FONT_SIZE_SM)) * 0.5,
                        14.0,
                        FONT_SIZE_SM,
                        line_height(FONT_SIZE_SM),
                        tree_chevron(theme),
                        TextAlign::Start,
                        row_clip,
                    );
                }
                font.draw_text(
                    target,
                    &row.text,
                    rect.x + indent,
                    row_rect.y + (MENU_ITEM_HEIGHT - line_height(FONT_SIZE_SM)) * 0.5,
                    (rect.w - indent - 8.0).max(1.0),
                    FONT_SIZE_SM,
                    line_height(FONT_SIZE_SM),
                    color,
                    TextAlign::Start,
                    row_clip,
                );
            }
        }
        NodeKind::TabBar { tabs, selected, .. } => {
            // 底线整行连续；激活项底部墨条；文字居中于项内。
            let visible = rect.intersect(&clip);
            fill_rect(
                target,
                Rect::new(rect.x, rect.y + rect.h - LINE_WIDTH, rect.w, LINE_WIDTH)
                    .intersect(&visible),
                0.0,
                border_secondary(theme),
            );
            let mut cursor = rect.x;
            for (index, label) in tabs.iter().enumerate() {
                let text_w = font.text_width(label, style.font_size);
                let item_w = text_w + TABS_GUTTER;
                let lh = line_height(style.font_size);
                let active = index == *selected;
                let color = if active {
                    brand(theme)
                } else {
                    font_secondary(theme)
                };
                let top = rect.y + (rect.h - lh) * 0.5;
                font.draw_text(
                    target,
                    label,
                    cursor + TABS_GUTTER * 0.5,
                    top,
                    text_w + 1.0,
                    style.font_size,
                    lh,
                    color,
                    TextAlign::Start,
                    visible,
                );
                if active {
                    fill_rect(
                        target,
                        Rect::new(
                            cursor + TABS_GUTTER * 0.5,
                            rect.y + rect.h - TABS_INK_BAR,
                            text_w,
                            TABS_INK_BAR,
                        )
                        .intersect(&visible),
                        TABS_INK_BAR * 0.5,
                        brand(theme),
                    );
                }
                if hovered && !active {
                    // 悬停项文字由命中矩形粗描一条淡下划线，不改变尺寸。
                    fill_rect(
                        target,
                        Rect::new(
                            cursor + TABS_GUTTER * 0.5,
                            rect.y + rect.h - LINE_WIDTH - 1.0,
                            text_w,
                            1.0,
                        ),
                        (0.0_f32).max(0.0),
                        tree_chevron(theme),
                    );
                }
                cursor += item_w;
            }
        }
        NodeKind::Viewport(config) => {
            let slot = match config.placement {
                ViewportPlacement::Adaptive => rect,
                ViewportPlacement::Fixed { .. } => rect,
            };
            let image = match config.dimension {
                decl::ViewportDimension::Scene3D => images.scene3d,
                decl::ViewportDimension::Scene2D => images.scene2d,
            };
            if let Some(image) = image {
                // 裁剪 + 最近邻采样 + alpha 混合归 SDK `geom23_image::overlay::blit_scaled`。
                let scale = render_scale();
                geom23_image::overlay::blit_scaled(
                    target,
                    image,
                    [
                        slot.x * scale,
                        slot.y * scale,
                        slot.w * scale,
                        slot.h * scale,
                    ],
                    [
                        clip.x * scale,
                        clip.y * scale,
                        clip.w * scale,
                        clip.h * scale,
                    ],
                );
            } else {
                fill_rect(
                    target,
                    slot.intersect(&clip),
                    0.0,
                    theme.palette().color_bg_secondary,
                );
            }
            let label = format!("{} 视口", config.dimension.label());
            let lh = line_height(FONT_SIZE_SM);
            font.draw_text(
                target,
                &label,
                slot.x + 8.0,
                slot.y + slot.h - lh - 6.0,
                (slot.w - 16.0).max(1.0),
                FONT_SIZE_SM,
                lh,
                font_tertiary(theme),
                TextAlign::Start,
                clip,
            );
            stroke_rect_border(target, slot.intersect(&clip), border(theme));
        }
    }
}

fn stroke_rect_border(target: &mut ImageBuffer, rect: Rect, color: AntColor) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    fill_rect(
        target,
        Rect::new(rect.x, rect.y, rect.w, LINE_WIDTH),
        0.0,
        color,
    );
    fill_rect(
        target,
        Rect::new(rect.x, rect.y + rect.h - LINE_WIDTH, rect.w, LINE_WIDTH),
        0.0,
        color,
    );
    fill_rect(
        target,
        Rect::new(rect.x, rect.y, LINE_WIDTH, rect.h),
        0.0,
        color,
    );
    fill_rect(
        target,
        Rect::new(rect.x + rect.w - LINE_WIDTH, rect.y, LINE_WIDTH, rect.h),
        0.0,
        color,
    );
}

#[cfg(test)]
mod tests {
    #![allow(unused_must_use)]
    use super::*;
    use crate::ui::decl::{Button, Column, Row, Text};
    use crate::ui::decl::{Scroll, Tree};
    use geom23_contracts::base::{Color4, Extent2D};

    fn blank(width: u32, height: u32) -> ImageBuffer {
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
    fn layout_stacks_column_children_with_padding_and_space() {
        let mut surface = UiSurface::new(ThemeColorMode::Dark).expect("字体可加载");
        surface.set_window(400.0, 300.0);
        surface.build(|| {
            Column(|| {
                Text("标题").height(30.0);
                Button("确定").height(32.0);
            })
            .padding(10.0)
            .space(8.0);
        });
        surface.layout();
        assert_eq!(surface.laid.len(), 4, "根 + Column + Text + Button");
        let text = surface.laid[2];
        let button = surface.laid[3];
        assert!((text.rect.x - 10.0).abs() < 1e-6 && (text.rect.y - 10.0).abs() < 1e-6);
        assert!((button.rect.y - 48.0).abs() < 1e-6, "30 + 8 间距后 = 48");
        assert!(surface
            .hits
            .iter()
            .any(|hit| matches!(hit.action, HitAction::Click(_))));
    }

    #[test]
    fn click_dispatches_handler_and_scroll_region_scrolls() {
        #[derive(Default)]
        struct State {
            clicks: u32,
        }
        let mut surface = UiSurface::new(ThemeColorMode::Dark).expect("字体可加载");
        surface.set_window(300.0, 120.0);
        let mut state = State::default();
        surface.build(|| {
            Column(|| {
                Button("点我")
                    .width(120.0)
                    .height(32.0)
                    .onClick(|s: &mut State| s.clicks += 1);
                Scroll(|| {
                    Column(|| {
                        for _ in 0..20 {
                            Text("一行内容").height(20.0);
                        }
                    });
                })
                .height(80.0)
                .flexGrow(1.0);
            });
        });
        surface.layout();
        assert!(surface.click(&mut state, 20.0, 10.0));
        assert_eq!(state.clicks, 1);
        assert!(surface.wheel(20.0, 80.0, -1.0), "内容超高的滚动区应滚得动");
        assert!(surface.scroll_offsets.get(&0).copied().unwrap_or(0.0) > 0.0);
    }

    #[test]
    fn row_flex_grow_splits_remaining_width() {
        let mut surface = UiSurface::new(ThemeColorMode::Light).expect("字体可加载");
        surface.set_window(500.0, 200.0);
        surface.build(|| {
            Row(|| {
                Text("左").width(100.0);
                Text("右").flexGrow(1.0);
            })
            .space(0.0);
        });
        surface.layout();
        assert_eq!(surface.laid.len(), 4, "根 + Row + 左 + 右");
        let row = surface.laid[1];
        let left = surface.laid[2];
        let right = surface.laid[3];
        assert!((row.rect.w - 500.0).abs() < 1e-6, "Row 吃满 500 宽");
        assert!((left.rect.w - 100.0).abs() < 1e-6, "左块 100 宽");
        assert!((right.rect.x - 100.0).abs() < 1e-6, "右块从 100 起");
        assert!((right.rect.w - 400.0).abs() < 1e-6, "右块吃满剩余 400");
    }

    #[test]
    fn paint_draws_background_and_text_pixels() {
        let mut surface = UiSurface::new(ThemeColorMode::Light).expect("字体可加载");
        surface.set_window(240.0, 80.0);
        surface.build(|| {
            Column(|| {
                Text("HELLO")
                    .fontSize(24.0)
                    .fontColor(AntColor::hex(0x000000));
            })
            .padding(8.0);
        });
        surface.layout();
        let mut target = blank(240, 80);
        surface.paint(
            &mut target,
            ViewportImages {
                scene3d: None,
                scene2d: None,
            },
        );
        let bg = target.pixel(4, 4).expect("背景像素");
        assert!(
            bg[0] > 0.8,
            "窗口底应是 Ant 浅色 layout（接近白）：{}",
            bg[0]
        );
        let darkest = target
            .data()
            .chunks_exact(4)
            .map(|pixel| pixel[0])
            .fold(1.0_f32, f32::min);
        assert!(darkest < 0.1, "黑色文字应画出暗像素：{darkest}");
    }

    #[test]
    fn tree_decl_only_keeps_root_when_empty() {
        decl::begin_frame(10.0, 10.0);
        let tree: Tree = decl::finish_frame();
        assert_eq!(tree.len(), 1);
        assert!(matches!(tree.node(0).kind, NodeKind::Root));
    }
}
