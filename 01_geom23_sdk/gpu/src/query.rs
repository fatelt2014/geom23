// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 时间戳查询池（台账 #3）。
//! 参数和返回：[`probe`] 探测运行时与入口；[`TimestampQueryPool`] 建池 / 写时间戳 / 回读；
//!   [`self_test_ticks`] 在空命令缓冲上做一次端到端自检。
//! 一般用法：每帧在命令缓冲首尾写时间戳、fence 后回读，把纳秒交给
//!   `render::stats::RenderStats::resolve_gpu_time`；CPU 软渲染 / GLES 无 timestamp 时
//!   走 `RenderStats::mark_gpu_unavailable`，面板印「无 GPU 侧读数」，不许用 0 冒充。
//! 用在案例：`pt-a-measure` 只做运行时探测与一次性自检；每帧钩子在
//!   `render/src/gpu/viewport.rs`（B 组地域），尚未接入。
//!
//! # 为什么这里自己解析设备级入口
//!
//! `ffi/vulkan.rs` 的 `DeviceFns` 表当前没有 `vkCreateQueryPool` / `vkCmdWriteTimestamp` /
//! `vkGetQueryPoolResults`（那张表归 B 组维护）。本模块不改动 FFI 表，而是经
//! `vkGetDeviceProcAddr` 按需解析这几个入口；签名与 Vulkan 1.0 规范一致。
//! 时间戳周期（`VkPhysicalDeviceLimits::timestampPeriod`）当前没有从 `Device` 暴露，
//! 因此 [`self_test_ticks`] 只回原始 tick 差，不擅自换算成纳秒；每帧纳秒口径由
//! viewport 接入时连同周期一起给 `resolve_gpu_time`。

use std::ffi::{c_char, c_void, CString};
use std::ptr;

use geom23_platform::dynamic_lib::Library;

use crate::command::{CommandBuffer, CommandPool};
use crate::device::Device;
use crate::ffi::vulkan::{VkCommandBuffer, VkDevice, VkResult, VK_SUCCESS};
use crate::GpuError;

// Vulkan 1.0 常量（与规范一致；ffi 表尚未收录查询池这一组）。
const VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO: i32 = 10;
const VK_QUERY_TYPE_TIMESTAMP: i32 = 1;
const VK_QUERY_RESULT_64_BIT: u32 = 0x0000_0002;
const VK_QUERY_RESULT_WAIT_BIT: u32 = 0x0000_0004;
const VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 0x0000_0001;
const VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT: u32 = 0x0000_0002;

/// `VkQueryPoolCreateInfo`（Vulkan 1.0，24 字节：sType/pNext/flags/queryType/queryCount/
/// pipelineStatistics）。字段顺序必须与 C 头一致，漏补白会让后续指针错位。
#[repr(C)]
struct VkQueryPoolCreateInfo {
    s_type: i32,
    p_next: *const c_void,
    flags: u32,
    query_type: i32,
    query_count: u32,
    pipeline_statistics: u32,
}

/// `VkQueryPool` 不透明句柄（与 `vk_handle!` 生成的类型同构）。
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct VkQueryPool(*mut c_void);

impl VkQueryPool {
    /// 空句柄。
    pub const NULL: Self = Self(ptr::null_mut());

    /// 是否为空。
    pub fn is_null(self) -> bool {
        self.0.is_null()
    }
}

type PfnGetDeviceProcAddr =
    unsafe extern "system" fn(VkDevice, *const c_char) -> *const c_void;
type PfnCreateQueryPool = unsafe extern "system" fn(
    VkDevice,
    *const VkQueryPoolCreateInfo,
    *const c_void,
    *mut VkQueryPool,
) -> VkResult;
type PfnDestroyQueryPool =
    unsafe extern "system" fn(VkDevice, VkQueryPool, *const c_void);
type PfnCmdWriteTimestamp =
    unsafe extern "system" fn(VkCommandBuffer, u32, VkQueryPool, u32);
type PfnGetQueryPoolResults = unsafe extern "system" fn(
    VkDevice,
    VkQueryPool,
    u32,
    u32,
    usize,
    *mut c_void,
    usize,
    u32,
) -> VkResult;

/// 时间戳查询的运行时探测结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimestampProbe {
    /// Vulkan 运行时与必需的设备级入口都能解析（不代表设备的 timestamp 位有效，
    /// 那要查队列族 `timestampValidBits`，由设备能力查询负责）。
    RuntimeReady,
    /// 不可用；`reason` 是固定中文说明，可直接进案例输出 / 面板。
    Unavailable(&'static str),
}

/// 探测本机 Vulkan 运行时与查询入口是否存在。**不建设备、不产生 GPU 工作**，
/// 因此 CPU 软渲染案例也能安全调用，用来如实说明「为什么这一案例没有 GPU 读数」。
pub fn probe() -> TimestampProbe {
    let Ok(lib) = Library::open_first(&[
        "vulkan-1.dll",
        "libvulkan.so.1",
        "libvulkan.so",
    ]) else {
        return TimestampProbe::Unavailable("未加载到 Vulkan 运行时（CPU/GLES 降级路径）");
    };
    if lib.symbol("vkGetDeviceProcAddr").is_none() {
        return TimestampProbe::Unavailable("Vulkan 运行时缺少 vkGetDeviceProcAddr");
    }
    // 设备级入口在没有 device 时只能确认导出符号；真正的设备级解析在
    // [`TimestampQueryPool::create`] 里经 vkGetDeviceProcAddr 完成。
    for name in [
        "vkCreateQueryPool",
        "vkCmdWriteTimestamp",
        "vkGetQueryPoolResults",
        "vkDestroyQueryPool",
    ] {
        if lib.symbol(name).is_none() {
            return TimestampProbe::Unavailable("Vulkan 运行时缺少时间戳查询入口");
        }
    }
    TimestampProbe::RuntimeReady
}

/// 两个槽位的时间戳查询池（槽 0 = 帧首，槽 1 = 帧尾）。
pub struct TimestampQueryPool {
    device: VkDevice,
    pool: VkQueryPool,
    destroy: PfnDestroyQueryPool,
    write_timestamp: PfnCmdWriteTimestamp,
    get_results: PfnGetQueryPoolResults,
}

impl TimestampQueryPool {
    /// 在给定逻辑设备上建一个双槽 timestamp 查询池。
    ///
    /// 设备不支持 timestamp（`timestampValidBits == 0`）时驱动可能让写入/回读失败，
    /// 错误码原样返回；调用方应转成 `RenderStats::mark_gpu_unavailable`。
    pub fn create(device: &Device) -> Result<Self, GpuError> {
        let create: PfnCreateQueryPool = resolve_device_fn(device, "vkCreateQueryPool")?;
        let destroy: PfnDestroyQueryPool = resolve_device_fn(device, "vkDestroyQueryPool")?;
        let write_timestamp: PfnCmdWriteTimestamp =
            resolve_device_fn(device, "vkCmdWriteTimestamp")?;
        let get_results: PfnGetQueryPoolResults =
            resolve_device_fn(device, "vkGetQueryPoolResults")?;

        let info = VkQueryPoolCreateInfo {
            s_type: VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            query_type: VK_QUERY_TYPE_TIMESTAMP,
            query_count: 2,
            pipeline_statistics: 0,
        };
        let mut pool = VkQueryPool::NULL;
        // SAFETY: `device` 有效；`info` 活到调用结束；`pool` 是有效输出指针。
        let code = unsafe { (create)(device.handle(), &info, ptr::null(), &mut pool) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if pool.is_null() {
            return Err(GpuError::Unsupported(
                "vkCreateQueryPool 报成功但查询池句柄为空",
            ));
        }
        Ok(Self {
            device: device.handle(),
            pool,
            destroy,
            write_timestamp,
            get_results,
        })
    }

    /// 在命令缓冲当前录制位置写帧首时间戳（槽 0，TOP_OF_PIPE）。
    pub fn write_top(&self, cb: &CommandBuffer) {
        // SAFETY: `cb` 处于录制状态、`self.pool` 是 timestamp 类型且已创建；槽 0 合法。
        unsafe {
            (self.write_timestamp)(
                cb.handle(),
                VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
                self.pool,
                0,
            )
        };
    }

    /// 在命令缓冲当前录制位置写帧尾时间戳（槽 1，BOTTOM_OF_PIPE）。
    pub fn write_bottom(&self, cb: &CommandBuffer) {
        // SAFETY: 同上，槽 1 合法。
        unsafe {
            (self.write_timestamp)(
                cb.handle(),
                VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
                self.pool,
                1,
            )
        };
    }

    /// 阻塞等待并回读两个槽，返回 `尾 - 首` 的原始 tick 差。
    ///
    /// 调用前必须已提交并 `wait_idle`（或用 fence 保证完成）。`VK_QUERY_RESULT_WAIT_BIT`
    /// 让驱动在结果未就绪时等待；64 位结果。
    pub fn read_delta_ticks(&self) -> Result<u64, GpuError> {
        let mut results = [0u64; 2];
        // SAFETY: 结果数组是 2 个 u64（16 字节），stride 8；查询范围 [0,2) 与建池数量一致。
        let code = unsafe {
            (self.get_results)(
                self.device,
                self.pool,
                0,
                2,
                std::mem::size_of_val(&results),
                results.as_mut_ptr() as *mut c_void,
                8,
                VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT,
            )
        };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(results[1].saturating_sub(results[0]))
    }
}

impl Drop for TimestampQueryPool {
    fn drop(&mut self) {
        // SAFETY: 句柄由本结构创建且未被销毁；设备仍存活（调用方保证设备晚于查询池释放）。
        unsafe { (self.destroy)(self.device, self.pool, ptr::null()) };
    }
}

/// 一次性端到端自检：建池 → 录一对时间戳（中间无实际工作）→ 提交 → 等空闲 → 回读。
///
/// 这不是每帧 GPU 耗时（每帧的写/回读钩子在 `viewport.rs`，归 B 组），只用于在真 GPU 上
/// 证明查询池 FFI 与回读链路可用。返回原始 tick 差；纳秒换算需要 `timestampPeriod`，
/// 待设备能力暴露后由每帧路径统一处理。
pub fn self_test_ticks(device: &Device) -> Result<u64, GpuError> {
    let pool = TimestampQueryPool::create(device)?;
    let cmd_pool = CommandPool::create(device)?;
    let cb = cmd_pool.allocate(device)?;

    cb.begin()?;
    pool.write_top(&cb);
    pool.write_bottom(&cb);
    cb.end()?;

    device.submit(&[cb.handle()], None, 0, None, None)?;
    device.wait_idle()?;

    let delta = pool.read_delta_ticks()?;
    // 命令池销毁会一并回收其命令缓冲；查询池由 Drop 回收。
    cmd_pool.destroy();
    Ok(delta)
}

/// 把时间戳 tick 差换算成纳秒（台账 #52 的换算入口）。
///
/// `timestamp_period_ns` 是 `VkPhysicalDeviceLimits::timestampPeriod`，单位纳秒/tick。
/// 周期为 0、负数或非有限值时返回 `None`——调用方应走
/// [`crate::render::stats::RenderStats::mark_gpu_unavailable`] 三态降级，
/// 而不是把非法周期算出的 0 当成「GPU 耗时为 0」。
///
/// 用 `f64` 乘后再截断：单帧 tick 差远小于 `2^53`，f64 整数精度足够；
/// 结果溢出 `u64` 时饱和到 `u64::MAX`，避免 `as u64` 的饱和转换在边界上的歧义。
pub fn ticks_to_ns(ticks: u64, timestamp_period_ns: f32) -> Option<u64> {
    if !timestamp_period_ns.is_finite() || timestamp_period_ns <= 0.0 {
        return None;
    }
    let ns = ticks as f64 * timestamp_period_ns as f64;
    if ns >= u64::MAX as f64 {
        Some(u64::MAX)
    } else if ns < 0.0 {
        Some(0)
    } else {
        Some(ns as u64)
    }
}

/// 经 `vkGetDeviceProcAddr` 解析一个设备级入口。
fn resolve_device_fn<T: Sized>(device: &Device, name: &str) -> Result<T, GpuError> {
    let lib = Library::open_first(&[
        "vulkan-1.dll",
        "libvulkan.so.1",
        "libvulkan.so",
    ])
    .map_err(|_| GpuError::NoRuntime)?;
    let gpa_ptr = lib
        .symbol("vkGetDeviceProcAddr")
        .ok_or(GpuError::Unsupported("缺少 vkGetDeviceProcAddr"))?;
    let gpa: PfnGetDeviceProcAddr = unsafe { std::mem::transmute(gpa_ptr) };
    let cname = CString::new(name)
        .map_err(|_| GpuError::Unsupported("查询入口名含非法字符"))?;
    let ptr = unsafe { (gpa)(device.handle(), cname.as_ptr()) };
    if ptr.is_null() {
        return Err(GpuError::Unsupported(
            "设备不支持该时间戳查询入口（可能 timestampValidBits 为 0）",
        ));
    }
    // 调用点的 T 都是与指针等宽的函数指针；从指针所在栈位按 T 读出，避免泛型 transmute
    // 在泛型函数体内无法证明等宽。
    Ok(unsafe { std::ptr::read(&ptr as *const *const c_void as *const T) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_to_ns_matches_period_and_rejects_bad_period() {
        assert_eq!(ticks_to_ns(12345, 1.0), Some(12345));
        assert_eq!(ticks_to_ns(2000, 0.5), Some(1000));
        assert_eq!(ticks_to_ns(0, 1.0), Some(0));
        // 非法周期必须是 None（三态降级），不能把 0 当真实耗时。
        assert_eq!(ticks_to_ns(100, 0.0), None);
        assert_eq!(ticks_to_ns(100, -1.0), None);
        assert_eq!(ticks_to_ns(100, f32::NAN), None);
        assert_eq!(ticks_to_ns(100, f32::INFINITY), None);
        // 溢出饱和到 u64::MAX，不回绕。
        assert_eq!(ticks_to_ns(u64::MAX, 1000.0), Some(u64::MAX));
    }
}
