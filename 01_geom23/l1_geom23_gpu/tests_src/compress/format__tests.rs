//! 本文件是 `01_geom23_sdk/gpu/src/compress/format.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/compress/format__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn bc1_byte_rate_matches_known_numbers() {
  // BC1 = 4 bit/px：2048² = 2 MB。
  assert_eq!(levelBytes(BlockFormat::Bc1, (2048, 2048)), 2 * 1024 * 1024);
  // BC3/BC7 = 8 bit/px：2048² = 4 MB。
  assert_eq!(levelBytes(BlockFormat::Bc7, (2048, 2048)), 4 * 1024 * 1024);
  assert_eq!(levelBytes(BlockFormat::Rgba8, (2048, 2048)), 16 * 1024 * 1024);
  // ASTC 8×8 = 2 bit/px：2048² = 1 MB。
  assert_eq!(levelBytes(BlockFormat::Astc8x8, (2048, 2048)), 1024 * 1024);
}

#[test]
fn odd_sizes_round_up_to_whole_blocks() {
  // 10×10 的 BC1：ceil(10/4)=3 → 3*3*8 = 72 字节（不是 10*10/2=50）。
  assert_eq!(levelBytes(BlockFormat::Bc1, (10, 10)), 72);
  // 1×1 也占一个完整块。
  assert_eq!(levelBytes(BlockFormat::Bc1, (1, 1)), 8);
  // ASTC 6×6 在 7×1 上是 2*1*16。
  assert_eq!(levelBytes(BlockFormat::Astc6x6, (7, 1)), 32);
  // 未压缩按 1×1 块算。
  assert_eq!(levelBytes(BlockFormat::Rgba8, (3, 5)), 60);
}

#[test]
fn mip_chain_end_keeps_a_full_block() {
  // 2×2 的 BC1 mip 仍占一个 8 字节块。
  assert_eq!(mipSize((8, 8), 2), (2, 2));
  assert_eq!(levelBytes(BlockFormat::Bc1, mipSize((8, 8), 2)), 8);
  // 一直降到 1×1 也不为 0。
  assert_eq!(mipSize((8, 8), 3), (1, 1));
  assert_eq!(mipSize((8, 8), 9), (1, 1));
  assert!(levelBytes(BlockFormat::Bc1, mipSize((8, 8), 9)) > 0);
}

#[test]
fn mip_levels_follow_floor_log2_plus_one() {
  assert_eq!(mipLevelsFor((1, 1)), 1);
  assert_eq!(mipLevelsFor((2, 2)), 2);
  assert_eq!(mipLevelsFor((4, 4)), 3);
  assert_eq!(mipLevelsFor((1024, 512)), 11);
  // 非 2 幂按最长边算。
  assert_eq!(mipLevelsFor((1000, 1)), 10);
  assert_eq!(mipLevelsFor((0, 0)), 1);
}

#[test]
fn total_bytes_sums_the_chain() {
  let total = totalBytes(BlockFormat::Bc1, (8, 8), 4);
  // 8×8(2×2 块=32B) + 4×4(8B) + 2×2(8B) + 1×1(8B) = 56
  assert_eq!(total, 56);
}

#[test]
fn alpha_and_color_space_are_explicit() {
  assert_eq!(BlockFormat::Bc1.info().alpha, Alpha::PunchThrough);
  assert_eq!(BlockFormat::Bc6H.info().alpha, Alpha::None);
  assert_eq!(BlockFormat::Bc6H.info().channels, 3);
  // 法线必须线性：BC5 / BC4 都是 Linear。
  assert_eq!(BlockFormat::Bc5.info().colorSpace, ColorSpace::Linear);
  // ID/遮罩是 Data，不能被当成线性颜色。
  assert_eq!(BlockFormat::R8.info().colorSpace, ColorSpace::Data);
  assert_eq!(BlockFormat::Rgba8Srgb.info().colorSpace, ColorSpace::Srgb);
}

#[test]
fn bit_rate_is_derived_from_block_geometry() {
  assert_eq!(BlockFormat::Bc1.bitsPerPixel(), 4.0);
  assert_eq!(BlockFormat::Bc7.bitsPerPixel(), 8.0);
  assert_eq!(BlockFormat::Rgba8.bitsPerPixel(), 32.0);
  assert!((BlockFormat::Astc6x6.bitsPerPixel() - 3.5555).abs() < 0.001);
  assert_eq!(BlockFormat::Rgba8.bytesPerPixel(), Some(4));
  assert_eq!(BlockFormat::Bc1.bytesPerPixel(), None);
}

#[test]
fn row_pitch_alignment() {
  assert_eq!(alignRowPitch(0, 256), 0);
  assert_eq!(alignRowPitch(1, 256), 256);
  assert_eq!(alignRowPitch(256, 256), 256);
  assert_eq!(alignRowPitch(257, 256), 512);
  // 未压缩 100px 宽 × 4 字节 = 400 → 512。
  assert_eq!(alignRowPitch(100 * 4, 256), 512);
}

#[test]
fn indices_are_dense_and_unique() {
  let mut seen = [false; BlockFormat::COUNT];
  for f in BlockFormat::ALL {
    let i = f.index();
    assert!(i < BlockFormat::COUNT);
    assert!(!seen[i], "下标 {i} 重复");
    seen[i] = true;
  }
  assert!(seen.iter().all(|v| *v));
}

#[test]
fn family_lists_are_ordered_by_quality() {
  assert_eq!(BlockFormat::Bc7.sameFamily()[0], BlockFormat::Bc7);
  assert!(BlockFormat::Bc1.sameFamily().contains(&BlockFormat::Bc1));
  assert_eq!(BlockFormat::Astc12x12.sameFamily().len(), 6, "ASTC 六档都要在族里");
}
