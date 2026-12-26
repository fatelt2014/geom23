//! sfnt 容器：表目录、表定位、`head` / `maxp` 的最小读取
//! （`文本.md` §4 `font`、§2 依据 OpenType）。
//!
//! 一期只做「拿到一个字体文件后能安全地找到某张表」这一层：
//! - 已落地：目录解析（TrueType / OTTO / `true` 三种版本）、表越界校验、`unitsPerEm`、
//!   `numGlyphs`；
//! - 未接通：`cmap`（字符 → 字形）、`hmtx`（前进量）、`loca` / `glyf`、`GSUB` / `GPOS`、
//!   `CFF `。本文件只负责「安全拿到表字节」，表体解析随一期整形绑定一起补，
//!   **不要**在这里编造字形数据。
//!
//! 依赖口径：零第三方（`文本.md` §9 允许绑定，但绑定必须留在本 crate 内部；
//! 骨架期不引 `ttf-parser` 之类）。

use crate::error::{Result, TextError};

/// 四字节表标签。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableTag(pub [u8; 4]);

impl TableTag {
    /// 由字面量构造。
    pub const fn new(bytes: [u8; 4]) -> Self {
        Self(bytes)
    }

    /// 取原始字节。
    pub const fn bytes(&self) -> [u8; 4] {
        self.0
    }
}

impl core::fmt::Display for TableTag {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.0))
    }
}

/// `head` 表。
pub const HEAD: TableTag = TableTag::new(*b"head");
/// `maxp` 表。
pub const MAXP: TableTag = TableTag::new(*b"maxp");
/// `hhea` 表。
pub const HHEA: TableTag = TableTag::new(*b"hhea");
/// `hmtx` 表。
pub const HMTX: TableTag = TableTag::new(*b"hmtx");
/// `cmap` 表。
pub const CMAP: TableTag = TableTag::new(*b"cmap");
/// `loca` 表。
pub const LOCA: TableTag = TableTag::new(*b"loca");
/// `glyf` 表。
pub const GLYF: TableTag = TableTag::new(*b"glyf");
/// `GSUB` 表。
pub const GSUB: TableTag = TableTag::new(*b"GSUB");
/// `GPOS` 表。
pub const GPOS: TableTag = TableTag::new(*b"GPOS");
/// `CFF ` 表。
pub const CFF: TableTag = TableTag::new(*b"CFF ");

/// 容器种类，由文件头版本决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfntKind {
    /// `0x00010000`，TrueType 轮廓。
    TrueType,
    /// `OTTO`，CFF 轮廓。
    OpenTypeCff,
    /// `true`，Apple 版 TrueType。
    AppleTrueType,
}

/// 表目录项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableRecord {
    /// 表标签。
    pub tag: TableTag,
    /// 表在文件内的字节偏移。
    pub offset: u32,
    /// 表长（字节）。
    pub length: u32,
}

/// 一个已解析表目录的 sfnt 字体。
#[derive(Clone, Debug)]
pub struct SfntFont<'a> {
    /// 容器种类。
    pub kind: SfntKind,
    /// 表目录（与文件内顺序一致）。
    pub tables: Vec<TableRecord>,
    data: &'a [u8],
}

impl<'a> SfntFont<'a> {
    /// 解析表目录；只校验结构，不解析任何表体。
    ///
    /// 单字体文件（TrueType / OTTO / `true`）与 TTC 合集（`ttcf`，取第 0 个面）都认；
    /// 合集里选别的面用 [`SfntFont::parse_collection`]。
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        if data.starts_with(b"ttcf") {
            return Self::parse_collection(data, 0);
        }
        Self::parse_at(data, 0)
    }

    /// 解析 TTC 合集里第 `face_index` 个面的表目录（`face_index` 从 0 起）。
    ///
    /// `ttcf` 头：`tag(4) + version(4) + numFonts(4) + offsets[numFonts](4×n)`；每个 offset 指向一个
    /// sfnt 表目录，目录里各表的 `offset` 是**从文件头算的绝对偏移**（OpenType 规范），所以表体仍从
    /// 整份字节里取，只把目录起点换掉。单字体文件传进来时等价于 [`SfntFont::parse`]（仅接受 `face_index == 0`）。
    pub fn parse_collection(data: &'a [u8], face_index: usize) -> Result<Self> {
        if !data.starts_with(b"ttcf") {
            if face_index == 0 {
                return Self::parse_at(data, 0);
            }
            return Err(TextError::Font(format!(
                "单字体文件没有第 {face_index} 个面"
            )));
        }
        let version =
            u32_at(data, 4).ok_or_else(|| TextError::Font("TTC 头截断（缺 version）".into()))?;
        if version != 0x0001_0000 && version != 0x0002_0000 {
            return Err(TextError::Font(format!(
                "未知 TTC 版本 0x{version:08X}"
            )));
        }
        let count =
            u32_at(data, 8).ok_or_else(|| TextError::Font("TTC 头截断（缺 numFonts）".into()))?
                as usize;
        if face_index >= count {
            return Err(TextError::Font(format!(
                "TTC 只有 {count} 个面，取不到第 {face_index} 个"
            )));
        }
        let entry = 12usize
            .checked_add(face_index.checked_mul(4).ok_or_else(|| TextError::Font("TTC 面序号溢出".into()))?)
            .ok_or_else(|| TextError::Font("TTC 面序号溢出".into()))?;
        let dir_offset = u32_at(data, entry)
            .ok_or_else(|| TextError::Font("TTC 面偏移表截断".into()))?
            as usize;
        Self::parse_at(data, dir_offset)
    }

    /// TTC 合集的面数；单字体文件返回 `None`。
    pub fn collection_len(data: &[u8]) -> Option<usize> {
        if !data.starts_with(b"ttcf") {
            return None;
        }
        u32_at(data, 8).map(|count| count as usize)
    }

    /// 从 `dir_offset` 处读 sfnt 表目录（单字体文件 `dir_offset == 0`；TTC 面是合集头给的目录偏移）。
    fn parse_at(data: &'a [u8], dir_offset: usize) -> Result<Self> {
        let header = data
            .get(dir_offset..dir_offset + 4)
            .ok_or_else(|| TextError::Font("文件短于 4 字节".into()))?;
        let version = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let kind = match version {
            0x0001_0000 => SfntKind::TrueType,
            0x4F54_544F => SfntKind::OpenTypeCff,
            0x7472_7565 => SfntKind::AppleTrueType,
            other => {
                return Err(TextError::Font(format!("未知 sfnt 版本 0x{other:08X}")));
            }
        };

        let num_tables = u16_at(data, dir_offset + 4)
            .ok_or_else(|| TextError::Font("缺表数量".into()))? as usize;
        let directory_end = dir_offset
            .checked_add(12)
            .and_then(|base| base.checked_add(num_tables.saturating_mul(16)))
            .ok_or_else(|| TextError::Font("表数量溢出".into()))?;
        if data.len() < directory_end {
            return Err(TextError::Font("表目录越界".into()));
        }

        let mut tables = Vec::with_capacity(num_tables);
        for index in 0..num_tables {
            let base = dir_offset + 12 + index * 16;
            let tag = TableTag([data[base], data[base + 1], data[base + 2], data[base + 3]]);
            let offset =
                u32_at(data, base + 8).ok_or_else(|| TextError::Font("表偏移越界".into()))?;
            let length =
                u32_at(data, base + 12).ok_or_else(|| TextError::Font("表长越界".into()))?;
            let end = u64::from(offset) + u64::from(length);
            if end > data.len() as u64 {
                return Err(TextError::Font(format!("表 {tag} 越界")));
            }
            tables.push(TableRecord {
                tag,
                offset,
                length,
            });
        }
        Ok(Self { kind, tables, data })
    }

    /// 取某张表的字节；表缺失返回 `None`。
    pub fn table(&self, tag: TableTag) -> Option<&'a [u8]> {
        let record = self.tables.iter().find(|record| record.tag == tag)?;
        let start = record.offset as usize;
        let end = start + record.length as usize;
        self.data.get(start..end)
    }

    /// 设计网格大小（`head` +18）。
    pub fn units_per_em(&self) -> Result<u16> {
        self.table(HEAD)
            .and_then(|table| u16_at(table, 18))
            .filter(|value| *value > 0)
            .ok_or_else(|| TextError::Font(format!("缺 {} 表或 unitsPerEm 非法", HEAD)))
    }

    /// 字形数量（`maxp` +4）。
    pub fn glyph_count(&self) -> Result<u16> {
        self.table(MAXP)
            .and_then(|table| u16_at(table, 4))
            .filter(|value| *value > 0)
            .ok_or_else(|| TextError::Font(format!("缺 {} 表或 numGlyphs 非法", MAXP)))
    }
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let bytes = data.get(offset..end)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let bytes = data.get(offset..end)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个只有 `head` 表的最小 sfnt。
    fn sample_font() -> Vec<u8> {
        let mut data = vec![0u8; 12 + 16 + 54];
        data[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        data[4..6].copy_from_slice(&1u16.to_be_bytes());
        data[12..16].copy_from_slice(b"head");
        data[20..24].copy_from_slice(&28u32.to_be_bytes());
        data[24..28].copy_from_slice(&54u32.to_be_bytes());
        data[28 + 18..28 + 20].copy_from_slice(&2048u16.to_be_bytes());
        data
    }

    #[test]
    fn parses_directory_and_reads_units_per_em() {
        let data = sample_font();
        let font = SfntFont::parse(&data).unwrap();
        assert_eq!(font.kind, SfntKind::TrueType);
        assert_eq!(font.tables.len(), 1);
        assert_eq!(font.units_per_em().unwrap(), 2048);
        assert!(font.table(MAXP).is_none());
        assert!(font.glyph_count().is_err());
    }

    #[test]
    fn rejects_unknown_version_and_truncated_directory() {
        let mut data = sample_font();
        data[0..4].copy_from_slice(b"junk");
        assert!(matches!(SfntFont::parse(&data), Err(TextError::Font(_))));
        let mut short = sample_font();
        short.truncate(20);
        assert!(SfntFont::parse(&short).is_err());
    }

    #[test]
    fn tag_display_is_four_chars() {
        assert_eq!(TableTag::new(*b"CFF ").to_string(), "CFF ");
        assert_eq!(SfntKind::OpenTypeCff, SfntKind::OpenTypeCff);
    }
}
