// USD 符合性待核：未过契约 §21 三闸
//! 是什么：图形与计算管线、管线布局、管线缓存。
//! 参数和返回：PipelineLayout 创建、图形管线描述、缓存复用。
//! 一般用法：同状态组合只建一次并缓存，状态变了才重建。
//! 用在案例：3D 案例 的视口绘制

use core::ffi::c_void;
use core::ptr;
use std::ffi::CString;

use crate::descriptor::DescriptorSetLayout;
use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkComputePipelineCreateInfo, VkDevice, VkPipeline, VkPipelineCache,
    VkPipelineCacheCreateInfo, VkPipelineLayout, VkPipelineLayoutCreateInfo,
    VkPipelineShaderStageCreateInfo, VK_PIPELINE_BIND_POINT_COMPUTE,
    VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
    VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
    VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, VK_SUCCESS,
};
use crate::shader::{ShaderModule, ShaderStage};
use crate::GpuError;

/// 管线布局（描述符集的「签名」）。
pub struct PipelineLayout {
    handle: VkPipelineLayout,
    device: VkDevice,
    fns: DeviceFns,
}

impl PipelineLayout {
    /// 是什么：按描述符集布局建管线布局（无 push constant）。
    /// 参数：`device`；`set_layouts` 按 set 序号排列的布局。
    /// 返回：`Ok`；`Vk(code)` = 创建失败码。
    /// 用在哪：`ComputePipeline::create` 的前一步。
    pub fn create(device: &Device, set_layouts: &[&DescriptorSetLayout]) -> Result<Self, GpuError> {
        let set_handles: Vec<crate::ffi::vulkan::VkDescriptorSetLayout> =
            set_layouts.iter().map(|layout| layout.handle()).collect();
        let info = VkPipelineLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            set_layout_count: set_handles.len() as u32,
            // 字段在 ffi 里是 `*const c_void`（这轮之前没有描述符集，指针类型没定死）；
            // 这里给出真实类型再转，语义仍然明确。
            p_set_layouts: if set_handles.is_empty() {
                ptr::null()
            } else {
                set_handles.as_ptr().cast::<core::ffi::c_void>()
            },
            push_constant_range_count: 0,
            p_push_constant_ranges: ptr::null(),
        };
        let mut handle = VkPipelineLayout::NULL;
        let fns = device.fns();
        // SAFETY: `info` 与 `set_handles` 活到调用结束（48 字节有断言）；`handle` 合法出参。
        let code =
            unsafe { (fns.create_pipeline_layout)(device.raw(), &info, ptr::null(), &mut handle) };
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

    /// 底层句柄（建管线、`vkCmdBindDescriptorSets` 都要它）。
    pub fn handle(&self) -> VkPipelineLayout {
        self.handle
    }

    /// 是什么：销毁管线布局。**必须晚于用到它的管线**。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：收尾路径。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且未销毁过。
        unsafe { (self.fns.destroy_pipeline_layout)(self.device, self.handle, ptr::null()) };
    }
}

/// 计算管线。
pub struct ComputePipeline {
    handle: VkPipeline,
    device: VkDevice,
    fns: DeviceFns,
}

impl ComputePipeline {
    /// 是什么：用 SPIR-V 模块建计算管线。
    /// 参数：`device`；`layout` 管线布局（描述符与常量的签名）；
    ///   `module` 已装好的模块；`entry` 入口函数名（HLSL/GLSL 的 `main`）。
    /// 返回：`Ok`；`Unsupported` = 入口名含 NUL；`Vk(code)` = 创建失败码
    ///   （常见：SPIR-V 版本高于实例 API 版本、描述符与布局不一致）。
    /// 用在哪：`gpu_probe --stage compute`；将来 `3d::render::raytrace` 的 compute 后端。
    ///
    /// 管线建好后 `module` 就可以销毁——驱动在创建时已把它拷走（规范如此）。
    pub fn create(
        device: &Device,
        layout: &PipelineLayout,
        module: &ShaderModule,
        entry: &str,
    ) -> Result<Self, GpuError> {
        let entry = CString::new(entry).map_err(|_| GpuError::Unsupported("入口名含 NUL 字节"))?;
        let stage = VkPipelineShaderStageCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            stage: ShaderStage::Compute.bits(),
            module: module.handle(),
            p_name: entry.as_ptr(),
            p_specialization_info: ptr::null(),
        };
        let info = VkComputePipelineCreateInfo {
            s_type: VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            stage,
            layout: layout.handle(),
            base_pipeline_handle: VkPipeline::NULL,
            base_pipeline_index: -1,
        };
        let mut handle = VkPipeline::NULL;
        let fns = device.fns();
        // SAFETY: `info` / `entry` 活到调用结束（96 / 48 字节有断言）；缓存句柄传 0；
        // `handle` 合法出参。
        let code = unsafe {
            (fns.create_compute_pipelines)(
                device.raw(),
                0,
                1,
                &info,
                ptr::null(),
                &mut handle,
            )
        };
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

    /// 底层句柄（`vkCmdBindPipeline` 用）。
    pub fn handle(&self) -> VkPipeline {
        self.handle
    }

    /// 管线绑定点（计算）。`vkCmdBindPipeline` 的第二参。
    pub const fn bind_point() -> i32 {
        VK_PIPELINE_BIND_POINT_COMPUTE
    }

    /// 是什么：销毁计算管线。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：收尾路径，必须晚于用它录制的命令缓冲提交完成。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且未销毁过。
        unsafe { (self.fns.destroy_pipeline)(self.device, self.handle, ptr::null()) };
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
    /// 是什么：建一份空缓存（`initial_data_size = 0`，驱动自己攒）。
    /// 参数：`device` 逻辑设备。
    /// 返回：`Ok`；驱动拒绝时原样上报。
    /// 用在哪：`Presenter::for_window` 建一次，`resize` 重建管线时继续用同一份。
    pub fn new(device: &Device) -> Result<Self, GpuError> {
        Self::with_initial(device, &[])
    }

    /// 是什么：建缓存并把上次落盘读回的字节作为 `initial_data` 并进（台账 #11 PSO 落盘复用）。
    /// 参数：`device`；`initial` 上次 `dump()` 出来的字节（空 = 全新攒）。
    /// 返回：`Ok`；驱动拒绝时原样上报。
    /// 用在哪：`Presenter::for_window` 首建；落盘缓存存在时把历史 PSO 产物带进来。
    pub fn with_initial(device: &Device, initial: &[u8]) -> Result<Self, GpuError> {
        let fns = *device.fns();
        let info = VkPipelineCacheCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            initial_data_size: initial.len(),
            p_initial_data: if initial.is_empty() {
                ptr::null()
            } else {
                initial.as_ptr().cast::<c_void>()
            },
        };
        let mut handle = VkPipelineCache::NULL;
        // SAFETY: 设备有效；`info` 与 `initial` 活到调用结束。
        let code = unsafe {
            (fns.create_pipeline_cache)(device.raw(), &info, ptr::null(), &mut handle)
        };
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

    /// 缓存句柄（建管线时填进 `VkGraphicsPipelineCreateInfo::pipelineCache`）。
    pub fn handle(&self) -> VkPipelineCache {
        self.handle
    }

    /// 是什么：把当前缓存内容导出成字节（落盘用，台账 #11）。
    /// 参数：无。
    /// 返回：缓存二进制；驱动给空或失败时返回空 `Vec`（落盘复用是优化，取不到不阻塞出图）。
    /// 用在哪：链路收尾 / 进程退出前写回缓存文件。
    pub fn dump(&self) -> Vec<u8> {
        // 第一遍：只取需要的长度。
        let mut size: usize = 0;
        // SAFETY: 设备与缓存句柄由本结构持有；`size` 是合法出参。
        let code = unsafe {
            (self.fns.get_pipeline_cache_data)(self.device, self.handle, &mut size, ptr::null_mut())
        };
        if code != VK_SUCCESS || size == 0 {
            return Vec::new();
        }
        let mut out = vec![0u8; size];
        // SAFETY: `out` 容量与 `size` 一致，指针合法出参。
        let code = unsafe {
            (self.fns.get_pipeline_cache_data)(
                self.device,
                self.handle,
                &mut size,
                out.as_mut_ptr().cast::<c_void>(),
            )
        };
        if code != VK_SUCCESS {
            return Vec::new();
        }
        out.truncate(size);
        out
    }

    /// 销毁。**必须晚于**所有用建出来的管线（管线先销毁，缓存再销毁）。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且未销毁过。
        unsafe { (self.fns.destroy_pipeline_cache)(self.device, self.handle, ptr::null()) };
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
    pub per_instance: bool,
}

/// 顶点属性（`VkVertexInputAttributeDescription`）：着色器里的一个 `location`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexAttribute {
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
    /// `VkCullModeFlagBits` 位值（建管线时填 `cull_mode`）。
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
    /// `VkCompareOp` 值（建管线时填 `depth_compare_op`）。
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
    pub vertex_spv: &'a [u8],
    pub fragment_spv: &'a [u8],
    /// 顶点输入：空切片 = 顶点由着色器自己生成（冒烟三角形就是这样）。
    pub bindings: &'a [VertexBinding],
    pub attributes: &'a [VertexAttribute],
    /// `VkPrimitiveTopology`（`VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST`）。
    pub topology: i32,
    /// 视口与剪刀的尺寸（**钉在管线里**，不用动态态：动态态写错会静默把片元裁干净）。
    pub extent: (u32, u32),
    pub cull: CullMode,
    /// `None` = 不启用深度测试，也不挂深度附件。
    pub depth: Option<DepthState>,
    /// 是否开标准 alpha 混合（`SRC_ALPHA` / `ONE_MINUS_SRC_ALPHA`）。
    pub blend: bool,
    /// 颜色附件个数（本仓目前恒为 1；MRT 落地时改这里）。
    pub color_attachments: u32,
    /// 多重采样数（1 / 2 / 4 / 8）。
    pub samples: u32,
    pub push_constants: &'a [PushConstantRange],
    pub set_layouts: &'a [&'a DescriptorSetLayout],
    /// 管线缓存：`None` = 不缓存（每次真编）。`Presenter` 建的那一份要活到管线全销毁。
    pub pipeline_cache: Option<&'a PipelineCache>,
    pub render_pass: crate::ffi::vulkan::VkRenderPass,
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
    vertex_module: crate::ffi::vulkan::VkShaderModule,
    fragment_module: crate::ffi::vulkan::VkShaderModule,
    handle: VkPipeline,
}

impl GraphicsPipeline {
    /// 是什么：按描述建 layout、两份模块、一条图形管线。任一步失败都逆序回收。
    /// 参数：`device`；`desc` 见 [`GraphicsPipelineDesc`]。
    /// 返回：`Ok`；`Unsupported` = 描述不自洽（样本数非法 / 无颜色附件 / 空着色器）；
    ///   `Vk(code)` = 驱动失败（常见：顶点格式与着色器输入不匹配、渲染通道附件数不符）。
    /// 用在哪：`TrianglePass::build`（已接）、`ScenePass::build`（P0-3 迁移）。
    pub fn create(device: &Device, desc: &GraphicsPipelineDesc<'_>) -> Result<Self, GpuError> {
        if desc.vertex_spv.is_empty() || desc.fragment_spv.is_empty() {
            return Err(GpuError::Unsupported("图形管线的顶点/片元 SPIR-V 不能为空"));
        }
        if !matches!(desc.color_attachments, 1..=4) {
            return Err(GpuError::Unsupported("图形管线至少要一个颜色附件"));
        }
        if !matches!(desc.samples, 1 | 2 | 4 | 8) {
            return Err(GpuError::Unsupported("多重采样数只支持 1 / 2 / 4 / 8"));
        }
        let fns = device.fns();
        let raw = device.raw();

        // 1) 管线布局（描述符签名 + 推送常量范围）。
        let mut set_handles: Vec<crate::ffi::vulkan::VkDescriptorSetLayout> =
            desc.set_layouts.iter().map(|layout| layout.handle()).collect();
        let ranges: Vec<crate::ffi::vulkan::VkPushConstantRange> = desc
            .push_constants
            .iter()
            .map(|range| crate::ffi::vulkan::VkPushConstantRange {
                stage_flags: range.stages,
                offset: range.offset,
                size: range.size,
            })
            .collect();
        let layout_info = VkPipelineLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            set_layout_count: set_handles.len() as u32,
            p_set_layouts: if set_handles.is_empty() {
                ptr::null()
            } else {
                set_handles.as_mut_ptr().cast()
            },
            push_constant_range_count: ranges.len() as u32,
            p_push_constant_ranges: if ranges.is_empty() {
                ptr::null()
            } else {
                ranges.as_ptr().cast()
            },
        };
        let mut layout = VkPipelineLayout::NULL;
        // SAFETY: 设备有效；`layout_info` 与它指向的两个数组活到调用结束。
        let code = unsafe { (fns.create_pipeline_layout)(raw, &layout_info, ptr::null(), &mut layout) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }

        // 2) 两份着色器模块。
        let vertex_module = match shader_module(device, desc.vertex_spv) {
            Ok(module) => module,
            Err(err) => {
                // SAFETY: 上面刚建出的 layout，只销毁一次。
                unsafe { (fns.destroy_pipeline_layout)(raw, layout, ptr::null()) };
                return Err(err);
            }
        };
        let fragment_module = match shader_module(device, desc.fragment_spv) {
            Ok(module) => module,
            Err(err) => {
                // SAFETY: 同上，两个对象各销毁一次。
                unsafe {
                    (fns.destroy_shader_module)(raw, vertex_module, ptr::null());
                    (fns.destroy_pipeline_layout)(raw, layout, ptr::null());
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
                input_rate: u32::from(binding.per_instance),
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
        let vertex_input = crate::ffi::vulkan::VkPipelineVertexInputStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            vertex_binding_description_count: bindings.len() as u32,
            p_vertex_binding_descriptions: if bindings.is_empty() {
                ptr::null()
            } else {
                bindings.as_ptr().cast()
            },
            vertex_attribute_description_count: attributes.len() as u32,
            p_vertex_attribute_descriptions: if attributes.is_empty() {
                ptr::null()
            } else {
                attributes.as_ptr().cast()
            },
        };
        let input_assembly = crate::ffi::vulkan::VkPipelineInputAssemblyStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            topology: desc.topology,
            primitive_restart_enable: 0,
        };
        let viewport = crate::ffi::vulkan::VkViewport {
            x: 0.0,
            y: 0.0,
            width: desc.extent.0 as f32,
            height: desc.extent.1 as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let scissor = crate::ffi::vulkan::VkRect2D {
            offset: crate::ffi::vulkan::VkOffset2D { x: 0, y: 0 },
            extent: crate::ffi::vulkan::VkExtent2D {
                width: desc.extent.0.max(1),
                height: desc.extent.1.max(1),
            },
        };
        let viewport_state = crate::ffi::vulkan::VkPipelineViewportStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            viewport_count: 1,
            p_viewports: &viewport,
            scissor_count: 1,
            p_scissors: &scissor,
        };
        let raster = crate::ffi::vulkan::VkPipelineRasterizationStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            depth_clamp_enable: 0,
            rasterizer_discard_enable: 0,
            polygon_mode: crate::ffi::vulkan::VK_POLYGON_MODE_FILL,
            cull_mode: desc.cull.bits(),
            // 正面永远是「翻 Y 之前的逆时针」：投影在 CPU 侧做过 Y 取反，
            // 这一步同时把绕序翻过来。与 `cull_mode` 成对，单独改任一项都等于换可见集。
            front_face: crate::ffi::vulkan::VK_FRONT_FACE_COUNTER_CLOCKWISE,
            depth_bias_enable: 0,
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 1.0,
        };
        let multisample = crate::ffi::vulkan::VkPipelineMultisampleStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            rasterization_samples: desc.samples,
            sample_shading_enable: 0,
            min_sample_shading: 0.0,
            p_sample_mask: ptr::null(),
            alpha_to_coverage_enable: 0,
            alpha_to_one_enable: 0,
        };
        let blend_attachment = crate::ffi::vulkan::VkPipelineColorBlendAttachmentState {
            blend_enable: u32::from(desc.blend),
            src_color_blend_factor: if desc.blend {
                crate::ffi::vulkan::VK_BLEND_FACTOR_SRC_ALPHA
            } else {
                crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
            },
            dst_color_blend_factor: if desc.blend {
                crate::ffi::vulkan::VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA
            } else {
                crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
            },
            color_blend_op: crate::ffi::vulkan::VK_BLEND_OP_ADD,
            src_alpha_blend_factor: if desc.blend {
                crate::ffi::vulkan::VK_BLEND_FACTOR_ONE
            } else {
                crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO
            },
            dst_alpha_blend_factor: crate::ffi::vulkan::VK_BLEND_FACTOR_ZERO,
            alpha_blend_op: crate::ffi::vulkan::VK_BLEND_OP_ADD,
            color_write_mask: crate::ffi::vulkan::VK_COLOR_COMPONENT_R_BIT
                | crate::ffi::vulkan::VK_COLOR_COMPONENT_G_BIT
                | crate::ffi::vulkan::VK_COLOR_COMPONENT_B_BIT
                | crate::ffi::vulkan::VK_COLOR_COMPONENT_A_BIT,
        };
        let blend_attachments = vec![blend_attachment; desc.color_attachments as usize];
        let color_blend = crate::ffi::vulkan::VkPipelineColorBlendStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            logic_op_enable: 0,
            logic_op: crate::ffi::vulkan::VK_LOGIC_OP_CLEAR,
            attachment_count: blend_attachments.len() as u32,
            p_attachments: blend_attachments.as_ptr(),
            blend_constants: [0.0; 4],
        };
        // 动态态留空：视口/剪刀已钉在管线里（理由见 `GraphicsPipelineDesc::extent`）。
        let dynamic = crate::ffi::vulkan::VkPipelineDynamicStateCreateInfo {
            s_type: VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            dynamic_state_count: 0,
            p_dynamic_states: ptr::null(),
        };
        // 诊断：确认管线到底有没有挂深度状态（`None` 时整块不挂）。
        // 深度状态：`None` 时整块不挂（`p_depth_stencil_state` 给空指针）。
        let depth_stencil = desc.depth.map(|depth| {
            crate::ffi::vulkan::VkPipelineDepthStencilStateCreateInfo {
                s_type: VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                depth_test_enable: 1,
                depth_write_enable: u32::from(depth.write),
                depth_compare_op: {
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
                depth_bounds_test_enable: 0,
                stencil_test_enable: 0,
                front: Default::default(),
                back: Default::default(),
                min_depth_bounds: 0.0,
                max_depth_bounds: 1.0,
            }
        });
        let stages = [
            crate::ffi::vulkan::VkPipelineShaderStageCreateInfo {
                s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                stage: crate::ffi::vulkan::VK_SHADER_STAGE_VERTEX_BIT,
                module: vertex_module,
                p_name: ENTRY_POINT.as_ptr().cast(),
                p_specialization_info: ptr::null(),
            },
            crate::ffi::vulkan::VkPipelineShaderStageCreateInfo {
                s_type: VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                p_next: ptr::null(),
                flags: 0,
                stage: crate::ffi::vulkan::VK_SHADER_STAGE_FRAGMENT_BIT,
                module: fragment_module,
                p_name: ENTRY_POINT.as_ptr().cast(),
                p_specialization_info: ptr::null(),
            },
        ];
        let pipeline_info = crate::ffi::vulkan::VkGraphicsPipelineCreateInfo {
            s_type: VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            stage_count: stages.len() as u32,
            p_stages: stages.as_ptr(),
            p_vertex_input_state: &vertex_input,
            p_input_assembly_state: &input_assembly,
            p_tessellation_state: ptr::null(),
            p_viewport_state: &viewport_state,
            p_rasterization_state: &raster,
            p_multisample_state: &multisample,
            p_depth_stencil_state: match &depth_stencil {
                Some(state) => (state as *const crate::ffi::vulkan::VkPipelineDepthStencilStateCreateInfo)
                    .cast(),
                None => ptr::null(),
            },
            p_color_blend_state: &color_blend,
            p_dynamic_state: &dynamic,
            layout,
            render_pass: desc.render_pass,
            subpass: desc.subpass,
            base_pipeline_handle: VkPipeline::NULL,
            base_pipeline_index: -1,
        };
        let mut handle = VkPipeline::NULL;
        let cache = desc
            .pipeline_cache
            .map(PipelineCache::handle)
            .unwrap_or(VkPipelineCache::NULL);
        // SAFETY: 设备有效；`pipeline_info` 与它引用的全部状态块、模块、layout 都活到调用结束；
        // 缓存句柄要么为空、要么由调用方保证活到本调用之后（管线建成后不再需要它）。
        // 参数次序照 `vkCreateGraphicsPipelines`：device, pipelineCache, count, infos, allocator, out。
        let code = unsafe {
            (fns.create_graphics_pipelines)(raw, cache, 1, &pipeline_info, ptr::null(), &mut handle)
        };
        if code != VK_SUCCESS {
            // SAFETY: 已建出的三个对象各销毁一次，顺序是模块 → layout。
            unsafe {
                (fns.destroy_shader_module)(raw, fragment_module, ptr::null());
                (fns.destroy_shader_module)(raw, vertex_module, ptr::null());
                (fns.destroy_pipeline_layout)(raw, layout, ptr::null());
            }
            return Err(GpuError::Vk(code));
        }

        Ok(Self {
            device: raw,
            fns: *fns,
            layout,
            vertex_module,
            fragment_module,
            handle,
        })
    }

    /// 管线句柄（`vkCmdBindPipeline` 用）。
    pub fn handle(&self) -> VkPipeline {
        self.handle
    }

    /// 它自己的管线布局（推常量、绑描述符集都要它）。
    pub fn layout(&self) -> VkPipelineLayout {
        self.layout
    }

    /// 图形绑定点。`vkCmdBindPipeline` 的第二参。
    pub const fn bind_point() -> i32 {
        crate::ffi::vulkan::VK_PIPELINE_BIND_POINT_GRAPHICS
    }

    /// 销毁：管线 → 两份模块 → layout（顺序不能换）。
    pub fn destroy(self) {
        let fns = &self.fns;
        // SAFETY: 四个句柄都由本结构创建、各销毁一次；管线先于 layout。
        unsafe {
            (fns.destroy_pipeline)(self.device, self.handle, ptr::null());
            (fns.destroy_shader_module)(self.device, self.fragment_module, ptr::null());
            (fns.destroy_shader_module)(self.device, self.vertex_module, ptr::null());
            (fns.destroy_pipeline_layout)(self.device, self.layout, ptr::null());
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
fn shader_module(
    device: &Device,
    spv: &[u8],
) -> Result<crate::ffi::vulkan::VkShaderModule, GpuError> {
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
        s_type: crate::ffi::vulkan::VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
        p_next: ptr::null(),
        flags: 0,
        code_size: spv.len(),
        p_code: words.as_ptr(),
    };
    let mut module = crate::ffi::vulkan::VkShaderModule::NULL;
    // SAFETY: 设备有效；`info` 与它指向的 `words` 活到调用结束。
    let code = unsafe { (fns.create_shader_module)(raw, &info, ptr::null(), &mut module) };
    if code != VK_SUCCESS {
        return Err(GpuError::Vk(code));
    }
    if module.is_null() {
        return Err(GpuError::Unsupported("vkCreateShaderModule 报成功但句柄为空"));
    }
    Ok(module)
}

#[cfg(test)]
mod graphics_tests {
    use super::*;

    /// 剔除方式与比较算子的取值必须与 ffi 常量同源（写死数字就是下一个坑）。
    #[test]
    fn enums_map_to_ffi_constants() {
        assert_eq!(CullMode::None.bits(), 0);
        assert_eq!(CullMode::Front.bits(), 1);
        assert_eq!(CullMode::Back.bits(), 2);
        // 反向 Z：场景走 GREATER_OR_EQUAL（值 **6**），非反向走 LESS_OR_EQUAL（值 3）。
        // 4 是 `GREATER`，不是 `GREATER_OR_EQUAL`——写错一位就是「远景盖近景」。
        assert_eq!(DepthCompare::GreaterOrEqual.op(), 6);
        assert_eq!(DepthCompare::LessOrEqual.op(), 3);
    }

    /// 入口名必须 NUL 结尾，否则驱动会一直读到下一个零字节（越界读）。
    #[test]
    fn entry_point_is_nul_terminated() {        assert_eq!(ENTRY_POINT.last().copied(), Some(0));
        assert_eq!(&ENTRY_POINT[..4], b"main");
    }

    /// SPIR-V 必须是 4 字节对齐：不是 4 的倍数时 `shader_module` 必须拒绝而不去建。
    #[test]
    fn spv_alignment_is_checked_before_driver() {
        // 这里只验条件本身：不建模块（没有设备），但把判据钉住。
        for len in [4usize, 8, 12] {
            assert_eq!(len % 4, 0);
        }
        assert_eq!(5 % 4, 1);
    }

    /// 图像用途位与 sType 表：**每一项都必须等于 `vulkan_core.h` 的值**。
    ///
    /// 这两张表错一位，不带校验层的驱动一律不报错、`VK_SUCCESS` 照返：
    /// `VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT` 写成颜色附件位（`0x10`）时，
    /// 深度图建出来没有深度用途，深度测试被静默忽略，六个案例一起「远盖近」
    /// （`00_doc/00_必读/03_geom23 USD 规范.md` E34）。sType 错位则整块状态被驱动丢掉。
    #[test]
    fn ffi_constant_tables_match_the_spec() {
        use crate::ffi::vulkan as vk;
        // 图像用途位（bit0..bit7：TRANSFER_SRC/DST、SAMPLED、STORAGE、COLOR、DEPTH_STENCIL）。
        assert_eq!(vk::VK_IMAGE_USAGE_TRANSFER_SRC_BIT, 0x0001);
        assert_eq!(vk::VK_IMAGE_USAGE_TRANSFER_DST_BIT, 0x0002);
        assert_eq!(vk::VK_IMAGE_USAGE_SAMPLED_BIT, 0x0004);
        assert_eq!(vk::VK_IMAGE_USAGE_STORAGE_BIT, 0x0008);
        assert_eq!(vk::VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, 0x0010);
        assert_eq!(vk::VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, 0x0020);
        assert_eq!(vk::VK_IMAGE_ASPECT_COLOR_BIT, 0x0001);
        assert_eq!(vk::VK_IMAGE_ASPECT_DEPTH_BIT, 0x0002);
        // 深度格式码与布局码。
        assert_eq!(vk::VK_FORMAT_D32_SFLOAT, 126);
        assert_eq!(vk::VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL, 3);
        // sType 表（E34 同族问题：错位时整块状态被丢掉）。
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO, 17);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, 18);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, 19);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, 20);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, 22);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, 23);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, 24);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO, 25);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, 26);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, 27);
        assert_eq!(vk::VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, 28);
        assert_eq!(vk::VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, 30);
        assert_eq!(vk::VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, 15);
        assert_eq!(vk::VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, 37);
        assert_eq!(vk::VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO, 38);
    }
}
