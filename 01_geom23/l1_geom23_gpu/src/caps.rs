// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：设备能力与限制表。
//! 参数和返回：struct Caps：纹理尺寸上限、采样数上限、压缩格式支持位等。
//! 一般用法：创建纹理或选采样数前先查这里，不猜硬件。
//! 用在案例：3D 案例 的抗锯齿与纹理解码

use crate::compress::format::BlockFormat;

/// 没有设备时的 UBO / SSBO 偏移对齐下限（对应 Vulkan
/// `VkPhysicalDeviceLimits::minUniformBufferOffsetAlignment`）。
///
/// 依据：Vulkan 规范只要求该值是 2 的幂（下限可为 1）；这里取 256，与 D3D12 常量缓冲区
/// 256 字节对齐惯例、桌面 Vulkan 驱动常见值一致。取偏大只会多占几字节填充，
/// 取偏小会在部分设备上被描述符布局校验拒掉——所以保守值必须偏大。
pub const DEFAULT_MIN_OFFSET_ALIGNMENT: u32 = 256;

/// 没有设备时的纹理行 pitch 对齐下限（对应 Vulkan
/// `VkPhysicalDeviceLimits::optimalBufferCopyRowPitchAlignment`）。
///
/// 依据：Vulkan 规范下限为 1；这里取 256，整除现有全部未压缩与块压缩格式的 texel block
/// size（4 / 8 / 16 字节）。
pub const DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT: u32 = 256;

/// 没有设备时「线性资源与图像资源相邻放置」的粒度（对应 Vulkan
/// `VkPhysicalDeviceLimits::bufferImageGranularity`）。
///
/// 依据：这是 Vulkan 对「同一段显存既被当缓冲、又被当图像」时规定的分隔粒度，桌面驱动
/// 常见值 1 KiB / 4 KiB；取 4096 覆盖常见上限。`render` 的别名槽位就按它排布——
/// 用 `min_uniform_offset_alignment()` 顶替会得到 256，槽位可能被两种资源以不同对齐解读。
pub const DEFAULT_BUFFER_IMAGE_GRANULARITY: u32 = 4096;

/// 单个格式上的四项能力。**不要合成一个布尔**：只支持最近邻过滤的
/// 块压缩格式在缩小时会出现硬块，那是能观测到的问题。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormatFeatures(u8);

impl FormatFeatures {
  /// 可作为采样源（`SAMPLED_IMAGE`）。
  pub const SAMPLED: Self = Self(1 << 0);
  /// 可线性过滤（`SAMPLED_IMAGE_FILTER_LINEAR`）。
  pub const FILTER_LINEAR: Self = Self(1 << 1);
  /// 可作为渲染目标 / 存储写入。
  pub const RENDERABLE: Self = Self(1 << 2);
  /// 可作为存储图像（compute 的 `STORAGE_IMAGE`）。
  pub const STORAGE: Self = Self(1 << 3);

  // - 作用：empty
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::empty()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn empty() -> Self {
    Self(0)
  }

  // - 作用：contains
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::contains(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn contains(self, other: Self) -> bool {
    self.0 & other.0 == other.0
  }

  // - 作用：union
  // - 参数：（self，self：值）；（Self，other：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::union(self, other)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn union(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }

  // - 作用：能采样 + 能线性过滤
  // - 参数：（bool，filterable：布尔）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::sampled(filterable)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn sampled(filterable: bool) -> Self {
    if filterable {
      Self(Self::SAMPLED.0 | Self::FILTER_LINEAR.0)
    } else {
      Self::SAMPLED
    }
  }
}

/// 从物理设备读到的限制值（`VkPhysicalDeviceLimits` 的子集，外加特性位）。
///
/// 这个结构存在的唯一理由：让「从设备读到的值」与「没有设备时的保守下限」走**同一条**
/// 构造路径（[`Caps::from_limits`] / [`Caps::fallback`]）。`gpu::device` 落地后只需把
/// 查询结果填进来，调用方一行都不用改——这是「对齐值只有一个来源」能成立的前提。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceLimits {
  pub maxTextureSize: u32,
  pub maxTextureLayers: u32,
  pub maxVertexAttributes: u32,
  pub maxPushConstantSize: u32,
  pub maxFramebufferWidth: u32,
  pub maxFramebufferHeight: u32,
  /// `minUniformBufferOffsetAlignment`。
  pub minUniformBufferOffsetAlignment: u32,
  /// `minStorageBufferOffsetAlignment`。
  pub minStorageBufferOffsetAlignment: u32,
  /// `optimalBufferCopyRowPitchAlignment`。
  pub optimalRowPitchAlignment: u32,
  /// `bufferImageGranularity`。
  pub bufferImageGranularity: u32,
  /// 有**原生**计算通路（Vulkan 的 compute 队列 / ES 3.1 的 `glDispatchCompute`）。
  pub supportsCompute: bool,
  /// 没有原生 dispatch，但能把内核写成片元着色器跑（ES 3.0 + 浮点可渲染纹理）。
  /// 与 `supports_compute` 互不影响：ES 3.0 是「假 + 真」，Vulkan 是「真 + 假」。
  pub computeEmulated: bool,
  pub supportsGeometryShader: bool,
  pub supportsTimestampQuery: bool,
  pub supportsAnisotropy: bool,
  /// **驱动层**支持硬件光追三条扩展（`VK_KHR_acceleration_structure` /
  /// `VK_KHR_ray_query` / `VK_KHR_deferred_host_operations`）。
  ///
  /// 这与「本仓库能跑硬件光追」是两件事：`accel.rs`（BLAS/TLAS）没接通之前，
  /// [`Caps::supports_ray_query`] 必须为假——能力位只报**能真跑**，不报硬件具备。
  pub rayQueryHardware: bool,
}

impl DeviceLimits {
  // - 作用：保守下限
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::conservativeLowerBound()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn conservativeLowerBound() -> Self {
    Self {
      maxTextureSize: 2048,
      maxTextureLayers: 256,
      maxVertexAttributes: 16,
      maxPushConstantSize: 128,
      maxFramebufferWidth: 2048,
      maxFramebufferHeight: 2048,
      minUniformBufferOffsetAlignment: DEFAULT_MIN_OFFSET_ALIGNMENT,
      minStorageBufferOffsetAlignment: DEFAULT_MIN_OFFSET_ALIGNMENT,
      optimalRowPitchAlignment: DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT,
      bufferImageGranularity: DEFAULT_BUFFER_IMAGE_GRANULARITY,
      supportsCompute: false,
      computeEmulated: false,
      supportsGeometryShader: false,
      supportsTimestampQuery: false,
      supportsAnisotropy: false,
      rayQueryHardware: false,
    }
  }
}

/// 能力档位 L0–L4（台账 #7）。
///
/// 选档依据是 [`Caps`] 表里的能力位，**不按显卡型号硬编码**：同一张卡在不同驱动 /
/// 上下文（Vulkan vs GLES、ES 2.0 vs 3.1）下会落到不同档位。五档只是规划边界，
/// 当前实现只要求「有表、有选档、有日志/单测」，不要求每档都把对应通路跑完。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
  /// L0 最低：端点级，仅三角形 / 逐实例 push 常量，无计算与纹理裕量。
  L0,
  /// L1：GLES3 级，UBO / VAO / 实例化可用，计算只能模拟。
  L1,
  /// L2：桌面级，原生计算或属性裕量足够，可上实例化 + 间接绘制。
  L2,
  /// L3：桌面高端，几何着色器 / 各向异性 / 大纹理齐备。
  L3,
  /// L4：满配，硬件光追位 + 原生计算 + 几何着色器。
  L4,
}

impl Tier {
  // - 作用：档位短名
  // - 参数：（self，self：值）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`caps::label(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn label(self) -> &'static str {
    match self {
      Self::L0 => "L0",
      Self::L1 => "L1",
      Self::L2 => "L2",
      Self::L3 => "L3",
      Self::L4 => "L4",
    }
  }
}

/// 设备限制与能力。上层（render / 2d / 3d）**只通过本表**判断能力，
/// 禁止直接查设备属性。
///
/// 字段私有：读数只能经查询函数取出，这样「对齐值只有一个来源」才是编译器能守住的
/// 事实，而不是靠人记得。要构造一份表用 [`Caps::fallback`] / [`Caps::from_limits`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caps {
  limits: DeviceLimits,
  /// 逐格式能力，下标见 [`BlockFormat::index`]。
  formats: Vec<FormatFeatures>,
}

impl Caps {
  // - 作用：没有查到物理设备时的
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::fallback()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fallback() -> Self {
    Self::fromLimits(DeviceLimits::conservativeLowerBound())
  }

  // - 作用：用设备读数构造
  // - 参数：（DeviceLimits，limits：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::fromLimits(limits)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fromLimits(limits: DeviceLimits) -> Self {
    Self {
      limits,
      formats: vec![FormatFeatures::empty(); BlockFormat::COUNT],
    }
  }

  // - 作用：桌面
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::desktopPreset()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn desktopPreset() -> Self {
    let mut caps = Self::fallback();
    caps.limits.maxTextureSize = 16384;
    caps.limits.maxTextureLayers = 2048;
    caps.limits.maxVertexAttributes = 32;
    caps.limits.maxFramebufferWidth = 16384;
    caps.limits.maxFramebufferHeight = 16384;
    caps.limits.supportsCompute = true;
    caps.limits.supportsGeometryShader = true;
    caps.limits.supportsTimestampQuery = true;
    caps.limits.supportsAnisotropy = true;
    for f in [
      BlockFormat::Bc1,
      BlockFormat::Bc3,
      BlockFormat::Bc4,
      BlockFormat::Bc5,
      BlockFormat::Bc6H,
      BlockFormat::Bc7,
    ] {
      caps.setFormat(f, FormatFeatures::sampled(true));
    }
    for f in [
      BlockFormat::Rgba8,
      BlockFormat::Rgba8Srgb,
      BlockFormat::R8,
      BlockFormat::Rg8,
    ] {
      caps.setFormat(
        f,
        FormatFeatures::sampled(true)
          .union(FormatFeatures::RENDERABLE)
          .union(FormatFeatures::STORAGE),
      );
    }
    caps
  }

  // - 作用：GLES3 级预设
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::glesPreset()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn glesPreset() -> Self {
    let mut caps = Self::fallback();
    caps.limits.maxTextureSize = 8192;
    caps.limits.maxTextureLayers = 256;
    caps.limits.maxVertexAttributes = 16;
    caps.limits.supportsCompute = false;
    caps.limits.computeEmulated = false;
    caps.limits.supportsAnisotropy = true;
    for f in [
      BlockFormat::Etc2Rgb,
      BlockFormat::Etc2Rgba,
      BlockFormat::EacR11,
      BlockFormat::EacRg11,
    ] {
      caps.setFormat(f, FormatFeatures::sampled(true));
    }
    for f in [
      BlockFormat::Rgba8,
      BlockFormat::Rgba8Srgb,
      BlockFormat::R8,
      BlockFormat::Rg8,
    ] {
      caps.setFormat(f, FormatFeatures::sampled(true).union(FormatFeatures::RENDERABLE));
    }
    caps
  }

  pub fn setFormat(&mut self, format: BlockFormat, features: FormatFeatures) {
    self.formats[format.index()] = features;
  }

  // - 作用：是什么
  // - 参数：（(u32, u32)，es：值）；（bool，floatColorRenderable：布尔）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`caps::glesRuntime(es, floatColorRenderable)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn glesRuntime(es: (u32, u32), floatColorRenderable: bool) -> Self {
    let mut caps = Self::glesPreset();
    caps.limits.supportsCompute = es.0 > 3 || (es.0 == 3 && es.1 >= 1);
    caps.limits.computeEmulated = !caps.limits.supportsCompute && es.0 >= 3 && floatColorRenderable;
    caps
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（bool，native：布尔）；（bool，emulated：布尔）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`caps::setCompute(self, native, emulated)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setCompute(&mut self, native: bool, emulated: bool) {
    self.limits.supportsCompute = native;
    self.limits.computeEmulated = emulated;
  }

  pub fn formatFeatures(&self, format: BlockFormat) -> FormatFeatures {
    self
      .formats
      .get(format.index())
      .copied()
      .unwrap_or(FormatFeatures::empty())
  }

  // - 作用：是否能作为采样源使用
  // - 参数：（&self，self：借用）；（BlockFormat，format：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::supportsSampled(self, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsSampled(&self, format: BlockFormat) -> bool {
    self.formatFeatures(format).contains(FormatFeatures::SAMPLED)
  }

  // - 作用：是否能线性过滤
  // - 参数：（&self，self：借用）；（BlockFormat，format：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::supportsLinearFilter(self, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsLinearFilter(&self, format: BlockFormat) -> bool {
    self.formatFeatures(format).contains(FormatFeatures::FILTER_LINEAR)
  }

  pub fn supportsRenderable(&self, format: BlockFormat) -> bool {
    self.formatFeatures(format).contains(FormatFeatures::RENDERABLE)
  }

  pub fn supportsStorage(&self, format: BlockFormat) -> bool {
    self.formatFeatures(format).contains(FormatFeatures::STORAGE)
  }

  // - 作用：纹理尺寸是否在限制内
  // - 参数：（&self，self：借用）；（u32，width：整数）；（u32，height：整数）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::textureSizeOk(self, width, height)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn textureSizeOk(&self, width: u32, height: u32) -> bool {
    let max = self.limits.maxTextureSize;
    width <= max && height <= max
  }

  // - 作用：纹理上限
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::maxTextureSize(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn maxTextureSize(&self) -> u32 {
    self.limits.maxTextureSize
  }

  // - 作用：纹理层数上限
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::maxTextureLayers(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn maxTextureLayers(&self) -> u32 {
    self.limits.maxTextureLayers
  }

  // - 作用：顶点属性槽位上限
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::maxVertexAttributes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn maxVertexAttributes(&self) -> u32 {
    self.limits.maxVertexAttributes
  }

  // - 作用：push constant 字节上限
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::maxPushConstantSize(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn maxPushConstantSize(&self) -> u32 {
    self.limits.maxPushConstantSize
  }

  pub fn maxFramebufferWidth(&self) -> u32 {
    self.limits.maxFramebufferWidth
  }

  pub fn maxFramebufferHeight(&self) -> u32 {
    self.limits.maxFramebufferHeight
  }

  // - 作用：能不能跑计算内核
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::supportsCompute(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsCompute(&self) -> bool {
    self.limits.supportsCompute || self.limits.computeEmulated
  }

  // - 作用：有原生 dispatch
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::computeIsNative(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn computeIsNative(&self) -> bool {
    self.limits.supportsCompute
  }

  // - 作用：只有模拟通路
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::computeIsEmulated(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn computeIsEmulated(&self) -> bool {
    self.limits.computeEmulated && !self.limits.supportsCompute
  }

  // - 作用：驱动层是否具备硬件光
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::hasRayQueryHardware(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn hasRayQueryHardware(&self) -> bool {
    self.limits.rayQueryHardware
  }

  // - 作用：写
  // - 参数：（&mut self，self：借用）；（bool，on：布尔）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`caps::setRayQueryHardware(self, on)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setRayQueryHardware(&mut self, on: bool) {
    self.limits.rayQueryHardware = on;
  }

  // - 作用：能不能用硬件光追
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::supportsRayQuery(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn supportsRayQuery(&self) -> bool {
    false
  }

  pub fn supportsGeometryShader(&self) -> bool {
    self.limits.supportsGeometryShader
  }

  pub fn supportsTimestampQuery(&self) -> bool {
    self.limits.supportsTimestampQuery
  }

  pub fn supportsAnisotropy(&self) -> bool {
    self.limits.supportsAnisotropy
  }

  // - 作用：UBO 动态偏移的字节对齐
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::minUniformOffsetAlignment(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn minUniformOffsetAlignment(&self) -> u32 {
    self.limits.minUniformBufferOffsetAlignment.max(1)
  }

  // - 作用：SSBO 动态偏移的字节对齐
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::minStorageBufferOffsetAlignment(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn minStorageBufferOffsetAlignment(&self) -> u32 {
    self.limits.minStorageBufferOffsetAlignment.max(1)
  }

  // - 作用：纹理上传每行字节数的
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::optimalRowPitchAlignment(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn optimalRowPitchAlignment(&self) -> u32 {
    self.limits.optimalRowPitchAlignment.max(1)
  }

  // - 作用：线性资源与图像资源共
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`caps::bufferImageGranularity(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bufferImageGranularity(&self) -> u32 {
    self.limits.bufferImageGranularity.max(1)
  }

  // - 作用：UBO 动态偏移是否满足对
  // - 参数：（&self，self：借用）；（u32，offset：整数）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`caps::uboOffsetAligned(self, offset)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn uboOffsetAligned(&self, offset: u32) -> bool {
    let align = self.minUniformOffsetAlignment();
    offset.is_multiple_of(align)
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Tier，值结果）
  // - 常见使用方法：`caps::selectTier(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn selectTier(&self) -> Tier {
    if self.hasRayQueryHardware() && self.computeIsNative() && self.supportsGeometryShader() {
      Tier::L4
    } else if self.supportsGeometryShader() && self.supportsAnisotropy() && self.maxTextureSize() >= 8192 {
      Tier::L3
    } else if self.computeIsNative() {
      Tier::L2
    } else if self.supportsCompute() {
      Tier::L1
    } else {
      Tier::L0
    }
  }
}

#[cfg(test)]
#[path = "../tests_src/caps__tests.rs"]
mod tests;
