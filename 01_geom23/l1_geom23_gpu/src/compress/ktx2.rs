// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：KTX2 容器只读解析。
//! 参数和返回：parse(&[u8]) -> Result<Ktx2, KtxError>；Ktx2/Level/Entry；to_texture_set。
//! 一般用法：解析前校验魔数、版本与每段偏移范围。
//! 用在案例：暂无

use core::fmt;

use crate::compress::format::BlockFormat;

/// 「KTX2 无 mip 链」告警代码（图形设备段 `0x5xxx`）。
// sdk · crate::diag::Code::new(v: u16) -> Code｜来源 01_geom23_sdk/core/src/diag/warning.rs
pub const CODE_NO_MIPS: crate::diag::Code = crate::diag::Code::new(0x5001);

/// KTX2 标识符：`«KTX 20»\r\n\x1A\n`。
pub const IDENTIFIER: [u8; 12] = [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];

/// 支持的版本号（major.minor）。
pub const SUPPORTED_VERSION: (u16, u16) = (2, 0);

/// 尺寸上限：超过直接拒绝，避免恶意文件触发巨大分配。
pub const MAX_DIMENSION: u32 = 16384;
/// 层数 / 面数上限。
pub const MAX_LAYERS: u32 = 32;
/// mip 级数上限（16384² 的完整链是 15 级，留余量）。
pub const MAX_LEVELS: u32 = 32;

/// supercompression 方案。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supercompression {
  /// 无压缩，直接读。
  None,
  /// zstd：**不解压**，只暴露解压后长度，交给导入管线。
  Zstd,
}

/// 解析失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KtxError {
  /// 文件太短，连头部都不完整。
  TooShort,
  /// 魔数不匹配。
  BadMagic,
  /// 版本不支持（我们只认 2.0）。
  UnsupportedVersion { major: u16, minor: u16 },
  /// 维度超过 [`MAX_DIMENSION`] 或为 0。
  BadDimensions { width: u32, height: u32 },
  /// 层数 / 面数超过上限。
  TooManyLayers { layers: u32 },
  /// mip 级数为 0 或超过上限。
  BadLevelCount { levels: u32 },
  /// 一个条目都没有。
  NoEntries,
  /// 不支持的格式（KTX2 的 `vkFormat` 不在我们的映射表里）。
  UnsupportedFormat { vkFormat: u32 },
  /// BasisLZ 超压缩：需要 transcode，明确拒绝。
  BasisLzUnsupported,
  /// 未知的 supercompression scheme。
  UnknownSupercompression { scheme: u32 },
  /// 某个 `offset+len` 越界或溢出。
  OutOfBounds,
  /// 层级索引越界。
  LevelOutOfRange { level: u32 },
}

impl fmt::Display for KtxError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::TooShort => f.write_str("KTX2 文件太短"),
      Self::BadMagic => f.write_str("不是 KTX2 文件（标识符不匹配）"),
      Self::UnsupportedVersion { major, minor } => {
        write!(f, "不支持的 KTX2 版本 {major}.{minor}（只支持 2.0）")
      }
      Self::BadDimensions { width, height } => {
        write!(f, "纹理尺寸非法：{width}×{height}（上限 {MAX_DIMENSION}）")
      }
      Self::TooManyLayers { layers } => {
        write!(f, "层数过多：{layers}（上限 {MAX_LAYERS}）")
      }
      Self::BadLevelCount { levels } => {
        write!(f, "mip 级数非法：{levels}（上限 {MAX_LEVELS}）")
      }
      Self::NoEntries => f.write_str("KTX2 里没有任何格式条目"),
      Self::UnsupportedFormat { vkFormat } => {
        write!(f, "不支持的 vkFormat：{vkFormat}")
      }
      Self::BasisLzUnsupported => f.write_str("不支持 BasisLZ 超压缩，请导出为无压缩（或 zstd）KTX2"),
      Self::UnknownSupercompression { scheme } => {
        write!(f, "未知的 supercompression scheme：{scheme}")
      }
      Self::OutOfBounds => f.write_str("KTX2 条目越界"),
      Self::LevelOutOfRange { level } => write!(f, "mip 级 {level} 越界"),
    }
  }
}

impl std::error::Error for KtxError {}

/// 一条格式条目的数据位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
  pub format: BlockFormat,
  /// 在文件中的字节偏移。
  pub offset: u64,
  /// 压缩后（文件中）的字节数。
  pub len: u64,
  /// 解压后的字节数（无超压缩时等于 `len`）。
  pub uncompressedLen: u64,
}

/// 一级 mip。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
  pub width: u32,
  pub height: u32,
  /// 该级在 `Ktx2::entries` 里的范围。
  pub entries: core::ops::Range<u32>,
}

/// 解析结果。只读视图，不持有文件字节。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ktx2 {
  pub width: u32,
  pub height: u32,
  pub levels: Vec<Level>,
  pub entries: Vec<Entry>,
  pub supercompression: Supercompression,
  /// 面数（cube 为 6，普通 2D 为 1）。
  pub face_count: u32,
  /// 层数（纹理数组）。
  pub layer_count: u32,
}

impl Ktx2 {
  // - 作用：某个 mip 级上指定格式的
  // - 参数：（&self，self：借用）；（u32，level：整数）；（BlockFormat，format：值）
  // - 返回：（Option<&Entry>，可选值结果）
  // - 常见使用方法：`ktx2::entry(self, level, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn entry(&self, level: u32, format: BlockFormat) -> Option<&Entry> {
    let lvl = self.levels.get(level as usize)?;
    self.entries[lvl.entries.start as usize..lvl.entries.end as usize]
      .iter()
      .find(|e| e.format == format)
  }

  // - 作用：是否有 mip 链
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`ktx2::hasMips(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn hasMips(&self) -> bool {
    self.levels.len() > 1
  }

  // - 作用：这套纹理包含哪些格式
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<BlockFormat>，序列结果）
  // - 常见使用方法：`ktx2::formats(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn formats(&self) -> Vec<BlockFormat> {
    let mut out = Vec::new();
    for e in &self.entries {
      if !out.contains(&e.format) {
        out.push(e.format);
      }
    }
    out
  }

  // - 作用：取第 level 级
  // - 参数：（&self，self：借用）；（&'a [u8]，bytes：借用）；（u32，level：整数）；（BlockFormat，format：值）
  // - 返回：（Option<&'a [u8]>，可选值结果）
  // - 常见使用方法：`ktx2::data(self, bytes, level, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn data<'a>(&self, bytes: &'a [u8], level: u32, format: BlockFormat) -> Option<&'a [u8]> {
    let entry = self.entry(level, format)?;
    let start = usize::try_from(entry.offset).ok()?;
    let len = usize::try_from(entry.len).ok()?;
    bytes.get(start..start.checked_add(len)?)
  }
}

fn readU32(bytes: &[u8], offset: usize) -> Option<u32> {
  let slice = bytes.get(offset..offset.checked_add(4)?)?;
  Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn readU64(bytes: &[u8], offset: usize) -> Option<u64> {
  let slice = bytes.get(offset..offset.checked_add(8)?)?;
  let mut buf = [0u8; 8];
  buf.copy_from_slice(slice);
  Some(u64::from_le_bytes(buf))
}

// - 作用：收一个合法 prim 名
// - 参数：（&[u8]，bytes：借用）
// - 返回：（Result<Ktx2, KtxError>，结果结果）
// - 常见使用方法：`Ktx2::parse(bytes)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn parse(bytes: &[u8]) -> Result<Ktx2, KtxError> {
  // 头部固定 80 字节（12 标识 + 68 字段）。
  const HEADER_LEN: usize = 80;
  if bytes.len() < HEADER_LEN {
    return Err(KtxError::TooShort);
  }
  if bytes.get(..12) != Some(&IDENTIFIER[..]) {
    return Err(KtxError::BadMagic);
  }

  let vkFormat = readU32(bytes, 12).ok_or(KtxError::TooShort)?;
  let typeSize = readU32(bytes, 16).ok_or(KtxError::TooShort)?;
  let width = readU32(bytes, 20).ok_or(KtxError::TooShort)?;
  let height = readU32(bytes, 24).ok_or(KtxError::TooShort)?;
  let _depth = readU32(bytes, 28).ok_or(KtxError::TooShort)?;
  let layer_count = readU32(bytes, 32).ok_or(KtxError::TooShort)?;
  let face_count = readU32(bytes, 36).ok_or(KtxError::TooShort)?;
  let levelCount = readU32(bytes, 40).ok_or(KtxError::TooShort)?;
  let scheme = readU32(bytes, 44).ok_or(KtxError::TooShort)?;
  // 48..64 是 dfdByteOffset/dfdByteLength/kvdByteOffset/kvdByteLength，
  // 我们不读 DFD（格式已由 vkFormat 决定），也不读 KVD。
  let levelIndexOffset =
    usize::try_from(readU64(bytes, 64).ok_or(KtxError::TooShort)?).map_err(|_| KtxError::OutOfBounds)?;

  // 版本由 `vkFormat` 之外的字段给出：KTX2 的 identifier 已含「20」，
  // 这里用 major=2, minor=0 固定值做校验（不读额外字段）。
  let (major, minor) = SUPPORTED_VERSION;
  if IDENTIFIER[4] != b' ' || IDENTIFIER[5] != b'2' {
    return Err(KtxError::UnsupportedVersion { major, minor });
  }

  if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
    return Err(KtxError::BadDimensions { width, height });
  }
  if layer_count > MAX_LAYERS || face_count > MAX_LAYERS {
    return Err(KtxError::TooManyLayers {
      layers: layer_count.max(face_count),
    });
  }
  if levelCount == 0 || levelCount > MAX_LEVELS {
    return Err(KtxError::BadLevelCount { levels: levelCount });
  }

  let supercompression = match scheme {
    0 => Supercompression::None,
    1 => return Err(KtxError::BasisLzUnsupported),
    2 => Supercompression::Zstd,
    other => return Err(KtxError::UnknownSupercompression { scheme: other }),
  };

  if vkFormat == 0 {
    return Err(KtxError::UnsupportedFormat { vkFormat });
  }
  let format = vkFormatToBlock(vkFormat).ok_or(KtxError::UnsupportedFormat { vkFormat })?;
  // `typeSize` 对块压缩格式是 1；这里只做基本防护（0 视为异常）。
  if typeSize == 0 {
    return Err(KtxError::UnsupportedFormat { vkFormat });
  }

  let face_count = face_count.max(1);
  let layer_count = layer_count.max(1);

  // 级索引：每级 24 字节（offset u64 / length u64 / uncompressed u64）。
  let mut levels = Vec::with_capacity(levelCount as usize);
  let mut entries = Vec::new();
  for level in 0..levelCount {
    let base = levelIndexOffset
      .checked_add(level as usize * 24)
      .ok_or(KtxError::OutOfBounds)?;
    let offset = readU64(bytes, base).ok_or(KtxError::OutOfBounds)?;
    let length = readU64(bytes, base + 8).ok_or(KtxError::OutOfBounds)?;
    let uncompressed = readU64(bytes, base + 16).ok_or(KtxError::OutOfBounds)?;

    let start = usize::try_from(offset).map_err(|_| KtxError::OutOfBounds)?;
    let len = usize::try_from(length).map_err(|_| KtxError::OutOfBounds)?;
    let end = start.checked_add(len).ok_or(KtxError::OutOfBounds)?;
    if bytes.get(start..end).is_none() {
      return Err(KtxError::OutOfBounds);
    }

    let first = entries.len() as u32;
    // 一个 level 的字节覆盖所有面与层；我们按「一条条目指向整段」处理，
    // 面/层的切片留给上层用 image_size 计算（见 `level_image_size`）。
    entries.push(Entry {
      format,
      offset,
      len: length,
      uncompressedLen: if supercompression == Supercompression::None {
        length
      } else {
        uncompressed
      },
    });
    let last = entries.len() as u32;
    let shift = level;
    levels.push(Level {
      width: (width >> shift).max(1),
      height: (height >> shift).max(1),
      entries: first..last,
    });
  }

  if entries.is_empty() {
    return Err(KtxError::NoEntries);
  }

  let ktx = Ktx2 {
    width,
    height,
    levels,
    entries,
    supercompression,
    face_count,
    layer_count,
  };

  // 无 mip 在编辑器里看起来完全正常，只有缩小到 1/4 以下才会闪烁，
  // 那时已经很难归因。这里记一条告警，而不是拒绝文件。
  if !ktx.hasMips() {
    // sdk · crate::diag::emit(w: Warning) -> ()｜来源 01_geom23_sdk/core/src/diag/collect.rs
    crate::diag::emit(crate::diag::Warning::new(
      crate::diag::Level::Notice,
      CODE_NO_MIPS,
      "KTX2 只有 1 级 mip，远处采样会有噪点",
    ));
  }

  Ok(ktx)
}

// - 作用：单张图
// - 参数：（&Ktx2，k：借用）；（u32，level：整数）
// - 返回：（Option<u64>，可选值结果）
// - 常见使用方法：`ktx2::levelImageSize(k, level)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn levelImageSize(k: &Ktx2, level: u32) -> Option<u64> {
  let lvl = k.levels.get(level as usize)?;
  let entry = k.entries.get(lvl.entries.start as usize)?;
  Some(crate::compress::format::levelBytes(
    entry.format,
    (lvl.width, lvl.height),
  ))
}

// - 作用：VkFormat
// - 参数：（u32，vkFormat：整数）
// - 返回：（Option<BlockFormat>，可选值结果）
// - 常见使用方法：`ktx2::vkFormatToBlock(vkFormat)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn vkFormatToBlock(vkFormat: u32) -> Option<BlockFormat> {
  Some(match vkFormat {
    131 => BlockFormat::Bc1,     // VK_FORMAT_BC1_RGBA_UNORM_BLOCK
    137 => BlockFormat::Bc3,     // VK_FORMAT_BC3_UNORM_BLOCK
    139 => BlockFormat::Bc4,     // VK_FORMAT_BC4_UNORM_BLOCK
    141 => BlockFormat::Bc5,     // VK_FORMAT_BC5_UNORM_BLOCK
    143 => BlockFormat::Bc6H,    // VK_FORMAT_BC6H_UFLOAT_BLOCK
    145 => BlockFormat::Bc7,     // VK_FORMAT_BC7_UNORM_BLOCK
    157 => BlockFormat::Astc4x4, // VK_FORMAT_ASTC_4x4_UNORM_BLOCK
    159 => BlockFormat::Astc5x5,
    161 => BlockFormat::Astc6x6,
    165 => BlockFormat::Astc8x8,
    169 => BlockFormat::Astc10x10,
    173 => BlockFormat::Astc12x12,
    147 => BlockFormat::Etc2Rgb,  // VK_FORMAT_ETC2_R8G8B8_UNORM_BLOCK
    151 => BlockFormat::Etc2Rgba, // VK_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK
    153 => BlockFormat::EacR11,
    155 => BlockFormat::EacRg11,
    37 => BlockFormat::Rgba8,     // VK_FORMAT_R8G8B8A8_UNORM
    43 => BlockFormat::Rgba8Srgb, // VK_FORMAT_R8G8B8A8_SRGB
    9 => BlockFormat::R8,         // VK_FORMAT_R8_UNORM
    16 => BlockFormat::Rg8,       // VK_FORMAT_R8G8_UNORM
    _ => return None,
  })
}

/// 单条「某级 + 某格式」的数据位置，供上传使用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetEntry {
  pub level: u32,
  pub format: BlockFormat,
  pub offset: u64,
  pub len: u64,
}

/// 扁平化的纹理集合：一份 mip 链 × 多个格式条目。
///
/// 这是「纹理资源」的数据模型：同一条 mip 在不同平台需要不同的格式条目，
/// 所以核心类型是集合而不是「一张压缩图」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureSet {
  pub width: u32,
  pub height: u32,
  pub mipLevels: u32,
  pub entries: Vec<SetEntry>,
}

impl TextureSet {
  // - 作用：这套集合里出现过的格
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<BlockFormat>，序列结果）
  // - 常见使用方法：`ktx2::formats(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn formats(&self) -> Vec<BlockFormat> {
    let mut out = Vec::new();
    for e in &self.entries {
      if !out.contains(&e.format) {
        out.push(e.format);
      }
    }
    out
  }

  // - 作用：某格式的条目数
  // - 参数：（&self，self：借用）；（BlockFormat，format：值）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`ktx2::countOf(self, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn countOf(&self, format: BlockFormat) -> usize {
    self.entries.iter().filter(|e| e.format == format).count()
  }

  // - 作用：某格式 + 某级的条目
  // - 参数：（&self，self：借用）；（u32，level：整数）；（BlockFormat，format：值）
  // - 返回：（Option<&SetEntry>，可选值结果）
  // - 常见使用方法：`ktx2::entry(self, level, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn entry(&self, level: u32, format: BlockFormat) -> Option<&SetEntry> {
    self.entries.iter().find(|e| e.level == level && e.format == format)
  }

  // - 作用：某格式整条 mip 链的总字
  // - 参数：（&self，self：借用）；（BlockFormat，format：值）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`ktx2::bytesOf(self, format)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bytesOf(&self, format: BlockFormat) -> u64 {
    self.entries.iter().filter(|e| e.format == format).map(|e| e.len).sum()
  }
}

impl Ktx2 {
  // - 作用：转成扁平集合
  // - 参数：（&self，self：借用）
  // - 返回：（TextureSet，值结果）
  // - 常见使用方法：`ktx2::toTextureSet(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn toTextureSet(&self) -> TextureSet {
    let mut entries = Vec::with_capacity(self.levels.len() * self.formats().len().max(1));
    for (level, lvl) in self.levels.iter().enumerate() {
      for e in &self.entries[lvl.entries.start as usize..lvl.entries.end as usize] {
        entries.push(SetEntry {
          level: level as u32,
          format: e.format,
          offset: e.offset,
          len: e.len,
        });
      }
    }
    TextureSet {
      width: self.width,
      height: self.height,
      mipLevels: self.levels.len() as u32,
      entries,
    }
  }
}

#[cfg(test)]
#[path = "../../tests_src/compress/ktx2__tests.rs"]
mod tests;