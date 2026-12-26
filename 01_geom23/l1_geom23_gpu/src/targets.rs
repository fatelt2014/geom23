// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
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

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, VK_ATTACHMENT_LOAD_OP_CLEAR, VK_ATTACHMENT_LOAD_OP_DONT_CARE,
  VK_ATTACHMENT_STORE_OP_DONT_CARE, VK_ATTACHMENT_STORE_OP_STORE, VK_IMAGE_LAYOUT_UNDEFINED,
  VK_PIPELINE_BIND_POINT_GRAPHICS, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_SAMPLE_COUNT_1_BIT,
  VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO, VK_SUBPASS_CONTENTS_INLINE,
  VK_SUBPASS_EXTERNAL, VK_SUCCESS, VkAttachmentDescription, VkAttachmentReference, VkDevice, VkExtent2D, VkFramebuffer,
  VkFramebufferCreateInfo, VkOffset2D, VkRenderPass, VkRenderPassCreateInfo, VkSubpassDependency, VkSubpassDescription,
};
use crate::swapchain::Swapchain;

/// 交换链的一次性写目标组。
///
/// 帧槽分组：带深度的场景 pass 为每个在飞帧槽各建一张深度图与一组帧缓冲
/// （`framebuffers[slot][image]`），这样两帧同时在 GPU 上时不会抢同一张深度；
/// 无深度的 pass（三角形）没有随帧变化的附件，只建一组（`framebuffers[0]`），
/// 颜色帧缓冲本就按交换链图像分，acquire 保证同一图像不会被两帧同时用。
// 临时：无规范依据，本处自定 —— 深度按帧槽复制是 Vulkan 多帧在飞的通用组织，
// 00_doc 未规定；槽数只认 `sync::MAX_FRAMES_IN_FLIGHT`。
pub(crate) struct Targets {
  fns: DeviceFns,
  extent: (u32, u32),
  format: i32,
  finalLayout: i32,
  /// 每张交换链图像一个视图。**只管视图**：交换链图像本身归 `Swapchain`，
  /// 所以销毁时只 `view.destroy`，绝不碰 `VkImage`。
  views: Vec<crate::texture::TextureView>,
  renderPass: VkRenderPass,
  /// 帧缓冲按「深度组 × 交换链图像」两级存：`framebuffers[group][image_index]`。
  /// 有深度时 `group` 就是帧槽；无深度时只有 `group = 0`。
  framebuffers: Vec<Vec<VkFramebuffer>>,
  /// 每个帧槽一张深度附件（`with_depth = true` 时才有）；无深度时为空。
  depths: Vec<crate::depth::DepthTarget>,
}

impl Targets {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&Swapchain，swapchain：借用）；（i32，finalLayout：整数）；（bool，withDepth：布尔）；（usize，frameCount：整数）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`targets::build(device, swapchain, finalLayout, withDepth, frameCount)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn build( device: &Device, swapchain: &Swapchain, finalLayout: i32, withDepth: bool, frameCount: usize, ) -> Result<Self, GpuError> {
    let fns = *device.fns();
    let raw = device.raw();
    let info = *swapchain.info();
    let extent = info.extent;
    let format = info.format;

    // 0) 深度附件先建：它是渲染通道附件表与帧缓冲的第二项，索引固定为 1。
    // 带深度时每个帧槽一张（两帧在飞不能共用同一张深度）；无深度时为空。
    // 临时：无规范依据，本处自定 —— 无深度 pass 没有随帧变化的附件，颜色帧缓冲按交换链
    // 图像分、acquire 保证同图不被两帧并发，故只建一组（这里的 1 是「无深度附件」的结构组数，
    // 不是帧并发数；帧槽数仍只认 `frame_count`/`MAX_FRAMES_IN_FLIGHT`）。
    let depthGroups = if withDepth { frameCount } else { 1 };
    let mut depths: Vec<crate::depth::DepthTarget> = Vec::with_capacity(depthGroups);
    for _ in 0..depthGroups {
      match crate::depth::DepthTarget::create(device, (extent.0, extent.1)) {
        Ok(depth) => depths.push(depth),
        Err(err) => {
          for depth in depths {
            depth.destroy(device);
          }
          return Err(err);
        }
      }
    }
    let hasDepth = !depths.is_empty();

    // 1) 每张交换链图像一个视图。建视图的活归 `texture::TextureView`（它只管视图、
    //    不碰 `VkImage`，所以交换链图的寿命仍由 `Swapchain` 独占）。
    let mut views = Vec::with_capacity(swapchain.images().len());
    for image in swapchain.images() {
      let view = match crate::texture::TextureView::createWithVkFormat(
        device,
        *image,
        format,
        crate::ffi::vulkan::VK_IMAGE_ASPECT_COLOR_BIT,
        1,
      ) {
        Ok(view) => view,
        Err(err) => {
          destroyViews(device, &views);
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
    let colorAttachment = colorAttachment(format, finalLayout);
    let depthAttachment = depthAttachment();
    let attachments = [colorAttachment, depthAttachment];
    let colorRef = VkAttachmentReference {
      attachment: 0,
      layout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
    };
    let depthRef = VkAttachmentReference {
      attachment: 1,
      layout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    };
    let subpass = VkSubpassDescription {
      flags: 0,
      pipelineBindPoint: VK_PIPELINE_BIND_POINT_GRAPHICS,
      inputAttachmentCount: 0,
      pInputAttachments: ptr::null(),
      colorAttachmentCount: 1,
      pColorAttachments: &colorRef,
      pResolveAttachments: ptr::null(),
      pDepthStencilAttachment: if hasDepth { &depthRef } else { ptr::null() },
      preserveAttachmentCount: 0,
      pPreserveAttachments: ptr::null(),
    };
    // 依赖：外部 → 子通道。颜色与深度两个阶段都要等，否则深度写入与上一帧的呈现不互斥。
    let mut srcStage = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
    let mut dstStage = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
    let mut dstAccess = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
    if hasDepth {
      srcStage |= crate::ffi::vulkan::VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT
        | crate::ffi::vulkan::VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
      dstStage |= crate::ffi::vulkan::VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT
        | crate::ffi::vulkan::VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
      dstAccess |= crate::ffi::vulkan::VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
    }
    let dependency = VkSubpassDependency {
      srcSubpass: VK_SUBPASS_EXTERNAL,
      dstSubpass: 0,
      srcStageMask: srcStage,
      dstStageMask: dstStage,
      srcAccessMask: 0,
      dstAccessMask: dstAccess,
      dependencyFlags: 0,
    };
    let attachmentCount = if hasDepth { 2 } else { 1 };
    let passInfo = VkRenderPassCreateInfo {
      sType: VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      attachmentCount,
      pAttachments: attachments.as_ptr(),
      subpassCount: 1,
      pSubpasses: &subpass,
      dependencyCount: 1,
      pDependencies: &dependency,
    };
    let mut renderPass = VkRenderPass::NULL;
    // SAFETY: 设备有效；`pass_info` 及其指向的三个结构都活到调用结束。
    let code = unsafe { (fns.createRenderPass)(raw, &passInfo, ptr::null(), &mut renderPass) };
    if code != VK_SUCCESS {
      destroyViews(device, &views);
      destroyDepths(device, depths);
      return Err(GpuError::Vk(code));
    }

    // 3) 每个深度组（= 帧槽）× 每张交换链图像一个帧缓冲；同一组内的帧缓冲共用该组深度。
    let mut framebuffers: Vec<Vec<VkFramebuffer>> = Vec::with_capacity(depthGroups);
    for group in 0..depthGroups {
      let depthView = depths.get(group).map(|depth| depth.view());
      let mut groupFbs = Vec::with_capacity(views.len());
      for view in &views {
        let mut fbAttachments = vec![view.handle()];
        if let Some(depthView) = depthView {
          fbAttachments.push(depthView);
        }
        let fbInfo = VkFramebufferCreateInfo {
          sType: VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
          pNext: ptr::null(),
          flags: 0,
          renderPass,
          attachmentCount: fbAttachments.len() as u32,
          pAttachments: fbAttachments.as_ptr(),
          width: extent.0,
          height: extent.1,
          layers: 1,
        };
        let mut framebuffer = VkFramebuffer::NULL;
        // SAFETY: 渲染通道/视图/深度有效；`fb_info` 与 `fb_attachments` 指针活到调用结束。
        let code = unsafe { (fns.createFramebuffer)(raw, &fbInfo, ptr::null(), &mut framebuffer) };
        if code != VK_SUCCESS {
          destroyFramebuffers(&fns, raw, &framebuffers);
          unsafe { (fns.destroyRenderPass)(raw, renderPass, ptr::null()) };
          destroyViews(device, &views);
          destroyDepths(device, depths);
          return Err(GpuError::Vk(code));
        }
        groupFbs.push(framebuffer);
      }
      framebuffers.push(groupFbs);
    }

    Ok(Self {
      fns,
      extent,
      format,
      finalLayout,
      views,
      renderPass,
      framebuffers,
      depths,
    })
  }

  // - 作用：交换链格式
  // - 参数：（&self，self：借用）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`targets::format(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn format(&self) -> i32 {
    self.format
  }

  // - 作用：渲染通道句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkRenderPass，值结果）
  // - 常见使用方法：`targets::renderPass(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn renderPass(&self) -> VkRenderPass {
    self.renderPass
  }

  // - 作用：渲染通道退出时的附件
  // - 参数：（&self，self：借用）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`targets::finalLayout(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn finalLayout(&self) -> i32 {
    self.finalLayout
  }

  // - 作用：某帧槽
  // - 参数：（&self，self：借用）；（usize，group：整数）；（u32，imageIndex：整数）
  // - 返回：（Option<VkFramebuffer>，可选值结果）
  // - 常见使用方法：`targets::framebuffer(self, group, imageIndex)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn framebuffer(&self, group: usize, imageIndex: u32) -> Option<VkFramebuffer> {
    self.framebuffers.get(group)?.get(imageIndex as usize).copied()
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&crate::command::CommandBuffer，cmd：借用）；（VkFramebuffer，framebuffer：值）；（[f32; 4]，clear：定长数组）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`targets::begin(self, cmd, framebuffer, clear)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn begin(&self, cmd: &crate::command::CommandBuffer, framebuffer: VkFramebuffer, clear: [f32; 4]) {
    // 清值表与附件表同序：0 = 颜色，1 = 深度。反向 Z（`11` §四）：`0` = 最远，
    // 配合 `GREATER_OR_EQUAL`——写 `1.0` 会把整张深度图当成"全都最近"，一个片元都过不去。
    let values = [
      crate::ffi::vulkan::VkClearValue { color: clear },
      crate::ffi::vulkan::VkClearValue::depth(0.0),
    ];
    let count = if self.depths.is_empty() { 1 } else { 2 };
    let begin = crate::ffi::vulkan::VkRenderPassBeginInfo {
      sType: crate::ffi::vulkan::VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
      pNext: ptr::null(),
      renderPass: self.renderPass,
      framebuffer,
      renderArea: crate::ffi::vulkan::VkRect2D {
        offset: VkOffset2D { x: 0, y: 0 },
        extent: VkExtent2D {
          width: self.extent.0,
          height: self.extent.1,
        },
      },
      clearValueCount: count,
      pClearValues: values.as_ptr(),
    };
    // SAFETY: 命令缓冲在录制中；`begin` / `clear_value` 活到调用结束；
    // 渲染通道与帧缓冲由本结构持有且有效。
    unsafe { (self.fns.cmdBeginRenderPass)(cmd.handle(), &begin, VK_SUBPASS_CONTENTS_INLINE) };
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&crate::command::CommandBuffer，cmd：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`targets::end(self, cmd)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn end(&self, cmd: &crate::command::CommandBuffer) {
    // SAFETY: 命令缓冲在录制中，且上面刚 `cmd_begin_render_pass`。
    unsafe { (self.fns.cmdEndRenderPass)(cmd.handle()) };
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`targets::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroy(self, device: &Device) {
    let raw = device.raw();
    let fns = device.fns();
    destroyFramebuffers(fns, raw, &self.framebuffers);
    // SAFETY: 同上，`vkCreateRenderPass` 产出。
    unsafe { (fns.destroyRenderPass)(raw, self.renderPass, ptr::null()) };
    destroyDepths(device, self.depths);
    destroyViews(device, &self.views);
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
/// 代价是每帧多一次 tile 写回（`00_doc/00_必读/03_数据模型.md` 记约 555 MiB/s @1080p60），但这是「这张图要被读」
/// 时必须付的钱——省下它的前提是这张图谁都不读，而交换链图像的整个用途就是被读。
fn colorAttachment(format: i32, finalLayout: i32) -> VkAttachmentDescription {
  VkAttachmentDescription {
    flags: 0,
    format,
    samples: VK_SAMPLE_COUNT_1_BIT,
    loadOp: VK_ATTACHMENT_LOAD_OP_CLEAR,
    storeOp: VK_ATTACHMENT_STORE_OP_STORE,
    stencilLoadOp: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
    stencilStoreOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
    initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
    finalLayout,
  }
}

/// 深度附件描述：进入即清成 0.0（反向 Z 的「最远」——**不是** 1.0，见 `begin` 的清值），退出即丢。
///
/// 深度**没有**回读者：本仓库的深度只服务这一次 pass 的深度测试，下一帧照样从 `UNDEFINED`
/// 重新清。所以这里保留 `DONT_CARE`——它与颜色附件的取舍不同，不是「抄漏了」。
fn depthAttachment() -> VkAttachmentDescription {
  VkAttachmentDescription {
    flags: 0,
    format: crate::ffi::vulkan::VK_FORMAT_D32_SFLOAT,
    samples: VK_SAMPLE_COUNT_1_BIT,
    loadOp: VK_ATTACHMENT_LOAD_OP_CLEAR,
    storeOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
    stencilLoadOp: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
    stencilStoreOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
    initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
    finalLayout: crate::ffi::vulkan::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
  }
}

fn destroyViews(device: &Device, views: &[crate::texture::TextureView]) {
  // `TextureView` 只管视图本身：交换链图像不归我们，所以这里不会误伤 `VkImage`。
  for view in views {
    view.destroyInPlace(device);
  }
}

/// 销毁两级帧缓冲（建链中途失败与正常销毁共用）。
fn destroyFramebuffers(fns: &DeviceFns, raw: VkDevice, framebuffers: &[Vec<VkFramebuffer>]) {
  for group in framebuffers {
    for framebuffer in group {
      // SAFETY: 句柄由 `vkCreateFramebuffer` 产出、本函数只销毁一次。
      unsafe { (fns.destroyFramebuffer)(raw, *framebuffer, ptr::null()) };
    }
  }
}

/// 销毁一组深度附件。
fn destroyDepths(device: &Device, depths: Vec<crate::depth::DepthTarget>) {
  for depth in depths {
    depth.destroy(device);
  }
}

#[cfg(test)]
#[path = "../tests_src/targets__tests.rs"]
mod tests;
