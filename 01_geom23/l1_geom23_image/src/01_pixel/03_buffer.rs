//! 像素缓冲与图像元信息（`图像.md` §5.1）。
//!
//! 一块缓冲自带完整描述（尺寸 / 通道布局 / 位深 / 色彩），所以任何函数都能只凭
//! `&ImageBuffer` 判断「这块像素该怎么解释」，不需要外部再传一堆参数。

use geom23_contracts::base::Extent2D;
use geom23_contracts::color::{ColorSpace, PixelColor};
use geom23_contracts::pixel::PixelBufferDesc;
use geom23_math::array::Array;

use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::{BitDepth, ColorMode};
use crate::profile::IccProfile;

/// 家族默认的像素色彩描述：线性、非预乘（`00_doc/00_契约.md` §2.3）。
pub const LINEAR: PixelColor = PixelColor {
    space: ColorSpace::Linear,
    premultiplied: false,
};

/// 一块像素的完整描述。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageDesc {
    /// 尺寸，像素。
    pub size: Extent2D,
    /// 通道布局。
    pub layout: ChannelLayout,
    /// 每颜色通道的量化位深。
    pub depth: BitDepth,
    /// 色彩描述。
    pub color: PixelColor,
}

impl ImageDesc {
    /// 新建：色彩默认 [`LINEAR`]（线性、非预乘）。
    pub fn new(size: Extent2D, layout: ChannelLayout, depth: BitDepth) -> Self {
        Self {
            size,
            layout,
            depth,
            color: LINEAR,
        }
    }

    /// 改色彩空间（builder 风格，预乘位保持）。
    pub fn with_space(mut self, space: ColorSpace) -> Self {
        self.color.space = space;
        self
    }

    /// 改预乘位（builder 风格；真正乘/除走 [`crate::premultiply`]）。
    pub fn with_premultiplied(mut self, premultiplied: bool) -> Self {
        self.color.premultiplied = premultiplied;
        self
    }

    /// 通道总数（含 alpha）。
    pub const fn channels(&self) -> u8 {
        self.layout.channels()
    }

    /// 样本总数 `宽 × 高 × 通道数`。
    pub fn samples(&self) -> usize {
        self.size.width as usize * self.size.height as usize * self.channels() as usize
    }

    /// 每行字节数（紧排）。
    pub fn stride_bytes(&self) -> u32 {
        self.size.width * self.channels() as u32 * self.depth.bytes() as u32
    }

    /// 转成契约层的 `PixelBufferDesc`（`stride = 0` 表示紧排，§5 `pixel`）。
    pub fn to_contract(&self) -> PixelBufferDesc {
        PixelBufferDesc {
            size: self.size,
            channels: self.channels(),
            bit_depth: self.depth.bytes() * 8,
            color: self.color,
            stride: 0,
        }
    }
}

/// 行主序交错的像素缓冲，`data.len() == 宽 × 高 × 通道数`。
///
/// 值域 `0..=1`（`BitDepth::F32` 允许越界）；遍历按行连续，Y 向下（§2.6）。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageBuffer {
    desc: ImageDesc,
    data: Vec<f32>,
}

impl ImageBuffer {
    /// 新建全 0 缓冲（黑、alpha = 0）。
    pub fn new(desc: ImageDesc) -> Self {
        let data = vec![0.0; desc.samples()];
        Self { desc, data }
    }

    /// 新建填充同一个值的缓冲；`value` 越界会被夹到 `0..=1`。
    pub fn filled(desc: ImageDesc, value: f32) -> Self {
        let data = vec![value.clamp(0.0, 1.0); desc.samples()];
        Self { desc, data }
    }

    /// 用已有像素构造；长度必须等于 `desc.samples()`。
    pub fn from_pixels(desc: ImageDesc, data: Vec<f32>) -> Result<Self> {
        let expected = desc.samples();
        if data.len() != expected {
            return Err(ImageError::ShapeMismatch {
                context: "ImageBuffer::from_pixels",
                expected,
                got: data.len(),
            });
        }
        Ok(Self { desc, data })
    }

    /// 从外部裸 texels 构造（跨层适配入口，协作看板 2026-12-25 裁定 ①）。
    ///
    /// 只吃「尺寸 + 通道数 + 值」，**不引入**任何输出侧类型（如软光栅的 `ColorTarget`）：
    /// 调用方把它的 texels 切片交进来即可，本 crate 不反向依赖上层的缓冲类型。
    /// 通道数按 1 / 2 / 3 / 4 映射到 [`ChannelLayout`]，其余（如 5）报 `Unsupported`——
    /// CMYK 的 4 通道与 `Rgba` 同数，故只认 `Rgba` 语义，要 CMYK 请走
    /// [`ImageBuffer::from_pixels`] 自己给描述。
    ///
    /// 值按位复制、**不做**位深量化与色彩空间假设：描述固定是线性、非预乘、`F32`
    /// （`00_doc/00_契约.md` §2.3 家族计算口径）。
    pub fn from_texels(size: Extent2D, channels: u32, texels: &[f32]) -> Result<Self> {
        let layout = match channels {
            1 => ChannelLayout::Gray,
            2 => ChannelLayout::GrayAlpha,
            3 => ChannelLayout::Rgb,
            4 => ChannelLayout::Rgba,
            _ => {
                return Err(ImageError::Unsupported(
                    "ImageBuffer::from_texels: 只支持 1..=4 通道",
                ))
            }
        };
        let desc = ImageDesc::new(size, layout, BitDepth::F32);
        Self::from_pixels(desc, texels.to_vec())
    }

    /// 同 [`Self::from_texels`]，但直接搬入调用方的 `Vec<f32>`（零拷贝，供上屏缓冲乒乓复用）。
    pub fn from_vec(size: Extent2D, channels: u32, data: Vec<f32>) -> Result<Self> {
        let layout = match channels {
            1 => ChannelLayout::Gray,
            2 => ChannelLayout::GrayAlpha,
            3 => ChannelLayout::Rgb,
            4 => ChannelLayout::Rgba,
            _ => {
                return Err(ImageError::Unsupported(
                    "ImageBuffer::from_vec: 只支持 1..=4 通道",
                ))
            }
        };
        let desc = ImageDesc::new(size, layout, BitDepth::F32);
        Self::from_pixels(desc, data)
    }

    /// 取出底层像素 `Vec<f32>`（零拷贝，移到别处再经 [`Self::from_vec`] 换回来）。
    #[must_use]
    pub fn into_data(self) -> Vec<f32> {
        self.data
    }

    /// 描述。
    pub fn desc(&self) -> &ImageDesc {
        &self.desc
    }

    /// 描述的可变引用：**只用来改元信息**（色彩空间、预乘位、位深标签）。
    ///
    /// 改通道布局或尺寸要重排数据，请走 [`crate::convert::convert_mode`] /
    /// [`crate::resample::resample`]，不要直接改这里。
    pub fn desc_mut(&mut self) -> &mut ImageDesc {
        &mut self.desc
    }

    /// 尺寸。
    pub fn size(&self) -> Extent2D {
        self.desc.size
    }

    /// 宽。
    pub fn width(&self) -> u32 {
        self.desc.size.width
    }

    /// 高。
    pub fn height(&self) -> u32 {
        self.desc.size.height
    }

    /// 通道数（含 alpha）。
    pub fn channels(&self) -> u8 {
        self.desc.channels()
    }

    /// 全部像素数据。
    pub fn data(&self) -> &[f32] {
        &self.data
    }

    /// 全部像素数据的可变引用。
    pub fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }

    /// 取一个像素的通道切片；越界返回 `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<&[f32]> {
        let at = self.offset(x, y)?;
        let channels = self.channels() as usize;
        self.data.get(at..at + channels)
    }

    /// 取一个像素的可变通道切片；越界返回 `None`。
    pub fn pixel_mut(&mut self, x: u32, y: u32) -> Option<&mut [f32]> {
        let at = self.offset(x, y)?;
        let channels = self.channels() as usize;
        self.data.get_mut(at..at + channels)
    }

    /// 取一整行（`len == 宽 × 通道数`）；越界返回 `None`。
    pub fn row(&self, y: u32) -> Option<&[f32]> {
        if y >= self.desc.size.height {
            return None;
        }
        let row_len = self.desc.size.width as usize * self.channels() as usize;
        let at = y as usize * row_len;
        self.data.get(at..at + row_len)
    }

    /// 一行的可变切片。
    pub fn row_mut(&mut self, y: u32) -> Option<&mut [f32]> {
        if y >= self.desc.size.height {
            return None;
        }
        let row_len = self.desc.size.width as usize * self.channels() as usize;
        let at = y as usize * row_len;
        self.data.get_mut(at..at + row_len)
    }

    /// 转成 `geom23_math` 的 `H × W × C` 数组（f64），供统计 / 线代 / 重采样核使用。
    pub fn to_array(&self) -> Array {
        let shape = vec![
            self.desc.size.height as usize,
            self.desc.size.width as usize,
            self.channels() as usize,
        ];
        let data: Vec<f64> = self.data.iter().map(|v| f64::from(*v)).collect();
        Array::from_vec(shape, data).expect("形状与数据长度由 ImageBuffer 自身保证一致")
    }

    /// 从 `H × W × C` 数组灌回缓冲；形状必须与 `desc` 相符。
    pub fn from_array(desc: ImageDesc, array: &Array) -> Result<Self> {
        let expected = desc.samples();
        if array.len() != expected {
            return Err(ImageError::ShapeMismatch {
                context: "ImageBuffer::from_array",
                expected,
                got: array.len(),
            });
        }
        let data: Vec<f32> = array.data().iter().map(|v| *v as f32).collect();
        Self::from_pixels(desc, data)
    }

    /// 线性下标。
    fn offset(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.desc.size.width || y >= self.desc.size.height {
            return None;
        }
        Some((y as usize * self.desc.size.width as usize + x as usize) * self.channels() as usize)
    }
}

/// 「一张图」的元信息快照：文档层与 io 侧交换用，不含像素。
#[derive(Clone, Debug, PartialEq)]
pub struct ImageInfo {
    /// 宽。
    pub width: u32,
    /// 高。
    pub height: u32,
    /// 文档模式。
    pub mode: ColorMode,
    /// 量化位深。
    pub depth: BitDepth,
    /// 分辨率，PPI（打印尺寸用）。
    pub resolution_ppi: f32,
    /// 输入侧 ICC 特性文件；`None` 表示按 sRGB 处理。
    pub icc: Option<IccProfile>,
}

impl ImageInfo {
    /// 从缓冲描述推导（ICC 留空，由 io 侧补）。
    pub fn from_desc(desc: &ImageDesc, resolution_ppi: f32) -> Self {
        Self {
            width: desc.size.width,
            height: desc.size.height,
            mode: desc.layout.mode(),
            depth: desc.depth,
            resolution_ppi,
            icc: None,
        }
    }
}

/// 原样拷贝一块像素区域（不做缩放 / 混合 / 色彩换算）。
///
/// 从 `source` 的 `source_origin = [x, y]` 取 `width × height`，写到 `target` 的
/// `target_origin`；越界部分自动裁掉（以两侧剩余宽高与目标画幅的最小值为准）。
/// 要求两侧通道数一致；返回实际拷贝的像素行数（宽或高裁成 0 时为 0）。
///
/// # Errors
///
/// 两侧通道数不同返回 `Unsupported`（不允许静默错位拷字节）。
pub fn copy_region(
    source: &ImageBuffer,
    source_origin: [u32; 2],
    target: &mut ImageBuffer,
    target_origin: [u32; 2],
    width: u32,
    height: u32,
) -> Result<u32> {
    if source.channels() != target.channels() {
        return Err(ImageError::Unsupported(
            "copy_region 要求源与目标的通道数一致",
        ));
    }
    if width == 0 || height == 0 {
        return Ok(0);
    }
    let channels = source.channels() as usize;
    let copy_w = width
        .min(source.width().saturating_sub(source_origin[0]))
        .min(target.width().saturating_sub(target_origin[0])) as usize;
    let copy_h = height
        .min(source.height().saturating_sub(source_origin[1]))
        .min(target.height().saturating_sub(target_origin[1])) as usize;
    if copy_w == 0 || copy_h == 0 {
        return Ok(0);
    }
    let src_stride = source.width() as usize * channels;
    let dst_stride = target.width() as usize * channels;
    let row_len = copy_w * channels;
    let src_data = source.data();
    let dst_data = target.data_mut();
    for row in 0..copy_h {
        let src_start = (source_origin[1] as usize + row) * src_stride
            + source_origin[0] as usize * channels;
        let dst_start = (target_origin[1] as usize + row) * dst_stride
            + target_origin[0] as usize * channels;
        dst_data[dst_start..dst_start + row_len]
            .copy_from_slice(&src_data[src_start..src_start + row_len]);
    }
    Ok(copy_h as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba_desc(w: u32, h: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: w,
                height: h,
            },
            ChannelLayout::Rgba,
            BitDepth::U8,
        )
    }

    #[test]
    fn desc_reports_samples_and_stride() {
        let desc = rgba_desc(4, 3);
        assert_eq!(desc.channels(), 4);
        assert_eq!(desc.samples(), 48);
        assert_eq!(desc.stride_bytes(), 16);
        let contract = desc.to_contract();
        assert_eq!(contract.channels, 4);
        assert_eq!(contract.bit_depth, 8);
        assert_eq!(contract.stride, 0);
    }

    #[test]
    fn pixel_and_row_are_bounds_checked() {
        let mut buf = ImageBuffer::new(rgba_desc(2, 2));
        buf.pixel_mut(1, 1).expect("inside")[3] = 0.5;
        assert_eq!(buf.pixel(1, 1).expect("inside")[3], 0.5);
        assert!(buf.pixel(2, 0).is_none());
        assert!(buf.row(2).is_none());
        assert_eq!(buf.row(0).expect("row 0").len(), 8);
    }

    #[test]
    fn copy_region_copies_offset_rows_and_clips_to_bounds() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 3,
                height: 2,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let mut source = ImageBuffer::new(desc);
        for (index, pixel) in source.data_mut().chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(&[index as f32, 0.0, 0.0, 1.0]);
        }
        let mut target = ImageBuffer::new(desc);
        // 从源 (1,0) 拷 2×2 到目标 (1,0)：目标第二列会越界，只拷 1 列 × 2 行。
        let rows = copy_region(&source, [1, 0], &mut target, [1, 0], 2, 2).unwrap();
        assert_eq!(rows, 2);
        assert_eq!(target.pixel(0, 0).unwrap()[0], 0.0);
        assert_eq!(target.pixel(1, 0).unwrap()[0], 1.0);
        assert_eq!(target.pixel(2, 0).unwrap()[0], 2.0);
        assert_eq!(target.pixel(1, 1).unwrap()[0], 4.0, "源第二行 (1,1)=4");
        // 通道数不同显式报错。
        let mut rgb = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 2,
                height: 2,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        ));
        assert!(copy_region(&source, [0, 0], &mut rgb, [0, 0], 2, 2).is_err());
    }

    #[test]
    fn from_pixels_rejects_short_data() {
        let err = ImageBuffer::from_pixels(rgba_desc(2, 2), vec![0.0; 15]).unwrap_err();
        assert_eq!(
            err,
            ImageError::ShapeMismatch {
                context: "ImageBuffer::from_pixels",
                expected: 16,
                got: 15
            }
        );
    }

    #[test]
    fn array_bridge_round_trips() {
        let mut buf = ImageBuffer::filled(rgba_desc(2, 1), 0.25);
        buf.pixel_mut(0, 0).expect("inside")[0] = 1.0;
        let array = buf.to_array();
        assert_eq!(array.shape(), &[1, 2, 4]);
        let back = ImageBuffer::from_array(*buf.desc(), &array).expect("same shape");
        assert_eq!(back, buf);
    }

    #[test]
    fn from_texels_copies_the_slice_and_uses_linear_f32() {
        let size = Extent2D {
            width: 2,
            height: 1,
        };
        let texels = [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0];
        let buf = ImageBuffer::from_texels(size, 4, &texels).expect("4 channels");
        assert_eq!(buf.desc().layout, ChannelLayout::Rgba);
        assert_eq!(buf.desc().depth, BitDepth::F32);
        assert_eq!(buf.desc().color, LINEAR);
        assert_eq!(buf.data(), &texels);
        assert_eq!(buf.pixel(1, 0).expect("inside"), [0.0, 1.0, 0.0, 1.0]);
        // 1 / 2 / 3 通道各自映射
        assert_eq!(
            ImageBuffer::from_texels(size, 1, &[0.5, 0.5])
                .expect("gray")
                .desc()
                .layout,
            ChannelLayout::Gray
        );
        assert_eq!(
            ImageBuffer::from_texels(size, 2, &[0.5; 4])
                .expect("ga")
                .desc()
                .layout,
            ChannelLayout::GrayAlpha
        );
        assert_eq!(
            ImageBuffer::from_texels(size, 3, &[0.5; 6])
                .expect("rgb")
                .desc()
                .layout,
            ChannelLayout::Rgb
        );
    }

    #[test]
    fn from_texels_rejects_length_and_channel_mismatch() {
        let size = Extent2D {
            width: 2,
            height: 2,
        };
        let err = ImageBuffer::from_texels(size, 4, &[0.0; 15]).unwrap_err();
        assert_eq!(
            err,
            ImageError::ShapeMismatch {
                context: "ImageBuffer::from_pixels",
                expected: 16,
                got: 15
            }
        );
        assert_eq!(
            ImageBuffer::from_texels(size, 5, &[0.0; 20]).unwrap_err(),
            ImageError::Unsupported("ImageBuffer::from_texels: 只支持 1..=4 通道")
        );
    }
}
