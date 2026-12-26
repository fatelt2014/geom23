// 代码风格鸿蒙化
// USD 未涉及：光栅化渲染器会话只吃舞台 Model，不读写 USD。
//! 光栅化渲染器（CPU 链，迁自 V2 `03_product/renderer/raster`）：**屏幕空间直接光栅化**。
//!
//! | V2 文件 | V3 文件 | 说明 |
//! | --- | --- | --- |
//! | `render/cpu/01_pack.rs` 折取场景 | 复用 `../05_raytrace/01_pack.rs` | 两台渲染器共用同一份 `TraceScene` 场景包（V2 共用 `job::Item`） |
//! | `render/cpu/02_sky.rs` 天空清屏 | 复用 SDK `shaded::vertex_shaded::clear` | 背景色铺底（穹顶灯已折进 `Lighting::background`）+ 深度清 `1.0` |
//! | `render/cpu/03_textures.rs` 贴图采样 | `../03_texture.rs` + SDK `shaded::pixel_shaded::draw` | `TextureBank` 按材质 × 槽登记全通道贴图；逐像素 `resolve_at` 采样基色 / 自发光 / 金属粗糙度 / 遮蔽 / 法线 / 清漆 / 不透明度 |
//! | `render/cpu/04_cull_frustum.rs` 视锥剔除 | SDK `shaded::pixel_shaded::draw` | 裁剪后屏幕包围盒与画幅不相交直接跳过 |
//! | `render/cpu/05_cull_occlusion.rs` 遮挡剔除 | SDK `shaded::pixel_shaded::draw` | 不透明近→远提交，包围盒深度预测试整块跳过（计入 `outcome.occluded`）；半透明不写深度 |
//! | `render/cpu/06_opaque.rs` 着色 | SDK `shaded::pixel_shaded::draw` | 逐像素 PBR 直接光（Lambert + 高光 + 清漆 + 自发光 + 环境项）+ 方向光阴影射线 + alpha 测试 + 近平面裁剪 |
//! | `render/cpu/07_glow.rs` / `08_bloom.rs` 光晕 | `05_bloom.rs` | 转发 SDK `geom23_soft::bloom::over`：`EmissiveMask` 自发光种子 → 半分辨率 2×2 下采样 → 4 趟 box blur → 双线性叠回非覆盖像素（默认半径 16 像素 / 强度 0.85） |
//! | `render/cpu/09_present.rs` 落图 | `00_mod.rs`（`step` 内） | `ColorTarget` → `ImageBuffer`（统一走 `renderer::color_target_to_image`） |
//! | `render/gpu/*` | —— | 缺口：V3 无 Vulkan / GLES 后端（`Chain::Vulkan/Gles` 仍由 CPU 基线兜底） |

use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_image::buffer::ImageBuffer;
use geom23_soft::bloom::BloomBuffers;
use geom23_soft::color::ColorTarget;
use geom23_soft::depth::DepthTarget;
use geom23_soft::path::TraceScene;
use geom23_soft::shaded::pixel_shaded::EmissiveMask;
use geom23_soft::shaded::vertex_shaded::RasterOutcome;

use crate::error::StudioError;
use crate::renderer::parameter::Params;
use crate::renderer::texture::TextureBank;
use crate::renderer::{RenderView, StepTime, ViewKey};

use crate::renderer::aa::{fxaa, msaa, policy, ssaa, taa::TaaState};

use super::raytrace::compile_scene_with_bvh_and_sampler;

#[path = "05_bloom.rs"]
mod bloom;

/// 光栅 CPU 渲染器会话：场景包 + 纹理表 + 最近一帧（视图键没变就直接复用）。
pub struct RasterCpu {
    scene: TraceScene,
    textures: TextureBank,
    params: Params,
    last_key: Option<ViewKey>,
    /// 复用的颜色 / 深度目标（每帧原地并行清屏，不再重建整幅目标；只存一份，不克隆出图）。
    color_target: Option<ColorTarget>,
    depth_target: Option<DepthTarget>,
    emissive_mask: Option<EmissiveMask>,
    bloom_buffers: BloomBuffers,
    outcome: RasterOutcome,
    build_ms: f64,
    taa: TaaState,
}

impl RasterCpu {
    /// 建会话：折取舞台场景（与光追共用一份 `compile_scene`），记一次折取耗时。
    pub fn new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError> {
        let started = Instant::now();
        let textures = TextureBank::from_model(model)?;
        let scene = compile_scene_with_bvh_and_sampler(
            model,
            crate::renderer::parameter::raster_bvh_opts(),
            Some(&textures),
        )?;
        let build_ms = started.elapsed().as_secs_f64() * 1e3;
        let outcome = RasterOutcome {
            triangles: scene.surfaces().len() as u64,
            ..RasterOutcome::default()
        };
        Ok(Self {
            scene,
            textures,
            params,
            last_key: None,
            color_target: None,
            depth_target: None,
            emissive_mask: None,
            bloom_buffers: BloomBuffers::new(),
            outcome,
            build_ms,
            taa: TaaState::new(crate::renderer::antialias::TAA_CLAMP),
        })
    }

    /// 换舞台模型：复用已登记纹理表，只重折场景几何并清缓存（动画逐帧路径不再重复读 PNG）。
    pub fn update_model(&mut self, model: &crate::stage::Model) -> Result<(), StudioError> {
        let started = Instant::now();
        let scene = compile_scene_with_bvh_and_sampler(
            model,
            crate::renderer::parameter::raster_bvh_opts(),
            Some(&self.textures),
        )?;
        self.scene = scene;
        self.build_ms = started.elapsed().as_secs_f64() * 1e3;
        self.outcome.triangles = self.scene.surfaces().len() as u64;
        self.last_key = None;
        self.taa.reset();
        Ok(())
    }

    /// 场景包。
    #[must_use]
    pub fn scene(&self) -> &TraceScene {
        &self.scene
    }

    /// 可变场景包：供 W2 的刚体原地更新 / BVH refit 接入；调用后必须调用
    /// [`Self::invalidate_frame_cache`]，否则旧视图键或 TAA 历史可能复用已失效的几何。
    #[must_use]
    pub(crate) fn scene_mut(&mut self) -> &mut TraceScene {
        &mut self.scene
    }

    /// 丢弃当前视图键与 TAA 历史，强制下一帧重新光栅化。
    pub(crate) fn invalidate_frame_cache(&mut self) {
        self.reset();
    }

    /// 当前参数。
    #[must_use]
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// 最近一次光栅化统计（三角形 / 绘制 / 片元 / 覆盖像素）。
    #[must_use]
    pub fn outcome(&self) -> RasterOutcome {
        self.outcome
    }

    /// 折取场景耗时（毫秒；建会话时测一次）。
    #[must_use]
    pub const fn build_ms(&self) -> f64 {
        self.build_ms
    }

    /// 出一帧并把最终图像写入调用方持有的可复用槽位。
    ///
    /// 视图键未变化时返回 `(false, 空计时)`，且不修改 `output`（调用方保留上一帧）。
    /// 尺寸 / 通道匹配时直接把线性颜色目标复制进 `output` 的像素缓冲，FXAA 也原地执行；
    /// 仅首次、分辨率变化或启用 TAA 时重建图像缓冲。返回 `true` 表示槽位已更新。
    pub fn step_into_slot(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
        output: &mut Option<ImageBuffer>,
    ) -> Result<(bool, Vec<StepTime>), StudioError> {
        let mut steps: Vec<StepTime> = Vec::new();
        if self.last_key == Some(view.key) {
            return Ok((false, steps));
        }
        if self.last_key != Some(view.key) {
            // 相机/视图变化必须清历史，否则旧画面会作为重影拖到新视角上（V2 Invalidate::CameraCut 口径）。
            self.taa.reset();
        }

        let started = Instant::now();
        let landing_probe = std::env::var("GEOM23_PROBE").is_ok();
        self.ensure_targets(extent)?;
        let background = self.scene.lighting().background;
        let color = self.color_target.as_mut().expect("渲染目标已确保存在");
        let depth = self.depth_target.as_mut().expect("渲染目标已确保存在");
        let mask = self.emissive_mask.as_mut().expect("自发光掩码已确保存在");
        geom23_soft::shaded::vertex_shaded::clear_targets(color, depth, background)
            .map_err(|error| StudioError::new(format!("光栅渲染器：清屏失败：{error}")))?;
        steps.push(StepTime {
            name: "光栅 02 天空清屏",
            ms: started.elapsed().as_secs_f64() * 1e3,
        });

        let raster_started = Instant::now();
        let apply_aa = crate::renderer::antialias::config().apply_raster;
        let plan = policy::current_plan(extent, apply_aa);
        let outcome = if plan.ssaa > 1 {
            ssaa::render_pixel_shaded(
                &self.scene,
                &view.camera,
                extent,
                color,
                depth,
                plan.ssaa,
                apply_aa,
                &self.textures,
                Some(mask),
            )
        } else {
            msaa::render_pixel_shaded(
                &self.scene,
                &view.camera,
                extent,
                color,
                depth,
                plan.msaa,
                apply_aa,
                &self.textures,
                Some(mask),
            )
        }
        .map_err(|error| StudioError::new(format!("光栅渲染器：光栅化失败：{error}")))?;
        steps.push(StepTime {
            name: "光栅 04 光栅化",
            ms: raster_started.elapsed().as_secs_f64() * 1e3,
        });

        let bloom_started = Instant::now();
        bloom::bloom_over_buffered(color, mask, bloom::BLOOM_STRENGTH, &mut self.bloom_buffers);
        steps.push(StepTime {
            name: "光栅 06 光晕",
            ms: bloom_started.elapsed().as_secs_f64() * 1e3,
        });

        let present_started = Instant::now();
        // 逐像素着色链的 MSAA 档（plan.msaa > 1）不执行几何多重采样，轮廓抗锯齿由 FXAA 后处理承担；
        // 因此 `plan.fxaa || plan.msaa > 1` 是着色链的有效 AA 口径，不是重复叠加。
        let mut landing_copy_ms = 0.0_f64;
        let mut landing_fxaa_ms = 0.0_f64;
        let mut landing_fused_ms = 0.0_f64;
        let mut landing_taa_ms = 0.0_f64;
        let mut landing_rebuilt = false;
        if plan.taa {
            // TAA 历史累积需要取得完整帧所有权；默认 High 档不启用 TAA，因此热路径走下面的零重建分支。
            let taa_started = Instant::now();
            let mut image = crate::renderer::color_target_to_image(color, "光栅渲染器")?;
            if plan.fxaa || plan.msaa > 1 {
                let fxaa_started = Instant::now();
                fxaa::apply(&mut image);
                landing_fxaa_ms = fxaa_started.elapsed().as_secs_f64() * 1e3;
            }
            image = self.taa.accumulate(image, plan.taa_history.max(2));
            landing_taa_ms = taa_started.elapsed().as_secs_f64() * 1e3;
            *output = Some(image);
        } else {
            let copy_started = Instant::now();
            landing_rebuilt = Self::ensure_output_slot(color, extent, output)?;
            landing_copy_ms = copy_started.elapsed().as_secs_f64() * 1e3;
            let needs_fxaa = plan.fxaa || plan.msaa > 1;
            if needs_fxaa && !landing_rebuilt {
                let fused_started = Instant::now();
                let image = output.as_mut().expect("输出槽位已确保存在");
                fxaa::apply_linear(
                    color.texels(),
                    image.data_mut(),
                    extent.width,
                    extent.height,
                );
                landing_fused_ms = fused_started.elapsed().as_secs_f64() * 1e3;
                landing_fxaa_ms = landing_fused_ms;
            } else {
                if !landing_rebuilt {
                    let copy_started = Instant::now();
                    let image = output.as_mut().expect("输出槽位已确保存在");
                    image.data_mut().copy_from_slice(color.texels());
                    landing_copy_ms = copy_started.elapsed().as_secs_f64() * 1e3;
                }
                if needs_fxaa {
                    let fxaa_started = Instant::now();
                    if let Some(image) = output.as_mut() {
                        fxaa::apply(image);
                    }
                    landing_fxaa_ms = fxaa_started.elapsed().as_secs_f64() * 1e3;
                }
            }
        }
        if landing_probe {
            eprintln!(
                "GEOM23_PROBE landing copy_ms={:.3} fxaa_ms={:.3} fused_copy_fxaa_ms={:.3} taa_ms={:.3} rebuilt={landing_rebuilt}",
                landing_copy_ms, landing_fxaa_ms, landing_fused_ms, landing_taa_ms
            );
        }
        steps.push(StepTime {
            name: "光栅 05 落图",
            ms: present_started.elapsed().as_secs_f64() * 1e3,
        });

        self.outcome = outcome;
        self.last_key = Some(view.key);
        Ok((true, steps))
    }

    /// 出一帧：视图键没变就返回 `None`（复用上一帧）；变了就 清屏 → 着色 → 光栅化 → 落图。
    ///
    /// 该兼容签名每次会新建输出图像；调用方若持有可复用画布，应优先使用
    /// [`Self::step_into_slot`]，以避免稳态每帧 59 MB 级 `Vec` 分配与 page-fault。
    pub fn step(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
    ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError> {
        let mut output = None;
        let (changed, steps) = self.step_into_slot(view, extent, &mut output)?;
        let image = if changed { output } else { None };
        Ok((image, steps))
    }

    /// 确保输出槽位尺寸、通道和长度匹配；返回是否发生了重建。
    fn ensure_output_slot(
        color: &ColorTarget,
        extent: Extent2D,
        output: &mut Option<ImageBuffer>,
    ) -> Result<bool, StudioError> {
        let required_len = color.texels().len();
        let reusable = output.as_ref().is_some_and(|image| {
            image.width() == extent.width
                && image.height() == extent.height
                && image.channels() == 4
                && image.data().len() == required_len
        });
        if !reusable {
            *output = Some(crate::renderer::image_from_texels(
                extent,
                color.texels(),
                "光栅渲染器",
            )?);
            return Ok(true);
        }
        Ok(false)
    }

    /// 把颜色目标复制进可复用 `ImageBuffer`；尺寸或通道不匹配时先重建。
    fn copy_color_into_slot(
        color: &ColorTarget,
        extent: Extent2D,
        output: &mut Option<ImageBuffer>,
    ) -> Result<bool, StudioError> {
        let rebuilt = Self::ensure_output_slot(color, extent, output)?;
        if rebuilt {
            return Ok(true);
        }
        let image = output.as_mut().expect("可复用槽位已确认存在");
        image.data_mut().copy_from_slice(color.texels());
        Ok(false)
    }

    /// 清掉缓存的上一帧（强制下一帧重画）。
    pub fn reset(&mut self) {
        self.last_key = None;
        self.taa.reset();
    }

    /// 确保颜色 / 深度目标存在且尺寸匹配（复用跨帧缓冲，避免每帧重建并整幅清零两遍）。
    fn ensure_targets(&mut self, extent: Extent2D) -> Result<(), StudioError> {
        let color_matches = self.color_target.as_ref().is_some_and(|target| {
            target.width() == extent.width && target.height() == extent.height
        });
        if !color_matches {
            self.color_target = Some(ColorTarget::from_extent(extent).map_err(|error| {
                StudioError::new(format!("光栅渲染器：建颜色目标失败：{error}"))
            })?);
        }
        let depth_matches = self.depth_target.as_ref().is_some_and(|target| {
            target.width() == extent.width && target.height() == extent.height
        });
        if !depth_matches {
            self.depth_target = Some(DepthTarget::new(extent.width, extent.height).map_err(
                |error| StudioError::new(format!("光栅渲染器：建深度目标失败：{error}")),
            )?);
        }
        let mask_matches = self
            .emissive_mask
            .as_ref()
            .is_some_and(|mask| mask.extent() == extent);
        if !mask_matches {
            self.emissive_mask = Some(EmissiveMask::new(extent));
        }
        if let Some(mask) = self.emissive_mask.as_mut() {
            mask.clear();
        }
        Ok(())
    }
}
