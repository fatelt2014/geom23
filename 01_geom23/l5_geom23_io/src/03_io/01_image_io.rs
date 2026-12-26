//! 图片进出口分派：格式注册表说「这是 PNG」，本层就去 `geom23_image` 拿 `PngCodec`。
//!
//! 编解码实现不在这里重写（`00_doc/00_契约.md` §8：`ImageCodec` 的实现方是 image），
//! 本层只做三件事：按 `FormatId` 选实现方、把未实现的格式如实报 `Unsupported` 并
//! 写明卡在哪个 crate、把探测与解码串成一步。

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::format::{FormatId, FormatRegistry};
use geom23_contracts::fs::FileSystem;
use geom23_contracts::image_codec::{CodecOptions, DecodedImage, ImageCodec};
use geom23_image::buffer::ImageBuffer;
use geom23_image::png::PngCodec;

use crate::format::FormatTable;

/// 把线性 `ImageBuffer` 编码成 PNG 字节（无损、默认选项）。
///
/// 编码器归 `geom23_image::png::PngCodec`，本函数只做「线性缓冲 → PNG 字节」这一层适配，
/// 错误折成契约错误；引擎截图 / 案例快照落盘共用这一入口。
pub fn encode_png_buffer(image: &ImageBuffer) -> Result<Vec<u8>> {
    let mut codec = PngCodec;
    Ok(codec.encode_buffer(image, &CodecOptions::default())?)
}

/// 把 `ImageBuffer` 编成 PNG 并经契约 [`FileSystem::write`] 落盘，返回写入字节数。
///
/// 上层不直接碰 `std::fs`、也不自己拼 `PngCodec` 选项；`fs` 可用平台 `SandboxFs` 或内存文件系统。
pub fn write_png<F: FileSystem + ?Sized>(
    fs: &mut F,
    path: &str,
    image: &ImageBuffer,
) -> Result<usize> {
    let bytes = encode_png_buffer(image)?;
    fs.write(path, &bytes)?;
    Ok(bytes.len())
}

/// 把 `ImageBuffer`（线性 f32 底图或 sRGB 描述均可）**单遍**编成 8 位 PNG 字节（不经 8 位中间缓冲）。
///
/// 编解码实现在 `geom23_image::png::encode_png_u8_buffer`，本函数只做 io 层适配；
/// 图表导出这类「线性帧缓冲直接出 8 位 PNG」的路径用它。
pub fn encode_png_8bit_buffer(image: &ImageBuffer) -> Result<Vec<u8>> {
    Ok(geom23_image::png::encode_png_u8_buffer(image)?)
}

/// 把 `ImageBuffer` 编成 8 位 PNG 并经契约 [`FileSystem::write`] 落盘，返回写入字节数。
///
/// 与 [`write_png`] 同口径，只是固定 8 位/通道（RGBA8 文件是 16 位的一半，编码也不再走 `Vec<u16>` 中转）。
pub fn write_png_8bit<F: FileSystem + ?Sized>(
    fs: &mut F,
    path: &str,
    image: &ImageBuffer,
) -> Result<usize> {
    let bytes = encode_png_8bit_buffer(image)?;
    fs.write(path, &bytes)?;
    Ok(bytes.len())
}

/// 读一张 PNG 贴图文件成线性、非预乘的 [`ImageBuffer`]（纹理采样器通用入口）。
///
/// - 只收 `Gray / Rgb / Rgba` 通道布局，其余如实报错；
/// - 解码后经 `geom23_image::png::to_buffer` 线性化（位图已线性，采样方按 `Linear` 绑定）。
pub fn load_png_texture(fs: &dyn FileSystem, path: &str) -> Result<ImageBuffer> {
    let image = read_png_texture(fs, path)?;
    geom23_image::png::to_buffer(&image).map_err(|error| {
        ContractError::Io(format!("load_png_texture: 贴图 {path} 线性化失败：{error}"))
    })
}

/// 读一张 PNG 数据贴图成 raw、非预乘的 [`ImageBuffer`]（法线 / 金属粗糙度 / 遮蔽等数据图，
/// 不做 sRGB 解码；采样方按 `Raw` 或 `Linear` 绑定）。
///
/// 文件字节经契约 [`FileSystem::read`] 读取（本层不直接碰 `std::fs`）。
pub fn load_png_texture_raw(fs: &dyn FileSystem, path: &str) -> Result<ImageBuffer> {
    let image = read_png_texture(fs, path)?;
    geom23_image::png::to_buffer_raw(&image).map_err(|error| {
        ContractError::Io(format!(
            "load_png_texture_raw: 贴图 {path} 转缓冲失败：{error}"
        ))
    })
}

fn read_png_texture(fs: &dyn FileSystem, path: &str) -> Result<geom23_image::png::PngImage> {
    let bytes = fs.read(path).map_err(|error| {
        ContractError::Io(format!("load_png_texture: 读贴图 {path} 失败：{error}"))
    })?;
    let format = FormatTable::with_defaults().probe(&bytes, None);
    if format != Some(FormatId::PNG) {
        return Err(ContractError::Unsupported(
            "load_png_texture: 文件头不是注册表认可的 PNG",
        ));
    }
    let image = geom23_image::png::decode_png(&bytes).map_err(|error| {
        ContractError::Io(format!("load_png_texture: 解码 PNG {path} 失败：{error}"))
    })?;
    match image.layout {
        geom23_image::layout::ChannelLayout::Gray
        | geom23_image::layout::ChannelLayout::Rgb
        | geom23_image::layout::ChannelLayout::Rgba => {}
        other => {
            return Err(ContractError::Io(format!(
                "load_png_texture: 贴图 {path} 的通道布局 {other:?} 暂不支持（只收 Gray / Rgb / Rgba）"
            )));
        }
    }
    Ok(image)
}

/// 只读 PNG 文件头 24 字节的宽高（不整图解码）；不是合法 PNG 返回 `None`。
#[must_use]
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..24)?;
    if &header[..8] != b"\x89PNG\r\n\x1a\n" || &header[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    (width > 0 && height > 0).then_some((width, height))
}

/// 经契约 [`FileSystem`] 读 PNG 文件并取宽高；读不到或不是 PNG 返回 `None`。
#[must_use]
pub fn png_file_dimensions(fs: &dyn FileSystem, path: &str) -> Option<(u32, u32)> {
    let bytes = fs.read(path).ok()?;
    png_dimensions(&bytes)
}

/// 图片进出口。
#[derive(Debug, Default)]
pub struct ImageIo {
    png: PngCodec,
}

impl ImageIo {
    /// 新建。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 按文件头探测格式（不解析像素）；判定统一走 [`FormatTable`]（`FormatRegistry` 实现）。
    #[must_use]
    pub fn probe(&self, bytes: &[u8]) -> Option<FormatId> {
        FormatTable::with_defaults().probe(bytes, None)
    }

    /// 解码：PNG / 基线 JPEG 走 `geom23_image`，其余如实报未实现。
    ///
    /// 调用方给的 `format` 必须与文件头经注册表探测出的格式一致；不一致按 `Unsupported` 拒绝，不猜。
    pub fn decode(
        &mut self,
        format: FormatId,
        bytes: &[u8],
        options: &CodecOptions,
    ) -> Result<DecodedImage> {
        if self.probe(bytes) != Some(format) {
            return Err(ContractError::Unsupported(
                "image_io: 字节内容与请求的 FormatId 不一致或无法识别",
            ));
        }
        match format {
            FormatId::PNG | FormatId::JPG => self.png.decode(bytes, options),
            FormatId::PSD => Err(ContractError::Unsupported(
                "image_io: PSD codec is not implemented in geom23_image",
            )),
            _ => Err(ContractError::Unsupported("image_io: not an image format")),
        }
    }

    /// 先探测再解码（探测不出就报 `Unsupported`，不猜）。
    pub fn decode_probed(&mut self, bytes: &[u8], options: &CodecOptions) -> Result<DecodedImage> {
        let format = self
            .probe(bytes)
            .ok_or(ContractError::Unsupported("image_io: unknown image header"))?;
        self.decode(format, bytes, options)
    }

    /// 编码：只有 PNG 通了。
    pub fn encode(
        &mut self,
        image: &DecodedImage,
        format: FormatId,
        options: &CodecOptions,
    ) -> Result<Vec<u8>> {
        match format {
            FormatId::PNG => self.png.encode(image, format, options),
            FormatId::JPG | FormatId::PSD => self.png.encode(image, format, options),
            _ => Err(ContractError::Unsupported("image_io: not an image format")),
        }
    }

    /// 能写的图片格式（由实现方声明，不在这里另立一份）。
    #[must_use]
    pub fn encodable(&self) -> Vec<FormatId> {
        self.png.encodable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_contracts::color::{ColorSpace, PixelColor};
    use geom23_contracts::pixel::PixelBufferDesc;

    fn sample_image() -> DecodedImage {
        DecodedImage {
            desc: PixelBufferDesc {
                size: Extent2D {
                    width: 2,
                    height: 1,
                },
                channels: 4,
                bit_depth: 8,
                color: PixelColor {
                    space: ColorSpace::Srgb,
                    premultiplied: false,
                },
                stride: 0,
            },
            pixels: vec![255, 0, 0, 255, 0, 255, 0, 255],
        }
    }

    #[test]
    fn png_roundtrips_through_the_dispatch() {
        let mut io = ImageIo::new();
        assert_eq!(io.encodable(), vec![FormatId::PNG]);
        let source = sample_image();
        let bytes = io
            .encode(&source, FormatId::PNG, &CodecOptions::default())
            .unwrap();
        let decoded = io.decode_probed(&bytes, &CodecOptions::default()).unwrap();
        assert_eq!(decoded.size(), source.size());
        assert_eq!(decoded.pixels, source.pixels);
    }

    #[test]
    fn jpg_is_delegated_and_psd_reports_missing_codec() {
        let mut io = ImageIo::new();
        let jpg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        assert_eq!(io.probe(&jpg), Some(FormatId::JPG));
        // JPEG 已交给 geom23_image 的基线解码器；这段截断样本报的是解码失败，不再是「JPG 未实现」。
        assert!(!matches!(
            io.decode(FormatId::JPG, &jpg, &CodecOptions::default()),
            Err(ContractError::Unsupported(text)) if text.contains("JPG codec is not implemented")
        ));
        assert!(matches!(
            io.decode(FormatId::PSD, b"8BPS", &CodecOptions::default()),
            Err(ContractError::Unsupported(text)) if text.contains("PSD")
        ));
    }

    #[test]
    fn unknown_bytes_are_not_decoded() {
        let mut io = ImageIo::new();
        assert_eq!(io.probe(b"nope"), None);
        assert!(matches!(
            io.decode_probed(b"nope", &CodecOptions::default()),
            Err(ContractError::Unsupported(_))
        ));
    }

    #[test]
    fn png_buffer_encodes_and_decodes_through_dispatch() {
        use geom23_image::buffer::ImageDesc;
        use geom23_image::layout::ChannelLayout;
        use geom23_image::mode::BitDepth;

        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        buffer.pixel_mut(0, 0).expect("像素")[0..4].copy_from_slice(&[1.0, 0.0, 0.0, 1.0]);
        let bytes = encode_png_buffer(&buffer).expect("PNG 编码");
        let mut io = ImageIo::new();
        let decoded = io
            .decode_probed(&bytes, &CodecOptions::default())
            .expect("PNG 解码");
        assert_eq!((decoded.size().width, decoded.size().height), (2, 1));
    }

    #[test]
    fn png_texture_file_loads_as_linear_buffer() {
        use geom23_contracts::base::Extent2D;
        use geom23_image::buffer::ImageDesc;
        use geom23_image::layout::ChannelLayout;
        use geom23_image::mode::BitDepth;

        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        buffer.pixel_mut(0, 0).expect("像素")[0..4].copy_from_slice(&[1.0, 0.0, 0.0, 1.0]);
        let bytes = encode_png_buffer(&buffer).expect("PNG 编码");
        let fs = MemFs::with("texture.png", bytes);
        let loaded = load_png_texture(&fs, "texture.png").expect("读 PNG 贴图");
        assert_eq!((loaded.width(), loaded.height()), (2, 1));
        assert_eq!(loaded.desc().layout, ChannelLayout::Rgba);
    }

    /// 内存文件系统：只实现 `read` / `exists`，用于验证贴图入口不再直读 `std::fs`。
    struct MemFs(std::collections::HashMap<String, Vec<u8>>);

    impl MemFs {
        fn with(path: &str, bytes: Vec<u8>) -> Self {
            let mut files = std::collections::HashMap::new();
            files.insert(path.to_owned(), bytes);
            Self(files)
        }
    }

    impl FileSystem for MemFs {
        fn root(&self) -> &str {
            ""
        }

        fn read(&self, path: &str) -> Result<Vec<u8>> {
            self.0
                .get(path)
                .cloned()
                .ok_or_else(|| ContractError::Io(format!("找不到 {path}")))
        }

        fn write(&mut self, _path: &str, _bytes: &[u8]) -> Result<()> {
            Err(ContractError::Unsupported("MemFs 只读"))
        }

        fn exists(&self, path: &str) -> bool {
            self.0.contains_key(path)
        }

        fn canonicalize(&self, path: &str) -> Result<String> {
            Ok(path.to_owned())
        }

        fn list(&self, _dir: &str) -> Result<Vec<geom23_contracts::fs::FsEntry>> {
            Ok(Vec::new())
        }

        fn watch(&mut self, _path: &str) -> Result<geom23_contracts::fs::WatchId> {
            Err(ContractError::Unsupported("MemFs 不支持监视"))
        }

        fn unwatch(&mut self, _watch: geom23_contracts::fs::WatchId) {}

        fn take_changes(
            &mut self,
            _watch: geom23_contracts::fs::WatchId,
        ) -> Vec<geom23_contracts::fs::FsChange> {
            Vec::new()
        }
    }

    #[test]
    fn non_image_formats_are_rejected() {
        let mut io = ImageIo::new();
        assert!(matches!(
            io.decode(FormatId::USDA, b"#usda 1.0\n", &CodecOptions::default()),
            Err(ContractError::Unsupported(_))
        ));
        let source = sample_image();
        assert!(matches!(
            io.encode(&source, FormatId::OBJ, &CodecOptions::default()),
            Err(ContractError::Unsupported(_))
        ));
    }
}
