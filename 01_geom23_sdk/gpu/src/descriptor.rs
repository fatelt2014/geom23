// USD 符合性待核：未过契约 §21 三闸
//! 是什么：描述符布局、池、集与更新。
//! 参数和返回：布局与池的创建、集的分配与写描述符。
//! 一般用法：每帧更新的常量缓冲走动态偏移，避免重建集。
//! 用在案例：3D 案例 的材质与相机参数

use core::ptr;

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkBuffer, VkDescriptorBufferInfo, VkDescriptorPool, VkDescriptorPoolCreateInfo,
    VkDescriptorPoolSize, VkDescriptorSet, VkDescriptorSetAllocateInfo, VkDescriptorSetLayout,
    VkDescriptorSetLayoutBinding, VkDescriptorSetLayoutCreateInfo, VkDevice,
    VkWriteDescriptorSet, VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT,
    VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
    VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
    VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,
    VK_SHADER_STAGE_COMPUTE_BIT, VK_SHADER_STAGE_VERTEX_BIT, VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
    VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
    VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, VK_SUCCESS, VK_WHOLE_SIZE,
};
use crate::GpuError;

/// 描述符种类：缓冲两类 + 纹理三类。
///
/// 五类齐全之后再没有任何「其它类型」的兜底——`BindingDesc` / `DescriptorPool` / `write_*`
/// 三处都只认这里列出的值，新增一类就必须三处一起改（编译期会挡住忘改的那处）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorKind {
    UniformBuffer,
    StorageBuffer,
    /// 采样图 + 采样器合一（贴图、阴影图最常见的用法）。
    CombinedImageSampler,
    /// 只采样图（采样器另绑，或走不可变采样器）。
    SampledImage,
    /// 可读写的存储图（后处理、计算着色器写出）。
    StorageImage,
}

impl DescriptorKind {
    /// `VkDescriptorType` 值（布局、池、更新三处必须同源，所以只在这里翻一次）。
    pub const fn vk_type(self) -> i32 {
        match self {
            Self::UniformBuffer => VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,
            Self::StorageBuffer => VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
            Self::CombinedImageSampler => VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,
            Self::SampledImage => VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE,
            Self::StorageImage => VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
        }
    }

    /// 这一种是不是纹理类（决定 `write_*` 该填 `p_image_info` 还是 `p_buffer_info`）。
    pub const fn is_image(self) -> bool {
        matches!(
            self,
            Self::CombinedImageSampler | Self::SampledImage | Self::StorageImage
        )
    }
}

/// 一条绑定声明（布局创建时按它建）。
#[derive(Clone, Copy, Debug)]
pub struct BindingDesc {
    pub binding: u32,
    pub kind: DescriptorKind,
    pub count: u32,
    /// 这条绑定对哪些阶段可见（`VkShaderStageFlags`）。**必须**是真正读它的那些阶段：
    /// 声明成计算阶段而由顶点阶段读，驱动不会报错，只是读到的全零。
    pub stage: i32,
}

impl BindingDesc {
    /// 单个绑定的构造（`count = 1` 是绝大多数情况）——**计算阶段可见**（compute 的 SSBO 口径）。
    pub const fn one(binding: u32, kind: DescriptorKind) -> Self {
        Self {
            binding,
            kind,
            count: 1,
            stage: VK_SHADER_STAGE_COMPUTE_BIT,
        }
    }

    /// 图形管线（顶点阶段）可见的单条绑定：灯表 UBO 走这条。
    ///
    /// 为什么是 `VERTEX` 而不是 `VERTEX | FRAGMENT`：本仓的场景着色全在顶点阶段
    /// （片元只做 sRGB 编码），多声明一个阶段不会更对，只会掩盖「谁在读」。
    pub const fn vertex(binding: u32, kind: DescriptorKind) -> Self {
        Self {
            binding,
            kind,
            count: 1,
            stage: VK_SHADER_STAGE_VERTEX_BIT,
        }
    }

    /// 计算阶段可见的 `VkDescriptorSetLayoutBinding`。
    fn to_vk(self) -> VkDescriptorSetLayoutBinding {
        VkDescriptorSetLayoutBinding {
            binding: self.binding,
            descriptor_type: self.kind.vk_type(),
            descriptor_count: self.count,
            stage_flags: self.stage,
            p_immutable_samplers: ptr::null(),
        }
    }
}

/// 描述符集布局。
pub struct DescriptorSetLayout {
    handle: VkDescriptorSetLayout,
    device: VkDevice,
    fns: DeviceFns,
}

impl DescriptorSetLayout {
    /// 是什么：按绑定表建布局。
    /// 参数：`device`；`bindings` 每条 = (binding 号, 种类, 个数)。
    /// 返回：`Ok`；`Unsupported` = 空表；`Vk(code)` = 创建失败码。
    /// 用在哪：`PipelineLayout::create` 的入参；`DescriptorPool::allocate` 的模板。
    pub fn create(device: &Device, bindings: &[BindingDesc]) -> Result<Self, GpuError> {
        if bindings.is_empty() {
            return Err(GpuError::Unsupported("描述符布局至少要有一条绑定"));
        }
        let vk_bindings: Vec<VkDescriptorSetLayoutBinding> =
            bindings.iter().map(|binding| binding.to_vk()).collect();
        let info = VkDescriptorSetLayoutCreateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            binding_count: vk_bindings.len() as u32,
            p_bindings: vk_bindings.as_ptr(),
        };
        let mut handle = VkDescriptorSetLayout::NULL;
        let fns = device.fns();
        // SAFETY: `info` 与 `vk_bindings` 都在本栈上活到调用结束（32 / 24 字节有断言）；
        // `handle` 是合法出参。
        let code =
            unsafe { (fns.create_descriptor_set_layout)(device.raw(), &info, ptr::null(), &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkCreateDescriptorSetLayout 报成功但句柄为空"));
        }
        Ok(Self {
            handle,
            device: device.raw(),
            fns: *fns,
        })
    }

    /// 底层句柄（建管线布局、分配集时用）。
    pub fn handle(&self) -> VkDescriptorSetLayout {
        self.handle
    }

    /// 是什么：销毁布局。**必须晚于所有用到它的池与管线布局**。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：收尾路径。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且未销毁过。
        unsafe { (self.fns.destroy_descriptor_set_layout)(self.device, self.handle, ptr::null()) };
    }
}

/// 描述符池（集的分配器，同时决定「能同时存在几个集」）。
pub struct DescriptorPool {
    handle: VkDescriptorPool,
    device: VkDevice,
    fns: DeviceFns,
}

impl DescriptorPool {
    /// 是什么：建池。
    /// 参数：`device`；`max_sets` 池里最多几个集；`sizes` 每种描述符各要几个。
    /// 返回：`Ok`；`Unsupported` = `max_sets = 0`；`Vk(code)` = 创建失败码。
    /// 用在哪：`DescriptorPool::allocate`；一个 compute 通路建一个池就够。
    pub fn create(
        device: &Device,
        max_sets: u32,
        sizes: &[(DescriptorKind, u32)],
    ) -> Result<Self, GpuError> {
        if max_sets == 0 {
            return Err(GpuError::Unsupported("描述符池 max_sets 不能为 0"));
        }
        let vk_sizes: Vec<VkDescriptorPoolSize> = sizes
            .iter()
            .map(|(kind, count)| VkDescriptorPoolSize {
                descriptor_type: kind.vk_type(),
                descriptor_count: *count,
            })
            .collect();
        let info = VkDescriptorPoolCreateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO,
            p_next: ptr::null(),
            flags: VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT,
            max_sets,
            pool_size_count: vk_sizes.len() as u32,
            p_pool_sizes: vk_sizes.as_ptr(),
        };
        let mut handle = VkDescriptorPool::NULL;
        let fns = device.fns();
        // SAFETY: `info` / `vk_sizes` 活到调用结束（40 / 8 字节有断言）；`handle` 合法出参。
        let code = unsafe { (fns.create_descriptor_pool)(device.raw(), &info, ptr::null(), &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkCreateDescriptorPool 报成功但句柄为空"));
        }
        Ok(Self {
            handle,
            device: device.raw(),
            fns: *fns,
        })
    }

    /// 是什么：从池里按布局分配一个集。
    /// 参数：`layout` 模板。
    /// 返回：`Ok(DescriptorSet)`；`Vk(code)` = 分配失败码（池满了报 `-12`）。
    /// 用在哪：`vkCmdBindDescriptorSets` 之前。
    pub fn allocate(&self, layout: &DescriptorSetLayout) -> Result<DescriptorSet, GpuError> {
        let layouts = [layout.handle()];
        let info = VkDescriptorSetAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO,
            p_next: ptr::null(),
            descriptor_pool: self.handle,
            descriptor_set_count: 1,
            p_set_layouts: layouts.as_ptr(),
        };
        let mut handle = VkDescriptorSet::NULL;
        // SAFETY: `info` 与 `layouts` 活到调用结束（40 字节有断言）；池句柄有效。
        let code = unsafe { (self.fns.allocate_descriptor_sets)(self.device, &info, &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkAllocateDescriptorSets 报成功但句柄为空"));
        }
        Ok(DescriptorSet {
            handle,
            device: self.device,
            fns: self.fns,
        })
    }

    /// 是什么：销毁池（**连带销毁池里所有集**）。
    /// 参数：`self`（按值）。
    /// 返回：无。
    /// 用在哪：收尾路径，必须晚于用到这些集的命令提交完成。
    pub fn destroy(self) {
        // SAFETY: 句柄由本结构创建且未销毁过；游离的 `DescriptorSet` 随池一起消失。
        unsafe { (self.fns.destroy_descriptor_pool)(self.device, self.handle, ptr::null()) };
    }
}

/// 描述符集（一个绑定表的具体实例化）。
pub struct DescriptorSet {
    handle: VkDescriptorSet,
    device: VkDevice,
    fns: DeviceFns,
}

impl DescriptorSet {
    /// 是什么：把一个缓冲写到某个绑定上（`vkUpdateDescriptorSets` 一条）。
    /// 参数：`binding` 绑定号（与着色器里的 `layout(set=0, binding=n)` 对齐）；
    ///   `buffer` 缓冲句柄；`offset` 起始字节；`range` 字节数（`VK_WHOLE_SIZE` = 指向整段）；
    ///   `kind` 描述符种类——**必须与建布局时的 `BindingDesc.kind` 相等**。
    /// 返回：无（`vkUpdateDescriptorSets` 不返回错误码，字段写错由校验层抓）。
    /// 用在哪：`dispatch` / 场景绘制之前把 SSBO、UBO 绑上。
    pub fn write_buffer_as(
        &self,
        binding: u32,
        buffer: VkBuffer,
        offset: u64,
        range: u64,
        kind: DescriptorKind,
    ) {
        let buffer_info = VkDescriptorBufferInfo {
            buffer,
            offset,
            range,
        };
        let write = VkWriteDescriptorSet {
            s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
            p_next: ptr::null(),
            dst_set: self.handle,
            dst_binding: binding,
            dst_array_element: 0,
            descriptor_count: 1,
            descriptor_type: kind.vk_type(),
            p_image_info: ptr::null(),
            p_buffer_info: &buffer_info,
            p_texel_buffer_view: ptr::null(),
        };
        // SAFETY: `write` 与 `buffer_info` 活到调用结束（64 / 24 字节有断言）；镜像/拷贝计数为 0。
        unsafe { (self.fns.update_descriptor_sets)(self.device, 1, &write, 0, ptr::null()) };
    }

    /// 同 [`Self::write_buffer_as`]，种类固定 `StorageBuffer`（compute 的 SSBO 口径）。
    pub fn write_buffer(&self, binding: u32, buffer: VkBuffer, offset: u64, range: u64) {
        self.write_buffer_as(binding, buffer, offset, range, DescriptorKind::StorageBuffer);
    }

    /// 底层句柄（`vkCmdBindDescriptorSets` 用）。
    pub fn handle(&self) -> VkDescriptorSet {
        self.handle
    }

    /// 整段绑定（`range = VK_WHOLE_SIZE` 的常见写法）。
    pub fn write_whole_buffer(&self, binding: u32, buffer: VkBuffer) {
        self.write_buffer(binding, buffer, 0, VK_WHOLE_SIZE);
    }

    /// 是什么：把「图像视图 + 采样器」写到某个绑定上（纹理侧描述符，`vkUpdateDescriptorSets` 一条）。
    /// 参数：`binding` 绑定号（与着色器里 `layout(binding = n)` 对齐）；
    ///   `image` 已是 `VkDescriptorImageInfo`（用 [`crate::texture::descriptor_image`] 现造）。
    /// 返回：无。
    /// 用在哪：贴图 / 阴影图 / 后处理中间结果进描述符时。
    ///
    /// 为什么必须与布局的类型一致：`COMBINED_IMAGE_SAMPLER` 的布局若声明成 `SAMPLED_IMAGE`
    /// 或 `STORAGE_IMAGE`，驱动在**某些实现**上会静默不绑（画面全黑、校验层才报），
    /// 所以类型由调用方在建布局时定、写入时原样用，不在本函数里猜。
    pub fn write_image(
        &self,
        binding: u32,
        image: crate::ffi::vulkan::VkDescriptorImageInfo,
        kind: DescriptorKind,
    ) {
        let write = VkWriteDescriptorSet {
            s_type: VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
            p_next: ptr::null(),
            dst_set: self.handle,
            dst_binding: binding,
            dst_array_element: 0,
            descriptor_count: 1,
            descriptor_type: kind.vk_type(),
            p_image_info: (&image as *const crate::ffi::vulkan::VkDescriptorImageInfo).cast(),
            p_buffer_info: ptr::null(),
            p_texel_buffer_view: ptr::null(),
        };
        // SAFETY: `write` 与 `image` 活到调用结束（64 / 24 字节有断言）；镜像/拷贝计数为 0。
        unsafe { (self.fns.update_descriptor_sets)(self.device, 1, &write, 0, ptr::null()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::vulkan::{
        VkDescriptorPoolCreateInfo, VkDescriptorSetLayoutCreateInfo, VkDescriptorSetLayoutBinding,
        VkWriteDescriptorSet,
    };

    /// 三种结构体的大小是驱动按偏移解读的，写错一位就是「创建成功但绑到别处」。
    #[test]
    fn descriptor_struct_sizes_are_pinned() {
        assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutBinding>(), 24);
        assert_eq!(core::mem::size_of::<VkDescriptorSetLayoutCreateInfo>(), 32);
        assert_eq!(core::mem::size_of::<VkDescriptorPoolCreateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDescriptorSetAllocateInfo>(), 40);
        assert_eq!(core::mem::size_of::<VkDescriptorBufferInfo>(), 24);
        assert_eq!(core::mem::size_of::<VkWriteDescriptorSet>(), 64);
    }

    /// 种类到 `VkDescriptorType` 的翻译必须与 Vulkan 头一致（6 / 7 相邻但不相同）。
    #[test]
    fn descriptor_kinds_map_to_vulkan_types() {
        assert_eq!(DescriptorKind::UniformBuffer.vk_type(), 6);
        assert_eq!(DescriptorKind::StorageBuffer.vk_type(), 7);
    }

    /// 绑定声明的阶段位必须与「谁真的读它」一致：compute 一条、顶点一条，互不重叠。
    ///
    /// 这条测试是「灯表 UBO 进顶点阶段」踩出来的：阶段位写死计算阶段时，驱动不报错，
    /// 顶点着色器读到的全零 ⇒ 灯全灭（画面只剩环境项），查起来像着色器算错。
    #[test]
    fn bindings_declare_the_stage_that_reads_them() {
        let compute = BindingDesc::one(1, DescriptorKind::StorageBuffer).to_vk();
        assert_eq!(compute.binding, 1);
        assert_eq!(compute.descriptor_count, 1);
        assert_eq!(compute.stage_flags & VK_SHADER_STAGE_COMPUTE_BIT, VK_SHADER_STAGE_COMPUTE_BIT);
        assert_eq!(compute.stage_flags & VK_SHADER_STAGE_VERTEX_BIT, 0);

        let vertex = BindingDesc::vertex(0, DescriptorKind::UniformBuffer).to_vk();
        assert_eq!(vertex.binding, 0);
        assert_eq!(vertex.descriptor_type, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER);
        assert_eq!(vertex.stage_flags & VK_SHADER_STAGE_VERTEX_BIT, VK_SHADER_STAGE_VERTEX_BIT);
        assert_eq!(vertex.stage_flags & VK_SHADER_STAGE_COMPUTE_BIT, 0);
    }
}