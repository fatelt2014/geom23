// USD 符合性待核：未过契约 §21 三闸
//! 是什么：命令池与命令缓冲录制。
//! 参数和返回：命令池创建、缓冲申请、录制开始与结束、提交。
//! 一般用法：一帧一条主缓冲，录制顺序即执行顺序。
//! 用在案例：3D 案例 的逐帧绘制

use std::ptr;

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkBuffer, VkBufferCopy, VkBufferImageCopy, VkBufferMemoryBarrier, VkClearColorValue,
    VkCommandBuffer, VkCommandBufferAllocateInfo, VkCommandBufferBeginInfo, VkCommandPool,
    VkCommandPoolCreateInfo, VkDescriptorSet, VkExtent3D, VkImage, VkImageMemoryBarrier,
    VkImageSubresourceLayers, VkImageSubresourceRange, VkOffset3D, VkPipeline, VkPipelineLayout,
    VK_COMMAND_BUFFER_LEVEL_PRIMARY, VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_PIPELINE_BIND_POINT_COMPUTE, VK_PIPELINE_BIND_POINT_GRAPHICS,
    VK_QUEUE_FAMILY_IGNORED,
    VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER, VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
    VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, VK_SUCCESS,
};
use crate::GpuError;

/// 命令缓冲录制标志：`ONE_TIME_SUBMIT`（录一次、提交一次）。
const COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT: u32 = 0x0000_0001;

/// 命令池。
pub struct CommandPool {
    handle: VkCommandPool,
    device: VkCommandBufferDevice,
    fns: DeviceFns,
}

/// 设备句柄的类型别名（只为让字段声明读起来简短）。
type VkCommandBufferDevice = crate::ffi::vulkan::VkDevice;

impl CommandPool {
    /// 是什么：建一个可复位命令缓冲的命令池（绑在设备的图形队列族上）。
    /// 参数：`device` —— 已建好的逻辑设备（用它的图形队列族号）。
    /// 返回：`Ok(CommandPool)`；`GpuError::Vk(code)` = `vkCreateCommandPool` 失败码。
    /// 用在哪：`gpu_probe --stage clear` 初始化；M4 同一条链。
    pub fn create(device: &Device) -> Result<Self, GpuError> {
        let create_info = VkCommandPoolCreateInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
            p_next: ptr::null(),
            flags: VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
            queue_family_index: device.graphics_family(),
        };
        let mut handle = VkCommandPool::NULL;
        // SAFETY: `device` 有效；`create_info` 是本栈上的值、活到调用结束；布局有字节数断言兜着。
        let code = unsafe { (device.fns().create_command_pool)(device.raw(), &create_info, ptr::null(), &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkCreateCommandPool 报成功但句柄为空"));
        }
        Ok(Self {
            handle,
            device: device.raw(),
            fns: *device.fns(),
        })
    }

    /// 是什么：从池里分配一条主命令缓冲。
    /// 参数：`device` 同 [`Self::create`]。
    /// 返回：`Ok(CommandBuffer)`；失败码原样上报。
    /// 用在哪：清屏链路每帧一条。
    pub fn allocate(&self, device: &Device) -> Result<CommandBuffer, GpuError> {
        let alloc_info = VkCommandBufferAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
            p_next: ptr::null(),
            command_pool: self.handle,
            level: VK_COMMAND_BUFFER_LEVEL_PRIMARY,
            command_buffer_count: 1,
        };
        let mut handle = VkCommandBuffer::NULL;
        // SAFETY: 池句柄有效；`alloc_info` 活到调用结束。
        let code = unsafe { (self.fns.allocate_command_buffers)(device.raw(), &alloc_info, &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkAllocateCommandBuffers 报成功但句柄为空"));
        }
        Ok(CommandBuffer {
            handle,
            device: self.device,
            pool: self.handle,
            fns: self.fns,
        })
    }

    /// 命令池句柄（排错用）。
    pub fn handle(&self) -> VkCommandPool {
        self.handle
    }

    /// 是什么：销毁命令池（池里的缓冲一并回收）。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；必须早于 `Device::destroy`。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且非空；所有缓冲已随池销毁。
        unsafe { (self.fns.destroy_command_pool)(self.device, self.handle, ptr::null()) };
    }
}

/// 一条命令缓冲。
pub struct CommandBuffer {
    handle: VkCommandBuffer,
    device: VkCommandBufferDevice,
    pool: VkCommandPool,
    fns: DeviceFns,
}

impl CommandBuffer {
    /// 是什么：开始录制（`ONE_TIME_SUBMIT`）。
    /// 参数：无。
    /// 返回：`Ok`；`GpuError::Vk(code)` 失败码。
    /// 用在哪：每帧录制的第一句。
    pub fn begin(&self) -> Result<(), GpuError> {
        let begin_info = VkCommandBufferBeginInfo {
            s_type: VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
            p_next: ptr::null(),
            flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT,
            p_inheritance_info: ptr::null(),
        };
        // SAFETY: 缓冲句柄有效；`begin_info` 活到调用结束。
        let code = unsafe { (self.fns.begin_command_buffer)(self.handle, &begin_info) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 是什么：录一条图像布局转换屏障。
    /// 参数：`image` 目标图像；`old_layout`/`new_layout` 两端的布局；
    ///   `src_stage`/`dst_stage` 两端管线阶段；`src_access`/`dst_access` 两端访问掩码。
    /// 返回：无（录制阶段的错误要等 `vkEndCommandBuffer` 才知道）。
    /// 用在哪：清屏前后的两次转换（`UNDEFINED→TRANSFER_DST`、`TRANSFER_DST→PRESENT_SRC`）。
    pub fn barrier_image(
        &self,
        image: VkImage,
        old_layout: i32,
        new_layout: i32,
        src_stage: u32,
        dst_stage: u32,
        src_access: u32,
        dst_access: u32,
    ) {
        let barrier = VkImageMemoryBarrier {
            s_type: VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: ptr::null(),
            src_access_mask: src_access,
            dst_access_mask: dst_access,
            old_layout,
            new_layout,
            src_queue_family_index: VK_QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: VK_QUEUE_FAMILY_IGNORED,
            image,
            subresource_range: VkImageSubresourceRange {
                aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            },
        };
        // SAFETY: 缓冲句柄有效；`barrier` 活到调用结束；memBarrier 计数 1。
        unsafe {
            (self.fns.cmd_pipeline_barrier)(
                self.handle,
                src_stage,
                dst_stage,
                0,
                0,
                ptr::null(),
                0,
                ptr::null(),
                1,
                &barrier,
            );
        }
    }

    /// 是什么：录一条缓冲→缓冲的拷贝（`vkCmdCopyBuffer`）。
    /// 参数：`src` / `dst` 两端句柄；`regions` 每段三个**字节**量（srcOffset/dstOffset/size）。
    /// 返回：无（录制期的错要等 `end` 才知道）。
    /// 用在哪：`--stage compute` 把 storage 结果拷到可回读缓冲；将来 lightmap 的烘焙结果搬运。
    ///
    /// 拷贝前必须有 `TRANSFER` 阶段的屏障（见 [`Self::barrier_buffer`]），
    /// 否则会读到上一帧的内容——这类 bug 在独显上才会出现。
    pub fn copy_buffer(&self, src: VkBuffer, dst: VkBuffer, regions: &[VkBufferCopy]) {
        if regions.is_empty() {
            return;
        }
        // SAFETY: 缓冲句柄有效；`regions` 活到调用结束且元素是 `#[repr(C)]` 的三 u64。
        unsafe {
            (self.fns.cmd_copy_buffer)(
                self.handle,
                src,
                dst,
                regions.len() as u32,
                regions.as_ptr(),
            );
        }
    }

    /// 是什么：录一条**缓冲**内存屏障（`vkCmdPipelineBarrier` 的 buffer 分支）。
    /// 参数：`buffer` 目标；`offset` / `size` 受影响区间（`VK_WHOLE_SIZE` = 整段）；
    ///   `src_stage` → `dst_stage` 两端管线阶段；`src_access` → `dst_access` 两端访问掩码。
    /// 返回：无。
    /// 用在哪：`SHADER_WRITE → HOST_READ`（回读前）、`HOST_WRITE → SHADER_READ`（上传后）。
    ///
    /// 与图像屏障的区别：缓冲**没有 layout**，靠访问掩码说清「谁写的、谁读的」。
    pub fn barrier_buffer(
        &self,
        buffer: VkBuffer,
        offset: u64,
        size: u64,
        src_stage: u32,
        dst_stage: u32,
        src_access: u32,
        dst_access: u32,
    ) {
        let barrier = VkBufferMemoryBarrier {
            s_type: VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER,
            p_next: ptr::null(),
            src_access_mask: src_access,
            dst_access_mask: dst_access,
            src_queue_family_index: VK_QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: VK_QUEUE_FAMILY_IGNORED,
            buffer,
            offset,
            size,
        };
        // SAFETY: 缓冲句柄有效；`barrier` 活到调用结束（56 字节有断言）；
        // memoryBarrier / imageBarrier 计数为 0，bufferBarrier 计数为 1。
        unsafe {
            (self.fns.cmd_pipeline_barrier)(
                self.handle,
                src_stage,
                dst_stage,
                0,
                0,
                ptr::null(),
                1,
                (&barrier as *const VkBufferMemoryBarrier).cast::<core::ffi::c_void>(),
                0,
                ptr::null(),
            );
        }
    }

    /// 是什么：把计算管线绑到这条缓冲上（`vkCmdBindPipeline`，绑定点 COMPUTE）。
    /// 参数：`pipeline` 计算管线句柄。
    /// 返回：无。
    /// 用在哪：`dispatch` 之前；`--stage compute` 的唯一一次绑定。
    pub fn bind_compute_pipeline(&self, pipeline: VkPipeline) {
        // SAFETY: 管线与命令缓冲句柄都有效；绑定点是计算（0 = GRAPHICS，1 = COMPUTE）。
        unsafe { (self.fns.cmd_bind_pipeline)(self.handle, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline) };
    }

    /// 是什么：绑一个描述符集到计算绑定点（`vkCmdBindDescriptorSets`）。
    /// 参数：`layout` 管线布局；`set` 描述符集句柄（第 0 个 set）。
    /// 返回：无。
    /// 用在哪：`dispatch` 之前，SSBO 就靠它进着色器。
    pub fn bind_descriptor_set(&self, layout: VkPipelineLayout, set: VkDescriptorSet) {
        let sets = [set];
        // SAFETY: 三个句柄都有效；`sets` 活到调用结束；无动态偏移（计数 0）。
        unsafe {
            (self.fns.cmd_bind_descriptor_sets)(
                self.handle,
                VK_PIPELINE_BIND_POINT_COMPUTE,
                layout,
                0,
                1,
                sets.as_ptr(),
                0,
                ptr::null(),
            );
        }
    }

    /// 是什么：绑一个描述符集到图形绑定点（`vkCmdBindDescriptorSets`）。
    /// 参数：`layout` 管线布局；`set` 描述符集句柄（第 0 个 set）。
    /// 返回：无。
    /// 用在哪：场景绘制之前——灯表 UBO 就靠它进顶点着色器（推送常量已排满，见 `gpu::scene`）。
    pub fn bind_descriptor_set_graphics(&self, layout: VkPipelineLayout, set: VkDescriptorSet) {
        let sets = [set];
        // SAFETY: 三个句柄都有效；`sets` 活到调用结束；无动态偏移（计数 0）。
        unsafe {
            (self.fns.cmd_bind_descriptor_sets)(
                self.handle,
                VK_PIPELINE_BIND_POINT_GRAPHICS,
                layout,
                0,
                1,
                sets.as_ptr(),
                0,
                ptr::null(),
            );
        }
    }

    /// 是什么：派发计算（`vkCmdDispatch`）——**整条 compute 链的核心一句**。
    /// 参数：`groups` 三个方向的工作组数（不是线程数；线程数由内核的 `numthreads` 定）。
    /// 返回：无。
    /// 用在哪：`--stage compute` 的唯一一次派发。
    ///
    /// 工作组数要按「向上取整」算：`(元素数 + 组大小 - 1) / 组大小`。
    /// 少算一组就是尾巴没算，多算会越界写——两者都不报错。
    pub fn dispatch(&self, groups: (u32, u32, u32)) {
        // SAFETY: 命令缓冲在录制中；管线与描述符已绑（调用方保证顺序）。
        unsafe { (self.fns.cmd_dispatch)(self.handle, groups.0, groups.1, groups.2) };
    }

    /// 是什么：把整张图像清成一个颜色（`vkCmdClearColorImage`，**真 GPU 清屏**）。
    /// 参数：`image` 目标（创建交换链时必须带 `TRANSFER_DST` 用途）；
    ///   `rgba` 清色值（注意呈现格式是 B8G8R8A8 时，`rgba` 的第 1/3 通道在显示上是 B/R）。
    /// 返回：无。
    /// 用在哪：`gpu_probe --stage clear` 的清屏一句；不许用 CPU 像素冒充。
    pub fn clear_color_image(&self, image: VkImage, rgba: [f32; 4]) {
        let color = VkClearColorValue { float32: rgba };
        let range = VkImageSubresourceRange {
            aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        // SAFETY: 缓冲句柄有效；`color` / `range` 活到调用结束；布局已是 TRANSFER_DST_OPTIMAL（调用方保证）。
        unsafe {
            (self.fns.cmd_clear_color_image)(
                self.handle,
                image,
                VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST,
                &color,
                1,
                &range,
            );
        }
    }

    /// 是什么：把一张图像整块拷进缓冲（`vkCmdCopyImageToBuffer`，回读像素的唯一出口）。
    /// 参数：`image` 源图像（创建时须带 `TRANSFER_SRC` 用途）；`layout` 它此刻的布局
    ///   （渲染通道退出布局 = `TRANSFER_SRC_OPTIMAL`）；`dst` 目标缓冲；`extent` 拷贝范围（像素）。
    /// 返回：无（录制期的错要等 `end` 才知道）。
    /// 用在哪：`Presenter::draw_scene_capture`（GPU 画面与 CPU 逐像素比对的取证路）。
    ///
    /// `row_length` / `image_height` 一律传 0 = 紧排；这意味着读回缓冲里的像素是
    /// `height` 行 × `width` 列 × 4 字节，行的步长就是 `width * 4`，不多一个填充字节。
    pub fn copy_image_to_buffer(&self, image: VkImage, layout: i32, dst: VkBuffer, extent: (u32, u32)) {
        let region = VkBufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: VkImageSubresourceLayers {
                aspect_mask: VK_IMAGE_ASPECT_COLOR_BIT,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: VkOffset3D { x: 0, y: 0, z: 0 },
            image_extent: VkExtent3D {
                width: extent.0,
                height: extent.1,
                depth: 1,
            },
        };
        // SAFETY: 图像/缓冲句柄有效；`region` 活到调用结束且是 `#[repr(C)]` 的 56 字节。
        unsafe {
            (self.fns.cmd_copy_image_to_buffer)(self.handle, image, layout, dst, 1, &region);
        }
    }

    /// 是什么：绑一个顶点缓冲（`vkCmdBindVertexBuffers`，绑定点 0）。
    /// 参数：`buffer` 顶点缓冲句柄；`offset` 起始字节偏移（本仓一律 0）。
    /// 返回：无。
    /// 用在哪：`scene::ScenePass::record` 画之前。
    pub fn bind_vertex_buffer(&self, buffer: VkBuffer, offset: u64) {
        let buffers = [buffer];
        let offsets = [offset];
        // SAFETY: 两个数组各 1 元素、活到调用结束；命令缓冲在录制中。
        unsafe {
            (self.fns.cmd_bind_vertex_buffers)(self.handle, 0, 1, buffers.as_ptr(), offsets.as_ptr());
        }
    }

    /// 是什么：绑索引缓冲（`vkCmdBindIndexBuffer`，`u32` 下标）。
    /// 参数：`buffer` 索引缓冲；`offset` 起始字节偏移。
    /// 返回：无。
    /// 用在哪：`draw_indexed` 之前。
    ///
    /// 索引类型必须是 `VK_INDEX_TYPE_UINT32`（1）；写成 0（= `UINT16`）会让 `u32` 下标
    /// 被按半字读——现象不是报错，是三角形连到错误的顶点上。
    pub fn bind_index_buffer(&self, buffer: VkBuffer, offset: u64) {
        // SAFETY: 句柄有效；索引类型常量是编译期值。
        unsafe {
            (self.fns.cmd_bind_index_buffer)(
                self.handle,
                buffer,
                offset,
                crate::ffi::vulkan::VK_INDEX_TYPE_UINT32,
            );
        }
    }

    /// 是什么：设动态视口（`vkCmdSetViewport`，编号 0）。
    /// 参数：`extent` 目标像素尺寸。
    /// 返回：无。
    /// 用在哪：管线把 `VK_DYNAMIC_STATE_VIEWPORT` 打开了之后，每个渲染通道内画之前必须调一次——
    /// **漏调不会报错**，动态视口的初始值是未定义的，常见表现是宽高全 0，整帧只剩清色。
    pub fn set_viewport(&self, extent: (u32, u32)) {
        let viewport = crate::triangle::viewport_of(extent);
        // SAFETY: 数组 1 元素、活到调用结束；命令缓冲在录制中。
        unsafe {
            (self.fns.cmd_set_viewport)(self.handle, 0, 1, &viewport);
        }
    }

    /// 是什么：设动态剪刀（`vkCmdSetScissor`，编号 0），取整个目标。
    /// 参数：`extent` 目标像素尺寸。
    /// 返回：无。
    /// 用在哪：与 `set_viewport` 成对；打开 `VK_DYNAMIC_STATE_SCISSOR` 后漏调同样只剩清色。
    pub fn set_scissor(&self, extent: (u32, u32)) {
        let scissor = crate::ffi::vulkan::VkRect2D {
            offset: crate::ffi::vulkan::VkOffset2D { x: 0, y: 0 },
            extent: crate::ffi::vulkan::VkExtent2D {
                width: extent.0,
                height: extent.1,
            },
        };
        // SAFETY: 同上。
        unsafe {
            (self.fns.cmd_set_scissor)(self.handle, 0, 1, &scissor);
        }
    }

    /// 是什么：带索引的绘制（`vkCmdDrawIndexed`）。
    /// 参数：`index_count` 本次画几个下标；`first_index` 从索引缓冲第几个下标开始（**下标单位**）；
    ///   `vertex_offset` 加在每个下标上的顶点基址（**顶点单位**，负数会把基址往回想）。
    /// 返回：无。
    /// 用在哪：`scene::ScenePass::record` 每个实例一句。
    pub fn draw_indexed(&self, index_count: u32, first_index: u32, vertex_offset: i32) {
        // SAFETY: 命令缓冲在录制中，管线/顶点/索引已绑（调用方保证顺序）。
        unsafe {
            (self.fns.cmd_draw_indexed)(
                self.handle,
                index_count,
                1,
                first_index,
                vertex_offset,
                0,
            );
        }
    }

    /// 是什么：间接索引绘制（`vkCmdDrawIndexedIndirect`）：命令参数从 GPU 缓冲读，不由 CPU 逐个下发。
    /// 参数：`buffer` 命令缓冲（`BufferUsage::INDIRECT`）；`offset` 起始字节；`count` 命令条数；
    ///   `stride` 每条字节（必须是 20：`VkDrawIndexedIndirectCommand` 的大小）。
    /// 返回：无。
    /// 用在哪：meshlet / GPU-driven 剔除后的批量提交（`3D::render::indirect` 生成字节流）。
    ///
    /// 约束：`count = 0` 时 Vulkan 允许调用（等价空操作），但**部分驱动会报警**——
    /// 调用方在 `count == 0` 时直接跳过，别指望这里兜。
    pub fn draw_indexed_indirect(&self, buffer: VkBuffer, offset: u64, count: u32, stride: u32) {
        // SAFETY: 命令缓冲在录制中；`buffer` 必须已按 INDIRECT 用途创建且装得下 count×stride 字节。
        unsafe {
            (self.fns.cmd_draw_indexed_indirect)(
                self.handle,
                buffer,
                offset,
                count,
                stride,
            );
        }
    }

    /// 是什么：推一段常量进管线（`vkCmdPushConstants`）。
    /// 参数：`layout` 管线布局；`stages` 会读这段的阶段位（`VkShaderStageFlagBits`）；
    ///   `offset` / `size` 段内区间（字节，偏移须是 4 的倍数）；`bytes` 数据（长度 ≥ `size`）。
    /// 返回：无。
    /// 用在哪：`scene::ScenePass::record` 每个实例的 MVP 与配色。
    pub fn push_constants(&self, layout: VkPipelineLayout, stages: u32, offset: u32, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // SAFETY: 命令缓冲在录制中；`bytes` 活到调用结束，驱动只读 `bytes.len()` 字节。
        unsafe {
            (self.fns.cmd_push_constants)(
                self.handle,
                layout,
                stages,
                offset,
                bytes.len() as u32,
                bytes.as_ptr().cast(),
            );
        }
    }

    /// 是什么：结束录制。
    /// 参数：无。
    /// 返回：`Ok`；`GpuError::Vk(code)` 失败码（录制期间的问题在这里才 exposé）。
    /// 用在哪：提交前最后一句。
    pub fn end(&self) -> Result<(), GpuError> {
        // SAFETY: 缓冲句柄有效且在录制中。
        let code = unsafe { (self.fns.end_command_buffer)(self.handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 命令缓冲句柄（提交时用）。
    pub fn handle(&self) -> VkCommandBuffer {
        self.handle
    }

    /// 是什么：把这条缓冲还给池（池销毁前调用）。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：退出路径；与 `CommandPool::destroy` 配对。
    pub fn free(self) {
        let handles = [self.handle];
        // SAFETY: 句柄由本结构分配；`handles` 活到调用结束。
        unsafe { (self.fns.free_command_buffers)(self.device, self.pool, 1, handles.as_ptr()) };
    }
}

/// `VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL` 的局部别名（`cmd_clear_color_image` 的入参）。
const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST: i32 =
    crate::ffi::vulkan::VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;

#[cfg(test)]
mod tests {
    use super::*;

    /// 清屏用的布局常量必须是 `TRANSFER_DST_OPTIMAL`（7）——写错就是清到别处。
    #[test]
    fn clear_targets_transfer_dst_layout() {
        assert_eq!(VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL_CONST, 7);
        assert_eq!(VK_IMAGE_ASPECT_COLOR_BIT, 1);
        assert_eq!(COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT, 1);
    }
}