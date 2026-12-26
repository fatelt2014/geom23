//! 本文件是 `01_geom23_sdk/gpu/src/device.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/device__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;
use crate::ffi::vulkan::VK_QUEUE_GRAPHICS_BIT;

fn family(flags: u32, count: u32) -> VkQueueFamilyProperties {
  VkQueueFamilyProperties {
    queueFlags: flags,
    queueCount: count,
    timestampValidBits: 0,
    minImageTransferGranularity: Default::default(),
  }
}

/// 族 0 是传输、族 1 才是图形：必须挑 1，不许挑 0（盲传 0 会建出不能画图的设备）。
#[test]
fn graphics_family_skips_transfer_only_family() {
  let families = [family(0x0000_0004, 1), family(VK_QUEUE_GRAPHICS_BIT, 1)];
  assert_eq!(pickGraphicsFamily(&families), Some(1));
}

/// 一个图形族但 `queueCount = 0`（理论上的坏驱动）：跳过它，继续往后找。
#[test]
fn graphics_family_with_zero_queues_is_skipped() {
  let families = [family(VK_QUEUE_GRAPHICS_BIT, 0), family(VK_QUEUE_GRAPHICS_BIT, 1)];
  assert_eq!(pickGraphicsFamily(&families), Some(1));
}

/// 一块图形族都没有（纯计算设备）：给 `None`，由调用方报 `Unsupported`。
#[test]
fn no_graphics_family_reports_none() {
  assert_eq!(pickGraphicsFamily(&[]), None);
  let families = [family(0x0000_0002, 4), family(0x0000_0004, 2)];
  assert_eq!(pickGraphicsFamily(&families), None);
}

/// 图形族同时带 `COMPUTE_BIT`（桌面独显的常态）：就在这个族上算。
#[test]
fn compute_rides_on_graphics_family_when_bit_present() {
  let families = [family(VK_QUEUE_GRAPHICS_BIT | 0x0000_0002, 1)];
  assert_eq!(computeFamilyOf(&families, 0), Some(0));
}

/// 图形族没有计算位、算力在别的族上：**必须给 `None`**。
///
/// 这是本轮最重要的一条断言：把「机器上有计算族」当成「我们能算」，派发会提交到
/// 一个没建的队列上。宁可让面板显示「CPU」，也不要设备丢失。
#[test]
fn compute_only_family_is_not_reported_as_usable() {
  let families = [family(VK_QUEUE_GRAPHICS_BIT, 1), family(0x0000_0002, 1)];
  assert_eq!(computeFamilyOf(&families, 0), None);
}

/// 图形族号越界（驱动报的表比族号小）：给 `None`，不许越界索引。
#[test]
fn compute_family_out_of_range_is_none() {
  let families = [family(VK_QUEUE_GRAPHICS_BIT | 0x0000_0002, 1)];
  assert_eq!(computeFamilyOf(&families, 7), None);
}
