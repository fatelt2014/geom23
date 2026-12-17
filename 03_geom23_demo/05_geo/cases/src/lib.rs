// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**五十万立方体案例**——场景里随机放下 500,000 个立方体，接内置视口渲染器
//!   （`BuiltinViewport`，默认 GPU / Vulkan），面板照 `demo_ui::Perf` 模板填数。
//! 参数和返回：`app()` 交 `Box<dyn App>`；`run()` 单开一路。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --release`；
//!   `GEOM23_CUBES=500000`（改件数）、`GEOM23_CUBES_SEED=7`（换一批随机）、
//!   `GEOM23_CUBES_KIND=cpu|vulkan|gles`（改执行链）、`GEOM23_WINDOW=1280x800`、`GEOM23_FRAMES=N`。
//!
//! ## 这个案例在验什么
//!
//! 用户的原话是「随机放下 500,000 个立方体，场景接入渲染器，默认用内置视口渲染器」。
//! 500,000 × 12 面 = **600 万三角形**，这是本仓第一次真的把量级推到这个数量级，
//! 所以它同时验证三件事：
//!
//! 1. **合批够不够**：50 万份 `Item` 是 50 万次绘制调用（`push_constants + draw_indexed`），
//!    与三角形数无关地慢；烘成 100 多份静态合批之后，GPU 一次提交就推完 600 万面。
//! 2. **几何缓存吃不吃得到**：`gpu/viewport.rs` 的 `Shape` 按「数组地址 + 长度」缓存摊平结果。
//!    本案例的块一直活着、地址不变 ⇒ 摊平只发生一次；每帧只做「实例表 + 推送常量」。
//!    面板上「逻辑」那一格就是这条链的真实成本。
//! 3. **CPU 档的诚实上限**：600 万面喂软光栅不是「慢一点」，是每帧好几秒。所以 CPU 档
//!    按距离只交最近的若干块，并在面板里**写明交了几块**——不假装它跑得动全部。
//!
//! ## 刻意不做的事
//!
//! 不做阴影、不做拾取、不做光追、不做抗锯齿——这个案例只要「量级 + 一条干净的提交链」。
//! 阴影要阴影贴图（`raster` 那台），光追要 BVH 重建 600 万面（`raytrace` 那台），
//! 都会把「50 万个立方体到底怎么提交」这个主题冲淡。

mod scene;
/// 终端打点 + 作用域计时：主案例与六个 mini 共用（原来各写一份）。
mod report;
/// 六管线小案例的共享内核（instanced–stream 六个 bin 各取一个 `Pipeline`）。
pub mod cases;

use std::time::Instant;

use geom23_core::error::Result;
use geom23_core::math::Color;
use geom23_core::time::{FrameRange, FrameRate};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::playback::Playback;
use geom23_engine::runner;
use geom23_engine::scheduler::{Cut, Driver, FrameInputs, Scheduler, Stage};
use geom23_platform::event::{Event, Key, KeyEvent, KeyState, MouseButton, MouseEvent};
use geom23_render::pipeline::SurfaceParams;

use geom23_3d::culling::{self, ChunkCull, Hiz};
use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind, Mode, Plan};
use geom23_demo_ui::env;
use geom23_pipeline::viewport::ViewRect;

/// 立方体材质：糙一点，堆在一起才看得出前后层次；单面（§27.3）。
const SHADING_CUBE: SurfaceParams = SurfaceParams {
    metallic: 0.0,
    roughness: 0.55,
    double_sided: SurfaceParams::DEFAULT_DOUBLE_SIDED,
    ior: SurfaceParams::DEFAULT_IOR,
    specular_color: SurfaceParams::DEFAULT_SPECULAR_COLOR,
    use_specular_workflow: false,
};


/// CPU 档最多交多少**面**（≈ 老口径「24 块 × 2048 立方体」的 589,824 面）。
///
/// 预算按面算而不是按块/立方体算：先选 LOD 档、再按到眼距离累计**选完档之后**的面数。
/// 远块因此能以 L2（每块 6,134 面而不是 24,576）进来——画面是完整的，面数还在预算内，
/// 这才是 LOD 在默认视图里真正赚钱的方式；按块或按立方体截，只会把远块整个丢掉，
/// 于是留下的一律是近处 0 档块，LOD 永远选不到粗档。
const CPU_TRIS: u64 = 600_000;
/// LOD 选层容差（屏幕像素）：几何误差投到屏幕上不超过它就不用更细的档。
const LOD_TOLERANCE_PX: f32 = 2.0;

/// 浮动算在哪：一条是本案例自己的开关（`V`），两档画面同一个观感，差别在**谁做三角运算**。
///
/// * [`FloatMode::Shader`]：CPU 只写 `(t, 振幅)`，`sin` 与逐顶点加法在 `scene.vert.spv` 里。
///   248 块一次三角运算都不做，帧内浮动成本 ≈ 0；相位 / 角速度按实例序号在 SDK 里错开。
/// * [`FloatMode::Matrix`]：CPU 每帧给每块算一个 `Mat4::translation`，浮动的全部成本在这。
///   这是 GPU 通道造出来之前的写法，留作对照——同一个开关在两档上的画面几乎一样，
///   面板上的「动画」耗时才是这开关真正的差别。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatMode {
    Shader,
    Matrix,
}

impl FloatMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shader => "GPU 顶点着色器",
            Self::Matrix => "CPU 通道组 SoA",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Shader => Self::Matrix,
            Self::Matrix => Self::Shader,
        }
    }

    pub fn id(self) -> u8 {
        match self {
            Self::Shader => 0,
            Self::Matrix => 1,
        }
    }

    pub fn of_id(id: u8) -> Self {
        if id == 1 {
            Self::Matrix
        } else {
            Self::Shader
        }
    }
}

/// `GEOM23_CUBES_FLOAT=shader|matrix`：默认 GPU（着色器），留 `matrix` 做对照。
fn float_mode_from_env() -> FloatMode {
    match std::env::var("GEOM23_CUBES_FLOAT").ok().as_deref().map(str::trim) {
        Some("matrix") | Some("cpu") => FloatMode::Matrix,
        _ => FloatMode::Shader,
    }
}

/// 视锥剔除开关：`GEOM23_CUBES_FRUSTUM=0` 关（默认开）。
///
/// 读开关这件事本身归 `demo_ui::env`（`demo_performancetest` 用同一份）：
/// 原来本文件有一份 `env_flag`、`demo_performancetest` 有一份 `env_usize`，
/// 三处 `0/false/off` 列表还不完全一致——同一个变量在两个案例里语义不同，读数就没法互相印证。
fn frustum_enabled() -> bool {
    env::flag("GEOM23_CUBES_FRUSTUM", true)
}

/// Hi-Z 遮挡剔除开关：`GEOM23_CUBES_HIZ=0`（或 `GEOM23_HIZ=0`）关（默认开）。
fn hiz_enabled() -> bool {
    env::flag("GEOM23_CUBES_HIZ", true) && env::flag("GEOM23_HIZ", true)
}

/// 块预算覆盖：`GEOM23_CUBES_BUDGET=<n>`；`0` / `off` / `max` = 不限（`None` 走案例默认档）。
///
/// 「没设」与「设成 0」必须分开：前者走默认预算，后者是真的不截断。
fn budget_override() -> Option<usize> {
    env::budget("GEOM23_CUBES_BUDGET")
}

/// 参数面板的动作键（面板只出数据，落回哪个字段由案例按 key 认）。
const K_CUBES_TEXT: &str = "cubes.count";
const K_CUBES_APPLY: &str = "cubes.apply";
const K_FLOAT_MODE: &str = "cubes.float";

/// 输入框原文 → 非负整数：吃掉逗号 / 空格 / 下划线（`1,200,000` 与 `1200000` 等价）。
///
/// 空串或全是非数字返回 `None`，**默认值由调用方给**——主案例落回 `CUBES_DEFAULT`，
/// 六个 mini 落回各自的 `Pipeline::defaults()`。这份解析原来在主案例与 `cases.rs` 各写一份。
pub(crate) fn parse_count(text: &str) -> Option<usize> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<usize>().ok()
}

/// 输入框原文 → 立方体数量：非数字或 0 落回当前默认，结果夹在 `1 ..= 2_000_000`
/// （与 `GEOM23_CUBES` 同一上限）。
fn parse_cubes(text: &str) -> usize {
    parse_count(text)
        .filter(|&n| n > 0)
        .map(|n| n.clamp(1, 2_000_000))
        .unwrap_or(scene::CUBES_DEFAULT)
}

/// 浮动振幅（米）：两种算法共用同一个数，画面才可比。
const FLOAT_AMP: f32 = 0.42;

/// 案例状态。
pub struct CubesCase {
    scene: scene::Scene,
    /// 内置视口渲染器（三条执行链 + 三种显示模式）。
    view: BuiltinViewport,
    /// 当前显示模式（`W` 键轮转）：面板要写它，所以案例侧自己记一份。
    mode: Mode,
    viewport: (u32, u32),
    frames: u64,
    /// 上一帧的时刻：浮动动画的 `dt` 由它算（不看墙钟的绝对时间）。
    last_tick: Instant,
    /// 统一时间轴：`t` 由「整数帧号 × 帧率」导出，案例自己不再累加浮点秒。
    play: Playback,
    /// 九段调度：本帧要不要重采通道、要不要重合成，由它按输入掩码判（不是案例硬编码）。
    sched: Scheduler,
    /// 上一帧时间轴真的走了（`Playback::advance` 的 `changed`）——即 `FrameInputs::time`。
    time_ran: bool,
    dragging: bool,
    cursor_pt: (f32, f32),
    smooth_ms: f32,
    /// 每帧 CPU 成本（逻辑 + 画，剔除等屏）：退出时按 `00_doc/00_必读/03_geom23 USD 规范.md` §7.3 口径
    /// 出中位与 p99，供 `tools/bench.ps1` 直接读。没有这张表，P2 就永远只能靠肉眼。
    cpu_ms: Vec<f32>,
    /// 本帧真交出去的块下标（`cull_chunks` 的复用缓冲，零分配）。
    picked: Vec<u32>,
    /// 与 `picked` 同序的每块浮动参数 `[振幅, 相位, 角速度]`（复用缓冲，零分配）。
    ///
    /// GPU 档把它整表交给 `BuiltinViewport::set_shader_anim`；渲染器只查表、不派生，
    /// 所以同一条动画在 CPU / GPU 两档是同一份参数（`04_架构与依赖规则.md` §12.8 纪律 1）。
    anim_row: Vec<[f32; 3]>,
    /// 本帧真交出去的块数（面板「提交块数」读它）。
    drawn_chunks: usize,
    /// 本帧块级剔除读数：视锥 / 遮挡剔掉多少、预算后保留多少。
    cull: ChunkCull,
    /// 上一帧深度缓冲（Hi-Z 输入）：只有 CPU 链出图后回读；GPU 链像素不在 CPU 侧，不回读。
    depth_prev: Vec<f32>,
    depth_size: (u32, u32),
    /// 由上一帧深度建的金字塔；首帧 / 尺寸变了时为空（遮挡剔除这一帧跳过）。
    hiz: Option<Hiz>,
    /// 本帧每块选中的 LOD 档（与 `picked` 同序）；面板按它统计各档块数与面数。
    lod_levels: Vec<usize>,
    /// 上次量到的「从场景到提交」耗时（毫秒）。
    t_draw: f32,
    /// 分段：块级剔除（含世界包围盒重算）耗时（毫秒）。
    t_cull: f32,
    /// 分段：拼 `Item`（LOD 选层 + 模型阵查表）耗时（毫秒）。
    t_items: f32,
    /// 分段：`view.draw`（真正画的那一段）耗时（毫秒）。
    t_raster: f32,
    /// 分段：CPU 深度回读 + Hi-Z 金字塔耗时（毫秒）。
    t_depth: f32,
    /// 上次量到的通道采样耗时（毫秒）：把九条轴求值写进扁平缓冲。
    t_sample: f32,
    /// 上次量到的脏节点合成耗时（毫秒）：只把变化的节点写成 `Mat4`。
    t_compose: f32,
    /// 本帧标脏的节点数（= 需要重合成的节点数）。
    anim_dirty: usize,
    /// 本帧实际合成的节点数。
    anim_composed: usize,
    /// 浮动算在哪：GPU（顶点着色器）/ CPU（通道组 + 扁平缓冲）。`V` 键切换。
    float_mode: FloatMode,
    /// 参数面板（数量输入框 + 刷新 + 浮动档）。
    panel_settings: geom23_demo_ui::Panel,
    /// 数量输入框里的原文（用户打进去的样子，点刷新才解析）。
    cubes_input: String,
    /// 上一次重建耗时（毫秒）：面板上要如实说「换数量要付多少」。
    rebuild_ms: f32,
    /// 上一帧输入框是否接管了键盘（是则本帧快捷键让路）。
    typing: bool,
    overlay: geom23_demo_ui::Overlay,
    parts_meter: geom23_demo_ui::perf::PartsMeter,
    window: geom23_demo_ui::Panel,
}

impl CubesCase {
    pub fn new() -> Self {
        let cubes = std::env::var("GEOM23_CUBES")
            .ok()
            .and_then(|t| t.trim().parse::<usize>().ok())
            .unwrap_or(scene::CUBES_DEFAULT)
            .clamp(1, 2_000_000);
        let t0 = Instant::now();
        let scene = scene::Scene::new(cubes);
        let mode = mode_from_env();
        let bake_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let case = Self {
            scene,
            view: view_from_env(mode),
            mode,
            viewport: (0, 0),
            frames: 0,
            last_tick: Instant::now(),
            play: {
                // 30 fps 只是「帧号 ↔ 秒」的换算刻度：本案例播的是连续浮动，
                // 不切片、不卡帧，所以给了 0..u64::MAX 的开放区间并不循环。
                let mut play = Playback::new(FrameRate::FPS_30);
                play.set_range(FrameRange::new(0, u64::MAX));
                play.set_looping(false);
                play.play();
                play
            },
            sched: Scheduler::new(),
            time_ran: false,
            dragging: false,
            cursor_pt: (0.0, 0.0),
            smooth_ms: 0.0,
            cpu_ms: Vec::new(),
            picked: Vec::new(),
            anim_row: Vec::new(),
            drawn_chunks: 0,
            cull: ChunkCull::default(),
            depth_prev: Vec::new(),
            depth_size: (0, 0),
            hiz: None,
            lod_levels: Vec::new(),
            t_draw: 0.0,
            t_cull: 0.0,
            t_items: 0.0,
            t_raster: 0.0,
            t_depth: 0.0,
            t_sample: 0.0,
            t_compose: 0.0,
            anim_dirty: 0,
            anim_composed: 0,
            float_mode: float_mode_from_env(),
            panel_settings: geom23_demo_ui::Panel::sized([0.0, 0.0], [330.0, 240.0]),
            cubes_input: cubes.to_string(),
            rebuild_ms: bake_ms,
            typing: false,
            overlay: geom23_demo_ui::Overlay::new(),
            parts_meter: geom23_demo_ui::perf::PartsMeter::new(),
            // 15 用户定：性能参数默认在视窗右边展开，其余面板最小化在底部。
            window: geom23_demo_ui::Panel::sized([0.0, 0.0], [360.0, 760.0])
                .right()
                .expanded(),
        };
        eprintln!(
            "case: 五十万立方体 · 执行链 {} · {} 个立方体 · {} 块 · {} 面 · {} 顶点 · {:.0} MB · 烘 {} ms",
            case.view.kind().label(),
            case.scene.cubes,
            case.scene.chunk_count(),
            case.scene.total_triangles(),
            case.scene.total_vertices(),
            case.scene.bytes() as f64 / (1024.0 * 1024.0),
            bake_ms,
        );
        // 台架诊断：预设机位 + 块盒覆盖范围（剔除粒度对账）+ LOD 各档合并后顶点 / 面数。
        let (amin, amax, halves) = case.scene.aabb_summary();
        let mut half_sorted = halves.clone();
        half_sorted.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let half_min = half_sorted.first().copied().unwrap_or(0.0);
        let half_med = half_sorted.get(half_sorted.len() / 2).copied().unwrap_or(0.0);
        let half_max = half_sorted.last().copied().unwrap_or(0.0);
        eprintln!(
            "rig: {} · 场景盒 [{:.2}, {:.2}, {:.2}] – [{:.2}, {:.2}, {:.2}] · 块半对角 min/med/max {:.2}/{:.2}/{:.2} m",
            case.scene.rig_name(),
            amin.x, amin.y, amin.z,
            amax.x, amax.y, amax.z,
            half_min, half_med, half_max,
        );
        let lod_sum = case.scene.lod_summary();
        if let Some(first) = lod_sum.first() {
            eprintln!("LOD 链首块各档 (顶点, 三角): {first:?}");
        }
        let mut by_level: Vec<(usize, u64)> = Vec::new();
        for chain in &lod_sum {
            for (li, &(_v, t)) in chain.iter().enumerate() {
                while by_level.len() <= li {
                    by_level.push((0, 0));
                }
                by_level[li].0 += 1;
                by_level[li].1 += t as u64;
            }
        }
        if !by_level.is_empty() {
            let agg = by_level
                .iter()
                .enumerate()
                .map(|(li, (n, t))| format!("档{li}: {n}块/{t}面"))
                .collect::<Vec<_>>()
                .join(" · ");
            eprintln!("LOD 全场景汇总: {agg}");
        }
        case
    }

    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.window.hit(x, y)
    }

    fn pump(&mut self, frame: &Frame<'_>) -> bool {
        let (_, h_pt) = frame.size();
        // `GEOM23_CUBES_NONAV=1`：忽略鼠标（截图 / 无人值守跑帧用）。
        // 为什么要它：窗口一露头，鼠标正好压在 3D 区时滚轮会给相机几档缩放，
        // 截图就变成「贴在方块堆里」。诊断开关只关输入，不动任何渲染逻辑。
        let nav = std::env::var_os("GEOM23_CUBES_NONAV").is_none();
        let mut close = false;
        for ev in frame.events() {
            // 输入框有焦点：按键全归它（否则往数量里打 `1`/`2` 会顺手切执行链）。
            if self.typing && matches!(ev, Event::Key(_)) {
                continue;
            }
            match ev {
                Event::Close => close = true,
                Event::Mouse(MouseEvent::Button { .. }) if !nav => {}
                Event::Mouse(MouseEvent::Moved { .. }) if !nav => {}
                Event::Mouse(MouseEvent::Button {
                    button: MouseButton::Left,
                    state,
                    x_pt,
                    y_pt,
                    ..
                }) => {
                    self.dragging =
                        *state == KeyState::Pressed && !self.ui_hit(*x_pt, *y_pt);
                }
                Event::Mouse(MouseEvent::Moved {
                    delta_x,
                    delta_y,
                    x_pt,
                    y_pt,
                    ..
                }) => {
                    self.cursor_pt = (*x_pt, *y_pt);
                    if self.dragging && !self.ui_hit(*x_pt, *y_pt) {
                        self.scene.orbit(*delta_x, *delta_y, h_pt);
                    }
                }
                Event::Mouse(MouseEvent::Wheel { dy, lines, .. }) => {
                    if !self.ui_hit(self.cursor_pt.0, self.cursor_pt.1) {
                        self.scene.zoom(*dy, *lines);
                    }
                }
                Event::Key(KeyEvent {
                    key: Key::Escape,
                    state: KeyState::Pressed,
                    ..
                }) => close = true,
                Event::Key(KeyEvent {
                    key: Key::Home,
                    state: KeyState::Pressed,
                    ..
                }) => self.scene.reset(),
                Event::Key(KeyEvent {
                    key: Key::KeyW,
                    state: KeyState::Pressed,
                    ..
                }) => {
                    self.mode = self.mode.next();
                    self.view.cycle_mode();
                }
                Event::Key(KeyEvent {
                    key: Key::Space,
                    state: KeyState::Pressed,
                    ..
                }) => self.scene.paused = !self.scene.paused,
                // `V`：浮动算在哪——GPU（顶点着色器 sin）↔ CPU（通道组 SoA + 扁平缓冲）。
                Event::Key(KeyEvent {
                    key: Key::KeyV,
                    state: KeyState::Pressed,
                    ..
                }) => self.float_mode = self.float_mode.next(),
                Event::Key(KeyEvent {
                    key: Key::F1,
                    state: KeyState::Pressed,
                    ..
                }) => { self.window.toggle(); }
                Event::Key(KeyEvent {
                    key,
                    state: KeyState::Pressed,
                    ..
                }) if kind_of_key(*key).is_some() => {
                    if let Some(kind) = kind_of_key(*key) {
                        self.view.set_kind(kind);
                    }
                }
                _ => {}
            }
        }
        close
    }

    fn resize(&mut self, px: (u32, u32)) {
        self.viewport = px;
        // 不做抗锯齿：软目标 = 客户区物理像素，面板上的「像素」与「面数」两个数才干净。
        self.view.resize((px.0.max(1), px.1.max(1)));
    }

    fn draw(&mut self, frame: &mut Frame<'_>) {
        let t0 = Instant::now();
        let (rw, rh) = self.viewport;
        let aspect = rw as f32 / rh.max(1) as f32;
        let cam = self.scene.camera(aspect);
        let sky = self.scene.sky();
        let sky_tint = self.scene.sky_tint();
        let lights: Vec<geom23_render::light::Light> =
            geom23_demo_light::Lighting::fold(self.scene.lights());

        // 提交哪几块：块级剔除链（视锥 → Hi-Z 遮挡 → 预算截断），开关见文件尾的环境变量。
        // GPU 档全交（预算不限），CPU 档按距离只交最近的若干块（理由见文件头）。
        let eye = self.scene.eye();
        let matrix_mode = self.float_mode == FloatMode::Matrix;
        let frustum = if frustum_enabled() { Some(cam.frustum()) } else { None };
        let occluder = if hiz_enabled() {
            self.hiz.as_ref().map(|h| (h, cam.view_projection(), rw, rh))
        } else {
            None
        };
        // 块级预算只留给实验开关：默认不按块截（块已经空间化了，按块截会把画面截空），
        // CPU 档改为下面「先选档、再按面预算截最近的块」。
        let budget = budget_override().unwrap_or(usize::MAX);
        let world_aabbs = self.scene.world_aabbs(matrix_mode);
        let tc0 = Instant::now();
        let sc_cull = geom23_core::profile::scope::scope("cubes.cull");
        self.cull = culling::cull_chunks(
            &world_aabbs,
            self.scene.spheres(),
            eye,
            frustum.as_ref(),
            occluder,
            budget,
            &mut self.picked,
        );
        self.t_cull = tc0.elapsed().as_secs_f32() * 1000.0;
        drop(sc_cull);
        // 选档先于截断：预算按「选完档之后的面数」算，远块才会以粗档的低面数进来。
        let mut levels: Vec<usize> = Vec::with_capacity(self.picked.len());
        for &index in &self.picked {
            let level = self
                .scene
                .lod_chain(index as usize)
                .map(|chain| {
                    chain.select(
                        eye,
                        &world_aabbs[index as usize],
                        rh.max(1) as f32,
                        cam.perspective().fov_y_rad,
                        LOD_TOLERANCE_PX,
                    )
                })
                .unwrap_or(0);
            levels.push(level);
        }
        self.lod_levels = levels;
        if self.view.kind() == Kind::Cpu && budget_override().is_none() {
            self.limit_picked_by_tris(eye, CPU_TRIS);
        }
        self.drawn_chunks = self.picked.len();

        let mut items: Vec<Item<'_>> = Vec::with_capacity(self.picked.len());
        let ti0 = Instant::now();
        let sc_items = geom23_core::profile::scope::scope("cubes.items");
        let t = self.scene.t;
        // GPU 档：把 (t, 每块 [振幅, 相位, 角速度]) 交给顶点着色器，几何保持世界空间静态
        // （模型阵 = 单位阵）。参数由场景按提交顺序给全，`set_shader_anim` 只查表、不派生。
        // CPU 档：清掉着色器位移，改为每块算一个平移矩阵。
        let shader_anim = self.float_mode == FloatMode::Shader;
        if shader_anim {
            self.scene.anim_params(&self.picked, &mut self.anim_row);
            self.view.set_shader_anim(t, &self.anim_row);
        } else {
            self.view.set_shader_anim(0.0, &[]);
        }
        // 九段调度（`02` §12.3 / §12.5）：本帧的输入只有「统一时间轴」这一路，
        // 传播规则 → 时间变了就脏 S1 求值、S3 世界、S4 包围体、S5 加速结构、S6 可见性。
        // 时间没走的那一帧，`plan.runs(Stage::Eval)` 直接是 false，下面整段求值就不跑——
        // 这是**真实分支**（看得见省下来的时间），不是把注释写在死代码上。
        // 驱动与分界点如实按执行链给：CPU 档一刀切在最后，GPU 档最多切到 S7 提交。
        let driver = match self.view.kind() {
            Kind::Cpu => Driver::Cpu,
            Kind::Vulkan => Driver::Vulkan,
            Kind::Gles => Driver::Gles,
        };
        let cut = if driver.is_gpu() {
            Cut::At(Stage::Submit)
        } else {
            Cut::AllCpu
        };
        let inputs = FrameInputs {
            // 首帧强制求值一次：否则变换缓冲还是初始值，画面第一帧会「慢半拍」。
            time: self.time_ran || self.frames <= 1,
            ..FrameInputs::NONE
        };
        let plan = self.sched.begin(inputs, driver, cut);

        // 「动画」这格拆成两段量，两段就是通道化之后的两个真实阶段：
        //   ① 采样：九条轴按 SoA 求值，写进扁平缓冲（静态轴不进循环、保持段跳过）；
        //   ② 合成：只把本帧变动的节点（脏节点）写成 `Mat4`，纯平移时走快速路径。
        // 着色器档这两段都是空的（0.000 ms）——位移在 `scene.vert.spv` 里，CPU 一个矩阵都不算。
        let tf0 = Instant::now();
        let (dirty, composed) = if shader_anim || !plan.runs(Stage::Eval) {
            (0usize, 0usize)
        } else {
            let dirty = self.scene.anim.sample(t);
            let ts = tf0.elapsed().as_secs_f32() * 1000.0;
            self.t_sample = ts;
            let tc0 = Instant::now();
            let composed = self.scene.anim.compose();
            self.t_compose = tc0.elapsed().as_secs_f32() * 1000.0;
            (dirty, composed)
        };
        if shader_anim || !plan.runs(Stage::Eval) {
            self.t_sample = 0.0;
            self.t_compose = 0.0;
        }
        self.anim_dirty = dirty;
        self.anim_composed = composed;
        // 档位在这之前就选好了（预算要用它），这里逐个取用，不再重算。
        for (slot, &index) in self.picked.iter().enumerate() {
            let chunk = &self.scene.chunks[index as usize];
            let model = if shader_anim {
                geom23_core::math::Mat4::IDENTITY
            } else {
                self.scene.anim.buffer().model[index as usize]
            };
            // 离线预烘的 LOD 三档：档位已按屏幕误差选好；没烘链时退回块本体（0 档）。
            let level = self.lod_levels.get(slot).copied().unwrap_or(0);
            let mesh = self
                .scene
                .lod_chain(index as usize)
                .and_then(|c| c.level(level))
                .map(|m| m.view())
                .unwrap_or_else(|| chunk.view());
            items.push(Item {
                mesh,
                model,
                base: chunk.color,
                surface: SHADING_CUBE,
                texture: None,
                tint: [1.0, 1.0, 1.0],
            });
        }
        self.t_items = ti0.elapsed().as_secs_f32() * 1000.0;
        drop(sc_items);
        let tr0 = Instant::now();
        let plan = Plan {
            cam: &cam,
            render: self.viewport,
            view: None::<ViewRect>,
            viewport: self.viewport,
            items: &items,
            sky,
            sky_tint: Some(sky_tint),
            skylight: true,
            lights: &lights,
            cull: None,
            handles: None,
            handles_on_top: false,
        };
        let gpu_painted = self.view.draw(frame, &plan);
        self.t_raster = tr0.elapsed().as_secs_f32() * 1000.0;
        let t_draw_only = t0.elapsed().as_secs_f32() * 1000.0;
        self.t_draw = t_draw_only;
        if gpu_painted {
            // GPU 档由交换链直出：像素不在 CPU 侧，`present_bgra` 必须跳过；深度也不回读。
            return;
        }
        // CPU 链出图后回读深度：下一帧的 Hi-Z 遮挡剔除拿它建金字塔。
        let td0 = Instant::now();
        self.snapshot_depth();
        self.t_depth = td0.elapsed().as_secs_f32() * 1000.0;
        self.t_draw = t0.elapsed().as_secs_f32() * 1000.0;
        let (out, ow, oh) = {
            let target = self.view.target();
            (target.pixels(), target.width(), target.height())
        };
        frame.present_bgra(out, ow, oh);
    }

    /// CPU 档按「最近的块」截到 `cap` 个**面**（按已选好的 LOD 档计）。
    ///
    /// 这是「先选档、再截断」的那一半：远块以 L2/L1 的低面数参与竞争，预算内能装下
    /// 更多块——画面完整、面数受控，LOD 的收益才体现在默认视图里。
    fn limit_picked_by_tris(&mut self, eye: geom23_core::math::Vec3, cap: u64) {
        let total: u64 = self
            .picked
            .iter()
            .zip(self.lod_levels.iter())
            .map(|(&i, &l)| self.scene.lod_triangles(i as usize, l))
            .sum();
        if total <= cap {
            return;
        }
        let mut slots: Vec<usize> = (0..self.picked.len()).collect();
        slots.sort_unstable_by(|&a, &b| {
            let da = self.scene.spheres()[self.picked[a] as usize].distance_to(eye);
            let db = self.scene.spheres()[self.picked[b] as usize].distance_to(eye);
            da.partial_cmp(&db)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        let mut keep = vec![false; self.picked.len()];
        let mut acc = 0u64;
        for slot in slots {
            if acc >= cap {
                break;
            }
            acc += self
                .scene
                .lod_triangles(self.picked[slot] as usize, self.lod_levels[slot]);
            keep[slot] = true;
        }
        let mut picked = Vec::with_capacity(self.picked.len());
        let mut levels = Vec::with_capacity(self.picked.len());
        for (slot, &index) in self.picked.iter().enumerate() {
            if keep[slot] {
                picked.push(index);
                levels.push(self.lod_levels[slot]);
            }
        }
        // 提交顺序仍按块下标：共面重叠的画法依赖它。
        self.picked = picked;
        self.lod_levels = levels;
    }

    /// 本帧真交出去的三角形数（面板「渲染总面数」）：按各块选中的 LOD 档取面数。
    fn drawn_triangles(&self) -> u64 {
        self.picked
            .iter()
            .zip(self.lod_levels.iter())
            .map(|(&i, &level)| self.scene.lod_triangles(i as usize, level))
            .sum()
    }

    /// 回读上一帧 CPU 目标的深度并建 Hi-Z 金字塔。
    ///
    /// 只在 CPU 链出图后调：GPU 链的像素在交换链上，`target()` 里是占位旧深度，
    /// 拿它建金字塔会把没被挡住的块误判成遮挡。这里只存上一帧深度，不做可见性缓冲。
    ///
    /// 两道闸：**遮挡剔除关掉时整段不跑**（`GEOM23_CUBES_HIZ=0` 时这笔开销是纯支出，
    /// 实测 12–30 ms/帧）；开着时深度按 `copy_from_slice` 复用同一块缓冲，不再 `to_vec` 新建。
    fn snapshot_depth(&mut self) {
        if !hiz_enabled() {
            self.hiz = None;
            self.depth_prev.clear();
            self.depth_size = (0, 0);
            return;
        }
        let target = self.view.target();
        let w = target.width();
        let h = target.height();
        let depth = target.depth();
        if w == 0 || h == 0 || depth.len() != (w * h) as usize {
            self.hiz = None;
            return;
        }
        if self.depth_prev.len() != depth.len() {
            self.depth_prev.resize(depth.len(), 0.0);
        }
        self.depth_prev.copy_from_slice(depth);
        self.depth_size = (w, h);
        // 软光栅深度是 reverse-Z（近=1、远=0，见 soft/viewport.rs 的 depth 文档），
        // 必须走 from_depth_reverse_z 内部翻成「远者为大」；早先误用 from_depth，
        // 与 screen_rect 返回的标准深度（近=0）不在一个量纲，遮挡判定实际不生效。
        self.hiz = Some(Hiz::from_depth_reverse_z(
            &self.depth_prev,
            w as usize,
            h as usize,
            0.001,
        ));
    }

    fn ui(&mut self, frame: &mut Frame<'_>) {
        let stats = self.view.stats();
        let (vw, vh) = self.viewport;
        let total = self.scene.total_triangles();
        let mb = self.scene.bytes() as f64 / (1024.0 * 1024.0);
        let renderer = geom23_demo_ui::perf::viewport(self.mode.label());
        let driver = geom23_demo_ui::perf::driver(
            self.view.kind() != Kind::Cpu,
            Some(self.view.kind().label()),
        );
        let mut buckets: Vec<u8> = self.scene.chunks.iter().map(|c| c.bucket).collect();
        buckets.sort_unstable();
        buckets.dedup();
        let mut extra = vec![
            format!(
                "立方体：{} 个 · 块 {}（空间格 × 色桶）· 每块 {:.0} 个 · 色桶 {}",
                self.scene.cubes,
                self.scene.chunk_count(),
                self.scene.cubes as f64 / self.scene.chunk_count().max(1) as f64,
                buckets.len()
            ),
            format!(
                "提交块数：{} / {}（CPU 档交面上限 {}）· 立方体 {}",
                self.drawn_chunks,
                self.scene.chunk_count(),
                CPU_TRIS,
                self.picked
                    .iter()
                    .map(|&i| self.scene.chunks[i as usize].cubes)
                    .sum::<usize>()
            ),
            format!("剔除：{}", self.cull.note()),
            {
                let l0 = self.lod_levels.iter().filter(|&&l| l == 0).count();
                let l1 = self.lod_levels.iter().filter(|&&l| l == 1).count();
                let l2 = self.lod_levels.iter().filter(|&&l| l >= 2).count();
                format!("LOD：0/1/2 档 {}/{}/{} · 交面 {}", l0, l1, l2, self.drawn_triangles())
            },
            format!("顶点：{} · 几何 {:.0} MB", self.scene.total_vertices(), mb),
            format!("剔除：{} 面", stats.culled),
            format!(
                "浮动：t={:.1}s · 幅度 ±{:.2} m{}",
                self.scene.t,
                FLOAT_AMP,
                if self.scene.paused { " · 已暂停" } else { "" }
            ),
            // 「动画」这一行就是 GPU / CPU 开关的验收依据，而且 CPU 档再拆成两个真实阶段：
            //   采样（九条轴 SoA 求值 → 扁平缓冲）与合成（只把脏节点写成 Mat4）。
            // 拼 `Item` 的开销不算进来（那是提交流程，不是动画），否则两档都变成 0.03 ms。
            if self.float_mode == FloatMode::Shader {
                format!("动画：着色器 sin · {:.3} ms · CPU 零矩阵", self.t_sample)
            } else {
                format!(
                    "动画：采样 {:.3} · 合成 {:.3} ms",
                    self.t_sample, self.t_compose
                )
            },
            // 数据组织本身也要看得见：九条轴剥了几条、本帧几个节点是脏的。
            {
                let report = self.scene.anim.report();
                format!(
                    "动画数据：静态轴 {}/9 · 脏 {}/{}",
                    report.static_axes, self.anim_dirty, report.nodes
                )
            },
            format!(
                "视口：{vw}×{vh} · 无 AA · 绘制 {:.2} ms",
                self.t_draw
            ),
        ];
        if self.view.kind() == Kind::Cpu {
            extra.push("说明：CPU 档按距离只交最近若干块（600 万面喂软光栅是秒级）".to_owned());
        }
        let keys = vec![
            "切换快捷键：1 / 2 / 3 CPU / Vulkan / GLES".to_owned(),
            "切换快捷键：W 光照 / 纹理 / 线框".to_owned(),
            "切换快捷键：空格 暂停 / 继续浮动".to_owned(),
            "切换快捷键：V 浮动计算 GPU 着色器 / CPU 通道组".to_owned(),
            "切换快捷键：F1 收 / 放面板 · Home 复位 · Esc 退出".to_owned(),
            "环境变量：GEOM23_CUBES 改件数 · GEOM23_CUBES_SEED 换随机".to_owned(),
        ];
        let spec = geom23_demo_ui::Perf::new(renderer, driver)
            .aa("关闭")
            // 模型数量 = **场景被切成几份可提交网格**（一个 `Item` 一份），不是立方体个数；
            // 立方体数在下面 `extra` 的「立方体」那行。渲染面数按「真交出去的块」自己加：
            // GPU 档 `stats` 只统计 CPU 软光栅（GPU 的像素不在 CPU 手上）。
            .counts(self.scene.chunk_count(), total, self.drawn_triangles())
            .lights(self.scene.lights().len())
            .parts(self.parts_meter.feed(geom23_demo_ui::perf::Parts {
                scene_ms: self.view.ms,
                shadow_ms: 0.0,
                grid_ms: 0.0,
                ui_ms: self.overlay.ui_ms(),
            }))
            .extra(extra)
            .keys(keys)
            .spec(frame);

        self.overlay.feed(frame);
        let mut no_acts: Vec<geom23_demo_ui::Action> = Vec::new();
        let mut acts: Vec<geom23_demo_ui::Action> = Vec::new();
        let mut typing = false;
        let settings = self.settings_spec();
        {
            let Self {
                overlay,
                window,
                panel_settings,
                ..
            } = self;
            overlay.run(frame, |root| {
                let mut slots = [
                    geom23_demo_ui::Slot {
                        panel: panel_settings,
                        spec: &settings,
                        actions: &mut acts,
                    },
                    geom23_demo_ui::Slot {
                        panel: window,
                        spec: &spec,
                        actions: &mut no_acts,
                    },
                ];
                geom23_demo_ui::draw_panels(root, &mut slots);
                // 输入框接管键盘时，本案例的快捷键要让路（否则打字会把执行链切走）。
                typing = root.wants_keyboard();
            });
        }
        self.apply_actions(&acts);
        // 上一帧的键盘占用：本帧 `pump` 里给快捷键当闸门（`pump` 在 `ui` 之前跑）。
        self.typing = typing;
        let regions: Vec<geom23_demo_ui::PanelRect> = [
            (!self.panel_settings.minimized).then(|| self.panel_settings.rect()),
            (!self.window.minimized).then(|| self.window.rect()),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.overlay.present(frame, regions.iter().copied());
        if self.view.gpu_painted() {
            frame.set_present_regions(&self.overlay.regions(&regions));
        }
    }

    /// 参数面板：立方体数量输入框 + 刷新按钮 + 浮动档按钮。
    ///
    /// 为什么单独一扇而不是塞进 `Perf`：`Perf` 是只读读数模板（全库一致，里面不许有控件），
    /// 可交互的东西必须另起一扇，动作走 `Action` 回传到本案例。
    fn settings_spec(&self) -> geom23_demo_ui::PanelSpec {
        use geom23_demo_ui::{Choice, PanelSpec, Row, Section};
        let mut spec = PanelSpec::new("场景参数");
        spec = spec.push(
            Section::new("立方体")
                .row(Row::TextField {
                    key: K_CUBES_TEXT.to_owned(),
                    label: "数量".to_owned(),
                    text: self.cubes_input.clone(),
                    hint: Some("1 – 2,000,000；改完点刷新重建".to_owned()),
                })
                .row(Row::button(K_CUBES_APPLY, "刷新（重建场景）", false)),
        );
        spec = spec.push(
            Section::new("动画")
                .row(Row::Choices {
                    key: K_FLOAT_MODE.to_owned(),
                    items: vec![
                        Choice::new(
                            "shader",
                            "GPU 顶点着色器",
                            self.float_mode == FloatMode::Shader,
                        ),
                        Choice::new("matrix", "CPU 通道组 SoA", self.float_mode == FloatMode::Matrix),
                    ],
                    cols: 2,
                })
                .row(Row::note(format!(
                    "上次重建：{} 个 / {} 块 / {:.0} ms",
                    self.scene.cubes,
                    self.scene.chunk_count(),
                    self.rebuild_ms
                ))),
        );
        spec
    }

    /// 把面板动作落回数据源：数值改了重建场景，档位换了切浮动算法。
    fn apply_actions(&mut self, acts: &[geom23_demo_ui::Action]) {
        for act in acts {
            match act {
                geom23_demo_ui::Action::Text { key, text } if key == K_CUBES_TEXT => {
                    self.cubes_input = text.clone();
                }
                geom23_demo_ui::Action::Click { key } if key == K_CUBES_APPLY => {
                    let n = parse_cubes(&self.cubes_input);
                    self.cubes_input = n.to_string();
                    let t0 = Instant::now();
                    self.scene.rebuild(n);
                    self.rebuild_ms = t0.elapsed().as_secs_f32() * 1000.0;
                    self.picked.clear();
                    // 几何换了地址：显式作废摊平缓存，下一帧一定重灌 GPU 缓冲。
                    self.view.invalidate_geometry();
                }
                geom23_demo_ui::Action::Pick { key, index } if key == K_FLOAT_MODE => {
                    self.float_mode = if *index == 1 {
                        FloatMode::Matrix
                    } else {
                        FloatMode::Shader
                    };
                }
                _ => {}
            }
        }
    }
}

/// 执行链键位：设备轴归渲染器，键位归案例。
///
/// `Digit1..=3` 的顺序就是 `cases::KINDS` 的顺序（1 起），不再各写一份 `match`——
/// 加一档执行链时，面板、下标、键位、环境变量名四处只有一张表要改。
pub(crate) fn kind_of_key(key: Key) -> Option<Kind> {
    let index = match key {
        Key::Digit1 => 0,
        Key::Digit2 => 1,
        Key::Digit3 => 2,
        _ => return None,
    };
    cases::kind_of_digit(index)
}

/// 环境变量 → 执行链：`GEOM23_CUBES_KIND=cpu|vulkan|gles`（也认 `vk` / `gl` 两个简写）。
pub(crate) fn kind_from_env() -> Kind {
    match env::text("GEOM23_CUBES_KIND").as_deref() {
        Some("vk") => Kind::Vulkan,
        Some("gl") => Kind::Gles,
        Some(id) => cases::kind_of_id(id).unwrap_or_else(Kind::default_kind),
        // 用户定过：所有渲染器默认 GPU。
        None => Kind::default_kind(),
    }
}

/// 起手显示模式：`GEOM23_CUBES_MODE=lit|tex|wire`（默认光照模式）。
///
/// 为什么要有它：`tex`（只铺基色）是**验颜色分桶**的那条路——光照模式会把八个色桶
/// 压成一片明暗，看不出「每块真的带了自己的基色」。截图对比要用同一个开关。
pub(crate) fn mode_from_env() -> Mode {
    std::env::var("GEOM23_CUBES_MODE")
        .ok()
        .and_then(|t| Mode::of_id(&t))
        .unwrap_or(Mode::Lit)
}

/// 呈现模式：`GEOM23_PRESENT=uncapped` 换成不等垂直同步（量真实吞吐），`paint` 只在 `WM_PAINT` 画，
/// 其余走 `Vsync`（与案例日常口径一致）。`tools/bench.ps1` 取数时传 `uncapped`——
/// 否则帧间隔里全是 `DwmFlush` 的等待，量出来的不是这一帧的活。
pub(crate) fn present_from_env() -> PresentMode {
    match std::env::var("GEOM23_PRESENT").ok().as_deref() {
        Some("uncapped") | Some("off") => PresentMode::Uncapped,
        Some("paint") => PresentMode::Off,
        _ => PresentMode::Vsync,
    }
}

fn view_from_env(mode: Mode) -> BuiltinViewport {
    let mut view = BuiltinViewport::new(kind_from_env(), (1, 1));
    view.set_bg(Color::from_hex(0x101418));
    // 起手模式：直接 `set_mode`（别循环 `cycle_mode` 撞目标——那是拿轮转接口当设置接口用）。
    view.set_mode(mode);
    view
}

impl App for CubesCase {
    fn start(&mut self) -> Result<()> {
        println!("五十万立方体已开窗：拖动转视角 · 滚轮推拉 · W 换显示模式 · 1/2/3 换执行链。");
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        self.frames += 1;
        if self.pump(frame) {
            frame.request_close();
            return Ok(());
        }
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        // 浮动动画：只推进时间，不碰几何（几何缓存必须继续命中）。
        //
        // 时间现在归 `engine::playback` 管：案例只给「上一帧到现在多少秒」，帧号是整数、
        // `t` 是导出量（`t = frame × 分母 / 分子`）。这样同一份案例在 30/60/144 Hz 上
        // 走出来的 `t` 是同一个函数值，不会因为渲染快慢改变动画速度。
        // 夹 0.1 s 仍是案例自己的口径：拖窗口 / 切后台回来时 `dt` 可能是几秒，
        // 不夹一下会让整堆瞬移（`scene.advance` 里原来就是这个规矩）。
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        let adv = self.play.advance(dt.clamp(0.0, 0.1));
        self.time_ran = adv.changed;
        if adv.changed {
            self.scene.set_time(self.play.t());
        }
        self.draw(frame);
        self.ui(frame);
        // `00_doc/00_必读/03_geom23 USD 规范.md` §7.3 口径：CPU 成本 = 逻辑 + 画，**不含等屏**（等屏是节拍不是活）。
        // 每帧一行，退出时汇总；bench.ps1 直接读那行，不再靠人肉抄面板。
        self.cpu_ms.push(
            frame.telemetry().phases.logic.last_ms + frame.telemetry().phases.paint.last_ms,
        );
        let ms = self.t_draw;
        self.smooth_ms = if self.smooth_ms <= 0.0 {
            ms
        } else {
            self.smooth_ms * 0.85 + ms * 0.15
        };
        if std::env::var_os("GEOM23_PROFILE").is_some() && self.frames % 30 == 0 {
            let s = self.view.stats();
            let l0 = self.lod_levels.iter().filter(|&&l| l == 0).count();
            let l1 = self.lod_levels.iter().filter(|&&l| l == 1).count();
            let l2 = self.lod_levels.iter().filter(|&&l| l >= 2).count();
            println!(
                "frame {}: rig={} · 绘制 {:.1} ms · 块 {}/{} · 剔除 {}（遮挡 {}）· LOD 0/1/2 = {}/{}/{} · 交面 {} · 像素 {}",
                self.frames,
                self.scene.rig_name(),
                self.smooth_ms,
                self.drawn_chunks,
                self.scene.chunk_count(),
                self.cull.culled(),
                self.cull.occluded,
                l0,
                l1,
                l2,
                self.drawn_triangles(),
                s.pixels
            );
            println!(
                "  seg {}: 剔除 {:.2} · 装配 {:.2} · 光栅 {:.2} · 读深 {:.2} · 合计 {:.2} ms",
                self.frames, self.t_cull, self.t_items, self.t_raster, self.t_depth, self.t_draw
            );
            // 与六个 mini 同一把尺子：`core::profile` 的累计均值（打完就清，读到的是这 30 帧）。
            let win = if self.frames <= 30 { self.frames } else { 30 } as u32;
            if let Some(line) = report::profile_line(win) {
                println!("{line}");
                report::reset_profile();
            }
        }
        Ok(())
    }

    /// 退出时按 §7.3 口径出「中位 / p99 / 卡顿」一行，格式与 `fps_probe` 逐字一致——
    /// `tools/bench.ps1` 的取值正则只认这一行，两个台架各自造句就会出现两套数字。
    ///
    /// 预热口径：丢前 60 帧（§7.1）。样本不足就只留最后一帧，宁可数字难看也不虚报。
    fn exit(&mut self) {
        if self.cpu_ms.len() < 2 {
            return;
        }
        let warm = self.cpu_ms.len().saturating_sub(1).min(60);
        let mut x: Vec<f32> = self.cpu_ms[warm..].to_vec();
        x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = x.len();
        let median = x[n / 2];
        // 最近秩分位（与 core `FrameStats` 同一把尺子），不做插值。
        let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
        let p99 = x[(rank - 1).min(n - 1)];
        let stutters = x.iter().filter(|&&v| v > median * 2.0).count();
        println!(
            "CPU/帧 med {median:.3} ms · p99 {p99:.3} ms · 卡顿 {stutters} 次（> 中位 2 倍；样本 {n}）"
        );
        // 场景身份一并落一行：同一个数字换了块数 / 机位 / 执行链就不是同一个场景，不能比。
        println!(
            "场景：块 {} · 交 {} 块 · 执行链 {} · 模式 {}",
            self.scene.chunk_count(),
            self.drawn_chunks,
            self.scene.rig_name(),
            self.mode.id()
        );
    }
}

pub fn app() -> Box<dyn App> {
    Box::new(CubesCase::new())
}

/// 独立开窗入口。
pub fn run() {
    report::install_panic_hook();
    report::enable_profile();
    report::trace("demo-geometry-pipeline run 进入");
    let max_frames: u32 = std::env::var("GEOM23_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let (win_w, win_h) = std::env::var("GEOM23_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
        })
        .filter(|(w, h)| *w >= 320 && *h >= 240)
        .unwrap_or((1280, 800));

    let config = EngineConfig::new(
        "geom23 — 五十万立方体（静态合批 · 内置视口渲染器）",
        win_w,
        win_h,
    )
    .with_view(Path::Viewport3d)
    .with_max_frames(max_frames)
    .with_present_mode(present_from_env());

    match runner::run(config, CubesCase::new()) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本案例仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 输入框原文的解析口径：逗号/空格可写，空或非数字落回默认，超限夹住。
    #[test]
    fn cube_count_input_parses_and_clamps() {
        assert_eq!(parse_cubes("500000"), 500_000);
        assert_eq!(parse_cubes("1,200,000"), 1_200_000);
        assert_eq!(parse_cubes(" 250 000 "), 250_000);
        // 空串 / 全是字母：回到默认 50 万，而不是 0（0 个立方体会建出空场景）。
        assert_eq!(parse_cubes(""), scene::CUBES_DEFAULT);
        assert_eq!(parse_cubes("abc"), scene::CUBES_DEFAULT);
        // 超上限夹到 200 万（与 `GEOM23_CUBES` 同一个上限）。
        assert_eq!(parse_cubes("99999999"), 2_000_000);
        // 「0」不是合法件数：按默认处理，避免 0 块几何。
        assert_eq!(parse_cubes("0"), scene::CUBES_DEFAULT);
    }

    /// 两档浮动的档位键必须稳定：面板选中的下标直接映射 `FloatMode`。
    #[test]
    fn float_mode_round_trips_through_ids() {
        for mode in [FloatMode::Shader, FloatMode::Matrix] {
            assert_eq!(FloatMode::of_id(mode.id()), mode);
            assert_eq!(mode.next().next(), mode);
        }
    }
}




