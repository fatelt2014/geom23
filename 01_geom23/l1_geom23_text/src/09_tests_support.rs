//! 测试用的最小 TrueType 字体（只在 `#[cfg(test)]` 下编译）。
//!
//! 为什么要在内存里造字体：`cmap` / `hmtx` / `loca` / `glyf` 是真解析器，
//! 拿真字体文件当夹具会把二进制塞进仓库；这里按 OpenType 规范逐字节拼一个
//! **2 个字形**的字体，让解析路径吃到的就是真实的表结构：
//!
//! - `unitsPerEm = 100`，`numGlyphs = 2`；
//! - `cmap` 格式 4：`U+0041`（`A`）→ 字形 1；
//! - `hmtx`：字形 0 前进量 50、字形 1 前进量 60；
//! - `hhea`：`ascender = 80`、`descender = -20`、`lineGap = 0`；
//! - `glyf` + `loca`（短项）：字形 0 空、字形 1 是 `(0,0)-(100,0)-(100,100)-(0,100)` 的正方形。
//!
//! 另外提供一个 OTTO（CFF）容器版本，只为验证「CFF 轮廓显式报未接通」。

use crate::fontdata::FontData;

/// 拼一份最小 TrueType 字体。
pub fn tiny_font_bytes() -> Vec<u8> {
    build_font(0x0001_0000)
}

/// 拼一份 OTTO（CFF 容器）字体：表结构合法但轮廓表不存在。
pub fn tiny_cff_font_bytes() -> Vec<u8> {
    build_font(0x4F54_544F)
}

/// 直接拿到解析好的字体。
pub fn tiny_font() -> FontData {
    FontData::parse(tiny_font_bytes()).expect("内置字体应能解析")
}

fn build_font(version: u32) -> Vec<u8> {
    let head = head_table();
    let maxp = maxp_table();
    let hhea = hhea_table();
    let hmtx = hmtx_table();
    let cmap = cmap_table();
    let loca = loca_table();
    let glyf = glyf_table();

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"head", head),
        (*b"maxp", maxp),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"cmap", cmap),
        (*b"loca", loca),
        (*b"glyf", glyf),
    ];
    if version == 0x4F54_544F {
        // OTTO 里没有 glyf / loca，换成一张空的 CFF 占位（长度合法即可）。
        tables.retain(|(tag, _)| tag != b"glyf" && tag != b"loca");
    }
    tables.sort_by_key(|(tag, _)| *tag);

    let count = tables.len() as u16;
    let mut data = Vec::new();
    data.extend_from_slice(&version.to_be_bytes());
    data.extend_from_slice(&count.to_be_bytes());
    data.extend_from_slice(&0u16.to_be_bytes()); // searchRange
    data.extend_from_slice(&0u16.to_be_bytes()); // entrySelector
    data.extend_from_slice(&0u16.to_be_bytes()); // rangeShift

    let directory_size = 12 + 16 * tables.len();
    let mut offset = directory_size;
    let mut records = Vec::new();
    for (tag, body) in &tables {
        records.push((*tag, offset as u32, body.len() as u32));
        offset += body.len();
        offset += (4 - offset % 4) % 4;
    }
    for (tag, at, length) in &records {
        data.extend_from_slice(tag);
        data.extend_from_slice(&0u32.to_be_bytes()); // checksum
        data.extend_from_slice(&at.to_be_bytes());
        data.extend_from_slice(&length.to_be_bytes());
    }
    for (_, body) in &tables {
        data.extend_from_slice(body);
        while data.len() % 4 != 0 {
            data.push(0);
        }
    }
    data
}

fn head_table() -> Vec<u8> {
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes()); // magic
    head[18..20].copy_from_slice(&100u16.to_be_bytes()); // unitsPerEm
    head[50..52].copy_from_slice(&0i16.to_be_bytes()); // indexToLocFormat = 短项
    head
}

fn maxp_table() -> Vec<u8> {
    let mut maxp = vec![0u8; 32];
    maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&2u16.to_be_bytes()); // numGlyphs
    maxp
}

fn hhea_table() -> Vec<u8> {
    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&80i16.to_be_bytes()); // ascender
    hhea[6..8].copy_from_slice(&(-20i16).to_be_bytes()); // descender
    hhea[8..10].copy_from_slice(&0i16.to_be_bytes()); // lineGap
    hhea[34..36].copy_from_slice(&2u16.to_be_bytes()); // numberOfHMetrics
    hhea
}

fn hmtx_table() -> Vec<u8> {
    let mut hmtx = Vec::new();
    for (advance, bearing) in [(50u16, 0i16), (60, 0)] {
        hmtx.extend_from_slice(&advance.to_be_bytes());
        hmtx.extend_from_slice(&bearing.to_be_bytes());
    }
    hmtx
}

fn cmap_table() -> Vec<u8> {
    // 子表格式 4，两个段：`A..A → 1`、`FFFF..FFFF` 哨兵。
    let mut subtable = Vec::new();
    let length = 32u16;
    subtable.extend_from_slice(&4u16.to_be_bytes());
    subtable.extend_from_slice(&length.to_be_bytes());
    subtable.extend_from_slice(&0u16.to_be_bytes()); // language
    subtable.extend_from_slice(&4u16.to_be_bytes()); // segCountX2
    subtable.extend_from_slice(&0u16.to_be_bytes()); // searchRange
    subtable.extend_from_slice(&0u16.to_be_bytes()); // entrySelector
    subtable.extend_from_slice(&0u16.to_be_bytes()); // rangeShift
    subtable.extend_from_slice(&0x0041u16.to_be_bytes()); // endCode[0] = 'A'
    subtable.extend_from_slice(&0xFFFFu16.to_be_bytes()); // endCode[1]
    subtable.extend_from_slice(&0u16.to_be_bytes()); // reservedPad
    subtable.extend_from_slice(&0x0041u16.to_be_bytes()); // startCode[0]
    subtable.extend_from_slice(&0xFFFFu16.to_be_bytes()); // startCode[1]
    subtable.extend_from_slice(&(-64i16).to_be_bytes()); // idDelta[0]: 0x41 + (-64) = 1
    subtable.extend_from_slice(&1i16.to_be_bytes()); // idDelta[1]: 0xFFFF + 1 = 0 → 缺字
    subtable.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset[0]
    subtable.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset[1]
    assert_eq!(subtable.len(), length as usize);

    let mut cmap = Vec::new();
    cmap.extend_from_slice(&0u16.to_be_bytes()); // version
    cmap.extend_from_slice(&1u16.to_be_bytes()); // numTables
    cmap.extend_from_slice(&3u16.to_be_bytes()); // platform = Windows
    cmap.extend_from_slice(&1u16.to_be_bytes()); // encoding = BMP
    cmap.extend_from_slice(&12u32.to_be_bytes()); // 子表偏移
    cmap.extend_from_slice(&subtable);
    cmap
}

fn loca_table() -> Vec<u8> {
    // 短项：字形 0 = [0,0)，字形 1 = [0,34)。
    let mut loca = Vec::new();
    for value in [0u16, 0, 17] {
        loca.extend_from_slice(&value.to_be_bytes());
    }
    loca
}

fn glyf_table() -> Vec<u8> {
    let mut glyf = Vec::new();
    glyf.extend_from_slice(&1i16.to_be_bytes()); // numberOfContours
    for value in [0i16, 0, 100, 100] {
        glyf.extend_from_slice(&value.to_be_bytes()); // xMin yMin xMax yMax
    }
    glyf.extend_from_slice(&3u16.to_be_bytes()); // endPtsOfContours[0]
    glyf.extend_from_slice(&0u16.to_be_bytes()); // instructionLength
    glyf.extend_from_slice(&[0x01, 0x01, 0x01, 0x01]); // 四个点都在曲线上、16 位增量
    for delta in [0i16, 100, 0, -100] {
        glyf.extend_from_slice(&delta.to_be_bytes());
    }
    for delta in [0i16, 0, 100, 0] {
        glyf.extend_from_slice(&delta.to_be_bytes());
    }
    assert_eq!(glyf.len(), 34);
    glyf
}
