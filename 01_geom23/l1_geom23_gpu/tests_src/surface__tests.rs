//! 本文件是 `01_geom23_sdk/gpu/src/surface.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/surface__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;
use crate::ffi::vulkan::VkExtent2D;

/// `currentExtent` 的哨兵值必须收成 `None`：拿 `0xFFFFFFFF` 去建交换链会当场崩。
#[test]
fn unspecified_extent_is_not_a_size() {
  let mut raw = VkSurfaceCapabilitiesKHR {
    minImageCount: 2,
    maxImageCount: 0,
    currentExtent: VkExtent2D {
      width: 2560,
      height: 1600,
    },
    minImageExtent: VkExtent2D { width: 1, height: 1 },
    maxImageExtent: VkExtent2D {
      width: 16384,
      height: 16384,
    },
    maxImageArrayLayers: 1,
    supportedTransforms: 0,
    currentTransform: 0,
    supportedCompositeAlpha: 0,
    supportedUsageFlags: 0,
  };
  let caps = capsFrom(&raw);
  assert_eq!(caps.currentExtent, Some((2560, 1600)));
  assert_eq!(caps.minImageCount, 2);
  assert_eq!(caps.maxImageArrayLayers, 1);

  raw.currentExtent = VkExtent2D {
    width: EXTENT_UNSPECIFIED,
    height: EXTENT_UNSPECIFIED,
  };
  assert_eq!(
    capsFrom(&raw).currentExtent,
    None,
    "0xFFFFFFFF 表示由实现定，不是尺寸"
  );

  // 只有一维是哨兵：同样按「由实现定」处理，不取那一个真实维度当尺寸。
  raw.currentExtent = VkExtent2D {
    width: 2560,
    height: EXTENT_UNSPECIFIED,
  };
  assert_eq!(capsFrom(&raw).currentExtent, None);
}

/// 句柄拆分：没有窗口/别的平台一律 `Unsupported`，不许拿空句柄去驱动。
#[test]
fn non_win32_handles_are_unsupported() {
  assert_eq!(
    win32Handles(NativeHandle::None).unwrap_err(),
    GpuError::Unsupported("窗口句柄为 None（画布背后没有系统窗口）")
  );
  let fake = 0x1234_usize as *mut c_void;
  assert_eq!(
    win32Handles(NativeHandle::Cocoa { nsView: fake }).unwrap_err(),
    GpuError::Unsupported("本轮只实现了 Win32 surface")
  );
  assert_eq!(
    win32Handles(NativeHandle::Ohos { native_window: fake }).unwrap_err(),
    GpuError::Unsupported("本轮只实现了 Win32 surface")
  );
  // Win32 变体要原样取回两个句柄（P3 建交换链靠它）。
  let hwnd = 0xabcd_usize as *mut c_void;
  let hinstance = 0x400000_usize as *mut c_void;
  let (out_hwnd, out_hinstance) = win32Handles(NativeHandle::Win32 { hwnd, hinstance }).expect("Win32 必须取得出");
  assert_eq!(out_hwnd, hwnd);
  assert_eq!(out_hinstance, hinstance);
}
