// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：物理设备枚举与评分。
//! 参数和返回：Adapter 的枚举、属性读取与 create_device()。
//! 一般用法：有独显时优先独显，其余按能力评分排序。
//! 用在案例：3D 案例 的启动阶段

use std::ptr;

use crate::GpuError;
use crate::ffi::vulkan::{
  VK_INCOMPLETE, VK_PHYSICAL_DEVICE_TYPE_CPU, VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
  VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU, VK_PHYSICAL_DEVICE_TYPE_OTHER, VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU,
  VK_SUCCESS, VkInstance, VkPhysicalDevice, VkPhysicalDevicePropertiesStorage, VulkanFns, splitVersion,
};

/// 设备类别：面板上一眼能读的四种 + 兜底。
///
/// 与 `info::GpuStatic::is_discrete` 的关系：这里是**驱动自己说的**（Vulkan 权威），
/// `info` 那套是注册表推断（Vulkan 之前的兜底）。两者不一致时以这里为准。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
  /// 独显。
  Discrete,
  /// 集显（核显 / 共享内存）。
  Integrated,
  /// 虚拟 GPU（虚拟机、云桌面、RemoteFX）。
  Virtual,
  /// CPU 软件实现（lavapipe / SwiftShader 之类）。
  Cpu,
  /// 驱动报了别的值（或本 crate 没声明的类型）。
  Other,
}

impl DeviceKind {
  // - 作用：是什么
  // - 参数：（i32，deviceType：整数）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`adapter::fromVk(deviceType)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fromVk(deviceType: i32) -> Self {
    match deviceType {
      VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU => Self::Discrete,
      VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU => Self::Integrated,
      VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU => Self::Virtual,
      VK_PHYSICAL_DEVICE_TYPE_CPU => Self::Cpu,
      VK_PHYSICAL_DEVICE_TYPE_OTHER => Self::Other,
      _ => Self::Other,
    }
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`adapter::label(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn label(self) -> &'static str {
    match self {
      Self::Discrete => "独显",
      Self::Integrated => "集显",
      Self::Virtual => "虚拟",
      Self::Cpu => "CPU",
      Self::Other => "其他",
    }
  }
}

/// 一块物理设备的静态信息（枚举时一次读完，之后不再问驱动）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterInfo {
  /// 设备名（驱动给的 `deviceName`，已去尾零）。
  pub name: String,
  /// 类别（`VkPhysicalDeviceType` 映射）。
  pub kind: DeviceKind,
  /// 驱动支持的 Vulkan 版本，`(major, minor, patch)`。
  pub apiVersion: (u32, u32, u32),
  /// 厂商号（PCI vendor id，如 NVIDIA `0x10DE`）。
  pub vendorId: u32,
  /// 设备号（PCI device id）。
  pub deviceId: u32,
  /// 驱动版本（Vulkan 编码值，厂商自定义口径）。`split_version` 对厂商版本**不适用**
  /// （AMD 的第三段会溢出 12 位），这里原样保留。
  pub driverVersion: u32,
}

/// 一块物理设备。
pub struct Adapter {
  /// 它所属的实例（设备级扩展入口要经 kGetInstanceProcAddr 从实例取）。
  instance: VkInstance,
  handle: VkPhysicalDevice,
  info: AdapterInfo,
  fns: VulkanFns,
}

impl Adapter {
  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&str，借用结果）
  // - 常见使用方法：`adapter::name(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn name(&self) -> &str {
    &self.info.name
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（DeviceKind，值结果）
  // - 常见使用方法：`adapter::kind(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn kind(&self) -> DeviceKind {
    self.info.kind
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（(u32, u32, u32)，值结果）
  // - 常见使用方法：`adapter::apiVersion(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn apiVersion(&self) -> (u32, u32, u32) {
    self.info.apiVersion
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`adapter::vendorId(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn vendorId(&self) -> u32 {
    self.info.vendorId
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`adapter::deviceId(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn deviceId(&self) -> u32 {
    self.info.deviceId
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&AdapterInfo，借用结果）
  // - 常见使用方法：`adapter::info(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn info(&self) -> &AdapterInfo {
    &self.info
  }

  // - 作用：物理设备句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkPhysicalDevice，值结果）
  // - 常见使用方法：`adapter::physicalDevice(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn physicalDevice(&self) -> VkPhysicalDevice {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<Vec<String>, GpuError>，结果结果）
  // - 常见使用方法：`adapter::extensions(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn extensions(&self) -> Result<Vec<String>, GpuError> {
    extensionsOf(self.handle, &self.fns)
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&str，name：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`adapter::supportsExtension(self, name)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsExtension(&self, name: &str) -> bool {
    self
      .extensions()
      .map(|list| list.iter().any(|item| item == name))
      .unwrap_or(false)
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<crate::device::Device, GpuError>，结果结果）
  // - 常见使用方法：`adapter::createDevice(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn createDevice(&self) -> Result<crate::device::Device, GpuError> {
    crate::device::create(self.handle, self.instance, &self.fns)
  }
}

// - 作用：是什么
// - 参数：（crate::ffi::vulkan::VkPhysicalDevice，adapter：值）；（&VulkanFns，fns：借用）
// - 返回：（Result<Vec<String>, GpuError>，结果结果）
// - 常见使用方法：`adapter::extensionsOf(adapter, fns)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn extensionsOf( adapter: crate::ffi::vulkan::VkPhysicalDevice, fns: &VulkanFns, ) -> Result<Vec<String>, GpuError> {
  let mut count: u32 = 0;
  // SAFETY: `adapter` 由调用方保证有效；层名传 null = 只问设备自带扩展。
  let code = unsafe { (fns.enumerateDeviceExtensionProperties)(adapter, ptr::null(), &mut count, ptr::null_mut()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  if count == 0 {
    return Ok(Vec::new());
  }
  let mut items = vec![
    crate::ffi::vulkan::VkExtensionProperties {
      extensionName: [0u8; 256],
      specVersion: 0,
    };
    count as usize
  ];
  let mut written = count;
  // SAFETY: 缓冲区长度就是刚问到的 `count`，驱动最多写这么多；`written` 回填实际数量。
  let code =
    unsafe { (fns.enumerateDeviceExtensionProperties)(adapter, ptr::null(), &mut written, items.as_mut_ptr()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  items.truncate((written as usize).min(items.len()));
  Ok(items.iter().map(|item| item.name().to_string()).collect())
}

// - 作用：是什么
// - 参数：（crate::ffi::vulkan::VkInstance，instance：值）；（&VulkanFns，fns：借用）
// - 返回：（Result<Vec<Adapter>, GpuError>，结果结果）
// - 常见使用方法：`adapter::enumerate(instance, fns)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn enumerate(instance: crate::ffi::vulkan::VkInstance, fns: &VulkanFns) -> Result<Vec<Adapter>, GpuError> {
  let mut count: u32 = 0;
  // SAFETY: `instance` 由调用方持有且有效；第三参为 null 表示「只问数量」。
  let code = unsafe { (fns.enumeratePhysicalDevices)(instance, &mut count, ptr::null_mut()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  if count == 0 {
    // 驱动在、但一块设备都不报：合法状态（纯 GLES 机器上的空 ICD）。不是错误。
    return Ok(Vec::new());
  }

  let mut handles = vec![VkPhysicalDevice::NULL; count as usize];
  let mut written = count;
  // SAFETY: `handles` 长度就是刚问到的 `count`，驱动最多写这么多；`written` 回填实际数量。
  let code = unsafe { (fns.enumeratePhysicalDevices)(instance, &mut written, handles.as_mut_ptr()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  // 两趟之间设备数变少时 `written < count`：只用前 `written` 个（`VK_INCOMPLETE` 不是错误）。
  handles.truncate((written as usize).min(handles.len()));

  let mut out = Vec::with_capacity(handles.len());
  for handle in handles {
    if handle.is_null() {
      continue;
    }
    let mut props = VkPhysicalDevicePropertiesStorage::zeroed();
    // SAFETY: `handle` 由上面的枚举写出（非空已判）；`props` 是完整 824 字节的落点。
    unsafe { (fns.getPhysicalDeviceProperties)(handle, &mut props) };
    let prefix = &props.prefix;
    out.push(Adapter {
      handle,
      info: AdapterInfo {
        name: decodeDeviceName(prefix.nameBytes()),
        kind: DeviceKind::fromVk(prefix.deviceType),
        apiVersion: splitVersion(prefix.apiVersion),
        vendorId: prefix.vendorId,
        deviceId: prefix.deviceId,
        driverVersion: prefix.driverVersion,
      },
      fns: *fns,
      instance,
    });
  }
  Ok(out)
}

// - 作用：是什么
// - 参数：（&[u8]，bytes：借用）
// - 返回：（String，字符串结果）
// - 常见使用方法：`adapter::decodeDeviceName(bytes)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn decodeDeviceName(bytes: &[u8]) -> String {
  let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
  String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

#[cfg(test)]
#[path = "../tests_src/adapter__tests.rs"]
mod tests;
