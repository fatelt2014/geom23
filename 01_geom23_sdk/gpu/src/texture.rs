// USD 符合性待核：未过契约 §21 三闸
//! 是什么：纹理资源与配套对象——`Texture`（图 + 显存）、`TextureView`（视图）、`Sampler`（采样器），
//!   加上格式 / 描述 / 行距这些纯计算件。
//! 参数和返回：`Format` 枚举；`TextureDesc{extent, format, usage}`；`SamplerDesc{filter, address, anisotropy}`；
//!   `Texture::new` / `Texture::new_depth` 建图；`Texture::view` 建视图；`Sampler::create` 建采样器。
//! 一般用法：图与视图分开建（一张图可以有多个视图：颜色读、深度读、mip 切片）；
//!   同参数采样器可共用一份（按 `SamplerDesc` 缓存）。
//! 用在案例：3D 案例 的贴图与深度目标
//!
//! # 为什么把「图 / 视图 / 采样器」三件分开
//! Vulkan 里它们是三个独立对象，销毁顺序也各自独立；把三者塞进一个 `Texture` 会在
//! 「同一张图要两种视图」时立刻僵住（P0-3 的 pass 就要颜色读 + 深度读两种视图）。
//! 所以这里的分法是**跟着 Vulkan 的对象走**，而不是跟着「看起来像一张贴图」走。

use core::fmt;
use std::ptr;

use geom23_core::mem::align::align_up;

use crate::device::Device;
use crate::ffi::vulkan::{
    VkComponentMapping, VkDescriptorImageInfo, VkDeviceMemory, VkExtent3D, VkImage, VkImageCreateInfo,
    VkImageView, VkImageViewCreateInfo, VkImageSubresourceRange, VkMemoryAllocateInfo,
    VkMemoryRequirements, VkSampler, VkSamplerCreateInfo, VK_COMPONENT_SWIZZLE_IDENTITY,
    VK_FILTER_LINEAR, VK_FILTER_NEAREST, VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT,
    VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_OPTIMAL,
    VK_IMAGE_TYPE_2D,
    VK_IMAGE_VIEW_TYPE_2D, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, VK_IMAGE_USAGE_SAMPLED_BIT,
    VK_IMAGE_USAGE_STORAGE_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT, VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
    VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
    VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT, VK_SAMPLER_ADDRESS_MODE_REPEAT,
    VK_SAMPLER_MIPMAP_MODE_LINEAR, VK_SAMPLER_MIPMAP_MODE_NEAREST,
    VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, VK_SUCCESS,
};
use crate::GpuError;

/// 纹理格式（未压缩与深度）。**sRGB 与线性分开定义**，不做运行时自动转换。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Rgba8Unorm,
    Rgba8Srgb,
    Bgra8Unorm,
    Bgra8Srgb,
    R8Unorm,
    Rg8Unorm,
    Rgba16Float,
    Depth32Float,
    Depth24Stencil8,
}

impl Format {
    /// 每像素位数。
    ///
    /// **按通道数 × 通道位宽如实写**，不要拿「常用格式都是 32 位」去归并：
    /// `Rgba16Float` 是 4 × 16 = 64 位（HDR 目标、色调映射的中间缓冲都用它），
    /// 当成 32 位会让显存估算少一半，直接骗过预算检查。
    pub const fn bits_per_pixel(self) -> u16 {
        match self {
            Self::R8Unorm => 8,
            Self::Rg8Unorm => 16,
            Self::Rgba8Unorm | Self::Rgba8Srgb | Self::Bgra8Unorm | Self::Bgra8Srgb => 32,
            Self::Rgba16Float => 64,
            Self::Depth32Float => 32,
            // D24S8 在多数实现里按 32 位打包（24 位深度 + 8 位模板）。
            Self::Depth24Stencil8 => 32,
        }
    }

    /// 每像素字节数。`bits_per_pixel / 8`，所有格式的位宽都是 8 的整数倍。
    pub const fn bytes_per_pixel(self) -> u32 {
        (self.bits_per_pixel() / 8) as u32
    }

    /// 单个 mip 级的字节数（不考虑行对齐）。
    ///
    /// 显存估算只在这里算一次：`render::aa::msaa` / `ssaa` 的 `vram_bytes`
    /// 也走 [`bytes_for_bpp`]，三处各写一份 `w * h * bpp / 8` 的写法已收口。
    pub const fn extent_bytes(self, extent: (u32, u32)) -> u64 {
        bytes_for_bpp(extent, self.bits_per_pixel())
    }

    /// 是否是 sRGB 编码格式（采样时由硬件自动解码）。
    pub const fn is_srgb(self) -> bool {
        matches!(self, Self::Rgba8Srgb | Self::Bgra8Srgb)
    }

    /// 是否是深度 / 模板格式。
    pub const fn is_depth(self) -> bool {
        matches!(self, Self::Depth32Float | Self::Depth24Stencil8)
    }

    /// 能否作为渲染目标（颜色附件）。
    pub const fn is_color_renderable(self) -> bool {
        !self.is_depth() && !matches!(self, Self::R8Unorm | Self::Rg8Unorm)
    }
}

/// 一张图的字节数：`宽 × 高 × 每像素位数 / 8`。
///
/// 调用方先按采样数 / SSAA 倍率放大尺寸再调它，或对结果再乘倍数——两种写法都等价，
/// 因为这里只做「像素数 × 位宽 ÷ 8」这一件事。`u64` 先把尺寸抬上去再相乘，4K 的
/// 64 位格式（约 132 MB）与 8K 中间目标都不会溢出。
pub const fn bytes_for_bpp(extent: (u32, u32), bpp: u16) -> u64 {
    (extent.0 as u64) * (extent.1 as u64) * (bpp as u64) / 8
}

/// 纹理用途。可以组合（同一次创建既当采样源又当渲染目标）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureUsage(u32);

impl TextureUsage {
    pub const SAMPLED: Self = Self(1 << 0);
    pub const RENDER_TARGET: Self = Self(1 << 1);
    pub const STORAGE: Self = Self(1 << 2);
    pub const TRANSFER_SRC: Self = Self(1 << 3);
    pub const TRANSFER_DST: Self = Self(1 << 4);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 创建纹理的描述。
#[derive(Clone, Copy, Debug)]
pub struct TextureDesc {
    pub extent: (u32, u32, u32),
    pub format: Format,
    pub usage: TextureUsage,
    pub mip_levels: u32,
    pub samples: u32,
    pub label: Option<&'static str>,
}

impl TextureDesc {
    /// 2D 单级、单采样的常用形态。
    pub fn new_2d(width: u32, height: u32, format: Format, usage: TextureUsage) -> Self {
        Self {
            extent: (width, height, 1),
            format,
            usage,
            mip_levels: 1,
            samples: 1,
            label: None,
        }
    }

    pub fn with_mips(mut self, levels: u32) -> Self {
        self.mip_levels = levels;
        self
    }

    pub fn with_label(mut self, label: &'static str) -> Self {
        self.label = Some(label);
        self
    }

    /// 校验参数自洽（不查设备能力，那需要 `Caps`）。
    pub fn validate(&self) -> Result<(), TextureError> {
        let (w, h, d) = self.extent;
        if w == 0 || h == 0 || d == 0 {
            return Err(TextureError::EmptyExtent);
        }
        if self.mip_levels == 0 {
            return Err(TextureError::NoMipLevels);
        }
        let max_levels = mip_levels_for_extent(self.extent);
        if self.mip_levels > max_levels {
            return Err(TextureError::TooManyMipLevels {
                requested: self.mip_levels,
                max: max_levels,
            });
        }
        if !matches!(self.samples, 1 | 2 | 4 | 8) {
            return Err(TextureError::BadSampleCount {
                samples: self.samples,
            });
        }
        if self.samples > 1 && self.mip_levels > 1 {
            return Err(TextureError::MultisampledWithMips);
        }
        if self.usage.is_empty() {
            return Err(TextureError::NoUsage);
        }
        if self.format.is_depth() && !self.usage.contains(TextureUsage::RENDER_TARGET) {
            return Err(TextureError::DepthWithoutRenderTarget);
        }
        if self.usage.contains(TextureUsage::RENDER_TARGET)
            && !self.format.is_color_renderable()
            && !self.format.is_depth()
        {
            return Err(TextureError::FormatNotRenderable);
        }
        Ok(())
    }

    /// 全部 mip 级的字节数（含对齐前的精确值）。
    pub fn total_bytes(&self) -> u64 {
        let (w, h, _) = self.extent;
        (0..self.mip_levels)
            .map(|level| {
                let shift = level.min(31);
                let lw = (w >> shift).max(1);
                let lh = (h >> shift).max(1);
                // sdk · geom23_gpu::texture::Format::extent_bytes(extent: (u32, u32)) -> u64
                //   只做「像素数 × 每像素位宽 ÷ 8」，行对齐不含在内（对齐前的精确值）
                //   来源 01_geom23_sdk/gpu/src/texture.rs
                self.format.extent_bytes((lw, lh))
            })
            .sum()
    }
}

/// 完整 mip 链级数：`floor(log2(max(w,h,d))) + 1`。
pub fn mip_levels_for_extent(extent: (u32, u32, u32)) -> u32 {
    let max = extent.0.max(extent.1).max(extent.2).max(1);
    32 - max.leading_zeros()
}

/// 纹理参数错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureError {
    EmptyExtent,
    NoMipLevels,
    TooManyMipLevels { requested: u32, max: u32 },
    BadSampleCount { samples: u32 },
    MultisampledWithMips,
    NoUsage,
    DepthWithoutRenderTarget,
    FormatNotRenderable,
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyExtent => f.write_str("纹理尺寸不能为 0"),
            Self::NoMipLevels => f.write_str("mip 级数不能为 0"),
            Self::TooManyMipLevels { requested, max } => {
                write!(f, "mip 级数 {requested} 超过该尺寸的上限 {max}")
            }
            Self::BadSampleCount { samples } => {
                write!(f, "采样数 {samples} 非法（只支持 1/2/4/8）")
            }
            Self::MultisampledWithMips => f.write_str("多重采样纹理不能带 mip 链"),
            Self::NoUsage => f.write_str("必须至少指定一种用途"),
            Self::DepthWithoutRenderTarget => f.write_str("深度格式必须作为渲染目标创建"),
            Self::FormatNotRenderable => f.write_str("该格式不能作为颜色渲染目标"),
        }
    }
}

impl std::error::Error for TextureError {}

/// 过滤方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    Nearest,
    Linear,
}

/// 寻址模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressMode {
    ClampToEdge,
    Repeat,
    MirroredRepeat,
}

/// 采样器描述。按 `(filter, address, mipmap, anisotropy)` 缓存复用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SamplerDesc {
    pub mag_filter: Filter,
    pub min_filter: Filter,
    pub mipmap_mode: Filter,
    pub address_u: AddressMode,
    pub address_v: AddressMode,
    pub anisotropy: u16,
    /// 数据贴图（ID / 遮罩）必须走最近邻：线性过滤会插值出不存在的值。
    pub nearest_only_for_data: bool,
}

impl Default for SamplerDesc {
    fn default() -> Self {
        Self {
            mag_filter: Filter::Linear,
            min_filter: Filter::Linear,
            mipmap_mode: Filter::Linear,
            address_u: AddressMode::Repeat,
            address_v: AddressMode::Repeat,
            anisotropy: 1,
            nearest_only_for_data: false,
        }
    }
}

impl SamplerDesc {
    /// 数据贴图（ID / 高度 / 遮罩）的安全默认值：全部最近邻、夹边。
    pub fn for_data() -> Self {
        Self {
            mag_filter: Filter::Nearest,
            min_filter: Filter::Nearest,
            mipmap_mode: Filter::Nearest,
            address_u: AddressMode::ClampToEdge,
            address_v: AddressMode::ClampToEdge,
            anisotropy: 1,
            nearest_only_for_data: true,
        }
    }

    /// 是否用了各向异性过滤（`anisotropy > 1`）。
    pub fn uses_anisotropy(&self) -> bool {
        self.anisotropy > 1
    }
}

/// 行字节数 → 上传缓冲区里的行距（通常对齐到 256，部分驱动要求 `texel_block` 的倍数）。
pub fn row_pitch(row_bytes: u64, align: u64) -> u64 {
    let align = align.max(1) as usize;
    align_up(row_bytes as usize, align) as u64
}

// ===================== 资源对象：Texture / TextureView / Sampler =====================
//
// 三件分开的理由见文件头。这一段的全部 unsafe 都只做一件事：调一个 Vulkan 入口，
// 并把「哪一步失败、失败了要把已建的部分收回」写清。

impl Format {
    /// 对应的 Vulkan 格式码（`VkFormat`）。
    ///
    /// 手抄的是规范里的枚举编号，不是「按顺序数出来的」——所以逐条写全，
    /// 不写 `_ => 0`（那种兜底会让「新增格式忘改这里」变成静默画错颜色）。
    pub const fn vk_format(self) -> i32 {
        use crate::ffi::vulkan::{
            VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_D24_UNORM_S8_UINT,
            VK_FORMAT_D32_SFLOAT, VK_FORMAT_R16G16B16A16_SFLOAT, VK_FORMAT_R8G8B8A8_SRGB,
            VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8_UNORM,
        };
        match self {
            Self::Rgba8Unorm => VK_FORMAT_R8G8B8A8_UNORM,
            Self::Rgba8Srgb => VK_FORMAT_R8G8B8A8_SRGB,
            Self::Bgra8Unorm => VK_FORMAT_B8G8R8A8_UNORM,
            Self::Bgra8Srgb => VK_FORMAT_B8G8R8A8_SRGB,
            Self::R8Unorm => VK_FORMAT_R8_UNORM,
            Self::Rg8Unorm => VK_FORMAT_R8G8_UNORM,
            Self::Rgba16Float => VK_FORMAT_R16G16B16A16_SFLOAT,
            Self::Depth32Float => VK_FORMAT_D32_SFLOAT,
            Self::Depth24Stencil8 => VK_FORMAT_D24_UNORM_S8_UINT,
        }
    }

    /// 建视图 / 转布局时用的子资源 aspect 位。
    ///
    /// 深度格式必须给 `DEPTH`，给 `COLOR` 会 `vkCreateImageView` 直接报
    /// `VK_ERROR_FORMAT_NOT_SUPPORTED`——这个错很容易被读成「贴图格式不支持」，
    /// 其实是 aspect 写错了。
    pub const fn vk_aspect(self) -> u32 {
        if self.is_depth() {
            VK_IMAGE_ASPECT_DEPTH_BIT
        } else {
            VK_IMAGE_ASPECT_COLOR_BIT
        }
    }
}

impl TextureUsage {
    /// 转 Vulkan 的图像用途位。
    ///
    /// 深度格式的 `RENDER_TARGET` 走 `DEPTH_STENCIL_ATTACHMENT`——**它与
    /// `COLOR_ATTACHMENT` 的位值相同（都是 0x10）**，所以这里按格式分而不是按用途分，
    /// 否则「写法看着对、语义其实错」。
    pub const fn vk_bits(self, format: Format) -> u32 {
        let mut bits = 0u32;
        if self.contains(Self::SAMPLED) {
            bits |= VK_IMAGE_USAGE_SAMPLED_BIT;
        }
        if self.contains(Self::STORAGE) {
            bits |= VK_IMAGE_USAGE_STORAGE_BIT;
        }
        if self.contains(Self::TRANSFER_SRC) {
            bits |= VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
        }
        if self.contains(Self::TRANSFER_DST) {
            bits |= VK_IMAGE_USAGE_TRANSFER_DST_BIT;
        }
        if self.contains(Self::RENDER_TARGET) {
            bits |= if format.is_depth() {
                crate::ffi::vulkan::VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT
            } else {
                VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT
            };
        }
        bits
    }
}

/// 一张真实图像与它独占的显存（**不含视图**）。
///
/// 建出来就占住 `allocated_bytes`：这张图不参与跨图子分配（那个归 `buffer::BufferArena`
/// 管，图像的子分配要拼 `vkBindImageMemory2` 的别名规则，本仓还没到那一步）。
pub struct Texture {
    image: VkImage,
    memory: VkDeviceMemory,
    desc: TextureDesc,
    /// 驱动实际给的内存尺寸（`VkMemoryRequirements::size`，对齐后，通常大于 `total_bytes`）。
    allocated: u64,
}

impl Texture {
    /// 是什么：建图像 → 选内存类型 → 分配 → 绑定。四步里任一步失败都回收已建部分。
    /// 参数：`device` 逻辑设备；`desc` 已 `validate` 过的描述（这里会再校验一次）。
    /// 返回：`Ok(Texture)`；描述不自洽给 `Unsupported`，驱动失败给 `Vk(code)`。
    /// 用在哪：`Texture::new_depth`、离屏目标、贴图上传。
    pub fn new(device: &Device, desc: TextureDesc) -> Result<Self, GpuError> {
        if desc.validate().is_err() {
            return Err(GpuError::Unsupported(
                "纹理描述不自洽（尺寸为 0 / mip 级数超限 / 用途为空 / 深度图缺 RENDER_TARGET）",
            ));
        }
        let fns = device.fns();
        let raw = device.raw();
        let (w, h, d) = desc.extent;
        let create = VkImageCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image_type: VK_IMAGE_TYPE_2D,
            format: desc.format.vk_format(),
            extent: VkExtent3D {
                width: w,
                height: h,
                depth: d,
            },
            mip_levels: desc.mip_levels,
            array_layers: 1,
            samples: desc.samples as i32,
            tiling: VK_IMAGE_TILING_OPTIMAL,
            usage: desc.usage.vk_bits(desc.format),
            sharing_mode: 0,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
            initial_layout: VK_IMAGE_LAYOUT_UNDEFINED,
        };
        let mut image = VkImage::NULL;
        // SAFETY: `raw` 是本设备句柄；`create` 是本栈上的完整结构；`image` 是合法出参。
        let code = unsafe { (fns.create_image)(raw, &create, ptr::null(), &mut image) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if image.is_null() {
            return Err(GpuError::Unsupported("vkCreateImage 报成功但句柄为空"));
        }

        let mut requirements = VkMemoryRequirements::default();
        // SAFETY: `image` 刚建出来且有效；`requirements` 是合法出参。
        unsafe { (fns.get_image_memory_requirements)(raw, image, &mut requirements) };

        let Some(type_index) = pick_memory_type(device, &requirements) else {
            // SAFETY: `image` 有效且未绑定内存。
            unsafe { (fns.destroy_image)(raw, image, ptr::null()) };
            return Err(GpuError::Unsupported("找不到 DEVICE_LOCAL 内存类型"));
        };

        let alloc = VkMemoryAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            p_next: ptr::null(),
            allocation_size: requirements.size,
            memory_type_index: type_index,
        };
        let mut memory = VkDeviceMemory::NULL;
        // SAFETY: `alloc` 是本栈上的完整结构（32 字节有断言）；`memory` 是合法出参。
        let code = unsafe { (fns.allocate_memory)(raw, &alloc, ptr::null(), &mut memory) };
        if code != VK_SUCCESS || memory.is_null() {
            // SAFETY: `image` 有效且未绑定内存。
            unsafe { (fns.destroy_image)(raw, image, ptr::null()) };
            return Err(GpuError::Vk(code));
        }

        // SAFETY: `memory` 非空、大小 ≥ `requirements.size`；偏移 0 是唯一合法起点。
        let code = unsafe { (fns.bind_image_memory)(raw, image, memory, 0) };
        if code != VK_SUCCESS {
            // SAFETY: 绑定失败时图像与内存都还是独立的，两个都要回收。
            unsafe {
                (fns.free_memory)(raw, memory, ptr::null());
                (fns.destroy_image)(raw, image, ptr::null());
            }
            return Err(GpuError::Vk(code));
        }

        Ok(Self {
            image,
            memory,
            desc,
            allocated: requirements.size,
        })
    }

    /// 深度附件（`D32_SFLOAT`、单级、单样本、只作渲染目标）。
    ///
    /// 存在的意义：`depth::DepthTarget` 原来手抄了整整 130 行「建图 + 选内存 + 绑定」，
    /// 与这里逐字重复；收口之后那边只剩「建图 + 建视图」两句。
    pub fn new_depth(device: &Device, extent: (u32, u32)) -> Result<Self, GpuError> {
        Self::new(
            device,
            TextureDesc::new_2d(
                extent.0.max(1),
                extent.1.max(1),
                Format::Depth32Float,
                TextureUsage::RENDER_TARGET,
            ),
        )
    }

    /// 图像句柄（帧缓冲附件、屏障两端、拷贝两端都用它）。
    pub fn handle(&self) -> VkImage {
        self.image
    }

    /// 建视图时的描述（尺寸 / 格式 / mip 数）。
    pub fn desc(&self) -> &TextureDesc {
        &self.desc
    }

    /// 驱动实际分配的显存字节（面板的显存预算读这个，别用 `total_bytes`）。
    pub fn allocated_bytes(&self) -> u64 {
        self.allocated
    }

    /// 是什么：给这张图建一个视图。
    /// 参数：`device`；`aspect` 用 [`Format::vk_aspect`]；`mip_levels` 要覆盖的级数（1 = 只第 0 级）。
    /// 返回：`Ok(TextureView)`；驱动失败给 `Vk(code)`。
    /// 用在哪：`DepthTarget::create`（深度视图）、离屏目标的颜色视图、贴图的采样视图。
    pub fn view(&self, device: &Device, aspect: u32, mip_levels: u32) -> Result<TextureView, GpuError> {
        TextureView::create(device, self.image, self.desc.format, aspect, mip_levels)
    }

    /// 逆创建顺序销毁：先图后内存（视图必须先由调用方各自销毁或全部丢弃）。
    pub fn destroy(self, device: &Device) {
        let fns = device.fns();
        let raw = device.raw();
        // SAFETY: 两个句柄都由本结构持有、只销毁一次；绑定关系随图消失。
        unsafe {
            (fns.destroy_image)(raw, self.image, ptr::null());
            (fns.free_memory)(raw, self.memory, ptr::null());
        }
    }
}

/// 一张图像的视图（`VkImageView`）。
///
/// 交换链图像也走这里：它们的 `VkImage` **不归调用方销毁**，所以 `TextureView` 只管视图本身，
/// 谁持有图谁负责图的寿命——这条分界写进类型里，就不会出现「把交换链图一起 destroy」的惨案。
pub struct TextureView {
    view: VkImageView,
    format: i32,
}

impl TextureView {
    /// 是什么：给一张已有图像建 2D 视图（单层、`mip_levels` 级）。
    /// 参数：`image` 图像句柄；`format` 图像格式；`aspect` 子资源位；`mip_levels` 级数。
    /// 返回：`Ok`；失败原样上报。
    pub fn create(
        device: &Device,
        image: VkImage,
        format: Format,
        aspect: u32,
        mip_levels: u32,
    ) -> Result<Self, GpuError> {
        Self::create_with_vk_format(device, image, format.vk_format(), aspect, mip_levels)
    }

    /// 同 [`Self::create`]，但格式直接给 Vulkan 码。
    ///
    /// 交换链的格式是**驱动选的**（`VkSurfaceFormatKHR`），它可能落在 `Format` 枚举之外
    /// （比如 `A2B10G10R10`）。这种图不能硬塞进枚举，所以留这个入口：视图只关心
    /// 「用什么格式看这张图」，不关心调用方怎么描述它。
    pub fn create_with_vk_format(
        device: &Device,
        image: VkImage,
        vk_format: i32,
        aspect: u32,
        mip_levels: u32,
    ) -> Result<Self, GpuError> {
        let fns = device.fns();
        let raw = device.raw();
        let create = VkImageViewCreateInfo {
            s_type: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            image,
            view_type: VK_IMAGE_VIEW_TYPE_2D,
            format: vk_format,
            components: VkComponentMapping {
                r: VK_COMPONENT_SWIZZLE_IDENTITY,
                g: VK_COMPONENT_SWIZZLE_IDENTITY,
                b: VK_COMPONENT_SWIZZLE_IDENTITY,
                a: VK_COMPONENT_SWIZZLE_IDENTITY,
            },
            subresource_range: VkImageSubresourceRange {
                aspect_mask: aspect,
                base_mip_level: 0,
                level_count: mip_levels.max(1),
                base_array_layer: 0,
                layer_count: 1,
            },
        };
        let mut view = VkImageView::NULL;
        // SAFETY: 设备/图像句柄有效；`create` 与它的指针活到调用结束。
        let code = unsafe { (fns.create_image_view)(raw, &create, ptr::null(), &mut view) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if view.is_null() {
            return Err(GpuError::Unsupported("vkCreateImageView 报成功但句柄为空"));
        }
        Ok(Self {
            view,
            format: vk_format,
        })
    }

    /// 视图句柄（帧缓冲附件表、描述符的 `image_view` 字段）。
    pub fn handle(&self) -> VkImageView {
        self.view
    }

    /// 视图实际用的 Vulkan 格式（建渲染通道 / 管线要跟它对上）。
    pub fn vk_format(&self) -> i32 {
        self.format
    }

    /// 销毁视图本身（**不动图像**）。
    pub fn destroy(self, device: &Device) {
        self.destroy_in_place(device);
    }

    /// 同 [`Self::destroy`]，但从引用销毁句柄。
    ///
    /// 只给「容器在遍历中回收」用：`&[TextureView]` 不能移动元素，而视图句柄本身就是个
    /// 可拷贝的数值，销毁它不需要所有权。**调用后原对象不得再用**——容器必须随之丢弃。
    pub(crate) fn destroy_in_place(&self, device: &Device) {
        let fns = device.fns();
        // SAFETY: 句柄由 `vkCreateImageView` 产出、只销毁一次（容器在一次遍历里销毁一遍）。
        unsafe { (fns.destroy_image_view)(device.raw(), self.view, ptr::null()) };
    }
}

/// 采样器（`VkSampler`）：过滤、铺排、各向异性的实体。
///
/// 与 `SamplerDesc` 的关系是「描述 → 对象」：同描述可共用一份，缓存由上层按 `SamplerDesc` 的
/// `Hash` 做（本类型自己不做全局缓存——那会把销毁责任变得没人说得清）。
pub struct Sampler {
    sampler: VkSampler,
}

impl Sampler {
    /// 是什么：按描述建采样器。
    /// 参数：`desc` 采样器描述。
    /// 返回：`Ok`；描述与「数据贴图必须最近邻」冲突时给 `Unsupported`；驱动失败给 `Vk(code)`。
    pub fn create(device: &Device, desc: &SamplerDesc) -> Result<Self, GpuError> {
        // 数据贴图（ID / 高度 / 遮罩）用线性过滤会插值出不存在的值：描述里要求最近邻、
        // 实际却给了线性，是调用方写错了，直接拒掉比画出「看起来只是边缘发虚」的图好。
        if desc.nearest_only_for_data
            && (desc.mag_filter != Filter::Nearest || desc.min_filter != Filter::Nearest)
        {
            return Err(GpuError::Unsupported(
                "数据贴图要求最近邻过滤，但描述里给了线性",
            ));
        }
        let fns = device.fns();
        let vk = VkSamplerCreateInfo {
            s_type: VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            mag_filter: filter_code(desc.mag_filter),
            min_filter: filter_code(desc.min_filter),
            mipmap_mode: mipmap_code(desc.mipmap_mode),
            address_mode_u: address_code(desc.address_u),
            address_mode_v: address_code(desc.address_v),
            // W 方向跟 U 走：2D 纹理用不到 W，写死夹边反而在 3D 采样时更安全。
            address_mode_w: VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            mip_lod_bias: 0.0,
            anisotropy_enable: u32::from(desc.uses_anisotropy()),
            max_anisotropy: f32::from(desc.anisotropy.max(1)),
            compare_enable: 0,
            compare_op: 0,
            min_lod: 0.0,
            max_lod: 32.0,
            border_color: 0,
            unnormalized_coordinates: 0,
        };
        let mut sampler = VkSampler::NULL;
        // SAFETY: 设备有效；`vk` 是本栈上的完整结构（80 字节有断言）；`sampler` 是合法出参。
        let code = unsafe { (fns.create_sampler)(device.raw(), &vk, ptr::null(), &mut sampler) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if sampler.is_null() {
            return Err(GpuError::Unsupported("vkCreateSampler 报成功但句柄为空"));
        }
        Ok(Self { sampler })
    }

    /// 采样器句柄（描述符的 `sampler` 字段）。
    pub fn handle(&self) -> VkSampler {
        self.sampler
    }

    /// 销毁采样器。
    pub fn destroy(self, device: &Device) {
        let fns = device.fns();
        // SAFETY: 句柄由 `vkCreateSampler` 产出、只销毁一次。
        unsafe { (fns.destroy_sampler)(device.raw(), self.sampler, ptr::null()) };
    }
}

/// 描述符里「图像 + 采样器 + 布局」那一项（`VkDescriptorImageInfo`）。
///
/// `image_layout` 默认给采样读的 `SHADER_READ_ONLY_OPTIMAL`：这是最常见的用法，
/// 写存储图时由调用方自己指 `GENERAL`。
pub fn descriptor_image(view: &TextureView, sampler: &Sampler) -> VkDescriptorImageInfo {
    VkDescriptorImageInfo {
        sampler: sampler.handle(),
        image_view: view.handle(),
        image_layout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
    }
}

const fn filter_code(filter: Filter) -> i32 {
    match filter {
        Filter::Nearest => VK_FILTER_NEAREST,
        Filter::Linear => VK_FILTER_LINEAR,
    }
}

const fn mipmap_code(filter: Filter) -> i32 {
    match filter {
        Filter::Nearest => VK_SAMPLER_MIPMAP_MODE_NEAREST,
        Filter::Linear => VK_SAMPLER_MIPMAP_MODE_LINEAR,
    }
}

const fn address_code(mode: AddressMode) -> i32 {
    match mode {
        AddressMode::ClampToEdge => VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
        AddressMode::Repeat => VK_SAMPLER_ADDRESS_MODE_REPEAT,
        AddressMode::MirroredRepeat => VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
    }
}

/// 从设备允许的位集里挑一个 `DEVICE_LOCAL` 内存类型（不许愣选 0：那个类型可能不允许这张图）。
fn pick_memory_type(device: &Device, requirements: &VkMemoryRequirements) -> Option<u32> {
    let props = device.memory_properties();
    props
        .types()
        .iter()
        .enumerate()
        .position(|(index, ty)| {
            requirements.memory_type_bits & (1 << index) != 0
                && ty.property_flags & VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT != 0
        })
        .map(|index| index as u32)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_2d_texture_passes() {
        let desc = TextureDesc::new_2d(1024, 512, Format::Rgba8Srgb, TextureUsage::SAMPLED);
        assert!(desc.validate().is_ok());
        assert_eq!(desc.total_bytes(), 1024 * 512 * 4);
    }

    #[test]
    fn mip_chain_is_summed_correctly() {
        let desc =
            TextureDesc::new_2d(4, 4, Format::Rgba8Unorm, TextureUsage::SAMPLED).with_mips(3);
        assert!(desc.validate().is_ok());
        // 4×4 + 2×2 + 1×1 = 21 像素 × 4 字节
        assert_eq!(desc.total_bytes(), 21 * 4);
        assert_eq!(mip_levels_for_extent((4, 4, 1)), 3);
        assert_eq!(mip_levels_for_extent((1, 1, 1)), 1);
    }

    #[test]
    fn invalid_descriptions_are_rejected() {
        let base = TextureDesc::new_2d(64, 64, Format::Rgba8Unorm, TextureUsage::SAMPLED);
        assert_eq!(
            TextureDesc {
                extent: (0, 64, 1),
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::EmptyExtent
        );
        assert_eq!(
            TextureDesc {
                mip_levels: 0,
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::NoMipLevels
        );
        assert!(matches!(
            TextureDesc {
                mip_levels: 9,
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::TooManyMipLevels { .. }
        ));
        assert!(matches!(
            TextureDesc { samples: 3, ..base }.validate().unwrap_err(),
            TextureError::BadSampleCount { samples: 3 }
        ));
        assert_eq!(
            TextureDesc {
                usage: TextureUsage::empty(),
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::NoUsage
        );
        // 多重采样 + mip 链不合法。
        assert_eq!(
            TextureDesc {
                samples: 4,
                mip_levels: 2,
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::MultisampledWithMips
        );
        // 深度格式必须能当渲染目标。
        assert_eq!(
            TextureDesc {
                format: Format::Depth32Float,
                ..base
            }
            .validate()
            .unwrap_err(),
            TextureError::DepthWithoutRenderTarget
        );
        let depth = TextureDesc {
            format: Format::Depth32Float,
            usage: TextureUsage::RENDER_TARGET.union(TextureUsage::SAMPLED),
            ..base
        };
        assert!(depth.validate().is_ok());
    }

    #[test]
    fn format_properties() {
        assert!(Format::Rgba8Srgb.is_srgb());
        assert!(!Format::Rgba8Unorm.is_srgb());
        assert!(Format::Depth32Float.is_depth());
        assert!(!Format::Depth32Float.is_color_renderable());
        assert_eq!(Format::Rg8Unorm.bytes_per_pixel(), 2);
        // 16 位浮点通道是 2 字节，RGBA 共 8 字节；当成 4 会让 HDR 目标少算一半。
        assert_eq!(Format::Rgba16Float.bits_per_pixel(), 64);
        assert_eq!(Format::Rgba16Float.bytes_per_pixel(), 8);
        assert_eq!(Format::Rgba8Unorm.bytes_per_pixel(), 4);
        assert_eq!(Format::Depth24Stencil8.bytes_per_pixel(), 4);
    }

    #[test]
    fn extent_bytes_matches_bits_per_pixel() {
        // 1920×1080 RGBA8 = 8 294 400 B；Rgba16Float 正好翻倍。
        assert_eq!(
            Format::Rgba8Unorm.extent_bytes((1920, 1080)),
            1920 * 1080 * 4
        );
        assert_eq!(
            Format::Rgba16Float.extent_bytes((1920, 1080)),
            1920 * 1080 * 8
        );
        assert_eq!(bytes_for_bpp((0, 1080), 32), 0);
        // 4K 的 64 位格式：3840×2160×8 = 66 355 200 B，不溢出。
        assert_eq!(bytes_for_bpp((3840, 2160), 64), 66_355_200);
    }

    #[test]
    fn total_bytes_uses_16bit_channels() {
        // HDR 目标的 mip 链：4×4 Rgba16Float = 32 B（不是 16 B），mip 总计 21×8。
        let desc = TextureDesc::new_2d(4, 4, Format::Rgba16Float, TextureUsage::RENDER_TARGET)
            .with_mips(3);
        assert_eq!(desc.total_bytes(), 21 * 8);
    }

    #[test]
    fn sampler_for_data_uses_nearest_and_clamp() {
        let s = SamplerDesc::for_data();
        assert_eq!(s.mag_filter, Filter::Nearest);
        assert_eq!(s.address_u, AddressMode::ClampToEdge);
        assert!(!s.uses_anisotropy());

        let s = SamplerDesc {
            anisotropy: 8,
            ..SamplerDesc::default()
        };
        assert!(s.uses_anisotropy());
        // 可哈希 → 可以作为采样器缓存的键。
        use std::collections::HashSet;
        let mut set = HashSet::new();
        assert!(set.insert(s));
        assert!(!set.insert(s));
    }

    #[test]
    fn row_pitch_rounds_up() {
        assert_eq!(row_pitch(400, 256), 512);
        assert_eq!(row_pitch(256, 256), 256);
        assert_eq!(row_pitch(1, 0), 1);
    }
}