// USD 符合性待核：未过契约 §21 三闸
//! 是什么：多重采样：采样数选择、解析与显存估算。
//! 参数和返回：MsaaDesc{samples, resolve}；pick_samples(want, available)；vram_bytes(...)。
//! 一般用法：采样数向下取最近可用，切档时要重建目标。
//! 用在案例：暂无
//! 公式：显存 ≈ W·H·samples·(color_bytes + depth_bytes)；解析平均 c = (1/N)·Σcᵢ
//! 符号：W、H 像素尺寸；samples 每像素采样数 N；cᵢ 第 i 个样本颜色；color_bytes、depth_bytes 每样本单通道字节数
//! 核心思想：只对覆盖边缘的像素付多采样代价；解析时对 N 个样本求平均得最终像素；采样数只能取硬件档位（2/4/8），请求值向下取最近可用档

use geom23_gpu::texture::bytes_for_bpp;

/// 桌面与移动设备常见的可用采样数，按升序。
///
/// 只用于「没拿到设备能力表」时的兜底与单测；真实可用集合来自 `gpu::caps`。
pub const COMMON_SAMPLES: &[u8] = &[1, 2, 4, 8];

/// 支持的采样数上限（超过它的配置一律按 8 处理，不做 16×）。
pub const MAX_SAMPLES: u8 = 8;

/// resolve 方式。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Resolve {
    /// 平均所有样本。不透明内容用。
    #[default]
    Average,
    /// 只取第一个样本。半透明叠层用，避开「边缘发暗」。
    Sample0,
}

/// MSAA 描述。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MsaaDesc {
    /// 采样数：1 表示关闭。必须是设备支持的离散值，由 [`pick_samples`] 选出。
    pub samples: u8,
    /// resolve 方式。
    pub resolve: Resolve,
}

impl Default for MsaaDesc {
    fn default() -> Self {
        Self::OFF
    }
}

impl MsaaDesc {
    /// 关闭 MSAA。
    pub const OFF: Self = Self {
        samples: 1,
        resolve: Resolve::Average,
    };

    /// 按目标采样数构造，采样数被约束到 `[1, MAX_SAMPLES]` 且必须是 2 的幂。
    ///
    /// 这里只做「配置合法性」检查，不查设备能力——设备能力交给 [`pick_samples`]。
    pub fn new(samples: u8) -> Self {
        Self {
            samples: normalize_want(samples),
            resolve: Resolve::Average,
        }
    }

    /// 是否开启。
    pub fn is_enabled(&self) -> bool {
        self.samples > 1
    }

    /// 按设备能力降级后的描述。
    pub fn clamped(&self, available: &[u8]) -> Self {
        Self {
            samples: pick_samples(self.samples, available),
            resolve: self.resolve,
        }
    }
}

fn normalize_want(want: u8) -> u8 {
    let want = want.clamp(1, MAX_SAMPLES);
    // 只接受 2 的幂：3、5 这类值在任何驱动上都不存在。
    let mut n = 1;
    while n * 2 <= want {
        n *= 2;
    }
    n
}

/// 向下取最近的可用采样数。
///
/// 例如 `want = 8`、可用 `[1, 2, 4]` → 返回 4。
/// **不向上取**：向上取会在驱动侧失败或静默退回 1，而用户以为开了 8×。
///
/// `available` 为空或没有 ≤ `want` 的值时返回 1（关闭）。
pub fn pick_samples(want: u8, available: &[u8]) -> u8 {
    let want = want.max(1);
    let mut best = 1;
    for s in available {
        let s = *s;
        if s >= 1 && s <= want && s > best {
            best = s;
        }
    }
    best
}

/// MSAA 目标的显存估算，单位字节。
///
/// 组成：`(samples + 1) × 颜色 + samples × 深度`。
/// `+1` 是 resolve 目标（单采样颜色），它常被忘掉，正是「4× 变 4.5 倍」的原因。
///
/// - `extent`：像素尺寸（**物理**像素）。
/// - `color_bpp` / `depth_bpp`：每像素位数，RGBA8 是 32，D24S8 是 32。
///   不需要深度附件时把 `depth_bpp` 传 0（纯 2D 场景）。
pub fn vram_bytes(extent: (u32, u32), samples: u8, color_bpp: u16, depth_bpp: u16) -> u64 {
    let samples = normalize_want(samples) as u64;
    // sdk · geom23_gpu::texture::bytes_for_bpp(extent: (u32, u32), bpp: u16) -> u64
    //   像素数 × 位宽 ÷ 8 只在那里算一次（SSAA 与纹理显存估算共用同一处）
    //   来源 01_geom23_sdk/gpu/src/texture.rs
    let color = bytes_for_bpp(extent, color_bpp);
    let depth = bytes_for_bpp(extent, depth_bpp);
    (samples + 1) * color + samples * depth
}

// ── 像素算子（与设备、渲染器都无关：只吃若干块 `0xAARRGGBB` 采样平面）────────

/// 把 N 张采样平面解析成一张图，写入 `dst`（长度必须 ≥ `w·h`）。
///
/// - `Average`：`c = (1/N)·Σcᵢ`，逐通道算术平均。
/// - `Sample0`：只取第 0 张，半透明叠层用它避开「边缘发暗」。
///
/// 平面数取 `planes.len()`，与 `MsaaDesc::samples` 不必相等——
/// 调用方按「实际渲染了几张」给，缺的平面不会被当成黑图平均进去。
///
/// **与设备无关**：不查 `max_samples`、不提显存；**与渲染器无关**：光栅化、
/// 光线追踪、甚至离线烘焙，谁交出多张子样本平面都走同一条解析。
pub fn resolve(dst: &mut [u32], planes: &[&[u32]], w: usize, h: usize, how: Resolve) {
    let n = w.saturating_mul(h);
    if n == 0 || dst.len() < n || planes.is_empty() {
        return;
    }
    let count = planes.iter().filter(|p| p.len() >= n).count();
    if count == 0 {
        return;
    }
    if count == 1 || how == Resolve::Sample0 {
        let src = planes.iter().find(|p| p.len() >= n).copied().unwrap();
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    for i in 0..n {
        let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
        for p in planes.iter().filter(|p| p.len() >= n) {
            let px = p[i];
            r += (px >> 16) & 0xFF;
            g += (px >> 8) & 0xFF;
            b += px & 0xFF;
        }
        let c = count as u32;
        dst[i] =
            0xFF00_0000 | (((r / c) & 0xFF) << 16) | (((g / c) & 0xFF) << 8) | ((b / c) & 0xFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_samples_rounds_down_not_up() {
        assert_eq!(pick_samples(8, &[1, 2, 4]), 4);
        assert_eq!(pick_samples(4, COMMON_SAMPLES), 4);
        assert_eq!(pick_samples(16, COMMON_SAMPLES), 8);
        assert_eq!(pick_samples(3, COMMON_SAMPLES), 2);
    }

    #[test]
    fn pick_samples_falls_back_to_off() {
        assert_eq!(pick_samples(8, &[]), 1);
        assert_eq!(pick_samples(1, &[2, 4, 8]), 1);
    }

    #[test]
    fn new_rejects_non_power_of_two() {
        assert_eq!(MsaaDesc::new(3).samples, 2);
        assert_eq!(MsaaDesc::new(0).samples, 1);
        assert_eq!(MsaaDesc::new(255).samples, 8);
        assert!(!MsaaDesc::new(1).is_enabled());
        assert!(MsaaDesc::new(4).is_enabled());
    }

    #[test]
    fn clamped_uses_device_limits() {
        let desc = MsaaDesc::new(8);
        assert_eq!(desc.clamped(&[1, 2, 4]).samples, 4);
        assert_eq!(desc.clamped(&[1]).samples, 1);
    }

    #[test]
    fn vram_matches_4k_4x_figure_from_doc() {
        // 显存口径：4K + 4× MSAA + D24S8 ≈ 297 MB（十进制的 MB）。
        let bytes = vram_bytes((3840, 2160), 4, 32, 32);
        let mb = bytes as f64 / 1_000_000.0;
        assert!((mb - 298.6).abs() < 1.0, "估算 {mb:.2} MB 与文档口径差太多");
    }

    #[test]
    fn no_depth_means_no_depth_cost() {
        let with_depth = vram_bytes((1920, 1080), 4, 32, 32);
        let without = vram_bytes((1920, 1080), 4, 32, 0);
        assert!(without < with_depth);
        // 只差 4 份深度（1080p × 4 × 4 字节）。
        assert_eq!(with_depth - without, 1920 * 1080 * 4 * 4);
    }

    #[test]
    fn off_msaa_costs_two_color_targets() {
        // samples = 1 时仍是「颜色 + resolve」，因为 offscreen 路径统一按带 resolve 建。
        let bytes = vram_bytes((100, 100), 1, 32, 0);
        assert_eq!(bytes, 100 * 100 * 4 * 2);
    }
}
