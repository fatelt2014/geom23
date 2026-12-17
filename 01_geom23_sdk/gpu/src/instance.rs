// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Vulkan 实例的唯一入口。
//! 参数和返回：Instance 的创建与校验层开关；enumerate_adapters() 列出物理设备。
//! 一般用法：进程内只建一次，随 Adapter 枚举与 Device 创建一起用。
//! 用在案例：3D 案例 的启动阶段

use std::ffi::{c_char, CString};
use std::ptr;

use geom23_platform::dynamic_lib::Library;

use crate::adapter::Adapter;
use crate::ffi::vulkan::{
    VkApplicationInfo, VkInstance, VkInstanceCreateInfo, VulkanFns, VK_API_VERSION_1_0,
    VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_WIN32_SURFACE_EXTENSION_NAME,
    VK_STRUCTURE_TYPE_APPLICATION_INFO, VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, VK_SUCCESS,
};
use crate::GpuError;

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
    win32_surface: bool,
}

impl Instance {
    /// 是什么：用默认候选库名录一个 Vulkan 实例。
    /// 参数：`app_name` —— 上送驱动的应用名（面板/驱动面板里能看见；空串也合法）。
    /// 返回：`Ok(Instance)`；`GpuError::NoRuntime` = 候选库一个都打不开；
    ///   `GpuError::Unsupported(..)` = 库在但缺入口（返回缺失的入口名）；
    ///   `GpuError::Vk(code)` = `vkCreateInstance` 的失败码。
    /// 用在哪：GPU 通路的第一个动作（`try_gpu()` / 案例面板的「后端」行）。
    pub fn new(app_name: &str) -> Result<Self, GpuError> {
        Self::new_with_candidates(app_name, RUNTIME_CANDIDATES)
    }

    /// 是什么：同上，但**自己指定**候选库名。
    /// 参数：`app_name` 同 [`Self::new`]；`candidates` 按顺序尝试的库名。
    /// 返回：同 [`Self::new`]。
    /// 用在哪：单测（传一个必然不存在的库名钉住 `NoRuntime` 路径，不依赖本机有没有驱动）；
    ///   以及将来换库名（MoltenVK / 厂商 ICD 直连）的调用点。
    pub fn new_with_candidates(app_name: &str, candidates: &[&str]) -> Result<Self, GpuError> {
        let library = Library::open_first(candidates).map_err(|_| GpuError::NoRuntime)?;
        let fns = VulkanFns::load(&library).map_err(|missing| {
            // 缺哪个入口就报哪个名字：让「驱动装了一半」与「装的不是 ICD 加载器」分得开。
            GpuError::Unsupported(match missing {
                "vkCreateInstance" => "Vulkan 运行库里没有 vkCreateInstance（装的不是 ICD 加载器）",
                _ => "Vulkan 运行库缺必需入口",
            })
        })?;

        let app = CString::new(app_name).map_err(|_| GpuError::Unsupported("应用名含 NUL 字节"))?;
        let engine = CString::new(ENGINE_NAME).map_err(|_| GpuError::Unsupported("引擎名非法"))?;

        // surface 需要的两个实例扩展：`VK_KHR_surface` + 平台 surface 扩展。
        //
        // 只在 Windows 上请求（本轮只有 Win32 surface 后端）；不请求时 `vkCreateWin32SurfaceKHR`
        // 经 `vkGetInstanceProcAddr` 也取不到，`Surface::from_handle` 会当场报 `Unsupported`。
        // 请求失败由 `vkCreateInstance` 返回 `VK_ERROR_EXTENSION_NOT_PRESENT(-7)`——
        // 按新规则这是「GPU 这条路失败」，不接 CPU 回落。
        let extensions: &[&str] = if cfg!(target_os = "windows") {
            &[
                VK_KHR_SURFACE_EXTENSION_NAME,
                VK_KHR_WIN32_SURFACE_EXTENSION_NAME,
            ]
        } else {
            &[]
        };
        let mut extension_names: Vec<CString> = Vec::with_capacity(extensions.len());
        for name in extensions {
            extension_names
                .push(CString::new(*name).map_err(|_| GpuError::Unsupported("扩展名含 NUL 字节"))?);
        }
        let extension_ptrs: Vec<*const c_char> =
            extension_names.iter().map(|name| name.as_ptr()).collect();

        let app_info = VkApplicationInfo {
            s_type: VK_STRUCTURE_TYPE_APPLICATION_INFO,
            p_next: ptr::null(),
            p_application_name: app.as_ptr(),
            application_version: 1,
            p_engine_name: engine.as_ptr(),
            engine_version: 1,
            api_version: VK_API_VERSION_1_0,
        };
        let create_info = VkInstanceCreateInfo {
            s_type: VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            p_application_info: &app_info,
            enabled_layer_count: 0,
            pp_enabled_layer_names: ptr::null(),
            enabled_extension_count: extension_ptrs.len() as u32,
            pp_enabled_extension_names: if extension_ptrs.is_empty() {
                ptr::null()
            } else {
                extension_ptrs.as_ptr()
            },
        };

        let mut handle = VkInstance::NULL;
        // SAFETY: 所有入参的生命周期都覆盖本次调用——`app_info` / `create_info` / `extension_ptrs`
        // 都是本栈上的值，`extension_ptrs` 里每个指针指向 `extension_names` 的 `CString`，
        // 同样活到调用结束；`p_next` 为 null，层不启用；结构体布局由 `ffi::vulkan` 的字节数断言兜着。
        let code = unsafe { (fns.create_instance)(&create_info, ptr::null(), &mut handle) };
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
            win32_surface: !extensions.is_empty(),
        })
    }

    /// 是什么：建实例时有没有请求 Win32 surface 扩展。
    /// 参数：无。
    /// 返回：`true` = 请求过（Windows）；`false` = 没请求（其它平台，建 surface 会报 `Unsupported`）。
    /// 用在哪：`Surface::from_handle` 的第一道判断，把「这台机器不支持」与「这一轮没做」分开报。
    pub fn has_win32_surface(&self) -> bool {
        self.win32_surface
    }

    /// 是什么：底层句柄（日志/探针里打地址用）。
    /// 参数：无。
    /// 返回：`VkInstance`。
    /// 用在哪：排错时对照驱动日志；正常路径不需要它。
    pub fn handle(&self) -> VkInstance {
        self.handle
    }

    /// 是什么：销毁实例。
    /// 参数：`self`（按值，销毁后不可再用——用类型把「销毁后还能用」变成编译错误）。
    /// 返回：无。
    /// 用在哪：进程退出、或 `enumerate_adapters` 失败后的收尾。
    ///
    /// 调用前必须保证所有 `Device` / `Surface` 已销毁（本 crate 的 `Device::destroy` 是显式的）。
    pub fn destroy(self) {
        // SAFETY: 句柄由本实例创建且非空；`pAllocator` 为 null（Vulkan 默认分配器）。
        unsafe { (self.fns.destroy_instance)(self.handle, ptr::null()) };
    }

    /// 入口表（`adapter` / `device` 共用同一份，不各取一次）。
    pub(crate) fn fns(&self) -> &VulkanFns {
        &self.fns
    }

    /// 是什么：列出本机能用的物理设备（显卡 / CPU 软件实现）。
    /// 参数：无。
    /// 返回：`Ok(Vec<Adapter>)`——可能为空（驱动在但一块设备都不报，例如纯 GLES 机器上空的 ICD）；
    ///   `GpuError::Vk(code)` = 枚举失败码。
    /// 用在哪：`try_gpu()` 里挑设备、面板「后端」行、探针打印。
    ///
    /// 实现细节见 `adapter::enumerate`：先问数量再问设备，两趟之间数量可能变（热插拔/容器），
    /// 变了就按 `VK_INCOMPLETE` 重问一次，不把「少一块卡」当成错误。
    pub fn enumerate_adapters(&self) -> Result<Vec<Adapter>, GpuError> {
        crate::adapter::enumerate(self.handle, self.fns())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 没有运行库时必须给 `NoRuntime`，且**不 panic**——这是 CI 上唯一能跑的失败路径。
    #[test]
    fn missing_runtime_reports_no_runtime() {
        let err = Instance::new_with_candidates("geom23 测试", &["definitely-not-vulkan-xyz"])
            .err()
            .expect("不存在的库名不可能建成实例");
        assert_eq!(err, GpuError::NoRuntime);
    }

    /// 应用名非法（含 NUL）要报 `Unsupported`，不是 panic。
    #[test]
    fn app_name_with_nul_is_rejected() {
        // 用一个存在的库名也行不通——先把 NUL 校验收口在 `CString::new` 之前。
        // 这里直接测错误类型：库名不存在会先短路成 `NoRuntime`，所以用默认候选。
        if Library::open_first(RUNTIME_CANDIDATES).is_err() {
            // 本机没驱动：这条路径测不到，跳过（CI 上就是这种情形）。
            return;
        }
        let err = Instance::new("含\u{0}零的应用名").err().expect("含 NUL 应失败");
        assert_eq!(err, GpuError::Unsupported("应用名含 NUL 字节"));
    }

    /// 本机有驱动时建实例要成功，并给出可销毁的真实句柄。
    ///
    /// 本机有 `vulkan-1.dll`；CI 不一定有，所以没有驱动时**跳过而不是失败**。
    #[test]
    fn instance_builds_when_runtime_exists() {
        if Library::open_first(RUNTIME_CANDIDATES).is_err() {
            return;
        }
        let instance = Instance::new("geom23 测试").expect("有运行库时应能建实例");
        assert!(!instance.handle().is_null());
        instance.destroy();
    }

    /// 本机探针：`GEOM23_GPU_PROBE=1` 时打印真驱动读数（CI 不设这个变量，默认什么都不做）。
    ///
    /// 这条测试的存在理由是「结构体字节数断言只能证明我没改字段，证明不了字段对不对」——
    /// 真驱动填一遍、把读出来的值打出来，才算验过。
    #[test]
    fn probe_local_adapters_when_asked() {
        if std::env::var("GEOM23_GPU_PROBE").as_deref() != Ok("1") {
            return;
        }
        let instance = Instance::new("geom23 探针").expect("探针要求本机有 Vulkan");
        let adapters = instance.enumerate_adapters().expect("枚举失败");
        println!("adapters: {}", adapters.len());
        for (index, adapter) in adapters.iter().enumerate() {
            let (major, minor, patch) = adapter.api_version();
            println!(
                "#{index} {} | {} | Vulkan {major}.{minor}.{patch} | vendor 0x{:04X} device 0x{:04X} driver 0x{:08X}",
                adapter.name(),
                adapter.kind().label(),
                adapter.vendor_id(),
                adapter.device_id(),
                adapter.info().driver_version,
            );
        }
        if let Some(adapter) = adapters.first() {
            let device = adapter.create_device().expect("建设备失败");
            println!(
                "device: ok · graphics family {} · queue family {}",
                device.graphics_family(),
                device.queue().family()
            );
            device.destroy();
        }
        instance.destroy();
        println!("probe: done");
    }
}