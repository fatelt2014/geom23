//! 本文件是 `01_geom23_sdk/gpu/src/gles/compute.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/gles/compute__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 输入长度 ≠ texel 数时必须报错，且错误文案带上三个数（好查是谁算错了）。
#[test]
fn length_mismatch_names_the_numbers() {
  let text = lengthError(4, 4, 15).expect("15 与 4x4 不符");
  assert!(text.contains("15"), "{text}");
  assert!(text.contains("4x4"), "{text}");
  assert_eq!(lengthError(4, 4, 16), None);
}

/// 元素下标到 texel 坐标的映射：行优先、第 0 个在左下角（与 `glReadPixels` 同口径）。
#[test]
fn index_maps_row_major_from_bottom_left() {
  assert_eq!(texelOf(0, 16), (0, 0));
  assert_eq!(texelOf(15, 16), (15, 0));
  assert_eq!(texelOf(16, 16), (0, 1));
  assert_eq!(texelOf(255, 16), (15, 15));
}
