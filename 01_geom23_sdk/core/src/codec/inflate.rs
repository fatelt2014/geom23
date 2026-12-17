// USD 符合性待核：未过契约 §21 三闸
//! 是什么：DEFLATE/zlib 解压：stored + fixed Huffman + dynamic Huffman 块。
//! 参数和返回：inflate_raw(&[u8], expected) -> Result<Vec<u8>, String>；inflate_zlib(&[u8], expected)。
//! 一般用法：FBX 二进制属性数组 encoding==1（zlib 包着的 deflate）时解压；expected 用于预分配。
//! 用在案例：geom23-demo-model-io 的 FBX 导入。

// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `sdk/` 收入 geom23-core。

// 规范：RFC 1951（deflate 位流）/ RFC 1950（zlib 头与尾）

/// 位读取器：DEFLATE 的位流是低位在前。
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit: 0 }
    }

    fn bits(&mut self, n: u32) -> Result<u32, String> {
        let mut value = 0u32;
        for shift in 0..n {
            if self.pos >= self.data.len() {
                return Err("deflate 位流提前结束".into());
            }
            value |= (((self.data[self.pos] >> self.bit) & 1) as u32) << shift;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(value)
    }

    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
}

/// canonical Huffman 表：len[sym] 是码长，解码按位累加。
struct Huffman {
    /// 每个长度的符号数（下标 1..=15）。
    count: [u16; 16],
    /// 按 (长度, 码字字典序) 排好的符号。
    symbols: Vec<u16>,
}

impl Huffman {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut count = [0u16; 16];
        for &len in lengths {
            if len > 15 {
                return Err("Huffman 码长超过 15".into());
            }
            if len > 0 {
                count[len as usize] += 1;
            }
        }
        // canonical 起始码：code = (code + count[len-1]) << 1。
        let mut next_code = [0u16; 16];
        let mut code = 0u16;
        for len in 1..=15 {
            code = (code + count[len - 1]) << 1;
            next_code[len] = code;
        }
        // 符号按 (长度升序, 符号升序) 连续存放；码字值只用于 decode 的 first 比较，
        // 不直接当数组下标（不完整树的码字会跳过空洞，直接索引会越界）。
        let mut symbols = Vec::with_capacity(lengths.len().max(1));
        for len in 1..=15usize {
            for (sym, &l) in lengths.iter().enumerate() {
                if l as usize == len {
                    symbols.push(sym as u16);
                }
            }
        }
        Ok(Self { count, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0u16;
        let mut first = 0u16;
        let mut index = 0usize;
        for len in 1..=15usize {
            code = (code << 1) | br.bits(1)? as u16;
            let count = self.count[len] as usize;
            if (code as usize) < first as usize + count {
                return self
                    .symbols
                    .get(index + (code as usize - first as usize))
                    .copied()
                    .ok_or_else(|| "Huffman 符号越界".into());
            }
            first = (first + self.count[len]) << 1;
            index += count;
        }
        Err("非法 Huffman 码".into())
    }
}

// RFC 1951 表：长度 257..285，距离 0..29。
const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
const CODE_LEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn fixed_tables() -> (Huffman, Huffman) {
    let mut lit = vec![0u8; 288];
    for (i, l) in lit.iter_mut().enumerate() {
        *l = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist = vec![5u8; 30];
    (Huffman::build(&lit).unwrap(), Huffman::build(&dist).unwrap())
}

fn dynamic_tables(br: &mut BitReader<'_>) -> Result<(Huffman, Huffman), String> {
    let hlit = br.bits(5)? as usize + 257;
    let hdist = br.bits(5)? as usize + 1;
    let hclen = br.bits(4)? as usize + 4;
    let mut cl = [0u8; 19];
    for &idx in CODE_LEN_ORDER.iter().take(hclen) {
        cl[idx] = br.bits(3)? as u8;
    }
    let cl_tree = Huffman::build(&cl)?;
    let mut lengths = Vec::with_capacity(hlit + hdist);
    while lengths.len() < hlit + hdist {
        let sym = cl_tree.decode(br)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths.last().ok_or("长度重复无前值")?;
                let n = br.bits(2)? as usize + 3;
                for _ in 0..n {
                    lengths.push(prev);
                }
            }
            17 => {
                let n = br.bits(3)? as usize + 3;
                lengths.resize(lengths.len() + n, 0);
            }
            18 => {
                let n = br.bits(7)? as usize + 11;
                lengths.resize(lengths.len() + n, 0);
            }
            _ => return Err("非法码长符号".into()),
        }
    }
    if lengths.len() != hlit + hdist {
        return Err("码长表溢出".into());
    }
    let lit = Huffman::build(&lengths[..hlit])?;
    let dist = Huffman::build(&lengths[hlit..])?;
    Ok((lit, dist))
}

/// 解压 raw deflate 流（`expected` 用于预分配，0 表示未知）。
pub fn inflate_raw(data: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    let mut br = BitReader::new(data);
    let mut out = Vec::with_capacity(expected);
    loop {
        let final_block = br.bits(1)? != 0;
        let kind = br.bits(2)?;
        match kind {
            0 => {
                br.align_byte();
                let len = br.bits(16)? as usize;
                let nlen = br.bits(16)? as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err("stored 块长度校验失败".into());
                }
                for _ in 0..len {
                    out.push(br.bits(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit, dist) = if kind == 1 {
                    fixed_tables()
                } else {
                    dynamic_tables(&mut br)?
                };
                loop {
                    let sym = lit.decode(&mut br)? as usize;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let li = sym - 257;
                        let len = LEN_BASE[li] as usize + br.bits(LEN_EXTRA[li] as u32)? as usize;
                        let dsym = dist.decode(&mut br)? as usize;
                        if dsym >= 30 {
                            return Err("非法距离符号".into());
                        }
                        let distance = DIST_BASE[dsym] as usize + br.bits(DIST_EXTRA[dsym] as u32)? as usize;
                        if distance > out.len() {
                            return Err("距离超出已解压数据".into());
                        }
                        for _ in 0..len {
                            let byte = out[out.len() - distance];
                            out.push(byte);
                        }
                    } else {
                        return Err("非法长度符号".into());
                    }
                }
            }
            _ => return Err("保留的 deflate 块类型".into()),
        }
        if final_block {
            break;
        }
    }
    Ok(out)
}

/// 解压 zlib 流：先读 2 字节头（RFC 1950），再解 raw deflate，末尾 4 字节是 Adler-32（不校验）。
pub fn inflate_zlib(data: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("zlib 流太短".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 || (cmf as u16 * 256 + flg as u16) % 31 != 0 {
        return Err("zlib 头不合法".into());
    }
    if flg & 0x20 != 0 {
        return Err("zlib 预设字典不支持".into());
    }
    let end = data.len() - 4;
    inflate_raw(&data[2..end], expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_block() {
        // zlib 头 0x78 0x01 + stored 块 "abc" + adler32(abc)。
        let mut data = vec![0x78, 0x01, 0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c'];
        data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        assert_eq!(inflate_zlib(&data, 3).unwrap(), b"abc");
    }

    #[test]
    fn rejects_bad_zlib_header() {
        assert!(inflate_zlib(&[0, 0, 0, 0, 0, 0], 0).is_err());
    }
}
