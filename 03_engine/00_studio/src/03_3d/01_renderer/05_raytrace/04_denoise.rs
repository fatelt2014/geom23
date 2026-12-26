// 代码风格鸿蒙化
// USD 未涉及：降噪只处理当前帧均值图，不碰场景与 USD。
//! 光追 CPU 04 降噪（迁自 V2 `raytrace/render/cpu/05_denoise.rs`）：对解析出的均值图做**独立后处理**
//! （V3 `01_设计方案.md` 冻结顺序：多样本先线性累加求均值，降噪整幅施加一次、只写 RGB、alpha 保留）。
//!
//! 降噪器由参数表 [`parameter::DEFAULT_DENOISER`](crate::renderer::parameter::DEFAULT_DENOISER) 选：
//! `"none"`（默认）= 直通不做；`"bilateral"` = `geom23_soft::denoise::denoise`（双边滤波，
//! 半径 / 颜色阈值取参数表 `DEFAULT_DENOISE_*`）。只作用于要显示的这一帧，**不改累加缓冲**，
//! 下一轮结束后重新对新均值施加。

use std::time::Instant;

use geom23_soft::color::ColorTarget;
use geom23_soft::denoise::denoise;

use crate::error::StudioError;
use crate::renderer::parameter;
use crate::renderer::StepTime;

/// 对均值图施加参数表选定的降噪器；真的滤了返回 `true`，直通返回 `false`。
pub fn apply(
    target: &mut ColorTarget,
    denoiser: &str,
    steps: &mut Vec<StepTime>,
) -> Result<bool, StudioError> {
    let Some(params) = parameter::denoise_params(denoiser) else {
        return Ok(false);
    };
    let started = Instant::now();
    denoise(target, &params)
        .map_err(|error| StudioError::new(format!("光追渲染器：降噪失败：{error}")))?;
    steps.push(StepTime {
        name: "光追 04 降噪",
        ms: started.elapsed().as_secs_f64() * 1e3,
    });
    Ok(true)
}
