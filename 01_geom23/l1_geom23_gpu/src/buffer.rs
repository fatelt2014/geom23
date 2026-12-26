// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：顶点、索引、常量与存储缓冲。
//! 参数和返回：BufferUsage 枚举；BufferDesc{size, usage, memory, label}；Buffer 的映射与写入。
//! 一般用法：静态数据建一次，每帧变化的走映射写。
//! 用在案例：3D 案例 的网格与相机常量

// 落地状态（M2）：描述类型与校验之上，`Buffer::create` / `write` / `read` / `destroy`
// 已接真实 `vkCreateBuffer` → `vkAllocateMemory` → `vkBindBufferMemory` → `vkMapMemory`。
// 选类型走 `vkGetPhysicalDeviceMemoryProperties`（`Device` 建设备时查一次），
// 非 `HOST_COHERENT` 的内存在 `write` 后 flush、`read` 前 invalidate。
//
// 仍未做：一块 `VkDeviceMemory` 切给多个缓冲（子分配，`allocator` 的块账本还没挂上来），
// 现在是**一个缓冲一次分配**——冒烟够用，批量资源会撞 `maxMemoryAllocationCount`（常见 4096）。

use core::fmt;
use core::ptr;

use crate::mem::{Pod, byteLen};

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
  VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT, VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
  VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE, VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_SUCCESS, VK_WHOLE_SIZE, VkBuffer,
  VkBufferCreateInfo, VkDevice, VkDeviceMemory, VkMappedMemoryRange, VkMemoryAllocateInfo, VkMemoryRequirements,
  VkPhysicalDeviceMemoryProperties,
};

/// 缓冲用途。**可组合**（一个缓冲常常既是 `TRANSFER_DST` 又是 `VERTEX`），
/// 所以用位集而不是计划里的单一枚举。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferUsage(u32);

impl BufferUsage {
  pub const VERTEX: Self = Self(1 << 0);
  pub const INDEX: Self = Self(1 << 1);
  pub const UNIFORM: Self = Self(1 << 2);
  pub const STORAGE: Self = Self(1 << 3);
  pub const INDIRECT: Self = Self(1 << 4);
  pub const TRANSFER_SRC: Self = Self(1 << 5);
  pub const TRANSFER_DST: Self = Self(1 << 6);

  // - 作用：empty
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`buffer::empty()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn empty() -> Self {
    Self(0)
  }

  // - 作用：union
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`buffer::union(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn union(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }

  // - 作用：contains
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::contains(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn contains(self, other: Self) -> bool {
    self.0 & other.0 == other.0
  }

  // - 作用：is_empty
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::is_empty(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub const fn is_empty(self) -> bool {
    self.0 == 0
  }
}

/// 内存驻留方式。决定选哪种显存类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryUsage {
  /// 只在 GPU 上用（`DEVICE_LOCAL`）：顶点、索引、纹理。
  GpuOnly,
  /// CPU 每帧写、GPU 每帧读（`HOST_VISIBLE | HOST_COHERENT`）：UBO、动态顶点。
  CpuToGpu,
  /// GPU 写、CPU 偶尔读回（回读用）：截图、查询结果。
  GpuToCpu,
}

impl MemoryUsage {
  // - 作用：是否可以从 CPU 写入
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::cpuWritable(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn cpuWritable(self) -> bool {
    matches!(self, Self::CpuToGpu | Self::GpuToCpu)
  }

  // - 作用：是否需要每帧刷新/无效
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::needsFlush(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn needsFlush(self) -> bool {
    matches!(self, Self::CpuToGpu | Self::GpuToCpu)
  }
}

/// 创建缓冲的描述。
#[derive(Clone, Copy, Debug)]
pub struct BufferDesc {
  pub size: u64,
  pub usage: BufferUsage,
  pub memory: MemoryUsage,
  pub label: Option<&'static str>,
}

impl BufferDesc {
  // - 作用：new
  // - 参数：（u64，size：整数）；（BufferUsage，usage：值）；（MemoryUsage，memory：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`buffer::new(size, usage, memory)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(size: u64, usage: BufferUsage, memory: MemoryUsage) -> Self {
    Self {
      size,
      usage,
      memory,
      label: None,
    }
  }

  pub fn withLabel(mut self, label: &'static str) -> Self {
    self.label = Some(label);
    self
  }

  // - 作用：校验参数自洽
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), BufferError>，结果结果）
  // - 常见使用方法：`buffer::validate(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn validate(&self) -> Result<(), BufferError> {
    if self.size == 0 {
      return Err(BufferError::Empty);
    }
    if self.usage.is_empty() {
      return Err(BufferError::NoUsage);
    }
    Ok(())
  }

  // - 作用：作为顶点缓冲时需要 4
  // - 参数：（&self，self：借用）；（BufferUsage，usage：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::isValidSizeFor(self, usage)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn isValidSizeFor(&self, usage: BufferUsage) -> bool {
    if usage.contains(BufferUsage::INDEX) {
      self.size.is_multiple_of(2)
    } else {
      true
    }
  }
}

/// 缓冲参数错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferError {
  Empty,
  NoUsage,
}

impl BufferError {
  // - 作用：一句静态文案
  // - 参数：（self，self：值）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`buffer::text(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn text(self) -> &'static str {
    match self {
      Self::Empty => "缓冲大小不能为 0",
      Self::NoUsage => "必须至少指定一种用途",
    }
  }
}

impl fmt::Display for BufferError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.text())
  }
}

impl std::error::Error for BufferError {}

/// 一次写入的偏移与长度（`write` 的真实参数，见模块文档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteRange {
  pub offset: u64,
  pub len: u64,
}

impl WriteRange {
  // - 作用：校验写入是否落在缓冲
  // - 参数：（&self，self：借用）；（u64，bufferSize：整数）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::fits(self, bufferSize)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fits(&self, bufferSize: u64) -> bool {
    self.len > 0
      && self
        .offset
        .checked_add(self.len)
        .map(|end| end <= bufferSize)
        .unwrap_or(false)
  }

  // - 作用：写入是否满足动态 UBO 偏
  // - 参数：（&self，self：借用）；（u64，alignment：整数）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::aligned(self, alignment)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn aligned(&self, alignment: u64) -> bool {
    alignment == 0 || self.offset.is_multiple_of(alignment)
  }
}

/// 用途位 → Vulkan 位集（`BufferUsage` 的私有翻译，模块外不暴露）。
///
/// 一一对应，不做「顺便加 TRANSFER_DST」这种贴心：用途位决定驱动怎么排布内存与是否允许
/// 后续绑定；替调用方多要一位，换来的是「这个缓冲为什么不能绑成 uniform」查不出来。
fn usageBits(usage: BufferUsage) -> u32 {
  use crate::ffi::vulkan::{
    VK_BUFFER_USAGE_INDEX_BUFFER_BIT, VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT,
    VK_BUFFER_USAGE_TRANSFER_DST_BIT, VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT,
    VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
  };

  let mut bits = 0;
  if usage.contains(BufferUsage::VERTEX) {
    bits |= VK_BUFFER_USAGE_VERTEX_BUFFER_BIT;
  }
  if usage.contains(BufferUsage::INDEX) {
    bits |= VK_BUFFER_USAGE_INDEX_BUFFER_BIT;
  }
  if usage.contains(BufferUsage::UNIFORM) {
    bits |= VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT;
  }
  if usage.contains(BufferUsage::STORAGE) {
    bits |= VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
  }
  if usage.contains(BufferUsage::INDIRECT) {
    bits |= VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT;
  }
  if usage.contains(BufferUsage::TRANSFER_SRC) {
    bits |= VK_BUFFER_USAGE_TRANSFER_SRC_BIT;
  }
  if usage.contains(BufferUsage::TRANSFER_DST) {
    bits |= VK_BUFFER_USAGE_TRANSFER_DST_BIT;
  }
  bits
}

/// 驻留方式 → 必须满足的内存属性位。
///
/// `GpuToCpu` 要 `HOST_CACHED` **只作为优选**（见 [`find_memory_type`]）：不可缓存但可读
/// 的回读内存在集显上很常见，硬要求它会让「读回」在核显上直接不可用。
fn requiredFlags(memory: MemoryUsage) -> u32 {
  match memory {
    MemoryUsage::GpuOnly => VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
    MemoryUsage::CpuToGpu => VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    MemoryUsage::GpuToCpu => VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
  }
}

/// 从内存类型表里挑一个类型号：**驱动允许的位（`bits`）与需要的属性位求交**。
///
/// 第一轮先找「带 `HOST_CACHED`」的（回读更快），找不到再退到只要必需位的。
/// 一个都没有就返回 `None`——调用方必须报错，不许去试第 0 个类型。
fn findMemoryType(bits: u32, required: u32, props: &VkPhysicalDeviceMemoryProperties) -> Option<u32> {
  let usable = |index: usize, ty: &crate::ffi::vulkan::VkMemoryType| {
    bits & (1 << index) != 0 && ty.propertyFlags & required == required
  };

  // 优选：回读缓冲尽量落在可缓存内存上。
  let preferCached = required & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT != 0;
  if preferCached {
    for (index, ty) in props.types().iter().enumerate() {
      if usable(index, ty) && ty.propertyFlags & VK_MEMORY_PROPERTY_HOST_CACHED_BIT != 0 {
        return Some(index as u32);
      }
    }
  }

  for (index, ty) in props.types().iter().enumerate() {
    if usable(index, ty) {
      return Some(index as u32);
    }
  }
  None
}

/// 一块显存上的缓冲（顶点 / 索引 / UBO / SSBO / 间接参数 / 回读）。
///
/// 是什么：`VkBuffer` + 它独占的 `VkDeviceMemory` + 可选持久映射，三件一起才是一个可用缓冲。
/// 参数：由 [`Buffer::create`] 建；不要直接构造。
/// 返回：无（对象）。
/// 用在哪：`command` 的绑定与拷贝、`descriptor` 的 buffer info、案例里的上传/回读。
///
/// 生命周期：**没有 `Drop`**，显式 [`Buffer::destroy`]，与 `Device` 同口径——
/// 销毁顺序必须在调用方手里，否则「设备先没了，缓冲还活着」是未定义行为。
pub struct Buffer {
  handle: VkBuffer,
  memory: VkDeviceMemory,
  device: VkDevice,
  fns: DeviceFns,
  /// 逻辑大小（调用方要的字节数）；真实分配大小可能更大（对齐后），单独存。
  size: u64,
  allocationSize: u64,
  /// 持久映射的基址；`GpuOnly` 恒 null。
  mapped: *mut u8,
  /// 非 `HOST_COHERENT` 时要手动 flush / invalidate。
  needsFlush: bool,
  /// 实际选中的内存类型号（诊断/选型策略核对用）。
  memoryTypeIndex: u32,
  /// 选中类型的属性位（诊断/选型策略核对用）。
  memoryFlags: u32,
  /// 选中内存是否带 `HOST_COHERENT`（诊断用；`needsFlush` 是它在可写缓冲上的反义）。
  hostCoherent: bool,
  usage: BufferUsage,
  memoryUsage: MemoryUsage,
  label: Option<&'static str>,
}

impl Buffer {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（BufferDesc，desc：值）
  // - 返回：（Result<Buffer, GpuError>，结果结果）
  // - 常见使用方法：`buffer::create(device, desc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, desc: BufferDesc) -> Result<Buffer, GpuError> {
    desc.validate().map_err(|err| GpuError::Unsupported(err.text()))?;

    let fns = device.fns();
    let raw = device.raw();

    let createInfo = VkBufferCreateInfo {
      sType: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      size: desc.size,
      usage: usageBits(desc.usage),
      // EXCLUSIVE：本仓还没有跨队列共享的资源，CONCURRENT 只会让驱动白加内部同步。
      sharingMode: 0,
      queueFamilyIndexCount: 0,
      pQueueFamilyIndices: ptr::null(),
    };
    let mut handle = VkBuffer::NULL;
    // SAFETY: `raw` 是本设备句柄；`create_info` 是本栈上的完整结构体（56 字节有断言）；
    // 分配器传 null（默认）；`handle` 是合法出参。
    let code = unsafe { (fns.createBuffer)(raw, &createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateBuffer 报成功但句柄为空"));
    }

    let mut requirements = VkMemoryRequirements::default();
    // SAFETY: `handle` 刚建出来且非空；`requirements` 是 24 字节的合法出参。
    unsafe { (fns.getBufferMemoryRequirements)(raw, handle, &mut requirements) };

    let props = device.memoryProperties();
    let typeIndex = match findMemoryType(requirements.memoryTypeBits, requiredFlags(desc.memory), props) {
      Some(index) => index,
      None => {
        // SAFETY: 同上，`handle` 有效且尚未绑定任何内存。
        unsafe { (fns.destroyBuffer)(raw, handle, ptr::null()) };
        return Err(GpuError::Unsupported(
          "没有满足要求的内存类型（GpuOnly 要 DEVICE_LOCAL，回读要 HOST_VISIBLE）",
        ));
      }
    };

    let allocInfo = VkMemoryAllocateInfo {
      sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
      pNext: ptr::null(),
      allocationSize: requirements.size,
      memoryTypeIndex: typeIndex,
    };
    let mut memory = VkDeviceMemory::NULL;
    // SAFETY: `alloc_info` 是本栈上的完整结构体（32 字节有断言）；`memory` 是合法出参。
    let code = unsafe { (fns.allocateMemory)(raw, &allocInfo, ptr::null(), &mut memory) };
    if code != VK_SUCCESS {
      // SAFETY: `handle` 有效且未绑定内存，销毁它是唯一正确的收尾。
      unsafe { (fns.destroyBuffer)(raw, handle, ptr::null()) };
      return Err(GpuError::Vk(code));
    }
    if memory.is_null() {
      // SAFETY: 同上。
      unsafe { (fns.destroyBuffer)(raw, handle, ptr::null()) };
      return Err(GpuError::Unsupported("vkAllocateMemory 报成功但句柄为空"));
    }

    // SAFETY: `memory` 非空且大小 ≥ `requirements.size`；偏移 0 是驱动要求的对齐起点。
    let code = unsafe { (fns.bindBufferMemory)(raw, handle, memory, 0) };
    if code != VK_SUCCESS {
      // SAFETY: 绑定失败时缓冲与内存都还是独立的，两个都要回收。
      unsafe {
        (fns.freeMemory)(raw, memory, ptr::null());
        (fns.destroyBuffer)(raw, handle, ptr::null());
      }
      return Err(GpuError::Vk(code));
    }

    // 持久映射：能 CPU 写的用法一次映射到销毁，避免每帧 map/unmap（那会走内核态）。
    let mut mapped: *mut u8 = ptr::null_mut();
    let mut needsFlush = false;
    let memoryFlags = props
      .types()
      .get(typeIndex as usize)
      .map(|ty| ty.propertyFlags)
      .unwrap_or(0);
    let hostCoherent = memoryFlags & VK_MEMORY_PROPERTY_HOST_COHERENT_BIT != 0;
    if desc.memory.cpuWritable() {
      let mut rawPtr: *mut core::ffi::c_void = ptr::null_mut();
      // SAFETY: `memory` 已绑定；`VK_WHOLE_SIZE` 表示整段；`raw_ptr` 是合法出参。
      let code = unsafe { (fns.mapMemory)(raw, memory, 0, VK_WHOLE_SIZE, 0, &mut rawPtr) };
      if code != VK_SUCCESS || rawPtr.is_null() {
        // SAFETY: 映射失败，内存与缓冲仍在，回收后返回。
        unsafe {
          (fns.freeMemory)(raw, memory, ptr::null());
          (fns.destroyBuffer)(raw, handle, ptr::null());
        }
        return Err(GpuError::Vk(code));
      }
      mapped = rawPtr.cast::<u8>();
      needsFlush = !hostCoherent;
    }

    Ok(Self {
      handle,
      memory,
      device: raw,
      fns: *fns,
      size: desc.size,
      allocationSize: requirements.size,
      mapped,
      needsFlush,
      memoryTypeIndex: typeIndex,
      memoryFlags,
      hostCoherent,
      usage: desc.usage,
      memoryUsage: desc.memory,
      label: desc.label,
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::size(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn size(&self) -> u64 {
    self.size
  }

  // - 作用：真实分配大小
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::allocationSize(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn allocationSize(&self) -> u64 {
    self.allocationSize
  }

  // - 作用：用途位集
  // - 参数：（&self，self：借用）
  // - 返回：（BufferUsage，值结果）
  // - 常见使用方法：`buffer::usage(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn usage(&self) -> BufferUsage {
    self.usage
  }

  // - 作用：驻留方式
  // - 参数：（&self，self：借用）
  // - 返回：（MemoryUsage，值结果）
  // - 常见使用方法：`buffer::memoryUsage(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn memoryUsage(&self) -> MemoryUsage {
    self.memoryUsage
  }

  pub(crate) fn memoryTypeIndex(&self) -> u32 {
    self.memoryTypeIndex
  }

  pub(crate) fn memoryPropertyFlags(&self) -> u32 {
    self.memoryFlags
  }

  pub(crate) fn isHostCoherent(&self) -> bool {
    self.hostCoherent
  }

  // - 作用：标签
  // - 参数：（&self，self：借用）
  // - 返回：（Option<&'static str>，可选值结果）
  // - 常见使用方法：`buffer::label(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn label(&self) -> Option<&'static str> {
    self.label
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkBuffer，值结果）
  // - 常见使用方法：`buffer::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkBuffer {
    self.handle
  }

  // - 作用：是否已持久映射
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`buffer::isMapped(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn isMapped(&self) -> bool {
    !self.mapped.is_null()
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（u64，offset：整数）；（&[T]，data：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`buffer::write(self, offset, data)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn write<T: Pod>(&mut self, offset: u64, data: &[T]) -> Result<(), GpuError> {
    if self.mapped.is_null() {
      return Err(GpuError::Unsupported("这块缓冲不是 CPU 可写的（GpuOnly 没有映射）"));
    }
    let len = byteLen::<T>(data.len()) as u64;
    let range = WriteRange { offset, len };
    if !range.fits(self.size) {
      return Err(GpuError::Unsupported("写入越界（offset + len > size）"));
    }
    if len == 0 {
      return Ok(());
    }
    // SAFETY: `fits` 已保证 `[offset, offset+len)` 落在映射区间内；源切片 `data` 长
    // `len` 字节且不与映射区重叠（映射区在显存，`data` 在栈/堆上）。
    unsafe {
      ptr::copy_nonoverlapping(
        data.as_ptr().cast::<u8>(),
        self.mapped.add(offset as usize),
        len as usize,
      );
    }
    if self.needsFlush {
      self.flush(offset, len)?;
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（u64，offset：整数）；（&mut [T]，out：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`buffer::read(self, offset, out)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn read<T: Pod>(&self, offset: u64, out: &mut [T]) -> Result<(), GpuError> {
    if self.mapped.is_null() {
      return Err(GpuError::Unsupported("这块缓冲不是 CPU 可读的（GpuOnly 没有映射）"));
    }
    let len = byteLen::<T>(out.len()) as u64;
    let range = WriteRange { offset, len };
    if !range.fits(self.size) {
      return Err(GpuError::Unsupported("读取越界（offset + len > size）"));
    }
    if len == 0 {
      return Ok(());
    }
    if self.needsFlush {
      self.invalidate(offset, len)?;
    }
    // SAFETY: 同 `write`，区间已校验；目标切片独占且长度匹配。
    unsafe {
      ptr::copy_nonoverlapping(
        self.mapped.add(offset as usize),
        out.as_mut_ptr().cast::<u8>(),
        len as usize,
      );
    }
    Ok(())
  }

  /// flush 一段映射区间（`vkFlushMappedMemoryRanges`，`[offset, offset+len)`）。
  fn flush(&self, offset: u64, len: u64) -> Result<(), GpuError> {
    let range = VkMappedMemoryRange {
      sType: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
      pNext: ptr::null(),
      memory: self.memory,
      offset,
      size: len,
    };
    // SAFETY: `memory` 已映射；`range` 是本栈上的完整结构体（40 字节有断言）。
    let code = unsafe { (self.fns.flushMappedMemoryRanges)(self.device, 1, &range) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  /// invalidate 一段映射区间（读之前调）。
  fn invalidate(&self, offset: u64, len: u64) -> Result<(), GpuError> {
    let range = VkMappedMemoryRange {
      sType: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
      pNext: ptr::null(),
      memory: self.memory,
      offset,
      size: len,
    };
    // SAFETY: 同 `flush`。
    let code = unsafe { (self.fns.invalidateMappedMemoryRanges)(self.device, 1, &range) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`buffer::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    if !self.mapped.is_null() {
      // SAFETY: `mapped` 非空说明这块内存是映射状态、且属于本设备。
      unsafe { (self.fns.unmapMemory)(self.device, self.memory) };
    }
    // SAFETY: 句柄由本设备创建、非空、且未被销毁过（`self` 按值，只能走一次）。
    unsafe {
      (self.fns.destroyBuffer)(self.device, self.handle, ptr::null());
      (self.fns.freeMemory)(self.device, self.memory, ptr::null());
    }
  }
}

// ===================== 跨缓冲子分配：BufferArena =====================
//
// 「一块大缓冲切成多段，各段当一个独立缓冲用」——这就是 Vulkan 里最省分配次数的做法。
// 边界要说清：这里切的是**一个 `VkBuffer`**（一次 `vkAllocateMemory`），
// 不是「一块 `VkDeviceMemory` 切给多个 `VkBuffer`」。后者要拼 `VkBindBufferMemory`
// 的别名与对齐规则，本仓还没到那一步；前者已经能消掉「每张小表一次分配」的
// `maxMemoryAllocationCount`（常见 4096）风险。
//
// 区间账本用 `allocator::Allocator`（纯 CPU，不碰驱动）：
// 它已经做了首次适配、对齐、合并回收，这里只负责「把区间映射到那块真实缓冲上」。

/// 一块大缓冲里切出来的一段。
///
/// 只带区间不带缓冲句柄：段本身没有所有权，缓冲由 [`BufferArena`] 持有。
/// 这样「段比缓冲活得久」这种情况在类型上就写不出来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArenaSlice(crate::allocator::Allocation);

impl ArenaSlice {
  // - 作用：段在那块大缓冲里的字
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::offset(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn offset(&self) -> u64 {
    self.0.offset
  }

  // - 作用：段的字节长度
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::size(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn size(&self) -> u64 {
    self.0.size
  }

  // - 作用：偏移区间
  // - 参数：（&self，self：借用）
  // - 返回：（core::ops::Range<u64>，值结果）
  // - 常见使用方法：`buffer::range(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn range(&self) -> core::ops::Range<u64> {
    self.0.range()
  }
}

/// 一块真实缓冲 + 一个区间分配器：把「多次小分配」压成「一次大分配」。
///
/// 用法：
/// 1. `BufferArena::new(device, 容量, 用途, 内存方式)`；
/// 2. `alloc(大小, 对齐)` 拿 `ArenaSlice`，用 `arena.write(slice, data)` 灌数据；
/// 3. 绑定时用 `arena.handle()` + `slice.offset()`；
/// 4. 不用了 `free(slice)` 还回去（区间会与相邻空闲块合并）。
///
/// 注意：`write` 要求这块缓冲的内存是 CPU 可写的（`CpuToGpu` / `GpuToCpu`）。
/// `GpuOnly` 的段只能靠 `vkCmdCopyBuffer` 灌，`write` 会返回错。
pub struct BufferArena {
  buffer: Buffer,
  allocator: crate::allocator::Allocator,
  capacity: u64,
}

impl BufferArena {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（u64，capacity：整数）；（BufferUsage，usage：值）；（MemoryUsage，memory：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`buffer::new(device, capacity, usage, memory)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(device: &Device, capacity: u64, usage: BufferUsage, memory: MemoryUsage) -> Result<Self, GpuError> {
    let capacity = capacity.max(256);
    let buffer = Buffer::create(
      device,
      BufferDesc::new(capacity, usage, memory).withLabel("buffer.arena"),
    )?;
    // 单块账本：块大小 = 容量，块数上限 1，所以「切超了」会直接失败而不是偷偷多开一块。
    // retire 帧数设 0：arena 的段由调用方显式 `free`，不跟帧号走。
    let mut allocator = crate::allocator::Allocator::withConfig(capacity, 1);
    allocator.setRetireFrames(0);
    Ok(Self {
      buffer,
      allocator,
      capacity,
    })
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（u64，size：整数）；（u64，alignment：整数）
  // - 返回：（Option<ArenaSlice>，可选值结果）
  // - 常见使用方法：`buffer::alloc(self, size, alignment)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn alloc(&mut self, size: u64, alignment: u64) -> Option<ArenaSlice> {
    if size == 0 || alignment == 0 || !alignment.is_power_of_two() {
      return None;
    }
    // 先挡一次越界：分配器开块时按容量建，请求超容量会失败在它那里，
    // 但错误信息（TooManyBlocks）不如这里直白。
    if size > self.remaining() {
      return None;
    }
    let desc = crate::allocator::AllocDesc::new(size, alignment, self.buffer.memoryUsage());
    self.allocator.alloc(desc).ok().map(ArenaSlice)
  }

  /// 归还一段（区间会与相邻空闲块合并）。
  // deepseek发现问题-20161215：问题 23（块号稳定前提：arena 缓存的 Allocation 不会因回收错位）
  // 理由：本 arena 只有一个块（max_blocks=1）且 retire_frames=0，块槽仅在「最后一个存活段
  // free 且无延迟项」时才置空；只要调用方还持有未归还的 `ArenaSlice`，该槽恒为 Some、块号
  // 不变，因此存活段不会拿到失效块号。前提是 alloc/free 一一配对、free 之后不再使用该段
  // （free 后再用属于调用方 use-after-free；重复 free 会被代际校验拒绝，不会误释放到新段）。
  // 另外块回收只清 CPU 区间账本，不销毁真实 `VkBuffer`；物理缓冲仍由 `BufferArena::destroy`
  // 按其自身生命周期释放，二者不耦合。
  // - 作用：释放
  // - 参数：（&mut self，入参）；（ArenaSlice，slice：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`BufferArena::free(slice)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn free(&mut self, slice: ArenaSlice) {
    // 失败只可能是「这段不是本 arena 发的」——那是调用方 bug，不该 panic 在渲染线程上。
    let _ = self.allocator.free(slice.0);
  }

  // - 作用：把数据写进某一段
  // - 参数：（&mut self，self：借用）；（ArenaSlice，slice：值）；（&[T]，data：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`buffer::write(self, slice, data)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn write<T: Pod>(&mut self, slice: ArenaSlice, data: &[T]) -> Result<(), GpuError> {
    if byteLen::<T>(data.len()) as u64 > slice.size() {
      return Err(GpuError::Unsupported("写入字节数超过这一段 arena 的长度"));
    }
    self.buffer.write(slice.offset(), data)
  }

  // - 作用：写某一段内部的一个子
  // - 参数：（&mut self，self：借用）；（ArenaSlice，slice：值）；（u64，offsetInSlice：整数）；（&[T]，data：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`buffer::writeAt(self, slice, offsetInSlice, data)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeAt<T: Pod>(&mut self, slice: ArenaSlice, offsetInSlice: u64, data: &[T]) -> Result<(), GpuError> {
    let bytes = byteLen::<T>(data.len()) as u64;
    let end = offsetInSlice
      .checked_add(bytes)
      .ok_or_else(|| GpuError::Unsupported("子区间写入偏移溢出"))?;
    if end > slice.size() {
      return Err(GpuError::Unsupported(
        "子区间写入越过 arena 段尾（块长度变化时应整份重灌）",
      ));
    }
    self.buffer.write(slice.offset() + offsetInSlice, data)
  }

  // - 作用：那块真实缓冲的句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkBuffer，值结果）
  // - 常见使用方法：`buffer::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkBuffer {
    self.buffer.handle()
  }

  // - 作用：底层缓冲
  // - 参数：（&self，self：借用）
  // - 返回：（&Buffer，借用结果）
  // - 常见使用方法：`buffer::buffer(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn buffer(&self) -> &Buffer {
    &self.buffer
  }

  // - 作用：总容量
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::capacity(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn capacity(&self) -> u64 {
    self.capacity
  }

  // - 作用：已切出去的字节数
  // - 参数：（&self，入参）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`BufferArena::used()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn used(&self) -> u64 {
    // deepseek发现问题-20161215：问题 23（allocator.allocated 改名 live，同步调用点）
    self.allocator.live()
  }

  // - 作用：还能切多少字节
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`buffer::remaining(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn remaining(&self) -> u64 {
    self.capacity.saturating_sub(self.used())
  }

  // - 作用：销毁底层缓冲与它的显
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`buffer::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    self.buffer.destroy();
  }
}

#[cfg(test)]
#[path = "../tests_src/buffer__arena_tests.rs"]
mod arena_tests;

#[cfg(test)]
#[path = "../tests_src/buffer__tests.rs"]
mod tests;
