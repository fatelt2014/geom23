//! 图像编解码契约（Provisional）。
//!
//! `l1_geom23_image` 与 `l5_geom23_io` 之间的唯一接缝：谁能读写 PNG / JPG / PSD，
//! 由实现方注册；调用方只按 [`FormatId`] 说话。
//!
//! 口径（§2.3）：解码结果默认线性、非预乘；`premultiplied` 为真时表示实现方已按
//! 纹理要求预乘，显示编码仍只在上屏阶段做。

use crate::base::{Color4, Extent2D};
use crate::error::Result;
use crate::format::FormatId;
use crate::pixel::PixelBufferDesc;

/// 编解码参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodecOptions {
    /// 单边最大像素；超出由实现方等比缩小，0 表示不限制。
    pub max_dim: u32,
    /// 输出是否预乘 alpha。
    pub premultiplied: bool,
    /// 编码质量 0..=100，无损格式忽略。
    pub quality: u8,
    /// 是否保留元数据（ICC、EXIF、图层名）。
    pub preserve_metadata: bool,
    /// 解码时用于填透明区的背景色（线性，§2.3）。
    pub background: Color4,
}

impl Default for CodecOptions {
    fn default() -> Self {
        Self {
            max_dim: 0,
            premultiplied: false,
            quality: 90,
            preserve_metadata: true,
            background: Color4::default(),
        }
    }
}

/// 解码产物：描述 + 字节。字节按 `desc` 解释，契约层不记账。
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    /// 像素描述。
    pub desc: PixelBufferDesc,
    /// 像素字节，长度等于 `desc.size` × 通道 × 位深 / 8（`stride` 为 0 时）。
    pub pixels: Vec<u8>,
}

impl DecodedImage {
    /// 尺寸。
    pub const fn size(&self) -> Extent2D {
        self.desc.size
    }
}

/// 图像编解码器：一种或多种格式由一个实现方统一提供。
pub trait ImageCodec {
    /// 按文件头探测，不解析像素。
    fn probe(&self, bytes: &[u8]) -> Option<FormatId>;

    /// 解码。
    fn decode(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<DecodedImage>;

    /// 编码；`format` 不被本实现方支持时返回
    /// [`crate::error::ContractError::Unsupported`]。
    fn encode(
        &mut self,
        image: &DecodedImage,
        format: FormatId,
        options: &CodecOptions,
    ) -> Result<Vec<u8>>;

    /// 本实现方支持的编码格式。
    fn encodable(&self) -> Vec<FormatId>;
}
