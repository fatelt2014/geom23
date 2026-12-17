// USD 符合性待核：未过契约 §21 三闸
//! E 组（渲染质量）的测试案例：FXAA 三档每帧成本对照——关 / 全分辨率 / 半分辨率。
//!
//! 对应条目：#29（后期链）、#30（IBL/AA 策略）、#31（光追）、#32（SSR）、#37、#42（FXAA 超预算）。
//! 本案例只出 #42 直接相关的三档对照；#29/#31/#32/#37 尚未接进这条取数路径，不在这里造数。
//!
//! 跑法：
//! ```text
//! cargo run -p geom23-demo-performancetest --bin pt-e-render --release
//! $env:GEOM23_WIDTH=1280
//! $env:GEOM23_HEIGHT=800
//! $env:GEOM23_FRAMES=660
//! ```
//!
//! 口径：§7.1（600 帧窗口 / 丢前 60 / 中位 / p99 最近秩 / 卡顿 = 中位 2 倍）。
//! 三档在同一进程、同一场景、同一相机、同一输出分辨率下依次跑完，避免跨进程噪声。
//!
//! 渲染与后处理全部走库内现成接口，案例层不写 shader / 软光栅后处理：
//! - 几何：SDK `geom23-3d` 的图元（地面 + 斜放立方体 + 细杆）；
//! - 出图：SDK `geom23-render::soft::SoftRenderer`（CPU 软光栅，设备无关参考实现）；
//! - 全分辨率 FXAA：装配台 `AaStage::finish`，FXAA 在输出分辨率缓冲上跑；
//! - 半分辨率 FXAA：SDK `aa::fxaa_source_then_upscale`——FXAA 先在半分辨率缓冲上算
//!   （AA 像素量按源面积计，半分辨率即 1/4），再复用 SSAA 块平均上采样回输出分辨率；
//! - FXAA 像素算子只有 SDK `render::aa` 一份，案例层不另写后处理。
//!
//! 取不到的部分如实说明：库内没有「GPU 侧全屏 FXAA pass」的公开入口；本案例量的是
//! 同一算法的 CPU 参考实现 + 装配台/半分辨率通路，三档相对增量可用来判「半分辨率 FXAA
//! 是否等比例省下来」，GPU 绝对毫秒由窗口档出。

use geom23_3d::material::texture::TextureChainPolicy;
use geom23_core::math::{Color, Mat4, Quat, Vec3};
use geom23_engine::renderer::pass::{Body, Input, Kind as PassKind};
use geom23_engine::renderer::pass::Renderer as Plugin;
use geom23_pipeline::raytrace_v2::plugin::RaytraceV2;
use geom23_render::post::Chain;
use geom23_demo_performancetest as pt;
use geom23_render::aa::stage::{scaled_render_size, upscale_source_to_output};
use geom23_render::aa::{AaStage, FxaaDesc, Plan as AaPlan, TaaDesc};
use geom23_render::ibl::{ShIrradiance, environment_shade};

use geom23_render::soft::{Cull, SoftRenderer};
use geom23_render::ssr::{SharedDepth, march_frame};
use geom23_render::{Camera, Light};
use std::time::Instant;

/// 环境光标量：与内置视口同口径，背光面不纯黑。
const AMBIENT: f32 = 0.45;

/// 一盏太阳：方向、颜色、强度全部由 SDK 灯类型给，案例不自造光照常量。
fn sun() -> Light {
    Light::default()
}

/// 一件要画的几何：烘焙好的网格（SoA 镜像自持）+ 模型阵 + 基色。
struct Item {
    mesh: geom23_3d::Mesh,
    model: Mat4,
    base: Color,
}

/// 场景：一块细分地面 + 四只斜放立方体 + 三根细杆（斜边与细杆是锯齿的两大来源）。
///
/// 为什么几何是死的：同一机位在三档之间唯一变量是 FXAA 通路；几何动了，三档就不可比。
struct Scene {
    items: Vec<Item>,
}

impl Scene {
    fn build() -> Self {
        let mut items: Vec<Item> = Vec::new();

        // 地面：细分到足够密，软光栅不做近平面裁剪时整块大四边形也不会丢。
        let plane = geom23_3d::geom::primitive::plane(14.0, 0.0).subdivide(16);
        items.push(Item {
            mesh: plane,
            model: Mat4::IDENTITY,
            base: Color::from_hex(0x6B7280),
        });

        // 四只斜放立方体：每只绕 +Z 转一个角度，四条竖直边在屏幕上都是斜的。
        let palette = [
            Color::from_hex(0xE4843A),
            Color::from_hex(0x4FA3D1),
            Color::from_hex(0x8FCB5A),
            Color::from_hex(0xD9C43F),
        ];
        for i in 0..4 {
            let a = i as f32 / 4.0 * std::f32::consts::TAU + 0.35;
            let pos = Vec3::new(a.cos() * 2.2, a.sin() * 2.2, 0.42);
            let yaw = 30.0_f32.to_radians() + i as f32 * 15.0_f32.to_radians();
            let model = Mat4::from_trs(
                pos,
                Quat::from_axis_angle(Vec3::Z, yaw),
                Vec3::new(1.0, 1.0, 1.0),
            );
            let cube = geom23_3d::geom::primitive::cube(0.42);
            items.push(Item {
                mesh: cube,
                model,
                base: palette[i % palette.len()],
            });
        }

        // 三根细杆：直径只有几个像素，正是 FXAA 与全分辨率差别最明显的地方。
        for k in 0..3 {
            let r = [0.35_f32, 1.1, 2.0][k];
            let pos = Vec3::new(-3.4 + k as f32 * 1.6, -2.6, 0.0);
            let model = Mat4::from_trs(
                pos,
                Quat::from_axis_angle(Vec3::Z, 0.2 * k as f32),
                Vec3::new(0.02, 0.02, r),
            );
            let pole = geom23_3d::geom::primitive::cube(1.0).subdivide(1);
            items.push(Item {
                mesh: pole,
                model,
                base: Color::from_hex(0xE8E8E8),
            });
        }

        Self { items }
    }
}

/// 三档主对照 + 一个半分辨率上采样对照：
/// 关 / 全分辨率 FXAA / 半分辨率 FXAA（FXAA 先在半缓冲算，再上采样到输出）；
/// `HalfUpscale` 是只上采样不开 FXAA 的对照，用来把「源分辨率 FXAA」的成本单独量出来。
enum Tier {
    Off,
    FxaaFull,
    FxaaHalf,
    HalfUpscale,
}

/// 一档计划：`off` 全关；`fxaa` 只开屏幕空间 FXAA（无 TAA / SSAA / MSAA）。
fn plan_off() -> AaPlan {
    let mut p = AaPlan::OFF;
    p.fxaa = false;
    p
}

fn plan_fxaa() -> AaPlan {
    let mut p = AaPlan::OFF;
    p.fxaa = true;
    p
}

/// 跑一档：同场景同相机连跑 `frames` 帧 → 回收每帧 CPU 成本。
///
/// `render` 为软目标尺寸：全分辨率档 = 输出分辨率；半分辨率档 = 输出分辨率的一半。
/// - 关 / 全分辨率：走装配台 `AaStage::finish`（全分辨率 FXAA 在输出缓冲上跑）。
/// - 半分辨率：走 SDK `fxaa_source_then_upscale`——FXAA 先在半分辨率缓冲上算（AA 像素量
///   按源面积计，半分辨率即 1/4），再复用 SSAA 块平均上采样回输出分辨率。
fn run_tier(
    scene: &Scene,
    cam: &Camera,
    out: (usize, usize),
    render: (usize, usize),
    tier: Tier,
    frames: usize,
    deadline: &pt::Budget,
) -> Vec<f32> {
    let mut soft = SoftRenderer::new(render.0.max(1) as u32, render.1.max(1) as u32);
    soft.set_cull(Cull::Back);

    let plan = match tier {
        Tier::Off | Tier::HalfUpscale => plan_off(),
        Tier::FxaaFull | Tier::FxaaHalf => plan_fxaa(),
    };
    let mut stage = AaStage::new();
    stage.set_plan(plan);
    stage.set_desc(TaaDesc::default(), FxaaDesc::default());
    // 只上采样对照档的全分辨率输出缓冲（帧间复用，不每帧分配）。
    let mut out_full = vec![0xFF00_0000u32; out.0 * out.1];

    let mut cpu_ms: Vec<f32> = Vec::with_capacity(frames);
    let lights = [
        sun(),
        geom23_render::Light::Dome(geom23_render::light::Dome::new(
            geom23_core::math::Color::WHITE,
            AMBIENT,
        )),
    ];
    for _ in 0..frames {
        // #58：本档的墙钟切片到点就收尾，至少留 1 帧，保证每档都有数。
        if deadline.expired() && !cpu_ms.is_empty() {
            break;
        }
        let t = Instant::now();
        soft.set_eye(cam.eye());
        let vp = cam.view_projection();
        for it in &scene.items {
            let mesh = it.mesh.view();
            soft.draw_mesh_lit(&mesh, &it.model, vp, &lights, it.base);
        }
        let src = soft.target().pixels();
        match tier {
            Tier::Off | Tier::FxaaFull => {
                // 视口一次性入口：finish + advance（全分辨率 FXAA 在输出缓冲上跑）。
                let _ = stage.render_frame(src, render.0, render.1, out.0, out.1, false);
            }
            Tier::FxaaHalf => {
                // #42 半分辨率通路：FXAA 在源（半分辨率）缓冲上算，再块平均上采样。
                let _ = stage.render_frame(src, render.0, render.1, out.0, out.1, true);
            }
            Tier::HalfUpscale => {
                // 对照：同样半分辨率渲染 + 上采样，但不开 FXAA。
                let _ = upscale_source_to_output(
                    src,
                    render.0,
                    render.1,
                    &mut out_full,
                    out.0,
                    out.1,
                    0,
                );
            }
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        cpu_ms.push(ms as f32);
    }
    cpu_ms
}

/// 取一份样本的中位数与 p99（最近秩，与 `Report` 同一把尺子），丢前 `WARMUP_FRAMES`。
fn med_p99(ms: &[f32]) -> (f32, f32) {
    let warm = ms.len().saturating_sub(1).min(pt::WARMUP_FRAMES);
    let mut x: Vec<f32> = ms[warm..].to_vec();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = x.len();
    let median = x[n / 2];
    let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
    let p99 = x[(rank - 1).min(n - 1)];
    (median, p99)
}

/// #32 IBL CPU 参考段：640×400 每像素走一遍 `environment_shade`
/// （9 阶球谐漫反射 + Split-Sum 镜面近似）。这是纯函数像素成本，不是 viewport 接线、不是 GPU 毫秒。
fn run_ibl_reference(frames: usize, deadline: &pt::Budget) {
    const W: usize = 640;
    const H: usize = 400;
    let mut sh = ShIrradiance::default();
    for c in 0..3 {
        sh.rgb[c][0] = 0.35;
        sh.rgb[c][1] = 0.12;
    }
    let mut ms = Vec::with_capacity(frames);
    let mut sink = 0.0f32;
    for _ in 0..frames {
        if deadline.expired() && !ms.is_empty() {
            break;
        }
        let t = Instant::now();
        let mut sum = 0.0f32;
        for y in 0..H {
            for x in 0..W {
                let nx = (x as f32 / W as f32) * 2.0 - 1.0;
                let ny = (y as f32 / H as f32) * 2.0 - 1.0;
                let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
                let rough = 0.15 + 0.6 * (((x + y) % 7) as f32) / 7.0;
                let c = environment_shade(
                    [0.7, 0.6, 0.5],
                    [nx, ny, nz],
                    [0.0, 0.0, 1.0],
                    rough,
                    [0.04, 0.04, 0.04],
                    &sh,
                    Some([0.9, 0.85, 0.75]),
                    Some(1.0),
                );
                sum += c[0] + c[1] + c[2];
            }
        }
        sink += sum;
        ms.push((t.elapsed().as_secs_f64() * 1000.0) as f32);
    }
    std::hint::black_box(sink);
    let mut r = pt::Report::new("e/ibl-cpu-ref").for_items(&["#32"]);
    for m in &ms {
        r.push_cpu_ms(*m);
    }
    r.print();
    println!(
        "参考段：IBL 640x400 每像素 SH 漫反射 + Split-Sum 镜面（CPU 参考；viewport 接线待 B）。"
    );
}

/// #32 SSR CPU 参考段：640×400 合成深度（右半前景），每像素 12 步屏幕步进。
/// 只量 `ssr::march_frame` 的步进成本；颜色回贴/模糊在帧图层，不在本函数。
fn run_ssr_reference(frames: usize, deadline: &pt::Budget) {
    const W: usize = 640;
    const H: usize = 400;
    let mut depth = vec![0.9f32; W * H];
    for y in 0..H {
        for x in W / 2..W {
            depth[y * W + x] = 0.1;
        }
    }
    let d = SharedDepth {
        depth: &depth,
        w: W,
        h: H,
        reverse_z: false,
    };
    let mut hits = Vec::new();
    let mut ms = Vec::with_capacity(frames);
    let mut sink = 0usize;
    for _ in 0..frames {
        if deadline.expired() && !ms.is_empty() {
            break;
        }
        let t = Instant::now();
        let n = march_frame(
            &d,
            12,
            0.05,
            |_, y| ((1.0, y as f32 + 0.5), (6.0, 0.0)),
            &mut hits,
        );
        sink += n;
        ms.push((t.elapsed().as_secs_f64() * 1000.0) as f32);
    }
    std::hint::black_box(sink);
    let mut r = pt::Report::new("e/ssr-cpu-ref").for_items(&["#32"]);
    for m in &ms {
        r.push_cpu_ms(*m);
    }
    r.print();
    println!("参考段：SSR 640x400、12 步/像素、合成深度（CPU 参考；HiZ/颜色回贴待装配）。");
}

/// #31 光追基准的三档：每帧重置（稳态重算成本）/ 半幅降采样（拖拽档成本）/ 连续累积（渐进档成本）。
///
/// 内核是货架的**光线追踪渲染器**（`01_renderer/raytrace_v2`，完整路径追踪）；本案例只把
/// E 组同一份几何折成 `pass::Input`，不碰内核、不碰 BVH、不碰参数表。
/// 内核是货架的光线追踪渲染器（完整路径追踪）；本节量的是「重置 / 降采样 / 累积」三种调用方式，
/// 三档语义不变：重置 / 降采样 / 累积。
enum RtMode {
    /// 每帧 `invalidate()` 后整幅重算——量的是「稳态重算」成本。
    Idle,
    /// 半幅重算——量的是「拖拽期降采样」省下来多少。
    DragHalf,
    /// 不 `invalidate()`，连续调——量的是「渐进累积」每轮增量。
    Accumulate,
}

fn run_rt_loop(
    scene: &Scene,
    camera: &Camera,
    frames: usize,
    (w, h): (usize, usize),
    mode: RtMode,
    deadline: &pt::Budget,
) -> Vec<f32> {
    // 地面 = 场景第一件（`Scene::build` 的地面平面），其余进 `bodies`；避免同一块几何算两遍。
    let ground = scene.items[0].mesh.view();
    let mut bodies: Vec<Body<'_>> = Vec::with_capacity(scene.items.len() - 1);
    for it in &scene.items[1..] {
        bodies.push(Body {
            view: it.mesh.view(),
            model: it.model,
            diffuse_color: geom23_3d::render::raytrace::linear_of(it.base),
            metallic: 0.0,
            roughness: 0.55,
            ior: 1.5,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 0.0,
            tex: -1,
        });
    }
    let lights = [sun()];
    let dir = Vec3::Z;
    let vp = camera.view_projection();
    // 后期链全关：本段量的是光追内核本身，抗锯齿归 FXAA 三档。
    let post = Chain::OFF;
    let sky = geom23_render::Sky {
        horizon: [0.55, 0.62, 0.72],
        zenith: [0.25, 0.42, 0.72],
    };
    let mut rt = RaytraceV2::new();
    // 轮数压到 4：本段量的是「一次重置后跑完」的成本，不是收敛质量。
    let _ = rt.set_target_rounds(4.0);

    let mut ms = Vec::with_capacity(frames);
    let mut stamp = 0u64;
    for _ in 0..frames {
        if deadline.expired() && !ms.is_empty() {
            break;
        }
        stamp = stamp.wrapping_add(1);
        if !matches!(mode, RtMode::Accumulate) {
            rt.invalidate();
        }
        let input = Input {
            view_projection: &vp,
            camera,
            lights: &lights,
            sky,
            dir,
            ground,
            ground_diffuse_color: Color::from_hex(0x6B7280),
            ground_metallic: 0.0,
            ground_roughness: 0.85,
            bodies: &bodies,
            occluders: &[],
            textures: &[],
            stamp,
            ground_half: 14.0,
            plane_z: 0.0,
            pixels: (w as u32, h as u32),
            kind: PassKind::Cpu,
            post: &post,
        };
        let t = Instant::now();
        let (img, iw, ih) = rt.render_bgra(&input);
        ms.push((t.elapsed().as_secs_f64() * 1000.0) as f32);
        std::hint::black_box((img.len(), iw, ih));
    }
    ms
}

/// #31 三档：全幅重置重算、半幅降采样重算、全幅连续累积。
fn run_raytrace_reference(scene: &Scene, camera: &Camera, frames: usize, parent: &pt::Budget) {
    const FULL_W: usize = 320;
    const FULL_H: usize = 200;
    let (half_w, half_h) = scaled_render_size(FULL_W, FULL_H, 2);
    // #58：光追三段各占一份切片，避免 idle（每帧最贵）把后面两段的时间吃光。
    let mut left = 3usize;

    left -= 1;
    let pb_idle = parent.phase_budget(left);
    let idle = run_rt_loop(scene, camera, frames, (FULL_W, FULL_H), RtMode::Idle, &pb_idle);
    let mut r_idle = pt::Report::new("e/rt-idle").for_items(&["#31"]);
    for m in &idle {
        r_idle.push_cpu_ms(*m);
    }
    r_idle.print();
    println!("{}", pb_idle.note());
    println!("参考段：光线追踪渲染器 idle {FULL_W}x{FULL_H}、目标 4 轮/帧、每帧 reset 重算（CPU 档）。");

    left -= 1;
    let pb_drag = parent.phase_budget(left);
    let drag = run_rt_loop(scene, camera, frames, (half_w, half_h), RtMode::DragHalf, &pb_drag);
    let mut r_drag = pt::Report::new("e/rt-drag-half").for_items(&["#31"]);
    for m in &drag {
        r_drag.push_cpu_ms(*m);
    }
    r_drag.print();
    println!("{}", pb_drag.note());
    println!(
        "参考段：光线追踪渲染器拖拽降采样 {half_w}x{half_h}（同机位同场景，像素量 1/4；CPU 档）。"
    );

    left -= 1;
    let pb_accum = parent.phase_budget(left);
    let accum = run_rt_loop(scene, camera, frames, (FULL_W, FULL_H), RtMode::Accumulate, &pb_accum);
    let mut r_accum = pt::Report::new("e/rt-accumulate").for_items(&["#31"]);
    for m in &accum {
        r_accum.push_cpu_ms(*m);
    }
    r_accum.print();
    println!("{}", pb_accum.note());
    println!("参考段：光线追踪渲染器连续累积（不 reset，跑满目标轮数后停在完成图；CPU 档）。");
}

fn main() {
    pt::remind_read_ledger('E');

    let w = pt::env_usize("GEOM23_WIDTH", 1280);
    let h = pt::env_usize("GEOM23_HEIGHT", 800);
    let frames = pt::env_usize("GEOM23_FRAMES", pt::WARMUP_FRAMES + pt::WINDOW_FRAMES);
    // 30 秒硬门禁（#58）：四档 FXAA + IBL + SSR + 光追三段 = 9 段，各占一份墙钟切片。
    let budget = pt::Budget::new();
    let mut left = 9usize;

    // 半分辨率：单边取一半，最小 1 像素；输出分辨率三档一致。走 SDK 策略入口。
    let (hw, hh) = scaled_render_size(w, h, 2);

    let scene = Scene::build();
    let items = scene.items.len();
    let eye = Vec3::new(0.0, -6.0, 3.4);
    let camera = Camera::from_eye_target(
        eye,
        Vec3::new(0.0, 0.0, 0.4),
        Vec3::new(0.0, 0.0, 1.0),
        w as f32 / h as f32,
    );

    println!(
        "场景：E/render FXAA 三档对照 · 实例 {items} · 机位 eye ({:.1},{:.1},{:.1}) · 输出 {w}x{h} · 半分辨率 {hw}x{hh} · 帧 {frames}（含预热 {}）",
        eye.x, eye.y, eye.z,
        pt::WARMUP_FRAMES
    );

    // 档一：FXAA 关。
    left -= 1;
    let pb_off = budget.phase_budget(left);
    let mut r_off = pt::Report::new("e/fxaa-off").for_items(&["#42"]);
    let off_ms = run_tier(&scene, &camera, (w, h), (w, h), Tier::Off, frames, &pb_off);
    for ms in &off_ms {
        r_off.push_cpu_ms(*ms);
    }
    r_off.print();
    println!("{}", pb_off.note());

    // 档二：FXAA 开·全分辨率（软目标 = 输出分辨率，FXAA 在输出缓冲上跑）。
    left -= 1;
    let pb_full = budget.phase_budget(left);
    let mut r_full = pt::Report::new("e/fxaa-full").for_items(&["#42"]);
    let full_ms = run_tier(&scene, &camera, (w, h), (w, h), Tier::FxaaFull, frames, &pb_full);
    for ms in &full_ms {
        r_full.push_cpu_ms(*ms);
    }
    r_full.print();
    println!("{}", pb_full.note());

    // 档三：FXAA 开·半分辨率（FXAA 先在半分辨率缓冲算，再上采样回输出分辨率）。
    left -= 1;
    let pb_half = budget.phase_budget(left);
    let mut r_half = pt::Report::new("e/fxaa-half").for_items(&["#42"]);
    let half_ms = run_tier(&scene, &camera, (w, h), (hw, hh), Tier::FxaaHalf, frames, &pb_half);
    for ms in &half_ms {
        r_half.push_cpu_ms(*ms);
    }
    r_half.print();
    println!("{}", pb_half.note());

    // 对照档：半分辨率渲染 + 上采样，但不开 FXAA。把「半分辨率 FXAA」的增量与上采样分开。
    left -= 1;
    let pb_up = budget.phase_budget(left);
    let mut r_up = pt::Report::new("e/half-upscale").for_items(&["#42"]);
    let up_ms = run_tier(&scene, &camera, (w, h), (hw, hh), Tier::HalfUpscale, frames, &pb_up);
    for ms in &up_ms {
        r_up.push_cpu_ms(*ms);
    }
    r_up.print();
    println!("{}", pb_up.note());

    // 增量对照：中位成本，相对「关」的毫秒增量。另起一行，不混进 Report 汇总行。
    let (off_med, _) = med_p99(&off_ms);
    let (full_med, _) = med_p99(&full_ms);
    let (half_med, _) = med_p99(&half_ms);
    let (up_med, _) = med_p99(&up_ms);
    println!(
        "增量对照（中位，相对 FXAA 关）：全分辨率 {full_med:.3} ms（+{:.3} ms/帧）· 半分辨率 {half_med:.3} ms（+{:.3} ms/帧）· 半分辨率仅上采样 {up_med:.3} ms（+{:.3} ms/帧）· 关 {off_med:.3} ms/帧",
        full_med - off_med,
        half_med - off_med,
        up_med - off_med,
    );
    println!(
        "半分辨率 FXAA 自身增量（半分辨率开 FXAA − 半分辨率仅上采样，同渲染分辨率）：{:.3} ms/帧；\
         全分辨率 FXAA 增量（全分辨率开 − 全分辨率关）：{:.3} ms/帧。两把尺子都是 CPU 参考实现，\
         与 GPU 全屏 FXAA 绝对毫秒不可相减。",
        half_med - up_med,
        full_med - off_med,
    );

    // #29 纹理链策略：构造 + 校验一次（真实调用点；mip 生成/压缩编码在 gpu 侧，本 bin 无依赖，不出数）。
    let chain = TextureChainPolicy::pbr_default(4096, 2048);
    assert!(chain.validate().is_ok(), "2K 纹理链策略必须通过校验");
    println!(
        "#29 纹理链策略：{}x{} 夹到 {}x{}，mip={}，三线性={}，各向异性 {}x（构造+校验已调用；\
         mip 生成/压缩/显存池在 gpu/resource 侧，本案例不量）。",
        4096,
        2048,
        chain.texture.width,
        chain.texture.height,
        chain.texture.mips,
        chain.sampler.is_trilinear(),
        chain.sampler.anisotropy,
    );

    // #32 环境光 / SSR 的 CPU 参考实现成本（独立于软光栅三档，不混进 FXAA 帧时间）。
    left -= 1;
    let pb_ibl = budget.phase_budget(left);
    run_ibl_reference(frames, &pb_ibl);
    println!("{}", pb_ibl.note());
    left -= 1;
    let pb_ssr = budget.phase_budget(left);
    run_ssr_reference(frames, &pb_ssr);
    println!("{}", pb_ssr.note());

    // #31 光追三档：全幅重置重算 / 半幅降采样 / 连续累积，各出中位与 p99。
    run_raytrace_reference(&scene, &camera, frames, &budget);

    println!(
        "口径与未测：FXAA 三档 + 半分辨率上采样对照是同一软光栅场景、同进程、660 帧（丢前 60）；\
         IBL/SSR/光追为独立 CPU 参考段（分辨率见各行），不是 viewport 接线、也不是 GPU 毫秒。\
         GPU 侧全屏 FXAA 绝对毫秒库内无公开入口（由窗口档 geom23-demo-geometry-pipeline 出），不得与本案例相减。\
         #30/#32 的 viewport 接线、#29 的材质装配消费、#31 的拖拽切换（视口档）均待 B/装配侧接一行；\
         #37 无鸿蒙真机/NDK，鸿蒙列无法出数，不编数。"
    );
}
