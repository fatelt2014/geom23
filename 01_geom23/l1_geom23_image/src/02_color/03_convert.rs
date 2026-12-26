//! 色彩转换：`ColorConvert` 契约的实现 + 模式互转（`图像.md` §3、§5.2）。
//!
//! 两件事分开放：
//!
//! - [`Converter`] 实现契约 `color::ColorConvert`，只登记 `src → dst` 并复用句柄，
//!   让 render 侧能缓存 LUT / 着色器，不含算法；
//! - [`convert_color`] / [`convert_mode`] 是本层真正的搬迁动作，按「先空间、再预乘、
//!   最后模式」的固定顺序做，保证同一块像素只被正确地解释一次。
//!
//! 本期接通 `Bitmap` / `Grayscale` / `Rgb` / `Cmyk`；`Lab` 只有结构（`图像.md` §12 三期
//! 与 ICC 一起接），遇到一律 [`ImageError::Unsupported`]。

use geom23_contracts::color::{ColorConvert, ConversionId, PixelColor};

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::ColorMode;
use crate::premultiply;
use crate::transfer;

/// `ColorConvert` 的实现方：`src → dst` 的登记表，句柄可缓存、可比较。
#[derive(Clone, Debug, Default)]
pub struct Converter {
    requests: Vec<(PixelColor, PixelColor, ConversionId)>,
}

impl Converter {
    /// 空登记表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 已登记条数。
    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// 是否还没登记过任何转换。
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }

    /// 查已登记句柄；没登记返回 `None`。
    pub fn lookup(&self, src: PixelColor, dst: PixelColor) -> Option<ConversionId> {
        self.requests
            .iter()
            .find(|(s, d, _)| *s == src && *d == dst)
            .map(|(_, _, id)| *id)
    }
}

impl ColorConvert for Converter {
    /// 同一对 `src → dst` 永远返回同一个句柄。
    fn request(&mut self, src: PixelColor, dst: PixelColor) -> ConversionId {
        if let Some(id) = self.lookup(src, dst) {
            return id;
        }
        let id = ConversionId(self.requests.len() as u64 + 1);
        self.requests.push((src, dst, id));
        id
    }
}

/// 原地把缓冲迁到目标色彩描述：**先空间、后预乘**（预乘只在线性空间做，否则拒绝）。
pub fn convert_color(buf: &mut ImageBuffer, dst: PixelColor) -> Result<()> {
    match dst.space {
        // `Auto` 按 sRGB 解释后进线性（§2.3：缺省 auto → sRGB 并标注）。
        geom23_contracts::color::ColorSpace::Auto | geom23_contracts::color::ColorSpace::Linear => {
            transfer::to_linear(buf)?
        }
        geom23_contracts::color::ColorSpace::Srgb => transfer::to_srgb(buf)?,
        geom23_contracts::color::ColorSpace::Raw => {
            return Err(ImageError::Unsupported(
                "Raw 缓冲没有色彩语义，不能迁到 Linear / sRGB",
            ));
        }
    }

    if buf.desc().color.premultiplied != dst.premultiplied {
        if dst.space != geom23_contracts::color::ColorSpace::Linear {
            return Err(ImageError::Unsupported(
                "预乘只在线性空间做：先迁到 Linear 再乘 alpha",
            ));
        }
        if dst.premultiplied {
            premultiply::premultiply(buf)?;
        } else {
            premultiply::unpremultiply(buf)?;
        }
    }

    buf.desc_mut().color = dst;
    Ok(())
}

/// 模式互转，保留 alpha 通道与位深。
///
/// `Rgb ↔ Grayscale`：按 Rec.709 线性亮度；`Rgb ↔ Cmyk`：无 ICC 时的解析式后备
/// （真正印刷口径仍以 [`crate::transform::IccTransform`] 为准）；`Rgb ↔ Lab`：走
/// [`crate::lab`] 的 D50 互换，存储口径见该模块文档；目标是 `Bitmap` 时按 0.5 阈值二值化。
pub fn convert_mode(src: &ImageBuffer, mode: ColorMode) -> Result<ImageBuffer> {
    let from = src.desc().layout.mode();
    if from == mode {
        return Ok(src.clone());
    }

    let layout = mode.layout(src.desc().layout.has_alpha());
    let src_layout = src.desc().layout;
    let src_channels = src_layout.channels() as usize;
    let dst_channels = layout.channels() as usize;
    let src_alpha = src_layout.alpha_index();
    let dst_alpha = layout.alpha_index();
    let binarize = matches!(mode, ColorMode::Bitmap);

    let mut data =
        Vec::with_capacity((src.size().width as usize * src.size().height as usize) * dst_channels);
    for px in src.data().chunks_exact(src_channels) {
        let mut rgb = read_rgb(px, src_layout);
        if binarize {
            let v = if luma(rgb) >= 0.5 { 1.0 } else { 0.0 };
            rgb = [v, v, v];
        }
        let alpha = src_alpha.map(|i| px[i]).unwrap_or(1.0);

        let mut dst_px = vec![0.0_f32; dst_channels];
        write_rgb(&mut dst_px, layout, rgb);
        if let Some(i) = dst_alpha {
            dst_px[i] = alpha;
        }
        data.extend_from_slice(&dst_px);
    }

    let mut desc = *src.desc();
    desc.layout = layout;
    ImageBuffer::from_pixels(desc, data)
}

/// 从交错的像素切片里取线性 RGB（灰度会展开成三份）。
pub(crate) fn read_rgb(px: &[f32], layout: ChannelLayout) -> [f32; 3] {
    match layout {
        ChannelLayout::Gray | ChannelLayout::GrayAlpha => [px[0], px[0], px[0]],
        ChannelLayout::Rgb | ChannelLayout::Rgba => [px[0], px[1], px[2]],
        ChannelLayout::Cmyk | ChannelLayout::Cmyka => {
            let k = px[3];
            [
                (1.0 - px[0]) * (1.0 - k),
                (1.0 - px[1]) * (1.0 - k),
                (1.0 - px[2]) * (1.0 - k),
            ]
        }
        // Lab：存储口径 `(L/100, (a+128)/255, (b+128)/255)`，见 [`crate::lab`]。
        ChannelLayout::Lab | ChannelLayout::LabAlpha => {
            crate::lab::lab_to_rgb([px[0], px[1], px[2]])
        }
    }
}

/// 把线性 RGB 写进交错的像素切片（alpha 位由调用方负责）。
pub(crate) fn write_rgb(px: &mut [f32], layout: ChannelLayout, rgb: [f32; 3]) {
    match layout {
        ChannelLayout::Gray | ChannelLayout::GrayAlpha => px[0] = luma(rgb),
        ChannelLayout::Rgb | ChannelLayout::Rgba => {
            px[0] = rgb[0];
            px[1] = rgb[1];
            px[2] = rgb[2];
        }
        ChannelLayout::Cmyk | ChannelLayout::Cmyka => {
            let k = 1.0 - rgb[0].max(rgb[1]).max(rgb[2]);
            if k >= 1.0 {
                px[0] = 0.0;
                px[1] = 0.0;
                px[2] = 0.0;
                px[3] = 1.0;
            } else {
                let inv = 1.0 - k;
                px[0] = (1.0 - rgb[0] - k) / inv;
                px[1] = (1.0 - rgb[1] - k) / inv;
                px[2] = (1.0 - rgb[2] - k) / inv;
                px[3] = k;
            }
        }
        // 同上：Lab 走 D50 互换。
        ChannelLayout::Lab | ChannelLayout::LabAlpha => {
            let lab = crate::lab::rgb_to_lab(rgb);
            px[0] = lab[0];
            px[1] = lab[1];
            px[2] = lab[2];
        }
    }
}

/// 线性亮度（Rec.709；公式唯一真值在 `geom23_math::color::linear_luminance`）。
pub(crate) fn luma(rgb: [f32; 3]) -> f32 {
    geom23_math::color::linear_luminance([f64::from(rgb[0]), f64::from(rgb[1]), f64::from(rgb[2])])
        as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;
    use geom23_contracts::color::ColorSpace;

    fn desc(layout: ChannelLayout) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            layout,
            BitDepth::F32,
        )
    }

    #[test]
    fn converter_reuses_ids() {
        let src = PixelColor {
            space: ColorSpace::Srgb,
            premultiplied: false,
        };
        let dst = crate::buffer::LINEAR;
        let mut conv = Converter::new();
        assert!(conv.is_empty());
        let first = conv.request(src, dst);
        let second = conv.request(src, dst);
        assert_eq!(first, second);
        assert_ne!(conv.request(dst, src), first);
        assert_eq!(conv.len(), 2);
    }

    #[test]
    fn rgb_to_gray_uses_rec709() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[1.0, 0.0, 0.0]);
        let gray = convert_mode(&buf, ColorMode::Grayscale).expect("rgb -> gray");
        assert_eq!(gray.desc().layout, ChannelLayout::Gray);
        assert!((gray.data()[0] - 0.2126).abs() < 1e-6);
    }

    #[test]
    fn gray_to_rgb_replicates_and_keeps_alpha() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::GrayAlpha));
        buf.data_mut().copy_from_slice(&[0.5, 0.25]);
        let rgb = convert_mode(&buf, ColorMode::Rgb).expect("gray -> rgb");
        assert_eq!(rgb.desc().layout, ChannelLayout::Rgba);
        assert_eq!(rgb.data(), &[0.5, 0.5, 0.5, 0.25]);
    }

    #[test]
    fn cmyk_round_trip_is_exact() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[0.8, 0.4, 0.2]);
        let cmyk = convert_mode(&buf, ColorMode::Cmyk).expect("rgb -> cmyk");
        assert_eq!(cmyk.desc().layout, ChannelLayout::Cmyk);
        assert!((cmyk.data()[0] - 0.0).abs() < 1e-6);
        assert!((cmyk.data()[1] - 0.5).abs() < 1e-6);
        assert!((cmyk.data()[2] - 0.75).abs() < 1e-6);
        assert!((cmyk.data()[3] - 0.2).abs() < 1e-6);

        let back = convert_mode(&cmyk, ColorMode::Rgb).expect("cmyk -> rgb");
        for (a, b) in back.data().iter().zip([0.8, 0.4, 0.2]) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn bitmap_binarizes_by_half() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Gray));
        buf.data_mut().copy_from_slice(&[0.49]);
        let bitmap = convert_mode(&buf, ColorMode::Bitmap).expect("gray -> bitmap");
        assert_eq!(bitmap.data()[0], 0.0);
        assert_eq!(bitmap.desc().layout.mode(), ColorMode::Grayscale);
    }

    #[test]
    fn lab_round_trips_through_rgb() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgb));
        buf.data_mut().copy_from_slice(&[0.8, 0.4, 0.2]);
        let lab = convert_mode(&buf, ColorMode::Lab).expect("rgb -> lab");
        assert_eq!(lab.desc().layout, ChannelLayout::Lab);
        // 中性灰的 a / b 落在 0.5 附近，红绿蓝的顺序不会被打乱。
        assert!(
            (lab.data()[1] - 0.5).abs() > 0.02,
            "a* 不为中性：{:?}",
            lab.data()
        );
        let back = convert_mode(&lab, ColorMode::Rgb).expect("lab -> rgb");
        for (a, b) in back.data().iter().zip([0.8, 0.4, 0.2]) {
            assert!((a - b).abs() < 6e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn lab_keeps_alpha_and_neutral_gray() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::GrayAlpha));
        buf.data_mut().copy_from_slice(&[0.5, 0.25]);
        let lab = convert_mode(&buf, ColorMode::Lab).expect("gray -> lab");
        assert_eq!(lab.desc().layout, ChannelLayout::LabAlpha);
        assert_eq!(lab.data()[3], 0.25, "alpha 透传");
        assert!((lab.data()[1] - 0.5).abs() < 0.01);
        assert!((lab.data()[2] - 0.5).abs() < 0.01);
    }

    #[test]
    fn cmyk_and_lab_blend_through_rgb() {
        // CMYK → Lab → CMYK 会按「最深通道归一」重算，所以比的是两边的线性 RGB。
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Cmyk));
        buf.data_mut().copy_from_slice(&[0.2, 0.4, 0.6, 0.1]);
        let expected = read_rgb(buf.data(), ChannelLayout::Cmyk);
        let lab = convert_mode(&buf, ColorMode::Lab).expect("cmyk -> lab");
        let back = convert_mode(&lab, ColorMode::Cmyk).expect("lab -> cmyk");
        let actual = read_rgb(back.data(), ChannelLayout::Cmyk);
        for (a, b) in actual.iter().zip(expected) {
            assert!((a - b).abs() < 6e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn convert_color_migrates_space_then_premultiplies() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgba).with_space(ColorSpace::Srgb));
        buf.data_mut().copy_from_slice(&[0.5, 0.5, 0.5, 0.5]);
        let target = PixelColor {
            space: ColorSpace::Linear,
            premultiplied: true,
        };
        convert_color(&mut buf, target).expect("srgb -> linear, premultiplied");
        assert_eq!(buf.desc().color, target);
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.214_041_14 * 0.5).abs() < 1e-5);
    }

    #[test]
    fn premultiplied_srgb_target_is_rejected() {
        let mut buf = ImageBuffer::new(desc(ChannelLayout::Rgba));
        let target = PixelColor {
            space: ColorSpace::Srgb,
            premultiplied: true,
        };
        assert!(matches!(
            convert_color(&mut buf, target),
            Err(ImageError::Unsupported(_))
        ));
    }
}
