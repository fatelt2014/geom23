//! `cmap` 表：字符 → 字形编号（`文本.md` §4 `font`、§2 依据 OpenType）。
//!
//! 只解析两种实际覆盖了绝大多数字体的子表格式：
//! - 格式 4（BMP，分段映射，`U+0000..=U+FFFF`）；
//! - 格式 12（分段覆盖，可表达 `U+10000` 以上）。
//!
//! 选表口径：`(3,10)` 全 Unicode → `(0,4)/(0,6)` → `(0,3)/(0,0..2)` → `(3,1)` BMP，
//! 取第一张能解析的子表就不再往下看——同一字符在不同子表可能给不同字形，**只认一张**。
//!
//! 查表结果 `0` 一律当缺字（`None`）：0 号是 `.notdef`，不是「这个字符的字形」。

use crate::error::{Result, TextError};

use super::sfnt::{SfntFont, CMAP};

/// 一张已解析的字符映射表。
#[derive(Clone, Debug)]
pub struct CharMap {
    /// 是否为格式 12（能表达 `U+10000` 以上）。
    pub wide: bool,
    segments: Vec<Segment>,
    /// `cmap` 表本体：格式 4 的 `idRangeOffset` 数组要按字节查。
    table: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
enum Segment {
    /// `gid = (code + delta) & 0xFFFF`。
    Delta { start: u32, end: u32, delta: i32 },
    /// 段内查 `idRangeOffset` 数组，命中后仍要加 `delta`。
    RangeOffset {
        start: u32,
        end: u32,
        delta: i32,
        at: usize,
    },
    /// 段内连续字形（格式 12）。
    GlyphArray {
        start: u32,
        end: u32,
        glyph_start: u32,
    },
}

impl CharMap {
    /// 字符 → 字形编号；缺字返回 `None`。
    pub fn glyph(&self, ch: char) -> Option<u32> {
        self.glyph_of(ch as u32)
    }

    /// 码点 → 字形编号；缺字返回 `None`。
    pub fn glyph_of(&self, code: u32) -> Option<u32> {
        for segment in &self.segments {
            match *segment {
                Segment::Delta { start, end, delta } => {
                    if code >= start && code <= end {
                        let glyph = (code as i32 + delta) & 0xFFFF;
                        return (glyph != 0).then_some(glyph as u32);
                    }
                }
                Segment::RangeOffset {
                    start,
                    end,
                    delta,
                    at,
                } => {
                    if code >= start && code <= end {
                        let offset = at + (code - start) as usize * 2;
                        let raw = u16_at(&self.table, offset)? as i32;
                        if raw == 0 {
                            return None;
                        }
                        let glyph = (raw + delta) & 0xFFFF;
                        return (glyph != 0).then_some(glyph as u32);
                    }
                }
                Segment::GlyphArray {
                    start,
                    end,
                    glyph_start,
                } => {
                    if code >= start && code <= end {
                        let glyph = glyph_start.checked_add(code - start)?;
                        return (glyph != 0).then_some(glyph);
                    }
                }
            }
        }
        None
    }

    /// 是否覆盖某个字符。
    pub fn covers(&self, ch: char) -> bool {
        self.glyph(ch).is_some()
    }
}

/// 从字体里解析字符映射表。
pub fn parse(font: &SfntFont<'_>) -> Result<CharMap> {
    let table = font
        .table(CMAP)
        .ok_or_else(|| TextError::Font("缺 cmap 表".into()))?;
    let count = u16_at(table, 2).ok_or_else(|| TextError::Font("cmap 头越界".into()))? as usize;
    let mut candidates: Vec<(u8, usize)> = Vec::new();
    for index in 0..count {
        let base = 4 + index * 8;
        let platform =
            u16_at(table, base).ok_or_else(|| TextError::Font("cmap 记录越界".into()))?;
        let encoding =
            u16_at(table, base + 2).ok_or_else(|| TextError::Font("cmap 记录越界".into()))?;
        let offset = u32_at(table, base + 4)
            .ok_or_else(|| TextError::Font("cmap 偏移越界".into()))? as usize;
        let rank = match (platform, encoding) {
            (3, 10) => 0,
            (0, 4) | (0, 6) => 1,
            (0, 0) | (0, 1) | (0, 2) | (0, 3) => 2,
            (3, 1) => 3,
            _ => continue,
        };
        candidates.push((rank, offset));
    }
    candidates.sort_by_key(|(rank, offset)| (*rank, *offset));

    for (_, offset) in candidates {
        if let Some(map) = parse_subtable(table, offset)? {
            return Ok(map);
        }
    }
    Err(TextError::Font(
        "cmap 里没有格式 4 / 12 的 Unicode 子表".into(),
    ))
}

fn parse_subtable(table: &[u8], offset: usize) -> Result<Option<CharMap>> {
    let format = u16_at(table, offset).ok_or_else(|| TextError::Font("cmap 子表越界".into()))?;
    match format {
        4 => parse_format_4(table, offset).map(Some),
        12 => parse_format_12(table, offset).map(Some),
        // 0 / 6 / 10 等格式由 4 / 12 覆盖或是符号字体专用，本层不解析，继续找下一张。
        _ => Ok(None),
    }
}

fn parse_format_4(table: &[u8], offset: usize) -> Result<CharMap> {
    let seg_count_x2 =
        u16_at(table, offset + 6).ok_or_else(|| TextError::Font("cmap4 头越界".into()))? as usize;
    if seg_count_x2 == 0 || seg_count_x2 % 2 != 0 {
        return Err(TextError::Font("cmap4 segCountX2 非法".into()));
    }
    let seg_count = seg_count_x2 / 2;
    let end_codes_at = offset + 14;
    let start_codes_at = end_codes_at + seg_count_x2 + 2;
    let deltas_at = start_codes_at + seg_count_x2;
    let range_offsets_at = deltas_at + seg_count_x2;

    let mut segments = Vec::with_capacity(seg_count);
    for index in 0..seg_count {
        let end = u16_at(table, end_codes_at + index * 2)
            .ok_or_else(|| TextError::Font("cmap4 endCode 越界".into()))? as u32;
        let start = u16_at(table, start_codes_at + index * 2)
            .ok_or_else(|| TextError::Font("cmap4 startCode 越界".into()))?
            as u32;
        let delta = u16_at(table, deltas_at + index * 2)
            .ok_or_else(|| TextError::Font("cmap4 idDelta 越界".into()))?
            as i32;
        let range_offset = u16_at(table, range_offsets_at + index * 2)
            .ok_or_else(|| TextError::Font("cmap4 idRangeOffset 越界".into()))?
            as usize;
        if start > end {
            continue;
        }
        if range_offset == 0 {
            segments.push(Segment::Delta { start, end, delta });
        } else {
            let at = range_offsets_at + index * 2 + range_offset;
            // 段内最后一个字符的数组项必须落在表内，否则这张子表坏了。
            let last = at + (end - start) as usize * 2;
            if u16_at(table, last).is_none() {
                return Err(TextError::Font("cmap4 idRangeOffset 指向表外".into()));
            }
            segments.push(Segment::RangeOffset {
                start,
                end,
                delta,
                at,
            });
        }
    }
    Ok(CharMap {
        wide: false,
        segments,
        table: table.to_vec(),
    })
}

fn parse_format_12(table: &[u8], offset: usize) -> Result<CharMap> {
    let groups =
        u32_at(table, offset + 12).ok_or_else(|| TextError::Font("cmap12 头越界".into()))? as usize;
    let mut segments = Vec::with_capacity(groups);
    for index in 0..groups {
        let base = offset + 16 + index * 12;
        let start = u32_at(table, base).ok_or_else(|| TextError::Font("cmap12 组越界".into()))?;
        let end = u32_at(table, base + 4).ok_or_else(|| TextError::Font("cmap12 组越界".into()))?;
        let glyph_start =
            u32_at(table, base + 8).ok_or_else(|| TextError::Font("cmap12 组越界".into()))?;
        if start > end {
            continue;
        }
        segments.push(Segment::GlyphArray {
            start,
            end,
            glyph_start,
        });
    }
    Ok(CharMap {
        wide: true,
        segments,
        table: table.to_vec(),
    })
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}
