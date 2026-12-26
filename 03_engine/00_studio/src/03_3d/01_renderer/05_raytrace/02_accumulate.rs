// 代码风格鸿蒙化
// USD 未涉及：预算调度只读场景包、调用 SDK 渐进累积器，不读写 USD。
//! 光追 CPU 02 预算调度：**按帧时间片**推进 `geom23_soft::accumulate::Accumulator` 的样本层行片。
//!
//! - 每帧只做**一个**「一个样本层的一段行」切片（最多 [`ROWS_PER_SLICE`](crate::renderer::parameter::ROWS_PER_SLICE) 行，一行一条线程），
//!   因此 960×600 默认参数下每帧只追约 4 行，帧耗时稳定在 ~2 ms（不做第二片以免单帧翻倍冲过 10 ms）；
//! - 整层（`height` 行）追完 `samples += 1`，一轮（`samples_per_pixel` 个样本层）追完 `rounds += 1`；
//!   采样种子 / 样本下标与整轮渲染逐位一致，累计到同一组样本后与整轮出图数值等价；
//! - 预算非有限（`step_to` 一次性出图）时直接追完当前样本层的全部剩余行，保证离屏出图速度；
//! - 相机 / 画幅一变由调用方重置累积器，从零开始叠；
//! - 累计耗时记在 `steps`（步骤名「光追 02 累积」），受影响行范围回传给调用方做**增量**解析。

use std::ops::Range;
use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_contracts::material::TextureSampler;
use geom23_soft::accumulate::Accumulator;
use geom23_soft::path::{PinholeCamera, TraceScene};

use crate::error::StudioError;
use crate::renderer::parameter::Params;
use crate::renderer::StepTime;

/// 一次预算步的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BudgetOutcome {
    /// 本次清过累加缓冲（相机 / 画幅变了）。
    pub reset: bool,
    /// 本次追满了几轮。
    pub rounds_done: u32,
    /// 本次做了几个行片（`0` = 没有可推进的工作，例如已到目标轮数）。
    pub slices: u32,
    /// 本次新追到 / 更新的行范围（可能跨样本层，调用方按当前累积器增量解析这些行）。
    pub dirty: Vec<Range<u32>>,
}

/// 有限预算下每帧固定只做一个行片（固定行数，不做第二片），预算 <= 0 时也至少做 1 片；
/// 非有限预算跑到目标轮数。
///
/// `target_rounds` 给了就按它当本次目标轮数（离屏出图 / 单测一次性跑满用，不改参数表），
/// 没给就取 `params.target_rounds`（夹在 [`TARGET_ROUNDS_MIN`](crate::renderer::parameter::TARGET_ROUNDS_MIN)
/// 与 [`TARGET_ROUNDS_MAX`](crate::renderer::parameter::TARGET_ROUNDS_MAX) 之间）。
#[allow(clippy::too_many_arguments)]
pub fn run_budgeted(
    accumulator: &mut Accumulator,
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    params: &Params,
    interactive: bool,
    budget_ms: f64,
    target_rounds: Option<u32>,
    view_changed: bool,
    sampler: Option<&dyn TextureSampler>,
    steps: &mut Vec<StepTime>,
) -> Result<BudgetOutcome, StudioError> {
    let extent_reset = accumulator.prepare(extent);
    let reset = extent_reset || view_changed;
    let target = target_rounds
        .map(|rounds| rounds.max(1))
        .unwrap_or_else(|| {
            params
                .target_rounds
                .clamp(
                    crate::renderer::parameter::TARGET_ROUNDS_MIN,
                    crate::renderer::parameter::TARGET_ROUNDS_MAX,
                )
                .max(1)
        });
    let rounds_before = accumulator.rounds();
    let finite_budget = budget_ms.is_finite();
    let mut path_params = params.path_params(params.round_samples(interactive), params.seed);
    // 每个行片按「一行一条并行带」切，16 行可摊给 16 条工作线程。
    path_params.band_rows = 1;
    let worker_rows = u32::try_from(path_params.worker_count().max(1)).unwrap_or(1);
    let slice_cap = worker_rows.min(crate::renderer::parameter::ROWS_PER_SLICE.max(1));
    let height = extent.height;
    let started = Instant::now();
    let mut slices = 0u32;
    let mut dirty: Vec<Range<u32>> = Vec::new();
    while accumulator.rounds() < target {
        let elapsed_ms = started.elapsed().as_secs_f64() * 1e3;
        if slices > 0 {
            if finite_budget {
                // 有限预算一帧只做一个行片：首片若偏快也绝不补第二片，避免单帧耗时随机翻倍。
                break;
            }
            if !finite_budget && elapsed_ms > 2000.0 {
                // 非有限预算只用于一次性出图；极端大画幅兜底防单帧无限长（仍会在后续帧继续）。
                break;
            }
        }
        let row_start = accumulator.partial_rows();
        let remaining = height.saturating_sub(row_start);
        if remaining == 0 {
            break;
        }
        let rows_to_trace = if finite_budget {
            remaining.min(slice_cap)
        } else {
            remaining
        };
        let rows = row_start..row_start + rows_to_trace;
        accumulator
            .add_sample_rows_with_sampler(
                scene,
                camera,
                extent,
                &path_params,
                rows.clone(),
                sampler,
            )
            .map_err(|error| StudioError::new(format!("光追渲染器：路径追踪失败：{error}")))?;
        dirty.push(rows);
        slices += 1;
        if finite_budget {
            break;
        }
    }
    let total_ms = started.elapsed().as_secs_f64() * 1e3;
    if slices > 0 {
        steps.push(StepTime {
            name: "光追 02 累积",
            ms: total_ms,
        });
    }
    Ok(BudgetOutcome {
        reset,
        rounds_done: accumulator.rounds().saturating_sub(rounds_before),
        slices,
        dirty,
    })
}
