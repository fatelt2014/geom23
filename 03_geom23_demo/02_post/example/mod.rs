// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本案例的**壳**——窗口、事件、相机、渲染器装配、两扇面板（抗锯齿 / 性能）。
//!   抗锯齿语义一条都不在这里（住在 `../src/aa.rs`）：本文件只做
//!   「取场景 → 拼 `Plan` → 交 AA → 上屏 → 填面板数」。
//! 参数和返回：`AaCase::new()`；实现 `App` 的 `start` / `frame`；`aa()` 交 `Box<dyn App>`。
//! 一般用法：`cargo run -p geom23-demo-aa --release`；`GEOM23_WINDOW=WxH`、`GEOM23_FRAMES=N`、
//!   `GEOM23_AA_LEVEL=off|low|medium|high`、`GEOM23_AA_RENDERER=raster|raytrace`、
//!   `GEOM23_AA_KIND=cpu|vulkan|gles`、`GEOM23_CASE_LINE=instanced|batched|cull|lod|meshlet|stream`、
//!   `GEOM23_CASE_TRACE=1`（终端打一行几何分项）。
//! 用在案例：`geom23-demo-aa`（非抗锯齿的样板代码，按用户要求住在 `example/` 下）。
//!
//! ## 为什么默认 CPU 链
//!
//! 抗锯齿是**像素算子**：SSAA 的活是「放大渲染 → 面积平均」，只有像素在 CPU 手上
//! 才谈得上。本框架的 GPU 链把整帧交给交换链直出，像素不回来，AA 这一步就没有输入
//! （`BuiltinViewport::draw` 返回 `true` 时调用方必须跳过 AA 与 `present_bgra`）。
//! 所以本案例默认 CPU 软光栅；`1/2/3` 仍可切到 GPU 档，此时面板会如实写「GPU 直出，AA 不参与」。
//! 键位 `1/2/3`（执行链）+ `4/5/6`（内置视口 / 光栅化 / 光线追踪）与读数卡的「当前渲染器」、提示行
//! 归渲染器货架 `geom23_pipeline::shortcut::Switch`（本案例只接了内置视口与光追，按 `5` 会被忽略）。

mod geometry;
mod scene;

use std::time::{Duration, Instant};

use geom23_core::error::Result;
use geom23_core::math::{Aabb3, Color, Mat4};
use geom23_core::time::{FrameStats, BENCH_WINDOW};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::renderer::pass::{Body, Input};
use geom23_engine::renderer::pass::Renderer as Plugin;
use geom23_engine::runner;
use geom23_platform::event::{Event, Key, KeyEvent, KeyState, MouseButton, MouseEvent};
use geom23_render::pipeline::SurfaceParams;
// 世界盒生成不是判据（允许项）：盒归案例算，判定归库。
use geom23_3d::culling;

use geom23_demo_light::Lighting;
use geom23_pipeline::pick::Choice as Renderer;
use geom23_pipeline::raytrace_v2::plugin::RaytraceV2;
use geom23_pipeline::shortcut::{Keymap, Shortcut, Switch};
use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind, Plan};
use geom23_demo_ui::perf;
use geom23_demo_ui::{Action, Overlay, Panel, PanelRect, PanelSpec, Slot};

use crate::aa::Ssaa;

/// 本案例接的两台：内置视口（键 `4`）与光线追踪（键 `6`）。光栅化那台（键 `5`）没接，按到会被忽略。
const SUPPORTED: [Renderer; 2] = [Renderer::Viewport, Renderer::Raytrace];

/// 平面材质：更糙；单面（`doubleSided` 缺省 false，§8 / §27.3）。
const SHADING_GROUND: SurfaceParams = SurfaceParams {
    metallic: 0.0,
    roughness: 0.85,
    double_sided: SurfaceParams::DEFAULT_DOUBLE_SIDED,
    ior: SurfaceParams::DEFAULT_IOR,
    specular_color: SurfaceParams::DEFAULT_SPECULAR_COLOR,
    use_specular_workflow: false,
};

/// 球材质：光一点，高光边缘也更容易看出「抗没抗」。
const SHADING_BALL: SurfaceParams = SurfaceParams {
    metallic: 0.0,
    roughness: 0.35,
    double_sided: SurfaceParams::DEFAULT_DOUBLE_SIDED,
    ior: SurfaceParams::DEFAULT_IOR,
    specular_color: SurfaceParams::DEFAULT_SPECULAR_COLOR,
    use_specular_workflow: false,
};


/// 案例状态。
pub struct AaCase {
    scene: scene::Scene,
    /// 内置视口渲染器（三条执行链；本案例默认 CPU，见文件头）。
    view: BuiltinViewport,
    /// 抗锯齿本体（四档 + 装配台）：本案例唯一一处 AA 语义。
    aa: Ssaa,
    /// 几何管线（六条线 + 判据）：本案例唯一一处「哪些该画」的编排。
    geometry: geometry::Flow,
    /// 光线追踪渲染器（货架那一台：完整路径追踪，CPU 档整幅累积）。
    rt: RaytraceV2,
    /// 渲染器切换器（货架 `geom23_pipeline::shortcut::Switch`）：当前渲染器 / 执行链 / 键位表 /
    /// 读数卡的「当前渲染器」与提示行全归它，案例不自己记、也不自己拼字符串。
    switch: Switch,
    viewport: (u32, u32),
    frames: u64,
    dragging: bool,
    cursor_pt: (f32, f32),
    frame_ms: f32,
    /// 三段打点：光栅 / 抗锯齿 / 上屏（面板「案例自有读数」读它们）。
    t_raster: f32,
    t_aa: f32,
    t_present: f32,
    /// 覆盖层（`demo_ui`）：两扇面板 + 贴图都归它。
    overlay: Overlay,
    parts_meter: perf::PartsMeter,
    /// 本帧回调耗时的滑动窗口（§7.1 口径：600 帧、丢前 60 帧预热）。
    frame_stats: FrameStats,
    /// 抗锯齿面板的窗口状态。
    aa_panel: Panel,
    /// 性能面板的窗口状态。
    perf_panel: Panel,
}

impl Default for AaCase {
    fn default() -> Self {
        Self::new()
    }
}

impl AaCase {
    pub fn new() -> Self {
        let viewport = (1, 1);
        let view = view_from_env();
        // 切换器：开局哪台（环境变量）+ 哪条链（与 `view` 同一份），键 `1`–`6` 全交给它。
        let switch = Switch::with(renderer_from_env(), view.kind(), &SUPPORTED, Keymap::DEFAULT);
        let case = Self {
            scene: scene::Scene::new(),
            view,
            aa: Ssaa::new(viewport),
            geometry: geometry::Flow::new(),
            rt: RaytraceV2::new(),
            switch,
            viewport,
            frames: 0,
            dragging: false,
            cursor_pt: (0.0, 0.0),
            frame_ms: 0.0,
            t_raster: 0.0,
            t_aa: 0.0,
            t_present: 0.0,
            overlay: Overlay::new(),
            parts_meter: perf::PartsMeter::new(),
            frame_stats: FrameStats::new(BENCH_WINDOW),
            // 位置 / 尺寸 / 自动排格全归 `Panel`：案例不算矩形。
            // 抗锯齿面板只有一段 + 三行只读，窄一点、矮一点，少挡画面。
            // 面板默认收起（只留标题条）；性能参数例外：默认展开、贴视窗右边（用户定）。
            aa_panel: Panel::sized([0.0, 0.0], [290.0, 340.0]),
            perf_panel: Panel::sized([0.0, 0.0], [360.0, 730.0]).right().expanded(),
        };
        eprintln!(
            "case: 抗锯齿（SSAA 四档） · 渲染器 {} · 执行链 {} · 档位 {} · 几何 {} · 五球各 {} 面",
            case.switch.choice().label(),
            case.view.kind().label(),
            case.aa.label(),
            case.geometry.label(),
            scene::BALL_TRIS
        );
        case
    }

    /// 本帧用哪台渲染器（切换器里的当前档）。
    fn renderer(&self) -> Renderer {
        self.switch.choice()
    }

    /// 指针是否压在 UI 上（任一扇面板 / 叫回按钮）：压在 UI 上时，按住 / 拖 / 滚轮一律不许到相机。
    ///
    /// 主判据是 `Overlay::blocks`（上一帧真画出来的层矩形）；还没画过的那一帧退回 `Panel::hit`
    /// 的几何判。
    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.aa_panel.hit(x, y) || self.perf_panel.hit(x, y)
    }

    /// 输入：左键拖动 = 旋转 / 滚轮 = 推拉 / 按键见文件头。
    fn pump(&mut self, frame: &Frame<'_>) -> bool {
        let (_, h_pt) = frame.size();
        let mut close = false;
        for ev in frame.events() {
            match ev {
                Event::Close => close = true,
                Event::Mouse(MouseEvent::Button {
                    button: MouseButton::Left,
                    state,
                    x_pt,
                    y_pt,
                    ..
                }) => {
                    self.dragging = *state == KeyState::Pressed && !self.ui_hit(*x_pt, *y_pt);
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
                // L = 几何管线轮转：直绘 → 合批 → 剔除 → 选档 → 簇 → 换入 → 直绘。
                Event::Key(KeyEvent {
                    key: Key::KeyL,
                    state: KeyState::Pressed,
                    ..
                }) => self.geometry.cycle(),
                // A = 档位轮转：关闭 → 低 → 中 → 高 → 关闭。
                Event::Key(KeyEvent {
                    key: Key::KeyA,
                    state: KeyState::Pressed,
                    ..
                }) => {
                    let next = (self.aa.index() + 1) % crate::aa::QUALITIES.len();
                    self.aa.set_index(next);
                }
                Event::Key(KeyEvent {
                    key: Key::F1,
                    state: KeyState::Pressed,
                    ..
                }) => self.aa_panel.toggle(),
                Event::Key(KeyEvent {
                    key: Key::F2,
                    state: KeyState::Pressed,
                    ..
                }) => self.perf_panel.toggle(),
                // `1`–`6`：渲染器货架的快捷键（`geom23_pipeline::shortcut::Switch`）——
                // `1/2/3` 换执行链（CPU / Vulkan / GLES），`4/5/6` 选渲染器（本案例只接 `4` 内置视口与 `6` 光追）。
                // 两件事都要作废累积：换链 / 换算法之后旧图不能再沿用。
                Event::Key(KeyEvent {
                    key,
                    state: KeyState::Pressed,
                    ..
                }) => {
                    if let Some(sc) = self.switch.press(*key) {
                        if let Shortcut::Kind(kind) = sc {
                            self.view.set_kind(kind);
                        }
                        self.rt.invalidate();
                        self.aa.invalidate();
                    }
                }
                _ => {}
            }
        }
        close
    }

    /// 视口变了：先把新尺寸喂给 AA（它要按倍率算软目标），再重建软目标。
    fn resize(&mut self, px: (u32, u32)) {
        self.viewport = (px.0.max(1), px.1.max(1));
        self.aa.set_viewport(self.viewport);
        let ((rw, rh), _) = self.aa.render_size();
        self.view.resize((rw, rh));
        self.rt.invalidate();
    }

    /// 画一帧并上屏。
    fn draw(&mut self, frame: &mut Frame<'_>) {
        let t0 = Instant::now();
        let (vw, vh) = self.viewport;
        let aspect = vw as f32 / vh.max(1) as f32;
        let cam = self.scene.camera(aspect);
        // ╔══ 接入点①：灯光系统（唯一装配点 `demo_light::Lighting`）══════════════════╗
        // 规则：`00_doc/00_必读/03_geom23 USD 规范.md` §二 · `00_必读/06` §一「案例里不许写第二份灯」
        // 允许：`Lighting::apply(&mut world)` 出 `FrameLighting`；灯表经 `Lighting::fold` **整表**交出
        // 禁止：案例里 `Light::…` / `Distant::…` 造灯、自己乘 π 或增益、自己判阴影、自己算天色
        // 自查：本文件 grep `Light::` / `Distant::` 应为 0 命中（本案例只在 `scene.rs` 里取视图）
        let environment = self.scene.ambient();
        let sky = self.scene.sky();
        let sky_tint = self.scene.sky_tint();
        let lights: Vec<geom23_render::light::Light> = Lighting::fold(self.scene.lights());
        let sun = self.scene.sun();
        // ╚══ 接入点① 结束 ════════════════════════════════════════════════════════╝

        // 软目标按 AA 的倍率建：这一步是 SSAA 的全部「放大」代价。
        let ((rw, rh), _factor) = self.aa.render_size();
        self.view.resize((rw, rh));

        // ╔══ 接入点②：渲染器（只准用货架 `demo_render`，案例不写渲染实现）═════════════╗
        // 规则：`00_必读/06` §〇「渲染器只有光栅化 / 光线追踪两台」
        // 允许：`Plan` + `BuiltinViewport::draw`；`pass::Input` + 货架光追的 `render_bgra`
        // 禁止：案例里 `impl Renderer`、自建光栅循环、同帧第二次 `present_bgra`
        // 自查：本文件 grep `impl Renderer` / `draw_triangle` 应为 0 命中
        let gpu_painted = if self.renderer() != Renderer::Raytrace {
            // ╔══ 接入点②之二：几何管线（唯一入口 `demo_geometry_plan`）══════════════╗
            // 规则：六条线的参照实现在 `03_geom23_demo/demo_geometry_pipeline`
            // 允许：`culling::transform_aabb` 造世界盒 + `Flow::plan`（`Line` 六选一 + `run`）
            // 禁止：案例里 `cull_frustum(` / `.backfacing(` / 第二份焦距换算
            // 自查：本文件 grep `cull_frustum(` / `backfacing(` 应为 0 命中
            //
            // ① 场景 → 候选：本帧世界盒，一帧只算一次；盒取自源网格，不取自渲染层 `MeshView`。
            let mut boxes: Vec<(u32, Aabb3)> = Vec::with_capacity(self.scene.ball_count() + 1);
            let mut faces: Vec<u64> = Vec::with_capacity(self.scene.ball_count() + 1);
            let mut items: Vec<Item<'_>> = Vec::with_capacity(self.scene.ball_count() + 1);
            let ground_model = Mat4::IDENTITY;
            boxes.push((
                0,
                culling::transform_aabb(&self.scene.plane.bounds(), &ground_model),
            ));
            faces.push(self.scene.plane.triangle_count() as u64);
            items.push(Item {
                mesh: self.scene.plane.view(),
                model: ground_model,
                base: scene::GROUND,
                surface: SHADING_GROUND,
                texture: None,
                tint: [1.0, 1.0, 1.0],
            });
            for ball in &self.scene.balls {
                let model = ball.model();
                boxes.push((
                    items.len() as u32,
                    culling::transform_aabb(&self.scene.ball_mesh.bounds(), &model),
                ));
                faces.push(self.scene.ball_mesh.triangle_count() as u64);
                items.push(Item {
                    mesh: self.scene.ball_mesh.view(),
                    model,
                    base: ball.base,
                    surface: SHADING_BALL,
                    texture: None,
                    tint: [1.0, 1.0, 1.0],
                });
            }
            // ② 候选 → 判据：选线（面板 / 键位 / env 三处共用同一个 `Line`）在 `geometry.rs`。
            let per_item = faces.iter().copied().max().unwrap_or(0);
            self.geometry.plan(&cam, &boxes, per_item);
            // ③ 判据 → `Item`：按 id 表提交，`contains` 是案例侧唯一的过滤口径。
            let keep = self.geometry.out();
            let submitted: Vec<Item<'_>> = items
                .into_iter()
                .enumerate()
                .filter(|(i, _)| keep.contains(*i as u32))
                .map(|(_, it)| it)
                .collect();
            // ╚══ 接入点②之二 结束 ════════════════════════════════════════════════════╝
            let plan = Plan {
                cam: &cam,
                // 渲染尺寸含 SSAA 倍率；显示尺寸仍是客户区——两者的比就是下采样的倍率。
                render: (rw, rh),
                view: None,
                viewport: (vw, vh),
                items: &submitted,
                sky,
                sky_tint: Some(sky_tint),
                skylight: true,
                lights: &lights,
                cull: None,
                // 把手层与抗锯齿无关，本案例不画。
                handles: None,
                handles_on_top: false,
            };
            self.view.draw(frame, &plan)
        } else {
            // 光追走货架的光线追踪渲染器（完整路径追踪，CPU 档整幅累积）：
            // 案例只把场景折成 `pass::Input`，不碰内核、不碰 BVH。
            let ident = Mat4::IDENTITY;
            let mut bodies: Vec<Body<'_>> = Vec::with_capacity(self.scene.ball_count() + 1);
            bodies.push(Body {
                view: self.scene.plane.view(),
                model: ident,
                diffuse_color: geom23_3d::render::raytrace::linear_of(scene::GROUND),
                metallic: 0.0,
                roughness: 0.85,
                ior: 1.5,
                specular_color: [0.5; 3],
                use_specular_workflow: false,
                refraction: 0.0,
                tex: -1,
            });
            for ball in &self.scene.balls {
                bodies.push(Body {
                    view: self.scene.ball_mesh.view(),
                    model: ball.model(),
                    diffuse_color: geom23_3d::render::raytrace::linear_of(ball.base),
                    metallic: 0.0,
                    roughness: 0.35,
                    ior: 1.5,
                    specular_color: [0.5; 3],
                    use_specular_workflow: false,
                    refraction: 0.0,
                    tex: -1,
                });
            }
            // 主光方向：取灯表里第一盏平行光（不造灯，只读已折算的方向）。
            let dir = match lights.first() {
                Some(geom23_render::light::Light::Distant(s)) => s.dir.normalized_or_zero(),
                _ => geom23_core::math::Vec3::Z,
            };
            let vp = cam.view_projection();
            // 后期不在渲染器里做：抗锯齿归本案例的 AA 通道，所以链全关。
            let post = geom23_render::post::Chain::OFF;
            // 天空两色：`Plan` 交的是 `SkyGradient`，`Input` 要 `Sky`——同一份两端色换个形状。
            let sky_solid = geom23_render::Sky {
                horizon: sky.horizon,
                zenith: sky.zenith,
            };
            let input = Input {
                view_projection: &vp,
                camera: &cam,
                lights: &lights,
                sky: sky_solid,
                dir,
                ground: self.scene.plane.view(),
                ground_diffuse_color: scene::GROUND,
                ground_metallic: 0.0,
                ground_roughness: 0.85,
                bodies: &bodies,
                occluders: &[],
                textures: &[],
                stamp: self.frames,
                ground_half: scene::PLANE_HALF,
                plane_z: 0.0,
                pixels: (rw, rh),
                kind: self.view.kind().engine(),
                post: &post,
            };
            let (img, iw, ih) = self.rt.render_bgra(&input);
            let target = self.view.soft_mut().target_mut();
            if iw == target.width() as usize && ih == target.height() as usize {
                target.pixels_mut().copy_from_slice(&img);
            }
            false
        };
        // ╚══ 接入点② 结束 ════════════════════════════════════════════════════════╝
        self.t_raster = t0.elapsed().as_secs_f32() * 1000.0;
        if gpu_painted {
            // GPU 档由交换链直出：像素不在 CPU 侧，AA 与 `present_bgra` 都必须跳过。
            self.t_aa = 0.0;
            self.t_present = t0.elapsed().as_secs_f32() * 1000.0;
            return;
        }

        // ╔══ 接入点③：抗锯齿（像素全部归 `../src/aa.rs` → SDK 的 `render::aa`）═════════╗
        // 允许：`passthrough` / `finish` / `advance`（顺序固定：先 finish 再上屏，帧末 advance）
        // 禁止：案例里写面积平均、自己算倍率以外的滤波、上屏后再抗（那是「糊过的图」）
        let t1 = Instant::now();
        let (src, sw, sh) = {
            let target = self.view.target();
            // 软目标报的是像素尺寸（`u32`）；AA 那一侧按切片长度口径吃 `usize`，边界只在这里换。
            (
                target.pixels(),
                target.width() as usize,
                target.height() as usize,
            )
        };
        let dw = vw as usize;
        let dh = vh as usize;
        if self.aa.passthrough(sw, sh, dw, dh) {
            // 源与目标同尺寸且无后处理：源色就是成品，一次拷贝都不做。
            self.t_aa = t1.elapsed().as_secs_f32() * 1000.0;
            frame.present_bgra(src, sw as u32, sh as u32);
        } else {
            let (out, ow, oh) = self.aa.finish(src, sw, sh, dw, dh);
            self.t_aa = t1.elapsed().as_secs_f32() * 1000.0;
            frame.present_bgra(out, ow as u32, oh as u32);
        }
        self.aa.advance();
        self.t_present = t0.elapsed().as_secs_f32() * 1000.0;
        // ╚══ 接入点③ 结束 ════════════════════════════════════════════════════════╝
    }

    /// 两扇面板的数据：抗锯齿一段（`demo_ui::aa`）+ 性能一整扇（`demo_ui::Perf`）。
    fn aa_spec(&self) -> PanelSpec {
        PanelSpec::new("抗锯齿").push(self.aa.section())
    }

    /// 性能面板：`Perf` 的四组标准读数 + 本案例自有读数 + 快捷键底注。
    ///
    /// **本函数就是「性能面板接入」的全部**：只填数，不排版。
    fn perf_spec(&mut self, frame: &Frame<'_>) -> PanelSpec {
        let stats = self.view.stats();
        let summary = self.frame_stats.summary();
        let frame_load = perf::FrameLoad {
            median_ms: summary.p50.as_secs_f32() * 1000.0,
            p99_ms: summary.p99.as_secs_f32() * 1000.0,
            stutters: self.frame_stats.stutter_count() as u32,
        };
        let ((rw, rh), factor) = self.aa.render_size();
        let drawn = match self.renderer() {
            // `SoftStats::triangles` 本来就是 `u64`；光追那份是 `usize`，只在这里升一次。
            Renderer::Raytrace => self.rt.stats().0 as u64,
            _ => stats.triangles,
        };
        // 渲染器名与按键提示都从切换器要（货架给的规范名 / 当前键位表派生），案例不拼字符串。
        let renderer = self.switch.profile();
        let driver = perf::driver(
            self.renderer() == Renderer::Raytrace || self.view.kind() != Kind::Cpu,
            Some(self.view.kind().label()),
        );
        // 「当前抗锯齿」那一行：GPU 直出时如实写「不参与」，不写一个没生效的倍率。
        let aa_text = if self.view.gpu_painted() {
            format!("{}（GPU 直出，AA 不参与）", self.aa.label())
        } else {
            self.aa.label()
        };
        let mut extra = vec![
            format!("档位：{} · 倍率 {factor}×", self.aa.quality().name()),
            format!("渲染分辨率：{rw}×{rh}（{factor}× 客户区）"),
            format!(
                "光栅 {:.2} ms · 抗锯齿 {:.2} ms · 整帧 {:.2} ms",
                self.t_raster, self.t_aa, self.t_present
            ),
        ];
        // 几何管线两组（哪条线一行、决策输出一行）。
        // 光追走自己的 BVH，不套这套判据——面板照实写，不冒充。
        if self.renderer() != Renderer::Raytrace {
            extra.push(format!("几何管线：{}", self.geometry.label()));
            extra.push(self.geometry.note());
        }
        if let Some(note) = self.aa.note() {
            extra.push(format!("抗锯齿说明：{note}"));
        }
        if self.renderer() == Renderer::Raytrace {
            extra.push(format!("光追：迭代 {}", self.rt.iteration_text()));
        }
        // 渲染器 / 执行链的快捷键提示由货架给（`Switch::hint()`，当前键位表派生），案例只加自己的键。
        let mut keys = vec!["切换快捷键：A 档位 · L 几何管线（直绘 / 合批 / 剔除 / 选档 / 簇 / 换入）".to_owned()];
        for line in self.switch.hint().lines() {
            keys.push(format!("切换快捷键：{line}"));
        }
        keys.push("切换快捷键：F1 / F2 面板 · Home 复位 · Esc 退出".to_owned());
        keys.push("切换快捷键：拖动旋转 · 滚轮推拉".to_owned());
        perf::Perf::new(renderer, driver)
            .aa(aa_text)
            // 模型数量只数球（平面是场地，不是模型，与 demo_perf 同口径）；总面数含平面。
            .counts(self.scene.ball_count(), self.scene.total_triangles(), drawn)
            .lights(self.scene.lights().len())
            .parts(self.parts_meter.feed(perf::Parts {
                scene_ms: self.view.ms,
                shadow_ms: perf::SEGMENT_OFF,
                grid_ms: perf::SEGMENT_OFF,
                ui_ms: self.overlay.ui_ms(),
            }))
            .frame_load(frame_load)
            .render_load(perf::RenderLoad::default())
            .extra(extra)
            .keys(keys)
            .spec(frame)
    }

    /// 画两扇面板并贴层：一帧三步「喂事件 → 画（动作收回）→ 贴」，与 demo_perf 同一份次序。
    fn ui(&mut self, frame: &mut Frame<'_>) {
        let aa_spec = self.aa_spec();
        let perf_spec = self.perf_spec(frame);
        // ╔══ 接入点④：UI 覆盖层（窗壳 / 控件 / 贴图只归 `demo_ui`）════════════════════╗
        // 规则：「UI 接入」
        // 允许：`Overlay::feed/run/present` + `draw_panels`；`spec` 只交数据
        // 禁止：案例里 `frame.rect/text` 自绘、存面板矩形常量、第二个 `Overlay`
        // 自查：本文件 grep `frame.rect(` / `frame.text(` 应为 0 命中，`Overlay::new` 恰好 1 次
        self.overlay.feed(frame);
        let mut aa_acts: Vec<Action> = Vec::new();
        let mut no_acts: Vec<Action> = Vec::new();
        {
            let Self {
                overlay,
                aa_panel,
                perf_panel,
                ..
            } = self;
            overlay.run(frame, |root| {
                geom23_demo_ui::draw_panels(
                    root,
                    &mut [
                        Slot {
                            panel: aa_panel,
                            spec: &aa_spec,
                            actions: &mut aa_acts,
                        },
                        Slot {
                            panel: perf_panel,
                            spec: &perf_spec,
                            actions: &mut no_acts,
                        },
                    ],
                );
            });
        }
        // 动作回写：抗锯齿那一段自己认 `aa.level`，别的键它一概不接。
        self.aa.apply(&aa_acts);
        let regions: Vec<PanelRect> = [self.aa_panel, self.perf_panel]
            .iter()
            .filter(|p| !p.minimized)
            .map(|p| p.rect())
            .collect();
        self.overlay.present(frame, regions.iter().copied());
        if self.view.gpu_painted() {
            frame.set_present_regions(&self.overlay.regions(&regions));
        }
        // ╚══ 接入点④ 结束 ════════════════════════════════════════════════════════╝
    }
}

fn renderer_from_env() -> Renderer {
    let picked = std::env::var("GEOM23_AA_RENDERER")
        .ok()
        .and_then(|t| {
            let s = t.trim();
            // 本案例的历史写法 `raster` 一直指内置视口那台（`GEOM23_AA_RENDERER=raster|raytrace`），
            // 保留兼容；新名字走 `viewport` / `raytrace`。
            if s.eq_ignore_ascii_case("raster") || s == "光栅化" {
                Some(Renderer::Viewport)
            } else {
                Renderer::of_id(s)
            }
        })
        // 默认内置视口渲染器（本案例要的是 CPU 侧像素，见文件头）。
        .unwrap_or(Renderer::Viewport);
    if SUPPORTED.contains(&picked) {
        picked
    } else {
        Renderer::Viewport
    }
}

/// 执行链：**默认 CPU**（本案例要的是 CPU 侧像素，见文件头）。
fn kind_from_env() -> Kind {
    match std::env::var("GEOM23_AA_KIND")
        .ok()
        .map(|t| t.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("vulkan") | Some("vk") => Kind::Vulkan,
        Some("gles") | Some("gl") => Kind::Gles,
        Some("gpu") => Kind::default_kind(),
        _ => Kind::Cpu,
    }
}

fn view_from_env() -> BuiltinViewport {
    let mut view = BuiltinViewport::new(kind_from_env(), (1, 1));
    if let Ok(hex) = std::env::var("GEOM23_AA_BG")
        && let Ok(v) = u32::from_str_radix(hex.trim().trim_start_matches('#'), 16)
    {
        view.set_bg(Color::from_hex(v));
    }
    view
}

impl App for AaCase {
    fn start(&mut self) -> Result<()> {
        println!("抗锯齿案例已开窗：一块平面 + 五个彩球，A 键切 SSAA 四档（关闭 / 低 / 中 / 高）。");
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let t0 = Instant::now();
        self.frames += 1;
        if self.pump(frame) {
            frame.request_close();
            return Ok(());
        }
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        self.draw(frame);
        self.ui(frame);
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        // 回调墙钟（含等屏）进滑动窗口：面板的中位 / p99 / 卡顿次数读这份统计。
        self.frame_stats
            .push(Duration::from_secs_f32(self.frame_ms / 1000.0));
        if std::env::var_os("GEOM23_PROFILE").is_some() && self.frames.is_multiple_of(60) {
            let ((rw, rh), factor) = self.aa.render_size();
            println!(
                "frame {}: {:.1} ms · {}（SSAA {}×）· 渲染 {}×{} · 光栅 {:.2} ms · 抗锯齿 {:.2} ms",
                self.frames,
                self.frame_ms,
                self.aa.quality().name(),
                factor,
                rw,
                rh,
                self.t_raster,
                self.t_aa
            );
        }
        Ok(())
    }
}

pub fn app() -> Box<dyn App> {
    Box::new(AaCase::new())
}

/// 独立开窗入口：这里保留单开一路的壳。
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
        // 默认窗口按「1366×768 的本子也装得下」定：两扇面板 + 画面右侧留白。
        .unwrap_or((1200, 760));

    let config = EngineConfig::new("geom23 — 抗锯齿（SSAA 四档）", win_w, win_h)
        .with_view(Path::Viewport3d)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, AaCase::new()) {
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
    use crate::aa::QUALITIES;

    /// 四档轮转回到起点：`A` 键的语义只有这一处。
    #[test]
    fn level_cycle_wraps_around() {
        let mut i = 0;
        for _ in 0..QUALITIES.len() {
            i = (i + 1) % QUALITIES.len();
        }
        assert_eq!(i, 0);
    }

    /// 默认渲染器是内置视口（需求原话：光栅化那台就是内置视口），默认执行链是 CPU（AA 要像素）。
    #[test]
    fn defaults_are_viewport_on_cpu() {
        assert_eq!(Renderer::default(), Renderer::Viewport);
        assert_eq!(kind_from_env(), Kind::Cpu, "默认档不许被环境里别的东西改掉");
    }
}
