// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：命令池与命令缓冲录制。
//! 参数和返回：命令池创建、缓冲申请、录制开始与结束、提交。
//! 一般用法：一帧一条主缓冲，录制顺序即执行顺序。
//! 用在案例：3D 案例 的逐帧绘制

use std::ptr;

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
  VK_IMAGE_ASPECT_COLOR_BIT, VK_PIPELINE_BIND_POINT_COMPUTE, VK_PIPELINE_BIND_POINT_GRAPHICS, VK_QUEUE_FAMILY_IGNORED,
  VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
  VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
  VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, VK_SUCCESS, VkBuffer, VkBufferCopy, VkBufferImageCopy, VkBufferMemoryBarrier,
  VkClearColorValue, VkCommandBuffer, VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo, VkCommandPool,
  VkCommandPoolCreateInfo, VkDescriptorSet, VkExtent3D, VkImage, VkImageMemoryBarrier, VkImageSubresourceLayers,
  VkImageSubresourceRange, VkOffset3D, VkPipeline, VkPipelineLayout,
};

/// 命令缓冲录制标志：`ONE_TIME_SUBMIT`（录一次、提交一次）。
const COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT: u32 = 0x0000_0001;

/// 命令池。
pub struct CommandPool {
  handle: VkCommandPool,
  device: VkCommandBufferDevice,
  fns: DeviceFns,
}

/// 设备句柄的类型别名（只为让字段声明读起来简短）。
type VkCommandBufferDevice = crate::ffi::vulkan::VkDevice;

impl CommandPool {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`command::create(device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device) -> Result<Self, GpuError> {
    let createInfo = VkCommandPoolCreateInfo {
      sType: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
      pNext: ptr::null(),
      flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
      queueFamilyIndex: device.graphicsFamily(),
    };
    let mut handle = VkCommandPool::NULL;
    // SAFETY: `device` 有效；`create_info` 是本栈上的值、活到调用结束；布局有字节数断言兜着。
    let code = unsafe { (device.fns().createCommandPool)(device.raw(), &createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateCommandPool 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *device.fns(),
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Device，device：借用）
  // - 返回：（Result<CommandBuffer, GpuError>，结果结果）
  // - 常见使用方法：`command::allocate(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn allocate(&self, device: &Device) -> Result<CommandBuffer, GpuError> {
    let allocInfo = VkCommandBufferAllocateInfo {
      sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
      pNext: ptr::null(),
      commandPool: self.handle,
      level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
      commandBufferCount: 1,
    };
    let mut handle = VkCommandBuffer::NULL;
    // SAFETY: 池句柄有效；`alloc_info` 活到调用结束。
    let code = unsafe { (self.fns.allocateCommandBuffers)(device.raw(), &allocInfo, &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkAllocateCommandBuffers 报成功但句柄为空"));
    }
    Ok(CommandBuffer {
      handle,
      device: self.device,
      pool: self.handle,
      fns: self.fns,
    })
  }

  // - 作用：命令池句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkCommandPool，值结果）
  // - 常见使用方法：`command::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkCommandPool {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`CommandPool::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且非空；所有缓冲已随池销毁。
    unsafe { (self.fns.destroyCommandPool)(self.device, self.handle, ptr::null()) };
  }
}

/// 一条命令缓冲。
pub struct CommandBuffer {
  handle: VkCommandBuffer,
  device: VkCommandBufferDevice,
  pool: VkCommandPool,
  fns: DeviceFns,
}

impl CommandBuffer {
  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`command::begin(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn begin(&self) -> Result<(), GpuError> {
    let beginInfo = VkCommandBufferBeginInfo {
      sType: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
      pNext: ptr::null(),
      flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT,
      pInheritanceInfo: ptr::null(),
    };
    // SAFETY: 缓冲句柄有效；`begin_info` 活到调用结束。
    let code = unsafe { (self.fns.beginCommandBuffer)(self.handle, &beginInfo) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkImage，image：值）；（i32，oldLayout：整数）；（i32，newLayout：整数）；（u32，srcStage：整数）；（u32，dstStage：整数）；（u32，srcAccess：整数）；（u32，dstAccess：整数）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::barrierImage(self, image, oldLayout, newLayout, srcStage, dstStage, srcAccess, dstAccess)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn barrierImage( &self, image: VkImage, oldLayout: i32, newLayout: i32, srcStage: u32, dstStage: u32, srcAccess: u32, dstAccess: u32, ) {
    let barrier = VkImageMemoryBarrier {
      sType: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
      pNext: ptr::null(),
      srcAccessMask: srcAccess,
      dstAccessMask: dstAccess,
      oldLayout,
      newLayout,
      srcQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
      dstQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
      image,
      subresourceRange: VkImageSubresourceRange {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        baseMipLevel: 0,
        levelCount: 1,
        baseArrayLayer: 0,
        layer_count: 1,
      },
    };
    // SAFETY: 缓冲句柄有效；`barrier` 活到调用结束；memBarrier 计数 1。
    unsafe {
      (self.fns.cmdPipelineBarrier)(
        self.handle,
        srcStage,
        dstStage,
        0,
        0,
        ptr::null(),
        0,
        ptr::null(),
        1,
        &barrier,
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkBuffer，src：值）；（VkBuffer，dst：值）；（&[VkBufferCopy]，regions：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::copyBuffer(self, src, dst, regions)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn copyBuffer(&self, src: VkBuffer, dst: VkBuffer, regions: &[VkBufferCopy]) {
    if regions.is_empty() {
      return;
    }
    // SAFETY: 缓冲句柄有效；`regions` 活到调用结束且元素是 `#[repr(C)]` 的三 u64。
    unsafe {
      (self.fns.cmdCopyBuffer)(self.handle, src, dst, regions.len() as u32, regions.as_ptr());
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkBuffer，buffer：值）；（u64，offset：整数）；（u64，size：整数）；（u32，srcStage：整数）；（u32，dstStage：整数）；（u32，srcAccess：整数）；（u32，dstAccess：整数）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::barrierBuffer(self, buffer, offset, size, srcStage, dstStage, srcAccess, dstAccess)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn barrierBuffer( &self, buffer: VkBuffer, offset: u64, size: u64, srcStage: u32, dstStage: u32, srcAccess: u32, dstAccess: u32, ) {
    let barrier = VkBufferMemoryBarrier {
      sType: VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER,
      pNext: ptr::null(),
      srcAccessMask: srcAccess,
      dstAccessMask: dstAccess,
      srcQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
      dstQueueFamilyIndex: VK_QUEUE_FAMILY_IGNORED,
      buffer,
      offset,
      size,
    };
    // SAFETY: 缓冲句柄有效；`barrier` 活到调用结束（56 字节有断言）；
    // memoryBarrier / imageBarrier 计数为 0，bufferBarrier 计数为 1。
    unsafe {
      (self.fns.cmdPipelineBarrier)(
        self.handle,
        srcStage,
        dstStage,
        0,
        0,
        ptr::null(),
        1,
        (&barrier as *const VkBufferMemoryBarrier).cast::<core::ffi::c_void>(),
        0,
        ptr::null(),
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&self，入参）；（VkPipeline，pipeline：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`CommandBuffer::bindComputePipeline(pipeline)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn bindComputePipeline(&self, pipeline: VkPipeline) {
    // SAFETY: 管线与命令缓冲句柄都有效；绑定点是计算（0 = GRAPHICS，1 = COMPUTE）。
    unsafe { (self.fns.cmdBindPipeline)(self.handle, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline) };
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkPipelineLayout，layout：值）；（VkDescriptorSet，set：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::bindDescriptorSet(self, layout, set)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bindDescriptorSet(&self, layout: VkPipelineLayout, set: VkDescriptorSet) {
    let sets = [set];
    // SAFETY: 三个句柄都有效；`sets` 活到调用结束；无动态偏移（计数 0）。
    unsafe {
      (self.fns.cmdBindDescriptorSets)(
        self.handle,
        VK_PIPELINE_BIND_POINT_COMPUTE,
        layout,
        0,
        1,
        sets.as_ptr(),
        0,
        ptr::null(),
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkPipelineLayout，layout：值）；（VkDescriptorSet，set：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::bindDescriptorSetGraphics(self, layout, set)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bindDescriptorSetGraphics(&self, layout: VkPipelineLayout, set: VkDescriptorSet) {
    let sets = [set];
    // SAFETY: 三个句柄都有效；`sets` 活到调用结束；无动态偏移（计数 0）。
    unsafe {
      (self.fns.cmdBindDescriptorSets)(
        self.handle,
        VK_PIPELINE_BIND_POINT_GRAPHICS,
        layout,
        0,
        1,
        sets.as_ptr(),
        0,
        ptr::null(),
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（VkPipelineLayout，layout：值）；（u32，set：整数）；（VkDescriptorSet，handle：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::bindDescriptorSetGraphicsAt(self, layout, set, handle)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bindDescriptorSetGraphicsAt(&self, layout: VkPipelineLayout, set: u32, handle: VkDescriptorSet) {
    let sets = [handle];
    // SAFETY: 句柄有效；`sets` 活到调用结束；无动态偏移（计数 0）。
    unsafe {
      (self.fns.cmdBindDescriptorSets)(
        self.handle,
        VK_PIPELINE_BIND_POINT_GRAPHICS,
        layout,
        set,
        1,
        sets.as_ptr(),
        0,
        ptr::null(),
      );
    }
  }

  // - 作用：Executes the appropriate code for the given instruction.
  // - 参数：（&self，入参）；（(u32, u32, u32)，groups：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`CommandBuffer::dispatch(groups)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn dispatch(&self, groups: (u32, u32, u32)) {
    // SAFETY: 命令缓冲在录制中；管线与描述符已绑（调用方保证顺序）。
    unsafe { (self.fns.cmdDispatch)(self.handle, groups.0, groups.1, groups.2) };
  }

  pub fn clearColorImage(&self, image: VkImage, rgba: [f32; 4]) {
    let color = VkClearColorValue { float32: rgba };
    let range = VkImageSubresourceRange {
      aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
      baseMipLevel: 0,
      levelCount: 1,
      baseArrayLayer: 0,
      layer_count: 1,
    };
    // SAFETY: 缓冲句柄有效；`color` / `range` 活到调用结束；布局已是 TRANSFER_DST_OPTIMAL（调用方保证）。
    unsafe {
      (self.fns.cmdClearColorImage)(
        self.handle,
        image,
        VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST,
        &color,
        1,
        &range,
      );
    }
  }

  pub fn copyBufferToImage(&self, src: VkBuffer, dst: VkImage, dstLayout: i32, extent: (u32, u32)) {
    let region = VkBufferImageCopy {
      bufferOffset: 0,
      bufferRowLength: 0,
      bufferImageHeight: 0,
      imageSubresource: VkImageSubresourceLayers {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        mipLevel: 0,
        baseArrayLayer: 0,
        layer_count: 1,
      },
      imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
      imageExtent: VkExtent3D {
        width: extent.0,
        height: extent.1,
        depth: 1,
      },
    };
    // SAFETY: 图像/缓冲句柄有效；`region` 是本栈上的 `#[repr(C)]` 56 字节，活到本句结束。
    unsafe {
      (self.fns.cmdCopyBufferToImage)(self.handle, src, dst, dstLayout, 1, &region);
    }
  }

  pub fn copyImageToBuffer(&self, image: VkImage, layout: i32, dst: VkBuffer, extent: (u32, u32)) {
    let region = VkBufferImageCopy {
      bufferOffset: 0,
      bufferRowLength: 0,
      bufferImageHeight: 0,
      imageSubresource: VkImageSubresourceLayers {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        mipLevel: 0,
        baseArrayLayer: 0,
        layer_count: 1,
      },
      imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
      imageExtent: VkExtent3D {
        width: extent.0,
        height: extent.1,
        depth: 1,
      },
    };
    // SAFETY: 图像/缓冲句柄有效；`region` 是本栈上的 `#[repr(C)]` 56 字节，活到本句结束。
    unsafe {
      (self.fns.cmdCopyImageToBuffer)(self.handle, image, layout, dst, 1, &region);
    }
  }

  pub fn bindVertexBuffer(&self, buffer: VkBuffer, offset: u64) {
    let buffers = [buffer];
    let offsets = [offset];
    // SAFETY: 两个数组各 1 元素、活到调用结束；命令缓冲在录制中。
    unsafe {
      (self.fns.cmdBindVertexBuffers)(self.handle, 0, 1, buffers.as_ptr(), offsets.as_ptr());
    }
  }

  pub fn bindIndexBuffer(&self, buffer: VkBuffer, offset: u64) {
    // SAFETY: 句柄有效；索引类型常量是编译期值。
    unsafe {
      (self.fns.cmdBindIndexBuffer)(self.handle, buffer, offset, crate::ffi::vulkan::VK_INDEX_TYPE_UINT32);
    }
  }

  pub fn setViewport(&self, extent: (u32, u32)) {
    let viewport = crate::triangle::viewportOf(extent);
    // SAFETY: 数组 1 元素、活到调用结束；命令缓冲在录制中。
    unsafe {
      (self.fns.cmdSetViewport)(self.handle, 0, 1, &viewport);
    }
  }

  pub fn setScissor(&self, extent: (u32, u32)) {
    let scissor = crate::ffi::vulkan::VkRect2D {
      offset: crate::ffi::vulkan::VkOffset2D { x: 0, y: 0 },
      extent: crate::ffi::vulkan::VkExtent2D {
        width: extent.0,
        height: extent.1,
      },
    };
    // SAFETY: 同上。
    unsafe {
      (self.fns.cmdSetScissor)(self.handle, 0, 1, &scissor);
    }
  }

  pub fn drawIndexed(&self, index_count: u32, firstIndex: u32, vertexOffset: i32) {
    // SAFETY: 命令缓冲在录制中，管线/顶点/索引已绑（调用方保证顺序）。
    unsafe {
      (self.fns.cmdDrawIndexed)(self.handle, index_count, 1, firstIndex, vertexOffset, 0);
    }
  }

  pub fn drawIndexedIndirect(&self, buffer: VkBuffer, offset: u64, count: u32, stride: u32) {
    // SAFETY: 命令缓冲在录制中；`buffer` 必须已按 INDIRECT 用途创建且装得下 count×stride 字节。
    unsafe {
      (self.fns.cmdDrawIndexedIndirect)(self.handle, buffer, offset, count, stride);
    }
  }

  pub fn pushConstants(&self, layout: VkPipelineLayout, stages: u32, offset: u32, bytes: &[u8]) {
    if bytes.is_empty() {
      return;
    }
    // SAFETY: 命令缓冲在录制中；`bytes` 活到调用结束，驱动只读 `bytes.len()` 字节。
    unsafe {
      (self.fns.cmdPushConstants)(
        self.handle,
        layout,
        stages,
        offset,
        bytes.len() as u32,
        bytes.as_ptr().cast(),
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`command::end(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn end(&self) -> Result<(), GpuError> {
    // SAFETY: 缓冲句柄有效且在录制中。
    let code = unsafe { (self.fns.endCommandBuffer)(self.handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：命令缓冲句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkCommandBuffer，值结果）
  // - 常见使用方法：`command::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkCommandBuffer {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`command::free(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn free(self) {
    let handles = [self.handle];
    // SAFETY: 句柄由本结构分配；`handles` 活到调用结束。
    unsafe { (self.fns.freeCommandBuffers)(self.device, self.pool, 1, handles.as_ptr()) };
  }
}

/// `VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL` 的局部别名（`cmd_clear_color_image` 的入参）。
const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST: i32 = crate::ffi::vulkan::VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;

#[cfg(test)]
#[path = "../tests_src/command__tests.rs"]
mod tests;
