// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：一个三角形的完整 GPU 对象集（视图、通道、帧缓冲、管线）。
//! 参数和返回：构造与逐帧绘制两个入口。
//! 一般用法：用作最小可跑样例，验证整条 GPU 链路。
//! 用在案例：暂无（由 tools/gpu_probe 驱动）
//!
//! # 本文件已经只剩「组合」
//! 「两份模块 + 管线布局 + 14 个状态结构体 + 一次 `vkCreateGraphicsPipelines`」
//! 那 200 行样板已上收进 `pipeline::GraphicsPipeline`；这里只声明**这条管线自己的差异**：
//! 空顶点表（三个顶点全在着色器里生成）、不剔除、不做深度、不混合。

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{DeviceFns, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
use crate::pipeline::{CullMode, GraphicsPipeline, GraphicsPipelineDesc, PipelineCache};
use crate::shader::{TRIANGLE_FRAGMENT_SPV, TRIANGLE_VERTEX_SPV};
use crate::swapchain::Swapchain;
use crate::targets::Targets;

/// 一个三角形的整组 GPU 对象。
pub(crate) struct TrianglePass {
  fns: DeviceFns,
  /// 视图 + 渲染通道 + 帧缓冲（与场景 pass 共用的那层，见 [`crate::targets`]）。
  targets: Targets,
  /// 管线（连带 layout 与两份着色器模块，一起持有、一起回收）。
  pipeline: GraphicsPipeline,
}

impl TrianglePass {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&Swapchain，swapchain：借用）；（&PipelineCache，cache：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`triangle::build(device, swapchain, cache)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn build(device: &Device, swapchain: &Swapchain, cache: &PipelineCache) -> Result<Self, GpuError> {
    let extent = swapchain.info().extent;

    // 1) 视图 / 渲染通道 / 帧缓冲：这一组只由交换链决定，退出布局是上屏。
    // 三角形无深度附件，`Targets` 只建一组帧缓冲（帧槽数仍按统一常量传入）。
    let targets = Targets::build(
      device,
      swapchain,
      VK_IMAGE_LAYOUT_PRESENT_SRC_KHR,
      false,
      crate::sync::MAX_FRAMES_IN_FLIGHT as usize,
    )?;

    // 2) 图形管线：顶点全在着色器里生成，所以两张顶点表都空。
    let desc = GraphicsPipelineDesc {
      vertexSpv: TRIANGLE_VERTEX_SPV,
      fragmentSpv: TRIANGLE_FRAGMENT_SPV,
      bindings: &[],
      attributes: &[],
      topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
      extent,
      // 三角形是双面的：剔任何一面都会「少一半」。
      cull: CullMode::None,
      depth: None,
      blend: false,
      blendPremul: false,
      colorAttachments: 1,
      samples: 1,
      pushConstants: &[],
      setLayouts: &[],
      pipeline_cache: Some(cache),
      renderPass: targets.renderPass(),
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

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&crate::command::CommandBuffer，cmd：借用）；（u32，imageIndex：整数）；（[f32; 4]，clear：定长数组）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`triangle::record(self, cmd, imageIndex, clear)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn record(&self, cmd: &crate::command::CommandBuffer, imageIndex: u32, clear: [f32; 4]) {
    let Some(framebuffer) = self.targets.framebuffer(0, imageIndex) else {
      // 下标越界只可能发生在 acquire 与我们自己的表不一致时；到此为止不录任何命令。
      return;
    };
    self.targets.begin(cmd, framebuffer, clear);
    // SAFETY: 命令缓冲在录制中、正处于上面开的渲染通道内；管线由本结构持有且有效。
    unsafe {
      (self.fns.cmdBindPipeline)(cmd.handle(), GraphicsPipeline::bindPoint(), self.pipeline.handle());
      (self.fns.cmdDraw)(cmd.handle(), 3, 1, 0, 0);
    }
    self.targets.end(cmd);
  }

  // - 作用：交换链格式
  // - 参数：（&self，self：借用）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`triangle::format(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn format(&self) -> i32 {
    self.targets.format()
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`triangle::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroy(self, device: &Device) {
    self.pipeline.destroy();
    self.targets.destroy(device);
  }
}

// - 作用：视口
// - 参数：（(u32, u32)，extent：值）
// - 返回：（crate::ffi::vulkan::VkViewport，值结果）
// - 常见使用方法：`triangle::viewportOf(extent)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub(crate) fn viewportOf(extent: (u32, u32)) -> crate::ffi::vulkan::VkViewport {
  crate::ffi::vulkan::VkViewport {
    x: 0.0,
    y: 0.0,
    width: extent.0 as f32,
    height: extent.1 as f32,
    minDepth: 0.0,
    max_depth: 1.0,
  }
}

/// 建一个着色器模块的那段代码已上收进 `pipeline::shader_module`（`GraphicsPipeline` 内部用）。
/// 本文件不再有第二份：SPIR-V 的 `pCode` 必须 4 字节对齐，而 `include_bytes!` 只保证 1 字节，
/// 这一层「先还原成 `Vec<u32>`」的处理只允许存在一处。

#[cfg(test)]
#[path = "../tests_src/triangle__tests.rs"]
mod tests;

/// 管线状态结构体的 C ABI 尺寸与关键枚举值：错一个字节或一个常量，驱动就会把
/// 相邻字段读成别的值、或按未定义模式光栅化，表现为「管线建得出来但一个片元都不出」。
#[cfg(test)]
#[path = "../tests_src/triangle__abi_sizes.rs"]
mod abi_sizes;
