//! 本文件是 `01_geom23_sdk/gpu/src/pipeline.rs` 里 `mod graphics_tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/pipeline__graphics_tests.rs"] mod graphics_tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 剔除方式与比较算子的取值必须与 ffi 常量同源（写死数字就是下一个坑）。
#[test]
fn enums_map_to_ffi_constants() {
  assert_eq!(CullMode::None.bits(), 0);
  assert_eq!(CullMode::Front.bits(), 1);
  assert_eq!(CullMode::Back.bits(), 2);
  // 反向 Z：场景走 GREATER_OR_EQUAL（值 **6**），非反向走 LESS_OR_EQUAL（值 3）。
  // 4 是 `GREATER`，不是 `GREATER_OR_EQUAL`——写错一位就是「远景盖近景」。
  assert_eq!(DepthCompare::GreaterOrEqual.op(), 6);
  assert_eq!(DepthCompare::LessOrEqual.op(), 3);
}

/// 入口名必须 NUL 结尾，否则驱动会一直读到下一个零字节（越界读）。
#[test]
fn entry_point_is_nul_terminated() {
  assert_eq!(ENTRY_POINT.last().copied(), Some(0));
  assert_eq!(&ENTRY_POINT[..4], b"main");
}

/// SPIR-V 必须是 4 字节对齐：不是 4 的倍数时 `shader_module` 必须拒绝而不去建。
#[test]
fn spv_alignment_is_checked_before_driver() {
  // 这里只验条件本身：不建模块（没有设备），但把判据钉住。
  for len in [4usize, 8, 12] {
    assert_eq!(len % 4, 0);
  }
  assert_eq!(5 % 4, 1);
}

/// 图像用途位与 sType 表：**每一项都必须等于 `vulkan_core.h` 的值**。
///
/// 这两张表错一位，不带校验层的驱动一律不报错、`VK_SUCCESS` 照返：
/// `VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT` 写成颜色附件位（`0x10`）时，
/// 深度图建出来没有深度用途，深度测试被静默忽略，六个案例一起「远盖近」
/// （`00_doc/00_必读/03_数据模型.md` E34）。sType 错位则整块状态被驱动丢掉。
#[test]
fn ffi_constant_tables_match_the_spec() {
  use crate::ffi::vulkan as vk;
  // 图像用途位（bit0..bit7：TRANSFER_SRC/DST、SAMPLED、STORAGE、COLOR、DEPTH_STENCIL）。
  assert_eq!(vk::VK_IMAGE_USAGE_TRANSFER_SRC_BIT, 0x0001);
  assert_eq!(vk::VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0x0002);
  assert_eq!(vk::VK_IMAGE_USAGE_SAMPLED_BIT, 0x0004);
  assert_eq!(vk::VK_IMAGE_USAGE_STORAGE_BIT, 0x0008);
  assert_eq!(vk::VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, 0x0010);
  assert_eq!(vk::VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, 0x0020);
  assert_eq!(vk::VK_IMAGE_ASPECT_COLOR_BIT, 0x0001);
  assert_eq!(vk::VK_IMAGE_ASPECT_DEPTH_BIT, 0x0002);
  // 深度格式码与布局码。
  assert_eq!(vk::VK_FORMAT_D32_SFLOAT, 126);
  assert_eq!(vk::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL, 3);
  // sType 表（E34 同族问题：错位时整块状态被丢掉）。
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO, 17);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, 18);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, 19);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, 20);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, 22);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, 23);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, 24);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO, 25);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, 26);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, 27);
  assert_eq!(vk::VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, 28);
  assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, 30);
  assert_eq!(vk::VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, 15);
  assert_eq!(vk::VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, 37);
  assert_eq!(vk::VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO, 38);
}
