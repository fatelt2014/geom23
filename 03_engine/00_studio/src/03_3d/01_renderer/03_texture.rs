// 代码风格鸿蒙化
// USD 未涉及：纹理采样器只把 `.sdr` 里声明的 PNG 贴图解码后交给 SDK 采样，不读写 USD。
//! 引擎侧纹理表适配（实现 [`geom23_contracts::material::TextureSampler`]）：
//! **句柄表、双线性夹取采样、通道路由、色彩空间解码全部由
//! [`geom23_image::texture_sampler::ImageTextureSampler`] 提供**；本文件只做三件事：
//!
//! 1. 产品布局：按舞台材质下标 × 贴图槽分配句柄（`slot` 顺序同契约
//!    `PreviewSurfaceInputs::texture_slots()` 全部 13 位：0 基色、1 自发光、2 金属度、3 粗糙度、
//!    4 清漆、5 清漆粗糙度、6 不透明度、7 不透明度阈值、8 遮蔽、9 法线、10 镜面色、11 折射率、
//!    12 置换）；
//! 2. 读文件与解码：颜色图（基色 / 自发光 / 镜面色）走 `geom23_io::image_io::load_png_texture`
//!    线性化；数据图（金属粗糙度 / 遮蔽 / 法线 / 清漆 / 不透明度 / 折射率 / 置换）走
//!    `geom23_io::image_io::load_png_texture_raw` 不做 sRGB 解码；
//! 3. 打包图按 V2 `TextureSet` 口径登记到对应槽：`metal_rough`（r = metallic、g = roughness）、
//!    `clearcoat`（r = clearcoat、g = clearcoatRoughness）、`opacity`（r = opacity、g = opacityThreshold）。

use geom23_contracts::base::Color4;
use geom23_contracts::gpu_resource::TextureHandle;
use geom23_contracts::material::{TextureBinding, TextureSampler};
use geom23_image::buffer::ImageBuffer;
use geom23_image::texture_sampler::ImageTextureSampler;

use crate::error::StudioError;
use crate::stage::model::{MaterialTextures, Model};

/// 每个材质占用的句柄槽数（必须 > 13 个贴图槽）。
pub(crate) const HANDLES_PER_MATERIAL: usize = 16;

/// 贴图槽下标（与契约 13 贴图位一一对应）。
pub(crate) const SLOT_BASE_COLOR: usize = 0;
pub(crate) const SLOT_EMISSIVE: usize = 1;
pub(crate) const SLOT_METALLIC: usize = 2;
pub(crate) const SLOT_ROUGHNESS: usize = 3;
pub(crate) const SLOT_CLEARCOAT: usize = 4;
pub(crate) const SLOT_CLEARCOAT_ROUGHNESS: usize = 5;
pub(crate) const SLOT_OPACITY: usize = 6;
pub(crate) const SLOT_OPACITY_THRESHOLD: usize = 7;
pub(crate) const SLOT_OCCLUSION: usize = 8;
pub(crate) const SLOT_NORMAL: usize = 9;
pub(crate) const SLOT_SPECULAR_COLOR: usize = 10;
pub(crate) const SLOT_IOR: usize = 11;
pub(crate) const SLOT_DISPLACEMENT: usize = 12;

/// 引擎纹理表：舞台材质下标 × 贴图槽 → SDK 纹理采样器句柄。
#[derive(Default)]
pub struct TextureBank {
    sampler: ImageTextureSampler,
}

impl TextureBank {
    /// 按舞台模型建纹理表：逐材质读 `.sdr` 声明的全部贴图通道并解码登记。
    pub fn from_model(model: &Model) -> Result<Self, StudioError> {
        let mut sampler = ImageTextureSampler::new();
        for (index, material) in model.materials().iter().enumerate() {
            register_material(&mut sampler, index, material.textures())?;
        }
        Ok(Self { sampler })
    }

    /// 已登记的贴图张数（槽位计数；打包图在两槽各登记一次）。
    #[must_use]
    pub fn loaded_count(&self) -> usize {
        self.sampler.len()
    }

    /// 无贴图的空表。
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }
}

/// 登记一个材质的全部贴图槽：颜色图线性化，数据图 raw。
fn register_material(
    sampler: &mut ImageTextureSampler,
    material_index: usize,
    textures: &MaterialTextures,
) -> Result<(), StudioError> {
    let mut insert = |slot: usize, path: &str, color: bool| -> Result<(), StudioError> {
        let image = if color {
            load_texture(path)?
        } else {
            load_texture_raw(path)?
        };
        sampler.insert(handle_of_slot(material_index, slot), image);
        Ok(())
    };
    if let Some(path) = &textures.base_color {
        insert(SLOT_BASE_COLOR, path, true)?;
    }
    if let Some(path) = &textures.emissive {
        insert(SLOT_EMISSIVE, path, true)?;
    }
    // 金属度 / 粗糙度：打包图优先（r = metallic、g = roughness），否则各自单通道图。
    if let Some(path) = &textures.metal_rough {
        insert(SLOT_METALLIC, path, false)?;
        insert(SLOT_ROUGHNESS, path, false)?;
    } else {
        if let Some(path) = &textures.metallic {
            insert(SLOT_METALLIC, path, false)?;
        }
        if let Some(path) = &textures.roughness {
            insert(SLOT_ROUGHNESS, path, false)?;
        }
    }
    // 清漆：打包图（r = clearcoat、g = clearcoatRoughness），否则单通道图。
    if let Some(path) = &textures.clearcoat {
        insert(SLOT_CLEARCOAT, path, false)?;
        insert(SLOT_CLEARCOAT_ROUGHNESS, path, false)?;
    } else if let Some(path) = &textures.clearcoat_roughness {
        insert(SLOT_CLEARCOAT_ROUGHNESS, path, false)?;
    }
    // 不透明度：打包图（r = opacity、g = opacityThreshold），否则单通道图。
    if let Some(path) = &textures.opacity {
        insert(SLOT_OPACITY, path, false)?;
        insert(SLOT_OPACITY_THRESHOLD, path, false)?;
    } else if let Some(path) = &textures.opacity_threshold {
        insert(SLOT_OPACITY_THRESHOLD, path, false)?;
    }
    if let Some(path) = &textures.occlusion {
        insert(SLOT_OCCLUSION, path, false)?;
    }
    if let Some(path) = &textures.normal {
        insert(SLOT_NORMAL, path, false)?;
    }
    if let Some(path) = &textures.specular_color {
        insert(SLOT_SPECULAR_COLOR, path, true)?;
    }
    if let Some(path) = &textures.displacement {
        insert(SLOT_DISPLACEMENT, path, false)?;
    }
    if let Some(path) = &textures.ior {
        // 8 位 PNG 的 ior 编码约定：R 存 `(ior − 1) / 3`（线性映射 1..4），读盘后解回绝对折射率。
        let resolved = crate::stage::resolve_path(path);
        let fs = geom23_platform::fs::SandboxFs::new("")
            .map_err(|error| StudioError::new(format!("纹理采样器：文件系统不可用：{error}")))?;
        let image = geom23_io::image_io::load_png_texture_raw(&fs, &resolved.to_string_lossy())
            .map_err(|error| StudioError::new(format!("纹理采样器：{error}")))?;
        sampler.insert(
            handle_of_slot(material_index, SLOT_IOR),
            decode_ior_image(image),
        );
    }
    Ok(())
}

/// 材质下标 + 贴图槽 → 纹理句柄（`TextureHandle(material * 16 + slot + 1)`）。
#[must_use]
pub(crate) fn handle_of_slot(material_index: usize, slot: usize) -> TextureHandle {
    TextureHandle((material_index * HANDLES_PER_MATERIAL + slot + 1) as u64)
}

/// 读一张颜色 PNG 贴图成线性、非预乘 [`ImageBuffer`]。
fn load_texture(path: &str) -> Result<ImageBuffer, StudioError> {
    let resolved = crate::stage::resolve_path(path);
    let fs = geom23_platform::fs::SandboxFs::new("")
        .map_err(|error| StudioError::new(format!("纹理采样器：文件系统不可用：{error}")))?;
    geom23_io::image_io::load_png_texture(&fs, &resolved.to_string_lossy())
        .map_err(|error| StudioError::new(format!("纹理采样器：{error}")))
}

/// 读一张数据 PNG 贴图成 raw、非预乘 [`ImageBuffer`]（不做 sRGB 解码）。
fn load_texture_raw(path: &str) -> Result<ImageBuffer, StudioError> {
    let resolved = crate::stage::resolve_path(path);
    let fs = geom23_platform::fs::SandboxFs::new("")
        .map_err(|error| StudioError::new(format!("纹理采样器：文件系统不可用：{error}")))?;
    geom23_io::image_io::load_png_texture_raw(&fs, &resolved.to_string_lossy())
        .map_err(|error| StudioError::new(format!("纹理采样器：{error}")))
}

/// 把 ior 贴图的 R 通道从编码 `(ior − 1) / 3` 解回绝对折射率 `1 + 3·R`（G/B 原样保留；
/// 8 位 PNG 只能存 0..1，因此用 1..4 线性映射；着色端再 clamp 1..4）。
pub(crate) fn decode_ior_image(mut image: ImageBuffer) -> ImageBuffer {
    for y in 0..image.height() {
        for x in 0..image.width() {
            if let Some(pixel) = image.pixel_mut(x, y) {
                if let Some(r) = pixel.first_mut() {
                    let encoded = r.clamp(0.0, 1.0);
                    *r = 1.0 + 3.0 * encoded;
                }
            }
        }
    }
    image
}

impl TextureSampler for TextureBank {
    fn sample_binding(&self, binding: &TextureBinding, uv: [f32; 2]) -> Option<Color4> {
        self.sampler.sample_binding(binding, uv)
    }

    fn is_bound(&self, binding: &TextureBinding) -> bool {
        self.sampler.is_bound(binding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::material::TextureChannel;

    /// 全部 13 个贴图槽都登记（用一个现成 PNG 资产占位），且槽 10/11/12 可按句柄采到。
    #[test]
    fn registers_all_thirteen_material_texture_slots() {
        let asset =
            "05_example/09_performance_test/01_animation/07_assets/logotexture.png".to_string();
        let textures = MaterialTextures {
            base_color: Some(asset.clone()),
            emissive: Some(asset.clone()),
            metallic: None,
            roughness: None,
            metal_rough: Some(asset.clone()),
            occlusion: Some(asset.clone()),
            normal: Some(asset.clone()),
            clearcoat: Some(asset.clone()),
            clearcoat_roughness: None,
            opacity: Some(asset.clone()),
            opacity_threshold: None,
            specular_color: Some(asset.clone()),
            ior: Some(asset.clone()),
            displacement: Some(asset),
        };
        let mut sampler = ImageTextureSampler::new();
        register_material(&mut sampler, 0, &textures).expect("13 槽贴图都能读盘登记");
        assert_eq!(sampler.len(), 13, "13 个贴图槽各占一个句柄");
        use geom23_contracts::material::TextureSampler as _;
        for (slot, channel) in [
            (SLOT_SPECULAR_COLOR, TextureChannel::Rgb),
            (SLOT_IOR, TextureChannel::R),
            (SLOT_DISPLACEMENT, TextureChannel::Rgb),
        ] {
            let binding = if matches!(channel, TextureChannel::Rgb) {
                TextureBinding::rgb(handle_of_slot(0, slot))
            } else {
                TextureBinding::raw(handle_of_slot(0, slot), channel)
            };
            assert!(
                sampler.sample_binding(&binding, [0.5, 0.5]).is_some(),
                "槽 {slot} 应能采样"
            );
        }
    }

    /// ior 贴图编码约定：R = (ior − 1) / 3 → 解码 1 + 3·R（0.15 → 1.45；G/B 不动）。
    #[test]
    fn ior_texture_decodes_encoded_r_channel_to_absolute_index() {
        let extent = geom23_contracts::base::Extent2D {
            width: 1,
            height: 1,
        };
        let image =
            ImageBuffer::from_texels(extent, 4, &[0.15, 0.5, 0.25, 1.0]).expect("1×1 测试图");
        let decoded = decode_ior_image(image);
        let pixel = decoded.pixel(0, 0).expect("像素存在");
        assert!(
            (pixel[0] - 1.45).abs() < 1e-5,
            "R 解码应还原绝对 ior：{}",
            pixel[0]
        );
        assert!((pixel[1] - 0.5).abs() < 1e-6 && (pixel[2] - 0.25).abs() < 1e-6);
    }
}
