// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：原生窗口 surface。
//! 参数和返回：由窗口句柄创建 surface，并读回能力表。
//! 一般用法：交换链的尺寸与张数都从能力表取，不写死。
//! 用在案例：3D 案例 的窗口上屏

use std::ffi::c_void;
use std::ptr;

use crate::native::NativeHandle;

use crate::GpuError;
use crate::adapter::Adapter;
use crate::ffi::vulkan::{
  EXTENT_UNSPECIFIED, SurfaceFns, VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR, VK_SUCCESS, VkInstance,
  VkSurfaceCapabilitiesKHR, VkSurfaceKHR, VkWin32SurfaceCreateInfoKHR,
};
use crate::instance::Instance;

/// surface 能力摘要：swapchain 建链时真正要读的四个数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuSurfaceCaps {
  /// 驱动要求的最小交换链张数（通常 2；`0` 表示不限制）。
  pub minImageCount: u32,
  /// 最大张数（`0` 表示不限制）。
  pub maxImageCount: u32,
  /// 建议的交换链尺寸（物理像素）；`None` = 驱动说「由实现定」（即 `currentExtent == 0xFFFFFFFF`）。
  pub currentExtent: Option<(u32, u32)>,
  /// 数组层数上限（2D 视口恒为 1）。
  pub maxImageArrayLayers: u32,
  /// 驱动允许的最小图像尺寸（`currentExtent` 是哨兵时用来夹请求值）。
  pub minImageExtent: (u32, u32),
  /// 驱动允许的最大图像尺寸。
  pub maxImageExtent: (u32, u32),
}

/// 窗口 surface。
pub struct Surface {
  handle: VkSurfaceKHR,
  instance: VkInstance,
  fns: SurfaceFns,
  /// 建 surface 时从实例取的 `vkGetInstanceProcAddr`：`swapchain` 复用它解析自己的入口。
  gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
}

impl Surface {
  // - 作用：是什么
  // - 参数：（&Instance，instance：借用）；（NativeHandle，handle：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`surface::fromHandle(instance, handle)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fromHandle(instance: &Instance, handle: NativeHandle) -> Result<Self, GpuError> {
    let (hwnd, hinstance) = win32Handles(handle)?;
    if !instance.hasWin32Surface() {
      return Err(GpuError::Unsupported("建实例时没有请求 VK_KHR_win32_surface 扩展"));
    }
    let fns = SurfaceFns::load(instance.handle(), instance.fns().getInstanceProcAddr).map_err(|missing| {
      GpuError::Unsupported(match missing {
        "vkCreateWin32SurfaceKHR" => "驱动没有导出 vkCreateWin32SurfaceKHR（VK_KHR_win32_surface 不可用）",
        _ => "surface 扩展入口缺失",
      })
    })?;

    let createInfo = VkWin32SurfaceCreateInfoKHR {
      sType: VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR,
      pNext: ptr::null(),
      flags: 0,
      hinstance,
      hwnd,
    };
    let mut surface = VkSurfaceKHR::NULL;
    // SAFETY: `instance` 由调用方持有且有效；`create_info` 是本栈上的值、活到调用结束；
    // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；两个句柄由平台层保证属于本进程当前窗口。
    let code = unsafe { (fns.createWin32Surface)(instance.handle(), &createInfo, ptr::null(), &mut surface) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if surface.is_null() {
      return Err(GpuError::Unsupported("vkCreateWin32SurfaceKHR 报成功但句柄为空"));
    }
    Ok(Self {
      handle: surface,
      instance: instance.handle(),
      fns,
      gpa: instance.fns().getInstanceProcAddr,
    })
  }

  // - 作用：实例句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkInstance，值结果）
  // - 常见使用方法：`surface::instanceHandle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn instanceHandle(&self) -> VkInstance {
    self.instance
  }

  // - 作用：建本 surface 时取到的 vkGetInstanceProcAddr
  // - 参数：（&self，self：借用）
  // - 返回：（unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void，值结果）
  // - 常见使用方法：`surface::getInstanceProcAddr(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn getInstanceProcAddr( &self, ) -> unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void {
    self.gpa
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（VkSurfaceKHR，值结果）
  // - 常见使用方法：`surface::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkSurfaceKHR {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Adapter，adapter：借用）
  // - 返回：（Result<GpuSurfaceCaps, GpuError>，结果结果）
  // - 常见使用方法：`surface::capabilities(self, adapter)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn capabilities(&self, adapter: &Adapter) -> Result<GpuSurfaceCaps, GpuError> {
    let mut raw = VkSurfaceCapabilitiesKHR::default();
    // SAFETY: `surface` 由本结构持有且有效；`adapter` 的物理设备句柄有效；
    // `raw` 是完整 52 字节落点（驱动写满整个结构）。
    let code =
      unsafe { (self.fns.getPhysicalDeviceSurfaceCapabilities)(adapter.physicalDevice(), self.handle, &mut raw) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(capsFrom(&raw))
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Adapter，adapter：借用）
  // - 返回：（Result<Vec<(i32, i32)>, GpuError>，结果结果）
  // - 常见使用方法：`surface::formats(self, adapter)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn formats(&self, adapter: &Adapter) -> Result<Vec<(i32, i32)>, GpuError> {
    let mut count: u32 = 0;
    // SAFETY: `surface`/`adapter` 均有效；第三/四参为 null+0 = 只问数量。
    let code = unsafe {
      (self.fns.getPhysicalDeviceSurfaceFormats)(adapter.physicalDevice(), self.handle, &mut count, ptr::null_mut())
    };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if count == 0 {
      return Ok(Vec::new());
    }
    let mut raw = vec![crate::ffi::vulkan::VkSurfaceFormatKHR::default(); count as usize];
    // SAFETY: 缓冲区长度等于刚问到的数量，驱动最多写这么多。
    let code = unsafe {
      (self.fns.getPhysicalDeviceSurfaceFormats)(adapter.physicalDevice(), self.handle, &mut count, raw.as_mut_ptr())
    };
    if code != VK_SUCCESS && code != crate::ffi::vulkan::VK_INCOMPLETE {
      return Err(GpuError::Vk(code));
    }
    raw.truncate((count as usize).min(raw.len()));
    Ok(raw.iter().map(|item| (item.format, item.colorSpace)).collect())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Adapter，adapter：借用）
  // - 返回：（Result<Vec<i32>, GpuError>，结果结果）
  // - 常见使用方法：`surface::presentModes(self, adapter)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn presentModes(&self, adapter: &Adapter) -> Result<Vec<i32>, GpuError> {
    let mut count: u32 = 0;
    // SAFETY: 同 `formats`，只是问数量。
    let code = unsafe {
      (self.fns.getPhysicalDeviceSurfacePresentModes)(
        adapter.physicalDevice(),
        self.handle,
        &mut count,
        ptr::null_mut(),
      )
    };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if count == 0 {
      return Ok(Vec::new());
    }
    let mut modes: Vec<i32> = vec![0; count as usize];
    // SAFETY: 缓冲区长度等于刚问到的数量。
    let code = unsafe {
      (self.fns.getPhysicalDeviceSurfacePresentModes)(
        adapter.physicalDevice(),
        self.handle,
        &mut count,
        modes.as_mut_ptr(),
      )
    };
    if code != VK_SUCCESS && code != crate::ffi::vulkan::VK_INCOMPLETE {
      return Err(GpuError::Vk(code));
    }
    modes.truncate((count as usize).min(modes.len()));
    Ok(modes)
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Surface::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且非空；`pAllocator` 为 null（默认分配器）。
    unsafe { (self.fns.destroySurface)(self.instance, self.handle, ptr::null()) };
  }
}

// - 作用：是什么
// - 参数：（NativeHandle，handle：值）
// - 返回：（Result<(*mut c_void, *mut c_void), GpuError>，结果结果）
// - 常见使用方法：`surface::win32Handles(handle)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn win32Handles(handle: NativeHandle) -> Result<(*mut c_void, *mut c_void), GpuError> {
  match handle.win32() {
    Some((hwnd, hinstance)) => Ok((hwnd, hinstance)),
    None => Err(GpuError::Unsupported(match handle {
      NativeHandle::None => "窗口句柄为 None（画布背后没有系统窗口）",
      _ => "本轮只实现了 Win32 surface",
    })),
  }
}

// - 作用：是什么
// - 参数：（&VkSurfaceCapabilitiesKHR，raw：借用）
// - 返回：（GpuSurfaceCaps，值结果）
// - 常见使用方法：`surface::capsFrom(raw)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn capsFrom(raw: &VkSurfaceCapabilitiesKHR) -> GpuSurfaceCaps {
  GpuSurfaceCaps {
    minImageCount: raw.minImageCount,
    maxImageCount: raw.maxImageCount,
    currentExtent: if raw.currentExtent.width == EXTENT_UNSPECIFIED || raw.currentExtent.height == EXTENT_UNSPECIFIED {
      None
    } else {
      Some((raw.currentExtent.width, raw.currentExtent.height))
    },
    maxImageArrayLayers: raw.maxImageArrayLayers,
    minImageExtent: (raw.minImageExtent.width, raw.minImageExtent.height),
    maxImageExtent: (raw.maxImageExtent.width, raw.maxImageExtent.height),
  }
}

#[cfg(test)]
#[path = "../tests_src/surface__tests.rs"]
mod tests;
