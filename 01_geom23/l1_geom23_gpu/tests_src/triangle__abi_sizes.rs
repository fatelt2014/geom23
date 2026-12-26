//! 本文件是 `01_geom23_sdk/gpu/src/triangle.rs` 里 `mod abi_sizes` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/triangle__abi_sizes.rs"] mod abi_sizes;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use std::mem::size_of;

use crate::ffi::vulkan::{
  VkAttachmentDescription, VkFramebufferCreateInfo, VkGraphicsPipelineCreateInfo, VkImageViewCreateInfo,
  VkPipelineColorBlendAttachmentState, VkPipelineColorBlendStateCreateInfo, VkPipelineInputAssemblyStateCreateInfo,
  VkPipelineMultisampleStateCreateInfo, VkPipelineRasterizationStateCreateInfo, VkPipelineShaderStageCreateInfo,
  VkPipelineVertexInputStateCreateInfo, VkPipelineViewportStateCreateInfo, VkRenderPassBeginInfo,
  VkShaderModuleCreateInfo, VkSubpassDescription,
};

#[test]
fn pipeline_structs_match_vulkan_c_sizes() {
  assert_eq!(size_of::<VkPipelineShaderStageCreateInfo>(), 48);
  assert_eq!(size_of::<VkPipelineVertexInputStateCreateInfo>(), 48);
  assert_eq!(size_of::<VkPipelineInputAssemblyStateCreateInfo>(), 32);
  assert_eq!(size_of::<VkPipelineViewportStateCreateInfo>(), 48);
  assert_eq!(size_of::<VkPipelineRasterizationStateCreateInfo>(), 64);
  assert_eq!(size_of::<VkPipelineMultisampleStateCreateInfo>(), 48);
  assert_eq!(size_of::<VkPipelineColorBlendAttachmentState>(), 32);
  assert_eq!(size_of::<VkPipelineColorBlendStateCreateInfo>(), 56);
  assert_eq!(size_of::<VkGraphicsPipelineCreateInfo>(), 144);
  assert_eq!(size_of::<VkRenderPassBeginInfo>(), 64);
  assert_eq!(size_of::<VkSubpassDescription>(), 72);
  assert_eq!(size_of::<VkAttachmentDescription>(), 36);
  assert_eq!(size_of::<VkFramebufferCreateInfo>(), 64);
  assert_eq!(size_of::<VkShaderModuleCreateInfo>(), 40);
  assert_eq!(size_of::<VkImageViewCreateInfo>(), 80);
}

/// `VK_POLYGON_MODE_FILL` 是 **0**（LINE=1、POINT=2），与 OpenGL 的 FILL=2 相反。
/// 写成 3 时驱动按未定义模式光栅化：清屏照旧、`vkCmdDraw` 一个片元都不出。
#[test]
fn polygon_mode_fill_is_zero() {
  assert_eq!(crate::ffi::vulkan::VK_POLYGON_MODE_FILL, 0);
}
