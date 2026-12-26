//! 本文件是 `01_geom23_sdk/gpu/src/descriptor.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/descriptor__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;
use crate::ffi::vulkan::{
  VkDescriptorPoolCreateInfo, VkDescriptorSetLayoutBinding, VkDescriptorSetLayoutCreateInfo, VkWriteDescriptorSet,
};

/// 三种结构体的大小是驱动按偏移解读的，写错一位就是「创建成功但绑到别处」。
#[test]
fn descriptor_struct_sizes_are_pinned() {
  assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutBinding>(), 24);
  assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutCreateInfo>(), 32);
  assert_eq!(core::mem::size_of::<VkDescriptorPoolCreateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDescriptorSetAllocateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDescriptorBufferInfo>(), 24);
  assert_eq!(core::mem::size_of::<VkWriteDescriptorSet>(), 64);
}

/// 种类到 `VkDescriptorType` 的翻译必须与 Vulkan 头一致（6 / 7 相邻但不相同）。
#[test]
fn descriptor_kinds_map_to_vulkan_types() {
  assert_eq!(DescriptorKind::UniformBuffer.vkType(), 6);
  assert_eq!(DescriptorKind::StorageBuffer.vkType(), 7);
}

/// 绑定声明的阶段位必须与「谁真的读它」一致：compute 一条、顶点一条，互不重叠。
///
/// 这条测试是「灯表 UBO 进顶点阶段」踩出来的：阶段位写死计算阶段时，驱动不报错，
/// 顶点着色器读到的全零 ⇒ 灯全灭（画面只剩环境项），查起来像着色器算错。
#[test]
fn bindings_declare_the_stage_that_reads_them() {
  let compute = BindingDesc::one(1, DescriptorKind::StorageBuffer).toVk();
  assert_eq!(compute.binding, 1);
  assert_eq!(compute.descriptorCount, 1);
  assert_eq!(
    compute.stageFlags & VK_SHADER_STAGE_COMPUTE_BIT,
    VK_SHADER_STAGE_COMPUTE_BIT
  );
  assert_eq!(compute.stageFlags & VK_SHADER_STAGE_VERTEX_BIT, 0);

  let vertex = BindingDesc::vertex(0, DescriptorKind::UniformBuffer).toVk();
  assert_eq!(vertex.binding, 0);
  assert_eq!(vertex.descriptorType, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER);
  assert_eq!(
    vertex.stageFlags & VK_SHADER_STAGE_VERTEX_BIT,
    VK_SHADER_STAGE_VERTEX_BIT
  );
  assert_eq!(vertex.stageFlags & VK_SHADER_STAGE_COMPUTE_BIT, 0);
}
