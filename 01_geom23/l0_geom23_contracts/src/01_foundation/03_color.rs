//! 色彩契约（Stable，`00_doc/00_契约.md` §2.3）。
//!
//! 口径：计算一律线性；文档 alpha 非预乘，GPU 纹理内部可预乘；
//! 显示编码统一在 Present 阶段做一次。

/// 像素色彩空间标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    /// sRGB 编码值。
    Srgb,
    /// 线性值。
    Linear,
    /// 未定义语义的原始字节（遮罩、深度、法线等）。
    Raw,
    /// 未标注：缺省按 sRGB 处理并在迁移时打标（§2.3）。
    Auto,
}

/// 一块像素数据的色彩描述。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelColor {
    /// 色彩空间。
    pub space: ColorSpace,
    /// alpha 是否已预乘。
    pub premultiplied: bool,
}

/// 一次色彩转换的句柄，由实现方分配，调用方只做比较与引用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConversionId(pub u64);

/// 色彩转换登记表：渲染与图像之间唯一的口子。
pub trait ColorConvert {
    /// 申请一次 `src → dst` 的转换，返回可缓存的句柄。
    fn request(&mut self, src: PixelColor, dst: PixelColor) -> ConversionId;
}
