// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：交换链：建链、取图像、销毁。
//! 参数和返回：创建、acquire、destroy，呈现模式先只做 Fifo。
//! 一般用法：resize 时重建整条链，重建期间不出帧。
//! 用在案例：3D 案例 的逐帧呈现

use std::ptr;

use crate::GpuError;
use crate::adapter::Adapter;
use crate::device::Device;
use crate::ffi::vulkan::{
  SwapchainFns, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR, VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, VK_ERROR_OUT_OF_DATE_KHR,
  VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
  VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_INCOMPLETE, VK_PRESENT_MODE_FIFO_KHR,
  VK_SHARING_MODE_EXCLUSIVE, VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, VK_SUBOPTIMAL_KHR, VK_SUCCESS,
  VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, VK_TRUE, VkDevice, VkExtent2D, VkImage, VkInstance, VkSwapchainCreateInfoKHR,
  VkSwapchainKHR,
};
use crate::surface::Surface;

/// 交换链的静态读数（探针与面板要的那几个数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwapchainInfo {
  /// `VkFormat` 原码（`44` = `B8G8R8A8_UNORM`，`50` = `B8G8R8A8_SRGB`）。
  pub format: i32,
  /// 图像尺寸（物理像素）。
  pub extent: (u32, u32),
  /// 实际请求的图像张数。
  pub imageCount: u32,
  /// 呈现模式（本轮恒 `Fifo`）。
  pub presentMode: &'static str,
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
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&Surface，surface：借用）；（&Adapter，adapter：借用）；（(u32, u32)，requested：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`swapchain::create(device, surface, adapter, requested)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create( device: &Device, surface: &Surface, adapter: &Adapter, requested: (u32, u32), ) -> Result<Self, GpuError> {
    let fns = SwapchainFns::load(instanceOf(surface), gpaOf(surface)).map_err(|missing| {
      GpuError::Unsupported(match missing {
        "vkCreateSwapchainKHR" => "驱动没有导出 vkCreateSwapchainKHR（VK_KHR_swapchain 不可用）",
        _ => "交换链扩展入口缺失",
      })
    })?;

    let caps = surface.capabilities(adapter)?;
    let extent = pickExtent(
      caps.currentExtent,
      requested,
      (caps.minImageExtent, caps.maxImageExtent),
    )?;
    let formats = surface.formats(adapter)?;
    let format = pickFormat(&formats);
    let modes = surface.presentModes(adapter)?;
    if !modes.is_empty() && !modes.contains(&VK_PRESENT_MODE_FIFO_KHR) {
      // 规范要求实现必须支持 FIFO；真遇到不支持的驱动，如实报，不是猜。
      return Err(GpuError::Unsupported("驱动没报 FIFO 呈现模式（规范要求必备）"));
    }

    let imageCount = caps.minImageCount.max(2);
    let createInfo = VkSwapchainCreateInfoKHR {
      sType: VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR,
      pNext: ptr::null(),
      flags: 0,
      surface: surface.handle(),
      minImageCount: imageCount,
      imageFormat: format.0,
      imageColorSpace: format.1,
      imageExtent: VkExtent2D {
        width: extent.0,
        height: extent.1,
      },
      imageArrayLayers: 1,
      // `TRANSFER_DST`：清屏（`vkCmdClearColorImage`）要；
      // `TRANSFER_SRC`：把成片读回主机（`vkCmdCopyImageToBuffer`，GPU 档逐像素取证）要。
      // 少了 `TRANSFER_SRC` 不报建链失败，但拷贝时触发校验层/驱动报「用途未声明」。
      imageUsage: VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT
        | VK_IMAGE_USAGE_TRANSFER_DST_BIT
        | VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
      imageSharingMode: VK_SHARING_MODE_EXCLUSIVE,
      // 只有一张队列族（`Device` 本轮只建一个图形队列），独占模式下表长填 0。
      queueFamilyIndexCount: 0,
      pQueueFamilyIndices: ptr::null(),
      preTransform: VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR,
      compositeAlpha: VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR,
      presentMode: VK_PRESENT_MODE_FIFO_KHR,
      clipped: VK_TRUE,
      oldSwapchain: VkSwapchainKHR::NULL,
    };

    let mut handle = VkSwapchainKHR::NULL;
    // SAFETY: `device` 由调用方持有且有效；`create_info` 是本栈上的值、活到调用结束；
    // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；`old_swapchain` 为 null（不重建）。
    let code = unsafe { (fns.createSwapchain)(device.raw(), &createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateSwapchainKHR 报成功但句柄为空"));
    }

    let images = match fetchImages(device.raw(), handle, &fns) {
      Ok(images) => images,
      Err(err) => {
        // 链已经建出来了、取图失败：自己收尾，别把半成品留给调用方。
        // SAFETY: `handle` 刚建好且非空。
        unsafe { (fns.destroySwapchain)(device.raw(), handle, ptr::null()) };
        return Err(err);
      }
    };

    Ok(Self {
      handle,
      instance: instanceOf(surface),
      device: device.raw(),
      fns,
      info: SwapchainInfo {
        format: format.0,
        extent,
        imageCount: images.len() as u32,
        presentMode: "FIFO",
      },
      images,
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&[VkImage]，借用结果）
  // - 常见使用方法：`swapchain::images(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn images(&self) -> &[VkImage] {
    &self.images
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&SwapchainInfo，借用结果）
  // - 常见使用方法：`swapchain::info(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn info(&self) -> &SwapchainInfo {
    &self.info
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`swapchain::formatName(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn formatName(&self) -> &'static str {
    formatName(self.info.format)
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkSwapchainKHR，值结果）
  // - 常见使用方法：`swapchain::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkSwapchainKHR {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Swapchain::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且非空；`pAllocator` 为 null。
    unsafe { (self.fns.destroySwapchain)(self.device, self.handle, ptr::null()) };
  }

  // - 作用：创建它的实例句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkInstance，值结果）
  // - 常见使用方法：`swapchain::instance(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn instance(&self) -> VkInstance {
    self.instance
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&crate::sync::Semaphore，semaphore：借用）
  // - 返回：（Result<u32, GpuError>，结果结果）
  // - 常见使用方法：`swapchain::acquireNextImage(self, device, semaphore)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn acquireNextImage(&mut self, device: &Device, semaphore: &crate::sync::Semaphore) -> Result<u32, GpuError> {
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
      (device.fns().acquireNextImage)(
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
      VK_ERROR_OUT_OF_DATE_KHR => Err(GpuError::Unsupported("交换链与窗口不匹配（OUT_OF_DATE，本轮不重建）")),
      // 超时 = 上面那条死锁的样子：折成 `Unsupported`（上层会重建交换链），
      // 不折成 `Vk` 错误——它不是驱动故障，是「本帧没拿到图」。
      crate::ffi::vulkan::VK_TIMEOUT => Err(GpuError::Unsupported(
        "acquire 超时（交换链图像被上一帧攥住，重建交换链）",
      )),
      other => Err(GpuError::Vk(other)),
    }
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&crate::sync::Semaphore，wait：借用）；（u32，imageIndex：整数）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`swapchain::present(self, device, wait, imageIndex)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn present(&mut self, device: &Device, wait: &crate::sync::Semaphore, imageIndex: u32) -> Result<(), GpuError> {
    let swapchains = [self.handle];
    let indices = [imageIndex];
    let waits = [wait.handle()];
    let mut result: crate::ffi::vulkan::VkResult = VK_SUCCESS;
    let info = crate::ffi::vulkan::VkPresentInfoKHR {
      sType: crate::ffi::vulkan::VK_STRUCTURE_TYPE_PRESENT_INFO_KHR,
      pNext: ptr::null(),
      waitSemaphoreCount: 1,
      pWaitSemaphores: waits.as_ptr(),
      swapchainCount: 1,
      pSwapchains: swapchains.as_ptr(),
      pImageIndices: indices.as_ptr(),
      pResults: &mut result,
    };
    // SAFETY: 队列/交换链/信号量句柄有效；`info` 及其指向的四个数组都活到调用结束。
    let code = unsafe { (device.fns().queuePresent)(device.queue().handle(), &info) };
    match code {
      VK_SUCCESS | VK_SUBOPTIMAL_KHR => Ok(()),
      VK_ERROR_OUT_OF_DATE_KHR => Err(GpuError::Unsupported("呈现时交换链已过期（OUT_OF_DATE，本轮不重建）")),
      other => Err(GpuError::Vk(other)),
    }
  }
}

/// 从 surface 取它所在实例的句柄（`surface` 内部持有）。
fn instanceOf(surface: &Surface) -> VkInstance {
  surface.instanceHandle()
}

/// 从 surface 取它解析好的扩展入口表里的 `vkGetInstanceProcAddr`。
fn gpaOf(
  surface: &Surface,
) -> unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const std::ffi::c_void {
  surface.getInstanceProcAddr()
}

/// 取回交换链图像表。
fn fetchImages(device: VkDevice, swapchain: VkSwapchainKHR, fns: &SwapchainFns) -> Result<Vec<VkImage>, GpuError> {
  let mut count: u32 = 0;
  // SAFETY: 句柄有效；第三/四参 null+0 = 只问数量。
  let code = unsafe { (fns.getSwapchainImages)(device, swapchain, &mut count, ptr::null_mut()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  if count == 0 {
    return Err(GpuError::Unsupported("交换链报告 0 张图像"));
  }
  let mut images = vec![VkImage::NULL; count as usize];
  // SAFETY: 缓冲区长度等于刚问到的张数。
  let code = unsafe { (fns.getSwapchainImages)(device, swapchain, &mut count, images.as_mut_ptr()) };
  if code != VK_SUCCESS && code != VK_INCOMPLETE {
    return Err(GpuError::Vk(code));
  }
  images.truncate((count as usize).min(images.len()));
  Ok(images)
}

// - 作用：是什么
// - 参数：（Option<(u32, u32)>，current：可选值）；（(u32, u32)，requested：值）；（((u32, u32), (u32, u32))，bounds：值）
// - 返回：（Result<(u32, u32), GpuError>，结果结果）
// - 常见使用方法：`swapchain::pickExtent(current, requested, bounds)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn pickExtent( current: Option<(u32, u32)>, requested: (u32, u32), bounds: ((u32, u32), (u32, u32)), ) -> Result<(u32, u32), GpuError> {
  let ((min_w, min_h), (maxW, maxH)) = bounds;
  let (w, h) = match current {
    Some(extent) => extent,
    None => {
      // 请求 0 = 窗口最小化：不许夹成 1 硬建一条 1×1 的链，直接报。
      if requested.0 == 0 || requested.1 == 0 {
        return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本轮不重建）"));
      }
      (requested.0.clamp(min_w, maxW), requested.1.clamp(min_h, maxH))
    }
  };
  if w == 0 || h == 0 {
    return Err(GpuError::Unsupported("交换链尺寸为 0（窗口最小化？本轮不重建）"));
  }
  Ok((w, h))
}

// - 作用：是什么
// - 参数：（&[(i32, i32)]，formats：借用）
// - 返回：（(i32, i32)，值结果）
// - 常见使用方法：`swapchain::pickFormat(formats)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn pickFormat(formats: &[(i32, i32)]) -> (i32, i32) {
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

// - 作用：是什么
// - 参数：（VkFormat，format：交换链格式）
// - 返回：（&'static str，格式名）
// - 常见使用方法：`swapchain::formatName(format)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn formatName(format: i32) -> &'static str {
  match format {
    VK_FORMAT_B8G8R8A8_UNORM => "B8G8R8A8_UNORM",
    VK_FORMAT_B8G8R8A8_SRGB => "B8G8R8A8_SRGB",
    _ => "其它 VkFormat",
  }
}

#[cfg(test)]
#[path = "../tests_src/swapchain__tests.rs"]
mod tests;
