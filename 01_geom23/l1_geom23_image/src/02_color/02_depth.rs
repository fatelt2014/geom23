//! 位深量化与 8 / 16 / 32 编解码（`图像.md` §5.2、§11.4）。
//!
//! 存储恒为 `f32`；位深是「值会被量化到哪个网格」的描述：
//!
//! - [`quantize`]：换标签并把每个样本吸附到目标网格（`U8` → `k / 255`）；
//! - [`encode`] / [`decode`]：缓冲 ↔ 字节，**小端**（与 GPU 上传一致；PNG 之类大端
//!   容器由 `l5_geom23_io` 自己在容器层翻转，本层不猜容器语义）。

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::mode::BitDepth;

/// 把缓冲量化到目标位深的网格；`F32` 只换标签、不动值。
pub fn quantize(buf: &ImageBuffer, depth: BitDepth) -> ImageBuffer {
    let mut desc = *buf.desc();
    desc.depth = depth;
    let max = f64::from(depth.quant_max());
    let data: Vec<f32> = if depth.is_float() {
        buf.data().to_vec()
    } else {
        buf.data()
            .iter()
            .map(|v| {
                let unit = f64::from(v.clamp(0.0, 1.0));
                ((unit * max).round() / max) as f32
            })
            .collect()
    };
    ImageBuffer::from_pixels(desc, data).expect("量化不改形状")
}

/// 按 `desc().depth` 把缓冲编成字节（小端）。
pub fn encode(buf: &ImageBuffer) -> Result<Vec<u8>> {
    let depth = buf.desc().depth;
    let bytes = usize::from(depth.bytes());
    let mut out = Vec::with_capacity(buf.data().len() * bytes);
    match depth {
        BitDepth::U8 => {
            for v in buf.data() {
                out.push(unit_to_u8(*v));
            }
        }
        BitDepth::U16 => {
            for v in buf.data() {
                out.extend_from_slice(&unit_to_u16(*v).to_le_bytes());
            }
        }
        BitDepth::F32 => {
            for v in buf.data() {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// 把字节解成缓冲；长度必须够 `desc.samples() × 每通道字节数`，多了忽略。
pub fn decode(desc: &ImageDesc, bytes: &[u8]) -> Result<ImageBuffer> {
    let bytes_per_sample = usize::from(desc.depth.bytes());
    let expected = desc.samples() * bytes_per_sample;
    if bytes.len() < expected {
        return Err(ImageError::BufferTooSmall {
            expected,
            got: bytes.len(),
        });
    }

    let data: Vec<f32> = match desc.depth {
        BitDepth::U8 => bytes[..expected].iter().map(|b| u8_to_unit(*b)).collect(),
        BitDepth::U16 => bytes[..expected]
            .chunks_exact(2)
            .map(|c| u16_to_unit(u16::from_le_bytes([c[0], c[1]])))
            .collect(),
        BitDepth::F32 => bytes[..expected]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    };

    ImageBuffer::from_pixels(*desc, data)
}

/// 0..=1 → 8 位。
pub fn unit_to_u8(v: f32) -> u8 {
    (f64::from(v.clamp(0.0, 1.0)) * 255.0).round() as u8
}

/// 0..=1 → 16 位。
pub fn unit_to_u16(v: f32) -> u16 {
    (f64::from(v.clamp(0.0, 1.0)) * 65_535.0).round() as u16
}

/// 8 位 → 0..=1。
pub fn u8_to_unit(v: u8) -> f32 {
    f32::from(v) / 255.0
}

/// 16 位 → 0..=1。
pub fn u16_to_unit(v: u16) -> f32 {
    f32::from(v) / 65_535.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::ImageBuffer;
    use crate::layout::ChannelLayout;
    use geom23_contracts::base::Extent2D;

    fn desc(layout: ChannelLayout, depth: BitDepth) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            layout,
            depth,
        )
    }

    #[test]
    fn u8_encode_decode_round_trips_exactly() {
        let d = desc(ChannelLayout::Rgba, BitDepth::U8);
        let mut buf = ImageBuffer::new(d);
        buf.data_mut()
            .copy_from_slice(&[1.0, 0.0, 0.5, 1.0, 0.25, 0.75, 0.0, 0.5]);
        let bytes = encode(&buf).expect("u8 encode");
        assert_eq!(bytes.len(), 8);
        assert_eq!(&bytes[..4], &[255, 0, 128, 255]);
        let back = decode(&d, &bytes).expect("u8 decode");
        // 8 位网格上的值才能无损往返：与量化后的缓冲逐值相等。
        assert_eq!(back, quantize(&buf, BitDepth::U8));
    }

    #[test]
    fn u16_encode_decode_round_trips_exactly() {
        let d = desc(ChannelLayout::Gray, BitDepth::U16);
        let mut buf = ImageBuffer::new(d);
        buf.data_mut().copy_from_slice(&[0.0, 1.0]);
        let bytes = encode(&buf).expect("u16 encode");
        assert_eq!(bytes.len(), 4);
        let back = decode(&d, &bytes).expect("u16 decode");
        assert_eq!(back, buf);
    }

    #[test]
    fn f32_keeps_out_of_range_values() {
        let d = desc(ChannelLayout::Gray, BitDepth::F32);
        let mut buf = ImageBuffer::new(d);
        buf.data_mut().copy_from_slice(&[-0.5, 2.0]);
        let bytes = encode(&buf).expect("f32 encode");
        let back = decode(&d, &bytes).expect("f32 decode");
        assert_eq!(back.data(), &[-0.5, 2.0]);
    }

    #[test]
    fn decode_reports_short_buffer() {
        let d = desc(ChannelLayout::Rgba, BitDepth::U8);
        let err = decode(&d, &[0, 0, 0]).unwrap_err();
        assert_eq!(
            err,
            ImageError::BufferTooSmall {
                expected: 8,
                got: 3
            }
        );
    }

    #[test]
    fn quantize_snaps_to_grid() {
        let d = desc(ChannelLayout::Gray, BitDepth::F32);
        let mut buf = ImageBuffer::new(d);
        buf.data_mut().copy_from_slice(&[0.3, 0.7]);
        let quantized = quantize(&buf, BitDepth::U8);
        assert_eq!(quantized.desc().depth, BitDepth::U8);
        assert!((quantized.data()[0] - 77.0 / 255.0).abs() < 1e-6);
        assert!((quantized.data()[1] - 178.0 / 255.0).abs() < 1e-6);
        assert_eq!(quantize(&buf, BitDepth::F32), buf);
    }
}
