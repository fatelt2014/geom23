//! 通道拆分与合并（`图像.md` §4 `channel`）。
//!
//! 拆出来的每个通道都是一张 `Gray` 板（同样的尺寸、位深、色彩空间），
//! 这样「通道面板」与「蒙版 / 选区」可以共用同一种数据形状。

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;

/// 支持的布局：`Gray / GrayAlpha / Rgb / Rgba`（CMYK / Lab 待三期）。
fn guard(layout: ChannelLayout) -> Result<()> {
    match layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => Ok(()),
        _ => Err(ImageError::Unsupported(
            "通道拆分只接通 Gray / RGB 系，CMYK 与 Lab 待三期",
        )),
    }
}

/// 拆成逐通道的灰度板，顺序即内存顺序（`R, G, B, A`）。
pub fn split(buf: &ImageBuffer) -> Result<Vec<ImageBuffer>> {
    guard(buf.desc().layout)?;

    let width = buf.width();
    let height = buf.height();
    let channels = buf.channels() as usize;
    let mut planes = Vec::with_capacity(channels);

    for channel in 0..channels {
        let mut desc = ImageDesc::new(buf.size(), ChannelLayout::Gray, buf.desc().depth);
        desc.color = buf.desc().color;
        let mut plane = ImageBuffer::new(desc);
        for y in 0..height {
            for x in 0..width {
                let src = buf.pixel(x, y).expect("遍历范围内");
                let value = src[channel];
                plane.pixel_mut(x, y).expect("同尺寸")[0] = value;
            }
        }
        planes.push(plane);
    }
    Ok(planes)
}

/// 把若干张灰度板合并成目标布局；通道数必须与布局一致。
pub fn merge(channels: &[ImageBuffer], layout: ChannelLayout) -> Result<ImageBuffer> {
    guard(layout)?;

    let expected = layout.channels() as usize;
    if channels.len() != expected {
        return Err(ImageError::ShapeMismatch {
            context: "通道合并的通道数",
            expected,
            got: channels.len(),
        });
    }
    let first = channels
        .first()
        .ok_or(ImageError::Unsupported("通道合并需要至少一个通道"))?;
    let size = first.size();
    for channel in channels {
        if channel.size() != size {
            return Err(ImageError::ShapeMismatch {
                context: "通道合并的尺寸",
                expected: size.width as usize * size.height as usize,
                got: channel.size().width as usize * channel.size().height as usize,
            });
        }
    }

    let mut desc = ImageDesc::new(size, layout, first.desc().depth);
    desc.color = first.desc().color;
    let mut out = ImageBuffer::new(desc);
    for y in 0..size.height {
        for x in 0..size.width {
            let dst = out.pixel_mut(x, y).expect("同尺寸");
            for (i, channel) in channels.iter().enumerate() {
                dst[i] = channel.pixel(x, y).expect("同尺寸")[0];
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn rgba_2x1() -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut()
            .copy_from_slice(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]);
        buf
    }

    #[test]
    fn split_then_merge_round_trips() {
        let buf = rgba_2x1();
        let planes = split(&buf).expect("rgba");
        assert_eq!(planes.len(), 4);
        assert_eq!(planes[0].desc().layout, ChannelLayout::Gray);
        assert_eq!(planes[2].data(), &[0.3, 0.7]);
        let back = merge(&planes, ChannelLayout::Rgba).expect("4 planes");
        assert_eq!(back, buf);
    }

    #[test]
    fn merge_rejects_wrong_channel_count() {
        let buf = rgba_2x1();
        let planes = split(&buf).expect("rgba");
        assert!(matches!(
            merge(&planes[..3], ChannelLayout::Rgba),
            Err(ImageError::ShapeMismatch { .. })
        ));
    }

    #[test]
    fn cmyk_is_rejected() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Cmyk,
            BitDepth::U8,
        );
        let buf = ImageBuffer::new(desc);
        assert!(matches!(split(&buf), Err(ImageError::Unsupported(_))));
    }
}
