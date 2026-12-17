// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**最小场景**——一块白色平面 + 一个白色立方体，两个模型都带材质属性；
//!   照明走灯光段（`01_light` 的 `Lighting`，全仓唯一装配点），本文件不留第二份灯。
//! 默认加载两样环境：**一层天空环境**（天顶/地平梯度 + 大气给的环境光）+ **一颗太阳光**
//!   （45° / 305°，方向·颜色·强度都由天空曲线写，本文件不碰）。
//! 参数和返回：`MiniScene::new() -> (场景, Names)`（名字表跟着发号那一刻一起交出去）；`items()` 交本轮要画的实例（平面在前、立方体在后，各带材质）；
//!   `camera(aspect)` 交机位；`lights()` / `folded_lights()` / `ambient()` / `sky()` /
//!   `sky_on()` / `sun()` 给渲染器装配点取视图；`plan(...)` 是**唯一**一处把场景摊进 `Plan` 的地方；
//!   `anchor(id)` 是「灯 / 相机 / 模型同一套」的把手锚点出口。材质类型住在 `00_model::Material`。
//! 一般用法：`cargo run -p geom23-demo-light --bin geom23-demo-mini`（壳在 `shell.rs`，本文件**不画**）。
//!   两台渲染器（内置视口 / 光线追踪）由货架快捷键 `1/2/3`（执行链）+ `4/6`（渲染器）切
//!   （键位归 `geom23_pipeline::shortcut`）；`GEOM23_MIN_RENDERER=viewport|raytrace` 可开局就定。
//! 用在案例：`00_scene` 自己的最小装配样例。不碰窗口、不碰面板、不碰渲染器实现，
//!   也不写一条光照公式——灯与天光由 `Lighting` 写进 `World`，着色归渲染器。
//!
//! 边界（`00_doc/00_必读/03_geom23 USD 规范.md` §8）：材质真值是 `geom23_usd::Surface`
//!   （`UsdPreviewSurface`，16 个输入齐备）。渲染器只吃从它折出来的 `SurfaceParams`
//!   （`Material::render_surface()`）；本模块不预造字段、不预造类型。
//!
//! # 接入了哪些东西（链路全貌）
//!
//! 本案例自己只决定「选什么」：两个网格、两份材质参数、一台机位参数、一层天空 + 一颗太阳。
//! 其余全是**接进来的**，每样只有一个出处，案例不留第二份：
//!
//! | 来自 | 接了什么 | 在本案例干什么 |
//! |---|---|---|
//! | `00_scene/00_model` | `Material`（`WHITE_ROUGH` / `WHITE_METAL` / `surface()` / `render_surface()`）、`Aim`、`HandleSet` | 两个模型的材质（`surface()` 是 USD `UsdPreviewSurface` 真值，`render_surface()` 是唯一折成 `SurfaceParams` 的地方）；朝向来源（`Free` / `LookAt`）与「能出哪几把」的能力集 |
//! | `00_scene/01_light` | `Lighting::{new, apply, fold, frame}`、`daylight(elev, azim)` | 灯 / 天光 / 环境光的唯一装配点：太阳由它写进 `Scene.lights`，交给渲染器前走 `fold` |
//! | `00_scene/02_camera` | `Rig::{new, camera, shot, begin, drag_to, wheel, reset}` | 机位与视窗操作（左键旋转 / 右键平移 / 滚轮推拉 / `R` 复位） |
//! | `00_scene/05_input` | `Input::{pump, clicked_pt, moved_pt, wheel_lines, …}` | 壳的唯一事件入口；点击 / 拖拽判据在这里，案例不自带容差 |
//! | `00_scene/06_select` | `Selection`、`ObjId`、`ObjIds`、`Anchor` | 选中集（只认号、不认种类）、号牌、锚点四元组 |
//! | `00_scene/07_handle` | `Anchors`、`build`、`gizmo`、`tool_of`、`size_for` | 选中集 + 锚点表 + 当前工具 → 一帧把手层；「工具 ∩ 能力」的取交与手柄长度的手感都在这里 |
//! | `02_geom23_toolkit/handler` | `Handler`、`Mode`、`pick`、`theme`（经 `07_handle` 调用） | 把手几何与拾取数学：盒棱线、锥头、选中色 |
//! | `02_geom23_toolkit/3D` | `plane` / `cube` / `Mesh`、`picking::{pick_scene, Instance}`、`camera::controller::OrbitLimits` | 现成图元、屏幕射线逐实例求交、轨道限位 |
//! | `03_geom23_demo/01_renderer` | `viewport::{BuiltinViewport, Kind, Item, Plan}` | 内置视口渲染器（软目标 + 可选 GPU 链）与 `Plan` 的字段形状 |
//! | `01_geom23_sdk/render` | `Camera`、`Light`、`Scene`、`Sky`、`light::Distant`、`sky::{SkyLight, SkyGradient, FrameLighting}` | 灯 / 天空的**派生视图**（真值在 USD 舞台）与渲染侧数据形状 |
//! | `01_geom23_sdk/core` | `math::{Mat4, Quat, Vec2, Vec3, Viewport}` | 模型阵（含 `decompose()` 反解）、四元数、屏幕点、视口尺寸 |
//!
//! 本模块自己还拆出三个子文件（「一个文件一个职责」）：
//!
//! | 子文件 | 接的东西 | 在本案例干什么 |
//! |---|---|---|
//! | `names.rs` | 上面这些的名字层封装 | `Obj` ↔ 号、按行号取矩阵 / 网格 / 中心、按名字点选 |
//! | `edit.rs` | `Part` + `Aim` + `Mat4::decompose` | 拖平移 / 拖旋转 / 换朝向来源，含数值校验 |
//! | `keys.rs` | `geom23_platform::event::Key` | R / V / H / T / Z / P / 1 / 2 / 3 / 4 / 5 的绑定 |
//!
//! 壳（`shell.rs`）另外接三样：`geom23_engine`（`App` / `Frame` / `runner` / `EngineConfig`，
//! 开窗与帧循环）、`geom23_platform::event`（`Key` / `Modifiers` / `MouseButton`，
//! **只用来问状态**——事件结构本身由 `05_input` 拆，壳里没有 `match Event`），
//! 以及 `demo_perf`（一块性能读数卡 + `demo_ui::perf` 的排版数据）。
//!
//! 按键（R / V / H / T / Z / P / 1 / 2 / 3）不在壳里也不在本文件，在 `keys.rs`：壳改「这一帧的画面」，
//! 按键改「长期配置」（方向偏好 / 执行链档位），两类事分两个文件，加一个键只动 `keys.rs`。
//!
//! # 本模块的三个文件，各管一件事
//!
//! | 文件 | 管什么 | 判据 |
//! |---|---|---|
//! | `mod.rs`（本文件） | **场景真值 + 装配**：对象表、机位、灯、`Plan` | 只有「选什么 / 接进来 / 摊进 `Plan`」，没有一个写入口 |
//! | `edit.rs` | **编辑写入语义**：拖平移 / 拖旋转 / 换朝向来源 | 写矩阵的语义与数值校验都在这儿；场景只留 `Part::set_transform` |
//! | `names.rs` | **名字便利层**：`Obj` ↔ 号、按名字取矩阵 / 网格 / 中心 / 点选 | 场景只认号；名字是使用者起的，删掉它场景照样跑 |
//!
//! 这条分家的理由写在 `edit.rs` / `names.rs` 的文件头：上一版把两者都挂在 `MiniScene` 上，
//! 结果是「场景文件里出现两个公开写入口 + 一张名字表」，与文件头自己声明的边界打架。

//!
//! **刻意没接的**（免得读者以为是漏了）：
//!
//! - `02_post`（后期链）：画到内置视口就上屏，不叠 AA / 曝光 / 色调。
//! - `03_edit`（编辑模式）：对象级选中在 `06_select`；点 / 线 / 面元素级编辑不在最小案例。
//! - `04_io`（模型读写）：网格由 `geom23_3d` 现成图元生成，不读不写文件。
//! - `05_geo`（几何管线）：不做布尔 / 细分 / LOD，只持有别人算完的 `Mesh`。
//! - `03_anim`（帧动画）：`shot()` 是给它留的出口，本案例不驱动帧。
//! - `04_sky`（天空段）：仍是骨架，天空实际由 `01_light::SkyLight` 承担。
//! - `prompt.rs` / `image_import.rs` / `snapshot.rs`：生成式提示词、图片导入、一帧快照，最小案例用不上。

mod edit;
mod keys;
mod names;
mod raytrace;
mod shell;

pub use names::{Names, Obj};
pub use shell::run;

/// ⚠⚠ **接入区**：以下每一行都是**别人的**东西，本文件只有使用权，没有定义权。
/// 要改这些类型 / 行为，去对应的段里改；**在这里**加一个同名的本地版本（`Material`、
/// `handle_size_of`、`opening_sky`、`sky_tint` 之类）就是把「一份」变成两份，
/// 上一轮刚全部收编回去。改之前先读文件头「接入了哪些东西」表。
use geom23_3d::{cube, plane, uv_sphere, Mesh};
use geom23_3d::camera::controller::OrbitLimits;
use geom23_3d::picking::{self, Instance};
use geom23_core::math::{Color, Mat4, Quat, Vec2, Vec3, Viewport};
use geom23_handler::{Handler, Overlay};
use geom23_pipeline::viewport::{Item, Plan};
use geom23_render::light::Distant;
use geom23_render::sky::SkyGradient;
use geom23_render::{Camera, Light, Scene as World};

// ⚠ 段内模块（`00_scene` 自己）：模型 / 材质 / 灯 / 机位 / 选中 / 把手，各一个出处。
use crate::camera::{Rig, Shot};
use crate::handle::Anchors;
use crate::light::{self, Lighting};
use crate::model::{Aim, HandleSet, Material, Preset};
use crate::select::{Anchor, ObjId, ObjIds};

/// 平面边长的一半（米）：2m × 2m 的地台，放得下 1m 的立方体还留一圈边。
pub const PLANE_HALF: f32 = 1.0;
/// 立方体边长的一半（米）：1m × 1m × 1m。
pub const CUBE_HALF: f32 = 0.5;
/// 三个材质球的半径（米）。
pub const BALL_RADIUS: f32 = 0.32;
/// 默认太阳的高度角（度）：45° 是「阴影长度 = 物体高度」那一档，形体最好读。
pub const SUN_ELEVATION_DEG: f32 = 45.0;
/// 默认太阳的方位角（度）：305° 从右后上方照过来，立方体的两个可见面一个亮一个暗。
pub const SUN_AZIMUTH_DEG: f32 = 305.0;

/// 场景里的一件东西：一个号 + 一份网格 + 模型阵 + 材质。
///
/// **对象表只有这一份**：`items()`、拾取、锚点、面数统计全部从它派生。
/// 以前 `items()` 与 `pick_object()` 各列一遍「有哪些对象」，加第三个模型要改两处，
/// 漏一处就成了「画得出、点不中」。
///
/// **为什么这里没有 `Obj`（名字）**：对象表认的是号，不认它叫什么。`Obj` 是本案例给两件
/// 东西起的便利名字（测试里写 `Obj::Cube` 比 `ObjId::from_raw(1)` 好读），属于**案例层**的
/// 说法；把它塞进 `Part`，等于让「一张表」知道自己被谁用、被用来干什么。名字 ↔ 号那张
/// 对照表住在 `names.rs`，那里按行号自己查回来，对象表照旧只认号。
struct Part {
    /// 稳定号（选中集只认它）。
    id: ObjId,
    mesh: Mesh,
    model: Mat4,
    material: Material,
    /// 朝向从哪儿来：`Free`（矩阵里的旋转就是真值）或 `LookAt { target }`（盯着一个点，
    /// 朝向由「位置 → 目标」**派生**）。
    ///
    /// **朝向不是矩阵的附属品，是一件对象自己的属性**：灯要照哪儿、相机要盯哪儿，
    /// 说到底是「有个目标点」这件事，不是「旋转角 37°」这件事。存成旋转角之后，
    /// 拖动发光点就得每帧反推角度，而目标点反而是算出来的——方向反了。
    ///
    /// 怎么落到矩阵上见 [`crate::example::demo_mini::edit`]：两条写入路径都只有一份真值。
    aim: Aim,
    /// 这件东西**能出哪几把**把手（能力声明，不是当前工具）。
    ///
    /// 口径：**声明必须与写入实现一致**。`MOVE` 有 `edit::drag`、`ROTATE` 有 `edit::turn`，
    /// 所以本案例声明这两把；`SCALE` 还没有写入实现，也**不许**声明——
    /// 声明了却没写入，就是把「假旋钮」写进对象表。
    ///
    /// 这一刻**画**哪一把不在这里：那是壳的当前工具（`Mode`），两者取交在
    /// [`crate::handle::tool_of`]。所以灯接进来时只改它自己的 `handles`，装配层零改动。
    handles: HandleSet,
}

impl Part {
    /// 世界包围盒中心：把手原点、选中盒中心都用它。
    fn center(&self) -> Vec3 {
        self.model.transform_point3(self.mesh.bounds().center())
    }

    /// 世界包围盒半边（选中盒 12 条棱按它拉开）。
    fn half(&self) -> Vec3 {
        self.mesh.bounds().size() * 0.5
    }

    /// 三元组一次取齐（位置 / 旋转 / 缩放）：写入口要一口气用到三件，别反复反解。
    fn decompose(&self) -> (Vec3, Quat, Vec3) {
        self.model.decompose()
    }

    /// 世界位置：矩阵的平移列（对象原点，不是包围盒中心）。
    ///
    /// `set_transform` 的读回口，一问一答成对（`00_必读/11`：参数要有 set 和 get）。
    /// 当下的读者是 `edit.rs` 的测试与将来的面板读数，`cargo build` 因此看不见它——
    /// 这个 `allow` 说的是「口子在这里、有人问过」，不是「随便放个没人用的函数」。
    #[allow(dead_code)]
    fn position(&self) -> Vec3 {
        self.decompose().0
    }

    /// 当前旋转：从矩阵取（矩阵是**唯一**真值）。
    #[allow(dead_code)]
    fn rotation(&self) -> Quat {
        self.decompose().1
    }

    /// 重建矩阵：位置 / 旋转 / 缩放三件一起写回 `model`（缩放必须显式给，不许悄悄抹成 1）。
    ///
    /// **矩阵写入的原子口**：所有写入都走这一处 —— 位置与朝向分开写会让「平移后朝向还没跟」
    /// 出现一帧。至于「平移之后朝向该怎么变」「`LookAt` 要不要短路」，那是编辑语义，
    /// 在 `edit.rs` 里，不在场景文件里。
    ///
    /// 为什么缩放要参数而不是自己反解：调用方（`edit`）本来就要 `decompose()` 一次拿三元组，
    /// 再在内部反解一遍等于同一个矩阵算两次。
    ///
    /// 反解（读回位置 / 旋转 / 缩放）归 `core::math::Mat4::decompose`：反解是矩阵自己的事，
    /// 不该每个业务模块各拼一遍 `transform_dir3(X).length()`。
    fn set_transform(&mut self, position: Vec3, rotation: Quat, scale: Vec3) {
        self.model = Mat4::from_trs(position, rotation, scale);
    }
}

/// 最小场景：一块白色平面 + 一个白色立方体 + 一层天光 + 一台固定机位。
pub struct MiniScene {
    /// 对象表（**唯一**一份）：平面在前、立方体在后。
    ///
    /// 表里只有号，没有名字：名字是使用者给的称呼，住在 `names.rs`（`Names::id` / `Names::obj_of`）。
    /// 这条边界让场景可以整份搬到别的案例里，而「谁管它叫 cube」留在那个案例自己手上。
    parts: Vec<Part>,
    /// 号牌：每个对象一个号（模型 / 灯 / 相机共用一个号段）。
    ids: ObjIds,
    /// 机位：由相机段（`02_camera::Rig`）持有并操作，本文件不自己拼 eye / target。
    ///
    /// 私有：外层只经 [`MiniScene::rig`] / [`MiniScene::rig_mut`] 与 `camera()` / `shot()`
    /// 碰它，参数写回走 `Rig` 的 setter（`00_必读/10` §一 条 2：案例里没有 pub 参数）。
    rig: Rig,
    /// 灯光插件：太阳 / 大气 / 环境光的**唯一**装配点。
    light: Lighting,
    /// 场景（`geom23_render::Scene`）：灯与环境光、天空的**派生视图**，不是真值。
    ///
    /// 真值是 `light` 里那份 USD 舞台（`/World/Lights`）：`Lighting::apply` 先把太阳 / 各盏灯
    /// 写成灯 prim，再经装配层从舞台读回 `lights`；`sky()` / `ambient()` 也由那盏 `DomeLight`
    /// 派生（§13 / §15 / §24.1）。所以本案例 **只读** `world`，写它的唯一入口是 `Lighting::apply`，
    /// 案例永远不往 `lights` / `objects` / `meshes` / `materials` 里塞东西（那会立刻多出第二份真值）。
    ///
    /// 本案例也不另存「本帧光照快照」（`FrameLighting`）：快照是 `Lighting::frame()` 的纯函数
    /// 结果，要读就现算，存下来只会多出一份会和舞台走岔的状态。
    world: World,
}

impl MiniScene {
    /// 场景的唯一起点：两个模型、两份材质、一层天光、一台机位。
    ///
    /// 返回 `(场景, 名字表)`：名字表里存的是**号**，而号只有装配这一处知道，
    /// 所以它跟场景一起交出去；场景自己不持有名字（见 `names.rs` 的一节说明）。
    pub fn new() -> (Self, Names) {
        // ⚠⚠ 接入点①·灯与天光：全仓唯一的装配点是 `01_light::Lighting`，案例只有使用权。
        // ⚠⚠ 只准这样接：`Lighting::new()` → `clear_lamps()`（清示例灯）→ `set_sky_light(daylight(仰角, 方位))`
        // ⚠⚠   → `set_sky_on(true)` → `apply(&mut scene)`（即 `refresh()`）。五步就是全部。
        // ⚠⚠ 不许：自己 `SkyLight::from_sun_angles(..)` 再补 `drive_sun`，或往 `scene.lights` 里 push。
        // ⚠⚠ 后果：每多一个案例就多一份「开场天空」，默认白天散成 N 处，改角度要改 N 个文件。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §七（太阳只由曲线写）+ `00_必读/11`（一个数字一个 setter）。
        let mut light = Lighting::new();
        // 默认只留两样环境：一层天空 + 一颗太阳。
        // `Lighting::new()` 自带的三盏示例灯（点 / 聚 / 面）清掉——最小场景要的是「一个太阳说了算」，
        // 多一盏补光就看不出明暗是太阳给的还是补光给的。
        // 注意「灯列表空」≠「没有灯」：太阳不是 `Lamp`，它由天空曲线写成舞台里的 `DistantLight`
        // （`/World/Lights/Sun`）再派生进 `scene.lights`，所以这里清空的是**附加灯**，太阳仍在。
        light.clear_lamps();
        light.set_sky_light(light::daylight(SUN_ELEVATION_DEG, SUN_AZIMUTH_DEG));
        // 天空环境开着：太阳与 Dome 进舞台的 `/World/Lights`，梯度两色挂到那盏 `DomeLight` 的
        // `sky` sidecar（`scene.sky()` / `scene.ambient()` 都从它派生，案例不自己算天色）。
        light.set_sky_on(true);

        let mut ids = ObjIds::new();
        // 先发号，再建表：号只在这里发一次；名字表在下面用同一对号建（`Names::of`）。
        let plane_id = ids.issue();
        let cube_id = ids.issue();
        // 三个材质球：透明玻璃 / 红色塑料 / 铜——材质族各来一个，
        // 光追的透射、漫反射、镜面三条路一次看全。
        let glass_id = ids.issue();
        let red_id = ids.issue();
        let copper_id = ids.issue();
        let parts = vec![
            Part {
                id: plane_id,
                mesh: plane(PLANE_HALF, 0.0),
                model: Mat4::IDENTITY,
                material: Material::WHITE_ROUGH,
                // 平面是大地面：不盯不指，旋转就是真值。
                aim: Aim::Free,
                // 两把都通：`edit::drag` 平移、`edit::turn` 绕自身原点转。
                // `SCALE` 不声明 —— 还没有 `drag_scale`，声明了就是写进对象表的假旋钮。
                handles: HandleSet::MOVE.union(HandleSet::ROTATE),
            },
            Part {
                id: cube_id,
                mesh: cube(CUBE_HALF),
                // 立方体底面贴地：抬到 `z = CUBE_HALF`。
                model: Mat4::from_trs(
                    Vec3::new(0.0, 0.0, CUBE_HALF),
                    Quat::IDENTITY,
                    Vec3::new(1.0, 1.0, 1.0),
                ),
                material: Material::WHITE_METAL,
                aim: Aim::Free,
                handles: HandleSet::MOVE.union(HandleSet::ROTATE),
            },
            // ── 三个材质球（半径 `BALL_RADIUS`），沿 x 轴排开，底面贴地 ──
            Part {
                id: glass_id,
                mesh: uv_sphere(BALL_RADIUS),
                model: Mat4::from_trs(
                    Vec3::new(-0.95, 0.0, BALL_RADIUS),
                    Quat::IDENTITY,
                    Vec3::new(1.0, 1.0, 1.0),
                ),
                // 玻璃：透射材质（`Preset::Glass` 带 `refraction`）。
                material: Preset::Glass.material(),
                aim: Aim::Free,
                handles: HandleSet::MOVE.union(HandleSet::ROTATE),
            },
            Part {
                id: red_id,
                mesh: uv_sphere(BALL_RADIUS),
                model: Mat4::from_trs(
                    Vec3::new(0.95, 0.0, BALL_RADIUS),
                    Quat::IDENTITY,
                    Vec3::new(1.0, 1.0, 1.0),
                ),
                // 红色塑料：介电（非金属）+ 粗糙漫反射。
                material: Material::new(Color::from_hex(0xCC2222), 0.0, 0.35),
                aim: Aim::Free,
                handles: HandleSet::MOVE.union(HandleSet::ROTATE),
            },
            Part {
                id: copper_id,
                mesh: uv_sphere(BALL_RADIUS),
                model: Mat4::from_trs(
                    Vec3::new(0.0, 1.15, BALL_RADIUS),
                    Quat::IDENTITY,
                    Vec3::new(1.0, 1.0, 1.0),
                ),
                // 铜：金属（`Preset::Copper`）。
                material: Preset::Copper.material(),
                aim: Aim::Free,
                handles: HandleSet::MOVE.union(HandleSet::ROTATE),
            },
        ];
        // 名字 ↔ 号的对照表在下面**发号那一刻**一起造（`Names::of`），这里先占住两个号。
        // 表里存的是号，不是行号：插一行、换顺序都不会让 `cube` 指向平面。

        let mut scene = Self {
            parts,
            ids,
            // ⚠⚠ 接入点②·机位：`02_camera::Rig` 是唯一一份导航、限位与方向。
            // ⚠⚠ 只准这样接：给 `Rig::new(枢轴, 距离, yaw, pitch, 限位)`，其余全问 `Rig`。
            // ⚠⚠ 不许：本文件自带 `yaw / pitch / distance` 三件套，或在壳里再夹一次限位。
            // ⚠⚠ 后果：两份机位 = 「面板说 ±85°，画面还能翻过去」；方向与手感也各走一套。
            // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §7.11（视窗操作归相机段一份）+ `00_必读/11`。
            rig: Rig::new(
                Vec3::new(0.0, 0.0, CUBE_HALF * 0.6),
                3.5,
                -50.0,
                26.0,
                OrbitLimits::new(85.0_f32.to_radians(), 1.2, 12.0),
            ),
            // 起手先给一份空场景：灯 / 天光 / 环境光下面 `refresh()` 一次写完，这里不预填假值。
            world: World::empty(),
            light,
        };
        // 灯 / 天光 / 环境光一次写完（`Lighting::apply` 是幂等的，改完参数再调一次即可）。
        scene.refresh();
        // 名字表跟着场景一起交出去：只有这里知道「哪个号叫 cube」。
        // 场景**不持有**它——`MiniScene` 的字段里没有一个字是名字（`11` §一 的「场景只认号」）。
        let names = Names::of([
            (Obj::Plane, plane_id),
            (Obj::Cube, cube_id),
            (Obj::GlassBall, glass_id),
            (Obj::RedBall, red_id),
            (Obj::CopperBall, copper_id),
        ]);
        (scene, names)
    }

    /// 本轮要画的实例：从对象表派生（平面在前、立方体在后），每个都带自己的材质。
    pub fn items(&self) -> Vec<Item<'_>> {
        // ⚠⚠ 接入点③·材质：材质真值是 USD `UsdPreviewSurface`（`Material::surface()`）；
        // ⚠⚠ → 渲染器字段只走 `diffuse_color()` 与 `render_surface()` 这一个转换点。
        // ⚠⚠ 不许：这里另写 `SurfaceParams::new(metallic, roughness)`，或在壳里再乘一次系数。
        // ⚠⚠ 后果：同一份材质两条折算路，面板调完画面不跟——那就是第二个假旋钮。
        // ⚠⚠ 依据：`00_scene/00_model`（`render_surface()` 唯一出口）+ `00_必读/11`。
        self.parts
            .iter()
            .map(|p| Item {
                mesh: p.mesh.view(),
                model: p.model,
                base: p.material.diffuse_color(),
                surface: p.material.render_surface(),
                texture: None,
                // 纯数值材质不预乘基色因子（要染色走 USD `Source::Mul`，不在这里乘）。
                tint: [1.0, 1.0, 1.0],
            })
            .collect()
    }

    /// 机位只读：读数、参数表、测试都从这里取；**没有一个 pub 字段**（`00_必读/10` §一 条 2）。
    pub fn rig(&self) -> &Rig {
        &self.rig
    }

    /// 导航写入口：**只给拖拽 / 滚轮 / 按键**用，参数仍旧走 `Rig::set_params` 与逐项 setter。
    ///
    /// 为什么留一个 `&mut Rig` 而不是逐个转发：`begin` / `drag_to` / `wheel` 是「这一帧的手指」，
    /// 不是参数；逐个转发会把 `05_input` 的坐标直接拉进场景真值。
    pub fn rig_mut(&mut self) -> &mut Rig {
        &mut self.rig
    }

    /// 机位：交相机段持有并操作（世界 `+Z` 恒为 up，`11` §一）。
    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect)
    }

    /// 静态机位快照：导出 / 帧动画要的是「这一刻的机位」，不带导航状态。
    pub fn shot(&self) -> Shot {
        self.rig.shot()
    }

    /// 按号取一件：灯 / 相机将来接进来，这张表会一起变长。
    fn part_by_id(&self, id: ObjId) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    /// 对象表有几行（对齐检查 / 面板读数用）。
    ///
    /// 名字叫 `parts_len` 而不是 `part_count`：它就是「这张表多长」，
    /// 不是「场景有多少零件」这种业务说法——免得读者以为它该长在别处。
    pub fn parts_len(&self) -> usize {
        self.parts.len()
    }

    /// **号 → 模型阵**（摆在哪 / 怎么转）。
    ///
    /// 只认号，不认名字：名字层（`names.rs`）要用矩阵时，先把自己的名字翻成号再问这里。
    /// 这条口不是为名字层专设的——导出、帧动画、面板读数都走它。
    pub fn model_of(&self, id: ObjId) -> Option<Mat4> {
        self.part_by_id(id).map(|p| p.model)
    }

    /// **号 → 网格**（拾取 / 统计要它）。
    pub fn mesh_of(&self, id: ObjId) -> Option<&Mesh> {
        self.part_by_id(id).map(|p| &p.mesh)
    }

    /// **号 → 世界包围盒中心**（把手原点摆这儿）。
    pub fn center_of(&self, id: ObjId) -> Option<Vec3> {
        self.part_by_id(id).map(|p| p.center())
    }

    /// 这一件被选中时的**轮廓源**：网格与模型矩阵是场景真值，描边画法只有一个
    /// （`01_renderer/viewport` 的屏幕空间环，宽度 `theme::OUTLINE_WIDTH_PX`）。
    ///
    /// 为什么由本文件出：`07_handle` 只有 `Anchors`（锚点），摸不到网格；轮廓源必须吃真实网格 +
    /// 模型矩阵。这两样都在这儿，所以「按号取真值 → 交给 toolkit」归本文件的装配职责，
    /// 壳（`shell.rs`）只把返回的这一份塞进把手层，不碰网格、不算宽度。
    pub fn outline_of(&self, id: ObjId) -> Option<Overlay> {
        let part = self.part_by_id(id)?;
        geom23_handler::outline(&part.mesh, &part.model, true)
    }

    /// 号牌（只读）：案例面板 / 测试要看「发过几个号」时用。
    pub fn ids(&self) -> &ObjIds {
        &self.ids
    }

    /// **号 → 把手锚点**：这就是「灯 / 相机 / 模型同一套逻辑」的那个接口。
    ///
    /// 选中集只给号；`07_handle::build` 问这一句，拿到原点 / 半边 / 能力就把几何生出来。
    /// 手柄长度不在这里定，也**报不出来**：那是屏幕口径，要相机和视口高，
    /// 只有装配段（`07_handle::size_for`）有。这里只报「物体多大」。
    /// 以后灯和相机接进来，只是在对象表里多一行，选中集、把手装配、壳一行都不用改。
    pub fn anchor(&self, id: ObjId) -> Option<Anchor> {
        // ⚠⚠ 接入点④·锚点：灯 / 相机 / 模型**共用**这一个接口（`anchor(id) -> Anchor`）。
        // ⚠⚠ 只准这样接：只回答「摆在哪、多大、能出哪几把」——原点 / 半边 / 能力集。
        // ⚠⚠ 不许：在这里定手柄长度或尺寸（那是屏幕口径，归 `07_handle::size_for`），
        // ⚠⚠       也不许按 `Obj` 种类分支。
        // ⚠⚠ 后果：把手尺寸与能力散到每个对象上，灯和相机接进来时要改三处，而不是「对象表多一行」。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §一 条 16 + `00_scene/07_handle` 的 `size_for`。
        let part = self.part_by_id(id)?;
        Some(Anchor::new(
            part.center(),
            part.half(),
            // 能力从对象表里读，不在这里选：模型两把、灯是「拖发光点 + 调方向」、相机是「拖机位」，
            // 各写在自己那一行上。函数里写死一个集合就等于「所有对象都一个样」，
            // 将来接灯时要么回来改这个函数，要么在装配层按种类补判断——两条都违约。
            //
            // 注意分支的是「能力与朝向来源」，不是 `Obj` 枚举：这里仍然不认名字，只把
            // 对象自己声明的东西原样往上传。
            part.handles,
        ))
    }

    /// 屏幕点选（给选中集的那一版）：命中的**号**，空白处 `None`。
    ///
    /// 核心路径走这条：选中集只认号，不必先翻成名字再翻回来。
    /// 想要「命中的叫哪件东西」，用 `Names::pick_object`（它在本函数之上包一层翻译）。
    pub fn pick_id(
        &self,
        cursor_px: (f32, f32),
        viewport_px: (u32, u32),
        aspect: f32,
    ) -> Option<ObjId> {
        self.pick_slot(cursor_px, viewport_px, aspect)
            .map(|i| self.parts[i].id)
    }

    /// 拾取的唯一实现：回来的是**对象表行号**（号与名字都由它派生）。
    ///
    /// 行号是中性说法：`pick_id` 翻成号、`Names::pick_object` 翻成名字，
    /// 求交只写一遍。
    fn pick_slot(&self, cursor_px: (f32, f32), viewport_px: (u32, u32), aspect: f32) -> Option<usize> {
        if viewport_px.0 == 0 || viewport_px.1 == 0 {
            return None;
        }
        let cam = self.camera(aspect);
        let viewport = Viewport::new(viewport_px.0, viewport_px.1);
        let instances: Vec<Instance<'_>> = self
            .parts
            .iter()
            .map(|p| Instance::new(&p.mesh, p.model))
            .collect();
        // ⚠⚠ 接入点⑤·拾取：射线与逐实例求交是 SDK 的（`picking::pick_scene`）。
        // ⚠⚠ 只准这样接：交「实例表 + 机位 + 视口 + 点」，回来的是**行号**，号与名字由上层翻译。
        // ⚠⚠ 不许：手写 `ray.intersect_triangle`，或在这里按距离自己再排一遍。
        // ⚠⚠ 后果：第四份求交公式——点选与把手拾取给出不同答案（「点中了但把手不出现」）。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §五 + `02_geom23_toolkit/3D/src/picking.rs`。
        picking::pick_scene(
            &instances,
            &cam,
            &viewport,
            Vec2::new(cursor_px.0, cursor_px.1),
        )
    }

    /// 场景灯表（整表原值）：交给渲染器前走 `Lighting::fold`（折算只有一处）。
    pub fn lights(&self) -> &[Light] {
        &self.world.lights
    }

    /// 折算后的灯表（渲染器直接吃的那一份）。
    pub fn folded_lights(&self) -> Vec<Light> {
        Lighting::fold(self.lights())
    }

    /// 场景级环境光（`0..=1`）：与 [`MiniScene::sky`] 同源——都是 `refresh()` 写进 `world` 的最终值。
    pub fn ambient(&self) -> f32 {
        self.world.ambient()
    }

    /// 天空梯度（背景铺色吃这一份）。**读场景真值**：`refresh()` 写进 `world.sky` 的两色。
    ///
    /// 以前这里读 `lighting.atmosphere`（本帧求值快照），于是「天空到底几号色」有三个来源：
    /// `sky()` 读快照、`ambient()` 读场景、`sky_on()` 读 `Lighting` 的开关——
    /// 名字看起来都像真值，实际三处各读一处。现在快照字段整个删掉，颜色与环境光一律读 `world`：
    /// `apply_scene` 把 `atmosphere.to_scene_sky()` 写进 `world.sky`，渲染器也读这两色（`SkyGradient::from_scene`
    /// 就是为这条路径写的），所以「案例读到的」与「渲染器吃到的」是同一份。
    ///
    /// 唯一不来自 `world` 的是暖调权重：`Scene::sky` 只存两色，`tint` 是渲染侧的量，
    /// 本案例不接暖调滑条，所以给 `01_light::SKY_TINT_NEUTRAL`（不预造旋钮，`00_必读/11` 条 6）。
    /// **中性值不住在案例里**：它随天空光照系统走，写在案例文件里第二个案例就得抄一遍。
    pub fn sky(&self) -> SkyGradient {
        SkyGradient::from_scene(self.world.sky(), light::SKY_TINT_NEUTRAL)
    }

    /// 天空环境开没开（`Plan.skylight` 直接读它：关掉就真的不铺，不是「铺了但调暗」）。
    ///
    /// 这是三个天空 getter 里**唯一不读 `world`** 的一个，因为场景里没有这个位：
    /// `Scene::sky` 只有天顶 / 地平两色，`apply` 表达「关」的方式是「两色归零 + 不写太阳 + `ambient = 0`」。
    /// 开关的真值就在 `Lighting`（`sky_on()` / `set_sky_on()` 一对），所以这里读它，
    /// 而颜色与环境光读 `world`——「开关」与「开关关掉之后的值」本来就是两件事，各读各的所有者。
    pub fn sky_on(&self) -> bool {
        self.light.sky_on()
    }

    /// 场景里那一颗太阳（`Light::Distant`）：读数、测试、以后的阴影都从这里取，不另存一份方向。
    ///
    /// 只返回第一盏：`Lighting::apply` 保证太阳最多一颗（`apply_scene` 只认第一盏 `Light::Distant`）。
    pub fn sun(&self) -> Option<&Distant> {
        self.lights().iter().find_map(|l| match l {
            Light::Distant(sun) => Some(sun),
            _ => None,
        })
    }

    /// 全精度总面数（对象表里所有网格之和）。
    pub fn total_triangles(&self) -> u64 {
        self.parts
            .iter()
            .map(|p| p.mesh.triangle_count() as u64)
            .sum()
    }

    /// 拼一张 `Plan`：**唯一**一处把场景真值摊进渲染器字段的地方。
    ///
    /// 为什么要有它：壳和两条渲染测试原来各拼一遍，`Plan` 十几个字段，加一个字段就要改三处。
    /// 这里只做转手，不乘系数、不筛灯、不改任何值（`21` 条 1 / 条 2）。
    pub fn plan<'a>(
        &'a self,
        items: &'a [Item<'a>],
        lights: &'a [Light],
        cam: &'a Camera,
        handles: Option<&'a Handler>,
        size: (u32, u32),
    ) -> Plan<'a> {
        let sky = self.sky();
        // ⚠⚠ 接入点⑥·Plan：`Plan` 的字段形状归 `01_renderer`（`viewport::Plan`），案例只**填**不**改**。
        // ⚠⚠ 只准这样接：`MiniScene::plan(&items, &lights, &cam, Some(&handles), (vw, vh))` 一个出口。
        // ⚠⚠ 不许：在壳里再手搓一份 `Plan`，也不许改字段含义去凑某台渲染器的口味。
        // ⚠⚠ 后果：拼装点变成两处，换渲染器时一边新一边旧，「改了 A 台、B 台不认」。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §7.3 条 3（装配点唯一）+ `00_必读/11`。
        // 不许乘系数、不许筛灯、不许把 `sky_tint` 包装成第二个形状——原来壳里那份包装已经删了。
        // 天空两色喂**两个**消费者，不是重复传：`sky` 画背景像素，`sky_tint` 是环境光的
        // 方向色（天顶 ↔ 地平，着色用）。形状转换（`SkyGradient` → `SkyTint` 的 `[f32;3]` 对）
        // 归 `SkyGradient::tint()`，案例不自己拆字段。
        Plan {
            cam,
            render: size,
            view: None,
            viewport: size,
            items,
            sky,
            sky_tint: Some(sky.tint()),
            // 天空铺不铺读场景真值：关掉天空还铺一层，就是第二个假旋钮。
            skylight: self.sky_on(),
            lights,
            cull: None,
            handles,
            // 把手永远压在模型上方：视口据此清深度、走 unlit。
            handles_on_top: true,
        }
    }

    /// 按当前 `Lighting` 重算三层并写回场景（改完参数要生效就调这里）。
    ///
    /// `apply` 的返回值是**本帧求值快照**（`FrameLighting`：太阳方向 / 照度、大气辐射、环境辐照）。
    /// 案例**不存**它：要读数就 `light.frame()` 现算（同一份纯函数求值），
    /// 存成字段只会多一份可能和 `world` 走岔的状态——上一版 `MiniScene` 就同时持有 `world` 与 `lighting`，
    /// 三个天空 getter 因此各读一处（已删，见 `sky()` 的注释）。
    pub fn refresh(&mut self) {
        let _ = self.light.apply(&mut self.world);
    }
}

impl Default for MiniScene {
    /// 只要场景，不要名字表（`new()` 一并交出名字表，是给案例层用的）。
    fn default() -> Self {
        Self::new().0
    }
}

/// 把手锚点表：本场景里只有两个模型，将来一盏灯、一台相机接进来也只是多两行。
///
/// 注意这里**没有**「选中了谁」——那是 `Selection` 的事；本实现只回答「这个号摆在哪」。
impl Anchors for MiniScene {
    fn anchor(&self, id: ObjId) -> Option<Anchor> {
        // 有固有名的方法，避免和 trait 同名造成无限递归的错觉（其实是两条路：一条走号、一条走物体）。
        MiniScene::anchor(self, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle;
    use crate::select::Selection;
    use geom23_handler::Mode;

    #[test]
    fn two_models_are_both_white_with_material_attributes() {
        let (scene, _names) = MiniScene::new();
        let items = scene.items();

        // 五个物件：平面 + 立方体 + 玻璃球 + 红塑料球 + 铜球。
        assert_eq!(items.len(), 5, "最小场景是五个物件");
        // 前两个（平面 / 立方体）仍是白色基色。
        for item in &items[..2] {
            assert_eq!(item.base, Material::WHITE_ROUGH.diffuse_color(), "平面与立方体的基色都是白");
            assert_eq!(item.tint, [1.0, 1.0, 1.0], "纯数值材质不预乘基色因子");
        }
        // 红塑料球：基色是红的（不是白），且**不预乘**基色因子。
        assert_ne!(items[3].base, Material::WHITE_ROUGH.diffuse_color(), "红塑料球的基色不是白");
        assert_eq!(items[3].tint, [1.0, 1.0, 1.0], "纯数值材质不预乘基色因子");
    }

    #[test]
    fn the_two_materials_differ_only_in_reflection() {
        let (scene, _names) = MiniScene::new();
        let items = scene.items();

        let plane = items[0].surface;
        let cube = items[1].surface;

        assert_eq!(plane.metallic, 0.0, "平面是电介质");
        assert_eq!(plane.roughness, 0.9, "平面全粗糙");
        assert_eq!(cube.metallic, 1.0, "立方体是金属");
        assert_eq!(cube.roughness, 0.35, "立方体偏光滑");
        // 三个材质球各归一族：玻璃（透射）/ 红塑料（电介质）/ 铜（金属）。
        assert_eq!(items[2].surface.metallic, 0.0, "玻璃球是电介质");
        assert_eq!(items[3].surface.metallic, 0.0, "红塑料球是电介质");
        assert_eq!(items[4].surface.metallic, 1.0, "铜球是金属");
    }

    #[test]
    fn both_models_carry_geometry() {
        let (scene, names) = MiniScene::new();

        assert!(
            names.mesh_of(&scene, Obj::Plane).expect("有平面").triangle_count() > 0,
            "平面要有三角形"
        );
        assert!(
            names.mesh_of(&scene, Obj::Cube).expect("有立方体").triangle_count() > 0,
            "立方体要有三角形"
        );
        // 三个材质球也要有几何（玻璃 / 红塑料 / 铜）。
        for obj in [Obj::GlassBall, Obj::RedBall, Obj::CopperBall] {
            assert!(
                names.mesh_of(&scene, obj).expect("有球").triangle_count() > 0,
                "球要有三角形"
            );
        }
        // 总面数 = 各物件面数之和（不是写死的常数）。
        let sum: u64 = [
            Obj::Plane,
            Obj::Cube,
            Obj::GlassBall,
            Obj::RedBall,
            Obj::CopperBall,
        ]
        .iter()
        .map(|o| names.mesh_of(&scene, *o).expect("有物件").triangle_count() as u64)
        .sum();
        assert_eq!(scene.total_triangles(), sum, "总面数不能是写死的常数");
    }

    #[test]
    fn the_cube_sits_on_the_plane() {
        let (scene, _names) = MiniScene::new();
        let items = scene.items();
        // 立方体中心抬到半边长，底面正好落在 z = 0 的平面上。
        let center = items[1].model.transform_point3(Vec3::ZERO);

        assert!((center.z - CUBE_HALF).abs() < 1e-6, "立方体底面贴地");
    }

    #[test]
    fn the_sky_light_puts_a_sun_into_the_scene() {
        let (scene, _names) = MiniScene::new();

        assert!(
            scene.lights().iter().any(|l| matches!(l, Light::Distant(_))),
            "天光开着就必须真的有一盏太阳灯"
        );
        assert!(scene.ambient() > 0.0, "大气给的环境光必须进场景");
    }

    /// 默认装的就两样：一层天空环境 + 一颗太阳，没有别的灯。
    #[test]
    fn default_is_one_sky_environment_and_exactly_one_sun() {
        let (scene, _names) = MiniScene::new();

        assert!(scene.sky_on(), "天空环境默认开着");
        let suns: Vec<&Distant> = scene
            .lights()
            .iter()
            .filter_map(|l| match l {
                Light::Distant(s) => Some(s),
                _ => None,
            })
            .collect();
        assert_eq!(suns.len(), 1, "太阳只能有一颗：实得 {}", suns.len());

        let sun = scene.sun().expect("默认就该有一颗太阳");
        assert!(sun.intensity > 0.0, "太阳要有强度，实得 {}", sun.intensity);
        assert!(sun.dir.z > 0.0, "太阳在头顶侧：dir.z 应为正，实得 {:?}", sun.dir);
        // 305° 在第四象限（-X/-Y 那一侧）：方向指向光源，所以 y 为负、x 为正。
        assert!(sun.dir.y < 0.0, "方位角 305° 该从 -Y 侧照过来，实得 {:?}", sun.dir);
        assert!(sun.dir.x > 0.0, "方位角 305° 该从 +X 侧照过来，实得 {:?}", sun.dir);

        assert_eq!(
            scene.lights().len(),
            2,
            "默认只有一颗太阳 + 一盏 DomeLight（环境照明，§10.4）"
        );
        let g = scene.sky();
        assert!(
            g.zenith.iter().any(|c| *c > 0.0) && g.horizon.iter().any(|c| *c > 0.0),
            "天空梯度要真的有颜色：{g:?}"
        );
        assert!(scene.ambient() > 0.0, "天空环境要给出环境光");
    }

    /// 天空 / 环境光 / 开关 / 灯表四个 getter 各读**自己的所有者**，不读快照。
    #[test]
    fn sky_getters_and_ambient_read_their_owners_not_a_snapshot() {
        // 三个天空 getter 各有所有者：颜色 / 环境光读 `world`（`refresh` 写进去的最终值），
        // 开关读 `Lighting`（场景没有这个位）。这条钉住「读真值、不读快照」：
        // 只改 `Lighting` 而不 `refresh`，getter 必须还是旧值——否则就是「命名像真值、实现是快照」。
        let (mut scene, _names) = MiniScene::new();
        let before = scene.sky();
        assert!(scene.ambient() > 0.0);

        // 换一份明显不同的天光（8° 低角度 vs 默认 45°），但**不** refresh。
        scene.light.set_sky_light(light::daylight(8.0, 90.0));
        assert_eq!(
            scene.sky().zenith,
            before.zenith,
            "没 refresh 场景真值没动，`sky()` 不该读到新值"
        );

        // refresh 之后真值搬进场景，getter 才变。
        scene.refresh();
        assert_ne!(scene.sky().zenith, before.zenith, "refresh 之后必须读到新天光");

        // 关掉天空：两色写零、环境光写零（`apply` 的口径），开关读 `Lighting`。
        scene.light.set_sky_on(false);
        scene.refresh();
        assert!(!scene.sky_on(), "开关真值在 `Lighting`");
        assert_eq!(scene.sky().zenith, [0.0; 3], "关天空时场景里的天顶色写零");
        assert_eq!(scene.sky().horizon, [0.0; 3], "地平色同样写零");
        assert_eq!(scene.ambient(), 0.0, "关天空时环境光归零");
        assert!(
            !scene.lights().iter().any(|l| matches!(l, Light::Distant(_))),
            "关天空时太阳不进灯表（不存在，而不是强度 0）"
        );
    }

    /// `refresh()` 幂等：再算一遍不会多长出一颗太阳。
    #[test]
    fn refresh_does_not_grow_a_second_sun() {
        let (mut scene, _names) = MiniScene::new();
        scene.refresh();
        scene.refresh();

        assert_eq!(scene.lights().len(), 2, "重复 apply 也还是那两样环境（太阳 + DomeLight）");
        assert!(scene.sun().is_some());
    }

    /// 真画一帧：太阳要照出明暗，天空要铺出底色——两样环境缺一样这帧就不成立。
    ///
    /// 走 `draw_cpu_only`：测试里没有 `Frame`，也不该碰 GPU 链。
    #[test]
    fn the_default_environment_renders_sky_and_sunlit_shading() {
        use geom23_pipeline::viewport::{BuiltinViewport, Kind};

        let (scene, _names) = MiniScene::new();
        let (w, h) = (96u32, 72u32);
        let mut view = BuiltinViewport::new(Kind::Cpu, (1, 1));
        view.resize((w, h));

        let items = scene.items();
        let lights = scene.folded_lights();
        let cam = scene.camera(w as f32 / h as f32);
        // 不叠把手：这帧要看的是物体本身的明暗，不是标注线。
        let plan = scene.plan(&items, &lights, &cam, None, (w, h));
        view.draw_cpu_only(&plan);

        let px = view.target().pixels();
        // 逐通道取亮度（`0xAARRGGBB` 的缓冲，与 `SoftTarget::pixels` 同一份）。
        let lum = |i: usize| {
            let v = px[i];
            (((v >> 16) & 0xFF) as i32 + ((v >> 8) & 0xFF) as i32 + (v & 0xFF) as i32) / 3
        };
        let (mut lo, mut hi) = (255, 0);
        for i in 0..(w * h) as usize {
            let l = lum(i);
            lo = lo.min(l);
            hi = hi.max(l);
        }
        assert!(
            hi - lo > 30,
            "有太阳就该有明暗面，不能是一片平色：亮度 {lo}..{hi}"
        );

        // 画面正中是立方体、左上角是天空：两处同色说明天空没铺或物体没画。
        let center = lum(((h / 2) * w + w / 2) as usize);
        let corner = lum((2 * w + 2) as usize);
        assert_ne!(center, corner, "天空与物体要分得开：中心 {center} / 角落 {corner}");
    }

    /// 「把手永远压在模型上方」：同一机位画两帧（空选中 / 选中立方体），差分必须落在**立方体轮廓内部**。
    ///
    /// 这是那条观感的可测版本：把手若被立方体的深度挡住（GPU 档把把手当普通受光实例时的错法），
    /// 三根手柄的杆从立方体中心往外长，中间那一段必然被吃掉——画面正中就一点变化都不会有。
    /// 所以判据是「画面正中一小块里也必须变」，而不是「整幅图变了」。
    #[test]
    fn handles_are_painted_over_the_model_not_behind_it() {
        use geom23_pipeline::viewport::{BuiltinViewport, Kind};

        let (scene, names) = MiniScene::new();
        let (w, h) = (160u32, 120u32);
        let aspect = w as f32 / h as f32;

        let paint = |sel: Option<&Selection>, on_top: Option<bool>| {
            let mut view = BuiltinViewport::new(Kind::Cpu, (1, 1));
            view.resize((w, h));
            let items = scene.items();
            let lights = scene.folded_lights();
            let cam = scene.camera(aspect);
            let handles = sel.map(|s| handle::build(s, &scene, &cam, h as f32, None, Mode::Move, false));
            let mut plan = scene.plan(&items, &lights, &cam, handles.as_ref(), (w, h));
            // `plan()` 钉死「把手永远在上」；这里只给这条测试留一个**反证**用的开关，
            // 好证明它测得出「被立方体挡住」那种错法。生产路径没有第二个值。
            if let Some(v) = on_top {
                plan.handles_on_top = v;
            }
            view.draw_cpu_only(&plan);
            view.target().pixels().to_vec()
        };

        let plain = paint(None, None);
        let mut sel = Selection::new();
        sel.apply(Some(names.id(Obj::Cube)), false);
        let on_top = paint(Some(&sel), None);
        let depth_tested = paint(Some(&sel), Some(false));

        // 画面正中一小块（立方体身上，离棱线有一段距离）：把手杆从这里穿过。
        let (x0, x1) = (w * 45 / 100, w * 55 / 100);
        let (y0, y1) = (h * 42 / 100, h * 58 / 100);
        let changed_in_center = |img: &[u32]| {
            let mut n = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    if img[(y * w + x) as usize] != plain[(y * w + x) as usize] {
                        n += 1;
                    }
                }
            }
            n
        };

        let over = changed_in_center(&on_top);
        let under = changed_in_center(&depth_tested);
        assert!(
            over > 0,
            "把手压在模型上方：正中那一块必须有像素变化（实得 {over}）"
        );
        assert!(
            under < over,
            "不压顶层时同一块应被立方体挡住：over={over} / under={under}"
        );
    }

    #[test]
    fn nothing_selected_means_no_handles_at_all() {        // 「点击物体才出现」的第一层：空选中集 ⇒ 把手层是空的（不是「画了但很淡」）。
        let (scene, _names) = MiniScene::new();
        let cam = scene.camera(2400.0 / 1720.0);
        let vh = 1720.0;
        let handles = handle::build(&Selection::new(), &scene, &cam, vh, None, Mode::Move, false);
        assert!(handles.is_empty(), "没选中任何东西时不该有把手");
        // 判据这一层也要跟着空：没有把手就没有可抓的轴。
        assert!(handle::gizmo(&Selection::new(), &scene, &cam, vh, None, Mode::Move).is_none());
    }

    #[test]
    fn selecting_the_cube_brings_out_a_box_and_a_gizmo() {
        let (scene, names) = MiniScene::new();
        let cam = scene.camera(2400.0 / 1720.0);
        let vh = 1720.0;
        let mut sel = Selection::new();
        sel.apply(Some(names.id(Obj::Cube)), false);

        let handles = handle::build(&sel, &scene, &cam, vh, None, Mode::Move, false);
        assert!(!handles.is_empty(), "选中之后不能还是空层");
        // 包围盒 12 条棱（线段）+ 移动把手三根杆（体积件，出在三角形那一份）。
        assert!(
            handles.triangle_count() > 0,
            "包围盒之外还得有把手本体（实得 {} 段 / {} 面）",
            handles.segment_count(),
            handles.triangle_count()
        );

        // 把手原点就在立方体中心；尺寸是屏幕口径（相机 + 视口高算出来的），不是锚点给的。
        let gizmo = handle::gizmo(&sel, &scene, &cam, vh, None, Mode::Move).expect("选中了就该有把手");
        let anchor = scene.anchor(names.id(Obj::Cube)).expect("立方体必有锚点");
        assert_eq!(gizmo.origin, anchor.origin);
        assert!((gizmo.size - handle::size_for(anchor.origin, &cam, vh)).abs() < 1e-6);
        assert!((anchor.origin - names.center_of(&scene, Obj::Cube).expect("有立方体")).length() < 1e-6);
    }

    #[test]
    fn the_active_object_decides_where_the_handles_are() {
        // 多选时把手只跟主选走：平面被点中之后，把手要挪到平面中心，而不是留在立方体上。
        let (scene, names) = MiniScene::new();
        let cam = scene.camera(2400.0 / 1720.0);
        let vh = 1720.0;
        let mut sel = Selection::new();
        sel.apply(Some(names.id(Obj::Cube)), false);
        let at_cube = handle::gizmo(&sel, &scene, &cam, vh, None, Mode::Move).expect("立方体有把手").origin;

        sel.apply(Some(names.id(Obj::Plane)), false);
        let at_plane = handle::gizmo(&sel, &scene, &cam, vh, None, Mode::Move).expect("平面有把手").origin;
        assert!((at_cube - at_plane).length() > 0.3, "换主选之后把手要跟着走");
        assert!(at_plane.z.abs() < 1e-6, "平面的锚点贴在 z = 0 上");
    }

    #[test]
    fn picking_the_cube_center_returns_the_cube() {
        // 屏幕正中央 = 立方体：拾取走 SDK 的世界射线，返回的是号（不是下标）。
        let (scene, names) = MiniScene::new();
        let (w, h) = (2400u32, 1720u32);
        let hit = scene.pick_id((w as f32 * 0.5, h as f32 * 0.5), (w, h), w as f32 / h as f32);
        assert_eq!(hit, Some(names.id(Obj::Cube)));
        // 画面左上角是天空：点空白 = 什么都没点到。
        assert_eq!(scene.pick_id((2.0, 2.0), (w, h), w as f32 / h as f32), None);
    }

    #[test]
    fn ids_are_unique_across_the_two_objects() {
        let (scene, names) = MiniScene::new();
        assert_ne!(names.id(Obj::Plane), names.id(Obj::Cube));
        // 五个物件各发一号，互不相同（平面 / 立方体 / 玻璃球 / 红球 / 铜球）。
        let mut ids: Vec<_> = [
            Obj::Plane,
            Obj::Cube,
            Obj::GlassBall,
            Obj::RedBall,
            Obj::CopperBall,
        ]
        .iter()
        .map(|o| names.id(*o))
        .collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "号不能重号");
        assert_eq!(scene.ids().issued(), 5);
        // 不认识的号：锚点与物体都查不到（灯 / 相机将来接进来前，这里就该是 None）。
        assert!(scene.anchor(ObjId::from_raw(99)).is_none());
        assert!(names.obj_of(ObjId::from_raw(99)).is_none());
    }

    #[test]
    fn names_and_ids_stay_aligned() {
        // 名字表在 `names.rs`，存的是**号**（不是行号）：插行、换序都不影响它。
        // 加第三件东西时，`new()` 里发号那一处与 `Names::of` 那一处各写一行，漏一处就是「点得中却叫不出名」。
        let (scene, names) = MiniScene::new();
        assert_eq!(names.len(), scene.parts_len(), "名字表与对象表同一次构造，行数必须一致");
        for name in [Obj::Plane, Obj::Cube] {
            let id = names.id(name);
            assert_eq!(names.obj_of(id), Some(name), "名字 → 号 → 名字 要能回来");
            assert!(scene.anchor(id).is_some(), "对象表里必须有这个号");
        }
        // 两个名字不许换到同一个号（串了就是「点平面出来立方体的把手」）。
        assert_ne!(names.id(Obj::Plane), names.id(Obj::Cube));
    }

    #[test]
    fn handle_caps_come_from_the_object_table_not_from_anchor() {
        // 能出哪几把是对象自己的属性：改对象表那一行，`anchor()` 跟着变。
        // 如果 `anchor()` 里写死了某一档，这条会红——那说明「加一行对象」的承诺是假的。
        let (mut scene, names) = MiniScene::new();
        let id = names.id(Obj::Cube);
        let caps = scene.anchor(id).map(|a| a.handles).expect("有锚点");
        assert!(caps.has(HandleSet::MOVE), "默认能拖");
        assert!(!caps.has(HandleSet::SCALE), "还没写 `drag_scale`，不许声明");

        let i = scene.parts.iter().position(|p| p.id == id).expect("对象表里有它");
        scene.parts[i].handles = HandleSet::ROTATE;
        let caps = scene.anchor(id).map(|a| a.handles).expect("有锚点");
        assert!(caps.has(HandleSet::ROTATE) && !caps.has(HandleSet::MOVE), "能力住在对象表里，`anchor` 只转发");
        // 另一件没被改：能力是逐对象的，不是全局开关。
        assert!(scene
            .anchor(names.id(Obj::Plane))
            .map(|a| a.handles.has(HandleSet::MOVE))
            .unwrap_or(false));
    }

    // 写入路径的三条测试**不在这个文件**：`LookAt` 拖平移后重derive朝向、`LookAt` 旋转短路、
    // `Free` 旋转真写——都是编辑语义，归 `edit.rs::tests`（那里还有一条「非有限增量不写」）。
    // 本文件只测场景真值与装配：对象表、锚点、拾取、材质、天空、`plan`。

    #[test]
    fn the_outline_rings_the_object_and_does_not_fill_it() {
        use geom23_pipeline::viewport::{BuiltinViewport, Kind};
        // 描边壳是「法线外扩 + 绕序翻转 + 剔正面」的背面壳：画对了是物体轮廓外的一圈，
        // 画错了（剔反了 / 忘了剔 / 深度写还开着）就是**整块物体被涂成描边色**。
        // 2026-12-16 两种错法都出现过，所以这条测试只认一个判据：物体正中不许变。
        let (scene, names) = MiniScene::new();
        let (w, h) = (2400u32, 1720u32);
        let cam = scene.camera(w as f32 / h as f32);
        let items = scene.items();
        let lights = scene.folded_lights();

        let render = |outline: bool| -> Vec<u32> {
            let mut view = BuiltinViewport::new(Kind::Cpu, (1, 1));
            view.resize((w, h));
            let mut handles = Handler::new();
            if outline {
                handles.outline(
                    scene
                        .outline_of(names.id(Obj::Cube))
                        .expect("选中立方体应有轮廓源"),
                );
            }
            let plan = scene.plan(&items, &lights, &cam, Some(&handles), (w, h));
            view.draw_cpu_only(&plan);
            view.target().pixels().to_vec()
        };

        let plain = render(false);
        let outlined = render(true);

        // ① 描边只许是**一圈**：整幅图变色的像素得是「轮廓」量级，不是「整块物体」量级。
        //    涂满一类错法（不剔 / 剔反 / 深度写还开着）在这里会直接超标。
        let changed = plain
            .iter()
            .zip(outlined.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed > 500,
            "描边没画出来：只有 {changed} 个像素变了（轮廓一圈至少几百像素）"
        );
        assert!(
            changed < (w as usize * h as usize) / 20,
            "描边把物体涂满了：{changed} 个像素变了（超过整屏 5%，说明那一遍没剔正面 / 深度写没关）"
        );

        // ② 正中（立方体身上，离棱线很远）：描边壳不许盖住它。
        let (cx, cy) = (w / 2, h / 2);
        let at = |img: &[u32], x: u32, y: u32| img[(y * w + x) as usize];
        assert_eq!(
            at(&outlined, cx, cy),
            at(&plain, cx, cy),
            "物体正中不许被描边壳涂色——涂了说明那一遍没剔正面（或剔反了）"
        );
    }

    #[test]
    fn the_cube_projects_near_the_viewport_centre() {
        // 默认机位必须把立方体摆在画面中间偏一点——否则「点哪儿都没把手」。
        let (scene, names) = MiniScene::new();
        let cam = scene.camera(1200.0 / 860.0);
        let eye = cam.eye();
        let ndc = cam
            .world_to_ndc(names.center_of(&scene, Obj::Cube).expect("有立方体"))
            .expect("立方体该在视锥内");
        assert!(
            ndc.x.abs() < 0.6 && ndc.y.abs() < 0.6,
            "立方体该在画面中部：ndc={ndc:?}，eye={eye:?}"
        );
    }

    #[test]
    fn clicking_the_middle_of_the_default_viewport_hits_the_cube() {
        // 「点中物体才出把手」的第一环：默认机位下，视口中心必须命中立方体。
        // 这条红了说明相机取景与场景不匹配——用户看到的现象就是「点哪儿都没把手」。
        let (scene, names) = MiniScene::new();
        let (vw, vh) = (1200u32, 860u32);
        let aspect = vw as f32 / vh as f32;
        let hit = scene.pick_id(
            (vw as f32 * 0.5, vh as f32 * 0.5),
            (vw, vh),
            aspect,
        );
        assert_eq!(
            hit,
            Some(names.id(Obj::Cube)),
            "默认机位看向立方体：视口中心该命中它"
        );
    }

    #[test]
    fn export_handles_are_empty() {
        // 导出终图不许带把手：`for_export()` 就是空层那一条。
        assert!(geom23_handler::Handler::for_export().is_empty());
    }
}

