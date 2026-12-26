//! 本文件是 `01_geom23_sdk/gpu/src/adapter.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/adapter__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// `deviceType` 五档映射：错一档就会把核显报成独显。
#[test]
fn device_kind_maps_every_vulkan_type() {
  assert_eq!(
    DeviceKind::fromVk(VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU),
    DeviceKind::Discrete
  );
  assert_eq!(
    DeviceKind::fromVk(VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU),
    DeviceKind::Integrated
  );
  assert_eq!(
    DeviceKind::fromVk(VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU),
    DeviceKind::Virtual
  );
  assert_eq!(DeviceKind::fromVk(VK_PHYSICAL_DEVICE_TYPE_CPU), DeviceKind::Cpu);
  assert_eq!(DeviceKind::fromVk(VK_PHYSICAL_DEVICE_TYPE_OTHER), DeviceKind::Other);
  // 没声明的值不许猜成独显/集显。
  assert_eq!(DeviceKind::fromVk(42), DeviceKind::Other);
}

/// 类别标签是面板文案，五个都要有字。
#[test]
fn device_kind_labels_are_non_empty() {
  for kind in [
    DeviceKind::Discrete,
    DeviceKind::Integrated,
    DeviceKind::Virtual,
    DeviceKind::Cpu,
    DeviceKind::Other,
  ] {
    assert!(!kind.label().is_empty());
  }
  assert_eq!(DeviceKind::Discrete.label(), "独显");
}

/// 去尾零：`char[256]` 后半截全是 0，直接显示会带一串不可见字符。
#[test]
fn device_name_drops_trailing_nul_padding() {
  let mut raw = [0u8; 256];
  let name = b"NVIDIA GeForce RTX 4060";
  raw[..name.len()].copy_from_slice(name);
  assert_eq!(decodeDeviceName(&raw), "NVIDIA GeForce RTX 4060");

  // 全零（驱动没填）= 空串，不是 256 个零。
  assert_eq!(decodeDeviceName(&[0u8; 256]), "");
  // 没有零结尾（异常驱动）时按整串读，不越界。
  assert_eq!(decodeDeviceName(&[b'X'; 8]), "XXXXXXXX");
  // 首尾空白（个别驱动会带空格）要去掉。
  let mut spaced = [0u8; 256];
  spaced[..8].copy_from_slice(b"  ok    ");
  assert_eq!(decodeDeviceName(&spaced), "ok");
}
