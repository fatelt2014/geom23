//! 本文件是 `01_geom23_sdk/gpu/src/caps.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/caps__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

// sdk · geom23::core::mem::align::alignUp(value: usize, align: usize) -> usize
//   align 必须是 2 的幂；这里验证 caps 给出的对齐值能直接喂给它
//   来源 01_geom23_sdk/core/src/mem/align.rs
use crate::mem::alignUp;

#[test]
fn desktop_supports_bc_but_gles_does_not() {
  let desktop = Caps::desktopPreset();
  assert!(desktop.supportsSampled(BlockFormat::Bc7));
  assert!(desktop.supportsLinearFilter(BlockFormat::Bc7));
  assert!(!desktop.supportsSampled(BlockFormat::Astc4x4));

  let gles = Caps::glesPreset();
  assert!(!gles.supportsSampled(BlockFormat::Bc7));
  assert!(gles.supportsSampled(BlockFormat::Etc2Rgba));
  // 保底格式两边都有。
  assert!(gles.supportsSampled(BlockFormat::Rgba8));
}

#[test]
fn gles_preset_supports_nothing() {
  // 预设描述 ES 3.0 下限：没有 compute shader（3.1 才有），也没有模拟通路（那要真机实测）。
  let caps = Caps::glesPreset();
  assert!(!caps.supportsCompute());
  assert!(!caps.computeIsNative());
  assert!(!caps.computeIsEmulated());
}

#[test]
fn gles_runtime_separates_native_from_emulated() {
  let es30 = Caps::glesRuntime((3, 0), true);
  assert!(es30.supportsCompute());
  assert!(!es30.computeIsNative());
  assert!(es30.computeIsEmulated());

  // 浮点纹理不可渲染：模拟通路也跑不起来，必须如实报不可用。
  let no_float = Caps::glesRuntime((3, 0), false);
  assert!(!no_float.supportsCompute());

  let es31 = Caps::glesRuntime((3, 1), false);
  assert!(es31.supportsCompute());
  assert!(es31.computeIsNative());
  assert!(!es31.computeIsEmulated());

  // ES 2.0：两样都没有。
  let es20 = Caps::glesRuntime((2, 0), true);
  assert!(!es20.supportsCompute());
}

#[test]
fn fallback_supports_nothing() {
  let caps = Caps::fallback();
  for f in [BlockFormat::Bc1, BlockFormat::Rgba8, BlockFormat::Astc4x4] {
    assert!(!caps.supportsSampled(f));
    assert_eq!(caps.formatFeatures(f), FormatFeatures::empty());
  }
}

#[test]
fn features_are_per_capability() {
  let mut caps = Caps::fallback();
  caps.setFormat(BlockFormat::Bc7, FormatFeatures::SAMPLED);
  assert!(caps.supportsSampled(BlockFormat::Bc7));
  // 声明支持但只允许最近邻：这正是低端驱动会出现的组合。
  assert!(!caps.supportsLinearFilter(BlockFormat::Bc7));
  assert!(!caps.supportsRenderable(BlockFormat::Bc7));

  caps.setFormat(
    BlockFormat::Rgba8,
    FormatFeatures::sampled(true).union(FormatFeatures::RENDERABLE),
  );
  assert!(caps.supportsLinearFilter(BlockFormat::Rgba8));
  assert!(caps.supportsRenderable(BlockFormat::Rgba8));
  assert!(!caps.supportsStorage(BlockFormat::Rgba8));
}

#[test]
fn limits_are_checked_through_the_table_only() {
  let caps = Caps::glesPreset();
  assert!(caps.textureSizeOk(8192, 8192));
  assert!(!caps.textureSizeOk(8193, 1));
  assert!(caps.uboOffsetAligned(256));
  assert!(!caps.uboOffsetAligned(100));
}

#[test]
fn alignment_values_are_power_of_two_and_align_up_can_eat_them() {
  let caps = Caps::fallback();
  let ubo = caps.minUniformOffsetAlignment();
  let row = caps.optimalRowPitchAlignment();
  let granularity = caps.bufferImageGranularity();

  // 对齐值必须是 2 的幂，才能传给 `alignUp`。
  assert!(ubo.is_power_of_two());
  assert!(row.is_power_of_two());
  assert!(granularity.is_power_of_two());
  assert!(ubo > 0 && row > 0 && granularity > 0);

  // 1 字节向上对齐到对齐值，结果就是对齐值本身。
  assert_eq!(alignUp(1, ubo as usize), ubo as usize);
  assert_eq!(alignUp(1, row as usize), row as usize);
  assert_eq!(alignUp(1, granularity as usize), granularity as usize);
}

#[test]
fn fallback_is_the_conservative_lower_bound_before_probe() {
  let caps = Caps::fallback();
  assert_eq!(caps.optimalRowPitchAlignment(), DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT);
  assert_eq!(caps.minUniformOffsetAlignment(), DEFAULT_MIN_OFFSET_ALIGNMENT);
  assert_eq!(caps.bufferImageGranularity(), DEFAULT_BUFFER_IMAGE_GRANULARITY);
}

// 三个对齐概念数值可能相同，但语义不同：别名粒度必须大于等于行 pitch，
// 否则「缓冲 + 纹理共用一段显存」的槽位会被行对齐切开。
#[test]
fn granularity_is_not_the_row_pitch() {
  let caps = Caps::fallback();
  assert!(
    caps.bufferImageGranularity() >= caps.optimalRowPitchAlignment(),
    "别名粒度不能小于行 pitch，否则同一段显存会被两种资源以不同对齐解读"
  );
}

// device 落地后只换数据源：从 `DeviceLimits` 进来，查询结果跟着变，调用方不动。
#[test]
fn device_limits_feed_every_query() {
  let limits = DeviceLimits {
    maxTextureSize: 4096,
    minUniformBufferOffsetAlignment: 64,
    optimalRowPitchAlignment: 128,
    bufferImageGranularity: 1024,
    ..DeviceLimits::conservativeLowerBound()
  };
  let caps = Caps::fromLimits(limits);

  assert_eq!(caps.maxTextureSize(), 4096);
  assert!(caps.textureSizeOk(4096, 4096));
  assert!(!caps.textureSizeOk(4097, 1));
  assert_eq!(caps.minUniformOffsetAlignment(), 64);
  assert_eq!(caps.optimalRowPitchAlignment(), 128);
  assert_eq!(caps.bufferImageGranularity(), 1024);
  // 上限类字段是两个方向相反的「保守」：设备给的小值必须被采纳。
  assert_eq!(caps.maxTextureLayers(), 256);
}

// 设备报 0（某些驱动在查询失败时这么干）不能变成除零。
#[test]
fn zero_limits_are_clamped_to_one() {
  let limits = DeviceLimits {
    minUniformBufferOffsetAlignment: 0,
    minStorageBufferOffsetAlignment: 0,
    optimalRowPitchAlignment: 0,
    bufferImageGranularity: 0,
    ..DeviceLimits::conservativeLowerBound()
  };
  let caps = Caps::fromLimits(limits);
  assert_eq!(caps.minUniformOffsetAlignment(), 1);
  assert_eq!(caps.minStorageBufferOffsetAlignment(), 1);
  assert_eq!(caps.optimalRowPitchAlignment(), 1);
  assert_eq!(caps.bufferImageGranularity(), 1);
  assert!(caps.uboOffsetAligned(0));
}

/// 台账 #7：选档只看能力位，档位单调；兜底表落 L0，桌面预设不低于 L2。
#[test]
fn tier_selection_follows_caps_bits() {
  let fallback = Caps::fallback();
  assert_eq!(fallback.selectTier(), Tier::L0);

  let desktop = Caps::desktopPreset();
  assert!(desktop.selectTier() >= Tier::L2);

  // 档位短名非空，且五档各有名字。
  for tier in [Tier::L0, Tier::L1, Tier::L2, Tier::L3, Tier::L4] {
    assert!(!tier.label().is_empty());
  }

  // 只开模拟计算：落 L1，不拔高到 L2。
  let emulated = Caps::glesRuntime((3, 0), true);
  assert_eq!(emulated.selectTier(), Tier::L1);
}

/// 台账 #7 端到端选档表：五档都必须能从**真实能力构造器**到达，
/// 且判据顺序是 L4 → L3 → L2 → L1 → L0（高优先级条件先命中）。
///
/// 注意：这验证的是「能力位 → 档位」的决策链；`VkPhysicalDeviceLimits`
/// 真机查询 → `Caps::fromLimits` 的设备侧接线仍在 `device.rs` 待接
/// （见台账 #7 卡点），故这里不声称已做真机五档跑通。
#[test]
fn all_five_tiers_are_reachable_from_real_constructors() {
  // L0：无计算、无几何着色器的保守兜底。
  assert_eq!(Caps::fallback().selectTier(), Tier::L0);

  // L1：GLES 3.0 + 浮点可渲染，只有片元模拟计算。
  assert_eq!(Caps::glesRuntime((3, 0), true).selectTier(), Tier::L1);

  // L2：有原生 compute，但没有几何着色器/各向异性/大纹理（够不到 L3）。
  let mut l2 = Caps::fallback();
  l2.setCompute(true, false);
  assert_eq!(l2.selectTier(), Tier::L2);

  // L3：几何着色器 + 各向异性 + ≥8192 纹理；无硬件光追（L4 不命中）。
  let mut l3 = Caps::fallback();
  l3.limits.supportsGeometryShader = true;
  l3.limits.supportsAnisotropy = true;
  l3.limits.maxTextureSize = 8192;
  assert_eq!(l3.selectTier(), Tier::L3);

  // L4：硬件光追位 + 原生 compute + 几何着色器（桌面预设已含后两者）。
  let mut l4 = Caps::desktopPreset();
  l4.setRayQueryHardware(true);
  assert_eq!(l4.selectTier(), Tier::L4);

  // 优先级：L4 的三个条件缺一不可——去掉光追位就掉到 L3（桌面预设满足 L3）。
  let mut not_l4 = Caps::desktopPreset();
  not_l4.setRayQueryHardware(false);
  assert_eq!(not_l4.selectTier(), Tier::L3);
}

/// 台账 #13 联动：CPU 设备不参与 GPU 选档，其能力表是保守 L0。
/// 设备类型整数 → `DeviceKind` 的映射在 `adapter.rs` 单测覆盖；
/// 这里钉住「CPU 兜底 = L0」这条选档结论，防止以后误把 CPU 抬到计算档。
#[test]
fn cpu_fallback_never_rises_above_l0() {
  assert_eq!(Caps::fallback().selectTier(), Tier::L0);
  let mut cpu_like = Caps::fallback();
  cpu_like.setCompute(false, false);
  assert_eq!(cpu_like.selectTier(), Tier::L0);
}
