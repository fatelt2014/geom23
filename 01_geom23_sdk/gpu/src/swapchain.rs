// USD 符合性待核：未过契约 §21 三闸
//! 是什么：交换链：建链、取图像、销毁。
//! 参数和返回：创建、acquire、destroy，呈现模式先只做 Fifo。
//! 一般用法：resize 时重建整条链，重建期间不出帧。
//! 用在案例：3D 案例 的逐帧呈现

use std::ptr;

use crate::adapter::Adapter;
use crate::device::Device;
use crate::ffi::vulkan::{
    SwapchainFns, VkDevice, VkExtent2D, VkImage, VkInstance, VkSwapchainCreateInfoKHR,
    VkSwapchainKHR, VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
    VK_COLOR_SPACE_SRGB_NONLINEAR_KHR, VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM,
    VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_INCOMPLETE,
    VK_PRESENT_MODE_FIFO_KHR, VK_SUBOPTIMAL_KHR, VK_ERROR_OUT_OF_DATE_KHR,
    VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, VK_SUCCESS,
    VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, VK_TRUE,
};
use crate::surface::Surface;
use crate::GpuError;

/// 交换链的静态读数（探针与面板要的那几个数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwapchainInfo {
    /// `VkFormat` 原码（`44` = `B8G8R8A8_UNORM`，`50` = `B8G8R8A8_SRGB`）。
    pub format: i32,
    /// 图像尺寸（物理像素）。
    pub extent: (u32, u32),
    /// 实际请求的图像张数。
    pub image_count: u32,
    /// 呈现模式（本轮恒 `Fifo`）。
    pub present_mode: &'static str,
}

/// 交换链。
pub struct Swapchain {
    handle: VkSwapchainKHR,
    instance: VkInstance,
    device: VkDevice,
    fns: SwapchainFns,
    images: Vec<VkImage>,
    info: SwapchainInfo,
}

impl Swapchain {
    /// 是什么：在「设备 + surface」上建交换链并取回图像表。
    /// 参数：`device` 逻辑设备（建时必须已开 `VK_KHR_swapchain`）；
    ///   `surface` 窗口 surface；`adapter` 用来问 caps/formats（能力表是按设备问的）；
    ///   `requested` 调用方想要的尺寸（物理像素），只在 `currentExtent` 是哨兵时用。
    /// 返回：`Ok(Swapchain)`；`Unsupported(..)` = 没有可用格式 / 尺寸为 0；
    ///   `Vk(code)` = `vkCreateSwapchainKHR` 或取图像失败的码。
    /// 用在哪：`gpu_probe --stage swapchain`；M3 的渲染管线（颜色附件 = 某张 swapchain 图像）。
    pub fn create(
        device: &Device,
        surface: &Surface,
        adapter: &Adapter,
        requested: (u32, u32),
    ) -> Result<Self, GpuError> {
        let fns = SwapchainFns::load(instance_of(surface), gpa_of(surface))
            .map_err(|missing| GpuError::Unsupported(match missing {
                "vkCreateSwapchainKHR" => "驱动没有导出 vkCreateSwapchainKHR（VK_KHR_swapchain 不可用）",
                _ => "交换链扩展入口缺失",
            }))?;

        let caps = surface.capabilities(adapter)?;
        let extent = pick_extent(
            caps.current_extent,
            requested,
            (caps.min_image_extent, caps.max_image_extent),
        )?;
        let formats = surface.formats(adapter)?;
        let format = pick_format(&formats);
        let modes = surface.present_modes(adapter)?;
        if !modes.is_empty() && !modes.contains(&VK_PRESENT_MODE_FIFO_KHR) {
            // 规范要求实现必须支持 FIFO；真遇到不支持的驱动，如实报，不是猜。
            return Err(GpuError::Unsupported("驱动没报 FIFO 呈现模式（规范要求必备）"));
        }

        let image_count = caps.min_image_count.max(2);
        let create_info = VkSwapchainCreateInfoKHR {
            s_type: VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR,
            p_next: ptr::null(),
            flags: 0,
            surface: surface.handle(),
            min_image_count: image_count,
            image_format: format.0,
            image_color_space: format.1,
            image_extent: VkExtent2D {
                width: extent.0,
                height: extent.1,
            },
            image_array_layers: 1,
            // `TRANSFER_DST`：清屏（`vkCmdClearColorImage`）要；
            // `TRANSFER_SRC`：把成片读回主机（`vkCmdCopyImageToBuffer`，GPU 档逐像素取证）要。
            // 少了 `TRANSFER_SRC` 不报建链失败，但拷贝时触发校验层/驱动报「用途未声明」。
            image_usage: VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT
                | VK_IMAGE_USAGE_TRANSFER_DST_BIT
                | VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
            image_sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
            // 只有一张队列族（`Device` 本轮只建一个图形队列），独占模式下表长填 0。
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
            pre_transform: VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
            composite_alpha: VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
            present_mode: VK_PRESENT_MODE_FIFO_KHR,
            clipped: VK_TRUE,
            old_swapchain: VkSwapchainKHR::NULL,
        };

        let mut handle = VkSwapchainKHR::NULL;
        // SAFETY: `device` 由调用方持有且有效；`create_info` 是本栈上的值、活到调用结束；
        // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；`old_swapchain` 为 null（不重建）。
        let code = unsafe { (fns.create_swapchain)(device.raw(), &create_info, ptr::null(), &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkCreateSwapchainKHR 报成功但句柄为空"));
        }

        let images = match fetch_images(device.raw(), handle, &fns) {
            Ok(images) => images,
            Err(err) => {
                // 链已经建出来了、取图失败：自己收尾，别把半成品留给调用方。
                // SAFETY: `handle` 刚建好且非空。
                unsafe { (fns.destroy_swapchain)(device.raw(), handle, ptr::null()) };
                return Err(err);
            }
        };

        Ok(Self {
            handle,
            instance: instance_of(surface),
            device: device.raw(),
            fns,
            info: SwapchainInfo {
                format: format.0,
                extent,
                image_count: images.len() as u32,
                present_mode: "FIFO",
            },
            images,
        })
    }

    /// 是什么：交换链里的图像句柄表（`vkGetSwapchainImagesKHR` 交出来的，不归调用方销毁）。
    /// 参数：无。
    /// 返回：`&[VkImage]`。
    /// 用在哪：M3 建「颜色附件视图」时的图像来源。
    pub fn images(&self) -> &[VkImage] {
        &self.images
    }

    /// 是什么：静态读数（格式/尺寸/张数/呈现模式）。
    /// 参数：无。
    /// 返回：`&SwapchainInfo`。
    /// 用在哪：探针打印、面板「后端」行。
    pub fn info(&self) -> &SwapchainInfo {
        &self.info
    }

    /// 是什么：格式码的短名（面板要的字）。
    /// 参数：无。
    /// 返回：`"B8G8R8A8_UNORM"` / `"B8G8R8A8_SRGB"` / `"其它(VkFormat)"`。
    /// 用在哪：探针与面板展示。
    pub fn format_name(&self) -> &'static str {
        format_name(self.info.format)
    }

    /// 底层句柄（M3 建 render pass / framebuffer 要传）。
    pub fn handle(&self) -> VkSwapchainKHR {
        self.handle
    }

    /// 是什么：销毁交换链（图像随链消失，不单独销毁）。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；必须早于 `Device::destroy`。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且非空；`pAllocator` 为 null。
        unsafe { (self.fns.destroy_swapchain)(self.device, self.handle, ptr::null()) };
    }

    /// 创建它的实例句柄（`swapchain` 与 `surface` 必须同实例，调试用）。
    pub fn instance(&self) -> VkInstance {
        self.instance
    }

    /// 是什么：取下一张可画的交换链图像（`vkAcquireNextImageKHR`）。
    /// 参数：`device` 逻辑设备；`semaphore` —— 拿到图像时会被置位的信号量。
    /// 返回：`Ok(image_index)`（`SUBOPTIMAL` 也当成功：能画，只是建议重建）；
    ///   `Unsupported("OUT_OF_DATE…")` = 窗口/交换链不匹配（本轮不重建）；其它失败码原样上报。
    /// 用在哪：每帧第一步（`gpu_probe --stage clear` 的帧循环）。
    pub fn acquire_next_image(
        &mut self,
        device: &Device,
        semaphore: &crate::sync::Semaphore,
    ) -> Result<u32, GpuError> {
        let mut index: u32 = 0;
        // SAFETY: 交换链/设备/信号量句柄均有效；`index` 是本栈上的落点；围栏传 null
        // （用信号量同步即可）。
        //
        // **超时不许是 `u64::MAX`**：那等于「没图像就永远等」。可交换链图像只有在
        // `present` 之后才会还回来——一旦某帧 acquire 之后走错路提前返回（没 present），
        // 那张图像就被永久攥住，下一次 acquire 直接睡死，窗口表现为「卡住不动、进程不退出」。
        // 给 1 秒（纳秒）：正常的 DWM 合成远在毫秒级，等不到就是真出问题了，这时报错让上层
        // 重建交换链，比无限期挂着可诊断得多。
        const ACQUIRE_TIMEOUT_NS: u64 = 1_000_000_000;
        let code = unsafe {
            (device.fns().acquire_next_image)(
                device.raw(),
                self.handle,
                ACQUIRE_TIMEOUT_NS,
                semaphore.handle(),
                crate::ffi::vulkan::VkFence::NULL,
                &mut index,
            )
        };
        match code {
            VK_SUCCESS | VK_SUBOPTIMAL_KHR => Ok(index),
            VK_ERROR_OUT_OF_DATE_KHR => Err(GpuError::Unsupported(
                "交换链与窗口不匹配（OUT_OF_DATE，本轮不重建）",
            )),
            // 超时 = 上面那条死锁的样子：折成 `Unsupported`（上层会重建交换链），
            // 不折成 `Vk` 错误——它不是驱动故障，是「本帧没拿到图」。
            crate::ffi::vulkan::VK_TIMEOUT => Err(GpuError::Unsupported(
                "acquire 超时（交换链图像被上一帧攥住，重建交换链）",
            )),
            other => Err(GpuError::Vk(other)),
        }
    }

    /// 是什么：把某张图像呈现到窗口（`vkQueuePresentKHR`）——**唯一真上屏的出口**。
    /// 参数：`device` 逻辑设备（用它的图形队列）；`wait` 渲染完成信号量；
    ///   `image_index` 刚 `acquire_next_image` 拿到的下标。
    /// 返回：`Ok` 已提交呈现；`Vk(code)` 失败码（`OUT_OF_DATE` 折成 `Unsupported`）。
    /// 用在哪：`gpu_probe --stage clear` 每帧最后一步；M4 同一条路。
    pub fn present(
        &mut self,
        device: &Device,
        wait: &crate::sync::Semaphore,
        image_index: u32,
    ) -> Result<(), GpuError> {
        let swapchains = [self.handle];
        let indices = [image_index];
        let waits = [wait.handle()];
        let mut result: crate::ffi::vulkan::VkResult = VK_SUCCESS;
        let info = crate::ffi::vulkan::VkPresentInfoKHR {
            s_type: crate::ffi::vulkan::VK_STRUCTURE_TYPE_PRESENT_INFO_KHR,
            p_next: ptr::null(),
            wait_semaphore_count: 1,
            p_wait_semaphores: waits.as_ptr(),
            swapchain_count: 1,
            p_swapchains: swapchains.as_ptr(),
            p_image_indices: indices.as_ptr(),
            p_results: &mut result,
        };
        // SAFETY: 队列/交换链/信号量句柄有效；`info` 及其指向的四个数组都活到调用结束。
        let code = unsafe { (device.fns().queue_present)(device.queue().handle(), &info) };
        match code {
            VK_SUCCESS | VK_SUBOPTIMAL_KHR => Ok(()),
            VK_ERROR_OUT_OF_DATE_KHR => Err(GpuError::Unsupported(
                "呈现时交换链已过期（OUT_OF_DATE，本轮不重建）",
            )),
            other => Err(GpuError::Vk(other)),
        }
    }
}

/// 从 surface 取它所在实例的句柄（`surface` 内部持有）。
fn instance_of(surface: &Surface) -> VkInstance {
    surface.instance_handle()
}

/// 从 surface 取它解析好的扩展入口表里的 `vkGetInstanceProcAddr`。
fn gpa_of(surface: &Surface) -> unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const std::ffi::c_void {
    surface.get_instance_proc_addr()
}

/// 取回交换链图像表。
fn fetch_images(
    device: VkDevice,
    swapchain: VkSwapchainKHR,
    fns: &SwapchainFns,
) -> Result<Vec<VkImage>, GpuError> {
    let mut count: u32 = 0;
    // SAFETY: 句柄有效；第三/四参 null+0 = 只问数量。
    let code = unsafe { (fns.get_swapchain_images)(device, swapchain, &mut count, ptr::null_mut()) };
    if code != VK_SUCCESS && code != VK_INCOMPLETE {
        return Err(GpuError::Vk(code));
    }
    if count == 0 {
        return Err(GpuError::Unsupported("交换链报告 0 张图像"));
    }
    let mut images = vec![VkImage::NULL; count as usize];
    // SAFETY: 缓冲区长度等于刚问到的张数。
    let code =
        unsafe { (fns.get_swapchain_images)(device, swapchain, &mut count, images.as_mut_ptr()) };
    if code != VK_SUCCESS && code != VK_INCOMPLETE {
        return Err(GpuError::Vk(code));
    }
    images.truncate((count as usize).min(images.len()));
    Ok(images)
}

/// 是什么：定交换链尺寸——`currentExtent` 有真值就用它（**必须**，否则驱动可能拒绝），
/// 哨兵时才用调用方给的尺寸并夹进 `[min, max]`。
/// 参数：`current` 驱动给的建议尺寸（`Option`，`None` = 哨兵）；
///   `requested` 调用方想要的尺寸；`bounds` 驱动允许的 `(最小, 最大)`。
/// 返回：`Ok((w,h))`；尺寸为 0 或超出范围报 `Unsupported`。
/// 用在哪：`Swapchain::create`；单测钉三种情形（有真值 / 哨兵 / 越界）。
pub(crate) fn pick_extent(
    current: Option<(u32, u32)>,
    requested: (u32, u32),
    bounds: ((u32, u32), (u32, u32)),
) -> Result<(u32, u32), GpuError> {
    let ((min_w, min_h), (max_w, max_h)) = bounds;
    let (w, h) = match current {
        Some(extent) => extent,
        None => {
            // 请求 0 = 窗口最小化：不许夹成 1 硬建一条 1×1 的链，直接报。
            if requested.0 == 0 || requested.1 == 0 {
                return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本轮不重建）"));
            }
            (requested.0.clamp(min_w, max_w), requested.1.clamp(min_h, max_h))
        }
    };
    if w == 0 || h == 0 {
        return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本轮不重建）"));
    }
    Ok((w, h))
}

/// 是什么：从驱动给的格式表里挑一个呈现格式。
/// 参数：`formats` —— `(VkFormat, color_space)` 列表。
/// 返回：`(format, color_space)`：优先 `B8G8R8A8_UNORM/SRGB + sRGB 非线性`，否则取第一项。
///   表为空时退 `(B8G8R8A8_UNORM, sRGB)`（规范保证 surface 至少报一种格式，这是兜底常数）。
/// 用在哪：`Swapchain::create`；单测钉「偏好顺序」。
pub(crate) fn pick_format(formats: &[(i32, i32)]) -> (i32, i32) {
    let sdr = |format: i32| (format, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR);
    for preferred in [VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_B8G8R8A8_SRGB] {
        if formats
            .iter()
            .any(|(format, color)| *format == preferred && *color == VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)
        {
            return sdr(preferred);
        }
        // 色彩空间不理想也接受：同格式不同色彩空间仍是可用的呈现格式。
        if let Some((_, color)) = formats.iter().find(|(format, _)| *format == preferred) {
            return (preferred, *color);
        }
    }
    formats.first().copied().unwrap_or(sdr(VK_FORMAT_B8G8R8A8_UNORM))
}

/// 格式码 → 面板短名。
pub(crate) fn format_name(format: i32) -> &'static str {
    match format {
        VK_FORMAT_B8G8R8A8_UNORM => "B8G8R8A8_UNORM",
        VK_FORMAT_B8G8R8A8_SRGB => "B8G8R8A8_SRGB",
        _ => "其它 VkFormat",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 尺寸：`currentExtent` 有真值就必须用它（驱动可能拒绝别的大小）。
    #[test]
    fn extent_prefers_driver_current_extent() {
        assert_eq!(
            pick_extent(Some((2560, 1600)), (1000, 600), ((1, 1), (16384, 16384))).unwrap(),
            (2560, 1600)
        );
    }

    /// 尺寸：哨兵时才用请求值，并夹进驱动允许区间。
    #[test]
    fn extent_clamps_request_when_driver_says_unspecified() {
        assert_eq!(
            pick_extent(None, (2560, 1600), ((1, 1), (16384, 16384))).unwrap(),
            (2560, 1600)
        );
        assert_eq!(
            pick_extent(None, (99_999, 10), ((64, 64), (4096, 4096))).unwrap(),
            (4096, 64)
        );
    }

    /// 尺寸：0 一律报错（最小化时不许建 0 大小交换链）。
    #[test]
    fn zero_extent_is_an_error() {
        assert!(pick_extent(Some((0, 1600)), (100, 100), ((1, 1), (4096, 4096))).is_err());
        assert!(pick_extent(None, (0, 0), ((1, 1), (4096, 4096))).is_err());
    }

    /// 格式偏好：`B8G8R8A8_UNORM` 优先，其次 SRGB，最后回落到表首项。
    #[test]
    fn format_preference_order() {
        let formats = [(VK_FORMAT_B8G8R8A8_SRGB, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR), (VK_FORMAT_B8G8R8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)];
        assert_eq!(pick_format(&formats).0, VK_FORMAT_B8G8R8A8_UNORM, "UNORM 优先于 SRGB");

        let only_srgb = [(VK_FORMAT_B8G8R8A8_SRGB, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)];
        assert_eq!(pick_format(&only_srgb).0, VK_FORMAT_B8G8R8A8_SRGB);

        let exotic = [(0x2A, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR)];
        assert_eq!(pick_format(&exotic), (0x2A, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR), "别的格式也用，不猜");

        assert_eq!(
            pick_format(&[]),
            (VK_FORMAT_B8G8R8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR),
            "空表兜底"
        );
        assert_eq!(format_name(VK_FORMAT_B8G8R8A8_UNORM), "B8G8R8A8_UNORM");
    }
}
