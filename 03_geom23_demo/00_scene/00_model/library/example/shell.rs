// USD 符合性待核：未过契约 §21 三闸
//! 是什么：展示场景的**窗口壳**——开窗、收一条相机轨道输入、每帧把 `Showcase` 摊成 `Plan`，
//!   交给内置视口渲染器上屏。
//!
//! 管什么：`frame()` 那一条流水线：认尺寸 → 读输入 → 拼 `Plan` → `view.draw` / `present_bgra`
//!   → 交账给性能参数面板。
//! 不管什么：场景内容在上一层（`../showcase`，本文件不 `new` 任何网格）；渲染器是
//!   `01_renderer::viewport::BuiltinViewport`（本文件不画一个像素）；事件只从 `05_input` 问状态
//!   （本文件没有一处 `match Event`）；灯与天光是 `01_light` 写进场景的（本文件不碰）。
//! 朝哪依赖：`geom23_engine`（`App` / `Frame` / `runner` / `EngineConfig`）、`geom23_pipeline`
//!   （`viewport::{BuiltinViewport, Kind}`）、`geom23_platform::event`（只问 `MouseButton` / `Key`）。
//!
//! # 与 `00_scene/example/demo_mini/shell.rs` 的差别（刻意砍掉的）
//!
//! | 砍掉 | 为什么 |
//! |---|---|
//! | 选中 / 把手层 / 拖拽写入 | 展示场景没有写入口（`Showcase::plan` 的 `handles` 恒 `None`），画出来就是拖不动的假旋钮 |
//! | 拾取（`object_at`） | 同上：能点中却拖不动，比点不中更糟 |
//! | 灯光面板（`Lighting::spec`） | 场景里只有一层天光 + 一颗太阳，没有要拧的旋钮 |
//! | 模型文档面板（导入 / 导出 `.usda`） | 展示场景只读；文件读写归 `00_model` 的 `ModelStage`，案例不摆入口 |
//!
//! 留下的是：**左键拖 = 转视角、右键拖 = 平移、滚轮 = 推拉、`R` = 复位**（全部经 `02_camera::Rig`，
//! 壳不自己拼 eye / target、也不自己夹限位），以及右上角那扇**性能参数面板**（`demo_ui::Perf`，
//! 接入点③：只填数，排版全归 `demo_ui`）。
//!
//! # 两台渲染器（数字键归渲染器货架）
//!
//! | 键 | 渲染器 | 谁在画 | 画得出什么 |
//! |---|---|---|---|
//! | `4` | [`Choice::Viewport`] | 内置视口渲染器（Vulkan 档在 GPU 上光栅化） | 地台 + 13 颗球 + 4 个形状，全画 |
//! | `6` | [`Choice::Raytrace`] | 货架 `RaytraceV2`（GPU 路径追踪，整帧接管） | 地台 + 13 颗球（解析求交）；**三个网格形状画不出来**——V2 不读 `Input.bodies`，见 `raytrace.rs` 文件头 |
//!
//! 同一帧只有一台在跑：两条路都写完整个客户区，谁也不叠在谁上面。
//! 键位 `1/2/3`（执行链）+ `4/5/6`（渲染器）、切换状态与面板上的「当前渲染器」/提示行
//! 全归渲染器货架 `geom23_pipeline::shortcut::Switch`（本案例只接了内置视口与光追，按 `5` 会被忽略）；
//! 面板每帧按切换器现名现拼，换档之后读数跟着真档走，不停在上一档的名字上。

use std::time::{Duration, Instant};

use geom23_core::error::Result;
use geom23_core::time::{FrameStats, BENCH_WINDOW};
use geom23_demo_perf::Painted;
use geom23_demo_ui::perf::{self, FrameLoad, Parts, PartsMeter, SEGMENT_OFF};
use geom23_demo_ui::{Action, Overlay, Panel, PanelRect, Slot};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;
use geom23_pipeline::pick::Choice;
use geom23_pipeline::shortcut::{Keymap, Shortcut, Switch};
use geom23_pipeline::viewport::{BuiltinViewport, Kind};
use geom23_platform::event::MouseButton;

use super::keys::{self, Act};
use super::raytrace::Tracer;
use super::showcase::PLANE_HALF;
use super::ui;
use crate::camera::Drag;
use crate::input::Input;
use crate::model::{Family, Preset, Showcase};

/// 「性能参数」面板的起手尺寸（pt）。落点 / 排格不在这里定——`Panel` 自动贴视窗右侧
/// （`.right()`），排格归 `demo_ui::arrange_auto`。
const PANEL_SIZE: [f32; 2] = [360.0, 730.0];

/// 本案例接的两台：内置视口（键 `4`）与光线追踪（键 `6`）。光栅化那台（键 `5`）没接，按到会被忽略。
const SUPPORTED: [Choice; 2] = [Choice::Viewport, Choice::Raytrace];

/// 展示场景的壳：场景 + 两档渲染 + 视口尺寸 + 输入 + 性能参数面板，就是全部状态。
pub struct LibraryCase {
    /// 场景真值（对象表、机位、灯与天光都在里面）。
    scene: Showcase,
    /// 内置视口渲染器：软目标 + 一条可选 GPU 链，默认档由 `Kind::default_kind()` 定（Vulkan 优先）。
    view: BuiltinViewport,
    /// 光追档：一台 `RaytraceV2` + 一台 Vulkan 计算视口（`raytrace.rs`）。
    tracer: Tracer,
    /// 渲染器切换器（货架 `geom23_pipeline::shortcut::Switch`）：当前渲染器 / 执行链 / 键位表 /
    /// 面板上的「当前渲染器」与提示行全归它，案例不自己记、也不自己拼字符串。
    switch: Switch,
    /// 客户区物理像素（相机高宽比、`Plan::viewport` 都吃它）。
    viewport: (u32, u32),
    /// 全仓唯一的事件维护点，壳只问状态。
    input: Input,
    /// 覆盖层（`demo_ui`）：本帧的「性能参数」面板贴它（像素归 `demo_ui`，壳一个像素都不画）。
    overlay: Overlay,
    /// 「性能参数」面板：位置 / 尺寸 / 折叠全归它，案例不算矩形。
    panel: Panel,
    /// `逻辑` 的再拆（场景 / 阴影 / 网格 / 面板）滑动平均：面板与 `逻辑` 同一把尺子。
    parts_meter: PartsMeter,
    /// 本帧回调耗时的滑动窗口：面板的中位 / p99 / 卡顿次数读这一份。
    frame_stats: FrameStats,
    /// 上一帧光栅段耗时（ms）——报给面板，壳不解释它。
    t_raster: f32,
    /// 上一帧上屏耗时（ms）。
    t_present: f32,
    /// 上一帧回调总耗时（ms）：面板的中位 / p99 / 卡顿都从这个窗口算。
    frame_ms: f32,
    /// 「这条 GPU 链没出图、回落 CPU」这件事报过没有（报过就不再刷屏，出图后复位）。
    fallback_reported: bool,
    /// 本帧 3D 是否走了 GPU 交换链（只有这时才要报「呈现区」，否则整帧已由 `present_bgra` 贴上）。
    gpu_frame: bool,
}

impl LibraryCase {
    /// 起手：场景按自己的默认值搭好（`Showcase::new()` 里没有一处随窗口变的参数）。
    pub fn new() -> Self {
        let view = BuiltinViewport::new(Kind::default_kind(), (1, 1));
        // 切换器：开局内置视口 + 与 `view` 同一条链；键 `1`–`6` 全交给它。
        let switch = Switch::with(Choice::Viewport, view.kind(), &SUPPORTED, Keymap::DEFAULT);
        Self {
            scene: Showcase::new(),
            view,
            tracer: Tracer::new(),
            switch,
            viewport: (0, 0),
            input: Input::new(),
            overlay: Overlay::new(),
            // 面板位置 / 尺寸 / 自动排格全归 `Panel`：案例不算矩形。
            panel: Panel::sized([0.0, 0.0], PANEL_SIZE).right().expanded(),
            parts_meter: PartsMeter::new(),
            frame_stats: FrameStats::new(BENCH_WINDOW),
            t_raster: 0.0,
            t_present: 0.0,
            frame_ms: 0.0,
            fallback_reported: false,
            gpu_frame: false,
        }
    }

    /// 换渲染器：回落提示复位（面板每帧按切换器现名现拼，不需要重建任何东西）。
    fn set_renderer(&mut self, choice: Choice) -> bool {
        if self.switch.set_choice(choice).is_none() {
            return false;
        }
        self.fallback_reported = false;
        println!("渲染器：{}", choice.label());
        true
    }

    /// 起手指定渲染器（`GEOM23_STAGE` 走这里；键位改档走 [`LibraryCase::set_renderer`]）。
    fn with_renderer(mut self, choice: Choice) -> Self {
        let _ = self.set_renderer(choice);
        self
    }

    /// 客户区变了：软目标跟着重建（渲染尺寸 = 显示尺寸，本案例不做超采样）。
    fn resize(&mut self, px: (u32, u32)) {
        self.viewport = px;
        self.view.resize((px.0.max(1), px.1.max(1)));
    }

    /// 视口高宽比（相机要它）。
    fn aspect(&self) -> f32 {
        self.viewport.0 as f32 / self.viewport.1.max(1) as f32
    }

    /// 读这一帧的输入，只做**相机轨道**一件事（没有选中、没有写入）。
    fn pump(&mut self, frame: &Frame<'_>) {
        let h_pt = frame.size().1.max(1.0);
        // ⚠ 事件只准这样接：`self.input.pump(frame.events())`，之后只问「按下 / 抬起 / 移动 / 滚轮 / 按键」。
        //   在这里 `match Event` 就是第二份输入层。
        self.input.pump(frame.events());

        // ⚠ 指针分流：压在「性能参数」面板上就不转视角——面板上要能拖能收，
        //   底下的 3D 不许跟着动。判据只有一处（`ui_hit`），壳不算矩形。
        let (cx, cy) = self.input.cursor_pt();
        let over_ui = self.ui_hit(cx, cy);

        // ⚠ 机位只准这样改：`Rig::begin(Drag, 光标)` → `drag_to(光标, 视口高)` → `end()`；
        //   自己拼 eye / target 就是把导航写成第二份。
        if !over_ui && self.input.just_pressed(MouseButton::Left) {
            self.scene.rig.begin(Drag::Rotate, self.input.cursor_pt());
        }
        if !over_ui && self.input.just_pressed(MouseButton::Right) {
            self.scene.rig.begin(Drag::Pan, self.input.cursor_pt());
        }
        if self.input.just_released(MouseButton::Left)
            || self.input.just_released(MouseButton::Right)
        {
            self.scene.rig.end();
        }
        if let Some(pos) = self.input.moved_pt() {
            let _ = self.scene.rig.drag_to(pos, h_pt);
        }
        let lines = self.input.wheel_lines();
        if lines != 0.0 && !over_ui {
            let _ = self.scene.rig.wheel(lines);
        }
        // 本案例自己的键只认 `keys` 那张表（只剩 `R` 复位）：壳不认具体键值，也不拼提示行。
        for &(key, act) in keys::KEYS {
            if !self.input.key_pressed(key) {
                continue;
            }
            match act {
                Act::ResetView => self.scene.rig.reset(),
            }
        }
        // 渲染器快捷键（`1/2/3` 执行链、`4/5/6` 渲染器）归渲染器货架：把按下的键交给切换器，
        // 它按当前键位表判定并只报真改动；换链同步到内置视口，换渲染器复位回落提示。
        let changed = {
            let input = &self.input;
            self.switch.pump(|k| input.key_pressed(k))
        };
        for sc in changed {
            match sc {
                Shortcut::Kind(kind) => {
                    self.view.set_kind(kind);
                    println!("执行链：{}", kind.label());
                }
                Shortcut::Choice(choice) => {
                    self.fallback_reported = false;
                    println!("渲染器：{}", choice.label());
                }
            }
        }
    }

    /// 指针是不是压在 UI 上：主判据是 `Overlay::blocks`（上一帧真画出来的层矩形），
    /// 还没画过的那一帧退回面板自己的 `hit`。壳不自己算矩形。
    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.panel.hit(x, y)
    }

    /// 本帧「性能参数」面板的全部内容：只填数，不排版。
    ///
    /// 数字全是本帧量出来的：面数 / 灯数问场景真值，耗时问视口 / 光追 / 覆盖层，
    /// 中位 / p99 / 卡顿问本地 `FrameStats` 窗口；量不到就报 0 或哨兵值，不假装。
    fn perf_spec(&mut self, frame: &Frame<'_>, painted: Painted) -> geom23_demo_ui::PanelSpec {
        let models = self.scene.models().len();
        // 地面是场地，不是模型（`demo_perf::Snapshot::models` 的口径），所以减掉它那一件。
        let ground = usize::from(self.scene.ground().is_some());
        let total = self.scene.total_triangles();
        // 两档的「本帧渲染面数」口径不同，各自报各自的真话：
        // - 光栅 / 软光栅：真提交的三角形（没出图就是 0，不拿总数冒充）；
        // - 光追：不三角化，报进加速器的图元数（13 球 + 承接面），场景的三角形一个没少，仍在「当前总面数」。
        let (drawn, driver_raw, wants_gpu, scene_ms) = match self.switch.choice() {
            Choice::Raytrace => (
                self.tracer.primitives(),
                Kind::Vulkan.label(),
                true,
                self.tracer.ms,
            ),
            _ => (
                if painted.is_painted() {
                    total
                } else {
                    self.view.stats().triangles
                },
                self.view.kind().label(),
                self.view.kind() != Kind::Cpu,
                self.view.ms,
            ),
        };
        let culled = if self.switch.choice() == Choice::Viewport {
            self.view.stats().culled
        } else {
            // 光追档不做视锥剔除：一个图元都没剔，这是真的 0。
            0
        };
        let renderer = self.switch.profile();
        let driver = perf::driver(wants_gpu, Some(driver_raw));
        // 只有真回落才写「未出图」；按设计走 CPU 叠加写「CPU 叠加」（与 `demo_perf` 同一口径）。
        let driver_note = match (wants_gpu, painted) {
            (true, Painted::CpuFallback) => "· 未出图",
            (true, Painted::CpuByDesign) => "· CPU 叠加",
            _ => "",
        };
        let hint = self.switch.hint();
        let summary = self.frame_stats.summary();
        let frame_load = FrameLoad {
            median_ms: summary.p50.as_secs_f32() * 1000.0,
            p99_ms: summary.p99.as_secs_f32() * 1000.0,
            stutters: self.frame_stats.stutter_count() as u32,
        };
        // `逻辑` 的再拆：场景段取本帧 3D 出图耗时，面板段取覆盖层上一帧四段之和；
        // 本案例没有阴影 / 背景网格段——那两格是「未启用」哨兵，不是 0.0ms。
        let parts = self.parts_meter.feed(Parts {
            scene_ms,
            shadow_ms: SEGMENT_OFF,
            grid_ms: SEGMENT_OFF,
            ui_ms: self.overlay.ui_ms(),
        });
        let mut extra = vec![
            format!("剔除：{} 面", culled),
            format!("光栅 {:.2} ms · 上屏 {:.2} ms", self.t_raster, self.t_present),
        ];
        if self.switch.choice() == Choice::Raytrace {
            extra.push(format!(
                "光追图元：{}（解析球 + 承接面）",
                self.tracer.primitives()
            ));
        }
        // 渲染器 / 执行链的快捷键提示由货架给（`Switch::hint()`，当前键位表派生），
        // 本案例只接上自己的键（`keys::hint_line()`）；底注一条一行，不压成一长行。
        let mut keys = vec![format!("切换快捷键：{}", keys::hint_line())];
        for line in hint.lines() {
            keys.push(format!("切换快捷键：{line}"));
        }
        keys.push("视窗操作：左键拖动旋转 · 右键平移 · 滚轮推拉".to_owned());
        let reading = ui::Reading {
            renderer: &renderer,
            driver: &driver,
            driver_note,
            hint: &hint,
            models: models.saturating_sub(ground),
            total_tris: total,
            drawn_tris: drawn,
            lights: self.scene.lights().len(),
            parts,
            frame_load,
            extra,
            keys,
        };
        ui::spec(frame, &reading)
    }

    /// 画「性能参数」面板并贴层：一帧三步「喂事件 → 画 → 贴」。
    ///
    /// 必须在 3D 上屏之后调（`draw` 里已经贴完整帧），否则面板像素会被整帧盖掉。
    /// 面板只交数据（`ui::spec`），窗壳 / 行距 / 分隔线 / 贴层像素全归 `demo_ui`；`Perf` 是只读模板，不收动作。
    fn ui(&mut self, frame: &mut Frame<'_>, gpu: bool, painted: Painted) {
        let spec = self.perf_spec(frame, painted);
        self.overlay.feed(frame);
        let mut acts: Vec<Action> = Vec::new();
        {
            let Self { overlay, panel, .. } = self;
            overlay.run(frame, |root| {
                geom23_demo_ui::draw_panels(
                    root,
                    &mut [Slot {
                        panel,
                        spec: &spec,
                        actions: &mut acts,
                    }],
                );
            });
        }
        let rects: Vec<PanelRect> = [self.panel]
            .iter()
            .filter(|p| !p.minimized)
            .map(|p| p.rect())
            .collect();
        self.overlay.present(frame, rects.iter().copied());
        // GPU 档才报呈现区：本案例软光栅档整帧 `present_bgra` 已经贴过面板，报多了反而多搬像素。
        if gpu {
            frame.set_present_regions(&self.overlay.regions(&rects));
        }
    }

    /// 画一帧：按当前档出图；返回**本帧像素是谁出的**。
    ///
    /// 返回四态而不是 `bool`：面板上「当前驱动」那行要按它加 `· 未出图` / `· CPU 叠加`
    /// （`demo_perf::Painted` 的判定口径只有一种，壳不许自己编）。
    fn draw(&mut self, frame: &mut Frame<'_>) -> Painted {
        match self.switch.choice() {
            // 本案例只接了内置视口与光追（`SUPPORTED` 挡住了光栅化那台）。
            Choice::Raytrace => self.draw_trace(frame),
            Choice::Viewport | Choice::Raster => self.draw_raster(frame),
        }
    }

    /// `1` 档：内置视口渲染器（Vulkan 档在 GPU 上光栅化）。
    fn draw_raster(&mut self, frame: &mut Frame<'_>) -> Painted {
        let (vw, vh) = self.viewport;
        let cam = self.scene.camera(self.aspect());
        // 实例、灯表、`Plan` 三样都问场景要拼好的那一份：壳不补字段、不筛灯、不乘系数。
        let items = self.scene.items();
        let lights = self.scene.folded_lights();
        let plan = self.scene.plan(&items, &lights, &cam, (vw, vh));

        // ⚠ 呈现权在渲染器：`draw` 返回 `true` 就已经在交换链上出图，壳不许再 `present_bgra` 一次。
        let t_draw = Instant::now();
        if self.view.draw(frame, &plan) {
            // GPU 直出：装配 + 提交是本帧的 3D 段，没有单独的「上屏」可量。
            self.t_raster = t_draw.elapsed().as_secs_f32() * 1000.0;
            self.t_present = 0.0;
            self.gpu_frame = true;
            return Painted::Gpu;
        }
        self.gpu_frame = false;
        // 没出图 = 软目标这条链在画：到这一步 CPU 已经把像素填好了。
        self.t_raster = t_draw.elapsed().as_secs_f32() * 1000.0;
        let t_present = Instant::now();
        let target = self.view.target();
        frame.present_bgra(target.pixels(), target.width(), target.height());
        self.t_present = t_present.elapsed().as_secs_f32() * 1000.0;

        // 三态口径（`demo_perf::Painted`）：软光栅真填过 = `GpuReadback`（GPU 画、CPU 搬）；
        // 没填是故障就是 `CpuFallback`（该告警），是按设计走 CPU 就是 `CpuByDesign`（不许当故障说）。
        if self.view.soft_filled() {
            Painted::GpuReadback
        } else if self.view.cpu_reason().is_some_and(|r| r.is_fault()) {
            Painted::CpuFallback
        } else {
            Painted::CpuByDesign
        }
    }

    /// `2` 档：货架 `RaytraceV2` 整帧接管——它把图算成一块 BGRA，壳只负责贴上去。
    fn draw_trace(&mut self, frame: &mut Frame<'_>) -> Painted {
        let cam = self.scene.camera(self.aspect());
        let Some(shot) = self.tracer.shoot(&self.scene, &cam, self.viewport) else {
            return Painted::CpuFallback;
        };
        // 追图那一整段记在「光栅」这一格里：面板上就印成「光栅 N ms」，不新造读数名。
        self.t_raster = self.tracer.ms;
        self.gpu_frame = false;
        let t_present = Instant::now();
        frame.present_bgra(&shot.bgra, shot.w as u32, shot.h as u32);
        self.t_present = t_present.elapsed().as_secs_f32() * 1000.0;
        // GPU 算、CPU 搬（`present_bgra` 是读回后贴屏）：`GpuReadback`；
        // 只有「GPU 起不来、回落 CPU 追」才算真回落。
        if shot.gpu {
            Painted::GpuReadback
        } else {
            Painted::CpuFallback
        }
    }
}

impl App for LibraryCase {
    fn start(&mut self) -> Result<()> {
        let metal = Preset::ALL
            .iter()
            .filter(|p| p.family() == Family::Metal)
            .count();
        println!(
            "材质 / 形状展示场景已开窗：石膏地台 {}m×{}m + {} 颗材质球 + 4 个生成器形状。",
            PLANE_HALF * 2.0,
            PLANE_HALF * 2.0,
            Preset::ALL.len(),
        );
        println!(
            "材质球两排：金属 {metal} 颗（含镜子）· 非金属 + 透射 {} 颗；形状排统一石膏。",
            Preset::ALL.len() - metal,
        );
        println!(
            "默认渲染器 = {}（{}），共 {} 个三角形。",
            self.switch.choice().label(),
            self.view.kind().label(),
            self.scene.total_triangles()
        );
        println!(
            "渲染器快捷键（货架 `shortcut`，本案例只接内置视口 `4` 与光追 `6`）：{}。",
            self.switch.hint().replace('\n', " ｜ ")
        );
        println!("视窗操作：左键拖 = 转视角 · 右键拖 = 平移 · 滚轮 = 推拉 · R = 复位。");
        println!("本案例键（`keys.rs`）：{}。", keys::hint_line());
        println!("性能参数：右上角「性能参数」面板（`demo_ui::Perf`）。");
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let t0 = Instant::now();
        // 先认尺寸再读输入：`drag_to` 吃的是这一帧的视口高，反过来的话改尺寸那一帧的手感是上一帧的。
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        self.pump(frame);

        let painted = self.draw(frame);

        // 真回落才告警，且只说一次：按设计走 CPU（软光栅填图 / 把手层叠加）不是故障，不许当故障报。
        // 两档的回落原因各说各的：光栅档看 `CpuReason`，光追档看插件返回的那句话（`Tracer::fault`）。
        if painted == Painted::CpuFallback && !self.fallback_reported {
            self.fallback_reported = true;
            match self.switch.choice() {
                Choice::Raytrace => println!(
                    "光线追踪 V2 没出图，本案例回落到它的 CPU 档：{}",
                    self.tracer.fault().unwrap_or("原因未报")
                ),
                _ => println!(
                    "{} 这条链没出图，本案例回落到 CPU 软光栅（原因见 `CpuReason`）。",
                    self.view.kind().label()
                ),
            }
        } else if painted.from_gpu() {
            self.fallback_reported = false;
        }

        // 顺序铁律：先贴 3D 整帧（`draw`）→ 最后贴面板（`ui`）。
        // 反过来的话面板那块像素会被 3D 盖回去（`demo_ui::Overlay` 文件头第 19 行）。
        let gpu = self.gpu_frame;
        self.ui(frame, gpu, painted);

        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        // 回调墙钟进滑动窗口：面板的中位 / p99 / 卡顿次数读这一份统计（§7.1 口径）。
        self.frame_stats
            .push(Duration::from_secs_f32(self.frame_ms / 1000.0));
        Ok(())
    }
}

impl Default for LibraryCase {
    fn default() -> Self {
        Self::new()
    }
}

/// 独立开窗入口。
pub fn run() {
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

    // 起手走哪台：`GEOM23_STAGE=2|trace|rt2` 直接进光追档（试档 / 冒烟用；键 `4` / `6` 随时改）。
    let choice = match std::env::var("GEOM23_STAGE").ok().as_deref() {
        Some("2") | Some("trace") | Some("rt2") => Choice::Raytrace,
        _ => Choice::Viewport,
    };

    let config = EngineConfig::new(
        "geom23 — 材质与形状展示（13 颗材质球 + 4 个形状）",
        win_w,
        win_h,
    )
    .with_view(Path::Viewport3d)
    .with_max_frames(max_frames)
    .with_present_mode(PresentMode::Vsync);

    match runner::run(config, LibraryCase::new().with_renderer(choice)) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本案例仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(err) => {
            eprintln!("展示场景开窗失败：{err}");
        }
    }
}
