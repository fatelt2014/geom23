// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**材质球阵（可旋转视窗 + 面板）**——搬出渲染器 crate 的那个案例（原 `demo_render/example`）：
//!   十二种质感摆在一张地台上，左键拖动绕球阵转、滚轮拉近推远，`1/2/3` 切 CPU / Vulkan / GLES
//!   三条执行链，面板里把案例旋钮摊开（光照、采样、地面与显示），改一个数就重开一轮累积。
//! 参数和返回：`run()` 是入口（解析命令行 → 开窗 → 跑消息循环）；产物只有一件事：窗口里那张图。
//!   球表、场景、机位默认值在下方 `balls` 模块；面板的每一行由 `Host` 交给
//!   `geom23_pipeline::panel`，渲染器的参数表在各自的 `params.rs`（`bind::keys()` 能列全）。
//! 一般用法：
//!   cargo run --release -p geom23-render-case
//!   release\geom23-render-case.exe
//! 操作：左键拖动 = 旋转、滚轮 = 远近、`1/2/3` = CPU/Vulkan/GLES、`R` = 复位机位、
//!   `F1` = 收放面板、`S` = 存一张 BMP、`Esc` = 退出。
//!
//! 为什么是「开窗 + 沿行累积」而不是「跑一帧写文件」：这个案例要回答的问题是「同一个
//! `brdf.rs` 出来的十二种质感长什么样」，而**质感只有在动起来时才看得出**——镜面球的反射
//! 什么时候扫过邻球、玻璃的折射什么时候把地台翻过来，静止一张图只能靠猜。
//!
//! 为什么 CPU 档拖动时降分辨率、GPU 档不降：CPU 档一帧 2200×1440×1 spp 要几百毫秒，拖不动，
//! 所以拖动期间每隔 `stride` 行追一行、按块铺满（看一眼「转到哪儿了」够用），松手后从第 0 轮
//! 重新累积——每一轮给每像素加一个样本，`round` 就是这一轮的序号（种子只来自像素号与轮次，
//! 见 `12` 第三编 §四），所以**中途停下也不浪费**，画面只是更噪一点，不会花掉。GPU 档一次算完整幅，
//! 拖动时直接换机位重算，手感与光栅一致。
//!
//! 为什么案例住 `tools/`、不在渲染器 crate 里：渲染器是**货架**（到处登记、被所有案例复用），
//! 案例是**一个消费者**。两者住一起时，`cargo test -p geom23-pipeline` 会把球阵、贴图生成器、
//! 窗口壳一起编译，`assets/` 也容易被当成渲染器的家当。搬开后渲染器只剩「渲染器代码 + 参数 +
//! 接入面」三件（`plugin.rs` / `params.rs` / `bind.rs`），本 crate 只保留这个案例自己的东西。

fn main() {
    run();
}
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use geom23_core::error::Result;
use geom23_core::math::{Color, Mat4, Rgba};
use geom23_core::time::FrameStats;
use geom23_engine::app::{App, Frame};
use geom23_engine::config::EngineConfig;
use geom23_engine::renderer::pass::{
    Body, Class, Input, Kind as EngineKind, Out, Param, Renderer as _, Target,
};
use geom23_platform::event::key::{KeyState, PhysicalKey};
use geom23_platform::event::mouse::{MouseButton, MouseEvent};
use geom23_platform::event::Event;
use geom23_platform::window::NativeHandle;
use geom23_render::gpu::GpuApi;
use geom23_render::light::{Light, Distant};
use geom23_render::pipeline::{SurfaceParams, ViewportRenderer};
use geom23_render::sky::SkyGradient;
use geom23_render::soft::SoftRenderer;
use geom23_render::{Camera, GpuViewport, ImageKernel};

use geom23_pipeline::panel::{self, Dim, Host, Opt};
use geom23_pipeline::raster::Raster;
use geom23_pipeline::raytrace_v2::plugin::RaytraceV2;
use geom23_pipeline::viewport::{BuiltinViewport, Item, Kind as ViewKind, Mode as ViewMode, Plan as ViewPlan};
use geom23_demo_ui::perf;
use geom23_demo_ui::{Action, Overlay, Panel, PanelSpec, Row, Section, Slot};

mod textures;

const TITLE: &str = "材质球阵 · 拖动旋转";

const USAGE: &str = "用法: geom23-pipeline [--renderer viewport|raster|rt] [--spp 目标轮数] [--bounces 弹射次数] [--chain cpu|vk|gles]

开窗案例：左键拖动旋转、滚轮远近、1/2/3/4 切渲染器（视口 / 光栅化 / 光追 / 光追-V2）、
7/8/9 切执行链（CPU / Vulkan / GLES，只有光追认）、R 复位、F1 面板、S 存图、Esc 退出。
--renderer 开局用哪台渲染器（默认 rt 光线追踪）
--spp      开局的目标轮数（128..4096，面板同一滑条可改，默认 256；光追与光追-V2 共用）
--bounces  开局的弹射上限（面板里可改，默认 4；只对光追有效）
--chain    开局执行链（默认 cpu；只对光追有效）
--vp-kind  内置视口那台的执行链（cpu / vulkan / gles）
--vp-mode  内置视口那台的模式（lit / tex / wire）
--raster-class 光栅化那台的大类键（map / lightmap / none）

环境变量 GEOM23_DEMO_SEQ=\"bench=raster;chain=vk;bench=rt\" 可按帧脚本化点按钮（走面板同一条 pick），
每步往 stderr 打一行；GEOM23_DEMO_ARGS=1 开局把解析到的档位打一行。";

/// 每帧留给 CPU 追踪的时间：60 Hz 下一帧 16.7 ms，留 4 ms 给贴屏与面板。
const FRAME_BUDGET: Duration = Duration::from_millis(12);

/// 面板默认高度（pt）：窗口默认 720 pt 高，上下各留 14 pt，再减去两块面板的间距。
///
/// 为什么要显式给高度：`Panel::at` 的默认尺寸是 260 × 800，比本窗口还高，
/// 后端把超窗的部分顶出屏幕——上面那几行（渲染器 / 驱动 / FPS）会直接看不见。
/// 给一个**装得下**的高度，超出的行由面板自己滚动，行不会凭空消失。
const PANEL_H: f32 = 660.0;

/// 参数面板标题（也就是它的身份：`Panels` 按标题认这块板）。
const PANEL_TITLE: &str = "材质球阵";

// ══ 渲染器 ═══════════════════════════════════════════════════════════════════════
//
// 三台渲染器都画同一批球、同一块地台、同一盏太阳，区别在「怎么算」：
// - 内置视口（`viewport::BuiltinViewport`）：把球折成三角网格交给 SDK 视口，软光栅逐像素着色；
// - 光栅化（`raster::Raster`）：先由货架算出承接面与阴影覆盖层，再在同一个软目标上把球画上去——
//   这就是 早期案例 那一套「阴影层在下、模型在上」的顺序；
// - 光线追踪（本案例自己的渐进追踪）：解析球求交，反射 / 折射 / 球间反弹都真算，
//   代价是每秒只能出几轮样本（面板上有轮数）。
//
// 为什么不做成「三台共用一套网格」再统一着色：那三台的差异**本身就是内容**（软光栅的
// 高光是近似的、光栅化的地板阴影是贴图烘的、光追的镜子真能照出邻球），抹平了就没有案例价值。
//
// 光追只留一台：2026-12-17 起 V1（解析球 + 直接光）已整份删除，产品口径是
// 「光栅化渲染器 / 光线追踪渲染器 / 内置视口三模式」，不是「光追 V1 与 V2」。
// 这里的 `Raytrace` 就是货架上那台 `geom23_render_raytrace_v2`（完整路径追踪），键位 `rt`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bench {
    /// 内置视口渲染器（三角网格 + 软光栅 / 视口 GPU 链）。
    Viewport,
    /// 光栅化渲染器（阴影贴图 / 光照贴图 + 软光栅画模型）。
    Raster,
    /// 光线追踪渲染器（完整路径追踪 + 多弹射 + MIS + PBR 贴图，渐进累积）。
    Raytrace,
}

impl Bench {
    const ALL: [Bench; 3] = [Bench::Viewport, Bench::Raster, Bench::Raytrace];

    const fn key(self) -> &'static str {
        match self {
            Bench::Viewport => "vp",
            Bench::Raster => "raster",
            Bench::Raytrace => "rt",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Bench::Viewport => "内置视口",
            Bench::Raster => "光栅化",
            Bench::Raytrace => "光线追踪",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        // 命令行写全名（`viewport` / `raytrace`）与面板上的短名（`vp` / `rt`）都认：
        // 面板键要短，命令行要能读懂，两者不该互相当别名用错。
        match key {
            "vp" | "viewport" => Some(Bench::Viewport),
            "raster" => Some(Bench::Raster),
            "rt" | "raytrace" => Some(Bench::Raytrace),
            _ => None,
        }
    }

    /// 这一台走不走 `GpuViewport`（只有光追有 Vulkan 一条 GPU 链）。
    const fn has_chains(self) -> bool {
        matches!(self, Bench::Raytrace)
    }
}

// ══ 执行链 ═══════════════════════════════════════════════════════════════════════
//
// 光追这一台两条链：CPU 走插件内置积分器（分批累积），GPU 走 SPIR-V 整幅内核
// （逐帧换种子再平均）。两条路的像素都回到同一张 BMP 编码，所以「切链前后画面应该一样」
// 本身就是一条验收（`12` 第三编 §31）。
//
// 光追只有 CPU / Vulkan 两条链（ES 3.0 片元内核尚未写）：光追 GLES 缺口不是静默缺口，
// 登记在 `00_doc/00_必读/09_问题清单.md`，面板上也就没有这一格可点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chain {
    Cpu,
    Vulkan,
}

impl Chain {
    const ALL: [Chain; 2] = [Chain::Cpu, Chain::Vulkan];

    const fn key(self) -> &'static str {
        match self {
            Chain::Cpu => "cpu",
            Chain::Vulkan => "vk",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Chain::Cpu => "CPU",
            Chain::Vulkan => "Vulkan",
        }
    }

    const fn api(self) -> Option<GpuApi> {
        match self {
            Chain::Cpu => None,
            Chain::Vulkan => Some(GpuApi::Vulkan),
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }
}

/// 全部可调参数：一个数就是光追参数里的一项，没有「只在面板上存在」的假旋钮。
///
/// 为什么集中成一个结构体：面板写回、GPU 参数表、CPU 参数表三处必须读**同一份**值，
/// 各自复制一份就会出现「面板显示 2.4、图上却是 1.8」这类对不上的账。
#[derive(Clone, Copy, Debug)]
struct Knobs {
    /// 目标轮数（每轮每像素一个样本）：光追与光追-V2 **共用这一条**，128..4096。
    ///
    /// 为什么只有一条：面板上曾经并存「目标轮数」（V1，1..128）与「迭代次数」（V2，1..1024）两个滑条，
    /// 名字都叫「目标轮数」、拖错一个完全没反应。目标轮数是「算到哪停」，不是场景参数，
    /// 两台机器都只认这一个数。
    spp: f32,
    /// 弹射上限。
    bounces: f32,
    /// 太阳强度。
    sun_intensity: f32,
    /// 太阳仰角（度）。
    sun_elev: f32,
    /// 太阳方位（度，`+X` 起算）。
    sun_azim: f32,
    /// 太阳角直径（度，USD `DistantLight.inputs:angle`）：软影宽度由它决定。
    sun_radius: f32,
    /// 太阳采样数（软影）。
    sun_samples: f32,
    /// 环境光强度。
    ambient: f32,
    /// 天空强度（`sky = 0` 时只有环境光）。
    sky: f32,
    /// 间接光的亮度上限（firefly 夹取）。
    firefly: f32,
    /// 地台金属度。
    ground_metal: f32,
    /// 地台粗糙度。
    ground_rough: f32,
    /// 上屏曝光（只在编码前乘一次，不改追踪参数）。
    exposure: f32,
    /// 后期：抗锯齿（0 = 关，>0.5 = 开）。
    post_aa: f32,
    /// 后期：降噪。
    post_denoise: f32,
    /// 后期：曝光补偿（EV）。
    post_ev: f32,
}

impl Knobs {
    /// 开局默认值：就是离线出图那一套（太阳 48°/205°/2.4、环境光 0.30、4 次弹射）。
    fn initial() -> Self {
        Self {
            spp: 256.0,
            bounces: 4.0,
            sun_intensity: 2.4,
            sun_elev: 48.0,
            sun_azim: 205.0,
            sun_radius: 0.53,
            sun_samples: 8.0,
            ambient: 0.30,
            sky: 1.0,
            firefly: 8.0,
            ground_metal: 0.0,
            ground_rough: 0.55,
            exposure: 1.0,
            post_aa: 0.0,
            post_denoise: 0.0,
            post_ev: 0.0,
        }
    }

    /// 目标轮数（`128..4096`）：面板滑条、命令行 `--spp`、V2 插件 `target_rounds` 三处同一个数。
    fn target_spp(&self) -> usize {
        (self.spp.round() as usize).clamp(128, 4096)
    }
}

/// 目标轮数的合法区间：面板滑条与 `--spp` 共用，改这里就够（V2 插件侧的钳位同步在
/// `raytrace_v2::plugin` 的 `target_rounds` 行）。
const SPP_MIN: f32 = 128.0;
const SPP_MAX: f32 = 4096.0;

/// 案例参数表：`(键, 标签, 单位, 最小, 最大)` —— 面板与写回**共用**这一张。
const KNOBS: &[(&str, &str, &str, f32, f32)] = &[
    ("sun_intensity", "太阳强度", "", 0.0, 8.0),
    ("sun_elev", "太阳仰角", "°", 0.0, 90.0),
    ("sun_azim", "太阳方位", "°", 0.0, 360.0),
    ("sun_radius", "太阳角直径", "°", 0.1, 10.0),
    ("sun_samples", "太阳采样", "", 1.0, 16.0),
    ("ambient", "环境光", "", 0.0, 1.5),
    ("spp", "目标轮数", "", SPP_MIN, SPP_MAX),
    ("bounces", "弹射次数", "", 1.0, 8.0),
    ("firefly", "间接亮度上限", "", 0.0, 32.0),
    ("sky", "天空强度", "", 0.0, 2.0),
    ("ground_metal", "地面金属度", "", 0.0, 1.0),
    ("ground_rough", "地面粗糙度", "", 0.02, 1.0),
    ("exposure", "曝光", "", 0.1, 4.0),
    ("post_aa", "抗锯齿", "", 0.0, 1.0),
    ("post_denoise", "降噪", "", 0.0, 1.0),
    ("post_ev", "曝光补偿", "EV", -4.0, 4.0),
];

/// 面板分组：`(节标题, 行数)`，行数之和必须等于 [`KNOBS`] 的长度。
const GROUPS: &[(&str, usize)] = &[("光照", 6), ("采样", 4), ("地面与显示", 3), ("后期", 3)];

fn knob(key: &str, k: &Knobs) -> f32 {
    match key {
        "sun_intensity" => k.sun_intensity,
        "sun_elev" => k.sun_elev,
        "sun_azim" => k.sun_azim,
        "sun_radius" => k.sun_radius,
        "sun_samples" => k.sun_samples,
        "ambient" => k.ambient,
        "spp" => k.spp,
        "bounces" => k.bounces,
        "firefly" => k.firefly,
        "sky" => k.sky,
        "ground_metal" => k.ground_metal,
        "ground_rough" => k.ground_rough,
        "exposure" => k.exposure,
        "post_aa" => k.post_aa,
        "post_denoise" => k.post_denoise,
        "post_ev" => k.post_ev,
        _ => 0.0,
    }
}

fn set_knob(key: &str, v: f32, k: &mut Knobs) {
    match key {
        "sun_intensity" => k.sun_intensity = v,
        "sun_elev" => k.sun_elev = v,
        "sun_azim" => k.sun_azim = v,
        "sun_radius" => k.sun_radius = v,
        "sun_samples" => k.sun_samples = v,
        "ambient" => k.ambient = v,
        "spp" => k.spp = v,
        "bounces" => k.bounces = v,
        "firefly" => k.firefly = v,
        "sky" => k.sky = v,
        "ground_metal" => k.ground_metal = v,
        "ground_rough" => k.ground_rough = v,
        "exposure" => k.exposure = v,
        "post_aa" => k.post_aa = v,
        "post_denoise" => k.post_denoise = v,
        "post_ev" => k.post_ev = v,
        _ => {}
    }
}

/// 案例入口：开窗、跑消息循环，直到用户关窗。
pub fn run() {
    let mut knobs = Knobs::initial();
    let mut chain = Chain::Cpu;
    let mut bench = Bench::Raytrace;
    let mut vp_kind = ViewKind::Cpu;
    let mut vp_mode = ViewMode::Lit;
    let mut raster_class = String::new();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut take = |name: &str| -> String {
            match args.next() {
                Some(v) => v,
                None => {
                    eprintln!("{name} 后面少了值\n\n{USAGE}");
                    std::process::exit(2);
                }
            }
        };
        match arg.as_str() {
            "--spp" => {
                knobs.spp = parse::<f32>(&take("--spp"), "--spp").clamp(SPP_MIN, SPP_MAX)
            }
            "--bounces" => knobs.bounces = parse::<f32>(&take("--bounces"), "--bounces").max(1.0),
            "--chain" => {
                let v = take("--chain");
                match Chain::from_key(&v) {
                    Some(c) => chain = c,
                    None => {
                        eprintln!("--chain 只认 cpu / vk / gles，收到 {v}\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            "--renderer" => {
                let v = take("--renderer");
                match Bench::from_key(&v) {
                    Some(b) => bench = b,
                    None => {
                        eprintln!("--renderer 只认 viewport / raster / rt，收到 {v}\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            // 三个「除了点按钮没法到达」的开局档：面板上的按钮与这些参数**写的是同一份值**，
            // 起手就落在按钮能到的地方（复现问题、截对比图都靠它，不用真去点）。
            "--vp-kind" => {
                let v = take("--vp-kind");
                match ViewKind::usable_all().into_iter().find(|k| k.id() == v) {
                    Some(k) => vp_kind = k,
                    None => {
                        eprintln!("--vp-kind 只认 cpu / vulkan / gles，收到 {v}\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            "--vp-mode" => {
                let v = take("--vp-mode");
                match ViewMode::of_id(&v) {
                    Some(m) => vp_mode = m,
                    None => {
                        eprintln!("--vp-mode 只认 lit / tex / wire，收到 {v}\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            "--raster-class" => raster_class = take("--raster-class"),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            other => {
                eprintln!("不认识的参数 {other}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }

    let mut app = Viewer::new(knobs, bench, chain);
    // 走同一个入口：GPU 档开局就把面板收起来（交换链档与面板互斥，见 `set_view_kind`）。
    app.set_view_kind(vp_kind);
    app.vp_mode = vp_mode;
    if !raster_class.is_empty() {
        app.raster_class = raster_class;
    }
    // 开局档自报家门：命令行传进去的到底有没有生效，看这行就够，不用去猜面板高亮对不对。
    if std::env::var("GEOM23_DEMO_ARGS").is_ok() {
        eprintln!(
            "args: bench={} chain={} vp_kind={} vp_mode={} raster_class={}",
            app.bench.key(),
            app.chain.key(),
            app.vp_kind.id(),
            app.vp_mode.id(),
            app.raster_class
        );
    }
    // 复现脚本：`GEOM23_DEMO_SEQ="bench=raster;chain=vk;bench=rt"`。
    // 走的和面板按钮完全同一条 `Host::pick`，因此在真窗口上点会崩的序列，这里一定崩。
    if let Ok(text) = std::env::var("GEOM23_DEMO_SEQ") {
        for step in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let Some((dim, key)) = step.split_once('=') else {
                eprintln!("GEOM23_DEMO_SEQ 的每一步要写成 dim=key，收到 {step}");
                std::process::exit(2);
            };
            let dim = static_dim(dim).unwrap_or_else(|| {
                eprintln!("GEOM23_DEMO_SEQ 不认识的维度 {dim}（只认 bench/chain/vp_mode/vp_kind/raster_class）");
                std::process::exit(2);
            });
            let key = static_key(dim, key).unwrap_or_else(|| {
                eprintln!("GEOM23_DEMO_SEQ 里 {dim} 没有键 {key}");
                std::process::exit(2);
            });
            app.script.push((dim, key));
        }
        eprintln!("script: {} step(s)", app.script.len());
    }
    if let Err(e) = geom23_engine::runner::run(EngineConfig::new(TITLE, 1100, 720), app) {
        eprintln!("窗口没能起来：{e}");
        std::process::exit(1);
    }
}

fn parse<T: std::str::FromStr>(text: &str, name: &str) -> T {
    text.parse().unwrap_or_else(|_| {
        eprintln!("{name} 的值不是数字: {text}\n\n{USAGE}");
        std::process::exit(2);
    })
}

/// `GEOM23_DEMO_SEQ` 里的维度名/// `GEOM23_DEMO_SEQ` 里的维度名 → `&'static str`（面板 `dims()` 用的就是这几个静态键）。
fn static_dim(name: &str) -> Option<&'static str> {
    match name {
        "bench" => Some("bench"),
        "chain" => Some("chain"),
        "vp_mode" => Some("vp_mode"),
        "vp_kind" => Some("vp_kind"),
        "raster_class" => Some("raster_class"),
        _ => None,
    }
}

/// `GEOM23_DEMO_SEQ` 里的键 → 该维度的静态键（**从各维度自己的表里查**，不另抄一份，
/// 免得脚本能点出面板上不存在的按钮）。
fn static_key(dim: &'static str, key: &str) -> Option<&'static str> {
    match dim {
        // 走 `from_key` 而不是 `key()` 比对：它认全名（`viewport` / `raytrace`）与短名两套，
        // 脚本里写哪种都行——用户手写脚本时不会记得 `vp` / `rt` 这种短键。
        "bench" => Bench::from_key(key).map(|b| b.key()),
        "chain" => Chain::from_key(key).map(|c| c.key()),
        "vp_mode" => ViewMode::ALL.iter().find(|m| m.id() == key).map(|m| m.id()),
        "vp_kind" => ViewKind::usable_all()
            .into_iter()
            .find(|k| k.id() == key)
            .map(|k| k.id()),
        "raster_class" => Raster::new()
            .classes()
            .into_iter()
            .find(|c| c.key == key)
            .map(|c| c.key),
        _ => None,
    }
}

/// 绕球阵转的机位：`yaw`（绕 `+Z`，度）、`pitch`（抬升角，度）、`dist`（到目标点的距离）。
///
/// 只存这三个数、不存矩阵：矩阵每帧按当前窗口宽高重算——窗口一改大小，宽高比就得跟着变，
/// 存矩阵等于把上一次的宽高比焊死在相机里。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    dist: f32,
}

impl Orbit {
    /// 默认机位就是离线出图那张图的角度（`-Y` 一侧、略高），一开窗看到的就是验过的那一帧。
    const DEFAULT: Orbit = Orbit {
        yaw: balls::DEFAULT_YAW,
        pitch: balls::DEFAULT_PITCH,
        dist: balls::DEFAULT_DIST,
    };

    /// 俯仰的下限：再低就钻进地台，画面下半张全是地。
    const PITCH_MIN: f32 = 3.0;
    /// 俯仰的上限：再高就变成俯视图，球的轮廓看不出金属反射的方向。
    const PITCH_MAX: f32 = 78.0;
    /// 距离上下限：近了球会顶出画面，远了十二格就糊成一团。
    const DIST_MIN: f32 = 3.5;
    const DIST_MAX: f32 = 26.0;

    fn camera(&self, w: usize, h: usize) -> Camera {
        balls::camera_at(self.yaw, self.pitch, self.dist, w, h)
    }
}

/// 窗口侧的全部状态/// 窗口侧的全部状态：机位、渲染器、执行链、参数、面板、场景。
struct Viewer {
    orbit: Orbit,
    /// 当前用哪台渲染器（按钮切）。
    bench: Bench,
    /// 当前执行链（只有光线追踪这一台认）。
    chain: Chain,
    knobs: Knobs,
    /// 球体的三角网格（内置视口 / 光栅化两台吃它）。
    meshes: meshes::Meshes,
    /// 四套 PBR 贴图的基色图（场景 `texture_kind` 槽位 → 视口 / 光栅化的基色贴图；
    /// 与 V2 插件读同一批 `assets/` 资产，案例场景只声明槽位，渲染器各自取用）。
    textures: Vec<std::sync::Arc<geom23_render::material::texture::TextureSet>>,
    /// 内置视口渲染器：第一次切到这一台才建。
    viewport: Option<BuiltinViewport>,
    /// 内置视口这一台的模式（光照 / 纹理 / 线框）：面板一项，`BuiltinViewport::set_mode` 的镜像。
    vp_mode: ViewMode,
    /// 内置视口这一台的执行链（CPU / Vulkan / GLES）：面板一项。
    vp_kind: ViewKind,
    /// 光栅化渲染器 + 它画的那个软目标（阴影层与球都画在同一块上）。
    raster: Option<(Raster, SoftRenderer)>,
    /// 光线追踪 V2（完整路径追踪）：第一次切到这一台才建。
    v2: Option<RaytraceV2>,
    /// 光栅化这一台的大类（阴影贴图 / 光照贴图 / 无阴影）：面板一项。
    raster_class: String,
    /// 光栅化大类的中文名表（`Raster::classes()` 的快照，`dims()` 每帧要用）。
    raster_classes: Vec<Class>,
    /// 光栅化这一台最近一次失败原因（`Out::Err`），面板里逐字显示。
    raster_error: Option<String>,
    /// 上一帧网格这条路（内置视口 / 光栅化）的耗时（毫秒）。
    mesh_ms: f32,
    /// 场景版本号：改场景 / 参数时 +1，渲染器据此重烘（`Input::stamp`）。
    stamp: u64,
    target_spp: usize,
    /// GPU 视口：切到 GPU 链才建，切回 CPU 就放掉（设备不白占）。
    gpu: Option<GpuViewport>,
    /// GPU 这一档最近一次失败的原因（面板读数里逐字显示，不吞）。
    gpu_error: Option<String>,
    /// 参数面板（`材质球阵`）：所有旋钮与维度都归 `demo_render::panel` 摊，案例只交 `Host`。
    panel: Panel,
    /// 性能面板（`性能参数`）：帧率 / 分段 / 计数三组由 `demo_ui::perf` 排版，案例只喂数。
    perf_panel: Panel,
    overlay: Overlay,
    dragging: bool,
    save_pending: bool,
    saved: Option<(String, Instant)>,
    labels: String,
    /// 上一帧 CPU 追踪耗时（毫秒），面板读数用。
    trace_ms: f32,
    /// 上一帧 GPU 读回 + 编码耗时（毫秒）。
    gpu_ms: f32,
    /// 本窗口的帧耗时窗口    /// 本窗口的帧耗时窗口（中位 / p99 / 卡顿）：性能面板那三行必须来自实测，
    /// 不许把引擎遥测的「帧间隔」当中位帧（看 `20` §十三 E32）。
    stats: FrameStats,
    /// 上一次算 `FrameLoad` 的时刻：`summary()` 要排序整窗，只按 4 Hz 调。
    stats_at: Instant,
    frame_load: Option<perf::FrameLoad>,
    /// 复现脚本（`GEOM23_DEMO_SEQ="bench=raster;chain=vk"`）：每 N 帧走一步，走的正是面板按钮那条 `pick`。
    /// 用于「只有点某个按钮才崩」这类问题——不靠真去点、不依赖前台窗口、每步打一行到 stderr。
    script: Vec<(&'static str, &'static str)>,
    script_step: usize,
    frame_no: u32,
}

impl Viewer {
    fn new(knobs: Knobs, bench: Bench, chain: Chain) -> Self {
        let target_spp = knobs.target_spp();
        Self {
            orbit: Orbit::DEFAULT,
            bench,
            chain,
            knobs,
            meshes: meshes::Meshes::build(),
            textures: textures::embedded(),
            viewport: None,
            vp_mode: ViewMode::Lit,
            vp_kind: ViewKind::Cpu,
            raster: None,
            v2: None,
            raster_class: "map".to_owned(),
            raster_classes: Raster::new().classes(),
            raster_error: None,
            mesh_ms: 0.0,
            stamp: 1,
            target_spp,
            gpu: None,
            gpu_error: None,
            // 材质球阵面板默认最小化在底部停靠条（别挡球阵）；
            // 性能面板是唯一默认展开的一扇，由 `arrange_auto` 贴右边距排（不再写死 x = 760）。
            panel: Panel::sized([14.0, 14.0], [280.0, PANEL_H]),
            perf_panel: Panel::sized([0.0, 0.0], [300.0, PANEL_H]).right().expanded(),
            overlay: Overlay::new(),
            dragging: false,
            save_pending: false,
            saved: None,
            labels: balls::labels(),
            trace_ms: 0.0,
            gpu_ms: 0.0,
            stats: FrameStats::new(120),
            stats_at: Instant::now(),
            frame_load: None,
            script: Vec::new(),
            script_step: 0,
            frame_no: 0,
        }
    }

    /// 参数或地面改了：版本号 +1、累积作废（三台渲染器共用这一份场景）。
    fn rebuild(&mut self) {
        self.target_spp = self.knobs.target_spp();
        // 版本号一变，`Input::stamp` 跟着变：光栅化那台会据此重烘阴影贴图（不重烘就等于贴旧图）。
        self.stamp = self.stamp.wrapping_add(1);
        self.restart();
    }

    /// 机位或窗口尺寸变了：光追那一台攒到的样本作废，从第 0 轮重来。
    ///
    /// 为什么走插件的 `invalidate()` 而不是自己清一份缓冲：V1 时代案例手里还攥着
    /// `cycle` / `gpu_accum` 两份累积，V2 的累积在插件内部（按 `work_signature` 判重），
    /// 案例这边唯一能做的就是让它「看见的一切都变了」。
    fn restart(&mut self) {
        if let Some(v) = self.v2.as_mut() {
            v.invalidate();
        }
    }

    /// 指针是不是落在任意一块面板上：落上去的拖动归面板（拖滑条），不转相机。
    fn over_ui(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y) || self.panel.hit(x, y) || self.perf_panel.hit(x, y)
    }

    fn on_event(&mut self, event: &Event, frame: &mut Frame<'_>) {
        match event {
            Event::Mouse(MouseEvent::Button {
                button: MouseButton::Left,
                state,
                x_pt,
                y_pt,
                ..
            }) => {
                let press = matches!(state, KeyState::Pressed);
                self.dragging = press && !self.over_ui(*x_pt, *y_pt);
            }
            // 拖动中抬手拿不到（比如窗口被抢走了）：必须放弃拖动，否则指针一动画面就一直转。
            Event::PointerCaptureLost | Event::Focused(false) => self.dragging = false,
            Event::Mouse(MouseEvent::Moved {
                delta_x, delta_y, ..
            }) if self.dragging => {
                // 向右拖 = 球阵往右转（相机绕 `-Z` 走），向下拖 = 相机压低。
                self.orbit.yaw -= delta_x * 0.30;
                self.orbit.pitch = (self.orbit.pitch - delta_y * 0.30)
                    .clamp(Orbit::PITCH_MIN, Orbit::PITCH_MAX);
                self.restart();
            }
            Event::Mouse(MouseEvent::Wheel { dy, .. }) => {
                // 指针在面板上：这一格滚的是面板内容（`demo_ui` 自己处理），不是相机。
                if self.overlay.pointer_over_ui() {
                    return;
                }
                // 向上滚 = 拉近；每格 12%，指数式缩放，近端远端手感一致。
                self.orbit.dist =
                    (self.orbit.dist * (1.0 - dy * 0.12)).clamp(Orbit::DIST_MIN, Orbit::DIST_MAX);
                self.restart();
            }
            Event::Key(k) if matches!(k.state, KeyState::Pressed) => match k.physical {
                PhysicalKey::Escape => frame.request_close(),
                PhysicalKey::KeyR => {
                    self.orbit = Orbit::DEFAULT;
                    self.restart();
                }
                PhysicalKey::KeyS => self.save_pending = true,
                PhysicalKey::F1 => {
                    // 两块都收着 = 这一下要「要面板」。GPU（交换链）档没有面板可开：
                    // 交换链把客户区整块接管，面板画在 GDI 后缓冲里贴不上去，
                    // 所以先退回 CPU 软光栅，`F1` 才不会按出一块永远看不见的面板。
                    let want_panels = self.panel.minimized && self.perf_panel.minimized;
                    if want_panels && self.vp_kind != ViewKind::Cpu {
                        self.set_view_kind(ViewKind::Cpu);
                    }
                    // 一起收放：`F1` 是「看画面」的开关，留一块就还是看不全。
                    if want_panels {
                        self.panel.expand();
                        self.perf_panel.expand();
                    } else {
                        self.panel.minimize();
                        self.perf_panel.minimize();
                    }
                }
                PhysicalKey::Digit1 => self.set_bench(Bench::Viewport),
                PhysicalKey::Digit2 => self.set_bench(Bench::Raster),
                PhysicalKey::Digit3 => self.set_bench(Bench::Raytrace),
                PhysicalKey::Digit7 => self.set_chain(Chain::Cpu),
                PhysicalKey::Digit8 => self.set_chain(Chain::Vulkan),
                _ => {}
            },
            _ => {}
        }
    }

    /// 换渲染器：只切「用哪台」，不动机位与参数（三台共用同一份场景）。
    fn set_bench(&mut self, bench: Bench) {
        if self.bench == bench {
            return;
        }
        self.bench = bench;
        // 切走再切回来，光追那台的累积已经过期（期间可能转过视角），按重开处理。
        self.restart();
    }

    /// 换内置视口那一台的执行链，**并处理它与面板的排他关系**。
    ///
    /// 为什么要有这一层（而不是三处各写一遍 `self.vp_kind = k`）：GPU 档走的是交换链上屏，
    /// 交换链把客户区整块接管；面板画在 GDI 后缓冲里，`cpu_present=false` 时平台根本不贴，
    /// 结果就是「点一下 GPU，三块面板全没了」——看起来跟崩了一样，而且再点也没反应
    /// （面板都不可见了）。所以选 GPU 档必须把面板收起来：画面干净、`F1` 还能要回来
    /// （见 `on_event` 的 `F1`：面板要开就自动退回 CPU）。
    fn set_view_kind(&mut self, kind: ViewKind) {
        if self.vp_kind == kind {
            return;
        }
        self.vp_kind = kind;
        if let Some(view) = self.viewport.as_mut() {
            view.set_kind(kind);
        }
        if kind != ViewKind::Cpu {
            self.panel.minimize();
            self.perf_panel.minimize();
        }
        self.restart();
    }

    fn set_chain(&mut self, chain: Chain) {
        if self.chain == chain {
            return;
        }
        // 换后端就**换一台** `GpuViewport`：它自己攥着交换链与窗口登记（`native`）。
        // 跨后端复用那台对象，会把 Vulkan 的交换链/尺寸带进别的档（反之亦然），
        // 表现是「链切过去了，画面没了 / 一直 CPU 图」。重建代价一次 ~0.2 s，比出错便宜。
        self.gpu = None;
        self.chain = chain;
        self.gpu_error = None;
        self.restart();
    }
}

impl Host for Viewer {
    fn dims(&self) -> Vec<Dim> {
        let vp = self.bench == Bench::Viewport;
        let ras = self.bench == Bench::Raster;
        let dims = vec![
            Dim::new(
                "bench",
                "渲染器",
                Bench::ALL
                    .iter()
                    .map(|b| Opt::new(b.key(), b.label(), *b == self.bench, true))
                    .collect(),
            ),
            // 执行链**永远可点**：它只对光追这一台有意义，但用户在别的渲染器下点它，
            // 意图一定是「要看 GPU 光追」——所以点下去先把渲染器换成光追，再换链
            // （`pick` 里落地）。早先这里按 `bench == 光追` 逐项置灰，用户在光栅化下点
            // Vulkan / GLES 得到的是「按钮是灰的、点了没反应」，看着就是「切不了链」。
            Dim::new(
                "chain",
                "执行链",
                Chain::ALL
                    .iter()
                    .map(|c| Opt::new(c.key(), c.label(), *c == self.chain, true))
                    .collect(),
            ),
            // 内置视口那台自己的两个开关（`BuiltinViewport::set_mode` / `set_kind` 的镜像）。
            Dim::new(
                "vp_mode",
                "视口模式",
                ViewMode::ALL
                    .iter()
                    .map(|m| Opt::new(m.id(), m.label(), *m == self.vp_mode, vp))
                    .collect(),
            ),
            Dim::new(
                "vp_kind",
                "视口执行",
                ViewKind::usable_all()
                    .into_iter()
                    .map(|k| Opt::new(k.id(), k.label(), k == self.vp_kind, vp))
                    .collect(),
            ),
            // 光栅化那台的大类（阴影贴图 / 光照贴图 / 无阴影）：名称取自它自己的 `classes()`。
            Dim::new(
                "raster_class",
                "光栅化大类",
                self.raster_classes
                    .iter()
                    .map(|c| Opt::new(c.key, c.label, c.key == self.raster_class, ras))
                    .collect(),
            ),
        ];
        dims
    }

    fn pick(&mut self, dim: &'static str, key: &'static str) {
        match dim {
            "bench" => {
                if let Some(bench) = Bench::from_key(key) {
                    self.set_bench(bench);
                }
            }
            "chain" => {
                if let Some(chain) = Chain::from_key(key) {
                    // 换链 = 要看 GPU 光追：当前要是别的渲染器，先切回光追，否则这一下
                    // 点了跟没点一样（用户报的「光追切不到 Vulkan / GLES」就是这么来的）。
                    if !self.bench.has_chains() {
                        self.set_bench(Bench::Raytrace);
                    }
                    self.set_chain(chain);
                }
            }
            "vp_mode" => {
                if let Some(mode) = ViewMode::ALL.iter().find(|m| m.id() == key) {
                    self.vp_mode = *mode;
                    if let Some(view) = self.viewport.as_mut() {
                        view.set_mode(*mode);
                    }
                }
            }
            "vp_kind" => {
                if let Some(kind) = ViewKind::usable_all().into_iter().find(|k| k.id() == key) {
                    self.set_view_kind(kind);
                }
            }
            "raster_class" if self.raster_classes.iter().any(|c| c.key == key) => {
                self.raster_class = key.to_owned();
                if let Some((r, _)) = self.raster.as_mut() {
                    r.set_class(key);
                }
            }            _ => {}
        }
    }

    fn params(&self) -> Vec<Param> {
        let mut out: Vec<Param> = Vec::with_capacity(KNOBS.len());
        // 只有一张参数表：`knobs.spp` 这一条对光追、光追-V2 同时生效，
        // 不再为某一台另外插一条「迭代次数」——两个同名滑条并存时，拖错一个等于没拖。
        out.extend(KNOBS.iter().map(|(key, label, unit, min, max)| Param {
            key,
            label,
            value: knob(key, &self.knobs).clamp(*min, *max),
            min: *min,
            max: *max,
            unit,
            readonly: false,
        }));
        out
    }

    fn groups(&self) -> Vec<(&'static str, usize)> {
        GROUPS.to_vec()
    }

    fn set_param(&mut self, key: &'static str, value: f32) {
        // 目标轮数是「算到哪停」，不是场景参数：只改目标，**不重装追踪器、不清已攒样本**。
        // 走 `rebuild()` 会把攒到第 n 轮的样本连同场景一起扔掉，等于「拖了滑条画面反而从头糊一遍」。
        if key == "spp" {
            let v = value.clamp(SPP_MIN, SPP_MAX);
            if (self.knobs.spp - v).abs() <= 1.0e-4 {
                return;
            }
            self.knobs.spp = v;
            self.target_spp = self.knobs.target_spp();
            // V2 那台的目标在插件里，同步推过去（插件的 `set_param` 自己 no-op，不重置累积）。
            if let Some(v2) = self.v2.as_mut() {
                v2.set_target_rounds(v);
            }
            return;
        }
        // 值没变就当没发生：面板每一帧都会把当前值回灌一遍，照单重建等于每帧扔掉累积样本，
        // 画面会永远停在「头几行算完」——这是滑条类面板最典型的坑（不是崩溃，最难查）。
        if (knob(key, &self.knobs) - value).abs() <= 1.0e-4 {
            return;
        }
        set_knob(key, value, &mut self.knobs);
        // 地面那两个数进场景编译，其余进追踪参数：两种都要重装追踪器，所以统一重建。
        self.rebuild();
    }

    fn progress_row(&self) -> Option<(&'static str, String)> {
        if self.bench != Bench::Raytrace {
            return None;
        }
        // 面板顶部常驻「当前轮数/目标轮数」：例如 122/256。插件没建起来时按 0/目标 显示。
        // 目标取**案例这一份** `knobs.spp`（与 V1 同一条滑条），不取插件自己的默认值。
        let (done, total) = match self.v2.as_ref() {
            Some(v) => (v.iteration().0, self.knobs.target_spp() as u32),
            None => (0, self.knobs.target_spp() as u32),
        };
        Some(("当前轮数/目标轮数", format!("{done}/{total}")))
    }

    fn notes(&self) -> Vec<String> {
        // 参数面板只留「和这几个旋钮直接相关」的账：帧率、分段、耗时全归性能面板，
        // 两块面板各说各的，不把同一份数印两遍（`20` E32 的同一条规矩）。
        let mut out = vec![
            format!("渲染器：{}", self.bench.label()),
            // 「选了这条链但跑不起来」必须写在第一屏：`gpu_error` 只在光追段末尾印一行，
            // 面板滚到底才看得见，用户看到的是「点了 Vulkan，画面没变」。
            match (&self.gpu_error, self.chain) {
                (Some(_), c) if c != Chain::Cpu => format!("执行链：{}（不可用，画面停在上一次结果）", c.label()),
                _ => format!("执行链：{}", self.chain.label()),
            },
        ];
        match self.bench {
            Bench::Raytrace => {
                out.push("V2：完整路径追踪（NEE + MIS + 多弹射 + RR + 贴图 diffuse_color/metallic/roughness/normal/AO）".to_owned());
                out.push("球：12 基础 + 4 贴图（木/石/铁锈/铜锈，各自独立图元，非实例）".to_owned());
                if let Some(v2) = &self.v2 {
                    let rows = v2.params();
                    let val = |key: &str| rows.iter().find(|r| r.key == key).map(|r| r.value).unwrap_or(0.0);
                    out.push(format!(
                        "V2 射线：{:.0} · 覆盖：{:.0}",
                        val("#rays"),
                        val("#covered")
                    ));
                }
                out.push(format!(
                    "执行链：{}（CPU 多线程分批累积 / Vulkan SPIR-V 多弹射内核）",
                    self.chain.label()
                ));
                out.push("分批：8 环带 × 64 交错格（近处优先），每批 32 像素".to_owned());
                if self.chain != Chain::Cpu {
                    match &self.gpu_error {
                        Some(err) => out.push(format!("GPU 失败：{err}（已回落 CPU 预览）")),
                        None => out.push("V2 GPU：整幅 SPIR-V 路径追踪，每帧 1 轮换种子平均".to_owned()),
                    }
                }
            }
            Bench::Viewport => {
                // 这一台画的是**同一套 BRDF 的软光栅近似**：环境只有天光 + 单标量环境光，
                // 没有球间反弹、没有折射，玻璃只按不透明表面着色。
                out.push(format!(
                    "视口模式：{}（软光栅近似，无折射/无反弹）",
                    self.vp_mode.label()
                ));
            }
            Bench::Raster => {
                out.push(format!("光栅化大类：{}", self.raster_class_label()));
                out.push("光栅化：阴影按贴图烘，高光为逐顶点/逐像素近似".to_owned());
                if let Some(err) = &self.raster_error {
                    out.push(format!("光栅化失败：{err}"));
                }
            }
        }
        out.push(self.labels.clone());
        out
    }
}

impl App for Viewer {
    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let t_frame = Instant::now();
        let (w, h) = frame.size_px();
        let (w, h) = (w as usize, h as usize);
        if w == 0 || h == 0 {
            return Ok(());
        }

        // 事件先拷一份：`Frame::events()` 借的是 `&Frame`，而处理事件时要用 `&mut Frame`
        // （`request_close`）——一帧几十条事件，拷一份比拆两个借用便宜得多。
        for event in frame.events().to_vec() {
            self.on_event(&event, frame);
        }

        let camera = self.orbit.camera(w, h);
        let exposure = self.knobs.exposure;

        // 复现脚本：每 20 帧走一步（给前一步留出把画面算出来的时间）。
        self.frame_no = self.frame_no.wrapping_add(1);
        if !self.script.is_empty() && self.frame_no.is_multiple_of(20) && self.script_step < self.script.len()
        {
            let (dim, key) = self.script[self.script_step];
            self.script_step += 1;
            eprintln!(
                "script {}/{}: {dim}={key}",
                self.script_step,
                self.script.len()
            );
            let _ = std::io::Write::flush(&mut std::io::stderr());
            Host::pick(self, dim, key);
        }

        // 呈现权**每帧显式声明一次**（`24` §三：一个窗口只许一个呈现者）。
        // 光追的 GPU 档与内置视口的 GPU 档会 `set_cpu_present(false)` 把贴屏权收走；
        // 之后切到「自己在 CPU 上贴」的那几台（光栅化、光追 CPU）若不把它要回来，
        // 平台就一直跳过 `present_bgra`——画面停在切换前那一帧、连面板都不再更新，
        // 观感与「崩溃」一模一样（这不是崩溃：进程还活着、还在算）。
        // 内置视口那一台由 `BuiltinViewport::draw` 自己管（它会按本帧走哪条链声明）。
        if !matches!(self.bench, Bench::Viewport) {
            frame.set_cpu_present(true);
        }

        // ── 三台渲染器出图：都往同一块窗口上贴，只是谁来算不同 ────────────────────────
        match self.bench {
            Bench::Raytrace => self.draw_v2(frame, &camera, w, h),
            Bench::Viewport => self.draw_viewport(frame, &camera, w, h),
            Bench::Raster => self.draw_raster(frame, &camera, w, h),
        }

        // ── 面板：喂事件 → 画（动作收回）→ 写回 → 重贴面板层 ──────────────────────
        self.overlay.feed(frame);
        let mut acts: Vec<Action> = Vec::new();
        // 性能面板的动作不改变场景（它只有读数，没有旋钮），收在一个扔掉也不会错的地方。
        let mut perf_acts: Vec<Action> = Vec::new();
        let spec = self.spec();
        let perf_spec = self.perf_spec(frame);
        {
            let Self {
                overlay,
                panel,
                perf_panel,
                ..
            } = self;
            let mut slots = [
                Slot {
                    panel,
                    spec: &spec,
                    actions: &mut acts,
                },
                Slot {
                    panel: perf_panel,
                    spec: &perf_spec,
                    actions: &mut perf_acts,
                },
            ];
            overlay.run(frame, |root| {
                geom23_demo_ui::draw_panels(root, &mut slots);
            });
        }
        if !acts.is_empty() {
            panel::apply(self, &acts);
        }
        // 本案例每帧都整窗贴 3D（`present_bgra`），面板那几行必然被盖掉 → 必须用**无条件整层重贴**
        // 的 `present`；`present_changed` 只贴脏行，那是「3D 不盖面板」的案例（`demo_min` 的
        // `ViewRect` 裁块）才能用的口径。
        let mut regions = Vec::new();
        if !self.panel.minimized {
            regions.push(self.panel.rect());
        }
        if !self.perf_panel.minimized {
            regions.push(self.perf_panel.rect());
        }
        self.overlay.present(frame, regions.iter().copied());

        // 帧耗时窗口：喂的是**本帧的墙钟差**，中位 / p99 / 卡顿从同一窗口里取（喂给性能面板）。
        self.stats.push(t_frame.elapsed());
        if self.stats_at.elapsed() >= Duration::from_millis(250) {
            self.stats_at = Instant::now();
            let s = self.stats.summary();
            self.frame_load = Some(perf::FrameLoad {
                median_ms: s.p50.as_secs_f32() * 1000.0,
                p99_ms: s.p99.as_secs_f32() * 1000.0,
                stutters: self.stats.stutter_count() as u32,
            });
        }
        Ok(())
    }
}

impl Viewer {
    /// 这一帧的太阳：角度、强度都取自面板（改一个数，三台渲染器同时变，才叫「同一份场景」）。
    /// 后期链：面板三档（抗锯齿 / 降噪 / 曝光补偿）→ `post::Chain`。
    ///
    /// 为什么在案例侧拼：`Chain` 只是 SDK 的纯数据，谁决定「开不开」是案例的事；
    /// 渲染器只认一条链，不认识「面板第几档」。
    fn post(&self) -> geom23_render::post::Chain {
        geom23_render::post::Chain {
            aa: self.knobs.post_aa > 0.5,
            denoise: self.knobs.post_denoise > 0.5,
            exposure_ev: self.knobs.post_ev,
        }
    }

    fn sun(&self) -> Distant {
        let mut sun = Distant::from_angles(self.knobs.sun_elev, self.knobs.sun_azim);
        sun.color = Color::WHITE;
        sun.intensity = self.knobs.sun_intensity;
        sun.angle_deg = self.knobs.sun_radius;
        sun
    }

    /// 本帧的灯表。本案例只有一盏太阳：`Plan::lights` 与 `Input::lights` 都吃整表，
    /// 给一条就是「场景里只有一盏」，不是「关掉了别的」。
    fn lights(&self) -> Vec<Light> {
        // USD规范要求：环境照明来自灯表里的 `DomeLight`（§10.4）。
        vec![
            Light::Distant(self.sun()),
            Light::Dome(geom23_render::light::Dome::new(
                Color::WHITE,
                self.knobs.ambient,
            )),
        ]
    }

    /// 天空梯度：`Plan` 要的是 `SkyGradient`（两端色 + 暖调权重），面板 `sky` 旋钮整体缩放亮度。
    fn sky_gradient(&self) -> SkyGradient {
        let s = balls::sky();
        let k = self.knobs.sky;
        SkyGradient {
            zenith: s.zenith.map(|c| c * k),
            horizon: s.horizon.map(|c| c * k),
            tint: 0.0,
        }
    }

    /// 地台的颜色：光追那条走线性三元组，网格这条路要 sRGB `Color`——同一块中性灰。
    fn ground_color(&self) -> Color {
        srgb_color(balls::GROUND_LINEAR)
    }

    /// 光栅化大类的**中文名**（面板与读数都印这个；`map` / `lightmap` 只是键）。
    fn raster_class_label(&self) -> &str {
        self.raster_classes
            .iter()
            .find(|c| c.key == self.raster_class)
            .map(|c| c.label)
            .unwrap_or(self.raster_class.as_str())
    }

    /// 网格这条路的「天空」：`begin_frame` 只认一个清屏色，所以取地平色当底（渐变只有
    /// `sky.fill_soft_rows` 能铺，那是内置视口整窗那一档才有的东西）。
    fn mesh_bg(&self) -> Color {
        let k = self.knobs.sky;
        srgb_color(balls::sky().horizon.map(|c| c * k))
    }

    /// 内置视口这一台：把 16 颗球与地台折成网格，交给 SDK 视口按模式驱动。
    fn draw_viewport(&mut self, frame: &mut Frame<'_>, camera: &Camera, w: usize, h: usize) {
        let t0 = Instant::now();
        let list = balls::balls();
        let meshes = &self.meshes;
        let textures = &self.textures;
        let mut items: Vec<Item<'_>> = Vec::with_capacity(list.len() + 1);
        items.push(Item {
            mesh: meshes.plane(),
            model: Mat4::IDENTITY,
            base: self.ground_color(),
            surface: SurfaceParams::new(self.knobs.ground_metal, self.knobs.ground_rough),
            texture: None,
            tint: [1.0, 1.0, 1.0],
        });
        for (i, b) in list.iter().enumerate() {
            let texture = if b.texture_kind >= 0 {
                textures.get(b.texture_kind as usize).map(|t| &t.diffuse_color)
            } else {
                None
            };
            items.push(Item {
                mesh: meshes.sphere(),
                model: meshes.ball_model(i / balls::COLS, i % balls::COLS),
                base: b.diffuse_color,
                surface: SurfaceParams::new(b.metallic, b.roughness),
                texture,
                tint: [1.0, 1.0, 1.0],
            });
        }
        let lights = self.lights();
        let sky = self.sky_gradient();
        let (wi, hi) = (w as u32, h as u32);
        let plan = ViewPlan {
            cam: camera,
            render: (wi, hi),
            viewport: (wi, hi),
            // 整窗画：面板是 CPU 侧的不透明覆盖层，贴完面板再盖掉就行，不必裁块。
            view: None,
            items: &items,
            sky,
            sky_tint: Some((sky.zenith, sky.horizon)),
            skylight: true,
            lights: &lights,
            cull: None,
            handles: None,
            handles_on_top: false,
        };
        let (mode, kind, bg) = (self.vp_mode, self.vp_kind, self.mesh_bg());
        let view = self
            .viewport
            .get_or_insert_with(|| BuiltinViewport::new(kind, (wi, hi)));
        view.resize((wi, hi));
        view.set_mode(mode);
        view.set_kind(kind);
        view.set_bg(bg);
        let gpu = view.draw(frame, &plan);
        // `draw` 返回 `false` = 像素在 CPU 手上（CPU 档，或 GLES 离屏读回），要自己贴；
        // 返回 `true` = 已经上交换链，再贴一次会把 GPU 那帧盖掉。
        let px = if gpu {
            None
        } else {
            let target = view.target();
            frame.present_bgra(target.pixels(), wi, hi);
            Some(target.pixels().to_vec())
        };
        self.mesh_ms = t0.elapsed().as_secs_f32() * 1000.0;
        if let Some(px) = px
            && self.save_pending
        {
            self.save_pending = false;
            self.save_bmp(w, h, &px);
        }
    }

    /// 光栅化这一台：货架算承接面与阴影覆盖层，球由本案例往同一块软目标上补画。
    ///
    /// 为什么球要自己画：`Raster` 的契约是「承接面 + 阴影」，它不认识球阵这套场景，
    /// 光线追踪 V2（完整路径追踪）：16 颗解析球（12 基础 + 4 贴图球，各自独立图元、不用实例）
    /// + 地台，走插件 `render_bgra` 的完整积分器（NEE/MIS/多弹射/RR/贴图法线 AO），整幅贴屏。
    fn draw_v2(&mut self, frame: &mut Frame<'_>, camera: &Camera, w: usize, h: usize) {
        let t0 = Instant::now();
        let list = balls::balls();
        let (wi, hi) = (w as u32, h as u32);
        let vp = *camera.view_projection();
        let sun = self.sun();
        let lights = [
            Light::Distant(sun),
            Light::Dome(geom23_render::light::Dome::new(
                Color::WHITE,
                self.knobs.ambient,
            )),
        ];
        let (ground_metal, ground_rough) = (self.knobs.ground_metal, self.knobs.ground_rough);
        let ground_diffuse_color = self.ground_color();
        let raw_sky = balls::sky();
        let k_sky = self.knobs.sky;
        let sky = geom23_render::scene::Sky {
            horizon: raw_sky.horizon.map(|c| c * k_sky),
            zenith: raw_sky.zenith.map(|c| c * k_sky),
        };
        // 场景只有一份（`balls`）：渲染器只吃通用 `Occluder`（含 `texture_kind` 贴图槽位），
        // 不在这里为 V2 单独加球、也不识别任何场景私有标记。
        let occ = balls::occluders(&list);
        let chain = self.chain;
        let kind = match chain {
            Chain::Cpu => EngineKind::Cpu,
            Chain::Vulkan => EngineKind::Vulkan,
        };
        let target_rounds = self.knobs.spp;
        let prev_err = self.gpu_error.clone();
        // 执行链（与光追 V1 同一台 `GpuViewport`）：Vulkan 走无窗口计算设备，GLES 需要窗口上下文。
        if let Some(api) = chain.api() {
            if self.gpu.as_ref().is_some_and(|g| g.preferred() != api) {
                self.restart();
            }
            let gpu = self.gpu.get_or_insert_with(|| {
                let mut g = GpuViewport::new(w as u32, h as u32);
                g.set_preferred(api);
                g
            });
            if gpu.preferred() != api {
                gpu.set_preferred(api);
            }
            gpu.ensure_active();
        }
        let post = self.post();
        let (bgra, out_w, out_h, gpu_err) = {
            // 拆字段借用：`Input::ground` 借 `self.meshes`，同时要可变借 `self.v2` / `self.gpu`。
            let Self { meshes, v2, gpu, .. } = self;
            let input = Input {
                view_projection: &vp,
                camera,
                lights: &lights,
                sky,
                dir: sun.dir,
                ground: meshes.plane(),
                ground_diffuse_color,
                ground_metallic: ground_metal,
                ground_roughness: ground_rough,
                bodies: &[],
                occluders: &occ,
                textures: &self.textures,
                stamp: self.stamp,
                ground_half: meshes::GROUND_HALF,
                plane_z: 0.0,
                pixels: (wi, hi),
                kind,
                post: &post,
            };
            let plugin = v2.get_or_insert_with(RaytraceV2::new);
            // 面板那一条「目标轮数」滑条（`knobs.spp`）→ 插件 `target_rounds`：
            // 与 V1 的累积目标同一个数，没变时插件自己 no-op，不重置累积。
            plugin.set_target_rounds(target_rounds);
            match chain {
                Chain::Cpu => {
                    let (b, ow, oh) = plugin.render_bgra(&input);
                    (b, ow, oh, None)
                }
                Chain::Vulkan => {
                    let g = gpu.as_mut().expect("GPU 档刚建好");
                    match plugin.render_gpu(&input, g) {
                        Ok((b, ow, oh)) => (b, ow, oh, None),
                        Err(why) => {
                            // GPU 失败如实记错，画面回落 CPU 预览：宁可慢，不留黑屏。
                            let (b, ow, oh) = plugin.render_bgra(&input);
                            (b, ow, oh, Some(why))
                        }
                    }
                }
            }
        };
        if let Some(why) = &gpu_err
            && prev_err.as_deref() != Some(why.as_str())
        {
            eprintln!("render: raytrace_v2 · {why}");
        }
        self.gpu_error = gpu_err;
        if out_w > 0 && out_h > 0 && bgra.len() == out_w * out_h {
            frame.present_bgra(&bgra, out_w as u32, out_h as u32);
        }
        self.trace_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let px = if self.save_pending { Some(bgra) } else { None };
        if let Some(px) = px {
            self.save_pending = false;
            self.save_bmp(w, h, &px);
        }
    }

    /// `Input::bodies` / `occluders` 给它的是**阴影要用**的球，不是要它着色的球（见 `raster` 文档）。
    fn draw_raster(&mut self, frame: &mut Frame<'_>, camera: &Camera, w: usize, h: usize) {
        let t0 = Instant::now();
        let list = balls::balls();
        let meshes = &self.meshes;
        let (wi, hi) = (w as u32, h as u32);
        let vp = *camera.view_projection();
        let sun = self.sun();
        let lights = [
            Light::Distant(sun),
            Light::Dome(geom23_render::light::Dome::new(
                Color::WHITE,
                self.knobs.ambient,
            )),
        ];
        let (ground_metal, ground_rough) = (self.knobs.ground_metal, self.knobs.ground_rough);
        let ground = meshes.plane();
        // 共享场景的渲染器侧视图：`bodies` 给网格，`occluders` 给阴影/求交（同一份球表）。
        let mut bodies = Vec::with_capacity(list.len());
        for (i, _b) in list.iter().enumerate() {
            let (row, col) = (i / balls::COLS, i % balls::COLS);
            bodies.push(Body::new(
                meshes.sphere(),
                meshes.ball_model(row, col),
            ));
        }
        let occ = balls::occluders(&list);
        let input = Input {
            view_projection: &vp,
            camera,
            lights: &lights,
            sky: balls::sky(),
            // 主光方向：`Distant::dir` 已在「指向灯」的口径上（与 `Params::sun` 同一份约定）。
            dir: sun.dir,
            ground,
            ground_diffuse_color: self.ground_color(),
            ground_metallic: ground_metal,
            ground_roughness: ground_rough,
            bodies: &bodies,
            occluders: &occ,
            textures: &self.textures,
            stamp: self.stamp,
            ground_half: meshes::GROUND_HALF,
            plane_z: 0.0,
            pixels: (wi, hi),
            // 这一台自己就住在 CPU 上：光栅化没有 GPU 链可选（GPU 那条是内置视口的事）。
            kind: EngineKind::Cpu,
            post: &self.post(),
        };
        let bg = self.mesh_bg();
        let class = self.raster_class.clone();
        let raster = self.raster.get_or_insert_with(|| {
            let mut r = Raster::new();
            r.set_class("map");
            (r, SoftRenderer::new(wi, hi))
        });
        let (r, soft) = raster;
        if soft.target().width() != wi.max(1) || soft.target().height() != hi.max(1) {
            *soft = SoftRenderer::new(wi.max(1), hi.max(1));
        }
        if class.as_str() != r.class() {
            r.set_class(&class);
        }
        soft.begin_frame(bg);
        soft.set_eye(camera.eye());
        let err = match r.frame(&input, Target::Soft(soft)) {
            Out::Err(e) => Some(e),
            _ => None,
        };
        // 阴影层贴完之后把 16 颗球画上去：同一块软目标、同一份深度，球自然压在阴影上。
        // 走 `draw_mesh_surface` 而不是 `draw_mesh_lit`：后者等价于「金属度 0、粗糙度 1」，
        // 十六种质感会被抹成一排白塑料球（那正是这个案例要验的东西）；贴图球在
        // 光栅化这台上用同一套基色贴图（`draw_mesh_surface_textured`），与视口/V2 同源。
        let textures = &self.textures;
        for (i, b) in list.iter().enumerate() {
            let model = meshes.ball_model(i / balls::COLS, i % balls::COLS);
            let texture = if b.texture_kind >= 0 {
                textures.get(b.texture_kind as usize).map(|t| &t.diffuse_color)
            } else {
                None
            };
            match texture {
                Some(tex) => soft.draw_mesh_surface_textured(
                    &meshes.sphere(),
                    &model,
                    &vp,
                    &lights,
                    [1.0, 1.0, 1.0],
                    SurfaceParams::new(b.metallic, b.roughness),
                    tex,
                ),
                None => soft.draw_mesh_surface(
                    &meshes.sphere(),
                    &model,
                    &vp,
                    &lights,
                    b.diffuse_color,
                    SurfaceParams::new(b.metallic, b.roughness),
                ),
            }
        }
        self.raster_error = err;
        frame.present_bgra(soft.target().pixels(), wi, hi);
        let px = if self.save_pending {
            Some(soft.target().pixels().to_vec())
        } else {
            None
        };
        self.mesh_ms = t0.elapsed().as_secs_f32() * 1000.0;
        if let Some(px) = px {
            self.save_pending = false;
            self.save_bmp(w, h, &px);
        }
    }

    /// 存一张 24 位 BMP 到当前目录，回执挂到面板末尾（4 秒后自己消失）。
    fn save_bmp(&mut self, w: usize, h: usize, px: &[u32]) {
        let path = std::env::current_dir()
            .map(|d| d.join("material_balls.bmp"))
            .unwrap_or_else(|_| "material_balls.bmp".into());
        self.saved = Some(match write_bmp(&path, w, h, px) {
            Ok(()) => (format!("已存图 {}", path.display()), Instant::now()),
            Err(e) => (format!("存图失败 {}: {e}", path.display()), Instant::now()),
        });
    }


    fn spec(&self) -> PanelSpec {
        let mut spec = PanelSpec::new(PANEL_TITLE);
        for section in panel::sections(self) {
            spec = spec.push(section);
        }
        // 存图回执挂在面板末尾（只在 4 秒内出现），不另开一块 HUD。
        if let Some((text, at)) = &self.saved
            && at.elapsed() < Duration::from_secs(4)
        {
            spec = spec.push(Section::new("状态").row(Row::Note(text.clone())));
        }
        spec
    }

    /// 性能面板（`性能参数`）的内容：谁在画 / 多快 / 吃多少 / 画了多少，四组全部走 `demo_ui::perf`。
    ///
    /// 分工：**数字归案例，版式归货架**。案例只说「本帧场景段花了 12.3 ms、面板段花了 1.1 ms、
    /// 阴影段本案例没有」，`perf` 负责把它排成那四组、并在遥测窗口空着时印「—」而不是 0。
    fn perf_spec(&self, frame: &Frame<'_>) -> PanelSpec {
        let gpu = self.chain != Chain::Cpu;
        // `cycle` 只有光追那一台建（`Bench::Raytrace` 是唯一累积的台），别的台拿它当画幅
        // 就会印成 `0 × 0`——那是**没填**，不是「画幅是 0」。非光追台一律取本帧客户区。
        let (fw, fh) = {
            let (a, b) = frame.size_px();
            (a as usize, b as usize)
        };
        // 本帧 3D 那一段：CPU 档是追踪，GPU 档是打包 + 提交 + 读回；不含面板排版与贴层。
        let scene_ms = if gpu { self.gpu_ms } else { self.trace_ms };
        // 读数只印**这一台渲染器真有**的那几行：视口档印「光追轮数 0/24」等于谎报，
        // 光追档印「视口模式」也是谎报。各家只说自己干了什么（`20` §十三 E32 同一条规矩）。
        let tris = self.meshes.triangles();
        let models = balls::COLS * (balls::ROWS + 1) + 1;
        // 光追这一台的「本帧渲染面数」按 `21` §4.12 条 3 的口径取**进 BVH 的图元数**：
        // 球、三角、地台各算一个图元。以前这里直接写 0（理由「按球求交、不提交三角形」），
        // 结果性能面板的「当前总面数 / 渲染总面数」两行全是 0，用户看到的是「面数没了」——
        // 那是把「本帧没提交三角形」和「场景没有面」混成了一件事。
        let (renderer, driver, scene_ms, counts, mut extra) = match self.bench {
            Bench::Raytrace => {
                let extra = vec![
                    "V2：完整路径追踪（NEE + MIS + 多弹射 + RR + 贴图材质）".to_owned(),
                    format!("画幅：{fw} × {fh}"),
                    format!("场景段：{:.1}ms（16 球 + 地台，含 4 贴图球）", self.trace_ms),
                    "图元：16 球 + 1 地台（各自独立图元，非实例）".to_owned(),
                ];
                (
                    perf::RAYTRACE.to_owned(),
                    perf::driver(self.chain != Chain::Cpu, Some(self.chain.label())),
                    self.trace_ms,
                    (
                        balls::COLS * balls::ROWS + 4 + 1,
                        tris,
                        (balls::COLS * balls::ROWS + 4 + 1) as u64,
                    ),
                    extra,
                )
            }
            Bench::Viewport => {
                let extra = vec![
                    format!("视口模式：{}", self.vp_mode.label()),
                    format!("视口执行：{}", self.vp_kind.label()),
                    format!("网格：{} 模型 / {} 三角形", models, tris),
                    format!("场景段：{:.1}ms（软光栅 {}）", self.mesh_ms, "逐像素光照"),
                ];
                (
                    perf::viewport(self.vp_mode.label()),
                    perf::driver(self.vp_kind != ViewKind::Cpu, Some(self.vp_kind.label())),
                    self.mesh_ms,
                    (models, tris, tris),
                    extra,
                )
            }
            Bench::Raster => {
                let mut extra = vec![
                    format!("光栅化大类：{}", self.raster_class_label()),
                    format!("网格：{} 模型 / {} 三角形", models, tris),
                    format!("场景段：{:.1}ms（阴影层 + 模型）", self.mesh_ms),
                ];
                if let Some(err) = &self.raster_error {
                    extra.push(format!("光栅化失败：{err}"));
                }
                (
                    perf::RASTER.to_owned(),
                    perf::driver(false, None),
                    self.mesh_ms,
                    (models, tris, tris),
                    extra,
                )
            }
        };
        if self.bench == Bench::Raytrace
            && let Some(err) = &self.gpu_error
        {
            extra.push(format!("GPU 失败：{err}"));
        }
        if let Some((text, at)) = &self.saved
            && at.elapsed() < Duration::from_secs(4)
        {
            extra.push(text.clone());
        }
        let mut keys = vec![
            "1/2/3 切渲染器（视口 / 光栅化 / 光追）".to_owned(),
            "7/8 切执行链（CPU / Vulkan，只有光追认）".to_owned(),
            "左键拖动旋转 · 滚轮远近 · R 复位".to_owned(),
            "F1 收放面板 · S 存图 · Esc 退出".to_owned(),
        ];
        let mut perf = perf::Perf::new(renderer, driver)
            .aa("关闭")
            // 三格的口径（`21` §4.12 条 3）：模型数照实给 `COLS × (ROWS + 1) + 1`（16 球 + 地台）；
            // 「当前总面数」是全精度面数（同一份场景的网格三角，不剔除不降 LOD）；
            // 「渲染总面数」是本帧真实提交数——光追这一台交的是**进 BVH 的图元数**（球 / 三角 / 地台各一），
            // 不是三角形数。写 0 曾让面板读成「场景没有面」，见上面 `prims` 的注释。
            .counts(counts.0, counts.1, counts.2)
            .lights(1)
            .parts(perf::Parts {
                scene_ms,
                // 本案例没有独立的阴影段（软影在追踪里由 `sun_samples` 直接算），
                // 也没有背景网格段：两格都是「未启用」，不是 0.0 ms。
                shadow_ms: perf::SEGMENT_OFF,
                grid_ms: perf::SEGMENT_OFF,
                ui_ms: self.overlay.ui_ms(),
            })
            .extra(extra)
            .keys(keys);
        // 帧耗时窗口还没攒够（启动头 0.25 s）就**不喂**：面板落到引擎遥测的 p99，
        // 并印「中位帧：—」；喂一份 0 会被读成「中位帧 0 ms、性能完美」。
        if let Some(load) = self.frame_load {
            perf = perf.frame_load(load);
        }
        perf.spec(frame)
    }
}

/// 线性 RGB → 0x00RRGGBB/// 线性 RGB → 0x00RRGGBB（先夹到 1，再走 sRGB 编码）。
///
/// 夹而不做色调映射：这台是「验公式」的图，任何曲线都会把两格的差压掉；
/// 要拍亮部细节就降太阳强度或调曝光，别加曲线。
fn encode(c: [f32; 3]) -> u32 {
    let px = Rgba::new(c[0], c[1], c[2], 1.0).to_srgb8();
    ((px.r as u32) << 16) | ((px.g as u32) << 8) | px.b as u32
}

/// 线性 RGB → `Color`（sRGB 八位存）：网格那两台吃 `Color`，光追吃线性三元组，
/// 两者必须是**同一个**灰，所以转换只写一遍（与 [`encode`] 同一套编码）。
fn srgb_color(c: [f32; 3]) -> Color {
    Color::from_hex(encode(c))
}

/// 24 位 BMP（`BITMAPINFOHEADER`）：行从下往上、每行按 4 字节对齐。
///
/// 选 BMP 而不是 PPM：Windows 上双击就能看，不必先装看图软件或转格式。
fn write_bmp(path: &Path, w: usize, h: usize, px: &[u32]) -> std::io::Result<()> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    let stride = (w * 3).div_ceil(4) * 4;
    let image_bytes = stride * h;
    let file_size = 14 + 40 + image_bytes;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);

    file.write_all(b"BM")?;
    file.write_all(&(file_size as u32).to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?; // 保留
    file.write_all(&54u32.to_le_bytes())?; // 像素数据偏移
    file.write_all(&40u32.to_le_bytes())?; // 头长度
    file.write_all(&(w as i32).to_le_bytes())?;
    file.write_all(&(h as i32).to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // 平面数
    file.write_all(&24u16.to_le_bytes())?; // 每像素位数
    file.write_all(&0u32.to_le_bytes())?; // 不压缩
    file.write_all(&(image_bytes as u32).to_le_bytes())?;
    file.write_all(&2835i32.to_le_bytes())?; // 72 DPI
    file.write_all(&2835i32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;

    let mut line = vec![0u8; stride];
    for y in (0..h).rev() {
        for x in 0..w {
            let p = px[y * w + x];
            line[x * 3] = (p & 0xFF) as u8; // B
            line[x * 3 + 1] = ((p >> 8) & 0xFF) as u8; // G
            line[x * 3 + 2] = ((p >> 16) & 0xFF) as u8; // R
        }
        file.write_all(&line)?;
    }
    file.flush()
}

/// 材质球阵：**16 颗球的声明 + 场景 + 机位 + 参数**。
///
/// 一张图把「金属度 × 粗糙度」的四角、电介质的四档、两种折射率不同的玻璃，以及一行
/// 四套 PBR 贴图（木 / 石 / 铁锈 / 铜锈）摆在一起，**每一格只改一个数**，于是「哪条公式
/// 改坏了」能一眼对上那一格。场景只有这一份：视口 / 光栅化 / 光追 / 光追-V2 都读它，
/// 渲染器不认识「玻璃球」「贴图球」这些词，只按通用材质字段与 `texture_kind` 槽位渲染。
///
/// 为什么这些球不是「材质预设」：每一颗球的六个字段都是同一条 `Sphere::new(..)` 的数字，
/// 没有类型、没有枚举、没有分支。加一颗球 = 在 `balls()` 里多写一行，渲染器不需要改。
mod balls {
    use geom23_core::math::{Color, Perspective, Vec3};
    use geom23_engine::renderer::pass::Occluder;
    use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
    use geom23_render::light::{Light, Distant};
    use geom23_render::scene::IOR_GLASS;
    use geom23_render::Camera;

    /// 球半径（米）。摆位与相机都按它算，改它一处就够。
    pub const RADIUS: f32 = 0.70;
    /// 列间距 / 行间距（米）：比直径大 0.35，球之间既不穿插也不挤在一起。
    const SPACING_X: f32 = 1.75;
    const SPACING_Y: f32 = 2.15;
    /// 球阵的列数 / 行数。
    pub const COLS: usize = 4;
    pub const ROWS: usize = 3;

    /// 地台的**线性**基色：三台渲染器共用这一块灰（网格那条经 `srgb_color` 转成 `Color`）。
    pub const GROUND_LINEAR: [f32; 3] = [0.36, 0.36, 0.38];

    /// 默认机位：站在 `-Y` 一侧、略高（`yaw = -90°` 即沿 `-Y` 看，`pitch = 16°` 略高）。
    pub const DEFAULT_YAW: f32 = -90.0;
    pub const DEFAULT_PITCH: f32 = 16.0;
    pub const DEFAULT_DIST: f32 = 13.0;

    /// 一颗球的完整声明：`metallic` / `roughness` / `ior` / `refraction` + 贴图集槽位，没有别的。
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Ball {
        /// 标签（只用来打出图说明，不参与渲染）。
        pub name: &'static str,
        /// sRGB 基色（渲染时按 `linear_of` 转线性）。
        pub diffuse_color: Color,
        pub metallic: f32,
        pub roughness: f32,
        pub ior: f32,
        /// USD `inputs:specularColor`（线性，默认 0.5 灰）。
        pub specular_color: [f32; 3],
        /// USD `inputs:useSpecularWorkflow`。
        pub use_specular_workflow: bool,
        pub refraction: f32,
        /// 贴图集槽位（场景 → 渲染器的通用材质字段）：`-1` 无贴图；`>= 0` 是贴图资产编号。
        /// 不支持贴图的渲染器用上面的数值字段兜底（带色不透明球），支持贴图的按槽位取图。
        pub texture_kind: i32,
    }

    impl Ball {
        /// 不透明的一颗：`ior` 取玻璃默认值（它此刻不参与成像，因为 `refraction = 0`）。
        const fn opaque(name: &'static str, diffuse_color: Color, metallic: f32, roughness: f32) -> Self {
            Self {
                name,
                diffuse_color,
                metallic,
                roughness,
                ior: IOR_GLASS,
                specular_color: [0.5; 3],
                use_specular_workflow: false,
                refraction: 0.0,
                texture_kind: -1,
            }
        }

        /// 透射的一颗：`refraction = 1` 全透，`ior` 决定偏折与菲涅耳。
        const fn glass(name: &'static str, diffuse_color: Color, ior: f32) -> Self {
            Self {
                name,
                diffuse_color,
                metallic: 0.0,
                roughness: 0.02,
                ior,
                specular_color: [0.5; 3],
                use_specular_workflow: false,
                refraction: 1.0,
                texture_kind: -1,
            }
        }

        /// 贴图的一颗：数值字段是给不支持贴图的渲染器兜底的近似材质，`kind` 是贴图集槽位。
        const fn textured(
            name: &'static str,
            diffuse_color: Color,
            metallic: f32,
            roughness: f32,
            kind: i32,
        ) -> Self {
            Self {
                name,
                diffuse_color,
                metallic,
                roughness,
                ior: IOR_GLASS,
                specular_color: [0.5; 3],
                use_specular_workflow: false,
                refraction: 0.0,
                texture_kind: kind,
            }
        }
    }

    /// 16 颗球：四行四列，按行排列（第 0 行在 `y` 最小的一侧，正对相机）。
    ///
    /// | 行 | 变量 | 四格 |
    /// | --- | --- | --- |
    /// | 0 金属 | 粗糙度 0.02 → 0.85 | 铬镜面 / 拉丝铝 / 磨砂钢 / 铸铁 |
    /// | 1 电介质 | 粗糙度 0.04 → 0.95 | 抛光瓷 / 塑料 / 石膏 / 橡胶 |
    /// | 2 有色与界面 | 基色与折射率 | 金 / 铜 / 玻璃 n=1.5 / 钻石 n=2.42 |
    /// | 3 贴图集 | `texture_kind` 0..3 | 木 / 石 / 铁锈 / 铜锈（数值色为兜底材质） |
    ///
    /// 第 0 行四颗的 `metallic` 都是 1：漫反射那一份必须整项为 0，所以它们的明暗**只**来自
    /// 环境与反射；一旦谁把 \(f_d\) 的 \((1-m)\) 漏掉，这一行会立刻「变灰变哑」。
    pub fn balls() -> Vec<Ball> {
        vec![
            Ball::opaque("铬镜面", Color::from_hex(0xE8EDF2), 1.0, 0.02),
            Ball::opaque("拉丝铝", Color::from_hex(0xD8DDE3), 1.0, 0.25),
            Ball::opaque("磨砂钢", Color::from_hex(0xC2C8CF), 1.0, 0.55),
            Ball::opaque("铸铁", Color::from_hex(0x8A8F96), 1.0, 0.85),
            Ball::opaque("抛光瓷", Color::from_hex(0xF5F5F2), 0.0, 0.04),
            Ball::opaque("塑料", Color::from_hex(0x5FA8D3), 0.0, 0.35),
            Ball::opaque("石膏", Color::from_hex(0xEFE9DF), 0.0, 0.80),
            Ball::opaque("橡胶", Color::from_hex(0x3A3D42), 0.0, 0.95),
            Ball::opaque("金", Color::from_hex(0xFFC24B), 1.0, 0.15),
            Ball::opaque("铜", Color::from_hex(0xE08A5A), 1.0, 0.30),
            Ball::glass("玻璃", Color::from_hex(0xF2F6FA), IOR_GLASS),
            Ball::glass("钻石", Color::from_hex(0xFAFCFF), 2.42),
            // 第 3 行：四套 PBR 贴图（`texture_kind` 0..3）；数值色是给无贴图渲染器的兜底材质。
            Ball::textured("木", Color::from_hex(0xB98A5A), 0.0, 0.65, 0),
            Ball::textured("石", Color::from_hex(0x9A9A96), 0.0, 0.85, 1),
            Ball::textured("铁锈", Color::from_hex(0x9C5B32), 0.15, 0.80, 2),
            Ball::textured("铜锈", Color::from_hex(0x5FA08A), 0.20, 0.70, 3),
        ]
    }

    /// 一行说明文字（面板读数用）：让看图的人知道每一格在验什么。
    pub fn labels() -> String {
        let names: Vec<&str> = balls().iter().map(|b| b.name).collect();
        let mut text = String::from("球阵: ");
        for (i, chunk) in names.chunks(COLS).enumerate() {
            if i > 0 {
                text.push_str(" | ");
            }
            text.push_str(&chunk.join("/"));
        }
        text
    }

    /// 一行第 `row` 列第 `col` 颗球的中心（贴地：`z = RADIUS`）。
    ///
    /// 奇数行沿 `x` 挪半格（砖缝排列）：四行四列从低机位看过去必然前后遮挡，
    /// 错开半格之后后排正好落在前排的缝里，16 颗都露得出来。
    pub fn center(row: usize, col: usize) -> Vec3 {
        let x = (col as f32 - (COLS as f32 - 1.0) * 0.5) * SPACING_X
            + if row % 2 == 1 { SPACING_X * 0.5 } else { 0.0 };
        let y = (row as f32 - (ROWS as f32 - 1.0) * 0.5) * SPACING_Y;
        Vec3::new(x, y, RADIUS)
    }

    /// 4 颗贴图球的中心：接在第 3 行（`row = ROWS`，与奇数行同样错开半格），
    /// 与 12 颗基础球拼成 4×4 完整球阵；相机目标把这一行也算进去，保证 16 颗都在画面里。
    pub fn textured_center(k: usize) -> Vec3 {
        center(ROWS, k)
    }

    /// 场景 → 渲染器通用球图元（`Occluder`）：所有渲染器共用这一份转换。
    ///
    /// 贴图身份只通过 `Occluder.texture_kind` 交给渲染器，不用负 `metallic` 之类的私约；
    /// 不支持贴图的渲染器忽略该字段，用 `diffuse_color/metallic/roughness` 数值兜底。
    pub fn occluders(list: &[Ball]) -> Vec<Occluder> {
        list.iter()
            .enumerate()
            .map(|(i, b)| {
                let (row, col) = (i / COLS, i % COLS);
                Occluder {
                    center: center(row, col),
                    radius: RADIUS,
                    diffuse_color: geom23_3d::render::raytrace::linear_of(b.diffuse_color),
                    metallic: b.metallic,
                    roughness: b.roughness,
                    ior: b.ior,
                    specular_color: b.specular_color,
                    use_specular_workflow: b.use_specular_workflow,
                    refraction: b.refraction,
                    tex: b.texture_kind,
                }
            })
            .collect()
    }

    /// 全部 16 颗球（12 基础 + 4 贴图）的重心：相机 `look_target` 用它，避免贴图行掉出画幅。
    pub fn centroid_all() -> (f32, f32) {
        let mut sx = 0.0;
        let mut sy = 0.0;
        for row in 0..ROWS {
            for col in 0..COLS {
                let c = center(row, col);
                sx += c.x;
                sy += c.y;
            }
        }
        for k in 0..COLS {
            let c = textured_center(k);
            sx += c.x;
            sy += c.y;
        }
        let n = (COLS * (ROWS + 1)) as f32;
        (sx / n, sy / n)
    }

    /// 全阵的重心（`x`、`y`）：砖缝排列让各行的 `x` 均值不一样，相机按重心看过去才居中。
    #[allow(dead_code)]
    pub fn centroid() -> (f32, f32) {
        let n = (COLS * (ROWS + 1)).max(1) as f32;
        let mut sx = 0.0;
        let mut sy = 0.0;
        for i in 0..(COLS * (ROWS + 1)) {
            let c = center(i / COLS, i % COLS);
            sx += c.x;
            sy += c.y;
        }
        (sx / n, sy / n)
    }

    /// 视线目标：球阵重心、抬到球心略上——这样地平线落在画面中偏下，球顶留得出反射的天空。
    fn look_target() -> Vec3 {
        let (cx, cy) = centroid_all();
        Vec3::new(cx, cy, 0.95)
    }

    /// 绕球阵的任意机位：`yaw` 绕 `+Z`、`pitch` 抬升角（都按度），`dist` 是到目标的距离。
    ///
    /// 用球坐标而不是「给个位置向量」：拖动改的是两个角，球坐标下就是加法，且
    /// 俯仰天然有上下限（`Orbit::PITCH_MIN` / `Orbit::PITCH_MAX`）。
    pub fn camera_at(yaw: f32, pitch: f32, dist: f32, width: usize, height: usize) -> Camera {
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        let perspective =
            Perspective::new(38.0_f32.to_radians(), aspect, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        let target = look_target();
        let yaw = yaw.to_radians();
        let pitch = pitch.to_radians();
        let dir = Vec3::new(
            pitch.cos() * yaw.cos(),
            pitch.cos() * yaw.sin(),
            pitch.sin(),
        );
        Camera::from_look_at(target + dir * dist, target, Vec3::Z, &perspective)
    }

    /// 天空：上半深灰蓝、地平浅灰    /// 天空：上半深灰蓝、地平浅灰——金属反射的「环境」就是这两端色，所以别用纯黑。
    pub fn sky() -> geom23_render::scene::Sky {
        geom23_render::scene::Sky {
            horizon: [0.42, 0.44, 0.48],
            zenith: [0.07, 0.09, 0.14],
        }
    }

    #[cfg(test)]    #[cfg(test)]
    mod tests {
        use super::*;
        use geom23_core::math::Vec2;

        /// 单测用的画幅（16:10，与窗口默认接近）。
        const W: usize = 1280;
        const H: usize = 800;

        /// 16 格铺满且无穿插：砖缝排列后行间距仍然大于直径。
        #[test]
        fn sixteen_balls_fill_the_grid_and_every_cell_is_used() {
            let list = balls();
            assert_eq!(list.len(), COLS * (ROWS + 1));
            let mut seen = Vec::new();
            for i in 0..list.len() {
                let c = center(i / COLS, i % COLS);
                for other in &seen {
                    let d = (c - *other).length();
                    assert!(d > 2.0 * RADIUS, "球阵有穿插：{d} 小于直径");
                }
                seen.push(c);
                assert!(c.z > 0.0 && (c.z - RADIUS).abs() < 1.0e-6, "球要贴地");
            }
            // 名字不许重复：标签是给人看图的索引，重名会让人对错格。
            let mut names: Vec<&str> = list.iter().map(|b| b.name).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), list.len(), "球名重复");
        }

        /// 第 0 行「只靠反射」：metallic 必须满，否则这一行就验不出 (1−m) 那条。
        #[test]
        fn metal_row_has_no_diffuse_share_at_all() {
            for b in &balls()[..COLS] {
                assert_eq!(b.metallic, 1.0, "{} 不是纯金属", b.name);
                assert_eq!(b.refraction, 0.0, "{} 不该是透射界面", b.name);
            }
        }

        /// 两颗透射样本：折射率递增、都不是金属。
        #[test]
        fn glass_cells_carry_ior_and_full_transmit() {
            let all = balls();
            let glass: Vec<&Ball> = all.iter().filter(|b| b.refraction > 0.0).collect();
            assert_eq!(glass.len(), 2, "两颗透射样本：玻璃与钻石");
            assert!(glass.iter().all(|b| b.metallic == 0.0));
            let iors: Vec<f32> = glass.iter().map(|b| b.ior).collect();
            assert!(iors[0] < iors[1], "玻璃的折射率应低于钻石：{iors:?}");
            assert!(iors.iter().all(|n| *n > 1.0));
        }

        /// 球阵与相机一次装好就能用：球数对、相机矩阵可逆（退化时 `screen_ray` 给 None，
        /// 整张图只会是天空）。
        #[test]
        fn scene_and_camera_are_usable_in_one_call() {
            let all = balls();
            assert_eq!(all.len(), COLS * (ROWS + 1));
            let cam = camera_at(DEFAULT_YAW, DEFAULT_PITCH, DEFAULT_DIST, W, H);
            assert!(cam.inverse_view_projection().is_some());
            assert!(cam.screen_ray(Vec2::ZERO).is_some());
        }

        /// 场景→渲染器的通用图元转换：16 颗球全在，4 颗带贴图槽位（0..3），其余 `-1`；
        /// 贴图身份只走 `Occluder.texture_kind`，不再用负 `metallic` 私约。
        #[test]
        fn occluders_carry_texture_slots_for_all_renderers() {
            let list = balls();
            let occ = occluders(&list);
            assert_eq!(occ.len(), COLS * (ROWS + 1));
            let textured: Vec<i32> = occ
                .iter()
                .map(|o| o.tex)
                .filter(|k| *k >= 0)
                .collect();
            assert_eq!(textured, vec![0, 1, 2, 3], "4 颗贴图球槽位应为 0..3");
            assert_eq!(
                occ.iter().filter(|o| o.tex < 0).count(),
                12,
                "其余 12 颗是纯数值 PBR 球"
            );
            assert!(
                occ.iter().all(|o| o.metallic >= 0.0 && o.metallic <= 1.0),
                "金属度必须是物理范围 0..1（不再借负值编码贴图身份）"
            );
        }

        /// 拖动真的换了镜头：角度不同 → 视线方向不同；俯仰给到极端也不翻过去。
        #[test]
        fn orbit_changes_the_view_and_stays_in_range() {
            let a = camera_at(DEFAULT_YAW, DEFAULT_PITCH, DEFAULT_DIST, W, H);
            let b = camera_at(DEFAULT_YAW + 40.0, DEFAULT_PITCH, DEFAULT_DIST, W, H);
            let (ep_a, ep_b) = (
                a.inverse_view_projection().expect("A 可逆"),
                b.inverse_view_projection().expect("B 可逆"),
            );
            let mut diff = 0.0_f32;
            for i in 0..4 {
                for j in 0..4 {
                    let d = ep_a.cols[i][j] - ep_b.cols[i][j];
                    diff += d * d;
                }
            }
            assert!(diff > 1.0e-4, "转了 40° 相机却一点没变");

            let lo = camera_at(DEFAULT_YAW, -200.0, DEFAULT_DIST, W, H);
            let hi = camera_at(DEFAULT_YAW, 200.0, DEFAULT_DIST, W, H);
            assert!(lo.inverse_view_projection().is_some());
            assert!(hi.inverse_view_projection().is_some());
        }

        /// 目标轮数默认值就是离线出图那一套，且区间外一律钳回。
        #[test]
        fn target_rounds_default_and_clamp() {
            assert_eq!(crate::Knobs::initial().target_spp(), 256);
            assert_eq!(
                crate::Knobs {
                    spp: 8.0,
                    ..crate::Knobs::initial()
                }
                .target_spp(),
                crate::SPP_MIN as usize
            );
        }

        /// 16 颗球（12 基础 + 4 贴图）互不穿插，且全部投影在默认机位画幅内（不能「没加上」）。
        #[test]
        fn all_sixteen_balls_fit_the_default_frame() {
            let mut centers: Vec<Vec3> = Vec::new();
            for row in 0..ROWS {
                for col in 0..COLS {
                    centers.push(center(row, col));
                }
            }
            for k in 0..COLS {
                centers.push(textured_center(k));
            }
            assert_eq!(centers.len(), 16);
            for i in 0..centers.len() {
                for j in (i + 1)..centers.len() {
                    let d = (centers[i] - centers[j]).length();
                    assert!(d > 2.0 * RADIUS, "球 {i} 与 {j} 穿插：{d}");
                }
            }
            let cam = camera_at(DEFAULT_YAW, DEFAULT_PITCH, DEFAULT_DIST, W, H);
            for (i, c) in centers.iter().enumerate() {
                let ndc = cam.world_to_ndc(*c).expect("球心必须在相机前方");
                assert!(
                    ndc.x.abs() < 0.92 && ndc.y.abs() < 0.92,
                    "第 {i} 颗球中心出画：ndc=({:.3}, {:.3})（画幅 {W}×{H}）",
                    ndc.x,
                    ndc.y
                );
            }
        }
    }
}

/// 三角网格：内置视口与光栅化两台渲染器吃的是**网格**，光追吃的是解析球。
///
/// 为什么球体网格只建一份、16 颗球共用：`MeshView` 只借顶点/索引切片，「哪一颗球」全在
/// 模型阵里（平移 + 缩放到半径）。建 12 份顶点等于同一组数字存 12 遍，改一次半径要改 12 处。
///
/// 为什么是 UV 球（经纬细分）而不是二十面体细分：UV 球的两极会有极点三角形，但 24×48 的
/// 密度下法线是解析算的（不是面法线平均），着色上看不出接缝；而它的顶点顺序可以按
/// 「行 × 列」直接生成，不用建半边结构。
mod meshes {
    use geom23_core::math::Mat4;
    use geom23_render::soft::MeshView;

    /// 球的经线细分数（绕 `+Z` 一圈切多少段）。
    /// `SECTORS × STACKS × 2 = 10000`：案例每颗球面数按需求钉到 10000
    /// （与 `assets/sphere_10000.mesh` 同一套经纬细分；`geom23_render::mesh::sphere(10000)` 断言一致；2026-12-15 20:16 改路径）。
    const SECTORS: usize = 100;
    /// 球的纬线细分数（从北极到南极分多少段）。
    const STACKS: usize = 50;
    /// 地台半边长（米）：比球阵（`4×1.75 × 3×2.15`）大一圈，视野转到哪都看不到地板边。
    pub const GROUND_HALF: f32 = 18.0;

    /// 一份建好的网格数据：顶点 / 法线 / 索引都是**局部空间**，球心在原点、半径 1。
    pub struct Meshes {
        sphere_pos: Vec<[f32; 3]>,
        sphere_nrm: Vec<[f32; 3]>,
        sphere_idx: Vec<u32>,
        plane_pos: Vec<[f32; 3]>,
        plane_nrm: Vec<[f32; 3]>,
        plane_idx: Vec<u32>,
    }

    impl Meshes {
        pub fn build() -> Self {
            let (mut sphere_pos, mut sphere_nrm) = (Vec::new(), Vec::new());
            for stack in 0..=STACKS {
                // θ 从北极（0）到南极（π）。
                let theta = std::f32::consts::PI * stack as f32 / STACKS as f32;
                let (sin_t, cos_t) = theta.sin_cos();
                for sector in 0..=SECTORS {
                    // φ 绕 `+Z` 一圈；`sector == SECTORS` 与 0 重合，是给 UV 接缝留的重复顶点。
                    let phi = std::f32::consts::TAU * sector as f32 / SECTORS as f32;
                    let (sin_p, cos_p) = phi.sin_cos();
                    let n = [sin_t * cos_p, sin_t * sin_p, cos_t];
                    sphere_pos.push(n);
                    sphere_nrm.push(n);
                }
            }
            let mut sphere_idx = Vec::with_capacity(STACKS * SECTORS * 6);
            let row = SECTORS + 1;
            for stack in 0..STACKS {
                for sector in 0..SECTORS {
                    let a = (stack * row + sector) as u32;
                    let b = a + 1;
                    let c = a + row as u32;
                    let d = c + 1;
                    // 两个三角形都按「逆时针朝外」排：软光栅默认两面都画，但法线背面剔除以它为准。
                    sphere_idx.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }

            // 地台：`z = 0` 的方形，法线 `+Z`（`11` §一：世界 `+Z` 向上）。
            let h = GROUND_HALF;
            let plane_pos = vec![
                [-h, -h, 0.0],
                [h, -h, 0.0],
                [h, h, 0.0],
                [-h, h, 0.0],
            ];
            let plane_nrm = vec![[0.0, 0.0, 1.0]; 4];
            let plane_idx = vec![0, 1, 2, 0, 2, 3];

            Self {
                sphere_pos,
                sphere_nrm,
                sphere_idx,
                plane_pos,
                plane_nrm,
                plane_idx,
            }
        }

        /// 单位球（半径 1、球心原点）。
        pub fn sphere(&self) -> MeshView<'_> {
            MeshView::new(&self.sphere_pos, &self.sphere_nrm, &self.sphere_idx)
        }

        /// 地台（边长 `2 × GROUND_HALF`，`z = 0`）。
        pub fn plane(&self) -> MeshView<'_> {
            MeshView::new(&self.plane_pos, &self.plane_nrm, &self.plane_idx)
        }

        /// 单位球 → 第 `row` 行第 `col` 列的球：平移到球心、缩放到半径。
        pub fn ball_model(&self, row: usize, col: usize) -> Mat4 {
            let c = super::balls::center(row, col);
            Mat4::translation(c) * Mat4::scale(super::balls::RADIUS)
        }

        /// 三角形总数（球 × 球阵 + 地台两块）：面板读数与单测都用它。
        pub fn triangles(&self) -> u64 {
            let per_sphere = (self.sphere_idx.len() / 3) as u64;
            per_sphere * (super::balls::COLS * (super::balls::ROWS + 1)) as u64
                + (self.plane_idx.len() / 3) as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 面板分组必须**逐行对上** `KNOBS`：加起来不等于行数，`demo_ui` 会整表平铺（砸掉分组标题）。
    #[test]
    fn panel_groups_cover_every_knob_exactly_once() {
        assert_eq!(GROUPS.iter().map(|g| g.1).sum::<usize>(), KNOBS.len());
    }

    /// 每个可调项都要能读能写：读到的就是写进去的（面板滑条靠这条才不会「拖了不动」）。
    #[test]
    fn every_knob_round_trips() {
        let mut k = Knobs::initial();
        for (key, ..) in KNOBS {
            set_knob(key, 0.42, &mut k);
            assert!((knob(key, &k) - 0.42).abs() < 1.0e-6, "{key} 写回失败");
        }
    }

    /// 参数进得了灯表：改了太阳强度与环境光，喂给渲染器的灯必须真是新值。
    #[test]
    fn knobs_reach_the_lights() {
        let mut k = Knobs::initial();
        k.sun_intensity = 3.5;
        k.ambient = 0.7;
        let v = Viewer::new(k, Bench::Raytrace, Chain::Cpu);
        let lights = v.lights();
        match &lights[0] {
            Light::Distant(s) => assert!((s.intensity - 3.5).abs() < 1.0e-6, "太阳强度没进灯"),
            _ => panic!("第一盏应当是平行光"),
        }
        assert!(matches!(lights[1], Light::Dome(_)), "第二盏应当是穹顶光");
    }

    /// 「太阳角直径」旋钮必须真的到达 `Distant.angle_deg`（USD `DistantLight.inputs:angle`）：
    /// 默认是真实太阳的 0.53°，拖到 2.0 后灯上也必须是 2.0；量程 0.1..10°，默认值落在其中。
    #[test]
    fn sun_knob_reaches_distant() {
        let v = Viewer::new(Knobs::initial(), Bench::Raytrace, Chain::Cpu);
        assert!(
            (v.sun().angle_deg - 0.53).abs() < 1.0e-6,
            "默认角直径应为 0.53°，实际 {}",
            v.sun().angle_deg
        );

        let mut k = Knobs::initial();
        k.sun_radius = 2.0;
        let v = Viewer::new(k, Bench::Raytrace, Chain::Cpu);
        assert!(
            (v.sun().angle_deg - 2.0).abs() < 1.0e-6,
            "旋钮 2.0 没到达太阳，实际 {}",
            v.sun().angle_deg
        );

        let row = KNOBS
            .iter()
            .find(|(key, ..)| *key == "sun_radius")
            .expect("KNOBS 表里应有 sun_radius 行");
        assert_eq!(row.3, 0.1, "sun_radius 下限应为 0.1°");
        assert_eq!(row.4, 10.0, "sun_radius 上限应为 10.0°");
        let default_angle = Knobs::initial().sun_radius;
        assert!(
            default_angle >= row.3 && default_angle <= row.4,
            "默认角直径 {default_angle} 应落在量程 0.1..10 内"
        );
    }

    /// 执行链键位稳定：面板回写与 `1/2/3` 走同一套键（改文案不改行为）。
    #[test]
    fn chain_keys_round_trip() {
        for c in Chain::ALL {
            assert_eq!(Chain::from_key(c.key()), Some(c));
            assert_eq!(c.api().is_none(), c == Chain::Cpu);
        }
    }

    /// 选 GPU 档必须把面板最小化：交换链独占客户区，面板贴不上（看不见的面板等于没有），
    /// 留着它们只会让用户以为「点一下就坏了」。CPU 档不替用户还原面板（收着就是收着）。
    #[test]
    fn gpu_view_kind_minimizes_panels() {
        let mut v = Viewer::new(Knobs::initial(), Bench::Viewport, Chain::Cpu);
        assert!(v.panel.minimized, "开局只有性能参数展开");
        assert!(!v.perf_panel.minimized, "性能参数默认在右边展开");
        Host::pick(&mut v, "vp_kind", "vulkan");
        assert_eq!(v.vp_kind, ViewKind::Vulkan);
        assert!(v.panel.minimized && v.perf_panel.minimized, "GPU 档还留着面板");
        Host::pick(&mut v, "vp_kind", "cpu");
        assert_eq!(v.vp_kind, ViewKind::Cpu);
        assert!(v.panel.minimized, "CPU 档不该替用户把面板展开");
    }

    /// 复现脚本的键都必须在各自维度的表里能查到（脚本不许点出面板上不存在的按钮）。
    #[test]
    fn script_keys_exist_in_their_dims() {
        for (dim, key) in [
            ("bench", "viewport"),
            ("bench", "raster"),
            ("bench", "rt"),
            ("chain", "vk"),
            ("vp_mode", "wire"),
            ("vp_kind", "vulkan"),
            ("raster_class", "lightmap"),
        ] {
            let dim = static_dim(dim).expect("维度名要静态化");
            assert!(static_key(dim, key).is_some(), "{dim}={key} 查不到");
        }
        assert!(static_dim("nope").is_none());
        assert!(static_key("bench", "nope").is_none());
    }

    /// 目标轮数只有**一条**滑条：拖它就是改累积目标（128..4096），面板上不许再冒出第二条
    /// 「迭代次数」；区间外的值一律钳回。
    #[test]
    fn target_rounds_knob_drives_the_accumulator() {
        let mut v = Viewer::new(Knobs::initial(), Bench::Raytrace, Chain::Cpu);
        let ps = Host::params(&v);
        let it = ps.iter().find(|p| p.key == "spp").expect("应有目标轮数滑条");
        assert_eq!((it.min, it.max), (SPP_MIN, SPP_MAX));
        assert!(!it.readonly);
        assert!(ps.iter().all(|p| p.key != "v2_iters"), "面板上还有第二条目标轮数");
        assert_eq!(
            Host::groups(&v).iter().map(|x| x.1).sum::<usize>(),
            ps.len(),
            "分组行数必须覆盖参数行数"
        );
        Host::set_param(&mut v, "spp", 4096.0);
        assert_eq!(v.knobs.spp, 4096.0);
        assert_eq!(v.target_spp, 4096, "拖滑条要当场改累积目标");
        assert_eq!(
            Host::progress_row(&v),
            Some(("当前轮数/目标轮数", "0/4096".to_owned()))
        );

        // 区间外的值一律钳回 128..4096（命令行 `--spp 8` 也走同一条钳位）。
        let mut v = Viewer::new(Knobs::initial(), Bench::Raytrace, Chain::Cpu);
        Host::set_param(&mut v, "spp", 8.0);
        assert_eq!(v.knobs.spp, SPP_MIN);
        assert_eq!(v.target_spp, SPP_MIN as usize);
        Host::set_param(&mut v, "spp", 9999.0);
        assert_eq!(v.knobs.spp, SPP_MAX);
    }
}


