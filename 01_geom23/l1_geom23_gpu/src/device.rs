// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：逻辑设备与队列。
//! 参数和返回：Device 的创建、队列获取与销毁。
//! 一般用法：GPU 通路里「设备就绪」的终点，之后才能建缓冲与纹理。
//! 用在案例：3D 案例 的启动阶段

use std::ptr;

use crate::GpuError;
use crate::ffi::vulkan::{
  DeviceFns, VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_SUCCESS, VkDevice,
  VkDeviceCreateInfo, VkDeviceQueueCreateInfo, VkInstance, VkPhysicalDevice, VkPhysicalDeviceMemoryProperties, VkQueue,
  VkQueueFamilyProperties, VulkanFns,
};

/// 一个队列。
#[derive(Clone, Copy, Debug)]
pub struct Queue {
  handle: VkQueue,
  family: u32,
}

impl Queue {
  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkQueue，值结果）
  // - 常见使用方法：`device::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkQueue {
    self.handle
  }

  // - 作用：队列族号
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`device::family(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn family(&self) -> u32 {
    self.family
  }
}

/// 逻辑设备。
pub struct Device {
  handle: VkDevice,
  queue: Queue,
  graphicsFamily: u32,
  /// 图形队列族是否也带 `COMPUTE_BIT`。`false` = 本设备**不能** `vkCmdDispatch`：
  /// 本仓只有一个队列，另开一个纯计算族的队列要连带改屏障里的族号，属于下一批。
  computeFamily: Option<u32>,
  /// 设备是否开着硬件光追三条扩展（建库时问过驱动的事实，不是「能跑」）。
  rayTracing: bool,
  /// 建库时查一次的内存类型表与堆表（`vkGetPhysicalDeviceMemoryProperties`）。
  /// 存下来是因为缓冲创建每次都要选类型，而每次问驱动是白跑一趟。
  memory: VkPhysicalDeviceMemoryProperties,
  fns: VulkanFns,
  /// M3 的设备级入口（清屏/提交/呈现），建设备时一次取齐。
  deviceFns: DeviceFns,
}

impl Device {
  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&Queue，借用结果）
  // - 常见使用方法：`device::queue(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn queue(&self) -> &Queue {
    &self.queue
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`device::graphicsFamily(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn graphicsFamily(&self) -> u32 {
    self.graphicsFamily
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（VkDevice，值结果）
  // - 常见使用方法：`device::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkDevice {
    self.handle
  }

  // - 作用：设备级入口表
  // - 参数：（&self，self：借用）
  // - 返回：（&DeviceFns，借用结果）
  // - 常见使用方法：`device::fns(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn fns(&self) -> &DeviceFns {
    &self.deviceFns
  }

  // - 作用：设备句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkDevice，值结果）
  // - 常见使用方法：`device::raw(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn raw(&self) -> VkDevice {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`device::supportsCompute(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsCompute(&self) -> bool {
    self.computeFamily.is_some()
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`device::rayTracing(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn rayTracing(&self) -> bool {
    self.rayTracing
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Option<u32>，可选值结果）
  // - 常见使用方法：`device::computeFamily(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn computeFamily(&self) -> Option<u32> {
    self.computeFamily
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&VkPhysicalDeviceMemoryProperties，借用结果）
  // - 常见使用方法：`device::memoryProperties(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn memoryProperties(&self) -> &VkPhysicalDeviceMemoryProperties {
    &self.memory
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Device::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本设备创建且非空；`pAllocator` 为 null（默认分配器）。
    unsafe { (self.fns.destroyDevice)(self.handle, ptr::null()) };
  }
}

pub(crate) fn create(adapter: VkPhysicalDevice, instance: VkInstance, fns: &VulkanFns) -> Result<Device, GpuError> {
  let mut familyCount: u32 = 0;
  // SAFETY: `adapter` 由枚举产出且有效；第三参为 null = 只问数量。
  unsafe { (fns.getQueueFamilyProperties)(adapter, &mut familyCount, ptr::null_mut()) };
  if familyCount == 0 {
    return Err(GpuError::Unsupported("物理设备没有队列族（驱动异常）"));
  }

  let mut families = vec![VkQueueFamilyProperties::default(); familyCount as usize];
  // SAFETY: 缓冲区长度等于刚问到的族数，驱动最多写这么多。
  unsafe {
    (fns.getQueueFamilyProperties)(adapter, &mut familyCount, families.as_mut_ptr());
  }
  families.truncate((familyCount as usize).min(families.len()));

  // 设备扩展：`VK_KHR_swapchain` 是出图（P3）的硬前提，建设备时就一起开。
  // 桌面 Vulkan 驱动全都支持它；万一没有，`vkCreateDevice` 会返回 -7，如实上报。
  //
  // 硬件光追三条扩展**先问驱动再请求**：驱动没有就不请求（否则 `vkCreateDevice` 直接 -7，
  // 把整台设备陪葬）；有就开——开了之后能力位仍由 `Caps::supports_ray_query` 如实为假，
  // 因为 BLAS/TLAS（`accel.rs`）还没接通。
  let available = crate::adapter::extensionsOf(adapter, fns).unwrap_or_default();
  let rayTracing = crate::ffi::vulkan::RAY_TRACING_EXTENSIONS
    .iter()
    .all(|name| available.iter().any(|item| item == name));
  let mut deviceExtensions: Vec<&str> = vec![crate::ffi::vulkan::VK_KHR_SWAPCHAIN_EXTENSION_NAME];
  if rayTracing {
    deviceExtensions.extend(crate::ffi::vulkan::RAY_TRACING_EXTENSIONS);
  }
  let mut deviceExtensionNames: Vec<std::ffi::CString> = Vec::with_capacity(deviceExtensions.len());
  for name in deviceExtensions {
    deviceExtensionNames.push(std::ffi::CString::new(name).map_err(|_| GpuError::Unsupported("扩展名含 NUL 字节"))?);
  }
  let deviceExtensionPtrs: Vec<*const std::ffi::c_char> =
    deviceExtensionNames.iter().map(|name| name.as_ptr()).collect();

  let graphicsFamily =
    pickGraphicsFamily(&families).ok_or(GpuError::Unsupported("物理设备没有图形队列族（纯计算设备）"))?;

  // 设备级入口（清屏/提交/呈现）经实例的 `vkGetInstanceProcAddr` 取；取不到就没法出图。
  let deviceFns = DeviceFns::load(instance, fns.getInstanceProcAddr).map_err(|missing| {
    GpuError::Unsupported(match missing {
      "vkCreateSwapchainKHR" => "驱动没有导出 vkCreateSwapchainKHR（VK_KHR_swapchain 不可用）",
      _ => "设备级扩展入口缺失",
    })
  })?;

  // 队列优先级：唯一队列，1.0 表示「不参与竞争」。
  let priorities = [1.0f32];
  let queueInfo = VkDeviceQueueCreateInfo {
    sType: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
    pNext: ptr::null(),
    flags: 0,
    queueFamilyIndex: graphicsFamily,
    queueCount: 1,
    pQueuePriorities: priorities.as_ptr(),
  };
  let createInfo = VkDeviceCreateInfo {
    sType: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
    pNext: ptr::null(),
    flags: 0,
    queueCreateInfoCount: 1,
    pQueueCreateInfos: &queueInfo,
    enabledLayerCount: 0,
    ppEnabledLayerNames: ptr::null(),
    enabledExtensionCount: deviceExtensionPtrs.len() as u32,
    ppEnabledExtensionNames: if deviceExtensionPtrs.is_empty() {
      ptr::null()
    } else {
      deviceExtensionPtrs.as_ptr()
    },
    // 不要任何可选特性：本轮只建队列，不碰管线。
    pEnabledFeatures: ptr::null(),
  };

  let mut handle = VkDevice::NULL;
  // SAFETY: `queue_info` / `create_info` / `priorities` / `device_extension_ptrs` 都是本栈上的值，
  // 后者内部指针指向 `device_extension_names` 的 CString，同样活到调用结束；
  // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；其余可选指针为 null。
  let code = unsafe { (fns.createDevice)(adapter, &createInfo, ptr::null(), &mut handle) };
  if code != VK_SUCCESS {
    return Err(GpuError::Vk(code));
  }
  if handle.is_null() {
    return Err(GpuError::Unsupported("vkCreateDevice 报成功但句柄为空"));
  }

  let mut queue = VkQueue::NULL;
  // SAFETY: `handle` 非空且刚建好；队列索引 0 在 `queue_count = 1` 范围内。
  unsafe { (fns.getDeviceQueue)(handle, graphicsFamily, 0, &mut queue) };
  if queue.is_null() {
    // 设备已经建出来了，失败要自己收尾，不能把半成品留给调用方。
    // SAFETY: 同上，句柄有效。
    unsafe { (fns.destroyDevice)(handle, ptr::null()) };
    return Err(GpuError::Unsupported("vkGetDeviceQueue 返回空队列"));
  }

  // 内存类型表：缓冲创建时按它选类型（`buffer::Buffer::create`）。查不到就给全零表，
  // 后续选类型必然失败并如实报错——拿一张猜的表去分配，错的是显存归属，不是一行日志。
  let mut memory = VkPhysicalDeviceMemoryProperties::zeroed();
  // SAFETY: `adapter` 由枚举产出且有效；`memory` 是本栈上的完整结构体（520 字节有断言）。
  unsafe { (fns.getPhysicalDeviceMemoryProperties)(adapter, &mut memory) };

  Ok(Device {
    handle,
    queue: Queue {
      handle: queue,
      family: graphicsFamily,
    },
    graphicsFamily,
    computeFamily: computeFamilyOf(&families, graphicsFamily),
    rayTracing,
    memory,
    fns: *fns,
    deviceFns,
  })
}

impl Device {
  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&[crate::ffi::vulkan::VkCommandBuffer]，cmds：借用）；（Option<&crate::sync::Semaphore>，wait：可选值）；（u32，waitStages：整数）；（Option<&crate::sync::Semaphore>，signal：可选值）；（Option<&crate::sync::Fence>，fence：可选值）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`device::submit(self, cmds, wait, waitStages, signal, fence)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn submit( &self, cmds: &[crate::ffi::vulkan::VkCommandBuffer], wait: Option<&crate::sync::Semaphore>, waitStages: u32, signal: Option<&crate::sync::Semaphore>, fence: Option<&crate::sync::Fence>, ) -> Result<(), GpuError> {
    // SDK已补: 删掉 submit 里遗留的 `debug-submit` println（device.rs:215 提交入口）——
    // 以后要读提交参数走探针（`gpu_probe`），库路径里一律不 println。
    let waitHandles: Vec<crate::ffi::vulkan::VkSemaphore> = wait.iter().map(|s| s.handle()).collect();
    let signalHandles: Vec<crate::ffi::vulkan::VkSemaphore> = signal.iter().map(|s| s.handle()).collect();
    // 围栏是**按值**传的句柄（`vkQueueSubmit` 第四参不是指针）；`None` 就是空句柄。
    let fenceHandle = fence.map(|f| f.handle()).unwrap_or(crate::ffi::vulkan::VkFence::NULL);
    let stages = [waitStages];
    let info = crate::ffi::vulkan::VkSubmitInfo {
      sType: crate::ffi::vulkan::VK_STRUCTURE_TYPE_SUBMIT_INFO,
      pNext: ptr::null(),
      waitSemaphoreCount: waitHandles.len() as u32,
      pWaitSemaphores: waitHandles.as_ptr(),
      pWaitDstStageMask: if waitHandles.is_empty() {
        ptr::null()
      } else {
        stages.as_ptr()
      },
      commandBufferCount: cmds.len() as u32,
      pCommandBuffers: cmds.as_ptr(),
      signalSemaphoreCount: signalHandles.len() as u32,
      pSignalSemaphores: signalHandles.as_ptr(),
    };
    // SAFETY: 队列有效；`info` 与它指向的四个数组都活到调用结束；围栏是值句柄（空句柄 = 不挂）。
    let code = unsafe { (self.deviceFns.queueSubmit)(self.queue.handle, cmds.len() as u32, &info, fenceHandle) };
    if code != crate::ffi::vulkan::VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self) -> Result<(，入参）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`Device::waitIdle()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn waitIdle(&self) -> Result<(), GpuError> {
    // SAFETY: 设备句柄有效。
    let code = unsafe { (self.deviceFns.deviceWaitIdle)(self.handle) };
    if code != crate::ffi::vulkan::VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }
}

// - 作用：是什么
// - 参数：（&[VkQueueFamilyProperties]，families：借用）
// - 返回：（Option<u32>，可选值结果）
// - 常见使用方法：`device::pickGraphicsFamily(families)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn pickGraphicsFamily(families: &[VkQueueFamilyProperties]) -> Option<u32> {
  families
    .iter()
    .position(|family| family.hasGraphics() && family.queueCount >= 1)
    .map(|index| index as u32)
}

// - 作用：是什么
// - 参数：（&[VkQueueFamilyProperties]，families：借用）；（u32，graphics：整数）
// - 返回：（Option<u32>，可选值结果）
// - 常见使用方法：`device::computeFamilyOf(families, graphics)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn computeFamilyOf(families: &[VkQueueFamilyProperties], graphics: u32) -> Option<u32> {
  families
    .get(graphics as usize)
    .filter(|family| family.hasCompute() && family.queueCount >= 1)
    .map(|_| graphics)
}

#[cfg(test)]
#[path = "../tests_src/device__tests.rs"]
mod tests;
