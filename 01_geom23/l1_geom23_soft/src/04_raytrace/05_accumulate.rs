// 代码风格鸿蒙化
// USD 未涉及：渐进累积器只读场景包、写累加缓冲。
//! 路径追踪渐进累积器：多轮独立采样 → 累加和 → 解析为均值颜色目标。
//!
//! - **一轮** = 用同一 [`PathParams`]（种子按 `seed + 已完成轮数` 递增，轮与轮样本互不重复）追整幅；
//!   每像素累计 `samples_per_pixel` 个原始样本到 `sums`（`w × h × 4` 个 `f32` 的和）；
//! - **分片累积**：[`Accumulator::add_sample_rows_with_sampler`] 每次只追「一个样本层的一段行」，
//!   供引擎按帧时间预算切片推进（帧内只做几百微秒～几毫秒的活，逐帧拼出完整样本层与整轮）；
//! - **解析**：`sums / 已完成样本层数` → [`ColorTarget`]（线性非预乘 RGBA 均值），没完成任何
//!   一轮（且没有未完成分片）返回 [`SoftError::NoRounds`]；分片进行中也可解析（未追到的行按已完成
//!   层数均值，追到的行按 `已完层数 + 1` 均值），因此可逐帧出渐进图；
//! - **诊断读数**：轮数、累计样本（每像素）、累计射线（`像素 × 样本 × 弹射上限` 上界估算）、
//!   最近一轮命中几何的像素数（与背景色差异超过阈值）、最近一次切片/整轮耗时（毫秒）。

use std::ops::Range;
use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_contracts::material::TextureSampler;

use crate::color::ColorTarget;
use crate::error::{SoftError, SoftResult};
use crate::params::PathParams;
use crate::path::{
    render_sample_rows_with_sampler, render_with_sampler, PinholeCamera, TraceScene,
};

/// 命中几何判定阈值：任一 RGB 通道与背景色相差超过该值即算「覆盖像素」。
const COVERED_EPS: f32 = 1.0e-3;

/// 渐进累积器：累加和缓冲 + 轮数/样本层 + 分片进度 + 诊断读数。
#[derive(Clone, Debug, Default)]
pub struct Accumulator {
    extent: Extent2D,
    sums: Vec<f32>,
    rounds: u32,
    rays: u64,
    samples: u64,
    covered: u64,
    last_round_ms: f64,
    /// 当前未完成样本层已追到的行数（`0..=height`；等于 `height` 时会立刻收尾归零）。
    partial_rows: u32,
    /// 当前一轮内已完成的样本层下标（`0..pass_spp`）。
    pass_sample: u32,
    /// 当前一轮的每像素样本数（未开始一轮时为 `0`）。
    pass_spp: u32,
    /// 当前样本层已覆盖像素数（该层完成后写入 `covered`）。
    layer_covered: u64,
    /// 最近一次写入时的场景背景色（未追到的行解析时填它）。
    background: [f32; 4],
}

impl Accumulator {
    /// 空累积器（首次 [`prepare`](Self::prepare) 时按画幅分配）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 清空累加缓冲与全部读数；下次 [`prepare`](Self::prepare) 重新按画幅分配。
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 按画幅准备累加缓冲：画幅变了或缓冲为空就清空重建（返回 `true` 表示清过）。
    pub fn prepare(&mut self, extent: Extent2D) -> bool {
        let same = self.extent == extent && !self.sums.is_empty();
        if same {
            return false;
        }
        let texels = extent.width as usize * extent.height as usize * 4;
        self.sums.clear();
        self.sums.resize(texels, 0.0);
        self.extent = extent;
        self.rounds = 0;
        self.rays = 0;
        self.samples = 0;
        self.covered = 0;
        self.last_round_ms = 0.0;
        self.partial_rows = 0;
        self.pass_sample = 0;
        self.pass_spp = 0;
        self.layer_covered = 0;
        self.background = [0.0, 0.0, 0.0, 1.0];
        true
    }

    /// 追一轮并累进 `sums`：本轮种子 = `params.settings.seed + 已完成轮数`。
    pub fn add_round(
        &mut self,
        scene: &TraceScene,
        camera: &PinholeCamera,
        extent: Extent2D,
        params: &PathParams,
    ) -> SoftResult<()> {
        self.add_round_with_sampler(scene, camera, extent, params, None)
    }

    /// 同 [`add_round`](Self::add_round)，另收调用方注入的 [`TextureSampler`]（材质贴图逐像素
    /// 采样，经 `path::render_with_sampler` 透传）；`None` 时带贴图面按 SDK 口径显式报
    /// `Unsupported`。
    pub fn add_round_with_sampler(
        &mut self,
        scene: &TraceScene,
        camera: &PinholeCamera,
        extent: Extent2D,
        params: &PathParams,
        sampler: Option<&dyn TextureSampler>,
    ) -> SoftResult<()> {
        self.check_target(extent)?;
        if self.partial_rows != 0 || self.pass_sample != 0 || self.pass_spp != 0 {
            return Err(SoftError::Unsupported(
                "soft: 已存在未完成的分片累积，不能再整轮追加",
            ));
        }
        let samples = params.settings.samples_per_pixel.max(1);
        let mut round_params = *params;
        round_params.settings.seed = params.settings.seed.wrapping_add(u64::from(self.rounds));
        let started = Instant::now();
        let target = render_with_sampler(scene, camera, &round_params, extent, sampler)?;
        self.last_round_ms = started.elapsed().as_secs_f64() * 1e3;
        let texels = target.texels();
        if texels.len() != self.sums.len() {
            return Err(SoftError::TargetMismatch);
        }
        let background = scene.lighting().background;
        self.background = [background.r as f32, background.g as f32, background.b as f32, 1.0];
        let scale = samples as f32;
        let mut covered = 0u64;
        for (sum_px, round_px) in self.sums.chunks_exact_mut(4).zip(texels.chunks_exact(4)) {
            sum_px[0] += round_px[0] * scale;
            sum_px[1] += round_px[1] * scale;
            sum_px[2] += round_px[2] * scale;
            sum_px[3] += round_px[3] * scale;
            if (round_px[0] - background.r).abs() > COVERED_EPS
                || (round_px[1] - background.g).abs() > COVERED_EPS
                || (round_px[2] - background.b).abs() > COVERED_EPS
            {
                covered += 1;
            }
        }
        self.covered = covered;
        self.rounds += 1;
        self.samples = self.samples.saturating_add(u64::from(samples));
        let pixels = u64::from(extent.width) * u64::from(extent.height);
        let bounces = u64::from(params.settings.max_depth.max(1));
        self.rays = self
            .rays
            .saturating_add(pixels * u64::from(samples) * bounces);
        Ok(())
    }

    /// 只追**一个样本层的一段行**并累进 `sums`（连续分片要求 `rows.start == partial_rows`）。
    ///
    /// - 轮内样本下标为 `pass_sample`，轮种子为 `params.seed + 已完成轮数`，与整轮采样逐位一致；
    /// - 每完成一整层（`rows.end == height`）`samples += 1`，一层内样本追满后 `rounds += 1`；
    /// - 返回 `Ok(())`；行范围不连续、越界、未 `prepare` 或画幅不符时返回契约错误。
    pub fn add_sample_rows_with_sampler(
        &mut self,
        scene: &TraceScene,
        camera: &PinholeCamera,
        extent: Extent2D,
        params: &PathParams,
        rows: Range<u32>,
        sampler: Option<&dyn TextureSampler>,
    ) -> SoftResult<()> {
        self.check_target(extent)?;
        let height = extent.height;
        if rows.start >= rows.end || rows.end > height || rows.start != self.partial_rows {
            return Err(SoftError::Unsupported(
                "soft: 分片行范围越界或与未完成进度不衔接",
            ));
        }
        let spp = params.settings.samples_per_pixel.max(1);
        if self.partial_rows == 0 && self.pass_sample == 0 {
            // 新一轮 / 新样本层起点：固定本轮每像素样本数，层覆盖计数清零。
            if self.pass_spp == 0 {
                self.pass_spp = spp;
            }
            self.layer_covered = 0;
        }
        let background = scene.lighting().background;
        self.background = [background.r as f32, background.g as f32, background.b as f32, 1.0];
        let mut round_params = *params;
        round_params.settings.seed = params.settings.seed.wrapping_add(u64::from(self.rounds));
        let width = extent.width as usize;
        let started = Instant::now();
        let slice = render_sample_rows_with_sampler(
            scene,
            camera,
            &round_params,
            extent,
            self.pass_sample,
            rows.clone(),
            sampler,
        )?;
        self.last_round_ms = started.elapsed().as_secs_f64() * 1e3;
        let expected = rows.len() * width * 4;
        if slice.len() != expected {
            return Err(SoftError::TargetMismatch);
        }
        let start = rows.start as usize * width * 4;
        let end = rows.end as usize * width * 4;
        if end > self.sums.len() {
            return Err(SoftError::TargetMismatch);
        }
        let mut covered = 0u64;
        for (sum_px, sample_px) in self.sums[start..end]
            .chunks_exact_mut(4)
            .zip(slice.chunks_exact(4))
        {
            sum_px[0] += sample_px[0];
            sum_px[1] += sample_px[1];
            sum_px[2] += sample_px[2];
            sum_px[3] += sample_px[3];
            if (sample_px[0] - background.r).abs() > COVERED_EPS
                || (sample_px[1] - background.g).abs() > COVERED_EPS
                || (sample_px[2] - background.b).abs() > COVERED_EPS
            {
                covered += 1;
            }
        }
        self.layer_covered = self.layer_covered.saturating_add(covered);
        self.covered = self.layer_covered;
        self.partial_rows = rows.end;
        let pixels = u64::from(extent.width) * u64::from(rows.len() as u32);
        let bounces = u64::from(params.settings.max_depth.max(1));
        self.rays = self.rays.saturating_add(pixels * bounces);
        if self.partial_rows == height {
            self.samples = self.samples.saturating_add(1);
            self.layer_covered = 0;
            self.partial_rows = 0;
            self.pass_sample = self.pass_sample.saturating_add(1);
            if self.pass_sample >= self.pass_spp {
                self.rounds = self.rounds.saturating_add(1);
                self.pass_sample = 0;
                self.pass_spp = 0;
            }
        }
        Ok(())
    }

    fn check_target(&self, extent: Extent2D) -> SoftResult<()> {
        let expected = extent.width as usize * extent.height as usize * 4;
        if self.sums.len() != expected || self.extent != extent {
            return Err(SoftError::TargetMismatch);
        }
        Ok(())
    }

    /// 解析：累加和 ÷ 已完成样本层数 → 均值 [`ColorTarget`]。
    ///
    /// 分片累积进行中也可解析：已追到的行除以 `samples + 1`，其余行除以 `samples`（为 0 时填背景色）；
    /// 没有任何进展（没完成轮也没有未完成分片）返回 [`SoftError::NoRounds`]。
    pub fn resolve(&self) -> SoftResult<ColorTarget> {
        if !self.has_progress() {
            return Err(SoftError::NoRounds);
        }
        let mut target = ColorTarget::from_extent(self.extent)?;
        let width = self.extent.width as usize;
        let rows = self.extent.height as usize;
        let out = target.texels_mut();
        for y in 0..rows {
            let divisor = self.samples + u64::from(y < self.partial_rows as usize);
            let span = y * width * 4..(y + 1) * width * 4;
            if divisor == 0 {
                for px in out[span.clone()].chunks_exact_mut(4) {
                    px.copy_from_slice(&self.background);
                }
            } else {
                let inverse = 1.0_f32 / divisor as f32;
                for (dst, sum) in out[span.clone()]
                    .chunks_exact_mut(4)
                    .zip(self.sums[span.clone()].chunks_exact(4))
                {
                    dst[0] = sum[0] * inverse;
                    dst[1] = sum[1] * inverse;
                    dst[2] = sum[2] * inverse;
                    dst[3] = sum[3] * inverse;
                }
            }
        }
        Ok(target)
    }

    /// 只解析一段行的均值颜色（`rows` 为全局行号）：返回 `(end - start) × width × 4` 个 `f32`。
    ///
    /// 供引擎在分片累积后**增量**更新输出图（只重算刚追到的行，避免整帧解析与拷贝）。
    pub fn resolve_rows(&self, rows: Range<u32>) -> SoftResult<Vec<f32>> {
        if rows.start >= rows.end || rows.end > self.extent.height {
            return Err(SoftError::Unsupported("soft: 解析行范围越界"));
        }
        let check = self.check_target(self.extent);
        check?;
        let width = self.extent.width as usize;
        let count = rows.len();
        let mut out = vec![0.0f32; count * width * 4];
        for (offset, y_u32) in rows.enumerate() {
            let y = y_u32 as usize;
            let divisor = self.samples + u64::from(y < self.partial_rows as usize);
            let src = y * width * 4..(y + 1) * width * 4;
            let dst = offset * width * 4..(offset + 1) * width * 4;
            if divisor == 0 {
                for px in out[dst].chunks_exact_mut(4) {
                    px.copy_from_slice(&self.background);
                }
            } else {
                let inverse = 1.0_f32 / divisor as f32;
                for (dst_px, sum_px) in out[dst]
                    .chunks_exact_mut(4)
                    .zip(self.sums[src].chunks_exact(4))
                {
                    dst_px[0] = sum_px[0] * inverse;
                    dst_px[1] = sum_px[1] * inverse;
                    dst_px[2] = sum_px[2] * inverse;
                    dst_px[3] = sum_px[3] * inverse;
                }
            }
        }
        Ok(out)
    }

    /// 已完成轮数。
    #[must_use]
    pub const fn rounds(&self) -> u32 {
        self.rounds
    }

    /// 累计射线（估算上界）。
    #[must_use]
    pub const fn rays(&self) -> u64 {
        self.rays
    }

    /// 累计样本数（每像素已完成样本层数）。
    #[must_use]
    pub const fn samples(&self) -> u64 {
        self.samples
    }

    /// 最近一次切片 / 整轮耗时（毫秒）。
    #[must_use]
    pub const fn last_round_ms(&self) -> f64 {
        self.last_round_ms
    }

    /// 最近一轮（或当前未完成样本层已追部分）覆盖像素数。
    #[must_use]
    pub const fn covered(&self) -> u64 {
        self.covered
    }

    /// 当前未完成样本层已追到的行数（`0` 表示无进行中分片）。
    #[must_use]
    pub const fn partial_rows(&self) -> u32 {
        self.partial_rows
    }

    /// 是否已有任何可解析进展（至少完成一个样本层或追到部分行）。
    #[must_use]
    pub const fn has_progress(&self) -> bool {
        self.samples > 0 || self.partial_rows > 0
    }

    /// 累加和（`w × h × 4`）。
    #[must_use]
    pub fn sums(&self) -> &[f32] {
        &self.sums
    }

    /// 当前累积画幅。
    #[must_use]
    pub const fn extent(&self) -> Extent2D {
        self.extent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extent() -> Extent2D {
        Extent2D {
            width: 4,
            height: 4,
        }
    }

    #[test]
    fn resolve_requires_at_least_one_round() {
        let accumulator = Accumulator::new();
        assert_eq!(accumulator.resolve().unwrap_err(), SoftError::NoRounds);
    }

    #[test]
    fn two_rounds_accumulate_and_resolve_to_background() {
        let scene = TraceScene::default();
        let camera = PinholeCamera::default();
        let params = PathParams::default();
        let mut accumulator = Accumulator::new();
        assert!(accumulator.prepare(extent()), "首次按画幅分配");
        assert!(!accumulator.prepare(extent()), "画幅没变不清空");
        accumulator
            .add_round(&scene, &camera, extent(), &params)
            .unwrap();
        accumulator
            .add_round(&scene, &camera, extent(), &params)
            .unwrap();
        assert_eq!(accumulator.rounds(), 2);
        assert_eq!(accumulator.samples(), 2);
        assert_eq!(accumulator.sums().len(), 4 * 4 * 4);
        let resolved = accumulator.resolve().unwrap();
        assert_eq!(resolved.extent(), extent());
        let background = scene.lighting().background;
        let pixel = resolved.pixel(0, 0).unwrap();
        assert!((pixel.r - background.r).abs() < 1e-6, "{pixel:?}");
        assert!((pixel.g - background.g).abs() < 1e-6);
        assert!((pixel.b - background.b).abs() < 1e-6);
    }

    #[test]
    fn sliced_layers_match_full_round_background() {
        let scene = TraceScene::default();
        let camera = PinholeCamera::default();
        let params = PathParams::default();
        let mut accumulator = Accumulator::new();
        assert!(accumulator.prepare(extent()));
        for y in 0..4 {
            accumulator
                .add_sample_rows_with_sampler(
                    &scene,
                    &camera,
                    extent(),
                    &params,
                    y..y + 1,
                    None,
                )
                .unwrap();
            assert!(accumulator.has_progress());
            let _ = accumulator.resolve().unwrap();
        }
        assert_eq!(accumulator.rounds(), 1);
        assert_eq!(accumulator.samples(), 1);
        assert_eq!(accumulator.partial_rows(), 0);
        let resolved = accumulator.resolve().unwrap();
        let background = scene.lighting().background;
        let pixel = resolved.pixel(1, 2).unwrap();
        assert!((pixel.r - background.r).abs() < 1e-6, "{pixel:?}");
    }

    #[test]
    fn resolve_after_one_of_two_sample_layers_is_allowed() {
        let scene = TraceScene::default();
        let camera = PinholeCamera::default();
        let params = PathParams::default().with_samples(2);
        let mut accumulator = Accumulator::new();
        assert!(accumulator.prepare(extent()));
        for y in 0..4 {
            accumulator
                .add_sample_rows_with_sampler(
                    &scene,
                    &camera,
                    extent(),
                    &params,
                    y..y + 1,
                    None,
                )
                .unwrap();
        }
        // 第一个样本层已完成但整轮（2 层）未完成：整幅解析不得误判无进展。
        assert_eq!(accumulator.samples(), 1);
        assert_eq!(accumulator.rounds(), 0);
        let resolved = accumulator.resolve().unwrap();
        let background = scene.lighting().background;
        let pixel = resolved.pixel(1, 2).unwrap();
        assert!((pixel.r - background.r).abs() < 1e-6, "{pixel:?}");
        for y in 0..4 {
            accumulator
                .add_sample_rows_with_sampler(
                    &scene,
                    &camera,
                    extent(),
                    &params,
                    y..y + 1,
                    None,
                )
                .unwrap();
        }
        assert_eq!(accumulator.samples(), 2);
        assert_eq!(accumulator.rounds(), 1);
        assert!(accumulator.resolve().is_ok());
    }
}