// USD 符合性待核：未过契约 §21 三闸
//! A 组（度量与门禁）的测试案例：空场景与最小面板的帧成本，外加「毫秒打印 vs 原始纳秒」对照。
//!
//! 对应条目：#1（帧耗时口径）、#2（p99）、#3（GPU 时间口径/降级）、#34（台架）、
//! #35（卡顿归因快照）、#36（假读数）、#39、#40、#41、#43（下限判据）。
//!
//! 跑法：
//! ```text
//! cargo run -p geom23-demo-performancetest --bin pt-a-measure --release
//! $env:GEOM23_WIDTH=1280
//! $env:GEOM23_HEIGHT=800
//! $env:GEOM23_FRAMES=660
//! ```
//!
//! 口径：§7.1（600 帧窗口 / 丢前 60 / 中位 / p99 最近秩 / 卡顿 = 中位 2 倍）。
//! 为什么这里专治 #43：汇总行按两位/三位小数打印，0.19 ms 以下会被打成 `0.00`，
//! 于是「探针坏了」与「这一帧真的不要钱」在日志里长得一模一样。本案例同帧两写，
//! 一行毫秒、一行纳秒，读数下限一眼可见。
//!
//! #35：卡顿事件附带 draw / upload / alloc 三类快照（alloc 来自计数分配器的每帧增量）。
//! #3：本案例是 CPU 软渲染，没有每帧 GPU 时间戳；结尾如实打印降级路径与运行时探测，
//! 不把 0 当 GPU 实测。
//! #43：中位原始纳秒贴 500 ns 打印下限时，案例以退出码 2 报「未证实」，不判达标。

// 稳态零分配计数分配器（#35 的 alloc 快照来源）。它是 tools/ 下的工具文件，不是 crate；
// 仅本 bin include，不进 lib、不影响其它案例。
include!("../../../../tools/steady_alloc/mod.rs");

use geom23_core::time::{
    floor_verdict, FloorVerdict, FrameStats, StutterSnapshot, BENCH_WINDOW,
};
use geom23_demo_performancetest as pt;
use geom23_render::soft::SoftRenderer;
use std::time::{Duration, Instant};

fn main() {
    pt::remind_read_ledger('A');

    let w = pt::env_usize("GEOM23_WIDTH", 1280);
    let h = pt::env_usize("GEOM23_HEIGHT", 800);
    let frames = pt::env_usize("GEOM23_FRAMES", pt::WARMUP_FRAMES + pt::WINDOW_FRAMES);
    // 30 秒硬门禁（#58）：默认 30 s 到点即收尾出数（快照档），GEOM23_PT_DEADLINE_S=0 才跑满 frames。
    let budget = pt::Budget::new();

    println!(
        "场景：A/measure 软渲染 · 分辨率 {w}x{h} · 帧 {frames}（含预热 {}）· 线程 {}",
        pt::WARMUP_FRAMES,
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    );

    let mut floor_clamped = false;

    // ── 档一：空场景（只清色 + 清深度，一帧的固定成本下界） ──
    let mut r_empty = pt::Report::new("a/empty").for_items(&["#1", "#2", "#43"]);
    let mut raw_ns: Vec<u64> = Vec::with_capacity(frames);
    // #35：与 Report 同窗口（600 帧、丢前 60）的卡顿归因统计器。
    let mut fs_empty = FrameStats::new(BENCH_WINDOW);
    let pb = budget.phase_budget(2);
    {
        let mut sr = SoftRenderer::new(w as u32, h as u32);
        for frame in 0..frames {
            if pb.expired() {
                break;
            }
            let alloc_before = ALLOC_COUNT.load(Relaxed);
            let t = Instant::now();
            sr.begin_frame(geom23_core::math::Color::BLACK);
            let el = t.elapsed();
            let ns = el.as_nanos() as u64;
            let alloc_after = ALLOC_COUNT.load(Relaxed);
            r_empty.push_cpu_ms((el.as_secs_f64() * 1000.0) as f32);
            raw_ns.push(ns);
            if frame >= pt::WARMUP_FRAMES {
                // CPU 软渲染：没有 GPU draw 下发与上传；draw 记案例提交的 draw_mesh 数
                // （空场景档为 0），upload 恒 0 是「该路径无上传」而非漏记。
                let snap = StutterSnapshot {
                    draw_calls: 0,
                    uploaded_bytes: 0,
                    allocations: alloc_after.saturating_sub(alloc_before) as u64,
                };
                fs_empty.push_with_snapshot(Duration::from_nanos(ns), snap);
            }
        }
    }
    r_empty.print();
    let med_empty = print_raw(&raw_ns);
    floor_clamped |= print_floor_gate("a/empty", med_empty);
    print_stutter_attribution("a/empty", &mut fs_empty);
    println!("{}", pb.note());

    // ── 档二：最小面板（一片平面，走完整顶点 + 光栅 + 着色） ──
    let mut r_panel = pt::Report::new("a/panel").for_items(&["#1", "#2", "#43"]);
    let mut raw_ns_panel: Vec<u64> = Vec::with_capacity(frames);
    let mut fs_panel = FrameStats::new(BENCH_WINDOW);
    let pb = budget.phase_budget(1);
    {
        let mut sr = SoftRenderer::new(w as u32, h as u32);
        let plane = geom23_3d::geom::primitive::plane(0.9, 0.0);
        let mesh = plane.view();
        // USD规范要求：世界 up 恒为 +Z（规范 §27.1）；本机位俯视（视线 −Z 与 +Z 共线），
        //   相机局部 +Y 取世界 +Y（不共线），故 up 传 (0,1,0)，不是把世界 up 改成了 Y。
        let camera = geom23_render::Camera::from_eye_target(
            geom23_core::math::Vec3::new(0.0, 0.0, 3.0),
            geom23_core::math::Vec3::ZERO,
            geom23_core::math::Vec3::new(0.0, 1.0, 0.0),
            w as f32 / h as f32,
        );
        let model = geom23_core::math::Mat4::from_trs(
            geom23_core::math::Vec3::ZERO,
            geom23_core::math::Quat::IDENTITY,
            geom23_core::math::Vec3::new(1.0, 1.0, 1.0),
        );
        for frame in 0..frames {
            if pb.expired() {
                break;
            }
            let alloc_before = ALLOC_COUNT.load(Relaxed);
            sr.begin_frame(geom23_core::math::Color::BLACK);
            let t = Instant::now();
            sr.draw_mesh(
                &mesh,
                &model,
                camera.view_projection(),
                geom23_render::Light::Dome(geom23_render::light::Dome::new(
                    geom23_core::math::Color::WHITE,
                    0.25,
                )),
                geom23_core::math::Color::WHITE,
            );
            let el = t.elapsed();
            let ns = el.as_nanos() as u64;
            let alloc_after = ALLOC_COUNT.load(Relaxed);
            // 计时只含 mesh 提交 + 光栅 + 着色；清屏固定成本见 a/empty 档，不重复计入增量。
            r_panel.push_cpu_ms((el.as_secs_f64() * 1000.0) as f32);
            raw_ns_panel.push(ns);
            if frame >= pt::WARMUP_FRAMES {
                let snap = StutterSnapshot {
                    draw_calls: 1,
                    uploaded_bytes: 0,
                    allocations: alloc_after.saturating_sub(alloc_before) as u64,
                };
                fs_panel.push_with_snapshot(Duration::from_nanos(ns), snap);
            }
        }
    }
    r_panel.print();
    let med_panel = print_raw(&raw_ns_panel);
    floor_clamped |= print_floor_gate("a/panel", med_panel);
    print_stutter_attribution("a/panel", &mut fs_panel);
    println!("{}", pb.note());

    println!(
        "读数下限：汇总行按 3 位小数打印，故 < 0.0005 ms（500 ns）必打成 0.000；\
         本案例的纳秒行是同一帧的另一把尺子，两行必须一起看（#43）。"
    );

    print_gpu_readout();

    if floor_clamped {
        println!(
            "门槛结论：存在贴 500 ns 打印下限的中位读数——不得当 0、不得判达标，\
             需用原始纳秒或更高精度复测（#43）。案例以退出码 2 报「贴下限未证实」。"
        );
        std::process::exit(2);
    }
}

/// 打「原始纳秒」一行：丢前 60 帧后取中位与 p99，与毫秒行同源同窗。
/// 返回中位纳秒，供 [`print_floor_gate`] 判下限。
fn print_raw(ns: &[u64]) -> u64 {
    if ns.len() < 2 {
        println!("原始纳秒：样本不足（{} 帧）", ns.len());
        return 0;
    }
    let warm = ns.len().saturating_sub(1).min(pt::WARMUP_FRAMES);
    let mut x: Vec<u64> = ns[warm..].to_vec();
    x.sort_unstable();
    let n = x.len();
    let med = x[n / 2];
    let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
    let p99 = x[(rank - 1).min(n - 1)];
    println!("原始纳秒：med {med} ns · p99 {p99} ns · 样本 {n}（同一窗口，未取整）");
    med
}

/// #43 下限判据：按原始中位纳秒输出机器可抓的判定行。
/// 返回 `true` 表示贴下限（调用方据此以退出码 2 报未证实）。
fn print_floor_gate(scene: &str, med_ns: u64) -> bool {
    match floor_verdict(med_ns) {
        FloorVerdict::Measurable => {
            println!(
                "下限判定：{scene} med {med_ns} ns 高于 500 ns 打印下限，毫秒行读数有效"
            );
            false
        }
        FloorVerdict::Clamped => {
            println!(
                "下限判定：{scene} med {med_ns} ns 贴/低于 500 ns 打印下限（<0.0005ms），\
                 不得按 0 判达标（#43）"
            );
            true
        }
    }
}

/// #35 卡顿归因：把 FrameStats 最近 10 次卡顿事件及其 draw/upload/alloc 快照打印出来。
///
/// 这里用的是 `FrameStats` 的最近秩 p50 口径（与 Report 的上中位可能差 1 帧），
/// 归因内容（每帧 draw/upload/alloc）是本函数的目的；卡顿次数以 Report 行为准。
fn print_stutter_attribution(scene: &str, stats: &mut FrameStats) {
    let _summary = stats.summary();
    let events: Vec<_> = stats.stutter_events().collect();
    if events.is_empty() {
        println!("卡顿归因：{scene} 窗口内无卡顿事件（FrameStats 最近秩口径）");
        return;
    }
    for ev in events {
        let dt_ms = ev.dt.as_secs_f64() * 1000.0;
        let med_ms = ev.median.as_secs_f64() * 1000.0;
        println!(
            "卡顿归因：{scene} 样本#{} dt {dt_ms:.3}ms 中位 {med_ms:.3}ms 倍率 {:.2} \
             draw={} upload={}B alloc={}",
            ev.frame_index,
            ev.ratio,
            ev.snapshot.draw_calls,
            ev.snapshot.uploaded_bytes,
            ev.snapshot.allocations,
        );
    }
}

/// #3 GPU 时间口径：本案例走 CPU 软渲染，没有每帧 GPU 时间戳；如实说明降级路径。
///
/// 若本机 Vulkan 运行时与查询入口就绪，额外做一次一次性查询池自检（不参与上面的计时），
/// 证明 `gpu::query` 的 FFI 回读链路可用；每帧写时间戳的钩子在 viewport（B 组地域），
/// 接通前 GPU 格在面板上是「无 GPU 侧读数」，不是 0。
fn print_gpu_readout() {
    match geom23_gpu::query::probe() {
        geom23_gpu::query::TimestampProbe::Unavailable(reason) => {
            println!(
                "GPU 时间口径：无 GPU 侧读数（本案例走 CPU 软渲染 SoftRenderer，不提交 Vulkan \
                 命令缓冲；运行时探测：{reason}）。降级路径：只报 CPU 帧时间（不含等屏），\
                 面板 GPU 格显示「无 GPU 侧读数」。"
            );
        }
        geom23_gpu::query::TimestampProbe::RuntimeReady => {
            println!(
                "GPU 时间口径：本案例为 CPU 软渲染路径，无每帧 GPU 侧读数（不提交 Vulkan \
                 命令缓冲）；Vulkan 运行时与查询入口探测就绪。"
            );
            match geom23_gpu::headless::Headless::open("pt-a-measure-gpu-probe") {
                Ok(headless) => {
                    match geom23_gpu::query::self_test_ticks(headless.device()) {
                        Ok(ticks) => println!(
                            "GPU 查询自检：查询池写入/回读成功，空提交起止 tick 差 {ticks} \
                             （timestampPeriod 尚未从 Device 暴露，不换算 ns；每帧回读待 \
                             viewport 钩子接入 RenderStats::resolve_gpu_time）。"
                        ),
                        Err(err) => println!(
                            "GPU 查询自检：未完成（{err:?}）；本案例仍以 CPU 帧时间为准，\
                             GPU 格按降级处理。"
                        ),
                    }
                    headless.destroy();
                }
                Err(err) => println!(
                    "GPU 查询自检：未建设备（{err:?}）；走 CPU 软渲染降级，无 GPU 侧读数。"
                ),
            }
        }
    }
}
