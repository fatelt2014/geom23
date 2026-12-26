//! PNG 编解码（`ImageCodec` 的第一个实现方，PNG 是格式互通的硬目标）。
//!
//! 支持范围（明确写出，超出即 `Unsupported`，不静默降级）：
//!
//! - 颜色类型 0（灰度）/ 2（RGB）/ 3（调色板）/ 4（灰度+alpha）/ 6（RGBA）；
//! - 位深 1 / 2 / 4 / 8 / 16（1/2/4 只对灰度与调色板合法，按规范校验）；
//! - 滤波 0–4；**不支持隔行（Adam7）**，遇到 `interlace = 1` 报 `Unsupported`；
//! - 块：`IHDR` / `PLTE` / `tRNS` / `IDAT` / `IEND`，其余块按规范跳过（校验 CRC 不对就报错）。
//!
//! 写：一律非隔行、滤波 0、`deflate` 用存储块（见 [`super::zlib`] 的口径），
//! 所以写出的文件合法但偏大，不做熵编码也不假装做过。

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
use crate::transfer::{self, linear_to_srgb_lut};
use crate::zlib::{adler32, crc32, crc32_update, zlib_open, zlib_store, STORE_MAX};

/// PNG 签名字节。
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// 解出来的 PNG 像素：整数样本（8/16 位统一放 `u16`），按行主序交错。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PngImage {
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

impl PngImage {
    /// 通道数。
    pub const fn channels(&self) -> u8 {
        self.layout.channels()
    }

    /// 每通道满值（8 位 255，16 位 65535）。
    pub const fn max_sample(&self) -> u16 {
        if self.bit_depth == 16 {
            u16::MAX
        } else {
            255
        }
    }
}

/// PNG 颜色类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorType {
    Gray,
    Rgb,
    Palette,
    GrayAlpha,
    Rgba,
}

impl ColorType {
    fn from_u8(value: u8) -> Result<Self> {
        match value {
            0 => Ok(Self::Gray),
            2 => Ok(Self::Rgb),
            3 => Ok(Self::Palette),
            4 => Ok(Self::GrayAlpha),
            6 => Ok(Self::Rgba),
            _ => Err(ImageError::Unsupported("png: 颜色类型不识别")),
        }
    }

    const fn channels(self) -> u8 {
        match self {
            Self::Gray | Self::Palette => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }
}

/// 读一个 4 字节大端整数。
fn be32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 解码 PNG。
pub fn decode_png(bytes: &[u8]) -> Result<PngImage> {
    if bytes.len() < 8 || bytes[..8] != SIGNATURE {
        return Err(ImageError::Unsupported("png: 签名不对"));
    }
    let mut cursor = 8usize;
    let mut header: Option<(u32, u32, u8, ColorType, u8)> = None;
    let mut palette: Option<Vec<[u8; 3]>> = None;
    let mut transparency: Option<Vec<u8>> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut seen_end = false;

    while !seen_end {
        if cursor + 8 > bytes.len() {
            return Err(ImageError::Unsupported("png: 块头越界"));
        }
        let length = be32(&bytes[cursor..cursor + 4]) as usize;
        let kind = &bytes[cursor + 4..cursor + 8];
        let body_start = cursor + 8;
        let body_end = body_start
            .checked_add(length)
            .ok_or(ImageError::Unsupported("png: 块长度溢出"))?;
        if body_end + 4 > bytes.len() {
            return Err(ImageError::Unsupported("png: 块体越界"));
        }
        let body = &bytes[body_start..body_end];
        let stored_crc = be32(&bytes[body_end..body_end + 4]);
        let mut crc_input = Vec::with_capacity(length + 4);
        crc_input.extend_from_slice(kind);
        crc_input.extend_from_slice(body);
        if crc32(&crc_input) != stored_crc {
            return Err(ImageError::Unsupported("png: 块 CRC 不符"));
        }
        match kind {
            b"IHDR" => {
                if body.len() != 13 {
                    return Err(ImageError::Unsupported("png: IHDR 长度不为 13"));
                }
                let width = be32(&body[0..4]);
                let height = be32(&body[4..8]);
                if width == 0 || height == 0 {
                    return Err(ImageError::Unsupported("png: 尺寸为 0"));
                }
                let depth = body[8];
                let color = ColorType::from_u8(body[9])?;
                if body[10] != 0 || body[11] != 0 {
                    return Err(ImageError::Unsupported("png: 压缩 / 滤波方法不支持"));
                }
                if body[12] != 0 {
                    return Err(ImageError::Unsupported(
                        "png: 隔行（Adam7）暂不支持，先解成非隔行再入",
                    ));
                }
                let legal = match color {
                    ColorType::Gray => matches!(depth, 1 | 2 | 4 | 8 | 16),
                    ColorType::Palette => matches!(depth, 1 | 2 | 4 | 8),
                    _ => matches!(depth, 8 | 16),
                };
                if !legal {
                    return Err(ImageError::Unsupported("png: 位深与颜色类型不匹配"));
                }
                header = Some((width, height, depth, color, body[12]));
            }
            b"PLTE" => {
                if body.len() % 3 != 0 {
                    return Err(ImageError::Unsupported("png: PLTE 长度不对"));
                }
                let entries: Vec<[u8; 3]> = body
                    .chunks(3)
                    .map(|chunk| [chunk[0], chunk[1], chunk[2]])
                    .collect();
                palette = Some(entries);
            }
            b"tRNS" => transparency = Some(body.to_vec()),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => seen_end = true,
            _ => {}
        }
        cursor = body_end + 4;
    }

    let (width, height, depth, color, _) = header.ok_or(ImageError::Unsupported("png: 缺 IHDR"))?;
    if matches!(color, ColorType::Palette) && palette.is_none() {
        return Err(ImageError::Unsupported("png: 调色板图缺 PLTE"));
    }
    if idat.is_empty() {
        return Err(ImageError::Unsupported("png: 缺 IDAT"));
    }
    let raw = zlib_open(&idat)?;
    let channels = color.channels();
    let bits_per_pixel = u32::from(channels) * u32::from(depth);
    let line_bytes = (width * bits_per_pixel).div_ceil(8) as usize;
    let expected = (line_bytes + 1) * height as usize;
    if raw.len() < expected {
        return Err(ImageError::Unsupported("png: 像素数据不足"));
    }
    let bpp = bits_per_pixel.div_ceil(8) as usize;
    let unfiltered = unfilter(&raw, height as usize, line_bytes, bpp.max(1));

    // 展平成 8 位或 16 位样本
    let out_depth: u8 = if depth == 16 { 16 } else { 8 };
    let mut samples: Vec<u16> =
        Vec::with_capacity(width as usize * height as usize * channels as usize);
    for row in unfiltered.chunks(line_bytes.max(1)) {
        let mut bit_cursor = 0usize;
        for _ in 0..width {
            for _ in 0..channels {
                let value = match depth {
                    16 => {
                        let index = bit_cursor / 8;
                        let high = *row.get(index).unwrap_or(&0);
                        let low = *row.get(index + 1).unwrap_or(&0);
                        bit_cursor += 16;
                        u16::from(high) << 8 | u16::from(low)
                    }
                    8 => {
                        let index = bit_cursor / 8;
                        let value = *row.get(index).unwrap_or(&0);
                        bit_cursor += 8;
                        u16::from(value)
                    }
                    sub => {
                        let index = bit_cursor / 8;
                        let shift = 8 - u32::from(sub) - (bit_cursor as u32 % 8);
                        let byte = *row.get(index).unwrap_or(&0);
                        bit_cursor += usize::from(sub);
                        let mask = (1u16 << sub) - 1;
                        let raw = (u16::from(byte) >> shift) & mask;
                        raw * 255 / mask
                    }
                };
                samples.push(value);
            }
        }
    }

    // 调色板与 tRNS 换成真彩色
    let (layout, samples) = match color {
        ColorType::Palette => {
            let entries = palette.ok_or(ImageError::Unsupported("png: 调色板缺失"))?;
            let alpha = transparency.as_deref();
            let has_alpha = alpha.is_some();
            let mut expanded = Vec::with_capacity(width as usize * height as usize * 4);
            for index in &samples {
                let entry = entries
                    .get(usize::from(*index))
                    .copied()
                    .unwrap_or([0, 0, 0]);
                expanded.push(u16::from(entry[0]));
                expanded.push(u16::from(entry[1]));
                expanded.push(u16::from(entry[2]));
                if has_alpha {
                    let a = alpha
                        .and_then(|table| table.get(usize::from(*index)).copied())
                        .unwrap_or(255);
                    expanded.push(u16::from(a));
                }
            }
            if has_alpha {
                (ChannelLayout::Rgba, expanded)
            } else {
                (ChannelLayout::Rgb, expanded)
            }
        }
        ColorType::Gray if transparency.is_some() => (ChannelLayout::Gray, samples),
        ColorType::Gray => (ChannelLayout::Gray, samples),
        ColorType::GrayAlpha => (ChannelLayout::GrayAlpha, samples),
        ColorType::Rgb => (ChannelLayout::Rgb, samples),
        ColorType::Rgba => (ChannelLayout::Rgba, samples),
    };

    Ok(PngImage {
        width,
        height,
        layout,
        bit_depth: out_depth,
        samples,
    })
}

/// PNG 逆滤波（0 None / 1 Sub / 2 Up / 3 Average / 4 Paeth）。
fn unfilter(raw: &[u8], height: usize, line_bytes: usize, bpp: usize) -> Vec<u8> {
    let mut out = vec![0u8; line_bytes * height];
    for y in 0..height {
        let base = y * (line_bytes + 1);
        let filter = raw[base];
        let line = &raw[base + 1..base + 1 + line_bytes];
        let (previous_rows, current_row) = out.split_at_mut(y * line_bytes);
        let previous = if y == 0 {
            None
        } else {
            Some(&previous_rows[(y - 1) * line_bytes..y * line_bytes])
        };
        let row = &mut current_row[..line_bytes];
        for x in 0..line_bytes {
            let left = if x >= bpp { u16::from(row[x - bpp]) } else { 0 };
            let up = previous.map(|p| u16::from(p[x])).unwrap_or(0);
            let up_left = if x >= bpp {
                previous.map(|p| u16::from(p[x - bpp])).unwrap_or(0)
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => (left + up) / 2,
                4 => paeth(left as i16, up as i16, up_left as i16),
                _ => 0,
            };
            row[x] = (u16::from(line[x]).wrapping_add(predictor) & 0xFF) as u8;
        }
    }
    out
}

fn paeth(a: i16, b: i16, c: i16) -> u16 {
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u16
    } else if pb <= pc {
        b as u16
    } else {
        c as u16
    }
}

/// 编码 PNG（非隔行、滤波 0）。
pub fn encode_png(image: &PngImage) -> Result<Vec<u8>> {
    let color = match image.layout {
        ChannelLayout::Gray => ColorType::Gray,
        ChannelLayout::GrayAlpha => ColorType::GrayAlpha,
        ChannelLayout::Rgb => ColorType::Rgb,
        ChannelLayout::Rgba => ColorType::Rgba,
        _ => {
            return Err(ImageError::Unsupported(
                "png: 只写灰度 / 灰度+alpha / RGB / RGBA",
            ))
        }
    };
    let depth = image.bit_depth;
    if !matches!(depth, 8 | 16) {
        return Err(ImageError::Unsupported("png: 只写 8 / 16 位"));
    }
    if image.width == 0 || image.height == 0 {
        return Err(ImageError::Unsupported("png: 尺寸为 0"));
    }
    let channels = usize::from(image.channels());
    let expected = image.width as usize * image.height as usize * channels;
    if image.samples.len() != expected {
        return Err(ImageError::ShapeMismatch {
            context: "png::encode_png",
            expected,
            got: image.samples.len(),
        });
    }
    let max = image.max_sample();
    let line_bytes = image.width as usize * channels * if depth == 16 { 2 } else { 1 };
    let mut raw = Vec::with_capacity((line_bytes + 1) * image.height as usize);
    for y in 0..image.height as usize {
        raw.push(0);
        for sample in &image.samples
            [y * image.width as usize * channels..(y + 1) * image.width as usize * channels]
        {
            let clamped = (*sample).min(max);
            if depth == 16 {
                raw.extend_from_slice(&clamped.to_be_bytes());
            } else {
                raw.push((clamped & 0xFF) as u8);
            }
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&image.width.to_be_bytes());
    ihdr.extend_from_slice(&image.height.to_be_bytes());
    ihdr.push(depth);
    ihdr.push(match color {
        ColorType::Gray => 0,
        ColorType::Rgb => 2,
        ColorType::GrayAlpha => 4,
        ColorType::Rgba => 6,
        ColorType::Palette => 3,
    });
    ihdr.extend_from_slice(&[0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &zlib_store(&raw));
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    // 直接对「类型 + 块体」分两段查表算 CRC，不再另分配一份 body.len()+4 的拷贝。
    let crc = !crc32_update(crc32_update(0xFFFF_FFFFu32, kind), body);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// 把任意 `ImageBuffer`（线性或 sRGB 描述、f32 存储）**单遍**量化为 8 位 PNG 字节：
///
/// - 样本经 sRGB 传递函数（`ColorSpace::Srgb` 描述则跳过；4096 段 LUT，误差 < 1e-6）后直接量化成
///   「每行滤波字节 0 + 像素字节」的原始流；不先造 `Vec<u16>` 的 `PngImage`，也不需要调用方先造一份
///   8 位中间 `ImageBuffer`（图表导出直接从线性底图出 8 位 PNG）；
/// - IDAT 的 zlib 存储块直接写进输出缓冲（边写边查表算 CRC，不先 `zlib_store` 拷一份再 `write_chunk`
///   拷一份），文件体积与 8 位存储块 PNG 口径一致；
/// - `PngCodec::encode_buffer` 对 U8 缓冲走同一函数；图表导出 / 快照的 8 位 PNG 都走这里。
pub fn encode_png_u8_buffer(buffer: &ImageBuffer) -> Result<Vec<u8>> {
    let desc = *buffer.desc();
    let (color, channels) = match desc.layout {
        ChannelLayout::Gray => (0u8, 1usize),
        ChannelLayout::GrayAlpha => (4, 2),
        ChannelLayout::Rgb => (2, 3),
        ChannelLayout::Rgba => (6, 4),
        _ => {
            return Err(ImageError::Unsupported(
                "png: 只写灰度 / 灰度+alpha / RGB / RGBA",
            ))
        }
    };
    let width = buffer.width() as usize;
    let height = buffer.height() as usize;
    if width == 0 || height == 0 {
        return Err(ImageError::Unsupported("png: 尺寸为 0"));
    }
    let expected = width * height * channels;
    let data = buffer.data();
    if data.len() != expected {
        return Err(ImageError::ShapeMismatch {
            context: "png::encode_png_u8_buffer",
            expected,
            got: data.len(),
        });
    }
    let already_srgb = desc.color.space == ColorSpace::Srgb;
    let stride = width * channels;
    let mut raw = Vec::with_capacity((stride + 1) * height);
    for row in data.chunks_exact(stride) {
        raw.push(0);
        for value in row {
            let encoded = if already_srgb {
                *value
            } else {
                linear_to_srgb_lut(*value)
            };
            raw.push((encoded.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    // 输出缓冲一次预留足：签名 8 + IHDR 25 + IDAT(长度/类型 + zlib 流) + IEND 12。
    let block_count = raw.chunks(STORE_MAX).len().max(1);
    let idat_body = 2 + block_count * 5 + raw.len() + 4;
    let mut out = Vec::with_capacity(8 + 25 + 12 + idat_body + 12);
    out.extend_from_slice(&SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.push(8);
    ihdr.push(color);
    ihdr.extend_from_slice(&[0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    // IDAT：直接写 zlib 头 + 存储块 + Adler-32，并对写入的块体边写边算 CRC。
    out.extend_from_slice(&(idat_body as u32).to_be_bytes());
    out.extend_from_slice(b"IDAT");
    let mut crc = crc32_update(0xFFFF_FFFFu32, b"IDAT");
    let body_start = out.len();
    out.extend_from_slice(&[0x78, 0x01]);
    let mut chunks = raw.chunks(STORE_MAX).peekable();
    if raw.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        while let Some(chunk) = chunks.next() {
            let last = u8::from(chunks.peek().is_none());
            let len = chunk.len() as u16;
            out.push(last);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32(&raw).to_be_bytes());
    crc = crc32_update(crc, &out[body_start..]);
    out.extend_from_slice(&(!crc).to_be_bytes());
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// 线性 `ImageBuffer` → PNG 整数样本（sRGB 编码）。
pub fn from_buffer(buffer: &ImageBuffer) -> Result<PngImage> {
    let desc = *buffer.desc();
    let depth = if desc.depth == BitDepth::U8 { 8 } else { 16 };
    let max = if depth == 16 { 65535.0f32 } else { 255.0 };
    let samples = buffer
        .data()
        .iter()
        .map(|value| {
            // 4096 段线性插值 LUT（误差 < 1e-6，远小于 16 位量化步长 1.5e-5），
            // 替代逐样本 `powf`：PNG 导出 / 快照里 500 万级样本的 sRGB 编码从几十毫秒降到几毫秒。
            let linear = if desc.color.space == ColorSpace::Srgb {
                *value
            } else {
                linear_to_srgb_lut(*value)
            };
            (linear.clamp(0.0, 1.0) * max).round() as u16
        })
        .collect();
    Ok(PngImage {
        width: desc.size.width,
        height: desc.size.height,
        layout: desc.layout,
        bit_depth: depth,
        samples,
    })
}

/// PNG 整数样本 → 线性、非预乘 `ImageBuffer`。
pub fn to_buffer(image: &PngImage) -> Result<ImageBuffer> {
    let depth = if image.bit_depth == 16 {
        BitDepth::U16
    } else {
        BitDepth::U8
    };
    let desc = ImageDesc::new(
        Extent2D {
            width: image.width,
            height: image.height,
        },
        image.layout,
        depth,
    );
    let max = f32::from(image.max_sample());
    let data: Vec<f32> = image
        .samples
        .iter()
        .map(|sample| transfer::srgb_to_linear(f32::from(*sample) / max))
        .collect();
    ImageBuffer::from_pixels(desc, data)
}

/// 解码 PNG 为 **raw、非预乘** `ImageBuffer`（数据图用：法线 / 金属粗糙度 / 遮蔽等不做 sRGB 解码）。
pub fn to_buffer_raw(image: &PngImage) -> Result<ImageBuffer> {
    let depth = if image.bit_depth == 16 {
        BitDepth::U16
    } else {
        BitDepth::U8
    };
    let desc = ImageDesc::new(
        Extent2D {
            width: image.width,
            height: image.height,
        },
        image.layout,
        depth,
    );
    let max = f32::from(image.max_sample());
    let data: Vec<f32> = image
        .samples
        .iter()
        .map(|sample| f32::from(*sample) / max)
        .collect();
    ImageBuffer::from_pixels(desc, data)
}

/// 图像编解码器：PNG 读写全走本文件；JPG 解码转发 `crate::jpeg`（基线哈夫曼）；PSD 解码转发 `crate::psd`，
/// 未落地的形态如实报 `Unsupported`。
#[derive(Clone, Debug, Default)]
pub struct PngCodec;

impl PngCodec {
    /// 解码成线性、非预乘的 `ImageBuffer`（`max_dim` 超限时按最近邻缩小）。
    pub fn decode_buffer(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<ImageBuffer> {
        let image = decode_png(bytes)?;
        let buffer = to_buffer(&image)?;
        shrink(buffer, options.max_dim)
    }

    /// 从线性 `ImageBuffer` 编码 PNG；`quality` 对无损格式无意义。
    pub fn encode_buffer(
        &mut self,
        buffer: &ImageBuffer,
        _options: &CodecOptions,
    ) -> Result<Vec<u8>> {
        // 8 位缓冲（图表导出 / 窗口快照的常用路径）直写字节流，跳过 16 位样本中转。
        if buffer.desc().depth == BitDepth::U8 {
            return encode_png_u8_buffer(buffer);
        }
        encode_png(&from_buffer(buffer)?)
    }
}

/// 最近邻缩小到单边 `max_dim` 以内；`max_dim == 0` 原样返回。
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

/// 文件头探测（不解析像素）。
fn probe_bytes(bytes: &[u8]) -> Option<FormatId> {
    if bytes.len() >= 8 && bytes[..8] == SIGNATURE {
        return Some(FormatId::PNG);
    }
    if bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF] {
        return Some(FormatId::JPG);
    }
    if bytes.len() >= 4 && &bytes[..4] == b"8BPS" {
        return Some(FormatId::PSD);
    }
    None
}

impl ImageCodec for PngCodec {
    fn probe(&self, bytes: &[u8]) -> Option<FormatId> {
        probe_bytes(bytes)
    }

    fn decode(&mut self, bytes: &[u8], options: &CodecOptions) -> ContractResult<DecodedImage> {
        match probe_bytes(bytes) {
            Some(FormatId::PNG) => {
                let buffer = self.decode_buffer(bytes, options)?;
                Ok(decoded_from_buffer(&buffer))
            }
            Some(FormatId::JPG) => {
                // 基线哈夫曼 JPEG：解码归 `crate::jpeg`，这里按 `max_dim` 缩到上限内再交线性缓冲。
                let image = crate::jpeg::decode_jpeg(bytes)?;
                let buffer = crate::jpeg::jpeg_to_buffer_linear(&image)?;
                let buffer = shrink(buffer, options.max_dim)?;
                Ok(decoded_from_buffer(&buffer))
            }
            Some(FormatId::PSD) => Err(ImageError::Unsupported("psd: 图层记录解析尚未实现").into()),
            _ => Err(ImageError::Unsupported("codec: 文件头不识别").into()),
        }
    }

    fn encode(
        &mut self,
        image: &DecodedImage,
        format: FormatId,
        options: &CodecOptions,
    ) -> ContractResult<Vec<u8>> {
        if format != FormatId::PNG {
            return Err(ImageError::Unsupported("codec: 只写 PNG").into());
        }
        let buffer = buffer_from_decoded(image)?;
        Ok(self.encode_buffer(&buffer, options)?)
    }

    fn encodable(&self) -> Vec<FormatId> {
        vec![FormatId::PNG]
    }
}

/// `ImageBuffer` → 契约的解码产物（字节按位深小端，线性非预乘）。
fn decoded_from_buffer(buffer: &ImageBuffer) -> DecodedImage {
    let desc = buffer.desc();
    DecodedImage {
        desc: PixelBufferDesc {
            size: desc.size,
            channels: desc.channels(),
            bit_depth: desc.depth.bytes() * 8,
            color: PixelColor {
                space: ColorSpace::Linear,
                premultiplied: false,
            },
            stride: 0,
        },
        pixels: depth::encode(buffer).unwrap_or_default(),
    }
}

/// 契约的解码产物 → `ImageBuffer`（当作线性非预乘）。
fn buffer_from_decoded(image: &DecodedImage) -> Result<ImageBuffer> {
    let layout = match image.desc.channels {
        1 => ChannelLayout::Gray,
        2 => ChannelLayout::GrayAlpha,
        3 => ChannelLayout::Rgb,
        4 => ChannelLayout::Rgba,
        _ => return Err(ImageError::Unsupported("codec: 只认 1–4 通道")),
    };
    let depth = match image.desc.bit_depth {
        8 => BitDepth::U8,
        16 => BitDepth::U16,
        32 => BitDepth::F32,
        _ => return Err(ImageError::Unsupported("codec: 只认 8 / 16 / 32 位")),
    };
    let desc = ImageDesc::new(image.desc.size, layout, depth).with_space(image.desc.color.space);
    depth::decode(&desc, &image.pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
            .collect()
    }

    fn gradient(width: u32, height: u32, layout: ChannelLayout, bit_depth: u8) -> PngImage {
        let channels = usize::from(layout.channels());
        let max = if bit_depth == 16 { u16::MAX } else { 255 };
        let mut samples = Vec::with_capacity(width as usize * height as usize * channels);
        for y in 0..height {
            for x in 0..width {
                for channel in 0..channels as u32 {
                    let raw = (x * 7 + y * 13 + channel * 31) % (u32::from(max) + 1);
                    samples.push(raw as u16);
                }
            }
        }
        PngImage {
            width,
            height,
            layout,
            bit_depth,
            samples,
        }
    }

    #[test]
    fn png_roundtrips_every_written_layout() {
        for layout in [
            ChannelLayout::Gray,
            ChannelLayout::GrayAlpha,
            ChannelLayout::Rgb,
            ChannelLayout::Rgba,
        ] {
            for bit_depth in [8u8, 16] {
                let image = gradient(7, 5, layout, bit_depth);
                let bytes = encode_png(&image).unwrap();
                let back = decode_png(&bytes).unwrap();
                assert_eq!(back, image, "{layout:?} {bit_depth} 位往返不符");
            }
        }
    }

    #[test]
    fn buffer_roundtrip_stays_inside_quantisation_error() {
        let image = gradient(9, 4, ChannelLayout::Rgba, 8);
        let buffer = to_buffer(&image).unwrap();
        let bytes = PngCodec
            .encode_buffer(&buffer, &CodecOptions::default())
            .unwrap();
        let back = PngCodec
            .decode_buffer(&bytes, &CodecOptions::default())
            .unwrap();
        assert_eq!(back.size(), buffer.size());
        for (left, right) in back.data().iter().zip(buffer.data()) {
            assert!((left - right).abs() < 2.0 / 255.0, "{left} vs {right}");
        }
    }

    #[test]
    fn probe_recognises_png_jpeg_and_psd() {
        let codec = PngCodec;
        assert_eq!(codec.probe(&SIGNATURE), Some(FormatId::PNG));
        assert_eq!(codec.probe(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(FormatId::JPG));
        assert_eq!(codec.probe(b"8BPS0001"), Some(FormatId::PSD));
        assert_eq!(codec.probe(b"nope"), None);
    }

    #[test]
    fn unsupported_formats_report_precisely() {
        let mut codec = PngCodec;
        let options = CodecOptions::default();
        assert!(codec.decode(&[0xFF, 0xD8, 0xFF, 0xE0], &options).is_err());
        assert!(codec.decode(b"8BPS0001", &options).is_err());
        assert_eq!(codec.encodable(), vec![FormatId::PNG]);
        let image = DecodedImage {
            desc: PixelBufferDesc {
                size: Extent2D {
                    width: 1,
                    height: 1,
                },
                channels: 4,
                bit_depth: 8,
                color: PixelColor {
                    space: ColorSpace::Linear,
                    premultiplied: false,
                },
                stride: 0,
            },
            pixels: vec![0, 0, 0, 255],
        };
        assert!(codec.encode(&image, FormatId::JPG, &options).is_err());
        let png = codec.encode(&image, FormatId::PNG, &options).unwrap();
        let decoded = codec.decode(&png, &options).unwrap();
        assert_eq!(decoded.desc.channels, 4);
        assert_eq!(
            decoded.size(),
            Extent2D {
                width: 1,
                height: 1
            }
        );
    }

    #[test]
    fn external_png_from_gdi_plus_decodes() {
        // 由 GDI+（System.Drawing）写出：含 sRGB / gAMA / pHYs 等非必须块、动态哈夫曼、
        // 自适应滤波，正好覆盖「不是本 crate 自产」的那条路。
        let hex = concat!(
            "89504e470d0a1a0a0000000d49484452000000140000000a0806000000b4557ee6",
            "000000017352474200aece1ce90000000467414d410000b18f0bfc610500000009",
            "7048597300000ec300000ec301c76fa8640000025149444154384f05c14184e756",
            "1cc0f15f95d525667558f28c8e2dd1ea30c42b7fad86a5f6101eb54bf4309786be",
            "56979c4a89e58d1efeccb161f569c96928a187b7875c9750ead19cf694eb235a7a",
            "5a7a5dbefd7c4444c844c84528442845a844a84568446845e844e845388a3088",
            "308a3089308bb088b08ab089b08b20a2844cbd4daeee50a8bb942aa352f7a8d529",
            "8dba4fab723a7546afce39aaf71954c1a83e645217ccea924595acea6336756057",
            "9f22a2854cdf21d719853ea5d439953ea7d6058dbea0d5259d3ed0eb8aa3fe9c41",
            "d78cfa0b26dd30eb2b16ddb2ea6fd974c7aebf47c40899b94b6e4e29cc19a529a8",
            "cc25b539d09887b4a6a6334fe8cd1547f33583e918cd0f4ce69ad9dcb09881d5fc",
            "ca666ed9cdef885821b319b9cd296c41694b2a5b51db9ac636b4b6a5b31dbded39",
            "da23831d18edc86427663bb3d885d5ae6c7663b73b224ec8dc3d72774ee12e295d",
            "45e50cb5bba2714f695d4fe76ee89de7e87e637033a3fb83c9bd627689c5bd6675",
            "b0b91376f71e225ec8fc29b92f28fc81d2d754fe8ada7734fe9ad60f74fe96decf",
            "1cfd9f0c7e63f4ff32f937ccfe84c53f60f59acd3f62f75f2212842cdc270f1714",
            "e1216568a8c253ea704d139ed386892ebca40faf38867f18c21bc6f02e53f88039",
            "7cc6121eb3866fd8c233f6f0132251c8624e1e4b8a5853c6962af6d471a089136d",
            "5ce8e2461f5f738cef30c4078cf113a6f898397ec7127f648dbfb0c517ec312292",
            "842c9d91a703457a42993aaa74439d6e69d24bdab4d1a5ffe8d309c7f411437ac4",
            "98be624acf98d3cf2ce9056bfa8b2dfdcd9edee27f1245ba6e30dbe50300000000",
            "49454e44ae426082",
        );
        let bytes = unhex(hex);
        let image = decode_png(&bytes).unwrap();
        assert_eq!((image.width, image.height), (20, 10));
        assert_eq!(image.layout, ChannelLayout::Rgba);
        assert_eq!(image.bit_depth, 8);
        for y in 0..10u32 {
            for x in 0..20u32 {
                let offset = ((y * 20 + x) * 4) as usize;
                assert_eq!(image.samples[offset], ((x * 12) % 256) as u16);
                assert_eq!(image.samples[offset + 1], ((y * 25) % 256) as u16);
                assert_eq!(image.samples[offset + 2], ((x * y * 3) % 256) as u16);
                assert_eq!(image.samples[offset + 3], 255);
            }
        }
    }

    #[test]
    fn broken_png_is_rejected() {
        assert!(decode_png(b"not a png").is_err());
        let mut bytes = encode_png(&gradient(2, 2, ChannelLayout::Rgba, 8)).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF; // 破坏 IEND 的 CRC
        assert!(decode_png(&bytes).is_err());
    }

    #[test]
    fn max_dim_shrinks_by_nearest_neighbour() {
        let image = gradient(40, 20, ChannelLayout::Rgb, 8);
        let bytes = encode_png(&image).unwrap();
        let options = CodecOptions {
            max_dim: 10,
            ..CodecOptions::default()
        };
        let buffer = PngCodec.decode_buffer(&bytes, &options).unwrap();
        assert_eq!(buffer.width(), 10);
        assert_eq!(buffer.height(), 5);
    }
}
