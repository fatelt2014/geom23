// USD 符合性待核：未过契约 §21 三闸
//! 是什么：六条几何管线的共享内核——参数化模型生成、每模型缓慢动画、六种提交方式、
//!   一张参数面板（模型数量 / 每模型面数）与一份分项读数。
//! 参数和返回：`run(Pipeline)` 开窗；`Cases::new(pipeline)` 建场景；`Pipeline` 决定用哪条管线。
//! 一般用法：六个 bin 各自一行 `geom23_demo_geometry_pipeline::cases::run(Pipeline::X)`。
//! 用在案例：`demo_geometry_pipeline` 的 instanced–stream 六个小案例（`src/bin/`）。
//!
//! ## 五类极端场景的落点
//!
//! **核心思想**：五类负载的差异由「预算」和「能力位」表达，不由分支代码表达；
//! **决策只有一份实现，执行才有两套**（CPU 软光栅 / GPU）。六个案例就是这句话的六个落点，
//! 也同时是一张体检表——哪个极限还没通，这里写得明明白白。
//!
//! | # | 极端场景 | 总量 | 卡在 | 本案例 |
//! | --- | --- | --- | --- | --- |
//! | ① | 1 个物体 × 1 亿面 | 2.4 GB | 单资产内部精度分级 | meshlet（簇） |
//! | ② | 50 万物体 × <200 面 | 1 亿面 | 提交次数 | batched（合批） |
//! | ③ | 1000 模型 × 10 万面 | 1 亿面 | LOD 匹配 | lod（选档） |
//! | ④ | 1 模型 × 100 万实例 | 属性 64 MB | 实例通道 | instanced（实例化） |
//! | ⑤ | 10 万模型 × 10 万面 | 1 万亿 / 240 GB | 装不下 | stream（预算换入） |
//!
//! 三档执行，每一类都要有路：CPU 纯算（面数预算 **9 万 @30 fps、27 万 @10 fps**）/
//! CPU 决策 + GPU 光栅 / 全 GPU。**「CPU 可用」= 出图正确、可交互、按预算截断且截断可解释**，
//! 不是同帧率；「降级」只许降画质，不许改判据。
//!
//! 六案例的体检结论（写在这里，免得下次再靠猜）：
//!
//! - **② 提交次数**：batched 是目前唯一真把提交压到「块数」的那条，代价是件级动画变块级。
//! - **④ 实例通道**：instanced 走的仍是 L1「一实例一次 `push_constants + draw_indexed`」；
//!   L0 间接通路（`draw_scene_indirect`）还缺 instanced 属性源，所以 instanced 只能到千级实例。
//! - **① 精度分级**：meshlet 只做到「簇级剔除 + 簇区间提交」，簇内没有逐级简化，
//!   25 万面的单模型依旧是全精度——这一格离规范要求还差一层几何 DAG。
//! - **⑤ 流式**：stream 用「字节预算 + 最粗档代理」模拟换页，没有磁盘、没有常驻上限，
//!   它证明的是「装不下时画面怎么退」，不是「流式已经做完」。
//! - **决策一致性**：lod/cull 的选档与剔除都在 CPU 侧一份实现，GPU 档执行同一份结果，
//!   符合规范 §15.4 第 1 条；但还没和 GPU compute 剔除做过逐项对齐验收。
//!
//! ## 六条管线各展示什么
//!
//! | 案例 | 管线 | 谁是瓶颈 | 动画粒度 |
//! | --- | --- | --- | --- |
//! | instanced | 逐模型实例化直绘（一模型一提交） | 提交次数 | 每模型 |
//! | batched | 空间合批（多模型烘成一块） | 提交次数被压到块数 | **块级**（合批的定义） |
//! | lod | 屏幕误差选档（共享 LOD 链） | 交面数 | 每模型 |
//! | cull | 实例级剔除（视锥 + 预算分项） | 可见集 | 每模型 |
//! | meshlet | 簇级组织（meshlet + 背面锥） | 单模型面数 | 每模型（簇只对首个模型生效） |
//! | stream | 字节预算换入（流式代理） | 常驻字节 | 每模型 |
//!
//! ## 默认规模
//!
//! 六个案例的默认总计都是 **100 万面**，但按各管线的粒度分解：
//! instanced–lod 是 1000 个 × 1000 面，cull 是 2000 × 500，meshlet 是 4 × 250,000，stream 是 200 × 5000。
//! 「每模型面数」由 `SphereDesc` 的 `segments × rings` 近似，面板同时报**实际**面数，
//! 不做「输入 1000 就一定 1000」的假承诺。
//!
//! ## 为什么动画挂在模型矩阵上
//!
//! 顶点烘在模型空间，每帧只换 `Item::model`：几何缓存照样命中，CPU 一个顶点都不用改。
//! batched 是唯一的例外——合批把顶点烘进了世界空间，块内模型不再能单独动，
//! 这条管线的代价写在面板上，不藏在注释里。

use std::time::Instant;

use geom23_3d::camera::controller::{OrbitController, OrbitLimits};
use geom23_3d::visibility;
use geom23_3d::geom::batch::{bake as bake_batches, BatchCaps, BatchKey};
use geom23_3d::geom::lod::LodChain;
use geom23_3d::geom::meshlet;
use geom23_3d::geom::spatial::{self, grid_key};
use geom23_3d::geom::ops::sphere::SphereDesc;
use geom23_3d::geom::Mesh;
use geom23_core::error::Result;
use geom23_core::math::{Aabb3, Color, Mat4, Quat, Rand, Vec3};
use geom23_core::time::{FrameRange, FrameRate, FrameStats, BENCH_WINDOW};
use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind, Mode, Plan};
use geom23_demo_ui::env;
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path};
use geom23_engine::playback::Playback;
use geom23_engine::runner;
use geom23_platform::event::{Event, Key, KeyEvent, KeyState, MouseButton, MouseEvent};
use geom23_render::pipeline::SurfaceParams;
use geom23_render::soft::MeshView;

// 案例公共件：输入解析与环境变量归 crate（`lib.rs`），打点与计时归 `report`。
// 这五样原来在 `cases.rs` 里各写了一份，与主案例的版本行为还不完全一样。
use crate::report::{trace, tracing};
use crate::{kind_from_env, kind_of_key, mode_from_env, parse_count, present_from_env};


/// 球体材质：略糙，堆起来才看得出前后层次；单面（§27.3）。
const SHADING: SurfaceParams = SurfaceParams {
    metallic: 0.0,
    roughness: 0.55,
    double_sided: SurfaceParams::DEFAULT_DOUBLE_SIDED,
    ior: SurfaceParams::DEFAULT_IOR,
    specular_color: SurfaceParams::DEFAULT_SPECULAR_COLOR,
    use_specular_workflow: false,
};


/// 撒布范围（米）：X/Y 各 ±`SPREAD`，Z 从 0 到 `HEIGHT`。
///
/// 这个值和 `case_rig` 的距离是一对：默认机位必须**看不全**整场，否则 cull 的
/// 视锥分项永远是 0、lod 的选档全是近档，两个案例都演示不出东西。
const SPREAD: f32 = 10.0;
/// 场景高度（米）。
const HEIGHT: f32 = 8.0;
/// 每模型基准半径（米）：球体本身半径 1，靠模型矩阵缩放到这个量级。
const BASE_RADIUS: f32 = 0.55;
/// LOD 选档容差（屏幕像素）。
///
/// 为什么不是教科书上的 1–2 px：`LodChain` 的 `error` 是**按面数推的估计值**
/// （`0.35·diag/√T`），对这颗 1000 面球它报 0.055 m，而真实弦高只有
/// `r·(1−cos(π/seg)) ≈ 0.005 m`，保守了约 10 倍。容差仍取 2 px 时，
/// 链上 3 层的投影误差是 3.1 / 5.1 px，**全部超标 → 全停 0 档**，
/// 看着像「LOD 没生效」，其实是判据和误差估计没对齐。
/// 6.5 px 是实测出来的：1000 个球、相机 13 m 时，三档分布 378 / 516 / 106，
/// 面数 100 万 → 64.4 万（省 36%）。取 5 px 只有两档（601 / 399 / 0），2 px 则一档都进不去。
const LOD_TOLERANCE_PX: f32 = 6.5;
/// cull 的实例预算（面）：CPU 档与 GPU 档共用一个数，面板按「预算截断」单列。
const CULL_BUDGET_TRIS: u64 = 600_000;
/// stream 的常驻字节预算（8 MB）：超出就换成代理。
///
/// 按 64 MB 给的话，200 个 5000 面模型约 20 MB，全部常驻、一个代理都不换，
/// 面板上「换入 N / 代理 M」永远是 200/0，等于没演示。8 MB 能把换入与代理
/// 分成两半，读者一眼看到「预算 -> 降级」这条链。
const STREAM_BUDGET_BYTES: u64 = 8 * 1024 * 1024;

/// 面板上「执行链」单选块的 key（`Action::Pick` 回传时用它认领）。
const KIND_KEY: &str = "cases.kind";

/// 执行链的三档：**顺序就是面板上的顺序，也是键位 1/2/3 的顺序，也是环境变量名**。
///
/// 一张表管四处：`param_spec()` 的 `items`、`Action::Pick` 的下标、数字键、`GEOM23_CUBES_KIND`。
/// 原来是四处各写一遍 `match`（下标 0/1/2、键位 Digit1/2/3、env 字符串 cpu/vulkan/gles），
/// 加一档就要改四处，改漏一处就是「面板能点、键盘按不动」这种最费时间查的错。
pub(crate) const KINDS: [(Kind, &str, &str); 3] = [
    (Kind::Cpu, "cpu", "CPU"),
    (Kind::Vulkan, "vulkan", "Vulkan"),
    (Kind::Gles, "gles", "GLES"),
];

/// 单选块下标 → 执行链（下标 = 表里的位置）。
fn kind_of_index(index: usize) -> Option<Kind> {
    KINDS.get(index).map(|k| k.0)
}

/// 环境变量 / 面板键串 → 执行链（`"cpu"` / `"vulkan"` / `"gles"`，不分大小写）。
pub(crate) fn kind_of_id(id: &str) -> Option<Kind> {
    let id = id.trim().to_ascii_lowercase();
    KINDS
        .iter()
        .find(|k| k.1 == id)
        .map(|k| k.0)
}

/// 数字键 `Digit1..=3` → 执行链（`index` 从 0 起，与 `KINDS` 下标同口径）。
pub(crate) fn kind_of_digit(zero_based: usize) -> Option<Kind> {
    kind_of_index(zero_based)
}

/// 执行链下面那句：把「切成 CPU 之后为什么慢」写在面板上，免得被当成卡死。
///
/// 三条执行链的名字就是三个词：**CPU / Vulkan / GLES**。不加「GPU · 」前缀——
/// 面板一行里出现两次「GPU」只会让人去猜 CPU 算不算 GPU，而这三者本来就是并列的。
fn kind_note(kind: Kind) -> String {
    let body = match kind {
        Kind::Cpu => "CPU 软光栅：约 180 ns/三角，100 万面约 200 ms/帧 —— 慢是预期，不是卡死",
        Kind::Vulkan => "Vulkan：默认档，100 万面 1–5 ms",
        Kind::Gles => "GLES：与 Vulkan 共用同一份决策，只换后端",
    };
    format!("{body} · 按 1 / 2 / 3 切")
}

const PALETTE: [Color; 8] = [
    Color::from_hex(0x4F7CFF),
    Color::from_hex(0x36C48E),
    Color::from_hex(0xE0664B),
    Color::from_hex(0xE8B33A),
    Color::from_hex(0x9B6BE0),
    Color::from_hex(0x3FB6C8),
    Color::from_hex(0xE07AAE),
    Color::from_hex(0x9AA6B2),
];

/// 六条管线，每条对应一类极端负载（括号里是它要暴露的那个瓶颈）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pipeline {
    /// instanced：一模型一次提交。（④ 实例通道；也是②提交次数的下限对照）
    Instanced,
    /// batched：空间合批，多模型烘成一块。（② 提交次数 —— 目前唯一真降下来的那条）
    Batched,
    /// lod：共享 LOD 链，按屏幕误差选档。（③ LOD 匹配）
    Lod,
    /// cull：实例级视锥 + 预算分项。（决策层一份实现：视锥/预算分列，不合并口径）
    Cull,
    /// meshlet：簇级组织（meshlet）。（① 单资产内部精度分级的第一层）
    Meshlet,
    /// stream：字节预算换入与代理。（⑤ 装不下时怎么退）
    Stream,
}

impl Pipeline {
    /// 稳定短名（命令行 / 面板 / 文件名共用）。
    pub const fn id(self) -> &'static str {
        match self {
            Self::Instanced => "instanced",
            Self::Batched => "batched",
            Self::Lod => "lod",
            Self::Cull => "cull",
            Self::Meshlet => "meshlet",
            Self::Stream => "stream",
        }
    }

    /// 面板上的字：管线 + 它展示的东西。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Instanced => "逐模型实例化直绘",
            Self::Batched => "空间合批（块级动画）",
            Self::Lod => "屏幕误差选档",
            Self::Cull => "实例级剔除 + 预算",
            Self::Meshlet => "簇级组织（meshlet）",
            Self::Stream => "字节预算换入",
        }
    }

    /// 默认（模型数, 每模型面数）：六个案例总计都是 100 万面。
    pub const fn defaults(self) -> (usize, usize) {
        match self {
            Self::Instanced | Self::Batched | Self::Lod => (1_000, 1_000),
            Self::Cull => (2_000, 500),
            Self::Meshlet => (4, 250_000),
            Self::Stream => (200, 5_000),
        }
    }

    /// 窗口标题的后半句。
    pub const fn title(self) -> &'static str {
        match self {
            Self::Instanced => "逐模型实例化 · 一模型一提交",
            Self::Batched => "空间合批 · 多模型一块",
            Self::Lod => "屏幕误差选档 · 共享 LOD 链",
            Self::Cull => "实例级剔除 · 视锥与预算分项",
            Self::Meshlet => "簇级组织 · meshlet 与背面锥",
            Self::Stream => "字节预算换入 · 流式与代理",
        }
    }
}

/// 一台参数的原始输入：模型数量 + 每模型面数。
#[derive(Clone, Copy, Debug)]
struct Params {
    models: usize,
    tris: usize,
}

/// 一个模型实例的**静止**口径；每帧的矩阵由 [`Place::matrix`] 现算。
#[derive(Clone, Copy)]
struct Place {
    center: Vec3,
    /// 世界半径（球体半径 1 × 基准缩放）。
    radius: f32,
    /// 静止朝向（绕 Z）。
    yaw: f32,
    /// 动画相位（弧度），黄金角错开。
    phase: f32,
    /// 角速度（弧度/秒）：0.3–0.55 就是「缓慢」，一个来回十几秒。
    rate: f32,
    /// 位移幅度（米）。
    amp: f32,
    color: Color,
    /// 色桶下标（合批桶键的低 8 位，与主案例同一套切法）。
    bucket: u32,
}

impl Place {
    /// 第 `t` 秒的模型矩阵：位移 / 旋转 / 缩放三样都在，幅度都是「一定范围内」的小量。
    ///
    /// 位移 ±`amp`（默认 0.25–0.45 m）、旋转 ±0.9 rad。**缩放不呼吸（恒 1）**：
    /// 球的大小只由「距离」一项决定，谁盖住谁才能一眼判——缩放一起晃，大小就同时受
    /// 「远近」和「缩放」两个变量影响，画面出问题时分不清是哪一头。
    fn matrix(&self, t: f32) -> Mat4 {
        let w = t * self.rate + self.phase;
        let dx = self.amp * 0.6 * (w * 0.7 + 1.7).sin();
        let dy = self.amp * 0.6 * (w * 0.6 + 1.3).cos();
        let dz = self.amp * (w).sin();
        let spin = 0.9 * (w * 0.5).sin();
        Mat4::from_trs(
            self.center + Vec3::new(dx, dy, dz),
            Quat::from_axis_angle(Vec3::Z, self.yaw + spin),
            Vec3::splat(self.radius),
        )
    }

    /// 本帧的世界包围盒（给了移动后的变换，剔除吃的是它，不是静止盒）。
    fn aabb(&self, t: f32, local: &Aabb3) -> Aabb3 {
        geom23_3d::culling::transform_aabb(local, &self.matrix(t))
    }
}

/// batched 的一块：多个模型烘进世界空间后的一份大网格。
struct Block {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
    color: Color,
    instances: usize,
    phase: f32,
    amp: f32,
    rate: f32,
}

impl Block {
    fn view(&self) -> MeshView<'_> {
        MeshView::new(&self.positions, &self.normals, &self.indices)
    }

    fn triangles(&self) -> u64 {
        self.indices.len() as u64 / 3
    }

    /// 块级动画：整块一起缓慢浮动（合批之后块内模型不能再单独动，这是合批的定义）。
    fn matrix(&self, t: f32) -> Mat4 {
        let w = t * self.rate + self.phase;
        Mat4::translation(Vec3::new(
            self.amp * 0.5 * (w * 0.7 + self.phase * 1.7).sin(),
            self.amp * 0.5 * (w * 0.6 + self.phase * 1.3).cos(),
            self.amp * (w + self.phase).sin(),
        ))
    }
}

/// meshlet 的一个簇：toolkit 的 `Meshlet`（包围盒 + 法线锥 + 簇内拓扑）+ 它自己那份紧凑网格。
///
/// 判据不再由本结构提供：锥背向、视锥、零面三条判据统一走
/// `visibility::ClusterPlan::push`（toolkit），这里只负责「把簇和它的网格放在一起」。
/// 早前 `Cluster` 自己抄了一份 `backfacing`，与 `Meshlet::backfacing` 并存——
/// 同一判据两份实现，改一处忘一处就会「剔除数对、画面不对」。
struct Cluster {
    /// toolkit 的簇：网格空间包围盒 + 法线锥 + `triangle_count()`，判据全用它。
    meshlet: meshlet::Meshlet,
    /// 簇自己的紧凑网格（顶点只留本簇用到的那些，索引是簇内局部号）。
    ///
    /// 原来这里存的是「`first` / `count` 一段全局索引」，提交时配整份 25 万顶点表——
    /// 渲染器按条摊平上传，2550 条 × 25 万顶点 ≈ 30 GB/帧，实测**首帧 19.5 秒**
    /// （之后靠 GPU 侧几何缓存才回到 50 ms），看起来就是一打开就卡死。
    /// 现在走 `Meshlet::to_mesh`（toolkit 的新增能力）：每簇 ≤ 64 顶点、≤ 126 三角形，
    /// 全场上传量回到十几 MB。
    mesh: Mesh,
}

/// 六案例共用的一台 App。
pub struct Cases {
    pipeline: Pipeline,
    params: Params,
    /// 共享的 0 档几何（所有模型同一份，这是「一个模型实例化出 N 个」的前提）。
    base: Mesh,
    /// 0 档几何的本地包围盒（每帧按模型矩阵变换）。
    local: Aabb3,
    /// 实际面数（`SphereDesc` 量化后的真值，面板报它）。
    tris_per_model: u64,
    /// 共享 LOD 链：同一份几何，一台模型一条链就够。
    lods: LodChain,
    lod_tris: Vec<u64>,
    places: Vec<Place>,
    blocks: Vec<Block>,
    clusters: Vec<Cluster>,
    view: BuiltinViewport,
    mode: Mode,
    viewport: (u32, u32),
    rig: OrbitController,
    frames: u64,
    t: f32,
    paused: bool,
    last: Instant,
    play: Playback,
    // 本帧读数（面板照抄，不在 ui 里二次计算）
    submitted: usize,
    tris_submitted: u64,
    frustum_culled: usize,
    cone_culled: usize,
    budget_cut: usize,
    lod_count: [usize; 3],
    resident: usize,
    resident_mb: f64,
    build_ms: f32,
    /// 回调耗时的滑动窗口（§7.1 口径：600 帧、丢前 60 帧预热）：面板的中位 / p99 / 卡顿读它。
    ///
    /// 这是 `demo_ui::Perf` 要求的输入之一；案例不再自己算中位数、自己算「卡顿几次」。
    frame_stats: FrameStats,
    // UI
    panel_p: geom23_demo_ui::Panel,
    panel_s: geom23_demo_ui::Panel,
    overlay: geom23_demo_ui::Overlay,
    in_models: String,
    in_tris: String,
    typing: bool,
    dragging: bool,
    cursor: (f32, f32),
}

impl Cases {
    /// 建一台案例：生成参数化几何、撒布实例、按管线做预处理。
    pub fn new(pipeline: Pipeline) -> Self {
        let (dm, dt) = pipeline.defaults();
        let models = env::text("GEOM23_CASE_MODELS")
            .as_deref()
            .and_then(parse_count)
            .unwrap_or(dm)
            .clamp(1, 200_000);
        let tris = env::text("GEOM23_CASE_TRIS")
            .as_deref()
            .and_then(parse_count)
            .unwrap_or(dt)
            .clamp(8, 2_000_000);
        let kind = kind_from_env();
        let mode = mode_from_env();
        let view = {
            let mut v = BuiltinViewport::new(kind, (1, 1));
            v.set_bg(Color::from_hex(0x101418));
            v.set_mode(mode);
            v
        };
        let mut cases = Self {
            pipeline,
            params: Params { models, tris },
            base: Mesh::empty(),
            local: Aabb3::from_points(Vec3::ZERO, Vec3::ZERO),
            tris_per_model: 0,
            lods: LodChain::build(&Mesh::empty(), &[]),
            lod_tris: Vec::new(),
            places: Vec::new(),
            blocks: Vec::new(),
            clusters: Vec::new(),
            view,
            mode,
            viewport: (0, 0),
            rig: case_rig(),
            frames: 0,
            t: 0.0,
            paused: false,
            last: Instant::now(),
            play: {
                let mut p = Playback::new(FrameRate::FPS_30);
                p.set_range(FrameRange::new(0, u64::MAX));
                p.set_looping(false);
                p.play();
                p
            },
            submitted: 0,
            tris_submitted: 0,
            frustum_culled: 0,
            cone_culled: 0,
            budget_cut: 0,
            lod_count: [0; 3],
            resident: 0,
            resident_mb: 0.0,
            build_ms: 0.0,
            frame_stats: FrameStats::new(BENCH_WINDOW),
            panel_p: geom23_demo_ui::Panel::sized([0.0, 0.0], [330.0, 250.0]),
            // 参考稿面板宽 372 px：`Perf` 面板那一行要放得下才不折字，所以按 360 pt 开。
            // 15 用户定：性能参数默认在视窗右边展开，其余面板最小化在底部。
            panel_s: geom23_demo_ui::Panel::sized([0.0, 0.0], [360.0, 760.0])
                .right()
                .expanded(),
            overlay: geom23_demo_ui::Overlay::new(),
            in_models: models.to_string(),
            in_tris: tris.to_string(),
            typing: false,
            dragging: false,
            cursor: (0.0, 0.0),
        };
        cases.rebuild(models, tris);
        cases
    }

    /// 重建整场：几何 → LOD 链 → 实例 → 管线预处理。
    fn rebuild(&mut self, models: usize, tris: usize) {
        let t0 = Instant::now();
        trace(format!("rebuild 开始：{models} 个模型 × {tris} 面"));
        self.params = Params { models, tris };
        let (mesh, real_tris) = mesh_of_tris(tris);
        trace(format!("  几何生成完：实际 {real_tris} 面"));
        self.tris_per_model = real_tris;
        self.local = mesh.bounds();
        self.lods = LodChain::build(&mesh, &[0.5, 0.2]);
        self.lod_tris = self
            .lods
            .levels()
            .iter()
            .map(|m| m.triangle_count() as u64)
            .collect();
        self.base = mesh;
        trace(format!("  LOD 链建好：{} 层", self.lods.levels().len()));

        let seed = env::num::<u64>("GEOM23_CASE_SEED").unwrap_or(23);
        let mut rng = Rand::new(seed);
        let golden = 2.399_963_2_f32;
        self.places = (0..models)
            .map(|i| {
                let bucket = rng.pick_index(PALETTE.len());
                Place {
                    center: Vec3::new(
                        rng.sym(SPREAD),
                        rng.sym(SPREAD),
                        rng.range(0.4, HEIGHT),
                    ),
                    radius: {
                        // 统一大小：半径不再乘 0.7–1.3 的随机倍数。仍是先取一次随机数再丢掉，
                        // 这样后续 `yaw/rate/amp` 的随机序列不变，布局与改前逐位一致。
                        let _ = rng.range(0.7, 1.3);
                        BASE_RADIUS
                    },
                    yaw: rng.range(0.0, std::f32::consts::TAU),
                    phase: i as f32 * golden,
                    rate: rng.range(0.30, 0.55),
                    amp: rng.range(0.25, 0.45),
                    color: PALETTE[bucket],
                    bucket: bucket as u32 & 0x7,
                }
            })
            .collect();

        self.blocks.clear();
        self.clusters.clear();
        match self.pipeline {
            Pipeline::Batched => self.bake_blocks(),
            Pipeline::Meshlet => {
                // meshlet 只对「第一个模型」做簇级提交（其余整份提交作对照）。这个模型必须
                // 摆在视线中心，否则默认机位下它整个落在视锥外，簇全被剔、面板只剩 3 条提交。
                if let Some(p) = self.places.first_mut() {
                    p.center = Vec3::new(0.0, 0.0, 3.5);
                }
                self.build_clusters();
            }
            _ => {}
        }
        // 深度探针（诊断，`GEOM23_CASE_DEPTH_PROBE=1`）：两颗**同轴**球，近的实心红、远的蓝。
        // 远的半径按距离等比放大，投影比近的略小一圈、完全落在近的圆内——只要深度方向对，
        // 画面里**只可能看见红**。看见蓝就是「大 = 近」被实现成了「小 = 近」（`11` §四、§八-6）。
        if env::flag("GEOM23_CASE_DEPTH_PROBE", false) && !self.places.is_empty() {
            let target = Vec3::new(0.0, 0.0, 3.5);
            let eye = self.rig.eye();
            let dir = (target - eye).normalized_or_zero();
            let d = (target - eye).length().max(1e-3);
            let tpl = self.places[0];
            let mut near = tpl;
            near.center = target;
            near.radius = 0.60;
            near.color = Color::rgb(230, 40, 40);
            let mut far = tpl;
            far.center = target + dir * 4.0;
            // 远球放大到**投影包住**近球（×1.8）：判据变成二值，没有「边缘谁在外圈」的歧义。
            // 深度有效 → 满红（远球全被挡）；深度无效 → 满蓝（后画者全胜）。
            far.radius = 0.60 * (d + 4.0) / d * 1.8;
            far.color = Color::rgb(40, 90, 230);
            self.places = vec![near, far];
        }
        // 诊断：四个模型的球心。meshlet 只把第一个摆到视线中心，其余仍随机撒布；
        // 一旦某个随机球心落在中心球附近，两球互相穿插，画面就是「前后关系乱、月牙叠月牙」，
        // 而这跟簇、跟判据都没关系——纯粹是摆放撞了。
        if tracing() {
            for (i, p) in self.places.iter().enumerate() {
                trace(format!(
                    "  place[{i}] 球心 ({:.2}, {:.2}, {:.2}) · 半径 {:.2}",
                    p.center.x, p.center.y, p.center.z, p.radius
                ));
            }
        }
        trace(format!(
            "  预处理完：块 {} · 簇 {}",
            self.blocks.len(),
            self.clusters.len()
        ));
        self.build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.view.invalidate_geometry();
        eprintln!(
            "case {}: {} 个模型 × {} 面（实际 {}）· 总 {} 面 · 预烘 {:.0} ms",
            self.pipeline.id(),
            models,
            tris,
            self.tris_per_model,
            self.tris_per_model * models as u64,
            self.build_ms
        );
    }

    /// batched：把 N 个模型按空间格烘成块。块数由顶点上限决定，面板报「块内均摊几个」。
    fn bake_blocks(&mut self) {
        let base = self.base.view();
        let per_verts = self.base.vertices().len().max(1);
        let per_idx = self.base.indices().len().max(1);
        // 每块最多 32 个模型：块太大，块级动画会变成「整场一起晃」。
        let per_block = 32usize;
        let caps = BatchCaps::new(per_block * per_verts, per_block * per_idx);
        let instances: Vec<(Mat4, BatchKey)> = self
            .places
            .iter()
            .map(|p| {
                let cell = cell_key(p.center);
                (p.matrix(0.0), BatchKey::new((cell << 8) | p.bucket))
            })
            .collect();
        let baked = bake_batches(base, &instances, caps);
        self.blocks = baked
            .into_iter()
            .enumerate()
            .map(|(i, b)| Block {
                positions: b.positions,
                normals: b.normals,
                indices: b.indices,
                color: PALETTE[i % PALETTE.len()],
                instances: b.instances,
                phase: i as f32 * 2.399_963_2,
                amp: 0.22,
                rate: 0.4,
            })
            .collect();
    }

    /// meshlet：给共享几何切簇，每簇留一份 `Meshlet`（判据用）+ 一份紧凑网格（提交用）。
    fn build_clusters(&mut self) {
        let base = &self.base;
        self.clusters = meshlet::build_default(base)
            .into_iter()
            .map(|m| Cluster {
                mesh: m.to_mesh(base),
                meshlet: m,
            })
            .collect();
        // 自检：簇必须**无损**覆盖原网格。这一行用来把「显示不全」的三类原因一次分开：
        //   ① 三角形总数对不上 → 切簇丢了面（`build` 的问题）
        //   ② 紧凑网格三角形数对不上 → `to_mesh` 丢了索引（提交网格的问题）
        //   ③ 顶点表条数对不上 → 局部号映射错（画出来是穿插的碎片）
        //   ④ 覆盖盒明显小于几何盒 → 只切出了球的一部分
        // 四项全绿还缺面，才轮到剔除或渲染。
        if tracing() {
            let tri_sum: usize = self.clusters.iter().map(|c| c.meshlet.triangle_count()).sum();
            let mesh_tri_sum: usize = self.clusters.iter().map(|c| c.mesh.triangle_count()).sum();
            let verts_ok = self
                .clusters
                .iter()
                .all(|c| c.mesh.vertices().len() == c.meshlet.vertices.len());
            let mut cover = Aabb3::EMPTY;
            for c in &self.clusters {
                cover.expand(c.meshlet.aabb.min);
                cover.expand(c.meshlet.aabb.max);
            }
            trace(format!(
                "  簇自检：{} 簇 · 三角形 {}/{} · 紧凑网格 {} · 顶点表一致 {} · 覆盖盒 {:.3}..{:.3} / {:.3}..{:.3}",
                self.clusters.len(),
                tri_sum,
                base.triangle_count(),
                mesh_tri_sum,
                verts_ok,
                cover.min.x,
                cover.max.x,
                cover.min.y,
                cover.max.y
            ));
        }
    }

    /// 开窗前的自检行：六个案例用同一格式，便于横向对读。
    fn banner(&self) {
        eprintln!(
            "cases {} · 执行链 {} · 模型 {} × {} 面 = {} 面 · 提交单元 {}",
            self.pipeline.id(),
            self.view.kind().label(),
            self.params.models,
            self.tris_per_model,
            self.tris_per_model * self.params.models as u64,
            match self.pipeline {
                Pipeline::Batched => format!("块 {}", self.blocks.len()),
                Pipeline::Meshlet => format!("簇 {}", self.clusters.len()),
                _ => format!("模型 {}", self.params.models),
            }
        );
        if self.pipeline == Pipeline::Lod {
            let errs: Vec<f32> = (0..self.lods.levels().len())
                .map(|i| self.lods.error_of(i))
                .collect();
            eprintln!(
                "  LOD 链：{} 层 · 面 {:?} · 误差(m) {:?}",
                self.lods.levels().len(),
                self.lods.triangles(),
                errs
            );
        }
    }

    /// 一帧的提交：六条管线在这里分叉，读数也在这里落账。
    fn draw(&mut self, frame: &mut Frame<'_>) {
        let (rw, rh) = self.viewport;
        let aspect = rw as f32 / rh.max(1) as f32;
        let cam = self.rig.camera(aspect, Vec3::Z);
        let eye = self.rig.eye();
        let t = self.t;
        let fov = cam.perspective().fov_y_rad;
        let frustum = cam.frustum();
        // 诊断：判据吃的是 `rig.eye()`，着色吃的是 `cam.eye()`。两者必须同一点——
        // 不一致时锥剔除会按「位置」而不是「朝向」切球，画面就是「一侧实心、一侧碎」。
        if tracing() {
            let (a, b) = (self.rig.eye(), cam.eye());
            trace(format!(
                "  eye：判据 ({:.2}, {:.2}, {:.2}) · 相机 ({:.2}, {:.2}, {:.2}) · 差 {:.3}",
                a.x,
                a.y,
                a.z,
                b.x,
                b.y,
                b.z,
                (a - b).length()
            ));
        }

        // ╔══ 接入点⑥：几何管线（判据唯一实现 `3d::visibility`）══════════════════╗
        // 规则：`00_doc/00_必读/03_geom23 USD 规范.md`（可见性 §6、几何 §7）· `00_必读/06` §〇
        // 允许：`visibility::{frustum_budget, lod_pick, ClusterPlan::push, resident}` 四入口之一或叠加
        // 禁止：案例里写视锥循环、自己累计面数/字节预算、把锥剔与视锥剔合成一个「剔除 N」
        // 自查：本文件 grep `cull_frustum|.select(|backfacing` 应 0 命中（判据只在 toolkit 一处）
        let mut tris = 0u64;
        let mut frustum_culled = 0usize;
        let mut cone_culled = 0usize;
        let mut budget_cut = 0usize;
        let mut lod_count = [0usize; 3];
        let mut resident = 0usize;
        let mut resident_mb = 0.0f64;

        let tp0 = Instant::now();
        // 选块段：墙钟给面板读数，`profile::scope` 给跨案例可比的一把尺子（同一段代码）。
        let sc_pick = geom23_core::profile::scope::scope("cases.pick");
        let mut items: Vec<Item<'_>> = Vec::new();
        match self.pipeline {
            Pipeline::Instanced => {
                for p in &self.places {
                    items.push(Item {
                        mesh: self.base.view(),
                        model: p.matrix(t),
                        base: p.color,
                        surface: SHADING,
                        texture: None,
                        tint: [1.0, 1.0, 1.0],
                    });
                    tris += self.tris_per_model;
                }
            }
            Pipeline::Batched => {
                for b in &self.blocks {
                    items.push(Item {
                        mesh: b.view(),
                        model: b.matrix(t),
                        base: b.color,
                        surface: SHADING,
                        texture: None,
                        tint: [1.0, 1.0, 1.0],
                    });
                    tris += b.triangles();
                }
            }
            Pipeline::Lod => {
                if env::flag("GEOM23_CASE_DEBUG", false) && self.t < 0.05 {
                    let errs: Vec<f32> = (0..self.lods.levels().len())
                        .map(|i| self.lods.error_of(i))
                        .collect();
                    eprintln!(
                        "dbg lod: 层 {} · 面 {:?} · 误差 {:?} · focal {:.0}",
                        self.lods.levels().len(),
                        self.lods.triangles(),
                        errs,
                        rh as f32 / (2.0 * (fov * 0.5).tan()).max(1e-3)
                    );
                }
                // 选档判据整段归 `visibility::lod_pick`：遍历、三档分布、面数累计都在库里，
                // 案例只拿 (实例号, 档号) 去配网格。口径（哪一档算进哪一格、取不到档时怎么兜）
                // 只有一份，横向读数才对得上。
                let boxes: Vec<(u32, Aabb3)> = self
                    .places
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (i as u32, p.aabb(t, &self.local)))
                    .collect();
                let plan = visibility::lod_pick(
                    &boxes,
                    &self.lods,
                    eye,
                    rh as f32,
                    fov,
                    LOD_TOLERANCE_PX,
                    self.tris_per_model,
                );
                lod_count = plan.levels;
                for &(i, level) in &plan.picks {
                    let p = &self.places[i as usize];
                    items.push(Item {
                        mesh: self.lods.level(level).unwrap_or(&self.base).view(),
                        model: p.matrix(t),
                        base: p.color,
                        surface: SHADING,
                        texture: None,
                        tint: [1.0, 1.0, 1.0],
                    });
                }
                tris += plan.tris;
            }
            Pipeline::Cull => {
                // 实例级视锥 + 面数预算，两段判据归 `visibility::frustum_budget`。
                // 喂的是本帧（动画后）的世界盒，不是静止盒；`frustum_culled` 与 `budget_cut`
                // 由库里分开记，合并成一个「剔除」数就再没有诊断价值。
                let boxes: Vec<(u32, Aabb3)> = self
                    .places
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (i as u32, p.aabb(t, &self.local)))
                    .collect();
                let plan =
                    visibility::frustum_budget(&boxes, &frustum, eye, self.tris_per_model, CULL_BUDGET_TRIS);
                frustum_culled = plan.frustum_culled;
                budget_cut = plan.budget_cut;
                for &i in &plan.visible {
                    let p = &self.places[i as usize];
                    items.push(Item {
                        mesh: self.base.view(),
                        model: p.matrix(t),
                        base: p.color,
                        surface: SHADING,
                        texture: None,
                        tint: [1.0, 1.0, 1.0],
                    });
                }
                tris += plan.tris;
            }
            Pipeline::Meshlet => {
                // 簇只对首个模型生效（其余整份提交作对照）：同几何的簇可见性相同，
                // 乘上实例数就会把提交次数抬到「簇 × 实例」，这本身就是要展示的结论。
                for (pi, p) in self.places.iter().enumerate() {
                    let model = p.matrix(t);
                    if pi > 0 || self.clusters.is_empty() {
                        items.push(Item {
                            mesh: self.base.view(),
                            model,
                            base: p.color,
                            surface: SHADING,
                            texture: None,
                            tint: [1.0, 1.0, 1.0],
                        });
                        tris += self.tris_per_model;
                        continue;
                    }
                    // 簇级判据（锥背向 → 视锥 → 零面）归 `ClusterPlan::push`：
                    // 每簇返回「可见吗」，分项与面数由库里累加，循环留在案例（可见后要配它自己的网格提交）。
                    let mut cplan = visibility::ClusterPlan::new();
                    for (ci, c) in self.clusters.iter().enumerate() {
                        // 4056 个簇的循环是 meshlet 最可疑的耗时点：开 trace 时每 512 个打一行，
                        // 卡在这一段就能看到「簇 3584/4056」之后再没有下一行。
                        if tracing() && ci % 512 == 0 {
                            trace(format!(
                                "  meshlet 簇 {}/{} · 已提交 {} · 本簇 {} 面",
                                ci,
                                self.clusters.len(),
                                items.len(),
                                c.mesh.triangle_count()
                            ));
                        }
                        if !cplan.push(ci as u32, &c.meshlet, &model, eye, &frustum) {
                            continue;
                        }
                        // 簇提交 = 簇自己那份小网格（≤ 64 顶点）：执行层按条摊平时，
                        // 每条只搬这 64 个顶点，不再把整份 25 万顶点表复制一遍。
                        items.push(Item {
                            mesh: c.mesh.view(),
                            model,
                            base: p.color,
                            surface: SHADING,
                            texture: None,
                            tint: [1.0, 1.0, 1.0],
                        });
                    }
                    cone_culled += cplan.cone_culled;
                    frustum_culled += cplan.frustum_culled;
                    tris += cplan.tris;
                }
            }
            Pipeline::Stream => {
                // 字节预算换入整段归 `visibility::resident`：排序、累计字节、「加之前判」都在库里。
                // 注意这与 cull 的**面数**预算不是一回事：那边装不下是「少画几个」，
                // 这边装不下是「远的降成代理」——两个口径必须分开读。
                let centers: Vec<Vec3> = self.places.iter().map(|p| p.center).collect();
                let plan = visibility::resident(&centers, eye, self.model_bytes(), STREAM_BUDGET_BYTES);
                let proxy = self.lods.level(self.lods.levels().len().saturating_sub(1));
                resident = plan.resident;
                resident_mb = plan.resident_mb();
                for (&i, &full) in plan.order.iter().zip(plan.full.iter()) {
                    let p = &self.places[i as usize];
                    let (mesh, mesh_tris) = if full {
                        (self.base.view(), self.tris_per_model)
                    } else {
                        let m = proxy.unwrap_or(&self.base);
                        (m.view(), m.triangle_count() as u64)
                    };
                    items.push(Item {
                        mesh,
                        model: p.matrix(t),
                        base: p.color,
                        surface: SHADING,
                        texture: None,
                        tint: [1.0, 1.0, 1.0],
                    });
                    tris += mesh_tris;
                }
            }
        }
        // 诊断开关（默认关，`GEOM23_CASE_DEPTH_TINT=1`）：按「到相机距离」给基色去饱和——
        // 近的留原色、远的褪成灰。六条管线共用这一段，所以哪条管线（含 GPU 两档）的深度
        // 比较反了，都会立刻暴露成「灰球盖住彩球」。判据见 `00_doc/00_必读/03_geom23 USD 规范.md §27`。
        if env::flag("GEOM23_CASE_DEPTH_TINT", false) && !items.is_empty() {
            let d_of = |m: &Mat4| {
                let c = m.cols[3];
                (Vec3::new(c[0], c[1], c[2]) - eye).length()
            };
            let (mut near, mut far) = (f32::INFINITY, 0.0f32);
            for it in &items {
                let d = d_of(&it.model);
                near = near.min(d);
                far = far.max(d);
            }
            let span = (far - near).max(1e-3);
            for it in items.iter_mut() {
                let u = ((d_of(&it.model) - near) / span).clamp(0.0, 1.0);
                let b = it.base;
                // 灰阶带一点亮度（0.15 + 0.55·lum）：纯黑会把球和背景分开这件事也一起藏起来。
                let lum = (0.299 * b.r as f32 + 0.587 * b.g as f32 + 0.114 * b.b as f32) / 255.0;
                let g = (0.15 + 0.55 * lum).clamp(0.0, 1.0);
                let (gr, gg, gb) = ((g * 255.0) as u8, (g * 255.0) as u8, (g * 255.0) as u8);
                let mix = |x: u8, y: u8| (x as f32 * (1.0 - u) + y as f32 * u) as u8;
                it.base = Color::rgb(mix(b.r, gr), mix(b.g, gg), mix(b.b, gb));
            }
        }
        let pick_ms = tp0.elapsed().as_secs_f32() * 1000.0;
        drop(sc_pick);

        // USD规范要求：环境照明来自灯表里的 `DomeLight`（§10.4），不再有场景级 ambient 标量。
        let env = [geom23_render::light::Light::Dome(
            geom23_render::light::Dome::new(geom23_core::math::Color::WHITE, 0.35),
        )];
        let plan = Plan {
            cam: &cam,
            render: self.viewport,
            view: None,
            viewport: self.viewport,
            items: &items,
            sky: geom23_demo_light::Lighting::new().frame().atmosphere,
            sky_tint: None,
            skylight: true,
            lights: &env,
            cull: None,
            handles: None,
            handles_on_top: false,
        };
        trace(format!(
            "  draw：组好 {} 条提交（选块 {:.2} ms），进 view.draw",
            items.len(),
            pick_ms
        ));
        let sc_draw = geom23_core::profile::scope::scope("cases.draw");
        let painted = self.view.draw(frame, &plan);
        drop(sc_draw);
        trace(format!(
            "  draw：view.draw 返回 painted={painted}，视口自报 {:.1} ms",
            self.view.ms
        ));
        self.submitted = items.len();
        self.tris_submitted = tris;
        self.frustum_culled = frustum_culled;
        self.cone_culled = cone_culled;
        self.budget_cut = budget_cut;
        self.lod_count = lod_count;
        self.resident = resident;
        self.resident_mb = resident_mb;
        // ╚══ 接入点⑥ 结束 ════════════════════════════════════════════════════════╝
        // 改动这一块 = 改全库口径：直接改 `3d::visibility`（不是改案例）
        // 案例侧只许「算世界盒 / 调判据 / 配 Item」，判定分支不属于这里
        // 新增案例照 `demo_geometry_pipeline` 的同名框抄一遍，编号保持一致
        // 自查：开框与闭框必须成对出现（只留一半 = 违规）
        // 分项账在终端也打一份：面板要在窗口里才看得见，批量跑（`GEOM23_FRAMES`）时
        // 只剩终端——而「读数必须能在终端读到」是出表格的前提。
        // 各分项**分列**，不合并成「剔除 N」：合并之后就分不清是视锥剔的还是预算截的。
        if tracing() {
            trace(format!(
                "  分项：提交 {} 条 · {} 面 · 视锥剔 {} · 预算截 {} · 锥剔 {} · LOD {:?} · 驻留 {} ({:.1} MB)",
                items.len(),
                tris,
                frustum_culled,
                budget_cut,
                cone_culled,
                lod_count,
                resident,
                resident_mb
            ));
        }
        if painted {
            return;
        }
        let (out, ow, oh) = {
            let target = self.view.target();
            (target.pixels(), target.width(), target.height())
        };
        frame.present_bgra(out, ow, oh);
    }

    /// 单模型几何字节数：按**真实顶点布局**算，不写死数字。
    ///
    /// 原来这里写的是 `16 B/顶点`，而 `Vertex3D` 是 48 字节（位置 + 法线 + UV + 切线），
    /// 字节账差三倍——stream 的「常驻 80 / 代理 120」因此是错的（真实约 45 / 155）。
    /// 正确归口是 `Mesh::byte_size()`（跟着布局走），本案例先直接引用 `Vertex3D::SIZE_BYTES`。
    fn model_bytes(&self) -> u64 {
        // 顶点 48 B + 索引 4 B 的口径归 `Mesh::byte_size`（toolkit）：原来本文件自己乘一遍
        // `SIZE_BYTES`，一旦顶点布局加了字段，这里就会静默算少。
        self.base.byte_size().max(1)
    }

    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.panel_p.hit(x, y) || self.panel_s.hit(x, y)
    }

    fn pump(&mut self, frame: &Frame<'_>) -> bool {
        let (_, h_pt) = frame.size();
        let nav = !env::flag("GEOM23_CASE_NONAV", false);
        let mut close = false;
        for ev in frame.events() {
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
                    self.dragging = *state == KeyState::Pressed && !self.ui_hit(*x_pt, *y_pt);
                }
                Event::Mouse(MouseEvent::Moved {
                    delta_x,
                    delta_y,
                    x_pt,
                    y_pt,
                    ..
                }) => {
                    self.cursor = (*x_pt, *y_pt);
                    // 拖动一旦成立就**不再逐帧复查** `ui_hit`。
                    //
                    // 原来这里是 `self.dragging && !self.ui_hit(...)`，症状是「换了执行链之后
                    // 鼠标再也推不动镜头」：`ui_hit` 的第三个来源 `overlay.blocks` 判的是
                    // **上一帧真正画出来的层矩形**，而面板里执行链那几行带悬停提示
                    // （`Kind::hint()`），鼠标一停就弹出跟随光标的提示框——框在光标下面，
                    // 于是这一帧 `blocks(光标) == true`，`dragging` 被按掉，相机死住。
                    // 后端无关，所以 CPU 与 GLES 都一样坏，Vulkan 只是碰巧没停在提示上。
                    //
                    // 门只在**按下那一刻**判一次（上面 Button 分支），拖动过程中 UI 再长出来
                    // 也不该把已经开始的这一下手夺走；真要让给 UI，松手再按即可。
                    if self.dragging {
                        self.rig.rotate(*delta_x, *delta_y, h_pt);
                    }
                }
                Event::Mouse(MouseEvent::Wheel { dy, lines, .. }) => {
                    if !self.ui_hit(self.cursor.0, self.cursor.1) {
                        self.rig.zoom_by(if *lines { (*dy * -0.12).exp() } else { (*dy / 120.0 * -0.12).exp() });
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
                }) => self.rig = case_rig(),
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
                }) => self.paused = !self.paused,
                Event::Key(KeyEvent {
                    key,
                    state: KeyState::Pressed,
                    ..
                }) => {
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
        self.view.resize((px.0.max(1), px.1.max(1)));
    }

    /// 参数面板：执行链（CPU / GPU）+ 模型数量 + 每模型面数 + 重建。
    ///
    /// 执行链放在最上面：它会改变「绘制」那一栏的数量级（CPU 百万面约 200 ms，GPU 1–5 ms），
    /// 读任何分项之前先确认自己在哪条链上，是这份面板唯一必须遵守的读法。
    fn param_spec(&self) -> geom23_demo_ui::PanelSpec {
        use geom23_demo_ui::{Choice, PanelSpec, Row, Section};
        let mut spec = PanelSpec::new("案例参数");
        spec = spec.push(
            Section::new("执行链")
                .row(Row::Choices {
                    key: KIND_KEY.to_owned(),
                    // 条目、选中态、标签全部从 `KINDS` 这张表长出来：加一档只改表，不改面板。
                    // 标签就是 `KINDS` 里那一个词（CPU / Vulkan / GLES），**不拼序号、不拼前缀**：
                    // 三个词并列时，多一个字都得让人多读半秒；键位提示放在下面 note 里。
                    items: KINDS
                        .iter()
                        .map(|k| Choice::new(k.1, k.2.to_owned(), self.view.kind() == k.0))
                        .collect(),
                    cols: KINDS.len(),
                })
                .row(Row::note(kind_note(self.view.kind()))),
        );
        spec = spec.push(
            Section::new("规模")
                .row(Row::TextField {
                    key: "cases.models".to_owned(),
                    label: "模型数量".to_owned(),
                    text: self.in_models.clone(),
                    hint: Some("1 – 200,000".to_owned()),
                })
                .row(Row::TextField {
                    key: "cases.tris".to_owned(),
                    label: "每模型面数".to_owned(),
                    text: self.in_tris.clone(),
                    hint: Some("8 – 2,000,000；按球面网格量化".to_owned()),
                })
                .row(Row::button("cases.apply", "重建（按新参数重烘）", false))
                .row(Row::note(format!(
                    "实际 {} 面/模型 · 总 {} 面 · 预烘 {:.0} ms",
                    self.tris_per_model,
                    self.tris_per_model * self.params.models as u64,
                    self.build_ms
                ))),
        );
        spec = spec.push(
            Section::new("管线")
                .row(Row::note(format!(
                    "{} · {}",
                    self.pipeline.id(),
                    self.pipeline.label()
                )))
                .row(Row::note(match self.pipeline {
                    Pipeline::Batched => "合批把件级动画换成块级动画（这是合批的定义）".to_owned(),
                    Pipeline::Meshlet => "簇只对首个模型生效，其余整份提交作对照".to_owned(),
                    Pipeline::Stream => format!(
                        "字节预算 {:.0} MB · 超预算的换最粗档代理",
                        STREAM_BUDGET_BYTES as f64 / (1024.0 * 1024.0)
                    ),
                    _ => "每个模型独立位移 / 旋转 / 缩放（模型矩阵，顶点不动）".to_owned(),
                })),
        );
        spec
    }

    /// 读数面板：分项，一个口径一行，禁止合并成「剔除 N」。
    /// 读数面板：**整扇都是 `demo_ui::Perf`**，案例只填数、不排版。
    ///
    /// 填法照 `demo_perf` 这张唯一范例：`Perf::new(renderer, driver)` →
    /// `.counts()` / `.frame_load()` / `.render_load()` → `.extra()` 放案例自己的分项 →
    /// `.keys()` 放快捷键 → `.spec(frame)`。耗时、中位、p99、卡顿、FPS、内存**全部**来自
    /// `frame.telemetry()` 与 `view.ms`（视口自报），案例里不再自己开 `Instant` 算平均数。
    ///
    /// `extra` 只放三类东西，且都不是「性能统计」：
    /// ① 身份（哪条几何管线）；② 决策输出（提交单元 / 提交面数 / 各管线的剔除分项）；
    /// ③ 场景状态（视口尺寸、动画时间）。这些数在 SDK 里没有对应字段，是这条管线的产出。
    fn perf_spec(&mut self, frame: &Frame<'_>) -> geom23_demo_ui::PanelSpec {
        use geom23_demo_ui::perf;
        let (rw, rh) = self.viewport;
        let models = self.params.models;
        let total = self.tris_per_model * models as u64;
        // 渲染器 / 驱动两行一律走 `perf` 的归一函数：名字只许这几种，案例侧不拼字符串。
        let driver = perf::driver(self.view.kind() != Kind::Cpu, Some(self.view.kind().label()));
        let summary = self.frame_stats.summary();
        let frame_load = perf::FrameLoad {
            median_ms: summary.p50.as_secs_f32() * 1000.0,
            p99_ms: summary.p99.as_secs_f32() * 1000.0,
            stutters: self.frame_stats.stutter_count() as u32,
        };
        let mut extra = vec![
            format!("几何管线：{}", self.pipeline.label()),
            format!("提交单元：{} · 提交面数：{}", self.submitted, self.tris_submitted),
        ];
        match self.pipeline {
            Pipeline::Instanced => extra.push("一模型一提交：提交数 = 模型数".to_owned()),
            Pipeline::Batched => extra.push(format!(
                "块：{} · 块内合计 {} 个模型（均摊 {:.1}）",
                self.blocks.len(),
                self.blocks.iter().map(|b| b.instances).sum::<usize>(),
                models as f32 / self.blocks.len().max(1) as f32
            )),
            Pipeline::Lod => extra.push(format!(
                "LOD 0/1/2：{}/{}/{} · 档面数 {:?}",
                self.lod_count[0], self.lod_count[1], self.lod_count[2], self.lod_tris
            )),
            Pipeline::Cull => extra.push(format!(
                "剔除分项：视锥 {} · 预算截断 {} · 保留 {}",
                self.frustum_culled, self.budget_cut, self.submitted
            )),
            Pipeline::Meshlet => extra.push(format!(
                "簇：{} · 背面锥剔 {} · 视锥剔 {} · 保留 {}",
                self.clusters.len(),
                self.cone_culled,
                self.frustum_culled,
                self.submitted
            )),
            Pipeline::Stream => extra.push(format!(
                "常驻：{} 个 · {:.1} MB（预算 {:.0} MB）· 代理 {} 个",
                self.resident,
                self.resident_mb,
                STREAM_BUDGET_BYTES as f64 / (1024.0 * 1024.0),
                models.saturating_sub(self.resident)
            )),
        }
        extra.push(format!(
            "视口：{rw}×{rh} · 视口自报 {:.2} ms",
            self.view.ms
        ));
        extra.push(format!(
            "动画：t={:.1}s · {}",
            self.t,
            if self.paused { "已暂停" } else { "运行中" }
        ));
        let keys = vec![
            "快捷键：1 / 2 / 3 CPU / Vulkan / GLES".to_owned(),
            "快捷键：W 换显示模式 · 空格 暂停 · 拖动转视角 · 滚轮推拉".to_owned(),
            "快捷键：F1 收 / 放面板 · Home 复位 · Esc 退出".to_owned(),
        ];
        perf::Perf::new(perf::RASTER, driver)
            .aa("关闭")
            // `counts` 的三个数就是「当前模型数量 / 当前总面数 / 渲染总面数」：
            // 总面数不剔除（场景里有多少），渲染面数取本帧真实提交量。
            .counts(models, total, self.tris_submitted)
            .lights(0)
            .frame_load(frame_load)
            .render_load(perf::RenderLoad::default())
            .extra(extra)
            .keys(keys)
            .spec(frame)
    }

    fn apply(&mut self, acts: &[geom23_demo_ui::Action]) {
        for act in acts {
            match act {
                geom23_demo_ui::Action::Text { key, text } if key == "cases.models" => {
                    self.in_models = text.clone();
                }
                geom23_demo_ui::Action::Text { key, text } if key == "cases.tris" => {
                    self.in_tris = text.clone();
                }
                geom23_demo_ui::Action::Click { key } if key == "cases.apply" => {
                    let models = parse_count(&self.in_models)
                        .unwrap_or(self.params.models)
                        .clamp(1, 200_000);
                    let tris = parse_count(&self.in_tris)
                        .unwrap_or(self.params.tris)
                        .clamp(8, 2_000_000);
                    self.in_models = models.to_string();
                    self.in_tris = tris.to_string();
                    self.rebuild(models, tris);
                }
                // 面板上的执行链开关：与键盘 1/2/3 走同一个入口 `set_kind`，
                // 决策结果不变，只换执行层——这正是「一份决策、两套执行」的那一刀。
                geom23_demo_ui::Action::Pick { key, index } if key == KIND_KEY => {
                    if let Some(kind) = kind_of_index(*index) {
                        self.view.set_kind(kind);
                    }
                }
                _ => {}
            }
        }
    }
}

impl App for Cases {
    fn start(&mut self) -> Result<()> {
        trace("start：窗口与渲染后端已就绪，开始第一帧");
        self.banner();
        println!(
            "{}：拖动转视角 · 滚轮推拉 · W 换显示模式 · 1/2/3 换执行链 · 空格暂停 · Esc 退出",
            self.pipeline.label()
        );
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        self.frames += 1;
        let t_all = Instant::now();
        if self.pump(frame) {
            frame.request_close();
            return Ok(());
        }
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().clamp(0.0, 0.1);
        self.last = now;
        if !self.paused && !still() {
            // 时间走案例自己的累加器（`Playback` 只负责帧号 ↔ 秒的刻度，不在这里用）。
            self.t += dt;
            let _ = self.play.advance(dt);
        }
        self.draw(frame);
        let t_draw_done = t_all.elapsed().as_secs_f64() * 1000.0;
        self.ui(frame);
        // 每帧一行（前 5 帧全打、之后每 30 帧）：卡在第几帧、卡在哪一段，一眼能对出来。
        if tracing() && (self.frames <= 5 || self.frames % 30 == 0) {
            trace(format!(
                "frame {} 完：到 draw 结束 {:.1} ms · 整帧 {:.1} ms",
                self.frames,
                t_draw_done,
                t_all.elapsed().as_secs_f64() * 1000.0
            ));
        }
        if env::flag("GEOM23_PROFILE", false) && self.frames % 30 == 0 {
            println!(
                "frame {}: {} · 提交 {} · 面 {} · 视锥剔 {} · 锥剔 {} · 预算截 {} · LOD {}/{}/{} · 绘制 {:.1} ms（视口自报）",
                self.frames,
                self.pipeline.id(),
                self.submitted,
                self.tris_submitted,
                self.frustum_culled,
                self.cone_culled,
                self.budget_cut,
                self.lod_count[0],
                self.lod_count[1],
                self.lod_count[2],
                self.view.ms
            );
            let win = if self.frames <= 30 { self.frames } else { 30 } as u32;
            if let Some(line) = crate::report::profile_line(win) {
                println!("{line}");
                crate::report::reset_profile();
            }
        }
        // 滑窗喂「本帧回调耗时」：`Perf` 的中位 / p99 / 卡顿都读这一份（§7.1 口径），
        // 案例不另起一套时钟，也不再自己判断「多少次算卡顿」。
        self.frame_stats
            .push(std::time::Duration::from_secs_f64(t_all.elapsed().as_secs_f64()));
        Ok(())
    }
}

impl Cases {
    fn ui(&mut self, frame: &mut Frame<'_>) {
        let mut no_acts: Vec<geom23_demo_ui::Action> = Vec::new();
        let mut acts: Vec<geom23_demo_ui::Action> = Vec::new();
        let mut typing = false;
        let p_spec = self.param_spec();
        let s_spec = self.perf_spec(frame);
        // 事件必须先喂给覆盖层，`run` 只负责画。
        //
        // 漏了这一行的表现很难猜：面板照样显示、`blocks()` 照样把鼠标挡在相机外面，
        // 但 egui 从来没收到按下 → 按钮点不动、输入框选不上、执行链切不了。
        // 与 `lib.rs:827` 的大案例同口径（一帧五步：先喂事件，再排版，最后贴层）。
        self.overlay.feed(frame);
        {
            let Self {
                overlay,
                panel_p,
                panel_s,
                ..
            } = self;
            overlay.run(frame, |root| {
                let mut slots = [
                    geom23_demo_ui::Slot {
                        panel: panel_p,
                        spec: &p_spec,
                        actions: &mut acts,
                    },
                    geom23_demo_ui::Slot {
                        panel: panel_s,
                        spec: &s_spec,
                        actions: &mut no_acts,
                    },
                ];
                geom23_demo_ui::draw_panels(root, &mut slots);
                typing = root.wants_keyboard();
            });
        }
        self.apply(&acts);
        self.typing = typing;
        let regions: Vec<geom23_demo_ui::PanelRect> = [
            (!self.panel_p.minimized).then(|| self.panel_p.rect()),
            (!self.panel_s.minimized).then(|| self.panel_s.rect()),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.overlay.present(frame, regions.iter().copied());
        if self.view.gpu_painted() {
            frame.set_present_regions(&self.overlay.regions(&regions));
        }
    }
}

/// 按面数生成一个球面网格，返回（网格, 实际面数）。
///
/// 面数真公式见 `SphereCounts`：`2·segments·(rings−1)`（中间 `rings−2` 圈各两个三角，
/// 两极各 `segments` 个扇形）。这里**搜一遍**（`segments` 3..512，`rings` 取邻域三点），
/// 取离目标最近的组合：早前用 `sqrt(tris/2)` 再除回去，1000 面会落到 992 上，账对不上。
/// 按面数造一份模型网格。
///
/// 反解分段这一步原来是本文件自己写的（两个嵌套循环搜 segments/rings），
/// 已上提为 `SphereDesc::nearest_triangles`（toolkit）——②③⑤ 三类极限负载都要「给面数来网格」，
/// 留着六份拷贝迟早漂成六个口径。这里只剩一句调用 + 回填真实面数。
fn mesh_of_tris(tris: usize) -> (Mesh, u64) {
    let desc = SphereDesc::nearest_triangles(tris.max(8));
    let counts = desc.counts();
    (desc.generate(), counts.triangles as u64)
}

/// 空间格键：交给 `geom::spatial::grid_key`（每轴 4 bit）。
///
/// 案例的格子尺度是非均匀的：XY 用 `SPREAD*0.5`、Z 用 `HEIGHT*0.25`——
/// 竖直方向分布范围只有 `0..HEIGHT`，用同一个边长会把整场压进两三层格子。
/// 格键公式本身与主案例那份一模一样，所以只传不同的 `cell`，不再各写一份 floor/clamp。
fn cell_key(p: Vec3) -> u32 {
    grid_key(
        p,
        Vec3::new(SPREAD * 0.5, SPREAD * 0.5, HEIGHT * 0.25),
        spatial::BITS_4,
        Vec3::new(-SPREAD, -SPREAD, 0.0),
    )
}

/// 六案例的开场机位：贴着实例云俯看。
///
/// 距离 13 m、默认垂直视场 60°（`DEFAULT_FOV_Y`）：13·tan30° ≈ 7.5 m 的垂直半高，
/// 而场景 ±10 m / 0..8 m，所以**四周确实有实例落在视锥外**。早前开到 26 m，
/// 半高 15 m 把整场都装进视锥，`视锥剔` 一路是 0，看着像剔除坏了。
///
/// 名字带 `case_`：主案例 `scene.rs` 里也有一个 `opening_rig`（50 万立方体那套，距离 30 m），
/// 两者参数不同、不能合并，同名会让人以为改一处就够了。
fn case_rig() -> OrbitController {
    // `GEOM23_CASE_DIST`：初始机位距离（默认 13 m）。存在的理由只有一个——复现「用户把镜头
    // 拉到最近」的那一眼。默认 13 m 时球直径约 80 px，缺陷是看不见的；拉到下限 3 m 才现形。
    let dist = std::env::var("GEOM23_CASE_DIST")
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(13.0);
    OrbitController::from_angles(
        Vec3::new(0.0, 0.0, 3.5),
        dist,
        0.9,
        0.42,
        OrbitLimits::new(1.4, dist.min(3.0), 120.0),
    )
}

/// 读数口径开关：`GEOM23_CASE_STILL=1` 冻结每模型的缓慢动画（t 不推进）。
///
/// 为什么要有：动画是「一定范围内缓慢位移/旋转/缩放」，几十帧后整场的远近分布就会变，
/// 于是 `视锥剔 / 预算截 / LOD 0-1-2` 全是会漂的数——不同时间跑的两次对不上，读数就不可比。
/// 演示时默认动；**出表格统一 `STILL=1` 取 t=0 那一帧的姿态**，这样别人复跑能对上同一个数。
fn still() -> bool {
    env::flag("GEOM23_CASE_STILL", false)
}

/// 开窗入口：六个 bin 各调一次。
pub fn run(pipeline: Pipeline) {
    // panic 钩子只有一份：`report::install_panic_hook`。这里原来是内联复制的一份，
    // 两处各改各的就会「主案例能打行号、六案例打不出来」——重复实现一律删掉，只留调用。
    crate::report::install_panic_hook();
    trace(format!("run 进入 · {}", pipeline.id()));
    crate::report::enable_profile();
    let max_frames: u32 = env::num::<u32>("GEOM23_FRAMES").unwrap_or(0);
    let (win_w, win_h) = std::env::var("GEOM23_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
        })
        .filter(|(w, h)| *w >= 320 && *h >= 240)
        .unwrap_or((1280, 800));
    let config = EngineConfig::new(
        &format!("geom23 — 六管线小案例 · {}", pipeline.title()),
        win_w,
        win_h,
    )
    .with_view(Path::Viewport3d)
    .with_max_frames(max_frames)
    .with_present_mode(present_from_env());
    match runner::run(config, Cases::new(pipeline)) {
        Ok(()) => trace("runner 正常返回（帧数到点或用户关窗）"),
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

    #[test]
    fn count_input_parses_commas_and_spaces() {
        assert_eq!(parse_count("1,000"), Some(1000));
        assert_eq!(parse_count(" 2 000 "), Some(2000));
        assert_eq!(parse_count(""), None);
        assert_eq!(parse_count("abc"), None);
        // 0 是「解析成功、值就是 0」；该不该要由调用方定（env 与面板两处都 `clamp(1, …)`，
        // 即输入 0 会落到 1 而不是静默保留 0）。这条断言是复用 `lib::parse_count` 之后的口径。
        assert_eq!(parse_count("0"), Some(0));
    }

    #[test]
    fn defaults_are_one_million_triangles() {
        for p in [
            Pipeline::Instanced,
            Pipeline::Batched,
            Pipeline::Lod,
            Pipeline::Cull,
            Pipeline::Meshlet,
            Pipeline::Stream,
        ] {
            let (m, t) = p.defaults();
            assert_eq!(m * t, 1_000_000, "{} 默认总量必须是 100 万面", p.id());
        }
    }

    #[test]
    fn sphere_mesh_matches_requested_order() {
        let (mesh, tris) = mesh_of_tris(10_000);
        assert_eq!(mesh.triangle_count() as u64, tris);
        // 量化误差不超过一档经线：请求 1 万面，实际应落在 0.5–2 万之间。
        assert!((5_000..=20_000).contains(&tris), "实际 {tris} 面");
    }
}










