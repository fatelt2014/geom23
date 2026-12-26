// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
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
pub enum TexelColorSpace {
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
  pub colorSpace: TexelColorSpace,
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

  // - 作用：稠密下标
  // - 参数：（self，self：值）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`format::index(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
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

  // - 作用：查语义表
  // - 参数：（self，self：值）
  // - 返回：（FormatInfo，值结果）
  // - 常见使用方法：`format::info(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn info(self) -> FormatInfo {
    use Alpha::{Full, None as NoAlpha, PunchThrough};
    use TexelColorSpace::{Data, Linear, Srgb};

    let (block, bytes, channels, alpha, colorSpace) = match self {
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
      colorSpace,
    }
  }

  // - 作用：是否是块压缩格式
  // - 参数：（self，self：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`format::isCompressed(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn isCompressed(self) -> bool {
    !matches!(self, Self::Rgba8 | Self::Rgba8Srgb | Self::R8 | Self::Rg8)
  }

  // - 作用：每像素比特数
  // - 参数：（self，self：值）
  // - 返回：（f32，数值结果）
  // - 常见使用方法：`format::bitsPerPixel(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bitsPerPixel(self) -> f32 {
    let info = self.info();
    let (bw, bh) = info.block;
    info.bytes as f32 * 8.0 / (bw as f32 * bh as f32)
  }

  // - 作用：未压缩格式的每像素字
  // - 参数：（self，self：值）
  // - 返回：（Option<u32>，可选值结果）
  // - 常见使用方法：`format::bytesPerPixel(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bytesPerPixel(self) -> Option<u32> {
    if self.isCompressed() {
      None
    } else {
      Some(self.info().bytes as u32)
    }
  }

  // - 作用：同族里
  // - 参数：（self，self：值）
  // - 返回：（&'static [BlockFormat]，借用结果）
  // - 常见使用方法：`format::sameFamily(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn sameFamily(self) -> &'static [BlockFormat] {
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

// - 作用：第 level 级的尺寸
// - 参数：（(u32, u32)，base：值）；（u32，level：整数）
// - 返回：（(u32, u32)，值结果）
// - 常见使用方法：`format::mipSize(base, level)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn mipSize(base: (u32, u32), level: u32) -> (u32, u32) {
  let shift = level.min(31);
  ((base.0 >> shift).max(1), (base.1 >> shift).max(1))
}

// - 作用：某一级占用的字节数
// - 参数：（BlockFormat，format：值）；（(u32, u32)，size：值）
// - 返回：（u64，整数结果）
// - 常见使用方法：`format::levelBytes(format, size)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn levelBytes(format: BlockFormat, size: (u32, u32)) -> u64 {
  let info = format.info();
  let (bw, bh) = (info.block.0 as u64, info.block.1 as u64);
  let w = size.0.max(1) as u64;
  let h = size.1.max(1) as u64;
  let blocksW = w.div_ceil(bw);
  let blocksH = h.div_ceil(bh);
  blocksW * blocksH * info.bytes as u64
}

// - 作用：完整 mip 链占用的字节数
// - 参数：（BlockFormat，format：值）；（(u32, u32)，base：值）；（u32，levels：整数）
// - 返回：（u64，整数结果）
// - 常见使用方法：`format::totalBytes(format, base, levels)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn totalBytes(format: BlockFormat, base: (u32, u32), levels: u32) -> u64 {
  (0..levels).map(|level| levelBytes(format, mipSize(base, level))).sum()
}

// - 作用：完整 mip 链的级数
// - 参数：（(u32, u32)，size：值）
// - 返回：（u32，整数结果）
// - 常见使用方法：`format::mipLevelsFor(size)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn mipLevelsFor(size: (u32, u32)) -> u32 {
  let max = size.0.max(size.1).max(1);
  (32 - max.leading_zeros()).max(1)
}

// - 作用：行字节数按 row_pitch 补齐到 align
// - 参数：（u64，rowBytes：整数）；（u64，align：整数）
// - 返回：（u64，整数结果）
// - 常见使用方法：`format::alignRowPitch(rowBytes, align)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn alignRowPitch(rowBytes: u64, align: u64) -> u64 {
  if align == 0 {
    return rowBytes;
  }
  rowBytes.div_ceil(align) * align
}

#[cfg(test)]
#[path = "../../tests_src/compress/format__tests.rs"]
mod tests;
