// 代码风格鸿蒙化
// USD 未涉及：数据绘图运行时只做窗口消息泵、输入、图表光栅化与上屏，不碰 USD 场景。
//! 数据绘图运行时：把 [`ChartShow`] 声明跑成一扇可交互窗口。
//!
//! 每帧：消息泵 → 抽干输入（`1..=9` / `[` `]` 切案例；`空格` / `←` `→` 轮换当前案例视图；`E` 导出当前 SVG；
//! `Esc` 关窗；滚轮以指针为锚缩放当前二维面板；按住拖动平移当前二维面板；点击图例色块显示 / 隐藏曲线；
//! 三维曲线面板按住拖动旋转；指针位置留给读数）→ 取客户区物理像素尺寸（最小化 0 尺寸时跳帧让出 CPU）→
//! 图表按客户区 `render_sized`（尺寸 / 案例 / 视图 / 交互状态变了才重排重画；缩放 / 平移 / 图例显隐只改
//! 声明副本，原声明不变）→ 底部 28 px 状态条 → 启用读数的视图叠加「引导线 + 圆点 + `(x, y)`」→ `PresentBridge`
//! 上屏；`GEOM23_FRAMES` 到数 / `Esc` / 窗口 × 退出，`GEOM23_SNAPSHOT` 落最后一帧 PNG。
//!
//! 声明 `.export(目录)` 时开窗后把全部视图导出成 SVG（`Chart::to_svg`，落盘走 `SandboxFs`）。

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use geom23_contracts::base::{Extent2D, Point2D};
use geom23_contracts::fs::FileSystem;
use geom23_contracts::input::{InputSource, KeyState, PointerKind};
use geom23_contracts::surface::SurfaceProvider;
use geom23_contracts::viz::{ScaleKind, ScaleMap};
use geom23_image::blend::fill_rect_px;
use geom23_image::buffer::{ImageBuffer, ImageDesc};
use geom23_image::layout::ChannelLayout;
use geom23_image::mode::BitDepth;
use geom23_platform::backend::PumpStatus;
use geom23_platform::event_queue::{EventCollector, QuietWindowEvents};
use geom23_platform::fs::SandboxFs;
use geom23_platform::windows::WindowsHost;
use geom23_plot::{
    srgb_hex, Axis, Chart, ChartScene, Color4, DataReadout, LineStyle, Rect2D, SeriesBinding,
    Shape, TextAnchor, TextBaseline,
};

use crate::app::Frame;
use crate::charts::composite::{
    self, CompositeHit, CompositeRender, DEFAULT_PITCH, DEFAULT_YAW, DRAG_RADIANS_PER_PIXEL,
    PITCH_LIMIT,
};
use crate::charts::decl::{
    ChartShow, ChartView, ChartViewContent, CompositeFigure, CompositePanel,
};
use crate::charts::paint::{paint_scene, paint_shape, TextPainter};
use crate::charts::{emit_step, step_log_enabled};
use crate::error::StudioError;
use crate::present_bridge::PresentBridge;

const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_E: u32 = 0x45;
const VK_LEFT_BRACKET: u32 = 0xDB;
const VK_RIGHT_BRACKET: u32 = 0xDD;
/// 底部状态条高度（物理像素）。
const HUD_HEIGHT: u32 = 28;
/// 导出目录里的耗时日志文件名（纯文本：每个案例 / 视图的导出耗时，单位 ms）。
pub(crate) const EXPORT_LOG_NAME: &str = "charts_export_log.txt";
/// 读数容差（物理像素）。
const READOUT_TOLERANCE_PX: f64 = 24.0;
/// 读数圆点半径（物理像素）。
const READOUT_MARKER_RADIUS: f64 = 4.5;
/// 读数文字离锚点的偏移（物理像素）。
const READOUT_LABEL_GAP: f64 = 8.0;
/// 读数文字字号（物理像素）。
const READOUT_FONT_SIZE: f32 = 12.0;

/// 单个二维面板的交互状态：缩放 / 平移后的数据域 + 图例隐藏的系列（声明本身不改）。
#[derive(Clone, Debug, Default)]
struct PanelState {
    /// 覆盖横轴数据域（`None` = 用声明 / 自动域）。
    x_domain: Option<(f64, f64)>,
    /// 覆盖左纵轴数据域。
    y_domain: Option<(f64, f64)>,
    /// 覆盖右纵轴数据域（双纵轴面板）。
    y_right_domain: Option<(f64, f64)>,
    /// 逐系列「已隐藏」开关（按原始系列序号；长度不足按可见处理）。
    hidden: Vec<bool>,
}

/// 一个视图的交互状态（面板与视图里的二维面板一一对应；单图视图只有 1 项）。
#[derive(Clone, Debug, Default)]
struct ViewState {
    panels: Vec<PanelState>,
}

/// 指针是否落在矩形内（像素坐标）。
fn pointer_in_rect(rect: Rect2D, pointer: (f64, f64)) -> bool {
    pointer.0 >= rect.x
        && pointer.0 <= rect.x + rect.width
        && pointer.1 >= rect.y
        && pointer.1 <= rect.y + rect.height
}

/// 未被图例隐藏的原始系列序号（按原顺序）。
fn visible_order(hidden: &[bool], total: usize) -> Vec<usize> {
    (0..total)
        .filter(|index| !hidden.get(*index).copied().unwrap_or(false))
        .collect()
}

/// 把面板交互状态套到声明图表上重建一张 `Chart`（声明不变，交互可撤销）。
///
/// - 数据域：`x_domain` / `y_domain` / `y_right_domain` 有值就覆盖对应轴（不再自动求并）；
/// - 图例隐藏：把已隐藏系列滤掉；留下来的系列按**原始序号**把调色板颜色固定写进 `spec.color`，
///   隐藏别的系列时颜色不串位；全被隐藏时退回原图（交互层已保证至少留一条可见）。
fn apply_panel_state(base: &Chart, state: &PanelState) -> Chart {
    let options = base.options().clone();
    let theme = &options.theme;
    let mut x_spec = base.x_spec().clone();
    if let Some((lo, hi)) = state.x_domain {
        x_spec = x_spec.domain(lo, hi);
    }
    let mut y_spec = base.y_spec().clone();
    if let Some((lo, hi)) = state.y_domain {
        y_spec = y_spec.domain(lo, hi);
    }
    let right_spec = base.y_right_spec().map(|spec| {
        let mut spec = spec.clone();
        if let Some((lo, hi)) = state.y_right_domain {
            spec = spec.domain(lo, hi);
        }
        spec
    });
    let mut series: Vec<SeriesBinding> = Vec::new();
    for (index, binding) in base.series().iter().enumerate() {
        if state.hidden.get(index).copied().unwrap_or(false) {
            continue;
        }
        let mut binding = binding.clone();
        if binding.spec.color.is_none() {
            binding.spec.color = Some(theme.series_color(index));
        }
        series.push(binding);
    }
    if series.is_empty() {
        return base.clone();
    }
    let built = match right_spec {
        Some(right) => Chart::build_dual(options, x_spec, y_spec, right, series),
        None => Chart::build(options, x_spec, y_spec, series),
    };
    match built {
        Ok(mut chart) => {
            for annotation in base.annotations() {
                chart = chart.annotate(annotation.clone());
            }
            chart
        }
        Err(_) => base.clone(),
    }
}

/// 把视图交互状态套到综合图声明上（二维面板逐张重建图表；三维曲线面板原样保留）。
fn apply_figure_state(figure: &CompositeFigure, state: &ViewState) -> CompositeFigure {
    let mut active = figure.clone();
    for (index, panel) in active.panels.iter_mut().enumerate() {
        if let CompositePanel::Chart { chart, .. } = panel {
            let panel_state = state.panels.get(index).cloned().unwrap_or_default();
            *chart = apply_panel_state(chart, &panel_state);
        }
    }
    active
}

/// 图表窗口运行时（引擎内部；案例侧看不到）。
pub(crate) struct ChartsRuntime {
    host: WindowsHost,
    events: QuietWindowEvents,
    input: EventCollector,
    /// 窗口标题（写入导出日志抬头）。
    window_title: String,
    show: ChartShow,
    text: TextPainter,
    present: PresentBridge,
    /// 上屏乒乓换回的下一帧可写缓冲。
    frame_canvas: Option<ImageBuffer>,
    /// 当前视图的底图（图表 + 状态条），只在案例 / 视图 / 尺寸变化时重画。
    base: Option<ImageBuffer>,
    /// `base` 对应的键：`(案例下标, 视图下标, 宽, 高)`。
    base_key: Option<(usize, usize, u32, u32)>,
    /// 当前视图的图表场景（读数反查 / 锚点用；单图视图）。
    scene: Option<ChartScene>,
    /// 当前视图为综合图时的渲染缓存（尺寸 / 旋转 / 视图变了重画）。
    composite: Option<CompositeRender>,
    /// 三维面板朝向：偏航（绕 z 轴）与俯仰（绕水平轴），弧度。
    yaw: f32,
    pitch: f32,
    /// 三维面板鼠标拖动起点（物理像素）；`None` 表示没在拖。
    drag3d: Option<(f64, f64)>,
    /// 二维面板拖动平移：面板下标 + 上一次物理指针位置；`None` 表示没在拖。
    drag2d: Option<(usize, (f64, f64))>,
    /// 每个案例 / 每个视图的交互状态（与 `show.cases[..].views` 对齐）。
    view_states: Vec<Vec<ViewState>>,
    /// 当前窗口里生效的单图图表（套过缩放 / 平移 / 图例隐藏；读数与缩放用它）。
    active_chart: Option<Chart>,
    /// 当前窗口里生效的综合图（套过交互状态；命中测试 / 读数 / 导出用它）。
    active_figure: Option<CompositeFigure>,
    case_index: usize,
    view_index: usize,
    /// 最近一次指针位置（逻辑 pt，来自平台输入事件）。
    pointer: Option<(f64, f64)>,
    /// `.export(目录)` 声明的 SVG 输出目录。
    export_dir: Option<String>,
    snapshot: Option<PathBuf>,
    last_image: Option<ImageBuffer>,
    frame_limit: Option<u64>,
    tick_index: u64,
    started: Instant,
    close: bool,
    finished: bool,
    width: u32,
    height: u32,
    /// 上一帧的像素密度（逻辑 pt → 物理 px；首帧默认 1.0）。
    scale: f32,
    /// 是否逐帧向 stderr 打原始步骤耗时行（`GEOM23_STEP_LOG=1`，交 `05_step_log` 聚合）。
    step_log: bool,
    /// 可选帧标记（`GEOM23_FRAME_PORT=<端口>`）：每帧上屏后向 `127.0.0.1:<端口>` 发一个 UDP 数据报，
    /// 交 `04_tools/04_perf_monitor --port <端口>` 统计 FPS / 帧耗时。
    frame_marker: Option<(std::net::UdpSocket, String)>,
    /// `frame_canvas` 当前内容是否已经是底图的干净拷贝：双缓冲轮转下，连续无叠加的帧
    /// （纯数据绘图窗口的常态）直接复用上上帧交回的同内容缓冲，跳过整幅 57 MB 拷贝。
    canvas_clean: bool,
    /// 上一次交给上屏器的缓冲在交出时是否被读数叠加改脏；它换回来时决定 `canvas_clean`。
    in_flight_dirty: bool,
    /// 三维面板拖动旋转后只局部重画那一格（`composite::refresh_curve3d`），不等同于整幅底图作废。
    curve_dirty: bool,
}

/// 底部状态条高度（物理像素）：28 逻辑 pt × 像素密度。
fn hud_height(scale: f32) -> u32 {
    (f64::from(HUD_HEIGHT) * f64::from(scale)).round().max(1.0) as u32
}

impl ChartsRuntime {
    /// 建运行时：校验声明 → 建字体落笔器 → 读环境变量 → 若声明了导出目录则先把全部视图导出 SVG。
    pub(crate) fn new(
        host: WindowsHost,
        window_title: impl Into<String>,
        show: ChartShow,
        export_dir: Option<String>,
    ) -> Result<Self, StudioError> {
        show.validate().map_err(StudioError::new)?;
        let text = TextPainter::new()?;
        let frame_limit = env_u64("GEOM23_FRAMES")?;
        let snapshot = env_path("GEOM23_SNAPSHOT");
        // 可选：GEOM23_CHART_CASE=7 直接从第 7 个案例（综合图）起播（1 起算；越界忽略）。
        let initial_case = std::env::var("GEOM23_CHART_CASE")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|number| *number >= 1 && *number <= show.cases.len())
            .map(|number| number - 1)
            .unwrap_or(0);
        let view_states: Vec<Vec<ViewState>> = show
            .cases
            .iter()
            .map(|case| vec![ViewState::default(); case.views.len()])
            .collect();
        let mut runtime = Self {
            host,
            events: QuietWindowEvents,
            input: EventCollector::default(),
            window_title: window_title.into(),
            show,
            text,
            present: PresentBridge::new(),
            frame_canvas: None,
            base: None,
            base_key: None,
            scene: None,
            composite: None,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            drag3d: None,
            drag2d: None,
            view_states,
            active_chart: None,
            active_figure: None,
            case_index: initial_case,
            view_index: 0,
            pointer: None,
            export_dir,
            snapshot,
            last_image: None,
            frame_limit,
            tick_index: 0,
            started: Instant::now(),
            close: false,
            finished: false,
            width: 0,
            height: 0,
            scale: 1.0,
            step_log: step_log_enabled(),
            frame_marker: env_frame_marker()?,
            canvas_clean: false,
            in_flight_dirty: true,
            curve_dirty: false,
        };
        let list = runtime
            .show
            .cases
            .iter()
            .enumerate()
            .map(|(index, case)| {
                format!("{} {}（{} 视图）", index + 1, case.name, case.views.len())
            })
            .collect::<Vec<_>>()
            .join(" / ");
        println!(
            "[geom23_studio] 数据绘图：{} 个案例 / {} 个视图；{}",
            runtime.show.cases.len(),
            runtime
                .show
                .cases
                .iter()
                .map(|case| case.views.len())
                .sum::<usize>(),
            list
        );
        println!(
            "  交互：1-9 / [ ] 切换案例；空格 或 ← → 轮换视图；滚轮缩放当前坐标区；拖动平移当前坐标区；点击图例显示/隐藏曲线；鼠标悬停读数；三维面板按住拖动旋转；E 导出当前视图（SVG，综合图另加 PNG）；Esc 或 × 退出（GEOM23_FRAMES=N 画满 N 帧自动关窗）"
        );
        if let Some(directory) = runtime.export_dir.clone() {
            let count = export_show(
                &runtime.show,
                &directory,
                &runtime.window_title,
                &mut runtime.text,
            )?;
            println!("  SVG 导出：{directory}（{count} 份）");
        }
        Ok(runtime)
    }

    /// 跑一帧；返回 `true` 表示该关窗。
    pub(crate) fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        self.close = false;
        let mark = Instant::now();
        // ① 消息泵 + 抽干输入 + 客户区物理像素尺寸
        if self.host.pump(&mut self.events) == PumpStatus::Quit {
            self.close = true;
        }
        self.input.clear();
        self.host.drain(&mut self.input);
        let lease = self.host.acquire();
        let extent = lease.extent;
        let width = extent.width.max(1);
        let height = extent.height.max(1);
        let scale = if lease.dpi.is_finite() && lease.dpi > 0.0 {
            lease.dpi
        } else {
            1.0
        };
        self.width = width;
        self.height = height;
        self.scale = scale;
        emit_step("charts.pump", mark.elapsed().as_secs_f64() * 1e3);
        // 窗口最小化（extent 归零 → 1×1）或销毁过程中（pump 已返回 Quit）：不能按 1×1 重排图表
        // （综合图会因格宽 ≤ 0 报错）；销毁时直接收尾（落快照 / 摘要），最小化时跳过本帧。
        if width <= 1 || height <= 1 {
            if self.close {
                self.finish();
                return Ok(true);
            }
            // 最小化：跳过本帧渲染，但照常计帧并小睡让出 CPU（否则空转，且 GEOM23_FRAMES 永远到不了）。
            self.tick_index += 1;
            let close = self
                .frame_limit
                .is_some_and(|limit| self.tick_index >= limit);
            if close {
                self.finish();
            } else {
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            return Ok(close);
        }

        let mark = Instant::now();
        let mut export_requested = false;
        let pressed: Vec<u32> = self
            .input
            .keys
            .iter()
            .filter(|key| key.state == KeyState::Pressed)
            .map(|key| key.key.0)
            .collect();
        for vk in pressed {
            match vk {
                VK_ESCAPE => self.close = true,
                VK_SPACE | VK_RIGHT => self.cycle_view(true),
                VK_LEFT => self.cycle_view(false),
                VK_LEFT_BRACKET => {
                    if self.case_index > 0 {
                        self.select_case(self.case_index - 1);
                    }
                }
                VK_RIGHT_BRACKET => {
                    let last = self.show.cases.len() - 1;
                    if self.case_index < last {
                        self.select_case(self.case_index + 1);
                    }
                }
                0x31..=0x39 => self.select_case((vk - 0x31) as usize),
                VK_E => export_requested = true,
                _ => {}
            }
        }
        let composite_view = matches!(
            self.show.cases[self.case_index].views[self.view_index].content,
            ChartViewContent::Composite(_)
        );
        let curve_rect = if composite_view {
            self.composite
                .as_ref()
                .and_then(|render| render.curve_panel)
                .and_then(|index| {
                    self.composite
                        .as_ref()
                        .map(|render| render.panels[index].rect)
                })
        } else {
            None
        };
        let pointers = std::mem::take(&mut self.input.pointers);
        for pointer in &pointers {
            self.pointer = Some((pointer.pos.x, pointer.pos.y));
            let physical = (
                pointer.pos.x * f64::from(scale),
                pointer.pos.y * f64::from(scale),
            );
            match pointer.kind {
                PointerKind::Wheel => {
                    let delta = pointer.wheel_delta.y;
                    if delta.is_finite() && delta.abs() > f64::EPSILON {
                        if let Some(panel_index) = self.panel_at(physical) {
                            self.zoom_panel(panel_index, physical, delta);
                        }
                    }
                }
                PointerKind::Down => {
                    // ① 点在图例色块上 → 显示 / 隐藏该系列曲线（至少保留一条可见）。
                    if self.toggle_legend_at(physical) {
                        continue;
                    }
                    // ② 三维曲线面板按住拖动 → 旋转。
                    if let Some(rect) = curve_rect {
                        if pointer_in_rect(rect, physical) {
                            self.drag3d = Some(physical);
                            continue;
                        }
                    }
                    // ③ 二维面板绘图区内按住拖动 → 平移当前坐标区。
                    if let Some(panel_index) = self.panel_at(physical) {
                        if self.panel_plot_contains(panel_index, physical) {
                            self.drag2d = Some((panel_index, physical));
                        }
                    }
                }
                PointerKind::Move => {
                    if let Some((last_x, last_y)) = self.drag3d {
                        let dx = (physical.0 - last_x) as f32;
                        let dy = (physical.1 - last_y) as f32;
                        if dx != 0.0 || dy != 0.0 {
                            self.yaw += dx * DRAG_RADIANS_PER_PIXEL;
                            self.pitch = (self.pitch + dy * DRAG_RADIANS_PER_PIXEL)
                                .clamp(-PITCH_LIMIT, PITCH_LIMIT);
                            self.drag3d = Some(physical);
                            // 只标记三维格需要重画：其余五个二维面板与 HUD 保持原样，不整幅重排重画。
                            self.curve_dirty = true;
                        }
                    } else if let Some((panel_index, last)) = self.drag2d {
                        if physical != last {
                            self.pan_panel(panel_index, last, physical);
                            self.drag2d = Some((panel_index, physical));
                        }
                    }
                }
                PointerKind::Up | PointerKind::Cancel => {
                    self.drag3d = None;
                    self.drag2d = None;
                }
            }
        }
        emit_step("charts.input", mark.elapsed().as_secs_f64() * 1e3);
        if export_requested {
            let mark = Instant::now();
            self.export_current()?;
            emit_step("charts.export", mark.elapsed().as_secs_f64() * 1e3);
        }

        // ② 自适应重排（按当前案例 / 视图 / 尺寸 / 三维旋转角）
        let mark = Instant::now();
        self.ensure_base(width, height, scale)?;
        emit_step("charts.base", mark.elapsed().as_secs_f64() * 1e3);

        // ③ 合成到上屏缓冲：底图拷贝（双缓冲里已是干净底图时跳过）+ 读数叠加
        let mark = Instant::now();
        let mut canvas = match self.frame_canvas.take() {
            Some(buffer) if buffer.width() == width && buffer.height() == height => buffer,
            _ => {
                self.canvas_clean = false;
                ImageBuffer::new(ImageDesc::new(
                    Extent2D { width, height },
                    ChannelLayout::Rgba,
                    BitDepth::F32,
                ))
            }
        };
        if !self.canvas_clean {
            if let Some(base) = &self.base {
                canvas.data_mut().copy_from_slice(base.data());
            }
            self.canvas_clean = true;
        }
        emit_step("charts.copy", mark.elapsed().as_secs_f64() * 1e3);
        let mark = Instant::now();
        let mut overlay_painted = false;
        let tolerance = READOUT_TOLERANCE_PX * f64::from(scale.max(1.0));
        if composite_view {
            if self.drag3d.is_none() {
                if let Some((px, py)) = self
                    .pointer
                    .map(|(x, y)| (x * f64::from(scale), y * f64::from(scale)))
                {
                    let hit = {
                        let view = &self.show.cases[self.case_index].views[self.view_index];
                        let declared = match &view.content {
                            ChartViewContent::Composite(figure) => Some(figure),
                            ChartViewContent::Chart(_) => None,
                        };
                        // 命中测试用套过交互状态的生效综合图（缩放 / 图例隐藏后锚点与读数一致）。
                        let figure = self.active_figure.as_ref().or(declared);
                        self.composite.as_ref().and_then(|render| {
                            figure.and_then(|figure| {
                                composite::hit_test(render, figure, (px, py), tolerance)
                            })
                        })
                    };
                    if let Some(hit) = &hit {
                        if let Some(render) = self.composite.as_ref() {
                            paint_composite_hit(&mut canvas, &mut self.text, render, hit)?;
                            overlay_painted = true;
                        }
                    }
                }
            }
        } else {
            let readout = self.current_readout(scale, tolerance);
            if let Some(readout) = &readout {
                let view = &self.show.cases[self.case_index].views[self.view_index];
                let chart = view.chart().expect("单图视图必有图表");
                let scene = self.scene.as_ref().expect("ensure_base 已备好场景");
                paint_readout(&mut canvas, &mut self.text, chart, scene, readout)?;
                overlay_painted = true;
            }
        }
        emit_step("charts.overlay", mark.elapsed().as_secs_f64() * 1e3);
        let mark = Instant::now();
        if self.snapshot.is_some() {
            self.last_image = Some(canvas.clone());
        }
        if overlay_painted {
            self.canvas_clean = false;
        }
        // 交出去的缓冲若已脏（被叠加改过），它以后换回来时不能当干净底图复用。
        let handed_dirty = !self.canvas_clean;
        let next = self.present.load_frame(extent, canvas.into_data())?;
        self.frame_canvas = Some(next);
        // 换回来的是上上帧交出的缓冲：它的干净与否就是那时记下的 `in_flight_dirty`。
        self.canvas_clean = !self.in_flight_dirty;
        self.in_flight_dirty = handed_dirty;
        self.present.present(&mut self.host)?;
        emit_step("charts.present", mark.elapsed().as_secs_f64() * 1e3);
        // 可选帧标记：一个数据报 = 一帧，供 `04_tools/04_perf_monitor --port` 统计 FPS / 帧耗时。
        if let Some((socket, target)) = &self.frame_marker {
            let _ = socket.send_to(b"f", target);
        }

        // ④ 帧簿记与收尾
        self.tick_index += 1;
        frame.record(
            self.tick_index,
            self.started.elapsed().as_secs_f64(),
            0.0,
            width,
            height,
        );
        let close = self.close
            || self
                .frame_limit
                .is_some_and(|limit| self.tick_index >= limit);
        if close {
            self.finish();
        }
        Ok(close)
    }

    /// 切案例（越界忽略；切了就把视图拉回第 1 个、三维朝向复位并作废底图）。
    fn select_case(&mut self, index: usize) {
        if index >= self.show.cases.len() || index == self.case_index {
            return;
        }
        self.case_index = index;
        self.view_index = 0;
        self.reset_rotation();
        self.invalidate();
        let case = &self.show.cases[index];
        println!(
            "[charts] 案例 {}：{} · 视图 1/{}：{}",
            index + 1,
            case.name,
            case.views.len(),
            case.views[0].name
        );
    }

    /// 轮换当前案例的视图（只有 1 个视图时不动）。
    fn cycle_view(&mut self, forward: bool) {
        let count = self.show.cases[self.case_index].views.len();
        if count <= 1 {
            return;
        }
        self.view_index = if forward {
            (self.view_index + 1) % count
        } else {
            (self.view_index + count - 1) % count
        };
        self.reset_rotation();
        self.invalidate();
        let case = &self.show.cases[self.case_index];
        println!(
            "[charts] 视图 {}/{}：{}",
            self.view_index + 1,
            count,
            case.views[self.view_index].name
        );
    }

    fn invalidate(&mut self) {
        self.base_key = None;
        self.scene = None;
        self.composite = None;
        self.drag3d = None;
        self.drag2d = None;
        self.curve_dirty = false;
    }

    /// 三维拖动后的局部刷新：只重画当前综合图的三维面板格子到已有底图上。
    /// 返回 `false` 表示前提不满足（无综合图 / 底色半透明），调用方应回退整幅重建。
    fn refresh_curve_layer(&mut self) -> Result<bool, StudioError> {
        let yaw = self.yaw;
        let pitch = self.pitch;
        let (Some(base), Some(render), Some(figure)) = (
            self.base.as_mut(),
            self.composite.as_mut(),
            self.active_figure.as_ref(),
        ) else {
            return Ok(false);
        };
        composite::refresh_curve3d(figure, render, base, yaw, pitch, &mut self.text)
    }

    /// 当前视图的二维面板数（单图 = 1，综合图 = 面板总数）。
    fn panel_count(&self) -> usize {
        match &self.show.cases[self.case_index].views[self.view_index].content {
            ChartViewContent::Chart(_) => 1,
            ChartViewContent::Composite(figure) => figure.panels.len(),
        }
    }

    /// 当前视图里某面板的交互状态（长度不足自动补齐）。
    fn panel_state_mut(&mut self, panel_index: usize) -> &mut PanelState {
        let panels = self.panel_count();
        let states = &mut self.view_states[self.case_index][self.view_index];
        if states.panels.len() < panels {
            states.panels.resize_with(panels, PanelState::default);
        }
        &mut states.panels[panel_index]
    }

    /// 物理指针点中的二维面板下标（综合图按面板格子矩形；单图视图整块图表区；三维面板 / 画布外返回 `None`）。
    fn panel_at(&self, physical: (f64, f64)) -> Option<usize> {
        match &self.show.cases[self.case_index].views[self.view_index].content {
            ChartViewContent::Chart(_) => {
                let chart_height = f64::from(self.height.saturating_sub(hud_height(self.scale)));
                (physical.0 >= 0.0
                    && physical.1 >= 0.0
                    && physical.0 <= f64::from(self.width)
                    && physical.1 < chart_height)
                    .then_some(0)
            }
            ChartViewContent::Composite(_) => {
                let render = self.composite.as_ref()?;
                render.panels.iter().position(|panel| {
                    panel.chart.is_some() && pointer_in_rect(panel.rect, physical)
                })
            }
        }
    }

    /// 某二维面板当前生效的（图表，场景）。
    fn active_panel(&self, panel_index: usize) -> Option<(&Chart, &ChartScene)> {
        match &self.show.cases[self.case_index].views[self.view_index].content {
            ChartViewContent::Chart(_) => Some((self.active_chart.as_ref()?, self.scene.as_ref()?)),
            ChartViewContent::Composite(_) => {
                let panel = self.composite.as_ref()?.panels.get(panel_index)?;
                Some((panel.chart.as_ref()?, panel.scene.as_ref()?))
            }
        }
    }

    /// 物理指针是否落在某二维面板的绘图区（`plot_area`）内。
    ///
    /// 综合图里的面板场景已 `translated(rect.x, rect.y)` 平移进窗口物理坐标系（`plot_area` / 图例色块 /
    /// 轴像素域都带格子原点偏移），因此和单图一样直接用窗口物理坐标判断，不再减格子原点。
    fn panel_plot_contains(&self, panel_index: usize, physical: (f64, f64)) -> bool {
        self.active_panel(panel_index)
            .is_some_and(|(_, scene)| pointer_in_rect(scene.plot_area, physical))
    }

    /// 指针点在某二维面板的图例色块上 → 切换该系列显隐；返回是否点中图例（至少保留一条可见系列）。
    fn toggle_legend_at(&mut self, physical: (f64, f64)) -> bool {
        let Some(panel_index) = self.panel_at(physical) else {
            return false;
        };
        let base_total = {
            let view = &self.show.cases[self.case_index].views[self.view_index];
            match &view.content {
                ChartViewContent::Chart(chart) => chart.series().len(),
                ChartViewContent::Composite(figure) => match figure.panels.get(panel_index) {
                    Some(CompositePanel::Chart { chart, .. }) => chart.series().len(),
                    _ => return false,
                },
            }
        };
        let hit_active = {
            let Some((_, scene)) = self.active_panel(panel_index) else {
                return false;
            };
            scene
                .legend
                .iter()
                .find(|entry| pointer_in_rect(entry.swatch, physical))
                .map(|entry| entry.series_index)
        };
        let Some(active_index) = hit_active else {
            return false;
        };
        let hidden = self.view_states[self.case_index][self.view_index]
            .panels
            .get(panel_index)
            .map(|state| state.hidden.clone())
            .unwrap_or_default();
        let order = visible_order(&hidden, base_total);
        let Some(&base_index) = order.get(active_index) else {
            return false;
        };
        // 最后一条可见系列不允许隐藏（图表至少要有一条系列）。
        if order.len() <= 1 {
            return true;
        }
        let state = self.panel_state_mut(panel_index);
        if state.hidden.len() < base_total {
            state.hidden.resize(base_total, false);
        }
        state.hidden[base_index] = !state.hidden[base_index];
        self.base_key = None;
        true
    }

    /// 滚轮缩放当前二维面板：以指针所在数据位置为中心，按滚轮增量收放各连续轴的可见数据域。
    ///
    /// `delta > 0`（向上滚）放大；分带 / 点轴不缩放；双纵轴面板左右纵轴同步缩放。
    fn zoom_panel(&mut self, panel_index: usize, physical: (f64, f64), delta: f64) {
        let factor = 0.85_f64.powf(delta.clamp(-12.0, 12.0));
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let Some((_, scene)) = self.active_panel(panel_index) else {
            return;
        };
        let x_axis = (scene.x_axis.kind, scene.x_axis.domain);
        let y_axis = (scene.y_axis.kind, scene.y_axis.domain);
        let right_axis = scene
            .y_right_axis
            .as_ref()
            .map(|axis| (axis.kind, axis.domain));
        let right_cursor = scene
            .y_right_axis
            .as_ref()
            .map(|axis| axis.scale.invert(physical.1));
        // 综合图面板场景已平移到窗口物理坐标（见 `panel_plot_contains`），这里直接用物理指针。
        let Some(cursor) = scene.value_at(physical) else {
            return;
        };
        let zoom_range = |kind: ScaleKind, domain: (f64, f64), center: f64| -> Option<(f64, f64)> {
            if matches!(kind, ScaleKind::Band | ScaleKind::Point) {
                return None;
            }
            if matches!(kind, ScaleKind::Log) && center <= 0.0 {
                return None;
            }
            let (lo, hi) = domain;
            let next_lo = center - (center - lo) * factor;
            let next_hi = center + (hi - center) * factor;
            (next_lo.is_finite()
                && next_hi.is_finite()
                && next_hi > next_lo
                && (!matches!(kind, ScaleKind::Log) || next_lo > 0.0))
                .then_some((next_lo, next_hi))
        };
        let previous = self.view_states[self.case_index][self.view_index]
            .panels
            .get(panel_index)
            .cloned()
            .unwrap_or_default();
        let next_x = zoom_range(x_axis.0, previous.x_domain.unwrap_or(x_axis.1), cursor.x);
        let next_y = zoom_range(y_axis.0, previous.y_domain.unwrap_or(y_axis.1), cursor.y);
        let next_right = right_axis.and_then(|(kind, domain)| {
            let center = right_cursor?;
            zoom_range(kind, previous.y_right_domain.unwrap_or(domain), center)
        });
        if next_x.is_none() && next_y.is_none() && next_right.is_none() {
            return;
        }
        let state = self.panel_state_mut(panel_index);
        if next_x.is_some() {
            state.x_domain = next_x;
        }
        if next_y.is_some() {
            state.y_domain = next_y;
        }
        if next_right.is_some() {
            state.y_right_domain = next_right;
        }
        self.base_key = None;
    }

    /// 拖动平移当前二维面板：把 `from → to` 的物理像素位移换成各连续轴的数据域平移。
    fn pan_panel(&mut self, panel_index: usize, from: (f64, f64), to: (f64, f64)) {
        let Some((_, scene)) = self.active_panel(panel_index) else {
            return;
        };
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let pan_axis = |axis: &Axis, domain: (f64, f64), delta_px: f64| -> Option<(f64, f64)> {
            if delta_px == 0.0 || matches!(axis.kind, ScaleKind::Band | ScaleKind::Point) {
                return None;
            }
            let span_px = axis.range.1 - axis.range.0;
            if span_px.abs() < 1.0e-12 {
                return None;
            }
            let (lo, hi) = domain;
            let (next_lo, next_hi) = match axis.kind {
                ScaleKind::Log => {
                    if lo <= 0.0 || hi <= lo {
                        return None;
                    }
                    let factor = (-delta_px * (hi / lo).ln() / span_px).exp();
                    (lo * factor, hi * factor)
                }
                _ => {
                    let shift = -delta_px * (hi - lo) / span_px;
                    (lo + shift, hi + shift)
                }
            };
            (next_lo.is_finite()
                && next_hi.is_finite()
                && next_hi > next_lo
                && (!matches!(axis.kind, ScaleKind::Log) || next_lo > 0.0))
                .then_some((next_lo, next_hi))
        };
        let previous = self.view_states[self.case_index][self.view_index]
            .panels
            .get(panel_index)
            .cloned()
            .unwrap_or_default();
        let next_x = pan_axis(
            &scene.x_axis,
            previous.x_domain.unwrap_or(scene.x_axis.domain),
            dx,
        );
        let next_y = pan_axis(
            &scene.y_axis,
            previous.y_domain.unwrap_or(scene.y_axis.domain),
            dy,
        );
        let next_right = scene
            .y_right_axis
            .as_ref()
            .and_then(|axis| pan_axis(axis, previous.y_right_domain.unwrap_or(axis.domain), dy));
        if next_x.is_none() && next_y.is_none() && next_right.is_none() {
            return;
        }
        let state = self.panel_state_mut(panel_index);
        if next_x.is_some() {
            state.x_domain = next_x;
        }
        if next_y.is_some() {
            state.y_domain = next_y;
        }
        if next_right.is_some() {
            state.y_right_domain = next_right;
        }
        self.base_key = None;
        self.drag3d = None;
    }

    /// 当前视图套上交互状态后的副本（导出当前视图用：缩放 / 平移 / 图例隐藏一并保留）。
    fn active_view(&self, view: &ChartView) -> ChartView {
        let state = &self.view_states[self.case_index][self.view_index];
        let content = match &view.content {
            ChartViewContent::Chart(chart) => {
                let panel_state = state.panels.first().cloned().unwrap_or_default();
                ChartViewContent::Chart(apply_panel_state(chart, &panel_state))
            }
            ChartViewContent::Composite(figure) => {
                ChartViewContent::Composite(apply_figure_state(figure, state))
            }
        };
        ChartView {
            name: view.name.clone(),
            content,
            file: view.file.clone(),
            readout: view.readout,
        }
    }

    /// 三维朝向复位（切案例 / 切视图时）。
    fn reset_rotation(&mut self) {
        self.yaw = DEFAULT_YAW;
        self.pitch = DEFAULT_PITCH;
        self.drag3d = None;
    }

    /// 按当前案例 / 视图 / 客户区尺寸出底图（图表或综合图 + 底部状态条）；没变化直接复用。
    fn ensure_base(&mut self, width: u32, height: u32, scale: f32) -> Result<(), StudioError> {
        let hud = hud_height(scale);
        let chart_height = height.saturating_sub(hud).max(1);
        let key = (self.case_index, self.view_index, width, chart_height);
        if self.base_key == Some(key) && self.base.is_some() {
            if !self.curve_dirty {
                return Ok(());
            }
            self.curve_dirty = false;
            let mark = Instant::now();
            let refreshed = self.refresh_curve_layer()?;
            emit_step("charts.curve", mark.elapsed().as_secs_f64() * 1e3);
            if refreshed {
                // 只改了三维面板那一格；画布 / 在途缓冲需重新从底图拷一次（下一帧起免拷贝）。
                self.canvas_clean = false;
                self.in_flight_dirty = true;
                return Ok(());
            }
            // 底色半透明等前提不满足：回退整幅重建。
            self.base_key = None;
        }
        // 把当前视图的交互状态（缩放 / 平移 / 图例隐藏）套到声明副本上再出图；声明本身不变。
        let view_state = self.view_states[self.case_index][self.view_index].clone();
        let mut image = ImageBuffer::new(ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        let active_chart = match &self.show.cases[self.case_index].views[self.view_index].content {
            ChartViewContent::Chart(chart) => {
                let panel_state = view_state.panels.first().cloned().unwrap_or_default();
                Some(apply_panel_state(chart, &panel_state))
            }
            ChartViewContent::Composite(_) => None,
        };
        let active_figure = match &self.show.cases[self.case_index].views[self.view_index].content {
            ChartViewContent::Composite(figure) => Some(apply_figure_state(figure, &view_state)),
            ChartViewContent::Chart(_) => None,
        };
        let case_name = self.show.cases[self.case_index].name.clone();
        if let Some(chart) = active_chart {
            let view_name = self.show.cases[self.case_index].views[self.view_index]
                .name
                .clone();
            let scene = chart
                .render_sized(f64::from(width), f64::from(chart_height))
                .map_err(|error| {
                    StudioError::new(format!(
                        "图表「{case_name} / {view_name}」出图失败：{error}"
                    ))
                })?;
            paint_scene(&mut image, &scene, &mut self.text)?;
            self.scene = Some(scene);
            self.composite = None;
            self.active_chart = Some(chart);
            self.active_figure = None;
        } else if let Some(figure) = active_figure {
            let mut render = composite::build_composite(
                &figure,
                width,
                chart_height,
                self.yaw,
                self.pitch,
                &mut self.text,
            )?;
            if let Some(base) = render.base.take() {
                let row_len = width as usize * 4;
                for row in 0..chart_height as usize {
                    let start = row * row_len;
                    image.data_mut()[start..start + row_len]
                        .copy_from_slice(&base.data()[start..start + row_len]);
                }
            }
            self.composite = Some(render);
            self.scene = None;
            self.active_figure = Some(figure);
            self.active_chart = None;
            self.curve_dirty = false;
        }
        let case = &self.show.cases[self.case_index];
        let view = &case.views[self.view_index];
        paint_hud(
            &mut image,
            &mut self.text,
            width,
            height,
            chart_height,
            hud,
            scale,
            case,
            view,
            self.show.cases.len(),
            self.case_index,
            self.view_index,
        )?;
        self.base = Some(image);
        self.base_key = Some(key);
        // 底图重建（切案例 / 改尺寸 / 三维旋转）：画布与在途缓冲里都是旧底图，必须重新拷贝。
        self.canvas_clean = false;
        self.in_flight_dirty = true;
        Ok(())
    }

    /// 单图视图的当前指针读数（启用读数、指针落在图表区域且容差内命中才返回）。
    fn current_readout(&self, scale: f32, tolerance: f64) -> Option<DataReadout> {
        let view = &self.show.cases[self.case_index].views[self.view_index];
        if !view.readout {
            return None;
        }
        // 当前生效的图表（套过缩放 / 平移 / 图例隐藏）；没建好时退回声明图表。
        let chart = self.active_chart.as_ref().or_else(|| view.chart())?;
        let (logical_x, logical_y) = self.pointer?;
        let physical_x = logical_x * f64::from(scale);
        let physical_y = logical_y * f64::from(scale);
        let chart_height = f64::from(self.height.saturating_sub(hud_height(scale)));
        if physical_x < 0.0
            || physical_y < 0.0
            || physical_x > f64::from(self.width)
            || physical_y >= chart_height
        {
            return None;
        }
        let scene = self.scene.as_ref()?;
        chart.read_at(scene, (physical_x, physical_y), tolerance)
    }

    /// `E`：把当前视图导出（单图 → SVG；综合图 → SVG + PNG），并追加一行耗时到日志。
    fn export_current(&mut self) -> Result<(), StudioError> {
        let Some(directory) = self.export_dir.clone() else {
            println!("  [charts] 当前声明没有 .export(目录)，无法导出");
            return Ok(());
        };
        let case_name = self.show.cases[self.case_index].name.clone();
        let view_count = self.show.cases[self.case_index].views.len();
        let view_name = self.show.cases[self.case_index].views[self.view_index]
            .name
            .clone();
        let export = {
            // 导出当前视图的**生效状态**（缩放 / 平移 / 图例隐藏一并保留）；声明本身不变。
            let view = &self.show.cases[self.case_index].views[self.view_index];
            let active = self.active_view(view);
            write_view(
                &directory,
                self.case_index,
                self.view_index,
                &active,
                &mut self.text,
            )?
        };
        let line = format!(
            "[追加导出] 案例 {} {} · 视图 {}/{} {} → {}：{:.3} ms（{} 字节）",
            self.case_index + 1,
            case_name,
            self.view_index + 1,
            view_count,
            view_name,
            export.files_label,
            export.elapsed_ms,
            export.bytes
        );
        let log_path = append_export_log(&directory, &self.window_title, &line)?;
        println!(
            "  [charts] 已导出当前视图：{}（{:.3} ms）；日志：{log_path}",
            export.path, export.elapsed_ms
        );
        Ok(())
    }

    /// 收尾：快照落盘（`GEOM23_SNAPSHOT`）+ 摘要（只做一次）。
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        if let (Some(path), Some(image)) = (self.snapshot.clone(), self.last_image.as_ref()) {
            match write_png(&path, image) {
                Ok(bytes) => println!("  快照：{}（{bytes} 字节，PNG）", path.display()),
                Err(error) => eprintln!("[geom23_studio] 快照写入失败：{error}"),
            }
        }
        let elapsed = self.started.elapsed().as_secs_f64();
        if self.tick_index > 0 {
            println!(
                "  数据绘图：{} 帧，平均 {:.2} ms/帧",
                self.tick_index,
                elapsed * 1000.0 / self.tick_index as f64
            );
        }
    }
}

/// 底部状态条：浅灰底 + 1 px 分隔线 + 左「案例 i/N · 名字 · 视图 j/M：名字」+ 右「键位提示」。
#[allow(clippy::too_many_arguments)]
fn paint_hud(
    image: &mut ImageBuffer,
    text: &mut TextPainter,
    width: u32,
    height: u32,
    chart_height: u32,
    hud_px: u32,
    scale: f32,
    case: &crate::charts::decl::ChartCase,
    view: &ChartView,
    case_count: usize,
    case_index: usize,
    view_index: usize,
) -> Result<(), StudioError> {
    let hud = srgb_hex(0xF0F1F3);
    let line = srgb_hex(0xC9CDD4);
    let ink = srgb_hex(0x303133);
    let left = f64::from(chart_height);
    let right = f64::from(width);
    let bottom = f64::from(height);
    fill_rect_px(image, 0.0, left, right, bottom, [hud.r, hud.g, hud.b], 1.0);
    fill_rect_px(
        image,
        0.0,
        left,
        right,
        left + f64::from(scale).max(1.0),
        [line.r, line.g, line.b],
        1.0,
    );
    let size = 12.0 * scale;
    let center_y = left + f64::from(hud_px) * 0.5;
    let left_label = format!(
        "案例 {}/{} · {} · 视图 {}/{}：{}",
        case_index + 1,
        case_count,
        case.name,
        view_index + 1,
        case.views.len(),
        view.name
    );
    let hint = "1-9 切换案例 · 空格 切换视图 · 悬停读数 · 滚轮缩放 · 拖动平移 · 点图例显隐 · 三维面板拖动旋转 · E 导出 · Esc 退出";
    text.draw(
        image,
        &left_label,
        12.0 * scale,
        center_y as f32,
        size,
        ink,
        TextAnchor::Start,
        TextBaseline::Middle,
    )?;
    text.draw(
        image,
        hint,
        right as f32 - 12.0 * scale,
        center_y as f32,
        size,
        ink,
        TextAnchor::End,
        TextBaseline::Middle,
    )?;
    Ok(())
}

/// 读数叠加层：从两轴引到锚点的细引导线 + 圆点 + 「(x, y)」文字（靠上放下方、靠右放左侧）。
fn paint_readout(
    target: &mut ImageBuffer,
    text: &mut TextPainter,
    chart: &Chart,
    scene: &ChartScene,
    readout: &DataReadout,
) -> Result<(), StudioError> {
    let anchor = readout.position;
    let plot = scene.plot_area;
    let guide = LineStyle {
        color: srgb_hex(0x909399),
        width: 1.0,
    };
    let series_color = chart
        .series()
        .get(readout.series_index)
        .and_then(|binding| binding.spec.color)
        .unwrap_or_else(|| chart.options().theme.series_color(readout.series_index));
    let vertical = Shape::Line {
        from: Point2D {
            x: anchor.x,
            y: plot.y + plot.height,
        },
        to: anchor,
        stroke: guide,
    };
    paint_shape(target, &vertical, text)?;
    let horizontal = Shape::Line {
        from: Point2D {
            x: plot.x,
            y: anchor.y,
        },
        to: anchor,
        stroke: guide,
    };
    paint_shape(target, &horizontal, text)?;
    let marker = Shape::Circle {
        center: anchor,
        radius: READOUT_MARKER_RADIUS,
        fill: series_color,
    };
    paint_shape(target, &marker, text)?;

    let label = format!("({:.3}, {:.3})", readout.data.x, readout.data.y);
    let label_width = f64::from(text.measure_width(&label, READOUT_FONT_SIZE));
    let below = anchor.y - plot.y < 48.0;
    let to_right = anchor.x + READOUT_LABEL_GAP + label_width <= plot.x + plot.width;
    let label_x = if to_right {
        anchor.x + READOUT_LABEL_GAP
    } else {
        anchor.x - READOUT_LABEL_GAP
    };
    let label_y = if below {
        anchor.y + READOUT_LABEL_GAP
    } else {
        anchor.y - READOUT_LABEL_GAP
    };
    let ink = srgb_hex(0x303133);
    // 浅色小底板：让读数在曲线 / 网格上仍然清晰。
    let pad = 3.0;
    let box_x = if to_right {
        label_x - pad
    } else {
        label_x - label_width - pad
    };
    let box_top = if below {
        label_y - pad
    } else {
        label_y - 12.0 - pad
    };
    let plate = Shape::Rect {
        x: box_x,
        y: box_top,
        width: label_width + pad * 2.0,
        height: 12.0 + pad * 2.0,
        fill: Color4::new(1.0, 1.0, 1.0, 0.88),
    };
    paint_shape(target, &plate, text)?;
    text.draw(
        target,
        &label,
        label_x as f32,
        label_y as f32,
        READOUT_FONT_SIZE,
        ink,
        if to_right {
            TextAnchor::Start
        } else {
            TextAnchor::End
        },
        if below {
            TextBaseline::Top
        } else {
            TextBaseline::Bottom
        },
    )?;
    Ok(())
}

/// 综合图读数叠加：二维面板走 [`paint_readout`]；三维曲线点画圆点 + 「(x, y, z)」文字底板。
fn paint_composite_hit(
    target: &mut ImageBuffer,
    text: &mut TextPainter,
    render: &CompositeRender,
    hit: &CompositeHit,
) -> Result<(), StudioError> {
    match hit {
        CompositeHit::Chart { panel, readout } => {
            let hit_panel = render
                .panels
                .get(*panel)
                .ok_or_else(|| StudioError::new("综合图读数：面板下标越界"))?;
            let chart = hit_panel
                .chart
                .as_ref()
                .ok_or_else(|| StudioError::new("综合图读数：面板缺图表"))?;
            let scene = hit_panel
                .scene
                .as_ref()
                .ok_or_else(|| StudioError::new("综合图读数：面板缺场景"))?;
            paint_readout(target, text, chart, scene, readout)
        }
        CompositeHit::Curve3d {
            panel,
            data,
            position,
            ..
        } => {
            let hit_panel = render
                .panels
                .get(*panel)
                .ok_or_else(|| StudioError::new("综合图读数：面板下标越界"))?;
            let color = hit_panel.curve_color.unwrap_or_else(|| srgb_hex(0x0072BD));
            let marker = Shape::Circle {
                center: *position,
                radius: READOUT_MARKER_RADIUS,
                fill: color,
            };
            paint_shape(target, &marker, text)?;
            let label = format!("({:.3}, {:.3}, {:.3})", data[0], data[1], data[2]);
            let label_width = f64::from(text.measure_width(&label, READOUT_FONT_SIZE));
            let rect = hit_panel.rect;
            let below = position.y - rect.y < 48.0;
            let to_right = position.x + READOUT_LABEL_GAP + label_width <= rect.x + rect.width;
            let label_x = if to_right {
                position.x + READOUT_LABEL_GAP
            } else {
                position.x - READOUT_LABEL_GAP
            };
            let label_y = if below {
                position.y + READOUT_LABEL_GAP
            } else {
                position.y - READOUT_LABEL_GAP
            };
            let pad = 3.0;
            let box_x = if to_right {
                label_x - pad
            } else {
                label_x - label_width - pad
            };
            let box_top = if below {
                label_y - pad
            } else {
                label_y - 12.0 - pad
            };
            let plate = Shape::Rect {
                x: box_x,
                y: box_top,
                width: label_width + pad * 2.0,
                height: 12.0 + pad * 2.0,
                fill: Color4::new(1.0, 1.0, 1.0, 0.88),
            };
            paint_shape(target, &plate, text)?;
            let ink = srgb_hex(0x303133);
            text.draw(
                target,
                &label,
                label_x as f32,
                label_y as f32,
                READOUT_FONT_SIZE,
                ink,
                if to_right {
                    TextAnchor::Start
                } else {
                    TextAnchor::End
                },
                if below {
                    TextBaseline::Top
                } else {
                    TextBaseline::Bottom
                },
            )?;
            Ok(())
        }
    }
}

/// 导出文件名主干：优先 `ChartView::file`，否则 `案例号_视图号`（两位）。
pub(crate) fn export_file_name(case_index: usize, view_index: usize, view: &ChartView) -> String {
    match &view.file {
        Some(file) if !file.trim().is_empty() => file.trim().to_string(),
        _ => format!("{:02}_{:02}", case_index + 1, view_index + 1),
    }
}

/// 一次视图导出的结果（耗时含渲染 + 序列化 / 栅格化 + 落盘）。
struct ViewExport {
    path: String,
    /// 日志里展示的文件名（单图 `xx.svg`；综合图 `xx.svg + xx.png`）。
    files_label: String,
    bytes: usize,
    elapsed_ms: f64,
}

/// 导出日志的一条记录：某个案例的某个视图。
struct ExportRecord {
    case_index: usize,
    case_name: String,
    view_index: usize,
    view_count: usize,
    view_name: String,
    file_name: String,
    bytes: usize,
    elapsed_ms: f64,
}

/// 导出一个视图：单图 → SVG；综合图 → SVG + PNG（整张图按设计画幅）。
fn write_view(
    directory: &str,
    case_index: usize,
    view_index: usize,
    view: &ChartView,
    text: &mut TextPainter,
) -> Result<ViewExport, StudioError> {
    match &view.content {
        ChartViewContent::Chart(chart) => {
            let started = Instant::now();
            let svg = chart.to_svg().map_err(|error| {
                StudioError::new(format!("图表「{}」导出 SVG 失败：{error}", view.name))
            })?;
            let name = export_file_name(case_index, view_index, view);
            let path = format!("{}/{name}.svg", directory.trim_end_matches(['/', '\\']));
            let mut fs = SandboxFs::new("")
                .map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
            geom23_io::svg_io::write_svg(&mut fs, &path, &svg)
                .map_err(|error| StudioError::new(format!("写 {path} 失败：{error}")))?;
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            emit_step("export.svg", elapsed_ms);
            println!(
                "    SVG 导出：{path}（{} 字节，{elapsed_ms:.3} ms）",
                svg.len()
            );
            Ok(ViewExport {
                path,
                files_label: format!("{name}.svg"),
                bytes: svg.len(),
                elapsed_ms,
            })
        }
        ChartViewContent::Composite(figure) => {
            write_view_composite(directory, case_index, view_index, view, figure, text)
        }
    }
}

/// 导出综合图视图：按设计画幅 `figure.width × figure.height` 出 SVG 与 PNG（同一份图元 / 底图）。
fn write_view_composite(
    directory: &str,
    case_index: usize,
    view_index: usize,
    view: &ChartView,
    figure: &CompositeFigure,
    text: &mut TextPainter,
) -> Result<ViewExport, StudioError> {
    let started = Instant::now();
    let width = figure.width.round().max(1.0) as u32;
    let height = figure.height.round().max(1.0) as u32;
    let mark = Instant::now();
    let render = composite::build_composite_unprofiled(
        figure,
        width,
        height,
        DEFAULT_YAW,
        DEFAULT_PITCH,
        text,
    )?;
    emit_step("export.build", mark.elapsed().as_secs_f64() * 1e3);
    let name = export_file_name(case_index, view_index, view);
    let directory = directory.trim_end_matches(['/', '\\']);
    let svg_path = format!("{directory}/{name}.svg");
    let png_path = format!("{directory}/{name}.png");
    let mark = Instant::now();
    let svg = geom23_plot::svg::to_svg(f64::from(width), f64::from(height), &render.shapes);
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    geom23_io::svg_io::write_svg(&mut fs, &svg_path, &svg)
        .map_err(|error| StudioError::new(format!("写 {svg_path} 失败：{error}")))?;
    emit_step("export.svg_text", mark.elapsed().as_secs_f64() * 1e3);
    let base = render
        .base
        .as_ref()
        .ok_or_else(|| StudioError::new("综合图导出：底图缺失"))?;
    let mark = Instant::now();
    // 单遍导出：线性底图直接经 sRGB LUT 量化成 8 位 PNG（不经 8 位中间缓冲、不建 `Vec<u16>` 样本），
    // 文件为 RGBA8（5.4 MB）；实现见 `geom23_io::image_io::write_png_8bit`。
    let png_bytes = write_png_8bit(Path::new(&png_path), base)?;
    emit_step("export.png", mark.elapsed().as_secs_f64() * 1e3);
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    emit_step("export.composite_total", elapsed_ms);
    println!(
        "    图表导出：{svg_path}（{} 字节，SVG）+ {png_path}（{png_bytes} 字节，PNG），{elapsed_ms:.3} ms",
        svg.len()
    );
    Ok(ViewExport {
        path: svg_path,
        files_label: format!("{name}.svg + {name}.png"),
        bytes: svg.len() + png_bytes,
        elapsed_ms,
    })
}

fn export_log_path(directory: &str) -> String {
    format!(
        "{}/{EXPORT_LOG_NAME}",
        directory.trim_end_matches(['/', '\\'])
    )
}

/// 生成导出耗时日志文本：按案例分组，逐视图写「渲染 + 导出」耗时 ms，每个案例给小计，末尾给合计。
fn format_export_log(window_title: &str, directory: &str, records: &[ExportRecord]) -> String {
    let mut out = String::new();
    out.push_str("geom23 数据绘图 · 导出耗时日志\n");
    let _ = writeln!(out, "窗口：{window_title}");
    let _ = writeln!(out, "目录：{}", directory.trim_end_matches(['/', '\\']));
    let case_count = records
        .iter()
        .map(|record| record.case_index + 1)
        .max()
        .unwrap_or(0);
    let _ = writeln!(out, "案例：{case_count} 个 / 视图：{} 个", records.len());
    out.push_str("------------------------------------------------------------\n");
    let mut index = 0;
    while index < records.len() {
        let case_index = records[index].case_index;
        let case_name = records[index].case_name.clone();
        let view_count = records[index].view_count;
        let mut end = index;
        while end < records.len() && records[end].case_index == case_index {
            end += 1;
        }
        let subtotal_ms: f64 = records[index..end]
            .iter()
            .map(|record| record.elapsed_ms)
            .sum();
        let _ = writeln!(
            out,
            "案例 {} {}（{view_count} 视图）  耗时 {subtotal_ms:.3} ms",
            case_index + 1,
            case_name
        );
        for record in &records[index..end] {
            let _ = writeln!(
                out,
                "  视图 {}/{} {} → {}：{:.3} ms（{} 字节）",
                record.view_index + 1,
                record.view_count,
                record.view_name,
                record.file_name,
                record.elapsed_ms,
                record.bytes
            );
        }
        index = end;
    }
    out.push_str("------------------------------------------------------------\n");
    let total_ms: f64 = records.iter().map(|record| record.elapsed_ms).sum();
    let _ = writeln!(out, "合计：{} 个视图，耗时 {total_ms:.3} ms", records.len());
    out
}

/// 写整份导出日志到导出目录；返回日志路径。
fn write_export_log(directory: &str, text: &str) -> Result<String, StudioError> {
    let path = export_log_path(directory);
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    fs.write(&path, text.as_bytes())
        .map_err(|error| StudioError::new(format!("写 {path} 失败：{error}")))?;
    Ok(path)
}

/// `E` 单视图导出后把一行耗时追加到导出日志末尾（日志不存在就新建抬头）。
fn append_export_log(
    directory: &str,
    window_title: &str,
    line: &str,
) -> Result<String, StudioError> {
    let path = export_log_path(directory);
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    let mut text = match fs.read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => format!(
            "geom23 数据绘图 · 导出耗时日志\n窗口：{window_title}\n目录：{}\n",
            directory.trim_end_matches(['/', '\\'])
        ),
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    fs.write(&path, text.as_bytes())
        .map_err(|error| StudioError::new(format!("写 {path} 失败：{error}")))?;
    Ok(path)
}

/// 把声明的全部案例 / 视图导出（单图 → SVG；综合图 → SVG + PNG），并在导出目录写一份耗时日志
/// （`charts_export_log.txt`）。返回导出的视图数。
fn export_show(
    show: &ChartShow,
    directory: &str,
    window_title: &str,
    text: &mut TextPainter,
) -> Result<usize, StudioError> {
    let mut records = Vec::new();
    for (case_index, case) in show.cases.iter().enumerate() {
        for (view_index, view) in case.views.iter().enumerate() {
            let export = write_view(directory, case_index, view_index, view, text)?;
            records.push(ExportRecord {
                case_index,
                case_name: case.name.clone(),
                view_index,
                view_count: case.views.len(),
                view_name: view.name.clone(),
                file_name: export.files_label,
                bytes: export.bytes,
                elapsed_ms: export.elapsed_ms,
            });
        }
    }
    let log = format_export_log(window_title, directory, &records);
    let log_path = write_export_log(directory, &log)?;
    println!("    导出日志：{log_path}");
    for line in log.lines() {
        if line.starts_with("案例 ") || line.starts_with("合计") {
            println!("    {line}");
        }
    }
    Ok(records.len())
}

/// 解析可选的帧标记目标（`GEOM23_FRAME_PORT=<端口>`）：绑定本机临时 UDP 套接字，返回 (套接字, 目标地址)；
/// 没设该环境变量返回 `None`（不发帧标记）。
fn env_frame_marker() -> Result<Option<(std::net::UdpSocket, String)>, StudioError> {
    let Ok(text) = std::env::var("GEOM23_FRAME_PORT") else {
        return Ok(None);
    };
    let port: u16 = text.trim().parse().map_err(|_| {
        StudioError::new(format!(
            "GEOM23_FRAME_PORT 不是合法端口号：{text}（应为 1..=65535）"
        ))
    })?;
    if port == 0 {
        return Err(StudioError::new("GEOM23_FRAME_PORT 不能为 0"));
    }
    let socket = std::net::UdpSocket::bind("127.0.0.1:0")
        .map_err(|error| StudioError::new(format!("帧标记 UDP 套接字绑定失败：{error}")))?;
    Ok(Some((socket, format!("127.0.0.1:{port}"))))
}

fn write_png(path: &Path, image: &ImageBuffer) -> Result<usize, StudioError> {
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    geom23_io::image_io::write_png(&mut fs, &path.to_string_lossy(), image)
        .map_err(|error| StudioError::new(format!("写 {} 失败：{error}", path.display())))
}

/// 单遍写 8 位 PNG（线性 f32 `ImageBuffer` → sRGB LUT 量化 → 存储块 PNG 字节 → 落盘）。
fn write_png_8bit(path: &Path, image: &ImageBuffer) -> Result<usize, StudioError> {
    let mark = Instant::now();
    let bytes = geom23_io::image_io::encode_png_8bit_buffer(image)
        .map_err(|error| StudioError::new(format!("编码 {} 失败：{error}", path.display())))?;
    emit_step("export.png_encode", mark.elapsed().as_secs_f64() * 1e3);
    let mark = Instant::now();
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    fs.write(&path.to_string_lossy(), &bytes)
        .map_err(|error| StudioError::new(format!("写 {} 失败：{error}", path.display())))?;
    emit_step("export.png_write", mark.elapsed().as_secs_f64() * 1e3);
    Ok(bytes.len())
}

fn env_u64(name: &str) -> Result<Option<u64>, StudioError> {
    match std::env::var(name) {
        Ok(text) => text
            .trim()
            .parse::<u64>()
            .map(Some)
            .map_err(|_| StudioError::new(format!("{name} 应是非负整数，实际 {text:?}"))),
        Err(_) => Ok(None),
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name)
        .ok()
        .filter(|text| !text.trim().is_empty())
        .map(|text| PathBuf::from(text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_plot::{AxisSpec, ChartOptions, SeriesBinding, SeriesData, SeriesKind, SeriesSpec};

    #[test]
    fn export_file_names_follow_declaration_or_default() {
        let chart = Chart::build(
            ChartOptions::new(200.0, 150.0).legend(false),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(
                SeriesSpec::new("线", SeriesKind::Line, 0, 1).unwrap(),
                SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap(),
            )],
        )
        .unwrap();
        let named = ChartView::new("折线", chart.clone()).file("03_line");
        assert_eq!(export_file_name(2, 0, &named), "03_line");
        let fallback = ChartView::new("散点", chart);
        assert_eq!(export_file_name(2, 1, &fallback), "03_02");
    }

    #[test]
    fn export_log_lists_each_case_and_view_ms() {
        let records = vec![
            ExportRecord {
                case_index: 0,
                case_name: "一条曲线".into(),
                view_index: 0,
                view_count: 1,
                view_name: "y = sin(x)".into(),
                file_name: "01_single_curve.svg".into(),
                bytes: 5448,
                elapsed_ms: 1.25,
            },
            ExportRecord {
                case_index: 1,
                case_name: "改变图表类型".into(),
                view_index: 0,
                view_count: 3,
                view_name: "折线".into(),
                file_name: "03_line.svg".into(),
                bytes: 8764,
                elapsed_ms: 2.5,
            },
            ExportRecord {
                case_index: 1,
                case_name: "改变图表类型".into(),
                view_index: 2,
                view_count: 3,
                view_name: "柱状".into(),
                file_name: "03_bar.svg".into(),
                bytes: 26841,
                elapsed_ms: 0.75,
            },
        ];
        let log = format_export_log("geom23 — 数据绘图", "release/01_charts/", &records);
        assert!(log.contains("窗口：geom23 — 数据绘图"));
        assert!(log.contains("目录：release/01_charts"));
        assert!(log.contains("案例：2 个 / 视图：3 个"));
        assert!(log.contains("案例 1 一条曲线（1 视图）  耗时 1.250 ms"));
        assert!(log.contains("视图 1/1 y = sin(x) → 01_single_curve.svg：1.250 ms（5448 字节）"));
        assert!(log.contains("案例 2 改变图表类型（3 视图）  耗时 3.250 ms"));
        assert!(log.contains("视图 3/3 柱状 → 03_bar.svg：0.750 ms（26841 字节）"));
        assert!(log.contains("合计：3 个视图，耗时 4.500 ms"));
    }

    fn white_buffer(width: u32, height: u32) -> ImageBuffer {
        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        fill_rect_px(
            &mut buffer,
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
            [1.0, 1.0, 1.0],
            1.0,
        );
        buffer
    }

    #[test]
    fn readout_overlay_paints_guide_marker_and_label() {
        let color = Color4::new(1.0, 0.0, 0.0, 1.0);
        let chart = Chart::build(
            ChartOptions::new(360.0, 240.0).legend(false),
            AxisSpec::linear().domain(0.0, 2.0),
            AxisSpec::linear().domain(0.0, 10.0),
            vec![SeriesBinding::new(
                SeriesSpec::new("峰", SeriesKind::Line, 0, 1)
                    .unwrap()
                    .with_color(color),
                SeriesData::from_xy(&[0.0, 1.0, 2.0], &[0.0, 10.0, 0.0]).unwrap(),
            )],
        )
        .unwrap();
        let scene = chart.render_sized(360.0, 240.0).unwrap();
        let anchor = scene
            .anchors
            .iter()
            .find(|anchor| anchor.point_index == 1)
            .unwrap()
            .position;
        let readout = chart
            .read_at(&scene, (anchor.x + 1.0, anchor.y - 1.0), 12.0)
            .unwrap();
        assert_eq!(readout.point_index, 1);
        assert_eq!(readout.data, Point2D { x: 1.0, y: 10.0 });

        let mut buffer = white_buffer(360, 240);
        let mut text = TextPainter::new().unwrap();
        paint_readout(&mut buffer, &mut text, &chart, &scene, &readout).unwrap();
        let marker = buffer
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[0] > 0.8 && pixel[1] < 0.2 && pixel[2] < 0.2)
            .count();
        assert!(marker > 20, "读数圆点应可见：{marker}");
        let dark = buffer
            .data()
            .chunks_exact(4)
            .filter(|pixel| pixel[0] < 0.5 && pixel[1] < 0.5 && pixel[2] < 0.5 && pixel[3] > 0.5)
            .count();
        assert!(dark > 5, "读数文字应可见：{dark}");
    }

    #[test]
    fn hud_paints_status_strip_with_text() {
        let chart = Chart::build(
            ChartOptions::new(200.0, 150.0).legend(false),
            AxisSpec::linear(),
            AxisSpec::linear(),
            vec![SeriesBinding::new(
                SeriesSpec::new("线", SeriesKind::Line, 0, 1).unwrap(),
                SeriesData::from_xy(&[0.0, 1.0], &[0.0, 1.0]).unwrap(),
            )],
        )
        .unwrap();
        let case = crate::charts::decl::ChartCase::new("一条曲线")
            .view(ChartView::new("y = sin(x)", chart));
        let mut buffer = white_buffer(800, 100);
        let mut text = TextPainter::new().unwrap();
        paint_hud(
            &mut buffer,
            &mut text,
            800,
            100,
            72,
            28,
            1.0,
            &case,
            &case.views[0],
            6,
            0,
            0,
        )
        .unwrap();
        // 底部 28 px 是浅灰状态条（与上方白底不同）；取左右两段文字之间的空白处
        let strip = &buffer.data()[(90 * 800 + 360) * 4..(90 * 800 + 360) * 4 + 4];
        assert!(
            strip[0] < 0.95 && strip[0] > 0.6,
            "状态条底色应偏灰：{strip:?}"
        );
        // 状态条上有深色文字像素
        let mut dark = 0usize;
        for row in 72..100 {
            for column in 0..800 {
                let index = (row * 800 + column) * 4;
                let pixel = &buffer.data()[index..index + 4];
                if pixel[0] < 0.4 && pixel[3] > 0.5 {
                    dark += 1;
                }
            }
        }
        assert!(dark > 30, "状态条文字应可见：{dark}");
    }
}
