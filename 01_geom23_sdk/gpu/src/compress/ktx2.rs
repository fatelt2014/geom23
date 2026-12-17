// USD 符合性待核：未过契约 §21 三闸
//! 是什么：KTX2 容器只读解析。
//! 参数和返回：parse(&[u8]) -> Result<Ktx2, KtxError>；Ktx2/Level/Entry；to_texture_set。
//! 一般用法：解析前校验魔数、版本与每段偏移范围。
//! 用在案例：暂无

use core::fmt;

use crate::compress::format::BlockFormat;

/// 「KTX2 无 mip 链」告警代码（图形设备段 `0x5xxx`）。
// sdk · geom23_core::diag::warning::Code::new(v: u16) -> Code｜来源 01_geom23_sdk/core/src/diag/warning.rs
pub const CODE_NO_MIPS: geom23_core::diag::warning::Code =
    geom23_core::diag::warning::Code::new(0x5001);

/// KTX2 标识符：`«KTX 20»\r\n\x1A\n`。
pub const IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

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
    UnsupportedFormat { vk_format: u32 },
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
            Self::UnsupportedFormat { vk_format } => {
                write!(f, "不支持的 vkFormat：{vk_format}")
            }
            Self::BasisLzUnsupported => {
                f.write_str("不支持 BasisLZ 超压缩，请导出为无压缩（或 zstd）KTX2")
            }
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
    pub uncompressed_len: u64,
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
    /// 某个 mip 级上指定格式的条目。
    pub fn entry(&self, level: u32, format: BlockFormat) -> Option<&Entry> {
        let lvl = self.levels.get(level as usize)?;
        self.entries[lvl.entries.start as usize..lvl.entries.end as usize]
            .iter()
            .find(|e| e.format == format)
    }

    /// 是否有 mip 链（多于 1 级）。
    pub fn has_mips(&self) -> bool {
        self.levels.len() > 1
    }

    /// 这套纹理包含哪些格式。
    pub fn formats(&self) -> Vec<BlockFormat> {
        let mut out = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.format) {
                out.push(e.format);
            }
        }
        out
    }

    /// 取第 `level` 级、指定格式的字节切片。越界返回 `None`（不 panic）。
    pub fn data<'a>(&self, bytes: &'a [u8], level: u32, format: BlockFormat) -> Option<&'a [u8]> {
        let entry = self.entry(level, format)?;
        let start = usize::try_from(entry.offset).ok()?;
        let len = usize::try_from(entry.len).ok()?;
        bytes.get(start..start.checked_add(len)?)
    }
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    let slice = bytes.get(offset..offset.checked_add(8)?)?;
    let mut buf = [0u8; 8];
    buf.copy_from_slice(slice);
    Some(u64::from_le_bytes(buf))
}

/// 解析 KTX2 文件。只做头部与索引，不解压数据。
///
/// 所有偏移都用 `get(..)` 校验后切片，**从不索引**——越界索引会 panic，
/// 而渲染线程上的 panic 等于整个应用退出。
pub fn parse(bytes: &[u8]) -> Result<Ktx2, KtxError> {
    // 头部固定 80 字节（12 标识 + 68 字段）。
    const HEADER_LEN: usize = 80;
    if bytes.len() < HEADER_LEN {
        return Err(KtxError::TooShort);
    }
    if bytes.get(..12) != Some(&IDENTIFIER[..]) {
        return Err(KtxError::BadMagic);
    }

    let vk_format = read_u32(bytes, 12).ok_or(KtxError::TooShort)?;
    let type_size = read_u32(bytes, 16).ok_or(KtxError::TooShort)?;
    let width = read_u32(bytes, 20).ok_or(KtxError::TooShort)?;
    let height = read_u32(bytes, 24).ok_or(KtxError::TooShort)?;
    let _depth = read_u32(bytes, 28).ok_or(KtxError::TooShort)?;
    let layer_count = read_u32(bytes, 32).ok_or(KtxError::TooShort)?;
    let face_count = read_u32(bytes, 36).ok_or(KtxError::TooShort)?;
    let level_count = read_u32(bytes, 40).ok_or(KtxError::TooShort)?;
    let scheme = read_u32(bytes, 44).ok_or(KtxError::TooShort)?;
    // 48..64 是 dfdByteOffset/dfdByteLength/kvdByteOffset/kvdByteLength，
    // 我们不读 DFD（格式已由 vkFormat 决定），也不读 KVD。
    let level_index_offset = usize::try_from(read_u64(bytes, 64).ok_or(KtxError::TooShort)?)
        .map_err(|_| KtxError::OutOfBounds)?;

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
    if level_count == 0 || level_count > MAX_LEVELS {
        return Err(KtxError::BadLevelCount {
            levels: level_count,
        });
    }

    let supercompression = match scheme {
        0 => Supercompression::None,
        1 => return Err(KtxError::BasisLzUnsupported),
        2 => Supercompression::Zstd,
        other => return Err(KtxError::UnknownSupercompression { scheme: other }),
    };

    if vk_format == 0 {
        return Err(KtxError::UnsupportedFormat { vk_format });
    }
    let format = vk_format_to_block(vk_format).ok_or(KtxError::UnsupportedFormat { vk_format })?;
    // `typeSize` 对块压缩格式是 1；这里只做基本防护（0 视为异常）。
    if type_size == 0 {
        return Err(KtxError::UnsupportedFormat { vk_format });
    }

    let face_count = face_count.max(1);
    let layer_count = layer_count.max(1);

    // 级索引：每级 24 字节（offset u64 / length u64 / uncompressed u64）。
    let mut levels = Vec::with_capacity(level_count as usize);
    let mut entries = Vec::new();
    for level in 0..level_count {
        let base = level_index_offset
            .checked_add(level as usize * 24)
            .ok_or(KtxError::OutOfBounds)?;
        let offset = read_u64(bytes, base).ok_or(KtxError::OutOfBounds)?;
        let length = read_u64(bytes, base + 8).ok_or(KtxError::OutOfBounds)?;
        let uncompressed = read_u64(bytes, base + 16).ok_or(KtxError::OutOfBounds)?;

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
            uncompressed_len: if supercompression == Supercompression::None {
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
    if !ktx.has_mips() {
        // sdk · geom23_core::diag::collect::emit(w: Warning) -> ()｜来源 01_geom23_sdk/core/src/diag/collect.rs
        geom23_core::diag::collect::emit(geom23_core::diag::warning::Warning::new(
            geom23_core::diag::warning::Level::Notice,
            CODE_NO_MIPS,
            "KTX2 只有 1 级 mip，远处采样会有噪点",
        ));
    }

    Ok(ktx)
}

/// 单张图（一个面/一层）第 `level` 级的字节数，用于把一段 level 数据按面/层切开。
pub fn level_image_size(k: &Ktx2, level: u32) -> Option<u64> {
    let lvl = k.levels.get(level as usize)?;
    let entry = k.entries.get(lvl.entries.start as usize)?;
    Some(crate::compress::format::level_bytes(
        entry.format,
        (lvl.width, lvl.height),
    ))
}

/// `VkFormat` → 我们的格式枚举。只映射用到的那些值。
pub fn vk_format_to_block(vk_format: u32) -> Option<BlockFormat> {
    Some(match vk_format {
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
        147 => BlockFormat::Etc2Rgb, // VK_FORMAT_ETC2_R8G8B8_UNORM_BLOCK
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
    pub mip_levels: u32,
    pub entries: Vec<SetEntry>,
}

impl TextureSet {
    /// 这套集合里出现过的格式。
    pub fn formats(&self) -> Vec<BlockFormat> {
        let mut out = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.format) {
                out.push(e.format);
            }
        }
        out
    }

    /// 某格式的条目数（正常应等于 `mip_levels`）。
    pub fn count_of(&self, format: BlockFormat) -> usize {
        self.entries.iter().filter(|e| e.format == format).count()
    }

    /// 某格式 + 某级的条目。
    pub fn entry(&self, level: u32, format: BlockFormat) -> Option<&SetEntry> {
        self.entries
            .iter()
            .find(|e| e.level == level && e.format == format)
    }

    /// 某格式整条 mip 链的总字节数。
    pub fn bytes_of(&self, format: BlockFormat) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.format == format)
            .map(|e| e.len)
            .sum()
    }
}

impl Ktx2 {
    /// 转成扁平集合（上传侧只需要「哪一段、多大」）。
    pub fn to_texture_set(&self) -> TextureSet {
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
            mip_levels: self.levels.len() as u32,
            entries,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress::format::level_bytes;

    /// 造一个只有 1 级、1 条 BC1 条目的 KTX2 文件。
    fn build_simple(width: u32, height: u32, levels: u32) -> Vec<u8> {
        const HEADER: usize = 80;
        let index_len = levels as usize * 24;
        let data_start = HEADER + index_len;

        // 每级的数据长度。
        let sizes: Vec<u64> = (0..levels)
            .map(|l| {
                level_bytes(
                    BlockFormat::Bc1,
                    ((width >> l).max(1), (height >> l).max(1)),
                )
            })
            .collect();
        let total: usize = sizes.iter().map(|s| *s as usize).sum();

        let mut file = vec![0u8; data_start + total];
        file[..12].copy_from_slice(&IDENTIFIER);
        file[12..16].copy_from_slice(&131u32.to_le_bytes()); // BC1
        file[16..20].copy_from_slice(&1u32.to_le_bytes()); // typeSize
        file[20..24].copy_from_slice(&width.to_le_bytes());
        file[24..28].copy_from_slice(&height.to_le_bytes());
        file[32..36].copy_from_slice(&1u32.to_le_bytes()); // layers
        file[36..40].copy_from_slice(&1u32.to_le_bytes()); // faces
        file[40..44].copy_from_slice(&levels.to_le_bytes());
        file[64..72].copy_from_slice(&(HEADER as u64).to_le_bytes()); // level index

        let mut offset = data_start as u64;
        for (i, size) in sizes.iter().enumerate() {
            let base = HEADER + i * 24;
            file[base..base + 8].copy_from_slice(&offset.to_le_bytes());
            file[base + 8..base + 16].copy_from_slice(&size.to_le_bytes());
            file[base + 16..base + 24].copy_from_slice(&size.to_le_bytes());
            // 填充可辨识的数据。
            let start = offset as usize;
            for (k, slot) in file[start..start + *size as usize].iter_mut().enumerate() {
                *slot = (i as u8).wrapping_mul(17).wrapping_add(k as u8);
            }
            offset += size;
        }
        file
    }

    #[test]
    fn parses_a_minimal_file() {
        let file = build_simple(8, 8, 4);
        let k = parse(&file).unwrap();
        assert_eq!((k.width, k.height), (8, 8));
        assert_eq!(k.levels.len(), 4);
        assert_eq!(k.formats(), vec![BlockFormat::Bc1]);
        assert!(k.has_mips());
        assert_eq!(k.supercompression, Supercompression::None);
        // 每级尺寸递减到 1×1。
        assert_eq!(k.levels[3].width, 1);
        // 数据切片可取出，且是第 2 级的内容。
        let data = k.data(&file, 2, BlockFormat::Bc1).unwrap();
        assert_eq!(data.len(), 8);
        assert_eq!(data[0], 2 * 17);
        // 层级不存在时返回 None 而不是 panic。
        assert!(k.data(&file, 9, BlockFormat::Bc1).is_none());
        assert!(k.entry(0, BlockFormat::Bc7).is_none());
    }

    #[test]
    fn rejects_bad_magic_and_short_input() {
        assert_eq!(parse(&[]).unwrap_err(), KtxError::TooShort);
        assert_eq!(parse(&[0u8; 40]).unwrap_err(), KtxError::TooShort);
        let mut file = build_simple(4, 4, 1);
        file[0] = 0;
        assert_eq!(parse(&file).unwrap_err(), KtxError::BadMagic);
    }

    #[test]
    fn rejects_basislz_and_unknown_schemes() {
        let mut file = build_simple(4, 4, 1);
        file[44..48].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse(&file).unwrap_err(), KtxError::BasisLzUnsupported);

        let mut file = build_simple(4, 4, 1);
        file[44..48].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(
            parse(&file).unwrap_err(),
            KtxError::UnknownSupercompression { scheme: 7 }
        );
    }

    #[test]
    fn zstd_keeps_uncompressed_length() {
        let mut file = build_simple(4, 4, 1);
        file[44..48].copy_from_slice(&2u32.to_le_bytes());
        let k = parse(&file).unwrap();
        assert_eq!(k.supercompression, Supercompression::Zstd);
        // 无超压缩时 uncompressed_len == len；这里造的数据两者相同。
        assert_eq!(k.entries[0].uncompressed_len, k.entries[0].len);
    }

    #[test]
    fn rejects_absurd_dimensions_and_levels() {
        let mut file = build_simple(4, 4, 1);
        file[20..24].copy_from_slice(&(MAX_DIMENSION + 1).to_le_bytes());
        assert!(matches!(
            parse(&file).unwrap_err(),
            KtxError::BadDimensions { .. }
        ));

        let mut file = build_simple(4, 4, 1);
        file[40..44].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(
            parse(&file).unwrap_err(),
            KtxError::BadLevelCount { .. }
        ));
    }

    #[test]
    fn out_of_bounds_level_data_is_rejected_not_panicking() {
        let mut file = build_simple(4, 4, 1);
        // 把第 0 级的数据长度改成远超文件大小。
        let base = 80;
        file[base + 8..base + 16].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(parse(&file).unwrap_err(), KtxError::OutOfBounds);
    }

    #[test]
    fn unsupported_vk_format_is_reported() {
        let mut file = build_simple(4, 4, 1);
        file[12..16].copy_from_slice(&999u32.to_le_bytes());
        assert_eq!(
            parse(&file).unwrap_err(),
            KtxError::UnsupportedFormat { vk_format: 999 }
        );
    }

    #[test]
    fn single_level_file_warns_about_missing_mips() {
        // 测试里每个用例自己清一遍线程局部收集器，否则上一个用例的告警会漏进来。
        // sdk · geom23_core::diag::collect::{clear, drain}｜来源 01_geom23_sdk/core/src/diag/collect.rs
        geom23_core::diag::collect::clear();
        let file = build_simple(4, 4, 1);
        let k = parse(&file).unwrap();
        assert!(!k.has_mips());
        // sdk · geom23_core::diag::collect::drain() -> Vec<Warning>｜来源 01_geom23_sdk/core/src/diag/collect.rs
        let warnings = geom23_core::diag::collect::drain();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, CODE_NO_MIPS);
    }

    #[test]
    fn level_image_size_matches_block_math() {
        let file = build_simple(8, 8, 4);
        let k = parse(&file).unwrap();
        assert_eq!(level_image_size(&k, 0), Some(32));
        assert_eq!(level_image_size(&k, 3), Some(8));
        assert_eq!(level_image_size(&k, 9), None);
    }

    #[test]
    fn vk_format_mapping_covers_the_table() {
        for f in BlockFormat::ALL {
            let mapped = (0..300u32).any(|vk| vk_format_to_block(vk) == Some(*f));
            assert!(mapped, "{f:?} 没有 vkFormat 映射");
        }
        assert_eq!(vk_format_to_block(12345), None);
    }
}