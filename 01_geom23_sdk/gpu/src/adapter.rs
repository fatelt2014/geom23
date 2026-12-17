// USD 符合性待核：未过契约 §21 三闸
//! 是什么：物理设备枚举与评分。
//! 参数和返回：Adapter 的枚举、属性读取与 create_device()。
//! 一般用法：有独显时优先独显，其余按能力评分排序。
//! 用在案例：3D 案例 的启动阶段

use std::ptr;

use crate::ffi::vulkan::{
    VkInstance,
    split_version, VkPhysicalDevice, VkPhysicalDevicePropertiesStorage, VulkanFns, VK_INCOMPLETE,
    VK_PHYSICAL_DEVICE_TYPE_CPU, VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU,
    VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU, VK_PHYSICAL_DEVICE_TYPE_OTHER,
    VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU, VK_SUCCESS,
};
use crate::GpuError;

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
    /// 是什么：把 `VkPhysicalDeviceType` 映射成类别。
    /// 参数：`device_type` —— 驱动报的原始整数。
    /// 返回：五档之一；未知值一律 [`DeviceKind::Other`]（**不猜成集显**）。
    /// 用在哪：`Adapter::kind()` 的构造处；单测直接调它钉映射表。
    pub fn from_vk(device_type: i32) -> Self {
        match device_type {
            VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU => Self::Discrete,
            VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU => Self::Integrated,
            VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU => Self::Virtual,
            VK_PHYSICAL_DEVICE_TYPE_CPU => Self::Cpu,
            VK_PHYSICAL_DEVICE_TYPE_OTHER => Self::Other,
            _ => Self::Other,
        }
    }

    /// 是什么：面板上的两个字。
    /// 参数：无。
    /// 返回：`&'static str`：`独显` / `集显` / `虚拟` / `CPU` / `其他`。
    /// 用在哪：`RenderOutcome::fallback` 之外的展示文案（面板第 4 行「device 名 · 类别」）。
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
    pub api_version: (u32, u32, u32),
    /// 厂商号（PCI vendor id，如 NVIDIA `0x10DE`）。
    pub vendor_id: u32,
    /// 设备号（PCI device id）。
    pub device_id: u32,
    /// 驱动版本（Vulkan 编码值，厂商自定义口径）。`split_version` 对厂商版本**不适用**
    /// （AMD 的第三段会溢出 12 位），这里原样保留。
    pub driver_version: u32,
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
    /// 是什么：设备名（驱动原串，已去尾零）。
    /// 参数：无。
    /// 返回：`&str`，例如 `NVIDIA GeForce RTX 4060 Laptop GPU`。
    /// 用在哪：面板第 4 行、控制台探针、`fallback` 原因。
    pub fn name(&self) -> &str {
        &self.info.name
    }

    /// 是什么：设备类别（独显/集显/虚拟/CPU/其他）。
    /// 参数：无。
    /// 返回：[`DeviceKind`]。
    /// 用在哪：决定「要不要提示用户在用核显」、探针读数。
    pub fn kind(&self) -> DeviceKind {
        self.info.kind
    }

    /// 是什么：驱动的 Vulkan 版本（三段）。
    /// 参数：无。
    /// 返回：`(major, minor, patch)`。
    /// 用在哪：面板读数；判断 1.1+ 特性能否用。
    pub fn api_version(&self) -> (u32, u32, u32) {
        self.info.api_version
    }

    /// 是什么：厂商号（PCI vendor id）。
    /// 参数：无。
    /// 返回：`u32`。
    /// 用在哪：排错时对品牌（`0x10DE` NVIDIA / `0x1002` AMD / `0x8086` Intel）。
    pub fn vendor_id(&self) -> u32 {
        self.info.vendor_id
    }

    /// 是什么：设备号（PCI device id）。
    /// 参数：无。
    /// 返回：`u32`。
    /// 用在哪：与 `platform::win::info` 的注册表读数对齐、驱动 bug 规避单。
    pub fn device_id(&self) -> u32 {
        self.info.device_id
    }

    /// 是什么：上面五项的整体（一次借出，便于写日志/塞面板）。
    /// 参数：无。
    /// 返回：`&AdapterInfo`。
    /// 用在哪：探针一行打印、面板多行读数。
    pub fn info(&self) -> &AdapterInfo {
        &self.info
    }

    /// 物理设备句柄：`Surface::capabilities`（读 `vkGetPhysicalDeviceSurfaceCapabilitiesKHR`）
    /// 与 P3 建 swapchain 要传它，外部不需要。
    pub(crate) fn physical_device(&self) -> VkPhysicalDevice {
        self.handle
    }

    /// 是什么：本设备**支持**的全部扩展名（`vkEnumerateDeviceExtensionProperties`，不含层）。
    /// 参数：无。
    /// 返回：`Ok(名字表)`；`GpuError::Vk(code)` = 枚举失败码。
    /// 用在哪：`Device::create` 决定「要不要请求光追扩展」；`caps` 的
    ///   `supports_ray_query` 必须由它出数——能力位不许自己猜。
    pub fn extensions(&self) -> Result<Vec<String>, GpuError> {
        extensions_of(self.handle, &self.fns)
    }

    /// 是什么：本设备支不支持某条扩展。
    /// 参数：`name` 扩展名原文（如 `"VK_KHR_ray_query"`）。
    /// 返回：`true` = 支持。
    /// 用在哪：`gpu_probe --stage rt` 的读数、`Device::create` 的光追请求判定。
    pub fn supports_extension(&self, name: &str) -> bool {
        self.extensions()
            .map(|list| list.iter().any(|item| item == name))
            .unwrap_or(false)
    }

    /// 是什么：在本设备上建逻辑设备（1 个图形队列）。    /// 参数：无。
    /// 返回：`Ok(Device)`；`Unsupported(..)` = 没有图形队列族（纯计算设备）；
    ///   `Vk(code)` = `vkCreateDevice` 失败码。
    /// 用在哪：`try_gpu()` 里拿到设备之后的第二跳。
    pub fn create_device(&self) -> Result<crate::device::Device, GpuError> {
        crate::device::create(self.handle, self.instance, &self.fns)
    }
}

/// 是什么：问驱动要一块物理设备的扩展名表。
/// 参数：`adapter` 物理设备；`fns` 入口表。
/// 返回：`Ok(名字表)`；`GpuError::Vk(code)` = 枚举失败码。
/// 用在哪：[`Adapter::extensions`] 与 `Device::create`（决定要不要请求光追扩展）。
pub(crate) fn extensions_of(
    adapter: crate::ffi::vulkan::VkPhysicalDevice,
    fns: &VulkanFns,
) -> Result<Vec<String>, GpuError> {
    let mut count: u32 = 0;
    // SAFETY: `adapter` 由调用方保证有效；层名传 null = 只问设备自带扩展。
    let code = unsafe {
        (fns.enumerate_device_extension_properties)(adapter, ptr::null(), &mut count, ptr::null_mut())
    };
    if code != VK_SUCCESS && code != VK_INCOMPLETE {
        return Err(GpuError::Vk(code));
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut items = vec![
        crate::ffi::vulkan::VkExtensionProperties {
            extension_name: [0u8; 256],
            spec_version: 0,
        };
        count as usize
    ];
    let mut written = count;
    // SAFETY: 缓冲区长度就是刚问到的 `count`，驱动最多写这么多；`written` 回填实际数量。
    let code = unsafe {
        (fns.enumerate_device_extension_properties)(
            adapter,
            ptr::null(),
            &mut written,
            items.as_mut_ptr(),
        )
    };
    if code != VK_SUCCESS && code != VK_INCOMPLETE {
        return Err(GpuError::Vk(code));
    }
    items.truncate((written as usize).min(items.len()));
    Ok(items.iter().map(|item| item.name().to_string()).collect())
}

/// 是什么：枚举实例下的全部物理设备。
/// 参数：`instance` 实例句柄；`fns` 入口表。
/// 返回：`Ok(Vec<Adapter>)`（可能为空）；`GpuError::Vk(code)` 失败码。
/// 用在哪：只由 `Instance::enumerate_adapters` 调用。
pub(crate) fn enumerate(instance: crate::ffi::vulkan::VkInstance, fns: &VulkanFns) -> Result<Vec<Adapter>, GpuError> {
    let mut count: u32 = 0;
    // SAFETY: `instance` 由调用方持有且有效；第三参为 null 表示「只问数量」。
    let code = unsafe { (fns.enumerate_physical_devices)(instance, &mut count, ptr::null_mut()) };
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
    let code = unsafe {
        (fns.enumerate_physical_devices)(instance, &mut written, handles.as_mut_ptr())
    };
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
        unsafe { (fns.get_physical_device_properties)(handle, &mut props) };
        let prefix = &props.prefix;
        out.push(Adapter {
            handle,
            info: AdapterInfo {
                name: decode_device_name(prefix.name_bytes()),
                kind: DeviceKind::from_vk(prefix.device_type),
                api_version: split_version(prefix.api_version),
                vendor_id: prefix.vendor_id,
                device_id: prefix.device_id,
                driver_version: prefix.driver_version,
            },
            fns: *fns,
            instance,
        });
    }
    Ok(out)
}

/// 是什么：把 `deviceName` 的 `char[256]` 转成 `String`（去尾部零）。
/// 参数：`bytes` —— `VkPhysicalDeviceProperties::device_name` 原样切片。
/// 返回：设备名；全零/非法 UTF-8 给空串或替换字符（**不 panic**，名字坏了不该拦住建设备）。
/// 用在哪：`enumerate` 里构造 `AdapterInfo::name`；单测钉「去尾零」这条。
pub(crate) fn decode_device_name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `deviceType` 五档映射：错一档就会把核显报成独显。
    #[test]
    fn device_kind_maps_every_vulkan_type() {
        assert_eq!(DeviceKind::from_vk(VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU), DeviceKind::Discrete);
        assert_eq!(DeviceKind::from_vk(VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU), DeviceKind::Integrated);
        assert_eq!(DeviceKind::from_vk(VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU), DeviceKind::Virtual);
        assert_eq!(DeviceKind::from_vk(VK_PHYSICAL_DEVICE_TYPE_CPU), DeviceKind::Cpu);
        assert_eq!(DeviceKind::from_vk(VK_PHYSICAL_DEVICE_TYPE_OTHER), DeviceKind::Other);
        // 没声明的值不许猜成独显/集显。
        assert_eq!(DeviceKind::from_vk(42), DeviceKind::Other);
    }

    /// 类别标签是面板文案，五个都要有字。
    #[test]
    fn device_kind_labels_are_non_empty() {
        for kind in [
            DeviceKind::Discrete,
            DeviceKind::Integrated,
            DeviceKind::Virtual,
            DeviceKind::Cpu,
            DeviceKind::Other,
        ] {
            assert!(!kind.label().is_empty());
        }
        assert_eq!(DeviceKind::Discrete.label(), "独显");
    }

    /// 去尾零：`char[256]` 后半截全是 0，直接显示会带一串不可见字符。
    #[test]
    fn device_name_drops_trailing_nul_padding() {
        let mut raw = [0u8; 256];
        let name = b"NVIDIA GeForce RTX 4060";
        raw[..name.len()].copy_from_slice(name);
        assert_eq!(decode_device_name(&raw), "NVIDIA GeForce RTX 4060");

        // 全零（驱动没填）= 空串，不是 256 个零。
        assert_eq!(decode_device_name(&[0u8; 256]), "");
        // 没有零结尾（异常驱动）时按整串读，不越界。
        assert_eq!(decode_device_name(&[b'X'; 8]), "XXXXXXXX");
        // 首尾空白（个别驱动会带空格）要去掉。
        let mut spaced = [0u8; 256];
        spaced[..8].copy_from_slice(b"  ok    ");
        assert_eq!(decode_device_name(&spaced), "ok");
    }
}