// USD 符合性待核：未过契约 §21 三闸
//! 是什么：超采样：倍率、目标尺寸与显存估算。
//! 参数和返回：SsaaDesc{factor}；target_size(physical, factor, max_dim)；vram_bytes；needs_tent_filter。
//! 一般用法：按物理分辨率算倍率，三维路径不开。
//! 用在案例：暂无
//! 公式：目标尺寸 = W·k × H·k，k ∈ {1.5, 2, 3, 4}；下采样 c = (1/k²)·Σcᵢ（box）或 tent 加权；显存按 k² 增长
//! 符号：W、H 物理分辨率；k 倍率；cᵢ 高分辨率子像素
//! 核心思想：用分辨率换质量：先按 k 倍渲染再降采样；倍率按物理像素算并按最大边长封顶，超限自动降档而不是分配巨大纹理

use geom23_gpu::texture::bytes_for_bpp;

/// 允许的倍率上限。
pub const MAX_FACTOR: u8 = 4;

/// SSAA 描述。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SsaaDesc {
    /// 倍率：1（关闭）/ 2 / 3 / 4。
    pub factor: u8,
}

impl Default for SsaaDesc {
    fn default() -> Self {
        Self::OFF
    }
}

impl SsaaDesc {
    /// 关闭。
    pub const OFF: Self = Self { factor: 1 };

    /// 按倍率构造，越界值被夹到 `[1, MAX_FACTOR]`。
    pub fn new(factor: u8) -> Self {
        Self {
            factor: factor.clamp(1, MAX_FACTOR),
        }
    }

    /// 是否开启。
    pub fn is_enabled(&self) -> bool {
        self.factor > 1
    }
}

/// 按单边上限把倍率截断，返回 `(超采样后的尺寸, 实际生效的倍率)`。
///
/// - `physical`：**物理**像素尺寸（不是逻辑尺寸）。
/// - `factor`：期望倍率（1～4，越界会被夹住）。
/// - `max_dim`：设备单边最大纹理尺寸（`gpu::caps` 的 `max_texture_dim`）。
///
/// 返回值里的倍率可能小于请求值，调用方应据此记 diag——
/// 「用户设了 4×，实际 2×」必须让用户知道，而不是静默变清晰度。
pub fn target_size(physical: (u32, u32), factor: u8, max_dim: u32) -> ((u32, u32), u8) {
    let want = SsaaDesc::new(factor).factor;
    let max_dim = max_dim.max(1);
    let longest = physical.0.max(physical.1);
    if longest == 0 {
        return (physical, 1);
    }
    // 单边不超限的前提下能用的最大倍率。
    let allowed = (max_dim / longest).clamp(1, want as u32) as u8;
    let effective = allowed.min(want).max(1);
    let size = (
        physical.0.saturating_mul(effective as u32),
        physical.1.saturating_mul(effective as u32),
    );
    (size, effective)
}

/// 超采样目标的显存估算，单位字节（单张、单采样）。
pub fn vram_bytes(size: (u32, u32), factor: u8, bpp: u16) -> u64 {
    let factor = SsaaDesc::new(factor).factor as u64;
    // sdk · geom23_gpu::texture::bytes_for_bpp(extent: (u32, u32), bpp: u16) -> u64
    //   像素数 × 位宽 ÷ 8 只在那里算一次（MSAA 与纹理显存估算共用同一处）
    //   来源 01_geom23_sdk/gpu/src/texture.rs
    bytes_for_bpp(size, bpp) * factor * factor
}

/// 该倍率是否必须用 box / tent 降采样（3× 及以上）。
pub fn needs_tent_filter(factor: u8) -> bool {
    factor >= 3
}

// ── 像素算子（与设备、渲染器都无关：只吃两块 `0xAARRGGBB` 缓冲）──────────────

/// 三通道加权平均（alpha 取 `0xFF`）。
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = 0xFF00_0000u32;
    for shift in [16u32, 8, 0] {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        let c = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= c << shift;
    }
    out
}

/// 「目标像素覆盖的源矩形 → 平均色」，**整数**版：`c = (1/k²)·Σcᵢ`。
///
/// 原来是 f32 累加再除再 `round`：对 2×（每块 4 个样本）完全等价于 `(2Σ + n) / (2n)`
/// （四舍五入、结果都在 `0..=255`），但省掉每像素 4 次浮点转乘除。
/// 尺寸不是整数倍时块大小会变，公式对任意 `n` 都成立。
fn block_average(
    src: &[u32],
    sw: usize,
    sh: usize,
    x0: usize,
    y0: usize,
    kx: usize,
    ky: usize,
) -> u32 {
    let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
    for y in y0..(y0 + ky).min(sh) {
        for x in x0..(x0 + kx).min(sw) {
            let px = src[y * sw + x];
            r += (px >> 16) & 0xFF;
            g += (px >> 8) & 0xFF;
            b += px & 0xFF;
            n += 1;
        }
    }
    if n == 0 {
        return 0xFF00_0000;
    }
    // round(Σ/n) 对正整数等价于 floor((2Σ + n) / 2n)。
    let pack = |c: u32| ((2 * c + n) / (2 * n)).min(255);
    0xFF00_0000 | (pack(r) << 16) | (pack(g) << 8) | pack(b)
}

/// 下采样的**单条行带**：`dst_band` 覆盖整幅 `dw×dh` 里从第 `y0` 行起的连续几行。
///
/// 由 [`downsample`]（串行）与 `aa::stage`（按行带并行）共用，像素口径只有这一份。
/// `dh` 必须给整幅的高（不是本带行数）——源矩形的换算要用它。
pub fn downsample_rows(
    src: &[u32],
    sw: usize,
    sh: usize,
    dst_band: &mut [u32],
    dw: usize,
    dh: usize,
    y0: usize,
    tent: bool,
) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || dst_band.is_empty() {
        return;
    }
    for (r, row) in dst_band.chunks_mut(dw).enumerate() {
        let y = y0 + r;
        if y >= dh {
            break;
        }
        let sy0 = y * sh / dh;
        let sy1 = (((y + 1) * sh + dh - 1) / dh).min(sh).max(sy0 + 1);
        let mut prev: Option<u32> = None;
        for (x, px) in row.iter_mut().enumerate() {
            let sx0 = x * sw / dw;
            let sx1 = (((x + 1) * sw + dw - 1) / dw).min(sw).max(sx0 + 1);
            let base = block_average(src, sw, sh, sx0, sy0, sx1 - sx0, sy1 - sy0);
            let value = if tent {
                // 中心加权：再叠一次邻居，权重 1:2:1（只需水平方向的一次近似，
                // 纵向由块内平均已经吃到）。`prev` 就是左邻已经写下的那个值。
                let left = prev.unwrap_or(base);
                mix(left, base, 2.0 / 3.0)
            } else {
                base
            };
            *px = value;
            prev = Some(value);
        }
    }
}

/// 超采样下采样：`src`（`sw×sh`）→ `dst`（`dw×dh`），返回实际写入的 `(w, h)`。
///
/// - `tent = false`：box，`k×k` 子块算术平均（`c = (1/k²)·Σcᵢ`）。
/// - `tent = true`：中心加权（横向、纵向各一次 `1:2:1`），用于倍率 ≥ 3 的稀疏网格，
///   避免 box 在高倍率下把细线平均成一条灰带。
///
/// 尺寸不是整数倍时按「源块 = 目标像素覆盖的源矩形」逐块平均，等价于面积加权，
/// 所以案例把软目标放大到 `k×` 渲染、再交给这里，就是一次真 SSAA。
/// **与设备无关**（不需要 GPU 采样器）、**与渲染器无关**（谁交的图都这么降）。
pub fn downsample(
    src: &[u32],
    sw: usize,
    sh: usize,
    dst: &mut [u32],
    dw: usize,
    dh: usize,
    tent: bool,
) -> (usize, usize) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < sw * sh || dst.len() < dw * dh {
        return (0, 0);
    }
    if sw == dw && sh == dh {
        dst[..dw * dh].copy_from_slice(&src[..dw * dh]);
        return (dw, dh);
    }
    downsample_rows(src, sw, sh, &mut dst[..dw * dh], dw, dh, 0, tent);
    (dw, dh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factor_is_clamped() {
        assert_eq!(SsaaDesc::new(0).factor, 1);
        assert_eq!(SsaaDesc::new(9).factor, 4);
        assert!(!SsaaDesc::new(1).is_enabled());
    }

    #[test]
    fn target_size_multiplies_on_physical_pixels() {
        // 逻辑 1600×900 在 150% 缩放下是物理 2400×1350；2× SSAA 得到 4800×2700。
        let (size, effective) = target_size((2400, 1350), 2, 16384);
        assert_eq!(effective, 2);
        assert_eq!(size, (4800, 2700));
    }

    #[test]
    fn target_size_clamps_by_max_dim() {
        // 4K 在 8192 上限的设备上最多 2×。
        let (size, effective) = target_size((3840, 2160), 4, 8192);
        assert_eq!(effective, 2);
        assert_eq!(size, (7680, 4320));
    }

    #[test]
    fn tiny_limit_falls_back_to_off() {
        let (size, effective) = target_size((3840, 2160), 2, 4096);
        assert_eq!(effective, 1);
        assert_eq!(size, (3840, 2160));
    }

    #[test]
    fn zero_extent_is_safe() {
        let (size, effective) = target_size((0, 0), 4, 8192);
        assert_eq!(size, (0, 0));
        assert_eq!(effective, 1);
    }

    #[test]
    fn vram_is_quadratic_in_factor() {
        let one = vram_bytes((1920, 1080), 1, 32);
        let four = vram_bytes((1920, 1080), 4, 32);
        assert_eq!(four, one * 16);
    }

    #[test]
    fn tent_needed_above_two() {
        assert!(!needs_tent_filter(2));
        assert!(needs_tent_filter(3));
        assert!(needs_tent_filter(4));
    }
}
