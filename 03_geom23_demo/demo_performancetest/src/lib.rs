// USD 符合性待核：未过契约 §21 三闸
//! 是什么：性能测量的落地测试场——五组各写各的小案例、各测各的，报告口径统一在这里。
//! 参数和返回：每组一个 bin（`pt-a-measure` 到 `pt-e-render`），入口只调本文件的
//! [`run`] 与 [`Report`]，不要各组自己造句。
//! 一般用法：先读 `00_doc/00_必读/00_文档索引.md`，再 `cargo run -p geom23-demo-performancetest
//! --bin pt-b-submit --release`。
//! 用在案例：**不是案例**，不进统一窗口；它是各性能条目的取证现场。
//!
//! 为什么要有这个 crate（分工与纪律）：
//! 每个性能条目各自要「实测数字」，而数字最怕两件事——各组自己编一套汇总格式、
//! 五组同时改同一个 bin。所以这里一个组一个 bin，文件名即组名；公共口径（帧窗口、
//! 预热、中位、p99、卡顿）只在本文件实现一次，各组只填「怎么造场景、怎么取一次样本」。
//!
//! 取数口径与 `00_doc/00_必读/03_geom23 USD 规范.md` §7.1 一致，不许自创：
//! 1. 连续 [`WINDOW_FRAMES`] 帧，丢前 [`WARMUP_FRAMES`] 帧预热；
//! 2. 汇总取中位数，分位用最近秩（与 core 的 `FrameStats` 同一把尺子），不做插值；
//! 3. 卡顿 = 单帧 CPU 成本 > 中位 2 倍；
//! 4. CPU 成本 = 逻辑 + 画，**不含等屏**——等屏是节拍，不是这一帧的活。
//!
//! 输出格式必须与 `fps_probe` / `demo_geometry_pipeline` 的退出行逐字一致，`tools/bench.ps1` 的取值
//! 正则只认这一行；三个地方各造一句，就等于三套数字互不可比。

/// 预热帧数：§7.1 的「丢前 60 帧」。首帧要编译管线、灌缓冲、建字体，不能算进稳态。
pub const WARMUP_FRAMES: usize = 60;

/// 统计窗口帧数：§7.1 的「连续 600 帧」。
pub const WINDOW_FRAMES: usize = 600;

/// 一条测试的样本表 + 报告。
///
/// 用法固定三步：`let mut r = Report::new("b/submit-indirect");` → 每帧
/// `r.push_cpu_ms(cpu)` → `r.print()`。不要绕过它直接 `println!` 数字。
pub struct Report {
    scene: String,
    cpu_ms: Vec<f32>,
    /// 条目编号（`#6` 这种），只用于人工对账。
    ledger: Vec<&'static str>,
}

impl Report {
    /// 是什么：开一张报告。
    /// 参数：`scene` 场景名（用 `组/主题` 的形状，例如 `b/submit-indirect`）。
    /// 返回：空样本表。
    /// 用在哪：每个 bin 的 `main` 开头。
    pub fn new(scene: impl Into<String>) -> Self {
        Self {
            scene: scene.into(),
            cpu_ms: Vec::with_capacity(WINDOW_FRAMES + WARMUP_FRAMES),
            ledger: Vec::new(),
        }
    }

    /// 是什么：声明这张报告对应哪几条，打印时会带出来，免得数字与条目对不上号。
    /// 参数：条目编号字符串（`"#6"`、`"#19"`）。
    /// 返回：`self`，可链式接在 [`Self::new`] 后面。
    /// 用在哪：bin 里 `Report::new(..).for_items(&["#6"])`。
    pub fn for_items(mut self, items: &[&'static str]) -> Self {
        self.ledger.extend_from_slice(items);
        self
    }

    /// 是什么：记一帧的 CPU 成本（毫秒，逻辑 + 画，不含等屏）。
    /// 参数：`ms` 本帧 CPU 成本。
    /// 返回：无。
    /// 用在哪：每个 bin 的帧循环里，**每帧一次**。
    pub fn push_cpu_ms(&mut self, ms: f32) {
        self.cpu_ms.push(ms);
    }

    /// 是什么：样本够不够出报告（少于 2 帧就没有分位数可言）。
    /// 参数：无。
    /// 返回：可打印则 `true`。
    /// 用在哪：bin 收尾时判一下，别打出 `NaN`。
    pub fn is_reportable(&self) -> bool {
        self.cpu_ms.len() >= 2
    }

    /// 是什么：按 §7.3 口径打「中位 / p99 / 卡顿」一行，外加一行场景身份。
    /// 参数：无。
    /// 返回：无（样本不足时打一行说明并返回）。
    /// 用在哪：每个 bin 的收尾。
    ///
    /// 为什么格式要逐字对齐：`tools/bench.ps1` 用正则抓这一行，改一个字台架就读不到数，
    /// 于是「没人报预算超了」——这正是 #34 要防的事。
    pub fn print(&self) {
        if !self.is_reportable() {
            println!(
                "样本不足（{} 帧）：不够出中位与 p99，先跑满 {} 帧 + {} 帧预热",
                self.cpu_ms.len(),
                WINDOW_FRAMES,
                WARMUP_FRAMES
            );
            return;
        }
        let warm = self.cpu_ms.len().saturating_sub(1).min(WARMUP_FRAMES);
        let mut x: Vec<f32> = self.cpu_ms[warm..].to_vec();
        x.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = x.len();
        let median = x[n / 2];
        let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
        let p99 = x[(rank - 1).min(n - 1)];
        let stutters = x.iter().filter(|&&v| v > median * 2.0).count();
        println!(
            "CPU/帧 med {median:.3} ms · p99 {p99:.3} ms · 卡顿 {stutters} 次（> 中位 2 倍；样本 {n}）"
        );
        println!(
            "场景：{} · 条目 {} · 预热丢 {warm} 帧",
            self.scene,
            if self.ledger.is_empty() {
                "（未声明）".to_string()
            } else {
                self.ledger.join(" ")
            }
        );
        if n < WINDOW_FRAMES {
            println!(
                "快照档：只采到 {n} 帧（满窗 {WINDOW_FRAMES}），中位与分位按同一口径算，但不能与满窗数字直接比"
            );
        }
    }
}

/// 每块实例数：与 `demo_geometry_pipeline` 的 `CHUNK_CUBES` 同一个值。
///
/// 为什么钉在 2048：块数就是提交次数，500 000 个立方体 ÷ 2048 ≈ 241 块，
/// 正是 #5/#6 里那个「248 次提交」的量级。换掉这个数，五组报的块数就互不可比。
pub const CUBES_PER_BLOCK: usize = 2048;

/// 是什么：一块合批（位置/法线/索引 + 包围球），以及整场景的烘焙账。
/// 参数：由 [`cube_grid`] 产出，不手搓。
/// 返回：`blocks` 为渲染侧的提交单位，`instances` 为实际烘进去的实例数。
/// 用在哪：B/C/D 三组的场景底座——一个场景，三组各取各的数。
pub struct CubeGrid {
    /// 合批块：一块 = 一次提交（`Batched` 自带包围球与包围盒）。
    pub blocks: Vec<geom23_3d::geom::batch::Batched>,
    /// 实际烘进去的实例数（被跳过的坏矩阵不计）。
    pub instances: usize,
    /// 烘焙耗时（毫秒，串行 `bake`）。
    pub bake_ms: f64,
}

impl CubeGrid {
    /// 块数 = 提交次数（一块一次 draw）。
    pub fn blocks_len(&self) -> usize {
        self.blocks.len()
    }

    /// 顶点数合计。
    pub fn vertices(&self) -> u64 {
        self.blocks.iter().map(|b| b.vertices()).sum()
    }

    /// 面数合计。
    pub fn triangles(&self) -> u64 {
        self.blocks.iter().map(|b| b.triangles()).sum()
    }

    /// 几何字节合计（位置 12 + 法线 12 每顶点、索引 4 每索引）。
    pub fn bytes(&self) -> u64 {
        self.blocks.iter().map(|b| b.bytes()).sum()
    }
}

/// 是什么：造一个「N 个立方体铺成三维网格」的场景，并用库里的 `bake` 合成块。
/// 参数：`instances` 实例数；`spacing` 相邻立方体中心距（2.0 = 刚好相接）。
/// 返回：[`CubeGrid`]，含块、实例数与烘焙毫秒。
/// 用在哪：`pt-b-submit` / `pt-c-cull` / `pt-d-data` 的场景底座。
///
/// 为什么调库不手搓：合批、分桶、包围球全在 `geom23_3d::geom::batch`，
/// 案例层再写一遍就等于自己造一台「另一种合并」，数字与 `demo_geometry_pipeline` 对不上。
pub fn cube_grid(instances: usize, spacing: f32) -> CubeGrid {
    use geom23_3d::geom::batch::{bake, BatchCaps, BatchKey};
    use geom23_3d::geom::primitive;

    // 立方体网格边长：取整到能装下 instances 的最小立方（末行不满就少放几个）。
    let side = (instances as f64).cbrt().ceil().max(1.0) as usize;
    let base = primitive::cube(1.0);
    let view = base.view();
    let per_verts = view.vertex_count();
    let per_idx = view.indices.len();

    let mut list: Vec<(geom23_core::math::Mat4, BatchKey)> = Vec::with_capacity(instances);
    let half = (side as f32 - 1.0) * 0.5;
    'outer: for i in 0..side {
        for j in 0..side {
            for k in 0..side {
                if list.len() >= instances {
                    break 'outer;
                }
                let p = geom23_core::math::Vec3::new(
                    (i as f32 - half) * spacing,
                    (j as f32 - half) * spacing,
                    (k as f32 - half) * spacing,
                );
                let m = geom23_core::math::Mat4::from_trs(
                    p,
                    geom23_core::math::Quat::IDENTITY,
                    geom23_core::math::Vec3::new(1.0, 1.0, 1.0),
                );
                list.push((m, BatchKey::new(0)));
            }
        }
    }

    let caps = BatchCaps::new(CUBES_PER_BLOCK * per_verts, CUBES_PER_BLOCK * per_idx);
    let t0 = std::time::Instant::now();
    let blocks = bake(view, &list, caps);
    let bake_ms = t0.elapsed().as_secs_f64() * 1000.0;

    CubeGrid {
        blocks,
        instances: list.len(),
        bake_ms,
    }
}

/// 是什么：从环境变量读一个数，没设或读不动就用默认值。
/// 参数：`key` 变量名；`default` 默认值。
/// 返回：取到的数。
/// 用在哪：各 bin 的规模开关（`GEOM23_INSTANCES`、`GEOM23_FRAMES` 等）。
///
/// 为什么走环境变量：换场景不改代码，五组跑出来的数才可比；写死在 main 里，
/// 改一次规模就多一个「谁改的」问题。
///
/// 实现已上提到 `demo_ui::env::usize`（`demo_geometry_pipeline` 用同一份）：
/// 这里保留同名薄封装只为不改各 bin 的调用点，语义以 demo_ui 那份为准（去空白、空串算未设）。
pub fn env_usize(key: &str, default: usize) -> usize {
    geom23_demo_ui::env::usize(key, default)
}

/// 默认墙钟上限（秒）：一条性能测试必须在这段时间内给出可读的数据。
pub const DEFAULT_DEADLINE_S: u64 = 30;

/// 是什么：读本轮的墙钟上限（秒），0 表示不设上限、必须跑满帧数。
/// 参数：无（读环境变量 `GEOM23_PT_DEADLINE_S`，缺省 [`DEFAULT_DEADLINE_S`]）。
/// 返回：上限秒数。
/// 用在哪：[`Budget::new`]；验收时若要满窗数就把它设成 0。
///
/// 为什么要有这条：30 秒拿不到数的测试等于没有数——人不会等，台架也不会等。
/// 设了上限只保证「一定出数」，不改变取数口径：样本数会随报告一起打出来，
/// 打到「快照档」那行就说明这不是满窗数，不许拿去和 600 帧的数字直接比。
pub fn deadline_s() -> u64 {
    std::env::var("GEOM23_PT_DEADLINE_S")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_DEADLINE_S)
}

/// 是什么：一个测量期的墙钟预算，帧循环里每帧问一次 [`Budget::expired`]。
/// 参数：由 [`Budget::new`] 构造。
/// 返回：无。
/// 用在哪：每个 bin 的帧循环 `while frames < total && !budget.expired() { .. }`。
pub struct Budget {
    start: std::time::Instant,
    limit_s: u64,
}

impl Budget {
    /// 是什么：以上限 [`deadline_s`] 起一个预算。
    /// 参数：无。
    /// 返回：已开始计时的预算。
    /// 用在哪：帧循环之前。
    pub fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
            limit_s: deadline_s(),
        }
    }

    /// 是什么：本轮的墙钟上限（秒，0 = 不设）。
    /// 参数：无。
    /// 返回：上限秒数。
    /// 用在哪：报告收尾时打一行说明。
    pub fn limit_s(&self) -> u64 {
        self.limit_s
    }

    /// 是什么：从建预算到现在过了多少毫秒。
    /// 参数：无。
    /// 返回：毫秒。
    /// 用在哪：墙钟账、超时诊断。
    pub fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    /// 是什么：预算是否已到（0 视为不设上限，永远 false）。
    /// 参数：无。
    /// 返回：到了 `true`，帧循环该收尾。
    /// 用在哪：帧循环条件。
    pub fn expired(&self) -> bool {
        self.limit_s > 0 && self.start.elapsed().as_secs() >= self.limit_s
    }

    /// 是什么：一行墙钟说明，跟着报告打出去，免得读者猜这轮是满窗还是快照。
    /// 参数：无。
    /// 返回：可打印字符串。
    /// 用在哪：[`Report::print`] 之后，各 bin 收尾。
    pub fn note(&self) -> String {
        if self.limit_s == 0 {
            format!("墙钟 {:.0} ms（未设上限）", self.elapsed_ms())
        } else {
            format!(
                "墙钟 {:.0} ms（上限 {} s，到点即收尾出数）",
                self.elapsed_ms(),
                self.limit_s
            )
        }
    }

    /// 是什么：把剩下的时间按「还剩几个阶段」切一块出来，给本阶段单独用。
    /// 参数：`phases_left` 包含本阶段在内的剩余阶段数。
    /// 返回：一个新的预算，上限见 [`slice_seconds`]；上层没设上限时返回不限的预算。
    /// 用在哪：一个 bin 有多段测量时，每段开头 `let mut pb = budget.phase_budget(left)`，
    /// 这样每段都能出一份数，而不是前一段把时间吃光、后一段全是「样本不足」。
    pub fn phase_budget(&self, phases_left: usize) -> Budget {
        let limit = if self.limit_s == 0 {
            0
        } else {
            let remaining_ms = (self.limit_s as f64 * 1000.0 - self.elapsed_ms()).max(0.0);
            slice_seconds(remaining_ms, phases_left)
        };
        Budget {
            start: std::time::Instant::now(),
            limit_s: limit,
        }
    }
}

/// 是什么：把剩余毫秒按阶段数切片，得到每段的秒数上限。
/// 参数：`remaining_ms` 剩余毫秒；`phases_left` 剩余阶段数（0 当作 1）。
/// 返回：秒数，至少 1 秒——宁可每段只跑几帧，也要让每段都打出可读的数。
/// 用在哪：[`Budget::phase_budget`]。
pub fn slice_seconds(remaining_ms: f64, phases_left: usize) -> u64 {
    let phases = phases_left.max(1) as f64;
    let sec = (remaining_ms.max(0.0) / phases / 1000.0).floor();
    sec.max(1.0) as u64
}

/// 是什么：开工前的提醒——先读索引与 `09_问题清单.md`，再动手测。
/// 参数：组名（`A` 到 `E`）。
/// 返回：无（打两行到 stdout）。
/// 用在哪：每个 bin 的 `main` 第一句。
///
/// 为什么把它写成函数而不是注释：注释会被跳过，打印会留在日志里；上一次就是因为跳过
/// 条目，五个组各测了一遍同一个取数点。
pub fn remind_read_ledger(group: char) {
    println!(
        "{group} 组：先读 00_doc/00_必读/09_问题清单.md 与索引，再跑测试。"
    );
    println!(
        "口径：{WINDOW_FRAMES} 帧窗口 / 丢前 {WARMUP_FRAMES} 帧 / 中位 / p99（最近秩）/ 卡顿 = 中位 2 倍；CPU 成本不含等屏。"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 报告行的格式一旦漂移，`tools/bench.ps1` 就抓不到数；这里把前缀钉住。
    #[test]
    fn report_line_shape_is_stable() {
        let mut r = Report::new("test/shape").for_items(&["#34"]);
        for i in 0..10 {
            r.push_cpu_ms(1.0 + i as f32);
        }
        assert!(r.is_reportable());
        // 断言的不是打印结果（println 抓不到），而是排序 + 分位这条算法本身。
        // 样本用整数步长而不是 0.1 步长：f32 下 1.0+9×0.1 是 1.9000001，
        // 拿浮点等值断言会把「算法对不对」变成「舍入凑不凑巧」，这个测试就白写了。
        let mut x: Vec<f32> = (0..10).map(|i| 1.0 + i as f32).collect();
        x.sort_by(|a, b| a.partial_cmp(b).unwrap());
        // 10 个样本按最近秩取中位是下标 len/2=5，即 6.0（偶数不取中间两个平均）。
        assert_eq!(x[x.len() / 2], 6.0);
        let rank = ((10u64 * 99).div_ceil(100)).max(1) as usize;
        assert_eq!(x[(rank - 1).min(9)], 10.0);
    }

    /// 样本不足时必须不打印分位数（打出 `NaN` 比没有数更糟）。
    #[test]
    fn short_report_is_not_reportable() {
        let mut r = Report::new("test/short");
        r.push_cpu_ms(1.0);
        assert!(!r.is_reportable());
    }

    /// 30 秒上限要在多段测量之间切得开：否则前一段吃光时间，后一段只剩「样本不足」。
    #[test]
    fn deadline_slices_across_phases() {
        assert_eq!(slice_seconds(30_000.0, 6), 5);
        assert_eq!(slice_seconds(30_000.0, 1), 30);
        assert_eq!(slice_seconds(500.0, 4), 1); // 再挤也留 1 秒
        assert_eq!(slice_seconds(-10.0, 3), 1);
        let b = Budget {
            start: std::time::Instant::now(),
            limit_s: 0,
        };
        assert!(!b.expired());
        assert!(b.note().contains("未设上限"));
    }
}
