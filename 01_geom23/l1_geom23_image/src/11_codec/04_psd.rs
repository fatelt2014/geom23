//! PSD 编解码（`ImageCodec` 的第二个实现方；`图像.md` §11 验收 3「PSD 打开后与 Photoshop 一致」）。
//!
//! # 支持范围（超出即 `Unsupported`，不静默降级）
//!
//! 读：
//! - 版本 1（`8BPS`），颜色模式 **灰度 / RGB / CMYK**；
//! - 位深 **8 / 16**（1 位的 Bitmap 模式与 32 位 HDR 都不认）；
//! - 图像数据压缩 **0（原始）/ 1（PackBits RLE）**；ZIP（2 / 3）不认；
//! - 通道数按模式映射：灰度 1/2、RGB 3/4、CMYK 4/5（多出的通道——专色、蒙版——不读，
//!   多通道模式与 Lab / 双色调 / 索引色一律 `Unsupported`）；
//! - 分层文档只取**合成图**（`Layer and Mask Info` 整段跳过）：图层结构归 `geom23_layers`，
//!   本层只交像素（`图像.md` §10「不含图层树与文档结构」）。
//!
//! 写：
//! - 8 位、灰度 / RGB / CMYK（含 alpha 的布局多写一个 alpha 通道），**原始压缩**（`0`）。
//!   合法但偏大，与 PNG 那边「用存储块 deflate」同一口径；不做 RLE 也不假装压缩过。
//!
//! # 通道口径
//!
//! PSD 的 alpha 是**非预乘**透明度（Photoshop 文档模型），与契约 §2.3 一致，读进来不做预乘、
//! 写出去也不预乘。16 位样本按大端存放（PSD 规范），本层内部统一 `u16`，与 PNG 的
//! [`crate::png::PngImage`] 同一套「整数样本 + 位深」表示。

use geom23_contracts::base::Extent2D;
use geom23_contracts::color::{ColorSpace, PixelColor};
use geom23_contracts::error::Result as ContractResult;
use geom23_contracts::format::FormatId;
use geom23_contracts::image_codec::{CodecOptions, DecodedImage, ImageCodec};
use geom23_contracts::pixel::PixelBufferDesc;

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::depth;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;
use crate::transfer;

/// PSD 签名字节。
const SIGNATURE: [u8; 4] = *b"8BPS";

/// PSD 的颜色模式（`Image->Mode`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorMode {
    Bitmap,
    Gray,
    Rgb,
    Cmyk,
    MultiChannel,
    Lab,
    Duotone,
    Indexed,
}

impl ColorMode {
    fn from_raw(value: u16) -> Result<Self> {
        Ok(match value {
            0 => Self::Bitmap,
            1 => Self::Gray,
            2 => Self::Rgb,
            3 => Self::Cmyk,
            4 => Self::MultiChannel,
            7 => Self::Lab,
            8 => Self::Duotone,
            9 => Self::Indexed,
            _ => {
                return Err(ImageError::Unsupported("psd: 颜色模式编号不认识"));
            }
        })
    }

    fn to_raw(self) -> u16 {
        match self {
            Self::Bitmap => 0,
            Self::Gray => 1,
            Self::Rgb => 2,
            Self::Cmyk => 3,
            Self::MultiChannel => 4,
            Self::Lab => 7,
            Self::Duotone => 8,
            Self::Indexed => 9,
        }
    }
}

/// 解出来的 PSD 像素：整数样本（8/16 位统一放 `u16`），按行主序交错。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdImage {
    /// 宽。
    pub width: u32,
    /// 高。
    pub height: u32,
    /// 通道布局。
    pub layout: ChannelLayout,
    /// 每通道位深，只会是 8 或 16。
    pub bit_depth: u8,
    /// 样本，长度 `宽 × 高 × 通道数`。
    pub samples: Vec<u16>,
}

impl PsdImage {
    /// 通道数。
    pub const fn channels(&self) -> u8 {
        self.layout.channels()
    }

    /// 每通道满值。
    pub const fn max_sample(&self) -> u16 {
        if self.bit_depth == 16 {
            u16::MAX
        } else {
            255
        }
    }
}

/// 解析 PSD 文件头与合成图。
pub fn decode_psd(bytes: &[u8]) -> Result<PsdImage> {
    let mut cursor = Cursor::new(bytes);
    let signature = cursor.take(4, "psd 签名")?;
    if signature != SIGNATURE {
        return Err(ImageError::Unsupported("psd: 文件头不是 8BPS"));
    }
    let version = cursor.u16("psd 版本")?;
    if version != 1 {
        return Err(ImageError::Unsupported(
            "psd: 只认版本 1（PSB 大文档格式不支持）",
        ));
    }
    cursor.skip(6, "psd 保留段")?;
    let channels = cursor.u16("psd 通道数")?;
    let height = cursor.u32("psd 高")?;
    let width = cursor.u32("psd 宽")?;
    let depth = cursor.u16("psd 位深")?;
    let mode = ColorMode::from_raw(cursor.u16("psd 颜色模式")?)?;

    if width == 0 || height == 0 {
        return Err(ImageError::Unsupported("psd: 尺寸不能为 0"));
    }
    if depth != 8 && depth != 16 {
        return Err(ImageError::Unsupported(
            "psd: 只认 8 / 16 位（1 位 Bitmap 与 32 位 HDR 未实现）",
        ));
    }
    let layout = layout_for(mode, channels)?;

    // 颜色模式数据 / 图像资源 / 图层与蒙版信息：整段跳过（分层文档只取合成图）。
    let color_mode_len = cursor.u32("psd 颜色模式数据长度")?;
    cursor.skip(color_mode_len as usize, "psd 颜色模式数据")?;
    let resources_len = cursor.u32("psd 图像资源长度")?;
    cursor.skip(resources_len as usize, "psd 图像资源")?;
    let layer_len = cursor.u32("psd 图层段长度")?;
    cursor.skip(layer_len as usize, "psd 图层段")?;

    let compression = cursor.u16("psd 压缩方式")?;
    let samples = match compression {
        0 => read_raw(&mut cursor, width, height, channels, depth)?,
        1 => read_rle(&mut cursor, width, height, channels, depth)?,
        2 | 3 => {
            return Err(ImageError::Unsupported(
                "psd: ZIP 压缩（2 / 3）未实现，请另存为 RLE 或原始压缩",
            ))
        }
        _ => return Err(ImageError::Unsupported("psd: 压缩方式编号不认识")),
    };

    Ok(PsdImage {
        width,
        height,
        layout,
        bit_depth: depth as u8,
        samples,
    })
}

/// 颜色模式 + 通道数 → 通道布局。
fn layout_for(mode: ColorMode, channels: u16) -> Result<ChannelLayout> {
    Ok(match (mode, channels) {
        (ColorMode::Gray, 1) => ChannelLayout::Gray,
        (ColorMode::Gray, 2) => ChannelLayout::GrayAlpha,
        (ColorMode::Rgb, 3) => ChannelLayout::Rgb,
        (ColorMode::Rgb, 4) => ChannelLayout::Rgba,
        (ColorMode::Cmyk, 4) => ChannelLayout::Cmyk,
        (ColorMode::Cmyk, 5) => ChannelLayout::Cmyka,
        (ColorMode::Rgb, n) if n > 4 => {
            return Err(ImageError::Unsupported(
                "psd: RGB 文档带专色 / 蒙版通道（>4）未实现，只读合成图的 CMYK/RGB 通道",
            ))
        }
        (ColorMode::Gray, n) if n > 2 => {
            return Err(ImageError::Unsupported(
                "psd: 灰度文档带额外通道（>2）未实现",
            ))
        }
        (ColorMode::Cmyk, n) if n > 5 => {
            return Err(ImageError::Unsupported(
                "psd: CMYK 文档带额外通道（>5）未实现",
            ))
        }
        (ColorMode::Bitmap, _) => {
            return Err(ImageError::Unsupported("psd: 1 位 Bitmap 模式未实现"))
        }
        (ColorMode::Lab, _) => return Err(ImageError::Unsupported("psd: Lab 模式未实现")),
        (ColorMode::Duotone, _) => return Err(ImageError::Unsupported("psd: 双色调模式未实现")),
        (ColorMode::Indexed, _) => return Err(ImageError::Unsupported("psd: 索引色模式未实现")),
        (ColorMode::MultiChannel, _) => {
            return Err(ImageError::Unsupported("psd: 多通道模式未实现"))
        }
        (mode, n) => {
            return Err(ImageError::Unsupported(match (mode, n) {
                (ColorMode::Gray, _) => "psd: 灰度通道数只能是 1 或 2",
                (ColorMode::Rgb, _) => "psd: RGB 通道数只能是 3 或 4",
                _ => "psd: 通道数与颜色模式不匹配",
            }))
        }
    })
}

/// 原始压缩：每通道连续存整幅（planar）。
fn read_raw(
    cursor: &mut Cursor<'_>,
    width: u32,
    height: u32,
    channels: u16,
    depth: u16,
) -> Result<Vec<u16>> {
    let pixels = width as usize * height as usize;
    let total = pixels * channels as usize;
    let mut planes = vec![0_u16; total];
    let bytes_per_sample = (depth / 8) as usize;
    for channel in 0..channels as usize {
        for index in 0..pixels {
            let raw = cursor.take(bytes_per_sample, "psd 图像数据")?;
            let value = if bytes_per_sample == 2 {
                u16::from_be_bytes([raw[0], raw[1]])
            } else {
                u16::from(raw[0])
            };
            planes[index * channels as usize + channel] = value;
        }
    }
    Ok(planes)
}

/// RLE（PackBits）：先 `通道数 × 高` 个 u16 行字节数，再逐行解。
fn read_rle(
    cursor: &mut Cursor<'_>,
    width: u32,
    height: u32,
    channels: u16,
    depth: u16,
) -> Result<Vec<u16>> {
    let rows = height as usize * channels as usize;
    let mut row_lengths = Vec::with_capacity(rows);
    for _ in 0..rows {
        row_lengths.push(cursor.u16("psd RLE 行长度")? as usize);
    }
    let pixels = width as usize * height as usize;
    let mut planes = vec![0_u16; pixels * channels as usize];
    let bytes_per_sample = (depth / 8) as usize;
    for channel in 0..channels as usize {
        for row in 0..height as usize {
            let expected = row_lengths[channel * height as usize + row];
            let compressed = cursor.take(expected, "psd RLE 数据")?;
            let decoded = unpack_bits(compressed, width as usize * bytes_per_sample)?;
            for column in 0..width as usize {
                let at = column * bytes_per_sample;
                let value = if bytes_per_sample == 2 {
                    u16::from_be_bytes([decoded[at], decoded[at + 1]])
                } else {
                    u16::from(decoded[at])
                };
                planes[(row * width as usize + column) * channels as usize + channel] = value;
            }
        }
    }
    Ok(planes)
}

/// PackBits 解码（PSD / TIFF 的 RLE），输出长度必须正好等于 `expected`。
fn unpack_bits(compressed: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut index = 0;
    while index < compressed.len() && out.len() < expected {
        let header = compressed[index] as i8;
        index += 1;
        if header >= 0 {
            let count = header as usize + 1;
            let end = index + count;
            if end > compressed.len() {
                return Err(ImageError::Unsupported("psd: RLE 字面段越界"));
            }
            out.extend_from_slice(&compressed[index..end]);
            index = end;
        } else if header != -128 {
            // -127..=-1 → 重复下一字节 (1 - header) 次
            let count = (1 - header) as usize;
            let Some(&value) = compressed.get(index) else {
                return Err(ImageError::Unsupported("psd: RLE 重复段缺字节"));
            };
            index += 1;
            out.extend(std::iter::repeat_n(value, count));
        }
        // -128 是空操作（规范要求跳过）
    }
    if out.len() < expected {
        return Err(ImageError::Unsupported("psd: RLE 解出的字节不足一行"));
    }
    out.truncate(expected);
    Ok(out)
}

/// 编码 PSD（8 位、原始压缩）：只写文件头 + 三段空段 + 合成图数据。
pub fn encode_psd(image: &PsdImage) -> Result<Vec<u8>> {
    if image.bit_depth != 8 {
        return Err(ImageError::Unsupported(
            "psd 写: 只写 8 位（16 位写入未实现）",
        ));
    }
    let (mode, channels) = match image.layout {
        ChannelLayout::Gray => (ColorMode::Gray, 1_u16),
        ChannelLayout::GrayAlpha => (ColorMode::Gray, 2),
        ChannelLayout::Rgb => (ColorMode::Rgb, 3),
        ChannelLayout::Rgba => (ColorMode::Rgb, 4),
        ChannelLayout::Cmyk => (ColorMode::Cmyk, 4),
        ChannelLayout::Cmyka => (ColorMode::Cmyk, 5),
        _ => {
            return Err(ImageError::Unsupported(
                "psd 写: 只写灰度 / RGB / CMYK（Lab 与多通道未实现）",
            ))
        }
    };
    if image.samples.len() != image.width as usize * image.height as usize * channels as usize {
        return Err(ImageError::ShapeMismatch {
            context: "psd 写: 样本数",
            expected: image.width as usize * image.height as usize * channels as usize,
            got: image.samples.len(),
        });
    }

    let mut out = Vec::with_capacity(64 + image.samples.len());
    out.extend_from_slice(&SIGNATURE);
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    out.extend_from_slice(&channels.to_be_bytes());
    out.extend_from_slice(&image.height.to_be_bytes());
    out.extend_from_slice(&image.width.to_be_bytes());
    out.extend_from_slice(&8_u16.to_be_bytes());
    out.extend_from_slice(&mode.to_raw().to_be_bytes());
    // 颜色模式数据 / 图像资源 / 图层与蒙版信息：长度 0（空段）
    for _ in 0..3 {
        out.extend_from_slice(&0_u32.to_be_bytes());
    }
    // 图像数据：压缩方式 0 = 原始，随后 planar
    out.extend_from_slice(&0_u16.to_be_bytes());
    let pixels = image.width as usize * image.height as usize;
    for channel in 0..channels as usize {
        for index in 0..pixels {
            let value = image.samples[index * channels as usize + channel].min(255);
            out.push(value as u8);
        }
    }
    Ok(out)
}

/// `ImageBuffer` → `PsdImage`（线性 → sRGB 编码整数，与 PNG 同一套）。
pub fn psd_from_buffer(buffer: &ImageBuffer) -> Result<PsdImage> {
    let layout = buffer.desc().layout;
    if !matches!(
        layout,
        ChannelLayout::Gray
            | ChannelLayout::GrayAlpha
            | ChannelLayout::Rgb
            | ChannelLayout::Rgba
            | ChannelLayout::Cmyk
            | ChannelLayout::Cmyka
    ) {
        return Err(ImageError::Unsupported(
            "psd 写: 只写灰度 / RGB / CMYK 布局",
        ));
    }
    let max = 255.0_f32;
    let samples: Vec<u16> = buffer
        .data()
        .iter()
        .map(|value| (transfer::linear_to_srgb(*value).clamp(0.0, 1.0) * max).round() as u16)
        .collect();
    Ok(PsdImage {
        width: buffer.width(),
        height: buffer.height(),
        layout,
        bit_depth: 8,
        samples,
    })
}

/// `PsdImage` → 线性 `ImageBuffer`。
pub fn psd_to_buffer(image: &PsdImage) -> Result<ImageBuffer> {
    let desc = ImageDesc::new(
        Extent2D {
            width: image.width,
            height: image.height,
        },
        image.layout,
        BitDepth::U8,
    );
    let max = f32::from(image.max_sample());
    let data: Vec<f32> = image
        .samples
        .iter()
        .map(|sample| transfer::srgb_to_linear(f32::from(*sample) / max))
        .collect();
    ImageBuffer::from_pixels(desc, data)
}

/// PSD 编解码器。
#[derive(Clone, Debug, Default)]
pub struct PsdCodec;

impl PsdCodec {
    /// 解码成线性、非预乘的 `ImageBuffer`（`max_dim` 超限时按最近邻缩小）。
    pub fn decode_buffer(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<ImageBuffer> {
        let image = decode_psd(bytes)?;
        let buffer = psd_to_buffer(&image)?;
        shrink(buffer, options.max_dim)
    }

    /// 从线性 `ImageBuffer` 编码 PSD（8 位、原始压缩）。
    pub fn encode_buffer(
        &mut self,
        buffer: &ImageBuffer,
        _options: &CodecOptions,
    ) -> Result<Vec<u8>> {
        encode_psd(&psd_from_buffer(buffer)?)
    }
}

/// 最近邻缩小到单边 `max_dim` 以内（与 [`crate::png::PngCodec`] 同一口径）。
fn shrink(buffer: ImageBuffer, max_dim: u32) -> Result<ImageBuffer> {
    if max_dim == 0 || (buffer.width() <= max_dim && buffer.height() <= max_dim) {
        return Ok(buffer);
    }
    let scale = f64::from(max_dim) / f64::from(buffer.width().max(buffer.height()));
    let width = ((f64::from(buffer.width()) * scale).round() as u32).max(1);
    let height = ((f64::from(buffer.height()) * scale).round() as u32).max(1);
    let desc = ImageDesc::new(
        Extent2D { width, height },
        buffer.desc().layout,
        buffer.desc().depth,
    );
    let channels = usize::from(buffer.channels());
    let mut data = Vec::with_capacity(desc.samples());
    for y in 0..height {
        let source_y = (f64::from(y) * f64::from(buffer.height()) / f64::from(height)) as u32;
        for x in 0..width {
            let source_x = (f64::from(x) * f64::from(buffer.width()) / f64::from(width)) as u32;
            let offset =
                (source_y as usize * buffer.width() as usize + source_x as usize) * channels;
            data.extend_from_slice(&buffer.data()[offset..offset + channels]);
        }
    }
    ImageBuffer::from_pixels(desc, data)
}

impl ImageCodec for PsdCodec {
    fn probe(&self, bytes: &[u8]) -> Option<FormatId> {
        if bytes.len() >= 4 && bytes[..4] == SIGNATURE {
            return Some(FormatId::PSD);
        }
        None
    }

    fn decode(&mut self, bytes: &[u8], options: &CodecOptions) -> ContractResult<DecodedImage> {
        if self.probe(bytes).is_none() {
            return Err(ImageError::Unsupported("psd: 文件头不是 8BPS").into());
        }
        let buffer = self.decode_buffer(bytes, options)?;
        Ok(DecodedImage {
            desc: PixelBufferDesc {
                size: buffer.size(),
                channels: buffer.channels(),
                bit_depth: buffer.desc().depth.bytes() * 8,
                color: PixelColor {
                    space: ColorSpace::Linear,
                    premultiplied: false,
                },
                stride: 0,
            },
            pixels: depth::encode(&buffer).unwrap_or_default(),
        })
    }

    fn encode(
        &mut self,
        image: &DecodedImage,
        format: FormatId,
        options: &CodecOptions,
    ) -> ContractResult<Vec<u8>> {
        if format != FormatId::PSD {
            return Err(ImageError::Unsupported("psd: 只写 PSD").into());
        }
        let layout = layout_from_channels(image.desc.channels)?;
        let depth_kind = match image.desc.bit_depth {
            8 => BitDepth::U8,
            16 => BitDepth::U16,
            32 => BitDepth::F32,
            _ => return Err(ImageError::Unsupported("psd: 只认 8 / 16 / 32 位").into()),
        };
        let desc =
            ImageDesc::new(image.desc.size, layout, depth_kind).with_space(image.desc.color.space);
        let buffer = depth::decode(&desc, &image.pixels)?;
        Ok(self.encode_buffer(&buffer, options)?)
    }

    fn encodable(&self) -> Vec<FormatId> {
        vec![FormatId::PSD]
    }
}

/// 契约通道数 → 布局（PSD 不接受 Lab 系）。
fn layout_from_channels(channels: u8) -> std::result::Result<ChannelLayout, ImageError> {
    Ok(match channels {
        1 => ChannelLayout::Gray,
        2 => ChannelLayout::GrayAlpha,
        3 => ChannelLayout::Rgb,
        4 => ChannelLayout::Rgba,
        _ => return Err(ImageError::Unsupported("psd: 只认 1–4 通道")),
    })
}

/// 只读字节游标（越界一律 `Unsupported`，不 panic）。
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, len: usize, what: &'static str) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(len)
            .ok_or(ImageError::Unsupported("psd: 段长度溢出（文件损坏）"))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or(ImageError::Unsupported(match what {
                "psd 签名" => "psd: 文件过短，读不到签名",
                _ => "psd: 文件被截断",
            }))?;
        self.at = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize, what: &'static str) -> Result<()> {
        self.take(len, what).map(|_| ())
    }

    fn u16(&mut self, what: &'static str) -> Result<u16> {
        let raw = self.take(2, what)?;
        Ok(u16::from_be_bytes([raw[0], raw[1]]))
    }

    fn u32(&mut self, what: &'static str) -> Result<u32> {
        let raw = self.take(4, what)?;
        Ok(u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32, layout: ChannelLayout, bit_depth: u8) -> PsdImage {
        let channels = usize::from(layout.channels());
        let max: u32 = if bit_depth == 16 { 65535 } else { 255 };
        let mut samples = Vec::with_capacity(width as usize * height as usize * channels);
        for y in 0..height {
            for x in 0..width {
                for channel in 0..channels as u32 {
                    let raw = (x * 11 + y * 23 + channel * 37) % (max + 1);
                    samples.push(raw as u16);
                }
            }
        }
        PsdImage {
            width,
            height,
            layout,
            bit_depth,
            samples,
        }
    }

    /// 手工拼一个最小 PSD（方便测头部边界与压缩分支）。
    fn build(
        width: u32,
        height: u32,
        channels: u16,
        depth: u16,
        mode: u16,
        compression: u16,
        body: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&SIGNATURE);
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&channels.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&depth.to_be_bytes());
        out.extend_from_slice(&mode.to_be_bytes());
        for _ in 0..3 {
            out.extend_from_slice(&0_u32.to_be_bytes());
        }
        out.extend_from_slice(&compression.to_be_bytes());
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn encodes_and_decodes_rgba_round_trip() {
        let image = sample(4, 3, ChannelLayout::Rgba, 8);
        let bytes = encode_psd(&image).expect("encode");
        let back = decode_psd(&bytes).expect("decode");
        assert_eq!(back, image);
    }

    #[test]
    fn round_trips_gray_and_cmyk_layouts() {
        for layout in [ChannelLayout::Gray, ChannelLayout::Cmyk] {
            let image = sample(3, 2, layout, 8);
            let bytes = encode_psd(&image).expect("encode");
            let back = decode_psd(&bytes).expect("decode");
            assert_eq!(back, image, "{layout:?}");
        }
    }

    #[test]
    fn reads_raw_16_bit_big_endian() {
        // 2×1 灰度 16 位：0x1234 / 0xABCD
        let body = [0x12, 0x34, 0xAB, 0xCD];
        let bytes = build(2, 1, 1, 16, 1, 0, &body);
        let image = decode_psd(&bytes).expect("decode");
        assert_eq!(image.bit_depth, 16);
        assert_eq!(image.samples, vec![0x1234, 0xABCD]);
    }

    #[test]
    fn reads_rle_compressed_rows() {
        // 2×1 灰度 8 位 RLE：一行，字面段 2 个字节 (0x01, 0x40, 0x80)
        let mut body = Vec::new();
        body.extend_from_slice(&3_u16.to_be_bytes()); // 行长度 3
        body.extend_from_slice(&[0x01, 0x40, 0x80]); // n=1 → 2 个字面字节
        let bytes = build(2, 1, 1, 8, 1, 1, &body);
        let image = decode_psd(&bytes).expect("decode");
        assert_eq!(image.samples, vec![0x40, 0x80]);
    }

    #[test]
    fn unpack_bits_handles_repeat_runs_and_noop() {
        // 0xFE = -2 → 重复 3 次下一字节；0x80 = -128 → 空操作
        let decoded = unpack_bits(&[0xFE, 0x07, 0x80, 0x00, 0x09], 4).expect("unpack");
        assert_eq!(decoded, vec![7, 7, 7, 9]);
        assert!(matches!(
            unpack_bits(&[0xFE], 3),
            Err(ImageError::Unsupported(_))
        ));
        assert!(matches!(
            unpack_bits(&[0x0F, 0x01], 4),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn unsupported_modes_and_depths_are_explicit() {
        // 索引色
        let bytes = build(1, 1, 1, 8, 9, 0, &[0]);
        assert!(matches!(
            decode_psd(&bytes),
            Err(ImageError::Unsupported(_))
        ));
        // 1 位
        let bytes = build(1, 1, 1, 1, 1, 0, &[0]);
        assert!(matches!(
            decode_psd(&bytes),
            Err(ImageError::Unsupported(_))
        ));
        // ZIP
        let bytes = build(1, 1, 1, 8, 1, 2, &[0]);
        assert!(matches!(
            decode_psd(&bytes),
            Err(ImageError::Unsupported(_))
        ));
        // RGB 带 5 个通道（专色）
        let bytes = build(1, 1, 5, 8, 2, 0, &[0, 0, 0, 0, 0]);
        assert!(matches!(
            decode_psd(&bytes),
            Err(ImageError::Unsupported(_))
        ));
        // PSB（版本 2）
        let mut bytes = build(1, 1, 1, 8, 1, 0, &[0]);
        bytes[4..6].copy_from_slice(&2_u16.to_be_bytes());
        assert!(matches!(
            decode_psd(&bytes),
            Err(ImageError::Unsupported(_))
        ));
        // 16 位写入
        let image = sample(1, 1, ChannelLayout::Gray, 16);
        assert!(matches!(
            encode_psd(&image),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn truncated_files_are_reported() {
        let image = sample(2, 2, ChannelLayout::Rgb, 8);
        let bytes = encode_psd(&image).expect("encode");
        for cut in [0, 4, 12, 26, 30, bytes.len() - 1] {
            assert!(
                matches!(decode_psd(&bytes[..cut]), Err(ImageError::Unsupported(_))),
                "截到 {cut} 应报错"
            );
        }
    }

    #[test]
    fn probe_only_recognises_psd() {
        let codec = PsdCodec;
        let bytes = encode_psd(&sample(1, 1, ChannelLayout::Gray, 8)).expect("encode");
        assert_eq!(codec.probe(&bytes), Some(FormatId::PSD));
        assert_eq!(codec.probe(b"not a psd"), None);
        assert_eq!(codec.encodable(), vec![FormatId::PSD]);
    }

    #[test]
    fn buffered_round_trip_goes_through_linear_srgb() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let buffer =
            ImageBuffer::from_pixels(desc, vec![0.0, 0.5, 1.0, 1.0, 0.25, 0.25, 0.25, 0.5])
                .expect("buffer");
        let mut codec = PsdCodec;
        let bytes = codec
            .encode_buffer(&buffer, &CodecOptions::default())
            .expect("encode");
        let back = codec
            .decode_buffer(&bytes, &CodecOptions::default())
            .expect("decode");
        for (left, right) in buffer.data().iter().zip(back.data().iter()) {
            // 8 位量化 + sRGB 往返，误差在 1/255 级
            assert!((left - right).abs() < 0.01, "{left} vs {right}");
        }
    }
}
