// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：栅栏、信号量、每帧槽同步组。
//! 参数和返回：Fence 的 wait/reset；Semaphore；FrameSync 是一个帧槽的 acquire/render/fence 三件套。
//! 一般用法：每个帧槽一套，槽数只认 [`MAX_FRAMES_IN_FLIGHT`]；Presenter 按帧轮转取用。
//! 用在案例：3D 案例 的逐帧提交

/// 同时在飞的帧数。**这是延迟回收帧数的唯一来源**：
/// `gpu::allocator::DEFAULT_RETIRE_FRAMES` 由它派生，两处不许各写一个数字。
///
/// 取 2 是回落验收口径（删除后 `retire_frames` 帧内 `our_bytes` 回落）。
/// 下调会增大 GPU 空转风险，上调会推迟 `our_bytes` 回落并增加输入延迟；
/// 改动此值即改动验收期限，须同步改文档。
pub const MAX_FRAMES_IN_FLIGHT: u32 = 2;

use std::ptr;

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_FENCE_CREATE_SIGNALED_BIT, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
  VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_SUCCESS, VK_TIMEOUT, VkDevice, VkFence, VkFenceCreateInfo, VkSemaphore,
  VkSemaphoreCreateInfo,
};

/// 等待围栏的超时（纳秒）：**30 秒**。超时按「设备卡死」上报，不无限阻塞（见文件头约定）。
///
/// 为什么从 5 秒抬到 30 秒：这个数不是「帧预算」，是**判死线**。2880×1879（540 万像素）
/// 的一次光追派发在本机集成显卡上要 8~9 秒——5 秒会把「算得慢」误判成「设备卡死」，
/// 于是大画幅永远回落 CPU，「GPU 档」等于没开。真正的死锁仍然会被这条兜住（30 秒 vs 无响应）。
/// 调试口：`GEOM23_GPU_FENCE_S=<秒>`（浮点）覆盖，验收时用来把死线压回 5 秒复现旧行为。
pub const FENCE_TIMEOUT_NS: u64 = 30_000_000_000;

/// 实际使用的等待上限：缺省 [`FENCE_TIMEOUT_NS`]，`GEOM23_GPU_FENCE_S` 可覆盖。
fn fenceTimeoutNs() -> u64 {
  let Some(raw) = std::env::var("GEOM23_GPU_FENCE_S").ok() else {
    return FENCE_TIMEOUT_NS;
  };
  match raw.trim().parse::<f64>() {
    Ok(s) if s.is_finite() && s > 0.0 => (s * 1e9) as u64,
    _ => FENCE_TIMEOUT_NS,
  }
}

/// 信号量（M3 用两个：图像可用 / 渲染完成）。
pub struct Semaphore {
  handle: VkSemaphore,
  device: VkDevice,
  fns: DeviceFns,
}

impl Semaphore {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`sync::create(device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device) -> Result<Self, GpuError> {
    let createInfo = VkSemaphoreCreateInfo {
      sType: VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
    };
    let mut handle = VkSemaphore::NULL;
    // SAFETY: `device` 有效；`create_info` 活到调用结束；布局有字节数断言兜着。
    let code = unsafe { (device.fns().createSemaphore)(device.raw(), &createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateSemaphore 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *device.fns(),
    })
  }

  // - 作用：信号量句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkSemaphore，值结果）
  // - 常见使用方法：`sync::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkSemaphore {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Semaphore::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且非空。
    unsafe { (self.fns.destroySemaphore)(self.device, self.handle, ptr::null()) };
  }
}

/// 围栏（CPU 等 GPU 用）。
pub struct Fence {
  handle: VkFence,
  device: VkDevice,
  fns: DeviceFns,
}

impl Fence {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（bool，signaled：布尔）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`sync::create(device, signaled)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, signaled: bool) -> Result<Self, GpuError> {
    let createInfo = VkFenceCreateInfo {
      sType: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
      pNext: ptr::null(),
      flags: if signaled { VK_FENCE_CREATE_SIGNALED_BIT } else { 0 },
    };
    let mut handle = VkFence::NULL;
    // SAFETY: `device` 有效；`create_info` 活到调用结束。
    let code = unsafe { (device.fns().createFence)(device.raw(), &createInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateFence 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *device.fns(),
    })
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`sync::wait(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn wait(&self) -> Result<(), GpuError> {
    let fences = [self.handle];
    let started = std::time::Instant::now();
    let timeout = fenceTimeoutNs();
    // SAFETY: 句柄有效；`fences` 活到调用结束。
    let code = unsafe { (self.fns.waitForFences)(self.device, 1, fences.as_ptr(), 1, timeout) };
    if code == VK_TIMEOUT {
      // 把「等了多久」写进话里：8 秒的活卡在 5 秒死线上，和真死锁看起来一样，
      // 少了这个数就只能靠猜（v5.35 那次就是这么误判成「设备卡死」的）。
      // 泄漏一句话：`GpuError` 是 `Copy`（带不了 `String`），而超时之后这条链就被关掉了，
      // 一次运行最多漏几条几十字节的静态串——比每次超时都只说「5 秒」更值。
      let _ = started;
      return Err(GpuError::Unsupported(Box::leak(
        format!(
          "等围栏超时 {:.1} 秒（设备可能卡死；GEOM23_GPU_FENCE_S 可调）",
          timeout as f64 / 1e9
        )
        .into_boxed_str(),
      )));
    }
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`sync::reset(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn reset(&self) -> Result<(), GpuError> {
    let fences = [self.handle];
    // SAFETY: 句柄有效；`fences` 活到调用结束。
    let code = unsafe { (self.fns.resetFences)(self.device, 1, fences.as_ptr()) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    Ok(())
  }

  // - 作用：围栏句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkFence，值结果）
  // - 常见使用方法：`sync::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkFence {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`Fence::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且非空。
    unsafe { (self.fns.destroyFence)(self.device, self.handle, ptr::null()) };
  }
}

/// 一个帧槽的同步三件套：`acquire`（图像可用）、`render`（渲染完成）、`fence`（CPU 等提交）。
///
/// 命令缓冲不在这：它由 `Presenter::cmds` 按同一槽下标持有。
/// 为什么按槽分开：acquire/render 信号量与 fence 都有「一次提交消费一次」的状态，
/// 多帧在飞时复用同一套会把上一帧的信号串到下一帧；槽数由 [`MAX_FRAMES_IN_FLIGHT`] 派生。
// 临时：无规范依据，本处自定 —— 帧槽三件套是 Vulkan 多帧在飞的通用组织，00_doc 未规定；
// 规范落定后替换。
pub(crate) struct FrameSync {
  /// `vkAcquireNextImageKHR` 拿到图像时置位；提交在对应管线阶段等它。
  pub(crate) acquire: Semaphore,
  /// 画完置位；`vkQueuePresentKHR` 等它。
  pub(crate) render: Semaphore,
  /// 本槽提交的完成信号；帧首复用本槽前等它，回读前也等它。
  pub(crate) fence: Fence,
}

impl FrameSync {
  // - 作用：建一套帧槽对象
  // - 参数：（&Device，device：借用）；（bool，signaled：布尔）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`sync::create(device, signaled)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn create(device: &Device, signaled: bool) -> Result<Self, GpuError> {
    let acquire = Semaphore::create(device)?;
    let render = Semaphore::create(device)?;
    let fence = Fence::create(device, signaled)?;
    Ok(Self { acquire, render, fence })
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`sync::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroy(self) {
    self.fence.destroy();
    self.render.destroy();
    self.acquire.destroy();
  }
}
