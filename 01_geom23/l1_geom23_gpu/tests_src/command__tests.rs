//! 本文件是 `01_geom23_sdk/gpu/src/command.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/command__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 清屏用的布局常量必须是 `TRANSFER_DST_OPTIMAL`（7）——写错就是清到别处。
#[test]
fn clear_targets_transfer_dst_layout() {
  assert_eq!(VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST, 7);
  assert_eq!(VK_IMAGE_ASPECT_COLOR_BIT, 1);
  assert_eq!(COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT, 1);
}
