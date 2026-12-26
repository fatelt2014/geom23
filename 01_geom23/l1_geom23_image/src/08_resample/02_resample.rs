//! 缩放重采样（`图像.md` §7）。
//!
//! 坐标约定：像素中心在 `+0.5`，输出像素中心反算到输入空间后再采样
//!（`fx = (x + 0.5) · scale - 0.5`），与 Photoshop / GIMP 的「像素中心对齐」一致，
//! 2× 放大时不会整体偏移半个像素。
//!
//! # 缩小
//!
//! 缩小时核按缩放比展宽（`filter = max(1, 1/scale)`），权重取 `k(t / filter)` 再按权重和归一，
//! 这就是常见的「预滤波重采样」，否则直接按输出像素取邻近若干点会走样（`图像.md` §7）。

use geom23_contracts::base::Extent2D;

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::kernel::{EdgeWrap, ResampleMethod};

/// 把 `src` 缩放到 `size`（六种方法全通）。
pub fn resample(
    src: &ImageBuffer,
    size: (u32, u32),
    method: ResampleMethod,
) -> Result<ImageBuffer> {
    let (dst_w, dst_h) = size;
    if dst_w == 0 || dst_h == 0 {
        return Err(ImageError::Unsupported("重采样目标尺寸不能为 0"));
    }
    if src.width() == 0 || src.height() == 0 {
        return Err(ImageError::Unsupported("重采样源尺寸不能为 0"));
    }

    let mut desc = *src.desc();
    desc.size = Extent2D {
        width: dst_w,
        height: dst_h,
    };
    let channels = desc.channels() as usize;
    let mut data = vec![0.0_f32; desc.samples()];

    let scale_x = src.width() as f32 / dst_w as f32;
    let scale_y = src.height() as f32 / dst_h as f32;

    for y in 0..dst_h {
        for x in 0..dst_w {
            let fx = (x as f32 + 0.5) * scale_x - 0.5;
            let fy = (y as f32 + 0.5) * scale_y - 0.5;
            let at = (y as usize * dst_w as usize + x as usize) * channels;
            sample_into(
                src,
                fx,
                fy,
                method,
                scale_x,
                scale_y,
                &mut data[at..at + channels],
            );
        }
    }

    ImageBuffer::from_pixels(desc, data)
}

/// 通用重映射：`map(x, y)` 把**目标像素中心**映到**源坐标**（连续坐标，像素中心在 `+0.5`）。
///
/// 扭曲类滤镜（镜头校正 / 极坐标 / 球面化 / 置换）都走这一条路，不各写一套插值
/// （`图像.md` §10-12）。映到源范围外的目标像素留透明。
pub fn remap(
    src: &ImageBuffer,
    method: ResampleMethod,
    map: impl Fn(f32, f32) -> (f32, f32),
) -> Result<ImageBuffer> {
    let width = src.width();
    let height = src.height();
    if width == 0 || height == 0 {
        return Err(ImageError::Unsupported("重映射源尺寸不能为 0"));
    }
    let mut desc = *src.desc();
    desc.size = Extent2D { width, height };
    let channels = desc.channels() as usize;
    let mut data = vec![0.0_f32; desc.samples()];
    for y in 0..height {
        for x in 0..width {
            let (sx, sy) = map(x as f32 + 0.5, y as f32 + 0.5);
            if !(sx.is_finite() && sy.is_finite()) {
                continue;
            }
            if sx < 0.0 || sy < 0.0 || sx >= width as f32 || sy >= height as f32 {
                continue;
            }
            let at = (y as usize * width as usize + x as usize) * channels;
            // 目标中心 (x + 0.5) 对应采样坐标 (sx - 0.5)：采样函数按「像素中心在 +0.5」取整。
            sample_into(
                src,
                sx - 0.5,
                sy - 0.5,
                method,
                1.0,
                1.0,
                &mut data[at..at + channels],
            );
        }
    }
    ImageBuffer::from_pixels(desc, data)
}

/// 一次取样的完整规格（核 + 边缘策略 + 缩小展宽比），把三个散参数收成一件。
///
/// `scale` 是「源尺寸 / 目标尺寸」，只在缩小时展宽核；采样器按 1:1 取像素时传 `[1.0, 1.0]`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SampleSpec {
    /// 核。
    pub(crate) method: ResampleMethod,
    /// 边缘策略。
    pub(crate) wrap: EdgeWrap,
    /// `[x, y]` 方向的展宽比。
    pub(crate) scale: [f32; 2],
}

impl SampleSpec {
    /// 重采样用的「夹边 + 指定展宽比」。
    pub(crate) fn clamped(method: ResampleMethod, scale_x: f32, scale_y: f32) -> Self {
        Self {
            method,
            wrap: EdgeWrap::Clamp,
            scale: [scale_x, scale_y],
        }
    }
}

/// 按浮点坐标采样一个像素块写进 `out`。
///
/// 边缘策略固定 [`EdgeWrap::Clamp`]（重采样的历史口径：边缘像素延伸，与 PS 一致）。
/// 图案铺贴要环绕时走 [`sample_into_wrapped`]。
pub(crate) fn sample_into(
    src: &ImageBuffer,
    fx: f32,
    fy: f32,
    method: ResampleMethod,
    scale_x: f32,
    scale_y: f32,
    out: &mut [f32],
) {
    sample_into_wrapped(
        src,
        fx,
        fy,
        SampleSpec::clamped(method, scale_x, scale_y),
        out,
    );
}

/// 同 [`sample_into`]，规格可指定（采样器与图案铺贴的唯一取像素入口）。
///
/// `wrap` 同时作用于「最近邻的落点」与「滤波核的每个抽头下标」：`Repeat` 下核会跨过
/// 接缝取到另一侧的像素，图案平铺因此没有边界断带。
pub(crate) fn sample_into_wrapped(
    src: &ImageBuffer,
    fx: f32,
    fy: f32,
    spec: SampleSpec,
    out: &mut [f32],
) {
    let SampleSpec {
        method,
        wrap,
        scale: [scale_x, scale_y],
    } = spec;
    if src.width() == 0 || src.height() == 0 {
        out.fill(0.0);
        return;
    }
    let width = src.width() as i64;
    let height = src.height() as i64;

    if method == ResampleMethod::NearestNeighbor {
        let x = wrap.fold(fx.round() as i64, width) as u32;
        let y = wrap.fold(fy.round() as i64, height) as u32;
        for (c, slot) in out.iter_mut().enumerate() {
            *slot = texel(src, x, y, c);
        }
        return;
    }

    // 快路径：双线性 + 1:1 采样（纹理读取的默认档）直接取 2×2 邻域。
    // 与通用核循环逐点等价（双线性权重和为 1，不需求助归一化），省掉逐抽头的核函数求值与 fold 分支。
    if method == ResampleMethod::Bilinear && scale_x == 1.0 && scale_y == 1.0 {
        let x0 = fx.floor() as i64;
        let y0 = fy.floor() as i64;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let cx0 = wrap.fold(x0, width) as usize;
        let cx1 = wrap.fold(x0 + 1, width) as usize;
        let cy0 = wrap.fold(y0, height) as usize;
        let cy1 = wrap.fold(y0 + 1, height) as usize;
        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;
        let channels = src.channels() as usize;
        let stride = width as usize * channels;
        let data = src.data();
        let o00 = cy0 * stride + cx0 * channels;
        let o10 = cy0 * stride + cx1 * channels;
        let o01 = cy1 * stride + cx0 * channels;
        let o11 = cy1 * stride + cx1 * channels;
        for (c, slot) in out.iter_mut().enumerate().take(channels) {
            *slot = data[o00 + c] * w00
                + data[o10 + c] * w10
                + data[o01 + c] * w01
                + data[o11 + c] * w11;
        }
        return;
    }

    // 缩小时展宽核：核半径乘 filter，权重除以 filter 归一化（后面整体按和归一，不必预先除）。
    let filter_x = scale_x.max(1.0);
    let filter_y = scale_y.max(1.0);
    let radius_x = method.support() * filter_x;
    let radius_y = method.support() * filter_y;

    let left = (fx - radius_x).ceil() as i64;
    let right = (fx + radius_x).floor() as i64;
    let top = (fy - radius_y).ceil() as i64;
    let bottom = (fy + radius_y).floor() as i64;

    let mut total = 0.0_f32;
    out.fill(0.0);
    for sy in top..=bottom {
        let wy = method.weight((sy as f32 - fy) / filter_y);
        if wy == 0.0 {
            continue;
        }
        let cy = wrap.fold(sy, height) as u32;
        for sx in left..=right {
            let wx = method.weight((sx as f32 - fx) / filter_x);
            let weight = wx * wy;
            if weight == 0.0 {
                continue;
            }
            let cx = wrap.fold(sx, width) as u32;
            total += weight;
            for (c, slot) in out.iter_mut().enumerate() {
                *slot += texel(src, cx, cy, c) * weight;
            }
        }
    }
    if total.abs() > 1e-12 {
        for slot in out.iter_mut() {
            *slot /= total;
        }
    }
}

/// 取一个通道的样本（调用方保证下标合法）。
fn texel(src: &ImageBuffer, x: u32, y: u32, channel: usize) -> f32 {
    let channels = src.channels() as usize;
    let at = (y as usize * src.width() as usize + x as usize) * channels + channel;
    src.data()[at]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;

    fn gray_2x2() -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D {
                width: 2,
                height: 2,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut().copy_from_slice(&[0.0, 1.0, 1.0, 0.0]);
        buf
    }

    /// 8×8 横向渐变（0 → 1），用于比较各核的过渡宽度。
    fn gradient(width: u32) -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D { width, height: 1 },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        for x in 0..width {
            let value = x as f32 / (width - 1) as f32;
            buf.data_mut()[x as usize] = value;
        }
        buf
    }

    #[test]
    fn same_size_nearest_is_identity() {
        let src = gray_2x2();
        let out = resample(&src, (2, 2), ResampleMethod::NearestNeighbor).expect("nearest");
        assert_eq!(out, src);
    }

    #[test]
    fn double_size_nearest_replicates_blocks() {
        let src = gray_2x2();
        let out = resample(&src, (4, 4), ResampleMethod::NearestNeighbor).expect("nearest");
        assert_eq!(
            out.size(),
            Extent2D {
                width: 4,
                height: 4
            }
        );
        assert_eq!(out.pixel(0, 0).expect("inside"), &[0.0]);
        assert_eq!(out.pixel(3, 0).expect("inside"), &[1.0]);
        assert_eq!(out.pixel(0, 3).expect("inside"), &[1.0]);
        assert_eq!(out.pixel(3, 3).expect("inside"), &[0.0]);
    }

    #[test]
    fn bilinear_interpolates_at_center() {
        let src = gray_2x2();
        let out = resample(&src, (3, 3), ResampleMethod::Bilinear).expect("bilinear");
        let center = out.pixel(1, 1).expect("inside")[0];
        assert!((center - 0.5).abs() < 1e-6, "{center}");
    }

    #[test]
    fn bicubic_and_lanczos_are_wired_and_keep_range() {
        let src = gradient(8);
        for method in [
            ResampleMethod::Bicubic,
            ResampleMethod::BicubicSmoother,
            ResampleMethod::BicubicSharper,
            ResampleMethod::Lanczos,
        ] {
            let out = resample(&src, (16, 2), method)
                .unwrap_or_else(|error| panic!("{}: {error}", method.tag()));
            assert_eq!(out.width(), 16);
            // 单调渐变放大后仍单调（核有负瓣但归一化后不会翻转次序）。
            let row: Vec<f32> = (0..16)
                .map(|x| out.pixel(x, 0).expect("inside")[0])
                .collect();
            for pair in row.windows(2) {
                assert!(
                    pair[1] >= pair[0] - 1e-4,
                    "{} 非单调：{row:?}",
                    method.tag()
                );
            }
            // 小过冲允许，但不会飞出太远。
            for value in row {
                assert!(
                    (-0.2..=1.2).contains(&value),
                    "{} 越界 {value}",
                    method.tag()
                );
            }
        }
    }

    #[test]
    fn lanczos_downscale_averages_instead_of_dropping() {
        // 8 → 2：每两个输出像素压掉 4 个源像素，中间值必须落在局部均值附近（不走样）。
        let src = gradient(8);
        let out = resample(&src, (2, 1), ResampleMethod::Lanczos).expect("lanczos");
        let left = out.pixel(0, 0).expect("inside")[0];
        let right = out.pixel(1, 0).expect("inside")[0];
        assert!(left < 0.25, "左端应偏暗：{left}");
        assert!(right > 0.75, "右端应偏亮：{right}");

        let nearest = resample(&src, (2, 1), ResampleMethod::NearestNeighbor).expect("nearest");
        assert!(
            (nearest.pixel(0, 0).expect("inside")[0] - left).abs() > 1e-3,
            "整块平均与抽点必须不同"
        );
    }

    #[test]
    fn zero_size_is_rejected() {
        let src = gray_2x2();
        assert!(resample(&src, (0, 4), ResampleMethod::Bilinear).is_err());
        assert!(resample(&src, (4, 0), ResampleMethod::Lanczos).is_err());
    }
}
