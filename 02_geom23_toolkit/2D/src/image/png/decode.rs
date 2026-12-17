// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PNG 解码：分块、inflate、五种扫描线滤波还原、色彩类型转 RGBA8。
//! 参数和返回：`is_png(&[u8]) -> bool`；`decode(&[u8]) -> Result<Image, String>`。
//! 一般用法：校验 8 字节签名后读 IHDR/PLTE/tRNS/IDAT；只支持非隔行、位深 8（调色板 1/2/4/8）。
//! 用在案例：`geom23-2d::image::decode`；`geom23-3d::loader` 的设备无关贴图解码。
//!
//! 规范：RFC 2083 §2–§9（大端块长 / 类型 / 数据 / CRC；滤波类型 None/Sub/Up/Average/Paeth）。
use geom23_core::codec::inflate;

use super::super::Image;

/// 是否为 PNG（8 字节签名）。
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

fn be_u32(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()))
        .ok_or_else(|| "PNG 块越界".to_string())
}

/// 解码：返回 RGBA8（sRGB，未预乘）。
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    if !is_png(bytes) {
        return Err("不是 PNG（签名不符）".into());
    }
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 8u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    let mut off = 8usize;
    while off + 8 <= bytes.len() {
        let len = be_u32(bytes, off)? as usize;
        let kind = bytes.get(off + 4..off + 8).ok_or("PNG 块头越界")?;
        let data_start = off + 8;
        let data_end = data_start.checked_add(len).ok_or("PNG 块长溢出")?;
        if data_end + 4 > bytes.len() {
            return Err("PNG 块数据越界".into());
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                if len < 13 {
                    return Err("PNG IHDR 太短".into());
                }
                width = u32::from_be_bytes(data[0..4].try_into().unwrap()) as usize;
                height = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
                bit_depth = data[8];
                color_type = data[9];
                if data[10] != 0 || data[11] != 0 {
                    return Err("PNG 压缩 / 滤波方法不支持".into());
                }
                interlace = data[12];
            }
            b"PLTE" => {
                palette = data.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"tRNS" => trns.extend_from_slice(data),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        off = data_end + 4;
    }
    if width == 0 || height == 0 {
        return Err("PNG 缺 IHDR 或尺寸为 0".into());
    }
    if interlace != 0 {
        return Err("PNG 隔行扫描不支持".into());
    }
    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        c => return Err(format!("PNG 色彩类型 {c} 不支持")),
    };
    if !(bit_depth == 8
        || (bit_depth == 16 && matches!(color_type, 0 | 2 | 4 | 6))
        || (color_type == 3 && matches!(bit_depth, 1 | 2 | 4 | 8)))
    {
        return Err(format!("PNG 位深 {bit_depth}（类型 {color_type}）不支持"));
    }
    if color_type == 3 && palette.is_empty() {
        return Err("PNG 调色板缺失（PLTE）".into());
    }
    let bits_per_pixel = channels * bit_depth as usize;
    let stride = (width * bits_per_pixel + 7) / 8;
    let bpp = if bit_depth == 16 {
        channels * 2
    } else {
        ((bits_per_pixel + 7) / 8).max(1)
    };
    let raw = inflate::inflate_zlib(&idat, height * (1 + stride))?;
    let need = height * (1 + stride);
    if raw.len() < need {
        return Err(format!("PNG 解压长度不足：{} < {need}", raw.len()));
    }
    // 逐行反滤波（§6）：每行一个滤波类型字节 + stride 字节数据。
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut rows: Vec<Vec<u8>> = Vec::with_capacity(height);
    for y in 0..height {
        let base = y * (1 + stride);
        let filter = raw[base];
        cur.copy_from_slice(&raw[base + 1..base + 1 + stride]);
        match filter {
            0 => {}
            1 => {
                for i in 0..stride {
                    let a = if i >= bpp { cur[i - bpp] } else { 0 };
                    cur[i] = cur[i].wrapping_add(a);
                }
            }
            2 => {
                for i in 0..stride {
                    cur[i] = cur[i].wrapping_add(prev[i]);
                }
            }
            3 => {
                for i in 0..stride {
                    let a = if i >= bpp { cur[i - bpp] as u16 } else { 0 };
                    let b = prev[i] as u16;
                    cur[i] = cur[i].wrapping_add(((a + b) / 2) as u8);
                }
            }
            4 => {
                for i in 0..stride {
                    let a = if i >= bpp { cur[i - bpp] as i16 } else { 0 };
                    let b = prev[i] as i16;
                    let c = if i >= bpp { prev[i - bpp] as i16 } else { 0 };
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    let pred = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    cur[i] = cur[i].wrapping_add(pred as u8);
                }
            }
            f => return Err(format!("PNG 滤波类型 {f} 非法")),
        }
        rows.push(cur.clone());
        std::mem::swap(&mut prev, &mut cur);
    }

    let mut out = vec![0u8; width * height * 4];
    let sample_bits = |row: &[u8], idx: usize| -> u8 {
        if bit_depth == 8 {
            row[idx]
        } else if bit_depth == 16 {
            row[idx * 2] // 取高字节（大端）
        } else {
            let per_byte = 8 / bit_depth as usize;
            let b = row[idx / per_byte];
            let shift = 8 - bit_depth as usize * (idx % per_byte + 1);
            (b >> shift) & ((1u16 << bit_depth) as u8 - 1)
        }
    };
    for y in 0..height {
        let row = &rows[y];
        for x in 0..width {
            let o = (y * width + x) * 4;
            match color_type {
                0 => {
                    let g = if bit_depth < 8 {
                        let max = ((1u16 << bit_depth) - 1) as f32;
                        (sample_bits(row, x) as f32 * 255.0 / max).round() as u8
                    } else {
                        sample_bits(row, x)
                    };
                    let a = if trns.len() >= 2 && trns[0] == 0 && trns[1] == g { 0 } else { 255 };
                    out[o..o + 4].copy_from_slice(&[g, g, g, a]);
                }
                2 => {
                    let r = sample_bits(row, x * 3);
                    let g = sample_bits(row, x * 3 + 1);
                    let b = sample_bits(row, x * 3 + 2);
                    let a = if trns.len() >= 6 && trns[1] == r && trns[3] == g && trns[5] == b { 0 } else { 255 };
                    out[o..o + 4].copy_from_slice(&[r, g, b, a]);
                }
                3 => {
                    let i = sample_bits(row, x) as usize;
                    let p = palette.get(i).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(i).copied().unwrap_or(255);
                    out[o..o + 4].copy_from_slice(&[p[0], p[1], p[2], a]);
                }
                4 => {
                    let g = sample_bits(row, x * 2);
                    let a = sample_bits(row, x * 2 + 1);
                    out[o..o + 4].copy_from_slice(&[g, g, g, a]);
                }
                _ => {
                    out[o] = sample_bits(row, x * 4);
                    out[o + 1] = sample_bits(row, x * 4 + 1);
                    out[o + 2] = sample_bits(row, x * 4 + 2);
                    out[o + 3] = sample_bits(row, x * 4 + 3);
                }
            }
        }
    }
    Ok(Image { width, height, rgba: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_1x1_rgba_png() {
        // 1×1 全不透明红：用本 crate 的 stored-zlib 编码器造一张合法 PNG，钉住块解析与滤波 0。
        let png = crate::image::png::encode::encode_rgba(1, 1, &[255, 0, 0, 255]);
        let img = decode(&png).unwrap();
        assert_eq!((img.width, img.height), (1, 1));
        assert_eq!(img.pixel(0, 0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn rejects_non_png() {
        assert!(decode(b"not a png").is_err());
    }
}
