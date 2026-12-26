//! 导出为图片（`2d场景.md` §10 末句「导出为图片交给 image」）。
//!
//! 本层只决定「按什么区域、什么尺寸、什么缩放导出」：像素缩放与编码归 `geom23_image` / `io`。
//! 区域导出走 [`CompositeOptions::with_region`]——只算区域里那几行像素，不整幅算完再裁。

use geom23_contracts::base::{Color4, Extent2D, Rect2D};
use geom23_image::buffer::ImageBuffer;
use geom23_image::kernel::ResampleMethod;
use geom23_image::resample::resample;

use crate::composite::{composite_with, CompositeOptions};
use crate::error::{Result, SceneError};
use crate::resources::SceneResources;
use crate::scene::Scene;

/// 导出参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasExport {
    /// 画板尺寸（文档尺寸），像素。
    pub plate: Extent2D,
    /// 缩放倍数，1.0 为原尺寸。
    pub scale: f32,
    /// 背景色（线性、非预乘）；透明底给 alpha = 0。
    pub background: Color4,
    /// 只导出这块区域（画板坐标）；`None` 为整幅。
    pub region: Option<Rect2D>,
    /// 矢量光栅化的超采样档位。
    pub samples: u32,
}

impl CanvasExport {
    /// 原尺寸、透明底、整幅。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            plate: Extent2D { width, height },
            scale: 1.0,
            background: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
            region: None,
            samples: crate::raster::DEFAULT_SAMPLES,
        }
    }

    /// 改缩放。
    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// 改背景色。
    pub fn with_background(mut self, background: Color4) -> Self {
        self.background = background;
        self
    }

    /// 只导出某块区域（画板坐标）。
    pub fn with_region(mut self, region: Rect2D) -> Self {
        self.region = Some(region);
        self
    }

    /// 改超采样档位。
    pub fn with_samples(mut self, samples: u32) -> Self {
        self.samples = samples.max(1);
        self
    }
}

/// 组合整幅（或指定区域）场景并按 `scale` 缩放，返回可交给 `io` 编码的像素缓冲。
///
/// 输出尺寸 = 组合尺寸 × `scale`（区域导出就是「区域尺寸 × scale」）。
/// 交接提醒：只接通最近邻 / 双线性（`image::kernel` 的双三次、Lanczos 仍是
/// `Unsupported`）；要更高质量的重采样，等 image 三期把核函数补齐，本层不改口径。
pub fn export(scene: &Scene, options: &CanvasExport) -> Result<ImageBuffer> {
    export_with(scene, options, None)
}

/// 带资源表（蒙版 / 样式 / 调整参数）的导出。
pub fn export_with(
    scene: &Scene,
    options: &CanvasExport,
    resources: Option<&SceneResources>,
) -> Result<ImageBuffer> {
    if !options.scale.is_finite() || options.scale <= 0.0 {
        return Err(SceneError::Invalid("导出缩放必须是有限正数"));
    }
    let composite_options = CompositeOptions {
        size: options.plate,
        background: options.background,
        region: options.region,
        samples: options.samples.max(1),
    };
    let composed = composite_with(scene, &composite_options, resources)?;
    if (options.scale - 1.0).abs() <= f32::EPSILON {
        return Ok(composed);
    }
    let width = (composed.width() as f32 * options.scale).round().max(1.0) as u32;
    let height = (composed.height() as f32 * options.scale).round().max(1.0) as u32;
    Ok(resample(
        &composed,
        (width, height),
        ResampleMethod::Bilinear,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::PixelSource;
    use crate::node::Node;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;
    fn solid_scene(size: u32, color: [f32; 4]) -> Scene {
        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: size,
                height: size,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        for pixel in buffer.data_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&color);
        }
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(crate::content::Content::Pixels {
                    source: PixelSource::new(buffer),
                }),
            )
            .expect("挂层");
        scene
    }

    #[test]
    fn scale_one_returns_plate_size() {
        let scene = solid_scene(2, [1.0, 0.0, 0.0, 1.0]);
        let out = export(&scene, &CanvasExport::new(2, 2)).expect("导出");
        assert_eq!(out.width(), 2);
        assert_eq!(out.height(), 2);
        assert!((out.data()[0] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn scale_two_doubles_pixel_size() {
        let scene = solid_scene(2, [0.0, 1.0, 0.0, 1.0]);
        let options = CanvasExport::new(2, 2).with_scale(2.0);
        let out = export(&scene, &options).expect("导出");
        assert_eq!((out.width(), out.height()), (4, 4));
        // 大面积同色，双线性放大后中段仍是原色。
        let center = 2 * 4 * 4 + 2 * 4;
        assert!((out.data()[center + 1] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn non_positive_scale_is_rejected() {
        let scene = solid_scene(2, [0.0, 0.0, 1.0, 1.0]);
        let options = CanvasExport::new(2, 2).with_scale(0.0);
        assert!(matches!(
            export(&scene, &options),
            Err(SceneError::Invalid(_))
        ));
    }

    #[test]
    fn region_export_is_region_size_times_scale() {
        let scene = solid_scene(4, [0.0, 1.0, 0.0, 1.0]);
        let options = CanvasExport::new(4, 4)
            .with_region(Rect2D {
                x: 1.0,
                y: 1.0,
                width: 2.0,
                height: 2.0,
            })
            .with_scale(2.0);
        let out = export(&scene, &options).expect("区域导出");
        assert_eq!((out.width(), out.height()), (4, 4), "2×2 区域 ×2 倍");
        assert!((out.data()[1] - 1.0).abs() < 1e-3, "内容仍是该层颜色");
    }
}
