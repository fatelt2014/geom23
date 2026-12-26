//! 模糊类滤镜（`图像.md` §4 `filter`）。
//!
//! 高斯（可分离两次一维卷积）、动感（按角度多点积分）、径向（缩放 / 旋转多点积分）都接通；
//! 后两者按 `bilinear_read` 采样后归一，属于「同一套核」的多点近似，不另写插值。
//!
//! 未接通：无。`MotionBlur` / `RadialBlur` 的档数随强度上升，强度为 0 时原样返回。

use crate::buffer::ImageBuffer;
use crate::error::Result;

/// 高斯模糊。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaussianBlur {
    /// 半径，像素（取整后使用）。
    pub radius: f32,
    /// 标准差；`<= 0` 时按 `radius / 3` 兜底（Photoshop 的经验值）。
    pub sigma: f32,
}

impl GaussianBlur {
    /// 按半径构造，`sigma = radius / 3`。
    pub fn new(radius: f32) -> Self {
        Self {
            radius,
            sigma: radius / 3.0,
        }
    }

    /// 应用（含 alpha 通道一起模糊，图层边缘才会有柔化）。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let radius = self.radius.max(0.0).round() as i32;
        if radius <= 0 {
            return Ok(());
        }
        let sigma = if self.sigma > 0.0 {
            self.sigma
        } else {
            radius as f32 / 3.0
        };
        let kernel = build_kernel(radius, sigma);

        let width = buf.width() as usize;
        let height = buf.height() as usize;
        let channels = buf.channels() as usize;
        if width == 0 || height == 0 {
            return Ok(());
        }

        let horizontal = convolve_axis(buf.data(), width, height, channels, &kernel, true);
        let both = convolve_axis(&horizontal, width, height, channels, &kernel, false);
        buf.data_mut().copy_from_slice(&both);
        Ok(())
    }
}

/// 各向异性高斯：两轴标准差可不同（SVG `feGaussianBlur stdDeviation="σx σy"` 的直译）。
///
/// 与 [`GaussianBlur::apply`] 是同一套一维核与卷积，只是两趟用各自的核；
/// `σ <= 0` 的轴按另一轴的值兜底（SVG 的规则：单值时两轴相同）。
pub fn gaussian_blur_sigma(buf: &mut ImageBuffer, sigma_x: f32, sigma_y: f32) -> Result<()> {
    if sigma_x < 0.0 || sigma_y < 0.0 {
        return Err(crate::error::ImageError::Unsupported(
            "高斯模糊的标准差不能为负",
        ));
    }
    let sigma_x = sigma_x.max(0.0);
    let sigma_y = sigma_y.max(0.0);
    if sigma_x == 0.0 && sigma_y == 0.0 {
        return Ok(());
    }
    let width = buf.width() as usize;
    let height = buf.height() as usize;
    let channels = buf.channels() as usize;
    if width == 0 || height == 0 {
        return Ok(());
    }
    let radius_x = (sigma_x * 3.0).ceil() as i32;
    let radius_y = (sigma_y * 3.0).ceil() as i32;
    let kernel_x = build_kernel(radius_x, sigma_x.max(1e-6));
    let kernel_y = build_kernel(radius_y, sigma_y.max(1e-6));
    let horizontal = if radius_x > 0 {
        convolve_axis(buf.data(), width, height, channels, &kernel_x, true)
    } else {
        buf.data().to_vec()
    };
    let both = if radius_y > 0 {
        convolve_axis(&horizontal, width, height, channels, &kernel_y, false)
    } else {
        horizontal
    };
    buf.data_mut().copy_from_slice(&both);
    Ok(())
}

/// 动感模糊。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionBlur {
    /// 距离，像素。
    pub distance: f32,
    /// 角度，度。
    pub angle_deg: f32,
}

impl MotionBlur {
    /// 应用：沿 `angle_deg` 方向按 `distance` 取 `2·ceil(distance)+1` 个样本平均。
    ///
    /// 角度口径与图层样式一致：0° 向右、90° 向下（Y 向下）。采样走
    /// [`crate::resample::remap`] 的双线性核，越界留透明后按有效权重归一。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let distance = self.distance.max(0.0);
        if distance <= 0.0 {
            return Ok(());
        }
        let radians = self.angle_deg.to_radians();
        let (dx, dy) = (radians.cos(), radians.sin());
        let taps = (distance.ceil() as i32).max(1);
        let mut accumulator: Vec<[f32; 4]> = vec![[0.0; 4]; (buf.width() * buf.height()) as usize];
        let channels = buf.channels() as usize;
        let width = buf.width() as usize;
        let height = buf.height() as usize;
        let mut counts = vec![0.0_f32; width * height];

        for step in -taps..=taps {
            let t = step as f32 / taps as f32 * distance;
            let ox = dx * t;
            let oy = dy * t;
            for y in 0..height {
                for x in 0..width {
                    let index = y * width + x;
                    let (sx, sy) = (x as f32 + 0.5 - ox, y as f32 + 0.5 - oy);
                    if sx < 0.0 || sy < 0.0 || sx >= width as f32 || sy >= height as f32 {
                        continue;
                    }
                    let sample = bilinear_read(buf, sx - 0.5, sy - 0.5);
                    let slot = &mut accumulator[index];
                    for c in 0..3.min(channels) {
                        slot[c] += sample[c];
                    }
                    if channels >= 4 {
                        // alpha 按「有没有内容」累计，避免透明像素把颜色拉灰。
                        slot[3] += sample[3];
                    }
                    counts[index] += 1.0;
                }
            }
        }

        for (index, count) in counts.iter().enumerate() {
            if *count <= 0.0 {
                continue;
            }
            let offset = index * channels;
            let averaged = accumulator[index];
            let data = buf.data_mut();
            for (c, value) in averaged.iter().enumerate().take(3.min(channels)) {
                data[offset + c] = value / count;
            }
            if channels >= 4 {
                data[offset + 3] = averaged[3] / count;
            }
        }
        Ok(())
    }
}

/// 径向模糊的方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadialMethod {
    /// 缩放。
    Zoom,
    /// 旋转。
    Spin,
}

/// 径向模糊。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialBlur {
    /// 强度 0..=1。
    pub amount: f32,
    /// 方式。
    pub method: RadialMethod,
    /// 中心点，像素。
    pub center: (f32, f32),
}

impl RadialBlur {
    /// 应用：以 `center` 为中心，`Zoom` 沿半径取若干档缩放样本，`Spin` 沿角度取若干档旋转样本。
    ///
    /// 采样走 [`bilinear_read`]，档数按 `amount` 放大（强度越大越糊），并在有效样本上归一。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let amount = self.amount.clamp(0.0, 1.0);
        if amount <= 0.0 {
            return Ok(());
        }
        let taps = (4.0 + 28.0 * amount).round() as i32;
        let channels = buf.channels() as usize;
        let width = buf.width() as usize;
        let height = buf.height() as usize;
        let (cx, cy) = self.center;
        let max_radius = ((width as f32).hypot(height as f32)).max(1.0);
        let mut accumulator: Vec<[f32; 4]> = vec![[0.0; 4]; width * height];
        let mut counts = vec![0.0_f32; width * height];

        for step in 0..=taps {
            let t = step as f32 / taps as f32;
            let (scale, spin) = match self.method {
                RadialMethod::Zoom => (1.0 - amount * t, 0.0),
                RadialMethod::Spin => (1.0, amount * t * 0.6),
            };
            let cos = spin.cos();
            let sin = spin.sin();
            for y in 0..height {
                for x in 0..width {
                    let px = x as f32 + 0.5 - cx;
                    let py = y as f32 + 0.5 - cy;
                    let (rx, ry) = (px * cos - py * sin, px * sin + py * cos);
                    let sx = cx + rx * scale;
                    let sy = cy + ry * scale;
                    if sx < 0.0 || sy < 0.0 || sx >= width as f32 || sy >= height as f32 {
                        continue;
                    }
                    let sample = bilinear_read(buf, sx - 0.5, sy - 0.5);
                    let index = y * width + x;
                    for c in 0..3.min(channels) {
                        accumulator[index][c] += sample[c];
                    }
                    if channels >= 4 {
                        accumulator[index][3] += sample[3];
                    }
                    counts[index] += 1.0;
                }
            }
        }
        let _ = max_radius;

        for (index, count) in counts.iter().enumerate() {
            if *count <= 0.0 {
                continue;
            }
            let offset = index * channels;
            let averaged = accumulator[index];
            let data = buf.data_mut();
            for (c, value) in averaged.iter().enumerate().take(3.min(channels)) {
                data[offset + c] = value / count;
            }
            if channels >= 4 {
                data[offset + 3] = averaged[3] / count;
            }
        }
        Ok(())
    }
}

/// 双线性读取一个像素（线性、非预乘；越界当 0），固定返回前三色 + alpha。
fn bilinear_read(buf: &ImageBuffer, x: f32, y: f32) -> [f32; 4] {
    let width = buf.width() as i64;
    let height = buf.height() as i64;
    if width == 0 || height == 0 {
        return [0.0; 4];
    }
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let mut out = [0.0_f32; 4];
    for (dx, dy, weight) in [
        (0_i64, 0_i64, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        if weight <= 0.0 {
            continue;
        }
        let sx = x0 as i64 + dx;
        let sy = y0 as i64 + dy;
        if sx < 0 || sy < 0 || sx >= width || sy >= height {
            continue;
        }
        let rgb = read_pixel(buf, sx as usize, sy as usize);
        for c in 0..4 {
            out[c] += rgb[c] * weight;
        }
    }
    out
}

/// 读一个像素，统一成 `[r, g, b, a]`。
fn read_pixel(buf: &ImageBuffer, x: usize, y: usize) -> [f32; 4] {
    let channels = buf.channels() as usize;
    let base = (y * buf.width() as usize + x) * channels;
    let data = buf.data();
    match channels {
        1 => [data[base], data[base], data[base], 1.0],
        2 => [data[base], data[base], data[base], data[base + 1]],
        _ => [
            data[base],
            data[base + 1],
            data[base + 2],
            if channels >= 4 { data[base + 3] } else { 1.0 },
        ],
    }
}

/// 一维高斯核，归一化到和为 1。
fn build_kernel(radius: i32, sigma: f32) -> Vec<f32> {
    let mut kernel = Vec::with_capacity((2 * radius + 1) as usize);
    let mut sum = 0.0_f32;
    for i in -radius..=radius {
        let x = i as f32;
        let w = (-(x * x) / (2.0 * sigma * sigma)).exp();
        kernel.push(w);
        sum += w;
    }
    if sum > 0.0 {
        for w in kernel.iter_mut() {
            *w /= sum;
        }
    }
    kernel
}

/// 单轴卷积，边缘按「夹住最外一行 / 一列」处理。
fn convolve_axis(
    src: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    kernel: &[f32],
    horizontal: bool,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; src.len()];
    let radius = (kernel.len() / 2) as isize;

    for y in 0..height {
        for x in 0..width {
            let base = (y * width + x) * channels;
            for c in 0..channels {
                let mut acc = 0.0_f32;
                for (k, weight) in kernel.iter().enumerate() {
                    let offset = k as isize - radius;
                    let (sx, sy) = if horizontal {
                        (
                            (x as isize + offset).clamp(0, width as isize - 1) as usize,
                            y,
                        )
                    } else {
                        (
                            x,
                            (y as isize + offset).clamp(0, height as isize - 1) as usize,
                        )
                    };
                    acc += src[(sy * width + sx) * channels + c] * weight;
                }
                out[base + c] = acc;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn desc(w: u32, h: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: w,
                height: h,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        )
    }

    #[test]
    fn zero_radius_is_noop() {
        let mut buf = ImageBuffer::new(desc(3, 3));
        buf.data_mut()[4] = 1.0;
        let before = buf.clone();
        GaussianBlur::new(0.0).apply(&mut buf).expect("noop");
        assert_eq!(buf, before);
    }

    #[test]
    fn blur_spreads_energy_and_conserves_total() {
        let mut buf = ImageBuffer::new(desc(5, 5));
        buf.data_mut()[12] = 1.0;
        let before: f32 = buf.data().iter().sum();
        GaussianBlur::new(2.0).apply(&mut buf).expect("blur");
        let after: f32 = buf.data().iter().sum();
        assert!((after - before).abs() < 1e-4, "{after} vs {before}");
        assert!(buf.data()[12] < 1.0, "中心应被摊薄");
        assert!(buf.data()[11] > 0.0, "相邻像素应吃到能量");
    }

    #[test]
    fn motion_blur_smears_along_the_angle() {
        // 5×5 中心一个点，沿 0°（水平）模糊 2px：能量摊到左右两侧，纵向不动。
        let mut buf = ImageBuffer::new(desc(5, 5));
        buf.data_mut()[12] = 1.0;
        MotionBlur {
            distance: 2.0,
            angle_deg: 0.0,
        }
        .apply(&mut buf)
        .expect("动感模糊");
        assert!(buf.data()[13] > 0.1, "右侧吃到能量");
        assert!(buf.data()[11] > 0.1, "左侧同样吃到能量（核对称）");
        assert!(buf.data()[12] < 1.0, "中心被摊薄：{}", buf.data()[12]);
        assert_eq!(buf.data()[7], 0.0, "上一行不动");
        assert_eq!(buf.data()[17], 0.0, "下一行不动");
    }

    #[test]
    fn radial_zoom_pulls_outer_pixels_from_the_center() {
        let mut buf = ImageBuffer::new(desc(9, 9));
        buf.data_mut()[40] = 1.0; // 中心像素
        RadialBlur {
            amount: 0.5,
            method: RadialMethod::Zoom,
            center: (4.5, 4.5),
        }
        .apply(&mut buf)
        .expect("径向模糊");
        // 中心像素采样自己，仍是 1；外圈会被拉进一点中心的能量。
        assert!(
            (buf.data()[40] - 1.0).abs() < 1e-3,
            "中心不变：{}",
            buf.data()[40]
        );
        assert!(buf.data()[41] > 0.0, "相邻像素吃到中心能量");
        assert!(buf.data().iter().sum::<f32>() > 0.0);
    }

    #[test]
    fn zero_strength_blurs_are_noops() {
        let mut buf = ImageBuffer::new(desc(2, 2));
        buf.data_mut()[0] = 1.0;
        let before = buf.clone();
        MotionBlur {
            distance: 0.0,
            angle_deg: 30.0,
        }
        .apply(&mut buf)
        .expect("零距离");
        assert_eq!(buf, before);
        RadialBlur {
            amount: 0.0,
            method: RadialMethod::Spin,
            center: (1.0, 1.0),
        }
        .apply(&mut buf)
        .expect("零强度");
        assert_eq!(buf, before);
    }
}
