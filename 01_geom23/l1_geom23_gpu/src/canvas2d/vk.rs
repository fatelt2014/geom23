// 代码风格鸿蒙化
// 三维/USD 未涉及：二维离屏画布（Vulkan 档）
//! 是什么：Vulkan 档的二维离屏画布——把三角形列表画进 4× MSAA 的 `RGBA8` 离屏目标，解析到
//!   单采样 `RGBA8` 图后整幅读回 CPU（`out` 为紧排 RGBA8、首行在上、线性预乘色）。
//!   只做三件事：清屏（清色 = 线性预乘 RGBA）、画顶点色三角形（`SRC_ALPHA/ONE_MINUS_SRC_ALPHA`）、
//!   回读。路径三角化、sRGB/BGRA 编码、缓存与增量读回都在上层（`renderer_2d`）做。
//! 为什么离线：二维画布的结果由 CPU 侧 GDI 贴到窗口并叠面板；GPU 只承担「填充 + 抗锯齿 + 混合」
//!   这段逐像素工作量，不碰窗口表面（不需要交换链，窗口缩放/遮挡也不影响它）。
//! 怎么建/怎么用：`VkCanvas::open(width, height)` → `render(clear, verts, &mut out)` → `Drop` 即释放。
//! 着色器：`shader/canvas2d.vert.spv` / `canvas2d.frag.spv`（生成器 `gen_canvas2d.py`）。

use std::ptr;

use super::Region;
use crate::buffer::{Buffer, BufferDesc, BufferUsage, MemoryUsage};
use crate::command::{CommandBuffer, CommandPool};
use crate::device::Device;
use crate::ffi::vulkan::*;
use crate::headless::Headless;
use crate::pipeline::{CullMode, GraphicsPipeline, GraphicsPipelineDesc, VertexInputAttribute, VertexBinding};
use crate::sync::Fence;
use crate::texture::{Format, Texture, TextureDesc, TextureUsage, TextureView};

/// 每个顶点的字节数：`[f32;2]` 位置（NDC）+ `[f32;4]` 颜色 = 24 字节。
const STRIDE: u32 = 24;
/// 至少按这么多顶点一次性建顶点缓冲（64 KiB），小场景不必每帧重配。
const MIN_VBUF_VERTS: usize = 4096;
/// MSAA 采样数：4×（纹理与渲染通道附件一致）。
const SAMPLES: u32 = 4;

/// 是什么：一块带 4× MSAA 的 Vulkan 离屏二维画布（无窗口，靠 `Headless` 建图形设备）。
pub struct VkCanvas {
  headless: Option<Headless>,
  msaa: Option<Texture>,
  msaaView: Option<TextureView>,
  resolve: Option<Texture>,
  resolveView: Option<TextureView>,
  renderPass: VkRenderPass,
  framebuffer: VkFramebuffer,
  pipeline: Option<GraphicsPipeline>,
  vbuf: Option<Buffer>,
  vbufCap: usize,
  rbuf: Option<Buffer>,
  pool: Option<CommandPool>,
  cmd: Option<CommandBuffer>,
  fence: Option<Fence>,
  /// 已提交但还没回读的区域（异步流水：帧 N 提交，帧 N+1 开头再等围栏 / 读回）。
  pending: Option<Region>,
  width: u32,
  height: u32,
  adapter: String,
  /// 首帧是否已画过：首帧前解析图是 UNDEFINED，要先屏障到 TRANSFER_SRC_OPTIMAL（之后每帧内容续存，
  /// 只重绘/解析/回读脏区域）。
  started: bool,
  profFrames: u64,
  profUploadNs: u64,
  profRecordNs: u64,
  profSubmitNs: u64,
  profWaitNs: u64,
  profReadNs: u64,
}

fn gpuErr(context: &str, e: crate::GpuError) -> String {
  format!("{context}: {e:?}")
}

impl VkCanvas {
  // - 作用：是什么
  // - 参数：（u32，width：整数）；（u32，height：整数）
  // - 返回：（Result<Self, String>，结果结果）
  // - 常见使用方法：`vk::open(width, height)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn open(width: u32, height: u32) -> Result<Self, String> {
    if width == 0 || height == 0 {
      return Err("Vulkan 二维画布尺寸为 0".into());
    }
    let headless = Headless::open("geom23-canvas2d").map_err(|e| gpuErr("Headless::open", e))?;
    let adapter = headless.adapterName().to_string();
    let mut canvas = Self {
      headless: Some(headless),
      msaa: None,
      msaaView: None,
      resolve: None,
      resolveView: None,
      renderPass: VkRenderPass::NULL,
      framebuffer: VkFramebuffer::NULL,
      pipeline: None,
      vbuf: None,
      vbufCap: 0,
      rbuf: None,
      pool: None,
      cmd: None,
      fence: None,
      pending: None,
      width,
      height,
      adapter,
      started: false,
      profFrames: 0,
      profUploadNs: 0,
      profRecordNs: 0,
      profSubmitNs: 0,
      profWaitNs: 0,
      profReadNs: 0,
    };
    if let Err(err) = canvas.init() {
      canvas.release();
      return Err(err);
    }
    Ok(canvas)
  }

  fn init(&mut self) -> Result<(), String> {
    let headless = self.headless.as_ref().expect("headless");
    let device = headless.device();
    let raw = device.raw();
    let fns = *device.fns();
    let fmt = Format::Rgba8Unorm;
    let vkFmt = fmt.vkFormat();
    let aspect = fmt.vkAspect();

    // 1) MSAA 颜色附件（4×）与解析目标（单采样、回读源）。
    let mut msaaDesc = TextureDesc::new2d(self.width, self.height, fmt, TextureUsage::RENDER_TARGET);
    msaaDesc.samples = SAMPLES;
    msaaDesc.label = Some("canvas2d.msaa");
    let msaa = Texture::new(device, msaaDesc).map_err(|e| gpuErr("MSAA 纹理", e))?;
    let msaaView = msaa.view(device, aspect, 1).map_err(|e| gpuErr("MSAA 视图", e))?;
    self.msaa = Some(msaa);
    self.msaaView = Some(msaaView);

    let resolveDesc = TextureDesc::new2d(
      self.width,
      self.height,
      fmt,
      TextureUsage::RENDER_TARGET.union(TextureUsage::TRANSFER_SRC),
    )
    .withLabel("canvas2d.resolve");
    let resolve = Texture::new(device, resolveDesc).map_err(|e| gpuErr("解析纹理", e))?;
    let resolveView = resolve.view(device, aspect, 1).map_err(|e| gpuErr("解析视图", e))?;
    self.resolve = Some(resolve);
    self.resolveView = Some(resolveView);

    // 2) 渲染通道：0 = MSAA 颜色（清 + 不保留），1 = 解析目标（清值忽略、写回、退出转 TRANSFER_SRC）。
    let attachments = [
      VkAttachmentDescription {
        flags: 0,
        format: vkFmt,
        samples: SAMPLES,
        loadOp: VK_ATTACHMENT_LOAD_OP_CLEAR,
        storeOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        stencilLoadOp: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        stencilStoreOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
        finalLayout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
      },
      VkAttachmentDescription {
        flags: 0,
        format: vkFmt,
        samples: VK_SAMPLE_COUNT_1_BIT,
        loadOp: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        storeOp: VK_ATTACHMENT_STORE_OP_STORE,
        stencilLoadOp: VK_ATTACHMENT_LOAD_OP_DONT_CARE,
        stencilStoreOp: VK_ATTACHMENT_STORE_OP_DONT_CARE,
        // 解析图跨帧续存（区域外像素沿用上一帧）：进入布局 = 上一帧退出布局 TRANSFER_SRC_OPTIMAL。
        initialLayout: VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        finalLayout: VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
      },
    ];
    let colorRef = VkAttachmentReference {
      attachment: 0,
      layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
    };
    let resolveRef = VkAttachmentReference {
      attachment: 1,
      layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
    };
    let subpass = VkSubpassDescription {
      flags: 0,
      pipelineBindPoint: VK_PIPELINE_BIND_POINT_GRAPHICS,
      inputAttachmentCount: 0,
      pInputAttachments: ptr::null(),
      colorAttachmentCount: 1,
      pColorAttachments: &colorRef,
      pResolveAttachments: &resolveRef,
      pDepthStencilAttachment: ptr::null(),
      preserveAttachmentCount: 0,
      pPreserveAttachments: ptr::null(),
    };
    let dependency = VkSubpassDependency {
      srcSubpass: VK_SUBPASS_EXTERNAL,
      dstSubpass: 0,
      // 等上一帧对解析图的读回（TRANSFER）与呈现类访问完成，再进本帧颜色输出。
      srcStageMask: VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_TRANSFER_BIT,
      dstStageMask: VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
      srcAccessMask: VK_ACCESS_TRANSFER_READ_BIT,
      dstAccessMask: VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
      dependencyFlags: 0,
    };
    let passInfo = VkRenderPassCreateInfo {
      sType: VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      attachmentCount: attachments.len() as u32,
      pAttachments: attachments.as_ptr(),
      subpassCount: 1,
      pSubpasses: &subpass,
      dependencyCount: 1,
      pDependencies: &dependency,
    };
    let mut renderPass = VkRenderPass::NULL;
    // SAFETY: 设备有效；`pass_info` 及指向的栈上结构都活到调用结束。
    let code = unsafe { (fns.createRenderPass)(raw, &passInfo, ptr::null(), &mut renderPass) };
    if code != VK_SUCCESS {
      return Err(gpuErr("vkCreateRenderPass", crate::GpuError::Vk(code)));
    }
    self.renderPass = renderPass;

    // 3) 帧缓冲：两个附件（MSAA 视图 + 解析视图）。
    let fbAttachments = [
      self.msaaView.as_ref().expect("msaa view").handle(),
      self.resolveView.as_ref().expect("resolve view").handle(),
    ];
    let fbInfo = VkFramebufferCreateInfo {
      sType: VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      renderPass,
      attachmentCount: fbAttachments.len() as u32,
      pAttachments: fbAttachments.as_ptr(),
      width: self.width,
      height: self.height,
      layers: 1,
    };
    let mut framebuffer = VkFramebuffer::NULL;
    // SAFETY: 渲染通道与视图有效；`fb_info`/`fb_attachments` 活到调用结束。
    let code = unsafe { (fns.createFramebuffer)(raw, &fbInfo, ptr::null(), &mut framebuffer) };
    if code != VK_SUCCESS {
      return Err(gpuErr("vkCreateFramebuffer", crate::GpuError::Vk(code)));
    }
    self.framebuffer = framebuffer;

    // 4) 图形管线：pos(2f) + col(4f)，三角表，无剔除，无深度，标准 alpha 混合，4× 采样。
    let bindings = [VertexBinding {
      binding: 0,
      stride: STRIDE,
      perInstance: false,
    }];
    let attributes = [
      VertexInputAttribute {
        location: 0,
        binding: 0,
        format: VK_FORMAT_R32G32_SFLOAT,
        offset: 0,
      },
      VertexInputAttribute {
        location: 1,
        binding: 0,
        format: VK_FORMAT_R32G32B32A32_SFLOAT,
        offset: 8,
      },
    ];
    let desc = GraphicsPipelineDesc {
      vertexSpv: crate::shader::CANVAS2D_VERTEX_SPV,
      fragmentSpv: crate::shader::CANVAS2D_FRAGMENT_SPV,
      bindings: &bindings,
      attributes: &attributes,
      topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
      extent: (self.width, self.height),
      cull: CullMode::None,
      depth: None,
      // 预乘源色混合（ONE / ONE_MINUS_SRC_ALPHA）：片元吐线性预乘色，目标存线性预乘结果。
      blend: false,
      blendPremul: true,
      colorAttachments: 1,
      samples: SAMPLES,
      pushConstants: &[],
      setLayouts: &[],
      pipeline_cache: None,
      renderPass,
      subpass: 0,
    };
    let pipeline = GraphicsPipeline::create(device, &desc).map_err(|e| gpuErr("二维管线", e))?;
    self.pipeline = Some(pipeline);

    // 5) 顶点缓冲（按需增长）+ 回读缓冲 + 命令池/命令缓冲/围栏。
    self.vbuf = Some(self.makeVbuf(device, MIN_VBUF_VERTS)?);
    self.vbufCap = MIN_VBUF_VERTS;
    let rbuf = Buffer::create(
      device,
      BufferDesc::new(
        (self.width as u64) * (self.height as u64) * 4,
        BufferUsage::TRANSFER_DST,
        MemoryUsage::GpuToCpu,
      )
      .withLabel("canvas2d.readback"),
    )
    .map_err(|e| gpuErr("回读缓冲", e))?;
    self.rbuf = Some(rbuf);
    let pool = CommandPool::create(device).map_err(|e| gpuErr("命令池", e))?;
    let cmd = pool.allocate(device).map_err(|e| gpuErr("命令缓冲", e))?;
    self.pool = Some(pool);
    self.cmd = Some(cmd);
    let fence = Fence::create(device, true).map_err(|e| gpuErr("围栏", e))?;
    self.fence = Some(fence);

    if std::env::var_os("GEOM23_2D_PROFILE").is_some() {
      for (name, buf) in [("vbuf", self.vbuf.as_ref()), ("rbuf", self.rbuf.as_ref())] {
        if let Some(buf) = buf {
          eprintln!(
            "[vk-mem] {name}: type={} flags=0x{:x} coherent={} mapped={} bytes={} usage={:?}",
            buf.memoryTypeIndex(),
            buf.memoryPropertyFlags(),
            buf.isHostCoherent(),
            buf.isMapped(),
            buf.size(),
            buf.memoryUsage()
          );
        }
      }
    }
    Ok(())
  }

  fn makeVbuf(&self, device: &Device, verts: usize) -> Result<Buffer, String> {
    Buffer::create(
      device,
      BufferDesc::new(
        (verts as u64) * (STRIDE as u64),
        BufferUsage::VERTEX,
        MemoryUsage::CpuToGpu,
      )
      .withLabel("canvas2d.vbuf"),
    )
    .map_err(|e| gpuErr("顶点缓冲", e))
  }

  /// 只提交一帧（上传顶点 + 录制 + `vkQueueSubmit`），**不等围栏、不回读**：
  /// 下一次帧开头调 [`Self::collect`] 再等围栏并取回像素，于是 GPU 在帧间空闲期跑完，
  /// 帧内的围栏等待消失（返回的是上一帧像素，动画滞后 1 帧）。
  pub fn submit(&mut self, clear: [f32; 4], verts: &[super::Vertex2d], region: Region) -> Result<(), String> {
    if region.isEmpty() {
      return Ok(());
    }
    if region.x + region.w > self.width || region.y + region.h > self.height {
      return Err(format!(
        "重绘区域越界：({}, {}) {}×{} > 画幅 {}×{}",
        region.x, region.y, region.w, region.h, self.width, self.height
      ));
    }
    if self.pending.is_some() {
      return Err("上一帧 GPU 结果尚未 collect".into());
    }
    let headless = self.headless.as_ref().expect("headless");
    let device = headless.device();
    let fns = *device.fns();

    // 顶点缓冲不够大就按 2 倍增长重配（只增不减）。
    if verts.len() > self.vbufCap {
      let mut cap = self.vbufCap.max(MIN_VBUF_VERTS);
      while cap < verts.len() {
        cap *= 2;
      }
      if let Some(old) = self.vbuf.take() {
        old.destroy();
      }
      let buf = self.makeVbuf(device, cap)?;
      self.vbuf = Some(buf);
      self.vbufCap = cap;
    }
    // 诊断：`GEOM23_2D_PROFILE=1` 时每 60 帧报一次「上传 / 录制 / 提交+等 fence / 回读拷贝」耗时。
    let prof = std::env::var_os("GEOM23_2D_PROFILE").is_some();
    let t_up0 = if prof { Some(std::time::Instant::now()) } else { None };
    if !verts.is_empty() {
      // SAFETY: `Vertex2d` 是 `#[repr(C)]` 的 6 个 f32（2 + 4），按 f32 切片读取不越界。
      let floats: &[f32] = unsafe { std::slice::from_raw_parts(verts.as_ptr() as *const f32, verts.len() * 6) };
      self
        .vbuf
        .as_mut()
        .expect("vbuf")
        .write::<f32>(0, floats)
        .map_err(|e| gpuErr("上传顶点", e))?;
    }
    let t_up1 = if prof { Some(std::time::Instant::now()) } else { None };
    let t0 = t_up1;
    let fence = self.fence.as_ref().expect("fence");
    fence.reset().map_err(|e| gpuErr("fence.reset", e))?;
    let cmd = self.cmd.as_ref().expect("cmd");
    cmd.begin().map_err(|e| gpuErr("begin", e))?;

    let resolve = self.resolve.as_ref().expect("resolve");
    if !self.started {
      // 首帧：解析图此时布局未定义，先屏障到 TRANSFER_SRC_OPTIMAL（与渲染通道进入布局一致）。
      cmd.barrierImage(
        resolve.handle(),
        VK_IMAGE_LAYOUT_UNDEFINED,
        VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
        VK_PIPELINE_STAGE_TRANSFER_BIT,
        0,
        0,
      );
    }

    // 开渲染通道：renderArea 就是本帧区域（清屏 + 解析都只落在这块里，区域外沿用上一帧像素）。
    let values = [VkClearValue { color: clear }, VkClearValue { color: clear }];
    let begin = VkRenderPassBeginInfo {
      sType: VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
      pNext: ptr::null(),
      renderPass: self.renderPass,
      framebuffer: self.framebuffer,
      renderArea: VkRect2D {
        offset: VkOffset2D {
          x: region.x as i32,
          y: region.y as i32,
        },
        extent: VkExtent2D {
          width: region.w,
          height: region.h,
        },
      },
      clearValueCount: values.len() as u32,
      pClearValues: values.as_ptr(),
    };
    // SAFETY: 命令缓冲在录制中；结构活到调用结束；通道/帧缓冲有效。
    unsafe { (fns.cmdBeginRenderPass)(cmd.handle(), &begin, VK_SUBPASS_CONTENTS_INLINE) };
    if !verts.is_empty() {
      let pipeline = self.pipeline.as_ref().expect("pipeline");
      let vbuf = self.vbuf.as_ref().expect("vbuf").handle();
      let offset = 0u64;
      // SAFETY: 管线、顶点缓冲有效，绑定点在录制中。
      unsafe {
        (fns.cmdBindPipeline)(cmd.handle(), VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline.handle());
        (fns.cmdBindVertexBuffers)(cmd.handle(), 0, 1, &vbuf, &offset);
        (fns.cmdDraw)(cmd.handle(), verts.len() as u32, 1, 0, 0);
        (fns.cmdEndRenderPass)(cmd.handle());
      }
    } else {
      // SAFETY: 命令缓冲在录制中且上面刚开通道。
      unsafe { (fns.cmdEndRenderPass)(cmd.handle()) };
    }
    // 渲染通道退出后做一次颜色输出 → 传输读的可见性屏障（布局不变，只立访问依赖）。
    cmd.barrierImage(
      resolve.handle(),
      VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
      VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
      VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
      VK_PIPELINE_STAGE_TRANSFER_BIT,
      VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT,
      VK_ACCESS_TRANSFER_READ_BIT,
    );
    // 只把这一个区域拷进回读缓冲（紧排：每行 region.w×4 字节）。
    let copyRegion = VkBufferImageCopy {
      bufferOffset: 0,
      bufferRowLength: 0,
      bufferImageHeight: 0,
      imageSubresource: VkImageSubresourceLayers {
        aspectMask: VK_IMAGE_ASPECT_COLOR_BIT,
        mipLevel: 0,
        baseArrayLayer: 0,
        layer_count: 1,
      },
      imageOffset: VkOffset3D {
        x: region.x as i32,
        y: region.y as i32,
        z: 0,
      },
      imageExtent: VkExtent3D {
        width: region.w,
        height: region.h,
        depth: 1,
      },
    };
    // SAFETY: 解析图有效且处于 TRANSFER_SRC_OPTIMAL；`copy_region` 活到调用结束。
    unsafe {
      (fns.cmdCopyImageToBuffer)(
        cmd.handle(),
        resolve.handle(),
        VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
        self.rbuf.as_ref().expect("rbuf").handle(),
        1,
        &copyRegion,
      );
    }
    cmd.end().map_err(|e| gpuErr("end", e))?;
    let t1 = if prof { Some(std::time::Instant::now()) } else { None };
    device
      .submit(&[cmd.handle()], None, 0, None, Some(fence))
      .map_err(|e| gpuErr("submit", e))?;
    let t2 = if prof { Some(std::time::Instant::now()) } else { None };
    self.pending = Some(region);
    self.started = true;
    if let (Some(up0), Some(up1), Some(t1), Some(t2)) = (t_up0, t_up1, t1, t2) {
      self.profUploadNs += (up1 - up0).as_nanos() as u64;
      self.profRecordNs += (t1 - t0.unwrap_or(up1)).as_nanos() as u64;
      self.profSubmitNs += (t2 - t1).as_nanos() as u64;
    }
    Ok(())
  }

  /// 等上一帧围栏并回读它的区域像素（异步流水第二半）。没有待回读帧返回 `Ok(None)`。
  /// 返回的像素是**上次 `submit` 的那一帧**；`out` 至少要有该区域 `byteLen()` 字节。
  pub fn collect(&mut self, out: &mut [u8]) -> Result<Option<Region>, String> {
    let Some(region) = self.pending.take() else {
      return Ok(None);
    };
    let need = region.byteLen();
    if out.len() < need {
      self.pending = Some(region);
      return Err(format!("回读缓冲太小：{} < {need}", out.len()));
    }
    let prof = std::env::var_os("GEOM23_2D_PROFILE").is_some();
    let fence = self.fence.as_ref().expect("fence");
    let t0 = if prof { Some(std::time::Instant::now()) } else { None };
    fence.wait().map_err(|e| gpuErr("fence.wait", e))?;
    let t1 = if prof { Some(std::time::Instant::now()) } else { None };
    // 直接读进调用方输出（映射内存按 u8 切片一次拷贝，不再经中间 staging 再拷一遍）。
    self
      .rbuf
      .as_ref()
      .expect("rbuf")
      .read::<u8>(0, &mut out[..need])
      .map_err(|e| gpuErr("回读", e))?;
    let t2 = if prof { Some(std::time::Instant::now()) } else { None };
    if let (Some(t0), Some(t1), Some(t2)) = (t0, t1, t2) {
      self.profFrames += 1;
      self.profWaitNs += (t1 - t0).as_nanos() as u64;
      self.profReadNs += (t2 - t1).as_nanos() as u64;
      if self.profFrames % 60 == 0 {
        let n = self.profFrames as f64;
        eprintln!(
          "[vk-prof] 最近 {} 帧均：顶点上传 {:.3} ms · 录制 {:.3} ms · 提交+等GPU {:.3} ms · 回读拷贝 {:.3} ms",
          self.profFrames,
          self.profUploadNs as f64 / n / 1.0e6,
          self.profRecordNs as f64 / n / 1.0e6,
          (self.profSubmitNs + self.profWaitNs) as f64 / n / 1.0e6,
          self.profReadNs as f64 / n / 1.0e6
        );
        // 分窗统计：清零后下一条报告只覆盖接下来的 60 帧（避免预热/首帧污染稳态均值）。
        self.profFrames = 0;
        self.profUploadNs = 0;
        self.profRecordNs = 0;
        self.profSubmitNs = 0;
        self.profWaitNs = 0;
        self.profReadNs = 0;
      }
    }
    Ok(Some(region))
  }

  /// 同步画一帧：提交后立刻等围栏并读回 `region` 到 `out`（测试 / 首帧 / 整幅回读用）。
  pub fn render(&mut self, clear: [f32; 4], verts: &[super::Vertex2d], region: Region, out: &mut [u8]) -> Result<(), String> {
    if region.isEmpty() {
      return Ok(());
    }
    let need = region.byteLen();
    if out.len() < need {
      return Err(format!("回读缓冲太小：{} < {need}", out.len()));
    }
    if self.pending.is_some() {
      let n = self.pending.as_ref().map(|r| r.byteLen()).unwrap_or(0);
      let mut discard = vec![0u8; n];
      self.collect(&mut discard)?;
    }
    self.submit(clear, verts, region)?;
    self.collect(out)?;
    Ok(())
  }

  // - 作用：适配器名
  // - 参数：（&self，self：借用）
  // - 返回：（&str，借用结果）
  // - 常见使用方法：`vk::adapter(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn adapter(&self) -> &str {
    &self.adapter
  }

  // - 作用：估算显存占用
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`vk::vramBytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn vramBytes(&self) -> u64 {
    let tex = |t: &Option<Texture>| t.as_ref().map(|t| t.allocatedBytes()).unwrap_or(0);
    let buf = |b: &Option<Buffer>| b.as_ref().map(|b| b.size()).unwrap_or(0);
    tex(&self.msaa) + tex(&self.resolve) + buf(&self.vbuf) + buf(&self.rbuf)
  }

  fn release(&mut self) {
    let Some(headless) = self.headless.as_ref() else { return };
    let device = headless.device();
    let raw = device.raw();
    let fns = *device.fns();
    // 还有异步提交在飞：先等它落地再拆命令缓冲 / 回读缓冲。
    if self.pending.take().is_some() {
      if let Some(fence) = self.fence.as_ref() {
        let _ = fence.wait();
      }
    }
    if let Some(cb) = self.cmd.take() {
      cb.free();
    }
    if let Some(pool) = self.pool.take() {
      pool.destroy();
    }
    if let Some(fence) = self.fence.take() {
      fence.destroy();
    }
    if let Some(vbuf) = self.vbuf.take() {
      vbuf.destroy();
    }
    if let Some(rbuf) = self.rbuf.take() {
      rbuf.destroy();
    }
    if let Some(pipeline) = self.pipeline.take() {
      pipeline.destroy();
    }
    if !self.framebuffer.is_null() {
      // SAFETY: 句柄由本结构建立且只销毁一次，随后置空。
      unsafe { (fns.destroyFramebuffer)(raw, self.framebuffer, ptr::null()) };
      self.framebuffer = VkFramebuffer::NULL;
    }
    if !self.renderPass.is_null() {
      // SAFETY: 同上。
      unsafe { (fns.destroyRenderPass)(raw, self.renderPass, ptr::null()) };
      self.renderPass = VkRenderPass::NULL;
    }
    if let Some(view) = self.resolveView.take() {
      view.destroy(device);
    }
    if let Some(tex) = self.resolve.take() {
      tex.destroy(device);
    }
    if let Some(view) = self.msaaView.take() {
      view.destroy(device);
    }
    if let Some(tex) = self.msaa.take() {
      tex.destroy(device);
    }
    if let Some(headless) = self.headless.take() {
      headless.destroy();
    }
  }

  // - 作用：显式释放
  // - 参数：（mut self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`vk::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(mut self) {
    self.release();
  }
}

impl Drop for VkCanvas {
  fn drop(&mut self) {
    self.release();
  }
}
