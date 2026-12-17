// USD 符合性待核：未过契约 §21 三闸
//! 是什么：逻辑设备与队列。
//! 参数和返回：Device 的创建、队列获取与销毁。
//! 一般用法：GPU 通路里「设备就绪」的终点，之后才能建缓冲与纹理。
//! 用在案例：3D 案例 的启动阶段

use std::ptr;

use crate::ffi::vulkan::{
    DeviceFns, VkInstance,
    VkDevice, VkDeviceCreateInfo, VkDeviceQueueCreateInfo, VkPhysicalDevice,
    VkPhysicalDeviceMemoryProperties, VkQueue, VkQueueFamilyProperties, VulkanFns,
    VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, VK_SUCCESS,
};
use crate::GpuError;

/// 一个队列。
#[derive(Clone, Copy, Debug)]
pub struct Queue {
    handle: VkQueue,
    family: u32,
}

impl Queue {
    /// 底层句柄（录制命令缓冲要它；本轮只做「取得出」）。
    pub fn handle(&self) -> VkQueue {
        self.handle
    }

    /// 队列族号（建 surface 时要与 `vkGetPhysicalDeviceSurfaceSupportKHR` 对口径）。
    pub fn family(&self) -> u32 {
        self.family
    }
}

/// 逻辑设备。
pub struct Device {
    handle: VkDevice,
    queue: Queue,
    graphics_family: u32,
    /// 图形队列族是否也带 `COMPUTE_BIT`。`false` = 本设备**不能** `vkCmdDispatch`：
    /// 本仓只有一个队列，另开一个纯计算族的队列要连带改屏障里的族号，属于下一批。
    compute_family: Option<u32>,
    /// 设备是否开着硬件光追三条扩展（建库时问过驱动的事实，不是「能跑」）。
    ray_tracing: bool,
    /// 建库时查一次的内存类型表与堆表（`vkGetPhysicalDeviceMemoryProperties`）。
    /// 存下来是因为缓冲创建每次都要选类型，而每次问驱动是白跑一趟。
    memory: VkPhysicalDeviceMemoryProperties,
    fns: VulkanFns,
    /// M3 的设备级入口（清屏/提交/呈现），建设备时一次取齐。
    device_fns: DeviceFns,
}

impl Device {
    /// 是什么：本设备的图形队列。
    /// 参数：无。
    /// 返回：`&Queue`（本轮只有一个）。
    /// 用在哪：P3 提交命令时取 `queue.handle()`；面板「后端 · 队列族」读数取 `family()`。
    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// 是什么：图形队列的族号。
    /// 参数：无。
    /// 返回：`u32`。
    /// 用在哪：建 surface/swapchain 时判断「图形队列能不能呈现」。
    pub fn graphics_family(&self) -> u32 {
        self.graphics_family
    }

    /// 是什么：底层设备句柄。
    /// 参数：无。
    /// 返回：`VkDevice`。
    /// 用在哪：P2/P3 的每次设备级调用。
    pub fn handle(&self) -> VkDevice {
        self.handle
    }

    /// 设备级入口表（command / sync / swapchain 共用，不各解析一次）。
    pub(crate) fn fns(&self) -> &DeviceFns {
        &self.device_fns
    }

    /// 设备句柄（crate 内用：swapchain 的每次设备级调用都从这儿取）。
    pub(crate) fn raw(&self) -> VkDevice {
        self.handle
    }

    /// 是什么：图形队列族是否也能跑计算（`vkCmdDispatch`）。
    /// 参数：无。
    /// 返回：`true` = 可以在 [`Self::queue`] 上派发；`false` = 必须降级到 CPU。
    /// 用在哪：装配点的「这一档能不能上 GPU 计算」判定；不支持却硬派发就是设备丢失。
    pub fn supports_compute(&self) -> bool {
        self.compute_family.is_some()
    }

    /// 是什么：本设备有没有开着硬件光追扩展（`VK_KHR_acceleration_structure` 三件套）。
    /// 参数：无。
    /// 返回：`true` = 扩展已请求且建成；`false` = 驱动不支持，已如实跳过。
    /// 用在哪：`Caps::set_ray_query_hardware`、`gpu_probe --stage rt` 的读数。
    pub fn ray_tracing(&self) -> bool {
        self.ray_tracing
    }

    /// 是什么：计算命令要用的队列族号。
    /// 参数：无。
    /// 返回：`Some(族号)`；`None` = 本设备没有可用的计算队列。
    /// 用在哪：将来跨族提交时的 `VkBufferMemoryBarrier` 族号；现在只用于日志与面板。
    pub fn compute_family(&self) -> Option<u32> {
        self.compute_family
    }

    /// 是什么：物理设备的内存类型表与堆表（建设备时查过一次，这里只读）。
    /// 参数：无。
    /// 返回：`&VkPhysicalDeviceMemoryProperties`（定长数组，`types()` / `heaps()` 截到有效长度）。
    /// 用在哪：`Buffer::create` 选内存类型；面板「堆大小」读数。
    pub fn memory_properties(&self) -> &VkPhysicalDeviceMemoryProperties {
        &self.memory
    }

    /// 是什么：销毁逻辑设备。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：进程退出、或「设备建好了但后面一步失败」的收尾。
    ///
    /// 调用前必须保证挂在它上面的资源（queue 隐含其中、将来的 swapchain/pipeline）已释放。
    pub fn destroy(self) {
        // SAFETY: 句柄由本设备创建且非空；`pAllocator` 为 null（默认分配器）。
        unsafe { (self.fns.destroy_device)(self.handle, ptr::null()) };
    }
}

/// 是什么：建逻辑设备（1 个图形队列）。
/// 参数：`adapter` 物理设备句柄；`fns` 入口表。
/// 返回：`Ok(Device)`；`Unsupported(..)` = 没有图形队列族 / 队列取不出；`Vk(code)` = 创建失败码。
/// 用在哪：只由 `Adapter::create_device` 调用。
pub(crate) fn create(adapter: VkPhysicalDevice, instance: VkInstance, fns: &VulkanFns) -> Result<Device, GpuError> {
    let mut family_count: u32 = 0;
    // SAFETY: `adapter` 由枚举产出且有效；第三参为 null = 只问数量。
    unsafe { (fns.get_queue_family_properties)(adapter, &mut family_count, ptr::null_mut()) };
    if family_count == 0 {
        return Err(GpuError::Unsupported("物理设备没有队列族（驱动异常）"));
    }

    let mut families = vec![VkQueueFamilyProperties::default(); family_count as usize];
    // SAFETY: 缓冲区长度等于刚问到的族数，驱动最多写这么多。
    unsafe {
        (fns.get_queue_family_properties)(adapter, &mut family_count, families.as_mut_ptr());
    }
    families.truncate((family_count as usize).min(families.len()));

    // 设备扩展：`VK_KHR_swapchain` 是出图（P3）的硬前提，建设备时就一起开。
    // 桌面 Vulkan 驱动全都支持它；万一没有，`vkCreateDevice` 会返回 -7，如实上报。
    //
    // 硬件光追三条扩展**先问驱动再请求**：驱动没有就不请求（否则 `vkCreateDevice` 直接 -7，
    // 把整台设备陪葬）；有就开——开了之后能力位仍由 `Caps::supports_ray_query` 如实为假，
    // 因为 BLAS/TLAS（`accel.rs`）还没接通。
    let available = crate::adapter::extensions_of(adapter, fns).unwrap_or_default();
    let ray_tracing = crate::ffi::vulkan::RAY_TRACING_EXTENSIONS
        .iter()
        .all(|name| available.iter().any(|item| item == name));
    let mut device_extensions: Vec<&str> =
        vec![crate::ffi::vulkan::VK_KHR_SWAPCHAIN_EXTENSION_NAME];
    if ray_tracing {
        device_extensions.extend(crate::ffi::vulkan::RAY_TRACING_EXTENSIONS);
    }
    let mut device_extension_names: Vec<std::ffi::CString> =
        Vec::with_capacity(device_extensions.len());
    for name in device_extensions {
        device_extension_names
            .push(std::ffi::CString::new(name).map_err(|_| GpuError::Unsupported("扩展名含 NUL 字节"))?);
    }
    let device_extension_ptrs: Vec<*const std::ffi::c_char> = device_extension_names
        .iter()
        .map(|name| name.as_ptr())
        .collect();

    let graphics_family =
        pick_graphics_family(&families).ok_or(GpuError::Unsupported("物理设备没有图形队列族（纯计算设备）"))?;

    // 设备级入口（清屏/提交/呈现）经实例的 `vkGetInstanceProcAddr` 取；取不到就没法出图。
    let device_fns = DeviceFns::load(instance, fns.get_instance_proc_addr).map_err(|missing| {
        GpuError::Unsupported(match missing {
            "vkCreateSwapchainKHR" => "驱动没有导出 vkCreateSwapchainKHR（VK_KHR_swapchain 不可用）",
            _ => "设备级扩展入口缺失",
        })
    })?;

    // 队列优先级：唯一队列，1.0 表示「不参与竞争」。
    let priorities = [1.0f32];
    let queue_info = VkDeviceQueueCreateInfo {
        s_type: VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        queue_family_index: graphics_family,
        queue_count: 1,
        p_queue_priorities: priorities.as_ptr(),
    };
    let create_info = VkDeviceCreateInfo {
        s_type: VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        queue_create_info_count: 1,
        p_queue_create_infos: &queue_info,
        enabled_layer_count: 0,
        pp_enabled_layer_names: ptr::null(),
        enabled_extension_count: device_extension_ptrs.len() as u32,
        pp_enabled_extension_names: if device_extension_ptrs.is_empty() {
            ptr::null()
        } else {
            device_extension_ptrs.as_ptr()
        },
        // 不要任何可选特性：本轮只建队列，不碰管线。
        p_enabled_features: ptr::null(),
    };

    let mut handle = VkDevice::NULL;
    // SAFETY: `queue_info` / `create_info` / `priorities` / `device_extension_ptrs` 都是本栈上的值，
    // 后者内部指针指向 `device_extension_names` 的 CString，同样活到调用结束；
    // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；其余可选指针为 null。
    let code = unsafe { (fns.create_device)(adapter, &create_info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
        return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
        return Err(GpuError::Unsupported("vkCreateDevice 报成功但句柄为空"));
    }

    let mut queue = VkQueue::NULL;
    // SAFETY: `handle` 非空且刚建好；队列索引 0 在 `queue_count = 1` 范围内。
    unsafe { (fns.get_device_queue)(handle, graphics_family, 0, &mut queue) };
    if queue.is_null() {
        // 设备已经建出来了，失败要自己收尾，不能把半成品留给调用方。
        // SAFETY: 同上，句柄有效。
        unsafe { (fns.destroy_device)(handle, ptr::null()) };
        return Err(GpuError::Unsupported("vkGetDeviceQueue 返回空队列"));
    }

    // 内存类型表：缓冲创建时按它选类型（`buffer::Buffer::create`）。查不到就给全零表，
    // 后续选类型必然失败并如实报错——拿一张猜的表去分配，错的是显存归属，不是一行日志。
    let mut memory = VkPhysicalDeviceMemoryProperties::zeroed();
    // SAFETY: `adapter` 由枚举产出且有效；`memory` 是本栈上的完整结构体（520 字节有断言）。
    unsafe { (fns.get_physical_device_memory_properties)(adapter, &mut memory) };

    Ok(Device {
        handle,
        queue: Queue {
            handle: queue,
            family: graphics_family,
        },
        graphics_family,
        compute_family: compute_family_of(&families, graphics_family),
        ray_tracing,
        memory,
        fns: *fns,
        device_fns,
    })
}

impl Device {
    /// 是什么：把已录制的命令缓冲提到图形队列（`vkQueueSubmit`）。
    /// 参数：`cmds` 命令缓冲句柄表；`wait`/`wait_stages` 提交前要等哪个信号量与哪个阶段；
    ///   `signal` 画完后置位的信号量；`fence` 画完发信号的围栏。`None` = 该项不挂。
    /// 返回：`Ok` 已提交；`GpuError::Vk(code)` 失败码（校验层报「同步不对」也走这里）。
    /// 用在哪：`gpu_probe --stage clear` 每帧的提交；M4 三角形同一条路。
    pub fn submit(
        &self,
        cmds: &[crate::ffi::vulkan::VkCommandBuffer],
        wait: Option<&crate::sync::Semaphore>,
        wait_stages: u32,
        signal: Option<&crate::sync::Semaphore>,
        fence: Option<&crate::sync::Fence>,
    ) -> Result<(), GpuError> {
        // SDK已补: 删掉 submit 里遗留的 `debug-submit` println（device.rs:215 提交入口）——
        // 以后要读提交参数走探针（`gpu_probe`），库路径里一律不 println。
        let wait_handles: Vec<crate::ffi::vulkan::VkSemaphore> =
            wait.iter().map(|s| s.handle()).collect();
        let signal_handles: Vec<crate::ffi::vulkan::VkSemaphore> =
            signal.iter().map(|s| s.handle()).collect();
        // 围栏是**按值**传的句柄（`vkQueueSubmit` 第四参不是指针）；`None` 就是空句柄。
        let fence_handle = fence
            .map(|f| f.handle())
            .unwrap_or(crate::ffi::vulkan::VkFence::NULL);
        let stages = [wait_stages];
        let info = crate::ffi::vulkan::VkSubmitInfo {
            s_type: crate::ffi::vulkan::VK_STRUCTURE_TYPE_SUBMIT_INFO,
            p_next: ptr::null(),
            wait_semaphore_count: wait_handles.len() as u32,
            p_wait_semaphores: wait_handles.as_ptr(),
            p_wait_dst_stage_mask: if wait_handles.is_empty() {
                ptr::null()
            } else {
                stages.as_ptr()
            },
            command_buffer_count: cmds.len() as u32,
            p_command_buffers: cmds.as_ptr(),
            signal_semaphore_count: signal_handles.len() as u32,
            p_signal_semaphores: signal_handles.as_ptr(),
        };
        // SAFETY: 队列有效；`info` 与它指向的四个数组都活到调用结束；围栏是值句柄（空句柄 = 不挂）。
        let code = unsafe {
            (self.device_fns.queue_submit)(
                self.queue.handle,
                cmds.len() as u32,
                &info,
                fence_handle,
            )
        };
        if code != crate::ffi::vulkan::VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 是什么：等设备上所有队列都空（`vkDeviceWaitIdle`）——退出/重建前的收口。
    /// 参数：无。
    /// 返回：`Ok` 已空闲；`GpuError::Vk(code)` 失败码。
    /// 用在哪：`gpu_probe --stage clear` 的 teardown 第一步（**不许**在帧循环里调）。
    pub fn wait_idle(&self) -> Result<(), GpuError> {
        // SAFETY: 设备句柄有效。
        let code = unsafe { (self.device_fns.device_wait_idle)(self.handle) };
        if code != crate::ffi::vulkan::VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }
}

/// 是什么：挑第一个能画图的队列族。
/// 参数：`families` —— 驱动报的队列族属性表。
/// 返回：`Some(族号)`（带 `VK_QUEUE_GRAPHICS_BIT` 且 `queueCount >= 1` 的最小下标）；没有给 `None`。
/// 用在哪：`create` 里定队列族号；单测直接喂构造好的表（**不依赖驱动**）。
///
/// 为什么取「第一个」而不是「评分最高的」：本轮只有一个队列，第一个够用；
/// 等要「图形 + 呈现 + 传输」三族复用/分离时，再在这里加评分（适配器评分规则里有那一条）。
pub(crate) fn pick_graphics_family(families: &[VkQueueFamilyProperties]) -> Option<u32> {
    families
        .iter()
        .position(|family| family.has_graphics() && family.queue_count >= 1)
        .map(|index| index as u32)
}

/// 是什么：计算能力落在哪个族——**只认图形族自己带 `COMPUTE_BIT`** 的情况。
/// 参数：`families` 队列族表；`graphics` 已选定的图形族号。
/// 返回：`Some(图形族号)`；`None` = 本设备不能派发（调用方必须降级到 CPU）。
/// 用在哪：`create` 里填 `Device::compute_family`；单测喂构造表。
///
/// 为什么不去找「纯计算族」：本设备只建了**一个**队列。纯计算族上的队列没建，
/// 派发过去就是拿一个不存在的队列提交；要接它得先加第二个 `VkQueue` 与跨族屏障，
/// 那是下一批的事。现在**不许**把「机器上有纯计算族」当成「我们能算」。
pub(crate) fn compute_family_of(
    families: &[VkQueueFamilyProperties],
    graphics: u32,
) -> Option<u32> {
    families
        .get(graphics as usize)
        .filter(|family| family.has_compute() && family.queue_count >= 1)
        .map(|_| graphics)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::vulkan::VK_QUEUE_GRAPHICS_BIT;

    fn family(flags: u32, count: u32) -> VkQueueFamilyProperties {
        VkQueueFamilyProperties {
            queue_flags: flags,
            queue_count: count,
            timestamp_valid_bits: 0,
            min_image_transfer_granularity: Default::default(),
        }
    }

    /// 族 0 是传输、族 1 才是图形：必须挑 1，不许挑 0（盲传 0 会建出不能画图的设备）。
    #[test]
    fn graphics_family_skips_transfer_only_family() {
        let families = [family(0x0000_0004, 1), family(VK_QUEUE_GRAPHICS_BIT, 1)];
        assert_eq!(pick_graphics_family(&families), Some(1));
    }

    /// 一个图形族但 `queueCount = 0`（理论上的坏驱动）：跳过它，继续往后找。
    #[test]
    fn graphics_family_with_zero_queues_is_skipped() {
        let families = [family(VK_QUEUE_GRAPHICS_BIT, 0), family(VK_QUEUE_GRAPHICS_BIT, 1)];
        assert_eq!(pick_graphics_family(&families), Some(1));
    }

    /// 一块图形族都没有（纯计算设备）：给 `None`，由调用方报 `Unsupported`。
    #[test]
    fn no_graphics_family_reports_none() {
        assert_eq!(pick_graphics_family(&[]), None);
        let families = [family(0x0000_0002, 4), family(0x0000_0004, 2)];
        assert_eq!(pick_graphics_family(&families), None);
    }

    /// 图形族同时带 `COMPUTE_BIT`（桌面独显的常态）：就在这个族上算。
    #[test]
    fn compute_rides_on_graphics_family_when_bit_present() {
        let families = [family(VK_QUEUE_GRAPHICS_BIT | 0x0000_0002, 1)];
        assert_eq!(compute_family_of(&families, 0), Some(0));
    }

    /// 图形族没有计算位、算力在别的族上：**必须给 `None`**。
    ///
    /// 这是本轮最重要的一条断言：把「机器上有计算族」当成「我们能算」，派发会提交到
    /// 一个没建的队列上。宁可让面板显示「CPU」，也不要设备丢失。
    #[test]
    fn compute_only_family_is_not_reported_as_usable() {
        let families = [
            family(VK_QUEUE_GRAPHICS_BIT, 1),
            family(0x0000_0002, 1),
        ];
        assert_eq!(compute_family_of(&families, 0), None);
    }

    /// 图形族号越界（驱动报的表比族号小）：给 `None`，不许越界索引。
    #[test]
    fn compute_family_out_of_range_is_none() {
        let families = [family(VK_QUEUE_GRAPHICS_BIT | 0x0000_0002, 1)];
        assert_eq!(compute_family_of(&families, 7), None);
    }
}
