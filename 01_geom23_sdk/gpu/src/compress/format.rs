// USD 符合性待核：未过契约 §21 三闸
//! 是什么：块压缩格式枚举与字节计算。
//! 参数和返回：BlockFormat；FormatInfo{block, bytes, channels, alpha, color_space}；level_bytes 与 total_bytes。
//! 一般用法：按块向上取整算每级字节，不要用像素数除。
//! 用在案例：暂无
//! 公式：mipᵢ 尺寸 = max(1, ⌊base / 2^i⌋)；每级字节 = ⌈w/4⌉·⌈h/4⌉·bytes_per_block；行跨距 = align_up(row_bytes, align)
//! 符号：base 基础层边长；i mip 层号；w、h 该层宽高；bytes_per_block 每 4×4 块字节数；align 行对齐字节数
//! 核心思想：块压缩以 4×4 像素为最小单元，尺寸与字节一律按块向上取整；先按像素数除再乘块大小会在边上少算一行，导致显存越界

/// 块压缩格式（含未压缩兜底）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockFormat {
    // BC（桌面）
    Bc1,
    Bc3,
    Bc4,
    Bc5,
    Bc6H,
    Bc7,
    // ASTC（移动 / 鸿蒙）
    Astc4x4,
    Astc5x5,
    Astc6x6,
    Astc8x8,
    Astc10x10,
    Astc12x12,
    // ETC2 / EAC（GLES3 保底）
    Etc2Rgb,
    Etc2Rgba,
    EacR11,
    EacRg11,
    // 未压缩兜底
    Rgba8,
    Rgba8Srgb,
    R8,
    Rg8,
}

/// alpha 通道的可用程度。**必须显式**：用 BC1 存半透明图会变成硬边，
/// 而它看起来像渲染 bug。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alpha {
    /// 完全没有 alpha 通道。
    None,
    /// 只有 1 bit 穿透（BC1）。半透明会被量化成全透明/全不透明。
    PunchThrough,
    /// 8 bit（或更好）连续 alpha。
    Full,
}

/// 色彩空间（也包括「不是颜色」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    /// 线性数值（法线、粗糙度、AO）。
    Linear,
    /// sRGB 编码的颜色。
    Srgb,
    /// 纯数据（遮罩、ID、高度）：不能做 sRGB 转换，采样要走最近邻。
    Data,
}

/// 格式语义表的一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatInfo {
    /// 块宽高。未压缩格式为 `(1, 1)`。
    pub block: (u8, u8),
    /// 每块字节数。
    pub bytes: u16,
    /// 有效通道数。
    pub channels: u8,
    pub alpha: Alpha,
    pub color_space: ColorSpace,
}

impl BlockFormat {
    /// 全部格式（用于遍历与建表）。
    pub const ALL: &'static [BlockFormat] = &[
        Self::Bc1,
        Self::Bc3,
        Self::Bc4,
        Self::Bc5,
        Self::Bc6H,
        Self::Bc7,
        Self::Astc4x4,
        Self::Astc5x5,
        Self::Astc6x6,
        Self::Astc8x8,
        Self::Astc10x10,
        Self::Astc12x12,
        Self::Etc2Rgb,
        Self::Etc2Rgba,
        Self::EacR11,
        Self::EacRg11,
        Self::Rgba8,
        Self::Rgba8Srgb,
        Self::R8,
        Self::Rg8,
    ];

    /// 格式总数（`Caps` 里逐格式数组的长度）。
    pub const COUNT: usize = Self::ALL.len();

    /// 稠密下标，用于按格式索引的能力数组。
    pub const fn index(self) -> usize {
        match self {
            Self::Bc1 => 0,
            Self::Bc3 => 1,
            Self::Bc4 => 2,
            Self::Bc5 => 3,
            Self::Bc6H => 4,
            Self::Bc7 => 5,
            Self::Astc4x4 => 6,
            Self::Astc5x5 => 7,
            Self::Astc6x6 => 8,
            Self::Astc8x8 => 9,
            Self::Astc10x10 => 10,
            Self::Astc12x12 => 11,
            Self::Etc2Rgb => 12,
            Self::Etc2Rgba => 13,
            Self::EacR11 => 14,
            Self::EacRg11 => 15,
            Self::Rgba8 => 16,
            Self::Rgba8Srgb => 17,
            Self::R8 => 18,
            Self::Rg8 => 19,
        }
    }

    /// 查语义表。
    pub const fn info(self) -> FormatInfo {
        use Alpha::{Full, None as NoAlpha, PunchThrough};
        use ColorSpace::{Data, Linear, Srgb};

        let (block, bytes, channels, alpha, color_space) = match self {
            // BC1~BC7 全是 4×4。
            Self::Bc1 => ((4, 4), 8, 3, PunchThrough, Srgb),
            Self::Bc3 => ((4, 4), 16, 4, Full, Srgb),
            Self::Bc4 => ((4, 4), 8, 1, NoAlpha, Linear),
            Self::Bc5 => ((4, 4), 16, 2, NoAlpha, Linear),
            Self::Bc6H => ((4, 4), 16, 3, NoAlpha, Linear),
            Self::Bc7 => ((4, 4), 16, 4, Full, Srgb),

            // ASTC：块越大越省、越糊。
            Self::Astc4x4 => ((4, 4), 16, 4, Full, Srgb),
            Self::Astc5x5 => ((5, 5), 16, 4, Full, Srgb),
            Self::Astc6x6 => ((6, 6), 16, 4, Full, Srgb),
            Self::Astc8x8 => ((8, 8), 16, 4, Full, Srgb),
            Self::Astc10x10 => ((10, 10), 16, 4, Full, Srgb),
            Self::Astc12x12 => ((12, 12), 16, 4, Full, Srgb),

            // ETC2 / EAC 也是 4×4。
            Self::Etc2Rgb => ((4, 4), 8, 3, NoAlpha, Srgb),
            Self::Etc2Rgba => ((4, 4), 16, 4, Full, Srgb),
            Self::EacR11 => ((4, 4), 8, 1, NoAlpha, Linear),
            Self::EacRg11 => ((4, 4), 16, 2, NoAlpha, Linear),

            // 未压缩。
            Self::Rgba8 => ((1, 1), 4, 4, Full, Linear),
            Self::Rgba8Srgb => ((1, 1), 4, 4, Full, Srgb),
            Self::R8 => ((1, 1), 1, 1, NoAlpha, Data),
            Self::Rg8 => ((1, 1), 2, 2, NoAlpha, Data),
        };

        FormatInfo {
            block,
            bytes,
            channels,
            alpha,
            color_space,
        }
    }

    /// 是否是块压缩格式。
    pub const fn is_compressed(self) -> bool {
        !matches!(self, Self::Rgba8 | Self::Rgba8Srgb | Self::R8 | Self::Rg8)
    }

    /// 每像素比特数（块压缩按平均算，可能有小数：ASTC 6×6 = 16*8/36 ≈ 3.56）。
    pub fn bits_per_pixel(self) -> f32 {
        let info = self.info();
        let (bw, bh) = info.block;
        info.bytes as f32 * 8.0 / (bw as f32 * bh as f32)
    }

    /// 未压缩格式的每像素字节数；块压缩格式返回 `None`。
    pub fn bytes_per_pixel(self) -> Option<u32> {
        if self.is_compressed() {
            None
        } else {
            Some(self.info().bytes as u32)
        }
    }

    /// 同族里「同用途、更省内存」的下一档（粗粒度，精确选择看 `support::choose`）。
    pub const fn same_family(self) -> &'static [BlockFormat] {
        use BlockFormat::*;
        match self {
            // 桌面 BC 族，按质量/体积排列。
            Bc7 | Bc6H | Bc5 | Bc4 | Bc3 | Bc1 => &[Bc7, Bc3, Bc1],
            Astc4x4 | Astc5x5 | Astc6x6 | Astc8x8 | Astc10x10 | Astc12x12 => {
                &[Astc4x4, Astc5x5, Astc6x6, Astc8x8, Astc10x10, Astc12x12]
            }
            Etc2Rgb | Etc2Rgba | EacR11 | EacRg11 => &[Etc2Rgba, Etc2Rgb, EacRg11, EacR11],
            Rgba8 | Rgba8Srgb | R8 | Rg8 => &[Rgba8, Rgba8Srgb, R8, Rg8],
        }
    }
}

/// 第 `level` 级的尺寸（0 是基础级）。每级至少 1×1。
pub fn mip_size(base: (u32, u32), level: u32) -> (u32, u32) {
    let shift = level.min(31);
    ((base.0 >> shift).max(1), (base.1 >> shift).max(1))
}

/// 某一级占用的字节数。
///
/// 必须是 `ceil(w/block_w) * ceil(h/block_h) * block_bytes`：
/// 写成 `w * h * bpp / 8` 会在奇数尺寸上算少，症状是上传后随机花屏。
pub fn level_bytes(format: BlockFormat, size: (u32, u32)) -> u64 {
    let info = format.info();
    let (bw, bh) = (info.block.0 as u64, info.block.1 as u64);
    let w = size.0.max(1) as u64;
    let h = size.1.max(1) as u64;
    let blocks_w = w.div_ceil(bw);
    let blocks_h = h.div_ceil(bh);
    blocks_w * blocks_h * info.bytes as u64
}

/// 完整 mip 链占用的字节数（`levels` 级，从 0 起）。
pub fn total_bytes(format: BlockFormat, base: (u32, u32), levels: u32) -> u64 {
    (0..levels)
        .map(|level| level_bytes(format, mip_size(base, level)))
        .sum()
}

/// 完整 mip 链的级数：`floor(log2(max(w, h))) + 1`。
///
/// 1×1 是 1 级，不是 0 级。
pub fn mip_levels_for(size: (u32, u32)) -> u32 {
    let max = size.0.max(size.1).max(1);
    (32 - max.leading_zeros()).max(1)
}

/// 行字节数按 `row_pitch` 补齐到 `align` 的倍数（纹理上传用，通常 256）。
pub fn align_row_pitch(row_bytes: u64, align: u64) -> u64 {
    if align == 0 {
        return row_bytes;
    }
    row_bytes.div_ceil(align) * align
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bc1_byte_rate_matches_known_numbers() {
        // BC1 = 4 bit/px：2048² = 2 MB。
        assert_eq!(level_bytes(BlockFormat::Bc1, (2048, 2048)), 2 * 1024 * 1024);
        // BC3/BC7 = 8 bit/px：2048² = 4 MB。
        assert_eq!(level_bytes(BlockFormat::Bc7, (2048, 2048)), 4 * 1024 * 1024);
        assert_eq!(
            level_bytes(BlockFormat::Rgba8, (2048, 2048)),
            16 * 1024 * 1024
        );
        // ASTC 8×8 = 2 bit/px：2048² = 1 MB。
        assert_eq!(level_bytes(BlockFormat::Astc8x8, (2048, 2048)), 1024 * 1024);
    }

    #[test]
    fn odd_sizes_round_up_to_whole_blocks() {
        // 10×10 的 BC1：ceil(10/4)=3 → 3*3*8 = 72 字节（不是 10*10/2=50）。
        assert_eq!(level_bytes(BlockFormat::Bc1, (10, 10)), 72);
        // 1×1 也占一个完整块。
        assert_eq!(level_bytes(BlockFormat::Bc1, (1, 1)), 8);
        // ASTC 6×6 在 7×1 上是 2*1*16。
        assert_eq!(level_bytes(BlockFormat::Astc6x6, (7, 1)), 32);
        // 未压缩按 1×1 块算。
        assert_eq!(level_bytes(BlockFormat::Rgba8, (3, 5)), 60);
    }

    #[test]
    fn mip_chain_end_keeps_a_full_block() {
        // 2×2 的 BC1 mip 仍占一个 8 字节块。
        assert_eq!(mip_size((8, 8), 2), (2, 2));
        assert_eq!(level_bytes(BlockFormat::Bc1, mip_size((8, 8), 2)), 8);
        // 一直降到 1×1 也不为 0。
        assert_eq!(mip_size((8, 8), 3), (1, 1));
        assert_eq!(mip_size((8, 8), 9), (1, 1));
        assert!(level_bytes(BlockFormat::Bc1, mip_size((8, 8), 9)) > 0);
    }

    #[test]
    fn mip_levels_follow_floor_log2_plus_one() {
        assert_eq!(mip_levels_for((1, 1)), 1);
        assert_eq!(mip_levels_for((2, 2)), 2);
        assert_eq!(mip_levels_for((4, 4)), 3);
        assert_eq!(mip_levels_for((1024, 512)), 11);
        // 非 2 幂按最长边算。
        assert_eq!(mip_levels_for((1000, 1)), 10);
        assert_eq!(mip_levels_for((0, 0)), 1);
    }

    #[test]
    fn total_bytes_sums_the_chain() {
        let total = total_bytes(BlockFormat::Bc1, (8, 8), 4);
        // 8×8(2×2 块=32B) + 4×4(8B) + 2×2(8B) + 1×1(8B) = 56
        assert_eq!(total, 56);
    }

    #[test]
    fn alpha_and_color_space_are_explicit() {
        assert_eq!(BlockFormat::Bc1.info().alpha, Alpha::PunchThrough);
        assert_eq!(BlockFormat::Bc6H.info().alpha, Alpha::None);
        assert_eq!(BlockFormat::Bc6H.info().channels, 3);
        // 法线必须线性：BC5 / BC4 都是 Linear。
        assert_eq!(BlockFormat::Bc5.info().color_space, ColorSpace::Linear);
        // ID/遮罩是 Data，不能被当成线性颜色。
        assert_eq!(BlockFormat::R8.info().color_space, ColorSpace::Data);
        assert_eq!(BlockFormat::Rgba8Srgb.info().color_space, ColorSpace::Srgb);
    }

    #[test]
    fn bit_rate_is_derived_from_block_geometry() {
        assert_eq!(BlockFormat::Bc1.bits_per_pixel(), 4.0);
        assert_eq!(BlockFormat::Bc7.bits_per_pixel(), 8.0);
        assert_eq!(BlockFormat::Rgba8.bits_per_pixel(), 32.0);
        assert!((BlockFormat::Astc6x6.bits_per_pixel() - 3.5555).abs() < 0.001);
        assert_eq!(BlockFormat::Rgba8.bytes_per_pixel(), Some(4));
        assert_eq!(BlockFormat::Bc1.bytes_per_pixel(), None);
    }

    #[test]
    fn row_pitch_alignment() {
        assert_eq!(align_row_pitch(0, 256), 0);
        assert_eq!(align_row_pitch(1, 256), 256);
        assert_eq!(align_row_pitch(256, 256), 256);
        assert_eq!(align_row_pitch(257, 256), 512);
        // 未压缩 100px 宽 × 4 字节 = 400 → 512。
        assert_eq!(align_row_pitch(100 * 4, 256), 512);
    }

    #[test]
    fn indices_are_dense_and_unique() {
        let mut seen = [false; BlockFormat::COUNT];
        for f in BlockFormat::ALL {
            let i = f.index();
            assert!(i < BlockFormat::COUNT);
            assert!(!seen[i], "下标 {i} 重复");
            seen[i] = true;
        }
        assert!(seen.iter().all(|v| *v));
    }

    #[test]
    fn family_lists_are_ordered_by_quality() {
        assert_eq!(BlockFormat::Bc7.same_family()[0], BlockFormat::Bc7);
        assert!(BlockFormat::Bc1.same_family().contains(&BlockFormat::Bc1));
        assert_eq!(
            BlockFormat::Astc12x12.same_family().len(),
            6,
            "ASTC 六档都要在族里"
        );
    }
}