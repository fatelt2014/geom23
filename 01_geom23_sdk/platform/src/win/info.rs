// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Windows 系统信息采集实现。
//! 参数和返回：cpu_static、cpu_times、system_memory、process_memory、gpu_adapter 等。
//! 一般用法：被 platform::info 的各数据结构调用。
//! 用在案例：3D 案例 性能面板

// 类型名照抄 Win32 头文件，连同 clippy 的缩略词规则一起放行。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr;

use super::wide_str;
use crate::info::cpu::{CpuStatic, RawCpuTimes};
use crate::info::gpu::GpuAdapter;
use crate::info::memory::{MemoryInfo, ProcessMemory};

type BOOL = i32;
type LSTATUS = i32;
type HKEY = isize;

const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002u32 as i32 as isize;
const RRF_RT_REG_SZ: u32 = 0x0000_0002;
const RRF_RT_REG_QWORD: u32 = 0x0000_0040;

const ERROR_SUCCESS: u32 = 0;
const RELATION_PROCESSOR_CORE: u32 = 0;

const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
/// 不让 PDH 把单实例超过 100% 的值截断到 100：多进程叠加后要自己判断。
const PDH_FMT_NOCAP100: u32 = 0x0000_8000;
const PDH_MORE_DATA: u32 = 0x8000_07D2;

#[repr(C)]
#[derive(Default)]
struct FILETIME {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[repr(C)]
#[derive(Default)]
struct SYSTEM_INFO {
    wProcessorArchitecture: u16,
    wReserved: u16,
    dwPageSize: u32,
    lpMinimumApplicationAddress: *mut c_void,
    lpMaximumApplicationAddress: *mut c_void,
    dwActiveProcessorMask: usize,
    dwNumberOfProcessors: u32,
    dwProcessorType: u32,
    dwAllocationGranularity: u32,
    wProcessorLevel: u16,
    wProcessorRevision: u16,
}

/// `MEMORYSTATUSEX`：`GlobalMemoryStatusEx` 出参。
///
/// `dwLength` 必须先填结构体大小，否则调用返回 FALSE 且全部字段为 0
/// （`ERROR_INVALID_PARAMETER`），属于「静默返回 0 字节」的经典坑。
#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    dwLength: u32,
    dwMemoryLoad: u32,
    ullTotalPhys: u64,
    ullAvailPhys: u64,
    ullTotalPageFile: u64,
    ullAvailPageFile: u64,
    ullTotalVirtual: u64,
    ullAvailVirtual: u64,
    ullAvailExtendedVirtual: u64,
}

/// `PROCESS_MEMORY_COUNTERS`：`K32GetProcessMemoryInfo` 出参。
///
/// 字段是 `SIZE_T`（`usize`）；读出后立即转 `u64`，不把 `usize` 带出本文件
/// （32 位进程里 `usize` 装不下整机内存，口径见 `info::memory` 模块文档第 7 条）。
#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCounters {
    cb: u32,
    PageFaultCount: u32,
    PeakWorkingSetSize: usize,
    WorkingSetSize: usize,
    QuotaPeakPagedPoolUsage: usize,
    QuotaPagedPoolUsage: usize,
    QuotaPeakNonPagedPoolUsage: usize,
    QuotaNonPagedPoolUsage: usize,
    PagefileUsage: usize,
    PeakPagefileUsage: usize,
    PrivateUsage: usize,
}

/// PDH 的格式化结果：`CStatus` + union（本文件只读 `doubleValue`）。
#[repr(C)]
#[derive(Clone, Copy)]
struct PdhFmtCounterValue {
    status: u32,
    /// union 按 8 字节对齐，`repr(C)` 需要显式补位才与 C 布局一致。
    _padding: u32,
    double_value: f64,
}

/// PDH 计数器数组里的一项。
#[repr(C)]
#[derive(Clone, Copy)]
struct PdhFmtCounterValueItem {
    name: *const u16,
    value: PdhFmtCounterValue,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> BOOL;
    fn GetNativeSystemInfo(info: *mut SYSTEM_INFO);
    fn GetLogicalProcessorInformationEx(
        relationship: u32,
        buffer: *mut c_void,
        length: *mut u32,
    ) -> BOOL;
    fn GlobalMemoryStatusEx(lpBuffer: *mut MemoryStatusEx) -> BOOL;
    fn GetCurrentProcess() -> isize;
    fn K32GetProcessMemoryInfo(
        Process: isize,
        ppsmemCounters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> BOOL;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: HKEY,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_size: *mut u32,
    ) -> LSTATUS;
}

#[link(name = "pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(data_source: *const u16, user_data: usize, query: *mut *mut c_void) -> u32;
    fn PdhAddEnglishCounterW(
        query: *mut c_void,
        path: *const u16,
        user_data: usize,
        counter: *mut *mut c_void,
    ) -> u32;
    fn PdhCollectQueryData(query: *mut c_void) -> u32;
    fn PdhGetFormattedCounterArrayW(
        counter: *mut c_void,
        format: u32,
        buffer_size: *mut u32,
        item_count: *mut u32,
        item_buffer: *mut c_void,
    ) -> u32;
    fn PdhCloseQuery(query: *mut c_void) -> u32;
}

/// 读一个 `REG_SZ`。读不到返回 `None`（调用方退化成空串，不失败）。
fn reg_string(sub_key: &str, value: &str) -> Option<String> {
    let sub_key = wide_str(sub_key);
    let value = wide_str(value);
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;

    // SAFETY: 两个字符串以 NUL 结尾且在本函数内存活；缓冲区与长度由本函数持有，
    // `RegGetValueW` 只按传入长度写入，不会越界。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast::<c_void>(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }

    // `size` 是字节数，含结尾 NUL；按字符数换算后再剥掉尾部 0。
    let chars = (size as usize / std::mem::size_of::<u16>()).min(buf.len());
    let mut end = chars;
    while end > 0 && buf[end - 1] == 0 {
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// 读一个 `REG_QWORD`。读不到返回 `None`。
fn reg_u64(sub_key: &str, value: &str) -> Option<u64> {
    let sub_key = wide_str(sub_key);
    let value = wide_str(value);
    let mut out: u64 = 0;
    let mut size = std::mem::size_of::<u64>() as u32;

    // SAFETY: 两个字符串以 NUL 结尾且在本函数内存活；出参是本函数栈上的 u64，
    // 长度按 8 字节传入，`RegGetValueW` 不会写超过该长度。
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_QWORD,
            ptr::null_mut(),
            (&mut out as *mut u64).cast::<c_void>(),
            &mut size,
        )
    };
    (status == 0 && out > 0).then_some(out)
}

/// 显卡「专用显存上限」（字节）。
///
/// PDH 的 `\GPU Adapter Memory(*)\Dedicated Limit` 在部分驱动上没有实例（核显尤其如此），
/// 此时退到注册表 `HardwareInformation.qwMemorySize`——核显这里给的是 BIOS 划给它的那段。
/// 两者都取不到时返回 `None`，由上层显示「上限未知」而不是编一个数。
pub(crate) fn dedicated_memory_bytes() -> Option<u64> {
    reg_u64(GPU_CLASS_KEY, "HardwareInformation.qwMemorySize")
}

/// CPU 型号 + 物理/逻辑核数。
pub(crate) fn cpu_static() -> CpuStatic {
    let model = reg_string(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .unwrap_or_default()
    .trim()
    .to_string();

    let mut sys: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: 出参由本函数持有，`GetNativeSystemInfo` 只写这一个结构。
    unsafe { GetNativeSystemInfo(&mut sys) };
    let logical = sys.dwNumberOfProcessors.max(1) as u16;
    let physical = physical_core_count().unwrap_or(logical);

    CpuStatic {
        model,
        cores_physical: physical,
        cores_logical: logical,
    }
}

/// 物理核数。取不到返回 `None`（调用方退回逻辑核数）。
fn physical_core_count() -> Option<u16> {
    let mut length: u32 = 0;
    // SAFETY: 第一次调用只取所需长度；传 null 时返回 FALSE 并置
    // ERROR_INSUFFICIENT_BUFFER，这是该 API 的标准用法，不是错误。
    unsafe {
        GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, ptr::null_mut(), &mut length)
    };
    if length == 0 {
        return None;
    }

    let mut buffer = vec![0u8; length as usize];
    // SAFETY: buffer 长度就是上面查到的 length，写入不会越界。
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RELATION_PROCESSOR_CORE,
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut length,
        )
    };
    if ok == 0 {
        return None;
    }

    // 记录是变长的：前 4 字节 Relationship，接下来 4 字节 Size（含头）。
    let mut offset = 0usize;
    let mut count: u16 = 0;
    while offset + 8 <= buffer.len() {
        let relationship = u32::from_ne_bytes(buffer[offset..offset + 4].try_into().ok()?);
        let size = u32::from_ne_bytes(buffer[offset + 4..offset + 8].try_into().ok()?) as usize;
        if size < 8 {
            break; // 防御损坏数据，避免死循环
        }
        if relationship == RELATION_PROCESSOR_CORE {
            count = count.saturating_add(1);
        }
        offset += size;
    }

    (count > 0).then_some(count)
}

fn filetime_to_u64(ft: &FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

/// 累计 CPU 时间片。失败返回 `None`，调用方保留上次的值。
pub(crate) fn cpu_times() -> Option<RawCpuTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: 三个出参都由本函数持有。
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    let idle = filetime_to_u64(&idle);
    let kernel = filetime_to_u64(&kernel);
    let user = filetime_to_u64(&user);
    // KernelTime 已包含 IdleTime，所以 total 只加 kernel + user。
    Some(RawCpuTimes {
        idle,
        total: kernel.saturating_add(user),
    })
}

/// 系统内存：物理总量 / 可用 + 提交上限 / 已提交。失败返回全 0，不报错。
///
/// 引擎开发工程师：`used_bytes = total - available`，available 已把可回收缓存算进去，
/// 这个值更接近「真实压力」而不是「已分配」；不要拿它当应用占用。
pub(crate) fn system_memory() -> MemoryInfo {
    let mut stat: MemoryStatusEx = unsafe { std::mem::zeroed() };
    // SAFETY: 出参由本函数持有，布局与 `MEMORYSTATUSEX` 一致；`dwLength` 先填结构大小。
    stat.dwLength = std::mem::size_of::<MemoryStatusEx>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut stat) };
    if ok == 0 {
        return MemoryInfo::default();
    }
    let total = stat.ullTotalPhys;
    let available = stat.ullAvailPhys;
    MemoryInfo {
        total_bytes: total,
        available_bytes: available,
        used_bytes: total.saturating_sub(available),
        commit_total: stat.ullTotalPageFile,
        commit_used: stat.ullTotalPageFile.saturating_sub(stat.ullAvailPageFile),
        ..MemoryInfo::default()
    }
}

/// 本进程内存：工作集 / 虚拟提交 / 峰值工作集。失败返回全 0，不报错。
///
/// 口径：`WorkingSetSize` 含共享 DLL 页，与任务管理器「私有工作集」差 20%～40% 属正常；
/// 面板标签必须写明这是 Working Set（见 `info::memory` 模块文档第 4 条）。
pub(crate) fn process_memory() -> ProcessMemory {
    let mut counters: ProcessMemoryCounters = unsafe { std::mem::zeroed() };
    // SAFETY: 出参由本函数持有；`cb` 按结构大小传入。`GetCurrentProcess` 返回伪句柄，
    // 既不需要也不允许 `CloseHandle`。
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<ProcessMemoryCounters>() as u32,
        )
    };
    if ok == 0 {
        return ProcessMemory::default();
    }
    ProcessMemory {
        rss: counters.WorkingSetSize as u64,
        virtual_size: counters.PagefileUsage as u64,
        peak_rss: counters.PeakWorkingSetSize as u64,
    }
}

/// 显示适配器在注册表里的固定路径（`{4d36e968-...}` 是 Display 类 GUID），`\0000` 是第一块。
const GPU_CLASS_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000";

/// GPU 适配器名 + 身份信息。多卡时读第一块（`\0000`），取不到的字段留 0 / `None`。
///
/// 平台开发工程师：`VendorId` / `DeviceId` 从 `MatchingDeviceId`（`PCI\VEN_10DE&DEV_...`）
/// 里解，不另开一套 `Enum\PCI` 遍历——同一个键里已有的字串，解析一遍就够，
/// 多走一次注册表只是多一次失败机会。
/// 用法：`gpu_adapter()` 只在 `GpuSampler::new()` 里调一次，不随帧重复。
pub(crate) fn gpu_adapter() -> GpuAdapter {
    let name = reg_string(GPU_CLASS_KEY, "DriverDesc").unwrap_or_default();
    let (vendor_id, device_id) = reg_string(GPU_CLASS_KEY, "MatchingDeviceId")
        .as_deref()
        .and_then(parse_pci_ids)
        .unwrap_or((0, 0));
    let version_text = reg_string(GPU_CLASS_KEY, "DriverVersion").unwrap_or_default();
    let driver_version = parse_driver_version(&version_text).unwrap_or(0);
    let dedicated = dedicated_memory_bytes();
    GpuAdapter {
        is_discrete: infer_discrete(vendor_id, &name, dedicated),
        name,
        vendor_id,
        device_id,
        driver_version,
        driver_version_text: version_text,
    }
}

/// 从 `PCI\VEN_10DE&DEV_2684&SUBSYS_...` 里取 `(vendor_id, device_id)`（十六进制转 `u32`）。
///
/// 任何一段缺失或不是合法十六进制都返回 `None`——宁可报「未知 0」，也不要猜一个厂商。
fn parse_pci_ids(device_id: &str) -> Option<(u32, u32)> {
    fn field(s: &str, key: &str) -> Option<u32> {
        let start = s.find(key)? + key.len();
        let hex: String = s[start..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .collect();
        (hex.len() == 4)
            .then(|| u32::from_str_radix(&hex, 16).ok())
            .flatten()
    }
    Some((field(device_id, "VEN_")?, field(device_id, "DEV_")?))
}

/// 把 `31.0.15.3623` 这样的驱动版本串编码成 Vulkan 风格 `u32`：
/// `major << 22 | minor << 12 | patch`，即**主版本 10 位、次版本 10 位、补丁 12 位**
/// （Vulkan 的 `driverVersion` 就是这三个宽度，别按 22/12/10 读）。
///
/// 只取前三段：Windows 显示驱动的第四段是内部构建号，Vulkan 的编码里没有它。
///
/// **任一段塞不进它的位宽就返回 `None`**：AMD 的 `32.0.13054.4002` 第三段是 13054，
/// 12 位只到 4095，硬夹会得到「32.0.4095」这种假版本号。要显示版本请用
/// `GpuAdapter::driver_version_text`（原串），这个字段只用于和 Vulkan 的值做同口径比较。
fn parse_driver_version(text: &str) -> Option<u32> {
    let mut parts = text.split('.').map(|p| p.trim().parse::<u32>().ok());
    let major = parts.next()??;
    let minor = parts.next()??;
    let patch = parts.next()??;
    if major >= (1 << 10) || minor >= (1 << 10) || patch >= (1 << 12) {
        return None;
    }
    Some((major << 22) | (minor << 12) | patch)
}

/// 猜「是不是独显」。**判不出就返回 `None`，不猜。**
///
/// 平台开发工程师：`PCI\VEN_*` 里没有任何「这块卡是集显还是独显」的位，Windows 也只在
/// Vulkan 的 `VkPhysicalDeviceType`（或 DXGI 的适配器枚举）里给这个答案。所以这里只做
/// 几条**站得住**的推断：
/// - NVIDIA（`0x10DE`）：Windows 上只做独显，集显是 Intel / AMD 的核显 → `Some(true)`；
/// - Intel（`0x8086`）：`Arc` 是独显，其余（Iris / UHD）是核显 → 按名字分流；
/// - 其他厂商：专用显存 ≥ 4 GiB 的不可能是核显 carve-out → `Some(true)`，否则 `None`。
///
/// 结论：AMD 核显（如 780M，512 MiB carve-out）在 Vulkan 接入前会返回 `None`，
/// 面板显示「未知」。这是刻意的——把 780M 标成独显比显示「未知」错得更远。
fn infer_discrete(vendor_id: u32, name: &str, dedicated_bytes: Option<u64>) -> Option<bool> {
    const VENDOR_NVIDIA: u32 = 0x10DE;
    const VENDOR_INTEL: u32 = 0x8086;
    const DISCRETE_FLOOR: u64 = 4 << 30;
    match vendor_id {
        VENDOR_NVIDIA => Some(true),
        VENDOR_INTEL => Some(name.to_ascii_lowercase().contains("arc")),
        0 => None,
        _ => (dedicated_bytes.is_some_and(|bytes| bytes >= DISCRETE_FLOOR)).then_some(true),
    }
}

/// 一个 PDH 查询，挂着「利用率」与「专用显存」两组计数器。
///
/// 句柄在 `Drop` 里关，不会因为提前 return 泄漏。
#[derive(Debug)]
pub(crate) struct PdhGpu {
    query: *mut c_void,
    engine: Option<*mut c_void>,
    mem_used: Option<*mut c_void>,
    mem_total: Option<*mut c_void>,
}

impl PdhGpu {
    /// 打开查询。两组计数器都拿不到时返回 `None`：没有可读的数字，就别假装有。
    pub(crate) fn open() -> Option<Self> {
        let mut query: *mut c_void = ptr::null_mut();
        // SAFETY: 出参由本函数持有；数据源传 null 表示实时数据。
        let status = unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) };
        if status != ERROR_SUCCESS {
            return None;
        }

        let engine = add_counter(query, r"\GPU Engine(*)\Utilization Percentage");
        let mem_used = add_counter(query, r"\GPU Adapter Memory(*)\Dedicated Usage");
        // `Dedicated Limit` 在部分系统/驱动上不存在，拿不到就让总量显示 N/A。
        let mem_total = add_counter(query, r"\GPU Adapter Memory(*)\Dedicated Limit");

        if engine.is_none() && mem_used.is_none() {
            // SAFETY: query 由本函数创建且有效。
            unsafe { PdhCloseQuery(query) };
            return None;
        }

        // 速率型计数器需要两次采集才有值，这里先拍一次基线。
        // SAFETY: query 有效。
        unsafe { PdhCollectQueryData(query) };

        Some(Self {
            query,
            engine,
            mem_used,
            mem_total,
        })
    }

    /// 采一次。每项各自独立，取不到就是 `None`（保留调用方上次的值）。
    pub(crate) fn collect(&mut self) -> (Option<f32>, Option<u64>, Option<u64>) {
        // SAFETY: query 由本结构持有，`Drop` 之前一直有效。
        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != ERROR_SUCCESS {
            return (None, None, None);
        }

        let utilization = self.engine.and_then(read_utilization);
        let used = self.mem_used.and_then(read_max_bytes);
        let total = self.mem_total.and_then(read_max_bytes);
        (utilization, used, total)
    }
}

impl Drop for PdhGpu {
    fn drop(&mut self) {
        // SAFETY: query 由 `open` 创建、只在本结构里使用，`Drop` 只执行一次。
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn add_counter(query: *mut c_void, path: &str) -> Option<*mut c_void> {
    let path = wide_str(path);
    let mut counter: *mut c_void = ptr::null_mut();
    // SAFETY: query 有效；path 以 NUL 结尾且在本函数内存活。
    let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
    (status == ERROR_SUCCESS && !counter.is_null()).then_some(counter)
}

/// 读一个计数器数组的原始项 `(实例名, 值)`。失败返回空表。
fn read_items(counter: *mut c_void, format: u32) -> Vec<(String, f64)> {
    let mut size: u32 = 0;
    let mut count: u32 = 0;
    // SAFETY: 第一次只取所需缓冲长度，传 null 是标准用法（返回 PDH_MORE_DATA）。
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, ptr::null_mut())
    };
    if status != PDH_MORE_DATA || size == 0 || count == 0 {
        return Vec::new();
    }

    // Vec<u64> 而不是 Vec<u8>：PDH 返回的结构里有指针与 f64，必须 8 字节对齐。
    let words = (size as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buffer = vec![0u64; words];
    // SAFETY: buffer 的字节数不小于 PDH 要求的 size。
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            format,
            &mut size,
            &mut count,
            buffer.as_mut_ptr().cast::<c_void>(),
        )
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }

    let stride = std::mem::size_of::<PdhFmtCounterValueItem>();
    let base = buffer.as_ptr().cast::<u8>();
    let mut items = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let offset = i * stride;
        if offset + stride > buffer.len() * std::mem::size_of::<u64>() {
            break;
        }
        // SAFETY: 偏移在缓冲区内；PDH 写出的就是 `PDH_FMT_COUNTERVALUE_ITEM_W` 数组，
        // 用 read_unaligned 读取避免依赖 Vec<u64> 的对齐恰好满足结构体要求。
        let item =
            unsafe { ptr::read_unaligned(base.add(offset).cast::<PdhFmtCounterValueItem>()) };
        // 0 = PDH_CSTATUS_VALID_DATA，1 = PDH_CSTATUS_NEW_DATA，其余是不可用值。
        if item.value.status > 1 {
            continue;
        }
        let name = if item.name.is_null() {
            String::new()
        } else {
            // SAFETY: PDH 返回的实例名是以 NUL 结尾的 UTF-16 字符串，长度上限按 256 字符截断。
            let mut len = 0usize;
            while len < 256 && unsafe { *item.name.add(len) } != 0 {
                len += 1;
            }
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(item.name, len) })
        };
        items.push((name, item.value.double_value));
    }
    items
}

/// GPU 利用率：按引擎类型分组求和后取最大值，再换算到 `0.0..=1.0`。
///
/// 为什么不能直接全加：PDH 的每个实例是「某进程 × 某引擎」，一个进程同时用 3D 与 Copy 时
/// 会占两条，全加会得出 180% 这种读数。任务管理器的口径也是「按引擎求和、取最大」。
fn read_utilization(counter: *mut c_void) -> Option<f32> {
    let items = read_items(counter, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100);
    if items.is_empty() {
        return None;
    }

    let mut groups: Vec<(&str, f64)> = Vec::new();
    for (name, value) in &items {
        let engine = match name.rfind("engtype_") {
            Some(pos) => &name[pos + "engtype_".len()..],
            None => name.as_str(),
        };
        match groups.iter_mut().find(|(key, _)| *key == engine) {
            Some(entry) => entry.1 += *value,
            None => groups.push((engine, *value)),
        }
    }

    let peak = groups.iter().map(|(_, v)| *v).fold(0.0f64, f64::max);
    Some(((peak / 100.0) as f32).clamp(0.0, 1.0))
}

/// 显存类计数器：多个适配器实例时取最大值（单卡就是它自己）。
fn read_max_bytes(counter: *mut c_void) -> Option<u64> {
    let items = read_items(counter, PDH_FMT_DOUBLE);
    let peak = items.iter().map(|(_, v)| *v).fold(0.0f64, f64::max);
    (peak > 0.0).then_some(peak as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_composes_high_and_low() {
        let ft = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 1,
        };
        assert_eq!(filetime_to_u64(&ft), 1 << 32);
    }

    #[test]
    fn cpu_static_reports_at_least_one_logical_core() {
        let statics = cpu_static();
        assert!(statics.cores_logical >= 1);
        assert!(statics.cores_physical >= 1);
        // 物理核数不可能超过逻辑核数（关闭超线程时相等）。
        assert!(statics.cores_physical <= statics.cores_logical);
    }

    #[test]
    fn cpu_times_is_monotonic_between_calls() {
        let first = cpu_times().expect("GetSystemTimes 应当可用");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let second = cpu_times().expect("GetSystemTimes 应当可用");
        assert!(second.total > first.total);
        assert!(second.idle >= first.idle);
        // total 已含 idle，两者相加不会超过 total。
        assert!(second.idle <= second.total);
    }

    #[test]
    fn system_memory_reports_total_no_smaller_than_available() {
        let mem = system_memory();
        assert!(mem.total_bytes > 0, "整机物理内存应当读得到");
        assert!(mem.available_bytes > 0, "可用物理内存应当读得到");
        assert!(mem.total_bytes >= mem.available_bytes);
        assert!(mem.used_bytes <= mem.total_bytes);
        assert!(mem.commit_total >= mem.commit_used);
    }

    #[test]
    fn process_memory_peak_is_at_least_current_rss() {
        let proc = process_memory();
        assert!(proc.rss > 0, "本进程工作集应当读得到");
        // 峰值工作集是高水位，不可能低于当前工作集。
        assert!(proc.peak_rss >= proc.rss);
    }

    #[test]
    fn pci_ids_come_out_of_matching_device_id() {
        let (vid, did) =
            parse_pci_ids(r"PCI\VEN_1002&DEV_1900&SUBSYS_3E822069&REV_BA").expect("应当解析成功");
        assert_eq!((vid, did), (0x1002, 0x1900));
        // 缺段 / 短段一律 None：不猜厂商，宁可报 0。
        assert_eq!(parse_pci_ids(r"PCI\VEN_1002"), None);
        assert_eq!(parse_pci_ids(r"PCI\VEN_100&DEV_1900"), None);
        assert_eq!(parse_pci_ids(""), None);
    }

    #[test]
    fn driver_version_packs_three_parts() {
        // 31.0.15.3623 → 31 << 22 | 0 << 12 | 15（第四段构建号丢掉）。
        let packed = parse_driver_version("31.0.15.3623").expect("应当解析成功");
        assert_eq!(packed >> 22, 31);
        assert_eq!((packed >> 12) & 0x3FF, 0);
        assert_eq!(packed & 0xFFF, 15);
        // 补丁段 13054 超出 12 位：塞不下就报未知，不硬夹成 4095 的假版本。
        assert_eq!(parse_driver_version("32.0.13054.4002"), None);
        // 不足三段就是未知，不拿 32.0.0.0 充数。
        assert_eq!(parse_driver_version("32.0"), None);
        assert_eq!(parse_driver_version(""), None);
    }

    #[test]
    fn discrete_inference_refuses_to_guess_amd_igpu() {
        // NVIDIA 只有独显；Intel 按 Arc 分流；AMD 核显 carve-out 小，判不出就 None。
        assert_eq!(
            infer_discrete(0x10DE, "NVIDIA GeForce RTX 4070", None),
            Some(true)
        );
        assert_eq!(
            infer_discrete(0x8086, "Intel(R) Arc(TM) A770 Graphics", None),
            Some(true)
        );
        assert_eq!(
            infer_discrete(0x8086, "Intel(R) UHD Graphics 770", None),
            Some(false)
        );
        assert_eq!(
            infer_discrete(0x1002, "AMD Radeon 780M Graphics", Some(512 << 20)),
            None
        );
        // 8 GiB 专用显存不可能是核显 carve-out。
        assert_eq!(
            infer_discrete(0x1002, "AMD Radeon RX 7600", Some(8 << 30)),
            Some(true)
        );
        // 厂商号读不到时不做任何推断。
        assert_eq!(infer_discrete(0, "Unknown", Some(8 << 30)), None);
    }
}
