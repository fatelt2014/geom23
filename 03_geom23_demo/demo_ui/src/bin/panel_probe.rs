// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的**单面板台架**——窗口里只有一扇「性能参数」，没有场景、没有 3D、没有纹理。
//! 参数和返回：无；`cargo run -p geom23-demo-ui --bin panel_probe --release`。
//! 一般用法：`GEOM23_FRAMES=200 GEOM23_PROFILE=1`，每帧一行
//! `面板 x.xx ms = 排版 a.aa + 光栅 b.bb + 贴层 c.cc`；不带 `GEOM23_PROFILE` 就只在退出时打中位数。
//! 用在案例：**不是案例**，不进统一窗口（没有 3D 视口，读不出像素/三角）。它是「面板本身多贵」
//! 的标尺：`demo_min` 的一帧里 3D 只占 3.5 ms，剩下的账要靠这里一条命令重算
//! （`00_doc/00_必读/03_geom23 USD 规范.md` §十一）。
//!
//! 为什么单独开一个可执行：量面板成本必须**把 3D 摘掉**。混在案例里量，任何一次 UI 改动都要
//! 连带跑一遍场景、裁块、上屏，读数分不清是谁变的；这里只留覆盖层，改哪儿就动哪个数。
//!
//! 三条口径（与案例一致，不许自创）：
//! 1. 面板矩形只由 `Panel::arrange` / `grid_cells` 定，这里不写死坐标；
//! 2. 数据只交 `PanelSpec`（`Perf`），画由 `draw_panels` 画——台架不碰 `frame.rect/text`；
//! 3. 三段分开计时：`run` 内的排版+三角形化、`run` 内的层光栅、`present` 的贴层。

use std::time::Instant;

use geom23_core::error::Result;
use geom23_demo_ui::{draw_panels, perf, Action, Overlay, Panel, Perf, Slot};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;

/// 窗口底色（`0xAARRGGBB`）：与案例的默认暗灰同色，只是给眼睛一个参照，不参与计时。
const BG: u32 = 0xFF26_292C;

/// 一帧的四段读数（毫秒）。
#[derive(Clone, Copy, Default)]
struct Sample {
    layout: f32,
    tess: f32,
    raster: f32,
    blit: f32,
    total: f32,
}

struct PanelProbe {
    overlay: Overlay,
    panel: Panel,
    /// 底色缓冲：只在窗口尺寸变化时重填一次，之后每帧只贴面板——台架不该有「整窗清屏」这项。
    bg: Vec<u32>,
    bg_px: (u32, u32),
    frames: u64,
    samples: Vec<Sample>,
    profile: bool,
}

impl PanelProbe {
    fn new() -> Self {
        Self {
            overlay: Overlay::new(),
            // 台架要量「整扇面板重画」的价格，所以要一开门就展开（产品案例默认最小化）。
            panel: Panel::at([0.0, 0.0]).expanded(),
            bg: Vec::new(),
            bg_px: (0, 0),
            frames: 0,
            samples: Vec::new(),
            profile: std::env::var_os("GEOM23_PROFILE").is_some(),
        }
    }

    /// 本帧面板数据：渲染器 / 驱动两行写台架自己的事实，其余照 `Perf` 的统一版式。
    ///
    /// 读数里那几行 `覆盖层：…` 是**故意每帧都在变**的（帧号在变）：层指纹才会每帧失效，
    /// 量到的就是「最坏情况下一整扇面板重画」的价格。要量「没变化就跳过」的收益，
    /// 把 `.extra(…)` 删掉即可（面板内容不变 → 层命中缓存 → 光栅段归零）。
    fn spec(&self, frame: &Frame<'_>) -> geom23_demo_ui::PanelSpec {
        let (w_pt, h_pt) = frame.size();
        let (w_px, h_px) = frame.size_px();
        Perf::new(perf::viewport("光照模式"), perf::driver(false, None))
            .aa("关闭")
            .counts(1, 0, 0)
            .lights(0)
            .extra(vec![
                "覆盖层：单面板台架（无 3D）".to_string(),
                format!("窗口：{w_px}×{h_px} px / {w_pt:.0}×{h_pt:.0} pt"),
                format!("帧号：{}", self.frames),
            ])
            .keys(vec!["F1 收/放面板".into(), "Esc 退出".into()])
            .spec(frame)
    }
}

impl App for PanelProbe {
    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let px = frame.size_px();
        let (w_pt, h_pt) = frame.size();

        // 底色只在尺寸变化时铺一次：台架量的是覆盖层，不是清屏。
        if self.bg_px != px {
            self.bg_px = px;
            self.bg = vec![BG; (px.0 as usize) * (px.1 as usize)];
            frame.present_bgra(&self.bg, px.0, px.1);
        }

        // 面板落点：交给 `grid_cells` 排（一扇 = 左上角 260×800，与案例同尺寸）。
        self.panel.arrange([w_pt, h_pt]);
        let spec = self.spec(frame);

        let mut acts: Vec<Action> = Vec::new();
        let t0 = Instant::now();
        self.overlay.feed(frame);
        {
            let Self { overlay, panel, .. } = self;
            let mut slots = [Slot {
                panel,
                spec: &spec,
                actions: &mut acts,
            }];
            overlay.run(frame, |root| {
                draw_panels(root, &mut slots);
            });
        }
        let (layout, tess, raster) = self.overlay.timing();

        let t1 = Instant::now();
        if !self.panel.minimized {
            // 台架里没有任何别的东西写后缓冲，所以只贴变过的行（与 `demo_min` 同一条路）。
            self.overlay
                .present_changed(frame, std::iter::once(self.panel.rect()));
        }
        let blit = t1.elapsed().as_secs_f32() * 1000.0;
        let total = t0.elapsed().as_secs_f32() * 1000.0;

        let s = Sample {
            layout,
            tess,
            raster,
            blit,
            total,
        };
        self.samples.push(s);
        self.frames += 1;
        if self.profile {
            let r = self.panel.rect();
            println!(
                "frame {}: 面板 {:.2} ms = 排版 {:.2} + 三角形化 {:.2} + 光栅 {:.2} + 贴层 {:.2} · 面板 {:.0}×{:.0} pt",
                self.frames, s.total, s.layout, s.tess, s.raster, s.blit, r[2], r[3]
            );
        }
        Ok(())
    }

    /// 退出时给中位数与 p25：单帧数字在别的进程抢核时会飘，「中位 + p25」才是可比的。
    fn exit(&mut self) {
        if self.samples.len() < 2 {
            return;
        }
        // 头两帧含字体图集与层缓冲首建，不算稳态。
        let warm = self.samples.len().min(2);
        let tail = &self.samples[warm..];
        let (l, t, p, b, all) = (
            med(tail, |s| s.layout),
            med(tail, |s| s.tess),
            med(tail, |s| s.raster),
            med(tail, |s| s.blit),
            med(tail, |s| s.total),
        );
        println!(
            "{} 帧（丢前 {warm} 帧）：面板 med {all:.2} ms = 排版 {l:.2} + 三角形化 {t:.2} + 光栅 {p:.2} + 贴层 {b:.2} · p25 {:.2} ms",
            tail.len(),
            p25(tail, |s| s.total)
        );
    }
}

/// 中位数。
fn med(v: &[Sample], f: impl Fn(&Sample) -> f32) -> f32 {
    let mut x: Vec<f32> = v.iter().map(&f).collect();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    x[x.len() / 2]
}

/// 25 分位（看有没有被别的进程拖慢用的，比中位更抗尾部抖动）。
fn p25(v: &[Sample], f: impl Fn(&Sample) -> f32) -> f32 {
    let mut x: Vec<f32> = v.iter().map(&f).collect();
    x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    x[x.len() / 4]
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
        .filter(|(w, h)| *w >= 320 && *h >= 240)
        .unwrap_or((1280, 800));

    let config = EngineConfig::new("geom23 — 覆盖层台架（只有性能面板）", win_w, win_h)
        .with_view(Path::Canvas2d)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, PanelProbe::new()) {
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
