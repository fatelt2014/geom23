//! 本文件是 `01_geom23_sdk/gpu/src/ffi/vulkan.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/ffi/vulkan__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 结构体字节数：驱动按 `sizeof` 写，我们的 `repr(C)` 必须一模一样。
///
/// 数值来自 Vulkan 头文件在 64 位目标的 `sizeof`；这些断言的作用是「改字段就炸」，
/// 而不是「证明我们记得对」——后者只能由真驱动跑一遍来证明。
#[test]
fn struct_sizes_match_vulkan_abi() {
  assert_eq!(core::mem::size_of::<VkApplicationInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkInstanceCreateInfo>(), 64);
  assert_eq!(core::mem::size_of::<VkDeviceQueueCreateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDeviceCreateInfo>(), 72);
  assert_eq!(core::mem::size_of::<VkQueueFamilyProperties>(), 24);
  // M2：缓冲与显存。这几个数错一个，驱动就会按错的偏移写，表现为「创建成功但读回是垃圾」。
  assert_eq!(core::mem::size_of::<VkBufferCreateInfo>(), 56);
  assert_eq!(core::mem::size_of::<VkMemoryRequirements>(), 24);
  assert_eq!(core::mem::size_of::<VkMemoryAllocateInfo>(), 32);
  assert_eq!(core::mem::size_of::<VkMemoryType>(), 8);
  assert_eq!(core::mem::size_of::<VkMemoryHeap>(), 16);
  assert_eq!(core::mem::size_of::<VkPhysicalDeviceMemoryProperties>(), 520);
  assert_eq!(core::mem::size_of::<VkMappedMemoryRange>(), 40);
  assert_eq!(core::mem::size_of::<VkBufferMemoryBarrier>(), 56);
  assert_eq!(core::mem::size_of::<VkBufferCopy>(), 24);
  // M2：描述符与计算管线。
  assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutBinding>(), 24);
  assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutCreateInfo>(), 32);
  assert_eq!(core::mem::size_of::<VkDescriptorPoolSize>(), 8);
  assert_eq!(core::mem::size_of::<VkDescriptorPoolCreateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDescriptorSetAllocateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDescriptorBufferInfo>(), 24);
  assert_eq!(core::mem::size_of::<VkWriteDescriptorSet>(), 64);
  // 采样器与描述符图像项：纹理侧描述符的最小两件（错一个字段整块错位）。
  assert_eq!(core::mem::size_of::<VkSamplerCreateInfo>(), 80);
  // 管线缓存：`flags` 后还有 4 字节补白，漏了这段指针就整体错位。
  assert_eq!(core::mem::size_of::<VkPipelineCacheCreateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkDescriptorImageInfo>(), 24);
  assert_eq!(core::mem::size_of::<VkPipelineShaderStageCreateInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkComputePipelineCreateInfo>(), 96);
  assert_eq!(core::mem::size_of::<VkExtent3D>(), 12);
  // P2：surface 三件。
  assert_eq!(core::mem::size_of::<VkExtent2D>(), 8);
  assert_eq!(core::mem::size_of::<VkWin32SurfaceCreateInfoKHR>(), 40);
  assert_eq!(core::mem::size_of::<VkSurfaceCapabilitiesKHR>(), 52);
  // M3：清屏 + 呈现链路的结构体。
  assert_eq!(core::mem::size_of::<VkSwapchainCreateInfoKHR>(), 104);
  assert_eq!(core::mem::size_of::<VkClearColorValue>(), 16);
  assert_eq!(core::mem::size_of::<VkImageSubresourceRange>(), 20);
  assert_eq!(
    core::mem::size_of::<VkImageMemoryBarrier>(),
    72,
    "40 是「到 image 字段为止」的偏移；整结构含 subresourceRange 且 8 对齐 = 72"
  );
  assert_eq!(core::mem::size_of::<VkCommandPoolCreateInfo>(), 24);
  assert_eq!(
    core::mem::size_of::<VkCommandBufferAllocateInfo>(),
    32,
    "sType4+pad4+pNext8+commandPool8+level4+count4 = 32（句柄宽度已经算在 pNext 之后的 8 里，别再加一次）"
  );
  assert_eq!(core::mem::size_of::<VkCommandBufferBeginInfo>(), 32);
  assert_eq!(
    core::mem::size_of::<VkSubmitInfo>(),
    72,
    "两对「指针 + 计数 + 对齐垫」把 40 撑到 72"
  );
  assert_eq!(core::mem::size_of::<VkPresentInfoKHR>(), 64);
  assert_eq!(core::mem::size_of::<VkSemaphoreCreateInfo>(), 24);
  assert_eq!(core::mem::size_of::<VkFenceCreateInfo>(), 24);
  // M4：渲染通道 / 管线 / 绘制。数值来自 Vulkan 头文件在 64 位目标的 sizeof。
  assert_eq!(core::mem::size_of::<VkComponentMapping>(), 16);
  assert_eq!(core::mem::size_of::<VkImageViewCreateInfo>(), 80);
  assert_eq!(core::mem::size_of::<VkAttachmentDescription>(), 36);
  assert_eq!(core::mem::size_of::<VkAttachmentReference>(), 8);
  assert_eq!(core::mem::size_of::<VkSubpassDescription>(), 72);
  assert_eq!(core::mem::size_of::<VkSubpassDependency>(), 28);
  assert_eq!(core::mem::size_of::<VkRenderPassCreateInfo>(), 64);
  assert_eq!(
    core::mem::size_of::<VkFramebufferCreateInfo>(),
    64,
    "renderPass 要 8 对齐（20→24），pAttachments 24→40，尾部落 60 再补到 64"
  );
  assert_eq!(core::mem::size_of::<VkShaderModuleCreateInfo>(), 40);
  assert_eq!(core::mem::size_of::<VkPipelineShaderStageCreateInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkPipelineVertexInputStateCreateInfo>(), 48);
  // M5：顶点取数与推送常量。
  assert_eq!(core::mem::size_of::<VkVertexInputBindingDescription>(), 12);
  assert_eq!(core::mem::size_of::<VkVertexInputAttributeDescription>(), 16);
  assert_eq!(
    core::mem::size_of::<VkPushConstantRange>(),
    12,
    "stageFlags 0-4 / offset 4-8 / size 8-12；多一个填充字驱动就读到下一段"
  );
  assert_eq!(
    core::mem::size_of::<VkBufferImageCopy>(),
    56,
    "offset 8 + rowLen 4 + imgH 4 + subresource 16 + offset3 12 + extent3 12"
  );
  assert_eq!(core::mem::size_of::<VkImageSubresourceLayers>(), 16);
  assert_eq!(core::mem::size_of::<VkOffset3D>(), 12);
  assert_eq!(core::mem::size_of::<VkPipelineInputAssemblyStateCreateInfo>(), 32);
  assert_eq!(core::mem::size_of::<VkPipelineViewportStateCreateInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkPipelineRasterizationStateCreateInfo>(), 64);
  assert_eq!(core::mem::size_of::<VkPipelineMultisampleStateCreateInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkPipelineColorBlendAttachmentState>(), 32);
  assert_eq!(
    core::mem::size_of::<VkPipelineColorBlendStateCreateInfo>(),
    56,
    "flags 16-20 / logicOpEnable 20-24 / logicOp 24-28 / attCount 28-32 / pAtt 32-40 / blendConstants 40-56"
  );
  assert_eq!(core::mem::size_of::<VkPipelineDynamicStateCreateInfo>(), 32);
  assert_eq!(core::mem::size_of::<VkPipelineLayoutCreateInfo>(), 48);
  assert_eq!(core::mem::size_of::<VkGraphicsPipelineCreateInfo>(), 144);
  assert_eq!(core::mem::size_of::<VkRenderPassBeginInfo>(), 64);
  assert_eq!(core::mem::size_of::<VkClearValue>(), 16);
  assert_eq!(core::mem::size_of::<VkRect2D>(), 16);
  assert_eq!(core::mem::size_of::<VkViewport>(), 24);
  // 前缀 292 = 4×5 + 256 + 16；整块 824 = 292 + 512(limits) + 20(sparse)。
  assert_eq!(core::mem::size_of::<VkPhysicalDeviceProperties>(), 292);
  assert_eq!(core::mem::size_of::<VkPhysicalDevicePropertiesStorage>(), 824);
  assert_eq!(
    core::mem::align_of::<VkPhysicalDevicePropertiesStorage>(),
    8,
    "limits 里有 VkDeviceSize（8 字节对齐），整块必须 8 对齐"
  );
}

/// 前缀的字段偏移：读 `deviceName` 的地址算错一格就是读到 `deviceType` 的尾巴。
#[test]
fn properties_prefix_offsets_are_where_the_driver_writes() {
  let props = VkPhysicalDevicePropertiesStorage::zeroed();
  let base = (&props) as *const VkPhysicalDevicePropertiesStorage as usize;
  let prefix = (&props.prefix) as *const VkPhysicalDeviceProperties as usize;
  assert_eq!(prefix - base, 0, "前缀就在整块的头部");
  let name = props.prefix.nameBytes().as_ptr() as usize;
  assert_eq!(
    name - base,
    20,
    "deviceName 在 20（api/driver/vendor/device/type 之后）"
  );
  assert_eq!(props.prefix.nameBytes().len(), 256);
}

/// 版本号拼/拆互逆：面板上要的是三段十进制。
#[test]
fn version_split_round_trips() {
  let v = makeVersion(1, 3, 275);
  assert_eq!(splitVersion(v), (1, 3, 275));
  assert_eq!(splitVersion(VK_API_VERSION_1_0), (1, 0, 0));
  let v = makeVersion(1023, 1023, 4095);
  assert_eq!(
    splitVersion(v),
    (1023, 1023, 4095),
    "三段是 10/10/12 位：major/minor 上限 1023、patch 上限 4095"
  );
}

/// 图形位判读。
#[test]
fn queue_family_graphics_bit() {
  let mut q = VkQueueFamilyProperties::default();
  assert!(!q.hasGraphics());
  q.queueFlags = VK_QUEUE_GRAPHICS_BIT | 0x0000_0004; // 图形 + 计算
  assert!(q.hasGraphics());
}

/// 空句柄判读：`VK_NULL_HANDLE` 是全 0。
#[test]
fn null_handles_are_zero() {
  assert!(VkInstance::NULL.is_null());
  assert!(VkDevice::NULL.is_null());
  assert!(VkQueue::NULL.is_null());
  assert!(!VkInstance(1).is_null());
}
