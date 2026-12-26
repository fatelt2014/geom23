// 代码风格鸿蒙化
// USD 未涉及：光追渲染器会话只吃舞台 Model（几何 / 材质 / 灯），不读写 USD。
//! 光线追踪渲染器（CPU 链，迁自 V2 `03_product/renderer/raytrace`）：**渐进累积路径追踪**。
//!
//! # 与 V2 的对应
//!
//! V2 `geom23-raytrace` 的 CPU 链是「折取场景 → 按预算分批累积 → 解析 → 降噪 → 编码 → 上屏」，
//! GPU 内核已迁入 SDK `geom23_gpu`（含 `shader/raytrace/raytrace_v2.spv` 与 GLES 回退源码），
//! 但引擎侧 GPU 链尚未接原生执行体（Vulkan / GLES 仍按 CPU 基线兜底）。本模块把
//! CPU 链按 V3 契约落到 `geom23_soft::path` 上：
//!
//! | V2 文件 | V3 文件 | 说明 |
//! | --- | --- | --- |
//! | `render/raytrace_pass.rs` 场景折取 | `01_pack.rs` | `Model` → `TraceScene`（五通道材质 + 主光/附加光 + 平滑法线） |
//! | `render/cpu/00_dispatch.rs` 预算调度 | `02_accumulate.rs` | 按 [`parameter::CPU_BUDGET_MS`](crate::renderer::parameter::CPU_BUDGET_MS) 每帧叠 ≥1 轮，相机一变清累积 |
//! | `render/raytrace/accum.rs` 累积缓冲 | `02_accumulate.rs` | `sums`（w×h×4 f32 和）+ 轮数 + `#rays/#covered` 诊断 |
//! | `render/cpu/04_resolve.rs` 解析 | `03_resolve.rs` | `sums / rounds` → `ColorTarget` → `ImageBuffer` |
//! | `render/cpu/05_denoise.rs` 降噪 | `04_denoise.rs` | 独立后处理 `geom23_soft::denoise`（RGB，alpha 保留） |
//! | `parameter.rs` 唯一参数表 | `../01_parameter.rs` | 全部默认值 / 范围 / 分组集中一处，中文注释 |
//! | `render/gpu/*`、`shaders/*` | SDK `geom23_gpu` + `../10_gpu/01_scene.rs` | 内核 / SPIR-V 已迁入 SDK；引擎 GPU 执行体接线待做（已记协作看板） |

#[path = "02_accumulate.rs"]
pub mod accumulate;
#[path = "04_denoise.rs"]
pub mod denoise;
#[path = "01_pack.rs"]
pub mod pack;
#[path = "03_resolve.rs"]
pub mod resolve;

use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_image::buffer::ImageBuffer;
use geom23_soft::accumulate::Accumulator;
use geom23_soft::path::TraceScene;

use crate::error::StudioError;
use crate::renderer::parameter::Params;
use crate::renderer::texture::TextureBank;
use crate::renderer::{RenderView, StepTime, ViewKey};

use accumulate::run_budgeted;

pub use pack::{
    compile_scene, compile_scene_with_bvh, compile_scene_with_bvh_and_sampler, update_rigid_scene,
    RigidAcceleration, AMBIENT, BACKGROUND, LIGHT_GAIN,
};

/// 光追 CPU 渲染器会话：场景包 + 纹理采样器 + 渐进累积器 + 参数 + 逐帧增量输出缓冲。
pub struct RaytraceCpu {
    scene: TraceScene,
    textures: TextureBank,
    accumulator: Accumulator,
    params: Params,
    last_key: Option<ViewKey>,
    /// 增量输出缓冲（线性 f32 RGBA，`w × h × 4`）：分片追到哪些行只更新哪些行。
    stream_texels: Vec<f32>,
    /// 增量输出缓冲对应画幅（`None` = 尚未按当前画幅铺设背景色）。
    stream_extent: Option<Extent2D>,
    /// 最近一帧分片追到 / 改写的行范围（原地写回时供面板增量刷新底图）。
    last_dirty_rows: Vec<std::ops::Range<u32>>,
}

impl RaytraceCpu {
    /// 建会话：折取舞台场景（网格三角化 + 材质 + 灯）并按材质表解码 `base_color_map` 贴图。
    pub fn new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError> {
        let textures = TextureBank::from_model(model)?;
        let scene = compile_scene_with_bvh_and_sampler(
            model,
            crate::renderer::parameter::bvh_opts(),
            Some(&textures),
        )?;
        Ok(Self {
            scene,
            textures,
            accumulator: Accumulator::new(),
            params,
            last_key: None,
            stream_texels: Vec::new(),
            stream_extent: None,
            last_dirty_rows: Vec::new(),
        })
    }

    /// 直接吃编好的场景包（无贴图采样器）。
    #[must_use]
    pub fn from_scene(scene: TraceScene, params: Params) -> Self {
        Self {
            scene,
            textures: TextureBank::empty(),
            accumulator: Accumulator::new(),
            params,
            last_key: None,
            stream_texels: Vec::new(),
            stream_extent: None,
            last_dirty_rows: Vec::new(),
        }
    }

    /// 换舞台模型（动画逐帧）：拓扑/材质未变时原地刚体更新（顶点、法线、包围盒、BVH refit），
    /// 否则全量重编译；无论哪种都清空累积与增量画布标记（动画帧必须重新收敛）。
    pub fn update_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError> {
        let rigid = update_rigid_scene(&mut self.scene, model, RigidAcceleration::Full)?;
        if !rigid {
            let scene = compile_scene_with_bvh_and_sampler(
                model,
                crate::renderer::parameter::bvh_opts(),
                Some(&self.textures),
            )?;
            self.scene = scene;
        }
        self.reset();
        Ok(())
    }

    /// 按画幅把增量输出缓冲铺成场景背景色（画幅变了才重建；返回是否刚重建）。
    fn prepare_stream(&mut self, extent: Extent2D) -> bool {
        if self.stream_extent == Some(extent) && !self.stream_texels.is_empty() {
            return false;
        }
        let texels = extent.width as usize * extent.height as usize * 4;
        self.stream_texels.clear();
        self.stream_texels.resize(texels, 0.0);
        let pixel = self.background_pixel();
        for dst in self.stream_texels.chunks_exact_mut(4) {
            dst.copy_from_slice(&pixel);
        }
        self.stream_extent = Some(extent);
        true
    }

    fn background_pixel(&self) -> [f32; 4] {
        let background = self.scene.lighting().background;
        [
            background.r as f32,
            background.g as f32,
            background.b as f32,
            1.0,
        ]
    }

    /// 纹理采样器（已解码的 `base_color_map` 贴图表）。
    #[must_use]
    pub fn textures(&self) -> &TextureBank {
        &self.textures
    }

    /// 场景包（灯具 / 表面，光栅化链复用）。
    #[must_use]
    pub fn scene(&self) -> &TraceScene {
        &self.scene
    }

    /// 当前参数。
    #[must_use]
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// 累积器（读数：轮数 / 射线 / 覆盖像素）。
    #[must_use]
    pub fn accumulator(&self) -> &Accumulator {
        &self.accumulator
    }

    /// 最近一帧分片更新到的行范围（原地写回时给调用方增量刷新面板底图用）。
    #[must_use]
    pub fn last_dirty_rows(&self) -> &[std::ops::Range<u32>] {
        &self.last_dirty_rows
    }

    /// 推进一帧：按预算分片推进累积 → 只解析刚追到的行 → 出渐进图。
    ///
    /// 每帧只做预算内的行片（默认 ~2 ms），返回的图是当前累积均值（未追到的行填背景色）；
    /// 已到目标轮数（或本次没有可推进的片）时新图为 `None`（调用方复用上一帧）。
    pub fn step(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
    ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError> {
        self.step_with_target(view, extent, interactive, budget_ms, None)
    }

    /// 同 [`step`](Self::step)，但可临时指定本次目标轮数（`Some(rounds)`，离屏出图 / 单测用；
    /// 不改参数表）。
    pub fn step_with_target(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
        target_rounds: Option<u32>,
    ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError> {
        let (image, _written, steps) =
            self.step_internal(view, extent, interactive, budget_ms, target_rounds, None)?;
        Ok((image, steps))
    }

    /// 同 [`step_with_target`](Self::step_with_target)，但可把增量结果**原地**写进调用方持有的
    /// 全画幅画布（`canvas` 已有同画幅缓冲时只写刚追到的行，不整帧分配 / 拷贝 9 MB）。
    ///
    /// 返回 `(新图, 是否原地写了 canvas, 步骤耗时)`：原地写入时新图为 `None`、第二项为 `true`；
    /// 画幅不匹配 / 画布为空 / 预览缩小画幅时退回普通出图（新图 `Some`、第二项 `false`）。
    pub fn step_with_target_into(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
        target_rounds: Option<u32>,
        canvas: &mut Option<ImageBuffer>,
    ) -> Result<(Option<ImageBuffer>, bool, Vec<StepTime>), StudioError> {
        self.step_internal(
            view,
            extent,
            interactive,
            budget_ms,
            target_rounds,
            Some(canvas),
        )
    }

    fn step_internal(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
        target_rounds: Option<u32>,
        canvas: Option<&mut Option<ImageBuffer>>,
    ) -> Result<(Option<ImageBuffer>, bool, Vec<StepTime>), StudioError> {
        let mut steps: Vec<StepTime> = Vec::new();
        self.last_dirty_rows.clear();
        let view_changed = self.last_key != Some(view.key);
        if view_changed {
            self.accumulator.reset();
            self.last_key = Some(view.key);
            self.stream_extent = None;
        }
        let stream_reset = self.prepare_stream(extent);
        let outcome = run_budgeted(
            &mut self.accumulator,
            &self.scene,
            &view.camera,
            extent,
            &self.params,
            interactive,
            budget_ms,
            target_rounds,
            view_changed,
            Some(&self.textures),
            &mut steps,
        )?;
        if outcome.slices == 0 {
            return Ok((None, false, steps));
        }
        self.last_dirty_rows.clone_from(&outcome.dirty);
        let started = Instant::now();
        let width = extent.width as usize;
        for rows in &outcome.dirty {
            let resolved = self
                .accumulator
                .resolve_rows(rows.clone())
                .map_err(|error| StudioError::new(format!("光追渲染器：解析失败：{error}")))?;
            let start = rows.start as usize * width * 4;
            let end = rows.end as usize * width * 4;
            if end > self.stream_texels.len() || resolved.len() != end.saturating_sub(start) {
                return Err(StudioError::new("光追渲染器：解析行范围与输出缓冲不符"));
            }
            self.stream_texels[start..end].copy_from_slice(&resolved);
        }
        // 降噪器不是直通且本轮刚好追满时，在整幅流式缓冲上做一次独立后处理。
        if self.params.denoiser != crate::renderer::parameter::DEFAULT_DENOISER
            && outcome.rounds_done > 0
        {
            let mut target = geom23_soft::color::ColorTarget::from_extent(extent)
                .map_err(|error| StudioError::new(format!("光追渲染器：降噪缓冲失败：{error}")))?;
            target.texels_mut().copy_from_slice(&self.stream_texels);
            denoise::apply(&mut target, self.params.denoiser, &mut steps)?;
            self.stream_texels.copy_from_slice(target.texels());
        }
        // 原地写回：画布已是同画幅时只把受影响的行拷贝进已有 `ImageBuffer`（无整帧分配 / 拷贝）。
        let mut wrote_canvas = false;
        if let Some(slot) = canvas {
            let matches = slot
                .as_ref()
                .is_some_and(|buf| buf.width() == extent.width && buf.height() == extent.height);
            if matches {
                let buf = slot.as_mut().expect("上面刚检查 Some");
                let data = buf.data_mut();
                if stream_reset {
                    let pixel = self.background_pixel();
                    for dst in data.chunks_exact_mut(4) {
                        dst.copy_from_slice(&pixel);
                    }
                }
                for rows in &outcome.dirty {
                    let start = rows.start as usize * width * 4;
                    let end = rows.end as usize * width * 4;
                    if end <= data.len() && end <= self.stream_texels.len() {
                        data[start..end].copy_from_slice(&self.stream_texels[start..end]);
                    }
                }
                wrote_canvas = true;
            }
        }
        let image = if wrote_canvas {
            None
        } else {
            Some(crate::renderer::image_from_texels(
                extent,
                &self.stream_texels,
                "光追渲染器",
            )?)
        };
        steps.push(StepTime {
            name: "光追 03 解析",
            ms: started.elapsed().as_secs_f64() * 1e3,
        });
        Ok((image, wrote_canvas, steps))
    }

    /// 清空累积（强制从头开始；换台 / 手动重渲用）。
    pub fn reset(&mut self) {
        self.accumulator.reset();
        self.last_key = None;
        self.stream_extent = None;
        self.last_dirty_rows.clear();
    }
}
