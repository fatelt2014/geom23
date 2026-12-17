// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PNG 编码：最小 RGBA8 写出（IHDR + stored zlib 的 IDAT + IEND，带 CRC32）。
//! 参数和返回：`encode_rgba(width, height, rgba) -> Vec<u8>`；`encode(&Image) -> Vec<u8>`。
//! 一般用法：导出 glTF 内嵌贴图、测试造图；stored 块不压缩，体积大但实现短且兼容任何 PNG 解码器。
//! 用在案例：glTF 导出内嵌 baseColorTexture；`geom23-2d::image::png::decode` 的单测。
//!
//! 规范：RFC 2083（签名 / IHDR / IDAT / IEND）；RFC 1950（zlib 头 0x78 0x01 + Adler-32）；RFC 1951（stored deflate 块）。

use super::super::Image;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// zlib 流：stored deflate 块（每块 ≤ 65535 字节）。
fn zlib_store(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut at = 0usize;
    if raw.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    while at < raw.len() {
        let n = (raw.len() - at).min(65535);
        let last = at + n >= raw.len();
        out.push(if last { 0x01 } else { 0x00 });
        let len = n as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&raw[at..at + n]);
        at += n;
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

/// 把 RGBA8 像素编成 PNG。
pub fn encode_rgba(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let w = width.max(1);
    let h = height.max(1);
    let mut raw = Vec::with_capacity(h * (1 + w * 4));
    for y in 0..h {
        raw.push(0); // 滤波类型 None
        let start = (y * w * 4).min(rgba.len());
        let end = (start + w * 4).min(rgba.len());
        raw.extend_from_slice(&rgba[start..end]);
        raw.resize(y * (1 + w * 4) + 1 + w * 4, 0);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA, 无隔行
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &zlib_store(&raw));
    write_chunk(&mut out, b"IEND", &[]);
    out
}

/// 把 `Image` 编成 PNG。
pub fn encode(img: &Image) -> Vec<u8> {
    encode_rgba(img.width, img.height, &img.rgba)
}
