// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Vulkan 手写声明与函数表。
//! 参数和返回：常量、结构体与函数指针类型，以及加载后的函数表。
//! 一般用法：按实际用到的入口逐个声明，不用就补。
//! 用在案例：3D 案例 的 Vulkan 通路

#![allow(non_snake_case)]

use std::ffi::c_void;

use geom23_platform::dynamic_lib::Library;

/// `VkResult`：0 成功、负数失败。本 crate 只用到下面这几个码，其余按原样透传。
pub type VkResult = i32;

/// 成功。
pub const VK_SUCCESS: VkResult = 0;
/// 枚举/查询没做完（还有更多）：`vkEnumeratePhysicalDevices` 的第二种成功返回。
pub const VK_INCOMPLETE: VkResult = 5;
/// 主机内存不足。
pub const VK_ERROR_OUT_OF_HOST_MEMORY: VkResult = -1;
/// 实例/设备初始化失败（驱动在，但建不出来）。
pub const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3;
/// 请求的扩展不存在（层/扩展清单写错）。
pub const VK_ERROR_EXTENSION_NOT_PRESENT: VkResult = -7;
/// 请求的层不存在。
pub const VK_ERROR_LAYER_NOT_PRESENT: VkResult = -8;
/// 装的不是 ICD 加载器（常见于只装了 GLES 的机器）。
pub const VK_ERROR_INCOMPATIBLE_DRIVER: VkResult = -9;

/// `VkStructureType` 里本轮用到的四个。
pub const VK_STRUCTURE_TYPE_APPLICATION_INFO: i32 = 0;
pub const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: i32 = 1;
pub const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: i32 = 2;
pub const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: i32 = 3;

/// 队列族能力位：图形。
pub const VK_QUEUE_GRAPHICS_BIT: u32 = 0x0000_0001;
/// 队列族能不能跑计算（`vkCmdDispatch`）。**图形族通常也带这一位，但规范不保证**，
/// 所以 `device` 建队列前必须看它，不能按「图形族一定能 compute」默认。
pub const VK_QUEUE_COMPUTE_BIT: u32 = 0x0000_0002;

/// `VkPhysicalDeviceType` 五个取值（映射到 `adapter::DeviceKind`）。
pub const VK_PHYSICAL_DEVICE_TYPE_OTHER: i32 = 0;
pub const VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU: i32 = 1;
pub const VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: i32 = 2;
pub const VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU: i32 = 3;
pub const VK_PHYSICAL_DEVICE_TYPE_CPU: i32 = 4;

/// 本 crate 上送驱动的最小版本：Vulkan 1.0。
///
/// 为什么不是 1.3：这一轮只用 1.0 的核心入口（建实例、列卡、建设备），
/// 报高版本只会让驱动开更多它自己才用得上的路径；等真要用 1.x 特性时再抬。
pub const VK_API_VERSION_1_0: u32 = 1 << 22;

/// 按 Vulkan 的 `VK_MAKE_VERSION` 口径拼一个版本号（返回值可直接给人看三段）。
pub const fn make_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// 拆版本号：`(major, minor, patch)`。面板要的是三段十进制，不是编码值。
pub const fn split_version(version: u32) -> (u32, u32, u32) {
    (
        (version >> 22) & 0x3FF,
        (version >> 12) & 0x3FF,
        version & 0xFFF,
    )
}

/// 句柄包装：`#[repr(transparent)]` 的 `usize`。
///
/// Vulkan 的可分发句柄在 32 位平台上也是指针宽度，`usize` 正好；
/// 强类型是为了让「把 `VkDevice` 传给要 `VkInstance` 的入口」变成编译错误。
macro_rules! vk_handle {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
        #[repr(transparent)]
        pub struct $name(pub usize);

        impl $name {
            /// 空句柄（Vulkan 的 `VK_NULL_HANDLE` 就是全 0）。
            pub const NULL: Self = Self(0);

            /// 是不是空句柄。**每个入口返回之后都要判**，不许拿空句柄继续用。
            pub fn is_null(self) -> bool {
                self.0 == 0
            }
        }
    };
}

vk_handle!(VkInstance, "实例句柄：`vkCreateInstance` 产出，`vkDestroyInstance` 回收。");
vk_handle!(VkPhysicalDevice, "物理设备句柄：由枚举得到，**不归调用方销毁**（随实例消失）。");
vk_handle!(VkDevice, "逻辑设备句柄：`vkCreateDevice` 产出，`vkDestroyDevice` 回收。");
vk_handle!(VkQueue, "队列句柄：由 `vkGetDeviceQueue` 取，**不归调用方销毁**（随设备消失）。");

/// 应用信息。只填三个标识 + 上送版本，其余（`engineVersion` 等）保持 0。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkApplicationInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    /// 应用名（UTF-8，NUL 结尾）；`None` 时给空串指针。
    pub p_application_name: *const std::ffi::c_char,
    pub application_version: u32,
    pub p_engine_name: *const std::ffi::c_char,
    pub engine_version: u32,
    /// 上送的实例级版本（[`VK_API_VERSION_1_0`]）。
    pub api_version: u32,
}

/// 实例创建参数。**本轮不启用任何层与扩展**（没有 surface，扩展一个都不需要）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkInstanceCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub p_application_info: *const VkApplicationInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const std::ffi::c_char,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const std::ffi::c_char,
}

/// 物理设备属性的**前 292 字节**（到 `pipelineCacheUUID` 为止）。
///
/// 为什么不把整结构抄全：`VkPhysicalDeviceProperties` 在这三个字段之后还有
/// `VkPhysicalDeviceLimits`（512 字节）与 `VkPhysicalDeviceSparseProperties`（20 字节），
/// 一百多个字段逐条手抄的收益为零、抄错一处的代价是驱动写越界。所以：
/// 前缀按字段声明（要读的都在这里），余下 532 字节用
/// [`VkPhysicalDevicePropertiesStorage`] 的 `limits_and_sparse` 原样留着，
/// 等 `caps` 真要用限制表时再按 `#[repr(C)]` 逐段补上（那时有 `caps` 的用例兜着）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPhysicalDeviceProperties {
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    /// `VkPhysicalDeviceType`（[`VK_PHYSICAL_DEVICE_TYPE_*`]）。
    pub device_type: i32,
    /// 设备名，`char[256]`，尾部用 0 填充——用时必须去尾零（见 [`Self::name_bytes`]）。
    pub device_name: [u8; 256],
    pub pipeline_cache_uuid: [u8; 16],
}

impl VkPhysicalDeviceProperties {
    /// 设备名字节（含尾部零）。去尾零由调用方做（`adapter::decode_device_name`）。
    pub fn name_bytes(&self) -> &[u8] {
        &self.device_name
    }
}

/// 给 `vkGetPhysicalDeviceProperties` 的**完整**落点：前缀 + `limits`(512) + `sparse`(20)。
///
/// 必须整块传进去：驱动写的是完整的 `VkPhysicalDeviceProperties`（64 位下 824 字节），
/// 只给 292 字节的缓冲会让它写越界。字节数在文末 `tests` 里钉死。
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub struct VkPhysicalDevicePropertiesStorage {
    pub prefix: VkPhysicalDeviceProperties,
    /// `VkPhysicalDeviceLimits`（512）+ `VkPhysicalDeviceSparseProperties`（20），本轮不解读。
    limits_and_sparse: [u8; 512 + 20],
}

impl VkPhysicalDevicePropertiesStorage {
    /// 全零起步（驱动会整块填，但零起步让「驱动没填满」也可读）。
    pub const fn zeroed() -> Self {
        Self {
            prefix: VkPhysicalDeviceProperties {
                api_version: 0,
                driver_version: 0,
                vendor_id: 0,
                device_id: 0,
                device_type: 0,
                device_name: [0; 256],
                pipeline_cache_uuid: [0; 16],
            },
            limits_and_sparse: [0; 512 + 20],
        }
    }
}

/// 三维尺寸（`VkExtent3D`）：队列族的 `minImageTransferGranularity` 用它。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkExtent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

/// 队列族属性：本轮只读 `queue_flags` 与 `queue_count`（判图形队列族）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkQueueFamilyProperties {
    /// 能力位集（[`VK_QUEUE_GRAPHICS_BIT`] 等）。
    pub queue_flags: u32,
    pub queue_count: u32,
    pub timestamp_valid_bits: u32,
    pub min_image_transfer_granularity: VkExtent3D,
}

impl VkQueueFamilyProperties {
    /// 这个队列族会不会画图。
    pub fn has_graphics(&self) -> bool {
        self.queue_flags & VK_QUEUE_GRAPHICS_BIT != 0
    }

    /// 这个队列族能不能跑计算（`vkCmdDispatch` / `vkCmdCopyBuffer` 之外的 compute 命令）。
    pub fn has_compute(&self) -> bool {
        self.queue_flags & VK_QUEUE_COMPUTE_BIT != 0
    }
}

/// 设备队列创建参数（一个族、一个队列、优先级 1.0）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDeviceQueueCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub queue_family_index: u32,
    pub queue_count: u32,
    /// `queue_count` 个 `f32`（0.0..=1.0）。
    pub p_queue_priorities: *const f32,
}

/// 逻辑设备创建参数。`p_enabled_features` 传空：本轮不要任何可选特性。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDeviceCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub queue_create_info_count: u32,
    pub p_queue_create_infos: *const VkDeviceQueueCreateInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const std::ffi::c_char,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const std::ffi::c_char,
    /// `const VkPhysicalDeviceFeatures*`；空 = 全关。
    pub p_enabled_features: *const c_void,
}

/// 实例级扩展名：所有 surface 都得先有这个。
pub const VK_KHR_SURFACE_EXTENSION_NAME: &str = "VK_KHR_surface";
/// Windows 平台的 surface 扩展名（`vkCreateWin32SurfaceKHR` 靠它）。
pub const VK_KHR_WIN32_SURFACE_EXTENSION_NAME: &str = "VK_KHR_win32_surface";
/// `VK_KHR_swapchain` 扩展名（P3 用；P2 只登记名字，不请求）。
pub const VK_KHR_SWAPCHAIN_EXTENSION_NAME: &str = "VK_KHR_swapchain";

/// 一条设备扩展（`VkExtensionProperties`，260 字节：256 字节名 + `u32` 版本）。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtensionProperties {
    /// NUL 结尾的扩展名，尾部补零。
    pub extension_name: [u8; 256],
    pub spec_version: u32,
}

impl VkExtensionProperties {
    /// 扩展名（截到第一个 NUL）。
    pub fn name(&self) -> &str {
        let end = self
            .extension_name
            .iter()
            .position(|b| *b == 0)
            .unwrap_or(self.extension_name.len());
        core::str::from_utf8(&self.extension_name[..end]).unwrap_or("")
    }
}

/// 硬件光追必需的三条设备扩展（缺一条就不请求，能力位如实为假）。
pub const RAY_TRACING_EXTENSIONS: [&str; 3] = [
    "VK_KHR_acceleration_structure",
    "VK_KHR_ray_query",
    "VK_KHR_deferred_host_operations",
];

/// `VkStructureType`：`VkWin32SurfaceCreateInfoKHR`（KHR 段编号）。
pub const VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR: i32 = 1_000_009_000;

/// 二维尺寸（`VkExtent2D`）：surface 的 `currentExtent` 就是它。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkExtent2D {
    pub width: u32,
    pub height: u32,
}

/// `VkExtent2D` 里的「由 swapchain 决定」哨兵值（`0xFFFFFFFF`）。
///
/// 判读口径：`currentExtent.width == u32::MAX` 表示「窗口贴满屏幕/尺寸由实现定」，
/// **不是**一个真实宽度，拿它做除零会直接崩。
pub const EXTENT_UNSPECIFIED: u32 = u32::MAX;

/// Win32 surface 的创建参数：`hwnd` / `hinstance` 从
/// `platform::window::NativeHandle::win32()` 原样搬过来。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkWin32SurfaceCreateInfoKHR {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub hinstance: *mut c_void,
    pub hwnd: *mut c_void,
}

/// surface 能力表（`vkGetPhysicalDeviceSurfaceCapabilitiesKHR` 的落点）。
///
/// 只声明真用到的四个字段之外的部分也照样补齐：驱动写的是整个结构（52 字节），
/// 少声明一个字段就会写越界。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkSurfaceCapabilitiesKHR {
    pub min_image_count: u32,
    pub max_image_count: u32,
    /// 建议的交换链尺寸；[`EXTENT_UNSPECIFIED`] = 由实现决定。
    pub current_extent: VkExtent2D,
    pub min_image_extent: VkExtent2D,
    pub max_image_extent: VkExtent2D,
    pub max_image_array_layers: u32,
    pub supported_transforms: u32,
    pub current_transform: i32,
    pub supported_composite_alpha: u32,
    pub supported_usage_flags: u32,
}

vk_handle!(VkSurfaceKHR, "surface 句柄：`vkCreateWin32SurfaceKHR` 产出，`vkDestroySurfaceKHR` 回收。");

/// `VkStructureType`：`VkSwapchainCreateInfoKHR`（KHR 段编号，M2 用）。
pub const VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR: i32 = 1_000_001_000;

/// `VkFormat`：本轮只认这两个呈现格式（其余按驱动报的第一个用，只影响色彩不做假设）。
pub const VK_FORMAT_B8G8R8A8_UNORM: i32 = 44;
/// 同上，sRGB 变体。
pub const VK_FORMAT_B8G8R8A8_SRGB: i32 = 50;

/// `VkFormat`：离屏与贴图用的其余格式（编号取自 Vulkan 规范的 `VkFormat` 枚举，顺序即编号）。
pub const VK_FORMAT_R8_UNORM: i32 = 9;
pub const VK_FORMAT_R8G8_UNORM: i32 = 16;
pub const VK_FORMAT_R8G8B8A8_UNORM: i32 = 37;
pub const VK_FORMAT_R8G8B8A8_SRGB: i32 = 43;
pub const VK_FORMAT_R16G16B16A16_SFLOAT: i32 = 97;
pub const VK_FORMAT_D24_UNORM_S8_UINT: i32 = 129;

/// `VkColorSpaceKHR`：标准 sRGB 非线性。
pub const VK_COLOR_SPACE_SRGB_NONLINEAR_KHR: i32 = 0;

/// `VkPresentModeKHR`：先进先出（= 垂直同步）。**FIFO 是 Vulkan 规范要求实现必须支持的唯一模式**。
pub const VK_PRESENT_MODE_FIFO_KHR: i32 = 2;
/// `VkPresentModeKHR`：立即（可能撕裂）。
pub const VK_PRESENT_MODE_IMMEDIATE_KHR: i32 = 0;
/// `VkPresentModeKHR`：信箱（FIFO 不够时丢弃旧帧）。
pub const VK_PRESENT_MODE_MAILBOX_KHR: i32 = 1;

/// `VkCompositeAlphaFlagBitsKHR`：不透明（窗口不透明时最常用）。
pub const VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR: u32 = 0x0000_0001;

/// `VkImageUsageFlagBits`：颜色附件（交换链图像的常规用法）。
pub const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: u32 = 0x0000_0010;

/// `VkSharingMode`：独占（单队列族时唯一合法取值）。
pub const VK_SHARING_MODE_EXCLUSIVE: i32 = 0;

/// `VkSurfaceTransformFlagBitsKHR`：不变换（桌面窗口的常规取值）。
pub const VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR: u32 = 0x0000_0001;

/// `VkBool32` 的 `true`。
pub const VK_TRUE: u32 = 1;

/// 一个 surface 支持的「格式 + 色彩空间」组合（`VkSurfaceFormatKHR`，8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VkSurfaceFormatKHR {
    /// `VkFormat`。
    pub format: i32,
    /// `VkColorSpaceKHR`。
    pub color_space: i32,
}

/// 交换链创建参数（`VkSwapchainCreateInfoKHR`，104 字节）。
///
/// 本轮只填桌面窗口的常规组合：不透明、`EXCLUSIVE`、不变换、`Fifo`、裁剪开启。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSwapchainCreateInfoKHR {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub surface: VkSurfaceKHR,
    pub min_image_count: u32,
    pub image_format: i32,
    pub image_color_space: i32,
    pub image_extent: VkExtent2D,
    pub image_array_layers: u32,
    pub image_usage: u32,
    pub image_sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub pre_transform: u32,
    pub composite_alpha: u32,
    pub present_mode: i32,
    pub clipped: u32,
    pub old_swapchain: VkSwapchainKHR,
}

vk_handle!(VkSwapchainKHR, "交换链句柄：`vkCreateSwapchainKHR` 产出，`vkDestroySwapchainKHR` 回收。");
vk_handle!(VkImage, "图像句柄：交换链的图像由 `vkGetSwapchainImagesKHR` 交出，**不归调用方销毁**。");

/// 交换链的三个扩展入口（M2）。
#[derive(Clone, Copy)]
pub struct SwapchainFns {
    pub create_swapchain: unsafe extern "system" fn(
        VkDevice,
        *const VkSwapchainCreateInfoKHR,
        *const c_void,
        *mut VkSwapchainKHR,
    ) -> VkResult,
    pub get_swapchain_images: unsafe extern "system" fn(
        VkDevice,
        VkSwapchainKHR,
        *mut u32,
        *mut VkImage,
    ) -> VkResult,
    pub destroy_swapchain: unsafe extern "system" fn(VkDevice, VkSwapchainKHR, *const c_void),
}

impl SwapchainFns {
    /// 是什么：经 `vkGetInstanceProcAddr` 取交换链的三个入口（设备级扩展，但入口仍按实例取）。
    /// 参数：`instance` 实例句柄；`gpa` 入口表里的 `vkGetInstanceProcAddr`。
    /// 返回：`Ok` = 三个齐全；`Err(入口名)` = 缺哪个（多半是设备建时没开 `VK_KHR_swapchain`）。
    /// 用在哪：`Swapchain::create` 的第一道门。
    pub fn load(
        instance: VkInstance,
        gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            create_swapchain: resolve(instance, gpa, "vkCreateSwapchainKHR")?,
            get_swapchain_images: resolve(instance, gpa, "vkGetSwapchainImagesKHR")?,
            destroy_swapchain: resolve(instance, gpa, "vkDestroySwapchainKHR")?,
        })
    }
}

// ── M3：清屏 + 呈现（命令池 / 屏障 / 清色 / 信号 / 围栏 / 提交 / 呈现）──────

/// `VkStructureType`：M3 用到的七个。
pub const VK_STRUCTURE_TYPE_SUBMIT_INFO: i32 = 4;
pub const VK_STRUCTURE_TYPE_FENCE_CREATE_INFO: i32 = 8;
pub const VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: i32 = 9;
pub const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: i32 = 39;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: i32 = 40;
pub const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: i32 = 42;
pub const VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: i32 = 45;
pub const VK_STRUCTURE_TYPE_PRESENT_INFO_KHR: i32 = 1_000_001_001;

/// 是什么：`VkResult` 原码 → 名字（日志/探针里要写「码 + 名」，只写数字等于没报）。
/// 参数：`code` —— 任意 `VkResult`。
/// 返回：`"VK_SUCCESS"` 等短名；没登记的原码给 `"VK_UNKNOWN_RESULT"`。
/// 用在哪：`gpu_probe` 失败行、`GpuError::Vk` 的排错输出。
pub fn vk_result_name(code: VkResult) -> &'static str {
    match code {
        VK_SUCCESS => "VK_SUCCESS",
        1 => "VK_NOT_READY",
        VK_TIMEOUT => "VK_TIMEOUT",
        VK_INCOMPLETE => "VK_INCOMPLETE",
        -1 => "VK_ERROR_OUT_OF_HOST_MEMORY",
        -2 => "VK_ERROR_OUT_OF_DEVICE_MEMORY",
        -3 => "VK_ERROR_INITIALIZATION_FAILED",
        -4 => "VK_ERROR_DEVICE_LOST",
        -5 => "VK_ERROR_MEMORY_MAP_FAILED",
        -6 => "VK_ERROR_LAYER_NOT_PRESENT",
        -7 => "VK_ERROR_EXTENSION_NOT_PRESENT",
        -8 => "VK_ERROR_FEATURE_NOT_PRESENT",
        -9 => "VK_ERROR_INCOMPATIBLE_DRIVER",
        -10 => "VK_ERROR_TOO_MANY_OBJECTS",
        -11 => "VK_ERROR_FORMAT_NOT_SUPPORTED",
        -12 => "VK_ERROR_FRAGMENTED_POOL",
        -13 => "VK_ERROR_UNKNOWN",
        VK_SUBOPTIMAL_KHR => "VK_SUBOPTIMAL_KHR",
        VK_ERROR_OUT_OF_DATE_KHR => "VK_ERROR_OUT_OF_DATE_KHR",
        -1_000_000_000 => "VK_ERROR_SURFACE_LOST_KHR",
        _ => "VK_UNKNOWN_RESULT",
    }
}

/// `VkImageLayout`：清屏链路用到的三个。
pub const VK_IMAGE_LAYOUT_UNDEFINED: i32 = 0;
pub const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: i32 = 7;
/// `VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL`：`vkCmdCopyImageToBuffer` 的源布局。
pub const VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: i32 = 6;
pub const VK_IMAGE_LAYOUT_PRESENT_SRC_KHR: i32 = 1_000_001_002;

/// `VkImageAspectFlagBits`：颜色。
pub const VK_IMAGE_ASPECT_COLOR_BIT: u32 = 0x0000_0001;
/// `VkImageUsageFlagBits`：传输目标（`vkCmdClearColorImage` 要求）。
pub const VK_IMAGE_USAGE_TRANSFER_DST_BIT: u32 = 0x0000_0002;
/// `VkImageUsageFlagBits`：传输源（`vkCmdCopyImageToBuffer` 要求；交换链建链时必须声明）。
pub const VK_IMAGE_USAGE_TRANSFER_SRC_BIT: u32 = 0x0000_0001;

/// `VkPipelineStageFlagBits`：屏障两端用到的三段。
pub const VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 0x0000_0001;
pub const VK_PIPELINE_STAGE_TRANSFER_BIT: u32 = 0x0000_1000;
pub const VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT: u32 = 0x0000_2000;

/// `VkAccessFlagBits`：写传输目标 / 读传输源 / 读（呈现）。
pub const VK_ACCESS_TRANSFER_WRITE_BIT: u32 = 0x0000_1000;
pub const VK_ACCESS_TRANSFER_READ_BIT: u32 = 0x0000_0800;
pub const VK_ACCESS_MEMORY_READ_BIT: u32 = 0x0000_8000;

// ---- M4：渲染通道 / 图形管线（数字取自 Vulkan 头文件，改一个就是驱动乱读） ----
pub const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: i32 = 2;
pub const VK_IMAGE_VIEW_TYPE_2D: i32 = 1;
pub const VK_COMPONENT_SWIZZLE_IDENTITY: i32 = 0;
pub const VK_ATTACHMENT_LOAD_OP_CLEAR: i32 = 1;
pub const VK_ATTACHMENT_LOAD_OP_DONT_CARE: i32 = 2;
pub const VK_ATTACHMENT_STORE_OP_STORE: i32 = 0;
pub const VK_ATTACHMENT_STORE_OP_DONT_CARE: i32 = 1;
pub const VK_BLEND_FACTOR_ZERO: i32 = 0;
/// 标准 alpha 混合要的三个因子（`GraphicsPipelineDesc::blend` 走它就是这组）。
pub const VK_BLEND_FACTOR_ONE: i32 = 1;
pub const VK_BLEND_FACTOR_SRC_ALPHA: i32 = 6;
pub const VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: i32 = 7;
pub const VK_BLEND_OP_ADD: i32 = 0;
pub const VK_LOGIC_OP_CLEAR: i32 = 0;
pub const VK_PIPELINE_BIND_POINT_GRAPHICS: i32 = 0;
pub const VK_SUBPASS_CONTENTS_INLINE: u32 = 0;
pub const VK_SUBPASS_EXTERNAL: u32 = u32::MAX;
pub const VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT: u32 = 0x0000_0400;
pub const VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0100;
/// 深度附件写入发生的两个阶段（`VkPipelineStageFlagBits`）与它对应的访问位。
pub const VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT: u32 = 0x0000_1000;
pub const VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT: u32 = 0x0000_2000;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT: u32 = 0x0000_0200;
pub const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0400;
pub const VK_COMPARE_OP_LESS_OR_EQUAL: i32 = 3;
/// 深度比较：`>=`。反向 Z（近 = 1）下的**唯一正确**算子（`11` §四）。
///
/// 值必须是 **6**：`VkCompareOp` 是 `NEVER=0, LESS=1, EQUAL=2, LESS_OR_EQUAL=3,
/// GREATER=4, NOT_EQUAL=5, GREATER_OR_EQUAL=6, ALWAYS=7`。这里曾写成 `4`（那是 `GREATER`），
/// 差一位就让整条 GPU 链的深度方向与 `11` §四 的「大 = 近」对不上——症状是**远景盖住近景**，
/// 而 CPU 软光栅同帧正确，于是六个案例看起来「各错各的」。
pub const VK_COMPARE_OP_GREATER_OR_EQUAL: i32 = 6;
pub const VK_FORMAT_D32_SFLOAT: i32 = 126;
pub const VK_SHADER_STAGE_VERTEX_BIT: i32 = 0x0000_0001;
pub const VK_SHADER_STAGE_FRAGMENT_BIT: i32 = 0x0000_0010;
pub const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: i32 = 3;
/// `VK_FORMAT_R32G32B32_SFLOAT`：顶点属性三通道 f32（12 字节）。
///
/// 值 106 是 `VkFormat` 枚举里的位置，**不是**本仓自定的位标志；写错驱动直接判管线无效。
pub const VK_FORMAT_R32G32B32_SFLOAT: i32 = 106;
/// `VK_INDEX_TYPE_UINT32`：下标 4 字节。`u16` 是 0，写成 0 会让 `u32` 下标被当半字读 → 花屏。
///
/// **值是 1，不是 `1000265000`**——后者是 `VK_INDEX_TYPE_UINT8_EXT`（扩展枚举，未协商
/// `VK_EXT_index_type_uint8` 时驱动按未定义处理：冒烟里表现为「索引绘制整帧只剩清色」，
/// 与「顶点取数坏了」长得一模一样，实际一个像素都没光栅化）。
pub const VK_INDEX_TYPE_UINT32: i32 = 1;
/// `VK_POLYGON_MODE_FILL`：填充。Vulkan 里 FILL 是 **0**（LINE=1、POINT=2），
/// 与 OpenGL 的「FILL=2」相反——写成 2 会让驱动按 POINT 光栅化，一个面片都不出。
pub const VK_POLYGON_MODE_FILL: i32 = 0;
pub const VK_CULL_MODE_NONE: u32 = 0;
/// `VK_CULL_MODE_BACK_BIT`：剔背面。场景 pass 靠它替代深度缓冲（见 `scene.rs` 头注释）。
pub const VK_CULL_MODE_BACK_BIT: u32 = 0x0000_0002;
/// `VK_CULL_MODE_FRONT_BIT`：剔正面。选中描边靠它——放大一圈的外壳只留背面，
/// 落在物体轮廓外的那圈像素就是描边（`scene.rs` 的 `outline_pipeline`）。
pub const VK_CULL_MODE_FRONT_BIT: u32 = 0x0000_0001;
/// `VK_FRONT_FACE_CLOCKWISE`：正面判据为顺时针。
///
/// 为什么要它：场景着色器把裁剪空间的 Y 取反（Vulkan NDC 的 +Y 朝下），取反会**翻转绕序**，
/// 于是按右手系约定逆时针为正面时，剔除方向会整个反掉——现象是「球体只剩下背面，看着像被掏空」。
pub const VK_FRONT_FACE_CLOCKWISE: i32 = 1;
pub const VK_FRONT_FACE_COUNTER_CLOCKWISE: i32 = 0;
pub const VK_COLOR_COMPONENT_R_BIT: u32 = 0x0000_0001;
pub const VK_COLOR_COMPONENT_G_BIT: u32 = 0x0000_0002;
pub const VK_COLOR_COMPONENT_B_BIT: u32 = 0x0000_0004;
pub const VK_COLOR_COMPONENT_A_BIT: u32 = 0x0000_0008;
pub const VK_DYNAMIC_STATE_VIEWPORT: i32 = 0;
pub const VK_DYNAMIC_STATE_SCISSOR: i32 = 1;
pub const VK_SAMPLE_COUNT_1_BIT: u32 = 1;
// 这张表必须逐条对 `vulkan_core.h`：sType 写错驱动**不报错**，只是把整块状态丢掉，
// 症状是「某个管线状态像没设过」（本项目踩过：深度状态 27 → 深度测试整块失效）。
pub const VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: i32 = 15;
pub const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: i32 = 16;
pub const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: i32 = 30;
pub const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: i32 = 18;
pub const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO: i32 = 19;
pub const VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO: i32 = 20;
pub const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO: i32 = 23;
pub const VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO: i32 = 22;
pub const VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO: i32 = 24;
pub const VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO: i32 = 25;
pub const VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO: i32 = 26;
pub const VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO: i32 = 27;
pub const VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO: i32 = 28;
pub const VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO: i32 = 37;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO: i32 = 38;
pub const VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO: i32 = 43;

/// 队列族「无」。
pub const VK_QUEUE_FAMILY_IGNORED: u32 = u32::MAX;
/// 命令缓冲层级：主。
pub const VK_COMMAND_BUFFER_LEVEL_PRIMARY: i32 = 0;
/// 命令池/围栏的常用标志。
pub const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 0x0000_0002;
pub const VK_FENCE_CREATE_SIGNALED_BIT: u32 = 0x0000_0001;

/// 交换链相关的结果码：`OUT_OF_DATE` 要重建立链，`SUBOPTIMAL` 能画但建议重建。
pub const VK_SUBOPTIMAL_KHR: VkResult = 1_000_001_003;
pub const VK_ERROR_OUT_OF_DATE_KHR: VkResult = -1_000_001_004;
/// `vkWaitForFences` 的超时。
pub const VK_TIMEOUT: VkResult = 2;

/// 颜色清屏值（`VkClearColorValue`，16 字节的 union；本轮只用 float 这一支）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkClearColorValue {
    pub float32: [f32; 4],
}

/// 图像子资源区间（20 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkImageSubresourceRange {
    pub aspect_mask: u32,
    pub base_mip_level: u32,
    pub level_count: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// 图像布局屏障（64 位下 72 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkImageMemoryBarrier {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub old_layout: i32,
    pub new_layout: i32,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub image: VkImage,
    pub subresource_range: VkImageSubresourceRange,
}

/// 命令池创建参数（24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkCommandPoolCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub queue_family_index: u32,
}

/// 命令缓冲分配参数（40 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkCommandBufferAllocateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub command_pool: VkCommandPool,
    pub level: i32,
    pub command_buffer_count: u32,
}

/// 命令缓冲录制开始参数（32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkCommandBufferBeginInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub p_inheritance_info: *const c_void,
}

/// 提交参数（72 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSubmitInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const VkSemaphore,
    pub p_wait_dst_stage_mask: *const u32,
    pub command_buffer_count: u32,
    pub p_command_buffers: *const VkCommandBuffer,
    pub signal_semaphore_count: u32,
    pub p_signal_semaphores: *const VkSemaphore,
}

/// 呈现参数（64 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPresentInfoKHR {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const VkSemaphore,
    pub swapchain_count: u32,
    pub p_swapchains: *const VkSwapchainKHR,
    pub p_image_indices: *const u32,
    pub p_results: *mut VkResult,
}

/// 信号量创建参数（24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSemaphoreCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
}

/// 围栏创建参数（24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkFenceCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
}

/// 通道映射（16 字节，四个 `VkComponentSwizzle`；恒等 = 四个 0）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkComponentMapping {
    pub r: i32,
    pub g: i32,
    pub b: i32,
    pub a: i32,
}

/// 图像视图创建参数（80 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkImageViewCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub image: VkImage,
    pub view_type: i32,
    pub format: i32,
    pub components: VkComponentMapping,
    pub subresource_range: VkImageSubresourceRange,
}

/// 颜色附件描述（36 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkAttachmentDescription {
    pub flags: u32,
    pub format: i32,
    pub samples: u32,
    pub load_op: i32,
    pub store_op: i32,
    pub stencil_load_op: i32,
    pub stencil_store_op: i32,
    pub initial_layout: i32,
    pub final_layout: i32,
}

/// 附件引用（8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkAttachmentReference {
    pub attachment: u32,
    pub layout: i32,
}

/// 子通道描述（72 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSubpassDescription {
    pub flags: u32,
    pub pipeline_bind_point: i32,
    pub input_attachment_count: u32,
    pub p_input_attachments: *const VkAttachmentReference,
    pub color_attachment_count: u32,
    pub p_color_attachments: *const VkAttachmentReference,
    pub p_resolve_attachments: *const VkAttachmentReference,
    pub p_depth_stencil_attachment: *const VkAttachmentReference,
    pub preserve_attachment_count: u32,
    pub p_preserve_attachments: *const u32,
}

/// 子通道依赖（28 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSubpassDependency {
    pub src_subpass: u32,
    pub dst_subpass: u32,
    pub src_stage_mask: u32,
    pub dst_stage_mask: u32,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub dependency_flags: u32,
}

/// 渲染通道创建参数（64 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkRenderPassCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub attachment_count: u32,
    pub p_attachments: *const VkAttachmentDescription,
    pub subpass_count: u32,
    pub p_subpasses: *const VkSubpassDescription,
    pub dependency_count: u32,
    pub p_dependencies: *const VkSubpassDependency,
}

/// 帧缓冲创建参数（56 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkFramebufferCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub render_pass: VkRenderPass,
    pub attachment_count: u32,
    pub p_attachments: *const VkImageView,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

/// 着色器模块创建参数（40 字节；`code_size` 是 `size_t`，8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkShaderModuleCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub code_size: usize,
    pub p_code: *const u32,
}

/// 管线着色器阶段（48 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineShaderStageCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub stage: i32,
    pub module: VkShaderModule,
    pub p_name: *const std::ffi::c_char,
    pub p_specialization_info: *const c_void,
}

/// 一个顶点缓冲的步长与取数节奏（12 字节）。
///
/// `input_rate` = 0 即 `VK_VERTEX_INPUT_RATE_VERTEX`：每顶点前进一格。1 是每实例，
/// 本仓还没有实例化绘制，用不到但先留着字段名免得以后写错顺序。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkVertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub input_rate: u32,
}

/// 一个顶点属性的取数方式（16 字节）：`location` 对着着色器的 `layout(location=N)`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkVertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    /// `VkFormat`（`R32G32B32_SFLOAT` = 106）。
    pub format: i32,
    pub offset: u32,
}

/// 顶点输入状态（48 字节；三角形阶段顶点全在着色器里生成，两张表都空）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineVertexInputStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub vertex_binding_description_count: u32,
    pub p_vertex_binding_descriptions: *const c_void,
    pub vertex_attribute_description_count: u32,
    pub p_vertex_attribute_descriptions: *const c_void,
}

/// 一段推送常量（12 字节）：着色器里 `layout(push_constant)` 的那块。
///
/// `stage_flags` 必须覆盖**所有**会读这块的着色阶段；只写顶点阶段而片元也读它，
/// 片元读到的是未定义值（现象：颜色随机花屏，不是黑屏）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPushConstantRange {
    pub stage_flags: u32,
    pub offset: u32,
    pub size: u32,
}

/// 输入装配状态（32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineInputAssemblyStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub topology: i32,
    pub primitive_restart_enable: u32,
}

/// 视口状态（48 字节；真正取值走动态状态）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineViewportStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub viewport_count: u32,
    pub p_viewports: *const VkViewport,
    pub scissor_count: u32,
    pub p_scissors: *const VkRect2D,
}

/// 光栅化状态（64 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineRasterizationStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub depth_clamp_enable: u32,
    pub rasterizer_discard_enable: u32,
    pub polygon_mode: i32,
    pub cull_mode: u32,
    pub front_face: i32,
    pub depth_bias_enable: u32,
    pub depth_bias_constant_factor: f32,
    pub depth_bias_clamp: f32,
    pub depth_bias_slope_factor: f32,
    pub line_width: f32,
}

/// 深度/模板状态（`VkPipelineDepthStencilStateCreateInfo`，64 位下 104 字节）。
///
/// 字段顺序照结构体原样排：`depth_bounds_test_enable` 后面还有 `min/max_depth_bounds`，
/// 少写一行就是后面所有字段错位。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineDepthStencilStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub depth_test_enable: u32,
    pub depth_write_enable: u32,
    pub depth_compare_op: i32,
    pub depth_bounds_test_enable: u32,
    pub stencil_test_enable: u32,
    pub front: VkStencilOpState,
    pub back: VkStencilOpState,
    pub min_depth_bounds: f32,
    pub max_depth_bounds: f32,
}

/// 单面模板操作（`VkStencilOpState`，28 字节）。本仓不开模板，全填零值。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkStencilOpState {
    pub fail_op: i32,
    pub pass_op: i32,
    pub depth_fail_op: i32,
    pub compare_op: i32,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

/// 多重采样状态（48 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineMultisampleStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub rasterization_samples: u32,
    pub sample_shading_enable: u32,
    pub min_sample_shading: f32,
    pub p_sample_mask: *const u32,
    pub alpha_to_coverage_enable: u32,
    pub alpha_to_one_enable: u32,
}

/// 颜色混合的单个附件状态（32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineColorBlendAttachmentState {
    pub blend_enable: u32,
    pub src_color_blend_factor: i32,
    pub dst_color_blend_factor: i32,
    pub color_blend_op: i32,
    pub src_alpha_blend_factor: i32,
    pub dst_alpha_blend_factor: i32,
    pub alpha_blend_op: i32,
    pub color_write_mask: u32,
}

/// 颜色混合状态（56 字节；`flags` 是保留位，位置不能省）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineColorBlendStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub logic_op_enable: u32,
    pub logic_op: i32,
    pub attachment_count: u32,
    pub p_attachments: *const VkPipelineColorBlendAttachmentState,
    pub blend_constants: [f32; 4],
}

/// 动态状态（32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineDynamicStateCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub dynamic_state_count: u32,
    pub p_dynamic_states: *const i32,
}

/// 管线布局创建参数（48 字节；这轮没有描述符集、没有 push constant）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPipelineLayoutCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub set_layout_count: u32,
    pub p_set_layouts: *const c_void,
    pub push_constant_range_count: u32,
    pub p_push_constant_ranges: *const c_void,
}

/// 图形管线创建参数（144 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkGraphicsPipelineCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub stage_count: u32,
    pub p_stages: *const VkPipelineShaderStageCreateInfo,
    pub p_vertex_input_state: *const VkPipelineVertexInputStateCreateInfo,
    pub p_input_assembly_state: *const VkPipelineInputAssemblyStateCreateInfo,
    pub p_tessellation_state: *const c_void,
    pub p_viewport_state: *const VkPipelineViewportStateCreateInfo,
    pub p_rasterization_state: *const VkPipelineRasterizationStateCreateInfo,
    pub p_multisample_state: *const VkPipelineMultisampleStateCreateInfo,
    pub p_depth_stencil_state: *const c_void,
    pub p_color_blend_state: *const VkPipelineColorBlendStateCreateInfo,
    pub p_dynamic_state: *const VkPipelineDynamicStateCreateInfo,
    pub layout: VkPipelineLayout,
    pub render_pass: VkRenderPass,
    pub subpass: u32,
    pub base_pipeline_handle: VkPipeline,
    pub base_pipeline_index: i32,
}

/// 渲染通道开始参数（64 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkRenderPassBeginInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub render_pass: VkRenderPass,
    pub framebuffer: VkFramebuffer,
    pub render_area: VkRect2D,
    pub clear_value_count: u32,
    pub p_clear_values: *const VkClearValue,
}

/// 清屏/清深度用的联合（16 字节）。
///
/// 是 Vulkan 的 `VkClearValue` 联合：成员重叠在同一段内存上。这里保留颜色的
/// `float32[4]` 作为主成员，另给深度一个构造函数——`depthStencil` 的 `depth` 占前 4 字节，
/// 所以「颜色成员的第一个 f32」和「深度值」是同一块内存，写哪个由调用方决定。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkClearValue {
    pub color: [f32; 4],
}

impl VkClearValue {
    /// 深度清值（`VkClearDepthStencilValue { depth, stencil }` 的前 8 字节）。
    pub const fn depth(depth: f32) -> Self {
        Self {
            color: [depth, 0.0, 0.0, 0.0],
        }
    }
}

/// 一次清附件的目标与颜色（`vkCmdClearAttachments` 用，24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkClearAttachment {
    pub aspect_mask: u32,
    pub color_attachment: u32,
    pub clear_value: VkClearValue,
}

/// 一次清附件的作用矩形（`vkCmdClearAttachments` 用，24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkClearRect {
    pub rect: VkRect2D,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// 二维偏移（8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkOffset2D {
    pub x: i32,
    pub y: i32,
}

/// 矩形（16 字节：偏移 + 尺寸）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkRect2D {
    pub offset: VkOffset2D,
    pub extent: VkExtent2D,
}

/// 视口（24 字节：六个 f32）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkViewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

vk_handle!(VkCommandPool, "命令池句柄：`vkCreateCommandPool` / `vkDestroyCommandPool`。");
vk_handle!(VkCommandBuffer, "命令缓冲句柄：由 `vkAllocateCommandBuffers` 分配。");
vk_handle!(VkSemaphore, "信号量句柄：`vkCreateSemaphore` / `vkDestroySemaphore`。");
vk_handle!(VkFence, "围栏句柄：`vkCreateFence` / `vkDestroyFence`。");

// M4：三角形上屏用到的六类对象（都随设备走，销毁顺序由调用方保证）。
vk_handle!(VkImageView, "图像视图句柄：`vkCreateImageView` / `vkDestroyImageView`。");
vk_handle!(VkSampler, "采样器句柄：`vkCreateSampler` / `vkDestroySampler`。");
vk_handle!(VkRenderPass, "渲染通道句柄：`vkCreateRenderPass` / `vkDestroyRenderPass`。");
vk_handle!(VkFramebuffer, "帧缓冲句柄：`vkCreateFramebuffer` / `vkDestroyFramebuffer`。");
vk_handle!(VkShaderModule, "着色器模块句柄：`vkCreateShaderModule` / `vkDestroyShaderModule`。");
vk_handle!(VkPipelineLayout, "管线布局句柄：`vkCreatePipelineLayout` / `vkDestroyPipelineLayout`。");
vk_handle!(VkPipeline, "图形管线句柄：`vkCreateGraphicsPipelines` / `vkDestroyPipeline`。");
vk_handle!(VkPipelineCache, "管线缓存句柄：`vkCreatePipelineCache` / `vkDestroyPipelineCache`。");

/// 管线缓存的创建参数（`VkPipelineCacheCreateInfo`，64 位下 40 字节）。
///
/// 本仓只建「空缓存、不落盘」的一种：`initial_data_size = 0` + 空指针 = 驱动自己攒，
/// 攒出来的东西只在本进程内用（`vkGetPipelineCacheData` 落盘留给「启动要秒开」那天）。
/// 字段仍按官方顺序写满，漏 `flags` 之后的 4 字节补白会让指针整体错位。
#[repr(C)]
pub struct VkPipelineCacheCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub initial_data_size: usize,
    pub p_initial_data: *const c_void,
}

pub const VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO: i32 = 17;

// ---- M2：缓冲与显存（compute 通路的地基）----
//
// 这一段是「一个缓冲从创建到读回」需要的全部声明：两个句柄、四个结构体、
// 缓冲用途位与内存属性位。**结构体字节数在文末 `tests` 里钉死**——手抄 ABI 的
// 唯一护栏就是这条断言，改字段会当场炸，而不是在驱动里写越界。

vk_handle!(VkBuffer, "缓冲句柄：`vkCreateBuffer` 产出，`vkDestroyBuffer` 回收。");
vk_handle!(VkDeviceMemory, "显存分配句柄：`vkAllocateMemory` 产出，`vkFreeMemory` 回收。");

/// 图像类型 / 铺排 / 用途（`VkImageType` / `VkImageTiling` / `VkImageUsageFlagBits`）。
pub const VK_IMAGE_TYPE_2D: i32 = 0;
pub const VK_IMAGE_TILING_OPTIMAL: i32 = 0;
/// 深度附件用途位 = `0x20`。**写成 `0x10`（那是颜色附件）后果极隐蔽**：深度图建出来没申请
/// 深度用途，无校验层的驱动不报错、帧缓冲照样建成功，深度测试静默失效——画面退化成
/// 「谁后提交谁盖谁」，六个案例一起「远盖近」。
pub const VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 0x0000_0020;
pub const VK_IMAGE_ASPECT_DEPTH_BIT: u32 = 0x0000_0002;
/// `VkImageUsageFlagBits` 的贴图与存储两位（拷贝两侧的两位在上面 501 附近已声明，不重复）。
///
/// 与 `VK_BUFFER_USAGE_*` 数值不同（图像是 0x1/0x2/0x4/0x8/0x10/0x20）——
/// `SAMPLED` 与缓冲的 `TRANSFER_SRC` 都是 0x1，别看串；`STORAGE` 是 `0x8`（`0x20` 是深度附件）。
pub const VK_IMAGE_USAGE_SAMPLED_BIT: u32 = 0x0000_0004;
pub const VK_IMAGE_USAGE_STORAGE_BIT: u32 = 0x0000_0008;
/// 采样读出时的布局（`VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL`）。
pub const VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: i32 = 5;
pub const VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: i32 = 3;
pub const VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO: i32 = 14;

/// 图像创建参数（`VkImageCreateInfo`，64 位下 88 字节）。
///
/// `initial_layout` 一律 `UNDEFINED`：深度附件每帧整屏清一次，上一帧内容没有保留价值，
/// 让渲染通道自己从「不关心」转到附件布局，省掉一次手工 `vkCmdPipelineBarrier`。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkImageCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub image_type: i32,
    pub format: i32,
    pub extent: VkExtent3D,
    pub mip_levels: u32,
    pub array_layers: u32,
    pub samples: i32,
    pub tiling: i32,
    pub usage: u32,
    pub sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub initial_layout: i32,
}

/// 采样器创建参数（`VkSamplerCreateInfo`，64 位下 80 字节）。
///
/// 只声明本仓真会用到的字段，但**字段顺序与官方一致**（`p_next`、`flags` 之后是
/// `mag_filter` / `min_filter` / `mipmap_mode` / `address_mode_u/v/w` 这三段连续枚举）——
/// 漏一个字段就会整块错位，这是手抄 ABI 最容易踩的坑，故在文末 `tests` 里钉死字节数。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkSamplerCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub mag_filter: i32,
    pub min_filter: i32,
    pub mipmap_mode: i32,
    pub address_mode_u: i32,
    pub address_mode_v: i32,
    pub address_mode_w: i32,
    pub mip_lod_bias: f32,
    pub anisotropy_enable: u32,
    pub max_anisotropy: f32,
    pub compare_enable: u32,
    pub compare_op: i32,
    pub min_lod: f32,
    pub max_lod: f32,
    pub border_color: i32,
    pub unnormalized_coordinates: u32,
}

/// 描述符里的图像一项（`VkDescriptorImageInfo`，24 字节）。
///
/// `image_layout` 必须与着色器读它时的布局一致：采样读给 `SHADER_READ_ONLY_OPTIMAL`，
/// 写存储给 `GENERAL`。传 `UNDEFINED` 不是「随便」，而是「驱动可以按需猜」——猜错就是花屏。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorImageInfo {
    pub sampler: VkSampler,
    pub image_view: VkImageView,
    pub image_layout: i32,
}

/// 过滤与铺排（`VkFilter` / `VkSamplerMipmapMode` / `VkSamplerAddressMode` / `VkBorderColor`）。
pub const VK_FILTER_NEAREST: i32 = 0;
pub const VK_FILTER_LINEAR: i32 = 1;
pub const VK_SAMPLER_MIPMAP_MODE_NEAREST: i32 = 0;
pub const VK_SAMPLER_MIPMAP_MODE_LINEAR: i32 = 1;
pub const VK_SAMPLER_ADDRESS_MODE_REPEAT: i32 = 0;
pub const VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT: i32 = 1;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: i32 = 2;
pub const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER: i32 = 3;
pub const VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK: i32 = 0;
pub const VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK: i32 = 1;
pub const VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO: i32 = 31;

/// 缓冲用途位（`VkBufferUsageFlagBits`）。
///
/// 与 `VK_IMAGE_USAGE_*` **数值上有重合**（`TRANSFER_SRC` 都是 0x1），但它们是两个枚举：
/// 常量名一个带 `BUFFER`、一个带 `IMAGE`，就是为了不让人把一个当另一个赋值。
pub const VK_BUFFER_USAGE_TRANSFER_SRC_BIT: u32 = 0x0000_0001;
pub const VK_BUFFER_USAGE_TRANSFER_DST_BIT: u32 = 0x0000_0002;
pub const VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT: u32 = 0x0000_0010;
pub const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 0x0000_0020;
pub const VK_BUFFER_USAGE_INDEX_BUFFER_BIT: u32 = 0x0000_0040;
pub const VK_BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 0x0000_0080;
pub const VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT: u32 = 0x0000_0100;

/// 内存类型属性位（`VkMemoryPropertyFlagBits`）。
pub const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 0x0000_0001;
pub const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 0x0000_0002;
pub const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 0x0000_0004;
pub const VK_MEMORY_PROPERTY_HOST_CACHED_BIT: u32 = 0x0000_0008;

/// `VkPhysicalDeviceMemoryProperties` 里的数组**是定长**的，这两个是 Vulkan 规定的上界。
pub const VK_MAX_MEMORY_TYPES: usize = 32;
pub const VK_MAX_MEMORY_HEAPS: usize = 16;

/// `vkMapMemory` / `vkFlushMappedMemoryRanges` 的「到末尾」：传 `VK_WHOLE_SIZE` 表示整段。
pub const VK_WHOLE_SIZE: u64 = u64::MAX;

pub const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: i32 = 5;
pub const VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE: i32 = 6;
pub const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: i32 = 12;

/// 缓冲创建参数（`VkBufferCreateInfo`，64 位下 56 字节）。
///
/// `sharing_mode` 一律 `EXCLUSIVE`：本仓还没有跨队列共享的资源，
/// 传 `CONCURRENT` 会让驱动为每次访问加内部同步，白付代价。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkBufferCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub size: u64,
    pub usage: u32,
    pub sharing_mode: i32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
}

/// 缓冲/图像的真实内存需求（`VkMemoryRequirements`，24 字节）。
///
/// `memory_type_bits` 是**位集**：第 n 位为 1 表示第 n 个内存类型可用。
/// 选类型时必须与「需要的属性位」求交，不能只挑第 0 个。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkMemoryRequirements {
    pub size: u64,
    pub alignment: u64,
    pub memory_type_bits: u32,
}

/// 显存分配参数（`VkMemoryAllocateInfo`，32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkMemoryAllocateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub allocation_size: u64,
    pub memory_type_index: u32,
}

/// 一种内存类型的属性与所属堆（`VkMemoryType`，8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkMemoryType {
    pub property_flags: u32,
    pub heap_index: u32,
}

/// 一个显存堆（`VkMemoryHeap`，16 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkMemoryHeap {
    pub size: u64,
    pub flags: u32,
}

/// 物理设备的内存类型表与堆表（`VkPhysicalDeviceMemoryProperties`，520 字节）。
///
/// 两个数组是**定长**的（32 / 16），`*_count` 说明其中前几项有效。整块交给
/// `vkGetPhysicalDeviceMemoryProperties` 填，不要只给 `count` 的大小——驱动写的是整块。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkPhysicalDeviceMemoryProperties {
    pub memory_type_count: u32,
    pub memory_types: [VkMemoryType; VK_MAX_MEMORY_TYPES],
    pub memory_heap_count: u32,
    pub memory_heaps: [VkMemoryHeap; VK_MAX_MEMORY_HEAPS],
}

impl VkPhysicalDeviceMemoryProperties {
    /// 全零起步（驱动会整块填；零起步让「驱动没填满」也可读）。
    pub const fn zeroed() -> Self {
        Self {
            memory_type_count: 0,
            memory_types: [VkMemoryType {
                property_flags: 0,
                heap_index: 0,
            }; VK_MAX_MEMORY_TYPES],
            memory_heap_count: 0,
            memory_heaps: [VkMemoryHeap {
                size: 0,
                flags: 0,
            }; VK_MAX_MEMORY_HEAPS],
        }
    }

    /// 有效的那几种内存类型（`memory_type_count` 截断）。
    pub fn types(&self) -> &[VkMemoryType] {
        let count = (self.memory_type_count as usize).min(VK_MAX_MEMORY_TYPES);
        &self.memory_types[..count]
    }

    /// 有效的那些堆。
    pub fn heaps(&self) -> &[VkMemoryHeap] {
        let count = (self.memory_heap_count as usize).min(VK_MAX_MEMORY_HEAPS);
        &self.memory_heaps[..count]
    }
}

/// 一段已映射显存的刷新/失效描述（`VkMappedMemoryRange`，40 字节）。
///
/// 四十而不是三十二：`sType` 后要补 4 字节才能对齐 `pNext`，`memory` 之后又跟两个 `u64`。
/// 这个数写错会让驱动把 `size` 读成 `offset` 的高半字，表现是「刷新了，但读到旧值」。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkMappedMemoryRange {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub memory: VkDeviceMemory,
    pub offset: u64,
    pub size: u64,
}

// ---- M2：计算通路的其余声明（描述符 / 计算管线 / 派发 / 拷贝 / 缓冲屏障）----
//
// 为什么一次把这一段抄全：这四组是**一条链**——没有描述符就没法绑 SSBO，
// 没有计算管线就没法绑管线，没有 `vkCmdDispatch` 前面两样都是摆设。
// 分批抄只会留下「能创建但不能用」的半截对象，那种半截比没有更难查。

/// 着色器阶段位（`VkShaderStageFlagBits`）。计算阶段是 `0x20`，不是顶点/片元的相邻位。
pub const VK_SHADER_STAGE_COMPUTE_BIT: i32 = 0x0000_0020;
/// 管线绑定点（`VkPipelineBindPoint`）：`vkCmdBindPipeline` / `vkCmdBindDescriptorSets` 的第二个参数。
pub const VK_PIPELINE_BIND_POINT_COMPUTE: i32 = 1;

/// 描述符类型（`VkDescriptorType`）。本仓一端口径只用前七种，后三种（texel / dynamic）显式保留编号。
pub const VK_DESCRIPTOR_TYPE_SAMPLER: i32 = 0;
pub const VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: i32 = 1;
pub const VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE: i32 = 2;
pub const VK_DESCRIPTOR_TYPE_STORAGE_IMAGE: i32 = 3;
pub const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER: i32 = 6;
pub const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: i32 = 7;

/// 描述符池的 `FREE_DESCRIPTOR_SET`：允许单独释放集，不整池重建。
pub const VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT: u32 = 0x0000_0001;

/// 访问掩码（`VkAccessFlagBits`）里计算通路用到的几位。
pub const VK_ACCESS_SHADER_READ_BIT: u32 = 0x0000_0020;
pub const VK_ACCESS_SHADER_WRITE_BIT: u32 = 0x0000_0040;
pub const VK_ACCESS_HOST_READ_BIT: u32 = 0x0000_0200;
pub const VK_ACCESS_HOST_WRITE_BIT: u32 = 0x0000_0400;

/// 管线阶段（`VkPipelineStageFlagBits`）。`HOST_BIT` 用于「CPU 要读」的那一端。
pub const VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT: u32 = 0x0000_0800;
pub const VK_PIPELINE_STAGE_HOST_BIT: u32 = 0x0000_4000;
/// `ALL_COMMANDS`：拷贝前不必精确到「哪一类传输」，CPU→GPU 的小拷贝用它最不容易错。
pub const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: u32 = 0x0001_0000;

pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: i32 = 32;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: i32 = 33;
pub const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: i32 = 34;
pub const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: i32 = 35;
pub const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: i32 = 29;
pub const VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER: i32 = 44;

/// 描述符布局里的一条绑定（`VkDescriptorSetLayoutBinding`，24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptor_type: i32,
    pub descriptor_count: u32,
    pub stage_flags: i32,
    pub p_immutable_samplers: *const c_void,
}

impl VkDescriptorSetLayoutBinding {
    /// 构造一条「计算阶段可见」的绑定（不可变采样器恒空）。
    pub const fn compute(binding: u32, descriptor_type: i32, descriptor_count: u32) -> Self {
        Self {
            binding,
            descriptor_type,
            descriptor_count,
            stage_flags: VK_SHADER_STAGE_COMPUTE_BIT,
            p_immutable_samplers: core::ptr::null(),
        }
    }
}

/// 描述符布局创建参数（`VkDescriptorSetLayoutCreateInfo`，32 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorSetLayoutCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub binding_count: u32,
    pub p_bindings: *const VkDescriptorSetLayoutBinding,
}

/// 池里每种描述符各要几个（`VkDescriptorPoolSize`，8 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorPoolSize {
    pub descriptor_type: i32,
    pub descriptor_count: u32,
}

/// 描述符池创建参数（`VkDescriptorPoolCreateInfo`，40 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorPoolCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub max_sets: u32,
    pub pool_size_count: u32,
    pub p_pool_sizes: *const VkDescriptorPoolSize,
}

/// 分配描述符集（`VkDescriptorSetAllocateInfo`，40 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorSetAllocateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub descriptor_pool: VkDescriptorPool,
    pub descriptor_set_count: u32,
    pub p_set_layouts: *const VkDescriptorSetLayout,
}

/// 一个缓冲绑到描述符上时的区间（`VkDescriptorBufferInfo`，24 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkDescriptorBufferInfo {
    pub buffer: VkBuffer,
    pub offset: u64,
    pub range: u64,
}

/// 更新描述符集（`VkWriteDescriptorSet`，64 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkWriteDescriptorSet {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub dst_set: VkDescriptorSet,
    pub dst_binding: u32,
    pub dst_array_element: u32,
    pub descriptor_count: u32,
    pub descriptor_type: i32,
    pub p_image_info: *const c_void,
    pub p_buffer_info: *const VkDescriptorBufferInfo,
    pub p_texel_buffer_view: *const c_void,
}

/// 计算管线创建参数（`VkComputePipelineCreateInfo`，96 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkComputePipelineCreateInfo {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub flags: u32,
    pub stage: VkPipelineShaderStageCreateInfo,
    pub layout: VkPipelineLayout,
    pub base_pipeline_handle: VkPipeline,
    pub base_pipeline_index: i32,
}

/// 缓冲到缓冲的拷贝区间（`VkBufferCopy`，24 字节）。三个字段都是**字节**。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkBufferCopy {
    pub src_offset: u64,
    pub dst_offset: u64,
    pub size: u64,
}

/// 图像的一块子资源（`VkImageSubresourceLayers`，16 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkImageSubresourceLayers {
    pub aspect_mask: u32,
    pub mip_level: u32,
    pub base_array_layer: u32,
    pub layer_count: u32,
}

/// 三维偏移（`VkOffset3D`，12 字节）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VkOffset3D {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// 图像 ↔ 缓冲的一块拷贝区域（`VkBufferImageCopy`，56 字节）。
///
/// `buffer_row_length` / `buffer_image_height` 传 0 表示「按 `image_extent` 紧排」——
/// 传成别的数（比如交换链总宽）会让读回的行跨距与预期不符，画面看着像被斜切。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkBufferImageCopy {
    pub buffer_offset: u64,
    pub buffer_row_length: u32,
    pub buffer_image_height: u32,
    pub image_subresource: VkImageSubresourceLayers,
    pub image_offset: VkOffset3D,
    pub image_extent: VkExtent3D,
}

/// 缓冲的内存屏障（`VkBufferMemoryBarrier`，56 字节）。
///
/// 与 `VkImageMemoryBarrier` 的关键差别：这里**没有 old/new layout**，
/// 缓冲没有布局概念；`offset` + `size` 指定受影响区间，`VK_WHOLE_SIZE` 表示整段。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VkBufferMemoryBarrier {
    pub s_type: i32,
    pub p_next: *const c_void,
    pub src_access_mask: u32,
    pub dst_access_mask: u32,
    pub src_queue_family_index: u32,
    pub dst_queue_family_index: u32,
    pub buffer: VkBuffer,
    pub offset: u64,
    pub size: u64,
}

vk_handle!(VkDescriptorSetLayout, "描述符布局句柄：`vkCreateDescriptorSetLayout`。");
vk_handle!(VkDescriptorPool, "描述符池句柄：`vkCreateDescriptorPool`。");
vk_handle!(VkDescriptorSet, "描述符集句柄：由池分配，**不归调用方销毁**（随池）。");
// `VkPipeline` 已在上面（M4 图形管线）声明：**同一个句柄类型**也用于计算管线，
// 不再重复 `vk_handle!`——重复声明会直接编译不过，这正是「句柄强类型」的好处。

/// M3 的设备级入口（同样经 `vkGetInstanceProcAddr` 取）。
#[derive(Clone, Copy)]
pub struct DeviceFns {
    pub create_command_pool: unsafe extern "system" fn(
        VkDevice,
        *const VkCommandPoolCreateInfo,
        *const c_void,
        *mut VkCommandPool,
    ) -> VkResult,
    pub destroy_command_pool: unsafe extern "system" fn(VkDevice, VkCommandPool, *const c_void),
    pub allocate_command_buffers: unsafe extern "system" fn(
        VkDevice,
        *const VkCommandBufferAllocateInfo,
        *mut VkCommandBuffer,
    ) -> VkResult,
    pub free_command_buffers: unsafe extern "system" fn(VkDevice, VkCommandPool, u32, *const VkCommandBuffer),
    pub begin_command_buffer:
        unsafe extern "system" fn(VkCommandBuffer, *const VkCommandBufferBeginInfo) -> VkResult,
    pub end_command_buffer: unsafe extern "system" fn(VkCommandBuffer) -> VkResult,
    pub cmd_pipeline_barrier: unsafe extern "system" fn(
        VkCommandBuffer,
        u32,
        u32,
        u32,
        u32,
        *const c_void,
        u32,
        *const c_void,
        u32,
        *const VkImageMemoryBarrier,
    ),
    pub cmd_clear_color_image: unsafe extern "system" fn(
        VkCommandBuffer,
        VkImage,
        i32,
        *const VkClearColorValue,
        u32,
        *const VkImageSubresourceRange,
    ),
    pub create_semaphore: unsafe extern "system" fn(
        VkDevice,
        *const VkSemaphoreCreateInfo,
        *const c_void,
        *mut VkSemaphore,
    ) -> VkResult,
    pub destroy_semaphore: unsafe extern "system" fn(VkDevice, VkSemaphore, *const c_void),
    pub create_fence: unsafe extern "system" fn(
        VkDevice,
        *const VkFenceCreateInfo,
        *const c_void,
        *mut VkFence,
    ) -> VkResult,
    pub destroy_fence: unsafe extern "system" fn(VkDevice, VkFence, *const c_void),
    /// `vkQueueSubmit(queue, submitCount, pSubmits, fence)`：**第四个参数是句柄、按值传**。
    ///
    /// 写成 `*const VkFence` 会把栈上的地址当成 `VkFence` 交给驱动，驱动拿它当句柄解引用
    /// （实测：AMD 驱动直接 `0xC0000005`）。只有「数组 / 结构体」才用指针。
    pub queue_submit:
        unsafe extern "system" fn(VkQueue, u32, *const VkSubmitInfo, VkFence) -> VkResult,
    pub wait_for_fences:
        unsafe extern "system" fn(VkDevice, u32, *const VkFence, u32, u64) -> VkResult,
    pub reset_fences: unsafe extern "system" fn(VkDevice, u32, *const VkFence) -> VkResult,
    pub device_wait_idle: unsafe extern "system" fn(VkDevice) -> VkResult,
    pub acquire_next_image: unsafe extern "system" fn(
        VkDevice,
        VkSwapchainKHR,
        u64,
        VkSemaphore,
        VkFence,
        *mut u32,
    ) -> VkResult,
    pub queue_present:
        unsafe extern "system" fn(VkQueue, *const VkPresentInfoKHR) -> VkResult,
    // ---- M4：渲染通道 / 管线 / 绘制 ----
    pub create_image_view: unsafe extern "system" fn(
        VkDevice,
        *const VkImageViewCreateInfo,
        *const c_void,
        *mut VkImageView,
    ) -> VkResult,
    pub destroy_image_view: unsafe extern "system" fn(VkDevice, VkImageView, *const c_void),
    pub create_sampler: unsafe extern "system" fn(
        VkDevice,
        *const VkSamplerCreateInfo,
        *const c_void,
        *mut VkSampler,
    ) -> VkResult,
    pub destroy_sampler: unsafe extern "system" fn(VkDevice, VkSampler, *const c_void),
    // ---- M6：图像与显存（深度附件：`depth::DepthTarget::create` 的唯一出口）----
    pub create_image: unsafe extern "system" fn(
        VkDevice,
        *const VkImageCreateInfo,
        *const c_void,
        *mut VkImage,
    ) -> VkResult,
    pub destroy_image: unsafe extern "system" fn(VkDevice, VkImage, *const c_void),
    pub get_image_memory_requirements:
        unsafe extern "system" fn(VkDevice, VkImage, *mut VkMemoryRequirements),
    pub bind_image_memory:
        unsafe extern "system" fn(VkDevice, VkImage, VkDeviceMemory, u64) -> VkResult,
    pub create_render_pass: unsafe extern "system" fn(
        VkDevice,
        *const VkRenderPassCreateInfo,
        *const c_void,
        *mut VkRenderPass,
    ) -> VkResult,
    pub destroy_render_pass: unsafe extern "system" fn(VkDevice, VkRenderPass, *const c_void),
    pub create_framebuffer: unsafe extern "system" fn(
        VkDevice,
        *const VkFramebufferCreateInfo,
        *const c_void,
        *mut VkFramebuffer,
    ) -> VkResult,
    pub destroy_framebuffer: unsafe extern "system" fn(VkDevice, VkFramebuffer, *const c_void),
    pub create_shader_module: unsafe extern "system" fn(
        VkDevice,
        *const VkShaderModuleCreateInfo,
        *const c_void,
        *mut VkShaderModule,
    ) -> VkResult,
    pub destroy_shader_module: unsafe extern "system" fn(VkDevice, VkShaderModule, *const c_void),
    pub create_pipeline_layout: unsafe extern "system" fn(
        VkDevice,
        *const VkPipelineLayoutCreateInfo,
        *const c_void,
        *mut VkPipelineLayout,
    ) -> VkResult,
    pub destroy_pipeline_layout: unsafe extern "system" fn(VkDevice, VkPipelineLayout, *const c_void),
    pub create_pipeline_cache: unsafe extern "system" fn(
        VkDevice,
        *const VkPipelineCacheCreateInfo,
        *const c_void,
        *mut VkPipelineCache,
    ) -> VkResult,
    pub destroy_pipeline_cache: unsafe extern "system" fn(VkDevice, VkPipelineCache, *const c_void),
    /// `vkGetPipelineCacheData`：先传 `pDataSize = 0` 取长度，再按长度取字节（缓存落盘复用）。
    pub get_pipeline_cache_data: unsafe extern "system" fn(
        VkDevice,
        VkPipelineCache,
        *mut usize,
        *mut c_void,
    ) -> VkResult,
    /// `vkMergePipelineCaches`：把已落盘读回的缓存并进当前设备缓存。
    pub merge_pipeline_caches: unsafe extern "system" fn(
        VkDevice,
        VkPipelineCache,
        u32,
        *const VkPipelineCache,
    ) -> VkResult,
    /// 第 2 个参数就是管线缓存（`VkPipelineCache`，空句柄 = 不缓存）——**不是第 5 个**：
    /// 第 5 个是分配器回调。这两者都是指针宽度，写反了不会编译报错，只会让驱动把
    /// 缓存句柄当分配器用，第一句就访问违例（12-14 实测踩过）。
    pub create_graphics_pipelines: unsafe extern "system" fn(
        VkDevice,
        VkPipelineCache,
        u32,
        *const VkGraphicsPipelineCreateInfo,
        *const c_void,
        *mut VkPipeline,
    ) -> VkResult,
    pub destroy_pipeline: unsafe extern "system" fn(VkDevice, VkPipeline, *const c_void),
    pub cmd_begin_render_pass: unsafe extern "system" fn(
        VkCommandBuffer,
        *const VkRenderPassBeginInfo,
        u32,
    ),
    pub cmd_end_render_pass: unsafe extern "system" fn(VkCommandBuffer),
    pub cmd_bind_pipeline: unsafe extern "system" fn(VkCommandBuffer, i32, VkPipeline),
    pub cmd_draw: unsafe extern "system" fn(VkCommandBuffer, u32, u32, u32, u32),
    // ---- M5：几何通路（场景顶点/索引 + 推送常量）----
    pub cmd_bind_vertex_buffers: unsafe extern "system" fn(
        VkCommandBuffer,
        u32,
        u32,
        *const VkBuffer,
        *const u64,
    ),
    pub cmd_bind_index_buffer: unsafe extern "system" fn(
        VkCommandBuffer,
        VkBuffer,
        u64,
        i32,
    ),
    pub cmd_draw_indexed: unsafe extern "system" fn(
        VkCommandBuffer,
        u32,
        u32,
        u32,
        i32,
        u32,
    ),
    pub cmd_draw_indexed_indirect: unsafe extern "system" fn(
        VkCommandBuffer,
        VkBuffer,
        u64,
        u32,
        u32,
    ),
    pub cmd_push_constants: unsafe extern "system" fn(
        VkCommandBuffer,
        VkPipelineLayout,
        u32,
        u32,
        u32,
        *const c_void,
    ),
    pub cmd_set_viewport: unsafe extern "system" fn(VkCommandBuffer, u32, u32, *const VkViewport),
    pub cmd_set_scissor: unsafe extern "system" fn(VkCommandBuffer, u32, u32, *const VkRect2D),
    pub cmd_clear_attachments: unsafe extern "system" fn(
        VkCommandBuffer,
        u32,
        *const VkClearAttachment,
        u32,
        *const VkClearRect,
    ),
    // ---- M2：缓冲与显存（`Buffer::create` / `write` / `read` / `destroy` 的唯一出口）----
    pub create_buffer: unsafe extern "system" fn(
        VkDevice,
        *const VkBufferCreateInfo,
        *const c_void,
        *mut VkBuffer,
    ) -> VkResult,
    pub destroy_buffer: unsafe extern "system" fn(VkDevice, VkBuffer, *const c_void),
    pub get_buffer_memory_requirements:
        unsafe extern "system" fn(VkDevice, VkBuffer, *mut VkMemoryRequirements),
    pub allocate_memory: unsafe extern "system" fn(
        VkDevice,
        *const VkMemoryAllocateInfo,
        *const c_void,
        *mut VkDeviceMemory,
    ) -> VkResult,
    pub free_memory: unsafe extern "system" fn(VkDevice, VkDeviceMemory, *const c_void),
    pub bind_buffer_memory:
        unsafe extern "system" fn(VkDevice, VkBuffer, VkDeviceMemory, u64) -> VkResult,
    /// `vkMapMemory(device, memory, offset, size, flags, ppData)`：**最后一个参数是二级指针**。
    pub map_memory: unsafe extern "system" fn(
        VkDevice,
        VkDeviceMemory,
        u64,
        u64,
        u32,
        *mut *mut c_void,
    ) -> VkResult,
    pub unmap_memory: unsafe extern "system" fn(VkDevice, VkDeviceMemory),
    pub flush_mapped_memory_ranges:
        unsafe extern "system" fn(VkDevice, u32, *const VkMappedMemoryRange) -> VkResult,
    pub invalidate_mapped_memory_ranges:
        unsafe extern "system" fn(VkDevice, u32, *const VkMappedMemoryRange) -> VkResult,
    // ---- M2：描述符（SSBO / UBO 进得了着色器，靠这一组）----
    pub create_descriptor_set_layout: unsafe extern "system" fn(
        VkDevice,
        *const VkDescriptorSetLayoutCreateInfo,
        *const c_void,
        *mut VkDescriptorSetLayout,
    ) -> VkResult,
    pub destroy_descriptor_set_layout:
        unsafe extern "system" fn(VkDevice, VkDescriptorSetLayout, *const c_void),
    pub create_descriptor_pool: unsafe extern "system" fn(
        VkDevice,
        *const VkDescriptorPoolCreateInfo,
        *const c_void,
        *mut VkDescriptorPool,
    ) -> VkResult,
    pub destroy_descriptor_pool: unsafe extern "system" fn(VkDevice, VkDescriptorPool, *const c_void),
    pub allocate_descriptor_sets: unsafe extern "system" fn(
        VkDevice,
        *const VkDescriptorSetAllocateInfo,
        *mut VkDescriptorSet,
    ) -> VkResult,
    pub free_descriptor_sets:
        unsafe extern "system" fn(VkDevice, VkDescriptorPool, u32, *const VkDescriptorSet) -> VkResult,
    pub update_descriptor_sets: unsafe extern "system" fn(
        VkDevice,
        u32,
        *const VkWriteDescriptorSet,
        u32,
        *const c_void,
    ),
    pub cmd_bind_descriptor_sets: unsafe extern "system" fn(
        VkCommandBuffer,
        i32,
        VkPipelineLayout,
        u32,
        u32,
        *const VkDescriptorSet,
        u32,
        *const u32,
    ),
    // ---- M2：计算管线与派发（整条 compute 链的核心三句）----
    /// `pipelineCache` 这条链仍不用缓存（传 0 = `VK_NULL_HANDLE`），所以按 `*const c_void` 收；
    /// 图形管线那边已经有 `VkPipelineCache` 句柄类型，走类型安全的那版。
    pub create_compute_pipelines: unsafe extern "system" fn(
        VkDevice,
        usize,
        u32,
        *const VkComputePipelineCreateInfo,
        *const c_void,
        *mut VkPipeline,
    ) -> VkResult,
    pub cmd_dispatch: unsafe extern "system" fn(VkCommandBuffer, u32, u32, u32),
    pub cmd_copy_buffer:
        unsafe extern "system" fn(VkCommandBuffer, VkBuffer, VkBuffer, u32, *const VkBufferCopy),
    /// `vkCmdCopyImageToBuffer`：图像 → 缓冲（回读像素的唯一出口）。
    pub cmd_copy_image_to_buffer: unsafe extern "system" fn(
        VkCommandBuffer,
        VkImage,
        i32,
        VkBuffer,
        u32,
        *const VkBufferImageCopy,
    ),
}

impl DeviceFns {
    /// 是什么：经 `vkGetInstanceProcAddr` 取 M3 需要的设备级入口。
    /// 参数：`instance` 实例句柄；`gpa` 入口表里的 `vkGetInstanceProcAddr`。
    /// 返回：`Ok` = 全齐；`Err(入口名)` = 缺哪个。
    /// 用在哪：`Adapter::create_device` 建设备时一次取齐，挂在 `Device` 上。
    pub fn load(
        instance: VkInstance,
        gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            create_command_pool: resolve(instance, gpa, "vkCreateCommandPool")?,
            destroy_command_pool: resolve(instance, gpa, "vkDestroyCommandPool")?,
            allocate_command_buffers: resolve(instance, gpa, "vkAllocateCommandBuffers")?,
            free_command_buffers: resolve(instance, gpa, "vkFreeCommandBuffers")?,
            begin_command_buffer: resolve(instance, gpa, "vkBeginCommandBuffer")?,
            end_command_buffer: resolve(instance, gpa, "vkEndCommandBuffer")?,
            cmd_pipeline_barrier: resolve(instance, gpa, "vkCmdPipelineBarrier")?,
            cmd_clear_color_image: resolve(instance, gpa, "vkCmdClearColorImage")?,
            create_semaphore: resolve(instance, gpa, "vkCreateSemaphore")?,
            destroy_semaphore: resolve(instance, gpa, "vkDestroySemaphore")?,
            create_fence: resolve(instance, gpa, "vkCreateFence")?,
            destroy_fence: resolve(instance, gpa, "vkDestroyFence")?,
            queue_submit: resolve(instance, gpa, "vkQueueSubmit")?,
            wait_for_fences: resolve(instance, gpa, "vkWaitForFences")?,
            reset_fences: resolve(instance, gpa, "vkResetFences")?,
            device_wait_idle: resolve(instance, gpa, "vkDeviceWaitIdle")?,
            acquire_next_image: resolve(instance, gpa, "vkAcquireNextImageKHR")?,
            queue_present: resolve(instance, gpa, "vkQueuePresentKHR")?,
            create_image_view: resolve(instance, gpa, "vkCreateImageView")?,
            destroy_image_view: resolve(instance, gpa, "vkDestroyImageView")?,
            create_sampler: resolve(instance, gpa, "vkCreateSampler")?,
            destroy_sampler: resolve(instance, gpa, "vkDestroySampler")?,
            create_image: resolve(instance, gpa, "vkCreateImage")?,
            destroy_image: resolve(instance, gpa, "vkDestroyImage")?,
            get_image_memory_requirements: resolve(instance, gpa, "vkGetImageMemoryRequirements")?,
            bind_image_memory: resolve(instance, gpa, "vkBindImageMemory")?,
            create_render_pass: resolve(instance, gpa, "vkCreateRenderPass")?,
            destroy_render_pass: resolve(instance, gpa, "vkDestroyRenderPass")?,
            create_framebuffer: resolve(instance, gpa, "vkCreateFramebuffer")?,
            destroy_framebuffer: resolve(instance, gpa, "vkDestroyFramebuffer")?,
            create_shader_module: resolve(instance, gpa, "vkCreateShaderModule")?,
            destroy_shader_module: resolve(instance, gpa, "vkDestroyShaderModule")?,
            create_pipeline_layout: resolve(instance, gpa, "vkCreatePipelineLayout")?,
            destroy_pipeline_layout: resolve(instance, gpa, "vkDestroyPipelineLayout")?,
            create_pipeline_cache: resolve(instance, gpa, "vkCreatePipelineCache")?,
    destroy_pipeline_cache: resolve(instance, gpa, "vkDestroyPipelineCache")?,
    get_pipeline_cache_data: resolve(instance, gpa, "vkGetPipelineCacheData")?,
    merge_pipeline_caches: resolve(instance, gpa, "vkMergePipelineCaches")?,
    create_graphics_pipelines: resolve(instance, gpa, "vkCreateGraphicsPipelines")?,
            destroy_pipeline: resolve(instance, gpa, "vkDestroyPipeline")?,
            cmd_begin_render_pass: resolve(instance, gpa, "vkCmdBeginRenderPass")?,
            cmd_end_render_pass: resolve(instance, gpa, "vkCmdEndRenderPass")?,
            cmd_bind_pipeline: resolve(instance, gpa, "vkCmdBindPipeline")?,
            cmd_draw: resolve(instance, gpa, "vkCmdDraw")?,
    cmd_bind_vertex_buffers: resolve(instance, gpa, "vkCmdBindVertexBuffers")?,
    cmd_bind_index_buffer: resolve(instance, gpa, "vkCmdBindIndexBuffer")?,
    cmd_draw_indexed: resolve(instance, gpa, "vkCmdDrawIndexed")?,
    cmd_draw_indexed_indirect: resolve(instance, gpa, "vkCmdDrawIndexedIndirect")?,
    cmd_push_constants: resolve(instance, gpa, "vkCmdPushConstants")?,
            cmd_set_viewport: resolve(instance, gpa, "vkCmdSetViewport")?,
            cmd_set_scissor: resolve(instance, gpa, "vkCmdSetScissor")?,
            cmd_clear_attachments: resolve(instance, gpa, "vkCmdClearAttachments")?,
            create_buffer: resolve(instance, gpa, "vkCreateBuffer")?,
            destroy_buffer: resolve(instance, gpa, "vkDestroyBuffer")?,
            get_buffer_memory_requirements: resolve(
                instance,
                gpa,
                "vkGetBufferMemoryRequirements",
            )?,
            allocate_memory: resolve(instance, gpa, "vkAllocateMemory")?,
            free_memory: resolve(instance, gpa, "vkFreeMemory")?,
            bind_buffer_memory: resolve(instance, gpa, "vkBindBufferMemory")?,
            map_memory: resolve(instance, gpa, "vkMapMemory")?,
            unmap_memory: resolve(instance, gpa, "vkUnmapMemory")?,
            flush_mapped_memory_ranges: resolve(instance, gpa, "vkFlushMappedMemoryRanges")?,
            invalidate_mapped_memory_ranges: resolve(
                instance,
                gpa,
                "vkInvalidateMappedMemoryRanges",
            )?,
            create_descriptor_set_layout: resolve(
                instance,
                gpa,
                "vkCreateDescriptorSetLayout",
            )?,
            destroy_descriptor_set_layout: resolve(
                instance,
                gpa,
                "vkDestroyDescriptorSetLayout",
            )?,
            create_descriptor_pool: resolve(instance, gpa, "vkCreateDescriptorPool")?,
            destroy_descriptor_pool: resolve(instance, gpa, "vkDestroyDescriptorPool")?,
            allocate_descriptor_sets: resolve(instance, gpa, "vkAllocateDescriptorSets")?,
            free_descriptor_sets: resolve(instance, gpa, "vkFreeDescriptorSets")?,
            update_descriptor_sets: resolve(instance, gpa, "vkUpdateDescriptorSets")?,
            cmd_bind_descriptor_sets: resolve(instance, gpa, "vkCmdBindDescriptorSets")?,
            create_compute_pipelines: resolve(instance, gpa, "vkCreateComputePipelines")?,
            cmd_dispatch: resolve(instance, gpa, "vkCmdDispatch")?,
            cmd_copy_buffer: resolve(instance, gpa, "vkCmdCopyBuffer")?,
    cmd_copy_image_to_buffer: resolve(instance, gpa, "vkCmdCopyImageToBuffer")?,
        })
    }
}

/// 本轮用到的 Vulkan 入口表。
///
/// 装 9 个：约定的 7 个 + `vkGetPhysicalDeviceQueueFamilyProperties`（族号不猜 0）
/// + `vkGetInstanceProcAddr`（**扩展入口必须经它取**，`ffi/mod.rs` 已写这条：
/// 部分驱动不从库里导出 `vkCreateWin32SurfaceKHR`，直接 `dlsym` 会拿到空指针）。
#[derive(Clone, Copy)]
pub struct VulkanFns {
    pub create_instance: unsafe extern "system" fn(
        *const VkInstanceCreateInfo,
        *const c_void,
        *mut VkInstance,
    ) -> VkResult,
    pub destroy_instance: unsafe extern "system" fn(VkInstance, *const c_void),
    pub enumerate_physical_devices:
        unsafe extern "system" fn(VkInstance, *mut u32, *mut VkPhysicalDevice) -> VkResult,
    pub get_physical_device_properties:
        unsafe extern "system" fn(VkPhysicalDevice, *mut VkPhysicalDevicePropertiesStorage),
    pub get_queue_family_properties:
        unsafe extern "system" fn(VkPhysicalDevice, *mut u32, *mut VkQueueFamilyProperties),
    /// `vkEnumerateDeviceExtensionProperties`：设备扩展名的唯一来源（能力门禁靠它）。
    pub enumerate_device_extension_properties: unsafe extern "system" fn(
        VkPhysicalDevice,
        *const std::ffi::c_char,
        *mut u32,
        *mut VkExtensionProperties,
    ) -> VkResult,
    /// `vkGetPhysicalDeviceMemoryProperties`：选内存类型的唯一依据（缓冲创建要用）。
    pub get_physical_device_memory_properties:
        unsafe extern "system" fn(VkPhysicalDevice, *mut VkPhysicalDeviceMemoryProperties),
    pub create_device: unsafe extern "system" fn(
        VkPhysicalDevice,
        *const VkDeviceCreateInfo,
        *const c_void,
        *mut VkDevice,
    ) -> VkResult,
    pub get_device_queue: unsafe extern "system" fn(VkDevice, u32, u32, *mut VkQueue),
    pub destroy_device: unsafe extern "system" fn(VkDevice, *const c_void),
    /// `vkGetInstanceProcAddr(instance, name)`：取扩展入口的唯一正道。
    pub get_instance_proc_addr:
        unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
}

/// surface 相关的三个扩展入口（P2 用）。
///
/// 由 [`SurfaceFns::load`] 经 `vkGetInstanceProcAddr` 逐个取名，不从库里直接取。
#[derive(Clone, Copy)]
pub struct SurfaceFns {
    pub create_win32_surface: unsafe extern "system" fn(
        VkInstance,
        *const VkWin32SurfaceCreateInfoKHR,
        *const c_void,
        *mut VkSurfaceKHR,
    ) -> VkResult,
    pub destroy_surface: unsafe extern "system" fn(VkInstance, VkSurfaceKHR, *const c_void),
    pub get_physical_device_surface_capabilities: unsafe extern "system" fn(
        VkPhysicalDevice,
        VkSurfaceKHR,
        *mut VkSurfaceCapabilitiesKHR,
    ) -> VkResult,
    pub get_physical_device_surface_formats: unsafe extern "system" fn(
        VkPhysicalDevice,
        VkSurfaceKHR,
        *mut u32,
        *mut VkSurfaceFormatKHR,
    ) -> VkResult,
    pub get_physical_device_surface_present_modes: unsafe extern "system" fn(
        VkPhysicalDevice,
        VkSurfaceKHR,
        *mut u32,
        *mut i32,
    ) -> VkResult,
}

impl SurfaceFns {
    /// 是什么：经 `vkGetInstanceProcAddr` 取 surface 的三个扩展入口。
    /// 参数：`instance` 实例句柄；`gpa` 入口表里的 `vkGetInstanceProcAddr`。
    /// 返回：`Ok` = 三个入口齐全；`Err(入口名)` = 缺哪个（多半是 `VK_KHR_win32_surface` 没开）。
    /// 用在哪：`Surface::from_handle` 的第一道门。
    pub fn load(
        instance: VkInstance,
        gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            create_win32_surface: resolve(
                instance,
                gpa,
                "vkCreateWin32SurfaceKHR",
            )?,
            destroy_surface: resolve(instance, gpa, "vkDestroySurfaceKHR")?,
            get_physical_device_surface_capabilities: resolve(
                instance,
                gpa,
                "vkGetPhysicalDeviceSurfaceCapabilitiesKHR",
            )?,
            get_physical_device_surface_formats: resolve(
                instance,
                gpa,
                "vkGetPhysicalDeviceSurfaceFormatsKHR",
            )?,
            get_physical_device_surface_present_modes: resolve(
                instance,
                gpa,
                "vkGetPhysicalDeviceSurfacePresentModesKHR",
            )?,
        })
    }
}

/// 经 `vkGetInstanceProcAddr` 取一个扩展入口。
///
/// SAFETY 依据：`T` 的每种具体化都是本文件里逐条声明的 `unsafe extern "system" fn`，
/// 签名照抄 Vulkan 头文件；名字来自调用方的字段名，与签名一一对应。
/// `vkGetInstanceProcAddr` 对不存在的入口返回 null，这里先判空。
fn resolve<T: Copy>(
    instance: VkInstance,
    gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void,
    name: &'static str,
) -> Result<T, &'static str> {
    let c_name = std::ffi::CString::new(name).map_err(|_| name)?;
    // SAFETY: `instance` 由调用方持有且有效；`c_name` 活到本次调用结束。
    let raw = unsafe { gpa(instance, c_name.as_ptr()) };
    if raw.is_null() {
        return Err(name);
    }
    // SAFETY: 见上——非空，且 `T` 就是 `name` 对应入口的真实签名。
    Ok(unsafe { core::mem::transmute_copy::<*const c_void, T>(&raw) })
}

impl VulkanFns {
    /// 是什么：从已打开的 Vulkan 加载器库里取出这 9 个入口。
    /// 参数：`library` —— `Library::open_first(&["vulkan-1.dll", "libvulkan.so.1"])` 的产物。
    /// 返回：`Ok` = 九个入口齐全；`Err(名字)` = 缺哪一个（**返回缺失的入口名**，
    ///   调用方直接把它写进降级原因，不猜「大概是驱动坏了」）。
    /// 用在哪：`Instance::new` 里加载完库之后的第二道门。
    pub fn load(library: &Library) -> Result<Self, &'static str> {
        Ok(Self {
            create_instance: take(library, "vkCreateInstance")?,
            destroy_instance: take(library, "vkDestroyInstance")?,
            enumerate_physical_devices: take(library, "vkEnumeratePhysicalDevices")?,
            get_physical_device_properties: take(library, "vkGetPhysicalDeviceProperties")?,
            get_queue_family_properties: take(library, "vkGetPhysicalDeviceQueueFamilyProperties")?,
            enumerate_device_extension_properties: take(
                library,
                "vkEnumerateDeviceExtensionProperties",
            )?,
            get_physical_device_memory_properties: take(
                library,
                "vkGetPhysicalDeviceMemoryProperties",
            )?,
            create_device: take(library, "vkCreateDevice")?,
            get_device_queue: take(library, "vkGetDeviceQueue")?,
            destroy_device: take(library, "vkDestroyDevice")?,
            get_instance_proc_addr: take(library, "vkGetInstanceProcAddr")?,
        })
    }
}

/// 把符号地址转成具体函数指针类型。
///
/// SAFETY 依据：`T` 的每一种具体化都是本文件里逐字声明的 `unsafe extern "system" fn`，
/// 签名照抄 Vulkan 头文件（参数顺序、指针层级、返回类型一致）；符号名与签名一一对应，
/// 由 [`VulkanFns::load`] 的字段名固定。`symbol` 失败时返回空指针，这里先判空再转。
fn take<T: Copy>(library: &Library, name: &'static str) -> Result<T, &'static str> {
    let raw = library.symbol(name).ok_or(name)?;
    if raw.is_null() {
        return Err(name);
    }
    // SAFETY: 见上——`raw` 非空，且 `T` 是 `name` 对应入口的真实签名。
    Ok(unsafe { core::mem::transmute_copy::<*const (), T>(&raw) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 结构体字节数：驱动按 `sizeof` 写，我们的 `repr(C)` 必须一模一样。
    ///
    /// 数值来自 Vulkan 头文件在 64 位目标的 `sizeof`；这些断言的作用是「改字段就炸」，
    /// 而不是「证明我们记得对」——后者只能由真驱动跑一遍来证明。
    #[test]
    fn struct_sizes_match_vulkan_abi() {
        assert_eq!(core::mem::size_of::<VkApplicationInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkInstanceCreateInfo>(), 64);
        assert_eq!(core::mem::size_of::<VkDeviceQueueCreateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDeviceCreateInfo>(), 72);
        assert_eq!(core::mem::size_of::<VkQueueFamilyProperties>(), 24);
        // M2：缓冲与显存。这几个数错一个，驱动就会按错的偏移写，表现为「创建成功但读回是垃圾」。
        assert_eq!(core::mem::size_of::<VkBufferCreateInfo>(), 56);
        assert_eq!(core::mem::size_of::<VkMemoryRequirements>(), 24);
        assert_eq!(core::mem::size_of::<VkMemoryAllocateInfo>(), 32);
        assert_eq!(core::mem::size_of::<VkMemoryType>(), 8);
        assert_eq!(core::mem::size_of::<VkMemoryHeap>(), 16);
        assert_eq!(core::mem::size_of::<VkPhysicalDeviceMemoryProperties>(), 520);
        assert_eq!(core::mem::size_of::<VkMappedMemoryRange>(), 40);
        assert_eq!(core::mem::size_of::<VkBufferMemoryBarrier>(), 56);
        assert_eq!(core::mem::size_of::<VkBufferCopy>(), 24);
        // M2：描述符与计算管线。
        assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutBinding>(), 24);
        assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutCreateInfo>(), 32);
        assert_eq!(core::mem::size_of::<VkDescriptorPoolSize>(), 8);
        assert_eq!(core::mem::size_of::<VkDescriptorPoolCreateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDescriptorSetAllocateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDescriptorBufferInfo>(), 24);
        assert_eq!(core::mem::size_of::<VkWriteDescriptorSet>(), 64);
        // 采样器与描述符图像项：纹理侧描述符的最小两件（错一个字段整块错位）。
        assert_eq!(core::mem::size_of::<VkSamplerCreateInfo>(), 80);
        // 管线缓存：`flags` 后还有 4 字节补白，漏了这段指针就整体错位。
        assert_eq!(core::mem::size_of::<VkPipelineCacheCreateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDescriptorImageInfo>(), 24);
        assert_eq!(core::mem::size_of::<VkPipelineShaderStageCreateInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkComputePipelineCreateInfo>(), 96);
        assert_eq!(core::mem::size_of::<VkExtent3D>(), 12);
        // P2：surface 三件。
        assert_eq!(core::mem::size_of::<VkExtent2D>(), 8);
        assert_eq!(core::mem::size_of::<VkWin32SurfaceCreateInfoKHR>(), 40);
        assert_eq!(core::mem::size_of::<VkSurfaceCapabilitiesKHR>(), 52);
        // M3：清屏 + 呈现链路的结构体。
        assert_eq!(core::mem::size_of::<VkSwapchainCreateInfoKHR>(), 104);
        assert_eq!(core::mem::size_of::<VkClearColorValue>(), 16);
        assert_eq!(core::mem::size_of::<VkImageSubresourceRange>(), 20);
        assert_eq!(
            core::mem::size_of::<VkImageMemoryBarrier>(),
            72,
            "40 是「到 image 字段为止」的偏移；整结构含 subresourceRange 且 8 对齐 = 72"
        );
        assert_eq!(core::mem::size_of::<VkCommandPoolCreateInfo>(), 24);
        assert_eq!(
            core::mem::size_of::<VkCommandBufferAllocateInfo>(),
            32,
            "sType4+pad4+pNext8+commandPool8+level4+count4 = 32（句柄宽度已经算在 pNext 之后的 8 里，别再加一次）"
        );
        assert_eq!(core::mem::size_of::<VkCommandBufferBeginInfo>(), 32);
        assert_eq!(
            core::mem::size_of::<VkSubmitInfo>(),
            72,
            "两对「指针 + 计数 + 对齐垫」把 40 撑到 72"
        );
        assert_eq!(core::mem::size_of::<VkPresentInfoKHR>(), 64);
        assert_eq!(core::mem::size_of::<VkSemaphoreCreateInfo>(), 24);
        assert_eq!(core::mem::size_of::<VkFenceCreateInfo>(), 24);
        // M4：渲染通道 / 管线 / 绘制。数值来自 Vulkan 头文件在 64 位目标的 sizeof。
        assert_eq!(core::mem::size_of::<VkComponentMapping>(), 16);
        assert_eq!(core::mem::size_of::<VkImageViewCreateInfo>(), 80);
        assert_eq!(core::mem::size_of::<VkAttachmentDescription>(), 36);
        assert_eq!(core::mem::size_of::<VkAttachmentReference>(), 8);
        assert_eq!(core::mem::size_of::<VkSubpassDescription>(), 72);
        assert_eq!(core::mem::size_of::<VkSubpassDependency>(), 28);
        assert_eq!(core::mem::size_of::<VkRenderPassCreateInfo>(), 64);
        assert_eq!(
            core::mem::size_of::<VkFramebufferCreateInfo>(),
            64,
            "renderPass 要 8 对齐（20→24），pAttachments 24→40，尾部落 60 再补到 64"
        );
        assert_eq!(core::mem::size_of::<VkShaderModuleCreateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkPipelineShaderStageCreateInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkPipelineVertexInputStateCreateInfo>(), 48);
        // M5：顶点取数与推送常量。
        assert_eq!(core::mem::size_of::<VkVertexInputBindingDescription>(), 12);
        assert_eq!(core::mem::size_of::<VkVertexInputAttributeDescription>(), 16);
        assert_eq!(
            core::mem::size_of::<VkPushConstantRange>(),
            12,
            "stageFlags 0-4 / offset 4-8 / size 8-12；多一个填充字驱动就读到下一段"
        );
        assert_eq!(
            core::mem::size_of::<VkBufferImageCopy>(),
            56,
            "offset 8 + rowLen 4 + imgH 4 + subresource 16 + offset3 12 + extent3 12"
        );
        assert_eq!(core::mem::size_of::<VkImageSubresourceLayers>(), 16);
        assert_eq!(core::mem::size_of::<VkOffset3D>(), 12);
        assert_eq!(core::mem::size_of::<VkPipelineInputAssemblyStateCreateInfo>(), 32);
        assert_eq!(core::mem::size_of::<VkPipelineViewportStateCreateInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkPipelineRasterizationStateCreateInfo>(), 64);
        assert_eq!(core::mem::size_of::<VkPipelineMultisampleStateCreateInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkPipelineColorBlendAttachmentState>(), 32);
        assert_eq!(
            core::mem::size_of::<VkPipelineColorBlendStateCreateInfo>(),
            56,
            "flags 16-20 / logicOpEnable 20-24 / logicOp 24-28 / attCount 28-32 / pAtt 32-40 / blendConstants 40-56"
        );
        assert_eq!(core::mem::size_of::<VkPipelineDynamicStateCreateInfo>(), 32);
        assert_eq!(core::mem::size_of::<VkPipelineLayoutCreateInfo>(), 48);
        assert_eq!(core::mem::size_of::<VkGraphicsPipelineCreateInfo>(), 144);
        assert_eq!(core::mem::size_of::<VkRenderPassBeginInfo>(), 64);
        assert_eq!(core::mem::size_of::<VkClearValue>(), 16);
        assert_eq!(core::mem::size_of::<VkRect2D>(), 16);
        assert_eq!(core::mem::size_of::<VkViewport>(), 24);
        // 前缀 292 = 4×5 + 256 + 16；整块 824 = 292 + 512(limits) + 20(sparse)。
        assert_eq!(core::mem::size_of::<VkPhysicalDeviceProperties>(), 292);
        assert_eq!(core::mem::size_of::<VkPhysicalDevicePropertiesStorage>(), 824);
        assert_eq!(
            core::mem::align_of::<VkPhysicalDevicePropertiesStorage>(),
            8,
            "limits 里有 VkDeviceSize（8 字节对齐），整块必须 8 对齐"
        );
    }

    /// 前缀的字段偏移：读 `deviceName` 的地址算错一格就是读到 `deviceType` 的尾巴。
    #[test]
    fn properties_prefix_offsets_are_where_the_driver_writes() {
        let props = VkPhysicalDevicePropertiesStorage::zeroed();
        let base = (&props) as *const VkPhysicalDevicePropertiesStorage as usize;
        let prefix = (&props.prefix) as *const VkPhysicalDeviceProperties as usize;
        assert_eq!(prefix - base, 0, "前缀就在整块的头部");
        let name = props.prefix.name_bytes().as_ptr() as usize;
        assert_eq!(name - base, 20, "deviceName 在 20（api/driver/vendor/device/type 之后）");
        assert_eq!(props.prefix.name_bytes().len(), 256);
    }

    /// 版本号拼/拆互逆：面板上要的是三段十进制。
    #[test]
    fn version_split_round_trips() {
        let v = make_version(1, 3, 275);
        assert_eq!(split_version(v), (1, 3, 275));
        assert_eq!(split_version(VK_API_VERSION_1_0), (1, 0, 0));
        let v = make_version(1023, 1023, 4095);
        assert_eq!(
            split_version(v),
            (1023, 1023, 4095),
            "三段是 10/10/12 位：major/minor 上限 1023、patch 上限 4095"
        );
    }

    /// 图形位判读。
    #[test]
    fn queue_family_graphics_bit() {
        let mut q = VkQueueFamilyProperties::default();
        assert!(!q.has_graphics());
        q.queue_flags = VK_QUEUE_GRAPHICS_BIT | 0x0000_0004; // 图形 + 计算
        assert!(q.has_graphics());
    }

    /// 空句柄判读：`VK_NULL_HANDLE` 是全 0。
    #[test]
    fn null_handles_are_zero() {
        assert!(VkInstance::NULL.is_null());
        assert!(VkDevice::NULL.is_null());
        assert!(VkQueue::NULL.is_null());
        assert!(!VkInstance(1).is_null());
    }
}