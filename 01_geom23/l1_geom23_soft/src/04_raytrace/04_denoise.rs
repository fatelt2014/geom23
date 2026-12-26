//! 边缘感知降噪：对路径追踪出的噪图做双边滤波（`软光栅.md` §6「降噪」）。
//!
//! 为什么放在 CPU 基线：路径追踪每像素样本数低时噪点集中在间接光上，GPU 内核要复用同一套
//! 参数与同一套判据，否则「CPU 与 GPU 同参数同图」这条口径当场失效。
//!
//! 口径：
//!
//! - **权重 = 空间高斯 × 颜色高斯**：颜色距离用 RGB 的欧氏距离，超过 `sigma_color` 的邻域贡献
//!   迅速衰减，所以边缘（亮度跳变）不会被抹平；
//! - 只滤 RGB，**alpha 原样保留**（alpha 是覆盖率不是颜色，滤它会把边缘扩散）；
//! - 单线程、按 `y` 外层 `x` 内层、邻居按固定顺序累加：同一输入必得同一输出（快照可比）；
//! - 不做时域累计、不做 A-trous 多级、不做法线/深度引导：那些要 G-buffer，属 GPU 内核期次。

use geom23_contracts::render::DenoiseSettings;

use crate::color::{ColorTarget, CHANNELS};
use crate::error::SoftError;
use crate::Result;

/// 降噪参数：判据取契约 `DenoiseSettings`（CPU 与 GPU 后处理同源），算法留本库。
///
/// 契约只放数据、非零/正有限校验留实现层（§10-3），所以 `validate` 仍在这里。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DenoiseParams {
    /// 跨 CPU/GPU 共用的降噪判据（唯一真值在契约）。
    pub settings: DenoiseSettings,
}

impl From<DenoiseSettings> for DenoiseParams {
    fn from(settings: DenoiseSettings) -> Self {
        Self { settings }
    }
}

impl DenoiseParams {
    /// 邻域半径（像素）。
    #[must_use]
    pub const fn radius(&self) -> u32 {
        self.settings.radius
    }

    /// 空间高斯标准差（像素）。
    #[must_use]
    pub const fn sigma_spatial(&self) -> f64 {
        self.settings.sigma_spatial
    }

    /// 颜色高斯标准差（RGB 欧氏距离）。
    #[must_use]
    pub const fn sigma_color(&self) -> f64 {
        self.settings.sigma_color
    }

    /// 迭代次数。
    #[must_use]
    pub const fn iterations(&self) -> u32 {
        self.settings.iterations
    }

    /// 改邻域半径。
    #[must_use]
    pub const fn with_radius(mut self, radius: u32) -> Self {
        self.settings.radius = radius;
        self
    }

    /// 改空间标准差。
    #[must_use]
    pub const fn with_sigma_spatial(mut self, sigma_spatial: f64) -> Self {
        self.settings.sigma_spatial = sigma_spatial;
        self
    }

    /// 改颜色标准差。
    #[must_use]
    pub const fn with_sigma_color(mut self, sigma_color: f64) -> Self {
        self.settings.sigma_color = sigma_color;
        self
    }

    /// 改迭代次数。
    #[must_use]
    pub const fn with_iterations(mut self, iterations: u32) -> Self {
        self.settings.iterations = iterations;
        self
    }

    /// 参数自检。
    pub fn validate(&self) -> Result<()> {
        if self.radius() == 0 {
            return Err(SoftError::Unsupported("soft: 降噪半径必须 >= 1"));
        }
        if self.iterations() == 0 {
            return Err(SoftError::Unsupported("soft: 降噪迭代次数必须 >= 1"));
        }
        if !(self.sigma_spatial().is_finite() && self.sigma_spatial() > 0.0) {
            return Err(SoftError::Unsupported("soft: sigma_spatial 必须是正有限数"));
        }
        if !(self.sigma_color().is_finite() && self.sigma_color() > 0.0) {
            return Err(SoftError::Unsupported("soft: sigma_color 必须是正有限数"));
        }
        Ok(())
    }

    /// 一次遍历的权重表：`(dx, dy, 空间权重)`，顺序固定。
    #[must_use]
    pub fn taps(&self) -> Vec<(i64, i64, f64)> {
        let radius = self.radius() as i64;
        let sigma_spatial = self.sigma_spatial();
        let denom = 2.0 * sigma_spatial * sigma_spatial;
        let mut taps = Vec::with_capacity(((2 * radius + 1) * (2 * radius + 1)) as usize);
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let distance = (dx * dx + dy * dy) as f64;
                taps.push((dx, dy, (-distance / denom).exp()));
            }
        }
        taps
    }
}

/// 一次降噪的统计（性能面板与验收共用）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DenoiseStats {
    /// 被滤过的像素数（每迭代累计）。
    pub pixels: u64,
    /// RGB 的平均绝对变化（每迭代累加后归一；判「有没有在动」用）。
    pub mean_abs_change: f64,
}

/// 对整张颜色目标做边缘感知降噪，原地写回。
pub fn denoise(target: &mut ColorTarget, params: &DenoiseParams) -> Result<DenoiseStats> {
    params.validate()?;
    let width = target.width() as usize;
    let height = target.height() as usize;
    if width == 0 || height == 0 {
        return Err(SoftError::ZeroExtent);
    }
    let taps = params.taps();
    let color_denom = 2.0 * params.sigma_color() * params.sigma_color();
    let mut stats = DenoiseStats::default();
    let mut change_total = 0.0f64;

    for _ in 0..params.iterations() {
        // 一次迭代读旧图、写新图：原地读写在窗口重叠时会互相污染，必须双缓冲。
        let source = target.texels().to_vec();
        let destination = target.texels_mut();
        let mut change = 0.0f64;
        for y in 0..height {
            for x in 0..width {
                let center = (y * width + x) * CHANNELS;
                let base = [
                    f64::from(source[center]),
                    f64::from(source[center + 1]),
                    f64::from(source[center + 2]),
                ];
                let mut sum = [0.0f64; 3];
                let mut total = 0.0f64;
                for (dx, dy, spatial) in &taps {
                    let nx = x as i64 + dx;
                    let ny = y as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let index = (ny as usize * width + nx as usize) * CHANNELS;
                    let neighbor = [
                        f64::from(source[index]),
                        f64::from(source[index + 1]),
                        f64::from(source[index + 2]),
                    ];
                    let dr = neighbor[0] - base[0];
                    let dg = neighbor[1] - base[1];
                    let db = neighbor[2] - base[2];
                    let distance = dr * dr + dg * dg + db * db;
                    let weight = spatial * (-distance / color_denom).exp();
                    for channel in 0..3 {
                        sum[channel] += neighbor[channel] * weight;
                    }
                    total += weight;
                }
                debug_assert!(total > 0.0, "中心像素自身权重恒为正");
                let inverse = 1.0 / total;
                for channel in 0..3 {
                    let filtered = (sum[channel] * inverse).clamp(0.0, 1.0);
                    change += (filtered - base[channel]).abs();
                    destination[center + channel] = filtered as f32;
                }
                // alpha 原样保留。
                destination[center + 3] = source[center + 3];
                stats.pixels += 1;
            }
        }
        change_total += change;
    }
    stats.mean_abs_change = change_total / (stats.pixels as f64 * 3.0).max(1.0);
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Color4;

    fn target(width: u32, height: u32) -> ColorTarget {
        ColorTarget::new(width, height).unwrap()
    }

    fn gray(value: f32) -> Color4 {
        Color4 {
            r: value,
            g: value,
            b: value,
            a: 1.0,
        }
    }

    #[test]
    fn a_flat_image_is_left_untouched() {
        let mut image = target(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                image.set_pixel(x, y, gray(0.5)).unwrap();
            }
        }
        let stats = denoise(&mut image, &DenoiseParams::default()).unwrap();
        assert_eq!(stats.pixels, 16);
        assert!(stats.mean_abs_change < 1e-9, "平图不该被改动");
        let pixel = image.pixel(0, 0).unwrap();
        assert!((pixel.r - 0.5).abs() < 1e-6);
    }

    #[test]
    fn noise_on_a_flat_field_is_reduced() {
        // 一条 0.4/0.6 交替的噪带：滤完应当更接近均值 0.5。
        let mut image = target(4, 1);
        for x in 0..4 {
            let value = if x % 2 == 0 { 0.4 } else { 0.6 };
            image.set_pixel(x, 0, gray(value)).unwrap();
        }
        let before: Vec<f32> = image.texels().to_vec();
        denoise(&mut image, &DenoiseParams::default()).unwrap();
        let spread = |data: &[f32]| {
            let values: Vec<f32> = data.chunks_exact(4).map(|texel| texel[0]).collect();
            let max = values.iter().cloned().fold(f32::MIN, f32::max);
            let min = values.iter().cloned().fold(f32::MAX, f32::min);
            max - min
        };
        assert!(
            spread(image.texels()) < spread(&before),
            "降噪后极差必须缩小"
        );
    }

    #[test]
    fn an_edge_survives_the_filter() {
        // 左半黑、右半白：颜色差 1.0 远超 sigma_color，边界两侧必须保持分明。
        let mut image = target(6, 3);
        for y in 0..3 {
            for x in 0..6 {
                let value = if x < 3 { 0.0 } else { 1.0 };
                image.set_pixel(x, y, gray(value)).unwrap();
            }
        }
        denoise(&mut image, &DenoiseParams::default()).unwrap();
        let left = image.pixel(2, 1).unwrap().r;
        let right = image.pixel(3, 1).unwrap().r;
        assert!(left < 0.05, "暗侧不该被提亮：{left}");
        assert!(right > 0.95, "亮侧不该被压暗：{right}");
    }

    #[test]
    fn alpha_is_preserved_exactly() {
        let mut image = target(3, 1);
        for x in 0..3 {
            image
                .set_pixel(
                    x,
                    0,
                    Color4 {
                        r: 0.2,
                        g: 0.4,
                        b: 0.6,
                        a: if x == 1 { 0.25 } else { 1.0 },
                    },
                )
                .unwrap();
        }
        denoise(&mut image, &DenoiseParams::default()).unwrap();
        assert_eq!(image.pixel(1, 0).unwrap().a, 0.25, "alpha 不参与滤波");
        assert_eq!(image.pixel(0, 0).unwrap().a, 1.0);
    }

    #[test]
    fn defaults_come_from_the_contract_denoise_settings() {
        let params = DenoiseParams::default();
        assert_eq!(
            params.settings,
            DenoiseSettings::default(),
            "CPU 与 GPU 后处理必须吃同一份判据，本库不另存同名真值"
        );
        assert_eq!(params.radius(), 2);
        assert_eq!(params.iterations(), 1);
        assert!(params.validate().is_ok());
        let from_contract = DenoiseParams::from(DenoiseSettings {
            radius: 3,
            iterations: 4,
            ..DenoiseSettings::default()
        });
        assert_eq!(from_contract.taps().len(), 49, "半径 3 = 7×7");
    }

    #[test]
    fn iterations_repeat_the_pass() {
        // 噪幅 0.04 远小于 sigma_color 0.1：属「噪」不属「边」，会被真的抹平。
        let mut once = target(4, 1);
        let mut twice = target(4, 1);
        for x in 0..4 {
            let value = if x % 2 == 0 { 0.48 } else { 0.52 };
            once.set_pixel(x, 0, gray(value)).unwrap();
            twice.set_pixel(x, 0, gray(value)).unwrap();
        }
        let single = denoise(&mut once, &DenoiseParams::default()).unwrap();
        let double = denoise(&mut twice, &DenoiseParams::default().with_iterations(2)).unwrap();
        assert_eq!(double.pixels, single.pixels * 2, "两轮 = 两次遍历");
        assert!(single.mean_abs_change > 0.0, "第一遍必须真的改了像素");
        assert!(
            double.mean_abs_change <= single.mean_abs_change,
            "第二遍改动不会更大（在收敛）：{} vs {}",
            double.mean_abs_change,
            single.mean_abs_change
        );
    }

    #[test]
    fn bad_params_are_rejected() {
        let mut image = target(2, 2);
        assert!(denoise(&mut image, &DenoiseParams::default().with_radius(0)).is_err());
        assert!(denoise(&mut image, &DenoiseParams::default().with_iterations(0)).is_err());
        assert!(denoise(&mut image, &DenoiseParams::default().with_sigma_color(0.0)).is_err());
        assert!(denoise(
            &mut image,
            &DenoiseParams::default().with_sigma_spatial(f64::NAN)
        )
        .is_err());
    }

    #[test]
    fn taps_are_the_full_window_in_a_fixed_order() {
        let taps = DenoiseParams::default().with_radius(1).taps();
        assert_eq!(taps.len(), 9, "半径 1 = 3×3");
        assert_eq!(taps[0].0, -1);
        assert_eq!(taps[0].1, -1);
        assert!((taps[4].2 - 1.0).abs() < 1e-12, "中心权重最大（=1）");
        assert!(taps[0].2 < taps[4].2, "越远的邻域权重越小");
    }

    #[test]
    fn deterministic_for_the_same_input() {
        let mut a = target(5, 4);
        let mut b = target(5, 4);
        for y in 0..4 {
            for x in 0..5 {
                let value = ((x * 7 + y * 13) % 5) as f32 / 4.0;
                a.set_pixel(x, y, gray(value)).unwrap();
                b.set_pixel(x, y, gray(value)).unwrap();
            }
        }
        denoise(&mut a, &DenoiseParams::default()).unwrap();
        denoise(&mut b, &DenoiseParams::default()).unwrap();
        assert_eq!(a.texels(), b.texels(), "同输入必须同输出");
    }
}
