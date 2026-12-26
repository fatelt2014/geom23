// 代码风格鸿蒙化
// USD 未涉及：光晕后处理只读线性颜色目标与 SDK `EmissiveMask`（自发光种子 + 覆盖标记），不读写 USD。
//! 自发光光晕（迁自 V2 `03_product/renderer/raster/render/cpu/08_bloom.rs`）。
//!
//! 流程与 V2 `glowPass` + `bloomOver` 同口径：
//! 1. 种子取逐像素 [`EmissiveMask`]（可见自发光片元的线性自发光色；非自发光高光不做种子）；
//! 2. 2×2 下采样到半分辨率；
//! 3. 横 / 竖各两趟 box blur（半径 `radius / 2` 与 `radius / 4`，共 4 趟）；
//! 4. 双线性叠回主缓冲，**自发光覆盖像素（`cover != 0`）不叠**，其余像素加性叠加（含被普通几何
//!    覆盖的背景像素，与 V2 只按 emissive 掩码过滤一致），强度 `strength`，最后 clamp 到 `0..=1`。
//!
//! 性能口径：下采样、横向模糊、纵向模糊和主画幅叠加均按行/列分块并行；`half` 与 `scratch`
//! 由调用方跨帧复用，避免每帧重新分配半幅图像和首次触页。

use std::thread::scope;

use crate::color::ColorTarget;
use crate::shaded::pixel_shaded::EmissiveMask;

/// Bloom 半分辨率缓冲；尺寸变化时才重新分配。
#[derive(Default)]
pub struct BloomBuffers {
    half: Vec<f32>,
    scratch: Vec<f32>,
}

impl BloomBuffers {
    /// 创建空缓冲（首次处理时按画幅分配）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 确保两块缓冲能容纳 `w * h * 3` 个 f32。
    fn prepare(&mut self, w: usize, h: usize) {
        let required = w.saturating_mul(h).saturating_mul(3);
        self.half.resize(required, 0.0);
        self.scratch.resize(required, 0.0);
    }
}

/// 把自发光光晕加性叠回 `color`；`mask.cover() != 0` 的像素不叠（V2 `cover` 同口径）。
///
/// `radius` 是主画幅像素半径（引擎默认 16），`strength` 是叠加强度（引擎默认 0.85）。
pub fn over(color: &mut ColorTarget, mask: &EmissiveMask, radius: usize, strength: f32) {
    let mut buffers = BloomBuffers::new();
    over_buffered(color, mask, radius, strength, &mut buffers);
}

/// 同 [`over`]，但复用调用方提供的半幅 / 模糊临时缓冲。
///
/// 缓冲内容会在每帧完整覆写，因此不需要在帧间清零；尺寸变化时自动扩容。
pub fn over_buffered(
    color: &mut ColorTarget,
    mask: &EmissiveMask,
    radius: usize,
    strength: f32,
    buffers: &mut BloomBuffers,
) {
    let w = color.width() as usize;
    let h = color.height() as usize;
    if w < 2 || h < 2 {
        return;
    }
    let seed = mask.seed();
    let cover = mask.cover();
    if seed.len() < w * h * 3 || cover.len() < w * h {
        return;
    }
    if !seed.iter().any(|value| *value > 0.0) {
        return;
    }
    let hw = (w / 2).max(1);
    let hh = (h / 2).max(1);
    buffers.prepare(hw, hh);
    let half = &mut buffers.half;
    let scratch = &mut buffers.scratch;

    downsample_rows(seed, half, w, h, hw, hh);
    let r1 = (radius / 2).max(1);
    let r2 = (radius / 4).max(1);
    blur_horizontal_parallel(half, scratch, hw, hh, r1);
    blur_vertical_parallel(scratch, half, hw, hh, r1);
    blur_horizontal_parallel(half, scratch, hw, hh, r2);
    blur_vertical_parallel(scratch, half, hw, hh, r2);

    let texels = color.texels_mut();
    // 主画幅叠加按行带并行（各带独占自己的行，半分辨率图只读，结果与单线程逐像素一致）。
    let row_floats = w * 4;
    let threads = bloom_threads();
    let band_rows = (h / (threads * 2)).max(1).min(h);
    let band_floats = band_rows * row_floats;
    let combine_band = |y_start: usize, band: &mut [f32]| {
        let rows = band.len() / row_floats;
        for local_y in 0..rows {
            let y = y_start + local_y;
            // 半分辨率像素中心偏移：主画幅 (x, y) 对应半图坐标 (x*0.5 - 0.25, y*0.5 - 0.25)。
            let fy = (y as f32 * 0.5 - 0.25).max(0.0);
            let y0 = (fy as usize).min(hh - 1);
            let y1 = (y0 + 1).min(hh - 1);
            let ay = (fy - y0 as f32).clamp(0.0, 1.0);
            let wy0 = 1.0 - ay;
            let row = y * w;
            let row_band = &mut band[local_y * row_floats..(local_y + 1) * row_floats];
            for x in 0..w {
                let i = row + x;
                if cover[i] != 0 {
                    continue;
                }
                let fx = (x as f32 * 0.5 - 0.25).max(0.0);
                let x0 = (fx as usize).min(hw - 1);
                let x1 = (x0 + 1).min(hw - 1);
                let ax = (fx - x0 as f32).clamp(0.0, 1.0);
                let wx0 = 1.0 - ax;
                let o00 = (y0 * hw + x0) * 3;
                let o10 = (y0 * hw + x1) * 3;
                let o01 = (y1 * hw + x0) * 3;
                let o11 = (y1 * hw + x1) * 3;
                let base = x * 4;
                for c in 0..3 {
                    let top = half[o00 + c] * wx0 + half[o10 + c] * ax;
                    let bottom = half[o01 + c] * wx0 + half[o11 + c] * ax;
                    let add = (top * wy0 + bottom * ay) * strength;
                    if add <= 0.004 {
                        continue;
                    }
                    let index = base + c;
                    row_band[index] = (row_band[index] + add).min(1.0);
                }
            }
        }
    };
    if threads <= 1 || h < 16 {
        combine_band(0, texels);
    } else {
        let queue: Vec<(usize, &mut [f32])> = texels
            .chunks_mut(band_floats)
            .enumerate()
            .map(|(band, chunk)| (band * band_rows, chunk))
            .collect();
        let queue = std::sync::Mutex::new(queue);
        let workers = threads.min(queue.lock().map(|q| q.len()).unwrap_or(1)).max(1);
        scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let next = queue.lock().ok().and_then(|mut queue| queue.pop());
                    let Some((y_start, band)) = next else {
                        break;
                    };
                    combine_band(y_start, band);
                });
            }
        });
    }
}

fn bloom_threads() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 8)
}

/// 2×2 盒式下采样；输出行带可并行，每个输出像素的 4 个输入样本求和顺序固定。
fn downsample_rows(
    seed: &[f32],
    half: &mut [f32],
    w: usize,
    h: usize,
    hw: usize,
    hh: usize,
) {
    let row_floats = hw * 3;
    let threads = bloom_threads().min(hh).max(1);
    let band_rows = hh.div_ceil(threads);
    if threads <= 1 {
        downsample_row_range(seed, half, w, h, hw, 0, hh);
        return;
    }
    let mut chunks = half.chunks_mut(band_rows * row_floats);
    scope(|scope| {
        for band in 0..threads {
            let y_start = band * band_rows;
            let y_end = (y_start + band_rows).min(hh);
            let Some(output) = chunks.next() else { break };
            scope.spawn(move || {
                let mut local_index = 0;
                for y in y_start..y_end {
                    for x in 0..hw {
                        let y0 = y * 2;
                        let y1 = (y * 2 + 1).min(h - 1);
                        let x0 = x * 2;
                        let x1 = (x * 2 + 1).min(w - 1);
                        for c in 0..3 {
                            let a = seed[(y0 * w + x0) * 3 + c];
                            let b = seed[(y0 * w + x1) * 3 + c];
                            let d = seed[(y1 * w + x0) * 3 + c];
                            let e = seed[(y1 * w + x1) * 3 + c];
                            output[local_index] = (a + b + d + e) * 0.25;
                            local_index += 1;
                        }
                    }
                }
            });
        }
    });
}

fn downsample_row_range(
    seed: &[f32],
    half: &mut [f32],
    w: usize,
    h: usize,
    hw: usize,
    y_start: usize,
    y_end: usize,
) {
    for y in y_start..y_end {
        let y0 = y * 2;
        let y1 = (y * 2 + 1).min(h - 1);
        for x in 0..hw {
            let x0 = x * 2;
            let x1 = (x * 2 + 1).min(w - 1);
            for c in 0..3 {
                let a = seed[(y0 * w + x0) * 3 + c];
                let b = seed[(y0 * w + x1) * 3 + c];
                let d = seed[(y1 * w + x0) * 3 + c];
                let e = seed[(y1 * w + x1) * 3 + c];
                half[(y * hw + x) * 3 + c] = (a + b + d + e) * 0.25;
            }
        }
    }
}

/// 横向滑动盒模糊：按输出行分块；每行三个颜色通道各自独立，求和/更新顺序与单线程一致。
fn blur_horizontal_parallel(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r.max(1);
    let inv = 1.0 / (2 * r + 1) as f32;
    let row_len = w * 3;
    let threads = bloom_threads().min(h).max(1);
    let band_rows = h.div_ceil(threads);
    if threads <= 1 {
        blur_horizontal_range(src, dst, w, 0, h, r, inv);
        return;
    }
    let mut chunks = dst.chunks_mut(band_rows * row_len);
    scope(|scope| {
        for band in 0..threads {
            let y_start = band * band_rows;
            let y_end = (y_start + band_rows).min(h);
            let Some(output) = chunks.next() else { break };
            scope.spawn(move || {
                blur_horizontal_range(src, output, w, y_start, y_end, r, inv);
            });
        }
    });
}

fn blur_horizontal_range(
    src: &[f32],
    dst: &mut [f32],
    w: usize,
    y_start: usize,
    y_end: usize,
    r: usize,
    inv: f32,
) {
    let row_len = w * 3;
    for y in y_start..y_end {
        let src_row = y * row_len;
        let dst_local = (y - y_start) * row_len;
        for c in 0..3 {
            let mut acc = (r + 1) as f32 * src[src_row + c];
            for x in 1..=r.min(w - 1) {
                acc += src[src_row + x * 3 + c];
            }
            for x in 0..w {
                dst[dst_local + x * 3 + c] = acc * inv;
                let add_x = (x + r + 1).min(w - 1);
                let sub_x = x.saturating_sub(r);
                acc += src[src_row + add_x * 3 + c]
                    - src[src_row + sub_x * 3 + c];
            }
        }
    }
}

/// 纵向滑动盒模糊：按连续列组并行。
///
/// 每个线程独占自己的输出列段；源图只读，列段在每一行中互不重叠。每列的累加初值和
/// 滑动更新顺序与原单线程实现完全相同（沿 y 递增）。
fn blur_vertical_parallel(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let r = r.max(1);
    let inv = 1.0 / (2 * r + 1) as f32;
    let row_len = w * 3;
    let requested_threads = bloom_threads().min(w).max(1);
    let col_width = w.div_ceil(requested_threads);
    let col_count = w.div_ceil(col_width);

    let mut row_chunks: Vec<Vec<&mut [f32]>> = dst
        .chunks_exact_mut(row_len)
        .map(|row| row.chunks_mut(col_width * 3).collect())
        .collect();
    let mut columns: Vec<Vec<&mut [f32]>> = (0..col_count)
        .map(|_| Vec::with_capacity(h))
        .collect();
    for y in 0..h {
        for band in 0..col_count {
            let chunk = std::mem::take(&mut row_chunks[y][band]);
            columns[band].push(chunk);
        }
    }
    drop(row_chunks);

    scope(|scope| {
        for (band, mut out_rows) in columns.into_iter().enumerate() {
            let x_start = band * col_width;
            let width_cols = (w - x_start).min(col_width);
            scope.spawn(move || {
                let channel_count = width_cols * 3;
                let mut acc = vec![0.0_f32; channel_count];

                // 顶部边缘钳制：第 0 行重复 r+1 次，随后叠加 1..=r 的真实行。
                for lx in 0..width_cols {
                    for c in 0..3 {
                        acc[lx * 3 + c] =
                            (r + 1) as f32 * src[(x_start + lx) * 3 + c];
                    }
                }
                for y in 1..=r.min(h - 1) {
                    let base = y * row_len;
                    for lx in 0..width_cols {
                        for c in 0..3 {
                            acc[lx * 3 + c] += src[base + (x_start + lx) * 3 + c];
                        }
                    }
                }

                for y in 0..h {
                    let out_row = &mut out_rows[y];
                    for lx in 0..width_cols {
                        for c in 0..3 {
                            out_row[lx * 3 + c] = acc[lx * 3 + c] * inv;
                        }
                    }

                    let add_y = (y + r + 1).min(h - 1);
                    let sub_y = y.saturating_sub(r);
                    let add_base = add_y * row_len;
                    let sub_base = sub_y * row_len;
                    for lx in 0..width_cols {
                        for c in 0..3 {
                            let index = (x_start + lx) * 3 + c;
                            acc[lx * 3 + c] +=
                                src[add_base + index] - src[sub_base + index];
                        }
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::{Color4, Extent2D};

    fn target(extent: Extent2D) -> ColorTarget {
        let mut color = ColorTarget::from_extent(extent).unwrap();
        color.clear(Color4 {
            r: 0.2,
            g: 0.2,
            b: 0.2,
            a: 1.0,
        });
        color
    }

    #[test]
    fn emissive_mask_seeds_bloom_and_cover_blocks_add_on_emissive_pixels() {
        let extent = Extent2D {
            width: 24,
            height: 24,
        };
        let mut color = target(extent);
        let mut mask = EmissiveMask::new(extent);
        // 6×6 自发光块（半分辨率 3×3 个种子，光晕在半径 8/4 的模糊后仍有可测溢出）。
        for y in 10..16 {
            for x in 10..16 {
                mask.record(x, y, [1.0, 0.5, 0.25]);
            }
        }
        over(&mut color, &mask, 16, 0.85);
        let at = |x: u32, y: u32| color.pixel(x, y).unwrap();
        let center = at(12, 12);
        let neighbor = at(17, 12);
        assert!(
            (center.r - 0.2).abs() < 1.0e-5,
            "自发光覆盖像素不再叠光晕：{center:?}"
        );
        assert!(
            neighbor.r > 0.2 + 1.0e-4 && neighbor.r > neighbor.g && neighbor.g > neighbor.b,
            "光晕溢出自发光掩码外：{neighbor:?}"
        );
    }

    #[test]
    fn bright_pixels_without_emissive_mask_produce_no_bloom() {
        let extent = Extent2D {
            width: 24,
            height: 24,
        };
        let mut color = target(extent);
        color.clear(Color4 {
            r: 0.95,
            g: 0.95,
            b: 0.95,
            a: 1.0,
        });
        let before = color.clone();
        let mask = EmissiveMask::new(extent);
        over(&mut color, &mask, 16, 0.85);
        assert_eq!(color, before, "无自发光掩码的普通高光不应发光");
    }
}
