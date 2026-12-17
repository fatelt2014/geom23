// USD 符合性待核：未过契约 §21 三闸
//! 是什么：最小场景的**壳**——窗口、尺寸、拼 `Plan`、上屏。场景本体在 `mod.rs`，本文件不造模型、
//!   不造材质、不造灯，只做「取场景 → 拼 `Plan` → 交渲染器 → 上屏」。
//! 参数和返回：`run()` 开窗跑到底；`MiniCase` 实现 `App` 的 `start` / `frame`。
//! 一般用法：`cargo run -p geom23-demo-light --bin geom23-demo-mini --release`；
//!   `GEOM23_WINDOW=WxH` 改窗口，`GEOM23_FRAMES=N` 跑够 N 帧自动退出（冒烟用），
//!   `GEOM23_MIN_FREEZE=1` 第二帧起冻住输入（抓图验收要三档画同一帧态）。
//! 用在案例：`00_scene` 的最小装配样例（默认档 = 光线追踪渲染器，
//!   `GEOM23_MIN_RENDERER=viewport|raytrace` 可开局就换一台）。
//!
//! ## 一个案例、四条出图路径
//!
//! 规范 §29 把四台渲染器按「谁出像素」分四条路径（见 [`Choice`] 的对照表）：A = CPU 软光栅、
//! B = Vulkan 光栅、C = GLES 光栅、D = 光线追踪。本案例**必须四条都出得来**——
//! 灯表整表、剔除与双面、天空 pass 这些口径，就在这个最小现场上验，别处
//! （`library-showcase` 那套场景）是补充判据，不是替代品。
//! 换档：键 `1/2/3` 选执行链（CPU / Vulkan / GLES）、键 `4` / `6` 选渲染器（内置视口 / 光线追踪）
//! ——键位表、切换状态、读数卡的「当前渲染器」与提示行全归渲染器货架 `geom23_pipeline::shortcut`
//! （壳只持有 [`Switch`] 一个值），键 `D` 切渲染比例。
//!
//! 货架的第三台（光栅化渲染器）本案例**不接**：§29 只冻结 A/B/C/D 四条路径，它不在其中，
//! 接进来就是第五条不同口径的纹路（见 [`SUPPORTED`]）。
//!
//! ## 事件只有一处
//!
//! 本文件**不 `match Event`**：所有鼠标 / 键盘状态都由 `05_input::Input` 收好，
//! 这里只问「这一帧按下了吗 / 指针在哪 / 滚轮几行」，然后决定「谁该动」。

/// ⚠⚠ **接入区**：本文件只做「取 → 拼 → 交 → 上屏」，下面每一行都是别人的东西。
/// 加一行新 `use` 之前先问：这东西该不该在壳里？窗口与帧循环归 `engine`、呈现归 `01_renderer`、
/// 事件归 `05_input`、拾取与把手数学归 `handler`——壳只**问**，不**算**。
use std::time::Instant;

use geom23_core::error::Result;
use geom23_core::math::{Quat, Vec2, Vec3};
use geom23_handler::pick::pick;
use geom23_handler::{Axis, Mode};
use geom23_demo_perf::{Card, Painted, Snapshot};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;
use geom23_platform::event::{Modifiers, MouseButton};
use geom23_pipeline::pick::Choice;
use geom23_pipeline::shortcut::{Keymap, Switch};
use geom23_pipeline::viewport::{BuiltinViewport, Kind};

use super::{keys, raytrace, MiniScene};
use crate::camera::Drag;
use crate::input::Input;
use crate::select::{ObjId, Selection};

/// 出图路径：规范 §29 的四条路径里，本案例必须能出**全部四条**。
///
/// | 代号 | 路径 | 本案例的落点 |
/// |---|---|---|
/// | A | CPU 软光栅 | `Choice::Viewport` + `Kind::Cpu` |
/// | B | Vulkan 光栅 | `Choice::Viewport` + `Kind::Vulkan` |
/// | C | GLES 光栅 | `Choice::Viewport` + `Kind::Gles` |
/// | D | 光线追踪 | `Choice::Raytrace`（光追 V2，CPU / GPU 内核按 `Kind` 选） |
///
/// 另有 `Choice::Raster`（货架光栅化渲染器）：**本案例不接**——`03` §29 只冻结 A/B/C/D 四条路径，
/// 它不在其中，接进来就是第五条不同口径的纹路（§29.4 白名单不含它）。切换器的 `supported`
/// 把它挡在门外，键 `5` 与 `GEOM23_MIN_RENDERER=raster` 都不会生效。
///
/// 渲染器枚举本体用货架的 `geom23_pipeline::pick::Choice`（案例不自建 `enum Renderer`，契约 §〇）；
/// 数字键 `1`–`3` 换执行链、`4` / `6` 换渲染器，键位、切换与读数卡文案归货架
/// `geom23_pipeline::shortcut::Switch`，本案例只持有它。
///
/// 为什么必须四条都能出：以前这个案例只有 D，灯表整表、剔除与双面、天空 pass 这些口径
/// 在唯一的最小案例上一条都验不到，只能去别的案例借场景。

/// 本案例接的渲染器：`03` §29 四条路径只由两家实现——内置视口出 A/B/C，光追出 D。
///
/// 交给 [`Switch::with`]：不在表里的档键位按下也不生效（§29 之外不留第五条纹路）。
pub(super) const SUPPORTED: &[Choice] = &[Choice::Viewport, Choice::Raytrace];

/// 本帧走哪条：`GEOM23_MIN_RENDERER=viewport|raytrace`，**默认光追**（保持既有观感与耗时）。
fn renderer_from_env() -> Choice {
    match std::env::var("GEOM23_MIN_RENDERER")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("内置视口") | Some("视口") => Choice::Viewport,
        Some("光追") | Some("光线追踪") => Choice::Raytrace,
        // 规范里没有的档（含已撤下的 `raster`）一律回默认，不悄悄落回别的口径。
        Some(v) => Choice::of_id(v)
            .filter(|c| SUPPORTED.contains(c))
            .unwrap_or(Choice::Raytrace),
        None => Choice::Raytrace,
    }
}

/// 开局执行链：`GEOM23_MIN_KIND=cpu|vulkan|gles`，不设 = GPU 优先（没有独显就 CPU）。
fn kind_from_env() -> Kind {
    match std::env::var("GEOM23_MIN_KIND")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("cpu") => Kind::Cpu,
        Some("vulkan") => Kind::Vulkan,
        Some("gles") => Kind::Gles,
        _ => [Kind::Vulkan, Kind::Gles]
            .into_iter()
            .find(|k| k.usable())
            .unwrap_or(Kind::Cpu),
    }
}

/// 最小场景的壳：一份场景 + 一台光线追踪 V2 + 一份输入状态。
struct MiniCase {
    /// 场景本体（模型 / 材质 / 灯 / 机位）。
    scene: MiniScene,
    /// 光线追踪 V2（完整路径追踪）：本案例的**默认渲染器**。
    ///
    /// 以前这一档是内置视口渲染器（软光栅 + GPU 链）；现在换成光追 V2——它是唯一能算
    /// 全反射 / 全折射 / 多次弹射的那台，材质与灯都按 USD 折算的那一份进。
    rt: raytrace::Tracer,
    /// 内置视口渲染器（键 `4` / `GEOM23_MIN_RENDERER=viewport`）：软光栅 + 可选 GPU 链。
    ///
    /// `None` = 还没建（第一次走 `Choice::Viewport` 时按当时尺寸建）；换 `kind` 或换尺寸重建。
    /// 为什么不像 `rt` 一样常驻：光追档是默认，绝大多数运行不需要这台；建它要建交换链。
    view: Option<BuiltinViewport>,
    /// 渲染器切换器：当前渲染器 / 执行链 / 键位表 / 读数卡抬头与提示行**全归货架**
    /// （`geom23_pipeline::shortcut::Switch`），壳不自己记「现在用哪台」。
    switch: Switch,
    /// `GEOM23_MIN_FREEZE=1`：第 2 帧之后**不再读指针 / 按键**。
    ///
    /// 为什么要有它：抓图验收要三档（A/B/C 或 D）画的是**同一帧态**。窗口被脚本抢到前台后，
    /// 物理光标正好落在窗口里，一次误触的按下/滚轮就把相机转偏半圈——三张图各拍各的机位，
    /// 逐像素比对全是假的（本轮实测：两次同一档抓图 maxdiff 234）。冻结输入后三档同机位同选中集。
    freeze: bool,
    /// 已经冻住了（第一帧照常读输入，让脚本有机会发命令）。
    frozen: bool,
    /// 上一帧的客户区尺寸（变了就重建软目标）。
    viewport: (u32, u32),
    /// 本帧输入（全仓唯一的事件维护点）。
    input: Input,
    /// 选中集：**唯一一份**（`crate::select::Selection`，在 `00_scene/06_select/`）。
    ///
    /// 壳只持有它、按规则改它，不自己记「选中了哪个物体」——否则每个案例都会长出第二份，
    /// 而 `03_edit` 已经有一份 `Scene::active` 了。
    selection: Selection,
    /// 抓着的轴：`Some` = 这次按下落在把手上，视角不许转。
    grab: Option<Axis>,
    /// 抓轴那一刻的光标位置（pt）：拖动增量 = 当前位置 − 这个点，每次写回后更新。
    ///
    /// 它是个**输入游标**，不是场景状态：场景里只有一份变换真值（`Part::model` + `Part::aim`）。
    drag_from: Option<(f32, f32)>,
    /// 当前工具（`W`/`E`/`R` 切换的那一档）：**画哪一把**由「工具 ∩ 对象能力」定。
    ///
    /// 它是壳的状态，不是场景的属性：同一个立方体既能拖也能转，画哪一把取决于用户此刻想干吗。
    /// 本案例还没有工具键（写入路径先通，键位随后），所以固定停在 `Move`。
    tool: Mode,
    /// 高亮的轴（抓着的，或指针悬停的）：只影响把手配色，不影响逻辑。
    hot: Option<Axis>,
    /// 指针是否压在**选中盒**的棱上：盒子本身也是能碰的目标，碰到就高亮加粗。
    hot_box: bool,
    /// 性能读数卡（`03_geom23_demo/demo_perf`）：**只有一块卡**，位置 / 宽 / 字号 / 底色都在卡里。
    ///
    /// 壳只做两件事：每帧末尾交一份 `Snapshot`；指针压上去时问它 `blocks`。
    perf: Card,
    /// 卡抬头现在写的是哪台渲染器的规范名（换渲染器 / 换显示模式就跟不上，要换卡）。
    ///
    /// 存**名字串**而不是枚举：内置视口的抬头跟着显示模式走，比一比就全照顾到了。
    perf_for: String,
    /// 上一帧光栅段耗时（ms）——报给卡，壳不解释它。
    t_raster: f32,
    /// 上一帧上屏耗时（ms）。
    t_present: f32,
    /// 上一帧回调总耗时（ms）：卡的中位 / p99 / 卡顿都从这个窗口算。
    frame_ms: f32,
    /// 「这条 GPU 链没出图、回落 CPU」这件事报过没有（报过就不再刷屏，出图后复位）。
    fallback_reported: bool,
    /// 帧计数（分段计时每隔 60 帧打一行）。
    frames: u32,
    /// **渲染比例**：追图按「显示分辨率 ÷ 这个数」渲染，再放大上屏。
    ///
    /// 为什么要有：光追是逐像素的，2560×1600 就是 410 万像素——按显示分辨率 1:1
    /// 渲染时每帧的解析 / 编码 / 读回全部被放大 8 倍多。降到 1/2 就是 4 倍提速，
    /// 而路径追踪本来就在多帧累积收敛，放大后的锯齿很快就被抹平。
    /// 1 = 1:1（最清晰、最慢），2 = 半分辨率，4 = 四分之一。
    render_div: u32,
}

impl MiniCase {
    fn new() -> Self {
        // 名字表跟着场景一起出来，但壳只用号（`pick_id`）：名字是面板 / 日志才要的说法。
        let (scene, _names) = MiniScene::new();
        // 渲染器切换器：开局选哪台（环境变量）与哪条链（环境变量 / GPU 优先），之后键 `1`–`6` 全交给它。
        //
        // 默认档 = **GPU 优先**（Vulkan → GLES → CPU）：光追 V2 的 GPU 内核现在也吃
        // 三角网格体了（`gen_v2.py` 的 Möller–Trumbore 那一支），本场景的立方体
        // 在 GPU 档画得出来。能不能真跑问引擎的 `available()`，不自己猜。
        let switch = Switch::with(
            renderer_from_env(),
            kind_from_env(),
            SUPPORTED,
            Keymap::DEFAULT,
        );
        // 读数卡的「当前渲染器」与提示行都从切换器要（货架给的规范名 / 键位表派生），壳不拼字符串。
        let perf = Card::new(switch.profile()).hint(switch.hint());
        let perf_for = switch.profile();
        Self {
            scene,
            rt: raytrace::Tracer::new(),
            view: None,
            switch,
            // 抓图验收用：`GEOM23_MIN_FREEZE=1` 冻住机位与选中集，三档才画同一帧态。
            freeze: std::env::var_os("GEOM23_MIN_FREEZE").is_some(),
            frozen: false,
            viewport: (0, 0),
            input: Input::new(),
            selection: Selection::new(),
            grab: None,
            drag_from: None,
            hot: None,
            hot_box: false,
            // 先通写入路径，再上 W/E/R：没有写入的档位画出来就是拖不动的假旋钮。
            tool: Mode::Move,
            perf,
            perf_for,
            t_raster: 0.0,
            t_present: 0.0,
            frame_ms: 0.0,
            fallback_reported: false,
            frames: 0,
            // 渲染比例（虚拟屏）：**默认 1/4**——光追是逐像素的，2560×1600 就是 410 万像素，
            // 1:1 渲染时每帧的解析/编码/读回全被放大 8 倍多；1/4 只要 1/16 的像素（实测帧
            // 150 → 19 ms），而路径追踪本来就在多帧累积收敛，放大后的锯齿很快被抹平。
            // `GEOM23_MIN_SCALE=1|2|4` 可覆盖；键 `D` 循环切 1 → 2 → 4。
            render_div: match std::env::var("GEOM23_MIN_SCALE")
                .ok()
                .as_deref()
                .map(str::trim)
                .and_then(|v| v.parse::<u32>().ok())
            {
                Some(v) if v >= 1 => v.clamp(1, 4),
                _ => 4,
            },
        }
    }

    /// 客户区变了：记下新尺寸（渲染尺寸 = 显示尺寸，本案例不做超采样）。
    ///
    /// 软目标由渲染器那台自己按尺寸重建（`01_renderer` 的规矩：尺寸归渲染器），
    /// 壳只记「这一帧的客户区多大」。
    fn resize(&mut self, px: (u32, u32)) {
        self.viewport = px;
    }

    /// 视口高宽比（相机、拾取都要它，算一次）。
    fn aspect(&self) -> f32 {
        self.viewport.0 as f32 / self.viewport.1.max(1) as f32
    }

    /// 指针压在哪根轴上（屏幕空间，5 px 容差，`handler::pick` 的口径）。
    ///
    /// 没选中物体就没有把手，这里直接 `None`——「点击物体才出现」在**判据**这一层就生效，
    /// 不只是画面上不画：没有把手的时候，左键按哪儿都是转视角。
    fn axis_under_cursor(&self) -> Option<Axis> {
        let (vw, vh) = self.viewport;
        if vw == 0 || vh == 0 {
            return None;
        }
        // 判据与画面同一帧、同一台相机、同一视口高：把手是屏幕恒定的，
        // 尺寸差一点，「看到的位置」和「点得中的位置」就差半个把手。
        let cam = self.scene.camera(self.aspect());
        let gizmo =
            crate::handle::gizmo(&self.selection, &self.scene, &cam, vh as f32, None, self.tool)?;
        let (x, y) = self.input.cursor_px();
        pick(&gizmo, &cam, (vw, vh), Vec2::new(x, y))
    }

    /// 指针是否压在**选中盒的棱**上（同一个 5 px 容差，同一份外扩）。
    ///
    /// 盒子也是能碰的目标：碰到就高亮（白 + 三倍线宽），按下这一下不转视角、也不改选中。
    fn box_under_cursor(&self) -> bool {
        // 盒子默认不画（Blender 的选中态没有包围盒），不画的东西不该能点中。
        if !geom23_handler::theme::SELECT_BOX {
            return false;
        }
        let (vw, vh) = self.viewport;
        if vw == 0 || vh == 0 {
            return false;
        }
        let Some(id) = self.selection.active() else {
            return false;
        };
        let Some(anchor) = self.scene.anchor(id) else {
            return false;
        };
        let cam = self.scene.camera(self.aspect());
        let px = crate::handle::px_for(anchor.origin, &cam, vh as f32);
        let (x, y) = self.input.cursor_px();
        geom23_handler::pick::on_aabb(
            anchor.origin,
            anchor.half,
            px,
            &cam,
            (vw, vh),
            Vec2::new(x, y),
        )
    }

    /// 抓住的轴 + 光标位移 ⇒ 写进场景。返回 `true` = 这一下真的改了场景。
    ///
    /// **换算只有这一处**：屏幕上 1 px 在物体所在深度对应多长（透视：`2·d·tan(fov/2)/h`），
    /// 再把这段位移投影到抓到的轴上（抓 X 就只动 X，不许斜着飘）。
    /// 壳只做「像素 → 世界」这一层换算，几何与写回都在场景里（`MiniScene::drag` / `turn`）。
    fn drag_selected(&mut self, axis: Axis, from: (f32, f32), to: (f32, f32)) -> bool {
        let (_, vh) = self.viewport;
        let Some(id) = self.selection.active() else {
            return false;
        };
        let Some(anchor) = self.scene.anchor(id) else {
            return false;
        };
        let cam = self.scene.camera(self.aspect());
        // 光标所在深度：眼睛到把手原点的距离（透视缩放的基准）。
        let depth = (anchor.origin - cam.eye()).length().max(1e-3);
        let per_px =
            2.0 * depth * (cam.perspective().fov_y_rad * 0.5).tan() / vh.max(1) as f32;

        match self.tool {
            Mode::Move => {
                // 相机基：屏幕右 / 屏幕上是「世界里的哪两个方向」。
                let fwd = (anchor.origin - cam.eye()).normalized_or_zero();
                let right = fwd.cross(Vec3::Z).normalized_or_zero();
                let up = right.cross(fwd);
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                // 屏幕 y 向下、世界上向上：`dy` 取负。
                let screen = right * (dx * per_px) - up * (dy * per_px);
                // 抓到哪根轴就只动哪根：投影到轴向量上。
                // ⚠⚠ 写入口在 `edit`，不在场景上：场景只持真值，拖拽语义归编辑那一层。
                let dir = axis.dir();
                super::edit::drag(&mut self.scene, id, dir * screen.dot(dir))
            }
            Mode::Rotate => {
                // 旋转把手：绕「视线」转，横向位移折成角度（`0.01 rad/px`，一圈 628 px）。
                // 视图轴（`Axis::View`）本来就该用视线；抓到 X/Y/Z 时同理，优先绕该轴。
                let dir = match axis {
                    Axis::View => (anchor.origin - cam.eye()).normalized_or_zero(),
                    other => other.dir(),
                };
                let angle = (to.0 - from.0) * 0.01;
                super::edit::turn(&mut self.scene, id, Quat::from_axis_angle(dir, angle))
            }
            // 缩放还没有写入实现，也没在 `handles` 里声明：工具切到 Scale 时不动。
            Mode::Scale => false,
        }
    }

    /// 指针点中了哪个对象（世界射线求交，取最近的一件；空白处 = `None`）。
    ///
    /// 参数是**物理像素**（`Input::clicked_px`）：射线是按视口的物理像素算的。
    /// 传 pt 在 DPI ≠ 1 的屏上会让射线整体偏左上——高亮准、点击不中，那是典型症状。
    fn object_at(&self, px: (f32, f32)) -> Option<ObjId> {
        let (vw, vh) = self.viewport;
        if vw == 0 || vh == 0 {
            return None;
        }
        self.scene.pick_id(px, (vw, vh), self.aspect())
    }

    /// 事件 → 动作：**先问把手，再问视角**；抬手时才判「点中了谁」。
    ///
    /// 按下那一下的顺序钉死：
    /// 1. 指针在把手上 ⇒ 抓住那根轴，相机**不许**转（否则「想拉 X 轴，视角却飞了」）；
    /// 2. 不在把手上 ⇒ 左键转、右键平移（`02_camera::Rig`，唯一一份导航）。
    ///
    /// 转多少度、贴多近、到边界怎么办全在 `Rig` 里；这里只做「谁该动」的判断。
    /// 「这一下是点击还是拖动」不在这里判：`05_input` 已经把结论算好（`clicked_pt`），
    /// 所以「转完视角」不会顺手换掉选中，而每个案例的容差也不会各漂一个值。
    ///
    /// **只管指针**：按键分发在 `keys.rs`（[`keys::apply`]）。两件事分开，是因为它们改的
    /// 是两个东西——指针改「相机怎么动 / 选中是谁」，按键改「壳自己怎么配」（方向、执行链）。
    /// 混在一个函数里，加一个快捷键就往这段 40 行的指针逻辑里插一句，读的人分不清
    /// 「这条 if 是在判输入还是在绑快捷键」。
    fn pump(&mut self, frame: &Frame<'_>) {
        let h_pt = frame.size().1.max(1.0);
        // ⚠⚠ 接入点⑦·输入：**全仓唯一**的事件维护点是 `05_input::Input`。
        // ⚠⚠ 只准这样接：`self.input.pump(frame.events())`，之后只问「按下 / 抬起 / 移动 / 滚轮 / 按键」。
        // ⚠⚠ 不许：在这里 `match Event`，或自己算「算不算点击」的那套容差。
        // ⚠⚠ 后果：第二份输入层——同一帧两个地方判点击，选中与视角会互相抢。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §一 条 16 + `00_必读/11`（事件只有一处）。
        self.input.pump(frame.events());

        // 指针压在读数卡上：那块是 UI，不是画布——按下 / 拖 / 滚轮 / 点选都不许落到场景。
        // 判据只有一处（`Card::blocks` → `Overlay::blocks`：上一帧真画出来的层矩形），壳不自己算矩形。
        let over_card = self
            .perf
            .blocks(self.input.cursor_pt().0, self.input.cursor_pt().1);

        // 丢焦点 / 被抢指针：拖动一律断开，别「粘住」在按着状态。
        if self.input.focus_lost() || self.input.capture_lost() || self.input.pointer_left() {
            self.scene.rig_mut().end();
            self.grab = None;
            self.drag_from = None;
        }

        if self.input.just_pressed(MouseButton::Left) && !over_card {
            match self.axis_under_cursor() {
                Some(axis) => {
                    // 在把手上：抓轴，并记下起点算增量。这一下**不转视角**。
                    self.grab = Some(axis);
                    self.hot = Some(axis);
                    self.drag_from = Some(self.input.cursor_pt());
                }
                None if self.box_under_cursor() => {
                    // 压在选中盒上：盒子算「碰得到」的目标，但不抓、不转视角——
                    // 免得想点中盒子却把镜头甩走。反馈由上色给（`hot_box`）。
                    self.grab = None;
                    self.drag_from = None;
                }
                None => {
                    self.grab = None;
                    self.drag_from = None;
                    self.scene.rig_mut().begin(Drag::Rotate, self.input.cursor_pt());
                }
            }
        }
        if self.input.just_pressed(MouseButton::Right) && !over_card {
            // 右键只做平移：把手上不放右键，避免「抓轴」与「平移」抢同一个键。
            self.scene.rig_mut().begin(Drag::Pan, self.input.cursor_pt());
        }
        // 点击判据的**结论**来自输入层；这里只消费它，并按「先把手」的顺序决定要不要改选中。
        if let Some(px) = self.input.clicked_px() {
            // 抓把手的那次点击不换选中（`grab` 要到下面 `rig.end` 之后才清，先取一份）。
            let grabbing = self.grab.is_some();
            // 点在盒子棱上也算「碰到已经选中的东西」：不换选中，免得点框反而清空。
            if !grabbing && !over_card && !self.box_under_cursor() {
                // 点选规则只有一处（`Selection::apply`）：点空白清空、点中单选、Shift 切换。
                let additive = self.input.modifiers().intersects(Modifiers::SHIFT);
                // 拾取吃**物理像素**（`clicked_px`）：pt 只用于排版与命中 UI 矩形。
                let hit = self.object_at(px);
                self.selection.apply(hit, additive);
                // 换了选中就清了热轴：旧的轴号在新把手上没有意义。
                self.hot = None;
            }
        }
        if self.input.just_released(MouseButton::Left) || self.input.just_released(MouseButton::Right)
        {
            self.scene.rig_mut().end();
            self.grab = None;
            self.drag_from = None;
        }

        if let Some(pos) = self.input.moved_pt() {
            if let Some(axis) = self.grab {
                // 拖着把手：写场景（挪位置 / 转朝向），视角一律不动。
                if let Some(from) = self.drag_from {
                    self.drag_selected(axis, from, pos);
                }
                self.drag_from = Some(pos);
            } else if !over_card {
                self.scene.rig_mut().drag_to(pos, h_pt);
            }
            // 悬停也要高亮：指针一压上去就知道会抓到哪根轴，而不是盲抓。
            if !self.input.any_button_held() && !over_card {
                self.hot = self.axis_under_cursor();
                // 轴优先：轴没压上才轮到盒子，两者不会同时亮。
                self.hot_box = self.hot.is_none() && self.box_under_cursor();
            }
        }

        let lines = self.input.wheel_lines();
        if lines != 0.0 && !over_card {
            self.scene.rig_mut().wheel(lines);
        }
        // 指针部分到此为止。按键改的是「壳自己的配置」（方向偏好 / 执行链档位），
        // 与这一帧的画面无关，放在 `keys.rs` 里单独一张表——加键只动那个文件。
        keys::apply(
            &self.input,
            &mut self.scene,
            &mut self.switch,
            &mut self.render_div,
        );


    }
    /// 画一帧：取场景 → 摊 `pass::Input` → 光追 V2 → 把手层叠上 → 上屏。
    fn draw(&mut self, frame: &mut Frame<'_>) -> bool {
        let (vw, vh) = self.viewport;
        let cam = self.scene.camera(vw as f32 / vh.max(1) as f32);

        // 把手层：只跟主选走（没选中就是空层）。拼装归 `07_handle`，几何归 `handler`，壳不碰。
        // ⚠⚠ 接入点⑧·把手层：`07_handle::build` 是「选中集 + 锚点表 → 一帧把手」的唯一拼装点。
        // ⚠⚠ 只准这样接：递「选中集 + 场景 + 相机 + 视口高 + 热轴 + 当前工具」，
        // ⚠⚠ 拿回线段与热轴高亮。相机与视口高是**尺寸的输入**（把手屏幕恒定），不是可选项。
        // ⚠⚠ 不许：壳里生成一根线段、自己算手柄长度或选中色，也不许按对象种类挑画哪一把。
        // ⚠⚠ 后果：把手几何长在壳里，灯 / 相机接进来时每个壳都要重画一遍。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §五 + `00_scene/07_handle`。
        let mut handles =
            crate::handle::build(&self.selection, &self.scene, &cam, vh as f32, self.hot, self.tool, self.hot_box);
        // 选中描边：只跟主选走，几何由场景真值出（`MiniScene::outline_of`），这里只**塞进把手层**。
        // 它与「选中盒 + 手柄」同一层出门，但画法不同：渲染器拿它做**屏幕空间覆盖掩码**再合成一圈
        // 环（零厚度面片也出得来），对线段 / 三角形则是双面 unlit。宽度不在这里定（`theme::OUTLINE_WIDTH_PX`）。
        if let Some(o) = self.selection.active().and_then(|id| self.scene.outline_of(id)) {
            handles.outline(o);
        }

        // ⚠⚠ 接入点⑩·呈现权：上屏权在 `01_renderer`，壳只「交出去」或「贴软目标像素」。
        // ⚠⚠ 只准这样接：追图那台出完图 → `frame.present_bgra(..)`。
        // ⚠⚠ 不许：自己再 present 一次，也不许在壳里开第二条软光栅。
        // ⚠⚠ 后果：叠两次 = 撕裂 / 双份像素；两条呈现路 = GPU 与 CPU 画的东西不一致。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §七（呈现权）+ `00_必读/10`（参数一律 get / set）。
        // ⚠⚠ 编号按 `00_必读/11` §六 的表，不按本文件行序：⑨ 的拼装在下面 `Choice::Viewport` 一支里。
        let t_draw = Instant::now();
        match self.switch.choice() {
            // D 档：光追 V2 整幅接管。渲染分辨率 = 显示分辨率 ÷ 比例（放大在 overlay 里做）。
            Choice::Raytrace => {
                let div = self.render_div.max(1);
                let render = ((vw / div).max(1), (vh / div).max(1));
                // 光追插件吃引擎那份 `Kind`：换算只走 `Kind::engine()` 这一处（`11` §八-7）。
                let painted = self.rt.shoot(
                    &self.scene,
                    &cam,
                    render,
                    (vw, vh),
                    &handles,
                    self.switch.kind().engine(),
                );
                self.t_raster = t_draw.elapsed().as_secs_f32() * 1000.0;
                if !painted {
                    return false;
                }

                let t_present = Instant::now();
                // 上屏的是**显示分辨率**那张（overlay 已把追图放大到它）。
                frame.present_bgra(self.rt.pixels(), vw, vh);
                self.t_present = t_present.elapsed().as_secs_f32() * 1000.0;
                true
            }
            // 货架光栅化渲染器：`03` §29 冻结的四条路径里没有它，`SUPPORTED` 已把它挡在门外，
            // 这一支到不了；留着只为穷尽枚举，**不许在这里补排帧**（契约 §〇）。
            Choice::Raster => false,
            // ⚠⚠ 接入点⑨·`Plan` 拼装：`Plan` 十几个字段，唯一拼装点是 `MiniScene::plan`。
            // ⚠⚠ 只准这样接：`items` / `folded_lights` / `cam` / `handles` 四次「取」→ `plan(..)` 一次拼。
            // ⚠⚠ 不许：壳里乘系数、筛灯、手搓 `Plan` 字段（壳与测试各拼一遍，加字段必漏一处）。
            // ⚠⚠ 后果：同一个字段两个来源，面板与画面各说各话。
            // ⚠⚠ 依据：`00_必读/11` §四 条 5 与 §六⑨。
            // A / B / C 三档：内置视口渲染器，一条 `Plan` 喂三台（§29.1 唯一数据源）。
            //
            // 这一支是「灯表整表」「剔除与双面」「天空 pass」在本案例上的判据入口：
            // GPU 两档（B/C）的灯表来自 `Plan::env()` → `gpu_light_table`，与 CPU 档同一份。
            Choice::Viewport => {
                let (items, lights) = (self.scene.items(), self.scene.folded_lights());
                // 内置视口按显示分辨率画：软目标就是交换链尺寸，不做「÷比例再放大」。
                let size = (vw, vh);
                let plan = self
                    .scene
                    .plan(&items, &lights, &cam, Some(&handles), size);
                let kind = self.switch.kind();
                let view = self.view.get_or_insert_with(|| {
                    let mut v = BuiltinViewport::new(kind, size);
                    v.resize(size);
                    v
                });
                // 尺寸 / 档位变了要跟上（`GpuViewport` 不自带 resize，换档即重建是渲染器自己的规矩）。
                if (view.target().width(), view.target().height()) != size {
                    view.resize(size);
                    view.invalidate_geometry();
                }
                if view.kind() != kind {
                    view.set_kind(kind);
                    view.invalidate_geometry();
                }
                // 读数卡抬头跟着显示模式走（`内置视口-<模式>`）：模式换了就同步给切换器。
                self.switch.set_mode(view.mode());
                // `true` = GPU 已直接上交换链，壳不许再贴像素（呈现权在渲染器那台）。
                let gpu_direct = view.draw(frame, &plan);
                self.t_raster = t_draw.elapsed().as_secs_f32() * 1000.0;
                if !gpu_direct {
                    let t_present = Instant::now();
                    let (pw, ph) = size;
                    frame.present_bgra(view.target().pixels(), pw, ph);
                    self.t_present = t_present.elapsed().as_secs_f32() * 1000.0;
                } else {
                    self.t_present = 0.0;
                }
                true
            }
        }
    }
}

impl App for MiniCase {
    fn start(&mut self) -> Result<()> {
        println!(
            "最小场景已开窗：一块白色平面 + 一个白色立方体，两者都带材质（平面 全粗糙 / 立方体 光滑金属）。"
        );
        println!(
            "默认环境：一层天空环境 + 一颗太阳（{}° / {}°，由天空曲线写）· 附加灯 {} 盏。",
            super::SUN_ELEVATION_DEG,
            super::SUN_AZIMUTH_DEG,
            self.scene.lights().len().saturating_sub(1),
        );
        println!(
            "本帧出图路径 = {}（§29 四条路径：键 1/2/3 选执行链，键 4/6 选内置视口 / 光线追踪；\
             `GEOM23_MIN_RENDERER=viewport|raytrace` 可开局就定），共 {} 个三角形。",
            self.switch.choice().label(),
            self.scene.total_triangles()
        );
        println!(
            "选中：左键点物体 = 选中（把手出现在它身上，且永远压在最上层）· 点空白 = 取消选中。"
        );
        println!(
            "视窗操作：左键按在把手上 = 抓轴（高亮那根）· 按在空白处 = 旋转 · 右键平移 · 滚轮推拉 · R 复位。"
        );
        println!(
            "方向都可配（各家软件约定不同）：V 翻上下旋转 · H 翻水平旋转 · T 翻平移两轴 · Z 翻缩放 · P 打印全部相机参数。"
        );
        println!("相机参数：\n{}", self.scene.rig().params().summary());
        println!("所有鼠标 / 键盘状态由 `05_input::Input` 一处维护，本壳只问状态、不拆事件。");
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let t0 = Instant::now();
        // **先认尺寸，再读输入**：`pump` 里的拾取（`object_at`）吃的是物理像素视口，
        // 而视口只有 `resize` 之后才是这一帧的。反过来的话，第一帧（或刚改过窗口尺寸的那一帧）
        // `self.viewport` 还是 `(0, 0)` / 上一帧的尺寸，`object_at` 一律给 `None`——
        // 于是那次点击变成「点空白」，选中被清掉且 `clicked_px` 已消费，用户得再点一次。
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        // `GEOM23_MIN_FREEZE=1`：第一帧照常读输入（脚本还能发命令），之后就关掉输入口——
        // 不读指针、不读键，机位与选中集冻在第一帧的样子。抓图验收靠这一条拿「同帧态」。
        if !(self.freeze && self.frozen) {
            self.pump(frame);
        }
        // 键 `4/5/6` 可能刚把渲染器换掉（或内置视口的显示模式变了）：卡抬头写的是渲染器名，
        // 名不对就是读数说谎，先换卡——新卡的名字与提示行都从切换器要（货架给，壳不拼）。
        if self.perf_for != self.switch.profile() {
            self.perf_for = self.switch.profile();
            self.perf = Card::new(self.perf_for.clone()).hint(self.switch.hint());
        }
        let t_pump = Instant::now();
        self.draw(frame);
        let pump_ms = t_pump.elapsed().as_secs_f32() * 1000.0;
        let t_draw = Instant::now();

        // 回落不许静默：选了 GPU 链、这一帧又没出图（直出与离屏读回都没有），把原因报一次。
        // 只报一次：这状态会每帧重复，刷屏反而看不见别的。真出图之后复位，下次回落再报。
        // 「到底为什么起不来」只有渲染器那台知道（GPU 内核画不出网格 / 后端没起来），这里不猜。
        // 这一帧的像素是谁出的：口径只有两处——光追那台的 `gpu_painted` / `fault`，
        // 光栅那台的 `gpu_painted` / `cpu_reason`。壳只挑，不自己推。
        let painted = match self.switch.choice() {
            Choice::Raytrace => {
                if self.rt.gpu_painted() {
                    // 光追是**离屏算完再读回**（不是交换链直出），所以是「GPU 读回」这一档。
                    Painted::GpuReadback
                } else if self.rt.fault().is_some() {
                    Painted::CpuFallback
                } else {
                    Painted::CpuByDesign
                }
            }
            // 光栅化渲染器不在 §29 四条路径里（`SUPPORTED` 挡住），这一支到不了。
            Choice::Raster => Painted::CpuByDesign,
            // 内置视口：B 是交换链直出（`Gpu`）、C 是离屏读回（`GpuReadback`）、其余按设计走 CPU。
            Choice::Viewport => match self.view.as_ref() {
                Some(view) if view.gpu_painted() => {
                    if self.switch.kind() == Kind::Gles {
                        Painted::GpuReadback
                    } else {
                        Painted::Gpu
                    }
                }
                _ => Painted::CpuByDesign,
            },
        };
        // 回落不许静默：**只报真故障**，只报一次。按设计走 CPU 不刷这一句（那是正常路径）。
        if painted == Painted::CpuFallback && !self.fallback_reported {
            self.fallback_reported = true;
            let why = match self.switch.choice() {
                Choice::Raytrace => self.rt.fault().unwrap_or("未知原因"),
                Choice::Raster => "未知原因",
                Choice::Viewport => self
                    .view
                    .as_ref()
                    .and_then(|v| v.cpu_reason())
                    .map_or("未知原因", |r| r.id()),
            };
            eprintln!(
                "[demo_mini] {} 未出图，本帧回落 CPU —— {}",
                self.switch.kind().label(),
                why
            );
        } else if painted.is_painted() {
            self.fallback_reported = false;
        }

        // ⚠⚠ 接入点⑪·性能读数卡：读数只由 `demo_perf::Card` 生成。
        // ⚠⚠ 只准这样接：`Snapshot { … }` → `card.present(frame, &snap)`，且**在 3D 上屏之后**。
        // ⚠⚠ 不许：壳里拼读数文字、自己定卡的位置 / 宽 / 字号 / 底色，或再开第二个 `Overlay`。
        // ⚠⚠ 后果：卡与数据两处走样——面板上的数就和画面不是一个东西。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §4.11 · `03_geom23_demo/demo_perf/README.md`。
        let total = self.scene.total_triangles();
        // 剔除数只有 CPU 软光栅会真报（GPU 链的剔除在管线里，不回头数）；光追 / 光栅化不剔除。
        let culled = match (&self.switch.choice(), self.view.as_ref()) {
            (Choice::Viewport, Some(view)) => view.stats().culled as u64,
            _ => 0,
        };
        let snap = Snapshot {
            // 模型数量只数**场景物体**（地面是场地，不是模型）：`ObjIds::issued` 就是发出过几号。
            models: self.scene.ids().issued() as usize,
            total_tris: total,
            // 光追是整幅接管：不剔除，每个三角都追一遍，所以「画出的面数」= 场景总面数。
            drawn_tris: total.saturating_sub(culled),
            lights: self.scene.lights().len(),
            culled,
            scene_ms: match self.switch.choice() {
                Choice::Raytrace => self.rt.ms,
                Choice::Raster => 0.0,
                Choice::Viewport => self.t_raster,
            },
            raster_ms: self.t_raster,
            present_ms: self.t_present,
            // 上一帧的回调总耗时：卡的中位 / p99 / 卡顿都从这个窗口算（本帧的还没跑完）。
            frame_ms: self.frame_ms,
            // 当前驱动：光追与内置视口都按选中的执行链报；`Raster` 到不了。
            driver: Some(match self.switch.choice() {
                Choice::Raster => "CPU",
                _ => self.switch.kind().label(),
            }),
            painted,
        };
        let t_perf = Instant::now();
        self.perf.present(frame, &snap);
        let perf_ms = t_perf.elapsed().as_secs_f32() * 1000.0;
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        // 分段计时（诊断用）：帧回调里的时间都去哪了——pump / draw / 读数卡，
        // 再加上渲染器那台自己分的「追图 / 把手合成」。
        self.frames += 1;
        // 冻住输入的开关：从第二帧起不再读指针 / 按键（见 `freeze` 字段）。
        if self.freeze {
            self.frozen = true;
        }
        if self.frames % 60 == 0 {
            println!(
                "[分段] 帧 {:.1} ms = 输入 {:.1} + 绘制 {:.1}（追图 {:.1} / 合成 {:.1}）+ 读数卡 {:.1}",
                self.frame_ms,
                pump_ms,
                t_draw.elapsed().as_secs_f32() * 1000.0 - perf_ms,
                self.rt.t_trace,
                self.rt.t_overlay,
                perf_ms,
            );
        }
        Ok(())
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
        // 默认开窗够放下左上角那块读数卡（23 行 ≈ 392 pt，加 4 pt 内缩）：卡是固定字号，
        // 窗口高度就是它的下限，开小了卡的下半截会被窗口裁掉。
        .unwrap_or((1200, 860));

    let config = EngineConfig::new("geom23 — 最小场景（白平面 + 白立方体）", win_w, win_h)
        .with_view(Path::Viewport3d)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, MiniCase::new()) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本案例仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(err) => {
            eprintln!("最小场景开窗失败：{err}");
        }
    }
}
