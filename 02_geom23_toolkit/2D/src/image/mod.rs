// USD 符合性待核：未过契约 §21 三闸
//! 是什么：图像入口：格式识别、解码、编码与像素格式（PNG / JPEG ↔ 8 位 RGBA）。
//! 参数和返回：`ImageFormat::{Png, Jpeg}`；`Image { width, height, rgba }`；`detect(&[u8])`；
//!   `decode(&[u8]) -> Result<Image, String>`；`encode(&Image, ImageFormat) -> Vec<u8>`；`encode_png` / `encode_jpeg`。
//! 一般用法：一律先 `detect` 再 `decode`，不信任扩展名；输出 RGBA8（sRGB，行优先，未预乘）。
//!   编码：PNG 无损 RGBA（8 bit）；JPEG 基线（4:4:4，alpha 丢弃，质量 1..=100，默认 85）。
//! 用在案例：`geom23-3d::loader` 读 glTF / OBJ / FBX 的贴图；`geom23-demo-model-io` 导入带材质模型。
//!
//! 规范：PNG 依据 RFC 2083（签名、IHDR/PLTE/tRNS/IDAT/IEND、五种扫描线滤波）；JPEG 依据 ITU-T T.81（基线哈夫曼 + 8×8 IDCT）。
//! 范围（2026-12-15 20:45）：只保证基线 PNG（8 bit；调色板 1/2/4/8 bit）与基线 JPEG（SOF0/SOF1，1 或 3 分量）；
//!   渐进式 JPEG、算术编码、PNG 隔行扫描返回 `Err`，不静默出一张花图。

pub mod jpeg;
pub mod png;

/// 识别出的图像格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// 一张 RGBA8 图像（行优先，`rgba.len() == width * height * 4`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// 每像素 4 字节：R, G, B, A（sRGB 编码，未预乘）。
    pub rgba: Vec<u8>,
}

impl Image {
    /// 空图（0×0）。
    pub fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        }
    }

    /// 取 `(x, y)` 处像素；越界返回 `None`。
    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y * self.width + x) * 4;
        Some([self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]])
    }
}

/// 按魔数识别格式；不认识返回 `None`。
pub fn detect(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageFormat::Png)
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some(ImageFormat::Jpeg)
    } else {
        None
    }
}

/// 按魔数识别并解码成 RGBA8。
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    match detect(bytes) {
        Some(ImageFormat::Png) => png::decode::decode(bytes),
        Some(ImageFormat::Jpeg) => jpeg::decode::decode(bytes),
        None => Err("不支持的图像格式（只认 PNG / JPEG）".into()),
    }
}

/// 按目标格式编码：PNG 无损 RGBA；JPEG 基线（默认质量 85，丢弃 alpha）。
pub fn encode(img: &Image, format: ImageFormat) -> Vec<u8> {
    match format {
        ImageFormat::Png => png::encode::encode(img),
        ImageFormat::Jpeg => jpeg::encode::encode(img),
    }
}

/// 按扩展名 / 格式名编码（`"png"` / `"jpg"` / `"jpeg"`，大小写不敏感）；未知格式返回 `Err`。
pub fn encode_ext(img: &Image, ext: &str) -> Result<Vec<u8>, String> {
    match ext.to_ascii_lowercase().as_str() {
        "png" => Ok(png::encode::encode(img)),
        "jpg" | "jpeg" => Ok(jpeg::encode::encode(img)),
        other => Err(format!("不支持的图像导出格式：{other}（只认 png / jpg / jpeg）")),
    }
}

/// 按质量（1..=100）编码 JPEG。
pub fn encode_jpeg(img: &Image, quality: u8) -> Vec<u8> {
    jpeg::encode::encode_with(img, jpeg::encode::JpegEncodeOptions { quality })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_png_and_jpeg_roundtrip() {
        let mut rgba = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                rgba.extend_from_slice(&[(x * 15) as u8, (y * 15) as u8, 128, 255]);
            }
        }
        let img = Image {
            width: 16,
            height: 16,
            rgba,
        };
        let png = encode(&img, ImageFormat::Png);
        assert_eq!(detect(&png), Some(ImageFormat::Png));
        let png_back = decode(&png).unwrap();
        assert_eq!(png_back, img, "PNG 必须无损往返");
        let jpg = encode_ext(&img, "jpg").unwrap();
        assert_eq!(detect(&jpg), Some(ImageFormat::Jpeg));
        let jpg_back = decode(&jpg).unwrap();
        assert_eq!((jpg_back.width, jpg_back.height), (16, 16));
        assert!(encode_ext(&img, "bmp").is_err());
        // 质量参数：高质量文件更大。
        let lo = encode_jpeg(&img, 10).len();
        let hi = encode_jpeg(&img, 95).len();
        assert!(hi > lo, "高质量应产生更大文件：{hi} vs {lo}");
    }
}
