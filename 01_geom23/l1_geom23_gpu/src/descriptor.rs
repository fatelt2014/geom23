// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：描述符布局、池、集与更新。
//! 参数和返回：布局与池的创建、集的分配与写描述符。
//! 一般用法：每帧更新的常量缓冲走动态偏移，避免重建集。
//! 用在案例：3D 案例 的材质与相机参数

use core::ptr;

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
  VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
  VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, VK_SHADER_STAGE_COMPUTE_BIT, VK_SHADER_STAGE_FRAGMENT_BIT,
  VK_SHADER_STAGE_VERTEX_BIT, VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
  VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
  VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, VK_SUCCESS, VK_WHOLE_SIZE, VkBuffer, VkDescriptorBufferInfo,
  VkDescriptorPool, VkDescriptorPoolCreateInfo, VkDescriptorPoolSize, VkDescriptorSet, VkDescriptorSetAllocateInfo,
  VkDescriptorSetLayout, VkDescriptorSetLayoutBinding, VkDescriptorSetLayoutCreateInfo, VkDevice, VkWriteDescriptorSet,
};

/// 描述符种类：缓冲两类 + 纹理三类。
///
/// 五类齐全之后再没有任何「其它类型」的兜底——`BindingDesc` / `DescriptorPool` / `write_*`
/// 三处都只认这里列出的值，新增一类就必须三处一起改（编译期会挡住忘改的那处）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorKind {
  UniformBuffer,
  StorageBuffer,
  /// 采样图 + 采样器合一（贴图、阴影图最常见的用法）。
  CombinedImageSampler,
  /// 只采样图（采样器另绑，或走不可变采样器）。
  SampledImage,
  /// 可读写的存储图（后处理、计算着色器写出）。
  StorageImage,
}

impl DescriptorKind {
  // - 作用：VkDescriptorType 值
  // - 参数：（self，self：值）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`descriptor::vkType(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vkType(self) -> i32 {
    match self {
      Self::UniformBuffer => VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,
      Self::StorageBuffer => VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
      Self::CombinedImageSampler => VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
      Self::SampledImage => VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
      Self::StorageImage => VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
    }
  }

  // - 作用：这一种是不是纹理类
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`descriptor::isImage(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn isImage(self) -> bool {
    matches!(
      self,
      Self::CombinedImageSampler | Self::SampledImage | Self::StorageImage
    )
  }
}

/// 一条绑定声明（布局创建时按它建）。
#[derive(Clone, Copy, Debug)]
pub struct BindingDesc {
  pub binding: u32,
  pub kind: DescriptorKind,
  pub count: u32,
  /// 这条绑定对哪些阶段可见（`VkShaderStageFlags`）。**必须**是真正读它的那些阶段：
  /// 声明成计算阶段而由顶点阶段读，驱动不会报错，只是读到的全零。
  pub stage: i32,
}

impl BindingDesc {
  // - 作用：单个绑定的构造
  // - 参数：（u32，binding：整数）；（DescriptorKind，kind：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`descriptor::one(binding, kind)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn one(binding: u32, kind: DescriptorKind) -> Self {
    Self {
      binding,
      kind,
      count: 1,
      stage: VK_SHADER_STAGE_COMPUTE_BIT,
    }
  }

  // - 作用：图形管线
  // - 参数：（u32，binding：整数）；（DescriptorKind，kind：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`descriptor::vertex(binding, kind)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vertex(binding: u32, kind: DescriptorKind) -> Self {
    Self {
      binding,
      kind,
      count: 1,
      stage: VK_SHADER_STAGE_VERTEX_BIT,
    }
  }

  // - 作用：图形管线
  // - 参数：（u32，binding：整数）；（DescriptorKind，kind：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`descriptor::fragment(binding, kind)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn fragment(binding: u32, kind: DescriptorKind) -> Self {
    Self {
      binding,
      kind,
      count: 1,
      stage: VK_SHADER_STAGE_FRAGMENT_BIT,
    }
  }

  // - 作用：顶点与片元阶段都可见的绑定（如全通道 PBR 灯表）
  // - 参数：（u32，binding：整数）；（DescriptorKind，kind：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`descriptor::vertexFragment(0, DescriptorKind::UniformBuffer)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vertexFragment(binding: u32, kind: DescriptorKind) -> Self {
    Self {
      binding,
      kind,
      count: 1,
      stage: VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT,
    }
  }

  /// 计算阶段可见的 `VkDescriptorSetLayoutBinding`。
  fn toVk(self) -> VkDescriptorSetLayoutBinding {
    VkDescriptorSetLayoutBinding {
      binding: self.binding,
      descriptorType: self.kind.vkType(),
      descriptorCount: self.count,
      stageFlags: self.stage,
      pImmutableSamplers: ptr::null(),
    }
  }
}

/// 描述符集布局。
pub struct DescriptorSetLayout {
  handle: VkDescriptorSetLayout,
  device: VkDevice,
  fns: DeviceFns,
}

impl DescriptorSetLayout {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&[BindingDesc]，bindings：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`descriptor::create(device, bindings)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, bindings: &[BindingDesc]) -> Result<Self, GpuError> {
    if bindings.is_empty() {
      return Err(GpuError::Unsupported("描述符布局至少要有一条绑定"));
    }
    let vkBindings: Vec<VkDescriptorSetLayoutBinding> = bindings.iter().map(|binding| binding.toVk()).collect();
    let info = VkDescriptorSetLayoutCreateInfo {
      sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      bindingCount: vkBindings.len() as u32,
      pBindings: vkBindings.as_ptr(),
    };
    let mut handle = VkDescriptorSetLayout::NULL;
    let fns = device.fns();
    // SAFETY: `info` 与 `vk_bindings` 都在本栈上活到调用结束（32 / 24 字节有断言）；
    // `handle` 是合法出参。
    let code = unsafe { (fns.createDescriptorSetLayout)(device.raw(), &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateDescriptorSetLayout 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *fns,
    })
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkDescriptorSetLayout，值结果）
  // - 常见使用方法：`descriptor::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkDescriptorSetLayout {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`DescriptorSetLayout::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过。
    unsafe { (self.fns.destroyDescriptorSetLayout)(self.device, self.handle, ptr::null()) };
  }
}

/// 描述符池（集的分配器，同时决定「能同时存在几个集」）。
pub struct DescriptorPool {
  handle: VkDescriptorPool,
  device: VkDevice,
  fns: DeviceFns,
}

impl DescriptorPool {
  pub fn create(device: &Device, maxSets: u32, sizes: &[(DescriptorKind, u32)]) -> Result<Self, GpuError> {
    if maxSets == 0 {
      return Err(GpuError::Unsupported("描述符池 max_sets 不能为 0"));
    }
    let vkSizes: Vec<VkDescriptorPoolSize> = sizes
      .iter()
      .map(|(kind, count)| VkDescriptorPoolSize {
        descriptorType: kind.vkType(),
        descriptorCount: *count,
      })
      .collect();
    let info = VkDescriptorPoolCreateInfo {
      sType: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
      pNext: ptr::null(),
      flags: VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT,
      maxSets,
      poolSizeCount: vkSizes.len() as u32,
      pPoolSizes: vkSizes.as_ptr(),
    };
    let mut handle = VkDescriptorPool::NULL;
    let fns = device.fns();
    // SAFETY: `info` / `vk_sizes` 活到调用结束（40 / 8 字节有断言）；`handle` 合法出参。
    let code = unsafe { (fns.createDescriptorPool)(device.raw(), &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateDescriptorPool 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *fns,
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&DescriptorSetLayout，layout：借用）
  // - 返回：（Result<DescriptorSet, GpuError>，结果结果）
  // - 常见使用方法：`descriptor::allocate(self, layout)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn allocate(&self, layout: &DescriptorSetLayout) -> Result<DescriptorSet, GpuError> {
    let layouts = [layout.handle()];
    let info = VkDescriptorSetAllocateInfo {
      sType: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
      pNext: ptr::null(),
      descriptorPool: self.handle,
      descriptorSetCount: 1,
      pSetLayouts: layouts.as_ptr(),
    };
    let mut handle = VkDescriptorSet::NULL;
    // SAFETY: `info` 与 `layouts` 活到调用结束（40 字节有断言）；池句柄有效。
    let code = unsafe { (self.fns.allocateDescriptorSets)(self.device, &info, &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkAllocateDescriptorSets 报成功但句柄为空"));
    }
    Ok(DescriptorSet {
      handle,
      device: self.device,
      fns: self.fns,
    })
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`DescriptorPool::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过；游离的 `DescriptorSet` 随池一起消失。
    unsafe { (self.fns.destroyDescriptorPool)(self.device, self.handle, ptr::null()) };
  }
}

/// 描述符集（一个绑定表的具体实例化）。
pub struct DescriptorSet {
  handle: VkDescriptorSet,
  device: VkDevice,
  fns: DeviceFns,
}

impl DescriptorSet {
  // - 作用：是什么
  // - 参数：（&self，self：借用）；（u32，binding：整数）；（VkBuffer，buffer：值）；（u64，offset：整数）；（u64，range：整数）；（DescriptorKind，kind：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`descriptor::writeBufferAs(self, binding, buffer, offset, range, kind)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeBufferAs(&self, binding: u32, buffer: VkBuffer, offset: u64, range: u64, kind: DescriptorKind) {
    let bufferInfo = VkDescriptorBufferInfo { buffer, offset, range };
    let write = VkWriteDescriptorSet {
      sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
      pNext: ptr::null(),
      dstSet: self.handle,
      dstBinding: binding,
      dstArrayElement: 0,
      descriptorCount: 1,
      descriptorType: kind.vkType(),
      pImageInfo: ptr::null(),
      pBufferInfo: &bufferInfo,
      pTexelBufferView: ptr::null(),
    };
    // SAFETY: `write` 与 `buffer_info` 活到调用结束（64 / 24 字节有断言）；镜像/拷贝计数为 0。
    unsafe { (self.fns.updateDescriptorSets)(self.device, 1, &write, 0, ptr::null()) };
  }

  // - 作用：同 Self::write_buffer_as
  // - 参数：（&self，self：借用）；（u32，binding：整数）；（VkBuffer，buffer：值）；（u64，offset：整数）；（u64，range：整数）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`descriptor::writeBuffer(self, binding, buffer, offset, range)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeBuffer(&self, binding: u32, buffer: VkBuffer, offset: u64, range: u64) {
    self.writeBufferAs(binding, buffer, offset, range, DescriptorKind::StorageBuffer);
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkDescriptorSet，值结果）
  // - 常见使用方法：`descriptor::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkDescriptorSet {
    self.handle
  }

  // - 作用：整段绑定
  // - 参数：（&self，self：借用）；（u32，binding：整数）；（VkBuffer，buffer：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`descriptor::writeWholeBuffer(self, binding, buffer)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeWholeBuffer(&self, binding: u32, buffer: VkBuffer) {
    self.writeBuffer(binding, buffer, 0, VK_WHOLE_SIZE);
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（u32，binding：整数）；（crate::ffi::vulkan::VkDescriptorImageInfo，image：值）；（DescriptorKind，kind：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`descriptor::writeImage(self, binding, image, kind)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeImage(&self, binding: u32, image: crate::ffi::vulkan::VkDescriptorImageInfo, kind: DescriptorKind) {
    let write = VkWriteDescriptorSet {
      sType: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
      pNext: ptr::null(),
      dstSet: self.handle,
      dstBinding: binding,
      dstArrayElement: 0,
      descriptorCount: 1,
      descriptorType: kind.vkType(),
      pImageInfo: (&image as *const crate::ffi::vulkan::VkDescriptorImageInfo).cast(),
      pBufferInfo: ptr::null(),
      pTexelBufferView: ptr::null(),
    };
    // SAFETY: `write` 与 `image` 活到调用结束（64 / 24 字节有断言）；镜像/拷贝计数为 0。
    unsafe { (self.fns.updateDescriptorSets)(self.device, 1, &write, 0, ptr::null()) };
  }
}

#[cfg(test)]
#[path = "../tests_src/descriptor__tests.rs"]
mod tests;
