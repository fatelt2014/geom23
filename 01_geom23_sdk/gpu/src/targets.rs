// USD 符合性待核：未过契约 §21 三闸
//! 是什么：交换链的「可写目标」一组对象——每张图像一个视图、一个渲染通道、一组帧缓冲。
//! 参数和返回：`Targets::build` 建；`record_begin` / `record_end` 把一段命令包进渲染通道；`destroy` 收。
//! 一般用法：任何要往交换链上画东西的 pass（三角形、场景、叠加层）都持有一份 `Targets`，
//!   自己不重复写视图形状 / 附件描述 / 子通道依赖。
//! 用在案例：无（经 `triangle` / `scene` 间接使用）
//!
//! **为什么抽出来**：视图 + 渲染通道 + 帧缓冲这三样只由「交换链格式/尺寸/图像表」决定，
//! 与画什么无关。先前只在 `TrianglePass` 里写过一份，场景 pass 再抄一份就会出现
//! 「三角形通道改对了、场景通道还是老样子」的漂移——最典型的是最终布局：抄错一版就是
//! 「画面正常但呈现报 OUT_OF_DATE」。这里把 `final_layout` 做成参数，让布局差异显式化。
//!
//! 符号：`final_layout` 渲染通道退出时附件的布局；`image` 交换链图像。

use std::ptr;

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkAttachmentDescription, VkAttachmentReference, VkExtent2D, VkFramebuffer,
    VkFramebufferCreateInfo, VkOffset2D, VkRenderPass, VkRenderPassCreateInfo, VkSubpassDependency,
    VkSubpassDescription, VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, VK_ATTACHMENT_LOAD_OP_CLEAR,
    VK_ATTACHMENT_LOAD_OP_DONT_CARE, VK_ATTACHMENT_STORE_OP_DONT_CARE,
    VK_ATTACHMENT_STORE_OP_STORE,
    VK_IMAGE_LAYOUT_UNDEFINED, VK_PIPELINE_BIND_POINT_GRAPHICS,
    VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_SAMPLE_COUNT_1_BIT,
    VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
    VK_SUBPASS_CONTENTS_INLINE, VK_SUBPASS_EXTERNAL, VK_SUCCESS,
};
use crate::swapchain::Swapchain;
use crate::GpuError;

/// 交换链的一次性写目标组。
pub(crate) struct Targets {
    fns: DeviceFns,
    extent: (u32, u32),
    format: i32,
    final_layout: i32,
    /// 每张交换链图像一个视图。**只管视图**：交换链图像本身归 `Swapchain`，
    /// 所以销毁时只 `view.destroy`，绝不碰 `VkImage`。
    views: Vec<crate::texture::TextureView>,
    render_pass: VkRenderPass,
    framebuffers: Vec<VkFramebuffer>,
    /// 深度附件（`with_depth = true` 时才有）；所有帧缓冲共用同一张。
    depth: Option<crate::depth::DepthTarget>,
}

impl Targets {
    /// 是什么：按交换链图像表建视图、渲染通道（可选深度附件）、每视图一个帧缓冲。
    /// 参数：`device` 逻辑设备；`swapchain` 已建好的交换链；`final_layout` 渲染通道退出时
    ///   附件的布局（上屏给 `PRESENT_SRC_KHR`，要回读给 `TRANSFER_SRC_OPTIMAL`）；
    ///   `with_depth` 是否带一张 `D32_SFLOAT` 深度附件（真场景要，纯三角形冒烟不要）。
    /// 返回：`Ok(Targets)`；失败码原样上报，中途失败时已建的对象全部收回。
    /// 用在哪：`TrianglePass::build`（不要深度）与 `ScenePass::build`（要深度）。
    pub(crate) fn build(
        device: &Device,
        swapchain: &Swapchain,
        final_layout: i32,
        with_depth: bool,
    ) -> Result<Self, GpuError> {
        let fns = *device.fns();
        let raw = device.raw();
        let info = *swapchain.info();
        let extent = info.extent;
        let format = info.format;

        // 0) 深度附件先建：它是渲染通道附件表与帧缓冲的第二项，索引固定为 1。
        let depth = if with_depth {
            Some(crate::depth::DepthTarget::create(device, (extent.0, extent.1))?)
        } else {
            None
        };

        // 1) 每张交换链图像一个视图。建视图的活归 `texture::TextureView`（它只管视图、
        //    不碰 `VkImage`，所以交换链图的寿命仍由 `Swapchain` 独占）。
        let mut views = Vec::with_capacity(swapchain.images().len());
        for image in swapchain.images() {
            let view = match crate::texture::TextureView::create_with_vk_format(
                device,
                *image,
                format,
                crate::ffi::vulkan::VK_IMAGE_ASPECT_COLOR_BIT,
                1,
            ) {
                Ok(view) => view,
                Err(err) => {
                    destroy_views(device, &views);
                    return Err(err);
                }
            };
            views.push(view);
        }

        // 2) 渲染通道：0 = 颜色（进入即清），1 = 深度（可选，进入即清成 0.0 = 反向 Z 的最远）。
        //
        // deepseek发现问题-20161215：问题 1，颜色附件的 `storeOp` 写成 `DONT_CARE`，但 pass 退出后
        // 这张图还要被回读（`copy_image_to_buffer`）并 present，颜色内容按规范未定义，表现为随机
        // 黑帧 / 旧帧 / 花屏；解决方案：颜色改 `STORE`、深度仍 `DONT_CARE`（深度没有回读者），
        // 两张附件描述抽成 `color_attachment` / `depth_attachment` 两个纯函数，并加回归用例
        // `color_attachment_stores_for_readback_and_present`。
        let color_attachment = color_attachment(format, final_layout);
        let depth_attachment = depth_attachment();
        let attachments = [color_attachment, depth_attachment];
        let color_ref = VkAttachmentReference {
            attachment: 0,
            layout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
        };
        let depth_ref = VkAttachmentReference {
            attachment: 1,
            layout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let subpass = VkSubpassDescription {
            flags: 0,
            pipeline_bind_point: VK_PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: ptr::null(),
            color_attachment_count: 1,
            p_color_attachments: &color_ref,
            p_resolve_attachments: ptr::null(),
            p_depth_stencil_attachment: if depth.is_some() {
                &depth_ref
            } else {
                ptr::null()
            },
            preserve_attachment_count: 0,
            p_preserve_attachments: ptr::null(),
        };
        // 依赖：外部 → 子通道。颜色与深度两个阶段都要等，否则深度写入与上一帧的呈现不互斥。
        let mut src_stage = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
        let mut dst_stage = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
        let mut dst_access = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
        if depth.is_some() {
            src_stage |= crate::ffi::vulkan::VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT
                | crate::ffi::vulkan::VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
            dst_stage |= crate::ffi::vulkan::VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT
                | crate::ffi::vulkan::VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
            dst_access |= crate::ffi::vulkan::VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
        }
        let dependency = VkSubpassDependency {
            src_subpass: VK_SUBPASS_EXTERNAL,
            dst_subpass: 0,
            src_stage_mask: src_stage,
            dst_stage_mask: dst_stage,
            src_access_mask: 0,
            dst_access_mask: dst_access,
            dependency_flags: 0,
        };
        let attachment_count = if depth.is_some() { 2 } else { 1 };
        let pass_info = VkRenderPassCreateInfo {
            s_type: VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            attachment_count,
            p_attachments: attachments.as_ptr(),
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 1,
            p_dependencies: &dependency,
        };
        let mut render_pass = VkRenderPass::NULL;
        // SAFETY: 设备有效；`pass_info` 及其指向的三个结构都活到调用结束。
        let code = unsafe { (fns.create_render_pass)(raw, &pass_info, ptr::null(), &mut render_pass) };
        if code != VK_SUCCESS {
            destroy_views(device, &views);
            if let Some(depth) = depth {
                depth.destroy(device);
            }
            return Err(GpuError::Vk(code));
        }

        // 3) 每张视图一个帧缓冲（同一渲染通道；深度视图所有帧缓冲共用）。
        let mut framebuffers = Vec::with_capacity(views.len());
        for view in &views {
            let mut fb_attachments = vec![view.handle()];
            if let Some(depth) = &depth {
                fb_attachments.push(depth.view());
            }
            let fb_info = VkFramebufferCreateInfo {
                s_type: VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                render_pass,
                attachment_count: fb_attachments.len() as u32,
                p_attachments: fb_attachments.as_ptr(),
                width: extent.0,
                height: extent.1,
                layers: 1,
            };
            let mut framebuffer = VkFramebuffer::NULL;
            // SAFETY: 渲染通道/视图有效；`fb_info` 与 `fb_attachments` 指针活到调用结束。
            let code = unsafe { (fns.create_framebuffer)(raw, &fb_info, ptr::null(), &mut framebuffer) };
            if code != VK_SUCCESS {
                unsafe { (fns.destroy_render_pass)(raw, render_pass, ptr::null()) };
                destroy_views(device, &views);
                if let Some(depth) = depth {
                    depth.destroy(device);
                }
                return Err(GpuError::Vk(code));
            }
            framebuffers.push(framebuffer);
        }

        Ok(Self {
            fns,
            extent,
            format,
            final_layout,
            views,
            render_pass,
            framebuffers,
            depth,
        })
    }

    /// 交换链格式（面板/探针读数用）。
    pub(crate) fn format(&self) -> i32 {
        self.format
    }


    /// 渲染通道句柄（建图形管线时要用）。
    pub(crate) fn render_pass(&self) -> VkRenderPass {
        self.render_pass
    }

    /// 渲染通道退出时的附件布局。
    pub(crate) fn final_layout(&self) -> i32 {
        self.final_layout
    }

    /// 本帧的图像下标对应的帧缓冲（越界给 `None`，调用方据此不录任何命令）。
    pub(crate) fn framebuffer(&self, image_index: u32) -> Option<VkFramebuffer> {
        self.framebuffers.get(image_index as usize).copied()
    }

    /// 是什么：开渲染通道（清色；有深度附件时同时清深度为 1.0）。
    /// 参数：`cmd` 命令缓冲（已 `begin`）；`framebuffer` 本帧目标；`clear` 清色（RGBA 0–1）。
    /// 返回：无。
    /// 用在哪：`TrianglePass::record` / `ScenePass::record` 的第一句。
    pub(crate) fn begin(
        &self,
        cmd: &crate::command::CommandBuffer,
        framebuffer: VkFramebuffer,
        clear: [f32; 4],
    ) {
        // 清值表与附件表同序：0 = 颜色，1 = 深度。反向 Z（`11` §四）：`0` = 最远，
        // 配合 `GREATER_OR_EQUAL`——写 `1.0` 会把整张深度图当成"全都最近"，一个片元都过不去。
        let values = [
            crate::ffi::vulkan::VkClearValue { color: clear },
            crate::ffi::vulkan::VkClearValue::depth(0.0),
        ];
        let count = if self.depth.is_some() { 2 } else { 1 };
        let begin = crate::ffi::vulkan::VkRenderPassBeginInfo {
            s_type: crate::ffi::vulkan::VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
            p_next: ptr::null(),
            render_pass: self.render_pass,
            framebuffer,
            render_area: crate::ffi::vulkan::VkRect2D {
                offset: VkOffset2D { x: 0, y: 0 },
                extent: VkExtent2D {
                    width: self.extent.0,
                    height: self.extent.1,
                },
            },
            clear_value_count: count,
            p_clear_values: values.as_ptr(),
        };
        // SAFETY: 命令缓冲在录制中；`begin` / `clear_value` 活到调用结束；
        // 渲染通道与帧缓冲由本结构持有且有效。
        unsafe { (self.fns.cmd_begin_render_pass)(cmd.handle(), &begin, VK_SUBPASS_CONTENTS_INLINE) };
    }

    /// 是什么：关渲染通道。
    /// 参数：`cmd` 命令缓冲。
    /// 返回：无。
    /// 用在哪：同一段录制的最后一句。
    pub(crate) fn end(&self, cmd: &crate::command::CommandBuffer) {
        // SAFETY: 命令缓冲在录制中，且上面刚 `cmd_begin_render_pass`。
        unsafe { (self.fns.cmd_end_render_pass)(cmd.handle()) };
    }


    /// 逆创建顺序销毁：帧缓冲 → 渲染通道 → 深度附件 → 视图。
    pub(crate) fn destroy(self, device: &Device) {
        let raw = device.raw();
        let fns = device.fns();
        for framebuffer in &self.framebuffers {
            // SAFETY: 句柄由 `vkCreateFramebuffer` 产出、本函数只销毁一次。
            unsafe { (fns.destroy_framebuffer)(raw, *framebuffer, ptr::null()) };
        }
        // SAFETY: 同上，`vkCreateRenderPass` 产出。
        unsafe { (fns.destroy_render_pass)(raw, self.render_pass, ptr::null()) };
        if let Some(depth) = self.depth {
            depth.destroy(device);
        }
        destroy_views(device, &self.views);
    }
}

/// deepseek发现问题-20161215：问题 1，颜色附件 `storeOp = DONT_CARE` 却要被回读并 present；
/// 解决方案：颜色 `storeOp = STORE`、进入即清（`CLEAR`），只让深度继续 `DONT_CARE`。
///
/// 为什么必须这么改（台账：`00_必读/09_问题清单` 第 1 条）：
/// 这张图在本渲染通道退出后还有两个读者——`Presenter::draw_scene_capture` 的
/// `copy_image_to_buffer`（逐像素比对 / GLES 档取像素）与 `vkQueuePresentKHR`（上屏）。
/// 写 `DONT_CARE` 时驱动**允许**丢弃 tile 里的颜色内容，规范上退出后的图像内容未定义，
/// 实测就是随机黑帧、上一帧的旧画面或花屏；`VK_SUCCESS` 不会报任何错。
///
/// 代价是每帧多一次 tile 写回（`00_doc/00_必读/03_geom23 USD 规范.md` 记约 555 MiB/s @1080p60），但这是「这张图要被读」
/// 时必须付的钱——省下它的前提是这张图谁都不读，而交换链图像的整个用途就是被读。
fn color_attachment(format: i32, final_layout: i32) -> VkAttachmentDescription {
    VkAttachmentDescription {
        flags: 0,
        format,
        samples: VK_SAMPLE_COUNT_1_BIT,
        load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
        store_op: VK_ATTACHMENT_STORE_OP_STORE,
        stencil_load_op: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        stencil_store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        final_layout,
    }
}

/// 深度附件描述：进入即清成 0.0（反向 Z 的「最远」——**不是** 1.0，见 `begin` 的清值），退出即丢。
///
/// 深度**没有**回读者：本仓库的深度只服务这一次 pass 的深度测试，下一帧照样从 `UNDEFINED`
/// 重新清。所以这里保留 `DONT_CARE`——它与颜色附件的取舍不同，不是「抄漏了」。
fn depth_attachment() -> VkAttachmentDescription {
    VkAttachmentDescription {
        flags: 0,
        format: crate::ffi::vulkan::VK_FORMAT_D32_SFLOAT,
        samples: VK_SAMPLE_COUNT_1_BIT,
        load_op: VK_ATTACHMENT_LOAD_OP_CLEAR,
        store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        stencil_load_op: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        stencil_store_op: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        final_layout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    }
}

fn destroy_views(device: &Device, views: &[crate::texture::TextureView]) {
    // `TextureView` 只管视图本身：交换链图像不归我们，所以这里不会误伤 `VkImage`。
    for view in views {
        view.destroy_in_place(device);
    }
}

#[cfg(test)]
mod tests {
    use crate::ffi::vulkan::{
        VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        VK_ATTACHMENT_STORE_OP_DONT_CARE, VK_ATTACHMENT_STORE_OP_STORE, VK_FORMAT_B8G8R8A8_UNORM,
        VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
    };

    /// deepseek发现问题-20161215：问题 1，颜色附件退回 `DONT_CARE` 时回读/上屏会读到未定义像素；
    /// 解决方案：不加设备也能测——断言附件描述里颜色是 `STORE`、深度是 `DONT_CARE`。
    /// 这条不建设备——附件描述是纯数据，改了就会被这条测出来（不需要本机有 Vulkan 驱动）。
    #[test]
    fn color_attachment_stores_for_readback_and_present() {
        for final_layout in [
            VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
            VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        ] {
            let color = super::color_attachment(VK_FORMAT_B8G8R8A8_UNORM, final_layout);
            assert_eq!(
                color.store_op, VK_ATTACHMENT_STORE_OP_STORE,
                "颜色附件写 DONT_CARE 时 pass 退出后的像素内容未定义：回读会花屏、上屏会黑帧"
            );
            assert_eq!(color.load_op, VK_ATTACHMENT_LOAD_OP_CLEAR, "颜色进入即清");
            assert_eq!(color.final_layout, final_layout, "退出布局由调用方给（上屏 / 回读）");
        }
        // 深度保持“不写回”：它没有读者，下一帧照样从 UNDEFINED 重清。
        let depth = super::depth_attachment();
        assert_eq!(depth.store_op, VK_ATTACHMENT_STORE_OP_DONT_CARE);
        assert_eq!(depth.stencil_load_op, VK_ATTACHMENT_LOAD_OP_DONT_CARE);
    }
}


