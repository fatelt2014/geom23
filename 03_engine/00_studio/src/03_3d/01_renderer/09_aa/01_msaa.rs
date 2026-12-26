// 代码风格鸿蒙化
// USD 未涉及：3D 多重采样抗锯齿只作用于软光栅颜色 / 深度目标，不读写 USD。
//! 3D 抗锯齿方案一：**MSAA（边缘多重采样）**。
//!
//! 与 V2 `23_aa::02_msaa` 同口径：只在几何轮廓 / 面色边界像素做多子样本解析覆盖，
//! 内部平滑像素保持 1×；与 2D 矢量、文字完全分开，不作用到 UI 层。

use geom23_contracts::base::Extent2D;
use geom23_contracts::material::TextureSampler;
use geom23_soft::color::ColorTarget;
use geom23_soft::depth::DepthTarget;
use geom23_soft::error::SoftResult;
use geom23_soft::path::{PinholeCamera, TraceScene};
use geom23_soft::shaded::pixel_shaded::{
    draw as draw_pixel_shaded, draw_with_mask as draw_pixel_shaded_with_mask, EmissiveMask,
    ShadedOptions,
};
use geom23_soft::shaded::vertex_shaded::{draw_supersampled, RasterOutcome};

/// 按 MSAA 采样数渲染 3D 场景。
///
/// `samples`：2 / 4 / 8（2→2×2 边缘子样本，4 / 8→4×4 边缘子样本；当前软光栅上限 4×4）。
/// `apply == false` 或 `samples <= 1` 时退回 1× 直接光栅化。
pub fn render(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    samples: u32,
    apply: bool,
) -> SoftResult<RasterOutcome> {
    if !apply || samples <= 1 {
        return draw_supersampled(scene, camera, extent, color, depth, 1);
    }
    let scale = match samples {
        2 => 2,
        _ => 4,
    };
    draw_supersampled(scene, camera, extent, color, depth, scale)
}

/// 逐像素着色光栅链的抗锯齿入口。
///
/// 逐像素着色链一次采样即出最终像素（阴影 / 贴图 / 材质逐像素解析），没有独立的几何
/// 多重采样缓冲：`samples > 1` 时仍按 1× 逐像素光栅化，**轮廓抗锯齿由调用方在落图阶段
/// 以 `04_fxaa` 统一承担**（`06_raster/00_mod.rs` 里 `plan.fxaa || plan.msaa > 1` 的
/// 口径即来源于此，不是 MSAA 与 FXAA 重复叠加）。
/// `apply == false` 或 `samples <= 1` 退回 1× 逐像素光栅化（调用方也不叠 FXAA）。
#[allow(clippy::too_many_arguments)]
pub fn render_pixel_shaded(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    samples: u32,
    apply: bool,
    sampler: &dyn TextureSampler,
    mask: Option<&mut EmissiveMask>,
) -> SoftResult<RasterOutcome> {
    if !apply || samples <= 1 {
        return match mask {
            Some(existing) => draw_pixel_shaded_with_mask(
                scene,
                camera,
                extent,
                color,
                depth,
                Some(sampler),
                ShadedOptions::default(),
                existing,
            ),
            None => draw_pixel_shaded(
                scene,
                camera,
                extent,
                color,
                depth,
                Some(sampler),
                ShadedOptions::default(),
            ),
        };
    }
    // 逐像素着色链一次采样即出最终像素（阴影 / 贴图 / 材质逐像素解析），不再用 2× 全画幅
    // 超采样冒充 MSAA（那会把像素量放大 4 倍）；轮廓抗锯齿统一交给 FXAA 轻量后处理。
    match mask {
        Some(existing) => draw_pixel_shaded_with_mask(
            scene,
            camera,
            extent,
            color,
            depth,
            Some(sampler),
            ShadedOptions::default(),
            existing,
        ),
        None => draw_pixel_shaded(
            scene,
            camera,
            extent,
            color,
            depth,
            Some(sampler),
            ShadedOptions::default(),
        ),
    }
}
