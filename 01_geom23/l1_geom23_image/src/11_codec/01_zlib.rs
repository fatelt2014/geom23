//! DEFLATE / zlib 与校验和（`图像.md` §11「编解码」的前置小件）。
//!
//! 零第三方依赖（`00_doc/需求与目标/02_安全性保障.md`），所以自己实现：
//!
//! - 解压：完整 `inflate`（存储块 / 固定哈夫曼 / 动态哈夫曼），PNG 的 IDAT 用它；
//! - 压缩：`deflate_store` 只出**存储块**（无压缩，格式合法），足够把 PNG 写出来；
//!   真压缩留到有性能需求再做，不在这里假装有熵编码；
//! - 校验：CRC-32（PNG 每个块）、Adler-32（zlib 尾）。
//!
//! 位流按 DEFLATE 规范：低位先出、哈夫曼码按规范倒序（`puff` 的 `count`/`symbol`
//! 表法把这件事吸收掉，所以直接按码长累加即可）。

use crate::error::{ImageError, Result};

/// 未压缩块的最大长度。
pub(crate) const STORE_MAX: usize = 0xFFFF;

/// 长度基值（RFC 1951 §3.2.5）。
const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

/// 长度附加位。
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// 距离基值。
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// 距离附加位。
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// 码长码表的传输顺序。
const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// CRC-32 查找表（PNG 块校验，多项式 `0xEDB88320`）：每字节只查一次表，
/// 替代逐位 8 次移位——PNG 导出 / 截图里 5 MB 级 IDAT 的校验从十几毫秒降到 1 ms 量级。
fn crc32_table() -> &'static [u32; 256] {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut crc = index as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
            *slot = crc;
        }
        table
    })
}

/// CRC-32 分段累加（入参 / 返回值都是未取反的运行值，初值 `0xFFFF_FFFF`，用完后取反）。
/// 供 PNG 写块时对「块类型 + 块体」分两段校验，不必把块体再拷一份拼成一整段。
pub(crate) fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    let table = crc32_table();
    for byte in bytes {
        let index = ((crc ^ u32::from(*byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ table[index];
    }
    crc
}

/// CRC-32（PNG 块校验，多项式 `0xEDB88320`）。
pub fn crc32(bytes: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFFu32, bytes)
}

/// Adler-32（zlib 尾部校验）。
pub fn adler32(bytes: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            a += u32::from(*byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

/// 位流读（低位先出）。
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            count: 0,
        }
    }

    fn fill(&mut self, need: u32) -> Result<()> {
        while self.count < need {
            let Some(byte) = self.data.get(self.pos) else {
                return Err(ImageError::Unsupported("deflate: 位流提前结束"));
            };
            self.buf |= u64::from(*byte) << self.count;
            self.pos += 1;
            self.count += 8;
        }
        Ok(())
    }

    fn take(&mut self, n: u32) -> Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        self.fill(n)?;
        let mask = (1u64 << n) - 1;
        let value = (self.buf & mask) as u32;
        self.buf >>= n;
        self.count -= n;
        Ok(value)
    }

    fn align(&mut self) {
        self.buf = 0;
        self.count = 0;
    }

    /// 对齐后按字节读（存储块用）。
    fn take_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        self.align();
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ImageError::Unsupported("deflate: 长度溢出"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or(ImageError::Unsupported("deflate: 存储块越界"))?;
        self.pos = end;
        Ok(slice)
    }
}

/// 规范哈夫曼表（`count` 为各码长的码数，`symbol` 为按码递增的符号序）。
struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self> {
        let mut count = [0u16; 16];
        for len in lengths {
            if *len > 15 {
                return Err(ImageError::Unsupported("deflate: 码长越界"));
            }
            count[usize::from(*len)] += 1;
        }
        count[0] = 0;
        let mut offsets = [0u16; 16];
        for len in 1..16 {
            offsets[len] = offsets[len - 1] + count[len - 1];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (index, len) in lengths.iter().enumerate() {
            if *len == 0 {
                continue;
            }
            let slot = usize::from(*len);
            symbol[usize::from(offsets[slot])] =
                u16::try_from(index).map_err(|_| ImageError::Unsupported("deflate: 符号表过大"))?;
            offsets[slot] += 1;
        }
        Ok(Self { count, symbol })
    }

    fn decode(&self, bits: &mut Bits<'_>) -> Result<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=15 {
            code |= bits.take(1)? as i32;
            let count = i32::from(self.count[len]);
            if code - first < count {
                let slot = index + (code - first);
                return usize::try_from(slot)
                    .ok()
                    .and_then(|slot| self.symbol.get(slot).copied())
                    .ok_or(ImageError::Unsupported("deflate: 符号越界"));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(ImageError::Unsupported("deflate: 非法哈夫曼码"))
    }
}

/// 解压裸 DEFLATE 流。
pub fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut bits = Bits::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = bits.take(1)?;
        let kind = bits.take(2)?;
        match kind {
            0 => {
                // 存储块的 LEN/NLEN 从字节边界开始，先丢掉头里剩下的填充位
                bits.align();
                let len = bits.take(16)?;
                let nlen = bits.take(16)?;
                if len != (!nlen & 0xFFFF) {
                    return Err(ImageError::Unsupported("deflate: 存储块长度不符"));
                }
                let bytes = bits.take_bytes(len as usize)?;
                out.extend_from_slice(bytes);
            }
            1 => {
                let mut lengths = [0u8; 288];
                for (index, slot) in lengths.iter_mut().enumerate() {
                    *slot = match index {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let lit = Huffman::new(&lengths)?;
                let mut dists = [0u8; 30];
                dists.iter_mut().for_each(|slot| *slot = 5);
                let dist = Huffman::new(&dists)?;
                decode_block(&mut bits, &lit, &dist, &mut out)?;
            }
            2 => {
                let hlit = bits.take(5)? as usize + 257;
                let hdist = bits.take(5)? as usize + 1;
                let hclen = bits.take(4)? as usize + 4;
                let mut clen = [0u8; 19];
                for slot in CLEN_ORDER.iter().take(hclen) {
                    clen[*slot] = bits.take(3)? as u8;
                }
                let clen_code = Huffman::new(&clen)?;
                let total = hlit + hdist;
                let mut lengths = vec![0u8; total];
                let mut index = 0;
                while index < total {
                    let symbol = clen_code.decode(&mut bits)?;
                    match symbol {
                        0..=15 => {
                            lengths[index] = symbol as u8;
                            index += 1;
                        }
                        16 => {
                            if index == 0 {
                                return Err(ImageError::Unsupported("deflate: 16 号码无前值"));
                            }
                            let previous = lengths[index - 1];
                            let repeat = 3 + bits.take(2)? as usize;
                            for _ in 0..repeat {
                                if index >= total {
                                    return Err(ImageError::Unsupported("deflate: 码长溢出"));
                                }
                                lengths[index] = previous;
                                index += 1;
                            }
                        }
                        17 => {
                            let repeat = 3 + bits.take(3)? as usize;
                            index += repeat;
                        }
                        18 => {
                            let repeat = 11 + bits.take(7)? as usize;
                            index += repeat;
                        }
                        _ => return Err(ImageError::Unsupported("deflate: 码长码越界")),
                    }
                }
                if index > total {
                    return Err(ImageError::Unsupported("deflate: 码长表超长"));
                }
                let lit = Huffman::new(&lengths[..hlit])?;
                let dist = Huffman::new(&lengths[hlit..])?;
                decode_block(&mut bits, &lit, &dist, &mut out)?;
            }
            _ => return Err(ImageError::Unsupported("deflate: 非法块类型")),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

fn decode_block(
    bits: &mut Bits<'_>,
    lit: &Huffman,
    dist: &Huffman,
    out: &mut Vec<u8>,
) -> Result<()> {
    loop {
        let symbol = lit.decode(bits)?;
        match symbol {
            0..=255 => out.push(symbol as u8),
            256 => return Ok(()),
            257..=285 => {
                let slot = usize::from(symbol - 257);
                let length =
                    usize::from(LEN_BASE[slot]) + bits.take(u32::from(LEN_EXTRA[slot]))? as usize;
                let dsym = dist.decode(bits)?;
                let dslot = usize::from(dsym);
                if dslot >= DIST_BASE.len() {
                    return Err(ImageError::Unsupported("deflate: 距离码越界"));
                }
                let distance = usize::from(DIST_BASE[dslot])
                    + bits.take(u32::from(DIST_EXTRA[dslot]))? as usize;
                if distance == 0 || distance > out.len() {
                    return Err(ImageError::Unsupported("deflate: 回指越界"));
                }
                let start = out.len() - distance;
                for offset in 0..length {
                    let byte = out[start + offset];
                    out.push(byte);
                }
            }
            _ => return Err(ImageError::Unsupported("deflate: 长度码越界")),
        }
    }
}

/// 以存储块形式压缩（合法 DEFLATE，不做熵编码），并包上 zlib 头尾。
pub fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut chunks = data.chunks(STORE_MAX).peekable();
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    }
    while let Some(chunk) = chunks.next() {
        let last = u8::from(chunks.peek().is_none());
        out.push(last);
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// 解 zlib 流（两字节头 + DEFLATE + Adler-32）。
pub fn zlib_open(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 6 {
        return Err(ImageError::Unsupported("zlib: 流太短"));
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 {
        return Err(ImageError::Unsupported("zlib: 压缩方法不是 8"));
    }
    if (u16::from(cmf) << 8 | u16::from(flg)) % 31 != 0 {
        return Err(ImageError::Unsupported("zlib: 头校验不对"));
    }
    if flg & 0x20 != 0 {
        return Err(ImageError::Unsupported("zlib: 不支持预置字典"));
    }
    let body = &data[2..];
    let raw = inflate(body)?;
    let tail = &data[data.len() - 4..];
    let expected = u32::from_be_bytes([tail[0], tail[1], tail[2], tail[3]]);
    if adler32(&raw) != expected {
        return Err(ImageError::Unsupported("zlib: Adler-32 不符"));
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        let bytes: Vec<u8> = (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
            .collect();
        bytes
    }

    #[test]
    fn adler_and_crc_match_reference_values() {
        // zlib 文档里的标准例子
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn blocks_written_by_zlib_open_again() {
        for size in [0usize, 1, 17, 65_535, 65_536, 200_000] {
            let data: Vec<u8> = (0..size).map(|index| (index * 37 % 251) as u8).collect();
            let packed = zlib_store(&data);
            assert_eq!(zlib_open(&packed).unwrap(), data, "size {size}");
        }
    }

    #[test]
    fn external_zlib_streams_decode() {
        // 由 .NET DeflateStream（Optimal）生成，覆盖动态哈夫曼
        let a = hex("789ccb48cdc9c957c84022cbf38b7252202400a47c0b0d");
        assert_eq!(
            zlib_open(&a).unwrap(),
            b"hello hello hello world world".to_vec()
        );
        let b = hex("789c4b4c4a4e494d4bcf481ca553c8090700c2127da1");
        assert_eq!(zlib_open(&b).unwrap(), "abcdefgh".repeat(40).into_bytes());
    }

    #[test]
    fn broken_streams_are_rejected() {
        assert!(zlib_open(&[0x78, 0x9C]).is_err());
        assert!(zlib_open(&hex("789cdeadbeef00000000")).is_err());
        assert!(inflate(&[0x07]).is_err());
    }
}
