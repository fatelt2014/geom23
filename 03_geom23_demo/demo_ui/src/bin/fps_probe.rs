// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的**地板台架**——窗口里什么都没有，只有 `FPS` 和 `ms` 两个数字。
//! 参数和返回：无；`cargo run -p geom23-demo-ui --bin fps_probe --release`。
//! 一般用法：`GEOM23_FRAMES=200 GEOM23_PROFILE=1`，每帧一行
//! `数字 x.xx ms = 排版 a.aa + 三角形化 b.bb + 光栅 c.cc + 贴层 d.dd`，并跟着
//! `帧间隔 e.e ms（等待 / 逻辑 / 画 / 贴）`；不带 `GEOM23_PROFILE` 就只在退出时打中位与 p25。
//! 节拍开关：`GEOM23_PRESENT=uncapped`（不等垂直同步，量真实吞吐）/ `paint`（只在 `WM_PAINT` 时画）。
//! 用在案例：**不是案例**，不进统一窗口（没有 3D、没有窗壳、没有面板）。
//!
//! 为什么要它（与 `panel_probe` 的分工）：`panel_probe` 量「一扇完整面板」（窗壳 + 折叠头 +
//! 分隔线 + 二十几行文字）的价格，`fps_probe` 量**覆盖层的地板**——只有两行字时的固定开销
//! （`Context::run_ui` 的开场收尾 + `tessellate` + 一层 100×50 像素的光栅与贴层）。
//! 两个数一减，就是「面板本体」的净价；面板再往下压，压到 0 也不会低于这里的地板
//! （`00_doc/00_必读/03_geom23 USD 规范.md` §十三）。
//!
//! 三条口径（与 `panel_probe` 一致，不许自创）：
//! 1. 两个数字**每帧都变**（帧号也跟着变）：量的是「读数逐帧刷新」的最坏情况，不是「缓存命中」；
//! 2. 不画窗壳、不画读取卡底色：`Root::panel` 给一块绝对矩形，只有两行 `info_line`；
//! 3. 四段分开计时：`run` 内的排版 / 三角形化 / 层光栅、`present` 的贴层。

use std::time::Instant;

use geom23_core::error::Result;
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;
use geom23_engine::stats::TelemetryView;
use geom23_ui::win::backend::Root;

use geom23_demo_ui::composite::panel_bg;
use geom23_demo_ui::perf::fps_text;
use geom23_demo_ui::Overlay;

/// 数字块的位置与尺寸（pt）：左上角、两行、每行 28。台架不藏它，写在明面上。
const AT: [f32; 4] = [8.0, 8.0, 150.0, 56.0];

/// 一帧的四段读数（毫秒）。
#[derive(Clone, Copy, Default)]
struct Sample {
    layout: f32,
    tess: f32,
    raster: f32,
    blit: f32,
    total: f32,
    /// `total` 的原始纳秒：绕过毫秒取整，用来核对 0.00 是不是取整下限（#43）。
    total_ns: u64,
    /// `blit` 的原始纳秒。
    blit_ns: u64,
}

struct FpsProbe {
    overlay: Overlay,
    /// 底色缓冲：只在窗口尺寸变化时铺一次。台架量的是覆盖层，不是清屏。
    bg: Vec<u32>,
    bg_px: (u32, u32),
    /// 上一帧的时刻：帧间隔（墙钟）自己算一份，不依赖面板读数。
    last: Option<Instant>,
    frames: u64,
    samples: Vec<Sample>,
    /// `[帧间隔, 等待, 逻辑, 画, 逻辑均值, 画均值]`：回答「那一屏毫秒是谁的」——等待是节拍，逻辑才是活。
    /// 后两格是遥测窗口均值（面板口径），前四格是逐帧采样（台架口径），退出时并排对差值。
    pacing: Vec<[f32; 6]>,
    profile: bool,
}

impl FpsProbe {
    fn new() -> Self {
        Self {
            overlay: Overlay::new(),
            bg: Vec::new(),
            bg_px: (0, 0),
            last: None,
            frames: 0,
            samples: Vec::new(),
            pacing: Vec::new(),
            profile: std::env::var_os("GEOM23_PROFILE").is_some(),
        }
    }
}

impl App for FpsProbe {
    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let px = frame.size_px();

        // 底色与层的底板同色：层是不透明贴回去的（`to_argb` 铺底板色），
        // 两处同色时「没有面板」才真的是什么都没有，而不是一块灰方块。
        if self.bg_px != px {
            self.bg_px = px;
            let fill = 0xFF00_0000 | panel_bg();
            self.bg = vec![fill; (px.0 as usize) * (px.1 as usize)];
            frame.present_bgra(&self.bg, px.0, px.1);
        }

        // 两个数字取自遥测（与性能面板同一份口径），每帧都变。
        let view = TelemetryView::from_telemetry(frame.telemetry());
        let fps_line = format!("FPS {}", fps_text(view.fps));
        let ms_line = format!("{:.0} ms", view.avg_ms);

        let t0 = Instant::now();
        self.overlay.feed(frame);
        {
            let Self { overlay, .. } = self;
            overlay.run(frame, |root| draw_numbers(root, &fps_line, &ms_line));
        }
        let (layout, tess, raster) = self.overlay.timing();

        let t1 = Instant::now();
        // 台架里没有任何别的东西写后缓冲：只贴变过的行（与 `demo_min` 同一条路）。
        self.overlay.present_changed(frame, std::iter::once(AT));
        let blit_dur = t1.elapsed();
        let total_dur = t0.elapsed();
        let blit = blit_dur.as_secs_f32() * 1000.0;
        let total = total_dur.as_secs_f32() * 1000.0;

        let s = Sample {
            layout,
            tess,
            raster,
            blit,
            total,
            total_ns: total_dur.as_nanos() as u64,
            blit_ns: blit_dur.as_nanos() as u64,
        };
        self.samples.push(s);
        self.frames += 1;
        // 墙钟帧间隔 + 遥测分段：回答「18 ms 是谁的」。`等待` 是节拍（Vsync = `DwmFlush`），
        // 不是我们的活；`逻辑` 才是这一帧的回调。两者混着看，就会把「等屏幕」当成「代码慢」。
        let now = Instant::now();
        let wall_ms = self
            .last
            .map(|t| now.duration_since(t).as_secs_f32() * 1000.0)
            .unwrap_or(0.0);
        self.last = Some(now);
        let ph = frame.telemetry().phases;
        self.pacing.push([
            wall_ms,
            ph.wait.last_ms,
            ph.logic.last_ms,
            ph.paint.last_ms,
            view.phases.logic.avg_ms,
            view.phases.paint.avg_ms,
        ]);
        if self.profile {
            println!(
                "frame {}: 数字 {:.2} ms = 排版 {:.2} + 三角形化 {:.2} + 光栅 {:.2} + 贴层 {:.2} · 帧间隔 {wall_ms:.1} ms（等待 {:.1} / 逻辑 {:.1} / 画 {:.1} / 贴 {:.1}）",
                self.frames,
                s.total,
                s.layout,
                s.tess,
                s.raster,
                s.blit,
                ph.wait.last_ms,
                ph.logic.last_ms,
                ph.paint.last_ms,
                ph.present.last_ms
            );
        }
        Ok(())
    }

    /// 退出时给中位数、p99 与卡顿次数（单帧数字会被邻居拖慢）。
    /// 预热口径：丢前 60 帧，样本不足 60 帧就只留最后一帧。
    fn exit(&mut self) {
        if self.samples.len() < 2 {
            return;
        }
        let warm = self.samples.len().saturating_sub(1).min(60);
        let tail = &self.samples[warm..];
        let (l, t, p, b, all) = (
            med(tail, |s| s.layout),
            med(tail, |s| s.tess),
            med(tail, |s| s.raster),
            med(tail, |s| s.blit),
            med(tail, |s| s.total),
        );
        // 原始纳秒中位：与上面的毫秒口径并排，核对 0.00 是取整下限还是真零成本（#43）。
        let all_ns = med_ns(tail, |s| s.total_ns);
        let blit_ns = med_ns(tail, |s| s.blit_ns);
        println!(
            "{} 帧（丢前 {warm} 帧）：数字 med {} ms = 排版 {} + 三角形化 {} + 光栅 {} + 贴层 {} · p25 {:.2} ms",
            tail.len(),
            fmt_floor(all),
            fmt_floor(l),
            fmt_floor(t),
            fmt_floor(p),
            fmt_floor(b),
            p25(tail, |s| s.total)
        );
        println!(
            "原始纳秒对照（未走毫秒取整）：数字 med {all_ns} ns（{:.3} µs）· 贴层 {blit_ns} ns（{:.3} µs）",
            all_ns as f64 / 1000.0,
            blit_ns as f64 / 1000.0
        );
        // 节拍账：`帧间隔` 是相邻两次回调之差，`等待` 是平台在 `DwmFlush` 上等的部分。
        // 两者几乎相等、而 `逻辑 + 画` 只有零点几毫秒时，「面板显示 18 ms」就是节拍，不是代码。
        let pace_tail = if self.pacing.len() > warm {
            &self.pacing[warm..]
        } else {
            &self.pacing[..]
        };
        if !pace_tail.is_empty() {
            let med = |i: usize| {
                let mut x: Vec<f32> = pace_tail.iter().map(|r| r[i]).collect();
                x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                x[x.len() / 2]
            };
            let mean = |i: usize| {
                let sum: f32 = pace_tail.iter().map(|r| r[i]).sum();
                sum / pace_tail.len() as f32
            };
            println!(
                "节拍 med：帧间隔 {:.1} ms = 等待 {:.1}（垂直同步 / 补预算）+ 逻辑 {:.1} + 画 {:.1} · 一帧的活 {:.1} ms",
                med(0),
                med(1),
                med(2),
                med(3),
                med(2) + med(3)
            );
            // 面板口径（遥测窗口均值）与台架口径（节拍中位）并排：同一批样本，两套汇总，
            // 差值用来判「面板读数与台架读数是不是同一把尺子」（判据 ≤0.1 ms）。
            // 精度取 0.001 ms：亚 0.01 ms 的空闲帧在 0.01 分辨率下会被抹成 0.00，
            // 那是取整下限不是零成本（E 组 420×240 uncapped 跑出 med 0.00 即此问题）。
            let panel_cpu = mean(4) + mean(5);
            let bench_cpu = med(2) + med(3);
            println!(
                "面板口径（遥测均值）：逻辑 {:.3} + 画 {:.3} = CPU 成本 {panel_cpu:.3} ms",
                mean(4),
                mean(5)
            );
            println!(
                "台架口径（节拍中位）：逻辑 {:.3} + 画 {:.3} = CPU 成本 {bench_cpu:.3} ms · 两口径差值 {:.3} ms（判据 ≤0.1）",
                med(2),
                med(3),
                (panel_cpu - bench_cpu).abs()
            );
            // CPU 成本口径：逻辑 + 画，剔除等屏；帧间隔（墙钟）不是 CPU 成本。
            // 分位用最近秩（与 core `FrameStats` 同一把尺子）；卡顿 = 帧时间 > 中位 2 倍。
            let mut cpu: Vec<f32> = pace_tail.iter().map(|r| r[2] + r[3]).collect();
            cpu.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = cpu.len();
            let median = cpu[n / 2];
            let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
            let p99 = cpu[(rank - 1).min(n - 1)];
            let stutters = cpu.iter().filter(|&&v| v > median * 2.0).count();
            println!(
                "CPU/帧 med {} ms · p99 {} ms · 卡顿 {stutters} 次（> 中位 2 倍；样本 {n}）",
                fmt_floor3(median),
                fmt_floor3(p99)
            );
        }
    }
}

/// 只有两行数字：一块绝对矩形 + 两行 `info_line`，没有窗壳、没有标题、没有分隔线。
fn draw_numbers(root: &mut Root<'_>, fps: &str, ms: &str) {
    root.panel(AT[0], AT[1], AT[2], AT[3], |r| {
        r.info_line(fps, 28.0);
        r.info_line(ms, 28.0);
    });
}

/// 中位数。
fn med(v: &[Sample], f: impl Fn(&Sample) -> f32) -> f32 {
    let mut x: Vec<f32> = v.iter().map(&f).collect();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    x[x.len() / 2]
}

/// 中位数（纳秒口径，#43 原始对照用）。
fn med_ns(v: &[Sample], f: impl Fn(&Sample) -> u64) -> u64 {
    let mut x: Vec<u64> = v.iter().map(&f).collect();
    x.sort_unstable();
    x[x.len() / 2]
}

/// 0.01 ms 分辨率下会被抹成 0.00 的读数：如实标「低于下限」，不退化成 0.00。
/// 精确 0（缓存命中、本段这一帧没有重画工作）才印 0.00。
fn fmt_floor(v: f32) -> String {
    if v <= 0.0 {
        "0.00".into()
    } else if v < 0.005 {
        "低于下限".into()
    } else {
        format!("{v:.2}")
    }
}

/// 0.001 ms 分辨率版本（CPU/帧 med 与 p99 行用）。
fn fmt_floor3(v: f32) -> String {
    if v <= 0.0 {
        "0.000".into()
    } else if v < 0.0005 {
        "低于下限".into()
    } else {
        format!("{v:.3}")
    }
}

/// 25 分位（比中位更抗尾部抖动）。
fn p25(v: &[Sample], f: impl Fn(&Sample) -> f32) -> f32 {
    let mut x: Vec<f32> = v.iter().map(&f).collect();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    x[x.len() / 4]
}

/// 节拍：默认 `Vsync`（与案例同口径）；`GEOM23_PRESENT=uncapped` 换成不等垂直同步。
///
/// 为什么要这个开关：`Vsync` 下帧间隔**恒等于屏幕刷新间隔**（60 Hz ≈ 16.7 ms，抖动到 17–18），
/// 那个数里几乎全是 `DwmFlush` 的等待，不是覆盖层也不是引擎。压测 / 量真实吞吐时切到 `uncapped`，
/// 一眼就能看出「一帧的活」到底多少毫秒。
fn present_from_env() -> PresentMode {
    match std::env::var("GEOM23_PRESENT").ok().as_deref() {
        Some("uncapped") | Some("off") => PresentMode::Uncapped,
        Some("paint") => PresentMode::Off,
        _ => PresentMode::Vsync,
    }
}

fn main() {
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
        .filter(|(w, h)| *w >= 240 && *h >= 160)
        .unwrap_or((420, 240));

    let config = EngineConfig::new("geom23 — 数字台架（只有 FPS / ms）", win_w, win_h)
        .with_view(Path::Canvas2d)
        .with_max_frames(max_frames)
        .with_present_mode(present_from_env());

    match runner::run(config, FpsProbe::new()) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本台架仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(e) => {
            eprintln!("台架退出：{e}");
            std::process::exit(1);
        }
    }
}
