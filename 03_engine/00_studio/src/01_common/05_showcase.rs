// 代码风格鸿蒙化
// USD 涉及：三维视口槽位用 `StageRuntime` 渲染 `stage::Model` 并出图；界面与二维路径不碰 USD。
//! 控件目录展示层（迁自 V2 `02_engine/showcase`）：把声明式界面（[`UiSurface`]）、3D 视口
//! （[`crate::stage::StageRuntime`]）与 2D 视口（[`crate::backdrop::Backdrop`]）合成一扇窗。
//!
//! 分工：案例只交 [`Show`]（声明函数 + 观测函数 + 读数回填），整帧机器在这里——
//! 开窗消息泵 → 输入分发（点击 / 悬停 / 滚轮）→ 声明树 → 排版 → 槽位渲染 3D / 2D 画面 →
//! 界面落笔（槽位贴入下游画面）→ sRGB 上屏 → 读数回填 → 帧簿记 / 快照 / 摘要。
//!
//! 环境变量：`GEOM23_FRAMES=N` 画满 N 帧关窗、`GEOM23_SNAPSHOT=<png>` 退出时落最后一帧、
//! `GEOM23_UI_THEME=dark|light` 初始深浅、`GEOM23_UI_VIEWPORT_WIDTH=<px>` 视口内部渲染宽上限（物理像素，0=不限制，默认 0）。

use std::path::{Path, PathBuf};
use std::time::Instant;

use geom23_contracts::base::{Color4, Extent2D, Point2D};
use geom23_contracts::input::{InputSource, KeyState, PointerKind};
use geom23_contracts::surface::SurfaceProvider;
use geom23_image::buffer::ImageBuffer;
use geom23_math::vec2;
use geom23_platform::backend::PumpStatus;
use geom23_platform::event_queue::{EventCollector, QuietWindowEvents};
use geom23_platform::fs::SandboxFs;
use geom23_platform::windows::WindowsHost;
use geom23_scene2d::cache::CompositionCache;

use crate::app::Frame;
use crate::backdrop::Backdrop;
use crate::canvas::Canvas;
use crate::error::StudioError;
use crate::stage::StageRuntime;
use crate::ui::antd::ThemeColorMode;
use crate::ui::surface::{UiSurface, ViewportImages};
use crate::ui::ViewportDimension;

const ESC_VK: u32 = 0x1B;
/// 视口内部渲染宽上限（物理像素；0 = 不限制，默认直接按槽位物理像素渲染）。
const DEFAULT_VIEWPORT_WIDTH: u32 = 0;

/// 案例交给展示层的全部内容（V2 `geom23_showcase::Show` 同形）：没有实现细节，只有函数指针。
pub struct Show<S: 'static> {
    /// 声明本帧界面（只读状态）。
    pub build: fn(&S),
    /// 3D 视口场景装配（`stage::Stage::build` 折完的 `Model`）。
    pub stage: fn() -> crate::stage::Model,
    /// 2D 视口画面装配（`canvas::scene`）。
    pub canvas: fn() -> Canvas,
    /// 当前亮暗模式。
    pub mood: fn(&S) -> ThemeColorMode,
    /// 当前分类页签（变了把内容区拉回顶部）。
    pub tab: fn(&S) -> usize,
    /// 当前组件详情（空串 = 列表模式；变了把内容区拉回顶部）。
    pub focus: fn(&S) -> String,
    /// 3D / 2D 两条视口动画的启停。
    pub run: fn(&S) -> (bool, bool),
    /// 每帧把顶部读数 `(性能统计行, 步骤耗时行)` 写回案例状态。
    pub sync: fn(&mut S, &str, &str),
}

/// 类型擦除的界面运行时（[`Studio`](crate::Studio) 只认这一条 `tick`）。
pub trait UiHost {
    /// 跑一帧；返回 `true` 表示该关窗（窗口已退出 / Esc / `GEOM23_FRAMES` 到数）。
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError>;
}

/// 一扇「声明式界面 + 3D / 2D 视口」窗口的整帧机器。
pub struct Showcase<S: 'static> {
    host: WindowsHost,
    events: QuietWindowEvents,
    input: EventCollector,
    state: S,
    show: Show<S>,
    surface: UiSurface,
    started: Instant,
    tick_index: u64,
    frame_limit: Option<u64>,
    snapshot: Option<PathBuf>,
    last_image: Option<ImageBuffer>,
    window: (f32, f32),
    /// 逻辑 pt → 物理 px 的像素密度（系统 DPI / 96）。
    scale: f32,
    /// 是否逐帧向 stderr 打原始步骤读数（`GEOM23_STEP_LOG=1`，交 03_engine/00_studio/04_tools/05_step_log 聚合）。
    step_log: bool,
    close: bool,
    finished: bool,
    last_tab: usize,
    last_focus: String,
    viewport_width: u32,
    stage: Option<StageRuntime>,
    stage_extent: (u32, u32),
    stage_image: Option<ImageBuffer>,
    stage_started: bool,
    /// 3D 槽位上一帧的完整矩形（映射指针到 3D 画面像素）。
    stage_rect: Option<[f32; 4]>,
    /// 3D 槽位上一帧的可视矩形（判断指针是否落在槽位里）。
    stage_visible: Option<[f32; 4]>,
    /// 3D 槽位指针路由的选中态 / 灯光把手 / 拖动状态。
    stage_selection: crate::interaction3d::Selection3d,
    stage_lamps: crate::interaction3d::LightHandles,
    stage_press: Option<[f64; 2]>,
    stage_drag: Option<(crate::interaction3d::CameraGesture, f32, f32)>,
    stage_shift: bool,
    stage_alt: bool,
    canvas: Option<Canvas>,
    backdrop: Option<Backdrop>,
    cache: CompositionCache,
    backdrop_extent: (u32, u32),
    scene2d_image: Option<ImageBuffer>,
    /// 上一次已落笔的 2D 动画源帧；24fps 采样且无输入/尺寸/页签变化时复用整幅结果。
    backdrop_source_frame: Option<u64>,
    /// 2D 画布需要强制重绘的非动画变化（重建、DPI/窗口、页签、焦点或输入事件）。
    backdrop_dirty: bool,
    frame_buf: Option<ImageBuffer>,
    /// 上屏桥：SDK `Presenter` 编码 + 宿主 CPU 拉伸上屏。
    present: crate::present_bridge::PresentBridge,
}

impl<S: 'static> Showcase<S> {
    /// 建展示层：开窗由 [`Studio`](crate::Studio) 传进来；主题取 `show.mood(&state)`，字体 / 环境变量在此读一次。
    pub fn new(host: WindowsHost, state: S, show: Show<S>) -> Result<Self, StudioError> {
        let theme = (show.mood)(&state);
        let mut surface = UiSurface::new(theme)?;
        let lease = host.acquire();
        let logical = lease.logical_extent();
        let window = (logical.width.max(1) as f32, logical.height.max(1) as f32);
        let scale = if lease.dpi.is_finite() && lease.dpi > 0.0 {
            lease.dpi
        } else {
            1.0
        };
        surface.set_scale(scale);
        surface.set_window(window.0, window.1);
        let frame_limit = match std::env::var("GEOM23_FRAMES") {
            Ok(text) => Some(text.trim().parse::<u64>().map_err(|_| {
                StudioError::new(format!("GEOM23_FRAMES 应是非负整数，实际 {text:?}"))
            })?),
            Err(_) => None,
        };
        let snapshot = std::env::var("GEOM23_SNAPSHOT")
            .ok()
            .filter(|text| !text.trim().is_empty())
            .map(|text| PathBuf::from(text.trim()));
        let viewport_width = std::env::var("GEOM23_UI_VIEWPORT_WIDTH")
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
            .unwrap_or(DEFAULT_VIEWPORT_WIDTH)
            .min(4096);
        let tab = (show.tab)(&state);
        let focus = (show.focus)(&state);
        Ok(Self {
            host,
            events: QuietWindowEvents,
            input: EventCollector::default(),
            state,
            show,
            surface,
            started: Instant::now(),
            tick_index: 0,
            frame_limit,
            snapshot,
            last_image: None,
            window,
            scale,
            step_log: std::env::var("GEOM23_STEP_LOG").ok().is_some_and(|text| {
                !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false")
            }),
            close: false,
            finished: false,
            last_tab: tab,
            last_focus: focus,
            viewport_width,
            stage: None,
            stage_extent: (0, 0),
            stage_image: None,
            stage_started: false,
            stage_rect: None,
            stage_visible: None,
            stage_selection: crate::interaction3d::Selection3d::new(),
            stage_lamps: crate::interaction3d::LightHandles::new(),
            stage_press: None,
            stage_drag: None,
            stage_shift: false,
            stage_alt: false,
            canvas: None,
            backdrop: None,
            cache: CompositionCache::new(4),
            backdrop_extent: (0, 0),
            scene2d_image: None,
            backdrop_source_frame: None,
            backdrop_dirty: true,
            frame_buf: None,
            present: crate::present_bridge::PresentBridge::new(),
        })
    }

    /// 每帧把最近一次读数回填给案例状态。
    fn publish_readout(&mut self, frame_ms: f32, build_ms: f32) {
        let metrics = self.surface.metrics();
        let fps = if frame_ms > 0.0 {
            1000.0 / frame_ms
        } else {
            0.0
        };
        let stats = format!(
            "FPS {fps:.1} | 帧 {frame_ms:.1} ms | 画幅 {:.0}×{:.0} | 排版 {:.2} ms | 落笔 {:.2} ms | 节点 {}",
            self.window.0, self.window.1, metrics.layout_ms, metrics.paint_ms, metrics.nodes
        );
        let stages = format!(
            "01 界面声明 {build_ms:.2} ms · 02 排版 {:.2} ms · 03 落笔 {:.2} ms",
            metrics.layout_ms, metrics.paint_ms
        );
        (self.show.sync)(&mut self.state, &stats, &stages);
    }

    /// 3D 槽位指针路由：指针落在 3D 槽位里就驱动轨道相机 / 三轴把手 / 灯光把手 / 实体点选，
    /// 返回 `true` 表示事件已被 3D 槽位吃掉（不再当界面点击）。
    fn route_stage_pointer(&mut self, pointer: &geom23_contracts::input::PointerEvent) -> bool {
        use geom23_contracts::input::{PointerButton, PointerKind};
        let (Some(slot), Some(visible)) = (self.stage_rect, self.stage_visible) else {
            return false;
        };
        let (x, y) = (pointer.pos.x as f32, pointer.pos.y as f32);
        if x < visible[0]
            || x > visible[0] + visible[2]
            || y < visible[1]
            || y > visible[1] + visible[3]
        {
            return false;
        }
        let Some(stage) = self.stage.as_mut() else {
            return false;
        };
        let (rw, rh) = self.stage_extent;
        if rw == 0 || rh == 0 || slot[2] <= 0.0 || slot[3] <= 0.0 {
            return false;
        }
        let px = f64::from((x - slot[0]) / slot[2] * rw as f32);
        let py = f64::from((y - slot[1]) / slot[3] * rh as f32);
        let px_point = [px, py];
        let fw = f64::from(rw);
        let fh = f64::from(rh);
        match pointer.kind {
            PointerKind::Wheel => {
                let delta = pointer.wheel_delta.y;
                if delta.is_finite() && delta.abs() > f64::EPSILON {
                    let _ = stage.orbit_mut().dolly(delta);
                }
                true
            }
            PointerKind::Down => {
                // 活动摄像机导航优先于实体点选 / 三轴把手 / 灯光把手。
                if let Some(gesture) =
                    crate::interaction3d::camera_gesture(pointer.button, self.stage_alt)
                {
                    self.stage_drag = Some((gesture, x, y));
                    self.stage_press = None;
                    return true;
                }
                // 兼容口径：右键 / 中键拖动平移。
                if matches!(
                    pointer.button,
                    PointerButton::Secondary | PointerButton::Middle
                ) {
                    self.stage_drag = Some((crate::interaction3d::CameraGesture::Pan, x, y));
                    self.stage_press = None;
                    return true;
                }
                if let Some(camera) =
                    crate::interaction3d::ViewCamera::from_orbit(stage.orbit(), fw, fh)
                {
                    let axis = self
                        .stage_selection
                        .pick_axis(stage.model(), &camera, px_point);
                    if let Some(axis) = axis {
                        if self
                            .stage_selection
                            .begin_drag(stage.model(), &camera, px_point, axis)
                        {
                            self.stage_drag = None;
                            self.stage_press = None;
                            return true;
                        }
                    }
                    if self
                        .stage_lamps
                        .begin_drag(stage.model(), &camera, px_point)
                    {
                        self.stage_selection.clear();
                        self.stage_drag = None;
                        self.stage_press = None;
                        return true;
                    }
                }
                self.stage_press = Some(px_point);
                self.stage_drag = None;
                true
            }
            PointerKind::Move => {
                let camera = crate::interaction3d::ViewCamera::from_orbit(stage.orbit(), fw, fh);
                if self.stage_selection.is_dragging() {
                    if let Some(camera) = camera {
                        if self.stage_selection.drag(stage.model_mut(), px_point) {
                            let _ = stage.sync_model();
                        }
                        let _ = camera;
                    }
                    return true;
                }
                if self.stage_lamps.is_dragging() {
                    if let Some(camera) = camera {
                        if self.stage_lamps.drag(stage.model_mut(), &camera, px_point) {
                            let _ = stage.sync_model();
                        }
                    }
                    return true;
                }
                if let Some((gesture, last_x, last_y)) = self.stage_drag {
                    let dx = f64::from(x - last_x);
                    let dy = f64::from(y - last_y);
                    if gesture == crate::interaction3d::CameraGesture::Pan {
                        let _ = crate::interaction3d::nav::pan(
                            stage.orbit_mut(),
                            dx,
                            dy,
                            f64::from(slot[2]),
                            f64::from(slot[3]),
                        );
                    } else {
                        stage.orbit_mut().rotate(dx, dy);
                    }
                    self.stage_drag = Some((gesture, x, y));
                    return true;
                }
                if let Some([sx, sy]) = self.stage_press {
                    let distance =
                        vec2::distance(Point2D { x: px, y: py }, Point2D { x: sx, y: sy });
                    if distance > 3.0 {
                        let gesture = if self.stage_shift {
                            crate::interaction3d::CameraGesture::Pan
                        } else {
                            crate::interaction3d::CameraGesture::Rotate
                        };
                        self.stage_drag = Some((gesture, x, y));
                        self.stage_press = None;
                    }
                }
                true
            }
            PointerKind::Up | PointerKind::Cancel => {
                if self.stage_selection.is_dragging() {
                    self.stage_selection.end_drag();
                } else if self.stage_lamps.is_dragging() {
                    self.stage_lamps.end_drag();
                } else if let Some([sx, sy]) = self.stage_press.take() {
                    if pointer.kind == PointerKind::Up {
                        if let Some(camera) =
                            crate::interaction3d::ViewCamera::from_orbit(stage.orbit(), fw, fh)
                        {
                            self.stage_lamps.set_selected(None);
                            let hit =
                                self.stage_selection
                                    .pick_at(stage.model(), &camera, [sx, sy]);
                            match hit {
                                Some(entity) => println!(
                                    "[showcase] 3D 槽位选中实体 #{entity}（把手：{}；G 移动 / T 旋转 / S 缩放 / Tab 循环）",
                                    self.stage_selection.mode().label()
                                ),
                                None => println!("[showcase] 3D 槽位点空：清空选中态"),
                            }
                        }
                    }
                }
                self.stage_drag = None;
                true
            }
        }
    }

    fn write_snapshot(&mut self) {
        let (Some(path), Some(image)) = (self.snapshot.as_ref(), self.last_image.as_ref()) else {
            return;
        };
        match write_png(path, image) {
            Ok(bytes) => println!("  快照：{}（{bytes} 字节，PNG）", path.display()),
            Err(error) => eprintln!("[geom23_showcase] 快照写入失败：{error}"),
        }
    }
}

impl<S: 'static> Showcase<S> {
    /// 启动阶段不计帧预热一整帧：完成 UI 排版 / 字形与节点缓存、2D 与 3D 首帧构建、
    /// Presenter 与上屏通道初始化。预热后把帧号、墙钟和动画相位归零，使首个统计 tick 从 t=0 开始。
    pub(crate) fn warmup_first_frame(&mut self) -> Result<(), StudioError> {
        let mut frame = Frame::default();
        self.surface.set_warmup_paint(true);
        let result = self.tick_frame(&mut frame, true);
        self.surface.set_warmup_paint(false);
        let close = result?;
        if close {
            self.finished = true;
            return Ok(());
        }
        self.tick_index = 0;
        self.started = Instant::now();
        Ok(())
    }
}

impl<S: 'static> UiHost for Showcase<S> {
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        self.tick_frame(frame, false)
    }
}

impl<S: 'static> Showcase<S> {
    fn tick_frame(&mut self, frame: &mut Frame, warmup: bool) -> Result<bool, StudioError> {
        if self.finished {
            return Ok(true);
        }
        if !warmup {
            self.tick_index += 1;
        }
        let frame_start = Instant::now();
        let step_log = self.step_log && !warmup;
        let elapsed = if warmup {
            0.0
        } else {
            self.started.elapsed().as_secs_f64()
        };

        // ① 消息泵 + 抽干输入。
        if self.host.pump(&mut self.events) == PumpStatus::Quit {
            self.close = true;
        }
        self.input.clear();
        self.host.drain(&mut self.input);
        for key in &self.input.keys {
            if key.key.0 == 0x10 {
                self.stage_shift = key.state != KeyState::Released;
            } else {
                self.stage_shift = key.modifiers.shift;
            }
            // Alt 状态由按键事件维护（`PointerEvent` 无修饰键字段）：0x12 = VK_MENU。
            if key.key.0 == 0x12 {
                self.stage_alt = key.state != KeyState::Released;
            } else {
                self.stage_alt = key.modifiers.alt;
            }
            if key.state == KeyState::Pressed && key.key.0 == ESC_VK {
                self.close = true;
            }
            if key.state == KeyState::Pressed {
                match key.key.0 {
                    0x47 => self
                        .stage_selection
                        .set_mode(crate::interaction3d::GizmoMode::Move),
                    0x54 => self
                        .stage_selection
                        .set_mode(crate::interaction3d::GizmoMode::Rotate),
                    0x53 => self
                        .stage_selection
                        .set_mode(crate::interaction3d::GizmoMode::Scale),
                    0x09 => self.stage_selection.cycle_mode(),
                    0x4C => {
                        if let Some(index) = self.stage_lamps.selected() {
                            let dimmed = self.stage_lamps.toggle_dimmed(index);
                            println!(
                                "[showcase] 灯 #{index} 把手{}（L 切换压暗）",
                                if dimmed { "压暗" } else { "复原" }
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut step_mark = Instant::now();
        emit_step(
            step_log,
            "drain_input",
            step_mark.elapsed().as_secs_f64() * 1e3,
        );
        step_mark = Instant::now();

        // ② 客户区自适应：版面按逻辑 pt 排；帧缓冲与视口按客户区物理像素渲染再 1:1 上屏。
        let lease = self.host.acquire();
        let logical = lease.logical_extent();
        let dpi = if lease.dpi.is_finite() && lease.dpi > 0.0 {
            lease.dpi
        } else {
            1.0
        };
        if (dpi - self.scale).abs() > 1e-4 {
            self.scale = dpi;
            self.surface.set_scale(dpi);
            self.frame_buf = None;
            self.stage_extent = (0, 0);
            self.stage_image = None;
            self.backdrop_extent = (0, 0);
            self.backdrop = None;
            self.scene2d_image = None;
            self.backdrop_source_frame = None;
            self.backdrop_dirty = true;
        }
        let (width, height) = (logical.width.max(1) as f32, logical.height.max(1) as f32);
        if (width, height) != self.window {
            self.window = (width, height);
            self.surface.set_window(width, height);
            self.frame_buf = None;
        }

        // ③ 主题 / 页签 / 详情观测值。
        let mood = (self.show.mood)(&self.state);
        if mood != self.surface.theme() {
            self.surface.set_theme(mood);
        }
        let tab = (self.show.tab)(&self.state);
        let focus = (self.show.focus)(&self.state);
        if tab != self.last_tab || focus != self.last_focus {
            self.last_tab = tab;
            self.last_focus = focus;
            self.surface.reset_content_scroll();
            self.backdrop_dirty = true;
        }

        // ④ 输入分发（按上一帧版面命中）。
        let input_dirty = !self.input.pointers.is_empty() || !self.input.keys.is_empty();
        let pointers = self.input.pointers.clone();
        for pointer in &pointers {
            let (x, y) = (pointer.pos.x as f32, pointer.pos.y as f32);
            // 3D 槽位优先：指针落在槽位可视矩形里 → 驱动轨道相机 / 三轴把手 / 灯光把手 / 实体点选。
            if self.route_stage_pointer(pointer) {
                continue;
            }
            match pointer.kind {
                PointerKind::Down => {
                    self.surface.set_pointer(x, y);
                    self.surface.click(&mut self.state, x, y);
                }
                PointerKind::Move => {
                    self.surface.hover(&mut self.state, x, y);
                }
                PointerKind::Wheel => {
                    let delta = pointer.wheel_delta.y as f32;
                    self.surface.wheel(x, y, delta);
                }
                PointerKind::Up | PointerKind::Cancel => {}
            }
        }

        // ⑤ 声明 → 排版。
        let build_started = Instant::now();
        let state_ref = &self.state;
        let build = self.show.build;
        self.surface.build(|| build(state_ref));
        let build_ms = build_started.elapsed().as_secs_f32() * 1000.0;
        let layout_started = Instant::now();
        self.surface.layout();
        if std::env::var_os("GEOM23_W3_UI_PROBE").is_some_and(|v| !v.is_empty() && v != "0") {
            eprintln!(
                "W3_UI_DECLARE_PROBE frame={} build={:.3}ms layout={:.3}ms nodes={}",
                self.tick_index,
                build_ms,
                layout_started.elapsed().as_secs_f32() * 1000.0,
                self.surface.metrics().nodes,
            );
        }
        emit_step(
            step_log,
            "ui_declare_layout",
            step_mark.elapsed().as_secs_f64() * 1e3,
        );
        step_mark = Instant::now();

        // ⑥ 视口槽位 → 下游画面（3D 舞台 / 2D 画布）。
        let mut need3d: Option<(u32, u32)> = None;
        let mut need2d: Option<(u32, u32)> = None;
        let mut stage_rect: Option<[f32; 4]> = None;
        let mut stage_visible: Option<[f32; 4]> = None;
        for slot in self.surface.slots() {
            let visible = slot.rect.intersect(&slot.clip);
            if visible.w < 8.0 || visible.h < 8.0 {
                continue;
            }
            let pw = ((slot.rect.w * self.scale).round() as u32).max(64);
            let ph = ((slot.rect.h * self.scale).round() as u32).max(48);
            let (rw, rh) = if self.viewport_width > 0 && pw > self.viewport_width {
                let rw = self.viewport_width.max(64);
                let rh = ((rw as f32 * slot.rect.h / slot.rect.w.max(1.0)).round() as u32).max(48);
                (rw, rh)
            } else {
                (pw, ph)
            };
            match slot.config.dimension {
                ViewportDimension::Scene3D => {
                    stage_rect = Some([slot.rect.x, slot.rect.y, slot.rect.w, slot.rect.h]);
                    stage_visible = Some([visible.x, visible.y, visible.w, visible.h]);
                    need3d = Some(match need3d {
                        Some((w, h)) if w * h >= rw * rh => (w, h),
                        _ => (rw, rh),
                    });
                }
                ViewportDimension::Scene2D => {
                    need2d = Some(match need2d {
                        Some((w, h)) if w * h >= rw * rh => (w, h),
                        _ => (rw, rh),
                    });
                }
            }
        }
        self.stage_rect = stage_rect;
        self.stage_visible = stage_visible;
        let (run3d, run2d) = (self.show.run)(&self.state);
        if let Some((rw, rh)) = need3d {
            if self.stage.is_none() {
                let model = (self.show.stage)();
                let runtime = StageRuntime::new(model)?;
                self.stage = Some(runtime);
            }
            if self.stage_extent != (rw, rh) {
                self.stage_extent = (rw, rh);
                self.stage_image = None;
                self.stage_started = false;
            }
            let stage = self.stage.as_mut().expect("刚建好舞台运行时");
            if let Some(range) = stage.animation_range() {
                let target = if run3d || !self.stage_started {
                    if run3d {
                        crate::studio::stage_frame_at(elapsed, 24.0, range)
                    } else {
                        range.0
                    }
                } else {
                    stage.frame()
                };
                stage.set_frame(target)?;
                if !run3d {
                    self.stage_started = true;
                }
            }
            let converged = self.stage_image.is_some() && !run3d;
            let budget = if run3d {
                24.0
            } else if converged {
                0.0
            } else {
                80.0
            };
            if budget > 0.0 {
                let extent = Extent2D {
                    width: rw,
                    height: rh,
                };
                let update =
                    stage.step_render_into(extent, false, budget, &mut self.stage_image)?;
                if let Some(image) = update.image {
                    self.stage_image = Some(if image.width() == rw && image.height() == rh {
                        image
                    } else {
                        geom23_image::resample::resample(
                            &image,
                            (rw, rh),
                            geom23_image::kernel::ResampleMethod::Bilinear,
                        )
                        .map_err(|error| StudioError::new(format!("三维视口缩放失败：{error}")))?
                    });
                }
            }
            // 3D 槽位叠加层：选中把手（三轴 / 包围盒）+ 灯光把手图标画进槽位画面像素。
            if let Some(image) = self.stage_image.as_mut() {
                if let Some(camera) = crate::interaction3d::ViewCamera::from_orbit(
                    stage.orbit(),
                    f64::from(rw),
                    f64::from(rh),
                ) {
                    self.stage_selection.draw(image, &camera, stage.model());
                    self.stage_lamps.draw(image, &camera, stage.model());
                }
            }
        }
        emit_step(
            step_log,
            "slot_stage3d",
            step_mark.elapsed().as_secs_f64() * 1e3,
        );
        step_mark = Instant::now();
        if let Some((rw, rh)) = need2d {
            if self.canvas.is_none() {
                self.canvas = Some((self.show.canvas)());
            }
            if self.backdrop.is_none() || self.backdrop_extent != (rw, rh) {
                let canvas = self.canvas.as_ref().expect("刚建好画布");
                let backdrop = Backdrop::compile(canvas, rw, rh)?;
                self.backdrop = Some(backdrop);
                self.backdrop_extent = (rw, rh);
                self.cache = CompositionCache::new(4);
                self.scene2d_image = None;
                self.backdrop_source_frame = None;
                self.backdrop_dirty = true;
            }
            let backdrop = self.backdrop.as_mut().expect("刚建好画布");
            let fps = if backdrop.fps() > 0.0 {
                backdrop.fps()
            } else {
                24.0
            };
            let (start, end) = backdrop.time_range();
            let span = (end - start).max(0.0);
            let source_frame = (elapsed * fps).floor().max(0.0) as u64;
            let frame_no = if span > 0.0 {
                start + (elapsed * fps) % span
            } else {
                start
            };
            let frame_changed = self.backdrop_source_frame != Some(source_frame);
            let force_render = self.backdrop_dirty || input_dirty || self.scene2d_image.is_none();
            if run2d {
                if frame_changed || force_render {
                    backdrop.set_frame(frame_no)?;
                    let samples = crate::renderer::antialias::backdrop_samples();
                    self.scene2d_image = Some(backdrop.render(&mut self.cache, samples)?);
                    self.backdrop_source_frame = Some(source_frame);
                    self.backdrop_dirty = false;
                }
            } else if force_render {
                let samples = crate::renderer::antialias::backdrop_samples();
                self.scene2d_image = Some(backdrop.render(&mut self.cache, samples)?);
                self.backdrop_source_frame = Some(source_frame);
                self.backdrop_dirty = false;
            }
        }

        emit_step(
            step_log,
            "slot_backdrop2d",
            step_mark.elapsed().as_secs_f64() * 1e3,
        );
        step_mark = Instant::now();
        // ⑦ 界面落笔（槽位贴入下游画面）。
        let pixel_extent = Extent2D {
            width: lease.extent.width.max(1),
            height: lease.extent.height.max(1),
        };
        let need_alloc = self.frame_buf.as_ref().map_or(true, |buf| {
            buf.width() != pixel_extent.width || buf.height() != pixel_extent.height
        });
        if need_alloc {
            self.frame_buf = Some(geom23_scene2d::composite::blank(
                pixel_extent,
                Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ));
        }
        let images = ViewportImages {
            scene3d: self.stage_image.as_ref(),
            scene2d: self.scene2d_image.as_ref(),
        };
        let buf = self.frame_buf.as_mut().expect("刚建好帧缓冲");
        self.surface.paint(buf, images);
        emit_step(
            step_log,
            "ui_paint",
            step_mark.elapsed().as_secs_f64() * 1e3,
        );
        step_mark = Instant::now();

        // ⑧ 读数回填 + 快照留底 + SDK `Presenter` 编码与上屏（像素零拷贝乒乓换缓冲）。
        let frame_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        if !warmup {
            self.publish_readout(frame_ms, build_ms);
        }
        if !warmup && self.snapshot.is_some() {
            self.last_image = self.frame_buf.clone();
        }
        let image = self.frame_buf.take().expect("刚画好帧");
        let extent = Extent2D {
            width: image.width(),
            height: image.height(),
        };
        let next = self
            .present
            .load_frame(extent, image.into_data())
            .map_err(|error| StudioError::new(error.message().to_owned()))?;
        self.frame_buf = Some(next);
        emit_step(step_log, "encode", step_mark.elapsed().as_secs_f64() * 1e3);
        step_mark = Instant::now();
        self.present
            .present(&mut self.host)
            .map_err(|error| StudioError::new(error.message().to_owned()))?;
        emit_step(step_log, "present", step_mark.elapsed().as_secs_f64() * 1e3);
        emit_step(
            step_log,
            "frame_total",
            frame_start.elapsed().as_secs_f64() * 1e3,
        );
        if !warmup {
            frame.record(
                self.tick_index,
                elapsed,
                frame_ms as f64,
                pixel_extent.width,
                pixel_extent.height,
            );
        }

        if warmup {
            return Ok(false);
        }
        let close = self.close
            || self
                .frame_limit
                .is_some_and(|limit| self.tick_index >= limit);
        if close {
            self.finished = true;
            self.write_snapshot();
            let metrics = self.surface.metrics();
            println!(
                "[geom23_showcase] 窗口已关闭：{} 帧 / {elapsed:.2} s，均值 {:.1} ms/帧，界面 {} 个节点（排版 {:.2} ms / 落笔 {:.2} ms）",
                self.tick_index,
                elapsed * 1000.0 / self.tick_index.max(1) as f64,
                metrics.nodes,
                metrics.layout_ms,
                metrics.paint_ms
            );
        }
        Ok(close)
    }
}

/// 逐帧步骤打点（只在 `GEOM23_STEP_LOG=1` 时写 stderr，格式与 Runtime2d / Runtime3d 一致）。
fn emit_step(enabled: bool, name: &str, ms: f64) {
    if enabled {
        eprintln!("step_log\t{name}\t{ms:.3}\tok");
    }
}

/// PNG 编码并落盘：编码与写入统一走 SDK `geom23_io::image_io::write_png`（无根 `SandboxFs`）。
fn write_png(path: &Path, image: &ImageBuffer) -> Result<usize, StudioError> {
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    geom23_io::image_io::write_png(&mut fs, &path.to_string_lossy(), image)
        .map_err(|error| StudioError::new(format!("写 {} 失败：{error}", path.display())))
}
