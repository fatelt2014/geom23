//! `hhea` + `hmtx` + `head` 的横向度量（`文本.md` §4 `font`、§7.1 基线）。
//!
//! 只取排版要用的四项：`ascender` / `descender` / `lineGap`（`hhea`）与每个字形的
//! `advanceWidth`（`hmtx`，`hhea` 的 `numberOfHMetrics` 之后一律沿用最后一条前进量）；
//! 外加 `head.indexToLocFormat`（`loca` 的项宽，供 [`super::glyf`] 用）。
//!
//! 单位一律是**字体设计网格**：换 pt 由调用方乘 `size / units_per_em`（§6 末条）。

use crate::error::{Result, TextError};

use super::sfnt::{SfntFont, HEAD, HHEA, HMTX, MAXP};

/// 横向度量。
#[derive(Clone, Debug, PartialEq)]
pub struct HorizontalMetrics {
    /// 基线以上（设计网格单位，正值）。
    pub ascender: i16,
    /// 基线以下（设计网格单位，负值）。
    pub descender: i16,
    /// 行间附加量（设计网格单位）。
    pub line_gap: i16,
    advances: Vec<u16>,
    bearings: Vec<i16>,
}

impl HorizontalMetrics {
    /// 某字形的横向前进量；越界返回最后一条（`hmtx` 的规范行为）。
    pub fn advance(&self, glyph_id: u32) -> u16 {
        let index = glyph_id as usize;
        self.advances
            .get(index)
            .copied()
            .or_else(|| self.advances.last().copied())
            .unwrap_or(0)
    }

    /// 某字形的左边距；越界返回 `None`。
    pub fn left_side_bearing(&self, glyph_id: u32) -> Option<i16> {
        self.bearings.get(glyph_id as usize).copied()
    }

    /// 度量条数（`numberOfHMetrics`）。
    pub fn long_metric_count(&self) -> usize {
        self.advances.len()
    }
}

/// 解析横向度量。
pub fn parse(font: &SfntFont<'_>) -> Result<HorizontalMetrics> {
    let hhea = font
        .table(HHEA)
        .ok_or_else(|| TextError::Font("缺 hhea 表".into()))?;
    let ascender = i16_at(hhea, 4).ok_or_else(|| TextError::Font("hhea 越界".into()))?;
    let descender = i16_at(hhea, 6).ok_or_else(|| TextError::Font("hhea 越界".into()))?;
    let line_gap = i16_at(hhea, 8).ok_or_else(|| TextError::Font("hhea 越界".into()))?;
    let long_count = u16_at(hhea, 34)
        .ok_or_else(|| TextError::Font("hhea numberOfHMetrics 越界".into()))?
        as usize;
    if long_count == 0 {
        return Err(TextError::Font("numberOfHMetrics 为 0".into()));
    }
    let glyph_count = font.glyph_count()? as usize;
    let hmtx = font
        .table(HMTX)
        .ok_or_else(|| TextError::Font("缺 hmtx 表".into()))?;

    let mut advances = Vec::with_capacity(long_count);
    let mut bearings = Vec::with_capacity(glyph_count);
    for index in 0..long_count {
        let base = index * 4;
        let advance =
            u16_at(hmtx, base).ok_or_else(|| TextError::Font("hmtx 前进量越界".into()))?;
        let bearing =
            i16_at(hmtx, base + 2).ok_or_else(|| TextError::Font("hmtx 左边距越界".into()))?;
        advances.push(advance);
        bearings.push(bearing);
    }
    // `numberOfHMetrics` 之后只有左边距，前进量沿用最后一条。
    for index in long_count..glyph_count {
        let base = long_count * 4 + (index - long_count) * 2;
        let bearing = i16_at(hmtx, base).unwrap_or(0);
        bearings.push(bearing);
    }
    Ok(HorizontalMetrics {
        ascender,
        descender,
        line_gap,
        advances,
        bearings,
    })
}

/// `head.indexToLocFormat`：`0` = 短项（偏移 ÷2），`1` = 长项。
pub fn index_to_loc_format(font: &SfntFont<'_>) -> Result<i16> {
    let head = font
        .table(HEAD)
        .ok_or_else(|| TextError::Font("缺 head 表".into()))?;
    let format = i16_at(head, 50).ok_or_else(|| TextError::Font("head 越界".into()))?;
    match format {
        0 | 1 => Ok(format),
        other => Err(TextError::Font(format!("indexToLocFormat 非法：{other}"))),
    }
}

/// `maxp` 的 `numGlyphs`（转发，便于度量与轮廓共用一处错误文案）。
pub fn glyph_count(font: &SfntFont<'_>) -> Result<u16> {
    font.table(MAXP)
        .and_then(|table| u16_at(table, 4))
        .filter(|value| *value > 0)
        .ok_or_else(|| TextError::Font("maxp 缺或 numGlyphs 非法".into()))
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn i16_at(data: &[u8], offset: usize) -> Option<i16> {
    u16_at(data, offset).map(|value| value as i16)
}
