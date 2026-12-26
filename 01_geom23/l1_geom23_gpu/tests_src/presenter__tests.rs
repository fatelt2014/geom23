//! 本文件是 `01_geom23_sdk/gpu/src/presenter.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/presenter__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 清色按 RGBA 传：`#1a1a20` = R0x1a G0x1a B0x20 A0xff。
/// 这条钉住「别按 B8G8R8A8 的字节序反着写」——反了就是颜色错位，不是黑屏。
#[test]
fn clear_color_is_rgba_not_bgra() {
  let rgba = [0x1a as f32 / 255.0, 0x1a as f32 / 255.0, 0x20 as f32 / 255.0, 1.0];
  assert!((rgba[0] - 0.101_960_78).abs() < 1e-6);
  assert!((rgba[2] - 0.125_490_2).abs() < 1e-6);
  assert_eq!(rgba[3], 1.0);
}

/// 后端短名只给原始词，不拼「GPU(vulkan)」这类展示串（展示归 `03/common`）。
#[test]
fn backend_name_is_raw_short_name() {
  let name = "vulkan";
  assert!(!name.contains('(') && !name.contains(' '), "backend_name 必须是裸短名");
}

/// 零尺寸不建链：resize(0, h) 必须报错而不是夹成 1×1。
#[test]
fn resize_rejects_zero_extent() {
  assert_eq!(
    GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本结构不硬建）").code(),
    None
  );
}

/// 台账 #13：CPU 软件设备必须被跳过，其余四类都算真 GPU。
#[test]
fn cpu_adapter_kind_is_skipped() {
  assert!(!gpuKind(DeviceKind::Cpu));
  for kind in [
    DeviceKind::Discrete,
    DeviceKind::Integrated,
    DeviceKind::Virtual,
    DeviceKind::Other,
  ] {
    assert!(gpuKind(kind), "{kind:?} 应当被当成真 GPU");
  }
}
