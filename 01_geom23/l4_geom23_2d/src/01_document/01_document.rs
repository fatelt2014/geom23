// 代码风格鸿蒙化
// USD 未涉及：本文件只处理 2D 文档、PSD/PNG 像素编码与 scene2d 合成，不读写 USD 场景。
//! 文档：新建、打开与保存 PSD / SVG、导出图片（`2d.md` §4.1 §4.5）。
//!
//! 文档持有「画布参数 + 图层树 + 一棵 2D 场景 + 来源路径」；解析与编码分别归
//! `geom23_image`（PSD / 像素）与 `geom23_svg`（SVG / 路径），组合归 `geom23_scene2d`。
//!
//! PSD 当前只支持「合成图 → 单层栅格文档 → 8 位原始压缩 PSD」的像素往返。
//! PSD 图层树、图像资源、ICC / DPI、蒙版、混合模式与图层名等暂不由 `PsdCodec` 读写；
//! 因此含多个图层、矢量 / 文字 / 组或非默认图层属性的文档不能伪装成完整 PSD 保存，
//! `save_psd` 会显式返回 `Unsupported`。

use geom23_contracts::base::Rect2D;
use geom23_contracts::format::FormatId;
use geom23_contracts::image_codec::CodecOptions;
use geom23_image::buffer::ImageBuffer;
use geom23_image::convert::convert_mode;
use geom23_image::layout::ChannelLayout;
use geom23_image::mode::ColorMode as ImageColorMode;
use geom23_image::png::PngCodec;
use geom23_image::premultiply::unpremultiply;
use geom23_image::psd::PsdCodec;
use geom23_scene2d::content::{Content, PixelSource};
use geom23_scene2d::export::CanvasExport;
use geom23_scene2d::node::Node;
use geom23_scene2d::scene::Scene;

use crate::error::{Error2d, Result};
use crate::layer::{LayerId, LayerKind, LayerProps, LayerTree};

/// PSD 图像资源尚未由 `PsdCodec` 暴露；无法读取分辨率资源时使用的默认 DPI。
const DEFAULT_PSD_DPI: f32 = 72.0;

/// 色彩模式（`2d.md` §4.5 建档参数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    /// 8 位 RGB。
    Rgb8,
    /// 8 位 RGBA（带透明通道，PSD 默认）。
    Rgba8,
    /// 8 位灰度（灰度 alpha 在场景中按 RGBA 工作缓冲承载）。
    Gray8,
    /// 印刷四色；当前仅能用于打开预览，保存为独立 CMYK PSD 尚未接通。
    Cmyk8,
}

/// 画布参数：建文档时定下，后续改动走属性命令（十行提醒 6）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DocumentInfo {
    /// 画布宽（像素，必须为正）。
    pub width: u32,
    /// 画布高（像素，必须为正）。
    pub height: u32,
    /// 分辨率（dpi，必须为正）。
    ///
    /// 当前 PSD 解码路径不暴露 `ResolutionInfo` 图像资源；打开 PSD 时统一填
    /// [`DEFAULT_PSD_DPI`]。后续 codec 提供 DPI 元数据后应替换为文件中的真实值。
    pub dpi: f32,
    /// 色彩模式。
    pub mode: ColorMode,
}

impl DocumentInfo {
    /// 按宽、高、分辨率、色彩模式建画布参数；非正尺寸 / 分辨率返回 `InvalidParam`。
    pub fn new(width: u32, height: u32, dpi: f32, mode: ColorMode) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error2d::InvalidParam("document: zero canvas size"));
        }
        if !(dpi.is_finite() && dpi > 0.0) {
            return Err(Error2d::InvalidParam("document: non-positive dpi"));
        }
        Ok(Self {
            width,
            height,
            dpi,
            mode,
        })
    }
}

/// 一份 2D 文档。
#[derive(Clone, Debug)]
pub struct Document2d {
    /// 画布参数。
    pub info: DocumentInfo,
    /// 图层树。
    pub layers: LayerTree,
    /// 合成用场景（组织归 `geom23_scene2d`）。
    pub scene: Scene,
    path: Option<String>,
}

impl Document2d {
    /// 新建：按画布参数建立空文档（`2d.md` §4.5「新建」）。
    pub fn new(info: DocumentInfo) -> Result<Self> {
        Ok(Self {
            info,
            layers: LayerTree::new(),
            scene: Scene::new(),
            path: None,
        })
    }

    /// 来源路径（新建的文档为 `None`）。
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// 打开 SVG：解析路径与属性 → 每个元素对应一个矢量图层（`2d.md` §4.5）。
    ///
    /// 图层名取元素标签；画布尺寸优先取 `viewBox`，没有就用 1024×1024 兜底。
    pub fn open_svg(text: &str, path: &str) -> Result<Self> {
        let svg = geom23_svg::node::SvgDocument::parse(text)
            .map_err(|err| Error2d::Backend(err.to_string()))?;
        let (width, height) = svg
            .view_box
            .map(|rect| (rect.width.max(1.0), rect.height.max(1.0)))
            .unwrap_or((1024.0, 1024.0));
        let info = DocumentInfo::new(
            width.round() as u32,
            height.round() as u32,
            72.0,
            ColorMode::Rgba8,
        )?;
        let mut doc = Self::new(info)?;
        doc.path = Some(path.to_string());
        let root = doc.layers.root();
        for child in &svg.root.children {
            if matches!(child.tag.as_str(), "defs" | "title" | "desc" | "style") {
                continue;
            }
            doc.layers.insert(root, LayerKind::Vector, &child.tag)?;
        }
        Ok(doc)
    }

    /// 打开 PSD：解码合成图并建立单层像素文档（`2d.md` §4.5）。
    ///
    /// **图层结构不读、只取合成图**：`PsdCodec` 会跳过 PSD 的图层与蒙版信息段，因此这里
    /// 只创建一个名为「PSD 合成图」的栅格层并把像素挂到 `scene`。原文件中的图层树、图层
    /// 名、蒙版、混合模式、矢量 / 文字对象、ICC 与 DPI 元数据不会进入 `Document2d`，不能
    /// 声称完成了 Photoshop 分层文档还原。
    ///
    /// PSD 的 16 位样本会被归一化到线性 `f32` 工作缓冲；当前保存路径只写 8 位 PSD。
    /// 无法解码的 PSD 版本、压缩方式、颜色模式或损坏字节统一返回错误，不返回半份文档。
    pub fn open_psd(bytes: &[u8], path: &str) -> Result<Self> {
        let mut codec = PsdCodec;
        let options = CodecOptions::default();
        let decoded = codec
            .decode_buffer(bytes, &options)
            .map_err(|err| Error2d::Backend(format!("document: decode psd: {err}")))?;

        let mode = match decoded.desc().layout {
            ChannelLayout::Gray | ChannelLayout::GrayAlpha => ColorMode::Gray8,
            ChannelLayout::Rgb => ColorMode::Rgb8,
            ChannelLayout::Rgba => ColorMode::Rgba8,
            ChannelLayout::Cmyk | ChannelLayout::Cmyka => ColorMode::Cmyk8,
            _ => {
                return Err(Error2d::Unsupported(
                    "document: PSD color layout cannot be represented by DocumentInfo",
                ))
            }
        };

        let info = DocumentInfo::new(decoded.width(), decoded.height(), DEFAULT_PSD_DPI, mode)?;
        let mut doc = Self::new(info)?;
        doc.path = Some(path.to_string());

        // scene2d 的像素层当前要求 RGBA 线性非预乘缓冲；灰度和 CMYK 在此做色彩模式展开。
        // CMYK 没有 ICC 时是解析式转换，只用于显示与合成，不代表印刷色彩配置被保留。
        let rgba = ensure_rgba_for_scene(decoded)?;
        let layer_id = doc
            .layers
            .insert(doc.layers.root(), LayerKind::Raster, "PSD 合成图")?;
        debug_assert_eq!(layer_id, LayerId::from_index(1));

        let node = Node::new(Content::Pixels {
            source: PixelSource::new(rgba),
        });
        doc.scene.insert(doc.scene.root(), node)?;
        Ok(doc)
    }

    /// 保存 PSD：把当前场景合成成位图，再由 `PsdCodec` 写成 8 位原始压缩 PSD。
    ///
    /// 当前编码器只写整幅合成图，不写 PSD 图层记录、蒙版、图层样式、剪贴关系、混合参数、
    /// 图层名、ICC、DPI 或其他图像资源。为避免把「图层结构丢失」伪装成完整 PSD 保存，
    /// 以下情况明确返回 `Unsupported`：
    ///
    /// - 图层树含多个图层；
    /// - 唯一图层不是栅格层，或带有蒙版、样式、剪贴、非默认不透明度 / 混合模式等属性；
    /// - 场景根下存在多个像素节点（当前单层 PSD 写出器无法建立对应图层记录）；
    /// - 文档色彩模式为 CMYK：合成工作流是 RGBA，且当前写出器不保留 ICC 与印刷分色。
    ///
    /// 空白文档或打开 PSD 后未改变图层结构 / 属性的单层栅格文档可以保存。若需要保留多层、
    /// 矢量、文字或印刷元数据，应由上层先显式展平并导出 PNG，或等待 `geom23_image` 的
    /// PSD 图层 / 资源编码器与 `geom23_2d` 图层—场景绑定接通。
    pub fn save_psd(&self) -> Result<Vec<u8>> {
        let root = self.root_layer();
        let layer_count = self.layers.children_of(root)?.len();

        if layer_count > 1 {
            return Err(Error2d::Unsupported(
                "document: PSD save currently writes only one flattened raster composite; \
                 multiple editable layers are not serialized",
            ));
        }

        if layer_count == 1 {
            let layer_id = *self
                .layers
                .children_of(root)?
                .first()
                .expect("layer count checked above");
            let layer = self.layers.get(layer_id)?;
            if layer.kind != LayerKind::Raster || layer.props != LayerProps::default() {
                return Err(Error2d::Unsupported(
                    "document: PSD save cannot preserve non-raster content, masks, styles, \
                     clipping, opacity or blend settings in PSD layer records",
                ));
            }
        }

        let scene_children = self.scene.node(self.scene.root())?.children.len();
        if scene_children > 1 {
            return Err(Error2d::Unsupported(
                "document: PSD save currently supports one composite pixel node; \
                 multiple scene nodes are not serialized as PSD layers",
            ));
        }

        if self.info.mode == ColorMode::Cmyk8 {
            return Err(Error2d::Unsupported(
                "document: CMYK PSD save needs ICC/separation metadata and a CMYK write path; \
                 current scene composite and PsdCodec output are RGB/RGBA",
            ));
        }

        let buffer = self.export_buffer(None, 1.0)?;
        let mut codec = PsdCodec;
        let options = CodecOptions::default();
        codec
            .encode_buffer(&buffer, &options)
            .map_err(|err| Error2d::Backend(format!("document: encode psd: {err}")))
    }

    /// 合成出一张位图：按区域 / 分辨率由 `geom23_scene2d` 组合（`2d.md` §4.5）。
    ///
    /// `region` 为 `[x, y, width, height]`（像素，原点左上），`None` 表示整幅。
    pub fn export_buffer(&self, region: Option<[f64; 4]>, scale: f32) -> Result<ImageBuffer> {
        if !(scale.is_finite() && scale > 0.0) {
            return Err(Error2d::InvalidParam("document: non-positive export scale"));
        }
        let mut options = CanvasExport::new(self.info.width, self.info.height).with_scale(scale);
        if let Some([x, y, width, height]) = region {
            if !(width > 0.0 && height > 0.0) {
                return Err(Error2d::InvalidParam("document: empty export region"));
            }
            options = options.with_region(Rect2D {
                x,
                y,
                width,
                height,
            });
        }
        let mut buffer = geom23_scene2d::export::export(&self.scene, &options)
            .map_err(|err| Error2d::Backend(err.to_string()))?;

        // `scene2d` 契约要求线性非预乘，但当前 source-over 快速路径在透明目标上按预乘颜色
        // 落盘（`C_src * α_src`，alpha 仍为覆盖率）。编码前统一反预乘；若 L2 后续修正合成
        // 公式并保证输出非预乘，应删除此兼容步骤，避免对正确缓冲二次除以 alpha。
        unpremultiply(&mut buffer)
            .map_err(|err| Error2d::Backend(format!("document: unpremultiply composite: {err}")))?;
        Ok(buffer)
    }

    /// 导出：先按区域 / 缩放合成，再按格式交给 `geom23_image` 编码（`2d.md` §4.5）。
    ///
    /// 当前接通 PNG 与 PSD：
    /// - PNG 使用 [`PngCodec`]，无损编码；
    /// - PSD 使用 [`PsdCodec`]，仅写 8 位原始压缩的合成图，限制与 [`Self::save_psd`] 相同。
    ///
    /// JPG 等格式在 `geom23_image` 中尚无编码器；格式分发与文件系统访问若未来放到
    /// `l5_geom23_io`，也应由上层调用，`geom23_2d` 不反向依赖 L5。
    pub fn export(
        &self,
        region: Option<[f64; 4]>,
        format: FormatId,
        scale: f32,
    ) -> Result<Vec<u8>> {
        // 先执行原有 scale / region 校验与场景合成；不支持的格式也不能绕过参数错误。
        let buffer = self.export_buffer(region, scale)?;
        let options = CodecOptions::default();

        if format == FormatId::PNG {
            let mut codec = PngCodec;
            return codec
                .encode_buffer(&buffer, &options)
                .map_err(|err| Error2d::Backend(format!("document: encode png: {err}")));
        }

        if format == FormatId::PSD {
            let mut codec = PsdCodec;
            return codec
                .encode_buffer(&buffer, &options)
                .map_err(|err| Error2d::Backend(format!("document: encode psd: {err}")));
        }

        if format == FormatId::JPG {
            return Err(Error2d::Unsupported(
                "document: JPEG export is not implemented in geom23_image; \
                 format dispatch belongs to the image codec layer or l5_geom23_io",
            ));
        }

        Err(Error2d::Unsupported(
            "document: requested export format has no encoder in geom23_image",
        ))
    }

    /// 文档里的图层数（不含根组）。
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// 根图层。
    pub fn root_layer(&self) -> LayerId {
        self.layers.root()
    }
}

/// 把灰度 / 带 alpha 的源缓冲展开成 scene2d 像素层要求的 RGBA 缓冲。
///
/// 已有 4 个通道时原样返回；1/2/5 通道先做色彩模式转换。无 alpha 的 RGB / 灰度结果补
/// 不透明 alpha，保留源缓冲的线性、非预乘语义。
fn ensure_rgba_for_scene(buffer: ImageBuffer) -> Result<ImageBuffer> {
    if buffer.channels() == 4 {
        return Ok(buffer);
    }

    let rgb = convert_mode(&buffer, ImageColorMode::Rgb)
        .map_err(|err| Error2d::Backend(format!("document: convert PSD color mode: {err}")))?;

    let mut desc = *rgb.desc();
    desc.layout = ChannelLayout::Rgba;
    let mut data = Vec::with_capacity(
        rgb.width() as usize * rgb.height() as usize * ChannelLayout::Rgba.channels() as usize,
    );
    let channels = rgb.channels() as usize;
    for pixel in rgb.data().chunks_exact(channels) {
        data.extend_from_slice(pixel);
        if pixel.len() == 3 {
            data.push(1.0);
        }
    }

    ImageBuffer::from_pixels(desc, data)
        .map_err(|err| Error2d::Backend(format!("document: build RGBA PSD layer: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::mode::BitDepth;

    fn solid_buffer(width: u32, height: u32, rgba: [f32; 4]) -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let mut buffer = ImageBuffer::new(desc);
        for pixel in buffer.data_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&rgba);
        }
        buffer
    }

    fn max_channel_diff(left: &ImageBuffer, right: &ImageBuffer) -> f32 {
        assert_eq!(left.size(), right.size());
        assert_eq!(left.channels(), right.channels());
        left.data()
            .iter()
            .zip(right.data())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max)
    }

    fn encode_psd(buffer: &ImageBuffer) -> Vec<u8> {
        let mut codec = PsdCodec;
        codec
            .encode_buffer(buffer, &CodecOptions::default())
            .expect("encode fixture psd")
    }

    #[test]
    fn new_document_keeps_canvas_and_starts_empty() {
        let info = DocumentInfo::new(1920, 1080, 72.0, ColorMode::Rgba8).unwrap();
        let doc = Document2d::new(info).unwrap();
        assert_eq!(doc.info.width, 1920);
        assert_eq!(doc.path(), None);
        assert_eq!(doc.layer_count(), 0);
        // 空文档只剩根节点
        assert_eq!(doc.scene.node_count(), 1);
    }

    #[test]
    fn zero_size_and_bad_dpi_are_rejected() {
        assert!(matches!(
            DocumentInfo::new(0, 10, 72.0, ColorMode::Rgb8),
            Err(Error2d::InvalidParam(_))
        ));
        assert!(matches!(
            DocumentInfo::new(10, 10, 0.0, ColorMode::Rgb8),
            Err(Error2d::InvalidParam(_))
        ));
    }

    #[test]
    fn open_svg_makes_one_vector_layer_per_element() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
            <rect x="0" y="0" width="10" height="10"/>
            <circle cx="5" cy="5" r="3"/>
        </svg>"#;
        let doc = Document2d::open_svg(svg, "a.svg").unwrap();
        assert_eq!(doc.info.width, 200);
        assert_eq!(doc.info.height, 100);
        assert_eq!(doc.path(), Some("a.svg"));
        assert_eq!(doc.layer_count(), 2);
        let tags: Vec<String> = doc
            .layers
            .children_of(doc.root_layer())
            .unwrap()
            .iter()
            .map(|id| doc.layers.get(*id).unwrap().name.clone())
            .collect();
        assert_eq!(tags, vec!["rect".to_string(), "circle".to_string()]);
    }

    #[test]
    fn open_svg_rejects_broken_markup() {
        assert!(Document2d::open_svg("<svg><rect>", "bad.svg").is_err());
    }

    #[test]
    fn open_psd_creates_one_raster_layer_and_preserves_composite() {
        let original = solid_buffer(3, 2, [0.2, 0.4, 0.6, 1.0]);
        let bytes = encode_psd(&original);

        let doc = Document2d::open_psd(&bytes, "fixture.psd").expect("open psd");
        assert_eq!((doc.info.width, doc.info.height), (3, 2));
        assert_eq!(doc.info.dpi, DEFAULT_PSD_DPI);
        assert_eq!(doc.info.mode, ColorMode::Rgba8);
        assert_eq!(doc.path(), Some("fixture.psd"));
        assert_eq!(doc.layer_count(), 1);

        let layer_id = doc.layers.children_of(doc.root_layer()).unwrap()[0];
        assert_eq!(doc.layers.get(layer_id).unwrap().kind, LayerKind::Raster);
        assert_eq!(doc.layers.get(layer_id).unwrap().name, "PSD 合成图");
        assert_eq!(doc.scene.node_count(), 2);

        let composed = doc.export_buffer(None, 1.0).unwrap();
        // 8 位 sRGB 编码往返会引入量化误差；这里锁定在单通道约 1/255 量级内。
        assert!(max_channel_diff(&composed, &original) < 0.006);
    }

    #[test]
    fn save_and_reopen_psd_round_trips_pixels() {
        let original = solid_buffer(4, 3, [0.0, 0.5, 1.0, 0.75]);
        let opened = Document2d::open_psd(&encode_psd(&original), "round.psd").unwrap();
        let composed = opened.export_buffer(None, 1.0).unwrap();

        let saved = opened.save_psd().expect("save flattened psd");
        assert!(saved.starts_with(b"8BPS"));

        let reopened = Document2d::open_psd(&saved, "round-saved.psd").unwrap();
        let reopened_pixels = reopened.export_buffer(None, 1.0).unwrap();
        assert_eq!(reopened.info.width, 4);
        assert_eq!(reopened.info.height, 3);
        assert_eq!(reopened.layer_count(), 1);
        assert!(max_channel_diff(&reopened_pixels, &composed) < 0.006);
        assert!(max_channel_diff(&reopened_pixels, &original) < 0.006);
    }

    #[test]
    fn blank_document_can_save_transparent_psd() {
        let doc =
            Document2d::new(DocumentInfo::new(2, 2, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        let bytes = doc.save_psd().unwrap();
        let mut codec = PsdCodec;
        let decoded = codec
            .decode_buffer(&bytes, &CodecOptions::default())
            .unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
        assert!(decoded.data().iter().all(|value| *value == 0.0));
    }

    #[test]
    fn psd_export_is_decodable_and_matches_composite() {
        let original = solid_buffer(5, 4, [0.1, 0.2, 0.3, 1.0]);
        let doc = Document2d::open_psd(&encode_psd(&original), "export.psd").unwrap();
        let composed = doc.export_buffer(None, 1.0).unwrap();

        let bytes = doc.export(None, FormatId::PSD, 1.0).expect("export psd");
        let mut codec = PsdCodec;
        let decoded = codec
            .decode_buffer(&bytes, &CodecOptions::default())
            .unwrap();
        assert_eq!((decoded.width(), decoded.height()), (5, 4));
        assert!(max_channel_diff(&decoded, &composed) < 0.006);
    }

    #[test]
    fn png_export_can_be_decoded_by_png_codec() {
        let original = solid_buffer(6, 3, [0.8, 0.2, 0.4, 0.75]);
        let doc = Document2d::open_psd(&encode_psd(&original), "export.png-source.psd").unwrap();
        let composed = doc.export_buffer(None, 1.0).unwrap();

        let bytes = doc.export(None, FormatId::PNG, 1.0).expect("export png");
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        );

        let mut codec = PngCodec;
        let decoded = codec
            .decode_buffer(&bytes, &CodecOptions::default())
            .expect("decode exported png");
        assert_eq!((decoded.width(), decoded.height()), (6, 3));
        assert!(max_channel_diff(&decoded, &composed) < 0.006);
    }

    #[test]
    fn broken_psd_bytes_are_rejected() {
        let doc =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        assert!(Document2d::open_psd(&[], "empty.psd").is_err());
        assert!(Document2d::open_psd(b"not a psd", "bad.psd").is_err());
        // 空文档不影响错误输入校验。
        assert_eq!(doc.layer_count(), 0);
    }

    #[test]
    fn jpg_export_remains_explicitly_unsupported() {
        let doc =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        assert!(matches!(
            doc.export(None, FormatId::JPG, 1.0),
            Err(Error2d::Unsupported(_))
        ));
    }

    #[test]
    fn multi_layer_and_editable_content_are_not_silently_flattened_to_psd() {
        let mut multi =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        let root = multi.root_layer();
        multi.layers.insert(root, LayerKind::Raster, "one").unwrap();
        multi.layers.insert(root, LayerKind::Raster, "two").unwrap();
        assert!(matches!(multi.save_psd(), Err(Error2d::Unsupported(_))));

        let mut vector =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        vector
            .layers
            .insert(vector.root_layer(), LayerKind::Vector, "shape")
            .unwrap();
        assert!(matches!(vector.save_psd(), Err(Error2d::Unsupported(_))));

        let mut edited =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        let id = edited
            .layers
            .insert(edited.root_layer(), LayerKind::Raster, "layer")
            .unwrap();
        let mut props = edited.layers.get(id).unwrap().props.clone();
        props.opacity = 0.5;
        edited.layers.get_mut(id).unwrap().props = props;
        assert!(matches!(edited.save_psd(), Err(Error2d::Unsupported(_))));

        let cmyk =
            Document2d::new(DocumentInfo::new(4, 4, 72.0, ColorMode::Cmyk8).unwrap()).unwrap();
        assert!(matches!(cmyk.save_psd(), Err(Error2d::Unsupported(_))));
    }

    #[test]
    fn export_retains_scale_validation() {
        let doc =
            Document2d::new(DocumentInfo::new(8, 8, 72.0, ColorMode::Rgba8).unwrap()).unwrap();
        assert!(matches!(
            doc.export_buffer(None, 0.0),
            Err(Error2d::InvalidParam(_))
        ));
        assert!(matches!(
            doc.export(None, FormatId::PNG, -1.0),
            Err(Error2d::InvalidParam(_))
        ));
    }
}
