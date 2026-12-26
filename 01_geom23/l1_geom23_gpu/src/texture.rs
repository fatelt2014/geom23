// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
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

use crate::mem::alignUp;

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK, VK_COMPONENT_SWIZZLE_IDENTITY, VK_FILTER_LINEAR, VK_FILTER_NEAREST,
  VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_DEPTH_BIT, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
  VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_TILING_OPTIMAL, VK_IMAGE_TYPE_2D, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT,
  VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_USAGE_STORAGE_BIT, VK_IMAGE_USAGE_TRANSFER_DST_BIT,
  VK_IMAGE_USAGE_TRANSFER_SRC_BIT, VK_IMAGE_VIEW_TYPE_2D, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
  VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
  VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT, VK_SAMPLER_ADDRESS_MODE_REPEAT, VK_SAMPLER_MIPMAP_MODE_LINEAR,
  VK_SAMPLER_MIPMAP_MODE_NEAREST, VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
  VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, VK_SUCCESS, VkComponentMapping,
  VkDescriptorImageInfo, VkDeviceMemory, VkExtent3D, VkImage, VkImageCreateInfo, VkImageSubresourceRange, VkImageView,
  VkImageViewCreateInfo, VkMemoryAllocateInfo, VkMemoryRequirements, VkSampler, VkSamplerCreateInfo,
};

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
  // - 作用：每像素位数
  // - 参数：（self，self：值）
  // - 返回：（u16，整数结果）
  // - 常见使用方法：`texture::bitsPerPixel(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bitsPerPixel(self) -> u16 {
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

  // - 作用：每像素字节数
  // - 参数：（self，self：值）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`texture::bytesPerPixel(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bytesPerPixel(self) -> u32 {
    (self.bitsPerPixel() / 8) as u32
  }

  // - 作用：单个 mip 级的字节数
  // - 参数：（self，self：值）；（(u32, u32)，extent：值）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`texture::extentBytes(self, extent)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn extentBytes(self, extent: (u32, u32)) -> u64 {
    bytesForBpp(extent, self.bitsPerPixel())
  }

  // - 作用：是否是 sRGB 编码格式
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::isSrgb(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn isSrgb(self) -> bool {
    matches!(self, Self::Rgba8Srgb | Self::Bgra8Srgb)
  }

  // - 作用：是否是深度 / 模板格式
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::isDepth(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn isDepth(self) -> bool {
    matches!(self, Self::Depth32Float | Self::Depth24Stencil8)
  }

  // - 作用：能否作为渲染目标
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::isColorRenderable(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn isColorRenderable(self) -> bool {
    !self.isDepth() && !matches!(self, Self::R8Unorm | Self::Rg8Unorm)
  }
}

// - 作用：一张图的字节数
// - 参数：（(u32, u32)，extent：值）；（u16，bpp：整数）
// - 返回：（u64，整数结果）
// - 常见使用方法：`texture::bytesForBpp(extent, bpp)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub const fn bytesForBpp(extent: (u32, u32), bpp: u16) -> u64 {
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

  // - 作用：empty
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`texture::empty()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn empty() -> Self {
    Self(0)
  }

  // - 作用：union
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`texture::union(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn union(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }

  // - 作用：contains
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::contains(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn contains(self, other: Self) -> bool {
    self.0 & other.0 == other.0
  }

  // - 作用：is_empty
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::is_empty(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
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
  pub mipLevels: u32,
  pub samples: u32,
  pub label: Option<&'static str>,
}

impl TextureDesc {
  // - 作用：2D 单级
  // - 参数：（u32，width：整数）；（u32，height：整数）；（Format，format：值）；（TextureUsage，usage：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`texture::new2d(width, height, format, usage)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new2d(width: u32, height: u32, format: Format, usage: TextureUsage) -> Self {
    Self {
      extent: (width, height, 1),
      format,
      usage,
      mipLevels: 1,
      samples: 1,
      label: None,
    }
  }

  pub fn withMips(mut self, levels: u32) -> Self {
    self.mipLevels = levels;
    self
  }

  pub fn withLabel(mut self, label: &'static str) -> Self {
    self.label = Some(label);
    self
  }

  // - 作用：校验参数自洽
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), TextureError>，结果结果）
  // - 常见使用方法：`texture::validate(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn validate(&self) -> Result<(), TextureError> {
    let (w, h, d) = self.extent;
    if w == 0 || h == 0 || d == 0 {
      return Err(TextureError::EmptyExtent);
    }
    if self.mipLevels == 0 {
      return Err(TextureError::NoMipLevels);
    }
    let maxLevels = mipLevelsForExtent(self.extent);
    if self.mipLevels > maxLevels {
      return Err(TextureError::TooManyMipLevels {
        requested: self.mipLevels,
        max: maxLevels,
      });
    }
    if !matches!(self.samples, 1 | 2 | 4 | 8) {
      return Err(TextureError::BadSampleCount { samples: self.samples });
    }
    if self.samples > 1 && self.mipLevels > 1 {
      return Err(TextureError::MultisampledWithMips);
    }
    if self.usage.is_empty() {
      return Err(TextureError::NoUsage);
    }
    if self.format.isDepth() && !self.usage.contains(TextureUsage::RENDER_TARGET) {
      return Err(TextureError::DepthWithoutRenderTarget);
    }
    if self.usage.contains(TextureUsage::RENDER_TARGET) && !self.format.isColorRenderable() && !self.format.isDepth() {
      return Err(TextureError::FormatNotRenderable);
    }
    Ok(())
  }

  // - 作用：全部 mip 级的字节数
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`texture::totalBytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn totalBytes(&self) -> u64 {
    let (w, h, _) = self.extent;
    (0..self.mipLevels)
      .map(|level| {
        let shift = level.min(31);
        let lw = (w >> shift).max(1);
        let lh = (h >> shift).max(1);
        // sdk · geom23_gpu::texture::Format::extent_bytes(extent: (u32, u32)) -> u64
        //   只做「像素数 × 每像素位宽 ÷ 8」，行对齐不含在内（对齐前的精确值）
        //   来源 01_geom23_sdk/gpu/src/texture.rs
        self.format.extentBytes((lw, lh))
      })
      .sum()
  }
}

// - 作用：完整 mip 链级数
// - 参数：（(u32, u32, u32)，extent：值）
// - 返回：（u32，整数结果）
// - 常见使用方法：`texture::mipLevelsForExtent(extent)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn mipLevelsForExtent(extent: (u32, u32, u32)) -> u32 {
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
  /// USD `black`：界外一律透明黑。采样器用 `CLAMP_TO_BORDER` + border = (0,0,0,0)。
  ClampToBorder,
}

/// 采样器描述。按 `(filter, address, mipmap, anisotropy)` 缓存复用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SamplerDesc {
  pub magFilter: Filter,
  pub minFilter: Filter,
  pub mipmapMode: Filter,
  pub addressU: AddressMode,
  pub addressV: AddressMode,
  pub anisotropy: u16,
  /// 数据贴图（ID / 遮罩）必须走最近邻：线性过滤会插值出不存在的值。
  pub nearestOnlyForData: bool,
}

impl Default for SamplerDesc {
  fn default() -> Self {
    Self {
      magFilter: Filter::Linear,
      minFilter: Filter::Linear,
      mipmapMode: Filter::Linear,
      addressU: AddressMode::Repeat,
      addressV: AddressMode::Repeat,
      anisotropy: 1,
      nearestOnlyForData: false,
    }
  }
}

impl SamplerDesc {
  // - 作用：数据贴图
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`texture::forData()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn forData() -> Self {
    Self {
      magFilter: Filter::Nearest,
      minFilter: Filter::Nearest,
      mipmapMode: Filter::Nearest,
      addressU: AddressMode::ClampToEdge,
      addressV: AddressMode::ClampToEdge,
      anisotropy: 1,
      nearestOnlyForData: true,
    }
  }

  // - 作用：是否用了各向异性过滤
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`texture::usesAnisotropy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn usesAnisotropy(&self) -> bool {
    self.anisotropy > 1
  }
}

// - 作用：行字节数
// - 参数：（u64，rowBytes：整数）；（u64，align：整数）
// - 返回：（u64，整数结果）
// - 常见使用方法：`texture::rowPitch(rowBytes, align)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn rowPitch(rowBytes: u64, align: u64) -> u64 {
  let align = align.max(1) as usize;
  alignUp(rowBytes as usize, align) as u64
}

// ===================== 资源对象：Texture / TextureView / Sampler =====================
//
// 三件分开的理由见文件头。这一段的全部 unsafe 都只做一件事：调一个 Vulkan 入口，
// 并把「哪一步失败、失败了要把已建的部分收回」写清。

impl Format {
  // - 作用：Vulkan 格式码
  // - 参数：（self，self：值）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`texture::vkFormat(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vkFormat(self) -> i32 {
    use crate::ffi::vulkan::{
      VK_FORMAT_B8G8R8A8_SRGB, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_D24_UNORM_S8_UINT, VK_FORMAT_D32_SFLOAT,
      VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8G8B8A8_SRGB, VK_FORMAT_R8G8B8A8_UNORM,
      VK_FORMAT_R16G16B16A16_SFLOAT,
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

  // - 作用：建视图 / 转布局时用的子
  // - 参数：（self，self：值）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`texture::vkAspect(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vkAspect(self) -> u32 {
    if self.isDepth() {
      VK_IMAGE_ASPECT_DEPTH_BIT
    } else {
      VK_IMAGE_ASPECT_COLOR_BIT
    }
  }
}

impl TextureUsage {
  // - 作用：转 Vulkan 的图像用途位
  // - 参数：（self，self：值）；（Format，format：值）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`texture::vkBits(self, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn vkBits(self, format: Format) -> u32 {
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
      bits |= if format.isDepth() {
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
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（TextureDesc，desc：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`texture::new(device, desc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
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
      sType: VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      imageType: VK_IMAGE_TYPE_2D,
      format: desc.format.vkFormat(),
      extent: VkExtent3D {
        width: w,
        height: h,
        depth: d,
      },
      mipLevels: desc.mipLevels,
      arrayLayers: 1,
      samples: desc.samples as i32,
      tiling: VK_IMAGE_TILING_OPTIMAL,
      usage: desc.usage.vkBits(desc.format),
      sharingMode: 0,
      queueFamilyIndexCount: 0,
      pQueueFamilyIndices: ptr::null(),
      initialLayout: VK_IMAGE_LAYOUT_UNDEFINED,
    };
    let mut image = VkImage::NULL;
    // SAFETY: `raw` 是本设备句柄；`create` 是本栈上的完整结构；`image` 是合法出参。
    let code = unsafe { (fns.createImage)(raw, &create, ptr::null(), &mut image) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if image.is_null() {
      return Err(GpuError::Unsupported("vkCreateImage 报成功但句柄为空"));
    }

    let mut requirements = VkMemoryRequirements::default();
    // SAFETY: `image` 刚建出来且有效；`requirements` 是合法出参。
    unsafe { (fns.getImageMemoryRequirements)(raw, image, &mut requirements) };

    let Some(typeIndex) = pickMemoryType(device, &requirements) else {
      // SAFETY: `image` 有效且未绑定内存。
      unsafe { (fns.destroyImage)(raw, image, ptr::null()) };
      return Err(GpuError::Unsupported("找不到 DEVICE_LOCAL 内存类型"));
    };

    let alloc = VkMemoryAllocateInfo {
      sType: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
      pNext: ptr::null(),
      allocationSize: requirements.size,
      memoryTypeIndex: typeIndex,
    };
    let mut memory = VkDeviceMemory::NULL;
    // SAFETY: `alloc` 是本栈上的完整结构（32 字节有断言）；`memory` 是合法出参。
    let code = unsafe { (fns.allocateMemory)(raw, &alloc, ptr::null(), &mut memory) };
    if code != VK_SUCCESS || memory.is_null() {
      // SAFETY: `image` 有效且未绑定内存。
      unsafe { (fns.destroyImage)(raw, image, ptr::null()) };
      return Err(GpuError::Vk(code));
    }

    // SAFETY: `memory` 非空、大小 ≥ `requirements.size`；偏移 0 是唯一合法起点。
    let code = unsafe { (fns.bindImageMemory)(raw, image, memory, 0) };
    if code != VK_SUCCESS {
      // SAFETY: 绑定失败时图像与内存都还是独立的，两个都要回收。
      unsafe {
        (fns.freeMemory)(raw, memory, ptr::null());
        (fns.destroyImage)(raw, image, ptr::null());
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

  // - 作用：深度附件
  // - 参数：（&Device，device：借用）；（(u32, u32)，extent：值）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`texture::newDepth(device, extent)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn newDepth(device: &Device, extent: (u32, u32)) -> Result<Self, GpuError> {
    Self::new(
      device,
      TextureDesc::new2d(
        extent.0.max(1),
        extent.1.max(1),
        Format::Depth32Float,
        TextureUsage::RENDER_TARGET,
      ),
    )
  }

  // - 作用：图像句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkImage，值结果）
  // - 常见使用方法：`texture::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkImage {
    self.image
  }

  // - 作用：建视图时的描述
  // - 参数：（&self，self：借用）
  // - 返回：（&TextureDesc，借用结果）
  // - 常见使用方法：`texture::desc(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn desc(&self) -> &TextureDesc {
    &self.desc
  }

  // - 作用：驱动实际分配的显存字
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`texture::allocatedBytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn allocatedBytes(&self) -> u64 {
    self.allocated
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Device，device：借用）；（u32，aspect：整数）；（u32，mipLevels：整数）
  // - 返回：（Result<TextureView, GpuError>，结果结果）
  // - 常见使用方法：`texture::view(self, device, aspect, mipLevels)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn view(&self, device: &Device, aspect: u32, mipLevels: u32) -> Result<TextureView, GpuError> {
    TextureView::create(device, self.image, self.desc.format, aspect, mipLevels)
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`texture::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self, device: &Device) {
    let fns = device.fns();
    let raw = device.raw();
    // SAFETY: 两个句柄都由本结构持有、只销毁一次；绑定关系随图消失。
    unsafe {
      (fns.destroyImage)(raw, self.image, ptr::null());
      (fns.freeMemory)(raw, self.memory, ptr::null());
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
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（VkImage，image：值）；（Format，format：值）；（u32，aspect：整数）；（u32，mipLevels：整数）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`texture::create(device, image, format, aspect, mipLevels)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create( device: &Device, image: VkImage, format: Format, aspect: u32, mipLevels: u32, ) -> Result<Self, GpuError> {
    Self::createWithVkFormat(device, image, format.vkFormat(), aspect, mipLevels)
  }

  // - 作用：同 Self::create
  // - 参数：（&Device，device：借用）；（VkImage，image：值）；（i32，vkFormat：整数）；（u32，aspect：整数）；（u32，mipLevels：整数）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`texture::createWithVkFormat(device, image, vkFormat, aspect, mipLevels)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn createWithVkFormat( device: &Device, image: VkImage, vkFormat: i32, aspect: u32, mipLevels: u32, ) -> Result<Self, GpuError> {
    let fns = device.fns();
    let raw = device.raw();
    let create = VkImageViewCreateInfo {
      sType: VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      image,
      viewType: VK_IMAGE_VIEW_TYPE_2D,
      format: vkFormat,
      components: VkComponentMapping {
        r: VK_COMPONENT_SWIZZLE_IDENTITY,
        g: VK_COMPONENT_SWIZZLE_IDENTITY,
        b: VK_COMPONENT_SWIZZLE_IDENTITY,
        a: VK_COMPONENT_SWIZZLE_IDENTITY,
      },
      subresourceRange: VkImageSubresourceRange {
        aspectMask: aspect,
        baseMipLevel: 0,
        levelCount: mipLevels.max(1),
        baseArrayLayer: 0,
        layer_count: 1,
      },
    };
    let mut view = VkImageView::NULL;
    // SAFETY: 设备/图像句柄有效；`create` 与它的指针活到调用结束。
    let code = unsafe { (fns.createImageView)(raw, &create, ptr::null(), &mut view) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if view.is_null() {
      return Err(GpuError::Unsupported("vkCreateImageView 报成功但句柄为空"));
    }
    Ok(Self { view, format: vkFormat })
  }

  // - 作用：视图句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkImageView，值结果）
  // - 常见使用方法：`texture::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkImageView {
    self.view
  }

  // - 作用：视图实际用的 Vulkan 格式
  // - 参数：（&self，self：借用）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`texture::vkFormat(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn vkFormat(&self) -> i32 {
    self.format
  }

  // - 作用：销毁视图本身
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`texture::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self, device: &Device) {
    self.destroyInPlace(device);
  }

  // - 作用：同 Self::destroy
  // - 参数：（&self，self：借用）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`texture::destroyInPlace(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroyInPlace(&self, device: &Device) {
    let fns = device.fns();
    // SAFETY: 句柄由 `vkCreateImageView` 产出、只销毁一次（容器在一次遍历里销毁一遍）。
    unsafe { (fns.destroyImageView)(device.raw(), self.view, ptr::null()) };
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
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&SamplerDesc，desc：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`Sampler::create(device, desc)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, desc: &SamplerDesc) -> Result<Self, GpuError> {
    // 数据贴图（ID / 高度 / 遮罩）用线性过滤会插值出不存在的值：描述里要求最近邻、
    // 实际却给了线性，是调用方写错了，直接拒掉比画出「看起来只是边缘发虚」的图好。
    if desc.nearestOnlyForData && (desc.magFilter != Filter::Nearest || desc.minFilter != Filter::Nearest) {
      return Err(GpuError::Unsupported("数据贴图要求最近邻过滤，但描述里给了线性"));
    }
    let fns = device.fns();
    let vk = VkSamplerCreateInfo {
      sType: VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      magFilter: filterCode(desc.magFilter),
      minFilter: filterCode(desc.minFilter),
      mipmapMode: mipmapCode(desc.mipmapMode),
      addressModeU: addressCode(desc.addressU),
      addressModeV: addressCode(desc.addressV),
      // W 方向跟 U 走：2D 纹理用不到 W，写死夹边反而在 3D 采样时更安全。
      addressModeW: VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
      mipLodBias: 0.0,
      anisotropyEnable: u32::from(desc.usesAnisotropy()),
      maxAnisotropy: f32::from(desc.anisotropy.max(1)),
      compareEnable: 0,
      compareOp: 0,
      minLod: 0.0,
      maxLod: 0.0,
      // 透明黑边界色：只有 `ClampToBorder` 模式真的读它，其余模式被忽略。
      // 不取魔数 0，统一走 ffi 命名常量（`VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK`）。
      borderColor: VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
      unnormalizedCoordinates: 0,
    };
    let mut sampler = VkSampler::NULL;
    // SAFETY: 设备有效；`vk` 是本栈上的完整结构（80 字节有断言）；`sampler` 是合法出参。
    let code = unsafe { (fns.createSampler)(device.raw(), &vk, ptr::null(), &mut sampler) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if sampler.is_null() {
      return Err(GpuError::Unsupported("vkCreateSampler 报成功但句柄为空"));
    }
    Ok(Self { sampler })
  }

  // - 作用：采样器句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkSampler，值结果）
  // - 常见使用方法：`texture::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkSampler {
    self.sampler
  }

  // - 作用：销毁采样器
  // - 参数：（self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`texture::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self, device: &Device) {
    let fns = device.fns();
    // SAFETY: 句柄由 `vkCreateSampler` 产出、只销毁一次。
    unsafe { (fns.destroySampler)(device.raw(), self.sampler, ptr::null()) };
  }
}

// - 作用：描述符里
// - 参数：（&TextureView，view：借用）；（&Sampler，sampler：借用）
// - 返回：（VkDescriptorImageInfo，值结果）
// - 常见使用方法：`texture::descriptorImage(view, sampler)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn descriptorImage(view: &TextureView, sampler: &Sampler) -> VkDescriptorImageInfo {
  VkDescriptorImageInfo {
    sampler: sampler.handle(),
    imageView: view.handle(),
    imageLayout: VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
  }
}

const fn filterCode(filter: Filter) -> i32 {
  match filter {
    Filter::Nearest => VK_FILTER_NEAREST,
    Filter::Linear => VK_FILTER_LINEAR,
  }
}

const fn mipmapCode(filter: Filter) -> i32 {
  match filter {
    Filter::Nearest => VK_SAMPLER_MIPMAP_MODE_NEAREST,
    Filter::Linear => VK_SAMPLER_MIPMAP_MODE_LINEAR,
  }
}

const fn addressCode(mode: AddressMode) -> i32 {
  match mode {
    AddressMode::ClampToEdge => VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
    AddressMode::Repeat => VK_SAMPLER_ADDRESS_MODE_REPEAT,
    AddressMode::MirroredRepeat => VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT,
    AddressMode::ClampToBorder => VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
  }
}

/// 从设备允许的位集里挑一个 `DEVICE_LOCAL` 内存类型（不许愣选 0：那个类型可能不允许这张图）。
fn pickMemoryType(device: &Device, requirements: &VkMemoryRequirements) -> Option<u32> {
  let props = device.memoryProperties();
  props
    .types()
    .iter()
    .enumerate()
    .position(|(index, ty)| {
      requirements.memoryTypeBits & (1 << index) != 0 && ty.propertyFlags & VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT != 0
    })
    .map(|index| index as u32)
}

#[cfg(test)]
#[path = "../tests_src/texture__tests.rs"]
mod tests;
