//! 本文件是 `01_geom23_sdk/gpu/src/compress/ktx2.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/compress/ktx2__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;
use crate::compress::format::levelBytes;

/// 造一个只有 1 级、1 条 BC1 条目的 KTX2 文件。
fn build_simple(width: u32, height: u32, levels: u32) -> Vec<u8> {
  const HEADER: usize = 80;
  let index_len = levels as usize * 24;
  let data_start = HEADER + index_len;

  // 每级的数据长度。
  let sizes: Vec<u64> = (0..levels)
    .map(|l| levelBytes(BlockFormat::Bc1, ((width >> l).max(1), (height >> l).max(1))))
    .collect();
  let total: usize = sizes.iter().map(|s| *s as usize).sum();

  let mut file = vec![0u8; data_start + total];
  file[..12].copy_from_slice(&IDENTIFIER);
  file[12..16].copy_from_slice(&131u32.to_le_bytes()); // BC1
  file[16..20].copy_from_slice(&1u32.to_le_bytes()); // typeSize
  file[20..24].copy_from_slice(&width.to_le_bytes());
  file[24..28].copy_from_slice(&height.to_le_bytes());
  file[32..36].copy_from_slice(&1u32.to_le_bytes()); // layers
  file[36..40].copy_from_slice(&1u32.to_le_bytes()); // faces
  file[40..44].copy_from_slice(&levels.to_le_bytes());
  file[64..72].copy_from_slice(&(HEADER as u64).to_le_bytes()); // level index

  let mut offset = data_start as u64;
  for (i, size) in sizes.iter().enumerate() {
    let base = HEADER + i * 24;
    file[base..base + 8].copy_from_slice(&offset.to_le_bytes());
    file[base + 8..base + 16].copy_from_slice(&size.to_le_bytes());
    file[base + 16..base + 24].copy_from_slice(&size.to_le_bytes());
    // 填充可辨识的数据。
    let start = offset as usize;
    for (k, slot) in file[start..start + *size as usize].iter_mut().enumerate() {
      *slot = (i as u8).wrapping_mul(17).wrapping_add(k as u8);
    }
    offset += size;
  }
  file
}

#[test]
fn parses_a_minimal_file() {
  let file = build_simple(8, 8, 4);
  let k = parse(&file).unwrap();
  assert_eq!((k.width, k.height), (8, 8));
  assert_eq!(k.levels.len(), 4);
  assert_eq!(k.formats(), vec![BlockFormat::Bc1]);
  assert!(k.hasMips());
  assert_eq!(k.supercompression, Supercompression::None);
  // 每级尺寸递减到 1×1。
  assert_eq!(k.levels[3].width, 1);
  // 数据切片可取出，且是第 2 级的内容。
  let data = k.data(&file, 2, BlockFormat::Bc1).unwrap();
  assert_eq!(data.len(), 8);
  assert_eq!(data[0], 2 * 17);
  // 层级不存在时返回 None 而不是 panic。
  assert!(k.data(&file, 9, BlockFormat::Bc1).is_none());
  assert!(k.entry(0, BlockFormat::Bc7).is_none());
}

#[test]
fn rejects_bad_magic_and_short_input() {
  assert_eq!(parse(&[]).unwrap_err(), KtxError::TooShort);
  assert_eq!(parse(&[0u8; 40]).unwrap_err(), KtxError::TooShort);
  let mut file = build_simple(4, 4, 1);
  file[0] = 0;
  assert_eq!(parse(&file).unwrap_err(), KtxError::BadMagic);
}

#[test]
fn rejects_basislz_and_unknown_schemes() {
  let mut file = build_simple(4, 4, 1);
  file[44..48].copy_from_slice(&1u32.to_le_bytes());
  assert_eq!(parse(&file).unwrap_err(), KtxError::BasisLzUnsupported);

  let mut file = build_simple(4, 4, 1);
  file[44..48].copy_from_slice(&7u32.to_le_bytes());
  assert_eq!(
    parse(&file).unwrap_err(),
    KtxError::UnknownSupercompression { scheme: 7 }
  );
}

#[test]
fn zstd_keeps_uncompressed_length() {
  let mut file = build_simple(4, 4, 1);
  file[44..48].copy_from_slice(&2u32.to_le_bytes());
  let k = parse(&file).unwrap();
  assert_eq!(k.supercompression, Supercompression::Zstd);
  // 无超压缩时 uncompressedLen == len；这里造的数据两者相同。
  assert_eq!(k.entries[0].uncompressedLen, k.entries[0].len);
}

#[test]
fn rejects_absurd_dimensions_and_levels() {
  let mut file = build_simple(4, 4, 1);
  file[20..24].copy_from_slice(&(MAX_DIMENSION + 1).to_le_bytes());
  assert!(matches!(parse(&file).unwrap_err(), KtxError::BadDimensions { .. }));

  let mut file = build_simple(4, 4, 1);
  file[40..44].copy_from_slice(&0u32.to_le_bytes());
  assert!(matches!(parse(&file).unwrap_err(), KtxError::BadLevelCount { .. }));
}

#[test]
fn out_of_bounds_level_data_is_rejected_not_panicking() {
  let mut file = build_simple(4, 4, 1);
  // 把第 0 级的数据长度改成远超文件大小。
  let base = 80;
  file[base + 8..base + 16].copy_from_slice(&u64::MAX.to_le_bytes());
  assert_eq!(parse(&file).unwrap_err(), KtxError::OutOfBounds);
}

#[test]
fn unsupported_vk_format_is_reported() {
  let mut file = build_simple(4, 4, 1);
  file[12..16].copy_from_slice(&999u32.to_le_bytes());
  assert_eq!(
    parse(&file).unwrap_err(),
    KtxError::UnsupportedFormat { vkFormat: 999 }
  );
}

#[test]
fn single_level_file_warns_about_missing_mips() {
  // 测试里每个用例自己清一遍线程局部收集器，否则上一个用例的告警会漏进来。
  crate::diag::clear();
  let file = build_simple(4, 4, 1);
  let k = parse(&file).unwrap();
  assert!(!k.hasMips());
  let warnings = crate::diag::drain();
  assert_eq!(warnings.len(), 1);
  assert_eq!(warnings[0].code, CODE_NO_MIPS);
}

#[test]
fn level_image_size_matches_block_math() {
  let file = build_simple(8, 8, 4);
  let k = parse(&file).unwrap();
  assert_eq!(levelImageSize(&k, 0), Some(32));
  assert_eq!(levelImageSize(&k, 3), Some(8));
  assert_eq!(levelImageSize(&k, 9), None);
}

#[test]
fn vk_format_mapping_covers_the_table() {
  for f in BlockFormat::ALL {
    let mapped = (0..300u32).any(|vk| vkFormatToBlock(vk) == Some(*f));
    assert!(mapped, "{f:?} 没有 vkFormat 映射");
  }
  assert_eq!(vkFormatToBlock(12345), None);
}
