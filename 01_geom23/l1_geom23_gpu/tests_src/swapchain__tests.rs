//! 本文件是 `01_geom23_sdk/gpu/src/swapchain.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/swapchain__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 尺寸：`currentExtent` 有真值就必须用它（驱动可能拒绝别的大小）。
#[test]
fn extent_prefers_driver_current_extent() {
  assert_eq!(
    pickExtent(Some((2560, 1600)), (1000, 600), ((1, 1), (16384, 16384))).unwrap(),
    (2560, 1600)
  );
}

/// 尺寸：哨兵时才用请求值，并夹进驱动允许区间。
#[test]
fn extent_clamps_request_when_driver_says_unspecified() {
  assert_eq!(
    pickExtent(None, (2560, 1600), ((1, 1), (16384, 16384))).unwrap(),
    (2560, 1600)
  );
  assert_eq!(
    pickExtent(None, (99_999, 10), ((64, 64), (4096, 4096))).unwrap(),
    (4096, 64)
  );
}

/// 尺寸：0 一律报错（最小化时不许建 0 大小交换链）。
#[test]
fn zero_extent_is_an_error() {
  assert!(pickExtent(Some((0, 1600)), (100, 100), ((1, 1), (4096, 4096))).is_err());
  assert!(pickExtent(None, (0, 0), ((1, 1), (4096, 4096))).is_err());
}

/// 格式偏好：`B8G8R8A8_UNORM` 优先，其次 SRGB，最后回落到表首项。
#[test]
fn format_preference_order() {
  let formats = [
    (VK_FORMAT_B8G8R8A8_SRGB, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR),
    (VK_FORMAT_B8G8R8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR),
  ];
  assert_eq!(pickFormat(&formats).0, VK_FORMAT_B8G8R8A8_UNORM, "UNORM 优先于 SRGB");

  let only_srgb = [(VK_FORMAT_B8G8R8A8_SRGB, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)];
  assert_eq!(pickFormat(&only_srgb).0, VK_FORMAT_B8G8R8A8_SRGB);

  let exotic = [(0x2A, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)];
  assert_eq!(
    pickFormat(&exotic),
    (0x2A, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR),
    "别的格式也用，不猜"
  );

  assert_eq!(
    pickFormat(&[]),
    (VK_FORMAT_B8G8R8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR),
    "空表兜底"
  );
  assert_eq!(formatName(VK_FORMAT_B8G8R8A8_UNORM), "B8G8R8A8_UNORM");
}
