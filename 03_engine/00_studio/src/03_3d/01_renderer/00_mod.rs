// 代码风格鸿蒙化
// USD 未涉及：渲染器端口（场景输入由舞台 Model 折算，本模块不读写 USD）。
//! 渲染器模块（迁自 V2 `03_product/renderer`：`viewport` / `raster` / `raytrace` / `shelf`）——
//! 引擎侧的三维出图后端与统一调度入口 [`Renderer`]。
//!
//! # 落地口径（V3 契约优先）
//!
//! | V2 产品 | V2 依赖 | V3 落点 | 状态 |
//! | --- | --- | --- | --- |
//! | `raytrace/`（`geom23-raytrace`：CPU 分带累积 + Vulkan / GLES 内核） | V2 `geom23-renderer` / `geom23-gpu` / `geom23-usd` | [`raytrace`]：`geom23_soft::path` 渐进累积 + [`parameter`] 参数表 | **CPU 链已接通**；Vulkan / GLES 光追 compute 执行体未接，两条 GPU 链按 CPU 基线兜底并如实标注 |
//! | `raster/`（`geom23-raster`：CPU 软光栅直接光 + 天空 + GPU） | V2 `geom23-renderer::soft` | [`raster`]：`geom23_soft::shaded::pixel_shaded` CPU 链；`gpu_exec`：`geom23_gpu` 原生场景管线（Vulkan / GLES） | **三链已接通**：CPU 软光栅；Vulkan / GLES 走 `geom23_gpu` 原生离屏场景管线，失败回落 CPU 并标注 |
//! | `viewport/`（`geom23-viewport`：内置视口 + GPU 交换链） | V2 `geom23-renderer::Plan/Painted` + `geom23-gpu` | [`viewport`]：CPU 链直接光视口；`gpu_exec`：`geom23_gpu` 原生场景管线 | **三链已接通**：CPU 视口；Vulkan / GLES 走 `geom23_gpu` 原生离屏场景管线（编辑器叠加仍由引擎软件层负责） |
//! | `shelf/`（`geom23-pipeline`：`Scheduler` / `StageRenderer` / `Choice` / `Shell`） | V2 `geom23-3d` / `geom23-runtime` | 本文件 [`Choice`] + [`Chain`] + [`Renderer`]；帧调度归引擎 `FrameDriver`，壳归 `Studio` | **已接通**（`.renderer(..)` / `.chain(..)` 声明 + 运行时 `1/2/3` 切链、`Q/W/E` 切渲染器 + `GEOM23_RENDERER` / `GEOM23_CHAIN`） |
//!
//! # 边界（删除测试 / 依赖口径）
//!
//! 本模块只依赖 `01_geom23` SDK（`geom23_contracts` / `geom23_soft` / `geom23_image` / `geom23_mesh`）与
//! 本 crate 的舞台声明类型；不碰窗口、UI 与 USD 导出。可调参数全部集中在 [`parameter`]；
//! 抗锯齿全部可调参数集中在 [`antialias`]（`02_antialias.rs`，支持改常量或环境变量覆盖）。
//!
//! # 文件结构（`00_mod` 之后按编号分层，模块名保持不变）
//!
//! | 文件 / 目录 | 内容 |
//! | --- | --- |
//! | `01_parameter.rs` | 参数表 |
//! | `02_antialias.rs` | 抗锯齿配置表（引擎唯一入口） |
//! | `03_texture.rs` | `TextureBank` 材质贴图登记 |
//! | `04_rows.rs` | D3 面板「渲染器」小节 |
//! | `05_raytrace/` | 光线追踪 CPU 链 |
//! | `06_raster/` | 光栅化 CPU 链 |
//! | `07_viewport/` | 内置视口 CPU 链 |
//! | `08_chain/` | 执行链档位与步骤前缀 |
//! | `10_gpu/` | GPU 执行体：[`gpu::GpuScene`]（`Model` + `RenderView` → `geom23_gpu::scene` 的网格 / 实例 / 灯表）+ `gpu_exec::GpuExecutor`（Vulkan / GLES 离屏提交、2×2 全通道材质图集上传、读回解码为线性帧） |
//!
//! # 帧循环怎么用它（`03_3d/00_stage::StageRuntime::step_render` → `01_common/02_studio.rs` `Runtime3d`）
//!
//! ```text
//! 每帧：Renderer::step(&view, interactive, budget_ms)
//!   光追：按预算累积 ≥1 轮（相机 / 画幅变了自动清累积）→ 解析 → 降噪 → 出图
//!   光栅：视图键变了就 清屏 → 着色 → 光栅化 → 落图（没变复用上一帧）
//! ```

#[path = "02_antialias.rs"]
pub mod antialias;
#[path = "08_chain/00_mod.rs"]
pub mod chain;
#[path = "09_aa/00_mod.rs"]
pub mod aa;
#[path = "10_gpu/01_scene.rs"]
pub mod gpu;
#[path = "10_gpu/02_exec.rs"]
pub(crate) mod gpu_exec;
#[path = "01_parameter.rs"]
pub mod parameter;
#[path = "06_raster/00_mod.rs"]
pub mod raster;
#[path = "05_raytrace/00_mod.rs"]
pub mod raytrace;
#[path = "04_rows.rs"]
pub mod rows;
#[path = "03_texture.rs"]
pub mod texture;
#[path = "07_viewport/00_mod.rs"]
pub mod viewport;

use geom23_contracts::base::Extent2D;
use geom23_image::buffer::ImageBuffer;
use geom23_soft::color::ColorTarget;
use geom23_soft::path::PinholeCamera;

use crate::error::StudioError;
use crate::perf::Row;

/// 颜色目标（线性非预乘 RGBA `f32`）→ `ImageBuffer`：三渲染器共用的唯一转换入口。
///
/// `context` 是报错前缀（「光栅渲染器」「光追渲染器」「内置视口」）；尺寸 / 数据非法时转 [`StudioError`]。
pub(crate) fn color_target_to_image(
    target: &ColorTarget,
    context: &str,
) -> Result<ImageBuffer, StudioError> {
    image_from_texels(target.extent(), target.texels(), context)
}

/// 已有 RGBA `f32` 像素缓冲（`w × h × 4`）→ `ImageBuffer`：`ColorTarget` 与流式缓冲共用。
pub(crate) fn image_from_texels(
    extent: Extent2D,
    texels: &[f32],
    context: &str,
) -> Result<ImageBuffer, StudioError> {
    ImageBuffer::from_texels(extent, 4, texels)
        .map_err(|error| StudioError::new(format!("{context}：渲染缓冲转图像失败：{error}")))
}

pub use aa::policy::AaPlan;
pub use antialias::{AaLevel, AaTech, AntialiasConfig, AntialiasMode};
pub use chain::Chain;
pub use parameter::Params;
pub use raster::RasterCpu;
pub use raytrace::RaytraceCpu;
pub use viewport::ViewportCpu;

/// 渲染器档位（迁自 V2 `geom23-pipeline::config::Choice`：`Viewport / Raster / Raytrace`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// 内置视口（CPU 链：直接光视口；Vulkan / GLES 链：`geom23_gpu` 原生场景管线）。
    Viewport,
    /// 光栅化（**三维案例默认档**；CPU 链软光栅，Vulkan / GLES 链 `geom23_gpu` 原生场景光栅）。
    #[default]
    Raster,
    /// 光线追踪（CPU 渐进累积路径追踪；Vulkan / GLES 链暂按 CPU 基线兜底并如实标注）。
    Raytrace,
}

impl Choice {
    /// 面板 / 终端用的中文档位名。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Viewport => "内置视口",
            Self::Raster => "光栅化",
            Self::Raytrace => "光线追踪",
        }
    }

    /// 渲染器本身的执行体文案（不含执行链名；链名由 [`Chain::line`] 拼在前面）。
    #[must_use]
    pub const fn reasoner_line(self) -> &'static str {
        match self {
            Self::Viewport => {
                "内置视口（CPU 链：直接光视口；Vulkan / GLES 链：geom23_gpu 场景管线）"
            }
            Self::Raster => {
                "光栅化（CPU 链：软光栅逐像素 + 贴图 + 阴影 + 光晕；Vulkan / GLES 链：geom23_gpu 场景管线）"
            }
            Self::Raytrace => "渐进路径追踪（geom23_soft::path 多弹射 + 多方向光 + 随机透明）",
        }
    }

    /// CPU 执行链上的「执行链」文案（兼容旧调用；等价 `Chain::Cpu.line(self)`）。
    #[must_use]
    pub fn chain_line(self) -> String {
        Chain::Cpu.line(self)
    }

    /// 从字符串解析档位（不区分大小写；中文别名也收）：`raytrace/光追/路径追踪`、`raster/光栅`、`viewport/视口`。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "raytrace" | "ray" | "pt" | "光追" | "光线追踪" | "路径追踪" => {
                Some(Self::Raytrace)
            }
            "raster" | "光栅" | "光栅化" => Some(Self::Raster),
            "viewport" | "视口" | "内置视口" => Some(Self::Viewport),
            _ => None,
        }
    }
}

/// 视图键：画幅 + 相机（位置 / 前向 / 上向 / 视场角，按位比较）；变了就清累积 / 重画一帧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewKey {
    /// 逻辑画幅（像素）。
    pub extent: (u32, u32),
    /// 相机位置（`f64` 位模式）。
    pub origin: [u64; 3],
    /// 相机前向（`f64` 位模式）。
    pub forward: [u64; 3],
    /// 相机上向（`f64` 位模式）。
    pub up: [u64; 3],
    /// 水平视场角（`f64` 位模式）。
    pub fov: u64,
}

impl ViewKey {
    /// 由画幅与针孔相机构造视图键。
    #[must_use]
    pub fn new(extent: Extent2D, camera: &PinholeCamera) -> Self {
        Self {
            extent: (extent.width, extent.height),
            origin: [
                camera.origin.x.to_bits(),
                camera.origin.y.to_bits(),
                camera.origin.z.to_bits(),
            ],
            forward: [
                camera.forward.x.to_bits(),
                camera.forward.y.to_bits(),
                camera.forward.z.to_bits(),
            ],
            up: [
                camera.up.x.to_bits(),
                camera.up.y.to_bits(),
                camera.up.z.to_bits(),
            ],
            fov: camera.horizontal_fov_deg.to_bits(),
        }
    }
}

/// 一帧的视图：逻辑画幅 + 相机 + 预计算的视图键。
#[derive(Clone, Copy, Debug)]
pub struct RenderView {
    /// 逻辑画幅（客户区逻辑尺寸，像素）。
    pub extent: Extent2D,
    /// 针孔相机（`geom23_soft::path::PinholeCamera`，光追与光栅共用）。
    pub camera: PinholeCamera,
    /// 视图键（相机 / 画幅变了就清累积）。
    pub key: ViewKey,
}

impl RenderView {
    /// 由画幅与相机构造视图。
    #[must_use]
    pub fn new(extent: Extent2D, camera: PinholeCamera) -> Self {
        Self {
            extent,
            camera,
            key: ViewKey::new(extent, &camera),
        }
    }
}

/// 渲染器一个步骤的耗时（交 `step_log` / 3D 面板「渲染步骤」行）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepTime {
    /// 步骤名（带序号前缀，如「光追 02 累积」）。
    pub name: &'static str,
    /// 本次耗时（毫秒）。
    pub ms: f64,
}

/// 渲染器诊断读数（3D 性能面板「渲染器」小节的数据源）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderStats {
    /// 档位。
    pub choice: Choice,
    /// 执行链档位（CPU / Vulkan / GLES）。
    pub chain: Chain,
    /// 本帧实际执行后端文案（面板「链上后端」行）：原生 GPU / CPU 基线 / 失败后的 CPU 兜底。
    pub backend: &'static str,
    /// 本帧实际累积 / 光栅化的画幅（交互预览时是缩小后的画幅）。
    pub extent: (u32, u32),
    /// 本帧是不是交互预览（缩小画幅 + 单样本）。
    pub preview: bool,
    /// 已完成轮数（光追累积轮数 / 光栅恒 1）。
    pub rounds: u32,
    /// 目标轮数。
    pub target_rounds: u32,
    /// 每轮每像素样本数（静止 `spp`；光栅恒 1）。
    pub spp: u32,
    /// 累计样本数（每像素，全程累加）。
    pub samples_total: u64,
    /// 累计射线（估算上界）。
    pub rays: u64,
    /// 覆盖像素（光追 = 最近一轮命中几何的像素；光栅 = 深度目标写过的像素）。
    pub covered: u64,
    /// 场景三角形总数（光栅档）。
    pub triangles: u64,
    /// 真正提交光栅化的三角形数（光栅档）。
    pub triangles_drawn: u64,
    /// 写进颜色目标的片元数（光栅档）。
    pub fragments: u64,
    /// 已到目标轮数 / 光栅单帧完成。
    pub converged: bool,
    /// 最近一轮耗时（毫秒）。
    pub last_round_ms: f64,
    /// 本帧渲染耗时（毫秒，各步骤之和）。
    pub last_frame_ms: f64,
    /// 降噪器名。
    pub denoiser: &'static str,
    /// 弹射上限（光追档）。
    pub bounces: u32,
    /// 轮盘赌起点（光追档）。
    pub rr_start: u32,
    /// 每帧累积预算（毫秒）。
    pub budget_ms: f64,
}

/// 一步 `Renderer::step` 的结果。
pub struct RenderUpdate {
    /// 是否出了新图（`false` 时调用方复用上一帧）。
    pub changed: bool,
    /// 新图（线性非预乘 RGBA `f32`；画幅见 [`RenderStats::extent`]）。
    pub image: Option<ImageBuffer>,
    /// 各步骤耗时。
    pub steps: Vec<StepTime>,
    /// 本步之后的诊断读数。
    pub stats: RenderStats,
    /// 这一帧是否够格落 `.shot(..)`（全画幅且累计样本达标 / 光栅已出图）。
    pub shot_ready: bool,
    /// 原地写回画布时本帧改写到画布的行范围（其他帧为空；供面板增量刷新底图）。
    pub dirty_rows: Vec<std::ops::Range<u32>>,
}

/// 渲染器后端会话（三台渲染器各有独立会话；执行链由 [`Renderer::chain`] 标注并给步骤名加前缀）。
enum Backend {
    /// 光追 CPU 渐进累积。
    Raytrace(RaytraceCpu),
    /// 光栅 CPU 软光栅。
    Raster(RasterCpu),
    /// 内置视口直接光视口。
    Viewport(ViewportCpu),
    /// 原生 GPU 执行体（Vulkan / GLES × 内置视口 / 光栅化）。
    Gpu(gpu_exec::GpuExecutor),
}

/// 渲染器统一入口（V2 `shelf::StageRenderer` 的 V3 版）：**按「渲染器 × 执行链」建后端、每帧推进、回诊断读数**。
pub struct Renderer {
    choice: Choice,
    chain: Chain,
    backend: Backend,
    /// 当前链上后端文案（原生 / 兜底；面板「链上后端」与 `chain_line` 共用）。
    backend_note: &'static str,
    params: Params,
    stats: RenderStats,
}

impl Renderer {
    /// 建渲染器会话（CPU 执行链）：折取舞台场景（`Model`）并初始化诊断读数。
    pub fn new(
        model: &crate::stage::Model,
        choice: Choice,
        params: Params,
    ) -> Result<Self, StudioError> {
        Self::with_chain(model, choice, Chain::Cpu, params)
    }

    /// 建渲染器会话：**渲染器 × 执行链** 的全部 9 种组合都可建。
    ///
    /// - `CPU` 链：`geom23_soft` CPU 基线（三台渲染器）；
    /// - `Vulkan` / `GLES` × 内置视口 / 光栅化：`geom23_gpu` 原生 GPU 场景管线（离屏提交 + 读回）；
    ///   链路初始化 / 执行失败时自动回落 CPU 基线，并在面板与日志如实标注；
    /// - `Vulkan` / `GLES` × 光线追踪：光追 GPU compute 执行体尚未接入，按 CPU 渐进累积兜底并如实标注。
    pub fn with_chain(
        model: &crate::stage::Model,
        choice: Choice,
        chain: Chain,
        params: Params,
    ) -> Result<Self, StudioError> {
        let target_rounds = params
            .target_rounds
            .clamp(parameter::TARGET_ROUNDS_MIN, parameter::TARGET_ROUNDS_MAX)
            .max(1);
        let gpu_choice = !matches!(chain, Chain::Cpu) && !matches!(choice, Choice::Raytrace);
        let (backend, backend_note) = if gpu_choice {
            let note = match chain {
                Chain::Gles => "geom23_gpu GLES 原生（ES 3.0 场景管线）",
                _ => "geom23_gpu Vulkan 原生（SPIR-V 场景管线）",
            };
            (
                Backend::Gpu(gpu_exec::GpuExecutor::new(chain, choice, model)),
                note,
            )
        } else {
            let note = if matches!(chain, Chain::Cpu) {
                "geom23_soft CPU 基线（原生）"
            } else {
                "CPU 兜底（光追原生 GPU compute 执行体未接，按 geom23_soft 基线执行）"
            };
            (Self::cpu_backend(model, choice, params)?, note)
        };
        let stats = RenderStats {
            choice,
            chain,
            backend: backend_note,
            extent: (0, 0),
            preview: false,
            rounds: 0,
            target_rounds,
            spp: params.spp,
            samples_total: 0,
            rays: 0,
            covered: 0,
            triangles: 0,
            triangles_drawn: 0,
            fragments: 0,
            converged: false,
            last_round_ms: 0.0,
            last_frame_ms: 0.0,
            denoiser: params.denoiser,
            bounces: params.bounces,
            rr_start: params.rr_start,
            budget_ms: f64::from(parameter::CPU_BUDGET_MS),
        };
        Ok(Self {
            choice,
            chain,
            backend,
            backend_note,
            params,
            stats,
        })
    }

    /// 建 CPU 基线后端（`geom23_soft`：三台渲染器各自的 CPU 会话）。
    fn cpu_backend(
        model: &crate::stage::Model,
        choice: Choice,
        params: Params,
    ) -> Result<Backend, StudioError> {
        Ok(match choice {
            Choice::Viewport => Backend::Viewport(ViewportCpu::new(model, params)?),
            Choice::Raytrace => Backend::Raytrace(RaytraceCpu::new(model, params)?),
            Choice::Raster => Backend::Raster(RasterCpu::new(model, params)?),
        })
    }

    /// 换舞台模型（动画逐帧 / 场景重建）：按当前「渲染器 × 执行链」与参数重建后端会话（累积 / 缓存清零）。
    ///
    /// 光栅动画帧即使只改变实例变换，也仍走这里的后端失效与视图/TAA 清缓存；逐面静态属性的复用由
    /// `raytrace::pack` 内的模型几何缓存完成，调用方不需要区分“几何重建”和“实例变换”。
    pub fn set_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError> {
        match &mut self.backend {
            Backend::Raster(raster) => {
                // 动画刚体帧优先原地更新几何；无有限距离物理灯时只并行写顶点/法线，
                // 不重建世界 BVH（方向光阴影由光栅光空间网格处理，脏 BVH 自动线性兜底）；
                // 有面光/点光等需要有限 tmax 阴影时走完整包围盒+阴影边+refit。
                // 拓扑/材质变化或数量不一致时返回 false，退回全量折取。
                let has_finite_light = model.lights().iter().any(|light| {
                    !matches!(
                        light.kind(),
                        crate::stage::LightKind::Distant | crate::stage::LightKind::Dome
                    )
                });
                let acceleration = if has_finite_light {
                    crate::renderer::raytrace::RigidAcceleration::Full
                } else {
                    crate::renderer::raytrace::RigidAcceleration::VerticesOnly
                };
                let rigid = crate::renderer::raytrace::update_rigid_scene(
                    raster.scene_mut(),
                    model,
                    acceleration,
                )?;
                if rigid {
                    // 几何变了必须让视图缓存与 TAA 历史失效，否则光栅步会误判“画面未变”。
                    raster.invalidate_frame_cache();
                    Ok(())
                } else {
                    raster.update_model(model)
                }
            }
            Backend::Raytrace(raytrace) => raytrace.update_model(model),
            Backend::Gpu(executor) => {
                executor.update_model(model);
                Ok(())
            }
            Backend::Viewport(_) => {
                let rebuilt = Self::with_chain(model, self.choice, self.chain, self.params)?;
                *self = rebuilt;
                Ok(())
            }
        }
    }

    /// 换「渲染器 × 执行链」：按当前参数重建后端会话（累积 / 缓存清零）。
    pub fn switch(
        &mut self,
        model: &crate::stage::Model,
        choice: Choice,
        chain: Chain,
    ) -> Result<(), StudioError> {
        let rebuilt = Self::with_chain(model, choice, chain, self.params)?;
        *self = rebuilt;
        Ok(())
    }

    /// 档位。
    #[must_use]
    pub const fn choice(&self) -> Choice {
        self.choice
    }

    /// 执行链档位。
    #[must_use]
    pub const fn chain(&self) -> Chain {
        self.chain
    }

    /// 3D 性能面板「执行链」行的完整文案（链名 + 渲染器 + 实际后端说明）。
    #[must_use]
    pub fn chain_line(&self) -> String {
        format!(
            "{} ｜ {} ｜ {}",
            self.chain.name(),
            self.choice.reasoner_line(),
            self.backend_note
        )
    }

    /// 当前参数。
    #[must_use]
    pub const fn params(&self) -> &Params {
        &self.params
    }

    /// 换参数（会清累积 / 清上一帧缓存，下一帧按新参数重出）。
    pub fn set_params(&mut self, params: Params) {
        self.params = params;
        self.stats.target_rounds = params
            .target_rounds
            .clamp(parameter::TARGET_ROUNDS_MIN, parameter::TARGET_ROUNDS_MAX)
            .max(1);
        self.stats.spp = params.spp;
        self.stats.denoiser = params.denoiser;
        self.stats.bounces = params.bounces;
        self.stats.rr_start = params.rr_start;
        self.reset();
    }

    /// 最近一次 `step` 之后的诊断读数。
    #[must_use]
    pub const fn stats(&self) -> &RenderStats {
        &self.stats
    }

    /// 清缓存 / 清累积（强制下一帧从头开始）。
    pub fn reset(&mut self) {
        match &mut self.backend {
            Backend::Raytrace(raytrace) => raytrace.reset(),
            Backend::Raster(raster) => raster.reset(),
            Backend::Viewport(viewport) => viewport.reset(),
            Backend::Gpu(executor) => executor.reset(),
        }
        self.stats.rounds = 0;
        self.stats.samples_total = 0;
        self.stats.rays = 0;
        self.stats.covered = 0;
        self.stats.converged = false;
    }

    /// 3D 性能面板「渲染器」小节的行（由当前诊断读数生成）。
    #[must_use]
    pub fn panel_rows(&self) -> Vec<Row> {
        rows::panel_rows(&self.stats)
    }

    /// 推进一帧。
    ///
    /// - `interactive = true`（相机在动 / 按住拖动）：光追档换缩小预览画幅 + 单样本，求跟手；
    /// - `budget_ms`：光追档本帧累积时间预算（至少 1 轮）；光栅档单帧一次画完，不看预算。
    pub fn step(
        &mut self,
        view: &RenderView,
        interactive: bool,
        budget_ms: f64,
    ) -> Result<RenderUpdate, StudioError> {
        self.step_impl(view, interactive, budget_ms, None, None)
    }

    /// 同 [`step`](Self::step)，但把渲染结果原地写进调用方持有的画布（`canvas`）：光追全画幅
    /// 分片累积时只写受影响的行，避免每帧整帧分配 / 拷贝；非光追或预览缩小画幅退回普通出图
    /// （`update.image = Some(..)`，由调用方替换画布）。
    pub fn step_into(
        &mut self,
        view: &RenderView,
        interactive: bool,
        budget_ms: f64,
        canvas: &mut Option<ImageBuffer>,
    ) -> Result<RenderUpdate, StudioError> {
        self.step_impl(view, interactive, budget_ms, None, Some(canvas))
    }

    /// 一次性跑到指定目标轮数（离屏出图 / 单测用）：不改参数表，诊断读数照常回填。
    ///
    /// 光追档按全画幅、无限预算跑到 `target_rounds` 轮（未到目标时在上面接着叠，已到就直接复用）；
    /// 光栅档忽略 `target_rounds`（单帧画完）。
    pub fn step_to(
        &mut self,
        view: &RenderView,
        target_rounds: u32,
    ) -> Result<RenderUpdate, StudioError> {
        self.step_impl(view, false, f64::INFINITY, Some(target_rounds), None)
    }

    /// `step` / `step_to` 的公共实现：`target_rounds_override` 只在本次调用顶替参数表里的目标轮数。
    fn step_impl(
        &mut self,
        view: &RenderView,
        interactive: bool,
        budget_ms: f64,
        target_rounds_override: Option<u32>,
        canvas: Option<&mut Option<ImageBuffer>>,
    ) -> Result<RenderUpdate, StudioError> {
        let params = self.params;
        self.stats.budget_ms = budget_ms;
        // 原生 GPU 执行体（Vulkan / GLES × 内置视口 / 光栅化）：失败则本帧回落 CPU 并改后端文案。
        if let Backend::Gpu(executor) = &mut self.backend {
            match executor.step(view, view.extent) {
                Ok((image, mut steps, triangles, covered, round_ms)) => {
                    let produced = image.is_some();
                    self.backend_note = executor.backend_note();
                    // 视图键未变（复用上一帧）时不覆盖诊断读数，面板保留最近一次真出图的读数。
                    if produced {
                        self.stats.extent = (view.extent.width, view.extent.height);
                        self.stats.preview = false;
                        self.stats.rounds = 1;
                        self.stats.target_rounds = 1;
                        self.stats.spp = 1;
                        self.stats.samples_total = 1;
                        self.stats.rays = 0;
                        // 真实覆盖像素（读回 ≠ 清屏色）；片元数按覆盖像素计（不再填 0 / 整幅）。
                        self.stats.covered = covered;
                        self.stats.triangles = triangles;
                        self.stats.triangles_drawn = triangles;
                        self.stats.fragments = covered;
                        self.stats.converged = true;
                        // 本轮耗时只计 GPU 提交 + 读回解码，不含图集烘焙 / 管线编译等一次性初始化。
                        self.stats.last_round_ms = round_ms;
                        self.stats.last_frame_ms = round_ms;
                    } else {
                        // 复用上一帧（静态视图）：本帧没有新渲染轮次，与 CPU 链复用帧口径一致记 0.0ms；
                        // 三角形 / 片元 / 覆盖像素保留最近一次真出图的读数。
                        self.stats.last_round_ms = 0.0;
                        self.stats.last_frame_ms = 0.0;
                    }
                    self.stats.chain = self.chain;
                    self.stats.backend = self.backend_note;
                    chain::prefix_steps(self.chain, &mut steps);
                    return Ok(RenderUpdate {
                        changed: produced,
                        image,
                        steps,
                        stats: self.stats,
                        shot_ready: produced,
                        dirty_rows: Vec::new(),
                    });
                }
                Err(error) => {
                    eprintln!(
                        "[renderer] {} 原生 GPU 执行失败，回落 CPU 基线：{error}",
                        self.chain.name()
                    );
                    let model = executor.model().clone();
                    self.backend = Self::cpu_backend(&model, self.choice, params)?;
                    self.backend_note = match self.chain {
                        Chain::Gles => {
                            "CPU 兜底（GLES 原生 GPU 初始化/执行失败，按 geom23_soft 基线执行）"
                        }
                        _ => "CPU 兜底（Vulkan 原生 GPU 初始化/执行失败，按 geom23_soft 基线执行）",
                    };
                    self.stats.backend = self.backend_note;
                }
            }
        }
        match &mut self.backend {
            Backend::Gpu(_) => unreachable!("GPU 后端已在上面分派；失败时已替换为 CPU 后端"),
            Backend::Raytrace(raytrace) => {
                let extent = render_extent(view.extent, interactive);
                let preview = extent != view.extent;
                let (image, canvas_written, mut steps) = match canvas {
                    Some(slot) => raytrace.step_with_target_into(
                        view,
                        extent,
                        interactive,
                        budget_ms,
                        target_rounds_override,
                        slot,
                    )?,
                    None => {
                        let (image, steps) = raytrace.step_with_target(
                            view,
                            extent,
                            interactive,
                            budget_ms,
                            target_rounds_override,
                        )?;
                        (image, false, steps)
                    }
                };
                let produced = image.is_some() || canvas_written;
                let accumulator = raytrace.accumulator();
                let rounds = accumulator.rounds();
                let target_rounds = target_rounds_override
                    .map(|rounds| rounds.max(1))
                    .unwrap_or(
                        params
                            .target_rounds
                            .clamp(parameter::TARGET_ROUNDS_MIN, parameter::TARGET_ROUNDS_MAX)
                            .max(1),
                    );
                let converged = rounds >= target_rounds;
                self.stats.extent = (extent.width, extent.height);
                self.stats.preview = preview;
                self.stats.rounds = rounds;
                self.stats.target_rounds = target_rounds;
                self.stats.spp = params.spp;
                self.stats.samples_total = accumulator.samples();
                self.stats.rays = accumulator.rays();
                self.stats.covered = accumulator.covered();
                self.stats.triangles = raytrace.scene().surfaces().len() as u64;
                self.stats.triangles_drawn = 0;
                self.stats.fragments = 0;
                self.stats.converged = converged;
                self.stats.last_round_ms = accumulator.last_round_ms();
                self.stats.last_frame_ms = steps.iter().map(|step| step.ms).sum();
                let full_resolution = extent == view.extent;
                let shot_ready = produced
                    && full_resolution
                    && (self.stats.samples_total >= u64::from(params.shot_samples) || converged);
                self.stats.chain = self.chain;
                self.stats.backend = self.backend_note;
                chain::prefix_steps(self.chain, &mut steps);
                let dirty_rows = if canvas_written {
                    raytrace.last_dirty_rows().to_vec()
                } else {
                    Vec::new()
                };
                Ok(RenderUpdate {
                    changed: produced,
                    image,
                    steps,
                    stats: self.stats,
                    shot_ready,
                    dirty_rows,
                })
            }
            Backend::Raster(raster) => {
                // 调用方画布（studio 的 `core.frame_canvas`）透传给光栅：画幅匹配时直接复用
                // 其像素内存，不再每帧分配并拷贝整幅 `ImageBuffer`。光栅写完后把槽位缓冲
                // `take` 为 `RenderUpdate.image`；studio 仍按 `image.is_some()` 判 fresh_viewport
                // 并把同一缓冲装回 `frame_canvas`，面板底图/上屏语义不变。
                let mut fallback_canvas: Option<ImageBuffer> = None;
                let (canvas_written, mut steps, image) = match canvas {
                    Some(slot) => {
                        let (written, steps) = raster.step_into_slot(view, view.extent, slot)?;
                        let image = if written { slot.take() } else { None };
                        (written, steps, image)
                    }
                    None => {
                        let (written, steps) =
                            raster.step_into_slot(view, view.extent, &mut fallback_canvas)?;
                        let image = if written {
                            fallback_canvas.take()
                        } else {
                            None
                        };
                        (written, steps, image)
                    }
                };
                let outcome = raster.outcome();
                let changed = image.is_some() || canvas_written;
                self.stats.extent = (view.extent.width, view.extent.height);
                self.stats.preview = false;
                self.stats.rounds = 1;
                self.stats.target_rounds = 1;
                self.stats.spp = 1;
                self.stats.samples_total = u64::from(image.is_some());
                self.stats.rays = 0;
                self.stats.covered = outcome.covered;
                self.stats.triangles = outcome.triangles;
                self.stats.triangles_drawn = outcome.drawn;
                self.stats.fragments = outcome.fragments;
                self.stats.converged = true;
                self.stats.last_round_ms = steps.iter().map(|step| step.ms).sum();
                self.stats.last_frame_ms = self.stats.last_round_ms;
                let shot_ready = image.is_some();
                self.stats.chain = self.chain;
                self.stats.backend = self.backend_note;
                chain::prefix_steps(self.chain, &mut steps);
                Ok(RenderUpdate {
                    changed,
                    image,
                    steps,
                    stats: self.stats,
                    shot_ready,
                    dirty_rows: Vec::new(),
                })
            }
            Backend::Viewport(viewport) => {
                let (image, mut steps) = viewport.step(view, view.extent)?;
                let outcome = viewport.outcome();
                self.stats.extent = (view.extent.width, view.extent.height);
                self.stats.preview = false;
                self.stats.rounds = 1;
                self.stats.target_rounds = 1;
                self.stats.spp = 1;
                self.stats.samples_total = u64::from(image.is_some());
                self.stats.rays = 0;
                self.stats.covered = outcome.covered;
                self.stats.triangles = outcome.triangles;
                self.stats.triangles_drawn = outcome.drawn;
                self.stats.fragments = outcome.fragments;
                self.stats.converged = true;
                self.stats.last_round_ms = steps.iter().map(|step| step.ms).sum();
                self.stats.last_frame_ms = self.stats.last_round_ms;
                let shot_ready = image.is_some();
                self.stats.chain = self.chain;
                self.stats.backend = self.backend_note;
                chain::prefix_steps(self.chain, &mut steps);
                Ok(RenderUpdate {
                    changed: image.is_some(),
                    image,
                    steps,
                    stats: self.stats,
                    shot_ready,
                    dirty_rows: Vec::new(),
                })
            }
        }
    }
}

/// 交互预览画幅：`interactive` 且 `PREVIEW_DIVISOR > 1` 时按倍数缩小（每维至少 1 像素）。
#[must_use]
pub fn render_extent(extent: Extent2D, interactive: bool) -> Extent2D {
    let divisor = if interactive {
        parameter::PREVIEW_DIVISOR.max(1)
    } else {
        1
    };
    Extent2D {
        width: (extent.width / divisor).max(1),
        height: (extent.height / divisor).max(1),
    }
}
