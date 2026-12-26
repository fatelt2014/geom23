// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：Vulkan 实例的唯一入口。
//! 参数和返回：Instance 的创建与校验层开关；enumerate_adapters() 列出物理设备。
//! 一般用法：进程内只建一次，随 Adapter 枚举与 Device 创建一起用。
//! 用在案例：3D 案例 的启动阶段

use std::ffi::{CString, c_char};
use std::ptr;

use crate::dynamic_lib::Library;

use crate::GpuError;
use crate::adapter::Adapter;
use crate::ffi::vulkan::{
  VK_API_VERSION_1_0, VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_WIN32_SURFACE_EXTENSION_NAME,
  VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_SUCCESS, VkApplicationInfo,
  VkInstance, VkInstanceCreateInfo, VulkanFns,
};

/// 运行时库的候选名：Windows 一种，Linux/鸿蒙两种命名都试。
///
/// 排在最前的是本机实测存在的那一个（`C:\Windows\System32\vulkan-1.dll`）；
/// 候选列表而不是单名，是因为「换台机器就要改代码」是不可接受的。
pub const RUNTIME_CANDIDATES: &[&str] = &["vulkan-1.dll", "libvulkan.so.1", "libvulkan.so"];

/// 引擎名（上送驱动的 `pEngineName`）。
const ENGINE_NAME: &str = "geom23";

/// Vulkan 实例。
///
/// 持有句柄与入口表；**不持有**加载器库（见文件头约定）。
pub struct Instance {
  handle: VkInstance,
  fns: VulkanFns,
  /// 建实例时是否请求了 `VK_KHR_surface` + `VK_KHR_win32_surface`（Windows 上为 `true`）。
  win32Surface: bool,
}

impl Instance {
  // - 作用：是什么
  // - 参数：（&str，appName：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`instance::new(appName)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(appName: &str) -> Result<Self, GpuError> {
    Self::newWithCandidates(appName, RUNTIME_CANDIDATES)
  }

  // - 作用：是什么
  // - 参数：（&str，appName：借用）；（&[&str]，candidates：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`instance::newWithCandidates(appName, candidates)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn newWithCandidates(appName: &str, candidates: &[&str]) -> Result<Self, GpuError> {
    let library = Library::openFirst(candidates).map_err(|_| GpuError::NoRuntime)?;
    let fns = VulkanFns::load(&library).map_err(|missing| {
      // 缺哪个入口就报哪个名字：让「驱动装了一半」与「装的不是 ICD 加载器」分得开。
      GpuError::Unsupported(match missing {
        "vkCreateInstance" => "Vulkan 运行库里没有 vkCreateInstance（装的不是 ICD 加载器）",
        _ => "Vulkan 运行库缺必需入口",
      })
    })?;

    let app = CString::new(appName).map_err(|_| GpuError::Unsupported("应用名含 NUL 字节"))?;
    let engine = CString::new(ENGINE_NAME).map_err(|_| GpuError::Unsupported("引擎名非法"))?;

    // surface 需要的两个实例扩展：`VK_KHR_surface` + 平台 surface 扩展。
    //
    // 只在 Windows 上请求（本轮只有 Win32 surface 后端）；不请求时 `vkCreateWin32SurfaceKHR`
    // 经 `vkGetInstanceProcAddr` 也取不到，`Surface::from_handle` 会当场报 `Unsupported`。
    // 请求失败由 `vkCreateInstance` 返回 `VK_ERROR_EXTENSION_NOT_PRESENT(-7)`——
    // 按新规则这是「GPU 这条路失败」，不接 CPU 回落。
    let extensions: &[&str] = if cfg!(target_os = "windows") {
      &[VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_WIN32_SURFACE_EXTENSION_NAME]
    } else {
      &[]
    };
    let mut extensionNames: Vec<CString> = Vec::with_capacity(extensions.len());
    for name in extensions {
      extensionNames.push(CString::new(*name).map_err(|_| GpuError::Unsupported("扩展名含 NUL 字节"))?);
    }
    let extensionPtrs: Vec<*const c_char> = extensionNames.iter().map(|name| name.as_ptr()).collect();

    let appInfo = VkApplicationInfo {
      sType: VK_STRUCTURE_TYPE_APPLICATION_INFO,
      pNext: ptr::null(),
      pApplicationName: app.as_ptr(),
      applicationVersion: 1,
      pEngineName: engine.as_ptr(),
      engineVersion: 1,
      apiVersion: VK_API_VERSION_1_0,
    };
    let createInfo = VkInstanceCreateInfo {
      sType: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      pApplicationInfo: &appInfo,
      enabledLayerCount: 0,
      ppEnabledLayerNames: ptr::null(),
      enabledExtensionCount: extensionPtrs.len() as u32,
      ppEnabledExtensionNames: if extensionPtrs.is_empty() {
        ptr::null()
      } else {
        extensionPtrs.as_ptr()
      },
    };

    let mut handle = VkInstance::NULL;
    // SAFETY: 所有入参的生命周期都覆盖本次调用——`app_info` / `create_info` / `extension_ptrs`
    // 都是本栈上的值，`extension_ptrs` 里每个指针指向 `extension_names` 的 `CString`，
    // 同样活到调用结束；`p_next` 为 null，层不启用；结构体布局由 `ffi::vulkan` 的字节数断言兜着。
    let code = unsafe { (fns.createInstance)(&createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      // 成功返回却给空句柄：驱动自己坏了，不许拿空句柄往下走。
      return Err(GpuError::Unsupported("vkCreateInstance 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      fns,
      win32Surface: !extensions.is_empty(),
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`instance::hasWin32Surface(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn hasWin32Surface(&self) -> bool {
    self.win32Surface
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（VkInstance，值结果）
  // - 常见使用方法：`instance::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkInstance {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Instance::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本实例创建且非空；`pAllocator` 为 null（Vulkan 默认分配器）。
    unsafe { (self.fns.destroyInstance)(self.handle, ptr::null()) };
  }

  // - 作用：入口表
  // - 参数：（&self，self：借用）
  // - 返回：（&VulkanFns，借用结果）
  // - 常见使用方法：`instance::fns(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn fns(&self) -> &VulkanFns {
    &self.fns
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<Vec<Adapter>, GpuError>，结果结果）
  // - 常见使用方法：`instance::enumerateAdapters(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn enumerateAdapters(&self) -> Result<Vec<Adapter>, GpuError> {
    crate::adapter::enumerate(self.handle, self.fns())
  }
}

#[cfg(test)]
#[path = "../tests_src/instance__tests.rs"]
mod tests;
