//! 本文件是 `01_geom23_sdk/gpu/src/lib.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/lib__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 三种失败的文案与码要分得开：面板上「没装驱动」与「驱动报错」是两条修复路径。
#[test]
fn gpu_error_variants_are_distinguishable() {
  assert_eq!(GpuError::NoRuntime.code(), None);
  assert_eq!(GpuError::Unsupported("surface 未实现").code(), None);
  assert_eq!(GpuError::Vk(-3).code(), Some(-3));
  assert!(!GpuError::NoRuntime.describe().is_empty());
  assert_eq!(GpuError::Unsupported("surface 未实现").describe(), "surface 未实现");
  // Display 要带上码，不然日志里只剩一句「失败了」。
  assert!(format!("{}", GpuError::Vk(-7)).contains("-7"));
}
