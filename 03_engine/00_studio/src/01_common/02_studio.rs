// 代码风格鸿蒙化
// USD 涉及：三维案例（.stage + .export）在开窗后把舞台导出成 `.usda`（实现走 `crate::stage::usd`），
// 其余帧循环逻辑只碰窗口 / 输入 / 像素。
//! 引擎门面：[`Studio`]（声明式启动链）—— `new → size → with_perf_panel → canvas(声明) → boot(壳构造器)`，
//! 或三维写法 `new → size → with_perf_panel → stage(声明) → export(..) → shot(..) → keys([..]) → boot(壳构造器)`。
//!
//! # 三维案例的帧循环（`.stage(..)`，[`Runtime3d`]）
//!
//! 1. **消息泵**：同二维；
//! 2. **输入**：`Esc` 关窗；`R` 复位机位；活动摄像机导航：**Alt + 左键拖动 = 平移，Alt + 右键拖动 = 旋转，
//!    滚轮 = 推进拉远**（滚轮在面板内 → 滚面板）；未按 Alt 时沿用兼容口径（右键 / 中键拖动 = 平移，
//!    Shift + 左键拖动 = 平移，左键拖动空白 = 旋转；面板内按下不开始拖）；
//! 3. **适配与交互**：客户区逻辑画幅变化就丢缓存重渲；
//! 4. **相机采样**：把旋转 / 推拉 / 复位落到 `Orbit`（有变化 → 本帧要重渲）；
//! 5. **渲染**（`StageRuntime::step_render` → 渲染器模块 `03_3d/01_renderer` 的 `Renderer`，档位由 `.renderer(..)` 声明，
//!    默认**光栅化档 × Vulkan 执行链**；光追须显式 `.renderer(Choice::Raytrace)` 或按 `Q/W/E` 切）：光栅档视图键变了才重画一帧、没变复用上一帧；
//!    光追档每帧按预算（`renderer::parameter::cpu_budget_ms()`，默认 12 ms）叠 ≥1 轮渐进累积，
//!    相机在动 / 画幅变了自动清累积并换缩小预览画幅 + 单样本跟手，停下后回全画幅从零叠到目标轮数；已收敛不再出新图、复用上一帧；
//!    全画幅累计样本达标（`DEFAULT_SHOT_SAMPLES=16` spp）或已收敛时按 `.shot(..)` 落一张 PNG 出图（面板尚未落笔）；
//! 6. **面板落笔**（`.with_perf_panel(perf::D3, UiLayer::Panel)`）：同二维，共用 `perf` 账本 / 落笔；
//!    「执行链」文案取 `StageRuntime::renderer().chain_line()`（随 `1/2/3` 执行链 / `Q/W/E` 渲染器切换刷新），后面插「渲染器」小节（`Renderer::panel_rows()`：
//!    档位 / 迭代 / 累计采样 / 累计射线 / 覆盖像素 / 弹射 / 每帧预算 / 本轮耗时 / 降噪 / 参数表）；
//! 7. **上屏** / 8. **收尾** / 9. **记账**：同二维（步骤表 01 消息泵 / 02 输入收集 / 03 适配与交互 /
//!    04 相机采样 / 05 渲染 / 06 面板落笔 / 07 编码 sRGB / 08 上屏 / 09 帧总计）。
//!
//! # 二维案例的帧循环（`.canvas(..)`，[`Runtime2d`]）
//!
//! 1. **消息泵**：`geom23_platform::windows::WindowsHost::pump`（收到 `PumpStatus::Quit` 即退出）；
//! 2. **输入**：`InputSource::drain` 抽干本帧事件 —— `Esc` 关窗；滚轮：指针在性能面板内 → 滚面板，
//!    否则以指针位置为锚缩放（没有指针坐标时退回客户区中心）；左键按住拖动 = 平移
//!    （只改图层编组的 `transform`，`Backdrop::pan_by / zoom_at`）；指针在面板内按下不开始拖拽；
//! 3. **客户区自适应**：`SurfaceProvider::acquire` 取客户区物理像素尺寸与像素密度；
//!    画面按**物理像素**渲染（pt 只用于界面排版 / 命中 / 输入归一化，落笔前按 DPI 换算成物理像素），
//!    窗口或 DPI 一变就按新物理画幅重建，上屏 1:1 不再拉伸（与 V2 `native_host` 同口径）；
//! 4. **回放**：墙钟秒 × fps 对舞台时间范围取模 → `Backdrop::set_frame`（曲线求值写节点变换）；
//! 5. **合成**：`composite_cached`（隔离组按版本缓存，动画只重算被改动的图层）；
//! 6. **面板落笔**（声明了 `with_perf_panel(perf::D2, ..)` 才有）：账本摊成行清单 → `PanelUi::paint`
//!    把圆角底板 + 12 pt 行文字混到最终帧（左上 2 pt 边距、宽 350 pt、超宽折行、内容超高滚轮滚动）；
//! 7. **上屏**：线性 f32 RGBA → sRGB 8 位 → `WindowsHost::present`（物理帧 ≤ 客户区像素 1:1 铺窗）；
//! 8. **收尾**：`GEOM23_FRAMES` 到数 / `Esc` / 窗口 × → 打摘要（帧数、耗时、均值），`GEOM23_SNAPSHOT` 落 PNG；
//! 9. **记账**：把本帧样本（帧间隔 / 渲染耗时 / 交互响应 / 分配 / 场景 / 步骤）交账本，面板下一帧读。
//!
//! 帧调度归 `geom23_kernel::frame::FrameDriver::serial(60)`（八段阶段：DrainInput / AnimTick / Composite / Render / Present 登记工作体，其余三段留空）；`Runtime2d` 每帧取内核回执 `FrameReport.report.timings` 的阶段耗时（阶段名取契约 `StageExt::name`，另补一行 `frame_total`），经
//! `geom23_platform::diagnostics::DiagnosticsTable`（契约 `Diagnostics::span`）累计，退出时打均值表；
//! 另设 `GEOM23_STEP_LOG=1` 时逐帧向 stderr 打原始行 `step_log<TAB>步骤名<TAB>毫秒<TAB>ok`
//! （交 `03_engine/00_studio/04_tools/05_step_log --stdin` 逐步骤取中位数，工具口径见该目录 `00_说明.md`）。
//!
//! # 环境变量
//!
//! - `GEOM23_FRAMES=N`：画满 N 帧自动关窗；
//! - `GEOM23_SNAPSHOT=<路径>`：退出时把最后一帧编码 PNG 落盘（含性能面板，所见即所存）；
//! - `GEOM23_STEP_LOG=1`：逐帧向 stderr 打原始步骤耗时行；
//! - `GEOM23_PANEL_DUMP=N`：画到第 N 帧时把面板行清单逐行打到终端（`[panel] …`，取证用）；
//! - `GEOM23_PANEL_FONT=<ttf 路径>`：性能面板字体（候选顺序归 `geom23_platform::fonts::font_candidates`：
//!   环境变量优先 → `%WINDIR%\Fonts` 下 `Deng.ttf → simhei.ttf → msyh.ttc → simkai.ttf → simfang.ttf`，`.ttc` 合集取第 0 个面）。
//!
//! # 十行提醒（这层本该由 V3 SDK 提供、现在缺的 API，已记协作看板）
//!
//! ```text
//! 1  Studio 门面 / 窗口宿主（V2 `geom23-runtime::app::runner`）：V3 无；`Runtime2d` 已由 `geom23_kernel::frame::FrameDriver::serial` 驱动（八段 + 回执耗时），`Runtime3d` 同样由 `FrameDriver::serial` 驱动（`WindowsHost` 属平台层 host 替身）
//! 2  性能面板：D2 / D3 共用 `crate::perf` 账本；组件树与滚动容器已接 `geom23_ui`（根 `Column` + `Scroll` + 每行 `Text`，
//!    `measure` / `place` / `record` 出绘制列表，底板 `RoundRect` / `Border` 与 `Text` / `Clip` 指令驱动落笔）
//! 3  帧调度：`Runtime2d` / `Runtime3d` 都已接 `l3_geom23_kernel::frame::FrameDriver` 八段（DrainInput → AnimTick → Composite → Render → Present；2D 的阶段耗时另含 panel 落笔，3D 含路径追踪渲染）
//! 4  上屏：`Runtime2d` / `Runtime3d` / `Showcase` 统一经 `present_bridge` 接 `PresenterImpl`（代次校验 + sRGB 编码一次 +
//!    零拷贝换帧），`HostDisplayEncoder` → `WindowsHost::present`（CPU 物理像素 1:1 铺窗）；三维 Vulkan / GLES 链由 `geom23_gpu` 离屏渲染后读回再经此合成上屏
//! 5  `geom23_scene2d::Node` 无名称字段：图层名在 `Backdrop::layers()` 并列登记
//! 6  显式描边色：`Content::filled_stroked(.., stroke_color)` 是本轮 V2 迁移反推补进 scene2d 的临时口径
//! 7  视图变换写在各图层编组自己的 `transform` 上（`node_mut` 推进该组版本 → 缓存自然失效）；
//!    原先套的穿透视口组会绕过 `composite_cached` 隔离组缓存（`CacheStats` 恒 hits=0），已去掉
//! 8  滚轮锚点：改用契约 `PointerEvent.wheel_delta.y` + `pos`（指针位置为锚）；`take_wheel_delta` 只作无指针事件时的兜底
//! 9  像素上屏：`present` 吃 sRGB 8 位 RGBA；线性 → sRGB 转换归 `geom23_render::presenter::PresenterImpl::present`（显示编码唯一归属）
//! 10 三维视口走 CPU 路径追踪（`geom23_soft::path::render`，本轮反补多方向光 `Lighting::extra_lights` 与
//!    随机透明）；无 bloom 光晕；Alt 状态由按键事件的 `modifiers.alt` 维护（`PointerEvent` 无修饰键字段），
//!    活动摄像机走 Alt + 左键平移 / Alt + 右键旋转 / 滚轮推拉 + R 复位
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_contracts::diagnostics::Diagnostics;
use geom23_contracts::input::{InputSource, KeyState, PointerButton, PointerKind};
use geom23_contracts::surface::SurfaceProvider;
use geom23_image::buffer::ImageBuffer;
use geom23_kernel::error::KernelError;
use geom23_kernel::frame::{FrameDriver, Stage, StageExt};
use geom23_platform::backend::{PumpStatus, WindowOptions};
use geom23_platform::clock::SystemClock;
use geom23_platform::diagnostics::{DeviceInfo, DiagnosticsTable};
use geom23_platform::event_queue::{EventCollector, QuietWindowEvents};
use geom23_platform::fs::SandboxFs;
use geom23_platform::windows::WindowsHost;
#[cfg(test)]
use geom23_render::presenter::{encode_srgb_into, EncodeDepth, FrameView};
use geom23_scene2d::cache::CompositionCache;

use crate::app::{App, Frame};
use crate::backdrop::Backdrop;
use crate::canvas::Canvas;
use crate::color_bar::{ColorBarPainter, ColorBarSpec};
use crate::error::StudioError;
use crate::perf::{self, FrameSample, PanelUi, Recorder, Scene, StepRow};
use crate::style::Vec2;

/// 虚拟键码：`Esc`（关闭窗口）。
const VK_ESCAPE: u32 = 0x1B;

// 2D / UI / 面板抗锯齿采样档位统一见 `renderer::antialias`（`03_3d/01_renderer/02_antialias.rs`）。

/// 隔离组缓存容量（网格层 + 各矢量图层各占一格，留余量）。
const CACHE_CAPACITY: usize = 16;

/// 滚轮每「一行」的缩放倍率（向上滚 → 放大）。
const WHEEL_ZOOM_STEP: f64 = 1.1;

/// 虚拟键码：`R`（复位三维机位；模型编辑器打开时 `R` 改为旋转工具，复位走 `Home`）。
const VK_R: u32 = 0x52;
/// 虚拟键码：`Home`（模型编辑器打开时复位三维机位）。
const VK_HOME: u32 = 0x24;
/// 虚拟键码：`Q` / `W` / `E`（切渲染器：内置视口 / 光栅化 / 光线追踪；与 V2 键位同源）。
const VK_Q: u32 = 0x51;
const VK_W: u32 = 0x57;
const VK_E: u32 = 0x45;
/// 虚拟键码：`Shift`（+ 左键拖动平移三维相机）。
const VK_SHIFT: u32 = 0x10;
/// 虚拟键码：`Alt`（+ 左键拖动平移 / + 右键拖动旋转活动摄像机）。
const VK_MENU: u32 = 0x12;
/// 虚拟键码：三维把手模式直达 `G` 移动 / `R` 旋转 / `S` 缩放（Blender 口径；非编辑器案例沿用 `T` 旋转），`Tab` 循环或切模式。
const VK_G: u32 = 0x47;
const VK_T: u32 = 0x54;
const VK_S: u32 = 0x53;
const VK_TAB: u32 = 0x09;
/// 模型编辑器 Blender 口径热键：`1/2/3` 点线面、`A` 全选、`X`/`Delete` 删除。
const VK_1: u32 = 0x31;
const VK_2: u32 = 0x32;
const VK_3: u32 = 0x33;
const VK_A: u32 = 0x41;
const VK_X: u32 = 0x58;
const VK_DELETE: u32 = 0x2E;
/// 三维多相机 rig 切换键：`C` 切下一台声明相机。
const VK_C: u32 = 0x43;
/// 灯光把手压暗切换键：`L` 切换当前选中灯的把手压暗（灯本身仍参与渲染）。
const VK_L: u32 = 0x4C;
/// 二维撤销 / 重做 / 编组热键（与 Ctrl 组合）：Z / Y / G。
const VK_Z: u32 = 0x5A;
const VK_Y: u32 = 0x59;

/// 快捷键 `Q/W/E` → 渲染器档位（不是这三颗键返回 `None`）。
const fn choice_from_vk(vk: u32) -> Option<crate::renderer::Choice> {
    match vk {
        VK_Q => Some(crate::renderer::Choice::Viewport),
        VK_W => Some(crate::renderer::Choice::Raster),
        VK_E => Some(crate::renderer::Choice::Raytrace),
        _ => None,
    }
}

/// 执行链那一行（面板「执行链：…」）：二维——V3 引擎的 CPU 软件合成链。
/// 三维的执行链文案按声明的渲染器档位取 `renderer::Choice::chain_line()`（光追 / 光栅）。
const CHAIN_LINE: &str = "CPU 软件合成（Scene2D 隔离组缓存）";

/// UI 覆盖层内部层级（V2 `geom23_overlay::UiLayer` 同形：自下而上 Panel → Popup → Top）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum UiLayer {
    /// 常驻面板层：性能参数面板。
    Panel = 0,
    /// 浮层：业务面板（导出 / 另存为）等临时界面。
    Popup = 1,
    /// 瞬态顶层：提示 / 下拉一类。
    Top = 2,
}

impl UiLayer {
    /// 层名。
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Panel => "Panel",
            Self::Popup => "Popup",
            Self::Top => "Top",
        }
    }
}

/// UI 启动器：收了窗口宿主，建出一个类型擦除的界面运行时。
type UiLauncher = Box<dyn FnOnce(WindowsHost) -> Result<UiRuntimeBox, StudioError>>;

/// 控件目录界面的统一帧接口：逐帧驱动 + 启动期整帧预热。
///
/// 预热在进入采样循环前跑一整帧，完成 UI 排版、字形图集与节点缓存、内嵌 2D/3D
/// 视口首帧构建及首次编码上屏；预热帧不计帧、不写性能样本/快照，并把帧号、墙钟与
/// 动画相位归零。W3 的 [`crate::showcase::UiHost`] 只声明了 `tick`，这里在引擎侧
/// 把预热能力合并为单一 trait 对象（Rust 不允许 `dyn A + B` 并列两个普通 trait）。
pub(crate) trait UiFrameRuntime {
    /// 跑一帧；返回 `true` 表示该关窗。
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError>;

    /// 跑一次不计帧的整帧预热，返回预热耗时（毫秒）。
    fn warmup_first_frame(&mut self) -> Result<u64, StudioError>;
}

/// 擦除具体界面状态后的运行时。
pub(crate) type UiRuntimeBox = Box<dyn UiFrameRuntime>;

impl<S: 'static> UiFrameRuntime for crate::showcase::Showcase<S> {
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        crate::showcase::UiHost::tick(self, frame)
    }

    fn warmup_first_frame(&mut self) -> Result<u64, StudioError> {
        let started = Instant::now();
        // W3 提供的固有预热方法：置 warmup 绘制、归零帧号/墙钟、跳过采样记账与快照写出。
        crate::showcase::Showcase::warmup_first_frame(self)?;
        Ok(started.elapsed().as_millis() as u64)
    }
}

/// 引擎门面：声明式启动器 + 运行时宿主。
///
/// `Studio::new(标题)` 起是**声明**（画幅 / 性能面板 / 画面构造函数）；`boot(壳构造器)` 开窗并进入帧循环，
/// 之后同一类型就是壳里持有的**运行时**（`tick` 驱动一帧）。
pub struct Studio {
    title: String,
    width: u32,
    height: u32,
    perf_panel: Option<(perf::Panel, UiLayer)>,
    canvas_builder: Option<Box<dyn Fn() -> Canvas>>,
    stage_builder: Option<Box<dyn Fn() -> crate::stage::Model>>,
    /// `.charts(声明)` 的启动器：开窗后建 [`crate::charts::ChartsRuntime`]（与 `.canvas` / `.stage` / `.ui` 互斥）。
    chart_builder: Option<Box<dyn Fn() -> crate::charts::ChartShow>>,
    /// 三维渲染器档位（`.renderer(..)` 声明；未声明默认 [`crate::renderer::Choice::Raster`] 光栅化）。
    renderer_choice: Option<crate::renderer::Choice>,
    /// 三维执行链档位（`.chain(..)` 声明；未声明默认 [`crate::renderer::Chain::Vulkan`]；`GEOM23_CHAIN` 可覆盖）。
    renderer_chain: Option<crate::renderer::Chain>,
    export_path: Option<String>,
    shot_path: Option<String>,
    key_hints: Vec<String>,
    /// `.model_editor()` 声明：三维案例打开模型编辑器（左侧 240 pt 按钮面板 + 物体 / 编辑模式）。
    model_editor: bool,
    /// `.color_bar(..)` 声明：三维案例右侧颜色条图例（标题 + 色块 + 刻度值，只对 `.stage(..)` 生效）。
    color_bar: Option<ColorBarSpec>,
    /// `.with_export_panel(..)` 声明：三维案例挂一扇「导出 USD 场景…」按钮面板（Popup 层），
    /// 值为「另存为」对话框的默认文件名（点中 → 系统另存为 → `stage::write_usda`）。
    export_panel_name: Option<String>,
    /// `.ui(状态, Show)` 的启动器：开窗后建 [`showcase::Showcase`]（与 `.canvas` / `.stage` 互斥）。
    ui_builder: Option<UiLauncher>,
    runtime: Option<Runtime>,
    /// Studio 创建时刻：用于在启动日志中单列"进程/Studio 创建 → 首帧上屏"的总耗时。
    started_at: Instant,
}

impl Studio {
    /// 建启动器：窗口标题 + 默认画幅 1280×720（`.size(..)` 可改）。
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            title: String::from(title),
            width: 1280,
            height: 720,
            perf_panel: None,
            canvas_builder: None,
            stage_builder: None,
            chart_builder: None,
            renderer_choice: None,
            renderer_chain: None,
            export_path: None,
            shot_path: None,
            key_hints: Vec::new(),
            model_editor: false,
            color_bar: None,
            export_panel_name: None,
            ui_builder: None,
            runtime: None,
            started_at: Instant::now(),
        }
    }

    /// 声明控件目录式界面：`state` 是案例业务状态，[`crate::showcase::Show`] 交声明函数与观测函数；
    /// 整窗界面、3D / 2D 视口槽位与点击 / 悬停 / 滚轮全由 [`crate::showcase::Showcase`] 驱动。
    /// 与 `.canvas(..)` / `.stage(..)` / `.with_perf_panel(..)` 不能同时声明。
    #[must_use]
    pub fn ui<S: 'static>(mut self, state: S, show: crate::showcase::Show<S>) -> Self {
        self.ui_builder = Some(Box::new(move |host| {
            let runtime = crate::showcase::Showcase::new(host, state, show)?;
            Ok(Box::new(runtime) as UiRuntimeBox)
        }));
        self
    }

    /// 初始窗口客户区画幅（逻辑点 vp；高的 DPI 下客户区像素 = vp × 像素密度）。
    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// 声明性能面板（类别 + 所属 UI 覆盖层层级）：二维案例配 `D2`、三维案例（`.stage`）配 `D3`；
    /// 配对不符（二维 + `D3` / 三维 + `D2`）与 `Panel` 以外的层级在 `boot` 时显式报错。
    #[must_use]
    pub fn with_perf_panel(mut self, panel: perf::Panel, layer: UiLayer) -> Self {
        self.perf_panel = Some((panel, layer));
        self
    }

    /// 声明画面：`canvas::scene`（返回 [`Canvas`] 的声明函数，开窗时调一次）。与 `.stage` 二选一。
    #[must_use]
    pub fn canvas<F>(mut self, scene: F) -> Self
    where
        F: Fn() -> Canvas + 'static,
    {
        self.canvas_builder = Some(Box::new(scene));
        self
    }

    /// 声明三维舞台：`stage::stage`（返回舞台 [`Model`](crate::stage::Model) 的声明函数，开窗时调一次）。
    /// 与 `.canvas` 二选一；三维案例的交互 / 渲染 / 面板由引擎帧循环包办，壳只管写声明链。
    #[must_use]
    pub fn stage<F>(mut self, build: F) -> Self
    where
        F: Fn() -> crate::stage::Model + 'static,
    {
        self.stage_builder = Some(Box::new(build));
        self
    }

    /// 声明数据绘图展示：`charts::declaration`（返回 [`crate::charts::ChartShow`] 的声明函数，开窗时调一次）。
    ///
    /// 与 `.canvas` / `.stage` / `.ui` 互斥；案例只写声明（案例 / 视图 / `geom23_plot::Chart` 值），
    /// 开窗、输入（`1-9` 切案例、`空格` / `←` `→` 切视图、`E` 导出、鼠标读数）、光栅化与上屏全在引擎
    /// [`charts`](crate::charts) 模块。声明 `.export(目录)` 时开窗后把每个视图导出成 `<目录>/<file>.svg`。
    #[must_use]
    pub fn charts<F>(mut self, declaration: F) -> Self
    where
        F: Fn() -> crate::charts::ChartShow + 'static,
    {
        self.chart_builder = Some(Box::new(declaration));
        self
    }

    /// 打开三维模型编辑器（`03_3d/03_model_editor`）：只对 `.stage(..)` 三维案例生效。
    ///
    /// 画面左侧叠一块 240 pt 宽的按钮面板（模式 / 元素 / 工具 / 操作），物体模式点选实体后拖三轴把手
    /// 移动 / 旋转 / 缩放，编辑模式在选中实体的网格上编辑点 / 线 / 面（Shift + 点击加选 / 反选）。
    #[must_use]
    pub fn model_editor(mut self) -> Self {
        self.model_editor = true;
        self
    }

    /// 声明右侧颜色条图例（只对 `.stage(..)` 三维案例生效）：视口右侧一块竖直色条，
    /// 画「数据名称 + 渐变色块 + 刻度值」；案例从 `geom23_viz::lut::ColorBar` 折算成
    /// [`ColorBarSpec`] 传进来，引擎每帧落笔一次（不透明底板，不会层层叠深）。
    #[must_use]
    pub fn color_bar(mut self, spec: ColorBarSpec) -> Self {
        self.color_bar = Some(spec);
        self
    }

    /// 声明「导出 USD 场景…」按钮面板（Popup 层，只对 `.stage(..)` 三维案例生效）：
    /// 视口右上角一块按钮，点中唤起系统「另存为」（`geom23_platform::dialogs`），选好落点就把整份舞台
    /// 导出成 `.usda`（贴图随层拷到旁边的 `<层名>.textures/`，`stage::write_usda`）。
    ///
    /// 参数 `default_name` 是另存为对话框里预填的文件名（如 `"import_model.usda"`）。
    #[must_use]
    pub fn with_export_panel(mut self, default_name: &str) -> Self {
        self.export_panel_name = Some(default_name.to_owned());
        self
    }

    /// 声明三维渲染器档位（迁自 V2 `geom23-pipeline::config::Choice`）：`Raster`（光栅化，**默认档**）/
    /// `Raytrace`（CPU 渐进累积路径追踪）/ `Viewport`（V2 内置视口，V3 未迁入，选它开窗时显式报错）。
    ///
    /// 只对 `.stage(..)` 三维案例生效；不声明等价 `Choice::Raster` × `Chain::Vulkan`。可调参数在
    /// `renderer::parameter`（`03_3d/01_renderer/01_parameter.rs`，全部中文注释）。
    #[must_use]
    pub fn renderer(mut self, choice: crate::renderer::Choice) -> Self {
        self.renderer_choice = Some(choice);
        self
    }

    /// 声明的三档渲染器（未声明为 `None`，等价默认光栅化档）。
    #[must_use]
    pub fn renderer_choice(&self) -> Option<crate::renderer::Choice> {
        self.renderer_choice
    }

    /// 声明三维执行链档位：`Vulkan`（**默认档**；内置视口 / 光栅化走 `geom23_gpu` 原生 GPU 管线，
    /// 光追与初始化失败按 CPU 基线兜底并在面板如实标注）/
    /// `Cpu` / `GLES`。运行时仍可用 `1/2/3` 热键切链；`GEOM23_CHAIN` 可覆盖本次启动的初始链。
    #[must_use]
    pub fn chain(mut self, chain: crate::renderer::Chain) -> Self {
        self.renderer_chain = Some(chain);
        self
    }

    /// 声明的执行链档位（未声明为 `None`，等价默认 Vulkan 链）。
    #[must_use]
    pub fn renderer_chain(&self) -> Option<crate::renderer::Chain> {
        self.renderer_chain
    }

    /// 声明导出路径：三维（`.stage`）为 USD 输出文件（相对路径按仓库根 [`crate::stage::repo_root`] 解析，
    /// 开窗后导出一次，可被壳改写）；数据绘图（`.charts`）为 SVG 输出目录（开窗后把每个视图导出成
    /// `<目录>/<file>.svg`，`file` 取 `ChartView::file`，未给则 `案例号_视图号`）。
    #[must_use]
    pub fn export(mut self, path: &str) -> Self {
        self.export_path = Some(String::from(path));
        self
    }

    /// 声明首帧出图路径：三维首帧渲染完（面板尚未落笔）落一张纯视口 PNG（相对路径按仓库根解析）。
    #[must_use]
    pub fn shot(mut self, path: &str) -> Self {
        self.shot_path = Some(String::from(path));
        self
    }

    /// 声明按键提示（只用于启动时在终端打印一行，键位行为由引擎帧循环固定：Esc / R / 滚轮 / Alt + 左右键拖）。
    #[must_use]
    pub fn keys<I, S>(mut self, keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.key_hints = keys.into_iter().map(Into::into).collect();
        self
    }

    /// 声明的性能面板配置（未声明为 `None`）。
    #[must_use]
    pub fn perf_panel(&self) -> Option<(perf::Panel, UiLayer)> {
        self.perf_panel
    }

    /// 启动：开窗 → 落画面 → 用 `ctor` 组装壳 → 跑帧循环直到壳请求关闭（或窗口 × / `GEOM23_FRAMES` 到数）。
    ///
    /// # Errors
    ///
    /// 开窗失败 / 未声明画面 / 壳的 `App::frame` 报错 / 上屏或落盘失败。
    pub fn boot<A: App>(self, ctor: impl FnOnce(Studio) -> A) -> Result<(), StudioError> {
        let studio = self.open()?;
        let mut app = ctor(studio);
        let mut frame = Frame::default();
        loop {
            frame.begin();
            app.frame(&mut frame)?;
            if frame.close_requested() {
                break;
            }
        }
        Ok(())
    }

    /// 开窗并把声明落成运行时（`.stage` → 三维 [`Runtime3d`]；`.canvas` → 二维 [`Runtime2d`]；`.charts` → 数据绘图）。
    fn open(mut self) -> Result<Studio, StudioError> {
        if self.chart_builder.is_some() {
            return self.open_charts();
        }
        if self.ui_builder.is_some() {
            return self.open_ui();
        }
        if self.stage_builder.is_some() {
            if self.canvas_builder.is_some() {
                return Err(StudioError::new(
                    "Studio::boot：`.canvas(..)`（二维）与 `.stage(..)`（三维）只能声明一种画面",
                ));
            }
            return self.open_stage();
        }
        let builder = self.canvas_builder.take().ok_or_else(|| {
            StudioError::new("Studio::boot 之前必须先 .canvas(..) 或 .stage(..) 声明画面")
        })?;
        let canvas = builder();
        let options = WindowOptions {
            title: self.title.clone(),
            width: self.width.max(1),
            height: self.height.max(1),
            resizable: true,
        };
        let host = WindowsHost::open(options)
            .map_err(|error| StudioError::new(format!("开窗失败：{error}")))?;
        let lease = host.acquire();
        let logical = lease.logical_extent();
        let client_width = lease.extent.width.max(1);
        let client_height = lease.extent.height.max(1);
        let scale = sanitize_scale(lease.dpi);
        // 按客户区物理像素建画布：pt 布局经 DPI 换算后直接落在物理像素上，上屏 1:1 不再拉伸。
        let (content_width, content_height) = (client_width, client_height);
        let backdrop = Backdrop::compile(&canvas, content_width, content_height)?;

        println!(
            "[geom23_studio] 窗口已打开：《{}》逻辑画幅 {:.0}×{:.0} pt × {:.2}（客户区像素 {client_width}×{client_height}），{} 个图层",
            self.title,
            logical.width,
            logical.height,
            scale,
            backdrop.layers().len()
        );
        println!("  图层（下 → 上）：{}", layer_summary(&backdrop));
        let perf_runtime = match self.perf_panel {
            Some((panel, layer)) => {
                if panel != perf::D2 {
                    return Err(StudioError::new(format!(
                        "二维案例（.canvas）只能声明 perf::D2，收到 perf::{}",
                        panel.name()
                    )));
                }
                let runtime = PerfRuntime::new(panel, layer, CHAIN_LINE)?;
                println!(
                    "  性能面板：{}（{} 层）—— 已接线：距视口左上 {:.0} pt、宽 {:.0} pt、{:.0} pt 字、行高 {:.0} pt、滚轮滚动（指针在面板内不操控视口）",
                    panel.name(),
                    layer.name(),
                    perf::PANEL_MARGIN,
                    perf::PANEL_WIDTH,
                    perf::ROW_FONT,
                    perf::panel::ROW_HEIGHT
                );
                Some(runtime)
            }
            None => {
                println!("  性能面板：未声明");
                None
            }
        };
        println!(
            "  交互：滚轮缩放（指针为锚）/ 左键拖动平移 / Esc 或 × 退出（GEOM23_FRAMES=N 画满 N 帧自动关窗）"
        );

        let mut runtime = Runtime2d::new(
            host,
            canvas,
            backdrop,
            perf_runtime,
            env_u64("GEOM23_FRAMES")?,
            env_path("GEOM23_SNAPSHOT"),
            env_flag("GEOM23_STEP_LOG"),
            env_u64("GEOM23_PANEL_DUMP")?,
        )?;
        let warmup_ms = runtime.warmup_first_frame()?;
        println!(
            "  启动预热：首个完整帧（含字体/面板/静态层/编码上屏）{warmup_ms} ms，不计入 GEOM23_FRAMES 采样；Studio 创建至今 {} ms",
            self.started_at.elapsed().as_millis()
        );
        self.runtime = Some(Runtime::TwoD(runtime));
        Ok(self)
    }

    /// 开数据绘图展示（`.charts(..)`）：开窗 → 建 [`crate::charts::ChartsRuntime`] → 帧循环交给它。
    fn open_charts(mut self) -> Result<Studio, StudioError> {
        if self.canvas_builder.is_some()
            || self.stage_builder.is_some()
            || self.ui_builder.is_some()
        {
            return Err(StudioError::new(
                "Studio::boot：`.charts(..)` 不能与 `.canvas(..)` / `.stage(..)` / `.ui(..)` 同时声明",
            ));
        }
        let builder = self.chart_builder.take().ok_or_else(|| {
            StudioError::new("Studio::open_charts 必须在声明了 .charts(..) 后调用")
        })?;
        let show = builder();
        let options = WindowOptions {
            title: self.title.clone(),
            width: self.width.max(1),
            height: self.height.max(1),
            resizable: true,
        };
        let host = WindowsHost::open(options)
            .map_err(|error| StudioError::new(format!("开窗失败：{error}")))?;
        let lease = host.acquire();
        let logical = lease.logical_extent();
        let scale = sanitize_scale(lease.dpi);
        println!(
            "[geom23_studio] 窗口已打开：《{}》逻辑画幅 {:.0}×{:.0} pt × {:.2}（客户区像素 {}×{}），数据绘图",
            self.title,
            logical.width,
            logical.height,
            scale,
            lease.extent.width.max(1),
            lease.extent.height.max(1)
        );
        let runtime =
            crate::charts::ChartsRuntime::new(host, &self.title, show, self.export_path.clone())?;
        self.runtime = Some(Runtime::Charts(runtime));
        Ok(self)
    }

    /// 开控件目录界面（`.ui(..)`）：开窗 → 建 [`crate::showcase::Showcase`] → 帧循环交给它。
    fn open_ui(mut self) -> Result<Studio, StudioError> {
        if self.canvas_builder.is_some()
            || self.stage_builder.is_some()
            || self.perf_panel.is_some()
        {
            return Err(StudioError::new(
                "Studio::boot：`.ui(..)` 不能与 `.canvas(..)` / `.stage(..)` / `.with_perf_panel(..)` 同时声明",
            ));
        }
        let builder = self
            .ui_builder
            .take()
            .ok_or_else(|| StudioError::new("Studio::open_ui 必须在声明了 .ui(..) 后调用"))?;
        let options = WindowOptions {
            title: self.title.clone(),
            width: self.width.max(1),
            height: self.height.max(1),
            resizable: true,
        };
        let host = WindowsHost::open(options)
            .map_err(|error| StudioError::new(format!("开窗失败：{error}")))?;
        let mut runtime = builder(host)?;
        println!(
            "[geom23_studio] 窗口已打开：《{}》控件目录界面（顶部页签 UI库 / 3D / 2D，左侧组件树 + 右侧详情）",
            self.title
        );
        println!(
            "  启动耗时：Studio 创建到控件界面就绪 {} ms",
            self.started_at.elapsed().as_millis()
        );
        let warmup_ms = runtime.warmup_first_frame()?;
        println!(
            "  启动预热：完整 UI 首帧（排版/字形/节点缓存、内嵌视口首帧构建、编码上屏）{warmup_ms} ms，不计入 GEOM23_FRAMES 采样；Studio 创建至今 {} ms",
            self.started_at.elapsed().as_millis()
        );
        self.runtime = Some(Runtime::Ui(runtime));
        Ok(self)
    }

    /// 开三维案例：建舞台运行时 → 开窗 → 声明了 `.export(..)` 就导出 USD → 面板 → 帧循环交给 [`Runtime3d`]。
    fn open_stage(mut self) -> Result<Studio, StudioError> {
        let builder = self
            .stage_builder
            .take()
            .ok_or_else(|| StudioError::new("Studio::open_stage 必须在声明了 .stage(..) 后调用"))?;
        let model = builder();
        let mut choice = self.renderer_choice.unwrap_or_default();
        if let Ok(text) = std::env::var("GEOM23_RENDERER") {
            choice = crate::renderer::Choice::parse(&text).ok_or_else(|| {
                StudioError::new(format!(
                    "GEOM23_RENDERER={text} 不认识：可用 raytrace/光追、raster/光栅、viewport/视口"
                ))
            })?;
        }
        let mut chain = self.renderer_chain.unwrap_or_default();
        if let Ok(text) = std::env::var("GEOM23_CHAIN") {
            chain = crate::renderer::Chain::parse(&text).ok_or_else(|| {
                StudioError::new(format!(
                    "GEOM23_CHAIN={text} 不认识：可用 cpu/1、vulkan/2、gles/3"
                ))
            })?;
        }
        let stage_runtime = crate::stage::StageRuntime::with_renderer_chain(
            model,
            choice,
            chain,
            crate::renderer::Params::default(),
        )?;
        let options = WindowOptions {
            title: self.title.clone(),
            width: self.width.max(1),
            height: self.height.max(1),
            resizable: true,
        };
        let host = WindowsHost::open(options)
            .map_err(|error| StudioError::new(format!("开窗失败：{error}")))?;
        let lease = host.acquire();
        let logical = lease.logical_extent();
        let scale = sanitize_scale(lease.dpi);
        // 三维视口按客户区物理像素渲染：pt 只用于界面与交互归一化，出图直接物理像素 1:1 上屏。
        let (content_width, content_height) =
            (lease.extent.width.max(1), lease.extent.height.max(1));

        let export_path = self.export_path.as_deref().map(crate::stage::resolve_path);
        if let Some(path) = export_path.as_deref() {
            crate::stage::write_usda(stage_runtime.model(), path)?;
            let model = stage_runtime.model();
            println!(
                "  USD 导出：{}（{} 个实体 / {} 个材质 / {} 盏灯，文本 USDC 兼容 .usda）",
                path.display(),
                model.entities().len(),
                model.materials().len(),
                model.lights().len()
            );
        }
        let perf_runtime = match self.perf_panel {
            Some((panel, layer)) => {
                if panel != perf::D3 {
                    return Err(StudioError::new(format!(
                        "三维案例（.stage）只能声明 perf::D3，收到 perf::{}",
                        panel.name()
                    )));
                }
                let runtime =
                    PerfRuntime::new(panel, layer, &stage_runtime.renderer().chain_line())?;
                println!(
                    "  性能面板：{}（{} 层）—— 已接线：距视口左上 {:.0} pt、宽 {:.0} pt、{:.0} pt 字、行高 {:.0} pt、滚轮滚动（指针在面板内不操控相机）",
                    panel.name(),
                    layer.name(),
                    perf::PANEL_MARGIN,
                    perf::PANEL_WIDTH,
                    perf::ROW_FONT,
                    perf::panel::ROW_HEIGHT
                );
                Some(runtime)
            }
            None => {
                println!("  性能面板：未声明");
                None
            }
        };
        let model = stage_runtime.model();
        let camera = model
            .camera()
            .ok_or_else(|| StudioError::new("三维舞台缺少相机（Stage::camera 至少声明一台）"))?;
        println!(
            "[geom23_studio] 窗口已打开：《{}》逻辑画幅 {:.0}×{:.0} pt × {:.2}（客户区像素 {}×{}），三维舞台：{} 个网格实体（{} 个材质）、{} 盏灯、相机「{}」fov {:.1}°、根「{}」",
            self.title,
            logical.width,
            logical.height,
            scale,
            lease.extent.width.max(1),
            lease.extent.height.max(1),
            model.entities().len(),
            model.materials().len(),
            model.lights().len(),
            camera.name(),
            camera.fov_deg(),
            model.root()
        );
        println!(
            "  渲染器：{}（{}）—— 可调参数表 03_3d/01_renderer/01_parameter.rs（每帧预算 {:.0} ms，{} 线程）",
            choice.name(),
            stage_runtime.renderer().chain_line(),
            crate::renderer::parameter::cpu_budget_ms(),
            crate::renderer::parameter::worker_threads()
        );
        println!(
            "  切换：1 CPU / 2 Vulkan / 3 GLES 切执行链；Q 内置视口 / W 光栅化 / E 光线追踪 切渲染器（Vulkan / GLES × 视口 / 光栅走 geom23_gpu 原生管线；光追 GPU 链与失败回落按 CPU 兜底，面板「链上后端」如实标注）"
        );
        if !self.key_hints.is_empty() {
            println!("  按键：{}", self.key_hints.join(" / "));
        }
        println!(
            "  交互：Alt + 左键拖动平移 / Alt + 右键拖动旋转 / 滚轮推拉（指针在面板内滚面板）/ R 复位机位 / Esc 或 × 退出（GEOM23_FRAMES=N 画满 N 帧自动关窗）"
        );

        let shot_path = self.shot_path.as_deref().map(crate::stage::resolve_path);
        if self.export_panel_name.is_some() {
            println!("  导出面板：「导出 USD 场景…」按钮（视口右上角，Popup 层）—— 点中唤起系统另存为，导出整份舞台 .usda");
        }
        let color_bar = match self.color_bar.clone() {
            Some(spec) => {
                println!(
                    "  颜色条图例：右侧竖直色条「{}」（{} 个色块 / {} 条刻度）",
                    spec.title,
                    spec.colors.len(),
                    spec.tick_labels.len()
                );
                Some(ColorBarPainter::new(spec)?)
            }
            None => None,
        };
        let mut runtime = Runtime3d::new(
            host,
            stage_runtime,
            perf_runtime,
            env_u64("GEOM23_FRAMES")?,
            env_path("GEOM23_SNAPSHOT"),
            env_flag("GEOM23_STEP_LOG"),
            env_u64("GEOM23_PANEL_DUMP")?,
            shot_path,
            (content_width, content_height),
            self.model_editor,
            self.export_panel_name.clone(),
            color_bar,
        )?;
        let warmup_ms = runtime.warmup_first_frame()?;
        println!(
            "  启动预热：首个完整帧（含首次渲染/着色器/场景打包/面板/编码上屏）{warmup_ms} ms，不计入 GEOM23_FRAMES 采样；Studio 创建至今 {} ms",
            self.started_at.elapsed().as_millis()
        );
        self.runtime = Some(Runtime::ThreeD(runtime));
        Ok(self)
    }

    /// 驱动一帧（壳里唯一的一句 `studio.tick(frame)`）：消息泵 → 输入 → 客户区自适应 → 回放 → 合成 → 上屏。
    ///
    /// 返回 `true` 表示该关窗（窗口已退出 / 壳按 `Esc` / `GEOM23_FRAMES` 到数）；壳照 V2 写法
    /// `if studio.tick(frame) { frame.request_close(); }`。
    pub fn tick(&mut self, frame: &mut Frame) -> bool {
        let Some(runtime) = self.runtime.as_mut() else {
            return true;
        };
        match runtime.tick(frame) {
            Ok(close) => close,
            Err(error) => {
                eprintln!("[geom23_studio] 帧循环出错：{error}");
                true
            }
        }
    }
}

/// 运行时（开窗之后）：二维（`.canvas`）或三维（`.stage`），两种画面模型不共用状态，只共用 [`Studio`] 门面。
enum Runtime {
    TwoD(Runtime2d),
    ThreeD(Runtime3d),
    Ui(UiRuntimeBox),
    Charts(crate::charts::ChartsRuntime),
}

impl Runtime {
    /// 跑一帧；返回 `true` 表示该关窗。
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        match self {
            Self::TwoD(runtime) => runtime.tick(frame),
            Self::ThreeD(runtime) => runtime.tick(frame),
            Self::Ui(runtime) => runtime.tick(frame),
            Self::Charts(runtime) => runtime.tick(frame),
        }
    }
}

/// 二维运行时：帧驱动器 + 各阶段工作体共享的状态 + 收尾簿记。
///
/// 帧调度归 `geom23_kernel::frame::FrameDriver`（串行八段：DrainInput → AnimTick → FlushSignals →
/// EffectRerun → Layout → Composite → Render → Present）。每段登记一个工作体，状态放在
/// [`Core2d`]（`Arc<Mutex<..>>`）里；`FrameDriver::serial` 在主线程原地串行跑（`WindowsHost` 已声明
/// `Send` 以满足工作体约束，Win32 消息泵仍在创建窗口的主线程上执行）。
struct Runtime2d {
    core: Arc<Mutex<Core2d>>,
    driver: FrameDriver,
    clock: SystemClock,
    /// 逐阶段累计耗时（契约 `Diagnostics::span`，数据来自内核回执 `FrameReport.report.timings`）。
    steps: DiagnosticsTable,
    /// 是否逐帧向 stderr 打原始步骤读数（`GEOM23_STEP_LOG=1`）。
    step_log: bool,
    frame_limit: Option<u64>,
    tick_index: u64,
    finished: bool,
}

/// 二维点选：从最上层往下找指针命中的图形（先表面：描边带 ∪ 已填充内部；再未填充内部兜底）。
fn hit_test_canvas(
    canvas: &Canvas,
    frame: f64,
    pointer: Vec2,
    tolerance: f64,
) -> Option<(u8, usize)> {
    let probe = |shape: &crate::shape::Shape, interior: bool| {
        if interior {
            crate::interaction2d::hit::hit_interior(shape, frame, pointer)
        } else {
            crate::interaction2d::hit::hit_surface(shape, frame, pointer, tolerance)
        }
    };
    for interior in [false, true] {
        for (&layer, shapes) in canvas.layers().iter().rev() {
            for (index, shape) in shapes.iter().enumerate().rev() {
                if probe(shape, interior) {
                    return Some((layer, index));
                }
            }
        }
    }
    None
}

/// 二维运行时状态：窗口 + 声明值 + 画面 + 缓存 + 回放簿记 + 本帧阶段间传递的数据。
///
/// 由 [`Runtime2d`] 的各阶段工作体在串行 `FrameDriver` 里原地借用（锁只在单线程里取，不并发）。
struct Core2d {
    host: WindowsHost,
    events: QuietWindowEvents,
    /// 本帧抽干的输入事件（DrainInput 阶段填，AnimTick 阶段消费）。
    input: EventCollector,
    canvas: Canvas,
    backdrop: Backdrop,
    cache: CompositionCache,
    started: Instant,
    tick_index: u64,
    snapshot: Option<PathBuf>,
    /// `GEOM23_PANEL_DUMP=N`：画到第 N 帧时把面板行清单打到终端（一次性取证件）。
    panel_dump_at: Option<u64>,
    panel_dumped: bool,
    /// 性能面板运行时（`with_perf_panel` 声明后才有）。
    perf: Option<PerfRuntime>,
    last_image: Option<ImageBuffer>,
    /// 跨帧复用的合成画布（`render_into`；逻辑画幅变化时按新尺寸重建）。
    frame_canvas: Option<ImageBuffer>,
    samples: u32,
    dragging: Option<Vec2>,
    /// 二维多选集合（`02_2d/05_interaction2d`：点选 / Shift 加选 / 框选 / 编组后成组移动与拉伸）。
    selection: crate::interaction2d::SelectionSet,
    /// 编组表（Ctrl+G 成组、Ctrl+Shift+G 解散）。
    groups: crate::interaction2d::GroupTable,
    /// 画布编辑历史（Ctrl+Z / Ctrl+Y）。
    history: crate::interaction2d::History,
    /// 框选橡皮筋：按下 / 当前世界坐标。
    marquee: Option<(Vec2, Vec2)>,
    /// 本次拖动开始前的画布快照（首次真正改动时压进历史）。
    pre_edit: Option<Canvas>,
    shift_held: bool,
    ctrl_held: bool,
    undo_requested: bool,
    redo_requested: bool,
    group_requested: bool,
    ungroup_requested: bool,
    finished: bool,
    // 本帧阶段间传递的数据
    width: u32,
    height: u32,
    /// 逻辑 pt → 物理 px 的像素密度（与当前物理画幅同帧取得）。
    scale: f32,
    elapsed_seconds: f64,
    stage_frame: f64,
    scene: Scene,
    pointer_activity: bool,
    close: bool,
    /// Render 阶段准备的 sRGB 上屏桥（Present 阶段经 SDK `Presenter` 编码并上屏）。
    present: crate::present_bridge::PresentBridge,
    frame_start: Instant,
    interaction_ms: Option<f32>,
    /// 是否逐帧打子步骤耗时（`GEOM23_STEP_LOG=1`）。
    step_log: bool,
}

/// 引擎错误 → 内核工作体错误（`FrameDriver` 中断本帧后续阶段，帧末由 `Runtime2d::tick` 上抛）。
fn studio_to_kernel(error: StudioError) -> KernelError {
    KernelError::Backend(error.message().to_owned())
}

/// 锁中毒 → 内核工作体错误（串行驱动下不会发生，兜底不 panic）。
fn lock_poisoned() -> KernelError {
    KernelError::Backend("二维运行时状态锁中毒".to_owned())
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

impl Runtime2d {
    /// 建二维运行时并把八段的工作体登记进 `FrameDriver`：
    ///
    /// - `DrainInput`：消息泵 + 抽干输入 + `Esc` 关窗；
    /// - `AnimTick`：客户区自适应 + 滚轮缩放 / 拖动平移 + 墙钟回放（`Backdrop::set_frame`）；
    /// - `Composite`：合成（隔离组缓存）+ 面板落笔 + `GEOM23_PANEL_DUMP`；
    /// - `Render`：线性 f32 → sRGB 8 位（`geom23_render::presenter::encode_srgb`），快照帧留底；
    /// - `Present`：`WindowsHost::present` 上屏 + 交互响应耗时；
    /// - `FlushSignals` / `EffectRerun` / `Layout` 不登记工作（空阶段只留内核耗时位）。
    #[allow(clippy::too_many_arguments)]
    fn new(
        host: WindowsHost,
        canvas: Canvas,
        backdrop: Backdrop,
        perf: Option<PerfRuntime>,
        frame_limit: Option<u64>,
        snapshot: Option<PathBuf>,
        step_log: bool,
        panel_dump_at: Option<u64>,
    ) -> Result<Self, StudioError> {
        let core = Arc::new(Mutex::new(Core2d {
            host,
            events: QuietWindowEvents,
            input: EventCollector::default(),
            canvas,
            backdrop,
            cache: CompositionCache::new(CACHE_CAPACITY),
            started: Instant::now(),
            tick_index: 0,
            snapshot,
            panel_dump_at,
            panel_dumped: false,
            perf,
            last_image: None,
            frame_canvas: None,
            samples: crate::renderer::antialias::backdrop_samples(),
            dragging: None,
            selection: crate::interaction2d::SelectionSet::new(),
            groups: crate::interaction2d::GroupTable::new(),
            history: crate::interaction2d::History::new(),
            marquee: None,
            pre_edit: None,
            shift_held: false,
            ctrl_held: false,
            undo_requested: false,
            redo_requested: false,
            group_requested: false,
            ungroup_requested: false,
            finished: false,
            width: 0,
            height: 0,
            scale: 1.0,
            elapsed_seconds: 0.0,
            stage_frame: 0.0,
            scene: Scene::Idle,
            pointer_activity: false,
            close: false,
            present: crate::present_bridge::PresentBridge::new(),
            frame_start: Instant::now(),
            interaction_ms: None,
            step_log,
        }));
        let mut driver = FrameDriver::serial(60.0);

        let core_input = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::DrainInput, "消息泵与输入", &[], move |_ctx| {
                let mut guard = core_input.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                core.frame_start = Instant::now();
                core.close = false;
                core.interaction_ms = None;
                core.pointer_activity = false;
                // ① 消息泵：抽干 Win32 消息并派发窗口状态；收到退出消息立即收尾。
                if core.host.pump(&mut core.events) == PumpStatus::Quit {
                    core.close = true;
                }
                // ② 输入：抽干本帧事件；Esc 关窗。
                core.input.clear();
                core.host.drain(&mut core.input);
                for key in &core.input.keys {
                    let pressed = key.state == KeyState::Pressed;
                    let released = key.state == KeyState::Released;
                    match key.key.0 {
                        0x10 => core.shift_held = !released,
                        0x11 => core.ctrl_held = !released,
                        _ => {}
                    }
                    if pressed {
                        match key.key.0 {
                            VK_ESCAPE => core.close = true,
                            VK_Z if core.ctrl_held && core.shift_held => core.redo_requested = true,
                            VK_Z if core.ctrl_held => core.undo_requested = true,
                            VK_Y if core.ctrl_held => core.redo_requested = true,
                            VK_G if core.ctrl_held && core.shift_held => {
                                core.ungroup_requested = true
                            }
                            VK_G if core.ctrl_held => core.group_requested = true,
                            _ => {}
                        }
                    }
                }
                core.pointer_activity = !core.input.pointers.is_empty();
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记输入阶段失败：{error}")))?;

        let core_anim = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::AnimTick, "适配交互与回放", &[], move |_ctx| {
                let mut guard = core_anim.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ③ 客户区自适应：画布与视口按客户区物理像素渲染（逻辑 pt 只用于界面布局与命中），
                //    系统 DPI 变了就把面板一起换算成新的物理像素字号并重建缓存。
                let lease = core.host.acquire();
                let physical = lease.extent;
                let scale = sanitize_scale(lease.dpi);
                let (width, height) = (physical.width.max(1), physical.height.max(1));
                core.scale = scale;
                if let Some(perf) = core.perf.as_mut() {
                    perf.ui.set_scale(scale);
                }
                if (width, height) != core.backdrop.size() {
                    core.backdrop =
                        Backdrop::compile(&core.canvas, width, height).map_err(studio_to_kernel)?;
                    core.cache = CompositionCache::new(CACHE_CAPACITY);
                    core.frame_canvas = None;
                    core.dragging = None;
                    core.selection = crate::interaction2d::SelectionSet::new();
                    core.marquee = None;
                    core.pre_edit = None;
                }

                let seconds = core.started.elapsed().as_secs_f64();
                let stage =
                    stage_frame_at(seconds, core.backdrop.fps(), core.backdrop.time_range());
                // 视图换算：世界 ↔ 屏幕（拾取容差按「一像素 = 多少世界单位」折算）。
                let view = core.backdrop.view();
                let view_scale = view.rows()[0][0].abs().max(1e-9);
                let world_per_px = 1.0 / view_scale;
                let view_inverse = view.inverse();
                let to_world = |pos: Vec2| match view_inverse {
                    Some(inverse) => {
                        let mapped =
                            inverse.apply(geom23_contracts::base::Point2D { x: pos.x, y: pos.y });
                        Vec2::new(mapped.x, mapped.y)
                    }
                    None => pos,
                };
                // 撤销 / 重做 / 编组快捷键（Ctrl+Z / Ctrl+Y / Ctrl+G / Ctrl+Shift+G）。
                let mut canvas_swapped = false;
                if core.undo_requested {
                    core.undo_requested = false;
                    if core.history.undo(&mut core.canvas).is_some() {
                        canvas_swapped = true;
                    }
                }
                if core.redo_requested {
                    core.redo_requested = false;
                    if core.history.redo(&mut core.canvas).is_some() {
                        canvas_swapped = true;
                    }
                }
                if canvas_swapped {
                    let keep_view = core.backdrop.view();
                    let mut rebuilt =
                        Backdrop::compile(&core.canvas, width, height).map_err(studio_to_kernel)?;
                    rebuilt.set_view(keep_view).map_err(studio_to_kernel)?;
                    rebuilt.set_frame(stage).map_err(studio_to_kernel)?;
                    core.backdrop = rebuilt;
                    core.cache = CompositionCache::new(CACHE_CAPACITY);
                    core.frame_canvas = None;
                    core.selection = crate::interaction2d::SelectionSet::new();
                    core.marquee = None;
                    core.pre_edit = None;
                }
                if core.group_requested {
                    core.group_requested = false;
                    let ids: Vec<crate::interaction2d::ItemId> = core
                        .selection
                        .members()
                        .iter()
                        .map(|member| member.id)
                        .collect();
                    let _ = core.groups.group(&ids);
                }
                if core.ungroup_requested {
                    core.ungroup_requested = false;
                    let ids: Vec<crate::interaction2d::ItemId> = core
                        .selection
                        .members()
                        .iter()
                        .map(|member| member.id)
                        .collect();
                    for id in ids {
                        let _ = core.groups.ungroup(id);
                    }
                }
                core.selection.set_frame(stage);
                core.selection.set_world_per_pixel(world_per_px);

                // 滚轮 / 拖拽：指针在面板内 → 滚面板（不操控视口）；面板外 → 指针为锚缩放；
                // 左键按下先判选中把手 / 点选图形（`02_2d/05_interaction2d`）：按中 8 把手 = 拉伸、按中图形 = 选中并移动，
                // 空处才拖动平移无限画布。
                let pointers = core.input.pointers.clone();
                let mut zoomed = false;
                let mut dragged = false;
                let mut scrolled_panel = false;
                let mut wheel_handled = false;
                let over_panel = |perf: &Option<PerfRuntime>, pos: Vec2| {
                    perf.as_ref()
                        .is_some_and(|perf| perf.ui.hits(pos.x as f32, pos.y as f32))
                };
                for pointer in &pointers {
                    // 指针事件按逻辑 pt 上报：面板命中用 pt，视口缩放 / 平移 / 拾取用物理像素。
                    let pos = Vec2::new(pointer.pos.x, pointer.pos.y);
                    let screen = Vec2::new(pos.x * f64::from(scale), pos.y * f64::from(scale));
                    match pointer.kind {
                        PointerKind::Wheel => {
                            let delta = pointer.wheel_delta.y as f32;
                            if !delta.is_finite() || delta.abs() <= f32::EPSILON {
                                continue;
                            }
                            if over_panel(&core.perf, pos) {
                                let scrolled = core
                                    .perf
                                    .as_mut()
                                    .is_some_and(|perf| perf.ui.scroll_by(delta));
                                scrolled_panel |= scrolled;
                                wheel_handled = true;
                                continue;
                            }
                            core.backdrop
                                .zoom_at(screen, WHEEL_ZOOM_STEP.powf(f64::from(delta)))
                                .map_err(studio_to_kernel)?;
                            zoomed = true;
                            wheel_handled = true;
                        }
                        PointerKind::Down => {
                            if over_panel(&core.perf, pos) {
                                continue;
                            }
                            let world = to_world(screen);
                            // ① 选中态先吃：按在 8 个拉伸把手 / 框内 → 开始拖（单图形或整组）。
                            let grabbed = core.selection.handle_at(world).is_some()
                                && core.selection.press(world).is_some();
                            if grabbed {
                                core.pre_edit = Some(core.canvas.clone());
                                core.dragging = None;
                                core.marquee = None;
                                continue;
                            }
                            // ② 点选最上层命中的图形；Shift 单击 = 加选；命中编组成员 = 选中整组。
                            let tolerance =
                                crate::interaction2d::style::PICK_TOLERANCE * world_per_px;
                            if let Some((layer, index)) =
                                hit_test_canvas(&core.canvas, stage, world, tolerance)
                            {
                                let id = crate::interaction2d::ItemId { layer, index };
                                if core.shift_held {
                                    let _ =
                                        core.selection.push(&core.canvas, id, stage, world_per_px);
                                } else {
                                    let ids = core.groups.expand(id);
                                    core.selection =
                                        crate::interaction2d::SelectionSet::from_canvas(
                                            &core.canvas,
                                            &ids,
                                            stage,
                                            world_per_px,
                                        );
                                }
                                if core.selection.press_move(world) {
                                    core.pre_edit = Some(core.canvas.clone());
                                }
                                core.dragging = None;
                                core.marquee = None;
                                continue;
                            }
                            // ③ 空处：Ctrl+拖 = 平移画布；否则清选中并开始框选（橡皮筋）。
                            if core.ctrl_held {
                                core.dragging = Some(screen);
                                core.marquee = None;
                            } else {
                                core.selection = crate::interaction2d::SelectionSet::new();
                                core.marquee = Some((world, world));
                                core.dragging = None;
                            }
                        }
                        PointerKind::Move => {
                            let world = to_world(screen);
                            if let Some((_, current)) = core.marquee.as_mut() {
                                *current = world;
                                dragged = true;
                            }
                            // 选中态正在拖：多选成组 / 单选都改图形并回写画布 → 重建显示树。
                            let edited = if core.selection.active().is_some() {
                                core.selection.drag(world)
                            } else {
                                Vec::new()
                            };
                            if !edited.is_empty() {
                                if let Some(before) = core.pre_edit.take() {
                                    core.history.record("拖动图形", before);
                                }
                                let mut changed = false;
                                for (id, shape) in edited {
                                    changed |= core.canvas.shape_mut(id.layer, id.index, shape);
                                }
                                if changed {
                                    let keep_view = core.backdrop.view();
                                    let mut rebuilt =
                                        Backdrop::compile(&core.canvas, width, height)
                                            .map_err(studio_to_kernel)?;
                                    rebuilt.set_view(keep_view).map_err(studio_to_kernel)?;
                                    rebuilt.set_frame(stage).map_err(studio_to_kernel)?;
                                    core.backdrop = rebuilt;
                                    core.cache = CompositionCache::new(CACHE_CAPACITY);
                                    core.frame_canvas = None;
                                }
                                dragged = true;
                            } else if let Some(last) = core.dragging {
                                core.backdrop
                                    .pan_by(screen.x - last.x, screen.y - last.y)
                                    .map_err(studio_to_kernel)?;
                                core.dragging = Some(screen);
                                dragged = true;
                            }
                        }
                        PointerKind::Up | PointerKind::Cancel => {
                            if core.selection.active().is_some() {
                                core.selection.release();
                                core.pre_edit = None;
                                dragged = true;
                            }
                            if let Some((from, to)) = core.marquee.take() {
                                let rect = crate::interaction2d::rect_from_points(from, to);
                                let hits =
                                    crate::interaction2d::marquee_hits(&core.canvas, stage, rect);
                                core.selection = crate::interaction2d::SelectionSet::from_canvas(
                                    &core.canvas,
                                    &hits,
                                    stage,
                                    world_per_px,
                                );
                                dragged = true;
                            }
                            core.dragging = None;
                        }
                    }
                }
                // 兜底：没有指针滚轮事件（旧通道）时仍按客户区中心缩放。
                let legacy_wheel = core.host.take_wheel_delta();
                if !wheel_handled && legacy_wheel.is_finite() && legacy_wheel.abs() > f32::EPSILON {
                    let anchor = Vec2::new(f64::from(width) * 0.5, f64::from(height) * 0.5);
                    core.backdrop
                        .zoom_at(anchor, WHEEL_ZOOM_STEP.powf(f64::from(legacy_wheel)))
                        .map_err(studio_to_kernel)?;
                    zoomed = true;
                }
                core.scene = if core.tick_index == 0 {
                    Scene::Startup
                } else if zoomed {
                    Scene::Scale
                } else if dragged {
                    Scene::Drag
                } else if scrolled_panel {
                    Scene::Scroll
                } else {
                    Scene::Idle
                };

                // ④ 回放：墙钟 → 舞台帧号（`geom23_anim::playback::loop_frame`）→ 动画曲线求值写节点变换。
                core.backdrop.set_frame(stage).map_err(studio_to_kernel)?;
                core.selection.set_frame(stage);
                core.width = width;
                core.height = height;
                core.elapsed_seconds = seconds;
                core.stage_frame = stage;
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记回放阶段失败：{error}")))?;

        let core_composite = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Composite, "合成与面板落笔", &[], move |_ctx| {
                let mut guard = core_composite.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ⑤ 合成：隔离组缓存；画布跨帧复用，不每帧新分配。
                let step_log = core.step_log;
                let mut mark = Instant::now();
                core.backdrop
                    .render_into(&mut core.cache, core.samples, &mut core.frame_canvas)
                    .map_err(studio_to_kernel)?;
                emit_step(
                    step_log,
                    "backdrop_render",
                    mark.elapsed().as_secs_f64() * 1e3,
                );
                mark = Instant::now();
                // ⑤b 选中叠加层（`02_2d/05_interaction2d`）：蓝框 + 8 个拉伸把手 + 框选橡皮筋（面板之前落笔）。
                if let Some(image) = core.frame_canvas.as_mut() {
                    let view = core.backdrop.view();
                    core.selection.draw(image, &view);
                    if let Some((from, to)) = core.marquee {
                        let rect = crate::interaction2d::rect_from_points(from, to);
                        crate::interaction2d::selection::draw_bounds(image, rect, &view);
                    }
                }
                emit_step(step_log, "overlay", mark.elapsed().as_secs_f64() * 1e3);
                mark = Instant::now();
                // ⑥ 面板落笔：账本摊行清单 → 圆角底板 + 12 pt 行文字混到最终帧（读数取到上一帧为止）。
                let mut panel_rows: Vec<perf::Row> = Vec::new();
                if let Some(perf) = core.perf.as_mut() {
                    let image = core.frame_canvas.as_mut().expect("render_into 已备好画布");
                    panel_rows = perf.recorder.panel_rows();
                    perf.ui.paint(image, &panel_rows);
                }
                emit_step(step_log, "panel_paint", mark.elapsed().as_secs_f64() * 1e3);
                if let Some(dump_at) = core.panel_dump_at {
                    if !core.panel_dumped
                        && !panel_rows.is_empty()
                        && core.tick_index + 1 >= dump_at
                    {
                        for row in &panel_rows {
                            println!("[panel] {}", row.text());
                        }
                        core.panel_dumped = true;
                    }
                }
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记合成阶段失败：{error}")))?;

        let core_render = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Render, "编码 sRGB", &[], move |_ctx| {
                let mut guard = core_render.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ⑦ 上屏准备：快照留底后把当前帧像素零拷贝换进 SDK `Presenter` 的像素源，
                // 换回的旧缓冲重建为下一帧可写画布；linear → sRGB 编码归 Present 阶段的 SDK `Presenter`。
                let image = core
                    .frame_canvas
                    .take()
                    .ok_or_else(|| KernelError::Backend("合成未产出帧缓冲".to_owned()))?;
                if core.snapshot.is_some() {
                    core.last_image = Some(image.clone());
                }
                let extent = Extent2D {
                    width: image.width(),
                    height: image.height(),
                };
                let next = core
                    .present
                    .load_frame(extent, image.into_data())
                    .map_err(studio_to_kernel)?;
                core.frame_canvas = Some(next);
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记上屏准备阶段失败：{error}")))?;

        let core_present = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Present, "上屏", &[], move |_ctx| {
                let mut guard = core_present.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ⑧ 上屏：SDK `Presenter` 校验代次 / 尺寸 → sRGB 编码一次 → 宿主 CPU 拉伸上屏；
                // 同时记交互响应（事件 → 本帧上屏完成）。
                core.present
                    .present(&mut core.host)
                    .map_err(studio_to_kernel)?;
                core.interaction_ms = core
                    .pointer_activity
                    .then(|| core.frame_start.elapsed().as_secs_f32() * 1000.0);
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记上屏阶段失败：{error}")))?;

        Ok(Self {
            core,
            driver,
            clock: SystemClock::new(),
            steps: DiagnosticsTable::new(DeviceInfo::default()),
            step_log,
            frame_limit,
            tick_index: 0,
            finished: false,
        })
    }

    /// 启动预热：在第一个被统计的采样 tick 之前完整跑一次八段流水线（首次 2D 场景/静态层构建、
    /// 字体与字形图集、面板首帧布局与绘制、纹理/着色器上传、编码与 DIB 上屏都在此完成）。
    ///
    /// 预热**不**走 [`Self::tick`] 的耗时记账、`GEOM23_FRAMES` 计数与自动关闭；结束后把墙钟、
    /// 动画/回放相位、帧号与帧起点归零，使随后第一个正式 tick 与"原首帧"处于同一初始状态
    /// （仍从 t=0、第 1 帧开始），但缓存已热。返回预热帧自身耗时（毫秒）。
    pub(crate) fn warmup_first_frame(&mut self) -> Result<u64, StudioError> {
        let started_at = Instant::now();
        let report = self
            .driver
            .run_frame(&mut self.clock)
            .map_err(|error| StudioError::new(format!("二维启动预热帧失败：{error}")))?;
        if let Some(message) = report.error.as_deref() {
            if !message.is_empty() {
                return Err(StudioError::new(message.to_owned()));
            }
        }
        {
            let mut core = self
                .core
                .lock()
                .map_err(|_| StudioError::new("二维运行时状态锁中毒"))?;
            core.started = Instant::now();
            core.elapsed_seconds = 0.0;
            core.stage_frame = 0.0;
            core.frame_start = Instant::now();
            core.tick_index = 0;
            // 启动到首帧（面板/日志口径）在预热上屏完成时定格；正式首帧不再重复标记。
            if let Some(perf) = core.perf.as_mut() {
                perf.recorder.mark_startup();
            }
        }
        self.tick_index = 0;
        self.clock = SystemClock::new();
        Ok(started_at.elapsed().as_millis() as u64)
    }

    /// 跑一帧：`FrameDriver::run_frame` 按八段驱动 → 阶段耗时进 `DiagnosticsTable` / `step_log` →
    /// 性能记账 → 帧簿记（`Frame::record`）→ 到数 / Esc / 关窗时收尾。
    ///
    /// 返回 `true` 表示该关窗。
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        let report = self
            .driver
            .run_frame(&mut self.clock)
            .map_err(|error| StudioError::new(format!("帧驱动失败：{error}")))?;
        if let Some(message) = report.error.as_deref() {
            if !message.is_empty() {
                return Err(StudioError::new(message.to_owned()));
            }
        }

        // 阶段耗时：来自内核回执（`FrameReport.report.timings`），再补一行帧总计。
        let mut timings: Vec<(&'static str, f64)> = report
            .report
            .timings
            .iter()
            .map(|timing| (timing.kind.name(), timing.elapsed_ms))
            .collect();
        let render_ms: f32 = report
            .report
            .timings
            .iter()
            .filter(|timing| timing.kind == Stage::Composite || timing.kind == Stage::Render)
            .map(|timing| timing.elapsed_ms as f32)
            .sum();

        let (close, seconds, stage, width, height) = {
            let mut guard = self
                .core
                .lock()
                .map_err(|_| StudioError::new("二维运行时状态锁中毒"))?;
            let core = &mut *guard;
            let frame_total_ms = core.frame_start.elapsed().as_secs_f64() * 1e3;
            timings.push(("frame_total", frame_total_ms));
            for (name, ms) in &timings {
                self.steps.span(name, *ms, true);
                if self.step_log {
                    eprintln!("step_log\t{name}\t{ms:.3}\tok");
                }
            }

            // 帧簿记：帧号 +1（内核帧号从 1 起，与 `tick_index` 同口径）。
            self.tick_index += 1;
            core.tick_index = self.tick_index;
            let close = core.close
                || self
                    .frame_limit
                    .is_some_and(|limit| self.tick_index >= limit);

            // 性能记账：本帧样本交账本（下一帧面板读）；首帧上屏完成后记「启动到首帧」。
            if let Some(perf) = core.perf.as_mut() {
                let frame_ms = perf
                    .last_tick_start
                    .map(|last| {
                        core.frame_start
                            .saturating_duration_since(last)
                            .as_secs_f32()
                            * 1000.0
                    })
                    .unwrap_or(0.0);
                // 该帧为出图新分配的字节：sRGB 编码缓冲（w×h×4 字节）；合成画布跨帧复用，不算在内。
                let alloc_bytes = u64::from(core.width) * u64::from(core.height) * 4;
                perf.recorder.submit(FrameSample {
                    scene: core.scene,
                    frame_ms,
                    render_ms,
                    interaction_ms: core.interaction_ms,
                    alloc_bytes,
                });
                perf.recorder.set_steps(
                    timings
                        .iter()
                        .map(|(name, ms)| StepRow {
                            name: (*name).to_owned(),
                            ms: *ms as f32,
                            ok: true,
                        })
                        .collect(),
                );
                perf.last_tick_start = Some(core.frame_start);
                if core.tick_index == 1 {
                    perf.recorder.mark_startup();
                }
            }
            (
                close,
                core.elapsed_seconds,
                core.stage_frame,
                core.width,
                core.height,
            )
        };

        frame.record(self.tick_index, seconds, stage, width, height);
        if close {
            self.finish();
        }
        Ok(close)
    }

    /// 收尾：快照落盘（`GEOM23_SNAPSHOT`）+ 步骤均值表 + 退出摘要（只做一次）。
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let Ok(mut guard) = self.core.lock() else {
            return;
        };
        let core = &mut *guard;
        if core.finished {
            return;
        }
        core.finished = true;
        if let (Some(path), Some(image)) = (core.snapshot.as_ref(), core.last_image.as_ref()) {
            match write_png(path, image) {
                Ok(bytes) => println!("  快照：{}（{bytes} 字节，PNG）", path.display()),
                Err(error) => eprintln!("[geom23_studio] 快照写入失败：{error}"),
            }
        }
        let elapsed = core.started.elapsed().as_secs_f64();
        let average = if self.tick_index > 0 {
            elapsed * 1000.0 / self.tick_index as f64
        } else {
            0.0
        };
        if self.tick_index > 0 {
            println!("  步骤耗时均值（{} 帧）：", self.tick_index);
            for (name, row) in self.steps.rows() {
                println!(
                    "    {}：均值 {:.2} ms（{} 次，失败 {}）",
                    pad_cn(name, 14),
                    row.mean_ms(),
                    row.samples,
                    row.failures
                );
            }
        }
        println!(
            "[geom23_studio] 窗口已关闭：{} 帧 / {elapsed:.2} s，均值 {average:.1} ms/帧，停在舞台第 {:.2} 帧",
            self.tick_index,
            core.backdrop.frame()
        );
    }
}

/// 性能面板运行时：账本（`Recorder`，内含 `geom23_kernel::stats::Ledger`）+ 落笔器（`PanelUi`）+ 上一帧起点。
///
/// 引擎只做装配：账本与落笔都在 `crate::perf`（折行 / 字形图集 / 圆角底板 / 混色走 SDK）。
struct PerfRuntime {
    recorder: Recorder,
    ui: PanelUi,
    /// 上一帧起点：算帧间隔（`frame_ms`）用。
    last_tick_start: Option<Instant>,
    /// 面板额外小节（三维 = 渲染器小节，由 `Core3d` 每帧从 `Renderer::panel_rows()` 塞进来）；
    /// 插在「性能参数 / 执行链」两行之后，其余行保持 `Recorder` 的固定顺序。
    extra_rows: Vec<perf::Row>,
}

impl PerfRuntime {
    /// 建面板运行时：账本写上执行链文案，落笔器按平台字体候选建（找不到字体会显式报错）。
    fn new(panel: perf::Panel, layer: UiLayer, chain_line: &str) -> Result<Self, StudioError> {
        let mut recorder = Recorder::new();
        recorder.set_chain_line(chain_line);
        let ui = PanelUi::new()?;
        let _ = (panel, layer);
        Ok(Self {
            recorder,
            ui,
            last_tick_start: None,
            extra_rows: Vec::new(),
        })
    }

    /// 换掉额外小节（三维每帧调一次；二维不调，保持空表）。
    fn set_extra_rows(&mut self, rows: Vec<perf::Row>) {
        self.extra_rows = rows;
    }

    /// 面板要交的完整行清单：`Recorder::panel_rows()` + 额外小节（插在标题与执行链之后）。
    fn panel_rows(&self) -> Vec<perf::Row> {
        let mut rows = self.recorder.panel_rows();
        if !self.extra_rows.is_empty() {
            let at = rows.len().min(2);
            rows.splice(at..at, self.extra_rows.iter().cloned());
        }
        rows
    }
}
/// 「导出 USD 场景…」按钮面板的运行时状态：落笔器 + 另存为默认文件名。
struct ExportPanelState {
    /// 按钮面板落笔器（右上角按钮，命中测试用它的上一帧矩形）。
    panel: crate::export_panel::ExportPanel,
    /// 另存为对话框预填的文件名。
    default_name: String,
}

/// 三维运行时：帧驱动器 + 各阶段工作体共享的状态 + 收尾簿记。
///
/// 与 [`Runtime2d`] 同口径：帧调度归 `geom23_kernel::frame::FrameDriver::serial(60)`，状态收在
/// [`Core3d`]（`Arc<Mutex<..>>`）；八段里 `DrainInput`（消息泵 + 输入）、`AnimTick`（适配 + 轨道相机）、
/// `Composite`（渲染器推进一帧 + 面板落笔）、`Render`（编码 sRGB）、`Present`（上屏）各登记一个工作体，
/// 其余三段留空。
struct Runtime3d {
    core: Arc<Mutex<Core3d>>,
    driver: FrameDriver,
    clock: SystemClock,
    /// 逐步骤累计耗时（退出摘要读这张表；数据来自内核回执 `FrameReport.report.timings`）。
    steps: DiagnosticsTable,
    /// 是否逐帧向 stderr 打原始步骤读数（`GEOM23_STEP_LOG=1`）。
    step_log: bool,
    frame_limit: Option<u64>,
    tick_index: u64,
    finished: bool,
}

/// 三维运行时状态（阶段工作体与收尾共用）。
struct Core3d {
    host: WindowsHost,
    events: QuietWindowEvents,
    /// 本帧抽干的输入事件（DrainInput 阶段填，AnimTick 阶段消费）。
    input: EventCollector,
    stage: crate::stage::StageRuntime,
    started: Instant,
    tick_index: u64,
    snapshot: Option<PathBuf>,
    /// `GEOM23_PANEL_DUMP=N`：画到第 N 帧时把面板行清单打到终端（一次性取证件）。
    panel_dump_at: Option<u64>,
    panel_dumped: bool,
    /// 性能面板运行时（`.with_perf_panel(perf::D3, UiLayer::Panel)` 声明后才有）。
    perf: Option<PerfRuntime>,
    last_image: Option<ImageBuffer>,
    /// 三维视口帧（逻辑画幅 f32 RGBA；机位没动就跨帧复用）。
    frame_canvas: Option<ImageBuffer>,
    /// 最近一帧干净原始视口（未落面板 / 叠加层）：渲染器复用上一帧时用它整幅重建画布，
    /// 避免上屏乒乓换回来的旧缓冲（空白或更早的帧）让静态画面隔帧闪白。
    raw_viewport: Option<ImageBuffer>,
    /// 上屏桥：Present 阶段经 SDK `Presenter` 编码并上屏。
    present: crate::present_bridge::PresentBridge,
    /// `.shot(..)`：首帧出图路径（面板落笔前的纯视口图，只写一次）。
    shot_path: Option<PathBuf>,
    shot_written: bool,
    /// 左键拖拽上一位置（`None` = 没按住）。
    dragging: Option<Vec2>,
    /// 光追档每帧累积预算（毫秒；开窗时读一次 `renderer::parameter::cpu_budget_ms()`）。
    renderer_budget_ms: f64,
    /// 本帧渲染器各步骤耗时（`Renderer::step` 回传；`tick` 里并进 `step_log` 与 D3 面板渲染步骤）。
    last_renderer_steps: Vec<crate::renderer::StepTime>,
    /// 当前逻辑画幅（客户区变化就重渲）。
    size: (u32, u32),
    /// 逻辑 pt → 物理 px 的像素密度（与当前物理画幅同帧取得）。
    scale: f32,
    /// 是否逐帧打子步骤耗时（与 Runtime3d 的 `GEOM23_STEP_LOG` 同口径）。
    step_log: bool,
    /// 三维选中态 + 变换把手（`03_3d/02_interaction3d`：点选实体 → 包围盒 + 三轴把手 → 拖动改实体变换）。
    selection: crate::interaction3d::Selection3d,
    /// 左键按下位置（未超过点击阈值前算「候选点击」，抬起时拿来点选实体）。
    press: Option<Vec2>,
    /// Shift 是否按住（+ 左键拖动 = 平移轨道相机目标点；单独左键拖动 = 旋转）。
    shift_held: bool,
    /// Alt 是否按住（+ 左键拖动 = 平移，+ 右键拖动 = 旋转活动摄像机）。
    alt_held: bool,
    /// 当前这次拖动对应的活动摄像机手势（`None` = 兼容口径，由 Shift 决定平移 / 旋转）。
    drag_gesture: Option<crate::interaction3d::CameraGesture>,
    /// 灯光把手（`03_3d/02_interaction3d::LightHandles`：图标落笔 + 拾取 + 拖光源点）。
    lamps: crate::interaction3d::LightHandles,
    /// 三维模型编辑器（`.model_editor()` 声明才有：`03_3d/03_model_editor`——左侧 240 pt 面板 + 物体 / 编辑模式）。
    editor: Option<crate::model_editor::ModelEditor>,
    /// 右侧颜色条图例（`.color_bar(..)` 声明才有：`01_common/07_colorbar.rs`——标题 + 色块 + 刻度值）。
    color_bar: Option<ColorBarPainter>,
    /// 「导出 USD 场景…」按钮面板（`.with_export_panel(..)` 声明才有：右上角按钮 + 另存为默认文件名）。
    export_panel: Option<ExportPanelState>,
    /// 本帧热键是否改了模型（切编辑模式 / 删除 / 撤销重做 → 下一阶段 `sync_model`）。
    model_dirty_from_key: bool,
    /// 本帧是否按了 `C` 切下一台相机。
    cycle_camera_requested: bool,
    finished: bool,
    // 本帧阶段间传递的数据
    width: u32,
    height: u32,
    close: bool,
    reset_view: bool,
    /// 本帧按 `1/2/3` 选中的执行链（DrainInput 填，Composite 生效后清空）。
    pending_chain: Option<crate::renderer::Chain>,
    /// 本帧按 `Q/W/E` 选中的渲染器（DrainInput 填，Composite 生效后清空）。
    pending_choice: Option<crate::renderer::Choice>,
    pointer_activity: bool,
    camera_changed: bool,
    rendered_now: bool,
    scene: Scene,
    elapsed_seconds: f64,
    frame_start: Instant,
    interaction_ms: Option<f32>,
}

impl Runtime3d {
    /// 建三维运行时并把八段的工作体登记进 `FrameDriver`：
    ///
    /// - `DrainInput`：消息泵 + 抽干输入 + `Esc` 关窗 / `R` 复位机位；
    /// - `AnimTick`：客户区自适应 + 面板内滚轮滚面板 / 面板外滚轮推拉 + 左键拖动旋转（落到轨道相机）；
    /// - `Composite`：渲染器推进一帧（`StageRuntime::step_render` → `renderer::Renderer`：光追按预算渐进累积 / 光栅视图变了才重画；机位没动且已收敛就复用上一帧）+ 累计样本达标时 `.shot(..)` 出图 + 面板落笔（含渲染器小节）；
    /// - `Render`：线性 f32 → sRGB 8 位（`geom23_render::presenter::encode_srgb`），快照帧留底；
    /// - `Present`：`WindowsHost::present` 上屏 + 交互响应耗时。
    #[allow(clippy::too_many_arguments)]
    fn new(
        host: WindowsHost,
        stage: crate::stage::StageRuntime,
        perf: Option<PerfRuntime>,
        frame_limit: Option<u64>,
        snapshot: Option<PathBuf>,
        step_log: bool,
        panel_dump_at: Option<u64>,
        shot_path: Option<PathBuf>,
        size: (u32, u32),
        model_editor: bool,
        export_panel_name: Option<String>,
        color_bar: Option<ColorBarPainter>,
    ) -> Result<Self, StudioError> {
        let editor = if model_editor {
            Some(crate::model_editor::ModelEditor::new()?)
        } else {
            None
        };
        let export_panel = match export_panel_name {
            Some(default_name) => Some(ExportPanelState {
                panel: crate::export_panel::ExportPanel::new()?,
                default_name,
            }),
            None => None,
        };
        let core = Arc::new(Mutex::new(Core3d {
            host,
            events: QuietWindowEvents,
            input: EventCollector::default(),
            stage,
            started: Instant::now(),
            tick_index: 0,
            snapshot,
            panel_dump_at,
            panel_dumped: false,
            perf,
            last_image: None,
            frame_canvas: None,
            raw_viewport: None,
            present: crate::present_bridge::PresentBridge::new(),
            shot_path,
            shot_written: false,
            dragging: None,
            renderer_budget_ms: crate::renderer::parameter::cpu_budget_ms(),
            last_renderer_steps: Vec::new(),
            size,
            scale: 1.0,
            step_log,
            selection: crate::interaction3d::Selection3d::new(),
            press: None,
            shift_held: false,
            alt_held: false,
            drag_gesture: None,
            lamps: crate::interaction3d::LightHandles::new(),
            editor,
            color_bar,
            export_panel,
            model_dirty_from_key: false,
            cycle_camera_requested: false,
            finished: false,
            width: size.0,
            height: size.1,
            close: false,
            reset_view: false,
            pending_chain: None,
            pending_choice: None,
            pointer_activity: false,
            camera_changed: false,
            rendered_now: false,
            scene: Scene::Idle,
            elapsed_seconds: 0.0,
            frame_start: Instant::now(),
            interaction_ms: None,
        }));
        let mut driver = FrameDriver::serial(60.0);

        let core_input = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::DrainInput, "消息泵与输入", &[], move |_ctx| {
                let mut guard = core_input.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                core.frame_start = Instant::now();
                core.close = false;
                core.reset_view = false;
                core.pending_chain = None;
                core.pending_choice = None;
                core.model_dirty_from_key = false;
                core.interaction_ms = None;
                // ① 消息泵：收到退出消息即收尾（本帧仍跑完，帧末关窗）。
                if core.host.pump(&mut core.events) == PumpStatus::Quit {
                    core.close = true;
                }
                // ② 输入：抽干本帧事件；Esc 关窗，R 复位机位，1/2/3 切执行链，Q/W/E 切渲染器。
                core.input.clear();
                core.host.drain(&mut core.input);
                for key in &core.input.keys {
                    let is_shift_key = key.key.0 == VK_SHIFT;
                    if is_shift_key {
                        core.shift_held = key.state != KeyState::Released;
                    } else {
                        core.shift_held = key.modifiers.shift;
                    }
                    let is_alt_key = key.key.0 == VK_MENU;
                    if is_alt_key {
                        core.alt_held = key.state != KeyState::Released;
                    } else {
                        core.alt_held = key.modifiers.alt;
                    }
                    if key.state == KeyState::Pressed {
                        // 模型编辑器开启时优先走 Blender 口径热键（Tab 切模式、G/R/S 变换、1/2/3 点线面、
                        // A 全选、X/Delete 删除、Ctrl+Z/Y 撤销重做、Home 复位机位），避免与渲染器快捷键冲突。
                        let editor_handled = core.editor.is_some()
                            && match key.key.0 {
                                VK_TAB => {
                                    if let Some(editor) = core.editor.as_mut() {
                                        if editor.toggle_mode(
                                            &mut core.selection,
                                            core.stage.model_mut(),
                                        ) {
                                            core.model_dirty_from_key = true;
                                        }
                                    }
                                    true
                                }
                                VK_HOME => {
                                    core.reset_view = true;
                                    true
                                }
                                VK_G | VK_R | VK_T | VK_S => {
                                    let tool = match key.key.0 {
                                        VK_G => crate::model_editor::EditTool::Move,
                                        VK_R | VK_T => crate::model_editor::EditTool::Rotate,
                                        _ => crate::model_editor::EditTool::Scale,
                                    };
                                    let edit_mode = core
                                        .editor
                                        .as_ref()
                                        .is_some_and(crate::model_editor::ModelEditor::is_edit_mode);
                                    if edit_mode {
                                        if let Some(editor) = core.editor.as_mut() {
                                            let _ = editor.set_tool(tool, &mut core.selection);
                                        }
                                    } else if let Some(gizmo_mode) = tool.gizmo_mode() {
                                        core.selection.set_mode(gizmo_mode);
                                    }
                                    true
                                }
                                VK_1 | VK_2 | VK_3 => {
                                    use crate::model_editor::ElementMode;
                                    let element = match key.key.0 {
                                        VK_1 => ElementMode::Vertex,
                                        VK_2 => ElementMode::Edge,
                                        _ => ElementMode::Face,
                                    };
                                    if let Some(editor) = core.editor.as_mut() {
                                        let _ = editor.set_element(
                                            element,
                                            core.stage.model_mut(),
                                            &mut core.selection,
                                        );
                                    }
                                    true
                                }
                                VK_A => {
                                    if let Some(editor) = core.editor.as_mut() {
                                        let _ = editor.select_all(
                                            key.modifiers.alt,
                                            core.stage.model(),
                                        );
                                    }
                                    true
                                }
                                VK_X | VK_DELETE => {
                                    if let Some(editor) = core.editor.as_mut() {
                                        core.model_dirty_from_key |= editor.delete_selection(
                                            core.stage.model_mut(),
                                            &mut core.selection,
                                        );
                                    }
                                    true
                                }
                                VK_Z if key.modifiers.ctrl => {
                                    if let Some(editor) = core.editor.as_mut() {
                                        core.model_dirty_from_key |= if key.modifiers.shift {
                                            editor.redo(core.stage.model_mut())
                                        } else {
                                            editor.undo(core.stage.model_mut())
                                        };
                                    }
                                    true
                                }
                                VK_Y if key.modifiers.ctrl => {
                                    if let Some(editor) = core.editor.as_mut() {
                                        core.model_dirty_from_key |= editor.redo(core.stage.model_mut());
                                    }
                                    true
                                }
                                _ => false,
                            };
                        if !editor_handled {
                            if let Some(chain) = crate::renderer::Chain::from_vk(key.key.0) {
                                core.pending_chain = Some(chain);
                            } else if let Some(choice) = choice_from_vk(key.key.0) {
                                core.pending_choice = Some(choice);
                            } else {
                                match key.key.0 {
                                    VK_ESCAPE => core.close = true,
                                    VK_R => core.reset_view = true,
                                    VK_G | VK_T | VK_S => {
                                        let tool = match key.key.0 {
                                            VK_G => crate::model_editor::EditTool::Move,
                                            VK_T => crate::model_editor::EditTool::Rotate,
                                            _ => crate::model_editor::EditTool::Scale,
                                        };
                                        // 编辑模式：热键切编辑工具（把手模式同步给 Selection3d，面板高亮跟着变）；
                                        // 物体模式：仍切实体三轴把手模式。
                                        let edit_mode = core
                                            .editor
                                            .as_ref()
                                            .is_some_and(crate::model_editor::ModelEditor::is_edit_mode);
                                        if edit_mode {
                                            if let Some(editor) = core.editor.as_mut() {
                                                let _ = editor.set_tool(tool, &mut core.selection);
                                            }
                                        } else if let Some(gizmo_mode) = tool.gizmo_mode() {
                                            core.selection.set_mode(gizmo_mode);
                                        }
                                    }
                                    VK_TAB => {
                                        let edit_mode = core
                                            .editor
                                            .as_ref()
                                            .is_some_and(crate::model_editor::ModelEditor::is_edit_mode);
                                        if edit_mode {
                                            if let Some(editor) = core.editor.as_mut() {
                                                let next = editor.tool().next();
                                                let _ = editor.set_tool(next, &mut core.selection);
                                            }
                                        } else {
                                            core.selection.cycle_mode();
                                        }
                                    }
                                    VK_C => core.cycle_camera_requested = true,
                                    VK_L => {
                                        if let Some(index) = core.lamps.selected() {
                                            let name = core
                                                .stage
                                                .model()
                                                .lights()
                                                .get(index)
                                                .map(|light| light.name().to_string())
                                                .unwrap_or_default();
                                            let dimmed = core.lamps.toggle_dimmed(index);
                                            println!(
                                                "[interaction3d] 灯「{name}」#{index} 把手{}（L 切换压暗）",
                                                if dimmed { "压暗" } else { "复原" }
                                            );
                                        } else {
                                            println!(
                                                "[interaction3d] 未选中灯：先点灯图标选中，再按 L 切换把手压暗"
                                            );
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                core.pointer_activity = !core.input.pointers.is_empty();
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记输入阶段失败：{error}")))?;

        let core_anim = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::AnimTick, "适配交互与相机", &[], move |_ctx| {
                let mut guard = core_anim.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ③ 适配与交互：渲染按客户区物理像素；逻辑 pt 只做界面命中与相机交互归一化。
                //    客户区物理像素变了就丢缓存重渲；面板按 DPI 换算成物理像素字号。
                let lease = core.host.acquire();
                let physical = lease.extent;
                let scale = sanitize_scale(lease.dpi);
                let (width, height) = (physical.width.max(1), physical.height.max(1));
                // 相机交互与拾取用逻辑 pt（指针坐标也是 pt），比例与物理画幅完全一致。
                let logical_w = f64::from(width) / f64::from(scale);
                let logical_h = f64::from(height) / f64::from(scale);
                core.scale = scale;
                if let Some(perf) = core.perf.as_mut() {
                    perf.ui.set_scale(scale);
                }
                if let Some(state) = core.export_panel.as_mut() {
                    state.panel.set_scale(scale);
                }
                if (width, height) != core.size {
                    core.size = (width, height);
                    core.frame_canvas = None;
                    core.raw_viewport = None;
                    core.dragging = None;
                }
                let pointers = core.input.pointers.clone();
                // 多相机 rig：本帧按了 `C` → 切下一台声明相机并把轨道机位摆到它的位置。
                let mut camera_rig_changed = false;
                if core.cycle_camera_requested {
                    core.cycle_camera_requested = false;
                    if let Some(name) = core.stage.cycle_camera() {
                        camera_rig_changed = true;
                        core.frame_canvas = None;
                        core.raw_viewport = None;
                        println!("[interaction3d] 切换相机 → {name}");
                    }
                }
                let mut rotate_delta = (0.0_f64, 0.0_f64);
                let mut pan_delta = (0.0_f64, 0.0_f64);
                let mut dolly_notches = 0.0_f64;
                let mut scrolled_panel = false;
                let mut wheel_handled = false;
                let mut click_at: Option<Vec2> = None;
                let mut panel_click: Option<Vec2> = None;
                let mut export_click: Option<Vec2> = None;
                let mut edited_model = core.model_dirty_from_key;
                core.model_dirty_from_key = false;
                let over_panel = |perf: &Option<PerfRuntime>, pos: Vec2| {
                    perf.as_ref()
                        .is_some_and(|perf| perf.ui.hits(pos.x as f32, pos.y as f32))
                };
                // 「导出 USD 场景…」按钮面板（右上角）：命中即吃下这次指针（不转相机 / 不点选实体）。
                let over_export_panel = |panel: &Option<ExportPanelState>, pos: Vec2| {
                    panel
                        .as_ref()
                        .is_some_and(|state| state.panel.hits([pos.x, pos.y]))
                };
                // 模型编辑器左侧 240 pt 工具面板：命中即吃下这次指针（不转相机 / 不点选实体）。
                let over_editor_panel =
                    |editor: &Option<crate::model_editor::ModelEditor>, pos: Vec2| {
                        editor
                            .as_ref()
                            .is_some_and(|editor| editor.hits_panel([pos.x, pos.y]))
                    };
                let is_edit_mode = |editor: &Option<crate::model_editor::ModelEditor>| {
                    editor
                        .as_ref()
                        .is_some_and(crate::model_editor::ModelEditor::is_edit_mode)
                };
                // 本帧相机基（点选实体 / 三轴把手拾取 / 投影用；按当前机位与逻辑画幅现建）。
                let make_camera = |stage: &crate::stage::StageRuntime| {
                    crate::interaction3d::ViewCamera::from_orbit(
                        stage.orbit(),
                        logical_w,
                        logical_h,
                    )
                };
                for pointer in &pointers {
                    let pos = Vec2::new(pointer.pos.x, pointer.pos.y);
                    let pointer_px = [pos.x, pos.y];
                    match pointer.kind {
                        PointerKind::Wheel => {
                            let delta = pointer.wheel_delta.y as f32;
                            if !delta.is_finite() || delta.abs() <= f32::EPSILON {
                                continue;
                            }
                            wheel_handled = true;
                            if over_panel(&core.perf, pos) {
                                let scrolled = core
                                    .perf
                                    .as_mut()
                                    .is_some_and(|perf| perf.ui.scroll_by(delta));
                                scrolled_panel |= scrolled;
                                continue;
                            }
                            if over_editor_panel(&core.editor, pos) {
                                // 编辑器的左侧面板不吃滚轮（视口推拉继续）。
                                continue;
                            }
                            if over_export_panel(&core.export_panel, pos) {
                                // 导出按钮面板不吃滚轮（也不推拉相机）。
                                continue;
                            }
                            dolly_notches += f64::from(delta);
                        }
                        PointerKind::Down => {
                            if over_panel(&core.perf, pos) {
                                continue;
                            }
                            if over_export_panel(&core.export_panel, pos) {
                                export_click = Some(pos);
                                continue;
                            }
                            if over_editor_panel(&core.editor, pos) {
                                panel_click = Some(pos);
                                continue;
                            }
                            // ① 活动摄像机导航（Alt + 左键 = 平移，Alt + 右键 = 旋转）：
                            //    优先于实体点选、变换把手、灯光把手与编辑模式，保证 Alt 拖动一定操控机位。
                            if let Some(gesture) = crate::interaction3d::camera_gesture(
                                pointer.button,
                                core.alt_held,
                            ) {
                                core.dragging = Some(pos);
                                core.drag_gesture = Some(gesture);
                                core.press = None;
                                continue;
                            }
                            // ①' 兼容口径：鼠标右键 / 中键按下 → 相机平移（Shift + 左键仍兼容）。
                            if matches!(
                                pointer.button,
                                PointerButton::Secondary | PointerButton::Middle
                            ) {
                                core.dragging = Some(pos);
                                core.drag_gesture =
                                    Some(crate::interaction3d::CameraGesture::Pan);
                                core.press = None;
                                continue;
                            }
                            // ①' 编辑模式（模型编辑器）：左键交给编辑器——Shift + 左键仍走相机平移，
                            //     否则压中编辑把手 = 开始拖，没压中 = 记候选点击（抬起时点选点 / 线 / 面）。
                            if is_edit_mode(&core.editor) {
                                if pointer.button == PointerButton::Primary {
                                    if let Some(camera) = make_camera(&core.stage) {
                                        if let Some(editor) = core.editor.as_mut() {
                                            editor.edit_pointer_down(
                                                core.stage.model(),
                                                &camera,
                                                pointer_px,
                                                core.shift_held,
                                            );
                                        }
                                    }
                                    core.dragging = None;
                                    core.drag_gesture = None;
                                    // Shift + 左键拖动仍走相机平移；没拖动就抬起时由编辑器按 Shift 加选 / 反选。
                                    core.press = core.shift_held.then_some(pos);
                                    continue;
                                }
                            }
                            // ② 选中实体后，先看指针有没有压在 Blender 口径把手上（轴 / 平面 / 视向）：
                            //    压中 = 开始拖把手（不转相机）。
                            let grabbed_handle = make_camera(&core.stage).is_some_and(|camera| {
                                core.selection
                                    .pick_handle(core.stage.model(), &camera, pointer_px)
                                    .is_some_and(|handle| {
                                        let started = core.selection.begin_drag_handle(
                                            core.stage.model(),
                                            &camera,
                                            pointer_px,
                                            handle,
                                        );
                                        if started {
                                            if let (Some(editor), Some(entity)) =
                                                (core.editor.as_mut(), core.selection.entity())
                                            {
                                                editor.push_entity_history(core.stage.model(), entity);
                                            }
                                        }
                                        started
                                    })
                            });
                            if grabbed_handle {
                                core.dragging = None;
                                core.press = None;
                                continue;
                            }
                            // ③ 灯光把手：压中方向箭头 = 拖转向，压中灯图标 = 选中并拖光源点（不转相机、清实体选中）。
                            let grabbed_lamp = make_camera(&core.stage).is_some_and(|camera| {
                                core.lamps
                                    .begin_drag(core.stage.model(), &camera, pointer_px)
                            });
                            if grabbed_lamp {
                                core.selection.clear();
                                if let Some(index) = core.lamps.selected() {
                                    let name = core
                                        .stage
                                        .model()
                                        .lights()
                                        .get(index)
                                        .map(|light| light.name().to_string())
                                        .unwrap_or_default();
                                    println!(
                                        "[interaction3d] 选中灯「{name}」#{index}（拖图标移动光源点 / 拖发射箭头转向 / L 压暗）"
                                    );
                                }
                                core.dragging = None;
                                core.press = None;
                                continue;
                            }
                            // ④ 否则记为「候选点击」：指针移动超过 3 像素才开始旋转 / 平移相机。
                            core.dragging = None;
                            core.drag_gesture = None;
                            core.press = Some(pos);
                        }
                        PointerKind::Move => {
                            // 拖编辑模式的把手：按轴增量改选中顶点 → 稍后重建渲染器场景。
                            if core
                                .editor
                                .as_ref()
                                .is_some_and(crate::model_editor::ModelEditor::is_dragging)
                            {
                                if let Some(editor) = core.editor.as_mut() {
                                    if editor.edit_drag(core.stage.model_mut(), pointer_px) {
                                        edited_model = true;
                                    }
                                }
                                core.press = None;
                                continue;
                            }
                            // 编辑模式悬停高亮（Blender 把手变亮提示可抓）。
                            if is_edit_mode(&core.editor) {
                                if let Some(camera) = make_camera(&core.stage) {
                                    if let Some(editor) = core.editor.as_mut() {
                                        let _ = editor.edit_hover_at(
                                            core.stage.model(),
                                            &camera,
                                            pointer_px,
                                        );
                                    }
                                }
                            }
                            // 拖灯：按屏幕平面位移改光源点 → 稍后重建渲染器场景。
                            if core.lamps.is_dragging() {
                                if let Some(camera) = make_camera(&core.stage) {
                                    if core
                                        .lamps
                                        .drag(core.stage.model_mut(), &camera, pointer_px)
                                    {
                                        edited_model = true;
                                    }
                                }
                                core.press = None;
                                continue;
                            }
                            // 拖把手：按轴增量改实体（移动 / 旋转 / 缩放）→ 稍后重建渲染器场景。
                            if core.selection.is_dragging() {
                                if let Some(camera) = make_camera(&core.stage) {
                                    if core.selection.drag(
                                        core.stage.model_mut(),
                                        pointer_px,
                                    ) {
                                        edited_model = true;
                                    }
                                    let _ = camera;
                                }
                                core.press = None;
                                continue;
                            }
                            // 悬停高亮：没有拖动时更新把手悬停态（Blender 口径，把手变亮提示可抓）。
                            if !is_edit_mode(&core.editor) {
                                if let Some(camera) = make_camera(&core.stage) {
                                    let _ = core.selection.hover_at(
                                        core.stage.model(),
                                        &camera,
                                        pointer_px,
                                    );
                                }
                            }
                            if let Some(press) = core.press {
                                if pos.distance(press) > 3.0 {
                                    core.dragging = Some(press);
                                    core.press = None;
                                }
                            }
                            if let Some(last) = core.dragging {
                                // 按下时已定下手势（不再看 Move 事件的 button），避免 Alt + 右键旋转被判成平移。
                                let wants_pan = core.drag_gesture
                                    == Some(crate::interaction3d::CameraGesture::Pan)
                                    || core.shift_held;
                                if wants_pan {
                                    // Alt + 左键 / 兼容口径右键中键 / Shift + 左键 = 相机平移（内容跟手）。
                                    pan_delta.0 += pos.x - last.x;
                                    pan_delta.1 += pos.y - last.y;
                                } else {
                                    // Alt + 右键 / 兼容口径左键拖动空白 = 绕目标旋转。
                                    rotate_delta.0 += pos.x - last.x;
                                    rotate_delta.1 += pos.y - last.y;
                                }
                                core.dragging = Some(pos);
                            }
                        }
                        PointerKind::Up | PointerKind::Cancel => {
                            // 活动摄像机拖动中：只收尾机位拖动，不触碰编辑器的点选 / 抬手逻辑。
                            if core.dragging.is_some() {
                                core.dragging = None;
                                core.drag_gesture = None;
                                core.press = None;
                                continue;
                            }
                            // 编辑模式：抬起交给编辑器（结束拖动；没拖过就点选点 / 线 / 面）。叠加层变了 → 重渲底图。
                            if is_edit_mode(&core.editor) {
                                let click = pointer.kind == PointerKind::Up;
                                let consumed = make_camera(&core.stage).is_some_and(|camera| {
                                    let Some(editor) = core.editor.as_mut() else {
                                        return false;
                                    };
                                    editor.edit_pointer_up(
                                        core.stage.model(),
                                        &camera,
                                        pointer_px,
                                        core.shift_held,
                                        click,
                                    )
                                });
                                if consumed {
                                    edited_model = true;
                                    core.press = None;
                                    core.dragging = None;
                                    core.drag_gesture = None;
                                    continue;
                                }
                            }
                            if core.lamps.is_dragging() {
                                core.lamps.end_drag();
                            } else if core.selection.is_dragging() {
                                core.selection.end_drag();
                            } else if let Some(_press) = core.press.take() {
                                if pointer.kind == PointerKind::Up
                                    && !over_panel(&core.perf, pos)
                                    && !over_editor_panel(&core.editor, pos)
                                    && !over_export_panel(&core.export_panel, pos)
                                {
                                    click_at = Some(pos);
                                }
                            }
                            core.dragging = None;
                            core.drag_gesture = None;
                        }
                    }
                }
                // 模型编辑器左侧面板点击：按上一帧记下的按钮矩形取动作并执行（切模式 / 元素 / 工具，或一键操作）。
                if let Some(pos) = panel_click {
                    let action = core
                        .editor
                        .as_ref()
                        .and_then(|editor| editor.panel_action_at([pos.x, pos.y]));
                    if let Some(action) = action {
                        let changed = match core.editor.as_mut() {
                            Some(editor) => {
                                editor.on_panel_action(action, core.stage.model_mut(), &mut core.selection)
                            }
                            None => false,
                        };
                        if changed {
                            edited_model = true;
                        }
                    }
                }
                // 「导出 USD 场景…」按钮点击：唤起系统另存为（模态）→ 选好落点就写整份舞台 `.usda`。
                if let Some(pos) = export_click {
                    let hit = core
                        .export_panel
                        .as_ref()
                        .is_some_and(|state| state.panel.hits([pos.x, pos.y]));
                    if hit {
                        if let Some(state) = core.export_panel.as_ref() {
                            let default_name = state.default_name.clone();
                            let owner = core.host.native_handle();
                            match geom23_platform::dialogs::save_file_detailed(
                                "导出 USD 场景",
                                &default_name,
                                owner,
                            ) {
                                Ok(Some(path)) => {
                                    match crate::stage::write_usda(core.stage.model(), &path) {
                                        Ok(()) => {
                                            let model = core.stage.model();
                                            println!(
                                                "[export] 已导出 USD 场景：{}（{} 个实体 / {} 个材质 / {} 盏灯；贴图随层在旁边的 .textures 目录）",
                                                path.display(),
                                                model.entities().len(),
                                                model.materials().len(),
                                                model.lights().len()
                                            );
                                        }
                                        Err(error) => eprintln!("[export] 导出失败：{error}"),
                                    }
                                }
                                Ok(None) => println!("[export] 已取消导出"),
                                Err(error) => eprintln!("[export] 另存为对话框失败：{error}"),
                            }
                        }
                    }
                }
                // 点选：抬起且没拖动 → 射线拾取实体（命中即选中并显示把手；打空清空选中态）。
                if let Some(pos) = click_at {
                    if let Some(camera) = make_camera(&core.stage) {
                        // 点实体 / 点空都不是点灯：清掉灯选中态（灯选中由按下时 begin_drag 负责）。
                        core.lamps.set_selected(None);
                        let hit = core.selection.pick_at(
                            core.stage.model(),
                            &camera,
                            [pos.x, pos.y],
                        );
                        match hit {
                            Some(entity) => println!(
                                "[interaction3d] 选中实体 #{entity}（把手：{}；G 移动 / T 旋转 / S 缩放 / Tab 循环）",
                                core.selection.mode().label()
                            ),
                            None => println!("[interaction3d] 点空：清空选中态"),
                        }
                    }
                }
                // 把手改完模型 → 重放动画帧并重建渲染器场景（累积清零，本帧重渲）。
                if edited_model {
                    core.stage.sync_model().map_err(studio_to_kernel)?;
                }
                // 兜底：没有指针滚轮事件（旧通道）时仍按推拉档数处理。
                let legacy_wheel = core.host.take_wheel_delta();
                if !wheel_handled && legacy_wheel.is_finite() && legacy_wheel.abs() > f32::EPSILON {
                    dolly_notches += f64::from(legacy_wheel);
                }

                // ④ 相机采样：旋转 / 平移 / 推拉 / 复位落到轨道相机；有把手改模型或相机变化 → 本帧要重渲。
                let reset_view = core.reset_view;
                let mut camera_changed = edited_model || camera_rig_changed;
                if reset_view {
                    core.stage.reset_view();
                    camera_changed = true;
                }
                if rotate_delta.0 != 0.0 || rotate_delta.1 != 0.0 {
                    core.stage
                        .orbit_mut()
                        .rotate(rotate_delta.0, rotate_delta.1);
                    camera_changed = true;
                }
                if (pan_delta.0 != 0.0 || pan_delta.1 != 0.0)
                    && crate::interaction3d::nav::pan(
                        core.stage.orbit_mut(),
                        pan_delta.0,
                        pan_delta.1,
                        logical_w,
                        logical_h,
                    )
                {
                    camera_changed = true;
                }
                if dolly_notches != 0.0 && core.stage.orbit_mut().dolly(dolly_notches) {
                    camera_changed = true;
                }
                let moved = reset_view
                    || rotate_delta.0 != 0.0
                    || rotate_delta.1 != 0.0
                    || pan_delta.0 != 0.0
                    || pan_delta.1 != 0.0
                    || edited_model;
                let rotated = moved;
                let dollied = dolly_notches != 0.0 && camera_changed;
                core.scene = if core.tick_index == 0 {
                    Scene::Startup
                } else if rotated || dollied {
                    Scene::Scale
                } else if scrolled_panel {
                    Scene::Scroll
                } else {
                    Scene::Idle
                };
                core.camera_changed = camera_changed;
                core.width = width;
                core.height = height;
                core.elapsed_seconds = core.started.elapsed().as_secs_f64();
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记相机阶段失败：{error}")))?;

        let core_composite = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Composite, "渲染与面板落笔", &[], move |_ctx| {
                let mut guard = core_composite.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                let (width, height) = (core.width, core.height);
                // 热键切换（1/2/3 切执行链、Q/W/E 切渲染器）：本帧按新组合重建渲染器会话再出图，
                // 累积 / 缓存清零，机位保持；日志与面板「执行链」「链上后端」两行同步刷新。
                if core.pending_choice.is_some() || core.pending_chain.is_some() {
                    let old_choice = core.stage.renderer().choice();
                    let old_chain = core.stage.renderer().chain();
                    let choice = core.pending_choice.unwrap_or(old_choice);
                    let chain = core.pending_chain.unwrap_or(old_chain);
                    core.pending_choice = None;
                    core.pending_chain = None;
                    if choice != old_choice || chain != old_chain {
                        match core.stage.switch_renderer(choice, chain) {
                            Ok(()) => {
                                core.shot_written = false;
                                println!(
                                    "[renderer] 切换：{} × {}（{}）",
                                    chain.name(),
                                    choice.name(),
                                    core.stage.renderer().chain_line()
                                );
                            }
                            Err(error) => {
                                eprintln!("[geom23_studio] 切换渲染器失败：{error}");
                            }
                        }
                    }
                }
                // 动画时间推进（舞台带绕 Y 轴旋转关键帧时）：墙钟 → 舞台帧号（24 fps 循环回放，
                // 归 `geom23_anim::playback::loop_frame`）→ `StageRuntime::set_frame` 按关键帧插值
                // 改实体角度并重建渲染器场景；`GEOM23_HOLD_TIME=1` 时停在起始帧（供 `.shot(..)` 收敛出图）。
                let step_log = core.step_log;
                let mut mark = Instant::now();
                if let Some(range) = core.stage.animation_range() {
                    let frame = if env_flag("GEOM23_HOLD_TIME") {
                        range.0
                    } else {
                        stage_frame_at(core.elapsed_seconds, 24.0, range)
                    };
                    core.stage.set_frame(frame).map_err(studio_to_kernel)?;
                }
                emit_step(
                    step_log,
                    "stage_set_frame",
                    mark.elapsed().as_secs_f64() * 1e3,
                );
                mark = Instant::now();
                // ⑤ 渲染（`renderer::Renderer` 推进一帧）：
                //    - 光追档：渐进累积——每帧按预算叠 ≥1 轮（开窗首帧 / 相机在动 / 画幅变了自动清累积），
                //      相机在动时换缩小预览画幅 + 单样本求跟手，停下后下一帧回全画幅从零往上叠到目标轮数；
                //      已到目标轮数 → 渲染器不再出图，复用上一帧；
                //    - 光栅档：视图键变了才重画（天空 → 直接光 → 光栅化 → 落图），没变复用上一帧。
                let extent = geom23_contracts::base::Extent2D { width, height };
                let interactive = core.camera_changed
                    || core.dragging.is_some()
                    || core.selection.is_dragging()
                    || core
                        .editor
                        .as_ref()
                        .is_some_and(crate::model_editor::ModelEditor::is_dragging);
                // 光追全画幅分片直接原地往画布脏行写原始像素；其余行仍是上一帧面板，由 paint_into 的
                // 底图还原 + 脏行增量刷新处理（不再整块备份 / 还原 3 MB 面板底图）。
                let update = core
                    .stage
                    .step_render_into(
                        extent,
                        interactive,
                        core.renderer_budget_ms,
                        &mut core.frame_canvas,
                    )
                    .map_err(studio_to_kernel)?;
                emit_step(
                    step_log,
                    "renderer_step",
                    mark.elapsed().as_secs_f64() * 1e3,
                );
                mark = Instant::now();
                core.last_renderer_steps = update.steps.clone();
                let rendered_now = update.changed;
                let shot_ready = update.shot_ready;
                // 全画幅新图（`image = Some`）才算换新视口；堆到原画布的增量行只用脏行刷新面板底图。
                let mut fresh_viewport = update.image.is_some();
                let in_place_rows = update.dirty_rows;
                let in_place_write = !fresh_viewport && rendered_now;
                if let Some(image) = update.image {
                    let raw = if image.width() == width && image.height() == height {
                        image
                    } else {
                        geom23_image::resample::resample(
                            &image,
                            (width, height),
                            geom23_image::kernel::ResampleMethod::Bilinear,
                        )
                        .map_err(|error| {
                            KernelError::Backend(format!("三维视口：预览放大失败：{error}"))
                        })?
                    };
                    // 干净原始视口直接移进缓存；复用上一帧原始视口缓冲作为本帧合成画布，
                    // 只做一份 memcpy，不再每帧新分配并克隆 30 MB（原实现约 8~10 ms/帧）。
                    let reusable = core.raw_viewport.take();
                    core.raw_viewport = Some(raw);
                    let raw_ref = core.raw_viewport.as_ref().expect("刚放入原始视口");
                    let canvas = match reusable {
                        Some(mut buffer)
                            if buffer.width() == raw_ref.width()
                                && buffer.height() == raw_ref.height()
                                && buffer.channels() == raw_ref.channels()
                                && buffer.data().len() == raw_ref.data().len() =>
                        {
                            buffer.data_mut().copy_from_slice(raw_ref.data());
                            buffer
                        }
                        _ => raw_ref.clone(),
                    };
                    core.frame_canvas = Some(canvas);
                }
                if in_place_write && !in_place_rows.is_empty() {
                    // 原地增量写回的同样是原始像素：同步进原始视口缓存，收敛后整幅还原才是对的。
                    if let (Some(raw), Some(canvas)) =
                        (core.raw_viewport.as_mut(), core.frame_canvas.as_ref())
                    {
                        copy_buffer_rows(raw, canvas, &in_place_rows);
                    }
                    if let (Some(perf), Some(canvas)) =
                        (core.perf.as_mut(), core.frame_canvas.as_ref())
                    {
                        perf.ui.update_underlay_rows(canvas, &in_place_rows);
                    }
                }
                // 渲染器复用上一帧（光栅静态视图 / 光追已收敛）时既不换新图也没有脏行：
                // 上屏是乒乓换缓冲，换回来的旧缓冲是空白或更早的帧（已落过面板 / 叠加层），
                // 直接在上面重落会隔帧闪白。这里把干净原始视口整幅写回，面板与叠加层照常每帧重落。
                if !fresh_viewport && !in_place_write {
                    if let (Some(raw), Some(canvas)) =
                        (core.raw_viewport.as_ref(), core.frame_canvas.as_mut())
                    {
                        if raw.width() == canvas.width()
                            && raw.height() == canvas.height()
                            && raw.channels() == canvas.channels()
                            && raw.data().len() == canvas.data().len()
                        {
                            canvas.data_mut().copy_from_slice(raw.data());
                            fresh_viewport = true;
                        }
                    }
                }
                core.rendered_now = rendered_now;
                // 首帧出图（`.shot(..)`）：第一张**全画幅且累计样本达标**的纯视口帧（面板尚未落笔），只写一次。
                if shot_ready && !core.shot_written {
                    if let (Some(path), Some(image)) =
                        (core.shot_path.as_ref(), core.frame_canvas.as_ref())
                    {
                        match write_png(path, image) {
                            Ok(bytes) => {
                                println!("  首帧出图：{}（{bytes} 字节，PNG）", path.display());
                                core.shot_written = true;
                            }
                            Err(error) => eprintln!("[geom23_studio] 首帧出图写入失败：{error}"),
                        }
                    }
                }
                // ⑥ 面板落笔（声明了 `.with_perf_panel(perf::D3, ..)` 才有）：读数取到上一帧为止；
                //    渲染器小节（档位 / 迭代 / 累计采样 / 累计射线 / 覆盖像素 / 耗时 / 降噪）插在「执行链」之后。
                let mut panel_rows: Vec<perf::Row> = Vec::new();
                if let Some(perf) = core.perf.as_mut() {
                    let chain_line = core.stage.renderer().chain_line();
                    perf.recorder.set_chain_line(&chain_line);
                    let renderer_rows = core.stage.renderer().panel_rows();
                    let image = core
                        .frame_canvas
                        .as_mut()
                        .ok_or_else(|| KernelError::Backend("渲染器未产出视口帧".to_owned()))?;
                    perf.set_extra_rows(renderer_rows);
                    panel_rows = perf.panel_rows();
                    // 面板落笔：新原始帧由 paint_into 截取底图；未换新的画布先还原底图抹掉旧面板，
                    // 再落笔（光追原地脏行已在上面增量刷新进底图）。
                    perf.ui.paint_into(image, &panel_rows, fresh_viewport);
                }
                emit_step(step_log, "panel_paint", mark.elapsed().as_secs_f64() * 1e3);
                mark = Instant::now();
                // ⑥b 三维叠加层（`03_3d/02_interaction3d` + `03_3d/03_model_editor`）：
                //     物体模式：蓝色包围盒 + 三轴把手（X 红 / Y 绿 / Z 蓝）；编辑模式：线框 + 选中点线面高亮 + 把手；
                //     最后叠模型编辑器左侧 240 pt 按钮面板（声明了 `.model_editor()` 才有），每帧重画。
                if let Some(image) = core.frame_canvas.as_mut() {
                    if let Some(camera) = crate::interaction3d::ViewCamera::from_orbit(
                        core.stage.orbit(),
                        f64::from(width),
                        f64::from(height),
                    ) {
                        let edit_mode = core
                            .editor
                            .as_ref()
                            .is_some_and(crate::model_editor::ModelEditor::is_edit_mode);
                        if !edit_mode {
                            core.selection.draw(image, &camera, core.stage.model());
                        }
                        core.lamps.draw(image, &camera, core.stage.model());
                        if edit_mode {
                            if let Some(editor) = core.editor.as_mut() {
                                editor.draw_overlay(image, &camera, core.stage.model(), core.scale);
                            }
                        }
                    }
                    if let Some(editor) = core.editor.as_mut() {
                        editor.draw_panel(image, core.stage.model(), &core.selection, core.scale);
                    }
                    // ⑥c 「导出 USD 场景…」按钮面板（声明了 `.with_export_panel(..)` 才有）：Popup 层，叠在最上面。
                    if let Some(state) = core.export_panel.as_mut() {
                        let logical = (width as f32 / core.scale, height as f32 / core.scale);
                        state.panel.paint(image, logical);
                    }
                    // ⑥d 右侧颜色条图例（声明了 `.color_bar(..)` 才有）：不透明底板，每帧重画。
                    if let Some(bar) = core.color_bar.as_mut() {
                        bar.set_scale(core.scale);
                        bar.paint(image);
                    }
                }
                emit_step(step_log, "overlay", mark.elapsed().as_secs_f64() * 1e3);
                if let Some(dump_at) = core.panel_dump_at {
                    if !core.panel_dumped
                        && !panel_rows.is_empty()
                        && core.tick_index + 1 >= dump_at
                    {
                        for row in &panel_rows {
                            println!("[panel] {}", row.text());
                        }
                        core.panel_dumped = true;
                    }
                }
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记渲染阶段失败：{error}")))?;

        let core_render = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Render, "编码 sRGB", &[], move |_ctx| {
                let mut guard = core_render.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ⑦ 上屏准备：快照留底后把当前帧像素零拷贝换进 SDK `Presenter` 的像素源，
                // 换回的旧缓冲重建为下一帧可写画布；linear → sRGB 编码归 Present 阶段的 SDK `Presenter`。
                let image = core
                    .frame_canvas
                    .as_ref()
                    .ok_or_else(|| KernelError::Backend("渲染未产出视口帧".to_owned()))?;
                if core.snapshot.is_some() {
                    core.last_image = Some(image.clone());
                }
                let image = core.frame_canvas.take().expect("刚检查过视口帧存在");
                let extent = Extent2D {
                    width: image.width(),
                    height: image.height(),
                };
                let next = core
                    .present
                    .load_frame(extent, image.into_data())
                    .map_err(studio_to_kernel)?;
                core.frame_canvas = Some(next);
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记上屏准备阶段失败：{error}")))?;

        let core_present = Arc::clone(&core);
        driver
            .scheduler_mut()
            .register(Stage::Present, "上屏", &[], move |_ctx| {
                let mut guard = core_present.lock().map_err(|_| lock_poisoned())?;
                let core = &mut *guard;
                // ⑧ 上屏：SDK `Presenter` 校验代次 / 尺寸 → sRGB 编码一次 → 宿主 CPU 拉伸上屏；
                // 同时记交互响应（事件 → 本帧上屏完成）。
                core.present
                    .present(&mut core.host)
                    .map_err(studio_to_kernel)?;
                core.interaction_ms = core
                    .pointer_activity
                    .then(|| core.frame_start.elapsed().as_secs_f32() * 1000.0);
                Ok(())
            })
            .map_err(|error| StudioError::new(format!("登记上屏阶段失败：{error}")))?;

        Ok(Self {
            core,
            driver,
            clock: SystemClock::new(),
            steps: DiagnosticsTable::new(DeviceInfo::default()),
            step_log,
            frame_limit,
            tick_index: 0,
            finished: false,
        })
    }

    /// 启动预热：在第一个被统计的采样 tick 之前完整跑一次三维流水线（首次场景/网格打包、
    /// 着色器与渲染器链构建、纹理上传、首帧面板与字形、编码与 DIB 上屏等冷路径都在此完成）。
    ///
    /// 预热不走 [`Self::tick`] 的耗时记账、`GEOM23_FRAMES` 计数与自动关闭；结束后把墙钟、
    /// 帧号、帧起点与累计时间归零，使第一个正式 tick 仍从初始机位/时间开始（但渲染缓存已热）。
    /// 光追渐进累积若按样本数收敛，预热可能提前完成首个累积步；光栅默认链为全画幅重绘，画面等价。
    /// 返回预热帧自身耗时（毫秒）。
    pub(crate) fn warmup_first_frame(&mut self) -> Result<u64, StudioError> {
        let started_at = Instant::now();
        let report = self
            .driver
            .run_frame(&mut self.clock)
            .map_err(|error| StudioError::new(format!("三维启动预热帧失败：{error}")))?;
        if let Some(message) = report.error.as_deref() {
            if !message.is_empty() {
                return Err(StudioError::new(message.to_owned()));
            }
        }
        {
            let mut core = self
                .core
                .lock()
                .map_err(|_| StudioError::new("三维运行时状态锁中毒"))?;
            core.started = Instant::now();
            core.elapsed_seconds = 0.0;
            core.frame_start = Instant::now();
            core.tick_index = 0;
            // `.shot(..)` 首帧 PNG 若在预热期写出，`shot_written` 已置位，不会占用正式首帧。
            if let Some(perf) = core.perf.as_mut() {
                perf.recorder.mark_startup();
            }
        }
        self.tick_index = 0;
        self.clock = SystemClock::new();
        Ok(started_at.elapsed().as_millis() as u64)
    }

    /// 跑一帧：`FrameDriver::run_frame` 按八段驱动 → 阶段耗时进 `DiagnosticsTable` / `step_log` →
    /// 性能记账（渲染耗时 = `composite` + `render`）→ 帧簿记 → 到数 / Esc / 关窗时收尾。
    fn tick(&mut self, frame: &mut Frame) -> Result<bool, StudioError> {
        let report = self
            .driver
            .run_frame(&mut self.clock)
            .map_err(|error| StudioError::new(format!("帧驱动失败：{error}")))?;
        if let Some(message) = report.error.as_deref() {
            if !message.is_empty() {
                return Err(StudioError::new(message.to_owned()));
            }
        }
        let mut timings: Vec<(&'static str, f64)> = report
            .report
            .timings
            .iter()
            .map(|timing| (timing.kind.name(), timing.elapsed_ms))
            .collect();
        let render_ms: f32 = report
            .report
            .timings
            .iter()
            .filter(|timing| timing.kind == Stage::Composite || timing.kind == Stage::Render)
            .map(|timing| timing.elapsed_ms as f32)
            .sum();

        let (close, seconds, width, height) = {
            let mut guard = self
                .core
                .lock()
                .map_err(|_| StudioError::new("三维运行时状态锁中毒"))?;
            let core = &mut *guard;
            let frame_total_ms = core.frame_start.elapsed().as_secs_f64() * 1e3;
            // 渲染器各步骤（光追 01 打包 / 02 累积 / 03 解析 / 04 降噪；光栅 02 天空清屏 / 04 光栅化 / 05 落图）。
            for step in &core.last_renderer_steps {
                timings.push((step.name, step.ms));
            }
            timings.push(("frame_total", frame_total_ms));
            for (name, ms) in &timings {
                self.steps.span(name, *ms, true);
                if self.step_log {
                    eprintln!("step_log\t{name}\t{ms:.3}\tok");
                }
            }

            self.tick_index += 1;
            core.tick_index = self.tick_index;
            let close = core.close
                || self
                    .frame_limit
                    .is_some_and(|limit| self.tick_index >= limit);

            if let Some(perf) = core.perf.as_mut() {
                let frame_ms = perf
                    .last_tick_start
                    .map(|last| {
                        core.frame_start
                            .saturating_duration_since(last)
                            .as_secs_f32()
                            * 1000.0
                    })
                    .unwrap_or(0.0);
                // 该帧为出图新分配的字节：sRGB 编码缓冲（w×h×4）+ 真正重渲时路径追踪的输出缓冲（w×h×16）。
                let mut alloc_bytes = u64::from(core.width) * u64::from(core.height) * 4;
                if core.rendered_now {
                    alloc_bytes += u64::from(core.width) * u64::from(core.height) * 16;
                }
                perf.recorder.submit(FrameSample {
                    scene: core.scene,
                    frame_ms,
                    render_ms,
                    interaction_ms: core.interaction_ms,
                    alloc_bytes,
                });
                perf.recorder.set_steps(
                    timings
                        .iter()
                        .map(|(name, ms)| StepRow {
                            name: (*name).to_owned(),
                            ms: *ms as f32,
                            ok: true,
                        })
                        .collect(),
                );
                perf.last_tick_start = Some(core.frame_start);
                if core.tick_index == 1 {
                    perf.recorder.mark_startup();
                }
            }
            (close, core.elapsed_seconds, core.width, core.height)
        };

        frame.record(self.tick_index, seconds, 0.0, width, height);
        if close {
            self.finish();
        }
        Ok(close)
    }

    /// 收尾：快照落盘（`GEOM23_SNAPSHOT`）+ 步骤均值表 + 退出摘要（只做一次）。
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let Ok(mut guard) = self.core.lock() else {
            return;
        };
        let core = &mut *guard;
        if core.finished {
            return;
        }
        core.finished = true;
        if let (Some(path), Some(image)) = (core.snapshot.as_ref(), core.last_image.as_ref()) {
            match write_png(path, image) {
                Ok(bytes) => println!("  快照：{}（{bytes} 字节，PNG）", path.display()),
                Err(error) => eprintln!("[geom23_studio] 快照写入失败：{error}"),
            }
        }
        let elapsed = core.started.elapsed().as_secs_f64();
        let average = if self.tick_index > 0 {
            elapsed * 1000.0 / self.tick_index as f64
        } else {
            0.0
        };
        if self.tick_index > 0 {
            println!("  步骤耗时均值（{} 帧）：", self.tick_index);
            for (name, row) in self.steps.rows() {
                println!(
                    "    {}：均值 {:.2} ms（{} 次，失败 {}）",
                    pad_cn(name, 14),
                    row.mean_ms(),
                    row.samples,
                    row.failures
                );
            }
        }
        let orbit = core.stage.orbit();
        let model = core.stage.model();
        println!(
            "[geom23_studio] 窗口已关闭：{} 帧 / {elapsed:.2} s，均值 {average:.1} ms/帧，三维舞台 {} 个实体 / {} 个材质 / {} 盏灯，机位 yaw {:.1}° pitch {:.1}° 距目标 {:.2}",
            self.tick_index,
            model.entities().len(),
            model.materials().len(),
            model.lights().len(),
            orbit.yaw_deg,
            orbit.pitch_deg,
            orbit.distance
        );
    }
}

/// 东亚宽字符按两列补齐右空格（打印步骤表对齐用）。
fn pad_cn(text: &str, width: usize) -> String {
    let used: usize = text
        .chars()
        .map(|c| if (c as u32) > 0x2E7F { 2 } else { 1 })
        .sum();
    format!("{text}{}", " ".repeat(width.saturating_sub(used)))
}

fn emit_step(enabled: bool, name: &str, ms: f64) {
    if enabled {
        eprintln!("step_log\t{name}\t{ms:.3}\tok");
    }
}

/// 环境变量开关：设了且不是 `0` / `false`（不分大小写）即为开。
fn env_flag(name: &str) -> bool {
    match std::env::var(name) {
        Ok(text) => {
            let text = text.trim();
            !(text.is_empty() || text == "0" || text.eq_ignore_ascii_case("false"))
        }
        Err(_) => false,
    }
}

/// 墙钟秒 → 舞台帧号：循环回放归 `geom23_anim::playback::loop_frame`（全仓只此一份），这里原样再导出。
pub use geom23_anim::playback::loop_frame as stage_frame_at;

/// 图层摘要（打印用）：`名字（N 个）`，自下而上。
fn layer_summary(backdrop: &Backdrop) -> String {
    backdrop
        .layers()
        .iter()
        .map(|layer| {
            let count = backdrop
                .scene()
                .children(layer.node)
                .map_or(0, |children| children.len());
            format!("{}（{count} 个）", layer.name)
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// 把 `src` 中 `rows` 指定的行区间整行拷贝到 `dst`（同宽同通道；越界行忽略）。
fn copy_buffer_rows(dst: &mut ImageBuffer, src: &ImageBuffer, rows: &[std::ops::Range<u32>]) {
    let stride = src.width() as usize * usize::from(src.channels());
    let src_len = src.data().len();
    let dst_data = dst.data_mut();
    let src_data = src.data();
    for range in rows {
        let start = range.start as usize * stride;
        let end = (range.end as usize)
            .min(src.height() as usize)
            .saturating_mul(stride);
        if start < end && end <= dst_data.len() && end <= src_len {
            dst_data[start..end].copy_from_slice(&src_data[start..end]);
        }
    }
}

/// 线性 f32 RGBA 画面 → sRGB 8 位 RGBA：显示编码归 `geom23_render::presenter::encode_srgb`
/// （4096 级查表 + 按行带多线程，见该函数文档），本文件只把引擎的 `ImageBuffer` 包成 `FrameView`。
#[cfg(test)]
fn encode_srgb8(image: &ImageBuffer) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = encode_srgb8_into(image, &mut bytes);
    bytes
}

/// 同 [`encode_srgb8`]，但写入调用方复用缓冲（长度按帧尺寸重设、容量跨帧保留）。
#[cfg(test)]
fn encode_srgb8_into(image: &ImageBuffer, out: &mut Vec<u8>) -> Result<(), StudioError> {
    let view = FrameView {
        extent: Extent2D {
            width: image.width(),
            height: image.height(),
        },
        texels: image.data(),
    };
    encode_srgb_into(&view, EncodeDepth::Eight, out)
        .map_err(|error| StudioError::new(format!("编码 sRGB 失败：{error}")))
}

/// PNG 编码并落盘：编码与写入统一走 SDK `geom23_io::image_io::write_png`（无根 `SandboxFs`，不碰 `std::fs`）。
fn write_png(path: &Path, image: &ImageBuffer) -> Result<usize, StudioError> {
    let mut fs =
        SandboxFs::new("").map_err(|error| StudioError::new(format!("建文件系统失败：{error}")))?;
    geom23_io::image_io::write_png(&mut fs, &path.to_string_lossy(), image)
        .map_err(|error| StudioError::new(format!("写 {} 失败：{error}", path.display())))
}

/// 环境变量读无符号整数（没设 → `None`；设了不是整数 → 报错，不静默回退）。
fn env_u64(name: &str) -> Result<Option<u64>, StudioError> {
    match std::env::var(name) {
        Ok(text) => text
            .trim()
            .parse::<u64>()
            .map(Some)
            .map_err(|_| StudioError::new(format!("{name} 应是非负整数，实际 {text:?}"))),
        Err(_) => Ok(None),
    }
}

/// 环境变量读路径（没设或空串 → `None`）。
fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name)
        .ok()
        .filter(|text| !text.trim().is_empty())
        .map(|text| PathBuf::from(text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_image::transfer::linear_to_srgb;

    #[test]
    fn stage_frame_wraps_around_the_time_range() {
        // 120 帧 / 24 fps = 5 秒一圈：6.25 秒 = 1.25 圈 → 30 帧。
        let frame = stage_frame_at(6.25, 24.0, (0.0, 120.0));
        assert!((frame - 30.0).abs() < 1e-9, "frame = {frame}");
        // 静态画（范围为空）停在起点。
        assert_eq!(stage_frame_at(3.0, 24.0, (0.0, 0.0)), 0.0);
    }

    #[test]
    fn encode_srgb8_applies_the_transfer_function_once() {
        // 64×64 线性缓冲：全黑不透明（背景）。
        let image = geom23_scene2d::composite::blank(
            geom23_contracts::base::Extent2D {
                width: 4,
                height: 4,
            },
            geom23_contracts::base::Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        );
        let rgba = encode_srgb8(&image);
        assert_eq!(rgba.len(), 4 * 4 * 4);
        assert!(rgba.chunks_exact(4).all(|pixel| pixel == [0, 0, 0, 255]));
        // 线性 0.5 的灰经 sRGB 编码约 188（编码域），不是 128。
        let gray = linear_to_srgb(0.5);
        assert!((f64::from(gray) * 255.0).round() as u8 == 188);
    }

    #[test]
    fn perf_panel_constants_match_v2_names() {
        assert_eq!(perf::D2.name(), "D2");
        assert_eq!(perf::D3.name(), "D3");
        assert_eq!(UiLayer::Panel.name(), "Panel");
    }

    #[test]
    fn studio_requires_a_declared_canvas_before_boot() {
        let error = Studio::new("空壳")
            .boot(|_| UnusedApp)
            .expect_err("未声明画面应报错");
        assert!(error.message().contains(".canvas("), "{error}");
    }

    #[test]
    fn hotkeys_map_to_three_chains_and_three_renderers() {
        // 1/2/3 → CPU / Vulkan / GLES；Q/W/E → 内置视口 / 光栅化 / 光线追踪。
        assert_eq!(
            crate::renderer::Chain::from_vk(0x31),
            Some(crate::renderer::Chain::Cpu)
        );
        assert_eq!(
            crate::renderer::Chain::from_vk(0x32),
            Some(crate::renderer::Chain::Vulkan)
        );
        assert_eq!(
            crate::renderer::Chain::from_vk(0x33),
            Some(crate::renderer::Chain::Gles)
        );
        assert_eq!(
            choice_from_vk(0x51),
            Some(crate::renderer::Choice::Viewport)
        );
        assert_eq!(choice_from_vk(0x57), Some(crate::renderer::Choice::Raster));
        assert_eq!(
            choice_from_vk(0x45),
            Some(crate::renderer::Choice::Raytrace)
        );
        assert_eq!(choice_from_vk(0x52), None, "R 仍归复位机位");
    }

    /// 只用来触发「未声明画面」错误的壳（不会被调到 `frame`）。
    struct UnusedApp;

    impl App for UnusedApp {
        fn frame(&mut self, _frame: &mut Frame) -> Result<(), StudioError> {
            Ok(())
        }
    }
}
