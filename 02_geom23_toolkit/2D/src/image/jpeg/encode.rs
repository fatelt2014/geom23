// USD 符合性待核：未过契约 §21 三闸
//! 是什么：JPEG 编码（ITU-T T.81 基线）：RGB → YCbCr（4:4:4）→ 8×8 FDCT → 量化 → 哈夫曼编码。
//! 参数和返回：`JpegEncodeOptions { quality }`；`encode(&Image) -> Vec<u8>`；`encode_with(&Image, options)`；
//!   `quality_tables(quality) -> ([u16; 64], [u16; 64])`（按自然顺序返回亮度/色度量化表）；
//!   `fdct_8x8(&mut [f32; 64])`；`quantize(&[f32; 64], &[u16; 64]) -> [i32; 64]`。
//! 一般用法：`image::encode(&img, ImageFormat::Jpeg)` 或 `jpeg::encode::encode(&img)`；质量只映射到量化表，
//!   采样因子恒 1×1（4:4:4），输出为基线 SOF0 + 标准哈夫曼表 + 单扫描，丢弃 alpha。
//! 用在案例：暂无（由 `geom23-2d::image::encode` 统一分发；toolkit 导出 jpg 贴图）。
//!
//! 公式：FDCT：F(u,v) = (1/4)·C(u)C(v)·Σ_xΣ_y f(x,y)·cos((2x+1)uπ/16)·cos((2y+1)vπ/16)，C(0)=1/√2，其余 C=1；
//!   像素先减 128 做电平移位。反变换见 `decode.rs`（同一对公式）。
//! 规范：ITU-T T.81 附录 K（量化表与哈夫曼表）；JFIF APP0 头；`FF` 字节后插 `00` 做字节填充。

use super::super::Image;
use std::sync::OnceLock;

/// 编码选项：只影响量化表（1..=100，默认 85）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JpegEncodeOptions {
    /// 质量 1..=100；>100 按 100，0 按 1。
    pub quality: u8,
}

impl Default for JpegEncodeOptions {
    fn default() -> Self {
        Self { quality: 85 }
    }
}

/// 之字形（zig zag）索引：`ZIGZAG[k]` 是第 k 个 zigzag 系数在自然（行优先）8×8 块中的下标。
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34,
    27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44,
    51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// 标准亮度量化表（自然顺序，质量 50 基准）。
const LUMA_BASE: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69,
    56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81,
    104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// 标准色度量化表（自然顺序，质量 50 基准）。
const CHROMA_BASE: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99,
    99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

// 附录 K 哈夫曼表：BITS（1..16 位码字个数）与 HUFFVAL（符号表）。
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHROMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
const AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
    0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52,
    0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25,
    0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45,
    0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
    0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
    0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
    0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3,
    0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8,
    0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];
const AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
    0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33,
    0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18,
    0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44,
    0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63,
    0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
    0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
    0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
    0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7,
    0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// 按质量缩放一张基准量化表（libjpeg 的线性映射：q<50 → 5000/q，否则 200−2q；结果夹在 1..=255）。
fn scale_table(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let q = quality.clamp(1, 100) as u32;
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [0u16; 64];
    for i in 0..64 {
        let v = (base[i] as u32 * scale + 50) / 100;
        out[i] = v.clamp(1, 255) as u16;
    }
    out
}

/// 质量 →（亮度表, 色度表），均为自然顺序。
pub fn quality_tables(quality: u8) -> ([u16; 64], [u16; 64]) {
    (
        scale_table(&LUMA_BASE, quality),
        scale_table(&CHROMA_BASE, quality),
    )
}

fn cos_table() -> &'static [[f32; 8]; 8] {
    static T: OnceLock<[[f32; 8]; 8]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [[0.0f32; 8]; 8];
        for (u, row) in t.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let a = (2.0 * x as f32 + 1.0) * u as f32 * std::f32::consts::PI / 16.0;
                *cell = a.cos();
            }
        }
        t
    })
}

/// 8×8 正向 DCT（自然顺序输入输出；输入应已做 −128 电平移位）。
pub fn fdct_8x8(block: &mut [f32; 64]) {
    let c = cos_table();
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let mut tmp = [0.0f32; 64];
    // 沿 x 求和（行内）：tmp[y][u] = C(u) · Σ_x f(y,x) cos((2x+1)uπ/16)
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0f32;
            for x in 0..8 {
                s += block[y * 8 + x] * c[u][x];
            }
            tmp[y * 8 + u] = s * if u == 0 { inv_sqrt2 } else { 1.0 };
        }
    }
    // 沿 y 求和（列间）：F(v,u) = 1/4 · C(v) · Σ_y tmp[y][u] cos((2y+1)vπ/16)
    for v in 0..8 {
        let cv = if v == 0 { inv_sqrt2 } else { 1.0 };
        for u in 0..8 {
            let mut s = 0.0f32;
            for y in 0..8 {
                s += tmp[y * 8 + u] * c[v][y];
            }
            block[v * 8 + u] = s * 0.25 * cv;
        }
    }
}

/// 量化：自然顺序 DCT 系数除以自然顺序量化表，四舍五入为整数。
pub fn quantize(block: &[f32; 64], qt: &[u16; 64]) -> [i32; 64] {
    let mut out = [0i32; 64];
    for i in 0..64 {
        out[i] = (block[i] / qt[i].max(1) as f32).round() as i32;
    }
    out
}

/// 哈夫曼编码表：符号 →（码字, 码长）。
struct EncTable {
    codes: [u16; 256],
    sizes: [u8; 256],
}

impl EncTable {
    fn new(bits: &[u8; 16], vals: &[u8]) -> Self {
        let mut codes = [0u16; 256];
        let mut sizes = [0u8; 256];
        let mut code = 0u32;
        let mut k = 0usize;
        for (i, &n) in bits.iter().enumerate() {
            let len = (i + 1) as u8;
            for _ in 0..n {
                if let Some(&sym) = vals.get(k) {
                    codes[sym as usize] = code as u16;
                    sizes[sym as usize] = len;
                }
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        Self { codes, sizes }
    }
}

/// 熵编码位写入器：高位先行；每写满一字节，若为 `FF` 紧跟补 `00`。
struct BitWriter {
    out: Vec<u8>,
    buf: u32,
    cnt: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            buf: 0,
            cnt: 0,
        }
    }

    fn put(&mut self, value: u32, nbits: u8) {
        if nbits == 0 {
            return;
        }
        self.buf = (self.buf << nbits) | (value & ((1u32 << nbits) - 1));
        self.cnt += nbits;
        while self.cnt >= 8 {
            self.cnt -= 8;
            let byte = ((self.buf >> self.cnt) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.cnt > 0 {
            let pad = 8 - self.cnt;
            self.put((1u32 << pad) - 1, pad);
        }
        self.out
    }
}

/// 一个整数值的「幅值类别 + 附加位」：正数原样；负数按 `v + 2^cat − 1` 编码。
fn magnitude(v: i32) -> (u8, u32) {
    if v == 0 {
        return (0, 0);
    }
    let a = v.unsigned_abs();
    let cat = (32 - a.leading_zeros()) as u8;
    let bits = if v > 0 {
        v as u32
    } else {
        (v + (1 << cat) - 1) as u32
    };
    (cat, bits)
}

fn write_dht(out: &mut Vec<u8>, class: u8, id: u8, bits: &[u8; 16], vals: &[u8]) {
    let len = 2 + 1 + 16 + vals.len();
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.push((class << 4) | (id & 0x0F));
    out.extend_from_slice(bits);
    out.extend_from_slice(vals);
}

fn write_dqt(out: &mut Vec<u8>, id: u8, qt: &[u16; 64]) {
    out.extend_from_slice(&[0xFF, 0xDB]);
    out.extend_from_slice(&(67u16).to_be_bytes());
    out.push(id & 0x0F); // Pq=0（8 bit）, Tq=id
    // DQT 里的 64 个值按 zigzag 顺序排列。
    for &zi in &ZIGZAG {
        out.push(qt[zi].min(255) as u8);
    }
}

/// 对一个 8×8 块（自然顺序、已做电平移位）做 FDCT + 量化，返回 zigzag 顺序的量化系数。
fn transform_block(block: &mut [f32; 64], qt: &[u16; 64], zz: &mut [i32; 64]) {
    fdct_8x8(block);
    let q = quantize(block, qt);
    for k in 0..64 {
        zz[k] = q[ZIGZAG[k]];
    }
}

fn huffman_block(
    bw: &mut BitWriter,
    zz: &[i32; 64],
    dc_prev: &mut i32,
    dc: &EncTable,
    ac: &EncTable,
) {
    // DC：差分编码。
    let diff = zz[0] - *dc_prev;
    *dc_prev = zz[0];
    let (cat, bits) = magnitude(diff);
    bw.put(dc.codes[cat as usize] as u32, dc.sizes[cat as usize]);
    bw.put(bits, cat);
    // AC：行程 + 幅值类别；末尾 EOB（0x00），连续 16 个零用 ZRL（0xF0）。
    let mut run = 0usize;
    for k in 1..64 {
        let v = zz[k];
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            bw.put(ac.codes[0xF0] as u32, ac.sizes[0xF0]);
            run -= 16;
        }
        let (cat, bits) = magnitude(v);
        let sym = ((run as u8) << 4) | cat;
        bw.put(ac.codes[sym as usize] as u32, ac.sizes[sym as usize]);
        bw.put(bits, cat);
        run = 0;
    }
    if run > 0 {
        bw.put(ac.codes[0x00] as u32, ac.sizes[0x00]);
    }
}

/// 用默认质量（85）把 `Image` 编成基线 JPEG。
pub fn encode(img: &Image) -> Vec<u8> {
    encode_with(img, JpegEncodeOptions::default())
}

/// 把 `Image` 编成基线 JPEG（4:4:4、SOF0、标准哈夫曼）。alpha 丢弃；尺寸为 0 时退化为 1×1。
pub fn encode_with(img: &Image, opts: JpegEncodeOptions) -> Vec<u8> {
    let w = img.width.max(1);
    let h = img.height.max(1);
    let (qt_luma, qt_chroma) = quality_tables(opts.quality);

    // 1) RGB → 满量程 YCbCr（JFIF 系数）。
    let mut y = vec![0.0f32; w * h];
    let mut cb = vec![0.0f32; w * h];
    let mut cr = vec![0.0f32; w * h];
    for row in 0..h {
        for col in 0..w {
            let i = (row * w + col) * 4;
            let (r, g, b) = if i + 2 < img.rgba.len() {
                (
                    img.rgba[i] as f32,
                    img.rgba[i + 1] as f32,
                    img.rgba[i + 2] as f32,
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            let p = row * w + col;
            y[p] = 0.299 * r + 0.587 * g + 0.114 * b;
            cb[p] = -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0;
            cr[p] = 0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0;
        }
    }

    // 2) 头部：SOI / APP0(JFIF) / DQT ×2 / SOF0 / DHT ×4 / SOS。
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&[0xFF, 0xD8]);
    // APP0 JFIF
    out.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
    out.extend_from_slice(b"JFIF\0");
    out.extend_from_slice(&[0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00]);
    write_dqt(&mut out, 0, &qt_luma);
    write_dqt(&mut out, 1, &qt_chroma);
    // SOF0：8 bit，3 分量，1×1 采样。
    out.extend_from_slice(&[0xFF, 0xC0]);
    out.extend_from_slice(&(17u16).to_be_bytes());
    out.push(8);
    out.extend_from_slice(&(h as u16).to_be_bytes());
    out.extend_from_slice(&(w as u16).to_be_bytes());
    out.push(3);
    out.extend_from_slice(&[1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    write_dht(&mut out, 0, 0, &DC_LUMA_BITS, &DC_LUMA_VALS);
    write_dht(&mut out, 1, 0, &AC_LUMA_BITS, &AC_LUMA_VALS);
    write_dht(&mut out, 0, 1, &DC_CHROMA_BITS, &DC_CHROMA_VALS);
    write_dht(&mut out, 1, 1, &AC_CHROMA_BITS, &AC_CHROMA_VALS);
    // SOS：3 分量，单扫描，Ss=0 Se=63 Ah/Al=0。
    out.extend_from_slice(&[0xFF, 0xDA]);
    out.extend_from_slice(&(12u16).to_be_bytes());
    out.push(3);
    out.extend_from_slice(&[1, 0x00, 2, 0x11, 3, 0x11]);
    out.extend_from_slice(&[0x00, 63, 0x00]);

    let dc_luma = EncTable::new(&DC_LUMA_BITS, &DC_LUMA_VALS);
    let ac_luma = EncTable::new(&AC_LUMA_BITS, &AC_LUMA_VALS);
    let dc_chroma = EncTable::new(&DC_CHROMA_BITS, &DC_CHROMA_VALS);
    let ac_chroma = EncTable::new(&AC_CHROMA_BITS, &AC_CHROMA_VALS);

    // 3) 逐块编码（MCU 顺序：Y、Cb、Cr 同位置 8×8，4:4:4）。
    let bx_count = w.div_ceil(8);
    let by_count = h.div_ceil(8);
    let mut bw = BitWriter::new();
    let mut prev_y = 0i32;
    let mut prev_cb = 0i32;
    let mut prev_cr = 0i32;
    let mut zz = [0i32; 64];
    for by in 0..by_count {
        for bx in 0..bx_count {
            // 每个分量取同一位置的 8×8 块；越界按边缘像素复制。
            for (plane, qt, dc_t, ac_t, prev) in [
                (&y, &qt_luma, &dc_luma, &ac_luma, &mut prev_y),
                (&cb, &qt_chroma, &dc_chroma, &ac_chroma, &mut prev_cb),
                (&cr, &qt_chroma, &dc_chroma, &ac_chroma, &mut prev_cr),
            ] {
                let mut block = [0.0f32; 64];
                for row in 0..8 {
                    let sy = (by * 8 + row).min(h - 1);
                    for col in 0..8 {
                        let sx = (bx * 8 + col).min(w - 1);
                        block[row * 8 + col] = plane[sy * w + sx] - 128.0;
                    }
                }
                transform_block(&mut block, qt, &mut zz);
                huffman_block(&mut bw, &zz, prev, dc_t, ac_t);
            }
        }
    }
    out.extend_from_slice(&bw.finish());
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient_rgb(w: usize, h: usize) -> Image {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let r = (x * 255 / w.max(1)) as u8;
                let g = (y * 255 / h.max(1)) as u8;
                let b = ((x + y) * 255 / (w + h).max(1)) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Image {
            width: w,
            height: h,
            rgba,
        }
    }

    #[test]
    fn encode_decode_roundtrip_approx() {
        let img = gradient_rgb(37, 29);
        let bytes = encode(&img);
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);
        let dec = super::super::decode::decode(&bytes).expect("解码自己编的 JPEG");
        assert_eq!((dec.width, dec.height), (37, 29));
        // 平滑渐变在高/中质量下误差应较小（平均绝对误差 < 12）。
        let mut err = 0u64;
        for (a, b) in img.rgba.chunks_exact(4).zip(dec.rgba.chunks_exact(4)) {
            for c in 0..3 {
                err += (a[c] as i32 - b[c] as i32).unsigned_abs() as u64;
            }
        }
        let mae = err as f64 / (37.0 * 29.0 * 3.0);
        assert!(mae < 12.0, "JPEG 往返平均误差过大：{mae}");
    }

    #[test]
    fn quality_changes_quant_table_size_only() {
        let (l50, c50) = quality_tables(50);
        assert_eq!(l50, LUMA_BASE);
        assert_eq!(c50, CHROMA_BASE);
        let (l10, _) = quality_tables(10);
        let (l95, _) = quality_tables(95);
        assert!(l10[0] > l50[0] && l50[0] > l95[0]);
        assert!(quality_tables(0).0.iter().all(|&v| v >= 1));
        assert!(quality_tables(200).0.iter().all(|&v| v <= 255));
    }

    #[test]
    fn fdct_dc_of_constant_block() {
        // 全 1 块：唯一非零是 DC = 8（(1/4)·(1/√2)·(1/√2)·64·1 = 8）。
        let mut block = [1.0f32; 64];
        fdct_8x8(&mut block);
        assert!((block[0] - 8.0).abs() < 1e-3, "DC={}", block[0]);
        for (i, &v) in block.iter().enumerate().skip(1) {
            assert!(v.abs() < 1e-3, "AC[{i}]={v}");
        }
    }
}
