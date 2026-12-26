// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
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

use std::ffi::{CString, c_char, c_void};
use std::ptr;

use crate::dynamic_lib::Library;

use crate::GpuError;
use crate::command::{CommandBuffer, CommandPool};
use crate::device::Device;
use crate::ffi::vulkan::{VK_SUCCESS, VkCommandBuffer, VkDevice, VkResult};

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
  sType: i32,
  pNext: *const c_void,
  flags: u32,
  queryType: i32,
  queryCount: u32,
  pipelineStatistics: u32,
}

/// `VkQueryPool` 不透明句柄（与 `vk_handle!` 生成的类型同构）。
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct VkQueryPool(*mut c_void);

impl VkQueryPool {
  /// 空句柄。
  pub const NULL: Self = Self(ptr::null_mut());

  // - 作用：是否为空
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`query::is_null(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub fn is_null(self) -> bool {
    self.0.is_null()
  }
}

type PfnGetDeviceProcAddr = unsafe extern "system" fn(VkDevice, *const c_char) -> *const c_void;
type PfnCreateQueryPool =
  unsafe extern "system" fn(VkDevice, *const VkQueryPoolCreateInfo, *const c_void, *mut VkQueryPool) -> VkResult;
type PfnDestroyQueryPool = unsafe extern "system" fn(VkDevice, VkQueryPool, *const c_void);
type PfnCmdWriteTimestamp = unsafe extern "system" fn(VkCommandBuffer, u32, VkQueryPool, u32);
type PfnGetQueryPoolResults =
  unsafe extern "system" fn(VkDevice, VkQueryPool, u32, u32, usize, *mut c_void, usize, u32) -> VkResult;

/// 时间戳查询的运行时探测结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimestampProbe {
  /// Vulkan 运行时与必需的设备级入口都能解析（不代表设备的 timestamp 位有效，
  /// 那要查队列族 `timestampValidBits`，由设备能力查询负责）。
  RuntimeReady,
  /// 不可用；`reason` 是固定中文说明，可直接进案例输出 / 面板。
  Unavailable(&'static str),
}

// - 作用：探测本机 Vulkan 运行时与查
// - 参数：（无）
// - 返回：（TimestampProbe，值结果）
// - 常见使用方法：`query::probe()`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn probe() -> TimestampProbe {
  let Ok(lib) = Library::openFirst(&["vulkan-1.dll", "libvulkan.so.1", "libvulkan.so"]) else {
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
  writeTimestamp: PfnCmdWriteTimestamp,
  getResults: PfnGetQueryPoolResults,
}

impl TimestampQueryPool {
  // - 作用：在给定逻辑设备上建一
  // - 参数：（&Device，device：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`query::create(device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device) -> Result<Self, GpuError> {
    let create: PfnCreateQueryPool = resolveDeviceFn(device, "vkCreateQueryPool")?;
    let destroy: PfnDestroyQueryPool = resolveDeviceFn(device, "vkDestroyQueryPool")?;
    let writeTimestamp: PfnCmdWriteTimestamp = resolveDeviceFn(device, "vkCmdWriteTimestamp")?;
    let getResults: PfnGetQueryPoolResults = resolveDeviceFn(device, "vkGetQueryPoolResults")?;

    let info = VkQueryPoolCreateInfo {
      sType: VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      queryType: VK_QUERY_TYPE_TIMESTAMP,
      queryCount: 2,
      pipelineStatistics: 0,
    };
    let mut pool = VkQueryPool::NULL;
    // SAFETY: `device` 有效；`info` 活到调用结束；`pool` 是有效输出指针。
    let code = unsafe { (create)(device.handle(), &info, ptr::null(), &mut pool) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if pool.is_null() {
      return Err(GpuError::Unsupported("vkCreateQueryPool 报成功但查询池句柄为空"));
    }
    Ok(Self {
      device: device.handle(),
      pool,
      destroy,
      writeTimestamp,
      getResults,
    })
  }

  // - 作用：在命令缓冲当前录制位
  // - 参数：（&self，入参）；（&CommandBuffer，cb：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`TimestampQueryPool::writeTop(cb)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn writeTop(&self, cb: &CommandBuffer) {
    // SAFETY: `cb` 处于录制状态、`self.pool` 是 timestamp 类型且已创建；槽 0 合法。
    unsafe { (self.writeTimestamp)(cb.handle(), VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, self.pool, 0) };
  }

  // - 作用：在命令缓冲当前录制位
  // - 参数：（&self，入参）；（&CommandBuffer，cb：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`TimestampQueryPool::writeBottom(cb)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn writeBottom(&self, cb: &CommandBuffer) {
    // SAFETY: 同上，槽 1 合法。
    unsafe { (self.writeTimestamp)(cb.handle(), VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, self.pool, 1) };
  }

  // - 作用：阻塞等待并回读两个槽
  // - 参数：（&self，self：借用）
  // - 返回：（Result<u64, GpuError>，结果结果）
  // - 常见使用方法：`query::readDeltaTicks(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn readDeltaTicks(&self) -> Result<u64, GpuError> {
    let mut results = [0u64; 2];
    // SAFETY: 结果数组是 2 个 u64（16 字节），stride 8；查询范围 [0,2) 与建池数量一致。
    let code = unsafe {
      (self.getResults)(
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

// - 作用：一次性端到端自检
// - 参数：（&Device，device：借用）
// - 返回：（Result<u64, GpuError>，结果结果）
// - 常见使用方法：`query::selfTestTicks(device)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn selfTestTicks(device: &Device) -> Result<u64, GpuError> {
  let pool = TimestampQueryPool::create(device)?;
  let cmdPool = CommandPool::create(device)?;
  let cb = cmdPool.allocate(device)?;

  cb.begin()?;
  pool.writeTop(&cb);
  pool.writeBottom(&cb);
  cb.end()?;

  device.submit(&[cb.handle()], None, 0, None, None)?;
  device.waitIdle()?;

  let delta = pool.readDeltaTicks()?;
  // 命令池销毁会一并回收其命令缓冲；查询池由 Drop 回收。
  cmdPool.destroy();
  Ok(delta)
}

// - 作用：把时间戳 tick 差换算成纳
// - 参数：（u64，ticks：整数）；（f32，timestampPeriodNs：数值）
// - 返回：（Option<u64>，可选值结果）
// - 常见使用方法：`query::ticksToNs(ticks, timestampPeriodNs)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn ticksToNs(ticks: u64, timestampPeriodNs: f32) -> Option<u64> {
  if !timestampPeriodNs.is_finite() || timestampPeriodNs <= 0.0 {
    return None;
  }
  let ns = ticks as f64 * timestampPeriodNs as f64;
  if ns >= u64::MAX as f64 {
    Some(u64::MAX)
  } else if ns < 0.0 {
    Some(0)
  } else {
    Some(ns as u64)
  }
}

/// 经 `vkGetDeviceProcAddr` 解析一个设备级入口。
fn resolveDeviceFn<T: Sized>(device: &Device, name: &str) -> Result<T, GpuError> {
  let lib = Library::openFirst(&["vulkan-1.dll", "libvulkan.so.1", "libvulkan.so"]).map_err(|_| GpuError::NoRuntime)?;
  let gpaPtr = lib
    .symbol("vkGetDeviceProcAddr")
    .ok_or(GpuError::Unsupported("缺少 vkGetDeviceProcAddr"))?;
  let gpa: PfnGetDeviceProcAddr = unsafe { std::mem::transmute(gpaPtr) };
  let cname = CString::new(name).map_err(|_| GpuError::Unsupported("查询入口名含非法字符"))?;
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
#[path = "../tests_src/query__tests.rs"]
mod tests;
