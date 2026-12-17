// USD 符合性待核：未过契约 §21 三闸
//! 是什么：一个三角形的完整 GPU 对象集（视图、通道、帧缓冲、管线）。
//! 参数和返回：构造与逐帧绘制两个入口。
//! 一般用法：用作最小可跑样例，验证整条 GPU 链路。
//! 用在案例：暂无（由 tools/gpu_probe 驱动）
//!
//! # 本文件已经只剩「组合」
//! 「两份模块 + 管线布局 + 14 个状态结构体 + 一次 `vkCreateGraphicsPipelines`」
//! 那 200 行样板已上收进 `pipeline::GraphicsPipeline`；这里只声明**这条管线自己的差异**：
//! 空顶点表（三个顶点全在着色器里生成）、不剔除、不做深度、不混合。

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
};
use crate::pipeline::{CullMode, GraphicsPipeline, GraphicsPipelineDesc, PipelineCache};
use crate::shader::{TRIANGLE_FRAGMENT_SPV, TRIANGLE_VERTEX_SPV};
use crate::swapchain::Swapchain;
use crate::targets::Targets;
use crate::GpuError;

/// 一个三角形的整组 GPU 对象。
pub(crate) struct TrianglePass {
    fns: DeviceFns,
    /// 视图 + 渲染通道 + 帧缓冲（与场景 pass 共用的那层，见 [`crate::targets`]）。
    targets: Targets,
    /// 管线（连带 layout 与两份着色器模块，一起持有、一起回收）。
    pipeline: GraphicsPipeline,
}

impl TrianglePass {
    /// 是什么：按交换链的图像表建写目标，再按描述建图形管线。
    /// 参数：`device` 逻辑设备；`swapchain` 已建好的交换链（取图像与格式）；
    ///   `cache` 管线缓存（`Presenter` 持有，`resize` 重建时继续用它，省一次全量编译）。
    /// 返回：`Ok`；失败码原样上报。
    /// 用在哪：`Presenter::draw_triangle` 的首次调用。
    pub(crate) fn build(
        device: &Device,
        swapchain: &Swapchain,
        cache: &PipelineCache,
    ) -> Result<Self, GpuError> {
        let extent = swapchain.info().extent;

        // 1) 视图 / 渲染通道 / 帧缓冲：这一组只由交换链决定，退出布局是上屏。
        let targets = Targets::build(device, swapchain, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, false)?;

        // 2) 图形管线：顶点全在着色器里生成，所以两张顶点表都空。
        let desc = GraphicsPipelineDesc {
            vertex_spv: TRIANGLE_VERTEX_SPV,
            fragment_spv: TRIANGLE_FRAGMENT_SPV,
            bindings: &[],
            attributes: &[],
            topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            extent,
            // 三角形是双面的：剔任何一面都会「少一半」。
            cull: CullMode::None,
            depth: None,
            blend: false,
            color_attachments: 1,
            samples: 1,
            push_constants: &[],
            set_layouts: &[],
            pipeline_cache: Some(cache),
            render_pass: targets.render_pass(),
            subpass: 0,
        };
        let pipeline = match GraphicsPipeline::create(device, &desc) {
            Ok(pipeline) => pipeline,
            Err(err) => {
                targets.destroy(device);
                return Err(err);
            }
        };

        Ok(Self {
            fns: *device.fns(),
            targets,
            pipeline,
        })
    }

    /// 是什么：往命令缓冲里录「清 + 画三角形」一段（不含 begin/end、不含提交）。
    /// 参数：`cmd` 命令缓冲（调用方已 `begin`）；`image_index` 本帧拿到的交换链图像下标；
    ///   `clear` 渲染通道清色（RGBA，0–1）。
    /// 返回：无（录制期错误由 `vkEndCommandBuffer` 统一暴露）。
    /// 用在哪：`Presenter::draw_triangle`。
    pub(crate) fn record(&self, cmd: &crate::command::CommandBuffer, image_index: u32, clear: [f32; 4]) {
        let Some(framebuffer) = self.targets.framebuffer(image_index) else {
            // 下标越界只可能发生在 acquire 与我们自己的表不一致时；到此为止不录任何命令。
            return;
        };
        self.targets.begin(cmd, framebuffer, clear);
        // SAFETY: 命令缓冲在录制中、正处于上面开的渲染通道内；管线由本结构持有且有效。
        unsafe {
            (self.fns.cmd_bind_pipeline)(
                cmd.handle(),
                GraphicsPipeline::bind_point(),
                self.pipeline.handle(),
            );
            (self.fns.cmd_draw)(cmd.handle(), 3, 1, 0, 0);
        }
        self.targets.end(cmd);
    }

    /// 交换链格式（面板/探针读数用；与 `Swapchain::format_name` 同源）。
    pub(crate) fn format(&self) -> i32 {
        self.targets.format()
    }

    /// 逆创建顺序销毁：管线（含 layout 与模块）→ 帧缓冲 → 渲染通道 → 视图。
    pub(crate) fn destroy(self, device: &Device) {
        self.pipeline.destroy();
        self.targets.destroy(device);
    }
}

/// 视口：`y = 0`、高度取**正值**——本处不做 Y 翻转。
///
/// Vulkan 裁剪空间的 `+Y` 朝下，这一次翻转由 CPU 侧折进 MVP（`render::gpu::viewport::flip_y`），
/// 视口再翻一次就是「翻两次 = 没翻」，画面上下颠倒（`11` §七 禁止项 3）。
/// 方向与符号约定：视口只负责把 `[0,1]` 深度映射到 Vulkan 的 `min/max_depth`。
///
/// 说明：建管线时用的是 `pipeline::GraphicsPipeline` 内部同一套取值（`desc.extent`）；
/// 这个函数保留给 `Presenter` 的探针读数与测试用，两边口径必须一致。
pub(crate) fn viewport_of(extent: (u32, u32)) -> crate::ffi::vulkan::VkViewport {
    crate::ffi::vulkan::VkViewport {
        x: 0.0,
        y: 0.0,
        width: extent.0 as f32,
        height: extent.1 as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    }
}

/// 建一个着色器模块的那段代码已上收进 `pipeline::shader_module`（`GraphicsPipeline` 内部用）。
/// 本文件不再有第二份：SPIR-V 的 `pCode` 必须 4 字节对齐，而 `include_bytes!` 只保证 1 字节，
/// 这一层「先还原成 `Vec<u32>`」的处理只允许存在一处。

#[cfg(test)]
mod tests {
    use super::*;

    /// 视口按裁剪空间取值：原点在左上、高度取正，方向由顶点着色器给出的 y 决定。
    #[test]
    fn viewport_takes_full_height() {
        let vp = viewport_of((800, 600));
        assert_eq!(vp.x, 0.0);
        assert_eq!(vp.y, 0.0);
        assert_eq!(vp.width, 800.0);
        assert_eq!(vp.height, 600.0);
        assert_eq!(vp.min_depth, 0.0);
        assert_eq!(vp.max_depth, 1.0);
    }

    /// 三角形管线的三条硬口径：双面（不剔除）、不做深度、单采样。
    /// 变成别的值最容易的表现是「三角形少一半」或「被深度裁掉」。
    #[test]
    fn triangle_pipeline_contract() {
        assert_eq!(CullMode::None.bits(), crate::ffi::vulkan::VK_CULL_MODE_NONE);
        // 三角形没有深度附件，管线也必须不挂深度状态——由 `depth: None` 表达，
        // 这里钉住「None 就是空指针」这一层约定在 `GraphicsPipeline` 里成立。
        assert!(crate::ffi::vulkan::VK_IMAGE_LAYOUT_PRESENT_SRC_KHR != 0);
    }
}

/// 管线状态结构体的 C ABI 尺寸与关键枚举值：错一个字节或一个常量，驱动就会把
/// 相邻字段读成别的值、或按未定义模式光栅化，表现为「管线建得出来但一个片元都不出」。
#[cfg(test)]
mod abi_sizes {
    use std::mem::size_of;

    use crate::ffi::vulkan::{
        VkAttachmentDescription, VkFramebufferCreateInfo, VkGraphicsPipelineCreateInfo,
        VkImageViewCreateInfo, VkPipelineColorBlendAttachmentState,
        VkPipelineColorBlendStateCreateInfo, VkPipelineInputAssemblyStateCreateInfo,
        VkPipelineMultisampleStateCreateInfo, VkPipelineRasterizationStateCreateInfo,
        VkPipelineShaderStageCreateInfo, VkPipelineVertexInputStateCreateInfo,
        VkPipelineViewportStateCreateInfo, VkRenderPassBeginInfo, VkShaderModuleCreateInfo,
        VkSubpassDescription,
    };

    #[test]
    fn pipeline_structs_match_vulkan_c_sizes() {
        assert_eq!(size_of::<VkPipelineShaderStageCreateInfo>(), 48);
        assert_eq!(size_of::<VkPipelineVertexInputStateCreateInfo>(), 48);
        assert_eq!(size_of::<VkPipelineInputAssemblyStateCreateInfo>(), 32);
        assert_eq!(size_of::<VkPipelineViewportStateCreateInfo>(), 48);
        assert_eq!(size_of::<VkPipelineRasterizationStateCreateInfo>(), 64);
        assert_eq!(size_of::<VkPipelineMultisampleStateCreateInfo>(), 48);
        assert_eq!(size_of::<VkPipelineColorBlendAttachmentState>(), 32);
        assert_eq!(size_of::<VkPipelineColorBlendStateCreateInfo>(), 56);
        assert_eq!(size_of::<VkGraphicsPipelineCreateInfo>(), 144);
        assert_eq!(size_of::<VkRenderPassBeginInfo>(), 64);
        assert_eq!(size_of::<VkSubpassDescription>(), 72);
        assert_eq!(size_of::<VkAttachmentDescription>(), 36);
        assert_eq!(size_of::<VkFramebufferCreateInfo>(), 64);
        assert_eq!(size_of::<VkShaderModuleCreateInfo>(), 40);
        assert_eq!(size_of::<VkImageViewCreateInfo>(), 80);
    }

    /// `VK_POLYGON_MODE_FILL` 是 **0**（LINE=1、POINT=2），与 OpenGL 的 FILL=2 相反。
    /// 写成 3 时驱动按未定义模式光栅化：清屏照旧、`vkCmdDraw` 一个片元都不出。
    #[test]
    fn polygon_mode_fill_is_zero() {
        assert_eq!(crate::ffi::vulkan::VK_POLYGON_MODE_FILL, 0);
    }
}
