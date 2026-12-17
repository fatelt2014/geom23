// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**性能读数卡**——视窗左上角一块黑底、12 pt 白字的只读卡，只印性能参数。
//!
//! 它不是案例：**没有场景、没有窗口、没有 `App` 回调、没有 `[[bin]]`**。谁想要这块读数，
//! 就在自己的壳里持有一个 [`Card`]，每帧末尾（3D 已上屏之后）把本帧的真实计数交进来，
//! 卡自己把这几十行贴上屏。位置与宽也钉在这里：左上角内缩 [`INSET`] = 4 pt、板宽 [`WIDTH`] = 240 pt。
//!
//! 参数和返回：
//! - [`Card::new`] 建一次，渲染器名只许传 `demo_ui::perf` 的规范叫法（`RASTER` / `RAYTRACE` /
//!   `perf::viewport(<模式名>)`；案例从 `geom23_pipeline::shortcut::Switch::profile()` 拿）；
//! - 每帧 [`Card::present`] 一次，`Snapshot` 里是本帧统计（面数 / 灯数 / 剔除 / 三段耗时）；
//! - [`Card::blocks`] 问「指针是否压在卡上」（压在卡上不该转视角、不该点选）；
//! - [`Card::lines`] 只取文字不贴屏（冒烟 / 单测用）。
//!
//! 一般用法（案例 `frame()` 末尾三行）：
//! ```ignore
//! let snap = Snapshot { models, total_tris, drawn_tris, lights, culled, .. };
//! self.perf.present(frame, &snap);
//! ```
//!
//! 用在案例：`00_scene/example/demo_mini`（本 crate 自己不开窗、不造场景）。
//! 读数只由 `Perf` 生成、案例不排版；案例接入见 `00_必读/11`。
//!
//! **卡上那几行按键提示**（[`Card::hint`]，40% 白，钉在「当前驱动」下面）：**文案不归本 crate**——
//! 键位、切换与提示行全由渲染器货架 `geom23_pipeline::shortcut` 提供（`Switch::hint()`，
//! `1/2/3` 执行链、`4/5/6` 渲染器；可含 `\n` 分多行），接卡的壳把那一串传进来，卡只管排版
//! （`Card::new(switch.profile()).hint(switch.hint())`）。不传就是空串（不插这行）——
//! 卡不再拥有键位表，也不替案例约定「按哪个键换什么」。

use std::time::{Duration, Instant};

use geom23_core::time::{FrameStats, BENCH_WINDOW};
use geom23_demo_ui::perf::{self, FrameLoad, Parts, RenderLoad, SEGMENT_OFF};
use geom23_demo_ui::{Hud, Overlay};
use geom23_engine::app::Frame;

/// 卡离视窗左上角的内缩（pt）：卡的左上角落在 `(4, 4)`。
pub const INSET: f32 = 4.0;
/// 卡底色板的宽度（pt）：240 pt，一行读数放得下，又不至于挡住半个视口。
pub const WIDTH: f32 = 240.0;

/// 这一帧的像素**是谁出的**：读数卡与回落日志共用这一份口径。
///
/// 为什么要分成四态：以前是 `gpu: bool` + `soft_filled: bool` 两个布尔，卡只看「是不是 GPU 直出」，
/// 于是「有把手 → 整帧刻意走 CPU 叠 unlit 标注」与「GPU 真没出图」被印成同一句
/// `当前驱动：GPU（Vulkan）· 未出图`——用户看到的是「GPU 坏了」，实际是设计。
/// **回落不许静默**不等于「回落不许分因」：该说的两句都要说清，且各说各的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painted {
    /// GPU 交换链直出：窗口的像素已经是这一帧，平台不要再贴后缓冲。
    Gpu,
    /// GPU 画在离屏、像素已读回软目标（GLES 档）：图是 GPU 画的，最后一步 CPU 贴屏。
    GpuReadback,
    /// **按设计**由 CPU 出图：把手层要叠 unlit 标注 / 贴图 / 线框 / 用户就选了 CPU 档。
    /// 这不是故障，卡上写 `· 把手层走 CPU` 这类原因，不许写「未出图」。
    CpuByDesign,
    /// GPU 该出图却没出图（建链失败 / 画失败）：**只有这一种才叫「未出图」**。
    CpuFallback,
}

impl Painted {
    /// 像素是否真出过（GPU 直出或 GPU 读回都算）。
    pub const fn is_painted(self) -> bool {
        matches!(self, Painted::Gpu | Painted::GpuReadback)
    }

    /// 是否由 GPU 出图（决定「这块像素归 UI」那条呈现声明要不要发）。
    pub const fn from_gpu(self) -> bool {
        matches!(self, Painted::Gpu)
    }
}

/// 「当前驱动」行尾那句注：**只有真回落才写「未出图」**。
///
/// 单独成函数是为了能测（`Card::build` 要 `Frame`，凭空造不出来）：这句话对用户是可读事实，
/// 写错一次就会被当成「GPU 坏了」——上一版就是这么错的，所以它必须有测试钉住。
fn driver_note(wants_gpu: bool, painted: Painted) -> &'static str {
    match (wants_gpu, painted) {
        (true, Painted::CpuFallback) => "· 未出图",
        (true, Painted::CpuByDesign) => "· CPU 叠加",
        _ => "",
    }
}

/// 一帧要报给卡的数字：**案例填，卡只负责印**。
///
/// 这里出现的东西必须都是「本帧量出来的」：没量到就报 `None` / `0` 并在案例侧说清楚，
/// 不许在这里填一个「看着差不多」的常数（`00_必读/11` §一 条 3）。
#[derive(Clone, Debug)]
pub struct Snapshot<'a> {
    /// 场景物体数（不含场地：地面是场地，不是模型）。
    pub models: usize,
    /// 全精度总面数（含场地、不剔除、不降 LOD）。
    pub total_tris: u64,
    /// 本帧真正提交 / 进加速器的图元数。
    pub drawn_tris: u64,
    /// 灯的数量（含太阳与天光）。
    pub lights: usize,
    /// 本帧被剔除掉的面数。
    pub culled: u64,
    /// 3D 段耗时（ms）：CPU 档 = 软光栅填充，GPU 档 = 装配 + 提交。
    pub scene_ms: f32,
    /// 光栅段耗时（ms）。
    pub raster_ms: f32,
    /// 上屏耗时（ms）。
    pub present_ms: f32,
    /// 本帧回调总耗时（ms）：中位 / p99 / 卡顿都从这个窗口算。
    pub frame_ms: f32,
    /// 执行链名（`Kind::label()`：`CPU 软光栅` / `GPU Vulkan` / `GPU GLES`）；`None` = 这一行不印。
    ///
    /// 这是**用户选的链**，不是「本帧谁出的图」——两者必须分开喂：选了 GLES 但链没起来时，
    /// 卡上要写 `GPU（GLES）· 未出图`，不许退成 `CPU`（退成 CPU 就看不出按键生效过）。
    pub driver: Option<&'a str>,
    /// 本帧的像素是谁出的（四态，见 [`Painted`]）：决定那行要不要加 `· 未出图`、
    /// 要不要说「把手层走 CPU」，以及这块像素归不归 UI。
    pub painted: Painted,
}

/// 性能读数卡：一个覆盖层 + 一个帧耗时窗口 + 渲染器名。**不含场景、不含相机、不含灯。**
pub struct Card {
    /// 覆盖层：读数卡这块像素归它（`hud_card` 一处画）。
    overlay: Overlay,
    /// 本帧回调耗时的滑动窗口（`§7.1` 口径：600 帧、丢前 60 帧预热）。
    frames: FrameStats,
    /// 部件计量：把 `逻辑` 拆成 场景 / 阴影 / 网格 / 面板。
    parts: perf::PartsMeter,
    /// 渲染器名（`demo_ui::perf` 的规范叫法：`RASTER` / `RAYTRACE` / `perf::viewport(..)`，别处不拼字符串）。
    renderer: String,
    /// 抗锯齿那一行：本卡自己不做 AA，默认照实写「关闭」。
    aa: String,
    /// 按键提示那几行：**默认空串（不插这行）**；文案由渲染器货架 `geom23_pipeline::shortcut::Switch::hint()`
    /// 提供，接卡的壳经 [`Card::hint`] 传进来——卡只排版，不拥有键位表。可含 `\n`（每行一条提示）。
    hint: String,
    /// 上一次真贴屏的时刻。卡不追帧（见 [`Card::present`]）。
    last: Option<Instant>,
    /// 上一次贴上去的那几行：没有新东西可印就整帧跳过覆盖层。
    shown: Vec<String>,
}

impl Card {
    /// 卡的重绘间隔：4 Hz 够看。
    ///
    /// 为什么不一帧一刷：这块板每刷一次要重排 + 重新光栅整块像素，帧帧刷会把它自己
    /// 印成「面板 20 ms」——卡是仪表，不该成为被测对象。
    const GAP: Duration = Duration::from_millis(250);

    /// 建卡。`renderer` 只传 `demo_ui::perf` 的规范叫法（`RASTER` / `RAYTRACE` / `perf::viewport(..)`
    /// 的归一名字）。
    pub fn new(renderer: impl Into<String>) -> Self {
        Self {
            overlay: Overlay::new(),
            frames: FrameStats::new(BENCH_WINDOW),
            parts: perf::PartsMeter::new(),
            renderer: renderer.into(),
            aa: "关闭".to_owned(),
            hint: String::new(),
            last: None,
            shown: Vec::new(),
        }
    }

    /// 抗锯齿那一行（案例真开了 AA 就传真话，没开就保持默认「关闭」）。
    pub fn aa(mut self, label: impl Into<String>) -> Self {
        self.aa = label.into();
        self
    }

    /// 按键提示：传什么印什么，空串 = 不插这行；可含 `\n`（每行一条，卡高按行数算）。
    ///
    /// 键位表、切换与提示文案由渲染器货架提供（`geom23_pipeline::shortcut::Switch::hint()`：
    /// `1/2/3` 执行链、`4/5/6` 渲染器）；卡只负责把这几行排进「当前驱动」下面。
    /// 键位是货架的语义，不是卡的口味。
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = text.into();
        self
    }

    /// 指针是否压在卡上：压着时案例不该转视角、也不该点选（唯一判据）。
    pub fn blocks(&self, x: f32, y: f32) -> bool {
        self.overlay.blocks(x, y)
    }

    /// 卡上要印的行（不贴屏，只要文字）。贴屏走 [`Card::present`]；这个口给冒烟与单测。
    pub fn lines(&mut self, frame: &Frame<'_>, snap: &Snapshot<'_>) -> Vec<String> {
        self.build(frame, snap)
            .lines()
            .into_iter()
            .map(|l| l.text)
            .collect()
    }

    /// 一帧三件事：**重画**（按 [`Card::GAP`] 限速）、**贴层**（每帧）、报区域（每帧）。**3D 已上屏之后再调**。
    ///
    /// 三件事必须分开，不能合成一个 `if due { 全部 }`：
    /// - 帧耗时窗口**每帧都喂**（中位 / p99 / 卡顿要说真话）；
    /// - 板本身不是每帧重画（否则它自己就成了最大的那笔耗时）；
    /// - 但**贴层必须每帧做**：CPU / GLES 档是「3D 整窗重绘 → 覆盖层把卡那块像素盖回去」，
    ///   漏一帧不贴，那一帧卡就被 3D 整块盖掉、下一帧又盖回来 —— 眼睛看到的就是黑卡一闪一闪。
    ///   Vulkan 档不闪是因为它由交换链分层合成，卡不在后缓冲里，3D 重绘碰不到它。
    ///   层的像素已经算好存在 `Overlay` 里，重贴只是一次矩形拷贝，比重画便宜一个数量级。
    pub fn present(&mut self, frame: &mut Frame<'_>, snap: &Snapshot<'_>) {
        self.frames
            .push(Duration::from_secs_f32(snap.frame_ms.max(0.0) / 1000.0));
        let due = self.last.map_or(true, |t| t.elapsed() >= Self::GAP) || self.shown.is_empty();
        if due {
            let spec = self.build(frame, snap);
            let lines = spec.lines();
            // 事件只在重画那一帧喂：卡是只读的，不跟指针，喂它的唯一用处是让后端别把旧位置当新移动。
            self.overlay.feed(frame);
            self.overlay
                .set_hud(Hud::sized(INSET, INSET, WIDTH, lines.clone()));
            // 卡是只读的：没有面板、没有按钮，`build` 里也没有任何动作可收。
            self.overlay.run(frame, |_root| {});
            self.shown = lines.into_iter().map(|l| l.text).collect();
            self.last = Some(Instant::now());
        }
        let none: [geom23_demo_ui::PanelRect; 0] = [];
        // 贴层：用上一帧画好的层，每帧一次，与 `due` 无关（见 doc 注释）。
        self.overlay.present(frame, none.iter().copied());
        if snap.painted.from_gpu() {
            // GPU 档由交换链直出：只报「这块像素归 UI」，不再搬一次 3D。
            frame.set_present_regions(&self.overlay.regions(&none));
        }
    }

    /// 组读数（纯数据，不碰像素）：数字全来自 `Snapshot` + 上一帧的覆盖层耗时。
    fn build(&mut self, frame: &Frame<'_>, snap: &Snapshot<'_>) -> geom23_demo_ui::PanelSpec {
        let m = self.frames.summary();
        let load = FrameLoad {
            median_ms: m.p50.as_secs_f32() * 1000.0,
            p99_ms: m.p99.as_secs_f32() * 1000.0,
            stutters: self.frames.stutter_count() as u32,
        };
        // 驱动那行只走归一函数：名字只许 `CPU` / `Vulkan` / `GLES`，案例侧不拼字符串。
        // **按用户选的链归一，不按「本帧谁出图」**：选了 GLES 而链没起来，写 `GPU（GLES）· 未出图`。
        let wants_gpu = snap
            .driver
            .map(|d| {
                let l = d.to_ascii_lowercase();
                l.contains("vulkan")
                    || l.contains("vulcan")
                    || l.contains("gles")
                    || l.contains("gpu")
            })
            .unwrap_or(false);
        let driver = perf::driver(wants_gpu, snap.driver);
        // 为什么按设计那条只写「CPU 叠加」不写具体原因（把手层 / 贴图 / 线框）：卡宽 240 pt，
        // 三种原因印不下；细因由案例侧记在 `CpuReason` 里（`01_renderer::CpuReason`），卡只说事实。
        let note = driver_note(wants_gpu, snap.painted);
        // 案例自有读数**只许性能参数**，而且**一行放完**：件数 / 细分 / 视口尺寸是场景描述，
        // 印在卡上就是噪音；三行分别印会把卡撑高到装不进窗口（卡高 = 行数 × 16 + 24）。
        let extra = vec![format!(
            "剔除 {} 面 · 光栅 {:.2} ms · 上屏 {:.2} ms",
            snap.culled, snap.raster_ms, snap.present_ms
        )];
        geom23_demo_ui::Perf::new(self.renderer.clone(), driver)
            // 卡是摘录不是台账：`未启用` / `未填数` / 抗锯齿档位那几行没有数，一律不上卡
            // （240 pt × 12 pt 的卡上，一行「网格：未启用」就是白白吃掉 16 pt 高度）。
            .compact()
            .aa(self.aa.clone())
            // 「当前驱动」行尾的状态注：选了 GPU 链却没出图时加 `· 未出图`（不许退成 CPU）。
            .driver_note(note)
            // 「当前驱动」下面那几行 40% 白的按键提示：文案由渲染器货架 `Switch::hint()` 提供，卡只排版。
            .hint(self.hint.clone())
            .counts(snap.models, snap.total_tris, snap.drawn_tris)
            .lights(snap.lights)
            // `逻辑` 的再拆：本卡自己没有阴影 / 背景网格，那两段是「未启用」，
            // 不是 0.0ms（`SEGMENT_OFF` 哨兵；别把没做的段填成 0）。
            .parts(self.parts.feed(Parts {
                scene_ms: snap.scene_ms,
                shadow_ms: SEGMENT_OFF,
                grid_ms: SEGMENT_OFF,
                ui_ms: self.overlay.ui_ms(),
            }))
            .frame_load(load)
            // 渲染量三指标（GPU 时间 / draw call / 上传字节）的采集点还没接上，三格保持 `None`：
            // 印「未填数」，不退化成 0。
            .render_load(RenderLoad::default())
            .extra(extra)
            .spec(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **只有真回落才写「未出图」**：按设计走 CPU（把手层叠加 / 贴图 / 线框）不许替设计报故障。
    /// 这条是上一版那句 `当前驱动：GPU（Vulkan）· 未出图` 的墓碑——有把手的那一帧必然走 CPU，
    /// 卡上却写着「未出图」，用户读成「GPU 坏了」。
    #[test]
    fn only_a_real_fallback_is_called_no_image() {
        assert_eq!(driver_note(true, Painted::CpuFallback), "· 未出图");
        assert_eq!(driver_note(true, Painted::CpuByDesign), "· CPU 叠加");
        // 真出过图的两种都不加注：GPU 直出与 GPU 读回都是 GPU 画的。
        assert_eq!(driver_note(true, Painted::Gpu), "");
        assert_eq!(driver_note(true, Painted::GpuReadback), "");
        // 用户自己选了 CPU 档：那行本来就是 CPU，不需要注。
        assert_eq!(driver_note(false, Painted::CpuByDesign), "");
    }

    /// 四态的判定口径：`is_painted` 管「有没有图」，`from_gpu` 管「要不要发呈现声明」。
    #[test]
    fn painted_states_answer_two_different_questions() {
        assert!(Painted::Gpu.is_painted() && Painted::Gpu.from_gpu());
        assert!(Painted::GpuReadback.is_painted() && !Painted::GpuReadback.from_gpu());
        assert!(!Painted::CpuByDesign.is_painted() && !Painted::CpuByDesign.from_gpu());
        assert!(!Painted::CpuFallback.is_painted() && !Painted::CpuFallback.from_gpu());
    }
}
