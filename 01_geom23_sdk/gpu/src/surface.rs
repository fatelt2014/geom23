// USD 符合性待核：未过契约 §21 三闸
//! 是什么：原生窗口 surface。
//! 参数和返回：由窗口句柄创建 surface，并读回能力表。
//! 一般用法：交换链的尺寸与张数都从能力表取，不写死。
//! 用在案例：3D 案例 的窗口上屏

use std::ffi::c_void;
use std::ptr;

use geom23_platform::window::NativeHandle;

use crate::adapter::Adapter;
use crate::ffi::vulkan::{
    SurfaceFns, VkInstance, VkSurfaceCapabilitiesKHR, VkSurfaceKHR, VkWin32SurfaceCreateInfoKHR,
    EXTENT_UNSPECIFIED, VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR, VK_SUCCESS,
};
use crate::instance::Instance;
use crate::GpuError;

/// surface 能力摘要：swapchain 建链时真正要读的四个数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceCaps {
    /// 驱动要求的最小交换链张数（通常 2；`0` 表示不限制）。
    pub min_image_count: u32,
    /// 最大张数（`0` 表示不限制）。
    pub max_image_count: u32,
    /// 建议的交换链尺寸（物理像素）；`None` = 驱动说「由实现定」（即 `currentExtent == 0xFFFFFFFF`）。
    pub current_extent: Option<(u32, u32)>,
    /// 数组层数上限（2D 视口恒为 1）。
    pub max_image_array_layers: u32,
    /// 驱动允许的最小图像尺寸（`currentExtent` 是哨兵时用来夹请求值）。
    pub min_image_extent: (u32, u32),
    /// 驱动允许的最大图像尺寸。
    pub max_image_extent: (u32, u32),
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
    /// 是什么：从平台原生句柄建 surface。
    /// 参数：`instance` —— 已请求 `VK_KHR_surface` + `VK_KHR_win32_surface` 的实例；
    ///   `handle` —— `Frame::native_handle()` / `Canvas::native_handle()` 的返回值。
    /// 返回：`Ok(Surface)`；`GpuError::Unsupported(..)` = 句柄不是 Win32 / 实例没请求扩展 /
    ///   驱动没导出扩展入口；`GpuError::Vk(code)` = `vkCreateWin32SurfaceKHR` 的失败码。
    /// 用在哪：GPU 装配点拿到 `Frame` 之后的第一步（P3 的 swapchain 以它为输入）。
    pub fn from_handle(instance: &Instance, handle: NativeHandle) -> Result<Self, GpuError> {
        let (hwnd, hinstance) = win32_handles(handle)?;
        if !instance.has_win32_surface() {
            return Err(GpuError::Unsupported(
                "建实例时没有请求 VK_KHR_win32_surface 扩展",
            ));
        }
        let fns = SurfaceFns::load(instance.handle(), instance.fns().get_instance_proc_addr).map_err(
            |missing| {
                GpuError::Unsupported(match missing {
                    "vkCreateWin32SurfaceKHR" => {
                        "驱动没有导出 vkCreateWin32SurfaceKHR（VK_KHR_win32_surface 不可用）"
                    }
                    _ => "surface 扩展入口缺失",
                })
            },
        )?;

        let create_info = VkWin32SurfaceCreateInfoKHR {
            s_type: VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR,
            p_next: ptr::null(),
            flags: 0,
            hinstance,
            hwnd,
        };
        let mut surface = VkSurfaceKHR::NULL;
        // SAFETY: `instance` 由调用方持有且有效；`create_info` 是本栈上的值、活到调用结束；
        // 结构体布局有 `ffi::vulkan` 的字节数断言兜着；两个句柄由平台层保证属于本进程当前窗口。
        let code = unsafe {
            (fns.create_win32_surface)(instance.handle(), &create_info, ptr::null(), &mut surface)
        };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if surface.is_null() {
            return Err(GpuError::Unsupported(
                "vkCreateWin32SurfaceKHR 报成功但句柄为空",
            ));
        }
        Ok(Self {
            handle: surface,
            instance: instance.handle(),
            fns,
            gpa: instance.fns().get_instance_proc_addr,
        })
    }

    /// 实例句柄（`swapchain` 与 surface 必须同实例，取入口时要用）。
    pub(crate) fn instance_handle(&self) -> VkInstance {
        self.instance
    }

    /// 建本 surface 时取到的 `vkGetInstanceProcAddr`（`swapchain` 复用它解析扩展入口）。
    pub(crate) fn get_instance_proc_addr(
        &self,
    ) -> unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void {
        self.gpa
    }

    /// 是什么：底层句柄（P3 建 swapchain 要传）。
    /// 参数：无。
    /// 返回：`VkSurfaceKHR`。
    /// 用在哪：`swapchain` 的 `VkSwapchainCreateInfoKHR.surface`。
    pub fn handle(&self) -> VkSurfaceKHR {
        self.handle
    }

    /// 是什么：读回 surface 能力表。
    /// 参数：`adapter` —— 要在它上面呈现的那块物理设备（能力表是按「设备 + surface」问的）。
    /// 返回：`Ok(SurfaceCaps)`；`GpuError::Vk(code)` = 查询失败码。
    /// 用在哪：P3 建 swapchain 前算尺寸与张数；探针里核对「`currentExtent` 与客户区一致」。
    pub fn capabilities(&self, adapter: &Adapter) -> Result<SurfaceCaps, GpuError> {
        let mut raw = VkSurfaceCapabilitiesKHR::default();
        // SAFETY: `surface` 由本结构持有且有效；`adapter` 的物理设备句柄有效；
        // `raw` 是完整 52 字节落点（驱动写满整个结构）。
        let code = unsafe {
            (self.fns.get_physical_device_surface_capabilities)(
                adapter.physical_device(),
                self.handle,
                &mut raw,
            )
        };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(caps_from(&raw))
    }

    /// 是什么：驱动给这块 surface 支持的「格式 + 色彩空间」组合。
    /// 参数：`adapter` 同 [`Self::capabilities`]。
    /// 返回：`Ok(Vec<(format, color_space)>)`（至少一项）；`GpuError::Vk(code)` 查询失败码。
    /// 用在哪：`Swapchain::create` 挑呈现格式；探针打印。
    pub fn formats(&self, adapter: &Adapter) -> Result<Vec<(i32, i32)>, GpuError> {
        let mut count: u32 = 0;
        // SAFETY: `surface`/`adapter` 均有效；第三/四参为 null+0 = 只问数量。
        let code = unsafe {
            (self.fns.get_physical_device_surface_formats)(
                adapter.physical_device(),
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
        let mut raw = vec![
            crate::ffi::vulkan::VkSurfaceFormatKHR::default();
            count as usize
        ];
        // SAFETY: 缓冲区长度等于刚问到的数量，驱动最多写这么多。
        let code = unsafe {
            (self.fns.get_physical_device_surface_formats)(
                adapter.physical_device(),
                self.handle,
                &mut count,
                raw.as_mut_ptr(),
            )
        };
        if code != VK_SUCCESS && code != crate::ffi::vulkan::VK_INCOMPLETE {
            return Err(GpuError::Vk(code));
        }
        raw.truncate((count as usize).min(raw.len()));
        Ok(raw
            .iter()
            .map(|item| (item.format, item.color_space))
            .collect())
    }

    /// 是什么：驱动支持的呈现模式列表。
    /// 参数：`adapter` 同上。
    /// 返回：`Ok(Vec<i32>)`（Vulkan 规范保证至少含 `FIFO`）；`GpuError::Vk(code)` 失败码。
    /// 用在哪：`Swapchain::create` 里确认 `Fifo` 可用（规范要求必须有，但按实际报的为准）。
    pub fn present_modes(&self, adapter: &Adapter) -> Result<Vec<i32>, GpuError> {
        let mut count: u32 = 0;
        // SAFETY: 同 `formats`，只是问数量。
        let code = unsafe {
            (self.fns.get_physical_device_surface_present_modes)(
                adapter.physical_device(),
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
            (self.fns.get_physical_device_surface_present_modes)(
                adapter.physical_device(),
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

    /// 是什么：销毁 surface。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；**必须早于 `Instance::destroy`**，也必须在 swapchain 销毁之后。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且非空；`pAllocator` 为 null（默认分配器）。
        unsafe { (self.fns.destroy_surface)(self.instance, self.handle, ptr::null()) };
    }
}

/// 是什么：把 `NativeHandle` 拆成 Win32 的两个句柄。
/// 参数：`handle` —— 平台交出来的原生句柄。
/// 返回：`Ok((hwnd, hinstance))`；`NativeHandle::None` 与别的平台变体给 `Unsupported`。
/// 用在哪：`Surface::from_handle` 的第一跳；单测直接喂三种变体（**不需要真窗口**）。
pub(crate) fn win32_handles(handle: NativeHandle) -> Result<(*mut c_void, *mut c_void), GpuError> {
    match handle.win32() {
        Some((hwnd, hinstance)) => Ok((hwnd, hinstance)),
        None => Err(GpuError::Unsupported(match handle {
            NativeHandle::None => "窗口句柄为 None（画布背后没有系统窗口）",
            _ => "本轮只实现了 Win32 surface",
        })),
    }
}

/// 是什么：把驱动的原始能力表收成 [`SurfaceCaps`]。
/// 参数：`raw` —— `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` 的落点。
/// 返回：`SurfaceCaps`；`currentExtent` 任一维是 `0xFFFFFFFF` 就收成 `None`
///   （那是「由实现定」的哨兵，不是尺寸）。
/// 用在哪：`Surface::capabilities`；单测钉「哨兵值不是尺寸」这条。
pub(crate) fn caps_from(raw: &VkSurfaceCapabilitiesKHR) -> SurfaceCaps {
    SurfaceCaps {
        min_image_count: raw.min_image_count,
        max_image_count: raw.max_image_count,
        current_extent: if raw.current_extent.width == EXTENT_UNSPECIFIED
            || raw.current_extent.height == EXTENT_UNSPECIFIED
        {
            None
        } else {
            Some((raw.current_extent.width, raw.current_extent.height))
        },
        max_image_array_layers: raw.max_image_array_layers,
        min_image_extent: (raw.min_image_extent.width, raw.min_image_extent.height),
        max_image_extent: (raw.max_image_extent.width, raw.max_image_extent.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::vulkan::VkExtent2D;

    /// `currentExtent` 的哨兵值必须收成 `None`：拿 `0xFFFFFFFF` 去建交换链会当场崩。
    #[test]
    fn unspecified_extent_is_not_a_size() {
        let mut raw = VkSurfaceCapabilitiesKHR {
            min_image_count: 2,
            max_image_count: 0,
            current_extent: VkExtent2D {
                width: 2560,
                height: 1600,
            },
            min_image_extent: VkExtent2D {
                width: 1,
                height: 1,
            },
            max_image_extent: VkExtent2D {
                width: 16384,
                height: 16384,
            },
            max_image_array_layers: 1,
            supported_transforms: 0,
            current_transform: 0,
            supported_composite_alpha: 0,
            supported_usage_flags: 0,
        };
        let caps = caps_from(&raw);
        assert_eq!(caps.current_extent, Some((2560, 1600)));
        assert_eq!(caps.min_image_count, 2);
        assert_eq!(caps.max_image_array_layers, 1);

        raw.current_extent = VkExtent2D {
            width: EXTENT_UNSPECIFIED,
            height: EXTENT_UNSPECIFIED,
        };
        assert_eq!(
            caps_from(&raw).current_extent,
            None,
            "0xFFFFFFFF 表示由实现定，不是尺寸"
        );

        // 只有一维是哨兵：同样按「由实现定」处理，不取那一个真实维度当尺寸。
        raw.current_extent = VkExtent2D {
            width: 2560,
            height: EXTENT_UNSPECIFIED,
        };
        assert_eq!(caps_from(&raw).current_extent, None);
    }

    /// 句柄拆分：没有窗口/别的平台一律 `Unsupported`，不许拿空句柄去驱动。
    #[test]
    fn non_win32_handles_are_unsupported() {
        assert_eq!(
            win32_handles(NativeHandle::None).unwrap_err(),
            GpuError::Unsupported("窗口句柄为 None（画布背后没有系统窗口）")
        );
        let fake = 0x1234_usize as *mut c_void;
        assert_eq!(
            win32_handles(NativeHandle::Cocoa { ns_view: fake }).unwrap_err(),
            GpuError::Unsupported("本轮只实现了 Win32 surface")
        );
        assert_eq!(
            win32_handles(NativeHandle::Ohos {
                native_window: fake
            })
            .unwrap_err(),
            GpuError::Unsupported("本轮只实现了 Win32 surface")
        );
        // Win32 变体要原样取回两个句柄（P3 建交换链靠它）。
        let hwnd = 0xabcd_usize as *mut c_void;
        let hinstance = 0x400000_usize as *mut c_void;
        let (out_hwnd, out_hinstance) =
            win32_handles(NativeHandle::Win32 { hwnd, hinstance }).expect("Win32 必须取得出");
        assert_eq!(out_hwnd, hwnd);
        assert_eq!(out_hinstance, hinstance);
    }
}
