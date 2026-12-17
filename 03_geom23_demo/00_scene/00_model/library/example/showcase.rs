// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**材质库与程序化几何体的展示场景**——一块石膏地台，上面摆两排共 13 颗材质球
//!   （同一颗球，只靠材质区分：金属 7 颗、非金属 5 颗、透射 1 颗），再加一排 4 个生成器形状
//!   （球 / 立方体 / 圆柱 / 圆锥，统一石膏材质）。
//!
//! 场景真值就是**一份 USD 舞台**（[`ModelStage`]）：`/World/Looks` 下 13 份材质、
//! `/World/Assets` 下 18 个 `Mesh` prim（地台 1 + 球 13 + 形状 4）。
//! 本文件只决定「选什么、摆在哪」，**不持有任何第二份模型数据**：摆放是 `xformOp`、
//! 材质是 `UsdPreviewSurface` + `rel material:binding`、几何是 `Mesh`（§5 / §7 / §8 / §9）。
//!
//! 参数和返回：`Showcase::new() -> 场景`；`items()` 交本轮要画的实例（从舞台派生，地台在前）；
//!   `models()` 交全部模型视图；`camera(aspect)` 交机位；`lights()` / `folded_lights()` / `ambient()` /
//!   `sky()` / `sky_on()` / `sun()` 给渲染器装配点取视图；`plan(...)` 是**唯一**一处把场景摊进
//!   `Plan` 的地方；`total_triangles()` 交全精度面数；
//!   `model(path)` / `ground()` / `ball(preset)` / `shape(i)` / `ball_paths()` / `shape_paths()` 是
//!   **按路径取**的入口（USD 的稳定身份，§4.3），`rename(path, name)` 改 `displayName`（用户层面）。
//! 一般用法：壳里 `let mut scene = Showcase::new();` 之后每帧
//!   `let items = scene.items(); let cam = scene.camera(aspect); let plan = scene.plan(&items, &scene.folded_lights(), &cam, (vw, vh));`
//! 用在案例：`00_scene` 的第二个装配样例（第一个是 `example/demo_mini` 的白平面 + 白立方体）。
//! 公式：一行 `n` 个沿 X 居中排开 `x_i = (i − (n−1)/2) · 间距`；
//!   贴地 `z = −包围盒.min.z`（底面正好落到 `z = 0`）。
//! 符号：`i` 行内序号（0 起）；`n` 一行几个；`min.z` 形状包围盒的最低点。
//! 核心思想：**展示场景不创造数值**。13 颗球的材质逐项取自 [`Preset::ALL`]，四个形状由
//!   [`Generator`] 按参数织出，石膏就是 `Preset::Plaster`——本文件只决定「摆在哪、谁跟谁一排」，
//!   不写第二个色号、不写第三条织法。摆位也只从几何自己身上问（包围盒），不另立一张尺寸表。
//!
//! # 摆位（俯视，`+Y` 朝里、`−Y` 朝相机）
//!
//! ```text
//!            y = +2.0   ○ 球      □ 立方体   ▯ 圆柱   △ 圆锥       （生成器形状，石膏）
//!            y = +0.1   ● ● ● ● ● ● ●                               （金属 7：金 银 铜 铁 钢 铝 镜）
//!            y = −1.3   ● ● ● ● ● ●                                 （非金属 5 + 透射 1：PP ABS PC PE 石膏 │ 玻璃）
//!            z = 0      ──────────────────────  石膏地台 8m × 8m ──
//! ```
//!
//! # 接入了哪些东西（链路全貌）
//!
//! | 来自 | 接了什么 | 在本场景干什么 |
//! |---|---|---|
//! | `00_scene/00_model`（本目录的上一层） | `ModelStage::{new, push_mesh, draws, models, model, set_display_name}`、`Preset::{ALL, material, key, family}`、`Family`、`Generator::{plane, sphere, cube, cylinder, cone, at, material, push}`、`Material` | 场景**真值**（一份舞台）、13 颗球的材质、四个形状的几何与摆放 |
//! | `00_scene/01_light` | `Lighting::{new, clear_lamps, set_sky_light, set_sky_on, apply, fold}`、`daylight(仰角, 方位)`、`SKY_TINT_NEUTRAL` | 灯 / 天光 / 环境光的**唯一**装配点 |
//! | `00_scene/02_camera` | `Rig::{new, camera}` | 机位与视窗操作（左键旋转 / 滚轮推拉 / `R` 复位全在 `Rig` 里） |
//! | `00_scene/04_sky` | **没有可接的**：该段是骨架，天空实际由 `01_light::SkyLight` 写进 `world.sky` | 天空两色从 `world.sky` 读（`sky()`），不给第二份 |
//! | `02_geom23_toolkit/3D` | `camera::controller::OrbitLimits` | 俯仰 / 距离限位 |
//! | `01_geom23_sdk/usd` | `ScenePath` / `Stage`（经 `ModelStage` 间接） | 路径身份与舞台读数 |
//! | `01_geom23_sdk/render` | `Camera`、`Light`、`Scene as World`、`Sky`、`light::Distant`、`sky::SkyGradient` | 灯 / 天空的**派生视图**（真值在 USD 舞台）与渲染侧数据形状 |
//! | `03_geom23_demo/01_renderer` | `viewport::{Item, Plan}` | 只填 `Plan` 的字段，不改字段含义（见下节） |
//!
//! # 渲染器这一层：今天接的是内置视口，`render_V2` 接不进来
//!
//! 用户要的默认档是「`render_V2` + GPU（Vulkan）」。查过货架之后的实情（2026-12-16）：
//!
//! 1. `RaytraceV2` **不在** `01_renderer::plugins()` 登记表里（只登记了 `Raster` 与 `Raytrace`），
//!    要单独 `RaytraceV2::new()`；
//! 2. 它吃的是 `engine::renderer::pass::Input`（承接面网格 / 解析球 / 贴图表 / `stamp` / 后期链），
//!    不是本文件填的 `viewport::Plan`；那套装配住在渲染器自己的 `bind.rs` 与案例壳里，
//!    `00_scene` 没有 GPU 设备与交换链那一层；
//! 3. 更要紧的一条：`Input::bodies`（三角网格）**全货架没有一台渲染器消费**（`raster` /
//!    `raytrace_v2` 两处都只读 `ground` + `occluders`）。也就是说 `render_V2` 今天画得出
//!    承接面和解析球，画不出立方体 / 圆柱 / 圆锥——**本场景要看四个形状，只能走内置视口**。
//!
//! 所以本文件只交渲染器无关的那一半：`items()`（网格 + 世界矩阵 + 材质）与 `Plan` 的字段值。
//! 用哪台渲染器是壳的事：`BuiltinViewport::new(Kind::default_kind(), (1, 1))` 那一行就是
//! 「GPU 优先，跑不动才回落 CPU」（`Kind::default_kind()` = Vulkan → GLES → CPU），
//! 与 `example/demo_mini/shell.rs` 同一句，不在这里再包一层假旋钮。
//!
//! # 名字与号（`00_必读/06` 条 19）
//!
//! 场景里的东西只有一个身份：**prim 路径**（`/World/Assets/gold`）。`displayName` 是用户层面的
//! 标签——用户随时能改，允许两个 prim 同名（[`Showcase::rename`] 不校验唯一），
//! 改名不改路径、不改材质、不改画出来的像素。
//!
//! 所以本文件里没有一处 `name == "…"`：「哪颗球是金」查 [`Showcase::ball`]（背后是 `balls`
//! 这张与 [`Preset::ALL`] 同序的路径表），「哪个是地台」查 [`Showcase::ground`]。
//! 判据：把全部对象的 `displayName` 改成同一个串，`cargo test` 照旧全绿
//! （用例 `renaming_changes_nothing_because_nothing_locates_by_name`）。
//!
//! # 刻意没接的
//!
//! - `06_select` / `07_handle`：展示场景没有写入口——不拖不转不缩放，把手画出来就是拖不动的假旋钮。
//!   所以 `Plan.handles = None`、`handles_on_top = false`（没有把手，就没有「压在模型上方」这回事）。
//!   也因此本场景**不发号**：`ObjId` 是选中集的号段，没有选中集就不该有号。
//! - `03_anim`：`camera(aspect)` 是现算的，没有帧动画入口。
//! - `02_post`：画到内置视口就上屏，不叠 AA / 曝光。

use std::path::Path;

use geom23_3d::camera::controller::OrbitLimits;
use geom23_core::math::Vec3;
use geom23_pipeline::viewport::{Item, Plan};
use geom23_render::light::Distant;
use geom23_render::sky::SkyGradient;
use geom23_render::{Camera, Light, Scene as World, Sky};
use geom23_usd::{ScenePath, Stage};

use crate::camera::Rig;
use crate::light::{self, Lighting};
use crate::model::{Family, Generator, Model, ModelStage, Preset};

/// 石膏地台的半边长（米）：8m × 8m，放得下 7 颗球一排（±3m）还留一圈边。
pub const PLANE_HALF: f32 = 4.0;

/// 材质球的半径（米）：13 颗一律这么大——展示的是材质，不是尺寸。
pub const BALL_RADIUS: f32 = 0.35;

/// 材质球的行间距（米）：`0.7` 的球径 + 一道缝，挨着摆才看得出「同一盏太阳下差别在材质」。
pub const BALL_GAP: f32 = 1.0;

/// 生成器形状的行间距（米）：四件大小不一，留得比球宽一点，免得影子糊成一片。
pub const SHAPE_GAP: f32 = 1.6;

/// 生成器形状的基准半径 / 高（米）：球半径、圆柱半径、圆锥半径都从它派生。
pub const SHAPE_RADIUS: f32 = 0.45;

/// 立方体的边长（米）。
pub const SHAPE_EDGE: f32 = 0.8;

/// 圆柱与圆锥的高（米）。
pub const SHAPE_HEIGHT: f32 = 0.9;

/// 金属那排的 `y`（米）。离相机远一点：那一排全是高反光，远了才看得出「它们不是一块白」。
pub const ROW_METAL: f32 = 0.1;

/// 非金属 + 透射那排的 `y`（米）。
pub const ROW_NONMETAL: f32 = -1.3;

/// 生成器形状那排的 `y`（米）。
pub const ROW_SHAPES: f32 = 2.0;

/// 太阳仰角（度）。
///
/// 45° 与 `example/demo_mini` 同值：两个案例各是各的口味，数字写进 `daylight()` 之后就归
/// 天空曲线，案例不再自己算方向。
pub const SUN_ELEVATION_DEG: f32 = 45.0;

/// 太阳方位角（度）。
pub const SUN_AZIMUTH_DEG: f32 = 305.0;

/// 材质 / 形状展示场景。
///
/// 真值是一份舞台（[`ModelStage`]）；本结构只多一张**路径表**（哪个路径是地台、第几项预设是哪颗球），
/// 那是「装配这一处才知道的对应关系」，不是模型数据：路径表里没有摆放、没有材质、没有网格。
pub struct Showcase {
    /// 场景唯一真值：`/World/Looks` 下 13 份材质、`/World/Assets` 下 18 个 `Mesh` prim。
    models: ModelStage,
    /// 地台的 prim 路径。**场景只认路径**：装配这一处知道「哪个路径是地台」，别处一律按路径问
    /// （[`Showcase::ground`]），不按名字找。
    ground: Option<ScenePath>,
    /// 13 颗材质球的路径，与 [`Preset::ALL`] **同序同长**：第 `i` 项就是 `Preset::ALL[i]` 那颗。
    ///
    /// 这张表是「预设 → prim」的唯一对应关系。名字不能担这件事：名字是用户层面的标签，
    /// 用户随时可改、也允许重名（见文件头「名字与号」一节）。
    balls: Vec<ScenePath>,
    /// 四个形状的路径，与 [`shape_row`] 同序（球 / 立方体 / 圆柱 / 圆锥）。
    shapes: Vec<ScenePath>,
    /// 机位：由相机段（`02_camera::Rig`）持有并操作，本文件不自己拼 eye / target。
    pub rig: Rig,
    /// 灯光插件：太阳 / 大气 / 环境光的唯一装配点。
    light: Lighting,
    /// 场景（`geom23_render::Scene`）：灯 / 环境光 / 天空的**派生视图**——真值在 `models` 的 USD
    /// 舞台里（灯与相机经 `write_lights` / `write_camera` 落 `/World/Lights`、`/World/Cameras`），
    /// 本字段只由 `Lighting::apply` 从舞台读回，案例不往 `lights` / `objects` / `meshes` / `materials` 里写。
    world: World,
}

impl Showcase {
    /// 场景的唯一起点：一块地台、13 颗材质球、4 个形状、一层天光、一台机位。
    pub fn new() -> Self {
        // ⚠ 灯与天光只准这样接：`Lighting::new()` → `clear_lamps()` → `set_sky_light(daylight(..))`
        //   → `set_sky_on(true)` → `apply(&mut scene)`（即 `refresh()`）。五步就是全部。
        let mut light = Lighting::new();
        // `Lighting::new()` 自带点 / 聚 / 面三盏示例灯：清掉，只留「一个太阳说了算」。
        light.clear_lamps();
        light.set_sky_light(light::daylight(SUN_ELEVATION_DEG, SUN_AZIMUTH_DEG));
        light.set_sky_on(true);

        // 舞台起手就是 `/World` + 五支分组（§13.1）：模型只往 `Assets` 里写。
        let mut models = ModelStage::new();
        let mut balls = Vec::new();
        let mut shapes = Vec::new();
        // 石膏：地台与四个形状共用同一份，也从材质库里取——「石膏」只有一个出处（`Preset::Plaster`）。
        let plaster = Preset::Plaster.material();

        // ① 地台：生成器的一枚 `plane` 形状。它同时就是「生成器能生成平面」这件事的展示，
        //    所以下面那排不再重复摆一块小平面（一块平放在地上，从哪儿看都是一条线）。
        let ground = Generator::plane(PLANE_HALF)
            .material(plaster.clone())
            .push(&mut models, "ground", Preset::Plaster.key());

        // ② 13 颗材质球：两排，按族分——金属一排、非金属与透射一排。顺序、材质、路径全部来自
        //    `Preset::ALL`，本文件只说「第几颗摆哪一行」。
        let total = Preset::ALL.len();
        let metal = Preset::ALL
            .iter()
            .filter(|p| p.family() == Family::Metal)
            .count();
        let (mut i_metal, mut i_rest) = (0usize, 0usize);
        for preset in Preset::ALL {
            let (row, i, n) = if preset.family() == Family::Metal {
                let slot = (ROW_METAL, i_metal, metal);
                i_metal += 1;
                slot
            } else {
                let slot = (ROW_NONMETAL, i_rest, total - metal);
                i_rest += 1;
                slot
            };
            let x = row_x(i, n, BALL_GAP);
            // prim 名与材质名同取 `preset.key()`（`gold` / `pp` / `glass` …）：13 项各一份，
            // **它只是标签**：用户改它、给它起个和别的球一样的名字，都不影响下面这张路径表。
            let ball = on_ground(
                Generator::sphere(BALL_RADIUS).material(preset.material()),
                x,
                row,
            );
            if let Some(path) = ball.push(&mut models, preset.key(), preset.key()) {
                balls.push(path);
            }
        }

        // ③ 四个形状：统一石膏，大小各不相同——展示的是「生成器能出哪些形状」，不是材质。
        for (i, generator) in shape_row().into_iter().enumerate() {
            let x = row_x(i, 4, SHAPE_GAP);
            let shape = on_ground(generator.material(plaster.clone()), x, ROW_SHAPES);
            if let Some(path) = shape.push(&mut models, shape_name(i), Preset::Plaster.key()) {
                shapes.push(path);
            }
        }

        let mut scene = Self {
            models,
            ground,
            balls,
            shapes,
            // 机位：枢轴落在两排球中间偏上，掠角 20°（球是圆的，太高的俯角看不出球面渐变）。
            rig: Rig::new(
                Vec3::new(0.0, 0.3, 0.45),
                9.5,
                -75.0,
                20.0,
                OrbitLimits::new(85.0_f32.to_radians(), 1.5, 40.0),
            ),
            // 起手先给一份空场景：灯 / 天光 / 环境光下面 `refresh()` 一次写完，不预填假值。
            // 起手空场景：对象表只由装配层写，这里只交灯 / 天光 / 环境光的空壳（
            // refresh() 一次写完）。
            world: World::empty(),

            light,
        };
        scene.refresh();
        scene
    }

    /// 全部模型视图（地台在前、其余按摆放顺序）：测试与面板读数用；画之前先过 [`Showcase::items`]。
    ///
    /// 返回的是**视图**（借自舞台），不是快照：舞台一变，重新问一次就是新值。
    pub fn models(&self) -> Vec<Model<'_>> {
        self.models.models()
    }

    /// 场景真值（只读）：读数、测试核对规范不变量用。
    pub fn stage(&self) -> &Stage {
        self.models.stage()
    }

    /// 按 prim 路径取模型。**场景对外的唯一查法**：名字不参与定位（`00_必读/06` 条 19）。
    pub fn model(&self, path: &ScenePath) -> Option<Model<'_>> {
        self.models.model(path)
    }

    /// 改一个模型的显示名（USD `displayName`）：按路径找，找不到返回 `false`。
    ///
    /// 名字是**用户层面**的事：不校验唯一、不去重、不改任何行为——两个 prim 同名是合法的，
    /// 改完 [`Showcase::ball`] / [`Showcase::items`] / 路径表一律不动（判据见文件头「名字与号」）。
    pub fn rename(&mut self, path: &ScenePath, name: &str) -> bool {
        self.models.set_display_name(path, name)
    }

    /// 显示名（没写过就是 `None`）。
    pub fn name(&self, path: &ScenePath) -> Option<&str> {
        self.models.display_name(path)
    }

    /// 地台。
    pub fn ground(&self) -> Option<Model<'_>> {
        self.ground.as_ref().and_then(|p| self.models.model(p))
    }

    /// 某一项预设在场景里的那颗球：查「预设 → 路径」表，再按路径取。
    pub fn ball(&self, preset: Preset) -> Option<Model<'_>> {
        let i = Preset::ALL.iter().position(|p| *p == preset)?;
        self.balls.get(i).and_then(|p| self.models.model(p))
    }

    /// 第 `i` 个形状（`0` 球 / `1` 立方体 / `2` 圆柱 / `3` 圆锥），与 [`shape_row`] 同序。
    pub fn shape(&self, i: usize) -> Option<Model<'_>> {
        self.shapes.get(i).and_then(|p| self.models.model(p))
    }

    /// 13 颗球的路径，与 [`Preset::ALL`] 同序同长（面板要「点亮金球」就查这张表）。
    pub fn ball_paths(&self) -> &[ScenePath] {
        &self.balls
    }

    /// 四个形状的路径，与 [`shape_row`] 同序。
    pub fn shape_paths(&self) -> &[ScenePath] {
        &self.shapes
    }

    /// 本轮要画的实例：从舞台派生（§16 装配层的第 2–4 步已在 `ModelStage::draws` 里做完）。
    ///
    /// 材质 → 渲染器字段只走 `Material::{diffuse_color, render_surface}` 这一个转换点：
    /// 材质真值是 `geom23_usd::Surface`（`Material::surface()`），`render_surface()` 是唯一
    /// 折成 `SurfaceParams` 的地方；本文件不另写 `SurfaceParams::new`、也不再乘一次系数。
    pub fn items(&self) -> Vec<Item<'_>> {
        self.models
            .draws()
            .into_iter()
            .filter_map(|m| {
                let material = m.material()?;
                Some(Item {
                    mesh: m.mesh().view(),
                    model: m.world(),
                    base: material.diffuse_color(),
                    surface: material.render_surface(),
                    texture: None,
                    // 纯数值材质不预乘基色因子（要染色走 USD `Source::Mul`，不在这里乘）。
                    tint: [1.0, 1.0, 1.0],
                })
            })
            .collect()
    }

    /// 机位：交相机段持有并操作（世界 `+Z` 恒为 up，`11` §一）。
    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect)
    }

    /// 场景灯表（整表原值）：交给渲染器前走 `Lighting::fold`（折算只有一处）。
    pub fn lights(&self) -> &[Light] {
        &self.world.lights
    }

    /// 折算后的灯表（渲染器直接吃的那一份）。
    pub fn folded_lights(&self) -> Vec<Light> {
        Lighting::fold(self.lights())
    }

    /// 场景级环境光（`0..=1`）：与 [`Showcase::sky`] 同源——都是 `refresh()` 写进 `world` 的最终值。
    pub fn ambient(&self) -> f32 {
        self.world.ambient()
    }

    /// 天空梯度（背景铺色吃这一份）。**读场景真值**：`refresh()` 写进 `world.sky` 的两色。
    ///
    /// 暖调权重给 `01_light::SKY_TINT_NEUTRAL`：本场景不接暖调滑条，不预造旋钮
    /// （`00_必读/11` 条 6）；中性值住在天空光照系统里，不写进案例。
    pub fn sky(&self) -> SkyGradient {
        SkyGradient::from_scene(self.world.sky(), light::SKY_TINT_NEUTRAL)
    }

    /// 天空两端色（**线性** RGB）：光追档 `pass::Input.sky` 要的就是这一份。
    ///
    /// 与 [`Showcase::sky`] 同源（都读 `world.sky()`，即 `DomeLight` 的 sidecar 两色）：
    /// `sky()` 是交给内置视口铺底的梯度，这里要的是梯度背后那两个端色——同一个真值，两种形状，不各存一份。
    pub fn sky_linear(&self) -> Sky {
        self.world.sky()
    }

    /// 天空环境开没开（`Plan.skylight` 直接读它：关掉就真的不铺，不是「铺了但调暗」）。
    pub fn sky_on(&self) -> bool {
        self.light.sky_on()
    }

    /// 场景里那一颗太阳（`Light::Distant`）：读数与测试从这里取，不另存一份方向。
    pub fn sun(&self) -> Option<&Distant> {
        self.lights().iter().find_map(|l| match l {
            Light::Distant(sun) => Some(sun),
            _ => None,
        })
    }

    /// 全精度总面数（**按 prim** 数：共用一份网格的每颗各算一次，与 `ModelStage` 同一口径）。
    pub fn total_triangles(&self) -> u64 {
        self.models.total_triangles()
    }

    /// 拼一张 `Plan`：**唯一**一处把场景真值摊进渲染器字段的地方。
    ///
    /// 只做转手，不乘系数、不筛灯、不改任何值（`21` 条 1 / 条 2）。把手层恒为 `None`：
    /// 本场景没有写入口，没有选中就没有把手（见文件头「刻意没接的」）。
    pub fn plan<'a>(
        &'a self,
        items: &'a [Item<'a>],
        lights: &'a [Light],
        cam: &'a Camera,
        size: (u32, u32),
    ) -> Plan<'a> {
        let sky = self.sky();
        Plan {
            cam,
            render: size,
            view: None,
            viewport: size,
            items,
            sky,
            sky_tint: Some(sky.tint()),
            skylight: self.sky_on(),
            lights,
            cull: None,
            handles: None,
            handles_on_top: false,
        }
    }

    /// 按当前 `Lighting` 重算三层并写回场景（改完参数要生效就调这里）。
    pub fn refresh(&mut self) {
        let _ = self.light.apply(&mut self.world);
    }

    /// 导出 `.usda`：先 `refresh()` 让灯舞台跟上当前参数，再把灯与机位并进模型舞台
    /// （`ModelStage::write_lights` / `write_camera`），最后走 `ModelStage::export_usda`。
    ///
    /// 灯与相机只在这一处进导出舞台，案例不直接碰 `stage_mut()`；重复导出幂等。
    pub fn export_usda(&mut self, path: &Path, aspect: f32) -> Result<usize, String> {
        self.refresh();
        self.models.write_lights(&self.light);
        self.models.write_camera(&self.rig, aspect);
        self.models.export_usda(path)
    }
}

impl Default for Showcase {
    /// 只要场景。
    fn default() -> Self {
        Self::new()
    }
}

/// 一行 `n` 个沿 X 居中排开：`x_i = (i − (n−1)/2) · 间距`。
fn row_x(i: usize, n: usize, gap: f32) -> f32 {
    (i as f32 - (n as f32 - 1.0) * 0.5) * gap
}

/// 贴地：把生成器抬到「包围盒底面正好落在 `z = 0`」的高度，再摆到 `(x, y)`。
///
/// 高度从几何自己身上问（`mesh().bounds().min.z`），不另立一张「球抬半径、柱抬半高」的表——
/// 那张表就是第二份尺寸真值，加一种形状就要多改一处。
fn on_ground(generator: Generator, x: f32, y: f32) -> Generator {
    let min_z = generator.mesh().bounds().min.z;
    generator.at(Vec3::new(x, y, -min_z))
}

/// 四个形状（石膏排，从左到右）：球 / 立方体 / 圆柱 / 圆锥。
///
/// 这里**不写尺寸表**：四种形状各自的「多大」就是 [`SHAPE_RADIUS`] / [`SHAPE_EDGE`] /
/// [`SHAPE_HEIGHT`] 三个常数派生的，改一个数四件一起变。
fn shape_row() -> [Generator; 4] {
    [
        Generator::sphere(SHAPE_RADIUS),
        Generator::cube(SHAPE_EDGE),
        // 0.78 / 0.9 两个系数只为「四种轮廓一眼分得开」：柱比球瘦一圈、锥比球收一点，
        // 四件的包围盒两两不等（单测钉住），不至于看成同一个网格拷了四份。
        Generator::cylinder(SHAPE_RADIUS * 0.78, SHAPE_HEIGHT),
        Generator::cone(SHAPE_RADIUS * 0.9, SHAPE_HEIGHT),
    ]
}

/// 形状排的 prim 名（与 [`shape_row`] 同序）：顺序是位置，名字只为人读得懂。
fn shape_name(i: usize) -> &'static str {
    match i {
        0 => "shape_sphere",
        1 => "shape_cube",
        2 => "shape_cylinder",
        _ => "shape_cone",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 场景就是「一块地台 + 13 颗球 + 4 个形状」，一颗不多一颗不少，路径两两不同。
    #[test]
    fn the_shelf_holds_one_ground_thirteen_balls_and_four_shapes() {
        let scene = Showcase::new();
        assert_eq!(
            scene.models().len(),
            1 + Preset::ALL.len() + 4,
            "地台 1 + 材质球 {} + 形状 4",
            Preset::ALL.len()
        );
        // 三张路径表就是场景的全部：地台 1 个路径、球 13 个、形状 4 个。
        assert!(scene.ground().is_some(), "地台必须在");
        assert_eq!(scene.ball_paths().len(), Preset::ALL.len());
        assert_eq!(scene.shape_paths().len(), 4);
        assert_eq!(
            scene.ground().map(|m| m.path().as_str().to_owned()),
            scene
                .models()
                .first()
                .map(|m| m.path().as_str().to_owned()),
            "地台必须在绘制顺序首位"
        );

        // 路径是唯一身份：两两不同，场景里没有「同一个路径两件东西」。
        let mut paths: Vec<&str> = scene.models().iter().map(|m| m.path().as_str()).collect();
        let total = paths.len();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), total, "路径重复 = 场景里有两件东西共用一个身份");

        // 舞台自己也要过 J1 / J2 / J16（建完就能导出）。
        let mut diags = geom23_usd::Diagnostics::default();
        assert!(scene.stage().validate(&mut diags), "舞台必须过校验");
        assert!(scene.stage().is_topo_ordered());
        // 网格池：13 颗球内容相同（同一半径）→ 一份；四件形状轮廓各不相同 → 各一份；加地台共 6 份。
        assert_eq!(
            scene.stage().meshes.len(),
            6,
            "平面 1 + 球 1（13 颗共用）+ 四件形状 4"
        );
        assert_eq!(scene.stage().materials.len(), Preset::ALL.len());

        assert_eq!(
            Preset::ALL.len(),
            13,
            "材质库该是 13 项；变了就该重看这一排的间距"
        );
    }

    /// 13 颗球的材质逐项对齐 `Preset::ALL`：展示的是**库里的每一份**，不许漏、不许重。
    ///
    /// 定位走「预设 → 路径」表（`ball_paths()`），不看名字：名字用户随时能改，路径才是身份。
    #[test]
    fn every_preset_gets_exactly_one_ball_with_its_own_material() {
        let scene = Showcase::new();
        assert_eq!(scene.ball_paths().len(), Preset::ALL.len());

        for (i, preset) in Preset::ALL.iter().enumerate() {
            let ball = scene
                .ball(*preset)
                .unwrap_or_else(|| panic!("{} 没有球", preset.key()));
            assert_eq!(
                ball.path(),
                &scene.ball_paths()[i],
                "第 {i} 项预设 ↔ 第 {i} 个路径"
            );
            assert_eq!(
                ball.material(),
                Some(&preset.material()),
                "{} 的材质必须来自库里",
                preset.key()
            );
        }
        // 13 个路径两两不同：一项预设一颗球，不是一颗球挂十三项。
        let mut paths: Vec<&str> = scene.ball_paths().iter().map(|p| p.as_str()).collect();
        let total = paths.len();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), total);
    }

    /// 球都贴在地台上（底面 `z = 0`），且两两不重叠——重叠了就看不见其中一颗。
    #[test]
    fn balls_sit_on_the_ground_and_do_not_overlap() {
        let scene = Showcase::new();
        // 按路径取，不按名字：这一排的「第 i 颗是谁」写在 `ball_paths()` 里。
        let balls: Vec<Model> = scene
            .ball_paths()
            .iter()
            .map(|p| scene.model(p).expect("路径表里的路径必须在场景里"))
            .collect();
        assert_eq!(balls.len(), Preset::ALL.len());

        for ball in &balls {
            let bottom = ball.mesh().bounds().min.z + ball.position().z;
            assert!(
                bottom.abs() < 1e-4,
                "{} 的底面该落在 z = 0，实得 {bottom}",
                ball.path().as_str()
            );
        }
        for (i, a) in balls.iter().enumerate() {
            for b in balls.iter().skip(i + 1) {
                let (pa, pb) = (a.position(), b.position());
                let d = ((pa.x - pb.x).powi(2) + (pa.y - pb.y).powi(2)).sqrt();
                assert!(
                    d > BALL_RADIUS * 2.0,
                    "{} 与 {} 撞在一起了：间距 {d}",
                    a.path().as_str(),
                    b.path().as_str()
                );
            }
        }
    }

    /// 四个生成器形状都在，且**一律石膏**（非金属、粗糙）：这排展示的是形状，不是材质。
    #[test]
    fn the_four_shape_row_is_all_plaster() {
        let scene = Showcase::new();
        let plaster = Preset::Plaster.material();
        assert_eq!(scene.shape_paths().len(), 4);
        for i in 0..4 {
            let shape = scene
                .shape(i)
                .unwrap_or_else(|| panic!("第 {i} 个形状没有路径"));
            assert_eq!(
                shape.material(),
                Some(&plaster),
                "第 {i} 个形状该是石膏"
            );
        }
        // 地台也是同一份石膏：一块地台一种材质，不许出现「地台比展品更亮」。
        assert_eq!(
            scene.ground().and_then(|m| m.material().cloned()),
            Some(plaster),
            "地台也该是石膏"
        );
    }

    /// 四个形状确实不一样大 / 不一样高：真接上生成器的参数，不是同一个网格拷四份。
    #[test]
    fn the_four_shapes_have_four_different_silhouettes() {
        let scene = Showcase::new();
        let mut sizes: Vec<(f32, f32)> = Vec::new();
        for i in 0..4 {
            let m = scene.shape(i).expect("四个形状都在");
            let s = m.mesh().bounds().size();
            sizes.push((s.x, s.z));
        }
        for (i, a) in sizes.iter().enumerate() {
            for b in sizes.iter().skip(i + 1) {
                assert!(
                    (a.0 - b.0).abs() > 1e-4 || (a.1 - b.1).abs() > 1e-4,
                    "两个形状的包围盒一样（{a:?} / {b:?}）：参数没接上"
                );
            }
        }
    }

    /// `items()` 与绘制清单一一对应，材质原样转手（真值 `surface()`，折好的 `render_surface()`），
    /// 世界矩阵直接取自舞台。
    #[test]
    fn items_mirror_the_draw_list_and_hand_materials_through_unchanged() {
        let scene = Showcase::new();
        let items = scene.items();
        assert_eq!(items.len(), scene.models().len(), "每个可见模型一个实例");
        for (item, model) in items.iter().zip(scene.models()) {
            let material = model.material().expect("展示场景里每件都绑了材质");
            assert_eq!(item.base, material.diffuse_color());
            assert_eq!(item.surface, material.render_surface());
            assert_eq!(item.tint, [1.0, 1.0, 1.0], "纯数值材质不预乘基色因子");
            assert_eq!(item.model, model.world(), "矩阵取自舞台的世界矩阵");
        }
    }

    /// `Plan` 的每个字段读的都是场景真值（不是另存一份快照）。
    #[test]
    fn plan_reads_scene_truth_field_by_field() {
        let scene = Showcase::new();
        let items = scene.items();
        let lights = scene.folded_lights();
        let cam = scene.camera(16.0 / 9.0);
        let size = (1280, 720);
        let plan = scene.plan(&items, &lights, &cam, size);

        assert_eq!(plan.render, size);
        assert_eq!(plan.viewport, size);
        assert_eq!(plan.items.len(), items.len());
        assert_eq!(plan.lights.len(), lights.len());
        assert!(
            plan.lights.iter().any(|l| matches!(l, Light::Dome(_))),
            "环境照明由灯表里的 DomeLight 承担（§10.4）"
        );
        assert_eq!(plan.skylight, scene.sky_on());
        assert_eq!(plan.sky_tint, Some(plan.sky.tint()));
        // 没有写入口就没有把手：这一条是「展示场景不假装能编辑」的判据。
        assert!(plan.handles.is_none());
        assert!(!plan.handles_on_top);
    }

    /// 灯与天光是 `Lighting` 写的：一颗太阳、环境光在量程里、天空开着。
    #[test]
    fn the_sun_and_the_sky_come_from_the_lighting_plugin() {
        let scene = Showcase::new();
        assert_eq!(
            scene
                .lights()
                .iter()
                .filter(|l| matches!(l, Light::Distant(_)))
                .count(),
            1,
            "清掉示例灯后只该剩一颗太阳"
        );
        assert_eq!(
            scene
                .lights()
                .iter()
                .filter(|l| matches!(l, Light::Dome(_)))
                .count(),
            1,
            "环境照明由一盏 DomeLight 承担（§10.4）"
        );
        assert!(scene.sun().is_some(), "太阳由天空曲线写进 scene.lights");
        assert!(scene.sky_on());
        assert!((0.0..=1.0).contains(&scene.ambient()), "环境光在 0..=1");
        assert!(scene.total_triangles() > 0);
    }

    /// 名字是用户层面的事：全改成同一个串（含重名）之后，路径、材质、面数、画的东西一律不变。
    ///
    /// 这是 `00_必读/06` 条 19 的判据用例本身——场景里任何一处偷偷按名字定位，这一条就红。
    #[test]
    fn renaming_changes_nothing_because_nothing_locates_by_name() {
        let mut scene = Showcase::new();
        let paths: Vec<ScenePath> = scene.models().iter().map(|m| m.path().clone()).collect();
        let gold = scene.ball(Preset::Gold).map(|m| m.path().clone());
        let third_shape = scene.shape(2).map(|m| m.path().clone());
        let (triangles, items) = (scene.total_triangles(), scene.items().len());

        for path in &paths {
            assert!(scene.rename(path, "同名"), "按路径改名必须成功");
        }
        assert!(
            scene.models().iter().all(|m| m.name() == Some("同名")),
            "所有模型现在同名——重名是合法的"
        );

        assert_eq!(
            scene
                .models()
                .iter()
                .map(|m| m.path().clone())
                .collect::<Vec<_>>(),
            paths,
            "路径不随名字变"
        );
        assert_eq!(
            scene.ball(Preset::Gold).map(|m| m.path().clone()),
            gold,
            "预设 → 路径 不受名字影响"
        );
        assert_eq!(scene.shape(2).map(|m| m.path().clone()), third_shape);
        assert_eq!(scene.total_triangles(), triangles);
        assert_eq!(scene.items().len(), items);

        let nowhere = ScenePath::parse("/World/Assets/无此物").ok();
        assert!(
            nowhere.is_none_or(|p| !scene.rename(&p, "无此路径")),
            "没有这个路径"
        );
    }
}
