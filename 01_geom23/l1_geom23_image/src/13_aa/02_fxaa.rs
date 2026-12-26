// 代码风格鸿蒙化
// USD 未涉及：FXAA 是屏幕空间后处理，不读写 USD 场景。
//! FXAA（屏幕空间快速抗锯齿，迁自引擎 V2 `23_aa::05_fxaa`）：
//! - 按 sRGB 显示空间亮度做四邻域对比度筛选，低于阈值直接跳过，避免整幅变糊；
//! - Sobel 梯度求边缘切线，沿切线两侧双线性采样后与中心按强度混合；
//! - `subpixel` 限制最大混合量，越强边缘越平滑、弱细节保留更多。
//!
//! 性能口径：整幅按行带多线程（scoped threads），每带只维持「上 / 中 / 下」三行 sRGB
//! 滑动行缓冲（约 `3 × w × 16` 字节，驻留 L2），单趟流式读线性源、写线性输出——不再为
//! 整条行带建 `w × h × 4` 的 sRGB 副本，也不再把源帧整幅拷进输出后再原地改写（内存流量
//! 从 ~5 趟降到 2 趟：读源 1 趟 + 写输出 1 趟）。sRGB 传递函数走 4096 段线性插值 LUT
//! （误差 < 1e-6）；未被边缘处理的像素保持原线性值（不再做一次 sRGB→线性往返）。

use crate::buffer::ImageBuffer;
use crate::transfer::{linear_to_srgb_lut, srgb_to_linear_lut};

/// FXAA 参数（默认口径：`threshold = 0.06`、`subpixel = 0.75`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxaaParams {
    /// 边缘对比度阈值（显示空间亮度差）。
    pub threshold: f32,
    /// 亚像素上限 0..=1（越大越保守）。
    pub subpixel: f32,
}

impl Default for FxaaParams {
    fn default() -> Self {
        Self {
            threshold: 0.06,
            subpixel: 0.75,
        }
    }
}

/// 用默认参数对图像原地做 FXAA（显示空间检测 + 混合，结果转回线性缓冲）。
pub fn apply(image: &mut ImageBuffer) {
    apply_with_params(image, &FxaaParams::default());
}

fn worker_count(bands: usize) -> usize {
    let cpus = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 16);
    cpus.min(bands).max(1)
}

/// 把一行线性像素转成 sRGB 写进行缓冲（alpha 原样保留）。
#[inline]
fn convert_row_to_srgb(source: &[f32], out: &mut [f32]) {
    for (input, output) in source.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        output[0] = linear_to_srgb_lut(input[0].clamp(0.0, 1.0));
        output[1] = linear_to_srgb_lut(input[1].clamp(0.0, 1.0));
        output[2] = linear_to_srgb_lut(input[2].clamp(0.0, 1.0));
        output[3] = input[3];
    }
}

#[inline]
fn luma(px: &[f32]) -> f32 {
    0.299 * px[0] + 0.587 * px[1] + 0.114 * px[2]
}

#[inline]
fn mix4(a: &[f32], b: &[f32], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// 处理一个固定行带：`source` 为整幅线性源，`output` 只含本带的输出行（`y_start..y_end`）。
///
/// 行带内逐行推进，sRGB 只保留当前行及上下各一行的滑动缓冲（边缘像素的 Sobel 邻域与
/// 双线性采样最多读到上下各一行），未命中阈值的像素把原线性值写回输出。
#[allow(clippy::too_many_arguments)]
fn process_fxaa_band(
    y_start: usize,
    y_end: usize,
    width: usize,
    height: usize,
    source: &[f32],
    output: &mut [f32],
    threshold: f32,
    subpixel: f32,
) {
    let row_floats = width * 4;
    let mut above = vec![0.0_f32; row_floats];
    let mut mid = vec![0.0_f32; row_floats];
    let mut below = vec![0.0_f32; row_floats];
    let row_of_source = |row: usize| -> &[f32] {
        &source[row * row_floats..(row + 1) * row_floats]
    };
    convert_row_to_srgb(row_of_source(y_start.saturating_sub(1)), &mut above);
    convert_row_to_srgb(row_of_source(y_start), &mut mid);
    convert_row_to_srgb(row_of_source((y_start + 1).min(height - 1)), &mut below);

    for local_y in 0..(y_end - y_start) {
        let y = y_start + local_y;
        let out_row = &mut output[local_y * row_floats..(local_y + 1) * row_floats];
        let center_row = &source[y * row_floats..(y + 1) * row_floats];
        let sample = |u: f32, v: f32| -> [f32; 4] {
            let sx = u.clamp(0.0, (width - 1) as f32);
            let sy = v.clamp(0.0, (height - 1) as f32);
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(width - 1);
            let y1 = (y0 + 1).min(height - 1);
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let row = |yy: usize| -> &[f32] {
                if yy < y {
                    &above
                } else if yy == y {
                    &mid
                } else {
                    &below
                }
            };
            let top_row = mix4(
                &row(y0)[x0 * 4..x0 * 4 + 4],
                &row(y0)[x1 * 4..x1 * 4 + 4],
                fx,
            );
            let bottom_row = mix4(
                &row(y1)[x0 * 4..x0 * 4 + 4],
                &row(y1)[x1 * 4..x1 * 4 + 4],
                fx,
            );
            mix4(&top_row, &bottom_row, fy)
        };
        for x in 0..width {
            let o = x * 4;
            let xl = x.saturating_sub(1) * 4;
            let xr = (x + 1).min(width - 1) * 4;
            let n = luma(&above[o..o + 4]);
            let s = luma(&below[o..o + 4]);
            let e = luma(&mid[xr..xr + 4]);
            let w = luma(&mid[xl..xl + 4]);
            let contrast = n.max(s).max(e).max(w) - n.min(s).min(e).min(w);
            if contrast < threshold {
                out_row[o..o + 4].copy_from_slice(&center_row[o..o + 4]);
                continue;
            }
            let nw = luma(&above[xl..xl + 4]);
            let ne = luma(&above[xr..xr + 4]);
            let sw = luma(&below[xl..xl + 4]);
            let se = luma(&below[xr..xr + 4]);
            let gx = (ne + 2.0 * e + se) - (nw + 2.0 * w + sw);
            let gy = (sw + 2.0 * s + se) - (nw + 2.0 * n + ne);
            let len = (gx * gx + gy * gy).sqrt();
            if len < 1e-6 {
                out_row[o..o + 4].copy_from_slice(&center_row[o..o + 4]);
                continue;
            }
            let (tx, ty) = (-gy / len, gx / len);
            let p1 = sample(x as f32 + tx, y as f32 + ty);
            let p2 = sample(x as f32 - tx, y as f32 - ty);
            let along = mix4(&p1, &p2, 0.5);
            let strength = (contrast / (4.0 * threshold)).clamp(0.0, 1.0);
            let t = 0.5 * strength * (1.0 - 0.5 * subpixel);
            let mixed = mix4(&mid[o..o + 4], &along, t);
            out_row[o] = srgb_to_linear_lut(mixed[0].clamp(0.0, 1.0));
            out_row[o + 1] = srgb_to_linear_lut(mixed[1].clamp(0.0, 1.0));
            out_row[o + 2] = srgb_to_linear_lut(mixed[2].clamp(0.0, 1.0));
            out_row[o + 3] = mixed[3];
        }
        if local_y + 1 < y_end - y_start {
            // 滑动窗口下移一行：above ← mid ← below，再补最后一行。
            std::mem::swap(&mut above, &mut mid);
            std::mem::swap(&mut mid, &mut below);
            convert_row_to_srgb(row_of_source((y + 2).min(height - 1)), &mut below);
        }
    }
}

/// 用显式参数做 FXAA（单测 / 诊断用）。
pub fn apply_with_params(image: &mut ImageBuffer, params: &FxaaParams) {
    let width = image.width();
    let height = image.height();
    let threshold = params.threshold.clamp(0.0, 0.5);
    if width < 3 || height < 3 || threshold >= 0.5 {
        return;
    }
    // 原地路径先把线性源拷一份：边缘像素的双线性采样要读上下各一行，就地写会污染相邻行。
    let source = image.data().to_vec();
    apply_linear_with_params(&source, image.data_mut(), width, height, params);
}

/// 从独立线性源缓冲直接生成 FXAA 后的线性输出。
///
/// 与先把颜色目标复制到 `ImageBuffer`、再原地执行 [`apply`] 的结果一致（逐字节相同），
/// 但单趟完成读源 + 边缘检测 + 混合 + 写输出，非边缘像素直接由源行写回。
pub fn apply_linear(source: &[f32], output: &mut [f32], width: u32, height: u32) {
    apply_linear_with_params(
        source,
        output,
        width,
        height,
        &FxaaParams::default(),
    );
}

/// 同 [`apply_linear`]，但可显式指定 FXAA 参数。
pub fn apply_linear_with_params(
    source: &[f32],
    output: &mut [f32],
    width: u32,
    height: u32,
    params: &FxaaParams,
) {
    let width = width as usize;
    let height = height as usize;
    let threshold = params.threshold.clamp(0.0, 0.5);
    let subpixel = params.subpixel.clamp(0.0, 1.0);
    if width < 3 || height < 3 || threshold >= 0.5 {
        return;
    }
    let row_floats = width * 4;
    let required = height * row_floats;
    if source.len() < required || output.len() < required {
        return;
    }

    let workers = worker_count(height);
    let band_rows = height.div_ceil(workers).max(1);
    let band_count = height.div_ceil(band_rows);
    let mut output_bands: Vec<&mut [f32]> = output
        .chunks_mut(band_rows * row_floats)
        .collect();
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(band_count);
        for (band, slot) in output_bands.iter_mut().take(band_count).enumerate() {
            let y_start = band * band_rows;
            let y_end = (y_start + band_rows).min(height);
            let output_band = std::mem::take(slot);
            handles.push(scope.spawn(move || {
                process_fxaa_band(
                    y_start,
                    y_end,
                    width,
                    height,
                    source,
                    output_band,
                    threshold,
                    subpixel,
                );
            }));
        }
        for handle in handles {
            handle.join().unwrap_or_else(|error| {
                panic!("FXAA 行带处理线程失败: {error:?}");
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    #[test]
    fn diagonal_step_edge_gets_intermediate_pixels() {
        let extent = Extent2D {
            width: 16,
            height: 16,
        };
        let mut texels = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16 {
            for x in 0..16 {
                // 斜向台阶边缘（锯齿最典型的形态）。
                let value = if x + y < 15 { 0.0 } else { 1.0 };
                texels.extend_from_slice(&[value, value, value, 1.0]);
            }
        }
        let mut image = ImageBuffer::from_texels(extent, 4, &texels).expect("图像");
        let before = image.data().to_vec();
        apply_with_params(
            &mut image,
            &FxaaParams {
                threshold: 0.06,
                subpixel: 0.75,
            },
        );
        let changed = image
            .data()
            .chunks_exact(4)
            .zip(before.chunks_exact(4))
            .filter(|(after, before)| (after[0] - before[0]).abs() > 1e-4)
            .count();
        assert!(changed > 0, "斜向锯齿边缘应被 FXAA 混合");
        // 远离边缘的暗区 / 亮区不应被整幅模糊。
        assert!((image.data()[(2 * 16 + 2) * 4] - 0.0).abs() < 1e-5);
        assert!((image.data()[(14 * 16 + 14) * 4] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn linear_source_fused_output_matches_in_place_fxaa() {
        let extent = Extent2D {
            width: 16,
            height: 16,
        };
        let mut texels = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16 {
            for x in 0..16 {
                let value = if x + y < 15 { 0.0 } else { 1.0 };
                texels.extend_from_slice(&[value, value * 0.5, value * 0.25, 1.0]);
            }
        }
        let mut in_place = ImageBuffer::from_texels(extent, 4, &texels).expect("图像");
        apply(&mut in_place);

        let mut fused = vec![0.0_f32; texels.len()];
        apply_linear(&texels, &mut fused, 16, 16);
        assert_eq!(in_place.data(), fused.as_slice());
    }
}
