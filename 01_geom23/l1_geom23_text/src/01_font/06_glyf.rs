//! `loca` + `glyf`：字形轮廓点（`文本.md` §4 `font`、§7.4「轮廓 → 路径」）。
//!
//! 只解析 TrueType 轮廓（`glyf` 二次曲线）：简单字形（点 + 指令跳过）与复合字形
//! （`MORE_COMPONENTS` 链、`ARGS_ARE_XY_VALUES` 偏移、`WE_HAVE_A_SCALE` /
//! `X_AND_Y_SCALE` / `TWO_BY_TWO` 变换，递归深度上限 [`MAX_COMPOSITE_DEPTH`]）。
//!
//! `CFF `（OTTO）轮廓不在这里：那是三次曲线的 Type2 charstring 解释器，
//! [`parse_outline`] 对 OTTO 容器显式报 `Unsupported`，不返回空轮廓（空轮廓会被误读成「字形是空的」）。
//!
//! 输出仍是**字体设计网格**坐标（Y 向上），换成画布坐标归 [`crate::outline::place`]。

use crate::error::{Result, TextError};

use super::metrics::index_to_loc_format;
use super::sfnt::{SfntFont, GLYF, LOCA, MAXP};

/// 复合字形递归深度上限（防自引用与病态嵌套）。
pub const MAX_COMPOSITE_DEPTH: usize = 8;

/// 轮廓上的一个点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlinePoint {
    /// X（设计网格单位）。
    pub x: f64,
    /// Y（设计网格单位，Y 向上）。
    pub y: f64,
    /// 是否在曲线上（`false` 是二次贝塞尔的控制点）。
    pub on_curve: bool,
}

/// 一条闭合轮廓。
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    /// 轮廓点，按字体方向的顺序。
    pub points: Vec<OutlinePoint>,
}

/// 一个字形的轮廓（可能多条，含复合字形展开后的结果）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphOutline {
    /// 轮廓列表。
    pub contours: Vec<Contour>,
}

impl GlyphOutline {
    /// 点总数（空轮廓 = 空格之类无轮廓字形）。
    pub fn point_count(&self) -> usize {
        self.contours
            .iter()
            .map(|contour| contour.points.len())
            .sum()
    }

    /// 是否没有轮廓（空格、`U+200B` 之类）。
    pub fn is_empty(&self) -> bool {
        self.contours
            .iter()
            .all(|contour| contour.points.is_empty())
    }
}

/// 解析某字形的轮廓。
pub fn parse_outline(font: &SfntFont<'_>, glyph_id: u32) -> Result<GlyphOutline> {
    if font.kind == super::sfnt::SfntKind::OpenTypeCff {
        return Err(TextError::Unsupported(
            "CFF 轮廓（Type2 charstring 解释器，未接通）",
        ));
    }
    let glyph_count = font.glyph_count()? as u32;
    if glyph_id >= glyph_count {
        return Err(TextError::Font(format!(
            "字形 {glyph_id} 超出 numGlyphs {glyph_count}"
        )));
    }
    let loca = font
        .table(LOCA)
        .ok_or_else(|| TextError::Font("缺 loca 表".into()))?;
    let glyf = font
        .table(GLYF)
        .ok_or_else(|| TextError::Font("缺 glyf 表".into()))?;
    let format = index_to_loc_format(font)?;
    let mut visited = Vec::new();
    parse_glyph(font, loca, glyf, format, glyph_id, &mut visited)
}

fn loca_offset(loca: &[u8], format: i16, index: u32) -> Result<usize> {
    let index = index as usize;
    let value = match format {
        0 => u16_at(loca, index * 2).map(|value| u32::from(value) * 2),
        _ => u32_at(loca, index * 4),
    };
    value
        .map(|value| value as usize)
        .ok_or_else(|| TextError::Font("loca 项越界".into()))
}

fn parse_glyph(
    font: &SfntFont<'_>,
    loca: &[u8],
    glyf: &[u8],
    format: i16,
    glyph_id: u32,
    visited: &mut Vec<u32>,
) -> Result<GlyphOutline> {
    if visited.len() >= MAX_COMPOSITE_DEPTH {
        return Err(TextError::Font("复合字形嵌套过深".into()));
    }
    if visited.contains(&glyph_id) {
        return Err(TextError::Font(format!("复合字形自引用（{glyph_id}）")));
    }
    let start = loca_offset(loca, format, glyph_id)?;
    let end = loca_offset(loca, format, glyph_id + 1)?;
    if end <= start {
        // 等长 = 空字形（空格、组合空白）。
        return Ok(GlyphOutline::default());
    }
    let data = glyf
        .get(start..end)
        .ok_or_else(|| TextError::Font("glyf 数据越界".into()))?;
    let contours = i16_at(data, 0).ok_or_else(|| TextError::Font("glyf 头越界".into()))?;
    if contours >= 0 {
        return parse_simple(data, contours as usize);
    }
    visited.push(glyph_id);
    let result = parse_composite(font, loca, glyf, format, data, visited);
    visited.pop();
    result
}

fn parse_simple(data: &[u8], contour_count: usize) -> Result<GlyphOutline> {
    let mut cursor = 10;
    let mut end_points = Vec::with_capacity(contour_count);
    for _ in 0..contour_count {
        end_points.push(u16_at(data, cursor).ok_or_else(|| TextError::Font("缺 endPts".into()))?);
        cursor += 2;
    }
    let point_count = end_points
        .last()
        .map(|value| *value as usize + 1)
        .unwrap_or(0);
    let instruction_length =
        u16_at(data, cursor).ok_or_else(|| TextError::Font("缺指令长度".into()))? as usize;
    cursor += 2 + instruction_length;

    let mut flags = Vec::with_capacity(point_count);
    while flags.len() < point_count {
        let flag = *data
            .get(cursor)
            .ok_or_else(|| TextError::Font("标志越界".into()))?;
        cursor += 1;
        flags.push(flag);
        if flag & 0x08 != 0 {
            let repeat = *data
                .get(cursor)
                .ok_or_else(|| TextError::Font("重复次数越界".into()))?;
            cursor += 1;
            for _ in 0..repeat {
                if flags.len() >= point_count {
                    break;
                }
                flags.push(flag);
            }
        }
    }

    let mut xs = Vec::with_capacity(point_count);
    let mut value = 0_i32;
    for flag in &flags {
        if flag & 0x02 != 0 {
            let delta = *data
                .get(cursor)
                .ok_or_else(|| TextError::Font("x 短向量越界".into()))?
                as i32;
            cursor += 1;
            value += if flag & 0x10 != 0 { delta } else { -delta };
        } else if flag & 0x10 == 0 {
            let delta =
                i16_at(data, cursor).ok_or_else(|| TextError::Font("x 越界".into()))? as i32;
            cursor += 2;
            value += delta;
        }
        xs.push(value);
    }
    let mut ys = Vec::with_capacity(point_count);
    let mut value = 0_i32;
    for flag in &flags {
        if flag & 0x04 != 0 {
            let delta = *data
                .get(cursor)
                .ok_or_else(|| TextError::Font("y 短向量越界".into()))?
                as i32;
            cursor += 1;
            value += if flag & 0x20 != 0 { delta } else { -delta };
        } else if flag & 0x20 == 0 {
            let delta =
                i16_at(data, cursor).ok_or_else(|| TextError::Font("y 越界".into()))? as i32;
            cursor += 2;
            value += delta;
        }
        ys.push(value);
    }

    let mut contours = Vec::with_capacity(contour_count);
    let mut first = 0;
    for end in end_points {
        let end = end as usize;
        if end < first || end >= point_count {
            return Err(TextError::Font("endPts 非递增".into()));
        }
        let points = (first..=end)
            .map(|index| OutlinePoint {
                x: f64::from(xs[index]),
                y: f64::from(ys[index]),
                on_curve: flags[index] & 0x01 != 0,
            })
            .collect();
        contours.push(Contour { points });
        first = end + 1;
    }
    Ok(GlyphOutline { contours })
}

fn parse_composite(
    font: &SfntFont<'_>,
    loca: &[u8],
    glyf: &[u8],
    format: i16,
    data: &[u8],
    visited: &mut Vec<u32>,
) -> Result<GlyphOutline> {
    const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
    const ARGS_ARE_XY_VALUES: u16 = 0x0002;
    const WE_HAVE_A_SCALE: u16 = 0x0008;
    const MORE_COMPONENTS: u16 = 0x0020;
    const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
    const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

    let mut cursor = 10;
    let mut outlines = Vec::new();
    loop {
        let flags = u16_at(data, cursor).ok_or_else(|| TextError::Font("复合标志越界".into()))?;
        let component =
            u16_at(data, cursor + 2).ok_or_else(|| TextError::Font("复合字形号越界".into()))?;
        cursor += 4;
        let (dx, dy) = if flags & ARG_1_AND_2_ARE_WORDS != 0 {
            let a = i16_at(data, cursor).ok_or_else(|| TextError::Font("复合参数越界".into()))?;
            let b =
                i16_at(data, cursor + 2).ok_or_else(|| TextError::Font("复合参数越界".into()))?;
            cursor += 4;
            (f64::from(a), f64::from(b))
        } else {
            let a = *data
                .get(cursor)
                .ok_or_else(|| TextError::Font("复合参数越界".into()))? as i8;
            let b = *data
                .get(cursor + 1)
                .ok_or_else(|| TextError::Font("复合参数越界".into()))? as i8;
            cursor += 2;
            (f64::from(a), f64::from(b))
        };
        if flags & ARGS_ARE_XY_VALUES == 0 {
            return Err(TextError::Unsupported(
                "复合字形的「点对点对齐」参数（只接通 XY 偏移）",
            ));
        }
        let mut transform = [1.0_f64, 0.0, 0.0, 1.0];
        if flags & WE_HAVE_A_SCALE != 0 {
            let scale = f2dot14(data, cursor)?;
            cursor += 2;
            transform = [scale, 0.0, 0.0, scale];
        } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
            let sx = f2dot14(data, cursor)?;
            let sy = f2dot14(data, cursor + 2)?;
            cursor += 4;
            transform = [sx, 0.0, 0.0, sy];
        } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
            let a = f2dot14(data, cursor)?;
            let b = f2dot14(data, cursor + 2)?;
            let c = f2dot14(data, cursor + 4)?;
            let d = f2dot14(data, cursor + 6)?;
            cursor += 8;
            transform = [a, b, c, d];
        }

        let mut part = parse_glyph(font, loca, glyf, format, u32::from(component), visited)?;
        for contour in &mut part.contours {
            for point in &mut contour.points {
                let x = transform[0] * point.x + transform[2] * point.y + dx;
                let y = transform[1] * point.x + transform[3] * point.y + dy;
                point.x = x;
                point.y = y;
            }
        }
        outlines.push(part);
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    let mut contours = Vec::new();
    for outline in outlines {
        contours.extend(outline.contours);
    }
    Ok(GlyphOutline { contours })
}

fn f2dot14(data: &[u8], offset: usize) -> Result<f64> {
    let raw = i16_at(data, offset).ok_or_else(|| TextError::Font("F2Dot14 越界".into()))?;
    Ok(f64::from(raw) / 16384.0)
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn i16_at(data: &[u8], offset: usize) -> Option<i16> {
    u16_at(data, offset).map(|value| value as i16)
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// `maxp` 的字形数量（转发，便于调用方先做范围校验）。
pub fn glyph_count(font: &SfntFont<'_>) -> Result<u16> {
    font.table(MAXP)
        .and_then(|table| u16_at(table, 4))
        .filter(|value| *value > 0)
        .ok_or_else(|| TextError::Font("maxp 缺或 numGlyphs 非法".into()))
}
