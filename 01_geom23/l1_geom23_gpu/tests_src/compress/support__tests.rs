//! 本文件是 `01_geom23_sdk/gpu/src/compress/support.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/compress/support__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;
use crate::compress::ktx2::SetEntry;

fn set_with(formats: &[BlockFormat], mips: u32) -> TextureSet {
  let mut entries = Vec::new();
  for level in 0..mips {
    for f in formats {
      entries.push(SetEntry {
        level,
        format: *f,
        offset: 0,
        len: 16,
      });
    }
  }
  TextureSet {
    width: 512,
    height: 512,
    mipLevels: mips,
    entries,
  }
}

#[test]
fn picks_a_format_the_device_actually_supports() {
  // 集合里同时有 BC7 与 ASTC，但设备只支持 ASTC：
  // 先按质量挑 BC7 的实现会在这里失败。
  let set = set_with(&[BlockFormat::Bc7, BlockFormat::Astc4x4], 1);
  let caps = {
    let mut c = Caps::fallback();
    c.setFormat(BlockFormat::Astc4x4, crate::caps::FormatFeatures::sampled(true));
    c.setFormat(BlockFormat::Rgba8, crate::caps::FormatFeatures::sampled(true));
    c
  };
  match choose(&caps, &set, &Request::new(Usage::Color, (512, 512))) {
    Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Astc4x4),
    other => panic!("expected Astc4x4, got {other:?}"),
  }
}

#[test]
fn usage_constraints_are_enforced() {
  // 法线不能用 sRGB 的 BC7，也不能用只有 1 通道的 BC4。
  let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc4, BlockFormat::Bc5], 1);
  let caps = Caps::desktopPreset();
  match choose(&caps, &set, &Request::new(Usage::Normal, (256, 256))) {
    Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc5),
    other => panic!("expected Bc5, got {other:?}"),
  }

  // 颜色不能用 Data 空间的 R8。
  let set = set_with(&[BlockFormat::R8, BlockFormat::Bc1], 1);
  match choose(&caps, &set, &Request::new(Usage::Color, (256, 256))) {
    Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc1),
    other => panic!("expected Bc1, got {other:?}"),
  }

  // HDR 只有 BC6H 可用。
  let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc6H], 1);
  match choose(&caps, &set, &Request::new(Usage::Hdr, (256, 256))) {
    Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc6H),
    other => panic!("expected Bc6H, got {other:?}"),
  }
}

#[test]
fn bpp_budget_prefers_smaller_formats() {
  let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc1], 1);
  let caps = Caps::desktopPreset();
  // 不限档位时按「省内存优先」挑 BC1（4 bit/px）。
  match choose(&caps, &set, &Request::new(Usage::Color, (256, 256))) {
    Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc1),
    other => panic!("got {other:?}"),
  }
  // 档位 ≤ 2 bit/px 时两个都不满足 → 退回未压缩并说明原因。
  let choice = choose(&caps, &set, &Request::new(Usage::Color, (256, 256)).withMaxBpp(2.0));
  assert!(matches!(choice, Choice::FallbackUncompressed { .. }));
  assert!(choice.reason().contains("档位"));
}

#[test]
fn filter_requirement_depends_on_mip_chain() {
  let mut caps = Caps::fallback();
  // 声明支持 BC7 但只允许最近邻（低端驱动常见）。
  caps.setFormat(BlockFormat::Bc7, crate::caps::FormatFeatures::SAMPLED);
  caps.setFormat(BlockFormat::Rgba8, crate::caps::FormatFeatures::sampled(true));

  // 无 mip：线性过滤不是必需，可用。
  let set = set_with(&[BlockFormat::Bc7], 1);
  assert!(choose(&caps, &set, &Request::new(Usage::Color, (64, 64))).isCompressed());

  // 有 mip：需要缩放采样，必须能线性过滤 → 退回未压缩。
  let set = set_with(&[BlockFormat::Bc7], 3);
  let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
  assert!(!choice.isCompressed());
}

#[test]
fn unsupported_when_even_rgba8_is_missing() {
  let caps = Caps::fallback();
  let set = set_with(&[BlockFormat::Bc7], 1);
  let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
  assert!(matches!(choice, Choice::Unsupported { .. }));
}

#[test]
fn oversize_texture_is_rejected_early() {
  let caps = Caps::glesPreset();
  let set = set_with(&[BlockFormat::Etc2Rgba], 1);
  let choice = choose(&caps, &set, &Request::new(Usage::Color, (16384, 16384)));
  assert!(matches!(choice, Choice::Unsupported { .. }));
  assert!(choice.reason().contains("尺寸"));
}

#[test]
fn reason_strings_are_human_readable() {
  let caps = Caps::glesPreset();
  let set = set_with(&[BlockFormat::Bc7], 1);
  let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
  assert!(matches!(choice, Choice::FallbackUncompressed { .. }));
  assert!(choice.to_string().contains("未压缩"));
}
