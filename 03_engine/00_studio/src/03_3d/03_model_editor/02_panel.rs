// 代码风格鸿蒙化
// USD 未涉及：左侧工具面板只往最终帧缓冲上落底板与字形，不碰 USD 场景。
//! 是什么：模型编辑器的**左侧 240 pt 按钮面板**（`00_doc` 要求的 UI 覆盖层）——
//!   - 版面：贴视口左上角、宽 [`PANEL_WIDTH_PT`] pt、占满客户区高度；自上而下是标题、模式（物体模式 / 编辑模式）、
//!     当前模式下的栏目（物体：变换三按钮；编辑：选择元素三按钮 + 工具四按钮 + 操作五按钮）与只读信息行；
//!   - 按钮排布：每个栏目内按 [`GRID_COLS`] 列等宽按钮网格排，满 3 个换行，不足 3 个的行留空位（行高照常推进）；
//!   - 版面与命中共用一份**逻辑 pt** 矩形（[`layout_panel`]），落笔前统一乘 DPI 密度换成物理像素；
//!   - 落笔：底板 / 按钮圆角走 `geom23_image::blend::{fill_rect_px, stroke_line_px}`（线性颜色经
//!     [`crate::style::Rgba::from_hex`] 从 sRGB 色值折线性），文字走 `geom23_text`（整形 + 排版）+
//!     `geom23_scene2d::glyph::GlyphAtlas`（字形覆盖率混色），与性能面板同一套 SDK 文字栈；
//!   - 命中：上一帧落笔时记下的按钮矩形，点中返回 [`PanelAction`]（由 [`super::ModelEditor`] 执行）。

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
use crate::interaction3d::gizmo::{GizmoMode, TransformOrientation};
use crate::renderer::antialias::panel_glyph_samples;
use crate::style::Rgba;

use super::state::{EditOperator, EditTool, EditorMode, ElementMode};

/// 面板宽（逻辑 pt）：需求写死 240 pt。
pub const PANEL_WIDTH_PT: f32 = 240.0;
/// 面板内左右留白（pt）。
const PAD_X: f32 = 12.0;
/// 面板顶部留白（pt）。
const PAD_TOP: f32 = 12.0;
/// 标题行高（pt）。
const TITLE_H: f32 = 30.0;
/// 栏目标题行高（pt）。
const SECTION_H: f32 = 28.0;
/// 按钮高（pt）。
const BTN_H: f32 = 30.0;
/// 按钮间距（pt）与按钮到下一栏的额外间隔（pt）。
const BTN_GAP: f32 = 6.0;
/// 按钮网格每行的列数（一排三个等宽按钮）。
const GRID_COLS: usize = 3;
/// 只读信息行行高（pt）。
const INFO_H: f32 = 22.0;
/// 面板统一字号（pt）。
const FONT_PT: f32 = 13.0;
/// 面板字体的环境变量名（与性能面板同名，可覆盖）。
const FONT_ENV: &str = "GEOM23_PANEL_FONT";

/// 一次面板点击要做的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    /// 切换编辑器模式。
    SetMode(EditorMode),
    /// 切换编辑模式的元素类型（点 / 线 / 面）。
    SetElement(ElementMode),
    /// 切换常驻工具（选择 / 移动 / 旋转 / 缩放）。
    SetTool(EditTool),
    /// 立即执行一键操作（挤出 / 内插 / 倒角 / 细分 / 删除）。
    RunOperator(EditOperator),
    /// 切换变换坐标系（全局 / 局部，Blender 口径）。
    ToggleOrientation,
}

/// 面板按钮（逻辑 pt 矩形 + 文字 + 动作 + 是否高亮）。
#[derive(Clone, Debug, PartialEq)]
pub struct PanelButton {
    /// 左上角 x、y 与宽、高（逻辑 pt）。
    pub rect: [f32; 4],
    /// 按钮文字。
    pub label: &'static str,
    /// 点中后的动作。
    pub action: PanelAction,
    /// 是否是当前生效项（高亮蓝底）。
    pub active: bool,
}

/// 面板上的只读文字行（逻辑 pt 左上角 + 文字）。
#[derive(Clone, Debug, PartialEq)]
pub struct PanelText {
    /// 左上角 `[x, y]`（逻辑 pt）。
    pub pos: [f32; 2],
    /// 行高（逻辑 pt）。
    pub height: f32,
    /// 文字内容。
    pub text: String,
    /// 档位：0 标题 / 1 栏目 / 2 信息。
    pub tone: u8,
}

/// 画面板所需的一份只读状态快照（由 [`super::ModelEditor`] 每帧组出来）。
#[derive(Clone, Debug, Default)]
pub struct PanelState {
    /// 当前模式。
    pub mode: EditorMode,
    /// 当前元素类型（仅编辑模式用到）。
    pub element: ElementMode,
    /// 当前工具（仅编辑模式用到）。
    pub tool: EditTool,
    /// 变换坐标系（全局 / 局部）。
    pub orientation: TransformOrientation,
    /// 当前选中实体的名字（`None` = 没选中）。
    pub entity: Option<String>,
    /// 实体顶点数。
    pub vertices: usize,
    /// 实体面数。
    pub faces: usize,
    /// 选中点数。
    pub selected_vertices: usize,
    /// 选中边数。
    pub selected_edges: usize,
    /// 选中面数。
    pub selected_faces: usize,
}

/// 按当前状态声明面板版面：按钮清单（有序）+ 只读文字行。
#[must_use]
pub fn layout_panel(state: &PanelState) -> (Vec<PanelButton>, Vec<PanelText>) {
    let mut buttons: Vec<PanelButton> = Vec::new();
    let mut texts: Vec<PanelText> = Vec::new();
    let width = PANEL_WIDTH_PT - 2.0 * PAD_X;
    let mut y = PAD_TOP;

    texts.push(PanelText {
        pos: [PAD_X, y],
        height: TITLE_H,
        text: "模型编辑器".to_owned(),
        tone: 0,
    });
    y += TITLE_H;

    let section = |texts: &mut Vec<PanelText>, label: &str, y: &mut f32| {
        texts.push(PanelText {
            pos: [PAD_X, *y],
            height: SECTION_H,
            text: label.to_owned(),
            tone: 1,
        });
        *y += SECTION_H;
    };
    // 一排 GRID_COLS 个等宽按钮：列间留 BTN_GAP，行内按列序号横排、满 GRID_COLS 个换行；
    // 不足 GRID_COLS 个的最后一行只摆已有按钮，空位不生成按钮，但行高照常推进（保证后续栏目对齐）。
    let button_w = (width - BTN_GAP * (GRID_COLS as f32 - 1.0)) / GRID_COLS as f32;
    let group = |buttons: &mut Vec<PanelButton>,
                 y: &mut f32,
                 items: &[(&'static str, PanelAction, bool)]| {
        for row in items.chunks(GRID_COLS) {
            for (col, &(label, action, active)) in row.iter().enumerate() {
                buttons.push(PanelButton {
                    rect: [
                        PAD_X + col as f32 * (button_w + BTN_GAP),
                        *y,
                        button_w,
                        BTN_H,
                    ],
                    label,
                    action,
                    active,
                });
            }
            *y += BTN_H + BTN_GAP;
        }
    };

    section(&mut texts, "模式", &mut y);
    group(
        &mut buttons,
        &mut y,
        &[
            (
                EditorMode::Object.label(),
                PanelAction::SetMode(EditorMode::Object),
                state.mode == EditorMode::Object,
            ),
            (
                EditorMode::Edit.label(),
                PanelAction::SetMode(EditorMode::Edit),
                state.mode == EditorMode::Edit,
            ),
        ],
    );
    y += 8.0;

    match state.mode {
        EditorMode::Object => {
            section(&mut texts, "变换", &mut y);
            let modes = [
                (GizmoMode::Move, "移动"),
                (GizmoMode::Rotate, "旋转"),
                (GizmoMode::Scale, "缩放"),
            ];
            let items: Vec<(&'static str, PanelAction, bool)> = modes
                .iter()
                .map(|&(mode, label)| {
                    let tool = match mode {
                        GizmoMode::Move => EditTool::Move,
                        GizmoMode::Rotate => EditTool::Rotate,
                        GizmoMode::Scale => EditTool::Scale,
                    };
                    (
                        label,
                        PanelAction::SetTool(tool),
                        state_gizmo(state) == Some(mode),
                    )
                })
                .collect();
            group(&mut buttons, &mut y, &items);
            section(&mut texts, "坐标系", &mut y);
            group(
                &mut buttons,
                &mut y,
                &[(
                    state.orientation.label(),
                    PanelAction::ToggleOrientation,
                    false,
                )],
            );
            y += 8.0;
            let entity = state.entity.clone().unwrap_or_else(|| "未选中".to_owned());
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: format!("物体：{entity}"),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: format!("网格：{} 点 / {} 面", state.vertices, state.faces),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "G/R/S 变换 · Tab 编辑模式".to_owned(),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "拖轴 / 平面 / 视向把手".to_owned(),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "Alt+左键 平移 / Alt+右键 旋转".to_owned(),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "滚轮 推进拉远".to_owned(),
                tone: 2,
            });
        }
        EditorMode::Edit => {
            section(&mut texts, "选择", &mut y);
            let elements: Vec<(&'static str, PanelAction, bool)> =
                [ElementMode::Vertex, ElementMode::Edge, ElementMode::Face]
                    .into_iter()
                    .map(|element| {
                        (
                            element.label(),
                            PanelAction::SetElement(element),
                            state.element == element,
                        )
                    })
                    .collect();
            group(&mut buttons, &mut y, &elements);
            y += 8.0;
            section(&mut texts, "工具", &mut y);
            let tools: Vec<(&'static str, PanelAction, bool)> = [
                EditTool::Select,
                EditTool::Move,
                EditTool::Rotate,
                EditTool::Scale,
            ]
            .into_iter()
            .map(|tool| (tool.label(), PanelAction::SetTool(tool), state.tool == tool))
            .collect();
            group(&mut buttons, &mut y, &tools);
            section(&mut texts, "坐标系", &mut y);
            group(
                &mut buttons,
                &mut y,
                &[(
                    state.orientation.label(),
                    PanelAction::ToggleOrientation,
                    false,
                )],
            );
            y += 8.0;
            section(&mut texts, "操作", &mut y);
            let operators: Vec<(&'static str, PanelAction, bool)> = [
                EditOperator::Extrude,
                EditOperator::Inset,
                EditOperator::Bevel,
                EditOperator::Subdivide,
                EditOperator::Delete,
            ]
            .into_iter()
            .map(|op| (op.label(), PanelAction::RunOperator(op), false))
            .collect();
            group(&mut buttons, &mut y, &operators);
            y += 8.0;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: format!(
                    "选中：{} 点 / {} 边 / {} 面",
                    state.selected_vertices, state.selected_edges, state.selected_faces
                ),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "Shift+点击 加选/反选".to_owned(),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "Alt+左键 平移 / Alt+右键 旋转".to_owned(),
                tone: 2,
            });
            y += INFO_H;
            texts.push(PanelText {
                pos: [PAD_X, y],
                height: INFO_H,
                text: "滚轮 推进拉远".to_owned(),
                tone: 2,
            });
        }
    }
    (buttons, texts)
}

/// 物体模式的「当前高亮变换」由 `EditorMode::Object` 下 `state.tool` 表达（窗口只认 `GizmoMode`）。
fn state_gizmo(state: &PanelState) -> Option<GizmoMode> {
    match state.mode {
        EditorMode::Object => state.tool.gizmo_mode(),
        EditorMode::Edit => None,
    }
}

/// 面板文字排版缓存的键：文本 + 排版宽（bit） + 像素字号（bit）。
type LayoutCache = Mutex<HashMap<(String, u64, u64), Arc<Layout>>>;

/// 取（或首次排版并写入）缓存：同帧量宽 / 落笔复用同一份 `Layout`。
fn cached_layout(
    cache: &LayoutCache,
    shaper: &FontShaper,
    text: &str,
    max_width: f64,
    size: f64,
) -> Arc<Layout> {
    let key = (text.to_owned(), max_width.to_bits(), size.to_bits());
    if let Some(layout) = cache
        .lock()
        .ok()
        .and_then(|guard| guard.get(&key).map(Arc::clone))
    {
        return layout;
    }
    let paragraph = ParagraphStyle {
        line_height: LineHeight::Absolute(size * 1.25),
        max_width: max_width.is_finite().then_some(max_width),
        ..ParagraphStyle::default()
    };
    let laid = layout::layout_with(shaper, text, &paragraph, &CharStyle::new(size))
        .unwrap_or_else(|_| Layout::from_lines(Vec::new()));
    let laid = Arc::new(laid);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, Arc::clone(&laid));
    }
    laid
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

/// 描一个矩形边框（四条 1 px 线；线段走 [`stroke_line_px`] 解析覆盖率抗锯齿）。
fn stroke_rect(
    target: &mut ImageBuffer,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    rgb: [f32; 3],
    thickness: f64,
) {
    stroke_line_px(target, [x0, y0], [x1, y0], rgb, thickness);
    stroke_line_px(target, [x1, y0], [x1, y1], rgb, thickness);
    stroke_line_px(target, [x1, y1], [x0, y1], rgb, thickness);
    stroke_line_px(target, [x0, y1], [x0, y0], rgb, thickness);
}

/// 左侧按钮面板的落笔器：字体 + 整形器 + 字形图集 + 上一帧按钮矩形（命中用）。
pub struct EditorPanel {
    /// 原始字体（DPI 变化时按新像素字号重建图集）。
    font: FontData,
    /// 逻辑 pt → 物理 px 的像素密度。
    scale: f32,
    shaper: FontShaper,
    atlas: GlyphAtlas,
    /// 上一帧落笔的按钮矩形（逻辑 pt；命中测试用）。
    buttons: Vec<PanelButton>,
    /// 跨帧排版缓存。
    cache: LayoutCache,
}

impl EditorPanel {
    /// 建面板落笔器：优先随 SDK 内置的 HarmonyOS Sans SC，其次系统字体候选；都失败显式报错。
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
            buttons: Vec::new(),
            cache: LayoutCache::new(HashMap::new()),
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
        self.cache.lock().map(|mut guard| guard.clear()).ok();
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
    pub fn buttons(&self) -> &[PanelButton] {
        &self.buttons
    }

    /// 命中测试：逻辑 pt `(x, y)` 落在哪个按钮上。
    #[must_use]
    pub fn action_at(&self, pos: [f64; 2]) -> Option<PanelAction> {
        self.buttons
            .iter()
            .find(|button| {
                let [x, y, w, h] = button.rect;
                pos[0] >= f64::from(x)
                    && pos[0] < f64::from(x + w)
                    && pos[1] >= f64::from(y)
                    && pos[1] < f64::from(y + h)
            })
            .map(|button| button.action)
    }

    /// 取（或排版并缓存）一段文字的 `Layout`（像素字号 = 13 pt × 密度）。
    fn layout_text(&self, text: &str, max_width_px: f64) -> Arc<Layout> {
        let size = f64::from(FONT_PT) * f64::from(self.scale);
        cached_layout(&self.cache, &self.shaper, text, max_width_px, size)
    }

    /// 把一份 `Layout` 混到目标帧上：`x_px` 是左沿、`top_px` 是文字块上沿（行内基线按图集 ascent）。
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

    /// 落笔整块面板（底板 + 边框 + 按钮 + 文字），并记下按钮矩形供下一帧命中。
    pub fn paint(&mut self, target: &mut ImageBuffer, state: &PanelState) {
        let scale = f64::from(self.scale);
        let width_px = f64::from(PANEL_WIDTH_PT) * scale;
        let height_px = f64::from(target.height());
        let (buttons, texts) = layout_panel(state);
        self.buttons = buttons.clone();

        // 底板（#141414 不透明：编辑器的叠加层每帧重画在同一帧缓冲上，不透明底不会层层叠深）。
        let (bg, _) = rgb_alpha(0x14_14_14, 1.0);
        fill_rect_px(target, 0.0, 0.0, width_px, height_px, bg, 1.0);
        let (border, _) = rgb_alpha(0x42_42_42, 1.0);
        stroke_line_px(target, [width_px, 0.0], [width_px, height_px], border, 1.0);

        let ascent = f64::from(self.atlas.ascent_px());
        let descent = f64::from(self.atlas.descent_px());
        let line_h = f64::from(FONT_PT) * scale * 1.25;
        let _ = ascent;

        // 只读文字行。
        for text in &texts {
            let (hex, alpha) = match text.tone {
                0 => (0xFF_FF_FF, 0.96_f32),
                1 => (0x8C_8C_8C, 1.0_f32),
                _ => (0xBF_BF_BF, 1.0_f32),
            };
            let laid =
                self.layout_text(&text.text, f64::from(PANEL_WIDTH_PT - 2.0 * PAD_X) * scale);
            let top_box =
                f64::from(text.pos[1]) * scale + (f64::from(text.height) * scale - line_h) * 0.5;
            let x_px = f64::from(text.pos[0]) * scale;
            self.draw_layout(target, &laid, x_px, top_box, color4(hex, alpha));
        }

        // 按钮：底 + 边框 + 居中文字。
        for button in &buttons {
            let [x, y, w, h] = button.rect;
            let (x0, y0) = (f64::from(x) * scale, f64::from(y) * scale);
            let (x1, y1) = (f64::from(x + w) * scale, f64::from(y + h) * scale);
            let (bg_hex, border_hex, label_hex, label_alpha) = if button.active {
                (0x16_68_DC, 0x3C_89_E8, 0xFF_FF_FF, 1.0_f32)
            } else {
                (0x1F_1F_1F, 0x3A_3A_3A, 0xFF_FF_FF, 0.85_f32)
            };
            let (bg, _) = rgb_alpha(bg_hex, 1.0);
            fill_rect_px(target, x0, y0, x1, y1, bg, 1.0);
            let (border, _) = rgb_alpha(border_hex, 1.0);
            stroke_rect(target, x0, y0, x1, y1, border, 1.0);

            let laid = self.layout_text(button.label, f64::from(w) * scale);
            let text_w = laid.lines.first().map_or(0.0, |line| line.width);
            let text_x = x0 + ((x1 - x0) - text_w) * 0.5;
            let text_top = y0 + ((y1 - y0) - line_h) * 0.5;
            let _ = descent;
            self.draw_layout(
                target,
                &laid,
                text_x,
                text_top,
                color4(label_hex, label_alpha),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    #[test]
    fn edit_layout_has_mode_element_tool_and_operator_buttons() {
        let state = PanelState {
            mode: EditorMode::Edit,
            element: ElementMode::Vertex,
            tool: EditTool::Move,
            orientation: TransformOrientation::Global,
            entity: Some("Cube".to_owned()),
            vertices: 8,
            faces: 6,
            selected_vertices: 2,
            selected_edges: 0,
            selected_faces: 0,
        };
        let (buttons, texts) = layout_panel(&state);
        let labels: Vec<&str> = buttons.iter().map(|button| button.label).collect();
        assert_eq!(
            labels,
            vec![
                "物体模式",
                "编辑模式",
                "点",
                "线",
                "面",
                "选择",
                "移动",
                "旋转",
                "缩放",
                "全局",
                "挤出",
                "内插",
                "倒角",
                "细分",
                "删除"
            ]
        );
        // 高亮项：编辑模式 / 点 / 移动。
        let active: Vec<&str> = buttons
            .iter()
            .filter(|button| button.active)
            .map(|button| button.label)
            .collect();
        assert_eq!(active, vec!["编辑模式", "点", "移动"]);
        // 所有按钮都在 240 pt 面板内。
        for button in &buttons {
            let [x, _, w, _] = button.rect;
            assert!(x >= 0.0 && x + w <= PANEL_WIDTH_PT);
        }
        assert!(texts
            .iter()
            .any(|text| text.text.contains("选中：2 点 / 0 边 / 0 面")));
    }

    #[test]
    fn panel_buttons_form_three_column_grid_with_padded_tail_rows() {
        let col_w = (PANEL_WIDTH_PT - 2.0 * PAD_X - 2.0 * BTN_GAP) / 3.0;
        let edit_state = PanelState {
            mode: EditorMode::Edit,
            element: ElementMode::Vertex,
            tool: EditTool::Move,
            ..PanelState::default()
        };
        let (buttons, texts) = layout_panel(&edit_state);
        // 所有按钮等宽等高、都落在 240 pt 面板内。
        for button in &buttons {
            assert_eq!(button.rect[2], col_w);
            assert_eq!(button.rect[3], BTN_H);
            assert!(button.rect[0] >= PAD_X && button.rect[0] + button.rect[2] <= PANEL_WIDTH_PT);
        }
        let rect_of = |label: &str| {
            buttons
                .iter()
                .find(|button| button.label == label)
                .unwrap_or_else(|| panic!("缺少「{label}」按钮"))
                .rect
        };
        let col_x = |col: f32| PAD_X + col * (col_w + BTN_GAP);

        // 模式（2 个）：一排两个，第 3 列空位不生成按钮。
        let mode_y = rect_of("物体模式")[1];
        assert_eq!(rect_of("物体模式"), [col_x(0.0), mode_y, col_w, BTN_H]);
        assert_eq!(rect_of("编辑模式"), [col_x(1.0), mode_y, col_w, BTN_H]);

        // 选择（3 个）：一排三个。
        let element_y = rect_of("点")[1];
        assert_eq!(rect_of("线"), [col_x(1.0), element_y, col_w, BTN_H]);
        assert_eq!(rect_of("面"), [col_x(2.0), element_y, col_w, BTN_H]);

        // 工具（4 个）：第 1 行 3 个，第 2 行「缩放」回第 1 列，行距 BTN_H + BTN_GAP。
        let tool_y = rect_of("选择")[1];
        assert_eq!(rect_of("移动")[1], tool_y);
        assert_eq!(rect_of("旋转")[1], tool_y);
        assert_eq!(
            rect_of("缩放"),
            [col_x(0.0), tool_y + BTN_H + BTN_GAP, col_w, BTN_H]
        );

        // 操作（5 个）：第 1 行 3 个，第 2 行 2 个（细分 / 删除）；不足 3 个也按满行推进，
        // 信息行落在满两行之后（+ 栏间距 8 pt）。
        let op_y = rect_of("挤出")[1];
        assert_eq!(rect_of("内插")[1], op_y);
        assert_eq!(rect_of("倒角")[1], op_y);
        assert_eq!(
            rect_of("细分"),
            [col_x(0.0), op_y + BTN_H + BTN_GAP, col_w, BTN_H]
        );
        assert_eq!(
            rect_of("删除"),
            [col_x(1.0), op_y + BTN_H + BTN_GAP, col_w, BTN_H]
        );
        let info_y = texts
            .iter()
            .find(|text| text.text.starts_with("选中："))
            .expect("编辑模式有选中信息行")
            .pos[1];
        assert_eq!(info_y, op_y + 2.0 * (BTN_H + BTN_GAP) + 8.0);

        // 物体模式：变换（3 个）一排三个。
        let object_state = PanelState {
            mode: EditorMode::Object,
            tool: EditTool::Move,
            ..PanelState::default()
        };
        let (object_buttons, _) = layout_panel(&object_state);
        let row: Vec<[f32; 4]> = ["移动", "旋转", "缩放"]
            .iter()
            .map(|label| {
                object_buttons
                    .iter()
                    .find(|button| button.label == *label)
                    .expect("物体模式有变换三按钮")
                    .rect
            })
            .collect();
        assert_eq!(row[0], [col_x(0.0), row[0][1], col_w, BTN_H]);
        assert_eq!(row[1], [col_x(1.0), row[0][1], col_w, BTN_H]);
        assert_eq!(row[2], [col_x(2.0), row[0][1], col_w, BTN_H]);
    }

    #[test]
    fn panel_paint_records_buttons_and_hits_in_logical_points() {
        let mut panel = EditorPanel::with_font(geom23_text::tests_support::tiny_font());
        let desc = geom23_image::buffer::ImageDesc::new(
            Extent2D {
                width: 800,
                height: 600,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        );
        let mut target = ImageBuffer::new(desc);
        let state = PanelState {
            mode: EditorMode::Object,
            tool: EditTool::Move,
            orientation: TransformOrientation::Global,
            entity: Some("Cube".to_owned()),
            vertices: 8,
            faces: 6,
            ..PanelState::default()
        };
        panel.paint(&mut target, &state);
        assert!(
            panel.buttons().len() == 6,
            "物体模式：模式 2 + 变换 3 + 坐标系 1"
        );
        let edit_button = panel
            .buttons()
            .iter()
            .find(|button| button.label == "编辑模式")
            .expect("有编辑模式按钮");
        let [x, y, w, h] = edit_button.rect;
        let center = [f64::from(x + w * 0.5), f64::from(y + h * 0.5)];
        assert_eq!(
            panel.action_at(center),
            Some(PanelAction::SetMode(EditorMode::Edit))
        );
        // 「模式」一排只有两个按钮：第三列空位不命中（但仍在面板内）。
        assert_eq!(
            panel.action_at([200.0, center[1]]).is_none(),
            true,
            "空位不命中按钮"
        );
        // 物体模式的「移动」在变换栏第 1 列，点左右两侧都命中。
        let move_button = panel
            .buttons()
            .iter()
            .find(|button| button.label == "移动")
            .expect("有移动按钮");
        let [mx, my, mw, mh] = move_button.rect;
        assert_eq!(
            panel.action_at([f64::from(mx + mw * 0.5), f64::from(my + mh * 0.5)]),
            Some(PanelAction::SetTool(EditTool::Move))
        );
        assert_eq!(
            panel.action_at([239.0, 10.0]).is_none(),
            true,
            "面板空白处不命中按钮"
        );
        // 底板确实落到了像素上（左上角不再全 0）。
        let pixel = target.pixel(4, 4).expect("像素存在");
        assert!(pixel.iter().any(|v| *v > 0.0));
    }
}
