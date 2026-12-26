//! 本文件是 `01_geom23_sdk/gpu/src/buffer.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/buffer__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn usage_flags_combine() {
  let usage = BufferUsage::VERTEX.union(BufferUsage::TRANSFER_DST);
  assert!(usage.contains(BufferUsage::VERTEX));
  assert!(usage.contains(BufferUsage::TRANSFER_DST));
  assert!(!usage.contains(BufferUsage::STORAGE));
  assert!(!BufferUsage::empty().contains(BufferUsage::VERTEX));
}

#[test]
fn descriptions_are_validated() {
  let ok = BufferDesc::new(
    1024,
    BufferUsage::VERTEX.union(BufferUsage::TRANSFER_DST),
    MemoryUsage::GpuOnly,
  );
  assert!(ok.validate().is_ok());

  assert_eq!(
    BufferDesc::new(0, BufferUsage::VERTEX, MemoryUsage::GpuOnly)
      .validate()
      .unwrap_err(),
    BufferError::Empty
  );
  assert_eq!(
    BufferDesc::new(16, BufferUsage::empty(), MemoryUsage::GpuOnly)
      .validate()
      .unwrap_err(),
    BufferError::NoUsage
  );
}

#[test]
fn memory_usage_properties() {
  assert!(!MemoryUsage::GpuOnly.cpuWritable());
  assert!(MemoryUsage::CpuToGpu.cpuWritable());
  assert!(MemoryUsage::GpuToCpu.cpuWritable());
  assert!(MemoryUsage::CpuToGpu.needsFlush());
}

#[test]
fn write_ranges_are_bounds_checked() {
  assert!(WriteRange { offset: 0, len: 16 }.fits(16));
  assert!(WriteRange { offset: 8, len: 8 }.fits(16));
  assert!(!WriteRange { offset: 8, len: 9 }.fits(16));
  assert!(!WriteRange { offset: 0, len: 0 }.fits(16));
  // 溢出不能回绕成「合法」。
  assert!(
    !WriteRange {
      offset: u64::MAX,
      len: 2
    }
    .fits(1024)
  );
}

#[test]
fn dynamic_offset_alignment_is_checked() {
  assert!(WriteRange { offset: 256, len: 64 }.aligned(256));
  assert!(!WriteRange { offset: 100, len: 64 }.aligned(256));
  assert!(WriteRange { offset: 100, len: 64 }.aligned(0));
}

/// 七个用途位必须一位不差地翻译过去——多给一位是「为什么不让我绑」查不出来的那类 bug。
#[test]
fn usage_bits_translate_one_to_one() {
  use crate::ffi::vulkan::{
    VK_BUFFER_USAGE_INDEX_BUFFER_BIT, VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
    VK_BUFFER_USAGE_TRANSFER_DST_BIT, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT,
    VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
  };

  assert_eq!(usageBits(BufferUsage::VERTEX), VK_BUFFER_USAGE_VERTEX_BUFFER_BIT);
  assert_eq!(usageBits(BufferUsage::INDEX), VK_BUFFER_USAGE_INDEX_BUFFER_BIT);
  assert_eq!(usageBits(BufferUsage::UNIFORM), VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT);
  assert_eq!(usageBits(BufferUsage::STORAGE), VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
  assert_eq!(usageBits(BufferUsage::INDIRECT), VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT);
  assert_eq!(usageBits(BufferUsage::TRANSFER_SRC), VK_BUFFER_USAGE_TRANSFER_SRC_BIT);
  assert_eq!(usageBits(BufferUsage::TRANSFER_DST), VK_BUFFER_USAGE_TRANSFER_DST_BIT);
  // 组合位是或，不是最后一个覆盖前面。
  let both = BufferUsage::STORAGE.union(BufferUsage::TRANSFER_SRC);
  assert_eq!(
    usageBits(both),
    VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT
  );
  assert_eq!(usageBits(BufferUsage::empty()), 0);
}

/// 选类型：只在「驱动允许的位」里挑，且必须满足属性位求交。
#[test]
fn memory_type_respects_allowed_bits_and_flags() {
  use crate::ffi::vulkan::{
    VK_MAX_MEMORY_HEAPS, VK_MAX_MEMORY_TYPES, VkMemoryHeap, VkMemoryType, VkPhysicalDeviceMemoryProperties,
  };

  let mut props = VkPhysicalDeviceMemoryProperties::zeroed();
  // 0：DEVICE_LOCAL（独显的显存）  1：HOST_VISIBLE|HOST_COHERENT（上传）
  // 2：HOST_VISIBLE|HOST_COHERENT|HOST_CACHED（回读优选）
  props.memoryTypes[0] = VkMemoryType {
    propertyFlags: VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
    heapIndex: 0,
  };
  props.memoryTypes[1] = VkMemoryType {
    propertyFlags: VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT,
    heapIndex: 1,
  };
  props.memoryTypes[2] = VkMemoryType {
    propertyFlags: VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
      | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
      | VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
    heapIndex: 1,
  };
  props.memoryTypeCount = 3;
  props.memoryHeaps[0] = VkMemoryHeap {
    size: 8 << 30,
    flags: 0,
  };
  props.memoryHeaps[1] = VkMemoryHeap {
    size: 16 << 30,
    flags: 0,
  };
  props.memoryHeapCount = 2;
  assert_eq!(props.types().len(), 3);
  assert_eq!(props.heaps().len(), 2);
  assert_eq!(
    core::mem::size_of::<VkPhysicalDeviceMemoryProperties>(),
    4 + 8 * VK_MAX_MEMORY_TYPES + 4 + 16 * VK_MAX_MEMORY_HEAPS
  );

  // GpuOnly：只接受 DEVICE_LOCAL。
  assert_eq!(
    findMemoryType(0b111, requiredFlags(MemoryUsage::GpuOnly), &props),
    Some(0)
  );
  // CpuToGpu：优选可缓存的那个（2 号），而不是先撞上 1 号。
  assert_eq!(
    findMemoryType(0b110, requiredFlags(MemoryUsage::CpuToGpu), &props),
    Some(2)
  );
  // 驱动只允许 1 号（无 HOST_CACHED）：退到 1 号，不能报失败。
  assert_eq!(
    findMemoryType(0b010, requiredFlags(MemoryUsage::CpuToGpu), &props),
    Some(1)
  );
  // 驱动只允许 0 号（DEVICE_LOCAL，不可映射）：GpuOnly 能要，回读必须失败。
  assert_eq!(
    findMemoryType(0b001, requiredFlags(MemoryUsage::GpuOnly), &props),
    Some(0)
  );
  assert_eq!(
    findMemoryType(0b001, requiredFlags(MemoryUsage::GpuToCpu), &props),
    None
  );
  // 一个类型都没有（空表）：`None`，绝不去试 0 号。
  assert_eq!(
    findMemoryType(
      0b111,
      requiredFlags(MemoryUsage::GpuOnly),
      &VkPhysicalDeviceMemoryProperties::zeroed()
    ),
    None
  );
}
