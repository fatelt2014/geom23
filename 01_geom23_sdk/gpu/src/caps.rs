// USD 符合性待核：未过契约 §21 三闸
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

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 能采样 + 能线性过滤——绝大多数纹理的唯一要求。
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
    pub max_texture_size: u32,
    pub max_texture_layers: u32,
    pub max_vertex_attributes: u32,
    pub max_push_constant_size: u32,
    pub max_framebuffer_width: u32,
    pub max_framebuffer_height: u32,
    /// `minUniformBufferOffsetAlignment`。
    pub min_uniform_buffer_offset_alignment: u32,
    /// `minStorageBufferOffsetAlignment`。
    pub min_storage_buffer_offset_alignment: u32,
    /// `optimalBufferCopyRowPitchAlignment`。
    pub optimal_row_pitch_alignment: u32,
    /// `bufferImageGranularity`。
    pub buffer_image_granularity: u32,
    /// 有**原生**计算通路（Vulkan 的 compute 队列 / ES 3.1 的 `glDispatchCompute`）。
    pub supports_compute: bool,
    /// 没有原生 dispatch，但能把内核写成片元着色器跑（ES 3.0 + 浮点可渲染纹理）。
    /// 与 `supports_compute` 互不影响：ES 3.0 是「假 + 真」，Vulkan 是「真 + 假」。
    pub compute_emulated: bool,
    pub supports_geometry_shader: bool,
    pub supports_timestamp_query: bool,
    pub supports_anisotropy: bool,
    /// **驱动层**支持硬件光追三条扩展（`VK_KHR_acceleration_structure` /
    /// `VK_KHR_ray_query` / `VK_KHR_deferred_host_operations`）。
    ///
    /// 这与「本仓库能跑硬件光追」是两件事：`accel.rs`（BLAS/TLAS）没接通之前，
    /// [`Caps::supports_ray_query`] 必须为假——能力位只报**能真跑**，不报硬件具备。
    pub ray_query_hardware: bool,
}

impl DeviceLimits {
    /// 保守下限：没查到设备时用这一份。
    ///
    /// **不是猜测值**：每个字段要么取自规范下限、要么取一个「偏大才安全」的常见上限
    /// （见各 `DEFAULT_*` 的注释）。上限类字段（如 `max_texture_size`）取保守的小值，
    /// 对齐类字段取保守的大值——两个方向的「保守」含义相反，别弄反。
    pub const fn conservative_lower_bound() -> Self {
        Self {
            max_texture_size: 2048,
            max_texture_layers: 256,
            max_vertex_attributes: 16,
            max_push_constant_size: 128,
            max_framebuffer_width: 2048,
            max_framebuffer_height: 2048,
            min_uniform_buffer_offset_alignment: DEFAULT_MIN_OFFSET_ALIGNMENT,
            min_storage_buffer_offset_alignment: DEFAULT_MIN_OFFSET_ALIGNMENT,
            optimal_row_pitch_alignment: DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT,
            buffer_image_granularity: DEFAULT_BUFFER_IMAGE_GRANULARITY,
            supports_compute: false,
            compute_emulated: false,
            supports_geometry_shader: false,
            supports_timestamp_query: false,
            supports_anisotropy: false,
            ray_query_hardware: false,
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
    /// 档位短名（日志 / 面板一行用）。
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
    /// 没有查到物理设备时的能力表：保守下限。
    ///
    /// 用途：`gpu::device` 还没落地、单测、以及「设备查询失败」时的兜底。
    /// 拿到设备后一律改走 [`Caps::from_limits`]，不要在这份上改字段。
    pub fn fallback() -> Self {
        Self::from_limits(DeviceLimits::conservative_lower_bound())
    }

    /// 用设备读数构造。`gpu::device` 落地后从这里进来。
    ///
    /// 逐格式能力不在 `VkPhysicalDeviceLimits` 里，构造完再用 [`Caps::set_format`] 填。
    pub fn from_limits(limits: DeviceLimits) -> Self {
        Self {
            limits,
            formats: vec![FormatFeatures::empty(); BlockFormat::COUNT],
        }
    }

    /// 桌面（Vulkan / D3D12 级）保守预设：BC 全系 + RGBA8。
    ///
    /// 仅供测试与「能力查询尚未接上」时的兜底；真实能力必须查询设备。
    pub fn desktop_preset() -> Self {
        let mut caps = Self::fallback();
        caps.limits.max_texture_size = 16384;
        caps.limits.max_texture_layers = 2048;
        caps.limits.max_vertex_attributes = 32;
        caps.limits.max_framebuffer_width = 16384;
        caps.limits.max_framebuffer_height = 16384;
        caps.limits.supports_compute = true;
        caps.limits.supports_geometry_shader = true;
        caps.limits.supports_timestamp_query = true;
        caps.limits.supports_anisotropy = true;
        for f in [
            BlockFormat::Bc1,
            BlockFormat::Bc3,
            BlockFormat::Bc4,
            BlockFormat::Bc5,
            BlockFormat::Bc6H,
            BlockFormat::Bc7,
        ] {
            caps.set_format(f, FormatFeatures::sampled(true));
        }
        for f in [
            BlockFormat::Rgba8,
            BlockFormat::Rgba8Srgb,
            BlockFormat::R8,
            BlockFormat::Rg8,
        ] {
            caps.set_format(
                f,
                FormatFeatures::sampled(true)
                    .union(FormatFeatures::RENDERABLE)
                    .union(FormatFeatures::STORAGE),
            );
        }
        caps
    }

    /// GLES3 级预设：只有 ETC2 / EAC 与未压缩，**没有 BC**。
    ///
    /// 计算位在这里是**假**：ES 3.0 核心没有 compute shader（3.1 才进核心），
    /// 所以这份预设描述的是 ES 3.0 的下限事实。真机上能跑「片元着色器模拟计算」时，
    /// 用 [`Caps::gles_runtime`] 把 `compute_emulated` 打开；别在这一份上改，它会被多处共用。
    pub fn gles_preset() -> Self {
        let mut caps = Self::fallback();
        caps.limits.max_texture_size = 8192;
        caps.limits.max_texture_layers = 256;
        caps.limits.max_vertex_attributes = 16;
        caps.limits.supports_compute = false;
        caps.limits.compute_emulated = false;
        caps.limits.supports_anisotropy = true;
        for f in [
            BlockFormat::Etc2Rgb,
            BlockFormat::Etc2Rgba,
            BlockFormat::EacR11,
            BlockFormat::EacRg11,
        ] {
            caps.set_format(f, FormatFeatures::sampled(true));
        }
        for f in [
            BlockFormat::Rgba8,
            BlockFormat::Rgba8Srgb,
            BlockFormat::R8,
            BlockFormat::Rg8,
        ] {
            caps.set_format(
                f,
                FormatFeatures::sampled(true).union(FormatFeatures::RENDERABLE),
            );
        }
        caps
    }

    pub fn set_format(&mut self, format: BlockFormat, features: FormatFeatures) {
        self.formats[format.index()] = features;
    }

    /// 是什么：按真机 GLES 的实测结果给出能力表（在 [`Caps::gles_preset`] 之上只改计算位）。
    /// 参数：`es` 实际版本 `(主, 次)`（来自 `glGetString(GL_VERSION)`）；
    /// `float_color_renderable` 有没有 `EXT_color_buffer_float`（`R32F` 能否当渲染目标）。
    /// 返回：ES ≥ 3.1 → `supports_compute = true`（原生 dispatch 存在的规范事实）；
    /// ES 3.0 且浮点可渲染 → `compute_emulated = true`；其余两个都是 `false`。
    /// 用在哪：`gles` 档的能力表装配；案例的三档门禁读这一份。
    pub fn gles_runtime(es: (u32, u32), float_color_renderable: bool) -> Self {
        let mut caps = Self::gles_preset();
        caps.limits.supports_compute = es.0 > 3 || (es.0 == 3 && es.1 >= 1);
        caps.limits.compute_emulated = !caps.limits.supports_compute && es.0 >= 3 && float_color_renderable;
        caps
    }

    /// 是什么：直接改计算位（给「查到了原生 compute 队列」的 Vulkan 路径用）。
    /// 参数：`native` 有原生 dispatch；`emulated` 只有模拟通路。
    /// 返回：无。
    /// 用在哪：`device` 建完设备后按 `compute_family` 的真实结果落位。
    pub fn set_compute(&mut self, native: bool, emulated: bool) {
        self.limits.supports_compute = native;
        self.limits.compute_emulated = emulated;
    }

    pub fn format_features(&self, format: BlockFormat) -> FormatFeatures {
        self.formats
            .get(format.index())
            .copied()
            .unwrap_or(FormatFeatures::empty())
    }

    /// 是否能作为采样源使用。
    pub fn supports_sampled(&self, format: BlockFormat) -> bool {
        self.format_features(format)
            .contains(FormatFeatures::SAMPLED)
    }

    /// 是否能线性过滤（缩小时不出现硬块）。
    pub fn supports_linear_filter(&self, format: BlockFormat) -> bool {
        self.format_features(format)
            .contains(FormatFeatures::FILTER_LINEAR)
    }

    pub fn supports_renderable(&self, format: BlockFormat) -> bool {
        self.format_features(format)
            .contains(FormatFeatures::RENDERABLE)
    }

    pub fn supports_storage(&self, format: BlockFormat) -> bool {
        self.format_features(format)
            .contains(FormatFeatures::STORAGE)
    }

    /// 纹理尺寸是否在限制内。
    pub fn texture_size_ok(&self, width: u32, height: u32) -> bool {
        let max = self.limits.max_texture_size;
        width <= max && height <= max
    }

    /// 纹理上限（边长）。
    pub fn max_texture_size(&self) -> u32 {
        self.limits.max_texture_size
    }

    /// 纹理层数上限。
    pub fn max_texture_layers(&self) -> u32 {
        self.limits.max_texture_layers
    }

    /// 顶点属性槽位上限。
    pub fn max_vertex_attributes(&self) -> u32 {
        self.limits.max_vertex_attributes
    }

    /// push constant 字节上限。
    pub fn max_push_constant_size(&self) -> u32 {
        self.limits.max_push_constant_size
    }

    pub fn max_framebuffer_width(&self) -> u32 {
        self.limits.max_framebuffer_width
    }

    pub fn max_framebuffer_height(&self) -> u32 {
        self.limits.max_framebuffer_height
    }

    /// 能不能跑计算内核（原生 dispatch 或 ES 3.0 模拟，任一即可）。
    ///
    /// 想知道是哪一种，用 [`Self::compute_is_native`]：面板上必须区分，
    /// 「模拟」不许写成「硬件光追」。
    pub fn supports_compute(&self) -> bool {
        self.limits.supports_compute || self.limits.compute_emulated
    }

    /// 有原生 dispatch（Vulkan compute 队列 / ES 3.1）。
    pub fn compute_is_native(&self) -> bool {
        self.limits.supports_compute
    }

    /// 只有模拟通路（ES 3.0 片元着色器）。此时 `supports_compute` 也为真。
    pub fn compute_is_emulated(&self) -> bool {
        self.limits.compute_emulated && !self.limits.supports_compute
    }

    /// 驱动层是否具备硬件光追扩展（真机事实，不等于本仓库已实现）。
    pub fn has_ray_query_hardware(&self) -> bool {
        self.limits.ray_query_hardware
    }

    /// 写「驱动层光追扩展」这一位（只有 `Device::create` 之后的真查结果能写）。
    pub fn set_ray_query_hardware(&mut self, on: bool) {
        self.limits.ray_query_hardware = on;
    }

    /// 能不能用硬件光追（`ray query`）跑内核。
    ///
    /// **现在恒假**：`accel.rs`（BLAS/TLAS 构建）与 ray-query 着色器都没接通，
    /// 只有扩展位为真不足以派发一条真光追。接通后这一行改成
    /// `self.limits.ray_query_hardware && crate::accel::AVAILABLE`——
    /// 在那之前任何面板写「硬件光追」都是假话。
    pub fn supports_ray_query(&self) -> bool {
        false
    }

    pub fn supports_geometry_shader(&self) -> bool {
        self.limits.supports_geometry_shader
    }

    pub fn supports_timestamp_query(&self) -> bool {
        self.limits.supports_timestamp_query
    }

    pub fn supports_anisotropy(&self) -> bool {
        self.limits.supports_anisotropy
    }

    /// UBO 动态偏移的字节对齐（Vulkan `minUniformBufferOffsetAlignment`）。
    ///
    /// 上层算 UBO 偏移一律走这里。返回值保证 ≥ 1。
    pub fn min_uniform_offset_alignment(&self) -> u32 {
        self.limits.min_uniform_buffer_offset_alignment.max(1)
    }

    /// SSBO 动态偏移的字节对齐（Vulkan `minStorageBufferOffsetAlignment`）。
    pub fn min_storage_buffer_offset_alignment(&self) -> u32 {
        self.limits.min_storage_buffer_offset_alignment.max(1)
    }

    /// 纹理上传每行字节数的对齐（Vulkan `optimalBufferCopyRowPitchAlignment`）。
    ///
    /// 配合 `compress::format::align_row_pitch` 把行字节数补齐；返回值保证 ≥ 1。
    /// **不要**拿它去对齐 texel 尺寸（那是 `BlockFormat::info().block` 的事）。
    pub fn optimal_row_pitch_alignment(&self) -> u32 {
        self.limits.optimal_row_pitch_alignment.max(1)
    }

    /// 线性资源与图像资源共用显存时的粒度（Vulkan `bufferImageGranularity`）。
    ///
    /// `render::graph` 的别名槽位按它对齐：同一块显存先后被当缓冲与纹理时，
    /// 起始位置必须按这个粒度分隔。**不要**用行 pitch 或 UBO 偏移对齐顶替。
    pub fn buffer_image_granularity(&self) -> u32 {
        self.limits.buffer_image_granularity.max(1)
    }

    /// UBO 动态偏移是否满足对齐要求（否则描述符绑定会错位）。
    pub fn ubo_offset_aligned(&self, offset: u32) -> bool {
        let align = self.min_uniform_offset_alignment();
        offset.is_multiple_of(align)
    }

    /// 是什么：按能力位选出 L0–L4 档位（台账 #7）。
    /// 参数：无；读本表已有的能力位。
    /// 返回：[`Tier`]。判据全部来自表内读数，不出现型号字符串。
    /// 用在哪：启动装配时定档；日志打 `Tier::label`，面板与绘制通路按档取能力。
    pub fn select_tier(&self) -> Tier {
        if self.has_ray_query_hardware() && self.compute_is_native() && self.supports_geometry_shader()
        {
            Tier::L4
        } else if self.supports_geometry_shader()
            && self.supports_anisotropy()
            && self.max_texture_size() >= 8192
        {
            Tier::L3
        } else if self.compute_is_native() {
            Tier::L2
        } else if self.supports_compute() {
            Tier::L1
        } else {
            Tier::L0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // sdk · geom23_core::mem::align::align_up(value: usize, align: usize) -> usize
    //   align 必须是 2 的幂；这里验证 caps 给出的对齐值能直接喂给它
    //   来源 01_geom23_sdk/core/src/mem/align.rs
    use geom23_core::mem::align::align_up;

    #[test]
    fn desktop_supports_bc_but_gles_does_not() {
        let desktop = Caps::desktop_preset();
        assert!(desktop.supports_sampled(BlockFormat::Bc7));
        assert!(desktop.supports_linear_filter(BlockFormat::Bc7));
        assert!(!desktop.supports_sampled(BlockFormat::Astc4x4));

        let gles = Caps::gles_preset();
        assert!(!gles.supports_sampled(BlockFormat::Bc7));
        assert!(gles.supports_sampled(BlockFormat::Etc2Rgba));
        // 保底格式两边都有。
        assert!(gles.supports_sampled(BlockFormat::Rgba8));
    }

    #[test]
    fn gles_preset_supports_nothing() {
        // 预设描述 ES 3.0 下限：没有 compute shader（3.1 才有），也没有模拟通路（那要真机实测）。
        let caps = Caps::gles_preset();
        assert!(!caps.supports_compute());
        assert!(!caps.compute_is_native());
        assert!(!caps.compute_is_emulated());
    }

    #[test]
    fn gles_runtime_separates_native_from_emulated() {
        let es30 = Caps::gles_runtime((3, 0), true);
        assert!(es30.supports_compute());
        assert!(!es30.compute_is_native());
        assert!(es30.compute_is_emulated());

        // 浮点纹理不可渲染：模拟通路也跑不起来，必须如实报不可用。
        let no_float = Caps::gles_runtime((3, 0), false);
        assert!(!no_float.supports_compute());

        let es31 = Caps::gles_runtime((3, 1), false);
        assert!(es31.supports_compute());
        assert!(es31.compute_is_native());
        assert!(!es31.compute_is_emulated());

        // ES 2.0：两样都没有。
        let es20 = Caps::gles_runtime((2, 0), true);
        assert!(!es20.supports_compute());
    }

    #[test]
    fn fallback_supports_nothing() {
        let caps = Caps::fallback();
        for f in [BlockFormat::Bc1, BlockFormat::Rgba8, BlockFormat::Astc4x4] {
            assert!(!caps.supports_sampled(f));
            assert_eq!(caps.format_features(f), FormatFeatures::empty());
        }
    }

    #[test]
    fn features_are_per_capability() {
        let mut caps = Caps::fallback();
        caps.set_format(BlockFormat::Bc7, FormatFeatures::SAMPLED);
        assert!(caps.supports_sampled(BlockFormat::Bc7));
        // 声明支持但只允许最近邻：这正是低端驱动会出现的组合。
        assert!(!caps.supports_linear_filter(BlockFormat::Bc7));
        assert!(!caps.supports_renderable(BlockFormat::Bc7));

        caps.set_format(
            BlockFormat::Rgba8,
            FormatFeatures::sampled(true).union(FormatFeatures::RENDERABLE),
        );
        assert!(caps.supports_linear_filter(BlockFormat::Rgba8));
        assert!(caps.supports_renderable(BlockFormat::Rgba8));
        assert!(!caps.supports_storage(BlockFormat::Rgba8));
    }

    #[test]
    fn limits_are_checked_through_the_table_only() {
        let caps = Caps::gles_preset();
        assert!(caps.texture_size_ok(8192, 8192));
        assert!(!caps.texture_size_ok(8193, 1));
        assert!(caps.ubo_offset_aligned(256));
        assert!(!caps.ubo_offset_aligned(100));
    }

    #[test]
    fn alignment_values_are_power_of_two_and_align_up_can_eat_them() {
        let caps = Caps::fallback();
        let ubo = caps.min_uniform_offset_alignment();
        let row = caps.optimal_row_pitch_alignment();
        let granularity = caps.buffer_image_granularity();

        // 对齐值必须是 2 的幂，才能传给 `align_up`。
        assert!(ubo.is_power_of_two());
        assert!(row.is_power_of_two());
        assert!(granularity.is_power_of_two());
        assert!(ubo > 0 && row > 0 && granularity > 0);

        // 1 字节向上对齐到对齐值，结果就是对齐值本身。
        assert_eq!(align_up(1, ubo as usize), ubo as usize);
        assert_eq!(align_up(1, row as usize), row as usize);
        assert_eq!(align_up(1, granularity as usize), granularity as usize);
    }

    #[test]
    fn fallback_is_the_conservative_lower_bound_before_probe() {
        let caps = Caps::fallback();
        assert_eq!(
            caps.optimal_row_pitch_alignment(),
            DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT
        );
        assert_eq!(
            caps.min_uniform_offset_alignment(),
            DEFAULT_MIN_OFFSET_ALIGNMENT
        );
        assert_eq!(
            caps.buffer_image_granularity(),
            DEFAULT_BUFFER_IMAGE_GRANULARITY
        );
    }

    // 三个对齐概念数值可能相同，但语义不同：别名粒度必须大于等于行 pitch，
    // 否则「缓冲 + 纹理共用一段显存」的槽位会被行对齐切开。
    #[test]
    fn granularity_is_not_the_row_pitch() {
        let caps = Caps::fallback();
        assert!(
            caps.buffer_image_granularity() >= caps.optimal_row_pitch_alignment(),
            "别名粒度不能小于行 pitch，否则同一段显存会被两种资源以不同对齐解读"
        );
    }

    // device 落地后只换数据源：从 `DeviceLimits` 进来，查询结果跟着变，调用方不动。
    #[test]
    fn device_limits_feed_every_query() {
        let limits = DeviceLimits {
            max_texture_size: 4096,
            min_uniform_buffer_offset_alignment: 64,
            optimal_row_pitch_alignment: 128,
            buffer_image_granularity: 1024,
            ..DeviceLimits::conservative_lower_bound()
        };
        let caps = Caps::from_limits(limits);

        assert_eq!(caps.max_texture_size(), 4096);
        assert!(caps.texture_size_ok(4096, 4096));
        assert!(!caps.texture_size_ok(4097, 1));
        assert_eq!(caps.min_uniform_offset_alignment(), 64);
        assert_eq!(caps.optimal_row_pitch_alignment(), 128);
        assert_eq!(caps.buffer_image_granularity(), 1024);
        // 上限类字段是两个方向相反的「保守」：设备给的小值必须被采纳。
        assert_eq!(caps.max_texture_layers(), 256);
    }

    // 设备报 0（某些驱动在查询失败时这么干）不能变成除零。
    #[test]
    fn zero_limits_are_clamped_to_one() {
        let limits = DeviceLimits {
            min_uniform_buffer_offset_alignment: 0,
            min_storage_buffer_offset_alignment: 0,
            optimal_row_pitch_alignment: 0,
            buffer_image_granularity: 0,
            ..DeviceLimits::conservative_lower_bound()
        };
        let caps = Caps::from_limits(limits);
        assert_eq!(caps.min_uniform_offset_alignment(), 1);
        assert_eq!(caps.min_storage_buffer_offset_alignment(), 1);
        assert_eq!(caps.optimal_row_pitch_alignment(), 1);
        assert_eq!(caps.buffer_image_granularity(), 1);
        assert!(caps.ubo_offset_aligned(0));
    }

    /// 台账 #7：选档只看能力位，档位单调；兜底表落 L0，桌面预设不低于 L2。
    #[test]
    fn tier_selection_follows_caps_bits() {
        let fallback = Caps::fallback();
        assert_eq!(fallback.select_tier(), Tier::L0);

        let desktop = Caps::desktop_preset();
        assert!(desktop.select_tier() >= Tier::L2);

        // 档位短名非空，且五档各有名字。
        for tier in [Tier::L0, Tier::L1, Tier::L2, Tier::L3, Tier::L4] {
            assert!(!tier.label().is_empty());
        }

        // 只开模拟计算：落 L1，不拔高到 L2。
        let emulated = Caps::gles_runtime((3, 0), true);
        assert_eq!(emulated.select_tier(), Tier::L1);
    }

    /// 台账 #7 端到端选档表：五档都必须能从**真实能力构造器**到达，
    /// 且判据顺序是 L4 → L3 → L2 → L1 → L0（高优先级条件先命中）。
    ///
    /// 注意：这验证的是「能力位 → 档位」的决策链；`VkPhysicalDeviceLimits`
    /// 真机查询 → `Caps::from_limits` 的设备侧接线仍在 `device.rs` 待接
    /// （见台账 #7 卡点），故这里不声称已做真机五档跑通。
    #[test]
    fn all_five_tiers_are_reachable_from_real_constructors() {
        // L0：无计算、无几何着色器的保守兜底。
        assert_eq!(Caps::fallback().select_tier(), Tier::L0);

        // L1：GLES 3.0 + 浮点可渲染，只有片元模拟计算。
        assert_eq!(
            Caps::gles_runtime((3, 0), true).select_tier(),
            Tier::L1
        );

        // L2：有原生 compute，但没有几何着色器/各向异性/大纹理（够不到 L3）。
        let mut l2 = Caps::fallback();
        l2.set_compute(true, false);
        assert_eq!(l2.select_tier(), Tier::L2);

        // L3：几何着色器 + 各向异性 + ≥8192 纹理；无硬件光追（L4 不命中）。
        let mut l3 = Caps::fallback();
        l3.limits.supports_geometry_shader = true;
        l3.limits.supports_anisotropy = true;
        l3.limits.max_texture_size = 8192;
        assert_eq!(l3.select_tier(), Tier::L3);

        // L4：硬件光追位 + 原生 compute + 几何着色器（桌面预设已含后两者）。
        let mut l4 = Caps::desktop_preset();
        l4.set_ray_query_hardware(true);
        assert_eq!(l4.select_tier(), Tier::L4);

        // 优先级：L4 的三个条件缺一不可——去掉光追位就掉到 L3（桌面预设满足 L3）。
        let mut not_l4 = Caps::desktop_preset();
        not_l4.set_ray_query_hardware(false);
        assert_eq!(not_l4.select_tier(), Tier::L3);
    }

    /// 台账 #13 联动：CPU 设备不参与 GPU 选档，其能力表是保守 L0。
    /// 设备类型整数 → `DeviceKind` 的映射在 `adapter.rs` 单测覆盖；
    /// 这里钉住「CPU 兜底 = L0」这条选档结论，防止以后误把 CPU 抬到计算档。
    #[test]
    fn cpu_fallback_never_rises_above_l0() {
        assert_eq!(Caps::fallback().select_tier(), Tier::L0);
        let mut cpu_like = Caps::fallback();
        cpu_like.set_compute(false, false);
        assert_eq!(cpu_like.select_tier(), Tier::L0);
    }
}
