// USD 符合性待核：未过契约 §21 三闸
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

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkDevice, VkFence, VkFenceCreateInfo, VkSemaphore, VkSemaphoreCreateInfo,
    VK_FENCE_CREATE_SIGNALED_BIT, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
    VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, VK_SUCCESS, VK_TIMEOUT,
};
use crate::GpuError;

/// 等待围栏的超时（纳秒）：5 秒。超时按「设备卡死」上报，不无限阻塞（见文件头约定）。
pub const FENCE_TIMEOUT_NS: u64 = 5_000_000_000;

/// 信号量（M3 用两个：图像可用 / 渲染完成）。
pub struct Semaphore {
    handle: VkSemaphore,
    device: VkDevice,
    fns: DeviceFns,
}

impl Semaphore {
    /// 是什么：建一个信号量（不透明二进制信号量）。
    /// 参数：`device` —— 逻辑设备。
    /// 返回：`Ok(Semaphore)`；`GpuError::Vk(code)` 失败码。
    /// 用在哪：`acquire_next_image` 等「图像可用」、`vkQueueSubmit` 发「渲染完成」。
    pub fn create(device: &Device) -> Result<Self, GpuError> {
        let create_info = VkSemaphoreCreateInfo {
            s_type: VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
        };
        let mut handle = VkSemaphore::NULL;
        // SAFETY: `device` 有效；`create_info` 活到调用结束；布局有字节数断言兜着。
        let code =
            unsafe { (device.fns().create_semaphore)(device.raw(), &create_info, ptr::null(), &mut handle) };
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

    /// 信号量句柄（提交/呈现时传）。
    pub fn handle(&self) -> VkSemaphore {
        self.handle
    }

    /// 是什么：销毁信号量。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；必须早于 `Device::destroy`（且设备已空闲）。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且非空。
        unsafe { (self.fns.destroy_semaphore)(self.device, self.handle, ptr::null()) };
    }
}

/// 围栏（CPU 等 GPU 用）。
pub struct Fence {
    handle: VkFence,
    device: VkDevice,
    fns: DeviceFns,
}

impl Fence {
    /// 是什么：建一个围栏。
    /// 参数：`device` 逻辑设备；`signaled` 是否以「已发信号」状态创建
    ///   （第一帧要 `true`，否则一上来就等一个永远不会发的信号 → 死等）。
    /// 返回：`Ok(Fence)`；失败码原样上报。
    /// 用在哪：清屏链路「提交后等这一帧画完」。
    pub fn create(device: &Device, signaled: bool) -> Result<Self, GpuError> {
        let create_info = VkFenceCreateInfo {
            s_type: VK_STRUCTURE_TYPE_FENCE_CREATE_INFO,
            p_next: ptr::null(),
            flags: if signaled { VK_FENCE_CREATE_SIGNALED_BIT } else { 0 },
        };
        let mut handle = VkFence::NULL;
        // SAFETY: `device` 有效；`create_info` 活到调用结束。
        let code = unsafe { (device.fns().create_fence)(device.raw(), &create_info, ptr::null(), &mut handle) };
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

    /// 是什么：等围栏发信号（CPU 阻塞到 GPU 画完）。
    /// 参数：无（超时固定 [`FENCE_TIMEOUT_NS`]）。
    /// 返回：`Ok`；`GpuError::Vk(code)`（超时给 `Vk(2)` = `VK_TIMEOUT`）。
    /// 用在哪：呈现前保证这一帧真的画完了；探针的每帧末尾。
    pub fn wait(&self) -> Result<(), GpuError> {
        let fences = [self.handle];
        // SAFETY: 句柄有效；`fences` 活到调用结束。
        let code =
            unsafe { (self.fns.wait_for_fences)(self.device, 1, fences.as_ptr(), 1, FENCE_TIMEOUT_NS) };
        if code == VK_TIMEOUT {
            return Err(GpuError::Unsupported("等围栏超时 5 秒（设备可能卡死）"));
        }
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 是什么：把围栏复位成「未发信号」（下一帧复用同一个围栏前必做）。
    /// 参数：无。
    /// 返回：`Ok`；失败码原样上报。
    /// 用在哪：每帧提交前。
    pub fn reset(&self) -> Result<(), GpuError> {
        let fences = [self.handle];
        // SAFETY: 句柄有效；`fences` 活到调用结束。
        let code = unsafe { (self.fns.reset_fences)(self.device, 1, fences.as_ptr()) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 围栏句柄（提交时传）。
    pub fn handle(&self) -> VkFence {
        self.handle
    }

    /// 是什么：销毁围栏。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；必须早于 `Device::destroy`。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且非空。
        unsafe { (self.fns.destroy_fence)(self.device, self.handle, ptr::null()) };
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
    /// 建一套帧槽对象；`signaled` 为真时围栏以已信号创建，让该槽首次等待立即返回。
    pub(crate) fn create(device: &Device, signaled: bool) -> Result<Self, GpuError> {
        let acquire = Semaphore::create(device)?;
        let render = Semaphore::create(device)?;
        let fence = Fence::create(device, signaled)?;
        Ok(Self { acquire, render, fence })
    }

    /// 逆创建顺序销毁：围栏 → 渲染信号量 → 获取信号量。
    pub(crate) fn destroy(self) {
        self.fence.destroy();
        self.render.destroy();
        self.acquire.destroy();
    }
}