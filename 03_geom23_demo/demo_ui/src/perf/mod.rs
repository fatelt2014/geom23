// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**全库唯一一份「性能」面板**——每个案例都用它，指标、分组、措辞、字号全一致。
//! 参数和返回：`Perf::new(渲染器名, 驱动名)` + `.counts/.lights/.extra/.keys` → `.spec(frame)`。
//! 一般用法：
//! ```ignore
//! let perf = Perf::new(gfx.readout(note), format!("{driver:?}（{backend}）"))
//!     .counts(models, total_tris, drawn_tris)
//!     .lights(scene.lights.len())  // 当前灯光数量
//!     .keys(status_keys);          // 快捷键一行一个
//! let spec = perf.spec(frame);     // 交给 draw_panel，标题永远是 `TITLE`
//! ```
//! 用在案例：`demo_perf` / `demo_light` / `demo_editmod` / `demo_min`
//! （每个可执行案例一扇，标题都是 `TITLE`）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §4.11（性能面板接入）。
//! **版式只有这一处**：改这里的排版 = 改所有案例的面板。
//! 诊断开关：`GEOM23_PHASES=1` 把「总账 = 等待 + 逻辑 + 画 + 贴 + 未记」打一行到 stderr（只核对账，不参与绘制）。
//!
//! ## 版式（按参考稿「性能参数面板」逐行对位，12-14）
//!
//! ```text
//! 性能参数                      ← 标题（`TITLE`）
//! ────────────────────────────  ← 通栏分隔线（`draw_spec` 画）
//! 当前渲染器：光栅化渲染器            ← 只有三种：光栅化渲染器 / 光线追踪渲染器 / 内置视口-模式
//! 当前驱动：GPU（Vulkan）            ← 只有三种：CPU / GPU（Vulkan）/ GPU（GLES）
//! 当前抗锯齿：中（SSAA 2× / FXAA）    ← 关闭 / 档位（与设备、渲染器无关）
//! ────────────────────────────
//! FPS：123 ｜ 17ms              ← 总账：帧间隔（含等屏幕）
//! 等屏幕：15.6ms                ← 它的拆法之一：`PresentMode::Vsync` 的等待（`unaccounted` ≥ 0.5 才多一行「未记」）
//! 逻辑：1.2ms                   ← 本帧回调（逻辑 + 绘制命令录制）
//! 绘制：0.3ms                   ← 回调之后的落笔 / 提交
//! ────────────────────────────
//! CPU：30% ｜ GPU：30%
//! 内存（CPU）：233MB           ← 参考稿是一行并排，260 宽拆成两行（不截断）
//! 内存（GPU）：233MB
//! ────────────────────────────
//! 当前总面数：10,000,000       ← 千分位逗号
//! 渲染总面数：20,000
//! 当前模型数量：4
//! 当前灯光数量：2
//! 数据：值                      ← 案例自有读数（`.extra`），`标签：值` 一行一个
//! ────────────────────────────
//! 备注：…                       ← 底注 30% 白；快捷键一行一个，不许用 `·` 串成一长行
//! 切换快捷键：W
//! ```

use geom23_engine::app::Frame;
use geom23_engine::stats::TelemetryView;

use crate::model::{PanelSpec, Row, Section};

/// 面板标题：所有案例都叫这四个字（也是 `Panels` 的键）。
pub const TITLE: &str = "性能参数";

/// 渲染器只有三种规范叫法（12-14 用户定）：光栅化 / 光线追踪 / 内置视口（带模式）。
///
/// 案例**不许**自己拼名字（`"光栅化 / 光线追踪"`、`"内置视口 · 软光栅"` 这类历史写法一律废弃）——
/// 名字不统一，同一个数字就找不着来源。
pub const RASTER: &str = "光栅化渲染器";
/// 光线追踪渲染器。
pub const RAYTRACE: &str = "光线追踪渲染器";
/// 内置视口渲染器：`内置视口-光照模式` / `内置视口-纹理模式` / `内置视口-线框模式`。
pub fn viewport(mode: &str) -> String {
    format!("内置视口-{mode}")
}

/// 执行链只有三种规范叫法：`CPU` / `GPU（Vulkan）` / `GPU（GLES）`。
///
/// `gpu = false` 一律 `CPU`（软光栅、软光追都在这条）；`api` 只用来区分 Vulkan 与 GLES，
/// 认不出来就写 `GPU`，绝不出现 `Cpu（soft）` / `GPU（Vulcan）` 这种一知半解。
pub fn driver(gpu: bool, api: Option<&str>) -> String {
    if !gpu {
        return "CPU".to_owned();
    }
    match api.map(|a| a.to_ascii_lowercase()) {
        Some(a) if a.contains("vulkan") => "GPU（Vulkan）".to_owned(),
        Some(a) if a.contains("gles") || a.contains("es3") => "GPU（GLES）".to_owned(),
        _ => "GPU".to_owned(),
    }
}

/// 渲染器那一行的归一：只认三种规范叫法，其余写法一律掰回来。
///
/// 「内置视口 · 软光栅」这种自创写法是老案例留下的；归一之后案例再写错也印不出第四种
/// （用户 12-14：「这参数怎么每个案例都不一样」——统一的口径放在 `Perf` 里，不放案例里）。
pub fn canon_renderer(text: &str) -> String {
    let t = text.trim();
    let low = t.to_lowercase();
    if low.contains("光线追踪") || low.contains("光追") || low.contains("raytrace") || low.contains("ray trace") {
        return RAYTRACE.to_owned();
    }
    if low.contains("内置视口") || low.contains("viewport") {
        // 旧写法「内置视口 · 软光栅」这类：尾巴不是模式名就按光照模式算，
        // 因为它画的就是 PBR 光照（`BuiltinViewport` 的默认模式）。
        for sep in ['-', '·', '・', '/', '：', ':'] {
            if let Some((_, tail)) = t.split_once(sep) {
                // 三种模式的正名只在这里认（`光照模式` / `纹理模式` / `线框模式`），
                // 少写「模式」两个字也认，别的尾巴一律当光照模式（`内置视口 · 软光栅` 就是这种）。
                let m = match tail.trim() {
                    "纹理模式" | "纹理" => "纹理模式",
                    "线框模式" | "线框" | "wire" => "线框模式",
                    _ => "光照模式",
                };
                return viewport(m);
            }
        }
        return viewport("光照模式");
    }
    if low.contains("光栅") || low.contains("raster") || low.contains("软光栅") {
        return RASTER.to_owned();
    }
    t.to_owned()
}

/// 驱动那一行的归一：`CPU` / `GPU（Vulkan）` / `GPU（GLES）`，其余写法一律掰回来。
///
/// 为什么要它：「内置视口 · 软光栅 / CPU（soft）」这种自创写法一旦开了一个头，
/// 每个案例都会长出自己的版本——`Perf::new` 现在**自己归一**，案例写错也印不出第四种。
pub fn canon_driver(text: &str) -> String {
    let t = text.trim();
    let low = t.to_lowercase();
    if low.contains("vulkan") || low.contains("vulcan") {
        return driver(true, Some("vulkan"));
    }
    if low.contains("gles") || low.contains("es3") || low.contains("opengl") {
        return driver(true, Some("gles"));
    }
    if low.contains("cpu") || low.contains("soft") || low.contains("软件") {
        return "CPU".to_owned();
    }
    if low.contains("gpu") {
        return "GPU".to_owned();
    }
    // 中文别名（`软光栅` / `软光追`）也归 CPU 那条。
    if low.contains("光栅") || low.contains("光追") {
        return "CPU".to_owned();
    }
    t.to_owned()
}

/// 抗锯齿那一行的规范写法：`关闭`，或「档位 + 算子」如 `中（SSAA 2× / FXAA）`。
/// 归一规则：空串 / `off` / `none` / `关闭` 一律 `关闭`；其余原样（档位名由 `render::aa` 给）。
pub fn aa_text(label: &str) -> String {
    let t = label.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("none") || t == "关闭" {
        "关闭".to_owned()
    } else {
        t.to_owned()
    }
}

/// 渲染量读数：GPU 时间 / 每帧 draw call / 每帧上传字节。
///
/// 三格各自独立为 `Option`：采集点还没填数时是 `None`，面板印 `--`（见 `UNMEASURED`），
/// 不许退化成 0（0 会被读成「真的没画 / 没传」）。
///
/// GPU 时间另有一条显式降级原因 [`RenderLoad::gpu_unavailable`]（#3）：当本帧确实没有
/// GPU 侧读数（CPU 软渲染 / GLES 未开 timestamp / 查询池未接）时，由采集侧填一个短原因，
/// 面板印「无 GPU 侧读数（原因）」，与「采集点还没接」的 `--` 区分开；
/// 两者都不是 0.0 ms。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RenderLoad {
    /// GPU 每帧时间（毫秒，滞后 1～2 帧）。
    pub gpu_time_ms: Option<f32>,
    /// 每帧 draw call 次数。
    pub draw_calls: Option<u32>,
    /// 每帧上传字节数。
    pub uploaded_bytes: Option<u64>,
    /// GPU 时间无读数时的短降级原因（如「CPU 软渲染」「GLES 无时间戳」）。
    /// 仅在 `gpu_time_ms` 为 `None` 时生效；`None` 表示采集点尚未接入（印 `--`）。
    pub gpu_unavailable: Option<&'static str>,
}

/// GPU 时间那一格的文案（#3/#36）：有实测值给毫秒；显式降级给「无 GPU 侧读数（原因）」；
/// 采集点未接给 `--`（见 `UNMEASURED`）。三种状态都不许印成 `0.0ms`。
pub fn gpu_time_text(load: &RenderLoad) -> String {
    if let Some(ms) = load.gpu_time_ms {
        return format!("{ms:.1}ms");
    }
    match load.gpu_unavailable {
        Some(reason) => format!("无 GPU 侧读数（{reason}）"),
        None => UNMEASURED.to_owned(),
    }
}

/// 窗口帧耗时的中位数 / p99 / 卡顿次数（案例用本地 `geom23_core::time::FrameStats` 喂给面板）。
///
/// 三个数同一把尺子：同一个 600 帧窗口、同一把分位口径，不许中位取本地窗、p99 取遥测窗。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameLoad {
    /// 窗口中位数帧耗时（毫秒，`p50`）。
    pub median_ms: f32,
    /// 窗口第 99 百分位帧耗时（毫秒，`p99`，最近秩、不插值）。
    pub p99_ms: f32,
    /// 窗口内卡顿次数：帧时间 > 中位数 2 倍计一次。
    pub stutters: u32,
}

/// 一帧的遥测快照（已换成显示用文字）：与 `Perf` 的案例自有数字分开，好单测。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metrics {
    pub fps: f32,
    /// **帧间隔**（相邻两帧的墙钟差，含 `PresentMode` 的等待），即面板上那个「总 ms」。
    pub avg_ms: f32,
    /// 窗口中位数帧耗时（毫秒，`p50`）；与 `p99_ms` 同一把尺子。
    pub median_ms: f32,
    /// 尾帧耗时（`p99`）：参考稿没有这一格，留着是给「卡顿」这一项兜底时用的。
    pub p99_ms: f32,
    /// 窗口内卡顿次数：帧时间 > 中位数 2 倍计一次。
    pub stutters: u32,
    /// 上面那个总 ms 的三段拆法（同一遥测窗口的均值）：等屏幕 / 本帧逻辑 / 本帧绘制。
    ///
    /// 为什么要拆：`Vsync` 下总 ms 恒等于刷新间隔（60 Hz = 16.7），一个 `0.5 fps` 的极端帧
    /// 和「什么都没画」的空台架会显示同一个数。拆开之后「等屏幕」与「本帧的活」各自可读，
    /// 才不会把节拍当成开销。
    pub wait_ms: f32,
    pub logic_ms: f32,
    pub paint_ms: f32,
    /// 总账减三段剩下的那一截（`FramePhases::unaccounted`）。**不上屏**：稳态实测只有 0.02 ms，
    /// 只有启动那一两个统计窗口里会冒到 1–2 ms（首帧建窗 / 首次落笔），印出来就是一行会自己消失的行，
    /// 面板还要跟着改高度。核对账用 `GEOM23_PHASES=1` 打日志。
    pub unaccounted_ms: f32,
    pub cpu_pct: f32,
    /// GPU 利用率文字（`GpuView::utilization_text` 的输出，取不到是 `--`）。
    pub gpu: String,
    /// 本项目显存文字（`GpuView::our_text` 的输出）。
    pub vram: String,
    /// 本进程工作集文字。
    pub ws: String,
    /// 渲染量三指标（GPU 时间 / draw call / 上传字节）；未填数时三格都是 `None`。
    pub render: RenderLoad,
}

/// 段未启用的哨兵值：负值。面板读到负值印「未启用」，不印 `0.0ms`。
///
/// 为什么不用 `0.0`：`0.0` 是「这一段真的没花时间」，「这个案例根本没有这一段」是另一件事——
/// 把后者填成 `0.0` 就是假读数（面板上一行 `阴影：0.0ms` 会被读成「阴影段花了 0.0」）。
pub const SEGMENT_OFF: f32 = -1.0;

/// `逻辑` 那一段的再拆（案例自己在回调里打点，面板只负责排版）。
///
/// 为什么让案例给而不是 SDK 自己算：这四段**只有案例知道**——`场景` 是它这一帧提交 3D 的耗时
/// （CPU 档是软光栅填充、GPU 档是装配 + 提交），`阴影` 是阴影段、`网格` 是背景网格、
/// `面板` 是覆盖层排版 + 三角形化 + 光栅。SDK 拿不到这个分层，硬猜出来的数就又是第二套口径。
///
/// `shadow_ms` / `grid_ms` 取 [`SEGMENT_OFF`] 表示这一段**未启用**（不是 0ms）；
/// 案例真有这两段打点时才传非负值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    /// 3D 出图（CPU：软光栅；GPU：装配 + 提交），**不含阴影**。
    pub scene_ms: f32,
    /// 阴影段；[`SEGMENT_OFF`] = 本案例没有阴影段。
    pub shadow_ms: f32,
    /// 背景网格 / 取景绘件；[`SEGMENT_OFF`] = 本案例没有背景网格段。
    pub grid_ms: f32,
    /// UI 覆盖层（排版 + 三角形化 + 层光栅 + 贴层）。
    pub ui_ms: f32,
}

impl Parts {
    /// 阴影段读数；未启用返回 `None`。
    pub fn shadow(&self) -> Option<f32> {
        (self.shadow_ms >= 0.0).then_some(self.shadow_ms)
    }

    /// 背景网格段读数；未启用返回 `None`。
    pub fn grid(&self) -> Option<f32> {
        (self.grid_ms >= 0.0).then_some(self.grid_ms)
    }

    /// 已启用各段之和（未启用段不计入）。
    pub fn sum(self) -> f32 {
        self.scene_ms + self.ui_ms + self.shadow().unwrap_or(0.0) + self.grid().unwrap_or(0.0)
    }
}

/// [`Parts`] 的滑动平均：案例每帧 `feed` 一次，面板拿 [`avg`](Self::avg) 那一份。
///
/// 为什么必须有这一层：`Perf` 每帧新建，自己没有跨帧状态；而面板上的 `逻辑` 是**遥测窗口的均值**，
/// 案例手里的 `view.ms` / 覆盖层耗时却是**本帧瞬时值**。直接并排印会出现「逻辑 0.1，场景 0.9」这种
/// 自相矛盾的读数——不是画错了，是两个口径混着读。
/// 攒够窗口再平均，四段与 `逻辑` 才是同一把尺子，`逻辑 - 四段和` 那一行的核对才有意义。
#[derive(Clone, Copy, Debug)]
pub struct PartsMeter {
    ring: [Parts; Self::WINDOW],
    at: usize,
    filled: usize,
}

impl PartsMeter {
    /// 窗口长度。与遥测的统计窗口（100 ms ≈ 6 帧）同量级偏长一点：
    /// 短了抖、长了盖掉「切档 / 开面板」这类真实台阶。
    pub const WINDOW: usize = 30;

    const ZERO: Parts = Parts { scene_ms: 0.0, shadow_ms: SEGMENT_OFF, grid_ms: SEGMENT_OFF, ui_ms: 0.0 };

    pub const fn new() -> Self {
        Self { ring: [Self::ZERO; Self::WINDOW], at: 0, filled: 0 }
    }

    /// 收一帧的四段，返回窗口均值（可直接交给 [`Perf::parts`]）。
    pub fn feed(&mut self, parts: Parts) -> Parts {
        self.ring[self.at] = parts;
        self.at = (self.at + 1) % Self::WINDOW;
        if self.filled < Self::WINDOW {
            self.filled += 1;
        }
        self.avg()
    }

    /// 当前窗口均值；一帧都没喂过时场景 / 面板是 0，阴影 / 网格保持 [`SEGMENT_OFF`]。
    /// 阴影 / 网格段：启用的帧按真值计入，未启用的帧按 **0** 计入同一个窗口长度——
    /// 这样「只有 1/30 帧开了阴影」不会在读数里冒充「开了 30 帧」，
    /// 也保住「四段之和 ≤ 逻辑」这条（`sum` 只加启用段）。一帧都没启用 → 仍是 `OFF`，不平均成 0.0。
    pub fn avg(&self) -> Parts {
        if self.filled == 0 {
            return Self::ZERO;
        }
        let n = self.filled as f32;
        let mut scene = 0.0;
        let mut ui = 0.0;
        let mut shadow: (f32, usize) = (0.0, 0);
        let mut grid: (f32, usize) = (0.0, 0);
        for p in self.ring.iter().take(self.filled).copied() {
            scene += p.scene_ms;
            ui += p.ui_ms;
            if let Some(v) = p.shadow() {
                shadow.0 += v;
                shadow.1 += 1;
            }
            if let Some(v) = p.grid() {
                grid.0 += v;
                grid.1 += 1;
            }
        }
        Parts {
            scene_ms: scene / n,
            shadow_ms: if shadow.1 > 0 { shadow.0 / n } else { SEGMENT_OFF },
            grid_ms: if grid.1 > 0 { grid.0 / n } else { SEGMENT_OFF },
            ui_ms: ui / n,
        }
    }
}

impl Default for PartsMeter {
    fn default() -> Self {
        Self::new()
    }
}

/// 一扇性能面板的全部数据。**只有数字与句子，没有坐标、颜色、字号。**
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Perf {
    /// 「当前渲染器」那一行的值（案例自己给：货架名 / 内置视口名 / 光追通道名）。
    pub renderer: String,
    /// 「当前驱动」那一行的值（`CPU` / `GPU（Vulkan）` / `GPU（GLES）`，走 [`driver`]）。
    pub driver: String,
    /// 「当前抗锯齿」那一行的值（`关闭` / `中（SSAA 2×）`，走 [`aa_text`]）。
    pub aa: String,
    /// 模型数量。
    pub models: usize,
    /// 全精度总面数（不剔除、不降 LOD）。
    pub total_tris: u64,
    /// 本帧真正提交的面数。
    pub drawn_tris: u64,
    /// 场景里的灯数（太阳 + 点 / 聚 / 面，按**净值**数：`fold` 之后的表长）。
    pub lights: usize,
    /// 案例自有的读数行（`标签：值` 一行一个），排在四行场景计数之后。
    pub extra: Vec<String>,
    /// 备注与快捷键：**一条一行**，全部按 30% 白画（参考稿「快捷键一行一个」）。
    pub keys: Vec<String>,
    /// `逻辑` 的再拆（案例给；`None` = 这个案例还没有内部分段，面板只报逻辑总数）。
    pub parts: Option<Parts>,
    /// 窗口帧耗时中位数 / 卡顿次数（案例用本地 `FrameStats` 喂；`None` = 未接入）。
    pub frame_load: Option<FrameLoad>,
    /// 渲染量三指标（GPU 时间 / draw call / 上传字节）；未填数时三格都是 `None`。
    pub render: RenderLoad,
    /// 上卡的紧凑档：`true` = 只印**有数**的行（三指标未接时那几行、`未启用`、抗锯齿那行不上卡）。
    ///
    /// 为什么要有：窗口面板可以印一行「网格：未启用」把「这段没做」说清楚，
    /// 读数卡（240 pt 宽、12 pt 字、十几行就占满左半屏）上这几行只占地方、一个数都不给。
    /// 「未启用 ≠ 0.0ms」这条规矩管的是**面板**；卡是摘录，不是台账。
    pub compact: bool,
    /// 「当前驱动」那一行后面的注（`· 未出图` 这类），空串 = 不加。
    ///
    /// 用途只有一个：**选了 GPU 链但这台机器上没出图**。此时驱动行不能退回 `CPU`——
    /// 那等于把「用户按了 2/3」这件事抹掉，看着就像键没生效；写 `GPU（GLES）· 未出图`，
    /// 一眼就知道「选了，链没起来」。注只描述状态，原因是案例自己的 `error` 读数，别塞这儿。
    pub driver_note: String,
    /// 「当前驱动」**下面**的提示（按键说明这类「不是读数」的字），按 40% 白画。
    ///
    /// 为什么钉死在驱动下面而不是随便往下加一行：提示要贴着它说明的那一行，
    /// 「当前驱动：GPU（Vulkan）」读完，下一行就是「怎么换」。空串 = 不插这行。
    /// 可含 `\n`：每行一条提示，按行依次插在驱动下面（六个快捷键一行放不下时用）。
    pub hint: String,
}

impl Perf {
    /// 上卡：只印有数的行（见 [`Perf::compact`]）。
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// 在「当前驱动」**下面**插提示（白 40%）：`1 CPU · 2 Vulkan · 3 GLES`。
    ///
    /// 文案由渲染器货架给（`geom23_pipeline::shortcut::Switch::hint()`）；可含 `\n` 分多行，
    /// 每行一条、按顺序插在驱动下面。整段提示是给**驱动 / 渲染器那两行**做注解的，
    /// 别的快捷键说明该走 [`Perf::keys`]（底注区）。
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = text.into();
        self
    }

    /// 在「当前驱动」那一行后面加一个状态注（`· 未出图`）；空串 = 不加。
    ///
    /// 只在「请求了 GPU 链但本帧没出图」时用（见 [`Perf::driver_note`]）：那一行必须继续写
    /// 用户**选的**那条链，不许退回 `CPU`——退回去就看不出键生效过。
    pub fn driver_note(mut self, note: impl Into<String>) -> Self {
        self.driver_note = note.into();
        self
    }

    pub fn new(renderer: impl Into<String>, driver: impl Into<String>) -> Self {
        Self {
            // 归一在入口做一次：案例传什么写法，面板上只可能出现三种渲染器 / 三种驱动。
            renderer: canon_renderer(&renderer.into()),
            driver: canon_driver(&driver.into()),
            aa: aa_text(""),
            ..Default::default()
        }
    }

    /// 当前抗锯齿（第三组第 3 行）。不调 = `关闭`——**「没接抗锯齿」是真的关闭，不是「没填」**。
    ///
    /// 参数是档位文字（`render::aa::Level::name()`，或带算子的 `中（SSAA 2× / FXAA）`）；
    /// 归一走 [`aa_text`]，`off` / 空串都印成 `关闭`。抗锯齿与设备、渲染器无关，
    /// 所以这一行在光栅、光追、三条执行链上是同一个格式。
    pub fn aa(mut self, label: impl AsRef<str>) -> Self {
        self.aa = aa_text(label.as_ref());
        self
    }

    pub fn counts(mut self, models: usize, total_tris: u64, drawn_tris: u64) -> Self {
        self.models = models;
        self.total_tris = total_tris;
        self.drawn_tris = drawn_tris;
        self
    }

    /// 当前灯光数量（参考稿第四组第 4 行）。不调就是 0——**0 是真的 0**，不是「没填」。
    pub fn lights(mut self, lights: usize) -> Self {
        self.lights = lights;
        self
    }

    /// 案例自有读数（`标签：值`）。排在「当前灯光数量」之后、分隔线之前。
    pub fn extra(mut self, lines: Vec<String>) -> Self {
        self.extra = lines;
        self
    }

    /// 快捷键 / 备注：一条一个 `String`（不许用 `·` 压成一行）。
    pub fn keys(mut self, lines: Vec<String>) -> Self {
        self.keys = lines;
        self
    }

    /// `逻辑` 的再拆（案例在回调里自己给这四段，见 [`Parts`]）。
    ///
    /// 不调它就只报 `逻辑` 总数——不许为了凑版式编 0.0：`0.0` 是「这一段真的不用时间」，
    /// 和「这个案例还没有分段」不是一件事。
    pub fn parts(mut self, parts: Parts) -> Self {
        self.parts = Some(parts);
        self
    }

    /// 喂窗口帧耗时中位数与卡顿次数（案例在本地攒一份 `FrameStats`，读完再传）。
    pub fn frame_load(mut self, load: FrameLoad) -> Self {
        self.frame_load = Some(load);
        self
    }

    /// 喂渲染量三指标（GPU 时间 / draw call / 上传字节）；取不到的格保持 `None`。
    pub fn render_load(mut self, load: RenderLoad) -> Self {
        self.render = load;
        self
    }

    /// 摊成 `PanelSpec`：四组读数 + 底注（组之间由 `draw_spec` 画通栏分隔线）。
    pub fn spec(&self, frame: &Frame<'_>) -> PanelSpec {
        let view = TelemetryView::from_telemetry(frame.telemetry()).with_render(*frame.render_state());
        if crate::env::phases() {
            let p = view.phases;
            eprintln!(
                "[phases] total {:.2} = wait {:.2} + logic {:.2} + paint {:.2} + present {:.2} + 未记 {:.2}（samples {}）",
                view.avg_ms, p.wait.avg_ms, p.logic.avg_ms, p.paint.avg_ms, p.present.avg_ms, p.unaccounted.avg_ms, view.samples
            );
        }
        let m = Metrics {
            fps: view.fps,
            avg_ms: view.avg_ms,
            median_ms: self.frame_load.map(|f| f.median_ms).unwrap_or(0.0),
            // 本地窗口喂了就用本地窗的 p99（与中位 / 卡顿同尺）；没喂则退回遥测窗的 p99。
            p99_ms: self.frame_load.map(|f| f.p99_ms).unwrap_or(view.p99_ms),
            stutters: self.frame_load.map(|f| f.stutters).unwrap_or(0),
            // 三段拆法取同一窗口的均值：与上面那个总 ms 同源，加起来才对得上。
            wait_ms: view.phases.wait.avg_ms,
            logic_ms: view.phases.logic.avg_ms,
            // GDI 后端「贴后缓冲」就算呈现，`present` 恒 0（`FramePhases::present` 的注释），
            // 所以绘制段必须是 `paint + present`，只看 `paint` 会把将来 GPU 通路的账漏掉。
            paint_ms: view.phases.paint.avg_ms + view.phases.present.avg_ms,
            unaccounted_ms: view.phases.unaccounted.avg_ms,
            cpu_pct: view.cpu_pct,
            gpu: view
                .gpu
                .as_ref()
                .map(|g| measured(g.utilization_text()))
                .unwrap_or_else(|| UNMEASURED.into()),
            vram: view
                .gpu
                .as_ref()
                // 遥测给的是 `OUR 187 MB` / `OUR N/A`（`OUR` 是「本进程」的口径标记）；
                // 面板那一行已经写着「GPU使用内存」，前缀去掉才不重复。取不到就 `--`
                // ——遥测自己的 `N/A` 也在 `measured` 里折成同一份字面。
                .map(|g| {
                    let t = g.our_text();
                    let t = t.strip_prefix("OUR ").unwrap_or(&t);
                    measured(t)
                })
                .unwrap_or_else(|| UNMEASURED.into()),
            ws: view
                .mem
                .and_then(|mem| mem.process_rss)
                .map(|b| format!("{:.0} MB", b as f64 / 1_048_576.0))
                .unwrap_or_else(|| UNMEASURED.into()),
            render: self.render,
        };
        self.spec_from(&m)
    }

    /// 纯函数那一半：给定遥测文字就出 `PanelSpec`（单测只测这个，不用造 `Frame`）。
    pub fn spec_from(&self, m: &Metrics) -> PanelSpec {
        let mut spec = PanelSpec::new(TITLE);
        for (index, lines) in self.groups(m).into_iter().enumerate() {
            let mut rows: Vec<Row> = lines
                .into_iter()
                .filter(|line| !(self.compact && has_no_number(line)))
                .map(Row::Line)
                .collect();
            // 提示紧贴「当前驱动」（第一组第 2 行）下面：读完驱动，下一行就知道怎么换。
            // 用 `Row::Note` 而不是 `Row::Line`：卡上按 40% 白画，面板上按次要色画，一处定义两处一致。
            // 提示可含 `\n`（每行一条，例如六个快捷键分两行）：逐行插在驱动下面，顺序不变。
            if index == 0 && !self.hint.is_empty() {
                let at = rows.len().min(2);
                for (offset, line) in self.hint.lines().enumerate() {
                    rows.insert(at + offset, Row::Note(line.to_owned()));
                }
            }
            if rows.is_empty() {
                // 整组都没数（紧凑档下常见）：这一组连组头都不留，别在卡上留一段空白。
                continue;
            }
            spec = spec.push(Section::new("").rows(rows));
        }
        if !self.keys.is_empty() {
            spec = spec.footer(self.keys.clone());
        }
        spec
    }

    /// 四个标准组的行（顺序钉死：谁在画 / 多快 / 吃多少 / 画了多少 + 案例自有）。
    fn groups(&self, m: &Metrics) -> Vec<Vec<String>> {
        let mut counts = vec![
            format!("当前总面数：{}", thousands(self.total_tris)),
            format!("渲染总面数：{}", thousands(self.drawn_tris)),
            format!("当前模型数量：{}", thousands(self.models as u64)),
            format!("当前灯光数量：{}", thousands(self.lights as u64)),
        ];
        counts.extend(self.extra.iter().cloned());
        // 驱动那一行：名字 + 状态注。注为空就只印名字，绝不会印出尾随空格。
        // 注以 `·` 开头时不加空格（中文排版里 `GPU（GLES）· 未出图` 是连着的）。
        let driver = if self.driver_note.is_empty() {
            self.driver.clone()
        } else if self.driver_note.starts_with('·') {
            format!("{}{}", self.driver, self.driver_note)
        } else {
            format!("{} {}", self.driver, self.driver_note)
        };
        vec![
            vec![
                format!("当前渲染器：{}", self.renderer),
                format!("当前驱动：{driver}"),
                // 第三行：抗锯齿。与设备、与渲染器都无关，所以永远在这一组里出现。
                format!("当前抗锯齿：{}", self.aa),
            ],
            frame_rows(m, self.parts),
            vec![
                format!("CPU：{:.0}% ｜ GPU：{}", m.cpu_pct, m.gpu),
                // 参考稿 372 宽把两项内存并成一行；260 宽一行放不下（会截成「GPU使用内存…」），
                // 于是拆两行、标签改短——**同一份数仍然只报一次**，只是换了排法。
                format!("内存（CPU）：{}", m.ws),
                format!("内存（GPU）：{}", m.vram),
            ],
            counts,
        ]
    }
}

/// 紧凑档（上卡）的行过滤：**一个数都没有**的行不上卡。
///
/// 判定按**行头**，不按结尾字面：取不到数的行现在写 `--`（见 `UNMEASURED`），而「其它：--」
/// 「中位帧：--」「卡顿：--」这三行**必须留着**（用户 12-15：不许消失）。按字面判会一锅端。
/// 所以只认这几类：三指标行（GPU 时间 / Draw Call / 上传，采集点没接时整行没数）、
/// 「…：未启用」，以及抗锯齿那一行（印的是档位字，不是数）。案例自有 `extra` 行的值总带数。
fn has_no_number(line: &str) -> bool {
    line.ends_with("：未启用")
        || line.starts_with("GPU 时间：")
        || line.starts_with("Draw Call：")
        || line.starts_with("上传：")
        || line.starts_with("当前抗锯齿：")
}

/// 帧率那一组的行：**第一行是总账**（`FPS ｜ 帧间隔 ms`），下面三行把它拆开。
///
/// 为什么必须拆：面板上那个毫秒来自 `Telemetry.frame.avg`（相邻两帧的墙钟差），`PresentMode::Vsync`
/// 下它**恒等于刷新间隔**——空台架（两个数字、0.1 ms 的活）和满场景会显示同一个数，看的人一定
/// 误判成「慢」。拆成「等屏幕 / 逻辑 / 绘制」之后，谁花掉的、还剩多少没记，一屏读得出来
/// （`00_doc/00_必读/03_geom23 USD 规范.md`）。
///
/// 软光栅在 2 倍屏上常常 0.5 fps：整数取整会印成「0」，那是假读数——低于 10 留一位小数。
fn frame_rows(m: &Metrics, parts: Option<Parts>) -> Vec<String> {
    // 总账：帧间隔是墙钟差（含等屏），不是 CPU 成本——别把帧间隔当 CPU 时间读。
    let mut rows = vec![
        format!("FPS：{} ｜ 帧间隔 {:.0}ms", fps_text(m.fps), m.avg_ms),
        format!("等屏幕（呈现等待）：{:.1}ms", m.wait_ms),
        format!("逻辑（CPU 回调）：{:.1}ms", m.logic_ms),
    ];
    // `逻辑` 的内部分段：案例给得出就逐段列（缩进两格，读作「逻辑的下一层」）。
    // 段未启用印「未启用」，不印 0.0ms。
    //
    // **「其它」永远有一行**（用户 12-15 定稿）：它 = `逻辑` 减去四段之后剩下的那点。
    // 算得出来就印毫秒（哪怕 0.1）；算不出来（四段之和超过 `逻辑`，说明两个口径对不上）
    // 就印 `--`。小到看不见、或者为负，都不许让整行消失——一消失就分不清
    // 「这段没花时间」和「这段没人量」，与「未启用 ≠ 0.0ms」是同一条规矩。
    if let Some(p) = parts {
        rows.push(format!("  场景：{:.1}ms", p.scene_ms));
        match p.shadow() {
            Some(v) => rows.push(format!("  阴影：{v:.1}ms")),
            None => rows.push("  阴影：未启用".into()),
        }
        match p.grid() {
            Some(v) => rows.push(format!("  网格：{v:.1}ms")),
            None => rows.push("  网格：未启用".into()),
        }
        rows.push(format!("  面板：{:.1}ms", p.ui_ms));
        rows.push(other_row(m.logic_ms - p.sum()));
    } else {
        // 案例没接部件计量：四段一个数都没有，「其它」照旧留一行说清楚（不是不画）。
        rows.push(OTHER_UNMEASURED.to_owned());
    }
    rows.push(format!("绘制（落笔/提交）：{:.1}ms", m.paint_ms));
    // CPU 成本：逻辑 + 绘制，剔除等屏幕；帧间隔 ≠ CPU 成本。
    rows.push(format!("CPU 成本：{:.1}ms（剔除等屏）", m.logic_ms + m.paint_ms));
    // 尾帧分位与卡顿：p99 与中位数同一把尺子；卡顿 = 帧时间 > 中位 2 倍。
    // **一项一行**：260 宽把三项并一行会截成「卡顿：0…」，等于没印。
    rows.push(format!("p99 尾帧：{:.1}ms", m.p99_ms));
    // 无样本时印 `--`，不印 `0.0ms / 0 次`。
    //
    // 为什么：中位帧 0.0 会被读成「帧很短、性能很好」，实际是**这条线没接**——
    // 早期案例 从未喂过 `FrameLoad`，遥测窗口空着就落到 0。这跟 `SEGMENT_OFF` 同一条规矩：
    // 「这一段真没花时间」和「这一段没有读数」是两件事，不许用同一个数字表示。
    rows.push(if m.median_ms > 0.0 {
        format!("中位帧：{:.1}ms", m.median_ms)
    } else {
        format!("中位帧：{UNMEASURED}")
    });
    rows.push(if m.median_ms > 0.0 {
        format!("卡顿：{} 次", m.stutters)
    } else {
        format!("卡顿：{UNMEASURED}")
    });
    // 渲染量三指标：采集点未填数时就写 `--`（同一份字面，见 UNMEASURED），不退化成 0；一项一行。
    // GPU 时间另有显式降级文案（CPU 软渲染 / GLES 无 timestamp），见 gpu_time_text（#3）。
    let gpu_time = gpu_time_text(&m.render);
    let draws = m
        .render
        .draw_calls
        .map(|v| format!("{v}"))
        .unwrap_or_else(|| UNMEASURED.into());
    let bytes = m
        .render
        .uploaded_bytes
        .map(|v| format!("{} B", thousands(v)))
        .unwrap_or_else(|| UNMEASURED.into());
    rows.push(format!("GPU 时间：{gpu_time}"));
    rows.push(format!("Draw Call：{draws}"));
    rows.push(format!("上传：{bytes}"));
    rows
}

/// 取不到数时的字面（用户 12-15 定稿）：**留位，印 `--`**——不许整行消失，也不许印 0
/// 冒充「真的是 0」（GPU 利用率取不到就是取不到，写 0% 是在骗人）。同一份字面也给
/// 「其它」用，免得卡上出现 `N/A` / `—` / `--` 三种写法。
const UNMEASURED: &str = "--";

/// 遥测文字过一次「有没有数」的闸：空串 / `N/A` / `--` 一律折成 `UNMEASURED`。
///
/// 为什么要这一步：取不到数有两种来源——**没有** `gpu`（`None`）和**遥测自己**回了
/// `OUR N/A`（`Some("N/A")`）。只处理前者，卡上就还是会出现 `N/A`，与 `--` 两套写法并存。
fn measured(text: impl Into<String>) -> String {
    let text = text.into();
    match text.trim() {
        "" | "N/A" | "--" => UNMEASURED.to_owned(),
        _ => text,
    }
}

/// 「其它」算不出来时的字面：用户 12-15 定稿——**不许消失，也不许印 0.0**。
const OTHER_UNMEASURED: &str = "  其它：--";

/// 「其它」那一行：`逻辑` 减去四段剩下的部分。
///
/// `rest >= 0` 是算得出的（含 0.0——真的没有剩余就是 0.0）；`rest < 0` 说明四段之和
/// 比总账还大，两个口径对不上，此时报 `--` 而不是负数。
fn other_row(rest: f32) -> String {
    if rest >= 0.0 {
        format!("  其它：{rest:.1}ms")
    } else {
        OTHER_UNMEASURED.to_owned()
    }
}

/// 帧率文字：≥10 取整（`123`），<10 留一位小数（`0.5` / `1.2`）。
///
/// 为什么要这一条：软光栅在 2 倍屏上跑 2560×1600，实际就是 0.5 fps；整数取整印成「0」
/// 会让人以为面板没在更新。参考稿里的 `123` 是 60Hz 机器上的常态，慢帧这一档得说真话。
pub fn fps_text(fps: f32) -> String {
    if fps >= 10.0 {
        format!("{}", fps.round() as i64)
    } else {
        format!("{fps:.1}")
    }
}

/// 千分位：`10000000` → `10,000,000`（参考稿每一格都带逗号）。
pub fn thousands(v: u64) -> String {
    let digits = v.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Perf {
        Perf::new(viewport("光照模式"), driver(false, None))
            .aa("中（SSAA 2×）")
            .counts(6, 501_152, 273_920)
            .lights(2)
            .keys(vec!["G 切档".into(), "S 换小类".into()])
    }

    const METRICS: Metrics = Metrics {
        fps: 60.0,
        avg_ms: 16.6,
        median_ms: 16.0,
        p99_ms: 18.0,
        stutters: 1,
        wait_ms: 15.6,
        logic_ms: 0.6,
        paint_ms: 0.4,
        unaccounted_ms: 0.0,
        cpu_pct: 42.0,
        gpu: String::new(),
        vram: String::new(),
        ws: String::new(),
        render: RenderLoad {
            gpu_time_ms: None,
            draw_calls: None,
            uploaded_bytes: None,
            gpu_unavailable: None,
        },
    };

    /// 四段必须走同一把尺子：`PartsMeter` 攒窗口再平均，不是把本帧瞬时值印上去。
    #[test]
    fn parts_meter_averages_and_never_exceeds_logic_by_instant_spikes() {
        let mut meter = PartsMeter::new();
        assert_eq!(meter.avg().sum(), 0.0, "没喂过就是四个 0");
        // 一帧 0.9 的尖峰、随后 29 帧 0.1：均值必须被摊平，而不是一直印 0.9。
        let spike = Parts { scene_ms: 0.9, shadow_ms: 0.0, grid_ms: 0.0, ui_ms: 0.0 };
        let flat = Parts { scene_ms: 0.1, shadow_ms: 0.0, grid_ms: 0.0, ui_ms: 0.2 };
        meter.feed(spike);
        for _ in 0..29 {
            meter.feed(flat);
        }
        let avg = meter.avg();
        assert!((avg.scene_ms - (0.9 + 0.1 * 29.0) / 30.0).abs() < 1e-4, "场景段是窗口均值");
        assert!((avg.ui_ms - 0.2 * 29.0 / 30.0).abs() < 1e-4, "面板段同理");
        // 再喂一帧就把最老的一帧挤出去：窗口是滑动的，不是全历史平均。
        let _ = meter.feed(flat);
        assert!(meter.avg().scene_ms <= (0.9 + 0.1 * 28.0 + 0.1) / 30.0 + 1e-4);
    }

    /// 四组、组头一律空、标题固定「性能参数」：所有案例长的就是这一份。
    #[test]
    fn spec_is_the_same_four_groups_everywhere() {
        let perf = sample();
        let m = Metrics { gpu: "30%".into(), vram: "356MB".into(), ws: "271MB".into(), ..METRICS };
        let groups = perf.groups(&m);
        assert_eq!(groups.len(), 4, "四组：渲染器 / 帧率 / 占用 / 场景计数");
        assert_eq!(groups.iter().map(|g| g.len()).collect::<Vec<_>>(), vec![3, 12, 3, 4]);
        assert_eq!(groups[0][0], "当前渲染器：内置视口-光照模式");
        assert_eq!(groups[0][1], "当前驱动：CPU");
        assert_eq!(groups[0][2], "当前抗锯齿：中（SSAA 2×）", "驱动下面紧跟抗锯齿");
        assert_eq!(groups[1][0], "FPS：60 ｜ 帧间隔 17ms", "第一行是总账：FPS 与帧间隔");
        assert_eq!(groups[1][1], "等屏幕（呈现等待）：15.6ms", "总账下面拆开：节拍等待");
        assert_eq!(groups[1][2], "逻辑（CPU 回调）：0.6ms", "本帧回调");
        assert_eq!(groups[1][3], "  其它：--", "没接部件计量也留一行「其它」，算不出来印 --");
        assert_eq!(groups[1][4], "绘制（落笔/提交）：0.4ms", "回调之后的落笔/提交");
        assert_eq!(groups[2][0], "CPU：42% ｜ GPU：30%");
        assert_eq!(groups[2][1], "内存（CPU）：271MB");
        assert_eq!(groups[2][2], "内存（GPU）：356MB");
        assert_eq!(groups[3][0], "当前总面数：501,152", "千分位逗号");
        assert_eq!(groups[3][2], "当前模型数量：6");
        assert_eq!(groups[3][3], "当前灯光数量：2");
        let spec = perf.spec_from(&m);
        assert_eq!(spec.title, TITLE);
        assert_eq!(TITLE, "性能参数");
        assert_eq!(spec.sections.len(), 4);
        assert!(spec.sections.iter().all(|s| s.title.is_empty()), "读数面板不写组头");
        assert_eq!(spec.footer.len(), 2, "快捷键一条一行");
    }

    /// 驱动行尾的状态注：`GPU（GLES）· 未出图` —— 选了链但没出图，行不能退成 `CPU`。
    #[test]
    fn driver_note_keeps_the_chain_the_user_chose() {
        let perf = Perf::new(viewport("光照模式"), driver(true, Some("gles")))
            .driver_note("· 未出图");
        let g = perf.groups(&METRICS);
        assert_eq!(g[0][1], "当前驱动：GPU（GLES）· 未出图", "选的链不许被回落抹掉");
        // 不加注时不许留尾随空格（卡上一行就 240 pt，多一个空格都可能挤掉一个字）。
        let plain = Perf::new(viewport("光照模式"), driver(true, Some("gles")));
        assert_eq!(plain.groups(&METRICS)[0][1], "当前驱动：GPU（GLES）");
    }

    /// 提示行：必须紧贴在「当前驱动」**下面一行**，而且是弱字（白 40%）——它说明的是驱动那行怎么换。
    #[test]
    fn hint_sits_right_under_driver_and_is_weak() {
        let hint = "1：CPU  |  2：Vulcan  |  3：GLES";
        let perf = sample().hint(hint);
        let lines = perf.spec_from(&METRICS).lines();
        let driver = lines
            .iter()
            .position(|l| l.text.starts_with("当前驱动："))
            .expect("驱动那行必须在");
        assert_eq!(lines[driver + 1].text, hint, "提示紧跟驱动下面一行");
        assert!(lines[driver + 1].weak, "提示是弱字（白 40%），不是一条读数");
        assert!(lines[driver + 2].text.starts_with("当前抗锯齿："), "抗锯齿被挤到提示下面");
        // 不传提示就不许凭空多一行（默认空串 = 不插）。
        let plain = sample().spec_from(&METRICS).lines();
        assert!(plain.iter().all(|l| l.text != hint));
        assert_eq!(plain.len() + 1, lines.len(), "有提示只多这一行");
    }

    /// 提示可含 `\n`：每行一条、按顺序插在驱动下面，都是弱字（六个快捷键分两行就是这条）。
    #[test]
    fn multi_line_hint_inserts_each_line_under_driver() {
        let first = "1 CPU · 2 Vulkan · 3 GLES";
        let second = "4 内置视口 · 5 光栅化 · 6 光线追踪";
        let perf = sample().hint(format!("{first}\n{second}"));
        let lines = perf.spec_from(&METRICS).lines();
        let driver = lines
            .iter()
            .position(|l| l.text.starts_with("当前驱动："))
            .expect("驱动那行必须在");
        assert_eq!(lines[driver + 1].text, first);
        assert_eq!(lines[driver + 2].text, second);
        assert!(lines[driver + 1].weak && lines[driver + 2].weak, "两行都是弱字");
        assert!(
            lines[driver + 3].text.starts_with("当前抗锯齿："),
            "两行提示之后才轮到抗锯齿"
        );
        let plain = sample().spec_from(&METRICS).lines();
        assert_eq!(plain.len() + 2, lines.len(), "两行提示多两行");
    }

    /// 帧率组固定行：总账 / 等屏 / 逻辑 / 其它 / 绘制 / CPU 成本 / 尾帧三项 / 渲染量三项，**一项一行**。
    #[test]
    fn frame_group_is_always_the_total_plus_three_parts() {
        let perf = sample();
        let g = perf.groups(&METRICS)[1].clone();
        assert_eq!(g.len(), 12, "总账 1 + 拆法 3 + 其它 1 + CPU 成本 1 + 尾帧 3 + 渲染量 3");
        assert!(g[0].starts_with("FPS："), "第一行永远是 FPS 与帧间隔");
        assert_eq!(g[1], "等屏幕（呈现等待）：15.6ms");
        assert_eq!(g[2], "逻辑（CPU 回调）：0.6ms");
        assert_eq!(g[3], "  其它：--", "算不出来也必须留着这一行");
        assert_eq!(g[4], "绘制（落笔/提交）：0.4ms");
        assert_eq!(g[5], "CPU 成本：1.0ms（剔除等屏）", "CPU 成本 = 逻辑 + 绘制，不含等屏");
        assert_eq!(g[6], "p99 尾帧：18.0ms");
        assert_eq!(g[7], "中位帧：16.0ms");
        assert_eq!(g[8], "卡顿：1 次");
        assert_eq!(g[9], "GPU 时间：--", "三指标没数时印 --，不许退化成 0，也不配符号（◐ 会变豆腐块）");
        assert_eq!(g[10], "Draw Call：--");
        assert_eq!(g[11], "上传：--");
        // 三段合计必须落回总账附近（这里 15.6 + 0.6 + 0.4 ≈ 16.6），否则就是记账错。
        let m = &METRICS;
        assert!((m.wait_ms + m.logic_ms + m.paint_ms + m.unaccounted_ms - m.avg_ms).abs() < 0.05);
    }

    /// 「其它」这一行**永远在**：算得出来印毫秒，算不出来印 `--`，小到 0.0 也不许消失。
    #[test]
    fn other_row_never_disappears() {
        // 四段之和比逻辑还大 = 两个口径对不上，报 `--`，不许印负数。
        let over = Parts { scene_ms: 0.5, shadow_ms: 0.0, grid_ms: 0.0, ui_ms: 0.4 };
        assert_eq!(other_row(0.6 - over.sum()), OTHER_UNMEASURED);
        // 真的没有剩余：0.0 是**量出来的零**，不是「没量」。
        assert_eq!(other_row(0.0), "  其它：0.0ms");
        assert_eq!(other_row(0.34), "  其它：0.3ms");
        // 整组行里：接了部件计量、剩余 0.1 也留着；剩余为负换成 `--`。
        let perf = sample().parts(Parts { scene_ms: 0.3, shadow_ms: 0.0, grid_ms: 0.0, ui_ms: 0.2 });
        let g = perf.groups(&METRICS)[1].clone();
        let other = g.iter().position(|r| r.starts_with("  其它：")).expect("其它 这一行必须在");
        assert_eq!(g[other], "  其它：0.1ms", "0.6 − (0.3+0.2) = 0.1");
        let perf = sample().parts(Parts { scene_ms: 0.9, shadow_ms: 0.0, grid_ms: 0.0, ui_ms: 0.2 });
        let g = perf.groups(&METRICS)[1].clone();
        let other = g.iter().position(|r| r.starts_with("  其它：")).expect("其它 这一行还是得在");
        assert_eq!(g[other], OTHER_UNMEASURED, "四段超过逻辑：印 --，不印 -0.5ms");
    }

    #[test]
    fn gpu_time_text_distinguishes_value_unavailable_and_unwired() {
        // 有真实回读值：毫秒。
        assert_eq!(
            gpu_time_text(&RenderLoad {
                gpu_time_ms: Some(1.234),
                ..RenderLoad::default()
            }),
            "1.2ms"
        );
        // 显式降级（CPU 软渲染 / GLES 无 timestamp）：说清是「无 GPU 侧读数」+ 原因，不是 0。
        assert_eq!(
            gpu_time_text(&RenderLoad {
                gpu_time_ms: None,
                gpu_unavailable: Some("CPU 软渲染"),
                ..RenderLoad::default()
            }),
            "无 GPU 侧读数（CPU 软渲染）"
        );
        // 采集点还没接：印 `--`，与显式降级区分。
        assert_eq!(
            gpu_time_text(&RenderLoad::default()),
            "--"
        );
    }

    /// 遥测自己回的 `N/A` 也要折成 `--`：卡上只准有一种「没有数」的写法。
    #[test]
    fn telemetry_na_folds_into_the_same_dash() {
        assert_eq!(measured("N/A"), "--");
        assert_eq!(measured(" N/A "), "--");
        assert_eq!(measured(""), "--");
        assert_eq!(measured("--"), "--");
        assert_eq!(measured("187 MB"), "187 MB");
        assert_eq!(measured("21.3%"), "21.3%");
    }

    /// 案例自有读数**并进第四组**（参考稿「数据：值」那一行），不另起第五组。
    #[test]
    fn extra_readouts_stay_in_the_counts_group() {
        let perf = sample().extra(vec!["剔除：12 面".into(), "样本：256".into()]);
        let groups = perf.groups(&METRICS);
        assert_eq!(groups.len(), 4, "案例自有读数不开新组");
        assert_eq!(groups[3].len(), 6, "四行场景计数 + 两行自有读数");
        assert_eq!(groups[3][4], "剔除：12 面");
        assert_eq!(perf.spec_from(&METRICS).sections.len(), 4);
    }

    /// 执行链只有三种写法：`CPU` / `GPU（Vulkan）` / `GPU（GLES）`。
    #[test]
    fn driver_has_only_three_spellings() {
        assert_eq!(driver(false, None), "CPU");
        assert_eq!(driver(false, Some("vulkan")), "CPU", "CPU 链不许因为邻居写 Gpu");
        assert_eq!(driver(true, Some("vulkan")), "GPU（Vulkan）");
        assert_eq!(driver(true, Some("Vulkan 1.3")), "GPU（Vulkan）");
        assert_eq!(driver(true, Some("GLES")), "GPU（GLES）");
        assert_eq!(driver(true, Some("gles3")), "GPU（GLES）");
        assert_eq!(driver(true, None), "GPU");
        assert_eq!(driver(true, Some("d3d12")), "GPU", "认不出来就写 GPU，不许瞎猜");
    }

    /// 抗锯齿那一行：没接就是「关闭」（不是空串、不是 `off`）。
    #[test]
    fn aa_line_says_off_when_nothing_is_wired() {
        assert_eq!(aa_text(""), "关闭");
        assert_eq!(aa_text("off"), "关闭");
        assert_eq!(aa_text("  "), "关闭");
        assert_eq!(aa_text("中（SSAA 2× / FXAA）"), "中（SSAA 2× / FXAA）");
        let g = Perf::new(RASTER, driver(false, None)).groups(&METRICS);
        assert_eq!(g[0][2], "当前抗锯齿：关闭", "不调 `.aa(..)` 也必须有这一行");
    }

    /// 千分位：三连一逗，头组不补逗号。
    #[test]
    fn thousands_has_commas() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(10_000_000), "10,000,000");
        assert_eq!(thousands(501_152), "501,152");
    }

    /// 慢帧不许印成 0：0.5 fps 就是 0.5，不是「没数据」。
    #[test]
    fn slow_fps_keeps_one_decimal() {
        assert_eq!(fps_text(123.4), "123");
        assert_eq!(fps_text(60.0), "60");
        assert_eq!(fps_text(9.6), "9.6");
        assert_eq!(fps_text(0.4994), "0.5");
    }

    /// 段未启用是哨兵负值，不是 0.0；平均也不许把未启用段平均成 0.0。
    #[test]
    fn disabled_segment_says_off_not_zero_ms() {
        let off = Parts { scene_ms: 0.3, shadow_ms: SEGMENT_OFF, grid_ms: SEGMENT_OFF, ui_ms: 0.2 };
        assert_eq!(off.shadow(), None);
        assert_eq!(off.grid(), None);
        assert_eq!(off.sum(), 0.5, "未启用段不计入四段之和");

        let mut meter = PartsMeter::new();
        meter.feed(off);
        let avg = meter.avg();
        assert_eq!(avg.shadow(), None);
        assert_eq!(avg.grid(), None);
        // 一帧启用、其余未启用：启用段参与平均，未启用段仍保持 OFF。
        let on = Parts { scene_ms: 0.3, shadow_ms: 1.0, grid_ms: SEGMENT_OFF, ui_ms: 0.2 };
        meter.feed(on);
        let avg = meter.avg();
        assert_eq!(avg.shadow(), Some(0.5));
        assert_eq!(avg.grid(), None);
    }
}

#[cfg(test)]
mod canon_tests {
    use super::*;

    /// 用户 12-14 报的现场：`内置视口 · 软光栅` + `CPU（soft）` 出现在某一案例的面板上。
    /// 归一之后这两种写法必须落到规范名，一个字都不许漏。
    #[test]
    fn legacy_spellings_are_canonicalised() {
        assert_eq!(canon_renderer("内置视口 · 软光栅"), viewport("光照模式"));
        assert_eq!(canon_renderer("内置视口渲染器-纹理模式"), viewport("纹理模式"));
        assert_eq!(canon_renderer("软光栅"), RASTER);
        assert_eq!(canon_renderer("光追"), RAYTRACE);
        assert_eq!(canon_driver("CPU（soft）"), "CPU");
        assert_eq!(canon_driver("Cpu()"), "CPU");
        assert_eq!(canon_driver("Vulcan"), "GPU（Vulkan）");
        assert_eq!(canon_driver("GLES 3.1"), "GPU（GLES）");
    }

    /// 规范写法进去、规范写法出来（归一不能把对的写歪）。
    #[test]
    fn canonical_spellings_pass_through() {
        for r in [RASTER, RAYTRACE] {
            assert_eq!(canon_renderer(r), r);
        }
        assert_eq!(canon_renderer(&viewport("线框模式")), viewport("线框模式"));
        for d in ["CPU", "GPU（Vulkan）", "GPU（GLES）", "GPU"] {
            assert_eq!(canon_driver(d), d);
        }
    }

    /// 入口归一：`Perf::new` 之后面板上只剩规范名（案例写错也印不出来）。
    #[test]
    fn perf_new_normalises_both_lines() {
        let g = Perf::new("内置视口 · 软光栅", "CPU（soft）").groups(&Metrics::default());
        assert_eq!(g[0][0], format!("当前渲染器：{}", viewport("光照模式")));
        assert_eq!(g[0][1], "当前驱动：CPU");
    }
}