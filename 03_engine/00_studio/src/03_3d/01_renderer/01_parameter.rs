// 代码风格鸿蒙化
// USD 未涉及：渲染端口（输入一律由 USD Prim / 舞台 Model 折算，本层不持真值）
//! 是什么：渲染器**唯一参数配置表**（迁自 V2 `03_product/renderer/raytrace/parameter.rs`）——
//! 面板可调项（默认值 / 范围 / 分组）与执行链性能、采样精度、降噪等全部可调参数都集中在这里。
//! 怎么用：要调渲染行为只改本文件。面板行由 [`ROWS`] 驱动，CPU 执行链直接读本文件的常量；
//! 用户可调的采样语义经 [`Params`] 折成 V3 契约 `PathTraceSettings`（`geom23_soft::params::PathParams`）。
//! 边界：V2 的 GPU 内核（Vulkan / GLES / SPIR-V / compute / 交换链）已迁入 SDK `geom23_gpu`，
//! 引擎侧 Vulkan / GLES 链尚未接原生执行体（当前 CPU 基线等价兜底）；接线时必须
//! 与本文件逐常量同义（V3 `01_设计方案.md`「渲染规格」硬口径：CPU 基线与 GPU 内核复制同一组式子）。
//!
//! # V3 接通状态（与 V2 表的差别，改值前先看这里）
//!
//! | 参数 | V2 | V3（`geom23_soft` 基线） |
//! | --- | --- | --- |
//! | `bounces` / `rr_start` / `rr_min` / `rr_max` / `spp` / `target_rounds` | 面板可调 | **已接通** → `PathTraceSettings::{max_depth, russian_roulette_start, rr_min, rr_max, samples_per_pixel}` + 累积轮数 |
//! | `#rounds` / `#rays` / `#covered` | 只读诊断 | **已接通**（渲染器回填到 3D 面板） |
//! | `diffuse_max` / `specular_max` / `light_samples` / `shadow_taps` / `firefly` / `clip` / `mis` / `nee` / `diffuse_on` / `specular_on` | 面板可调 | **已接通** → 契约同名段 → `geom23_soft::path`（迁自 V2：分瓣上限与开关、多灯光采样、软影 taps、firefly 裁剪、三路 MIS 权、NEE 开关；`clip` 按 V2 同语义只作诊断留档不参与终止） |
//! | `smooth_normal` | 面板可调 | **已接通** → `PathTraceSettings::smooth_normal`（开 = 顶点/材质法线，关 = 几何面法线） |
//! | `aperture` / `focus_dist` / `shutter` | 面板可调 | **已接通** → `PathTraceSettings::{aperture, focus_dist, shutter}`；前两项在相机射线做薄透镜景深，`shutter` 按 V2 同语义贯穿全链保留接口 |
//! | 执行链常量（`CPU_BUDGET_MS` / `PREVIEW_DIVISOR` / `CPU_THREADS_MAX` …） | CPU / GPU 各链读 | **已接通**：CPU 渐进累积调度按这些常量跑（`05_raytrace/`） |
//! | BVH 构建常量（`BVH_LEAF_MAX` / `BVH_MAX_DEPTH` / `BVH_SAH_BINS` / `BVH_ORDERED`） | CPU 求交结构 | **已接通**：`bvh_opts()` → `compile_scene_with_bvh` → `geom23_math::bvh::Bvh::build`（SAH + 有序遍历） |
//! | 精度常量（`HIT_TMIN` / `ROUGHNESS_MIN` …） | CPU 与 GPU 内核同读 | `HIT_TMIN` 已接通（→ `t_min`）；其余是 SDK 内部口径，保留成表供 GPU 链同源 |

use geom23_contracts::render::PathTraceSettings;
use geom23_soft::denoise::DenoiseParams;
use geom23_soft::params::PathParams;

// ═══════════════════════════════════════════════════════════════════════════
// 一、面板参数默认值（改这里即改面板初值与 [`Params::default`]）
// ═══════════════════════════════════════════════════════════════════════════

/// 弹射上限（路径最大深度）默认值。范围 `1..=16`；越大越完整，也越慢。**已接通**。
pub const DEFAULT_BOUNCES: u32 = 8;
/// 漫反射弹射上限默认值。范围 `0..=8`；`0` = 不走漫反射续径。**已接通**。
pub const DEFAULT_DIFFUSE_MAX: u32 = 8;
/// 镜面（含清漆/透射）弹射上限默认值。范围 `0..=16`；`0` = 不走镜面续径。**已接通**。
pub const DEFAULT_SPECULAR_MAX: u32 = 8;
/// 每个着色点的显式灯光采样数默认值。范围 `1..=16`；越大直接光越干净。**已接通**。
pub const DEFAULT_LIGHT_SAMPLES: u32 = 4;
/// 软影 taps 默认值。范围 `1..=16`；每个灯光采样的阴影抖动次数。**已接通**。
pub const DEFAULT_SHADOW_TAPS: u32 = 4;
/// 轮盘赌（RR）起始深度默认值。范围 `0..=8`；`0` = 关闭轮盘赌。**已接通**。
pub const DEFAULT_RR_START: u32 = 3;
/// RR 存活率下限默认值。范围 `0.01..=0.5`；小权重路径最少保留的比例。**已接通**。
pub const DEFAULT_RR_MIN: f32 = 0.05;
/// RR 存活率上限默认值。范围 `0.5..=1.0`；大权重路径最高保留比例。**已接通**。
pub const DEFAULT_RR_MAX: f32 = 0.95;
/// firefly 抑制上限默认值。范围 `0..=32`；`0` = 关闭。只裁 BSDF 续径的高亮尖峰。**已接通**。
pub const DEFAULT_FIREFLY: f32 = 8.0;
/// 贡献裁剪阈值默认值。范围 `0..=1`；按 V2 同语义仅作诊断留档，不参与路径终止。**已接通**。
pub const DEFAULT_CLIP: f32 = 0.0;
/// 是否开启 MIS（多重重要性采样）。**已接通**。
pub const DEFAULT_MIS: bool = true;
/// 是否开启显式光源采样（NEE）。**已接通**。
pub const DEFAULT_NEE: bool = true;
/// 是否走漫反射支路。**已接通**。
pub const DEFAULT_DIFFUSE_ON: bool = true;
/// 是否走镜面支路。**已接通**。
pub const DEFAULT_SPECULAR_ON: bool = true;
/// 是否使用平滑法线（顶点点插值/材质法线；关闭则用几何面法线）。**已接通**。
pub const DEFAULT_SMOOTH_NORMAL: bool = true;
/// 景深光圈半径默认值（世界单位）。范围 `0..=0.3`；`0` = 针孔相机。**已接通**。
pub const DEFAULT_APERTURE: f32 = 0.0;
/// 景深对焦距离默认值（米）。范围 `1..=30`。**已接通**。
pub const DEFAULT_FOCUS_DIST: f32 = 5.0;
/// 快门时间默认值。范围 `0..=1`；`0` = 关闭（与 V2 同语义：贯穿全链保留接口）。**已接通**。
pub const DEFAULT_SHUTTER: f32 = 0.0;
/// 每轮每像素样本数默认值。范围 `SPP_MIN..=SPP_MAX`；
/// 一轮内追 `spp` 个样本取均值，总样本 = `spp × 已完成轮数`。**已接通**（→ `PathTraceSettings::samples_per_pixel`）。
pub const DEFAULT_SPP: u32 = 4;
/// 迭代（目标轮数）默认值。范围 `1..=4096`；面板默认 1024 轮（渐进累积：没到目标就一帧帧往上叠）。
/// **已接通**（CPU 累积器目标轮数）。
pub const DEFAULT_TARGET_ROUNDS: u32 = 1024;

/// 目标轮数下限（允许的最小值）。
pub const TARGET_ROUNDS_MIN: u32 = 1;
/// 目标轮数上限（防止累积缓冲无限跑）。
pub const TARGET_ROUNDS_MAX: u32 = 4096;
/// 每轮样本数下限。
pub const SPP_MIN: u32 = 1;
/// 每轮样本数上限。
pub const SPP_MAX: u32 = 16;

/// 首帧出图（`.shot(..)`）所需的最低累计样本数（每像素）。停下后累积到该值就落第一张终稿 PNG，
/// 之后仍继续往上叠（直到 `target_rounds`）。
pub const DEFAULT_SHOT_SAMPLES: u32 = 16;

/// 参数行 `(key, 标签, 默认, min, max, 单位, 只读)`。
pub type Row = (
    &'static str,
    &'static str,
    f32,
    f32,
    f32,
    &'static str,
    bool,
);

/// 布尔开关转面板浮点值：`true -> 1.0`、`false -> 0.0`。
const fn on_off(enabled: bool) -> f32 {
    if enabled {
        1.0
    } else {
        0.0
    }
}

/// 面板参数表：顺序 = 面板显示顺序；前两个字段是 `(key, 中文标签)`。
///
/// 改默认值请优先改上面的 `DEFAULT_*` 常量；改范围/单位直接改本表对应行。
pub const ROWS: &[Row] = &[
    // ── S0.弹射与路径（9 项）────────────────────────────────────────────────
    (
        "bounces",
        "弹射上限",
        DEFAULT_BOUNCES as f32,
        1.0,
        16.0,
        "",
        false,
    ),
    (
        "diffuse_max",
        "漫反射上限",
        DEFAULT_DIFFUSE_MAX as f32,
        0.0,
        8.0,
        "",
        false,
    ),
    (
        "specular_max",
        "镜面上限",
        DEFAULT_SPECULAR_MAX as f32,
        0.0,
        16.0,
        "",
        false,
    ),
    (
        "light_samples",
        "灯光采样",
        DEFAULT_LIGHT_SAMPLES as f32,
        1.0,
        16.0,
        "",
        false,
    ),
    (
        "shadow_taps",
        "软影 taps",
        DEFAULT_SHADOW_TAPS as f32,
        1.0,
        16.0,
        "",
        false,
    ),
    (
        "rr_start",
        "轮盘赌起点",
        DEFAULT_RR_START as f32,
        0.0,
        8.0,
        "",
        false,
    ),
    ("rr_min", "RR 下限", DEFAULT_RR_MIN, 0.01, 0.5, "", false),
    ("rr_max", "RR 上限", DEFAULT_RR_MAX, 0.5, 1.0, "", false),
    ("firefly", "火焰抑制", DEFAULT_FIREFLY, 0.0, 32.0, "", false),
    // ── S1.采样（4 项）──────────────────────────────────────────────────────
    ("clip", "贡献裁剪", DEFAULT_CLIP, 0.0, 1.0, "", false),
    ("mis", "MIS", on_off(DEFAULT_MIS), 0.0, 1.0, "开关", false),
    (
        "nee",
        "显式光源采样",
        on_off(DEFAULT_NEE),
        0.0,
        1.0,
        "开关",
        false,
    ),
    (
        "diffuse_on",
        "漫反射",
        on_off(DEFAULT_DIFFUSE_ON),
        0.0,
        1.0,
        "开关",
        false,
    ),
    // ── S2.法线与相机（4 项）────────────────────────────────────────────────
    (
        "specular_on",
        "镜面",
        on_off(DEFAULT_SPECULAR_ON),
        0.0,
        1.0,
        "开关",
        false,
    ),
    (
        "smooth_normal",
        "平滑法线",
        on_off(DEFAULT_SMOOTH_NORMAL),
        0.0,
        1.0,
        "开关",
        false,
    ),
    ("aperture", "光圈", DEFAULT_APERTURE, 0.0, 0.3, "", false),
    (
        "focus_dist",
        "对焦距离",
        DEFAULT_FOCUS_DIST,
        1.0,
        30.0,
        "m",
        false,
    ),
    // ── S3.累积（3 项）──────────────────────────────────────────────────────
    ("shutter", "快门", DEFAULT_SHUTTER, 0.0, 1.0, "", false),
    (
        "spp",
        "每轮样本",
        DEFAULT_SPP as f32,
        SPP_MIN as f32,
        SPP_MAX as f32,
        "",
        false,
    ),
    (
        "target_rounds",
        "迭代次数",
        DEFAULT_TARGET_ROUNDS as f32,
        TARGET_ROUNDS_MIN as f32,
        TARGET_ROUNDS_MAX as f32,
        "",
        false,
    ),
    // ── 99.诊断读数（3 项，只读，由渲染器回填）──────────────────────────────
    ("#rounds", "已完成迭代", 0.0, 0.0, 0.0, "只读", true),
    ("#rays", "累计射线", 0.0, 0.0, 0.0, "只读", true),
    ("#covered", "覆盖像素", 0.0, 0.0, 0.0, "只读", true),
];

/// 参数分组 `(组名, 组内行数)`；组内行数之和必须等于 [`ROWS`] 的长度。
pub const GROUPS: &[(&str, usize)] = &[
    ("S0.弹射与路径", 9),
    ("S1.采样", 4),
    ("S2.法线与相机", 4),
    ("S3.累积", 3),
    ("99.诊断读数", 3),
];

/// V3 基线（`geom23_soft`）真正接通的参数行（`ROWS` 的 key 子集）。
///
/// 其余行留在表里是为了与 V2 面板同形、并给 GPU 内核 / SDK 反补后的同一份配置用；
/// 3D 面板只把接通项显示为可调（见 `03_3d/01_renderer/04_rows.rs`）。
pub const WIRED_KEYS: &[&str] = &[
    "bounces",
    "diffuse_max",
    "specular_max",
    "light_samples",
    "shadow_taps",
    "rr_start",
    "rr_min",
    "rr_max",
    "firefly",
    "clip",
    "mis",
    "nee",
    "diffuse_on",
    "specular_on",
    "smooth_normal",
    "aperture",
    "focus_dist",
    "shutter",
    "spp",
    "target_rounds",
    "#rounds",
    "#rays",
    "#covered",
];

/// 该参数行在 V3 是否已接通（`WIRED_KEYS` 查表；诊断行算已接通）。
#[must_use]
pub fn is_wired(key: &str) -> bool {
    WIRED_KEYS.contains(&key)
}

// ═══════════════════════════════════════════════════════════════════════════
// 二、执行链性能与调度参数（CPU 渐进累积链读；GPU 链落地后同源读）
// ═══════════════════════════════════════════════════════════════════════════

/// 每帧路径追踪切片预算（毫秒）：默认 2 ms（有限预算下每帧只切一片、约 4 行，其余帧耗留给合成 / 编码 / 上屏，
/// 整帧 <= 10 ms）；可用环境变量 `GEOM23_RT_BUDGET_MS` 覆盖（正有限数才生效）。
pub const CPU_BUDGET_MS: f32 = 2.0;
/// 路径追踪每帧切片行数上限：默认 4 行（每行一条线程，单行约 1.8–2 ms）；用较少线程把单帧
/// 光追耗时框在 ~2 ms，给合成 / 编码 / 上屏留足余量，保证整帧稳定 <= 10 ms。
/// 进度按样本层逐行推进，不影响出图质量。
pub const ROWS_PER_SLICE: u32 = 4;
/// 交互（拖动相机）时把画幅按该倍数缩小做铺底预览（V2 同值 4）；松手后回全画幅从零累积。
/// 设 `1` = 交互也用全画幅（每帧至少 1 轮）。
pub const PREVIEW_DIVISOR: u32 = 4;
/// 交互预览时每像素样本数（V2 `INTERACTIVE_SPP` 同值 1）。
pub const INTERACTIVE_SPP: u32 = 1;
/// CPU 累积/解析默认最多使用的线程数（`GEOM23_RT_THREADS` 可覆盖，硬上限见下）。
pub const CPU_THREADS_MAX: usize = 32;
/// CPU 工作线程硬上限（环境变量夹取上限）。
pub const CPU_THREADS_HARD_MAX: usize = 64;
/// 分带高度（行）：一条带是一次并行切片单位（透传给 `PathParams::band_rows`）。
/// 取 4 行让 16 核也能摊匀（960×600 画幅 = 150 条带）。
pub const CPU_BAND_ROWS: u32 = 4;
/// GPU 档（Vulkan 支持切片时）每帧派发的像素数。`32 * 1024 ≈ 20 ms`；越小单帧越轻、收敛越慢。
/// （GPU 链未迁入 V3，常量保留给后端同源读取）
pub const GPU_SLICE_PIXELS: usize = 32 * 1024;
/// 1/4 预览超过像素上限时的兜底缩小倍数（退到 1/8）。（V3 暂未启用兜底）
pub const PREVIEW_FALLBACK_DIVISOR: usize = 8;
/// 铺底预览允许的最大像素数；超过就退到 [`PREVIEW_FALLBACK_DIVISOR`]。（V3 暂未启用兜底）
pub const PREVIEW_MAX_PIXELS: usize = 200_000;
/// CPU 累积器的交错格边长（像素）：`x % 8` / `y % 8` 分桶，打散同帧相邻像素。（V3 累积按整轮分层，保留给 GPU 链）
pub const ACCUM_GROUP: usize = 8;
/// CPU 累积器的环带数（按画面中心半径分圈，中心/主体先算）。（V3 暂未启用环带）
pub const ACCUM_RINGS: usize = 8;
/// CPU 累积器每个并行任务处理的像素数；越小切分越细、原子开销略增。（V3 按行带切分）
pub const ACCUM_CHUNK: usize = 32;
/// 解析阶段启用多线程的最小像素数；小画幅单线程更省线程派发开销。
pub const RESOLVE_PARALLEL_MIN_PIXELS: usize = 65_536;
/// 编码阶段最多使用的线程数。
pub const ENCODE_THREADS_MAX: usize = 8;
/// 编码阶段单线程阈值：总像素少于 `宽 × 该行数` 时走单线程。
pub const ENCODE_ROW_THRESHOLD: usize = 32;
/// GPU 内核后台编译（warming）期间，三角形数不超过该值才用 CPU 顶替出图；超过只出天空占位帧。
pub const WARMING_FALLBACK_MAX_TRIANGLES: u64 = 200_000;

/// 每帧累积预算（毫秒）：取 [`CPU_BUDGET_MS`]，可用环境变量 `GEOM23_RT_BUDGET_MS` 覆盖（正有限数才生效）。
///（预算按样本层行片粒度执行：默认 2 ms 只做 1 片，超预算也会至少做 1 片再停。）
#[must_use]
pub fn cpu_budget_ms() -> f64 {
    std::env::var("GEOM23_RT_BUDGET_MS")
        .ok()
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(f64::from(CPU_BUDGET_MS))
}

/// CPU 工作线程数：默认 `可用核数` 夹到 [`CPU_THREADS_MAX`]，`GEOM23_RT_THREADS` 可覆盖（夹到
/// `1..=[`CPU_THREADS_HARD_MAX`]`）。
#[must_use]
pub fn worker_threads() -> usize {
    if let Some(value) = std::env::var("GEOM23_RT_THREADS")
        .ok()
        .and_then(|text| text.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
    {
        return value.min(CPU_THREADS_HARD_MAX);
    }
    std::thread::available_parallelism()
        .map(|count| count.get().min(CPU_THREADS_MAX))
        .unwrap_or(1)
}

// ═══════════════════════════════════════════════════════════════════════════
// 三、降噪参数
// ═══════════════════════════════════════════════════════════════════════════

/// 默认降噪器类型：`"none"` = 直通（不降噪，默认）；`"bilateral"` = 内置双边滤波（`geom23_soft::denoise`）。
pub const DEFAULT_DENOISER: &str = "none";
/// 双边降噪邻域半径（像素）；`0` 不合法（`geom23_soft::denoise` 要求 `>= 1`）。
pub const DEFAULT_DENOISE_RADIUS: u32 = 1;
/// 双边降噪颜色相对阈值（越大越平滑，越小越保边）。
pub const DEFAULT_DENOISE_SIGMA: f32 = 0.25;
/// 双边降噪空间标准差（像素；`geom23_soft::denoise` 口径）。
pub const DEFAULT_DENOISE_SIGMA_SPATIAL: f32 = 1.0;
/// 双边降噪迭代次数（`1` = 一次遍历）。
pub const DEFAULT_DENOISE_ITERATIONS: u32 = 1;

/// 按本文件配置构造 V3 降噪参数（契约 `DenoiseSettings` 口径，供 `geom23_soft::denoise::denoise`）。
#[must_use]
pub fn denoise_params(denoiser: &str) -> Option<DenoiseParams> {
    match denoiser {
        "bilateral" | "双边" => Some(
            DenoiseParams::default()
                .with_radius(DEFAULT_DENOISE_RADIUS)
                .with_sigma_spatial(f64::from(DEFAULT_DENOISE_SIGMA_SPATIAL))
                .with_sigma_color(f64::from(DEFAULT_DENOISE_SIGMA))
                .with_iterations(DEFAULT_DENOISE_ITERATIONS),
        ),
        _ => None,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 四、采样精度、环境光与材质参数
// ═══════════════════════════════════════════════════════════════════════════

/// 光追贴图采样级别（贴图边长，像素，正方形）：CPU / Vulkan / GLES 三档共用同一档。
///
/// 含义：每张通道贴图先双线性重采样到「该值 × 该值」，再用同一套双线性 + repeat
/// 口径采样；CPU 与 GPU 读的是同一份重采样结果，不再出现 GPU 单独压到 192² 的模糊。
/// 建议 256 / 512 / 768 / 1024；越大越清晰，显存与首次上传开销也越高。
pub const TEXTURE_SAMPLE_SIZE: usize = 1024;
/// 光追贴图采样边长下限。
pub const TEXTURE_SAMPLE_SIZE_MIN: usize = 16;
/// 光追贴图采样边长上限（GLES 附加表高度与显存约束）。
pub const TEXTURE_SAMPLE_SIZE_MAX: usize = 1024;

/// 次级射线起点偏移（与求交 `t_min` 同量级，避免自相交）。
pub const RAY_EPS: f32 = 1.0e-4;
/// 主射线求交最近距离 `t_min`。**已接通**（→ `PathTraceSettings::t_min`）。
pub const HIT_TMIN: f32 = 1.0e-4;
/// 主射线 / 环境遮挡射线求交最远距离 `t_max`。（`geom23_soft` 内部口径）
pub const HIT_TMAX: f32 = 1.0e4;
/// 软影方向抖动幅度（面积光近似，→ `geom23_soft::path` 的 `SHADOW_DIR_JITTER` 同值）。**已接通**。
pub const SHADOW_DIR_JITTER: f32 = 0.01;
/// 阴影射线 `t_max` 相对光源距离的回退量，避免阴影射线打中灯本身。
pub const SHADOW_TMAX_MARGIN: f32 = 1.0e-3;
/// 环境光 NEE 贡献上限（防止极端 pdf 把单样本权重放大）。
pub const ENV_CONTRIB_MAX: f32 = 1.0e3;
/// 环境光 NEE 的 pdf 下限（防除零）。
pub const ENV_PDF_MIN: f32 = 1.0e-4;
/// Depth 调试视图的深度归一化尺度（`t / 该值` 夹到 `0..=1`）。
pub const DEPTH_VIEW_SCALE: f32 = 20.0;
/// 材质粗糙度物理下限（GGX 在 `r → 0` 处退化；USD roughness 会被夹到该值）。
pub const ROUGHNESS_MIN: f32 = 0.04;
/// 环境（Dome）漫反射权重默认值（无 USD 输入时）。
pub const DEFAULT_ENV_DIFFUSE_WEIGHT: f32 = 1.0;
/// 环境（Dome）镜面权重默认值（无 USD 输入时）。
pub const DEFAULT_ENV_SPECULAR_WEIGHT: f32 = 1.0;

// ═══════════════════════════════════════════════════════════════════════════
// 五、CPU BVH 构建参数（**已接通**：→ `bvh_opts()` → `TraceScene::new_with_bvh` → `geom23_math::bvh::Bvh::build`）
// ═══════════════════════════════════════════════════════════════════════════

/// CPU BVH 叶子最大图元数；越小树越深、求交越快。
pub const BVH_LEAF_MAX: usize = 4;
/// CPU BVH 最大深度。
pub const BVH_MAX_DEPTH: u32 = 32;
/// CPU SAH 构建的桶数；越大构建越慢、质量越高。
pub const BVH_SAH_BINS: usize = 16;
/// CPU BVH 是否启用有序（ordered）遍历：按子盒入口距离决定先走哪个，查询更快。
pub const BVH_ORDERED: bool = true;

/// 把本节的 `BVH_*` 常量折成共享数学内核的 BVH 构建选项（SAH 分桶 + 有序遍历）。
/// 改这里即改路径追踪场景的 BVH 构建，不在调用点另写一份 `Opts::default()`。
#[must_use]
pub fn bvh_opts() -> geom23_math::bvh::Opts {
    geom23_math::bvh::Opts {
        leaf: BVH_LEAF_MAX,
        max_depth: BVH_MAX_DEPTH,
        ordered: BVH_ORDERED,
        build: geom23_math::bvh::Build::Sah { bins: BVH_SAH_BINS },
    }
}

/// 光栅执行链的 BVH 选项：逐帧动画会重建场景，用构建最快的 LBVH（Morton 排序一次建树），
/// 阴影射线仍走同一 BVH `any` 早退；路径追踪继续用 SAH 质量优先的 [`bvh_opts`]。
#[must_use]
pub fn raster_bvh_opts() -> geom23_math::bvh::Opts {
    geom23_math::bvh::Opts {
        leaf: BVH_LEAF_MAX,
        max_depth: BVH_MAX_DEPTH,
        ordered: BVH_ORDERED,
        build: geom23_math::bvh::Build::Lbvh,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 六、V3 参数值对象：把「接通项」折成 SDK 契约参数
// ═══════════════════════════════════════════════════════════════════════════

/// 渲染器参数值对象：初值全部取自上面的 `DEFAULT_*`（与面板 `ROWS` 同源）。
///
/// 全部采样项都经 [`Params::path_params`] 折成 V3 契约 `PathTraceSettings` + `geom23_soft::PathParams`；
/// 每项只在对应字段维护一份真值，不在调用点另存一份。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// 弹射上限（→ `PathTraceSettings::max_depth`）。
    pub bounces: u32,
    /// 轮盘赌起始深度（→ `PathTraceSettings::russian_roulette_start`）。
    pub rr_start: u32,
    /// 每轮每像素样本数（→ `PathTraceSettings::samples_per_pixel`）。
    pub spp: u32,
    /// 累积目标轮数（渐进累积的终点）。
    pub target_rounds: u32,
    /// 采样种子基（每轮用 `seed + 轮号`，同种子同图）。
    pub seed: u64,
    /// 首帧出图所需累计样本数（每像素）。
    pub shot_samples: u32,
    /// 降噪器类型（`"none"` / `"bilateral"`，见 [`DEFAULT_DENOISER`]）。
    pub denoiser: &'static str,
    /// 漫反射弹射上限（→ `PathTraceSettings::diffuse_max`）。
    pub diffuse_max: u32,
    /// 镜面弹射上限（→ `PathTraceSettings::specular_max`）。
    pub specular_max: u32,
    /// 显式灯光采样数（→ `PathTraceSettings::light_samples`）。
    pub light_samples: u32,
    /// 软影 taps（→ `PathTraceSettings::shadow_taps`）。
    pub shadow_taps: u32,
    /// RR 存活率下限（→ `PathTraceSettings::rr_min`）。
    pub rr_min: f32,
    /// RR 存活率上限（→ `PathTraceSettings::rr_max`）。
    pub rr_max: f32,
    /// firefly 抑制上限（→ `PathTraceSettings::firefly`）。
    pub firefly: f32,
    /// 贡献裁剪阈值（→ `PathTraceSettings::clip`；按 V2 语义诊断留档）。
    pub clip: f32,
    /// MIS 开关（→ `PathTraceSettings::mis`）。
    pub mis: bool,
    /// NEE 开关（→ `PathTraceSettings::nee`）。
    pub nee: bool,
    /// 漫反射支路开关（→ `PathTraceSettings::diffuse_on`）。
    pub diffuse_on: bool,
    /// 镜面支路开关（→ `PathTraceSettings::specular_on`）。
    pub specular_on: bool,
    /// 平滑法线开关（→ `PathTraceSettings::smooth_normal`）。
    pub smooth_normal: bool,
    /// 光圈半径（→ `PathTraceSettings::aperture`）。
    pub aperture: f32,
    /// 对焦距离（→ `PathTraceSettings::focus_dist`）。
    pub focus_dist: f32,
    /// 快门时间（→ `PathTraceSettings::shutter`）。
    pub shutter: f32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            bounces: DEFAULT_BOUNCES,
            rr_start: DEFAULT_RR_START,
            spp: DEFAULT_SPP,
            target_rounds: DEFAULT_TARGET_ROUNDS,
            seed: 0,
            shot_samples: DEFAULT_SHOT_SAMPLES,
            denoiser: DEFAULT_DENOISER,
            diffuse_max: DEFAULT_DIFFUSE_MAX,
            specular_max: DEFAULT_SPECULAR_MAX,
            light_samples: DEFAULT_LIGHT_SAMPLES,
            shadow_taps: DEFAULT_SHADOW_TAPS,
            rr_min: DEFAULT_RR_MIN,
            rr_max: DEFAULT_RR_MAX,
            firefly: DEFAULT_FIREFLY,
            clip: DEFAULT_CLIP,
            mis: DEFAULT_MIS,
            nee: DEFAULT_NEE,
            diffuse_on: DEFAULT_DIFFUSE_ON,
            specular_on: DEFAULT_SPECULAR_ON,
            smooth_normal: DEFAULT_SMOOTH_NORMAL,
            aperture: DEFAULT_APERTURE,
            focus_dist: DEFAULT_FOCUS_DIST,
            shutter: DEFAULT_SHUTTER,
        }
    }
}

impl Params {
    /// 改弹射上限（夹到 `1..=16`）。
    #[must_use]
    pub const fn with_bounces(mut self, bounces: u32) -> Self {
        self.bounces = if bounces < 1 {
            1
        } else if bounces > 16 {
            16
        } else {
            bounces
        };
        self
    }

    /// 改轮盘赌起始深度（夹到 `0..=8`）。
    #[must_use]
    pub const fn with_rr_start(mut self, rr_start: u32) -> Self {
        self.rr_start = if rr_start > 8 { 8 } else { rr_start };
        self
    }

    /// 改每轮每像素样本数（夹到 `SPP_MIN..=SPP_MAX`）。
    #[must_use]
    pub const fn with_spp(mut self, spp: u32) -> Self {
        self.spp = if spp < SPP_MIN {
            SPP_MIN
        } else if spp > SPP_MAX {
            SPP_MAX
        } else {
            spp
        };
        self
    }

    /// 改目标轮数（夹到 `TARGET_ROUNDS_MIN..=TARGET_ROUNDS_MAX`）。
    #[must_use]
    pub const fn with_target_rounds(mut self, target_rounds: u32) -> Self {
        self.target_rounds = if target_rounds < TARGET_ROUNDS_MIN {
            TARGET_ROUNDS_MIN
        } else if target_rounds > TARGET_ROUNDS_MAX {
            TARGET_ROUNDS_MAX
        } else {
            target_rounds
        };
        self
    }

    /// 改采样种子基。
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// 改降噪器（`"none"` / `"bilateral"`）。
    #[must_use]
    pub const fn with_denoiser(mut self, denoiser: &'static str) -> Self {
        self.denoiser = denoiser;
        self
    }

    /// 第 `round` 轮（从 0 起）的每像素样本数。
    #[must_use]
    pub const fn round_samples(&self, interactive: bool) -> u32 {
        if interactive {
            INTERACTIVE_SPP
        } else {
            self.spp
        }
    }

    /// 折成 V3 契约采样设置（唯一真值在 `geom23_contracts::render::PathTraceSettings`）。
    #[must_use]
    pub fn trace_settings(&self, samples_per_pixel: u32, seed: u64) -> PathTraceSettings {
        PathTraceSettings {
            samples_per_pixel,
            max_depth: self.bounces,
            diffuse_max: self.diffuse_max,
            specular_max: self.specular_max,
            light_samples: self.light_samples,
            shadow_taps: self.shadow_taps,
            t_min: f64::from(HIT_TMIN),
            russian_roulette_start: self.rr_start,
            rr_min: self.rr_min,
            rr_max: self.rr_max,
            firefly: self.firefly,
            clip: self.clip,
            mis: self.mis,
            nee: self.nee,
            diffuse_on: self.diffuse_on,
            specular_on: self.specular_on,
            smooth_normal: self.smooth_normal,
            aperture: self.aperture,
            focus_dist: self.focus_dist,
            shutter: self.shutter,
            seed,
        }
    }

    /// 折成 `geom23_soft::params::PathParams`（契约设置 + CPU 行带调度）。
    #[must_use]
    pub fn path_params(&self, samples_per_pixel: u32, seed: u64) -> PathParams {
        PathParams::from(self.trace_settings(samples_per_pixel, seed))
            .with_band_rows(CPU_BAND_ROWS)
            .with_threads(worker_threads())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_cover_the_whole_rows_table() {
        let total: usize = GROUPS.iter().map(|(_, count)| *count).sum();
        assert_eq!(total, ROWS.len(), "分组行数之和必须等于 ROWS 长度");
    }

    #[test]
    fn wired_keys_exist_in_rows_and_diagnostics_are_readonly() {
        for key in WIRED_KEYS {
            let row = ROWS.iter().find(|row| row.0 == *key).expect("接通项在表里");
            if key.starts_with('#') {
                assert!(row.6, "诊断行 {key} 必须只读");
            } else {
                assert!(!row.6, "参数行 {key} 不应只读");
            }
        }
        assert!(is_wired("bounces"));
        assert!(is_wired("aperture"));
        assert!(is_wired("shutter"));
        assert!(!WIRED_KEYS.is_empty());
    }

    #[test]
    fn every_editable_row_is_wired_in_v3() {
        for row in ROWS {
            if row.6 {
                continue;
            }
            assert!(is_wired(row.0), "参数行 {} 必须已接通", row.0);
        }
    }

    #[test]
    fn defaults_fold_into_contract_settings() {
        let params = Params::default();
        let trace = params.trace_settings(DEFAULT_SPP, 7);
        assert_eq!(trace.samples_per_pixel, DEFAULT_SPP);
        assert_eq!(trace.max_depth, DEFAULT_BOUNCES);
        assert_eq!(trace.russian_roulette_start, DEFAULT_RR_START);
        assert_eq!(trace.seed, 7);
        assert!((trace.t_min - f64::from(HIT_TMIN)).abs() < 1e-15);
        let path = params.path_params(DEFAULT_SPP, 0);
        assert_eq!(path.band_rows, CPU_BAND_ROWS);
        assert_eq!(path.worker_count(), worker_threads());
        assert_eq!(trace.diffuse_max, DEFAULT_DIFFUSE_MAX);
        assert_eq!(trace.specular_max, DEFAULT_SPECULAR_MAX);
        assert_eq!(trace.light_samples, DEFAULT_LIGHT_SAMPLES);
        assert_eq!(trace.shadow_taps, DEFAULT_SHADOW_TAPS);
        assert_eq!(trace.rr_min, DEFAULT_RR_MIN);
        assert_eq!(trace.rr_max, DEFAULT_RR_MAX);
        assert_eq!(trace.firefly, DEFAULT_FIREFLY);
        assert_eq!(trace.clip, DEFAULT_CLIP);
        assert_eq!(trace.mis, DEFAULT_MIS);
        assert_eq!(trace.nee, DEFAULT_NEE);
        assert_eq!(trace.diffuse_on, DEFAULT_DIFFUSE_ON);
        assert_eq!(trace.specular_on, DEFAULT_SPECULAR_ON);
        assert_eq!(trace.smooth_normal, DEFAULT_SMOOTH_NORMAL);
        assert_eq!(trace.aperture, DEFAULT_APERTURE);
        assert_eq!(trace.focus_dist, DEFAULT_FOCUS_DIST);
        assert_eq!(trace.shutter, DEFAULT_SHUTTER);
        assert_eq!(path.diffuse_max(), DEFAULT_DIFFUSE_MAX);
        assert_eq!(path.aperture(), DEFAULT_APERTURE);
    }

    #[test]
    fn invalid_rows_shows_their_defaults() {
        for row in ROWS {
            let (key, _, default, min, max, _, _) = *row;
            if key.starts_with('#') {
                continue;
            }
            assert!(
                default >= min && default <= max,
                "{key} 默认值 {default} 不在范围 {min}..={max}"
            );
        }
    }

    #[test]
    fn builders_clamp_to_panel_ranges() {
        let params = Params::default()
            .with_bounces(0)
            .with_bounces(99)
            .with_spp(0)
            .with_target_rounds(99_999)
            .with_rr_start(99);
        assert_eq!(params.bounces, 16);
        assert_eq!(params.spp, SPP_MIN);
        assert_eq!(params.target_rounds, TARGET_ROUNDS_MAX);
        assert_eq!(params.rr_start, 8);
        assert_eq!(params.round_samples(true), INTERACTIVE_SPP);
        assert_eq!(params.round_samples(false), SPP_MIN);
    }

    #[test]
    fn denoiser_lookup_follows_default_name() {
        assert!(denoise_params(DEFAULT_DENOISER).is_none(), "默认直通不降噪");
        let bilateral = denoise_params("bilateral").expect("双边降噪可用");
        assert_eq!(bilateral.radius(), DEFAULT_DENOISE_RADIUS);
        assert_eq!(bilateral.iterations(), DEFAULT_DENOISE_ITERATIONS);
    }

    #[test]
    fn bvh_opts_follow_the_parameter_table() {
        let opts = bvh_opts();
        assert_eq!(opts.leaf, BVH_LEAF_MAX);
        assert_eq!(opts.max_depth, BVH_MAX_DEPTH);
        assert_eq!(opts.ordered, BVH_ORDERED);
        assert_eq!(
            opts.build,
            geom23_math::bvh::Build::Sah { bins: BVH_SAH_BINS }
        );
        assert_eq!(opts, geom23_math::bvh::Opts::default(), "缺省同源");
    }
}
