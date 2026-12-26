//! 杂色类滤镜（`图像.md` §4 `filter`）。
//!
//! 三个都接通，随机源在**本模块自持**：`geom23_math` 还没有 `rng`，而过滤器必须做到
//! 「同 seed 同结果」（快照测试要比得下去），所以这里用一个固定算法的 xorshift64\*
//! 生成器，写清算法与种子推导，等 math 的 `rng` 落地后**整体替换实现、保留签名**。
//!
//! # 口径
//!
//! - 噪声量 `amount` 按 `0..=1` 归一，均匀分布在 `±amount/2`，高斯分布用同一 σ；
//! - `monochromatic` 为真时三通道共用一次抽样（PS 的「单色」）；
//! - alpha 不动；8 位 / 16 位深度按量化网格夹住（`BitDepth::is_float` 见 [`crate::mode`]）。

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;

// ---------------------------------------------------------------------------
// 需要补的 API（十行提醒，补齐后删掉本块）
// 1. `geom23_math::rng::Rng::new(seed)` + `next_f32()` / `next_normal()`：落地后把本文件的
//    `Xorshift64` 整块删掉，`AddNoise::apply` 改成注入 math 的生成器，签名不变。
// 2. 逐像素并行：`图像.md` §8 要求按行分块走 `job` 契约，需要 `geom23_contracts::job::Job`
//    的薄包装；届时中值 / 蒙尘的窗口统计可以按行并行。
// 3. 排序 / 选择：窗口中位数现在走「小窗口插入排序」，大半径可换 `geom23_math::sort` 的 select。
// ---------------------------------------------------------------------------

/// 确定性随机源（xorshift64\*，种子 0 会被替换成 1）。
struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// `0..1` 均匀。
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / (1_u32 << 24) as f32
    }

    /// 标准正态（Box–Muller，只取一支，调用两次不浪费）。
    fn next_normal(&mut self) -> f32 {
        let u1 = self.next_f32().max(1e-7);
        let u2 = self.next_f32();
        (-2.0 * u1.ln()).sqrt() * (core::f32::consts::TAU * u2).cos()
    }
}

/// 添加杂色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddNoise {
    /// 数量 0..=1。
    pub amount: f32,
    /// 是否高斯分布（否则均匀分布）。
    pub gaussian: bool,
    /// 是否单色（三通道同噪点）。
    pub monochromatic: bool,
    /// 随机种子，决定可复现性。
    pub seed: u64,
}

impl AddNoise {
    /// 应用：逐像素加噪（同 seed 同结果）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(0.0, 1.0);
        if amount <= 0.0 {
            return Ok(());
        }
        let layout = buf.desc().layout;
        let channels = layout.channels() as usize;
        let alpha_pos = layout.alpha_index();
        let clamp_output = !buf.desc().depth.is_float();
        let sigma = amount * 0.5;
        let mut rng = Xorshift64::new(self.seed);

        for pixel in buf.data_mut().chunks_exact_mut(channels) {
            let shared = if self.gaussian {
                rng.next_normal() * sigma
            } else {
                (rng.next_f32() - 0.5) * amount
            };
            for (channel, slot) in pixel.iter_mut().enumerate() {
                if alpha_pos == Some(channel) {
                    continue;
                }
                let offset = if self.monochromatic {
                    shared
                } else if self.gaussian {
                    rng.next_normal() * sigma
                } else {
                    (rng.next_f32() - 0.5) * amount
                };
                let value = *slot + offset;
                *slot = if clamp_output {
                    value.clamp(0.0, 1.0)
                } else {
                    value
                };
            }
        }
        Ok(())
    }
}

/// 中间值（中位数）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Median {
    /// 半径，像素。
    pub radius: f32,
}

impl Median {
    /// 应用：窗口内逐通道取中位数。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let radius = self.radius.max(0.0).round() as i64;
        if radius <= 0 {
            return Ok(());
        }
        median_filter(buf, radius, None)
    }
}

/// 蒙尘与划痕。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DustScratches {
    /// 半径，像素。
    pub radius: f32,
    /// 阈值 0..=1。
    pub threshold: f32,
}

impl DustScratches {
    /// 应用：只把「偏离窗口中位数超过阈值」的像素换成中位数（保留正常细节）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let radius = self.radius.max(0.0).round() as i64;
        if radius <= 0 {
            return Ok(());
        }
        median_filter(buf, radius, Some(self.threshold.clamp(0.0, 1.0)))
    }
}

/// 中位数滤波：`threshold` 为 `None` 时整块替换，为 `Some(t)` 时只替换超出阈值的通道。
fn median_filter(buf: &mut ImageBuffer, radius: i64, threshold: Option<f32>) -> Result<()> {
    let channels = buf.channels() as usize;
    if channels == 0 {
        return Err(ImageError::Unsupported("中位数滤波要求至少一个通道"));
    }
    let width = buf.width() as i64;
    let height = buf.height() as i64;
    let source = buf.data().to_vec();
    let window_side = (2 * radius + 1) as usize;
    let mut window = Vec::with_capacity(window_side * window_side);

    for y in 0..height {
        for x in 0..width {
            let base = (y * width + x) as usize * channels;
            for channel in 0..channels {
                window.clear();
                for dy in -radius..=radius {
                    let sy = (y + dy).clamp(0, height - 1);
                    for dx in -radius..=radius {
                        let sx = (x + dx).clamp(0, width - 1);
                        window.push(source[(sy * width + sx) as usize * channels + channel]);
                    }
                }
                window.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
                let median = window[window.len() / 2];
                let current = source[base + channel];
                let replace = match threshold {
                    None => true,
                    Some(limit) => (current - median).abs() > limit,
                };
                if replace {
                    buf.data_mut()[base + channel] = median;
                }
            }
        }
    }
    Ok(())
}

/// 灰度板按 `layer` 的 alpha 一起处理（杂色不该染到透明像素上时由调用方先剔除）。
///
/// 保留这个入口是给 layers 侧「只对不透明区域加噪」用的薄封装：它不改 alpha，
/// 只按 alpha 缩放噪声幅度。
pub fn noise_scaled_by_alpha(noise: &AddNoise, buf: &mut ImageBuffer) -> Result<()> {
    if buf.desc().layout != ChannelLayout::Rgba || buf.desc().depth != BitDepth::F32 {
        return Err(ImageError::Unsupported(
            "按 alpha 缩放噪声要求 RGBA / F32 缓冲",
        ));
    }
    let before = buf.data().to_vec();
    noise.apply(buf)?;
    let channels = buf.channels() as usize;
    for (index, pixel) in buf.data_mut().chunks_exact_mut(channels).enumerate() {
        let alpha = pixel[3].clamp(0.0, 1.0);
        for channel in 0..3 {
            let base = before[index * channels + channel];
            pixel[channel] = base + (pixel[channel] - base) * alpha;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use geom23_contracts::base::Extent2D;

    fn desc(layout: ChannelLayout, width: u32, height: u32, depth: BitDepth) -> ImageDesc {
        ImageDesc::new(Extent2D { width, height }, layout, depth)
    }

    #[test]
    fn add_noise_is_reproducible_and_bounded() {
        let mut first = ImageBuffer::filled(desc(ChannelLayout::Rgb, 4, 4, BitDepth::F32), 0.5);
        let mut second = first.clone();
        let noise = AddNoise {
            amount: 0.2,
            gaussian: true,
            monochromatic: true,
            seed: 7,
        };
        noise.apply(&mut first).expect("噪声");
        noise.apply(&mut second).expect("噪声");
        assert_eq!(first, second, "同 seed 必须同结果");
        assert_ne!(
            first.data(),
            ImageBuffer::filled(desc(ChannelLayout::Rgb, 4, 4, BitDepth::F32), 0.5).data()
        );
        for pixel in first.data().chunks_exact(3) {
            assert!((0.0..=1.0).contains(&pixel[0]), "F32 也不越界太多");
        }
    }

    #[test]
    fn monochromatic_noise_is_shared_across_channels() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Rgb, 3, 3, BitDepth::F32), 0.5);
        AddNoise {
            amount: 0.2,
            gaussian: false,
            monochromatic: true,
            seed: 3,
        }
        .apply(&mut buf)
        .expect("单色噪声");
        for pixel in buf.data().chunks_exact(3) {
            assert!((pixel[0] - pixel[1]).abs() < 1e-6);
            assert!((pixel[1] - pixel[2]).abs() < 1e-6);
        }
    }

    #[test]
    fn alpha_is_untouched() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Rgba, 2, 2, BitDepth::F32), 0.5);
        AddNoise {
            amount: 0.3,
            gaussian: true,
            monochromatic: false,
            seed: 11,
        }
        .apply(&mut buf)
        .expect("噪声");
        for pixel in buf.data().chunks_exact(4) {
            assert_eq!(pixel[3], 0.5, "alpha 不动");
        }
    }

    #[test]
    fn median_removes_a_hot_pixel() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Gray, 5, 5, BitDepth::F32), 0.5);
        buf.data_mut()[12] = 1.0;
        Median { radius: 1.0 }.apply(&mut buf).expect("中值");
        assert!((buf.data()[12] - 0.5).abs() < 1e-6, "孤立亮点被抹掉");
        assert!((buf.data()[0] - 0.5).abs() < 1e-6, "平坦区保持");
    }

    #[test]
    fn dust_and_scratches_keeps_small_detail() {
        let mut buf = ImageBuffer::filled(desc(ChannelLayout::Gray, 5, 5, BitDepth::F32), 0.5);
        buf.data_mut()[12] = 1.0;
        buf.data_mut()[6] = 0.55;
        DustScratches {
            radius: 1.0,
            threshold: 0.2,
        }
        .apply(&mut buf)
        .expect("蒙尘");
        assert!((buf.data()[12] - 0.5).abs() < 1e-6, "大偏差被抹掉");
        assert!((buf.data()[6] - 0.55).abs() < 1e-6, "小偏差保留");
    }

    #[test]
    fn noise_scaled_by_alpha_requires_rgba_f32() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb, 1, 1, BitDepth::F32));
        let noise = AddNoise {
            amount: 0.1,
            gaussian: false,
            monochromatic: false,
            seed: 1,
        };
        assert!(matches!(
            noise_scaled_by_alpha(&noise, &mut buf),
            Err(ImageError::Unsupported(_))
        ));
    }
}
