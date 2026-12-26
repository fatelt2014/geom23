// 代码风格鸿蒙化
// USD 未涉及：解析只把 SDK 累加和折成当前帧图像。
//! 光追 CPU 03 解析：调用 `geom23_soft::accumulate::Accumulator::resolve` 得到均值 `ColorTarget`
//! 并记「光追 03 解析」阶梯耗时（口径：`sums / rounds`，未完成任何一轮由 SDK 报 `NoRounds`）；
//! `ColorTarget` → `ImageBuffer` 由 [`crate::renderer::color_target_to_image`] 统一处理。

use std::time::Instant;

use geom23_soft::accumulate::Accumulator;
use geom23_soft::color::ColorTarget;

use crate::error::StudioError;
use crate::renderer::StepTime;

/// 解析：累加和 ÷ 轮数 → 均值 `ColorTarget`（没起任何轮数就报错）。
pub fn resolve(
    accumulator: &Accumulator,
    steps: &mut Vec<StepTime>,
) -> Result<ColorTarget, StudioError> {
    let started = Instant::now();
    let target = accumulator
        .resolve()
        .map_err(|error| StudioError::new(format!("光追渲染器：解析失败：{error}")))?;
    steps.push(StepTime {
        name: "光追 03 解析",
        ms: started.elapsed().as_secs_f64() * 1e3,
    });
    Ok(target)
}
