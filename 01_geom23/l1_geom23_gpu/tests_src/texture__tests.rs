//! 本文件是 `01_geom23_sdk/gpu/src/texture.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/texture__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn valid_2d_texture_passes() {
  let desc = TextureDesc::new2d(1024, 512, Format::Rgba8Srgb, TextureUsage::SAMPLED);
  assert!(desc.validate().is_ok());
  assert_eq!(desc.totalBytes(), 1024 * 512 * 4);
}

#[test]
fn mip_chain_is_summed_correctly() {
  let desc = TextureDesc::new2d(4, 4, Format::Rgba8Unorm, TextureUsage::SAMPLED).withMips(3);
  assert!(desc.validate().is_ok());
  // 4×4 + 2×2 + 1×1 = 21 像素 × 4 字节
  assert_eq!(desc.totalBytes(), 21 * 4);
  assert_eq!(mipLevelsForExtent((4, 4, 1)), 3);
  assert_eq!(mipLevelsForExtent((1, 1, 1)), 1);
}

#[test]
fn invalid_descriptions_are_rejected() {
  let base = TextureDesc::new2d(64, 64, Format::Rgba8Unorm, TextureUsage::SAMPLED);
  assert_eq!(
    TextureDesc {
      extent: (0, 64, 1),
      ..base
    }
    .validate()
    .unwrap_err(),
    TextureError::EmptyExtent
  );
  assert_eq!(
    TextureDesc { mipLevels: 0, ..base }.validate().unwrap_err(),
    TextureError::NoMipLevels
  );
  assert!(matches!(
    TextureDesc { mipLevels: 9, ..base }.validate().unwrap_err(),
    TextureError::TooManyMipLevels { .. }
  ));
  assert!(matches!(
    TextureDesc { samples: 3, ..base }.validate().unwrap_err(),
    TextureError::BadSampleCount { samples: 3 }
  ));
  assert_eq!(
    TextureDesc {
      usage: TextureUsage::empty(),
      ..base
    }
    .validate()
    .unwrap_err(),
    TextureError::NoUsage
  );
  // 多重采样 + mip 链不合法。
  assert_eq!(
    TextureDesc {
      samples: 4,
      mipLevels: 2,
      ..base
    }
    .validate()
    .unwrap_err(),
    TextureError::MultisampledWithMips
  );
  // 深度格式必须能当渲染目标。
  assert_eq!(
    TextureDesc {
      format: Format::Depth32Float,
      ..base
    }
    .validate()
    .unwrap_err(),
    TextureError::DepthWithoutRenderTarget
  );
  let depth = TextureDesc {
    format: Format::Depth32Float,
    usage: TextureUsage::RENDER_TARGET.union(TextureUsage::SAMPLED),
    ..base
  };
  assert!(depth.validate().is_ok());
}

#[test]
fn format_properties() {
  assert!(Format::Rgba8Srgb.isSrgb());
  assert!(!Format::Rgba8Unorm.isSrgb());
  assert!(Format::Depth32Float.isDepth());
  assert!(!Format::Depth32Float.isColorRenderable());
  assert_eq!(Format::Rg8Unorm.bytesPerPixel(), 2);
  // 16 位浮点通道是 2 字节，RGBA 共 8 字节；当成 4 会让 HDR 目标少算一半。
  assert_eq!(Format::Rgba16Float.bitsPerPixel(), 64);
  assert_eq!(Format::Rgba16Float.bytesPerPixel(), 8);
  assert_eq!(Format::Rgba8Unorm.bytesPerPixel(), 4);
  assert_eq!(Format::Depth24Stencil8.bytesPerPixel(), 4);
}

#[test]
fn extent_bytes_matches_bits_per_pixel() {
  // 1920×1080 RGBA8 = 8 294 400 B；Rgba16Float 正好翻倍。
  assert_eq!(Format::Rgba8Unorm.extentBytes((1920, 1080)), 1920 * 1080 * 4);
  assert_eq!(Format::Rgba16Float.extentBytes((1920, 1080)), 1920 * 1080 * 8);
  assert_eq!(bytesForBpp((0, 1080), 32), 0);
  // 4K 的 64 位格式：3840×2160×8 = 66 355 200 B，不溢出。
  assert_eq!(bytesForBpp((3840, 2160), 64), 66_355_200);
}

#[test]
fn total_bytes_uses_16bit_channels() {
  // HDR 目标的 mip 链：4×4 Rgba16Float = 32 B（不是 16 B），mip 总计 21×8。
  let desc = TextureDesc::new2d(4, 4, Format::Rgba16Float, TextureUsage::RENDER_TARGET).withMips(3);
  assert_eq!(desc.totalBytes(), 21 * 8);
}

#[test]
fn sampler_for_data_uses_nearest_and_clamp() {
  let s = SamplerDesc::forData();
  assert_eq!(s.magFilter, Filter::Nearest);
  assert_eq!(s.addressU, AddressMode::ClampToEdge);
  assert!(!s.usesAnisotropy());

  let s = SamplerDesc {
    anisotropy: 8,
    ..SamplerDesc::default()
  };
  assert!(s.usesAnisotropy());
  // 可哈希 → 可以作为采样器缓存的键。
  use std::collections::HashSet;
  let mut set = HashSet::new();
  assert!(set.insert(s));
  assert!(!set.insert(s));
}

#[test]
fn row_pitch_rounds_up() {
  assert_eq!(rowPitch(400, 256), 512);
  assert_eq!(rowPitch(256, 256), 256);
  assert_eq!(rowPitch(1, 0), 1);
}
