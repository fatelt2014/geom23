// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：图形与计算管线、管线布局、管线缓存。
//! 参数和返回：PipelineLayout 创建、图形管线描述、缓存复用。
//! 一般用法：同状态组合只建一次并缓存，状态变了才重建。
//! 用在案例：3D 案例 的视口绘制

use core::ffi::c_void;
use core::ptr;
use std::ffi::CString;

use crate::GpuError;
use crate::descriptor::DescriptorSetLayout;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_PIPELINE_BIND_POINT_COMPUTE, VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
  VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
  VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
  VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
  VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
  VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
  VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
  VK_SUCCESS, VkComputePipelineCreateInfo, VkDevice, VkPipeline, VkPipelineCache, VkPipelineCacheCreateInfo,
  VkPipelineLayout, VkPipelineLayoutCreateInfo, VkPipelineShaderStageCreateInfo,
};
use crate::shader::{ShaderModule, ShaderStage};

/// 管线布局（描述符集的「签名」）。
pub struct PipelineLayout {
  handle: VkPipelineLayout,
  device: VkDevice,
  fns: DeviceFns,
}

impl PipelineLayout {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&[&DescriptorSetLayout]，setLayouts：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`pipeline::create(device, setLayouts)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, setLayouts: &[&DescriptorSetLayout]) -> Result<Self, GpuError> {
    let setHandles: Vec<crate::ffi::vulkan::VkDescriptorSetLayout> =
      setLayouts.iter().map(|layout| layout.handle()).collect();
    let info = VkPipelineLayoutCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      setLayoutCount: setHandles.len() as u32,
      // 字段在 ffi 里是 `*const c_void`（这轮之前没有描述符集，指针类型没定死）；
      // 这里给出真实类型再转，语义仍然明确。
      pSetLayouts: if setHandles.is_empty() {
        ptr::null()
      } else {
        setHandles.as_ptr().cast::<core::ffi::c_void>()
      },
      pushConstantRangeCount: 0,
      pPushConstantRanges: ptr::null(),
    };
    let mut handle = VkPipelineLayout::NULL;
    let fns = device.fns();
    // SAFETY: `info` 与 `set_handles` 活到调用结束（48 字节有断言）；`handle` 合法出参。
    let code = unsafe { (fns.createPipelineLayout)(device.raw(), &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreatePipelineLayout 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *fns,
    })
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkPipelineLayout，值结果）
  // - 常见使用方法：`pipeline::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkPipelineLayout {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`PipelineLayout::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过。
    unsafe { (self.fns.destroyPipelineLayout)(self.device, self.handle, ptr::null()) };
  }
}

/// 计算管线。
pub struct ComputePipeline {
  handle: VkPipeline,
  device: VkDevice,
  fns: DeviceFns,
}

impl ComputePipeline {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&PipelineLayout，layout：借用）；（&ShaderModule，module：借用）；（&str，entry：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`pipeline::create(device, layout, module, entry)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create( device: &Device, layout: &PipelineLayout, module: &ShaderModule, entry: &str, ) -> Result<Self, GpuError> {
    let entry = CString::new(entry).map_err(|_| GpuError::Unsupported("入口名含 NUL 字节"))?;
    let stage = VkPipelineShaderStageCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      stage: ShaderStage::Compute.bits(),
      module: module.handle(),
      pName: entry.as_ptr(),
      pSpecializationInfo: ptr::null(),
    };
    let info = VkComputePipelineCreateInfo {
      sType: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      stage,
      layout: layout.handle(),
      basePipelineHandle: VkPipeline::NULL,
      basePipelineIndex: -1,
    };
    let mut handle = VkPipeline::NULL;
    let fns = device.fns();
    // SAFETY: `info` / `entry` 活到调用结束（96 / 48 字节有断言）；缓存句柄传 0；
    // `handle` 合法出参。
    let code = unsafe { (fns.createComputePipelines)(device.raw(), 0, 1, &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateComputePipelines 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *fns,
    })
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkPipeline，值结果）
  // - 常见使用方法：`pipeline::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkPipeline {
    self.handle
  }

  // - 作用：管线绑定点
  // - 参数：（无）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`pipeline::bindPoint()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bindPoint() -> i32 {
    VK_PIPELINE_BIND_POINT_COMPUTE
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`ComputePipeline::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过。
    unsafe { (self.fns.destroyPipeline)(self.device, self.handle, ptr::null()) };
  }
}

// ===================== 管线缓存：跨重建复用驱动侧的编译结果 =====================
//
// 「创建管线」在桌面驱动上是一次真正的编译（把 SPIR-V 降到 ISA），不是几十微秒的小事。
// 本仓的窗口一拖动就 `resize`，而 `resize` 会把两条 pass 连同它们的管线一起拆掉重建——
// 没有缓存时每一档尺寸都要全量重编。`VkPipelineCache` 让驱动把同一份状态组合的产物留在
// 自己那边，第二次建同样的管线直接命中。
//
// 边界：进程内缓存由 `Presenter` 持一份；台账 #11 起支持落盘——`dump()` 经
// `vkGetPipelineCacheData` 读回字节、`with_initial()` 以 `initial_data` 并回，落盘目录与
// 版本/驱动指纹校验归 `render::pipeline_cache`（调用方负责；跨进程复用前仍需校验指纹）。

/// 一个设备级的 `VkPipelineCache`。寿命要**长于**所有用它建出来的管线。
pub struct PipelineCache {
  device: VkDevice,
  fns: DeviceFns,
  handle: VkPipelineCache,
}

impl PipelineCache {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`pipeline::new(device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(device: &Device) -> Result<Self, GpuError> {
    Self::withInitial(device, &[])
  }

  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&[u8]，initial：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`pipeline::withInitial(device, initial)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn withInitial(device: &Device, initial: &[u8]) -> Result<Self, GpuError> {
    let fns = *device.fns();
    let info = VkPipelineCacheCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      initialDataSize: initial.len(),
      pInitialData: if initial.is_empty() {
        ptr::null()
      } else {
        initial.as_ptr().cast::<c_void>()
      },
    };
    let mut handle = VkPipelineCache::NULL;
    // SAFETY: 设备有效；`info` 与 `initial` 活到调用结束。
    let code = unsafe { (fns.createPipelineCache)(device.raw(), &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreatePipelineCache 报成功但句柄为空"));
    }
    Ok(Self {
      device: device.raw(),
      fns,
      handle,
    })
  }

  // - 作用：缓存句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkPipelineCache，值结果）
  // - 常见使用方法：`pipeline::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkPipelineCache {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（&self，入参）
  // - 返回：（Vec<u8>，序列结果）
  // - 常见使用方法：`PipelineCache::dump()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn dump(&self) -> Vec<u8> {
    // 第一遍：只取需要的长度。
    let mut size: usize = 0;
    // SAFETY: 设备与缓存句柄由本结构持有；`size` 是合法出参。
    let code = unsafe { (self.fns.getPipelineCacheData)(self.device, self.handle, &mut size, ptr::null_mut()) };
    if code != VK_SUCCESS || size == 0 {
      return Vec::new();
    }
    let mut out = vec![0u8; size];
    // SAFETY: `out` 容量与 `size` 一致，指针合法出参。
    let code = unsafe {
      (self.fns.getPipelineCacheData)(self.device, self.handle, &mut size, out.as_mut_ptr().cast::<c_void>())
    };
    if code != VK_SUCCESS {
      return Vec::new();
    }
    out.truncate(size);
    out
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`PipelineCache::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过。
    unsafe { (self.fns.destroyPipelineCache)(self.device, self.handle, ptr::null()) };
  }
}

// ===================== 图形管线：声明式描述 + 一次创建 =====================
//
// 为什么要有这一层：本仓原先有**两处**逐字手抄的图形管线装配（`triangle` 的空顶点布局、
// `scene` 的 24 字节交错布局 + 深度的两条管线），合计 400 余行状态结构填装。
// 抄两份的直接后果是「三角形通道改对了、场景通道还是老样子」这类漂移——
// 典型例子是最终布局与深度算子：改一处忘另一处，画面看着正常但呈现报 OUT_OF_DATE。
//
// 这里把「一个图形管线」压成一份 `GraphicsPipelineDesc`：**只写差异，不写样板**。
// 两份模块、layout、pipeline 由 `GraphicsPipeline` 一起持有与回收，
// 调用方拿到的就是一个「能绑、能画、能销毁」的对象。

/// 顶点绑定的一个槽（`VkVertexInputBindingDescription`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexBinding {
  pub binding: u32,
  /// 每个顶点的字节跨度（交错布局的总步长）。
  pub stride: u32,
  /// 是否按实例步进（`per_instance = false` 是逐顶点）。
  pub perInstance: bool,
}

/// 顶点属性（`VkVertexInputAttributeDescription`）：着色器里的一个 `location`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexInputAttribute {
  pub location: u32,
  pub binding: u32,
  /// `VkFormat`（`VK_FORMAT_R32G32B32_SFLOAT` 等）。
  pub format: i32,
  pub offset: u32,
}

/// 剔除方式。
///
/// `Front` 是描边（outline）的做法：剔正面、只留背面，配合「略微放大」得到轮廓。
/// 它必须与 `front_face` 成对理解——单改剔除方向等于换了一组可见三角形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CullMode {
  None,
  Back,
  Front,
}

impl CullMode {
  // - 作用：VkCullModeFlagBits 位值
  // - 参数：（self，self：值）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`pipeline::bits(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bits(self) -> u32 {
    use crate::ffi::vulkan::{VK_CULL_MODE_BACK_BIT, VK_CULL_MODE_FRONT_BIT, VK_CULL_MODE_NONE};
    match self {
      Self::None => VK_CULL_MODE_NONE,
      Self::Back => VK_CULL_MODE_BACK_BIT,
      Self::Front => VK_CULL_MODE_FRONT_BIT,
    }
  }
}

/// 深度比较算子。
///
/// 本仓的深度是**反向 Z**（近 = 1、远 = 0），所以场景走 `GreaterOrEqual`；
/// `LessOrEqual` 只给「非反向 Z」的历史路径留口。写反了不会报错，
/// 现象是「球还在、但看到的是背面」或整片被裁掉。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthCompare {
  LessOrEqual,
  GreaterOrEqual,
}

impl DepthCompare {
  // - 作用：VkCompareOp 值
  // - 参数：（self，self：值）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`pipeline::op(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn op(self) -> i32 {
    use crate::ffi::vulkan::{VK_COMPARE_OP_GREATER_OR_EQUAL, VK_COMPARE_OP_LESS_OR_EQUAL};
    match self {
      Self::LessOrEqual => VK_COMPARE_OP_LESS_OR_EQUAL,
      Self::GreaterOrEqual => VK_COMPARE_OP_GREATER_OR_EQUAL,
    }
  }
}

/// 深度状态：`None`（整条管线不做深度）由 `GraphicsPipelineDesc::depth` 表达。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepthState {
  pub write: bool,
  pub compare: DepthCompare,
}

/// 推送常量的一段（`VkPushConstantRange`）。
///
/// `stages` 必须与录制时 `CommandBuffer::push_constants` 传的阶段**完全一致**：
/// 往范围外的阶段推，在部分实现上整次推送会被吞掉（`gl_Position` 拿到全零 → 全裁掉），
/// 且不报任何错。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PushConstantRange {
  pub stages: u32,
  pub offset: u32,
  pub size: u32,
}

/// 一个图形管线的完整声明。**只写与「这条管线自己」有关的差异**。
pub struct GraphicsPipelineDesc<'a> {
  /// 顶点 / 片元 SPIR-V 字节（`include_bytes!` 出来的那份）。
  pub vertexSpv: &'a [u8],
  pub fragmentSpv: &'a [u8],
  /// 顶点输入：空切片 = 顶点由着色器自己生成（冒烟三角形就是这样）。
  pub bindings: &'a [VertexBinding],
  pub attributes: &'a [VertexInputAttribute],
  /// `VkPrimitiveTopology`（`VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST`）。
  pub topology: i32,
  /// 视口与剪刀的尺寸（**钉在管线里**，不用动态态：动态态写错会静默把片元裁干净）。
  pub extent: (u32, u32),
  pub cull: CullMode,
  /// `None` = 不启用深度测试，也不挂深度附件。
  pub depth: Option<DepthState>,
  /// 是否开标准 alpha 混合（`SRC_ALPHA` / `ONE_MINUS_SRC_ALPHA`）。
  pub blend: bool,
  /// 是否为「预乘源色」混合（`ONE` / `ONE_MINUS_SRC_ALPHA`，RGB 与 A 同式）：
  ///   片元着色器自己把 RGB 乘上 alpha、目标存线性预乘色时用这条（二维 GPU 档的 `canvas2d`）。
  ///   与 `blend` 互斥优先：`blend_premul = true` 时忽略 `blend`。
  pub blendPremul: bool,
  /// 颜色附件个数（本仓目前恒为 1；MRT 落地时改这里）。
  pub colorAttachments: u32,
  /// 多重采样数（1 / 2 / 4 / 8）。
  pub samples: u32,
  pub pushConstants: &'a [PushConstantRange],
  pub setLayouts: &'a [&'a DescriptorSetLayout],
  /// 管线缓存：`None` = 不缓存（每次真编）。`Presenter` 建的那一份要活到管线全销毁。
  pub pipeline_cache: Option<&'a PipelineCache>,
  pub renderPass: crate::ffi::vulkan::VkRenderPass,
  pub subpass: u32,
}

/// 一条建好的图形管线：**连带**它的 layout 与两份着色器模块。
///
/// 三者一起持有是有意的：它们的销毁顺序是固定的（管线 → 模块 → layout），
/// 拆给调用方管，迟早会出现「layout 先销毁、管线还在用」这种规范违规。
pub struct GraphicsPipeline {
  device: VkDevice,
  fns: DeviceFns,
  layout: VkPipelineLayout,
  vertexModule: crate::ffi::vulkan::VkShaderModule,
  fragmentModule: crate::ffi::vulkan::VkShaderModule,
  handle: VkPipeline,
}

impl GraphicsPipeline {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&GraphicsPipelineDesc<'_>，desc：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`pipeline::create(device, desc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, desc: &GraphicsPipelineDesc<'_>) -> Result<Self, GpuError> {
    if desc.vertexSpv.is_empty() || desc.fragmentSpv.is_empty() {
      return Err(GpuError::Unsupported("图形管线的顶点/片元 SPIR-V 不能为空"));
    }
    if !matches!(desc.colorAttachments, 1..=4) {
      return Err(GpuError::Unsupported("图形管线至少要一个颜色附件"));
    }
    if !matches!(desc.samples, 1 | 2 | 4 | 8) {
      return Err(GpuError::Unsupported("多重采样数只支持 1 / 2 / 4 / 8"));
    }
    let fns = device.fns();
    let raw = device.raw();

    // 1) 管线布局（描述符签名 + 推送常量范围）。
    let mut setHandles: Vec<crate::ffi::vulkan::VkDescriptorSetLayout> =
      desc.setLayouts.iter().map(|layout| layout.handle()).collect();
    let ranges: Vec<crate::ffi::vulkan::VkPushConstantRange> = desc
      .pushConstants
      .iter()
      .map(|range| crate::ffi::vulkan::VkPushConstantRange {
        stageFlags: range.stages,
        offset: range.offset,
        size: range.size,
      })
      .collect();
    let layoutInfo = VkPipelineLayoutCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      setLayoutCount: setHandles.len() as u32,
      pSetLayouts: if setHandles.is_empty() {
        ptr::null()
      } else {
        setHandles.as_mut_ptr().cast()
      },
      pushConstantRangeCount: ranges.len() as u32,
      pPushConstantRanges: if ranges.is_empty() {
        ptr::null()
      } else {
        ranges.as_ptr().cast()
      },
    };
    let mut layout = VkPipelineLayout::NULL;
    // SAFETY: 设备有效；`layout_info` 与它指向的两个数组活到调用结束。
    let code = unsafe { (fns.createPipelineLayout)(raw, &layoutInfo, ptr::null(), &mut layout) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }

    // 2) 两份着色器模块。
    let vertexModule = match shaderModule(device, desc.vertexSpv) {
      Ok(module) => module,
      Err(err) => {
        // SAFETY: 上面刚建出的 layout，只销毁一次。
        unsafe { (fns.destroyPipelineLayout)(raw, layout, ptr::null()) };
        return Err(err);
      }
    };
    let fragmentModule = match shaderModule(device, desc.fragmentSpv) {
      Ok(module) => module,
      Err(err) => {
        // SAFETY: 同上，两个对象各销毁一次。
        unsafe {
          (fns.destroyShaderModule)(raw, vertexModule, ptr::null());
          (fns.destroyPipelineLayout)(raw, layout, ptr::null());
        }
        return Err(err);
      }
    };

    // 3) 状态块。**逐字段显式写满**：Vulkan 的结构体没有默认值，省略字段就是未定义。
    let bindings: Vec<crate::ffi::vulkan::VkVertexInputBindingDescription> = desc
      .bindings
      .iter()
      .map(|binding| crate::ffi::vulkan::VkVertexInputBindingDescription {
        binding: binding.binding,
        stride: binding.stride,
        inputRate: u32::from(binding.perInstance),
      })
      .collect();
    let attributes: Vec<crate::ffi::vulkan::VkVertexInputAttributeDescription> = desc
      .attributes
      .iter()
      .map(|attribute| crate::ffi::vulkan::VkVertexInputAttributeDescription {
        location: attribute.location,
        binding: attribute.binding,
        format: attribute.format,
        offset: attribute.offset,
      })
      .collect();
    let vertexInput = crate::ffi::vulkan::VkPipelineVertexInputStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      vertexBindingDescriptionCount: bindings.len() as u32,
      pVertexBindingDescriptions: if bindings.is_empty() {
        ptr::null()
      } else {
        bindings.as_ptr().cast()
      },
      vertexAttributeDescriptionCount: attributes.len() as u32,
      pVertexAttributeDescriptions: if attributes.is_empty() {
        ptr::null()
      } else {
        attributes.as_ptr().cast()
      },
    };
    let inputAssembly = crate::ffi::vulkan::VkPipelineInputAssemblyStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      topology: desc.topology,
      primitiveRestartEnable: 0,
    };
    let viewport = crate::ffi::vulkan::VkViewport {
      x: 0.0,
      y: 0.0,
      width: desc.extent.0 as f32,
      height: desc.extent.1 as f32,
      minDepth: 0.0,
      max_depth: 1.0,
    };
    let scissor = crate::ffi::vulkan::VkRect2D {
      offset: crate::ffi::vulkan::VkOffset2D { x: 0, y: 0 },
      extent: crate::ffi::vulkan::VkExtent2D {
        width: desc.extent.0.max(1),
        height: desc.extent.1.max(1),
      },
    };
    let viewportState = crate::ffi::vulkan::VkPipelineViewportStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      viewportCount: 1,
      pViewports: &viewport,
      scissorCount: 1,
      pScissors: &scissor,
    };
    let raster = crate::ffi::vulkan::VkPipelineRasterizationStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      depthClampEnable: 0,
      rasterizerDiscardEnable: 0,
      polygonMode: crate::ffi::vulkan::VK_POLYGON_MODE_FILL,
      cullMode: desc.cull.bits(),
      // 正面永远是「翻 Y 之前的逆时针」：投影在 CPU 侧做过 Y 取反，
      // 这一步同时把绕序翻过来。与 `cull_mode` 成对，单独改任一项都等于换可见集。
      frontFace: crate::ffi::vulkan::VK_FRONT_FACE_COUNTER_CLOCKWISE,
      depthBiasEnable: 0,
      depthBiasConstantFactor: 0.0,
      depthBiasClamp: 0.0,
      depthBiasSlopeFactor: 0.0,
      lineWidth: 1.0,
    };
    let multisample = crate::ffi::vulkan::VkPipelineMultisampleStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      rasterizationSamples: desc.samples,
      sampleShadingEnable: 0,
      minSampleShading: 0.0,
      pSampleMask: ptr::null(),
      alphaToCoverageEnable: 0,
      alphaToOneEnable: 0,
    };
    let blendAttachment = if desc.blendPremul {
      // 预乘源色（ONE / ONE_MINUS_SRC_ALPHA）：RGB 与 A 用同一组因子（标准预乘 source-over）。
      crate::ffi::vulkan::VkPipelineColorBlendAttachmentState {
        blendEnable: 1,
        srcColorBlendFactor: crate::ffi::vulkan::VK_BLEND_FACTOR_ONE,
        dstColorBlendFactor: crate::ffi::vulkan::VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        colorBlendOp: crate::ffi::vulkan::VK_BLEND_OP_ADD,
        srcAlphaBlendFactor: crate::ffi::vulkan::VK_BLEND_FACTOR_ONE,
        dstAlphaBlendFactor: crate::ffi::vulkan::VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA,
        alphaBlendOp: crate::ffi::vulkan::VK_BLEND_OP_ADD,
        colorWriteMask: crate::ffi::vulkan::VK_COLOR_COMPONENT_R_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_G_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_B_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_A_BIT,
      }
    } else {
      crate::ffi::vulkan::VkPipelineColorBlendAttachmentState {
        blendEnable: u32::from(desc.blend),
        srcColorBlendFactor: if desc.blend {
          crate::ffi::vulkan::VK_BLEND_FACTOR_SRC_ALPHA
        } else {
          crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
        },
        dstColorBlendFactor: if desc.blend {
          crate::ffi::vulkan::VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA
        } else {
          crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
        },
        colorBlendOp: crate::ffi::vulkan::VK_BLEND_OP_ADD,
        srcAlphaBlendFactor: if desc.blend {
          crate::ffi::vulkan::VK_BLEND_FACTOR_ONE
        } else {
          crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
        },
        dstAlphaBlendFactor: crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO,
        alphaBlendOp: crate::ffi::vulkan::VK_BLEND_OP_ADD,
        colorWriteMask: crate::ffi::vulkan::VK_COLOR_COMPONENT_R_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_G_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_B_BIT
          | crate::ffi::vulkan::VK_COLOR_COMPONENT_A_BIT,
      }
    };
    let blendAttachments = vec![blendAttachment; desc.colorAttachments as usize];
    let colorBlend = crate::ffi::vulkan::VkPipelineColorBlendStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      logicOpEnable: 0,
      logicOp: crate::ffi::vulkan::VK_LOGIC_OP_CLEAR,
      attachmentCount: blendAttachments.len() as u32,
      pAttachments: blendAttachments.as_ptr(),
      blendConstants: [0.0; 4],
    };
    // 动态态留空：视口/剪刀已钉在管线里（理由见 `GraphicsPipelineDesc::extent`）。
    let dynamic = crate::ffi::vulkan::VkPipelineDynamicStateCreateInfo {
      sType: VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      dynamicStateCount: 0,
      pDynamicStates: ptr::null(),
    };
    // 诊断：确认管线到底有没有挂深度状态（`None` 时整块不挂）。
    // 深度状态：`None` 时整块不挂（`p_depth_stencil_state` 给空指针）。
    let depthStencil = desc.depth.map(|depth| {
      crate::ffi::vulkan::VkPipelineDepthStencilStateCreateInfo {
        sType: VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
        pNext: ptr::null(),
        flags: 0,
        depthTestEnable: 1,
        depthWriteEnable: u32::from(depth.write),
        depthCompareOp: {
          // 诊断：`GEOM23_GPU_DEPTH_OP=never|always|less|ge` 强制覆盖比较算子。
          // `never` 若能把画面清空，说明这条深度状态确实被驱动采纳了，问题就在 z 值上；
          // 若画面照旧，说明深度状态根本没参与（附件/子通道/绑定的问题）。
          match std::env::var("GEOM23_GPU_DEPTH_OP").ok().as_deref() {
            Some("never") => 0,
            Some("always") => 7,
            Some("less") => 1,
            Some("ge") => 6,
            _ => depth.compare.op(),
          }
        },
        depthBoundsTestEnable: 0,
        stencilTestEnable: 0,
        front: Default::default(),
        back: Default::default(),
        minDepthBounds: 0.0,
        maxDepthBounds: 1.0,
      }
    });
    let stages = [
      crate::ffi::vulkan::VkPipelineShaderStageCreateInfo {
        sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
        pNext: ptr::null(),
        flags: 0,
        stage: crate::ffi::vulkan::VK_SHADER_STAGE_VERTEX_BIT,
        module: vertexModule,
        pName: ENTRY_POINT.as_ptr().cast(),
        pSpecializationInfo: ptr::null(),
      },
      crate::ffi::vulkan::VkPipelineShaderStageCreateInfo {
        sType: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
        pNext: ptr::null(),
        flags: 0,
        stage: crate::ffi::vulkan::VK_SHADER_STAGE_FRAGMENT_BIT,
        module: fragmentModule,
        pName: ENTRY_POINT.as_ptr().cast(),
        pSpecializationInfo: ptr::null(),
      },
    ];
    let pipelineInfo = crate::ffi::vulkan::VkGraphicsPipelineCreateInfo {
      sType: VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      stageCount: stages.len() as u32,
      pStages: stages.as_ptr(),
      pVertexInputState: &vertexInput,
      pInputAssemblyState: &inputAssembly,
      pTessellationState: ptr::null(),
      pViewportState: &viewportState,
      pRasterizationState: &raster,
      pMultisampleState: &multisample,
      pDepthStencilState: match &depthStencil {
        Some(state) => (state as *const crate::ffi::vulkan::VkPipelineDepthStencilStateCreateInfo).cast(),
        None => ptr::null(),
      },
      pColorBlendState: &colorBlend,
      pDynamicState: &dynamic,
      layout,
      renderPass: desc.renderPass,
      subpass: desc.subpass,
      basePipelineHandle: VkPipeline::NULL,
      basePipelineIndex: -1,
    };
    let mut handle = VkPipeline::NULL;
    let cache = desc
      .pipeline_cache
      .map(PipelineCache::handle)
      .unwrap_or(VkPipelineCache::NULL);
    // SAFETY: 设备有效；`pipeline_info` 与它引用的全部状态块、模块、layout 都活到调用结束；
    // 缓存句柄要么为空、要么由调用方保证活到本调用之后（管线建成后不再需要它）。
    // 参数次序照 `vkCreateGraphicsPipelines`：device, pipelineCache, count, infos, allocator, out。
    let code = unsafe { (fns.createGraphicsPipelines)(raw, cache, 1, &pipelineInfo, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      // SAFETY: 已建出的三个对象各销毁一次，顺序是模块 → layout。
      unsafe {
        (fns.destroyShaderModule)(raw, fragmentModule, ptr::null());
        (fns.destroyShaderModule)(raw, vertexModule, ptr::null());
        (fns.destroyPipelineLayout)(raw, layout, ptr::null());
      }
      return Err(GpuError::Vk(code));
    }

    Ok(Self {
      device: raw,
      fns: *fns,
      layout,
      vertexModule,
      fragmentModule,
      handle,
    })
  }

  // - 作用：管线句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkPipeline，值结果）
  // - 常见使用方法：`pipeline::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkPipeline {
    self.handle
  }

  // - 作用：它自己的管线布局
  // - 参数：（&self，self：借用）
  // - 返回：（VkPipelineLayout，值结果）
  // - 常见使用方法：`pipeline::layout(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn layout(&self) -> VkPipelineLayout {
    self.layout
  }

  // - 作用：图形绑定点
  // - 参数：（无）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`pipeline::bindPoint()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bindPoint() -> i32 {
    crate::ffi::vulkan::VK_PIPELINE_BIND_POINT_GRAPHICS
  }

  // - 作用：销毁
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`pipeline::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    let fns = &self.fns;
    // SAFETY: 四个句柄都由本结构创建、各销毁一次；管线先于 layout。
    unsafe {
      (fns.destroyPipeline)(self.device, self.handle, ptr::null());
      (fns.destroyShaderModule)(self.device, self.fragmentModule, ptr::null());
      (fns.destroyShaderModule)(self.device, self.vertexModule, ptr::null());
      (fns.destroyPipelineLayout)(self.device, self.layout, ptr::null());
    }
  }
}

/// 着色器入口名（本仓所有 SPIR-V 的入口都是 `main`，且必须 NUL 结尾）。
const ENTRY_POINT: &[u8] = b"main\0";

/// 建一个着色器模块（`vkCreateShaderModule`）。
///
/// **必须先还原成 `Vec<u32>` 再交指针**：SPIR-V 的 `pCode` 要求 4 字节对齐，
/// 而 `include_bytes!` 出来的切片只保证 1 字节对齐；直接把 `*const u8` 递过去，
/// 驱动会按未对齐地址读码流（AMD 上返回 `VK_ERROR_INITIALIZATION_FAILED`，
/// 报错文本还只写「初始化失败」，极难追）。
fn shaderModule(device: &Device, spv: &[u8]) -> Result<crate::ffi::vulkan::VkShaderModule, GpuError> {
  let fns = device.fns();
  let raw = device.raw();
  if spv.len() % 4 != 0 {
    return Err(GpuError::Unsupported("SPIR-V 字节数不是 4 的倍数"));
  }
  // 缓冲区天然 4 对齐，所以这一步既转类型又修对齐。
  let words: Vec<u32> = spv
    .chunks_exact(4)
    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
    .collect();
  let info = crate::ffi::vulkan::VkShaderModuleCreateInfo {
    sType: crate::ffi::vulkan::VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
    pNext: ptr::null(),
    flags: 0,
    codeSize: spv.len(),
    pCode: words.as_ptr(),
  };
  let mut module = crate::ffi::vulkan::VkShaderModule::NULL;
  // SAFETY: 设备有效；`info` 与它指向的 `words` 活到调用结束。
  let code = unsafe { (fns.createShaderModule)(raw, &info, ptr::null(), &mut module) };
  if code != VK_SUCCESS {
    return Err(GpuError::Vk(code));
  }
  if module.is_null() {
    return Err(GpuError::Unsupported("vkCreateShaderModule 报成功但句柄为空"));
  }
  Ok(module)
}

#[cfg(test)]
#[path = "../tests_src/pipeline__graphics_tests.rs"]
mod graphics_tests;
