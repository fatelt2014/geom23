// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**编辑模式案例**：一个可编辑立方体 + 点/线/面选择 + 物体/编辑两套变换 +
//!   **面板上的操作按钮区**（`OPS` 里每个点线面操作一颗格子，已实现可点、未实现置灰）。
//!   左侧面板还有「新建立方体」按钮；键盘 `1` / `2` 切物体模式 / 编辑模式；
//!   两种模式共用同一套把手（`3D::gizmo`）：`G` 平移、`R` 旋转、`S` 缩放。
//! 参数和返回：无导出；实现 `App` 回调，状态在本文件的 `Case` 与 `src/model.rs` 的 `Scene`。
//! 一般用法：`cargo run -p geom23-demo-editmod`；
//!   `GEOM23_FRAMES=N` 画 N 帧退出、`GEOM23_WINDOW=WxH` 改窗口、`GEOM23_EDIT_DUMP=路径.ppm` 导出第 3 帧。
//! 用在案例：本文件即案例本体；几何与选择在 `src/model.rs`，面板在 `src/ui.rs`。
//!
//! ## 接进来的层（各自只做一件事）
//!
//! | 层 | 本案例用到的那一块 | 证明它通着 |
//! | --- | --- | --- |
//! | platform | 窗口 / 消息循环 / 键鼠事件 | 点按钮、拖把手、转视角 |
//! | engine | `App` 回调、`Frame::present_bgra`、`Frame::rect` / `text` | 面板与底部读数 |
//! | render · soft | `SoftRenderer`（深度缓冲、线、三角形） | 方块遮挡正确、线框被前脸挡住 |
//! | render · camera | `Camera`（反向 Z、`Projection::project`） | 屏幕拾取与画面一致 |
//! | 3D · geom · edit | `Sketch` / `PolygonTopology` / `Sel` / `OPS` | 点线面能选、能改、能跑操作 |
//! | 3D · geom | `Mesh` / `Vertex3D` / `plane` | 立方体与地面是 SDK 的网格 |
//! | 3D · gizmo | `pick_mode` / `Drag` / `draw_translate` 等 | 轴、平面块、环都能抓 |
//! | 3D · picking | `pick_scene` / `ray_through_pixel` | 点中哪个对象就是哪个 |
//! | 3D · camera | `OrbitController` | 拖空白转视角 |
//!
//! ## 这一份刻意不做的事
//!
//! 不做撤销栈、不做模型导入导出、不做多选窗口（Shift 加选有）、不做操作参数的撤销与预设。
//! **编辑能力本身一行都不在这里**：选择、拓扑、操作全在 `geom23_3d::geom::edit`，
//! 面板一格一颗地从 `OPS` 长出来。案例只回答一个问题：
//! **同一套把手作用在「对象」和「选中的点线面」上，加上一张「能点 / 置灰」的操作表，手艺对不对**。
//!
//! ## 三个约定（写错就会「看着像但手感不对」）
//!
//! 1. **把手原点**：物体模式 = 对象枢轴；编辑模式 = 选中元素的世界中心（空选时不出把手）。
//! 2. **编辑模式的变换**：`p' = origin + T(p − origin)`，`T` 由 `gizmo::Drag` 给；写回对象空间
//!    必须乘模型逆矩阵——否则「对象转过 30° 之后，拖 X 轴会往斜里跑」。
//! 3. **拖动起点只读一次**：`Drag` 与 `EditSnapshot` 都从起点累加，从不在上一帧结果上叠加。

mod model;
mod ui;

use std::time::Instant;

use geom23_core::error::Result;
use geom23_core::math::{Aabb3, Color, Mat4, Transform, Vec2, Vec3, Viewport};
use geom23_3d::geom::edit::ElemKind;
use geom23_3d::geom::mesh::Mesh;
use geom23_3d::geom::primitive::plane;
use geom23_3d::camera::nav::world_per_pixel;
use geom23_3d::gizmo::{self, Drag, GizmoMode};
use geom23_3d::picking::ray_through_pixel;
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;
use geom23_platform::event::{
    Event, Key, KeyEvent, KeyState, Modifiers, MouseButton, MouseEvent, PhysicalKey,
};
use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind, Plan};
use geom23_render::pipeline::SurfaceParams;
use geom23_render::sky::SkyGradient;
use geom23_render::soft::{self as softmod, Cull, ScreenVertex, SoftRenderer};
use geom23_render::Camera;
// 几何管线唯一入口：地面与所有方块从它这里过；编辑态默认 `instanced`，
// 判据一旦把正在编辑的物体剔掉，把手就会指向空处——所以默认可视性判断保持全提交。
use geom23_demo_geometry_plan::{Line, World, run as run_geometry};
// 世界盒生成不是判据（允许项）。
use geom23_3d::culling;

use model::{Mode, Scene};

// ── 配色与尺寸（颜色是「样子」，留在案例里；SDK 只给语义色） ──────────────────

const BG: Color = Color::from_hex(0x171B22);
const GROUND: Color = Color::from_hex(0x59626F);
const EDGE: Color = Color::from_hex(0x8FA3BF);
const VERT: Color = Color::from_hex(0xC6D3E5);
const SELECTED: Color = Color::from_hex(0xFF9F45);
const SELECTED_FACE: Color = Color::from_hex(0x8A4A1E);
// 读数文字色与面板样式都归 `demo_ui`（`00_doc/00_必读/03_geom23 USD 规范.md` §4.6）：案例不再留自己的 HUD 配色。

// 环境光与唯一的太阳都来自 `demo_light`（唯一装配点）：案例不再留 `AMBIENT` / `LIGHT` 常量
// （那两个常量让编辑器与别的案例各有一套太阳）。

/// 面板键：**一个系统一扇**。参数（几何编辑）/ 灯光系统 / 性能各一扇，
/// 三扇由 `Panels` 按名字管、`draw_panels` 一次画完，位置与尺寸全归 `demo_ui` 排。
const T_PARAMS: &str = "em.panel.params";
const T_LIGHT: &str = "em.panel.light";
const T_PERF: &str = "em.panel.perf";

/// 把手在屏幕上的长度（**pt**）：绘制与拾取都用「pt × DPI」，否则 200% 缩放下把手只有一半大。
const GIZMO_PT: f32 = 96.0;
/// 世界轴：把手始终用全局轴（本案例不做「局部轴」切换）。
const BASIS: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
/// 叠加层往「近」偏一点深度，避免与它所在的面 z-fight（面与线插值同源，1e-3 足够）。
const OVERLAY_BIAS: f32 = 1.0e-3;

/// 一次拖动。
struct Grab {
    drag: Drag,
    target: Target,
}

/// 拖动作用在哪：对象变换，还是编辑模式的一份起点快照。
enum Target {
    Object,
    Edit(model::EditSnapshot),
}

pub struct Case {
    scene: Scene,
    /// 灯光：**唯一装配点**是 `demo_light`，案例不再自造一盏太阳。
    /// 编辑器只留太阳 + 环境光，所以三盏灯在 `new` 里关掉（关掉 = 不写进场景，不是强度拧 0）。
    lighting: geom23_demo_light::Lighting,
    /// 3D 这一遍：货架的内置视口渲染器（地面 + 所有方块）；编辑叠加层 / 把手仍由本案例往它的软目标上叠。
    view: BuiltinViewport,
    ground: Mesh,
    /// 渲染目标尺寸（物理像素）。
    viewport: (u32, u32),
    /// 本帧 DPI 缩放：把手尺寸按 pt 给、按 px 用。
    scale: f32,
    grab: Option<Grab>,
    left_down: bool,
    orbiting: bool,
    /// 左键按下时的物理像素位置：动够几像素才算「拖空白环绕」，别让点选抖一下就把视角带歪。
    press_at: Option<Vec2>,
    /// Shift 是否按住：编辑模式下决定「加选」还是「只选这个」。
    shift: bool,
    /// 覆盖层（`demo_ui`）：一个窗口只有这一份会话。
    overlay: geom23_demo_ui::Overlay,
    parts_meter: geom23_demo_ui::perf::PartsMeter,
    /// 最后一次见到的指针位置（pt）：滚轮事件不带坐标，只能靠它做 UI 命中。
    cursor_pt: (f32, f32),
    /// 面板窗口状态（位置 / 尺寸 / 开合）：**按名字管三扇**，拖动、拉伸、滚轮由覆盖层写回。
    ///
    /// 用 `Panels` 而不是三个 `Panel` 字段：扇数一变（今天三扇）时落点、报区、命中都还是
    /// 一行 `rects()` / `hit()`，不用手写坐标，也不会漏报一扇。
    panels: geom23_demo_ui::Panels,
    frames: u64,
    frame_ms: f32,
}

impl Default for Case {
    fn default() -> Self {
        Self::new()
    }
}

impl Case {
    pub fn new() -> Self {
        let mut me = Self {
            scene: Scene::new(),
            lighting: {
                let mut l = geom23_demo_light::Lighting::new();
                for lamp in l.lamps_mut() {
                    lamp.set_enabled(false);
                }
                l
            },
            // 先给 1×1：真正的尺寸在第一帧 `size_px()` 之后由 `resize` 建好。
            // **默认走内置视口渲染器（`demo_render::viewport::BuiltinViewport`）的 CPU 链**：
            // 编辑器要的是「点一下立刻看见」，软光栅不依赖驱动、也不跟交换链抢呈现权，
            // 面板与 3D 贴层的顺序才稳定。换链只改环境变量，不在案例里加分支：
            // `GEOM23_EDIT_KIND=cpu|vulkan|gles`（`Kind::of_id` 认，名字全归货架）。
            view: BuiltinViewport::new(kind_from_env(), (1, 1)),
            ground: plane(6.0, 0.0).subdivide(24),
            // 渲染目标尺寸（物理像素）。
            viewport: (1, 1),
            // 本帧 DPI 缩放：把手尺寸按 pt 给、按 px 用。
            scale: 1.0,
            grab: None,
            left_down: false,
            orbiting: false,
            press_at: None,
            shift: false,
            overlay: geom23_demo_ui::Overlay::new(),
            parts_meter: geom23_demo_ui::perf::PartsMeter::new(),
            cursor_pt: (0.0, 0.0),
            // 先登记三扇（顺序 = 自动排格的先后：参数 / 灯光 / 性能）。
            // 15 用户定：只有性能参数默认展开且贴视窗右边，参数 / 灯光都最小化在底部停靠条。
            // 按 `L`（或起手设 `GEOM23_EDIT_LIGHT=1`）把灯光还原。
            panels: {
                let mut panels = geom23_demo_ui::Panels::new();
                for key in [T_PARAMS, T_LIGHT, T_PERF] {
                    panels.get(key);
                }
                panels.get(T_PERF).dock_right();
                panels.get(T_PERF).expand();
                if std::env::var_os("GEOM23_EDIT_LIGHT").is_some() {
                    panels.get(T_LIGHT).expand();
                }
                panels
            },
            frames: 0,
            frame_ms: 0.0,
        };
        // 底色是编辑器自己的口径（一块纯色），渲染器只负责「天光关时铺这块底色」。
        me.view.set_bg(BG);
        me
    }

    fn camera(&self) -> Camera {
        let (w, h) = self.viewport;
        self.scene.camera(w.max(1) as f32 / h.max(1) as f32)
    }

    /// 指针是否压在 UI 上（面板 / 叫回按钮）：压在 UI 上时，按住 / 拖 / 滚轮一律不许到相机。
    ///
    /// 主判据是 `Overlay::blocks`（上一帧真画出来的层矩形，三扇面板都算进去）；
    /// 还没画过的那一帧退回 `Panels::hit` 的几何判。
    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.panels.hit(x, y)
    }

    /// 当前指针在不在 UI 上（滚轮没有坐标，用记下的位置问）。
    fn cursor_on_ui(&self) -> bool {
        self.ui_hit(self.cursor_pt.0, self.cursor_pt.1)
    }

    /// 把手长度（物理像素）。
    fn gizmo_px(&self) -> f32 {
        GIZMO_PT * self.scale
    }

    /// 这一帧该不该出把手。
    ///
    /// 编辑模式**空选时不出**：否则把手正压在物体中心，想点中间那些面/边先被把手抢走，
    /// 「点不中」比「少一种用法」更难受。空选时改按面板 `G/R/S` 也不动——先选东西。
    fn gizmo_visible(&self) -> bool {
        match self.scene.mode {
            Mode::Object => self.scene.active.is_some(),
            Mode::Edit => !self.scene.selection_is_empty(),
        }
    }

    fn ray(&self, cam: &Camera, pixel: Vec2) -> Option<geom23_core::math::Ray> {
        let (w, h) = self.viewport;
        ray_through_pixel(cam, &Viewport::new(w.max(1), h.max(1)), pixel)
    }

    /// 左键按下（非面板）：先抓把手，抓不到就做选择。
    fn press(&mut self, pixel: Vec2, shift: bool, cam: &Camera) {
        if self.grab_gizmo(pixel, cam) {
            return;
        }
        let (w, h) = self.viewport;
        match self.scene.mode {
            Mode::Object => {
                if let Some(index) = self.scene.pick_object(cam, (w, h), pixel) {
                    self.scene.active = Some(index);
                    // 换对象 = 换草图：上一份的位号对这份毫无意义，必须清。
                    self.scene.sel.clear();
                }
            }
            Mode::Edit => {
                let pick = self.scene.pick_element(cam, (w, h), pixel, self.scale);
                self.scene.click_select(pick, shift);
            }
        }
    }

    /// 抓把手：抓住了返回 `true`，后续就不再拿这一下当选择。
    fn grab_gizmo(&mut self, pixel: Vec2, cam: &Camera) -> bool {
        let (w, h) = self.viewport;
        if !self.gizmo_visible() {
            return false;
        }
        let (Some(origin), Some(ray)) = (self.scene.gizmo_origin(), self.ray(cam, pixel)) else {
            return false;
        };
        let px = self.gizmo_px();
        let Some(hit) = gizmo::pick_mode(
            self.scene.tool,
            ray,
            origin,
            BASIS,
            px,
            cam,
            (w as f32, h as f32),
        ) else {
            return false;
        };
        let size_world = gizmo::widget_world_len(px, origin, cam, h as f32);
        let start = match self.scene.mode {
            Mode::Object => self.scene.active_xf(),
            Mode::Edit => Transform::IDENTITY,
        };
        let Some(drag) = Drag::begin(
            self.scene.tool,
            hit.part,
            ray,
            origin,
            BASIS,
            start,
            size_world,
        ) else {
            return false;
        };
        // 编辑模式：先冻结「哪些顶点、起点在哪」，拖动中只读这份快照。
        let target = match self.scene.mode {
            Mode::Object => Target::Object,
            Mode::Edit => match self.scene.begin_edit_snapshot() {
                Some(snapshot) => Target::Edit(snapshot),
                None => return false,
            },
        };
        self.grab = Some(Grab { drag, target });
        true
    }

    /// 拖动：把手求解 → 写回对象或顶点。
    fn drag_to(&mut self, pixel: Vec2, cam: &Camera) {
        let Some(ray) = self.ray(cam, pixel) else {
            return;
        };
        let Self { scene, grab, .. } = self;
        let Some(grab) = grab.as_mut() else {
            return;
        };
        let xf = grab.drag.update(ray);
        match &grab.target {
            Target::Object => scene.apply_object(xf),
            Target::Edit(snapshot) => scene.apply_edit(snapshot, xf),
        }
    }

    fn on_key(&mut self, key: Key) {
        match key {
            // 需求里的两个键：1 = 物体模式，2 = 编辑模式。
            Key::Digit1 => self.scene.set_mode(Mode::Object),
            Key::Digit2 => self.scene.set_mode(Mode::Edit),
            Key::Tab => self.scene.toggle_mode(),
            Key::KeyG => self.scene.set_tool(GizmoMode::Translate),
            Key::KeyR => self.scene.set_tool(GizmoMode::Rotate),
            Key::KeyS => self.scene.set_tool(GizmoMode::Scale),
            // 点 / 线 / 面：数字与小写字母都认（V/E/F 是 Blender 的习惯位）。
            Key::Digit3 | Key::KeyV => self.scene.set_elem(ElemKind::Vertex),
            Key::Digit4 | Key::KeyE => self.scene.set_elem(ElemKind::Edge),
            Key::Digit5 | Key::KeyF => self.scene.set_elem(ElemKind::Face),
            Key::Escape => self.scene.clear_selection(),
            // 灯光面板能被 × 掉：同一颗键收放（`Lighting::toggle_panel` 的等价物，走本案例的 `Panels`）。
            Key::KeyL => self.panels.get(T_LIGHT).toggle(),
            Key::Home => self.scene.reset_view(),
            _ => {}
        }
    }

    /// 事件循环：返回 `true` 表示本帧要关窗。
    fn pump(&mut self, frame: &Frame<'_>) -> bool {
        let (_, h_pt) = frame.size();
        let cam = self.camera();
        let mut close = false;

        for ev in frame.events() {
            match ev {
                Event::Close => close = true,
                Event::Key(KeyEvent {
                    key,
                    physical,
                    state,
                    repeat,
                    modifiers,
                    ..
                }) => {
                    // 每个键盘事件都带当前修饰键状态：Shift 按下 / 松开都在这里落地。
                    self.shift = modifiers.intersects(Modifiers::SHIFT);
                    if matches!(physical, PhysicalKey::ShiftLeft | PhysicalKey::ShiftRight) {
                        self.shift = *state == KeyState::Pressed;
                        continue;
                    }
                    if *state == KeyState::Pressed && !*repeat {
                        self.on_key(*key);
                    }
                }
                Event::Mouse(MouseEvent::Button {
                    button: MouseButton::Left,
                    state,
                    x_pt,
                    y_pt,
                    x_px,
                    y_px,
                    ..
                }) => {
                    if *state == KeyState::Pressed {
                        // 按在面板上：这一下归覆盖层（点按钮 / 拖窗 / 拉边 / 滚轮），
                        // 既不算选择，也不算环绕——面板可拖可拉，只能问它「现在在哪」。
                        if self.ui_hit(*x_pt, *y_pt) {
                            self.left_down = false;
                            self.press_at = None;
                        } else {
                            self.left_down = true;
                            self.press_at = Some(Vec2::new(*x_px, *y_px));
                            self.press(Vec2::new(*x_px, *y_px), self.shift, &cam);
                        }
                    } else {
                        self.left_down = false;
                        self.orbiting = false;
                        self.press_at = None;
                        self.grab = None;
                    }
                }
                // 右键按下 = 环绕视角（左键已经用来选择，不能两用）。
                Event::Mouse(MouseEvent::Button {
                    button: MouseButton::Right,
                    state,
                    x_pt,
                    y_pt,
                    ..
                }) => {
                    // 右键也走同一道门：按在面板上不许起环绕。
                    self.orbiting = *state == KeyState::Pressed && !self.ui_hit(*x_pt, *y_pt);
                }
                Event::Mouse(MouseEvent::Moved {
                    x_pt,
                    y_pt,
                    x_px,
                    y_px,
                    delta_x,
                    delta_y,
                    ..
                }) => {
                    // 悬停高亮由覆盖层自己算；案例只需要知道「这一下在不在 UI 上」。
                    self.cursor_pt = (*x_pt, *y_pt);
                    let on_ui = self.ui_hit(*x_pt, *y_pt);
                    if self.grab.is_some() {
                        self.drag_to(Vec2::new(*x_px, *y_px), &cam);
                    } else {
                        // 左键要动够 4 pt 才算「拖空白环绕」，点选的轻微抖动不该带歪视角。
                        let moved = self.press_at.is_some_and(|start| {
                            let dx = start.x - *x_px;
                            let dy = start.y - *y_px;
                            (dx * dx + dy * dy).sqrt() > 4.0 * self.scale
                        });
                        if moved && self.left_down && !on_ui {
                            self.orbiting = true;
                        }
                        // 指针压到面板上就停手：转视角不能穿过面板继续转。
                        if self.orbiting && !on_ui {
                            self.scene.rig.rotate(*delta_x, *delta_y, h_pt);
                        }
                    }
                }
                Event::Mouse(MouseEvent::Wheel { dy, lines, .. }) => {
                    // 滚轮先问 UI：面板上要滚的是面板内容，不是相机（以前这里没门，滚面板会拉远近）。
                    if self.cursor_on_ui() {
                        continue;
                    }
                    let steps = if *lines { *dy } else { *dy / 120.0 };
                    self.scene.rig.zoom_by((steps * -0.12).exp());
                }
                Event::Mouse(MouseEvent::Left { .. }) => {}
                _ => {}
            }
        }
        close
    }

    /// 画一帧：地面 → 所有方块 → 编辑叠加层 → 把手 → 上屏。
    fn draw(&mut self, frame: &mut Frame<'_>) {
        let (w, h) = self.viewport;
        let cam = self.camera();
        // 投影阵不再由案例算：把手层与模型都走 `Plan`（视口内部自己取 `cam.view_projection()`）。

        // 实体这一遍走货架的内置视口渲染器：地面 + 所有方块是一张中立实例表。
        // 不做背面剔除：编辑时看到内壁（比如把面翻进去）比「省一半填充」更有用。
        let active = self.scene.active;
        let mut items: Vec<Item<'_>> = Vec::with_capacity(1 + self.scene.objects.len());
        // 判据输入与 `items` 同序（盒取自源网格，不取自渲染层 `MeshView`）。
        let mut boxes: Vec<(u32, Aabb3)> = Vec::with_capacity(1 + self.scene.objects.len());
        let mut faces: Vec<u64> = Vec::with_capacity(1 + self.scene.objects.len());
        boxes.push((
            0,
            culling::transform_aabb(&self.ground.bounds(), &Mat4::IDENTITY),
        ));
        faces.push(self.ground.triangle_count() as u64);
        items.push(Item {
            mesh: self.ground.view(),
            model: Mat4::IDENTITY,
            base: GROUND,
            surface: SurfaceParams::default(),
            texture: None,
            tint: [1.0, 1.0, 1.0],
        });
        for (i, object) in self.scene.objects.iter().enumerate() {
            let model = object.model();
            boxes.push((
                items.len() as u32,
                culling::transform_aabb(&object.render.bounds(), &model),
            ));
            faces.push(object.render.triangle_count() as u64);
            items.push(Item {
                mesh: object.render.view(),
                model,
                base: if Some(i) == active {
                    brighten(object.color)
                } else {
                    object.color
                },
                surface: SurfaceParams::default(),
                texture: None,
                tint: [1.0, 1.0, 1.0],
            });
        }
        // ╔══ 接入点②之二：几何管线（唯一入口 `demo_geometry_plan`）══════════════╗
        // 编辑态默认 `instanced`（正在编辑的物体不能因为判据而消失）；
        // `GEOM23_CASE_LINE=cull` 只用于确认「判据与把手互不干扰」的对照实验。
        // 禁止：这里出现 `cull_frustum(` / `.backfacing(` / 第二份焦距换算。
        let line = geom23_demo_ui::env::text("GEOM23_CASE_LINE")
            .and_then(|t| Line::parse(&t))
            .unwrap_or(Line::Instanced);
        let frustum = cam.frustum();
        let per_item = faces.iter().copied().max().unwrap_or(0);
        let plan_out = run_geometry(
            line,
            &World::new(&boxes, &frustum, cam.eye()).tris(per_item, u64::MAX),
        );
        if geom23_demo_ui::env::flag("GEOM23_CASE_TRACE", false) {
            println!("{}", plan_out.note());
        }
        let items: Vec<Item<'_>> = items
            .into_iter()
            .enumerate()
            .filter(|(i, _)| plan_out.contains(*i as u32))
            .map(|(_, it)| it)
            .collect();
        // ╚══ 接入点②之二 结束 ════════════════════════════════════════════════════╝
        let sky = SkyGradient {
            zenith: [0.0, 0.0, 0.0],
            horizon: [0.0, 0.0, 0.0],
            tint: 0.0,
        };
        // 把手层：几何全部来自 `demo_handler`（色板 / 比例 / 线宽照 Blender 5.3.1），
        // 案例只给「画在哪、屏幕多大」；`handles_on_top` 让它在视口里压在最上层。
        let size_px = self.gizmo_px();
        let layer = self
            .scene
            .gizmo_origin()
            .filter(|_| self.gizmo_visible())
            .map(|origin| gizmo_layer(self.scene.tool, origin, &cam, h as f32, size_px));
        // ╔══ 接入点①：灯光系统（唯一装配点 `demo_light::Lighting`）══════════════════╗
        // 规则：`00_doc/00_必读/03_geom23 USD 规范.md` §二 · `00_必读/06` §一「案例里不许写第二份灯」
        // 允许：`Lighting::apply(&mut world)` 出 `FrameLighting`；灯表经 `Lighting::fold` **整表**交出
        // 禁止：案例里 `Light::…` / `Distant::…` 造灯、自己乘 π 或增益、自己判阴影、自己算天色
        // 自查：本文件 grep `Light::` / `Distant::` 应只剩「取视图」一处，造灯一处都不能有
        let mut lscene = geom23_render::Scene::empty();
        let _ = self.lighting.apply(&mut lscene);
        let lights = geom23_demo_light::Lighting::fold(&lscene.lights);
        // ╚══ 接入点① 结束 ════════════════════════════════════════════════════════╝
        // 改动这一块 = 改全库口径：直接改 `demo_light`（不是改案例）
        // 案例侧只许「取视图 / 交整表 / 调 apply」，系数与分支都不属于这里
        // 新增案例照 `demo_perf` 的同名框抄一遍，四点编号保持一致
        // 自查：开框与闭框必须成对出现（只留一半 = 违规）

        // ╔══ 接入点②：渲染器（只准用货架 `demo_render`，案例不写渲染实现）═════════════╗
        // 规则：`00_必读/06` §〇「渲染器只有光栅化 / 光线追踪两台」
        // 允许：`Plan` + `BuiltinViewport::draw`；`SceneView` + `raytrace::Trace::draw`
        // 禁止：案例里 `impl Renderer`、自建光栅循环、同帧第二次 `present_bgra`
        // 自查：本文件 grep `impl Renderer` / `draw_triangle` 应为 0 命中
        let plan = Plan {
            cam: &cam,
            render: (w, h),
            view: None,
            viewport: (w, h),
            items: &items,
            sky,
            sky_tint: None,
            // 编辑器不开天光：一块纯色底（`BG`）+ 天光曲线给的单标量环境光。
            skylight: false,
            lights: &lights,
            cull: Some(Cull::None),
            handles: layer.as_ref(),
            handles_on_top: true,
        };
        self.view.draw(frame, &plan);
        // ╚══ 接入点② 结束 ════════════════════════════════════════════════════════╝
        // 换渲染器 = 换货架那一台（`pick::Choice`），不是在这个分支里加实现
        // 抗锯齿与设备轴都不在这里：AA 归 `render::aa`，执行链归渲染器 `Kind`
        // 光追与光栅必须吃**同一份**场景 / 灯 / 天空，任何一边另配一套就是两个画面
        // 自查：开框与闭框必须成对出现（只留一半 = 违规）

        if self.scene.mode == Mode::Edit {
            draw_edit_overlay(self.view.soft_mut(), &self.scene, &cam, self.scale);
        }

        // 变换把手已经随 `Plan.handles` 在 `draw` 里画完（压在最上层），这里不再单独叠一层。
        frame.present_bgra(self.view.target().pixels(), w, h);
    }

    /// 读数行：模式 / 工具 / 对象数 / 帧耗时 / 活动对象的名字与选择统计。
    ///
    /// 这些数字**不进参数面板的底注**，走性能面板的 `.extra()`：参数面板里现在有
    /// 11 颗操作 + 3 条滑条，塞满就不该再让读数把「对象」「底注」顶到看不见的地方。
    /// 点 / 边 / 面 的**总量**不在这里重复：`Perf` 的 `.counts()` 与上一次 `extra` 已经在说它们了，
    /// 这里只说「现在在编辑哪个对象、选中了几个」。量一个名字，一行一件事。
    fn stat_lines(&self) -> Vec<String> {
        let mode = match self.scene.mode {
            Mode::Object => "物体模式",
            Mode::Edit => "编辑模式",
        };
        let tool = match self.scene.tool {
            GizmoMode::Translate => "平移",
            GizmoMode::Rotate => "旋转",
            GizmoMode::Scale => "缩放",
        };
        let mut lines = vec![
            format!("模式：{mode} · {tool}"),
            format!("帧：{} · {:.1} ms", self.frames, self.frame_ms),
        ];
        if let Some(object) = self.scene.active_object() {
            let sel = if self.scene.mode == Mode::Edit {
                format!(
                    " · 已选{} {}",
                    self.scene.elem.label(),
                    self.scene.selection_count()
                )
            } else {
                String::new()
            };
            lines.push(format!("活动：{} · 共 {} 个{sel}", object.name, self.scene.objects.len()));
        }
        lines
    }

    /// 画**三扇**面板：参数（`ui::spec`）/ 灯光系统（`demo_light::Lighting::spec` + `hud`）/
    /// 性能（`demo_ui::Perf`，全库同一扇）。窗壳与控件归 `demo_ui`，动作收回来交给
    /// `ui::apply` 与 `Lighting::apply_actions` 各自落地（别人的动作不许接过来）。
    ///
    /// 必须在 3D 整帧贴完之后调（`draw` 里已经 `present_bgra`），否则面板像素会被整帧盖掉。
    fn draw_panel(&mut self, frame: &mut Frame<'_>) {
        // 面板内容归 `ui::spec`；读数走下面性能面板的 `.extra()`（参数面板已经很满）。
        let spec = ui::spec(&self.scene);
        let models = self.scene.objects.len();
        // 三角形的口径 = 渲染副本（扇形三角化之后）；面 / 点 / 边是**编辑**口径（草图 + 拓扑），
        // 两者数字不同是正常的：一个五边面 = 1 个面、5 条边、3 个三角形。
        let tris: u64 = self
            .scene
            .objects
            .iter()
            .map(|o| o.render.triangle_count() as u64)
            .sum();
        let verts: u64 = self
            .scene
            .objects
            .iter()
            .map(|o| o.vertex_count() as u64)
            .sum();
        let faces: u64 = self
            .scene
            .objects
            .iter()
            .map(|o| o.face_count() as u64)
            .sum();
        let edges: u64 = self
            .scene
            .objects
            .iter()
            .map(|o| o.edge_count() as u64)
            .sum();
        // 灯数按**净值**数：与渲染那一路同一个 `fold`，面板数字不是另算的一份。
        let mut lscene = geom23_render::Scene::empty();
        let frame_light = self.lighting.apply(&mut lscene);
        let lights = geom23_demo_light::Lighting::fold(&lscene.lights).len();
        // ╔══ 接入点①之二：灯光系统的**面板**（「案例只 apply / fold / 取视图」）══════╗
        // 数据源是插件：`spec()` 给分段、`hud()` 给读数；案例只套窗壳标题与「怎么叫回来」。
        let light_spec = ui::light_spec(&self.lighting, &frame_light);
        // ╚══ 接入点①之二 结束 ════════════════════════════════════════════════════════╝
        // ╔══ 接入点③：性能参数面板（`demo_ui::Perf` 是全库唯一模板）════════════════╗
        // 性能面板接入规则：
        // 允许：`Perf::new().counts().lights().extra().keys().spec(frame)` → `draw_panels`
        // 禁止：案例自排版读数、自定字号行距颜色、面板里加按钮（`Perf` 只读）
        // 自查：本文件 grep `FPS：` 应为 0 命中（读数只由 `Perf` 生成）
        // 渲染器名走规范第三种：内置视口渲染器-模式；驱动只有 CPU（本案例只开软光栅）。
        let per_spec = geom23_demo_ui::Perf::new(
            geom23_demo_ui::perf::viewport("光照模式"),
            // 驱动跟着真档走（默认 GPU）：写死 `false` 会在 GPU 档上印「CPU」。
            geom23_demo_ui::perf::driver(
                self.view.kind() != Kind::Cpu,
                Some(self.view.kind().label()),
            ),
        )
        .aa("关闭")
            .counts(models, tris, tris)
            .lights(lights)
            // `逻辑` 的再拆（CPU / GPU 两档同一套口径）：3D 段取视口自报耗时，面板段取覆盖层四段之和。
            .parts(self.parts_meter.feed(geom23_demo_ui::perf::Parts {
                scene_ms: self.view.ms,
                shadow_ms: 0.0,
                grid_ms: 0.0,
                ui_ms: self.overlay.ui_ms(),
            }))
            .extra({
                let mut extra = vec![
                    format!("面：{faces} ｜ 三角形：{tris}"),
                    format!("点：{verts} ｜ 边：{edges}"),
                ];
                extra.extend(self.stat_lines());
                extra
            })
            .spec(frame);
        // ╚══ 接入点③ 结束 ════════════════════════════════════════════════════════╝
        // 改版式只改 `demo_ui/src/perf.rs`（一处改、全库变），案例这边一个字都不改
        // 数字必须来自本帧真实统计：总面数不剔除，渲染面数取本帧提交量
        // 案例自有读数走 `.extra()`，一行一个 `标签：值`，不许塞进底注
        // 自查：开框与闭框必须成对出现（只留一半 = 违规）

        // ╔══ 接入点④：UI 覆盖层（窗壳 / 控件 / 贴图只归 `demo_ui`）════════════════════╗
        // UI 接入规则：
        // 允许：`Overlay::feed/run/present` + `draw_panel(s)`；`spec` 只交数据
        // 禁止：案例里 `frame.rect/text` 自绘、存面板矩形常量、第二个 `Overlay`
        // 自查：本文件 grep `frame.rect(` / `frame.text(` 应为 0 命中，`Overlay::new` 恰好 1 次
        let mut acts = Vec::new();
        let mut light_acts: Vec<geom23_demo_ui::Action> = Vec::new();
        let mut no_acts: Vec<geom23_demo_ui::Action> = Vec::new();
        self.overlay.feed(frame);
        let Self { overlay, panels, .. } = self;
        overlay.run(frame, |root| {
            let mut got = panels.get_many(&[T_PARAMS, T_LIGHT, T_PERF]);
            let p_perf = got.pop().expect("三扇都登记过");
            let p_light = got.pop().expect("三扇都登记过");
            let p_params = got.pop().expect("三扇都登记过");
            let mut slots = [
                geom23_demo_ui::Slot {
                    panel: p_params,
                    spec: &spec,
                    actions: &mut acts,
                },
                geom23_demo_ui::Slot {
                    panel: p_light,
                    spec: &light_spec,
                    actions: &mut light_acts,
                },
                geom23_demo_ui::Slot {
                    panel: p_perf,
                    spec: &per_spec,
                    actions: &mut no_acts,
                },
            ];
            geom23_demo_ui::draw_panels(root, &mut slots);
        });
        let rects = self.panels.rects();
        ui::apply(&mut self.scene, &acts);
        // 灯光的动作只回插件：案例不认识 `lt.*` 的键，插件也不认识 `em.*`。
        self.lighting.apply_actions(&light_acts);
        self.overlay.present(frame, rects);
        // ╚══ 接入点④ 结束 ════════════════════════════════════════════════════════╝
        // 顺序铁律：先贴 3D 整帧（`present_bgra`）、再 `present` 面板，反过来面板会被盖掉
        // 后端可换：今天 egui，明天 ArkUI，案例只认 `spec` / `apply` 契约
        // 面板矩形一律由 `Panel::rect()` 报给呈现区，案例不许自己算
        // 自查：开框与闭框必须成对出现（只留一半 = 违规）
    }
}

/// 选中对象的颜色提亮一点：不看面板也能认出「当前在编辑哪个」。
fn brighten(color: Color) -> Color {
    Color::rgb(
        color.r.saturating_add(26),
        color.g.saturating_add(26),
        color.b.saturating_add(26),
    )
}

/// 编辑模式叠加层：选中面铺色、所有边、所有顶点，选中的用橙色。
///
/// 三样东西的来源各不相同，别混：
/// - **面**：`Sketch` 的面表（变长），按**扇形**三角化（与 `Sketch::to_mesh` 同一口径，
///   少了这条「5 边面」就画不出来）；
/// - **边**：`PolygonTopology::edges()`（拓扑索引，四边面两条对角不会漏成边）；
/// - **点**：`Sketch::positions()`。
fn draw_edit_overlay(soft: &mut SoftRenderer, scene: &Scene, cam: &Camera, scale: f32) {
    // 叠加层的尺寸都按 pt 给，乘 DPI 比例才是物理像素——否则 200% 缩放下点小一半。
    let s = scale.max(1.0);
    let Some(object) = scene.active_object() else {
        return;
    };
    let (w, h) = (soft.target().width(), soft.target().height());
    let mvp = *cam.view_projection() * object.model();
    let positions = object.sketch.positions();
    let screen: Vec<Option<ScreenVertex>> = positions
        .iter()
        .map(|p| softmod::project(mvp, *p, w, h))
        .collect();

    // ① 选中面：先铺一层暗橙（在边与顶点之下）。
    for f in 0..object.face_count() {
        if !scene.is_face_selected(f) {
            continue;
        }
        let corners = object.sketch.face(f);
        if corners.len() < 3 {
            continue;
        }
        let p0 = screen[corners[0] as usize];
        for k in 1..corners.len() - 1 {
            let (Some(a), Some(b), Some(c)) = (
                p0,
                screen[corners[k] as usize],
                screen[corners[k + 1] as usize],
            ) else {
                continue;
            };
            soft.draw_triangle(
                painted(bumped(a), SELECTED_FACE),
                painted(bumped(b), SELECTED_FACE),
                painted(bumped(c), SELECTED_FACE),
            );
        }
    }

    // ② 所有边：被前脸挡住的自然被深度测试吃掉。
    for edge in object.topo().edges() {
        let (Some(pa), Some(pb)) = (
            screen.get(edge.id.a as usize).copied().flatten(),
            screen.get(edge.id.b as usize).copied().flatten(),
        ) else {
            continue;
        };
        soft.draw_line2d(bumped(pa), bumped(pb), EDGE);
    }

    // ③ 选中的边：两侧各偏移 1 px 再画一遍，看起来是加粗。
    for (index, edge) in object.topo().edges().iter().enumerate() {
        if !scene.is_edge_selected(index) {
            continue;
        }
        let (Some(pa), Some(pb)) = (
            screen.get(edge.id.a as usize).copied().flatten(),
            screen.get(edge.id.b as usize).copied().flatten(),
        ) else {
            continue;
        };
        let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
        let len = (dx * dx + dy * dy).sqrt().max(1.0e-6);
        let (nx, ny) = (-dy / len, dx / len);
        for k in [-1.0f32, 0.0, 1.0] {
            soft.draw_line2d(
                shifted(pa, nx * k * s, ny * k * s),
                shifted(pb, nx * k * s, ny * k * s),
                SELECTED,
            );
        }
    }

    // ④ 顶点：先画全部小点，再画选中的大点。
    for (i, p) in screen.iter().enumerate() {
        let Some(p) = p else { continue };
        if !scene.is_vertex_selected(i as u32) {
            draw_dot(soft, *p, 2.5 * s, VERT);
        }
    }
    for (i, p) in screen.iter().enumerate() {
        let Some(p) = p else { continue };
        if scene.is_vertex_selected(i as u32) {
            draw_dot(soft, *p, 4.5 * s, SELECTED);
        }
    }
}

/// 变换把手：几何全部来自 `demo_handler`（唯一实现），案例只给「画在哪、屏幕多大」。
///
/// `size_px` 是屏幕像素口径的把手半径；这里按「原点到眼睛的距离」换算成世界长度，
/// 于是拉远拉近把手在屏幕上大小恒定（Blender 的手感）。
fn gizmo_layer(
    tool: GizmoMode,
    origin: Vec3,
    cam: &Camera,
    viewport_h: f32,
    size_px: f32,
) -> geom23_handler::Handler {
    let mut h = geom23_handler::Handler::new();
    let wpp = world_per_pixel(
        (origin - cam.eye()).length(),
        cam.perspective().fov_y_rad,
        viewport_h,
    );
    h.push(
        &geom23_handler::TransformHandles::new(handler_mode(tool), origin, size_px * wpp)
            // 移动箭头的长度与粗细按像素算（与本行 `size` 无关），所以像素比例也要给它。
            .with_px(wpp)
            .build(),
    );
    h
}

/// 案例的工具枚举 → 把手层模式。
fn handler_mode(tool: GizmoMode) -> geom23_handler::Mode {
    match tool {
        GizmoMode::Translate => geom23_handler::Mode::Move,
        GizmoMode::Rotate => geom23_handler::Mode::Rotate,
        GizmoMode::Scale => geom23_handler::Mode::Scale,
    }
}

/// 起手执行链：**内置视口渲染器的 CPU 软光栅**（`Kind::Cpu`）。
///
/// 只认货架给的名字（`Kind::of_id`），案例不自己解析字符串；点名 `vulkan` / `gles`
/// 就换那条链，写错了退回默认，不 panic——起手档不该因为环境变量打错就开不了窗。
fn kind_from_env() -> Kind {
    std::env::var("GEOM23_EDIT_KIND")
        .ok()
        .and_then(|id| Kind::of_id(&id))
        .unwrap_or(Kind::Cpu)
}

/// 顶点小方块（屏幕空间，往近偏一点深度）。
fn draw_dot(soft: &mut SoftRenderer, p: ScreenVertex, half: f32, color: Color) {
    let z = (p.z + OVERLAY_BIAS).min(1.0);
    let a = ScreenVertex::new(p.x - half, p.y - half, z, color);
    let b = ScreenVertex::new(p.x + half, p.y - half, z, color);
    let c = ScreenVertex::new(p.x + half, p.y + half, z, color);
    let d = ScreenVertex::new(p.x - half, p.y + half, z, color);
    soft.draw_triangle(a, b, c);
    soft.draw_triangle(a, c, d);
}

fn bumped(p: ScreenVertex) -> ScreenVertex {
    ScreenVertex::new(p.x, p.y, (p.z + OVERLAY_BIAS).min(1.0), p.color)
}

/// 改色（`draw_triangle` 只吃顶点色，不吃单独的颜色参数）。
fn painted(p: ScreenVertex, color: Color) -> ScreenVertex {
    ScreenVertex::new(p.x, p.y, p.z, color)
}

fn shifted(p: ScreenVertex, dx: f32, dy: f32) -> ScreenVertex {
    ScreenVertex::new(p.x + dx, p.y + dy, (p.z + OVERLAY_BIAS).min(1.0), p.color)
}

impl App for Case {
    fn start(&mut self) -> Result<()> {
        println!(
            "编辑模式案例已开窗：1 物体模式 / 2 编辑模式；G 平移 / R 旋转 / S 缩放；\
             编辑模式 3 点 / 4 线 / 5 面；点线面操作在左侧面板「操作」区，灰的=未实现或选区不适用。"
        );
        println!(
            "渲染器：内置视口渲染器（demo_render）· 执行链 {}；换链设 GEOM23_EDIT_KIND=cpu|vulkan|gles。",
            self.view.kind().label()
        );
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let started = Instant::now();
        self.frames += 1;

        let px = frame.size_px();
        if px.0 != self.viewport.0 || px.1 != self.viewport.1 || self.view.target().width() == 1 {
            self.viewport = (px.0.max(1), px.1.max(1));
            self.view.resize((self.viewport.0, self.viewport.1));
        }
        self.scale = frame.scale().max(0.01);

        if self.pump(frame) {
            frame.request_close();
            return Ok(());
        }

        self.draw(frame);
        self.draw_panel(frame);

        // 呈现面：CPU 档整窗一块——3D 与面板都在后缓冲里，贴后缓冲与它对得上；
        // GPU 档 3D 归交换链，只报面板那几块，漏报的表现就是「面板被交换链盖回 3D」。
        if self.view.kind() == Kind::Cpu {
            let (w_pt, h_pt) = frame.size();
            frame.set_present_regions(&[(0.0, 0.0, w_pt, h_pt)]);
        } else {
            let rects = self.panels.rects();
            let regions = self.overlay.regions(&rects);
            frame.set_present_regions(&regions);
        }

        self.frame_ms = started.elapsed().as_secs_f32() * 1000.0;

        // 第 3 帧原样导出软目标：无 GPU 的机器（CI、远程桌面）也能留一张画面证据。
        if self.frames == 3 && let Ok(path) = std::env::var("GEOM23_EDIT_DUMP") {
            let _ = self.view.target().write_ppm(&path);
        }
        Ok(())
    }
}

pub fn app() -> Box<dyn App> {
    Box::new(Case::new())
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
        .filter(|(w, h)| *w >= 480 && *h >= 320)
        .unwrap_or((1180, 720));

    let config = EngineConfig::new("geom23 — 编辑模式（新建立方体 / 点线面 / 变换）", win_w, win_h)
        .with_view(Path::Viewport3d)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, Case::new()) {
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

    /// 一帧真的画出东西：地面 + 立方体 + 把手都有像素，且深度缓冲不是全 0。
    #[test]
    fn one_frame_paints_geometry_and_the_gizmo() {
        let mut case = Case::new();
        case.viewport = (640, 400);
        case.view.resize((640, 400));
        let (_, h) = case.viewport;
        let cam = case.camera();
        // 实体这一遍走货架渲染器（与 `draw` 同一条路）。
        let items = [
            Item {
                mesh: case.ground.view(),
                model: Mat4::IDENTITY,
                base: GROUND,
                surface: SurfaceParams::default(),
                texture: None,
                tint: [1.0, 1.0, 1.0],
            },
            Item {
                mesh: case.scene.objects[0].render.view(),
                model: case.scene.objects[0].model(),
                base: case.scene.objects[0].color,
                surface: SurfaceParams::default(),
                texture: None,
                tint: [1.0, 1.0, 1.0],
            },
        ];
        // 灯与环境光同源：测试也走 `demo_light`（不在测试里另摆一盏太阳）。
        let mut lscene = geom23_render::Scene::empty();
        let _ = case.lighting.apply(&mut lscene);
        let lights = geom23_demo_light::Lighting::fold(&lscene.lights);
        let plan = Plan {
            cam: &cam,
            render: (640, 400),
            view: None,
            viewport: (640, 400),
            items: &items,
            sky: SkyGradient {
                zenith: [0.0, 0.0, 0.0],
                horizon: [0.0, 0.0, 0.0],
                tint: 0.0,
            },
            sky_tint: None,
            skylight: false,
            lights: &lights,
            cull: Some(Cull::None),
            // 把手层：本案例当前不画（demo_handler 已接入视口，接线逐案例落）。
            handles: None,
            handles_on_top: true,
        };
        // `draw` 要 `Frame`，单测里只验「软目标真的被写」，直接走 `draw_cpu` 口径：
        // 用一块一次性 `BuiltinViewport` 代替宿主帧，画完再把结果并回案例。
        let mut view = BuiltinViewport::new(Kind::Cpu, (640, 400));
        view.set_bg(BG);
        view.draw_cpu_only(&plan);
        let without = view.stats().pixels;
        assert!(without > 0, "地面与立方体必须写出像素");
        // 把手层走 `Plan.handles`（与窗口里同一条路径）：同一份 items 再画一遍，只多一个把手层。
        let origin = case.scene.gizmo_origin().unwrap();
        let layer = gizmo_layer(GizmoMode::Translate, origin, &cam, 400.0, 110.0);
        let plan = Plan { handles: Some(&layer), ..plan };
        view.draw_cpu_only(&plan);
        assert!(view.stats().pixels > without, "把手必须再写出像素");
        assert!(
            view.target().depth().iter().any(|d| *d > 0.0),
            "深度缓冲不该是全 0"
        );
        let _ = h;
        case.view = view;
    }

    /// 事件处理链：点顶面 → 选中那个面；拖蓝轴 → 对象真的往上走。
    ///
    /// 单测这里走的是 `press` / `drag_to`（窗口里左键与拖动调的就是这两个），
    /// 所以屏幕坐标一律用 `project` 现算，和画面同一套投影。
    #[test]
    fn pressing_and_dragging_through_the_handlers_selects_and_moves() {
        let mut case = Case::new();
        case.viewport = (640, 400);
        case.scale = 1.0;
        let (w, h) = case.viewport;
        let cam = case.camera();
        let vp = *cam.view_projection();
        let project_pt = |p: Vec3| {
            softmod::project(vp, p, w, h).map(|s| Vec2::new(s.x, s.y))
        };

        // ① 编辑模式 + 面模式，点顶面中心 → 选中 +Z 面。
        case.scene.set_mode(Mode::Edit);
        case.scene.set_elem(ElemKind::Face);
        let top = case.scene.objects[0]
            .model()
            .transform_point3(Vec3::new(0.0, 0.0, model::CUBE_HALF));
        let top_px = project_pt(top).expect("顶面中心必须在画面里");
        case.press(top_px, false, &cam);
        assert!(
            case.scene.is_face_selected(0),
            "点顶面中心该选中 +Z 面（0 号面）"
        );
        assert_eq!(case.scene.selection_count(), 1);

        // ② 物体模式，抓蓝轴（+Z）中段往上拖 → 对象的世界中心升高。
        case.scene.set_mode(Mode::Object);
        case.scene.set_tool(GizmoMode::Translate);
        let before = case.scene.objects[0].model().transform_point3(Vec3::ZERO);
        let origin = case.scene.gizmo_origin().unwrap();
        let len = gizmo::widget_world_len(case.gizmo_px(), origin, &cam, h as f32);
        let axis_px = project_pt(origin + Vec3::Z * len * 0.5).expect("蓝轴必须在画面里");
        case.press(axis_px, false, &cam);
        assert!(case.grab.is_some(), "点在蓝轴上必须抓住把手");
        case.drag_to(Vec2::new(axis_px.x, axis_px.y - 40.0), &cam);
        let after = case.scene.objects[0].model().transform_point3(Vec3::ZERO);
        assert!(
            after.z > before.z + 0.05,
            "往上拖蓝轴，对象该升高：{before:?} → {after:?}"
        );
    }

    /// 灯光面板接的是**插件真值**：分段来自 `Lighting::spec`、读数来自 `Lighting::hud`，
    /// 动作经 `apply_actions` 落地后真的改变 `apply` 写进场景的灯表。
    ///
    /// 反例就是「一排拖不动的滑条」：面板数字好看，画面不变。这里两头顶着测：
    /// 关天空总开关 → 场景里连太阳都不写。
    #[test]
    fn the_light_panel_is_wired_to_the_real_lighting() {
        let mut case = Case::new();
        let mut before = geom23_render::Scene::empty();
        let f = case.lighting.apply(&mut before);
        assert!(
            !before.lights.is_empty(),
            "天光开着时 `apply` 必须写太阳灯"
        );
        assert!(before.ambient() > 0.0, "天光开着时环境光不该是 0");

        let spec = ui::light_spec(&case.lighting, &f);
        assert!(
            spec.sections.iter().any(|s| s.title == "天空系统"),
            "总开关那一段必须来自插件：{:?}",
            spec.sections.iter().map(|s| &s.title).collect::<Vec<_>>()
        );
        assert!(
            spec.sections.iter().any(|s| s.title.starts_with("灯光（")),
            "灯列表那一段必须来自插件"
        );
        // 底注 = 三行读数 + 一行「怎么叫回来」；空底注等于面板在撒谎。
        assert!(spec.footer.len() >= 3, "hud 三行读数必须在底注里");
        assert!(
            spec.footer.iter().any(|l| l.starts_with("太阳 ")),
            "读数第一行该是太阳角度 / 照度：{:?}",
            spec.footer
        );

        // 关掉天空总开关：真值变 → 灯表里没有太阳、环境光归零、读数也不再报 lx。
        case.lighting.apply_actions(&[geom23_demo_ui::Action::Toggle {
            key: geom23_demo_light::K_SKY_ON.to_owned(),
            on: false,
        }]);
        let mut after = geom23_render::Scene::empty();
        let f = case.lighting.apply(&mut after);
        assert!(
            after.lights.is_empty(),
            "天空关了就不许再写太阳灯：{} 盏",
            after.lights.len()
        );
        assert_eq!(after.ambient(), 0.0, "天空关了环境光必须归零");
        assert!(
            case.lighting.hud(&f)[0].starts_with("天空 关"),
            "读数要跟着说「关」，不能还印 102500 lx"
        );
    }

    /// `L` 收放灯光面板：最小化时不再占格、也不再吃鼠标；再按一次回来。
    #[test]
    fn the_light_panel_can_be_minimized_and_called_back() {
        let mut case = Case::new();
        assert_eq!(case.panels.len(), 3, "参数 / 灯光 / 性能各一扇");
        // 起手最小化（只有性能参数展开），但一按 `L` 就出来。
        assert!(case.panels.peek(T_LIGHT).unwrap().minimized, "灯光面板默认最小化");
        assert!(!case.panels.peek(T_PERF).unwrap().minimized, "性能参数默认展开");
        case.on_key(Key::KeyL);
        assert!(!case.panels.peek(T_LIGHT).unwrap().minimized, "L 该打开灯光面板");
        // 摆一次格子，再验它真的挡住指针（标题栏一按就拖动，不许把视角带跑）。
        case.panels.arrange([1200.0, 800.0]);
        let rect = case.panels.peek(T_LIGHT).unwrap().rect();
        assert!(
            case.ui_hit(rect[0] + 4.0, rect[1] + 4.0),
            "灯面板的标题栏必须挡住指针（否则一拖就把视角带跑）"
        );
        case.on_key(Key::KeyL);
        assert!(case.panels.peek(T_LIGHT).unwrap().minimized, "再按 L 该收起");
    }
}
