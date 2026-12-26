// 代码风格鸿蒙化
// USD 未涉及：贴图解码只产出像素，不读写 USD。
//! JPEG 解码（基线哈夫曼，`图像.md` §11 `codec`）：迁自 V2 `l0_geom23_core/core/src/codec/jpeg/decode.rs`。
//!
//! 支持范围（明确写出，超出即 `Unsupported`，不静默降级）：
//! - 基线顺序（SOF0 / SOF1，单扫描）、8 bit、1（灰度）或 3（YCbCr）分量；
//! - DQT 8 / 16 位量化表、DHT 标准表、DRI 复位间隔（`FF D0..D7`）；
//! - 渐进式 / 无损 / 算术编码如实报 `Unsupported`。
//!
//! 公式：IDCT `f(x,y) = (1/4)·Σ_uΣ_v C(u)C(v)F(u,v)·cos((2x+1)uπ/16)·cos((2y+1)vπ/16)`，
//! `C(0) = 1/√2`，其余 `C = 1`；YCbCr→RGB 取 JFIF 系数（1.402 / −0.344136 / −0.714136 / 1.772）。
//! 规范：ITU-T T.81（基线）。
//!
//! 用在：`geom23_io::gltf`（glTF 贴图是 JPG）、`PngCodec::decode`（JPG 文件头的统一入口）。

use geom23_contracts::base::Extent2D;

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;
use crate::transfer;

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// 解出来的 JPEG 像素：8 位 RGBA（sRGB 编码、未预乘）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JpegImage {
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
    /// 每像素 4 字节：R, G, B, A（255）。
    pub rgba: Vec<u8>,
}

/// 是否为 JPEG（SOI 魔数 `FF D8 FF`）。
#[must_use]
pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF
}

/// JPEG 内部错误：静态原因串（映射到 `ImageError::Unsupported`，口径写清楚）。
type Fail = &'static str;

#[derive(Clone)]
struct Huff {
    by_len: [Vec<(u16, u8)>; 17],
}

impl Huff {
    fn from_counts(counts: &[u8; 16], symbols: &[u8]) -> std::result::Result<Self, Fail> {
        let mut by_len: [Vec<(u16, u8)>; 17] = std::array::from_fn(|_| Vec::new());
        let mut code = 0u32;
        let mut si = 0usize;
        for len in 1..=16usize {
            for _ in 0..counts[len - 1] {
                let sym = *symbols.get(si).ok_or("jpeg: 哈夫曼符号不足")?;
                by_len[len].push((code as u16, sym));
                code += 1;
                si += 1;
            }
            code <<= 1;
        }
        Ok(Self { by_len })
    }

    fn decode(&self, br: &mut Entropy<'_>) -> std::result::Result<u8, Fail> {
        let mut code = 0u16;
        for len in 1..=16usize {
            code = (code << 1) | br.bit()? as u16;
            for &(c, sym) in &self.by_len[len] {
                if c == code {
                    return Ok(sym);
                }
            }
        }
        Err("jpeg: 哈夫曼码无匹配")
    }
}

/// 熵编码位流：位从高到低；字节 `FF 00` 还原为 `FF`。
struct Entropy<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u32,
    cnt: u8,
}

impl<'a> Entropy<'a> {
    fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            buf: 0,
            cnt: 0,
        }
    }

    fn bit(&mut self) -> std::result::Result<u32, Fail> {
        if self.cnt == 0 {
            let b = self.next_byte()?;
            self.buf = u32::from(b);
            self.cnt = 8;
        }
        self.cnt -= 1;
        Ok((self.buf >> self.cnt) & 1)
    }

    fn bits(&mut self, n: u8) -> std::result::Result<u32, Fail> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Ok(v)
    }

    fn next_byte(&mut self) -> std::result::Result<u8, Fail> {
        let b = *self.data.get(self.pos).ok_or("jpeg: 熵数据截断")?;
        self.pos += 1;
        if b == 0xFF {
            let n = *self.data.get(self.pos).ok_or("jpeg: 熵数据截断")?;
            if n == 0x00 {
                self.pos += 1;
                return Ok(0xFF);
            }
            // 标记（RST / EOI 等）：留给调用方处理，当前需要位却撞到标记视为截断。
            self.pos -= 1;
            return Err("jpeg: 熵段提前结束");
        }
        Ok(b)
    }

    /// 丢掉当前字节余下的位。
    fn align(&mut self) {
        self.cnt = 0;
        self.buf = 0;
    }

    /// 读下一个标记码（跳过填充的 `FF`）；没有返回 `None`。
    fn next_marker(&mut self) -> Option<u8> {
        while self.pos < self.data.len() {
            if self.data[self.pos] == 0xFF {
                let mut p = self.pos + 1;
                while p < self.data.len() && self.data[p] == 0xFF {
                    p += 1;
                }
                if p < self.data.len() {
                    let code = self.data[p];
                    self.pos = p + 1;
                    if code == 0x00 {
                        continue;
                    }
                    return Some(code);
                }
                return None;
            }
            self.pos += 1;
        }
        None
    }
}

#[derive(Clone, Copy)]
struct Comp {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
}

struct Plane {
    w: usize,
    h: usize,
    blocks_x: usize,
    pix: Vec<u8>,
}

struct Decoded {
    width: usize,
    height: usize,
    comps: Vec<(Comp, Plane)>,
}

fn receive_extend(br: &mut Entropy<'_>, s: u8) -> std::result::Result<i32, Fail> {
    if s == 0 {
        return Ok(0);
    }
    let v = br.bits(s)? as i32;
    let half = 1 << (s - 1);
    Ok(if v < half { v - ((1 << s) - 1) } else { v })
}

fn decode_block(
    br: &mut Entropy<'_>,
    dc: &Huff,
    ac: &Huff,
    qt: &[u16; 64],
    pred: &mut i32,
    zz: &mut [i16; 64],
) -> std::result::Result<(), Fail> {
    zz.fill(0);
    let s = dc.decode(br)?;
    let diff = receive_extend(br, s)?;
    *pred += diff;
    zz[0] = (*pred * i32::from(qt[0])) as i16;
    let mut k = 1usize;
    while k < 64 {
        let rs = ac.decode(br)?;
        let r = (rs >> 4) as usize;
        let s = rs & 0x0F;
        if s == 0 {
            if r == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += r;
        if k >= 64 {
            break;
        }
        let v = receive_extend(br, s)?;
        // ITU-T T.81：熵编码系数按 zigzag 顺序到达（第 k 步），反量化表也按 zigzag 顺序读入；
        // 必须放回自然顺序下标 `ZIGZAG[k]`，否则 IDCT 的 (u,v) 频率位置错位（画面发糊/错位）。
        zz[ZIGZAG[k]] = (v * i32::from(qt[k])) as i16;
        k += 1;
    }
    Ok(())
}

fn idct_block(zz: &[i16; 64], out: &mut [u8], stride: usize, cos: &[[f32; 8]; 8]) {
    let c = |u: usize| {
        if u == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        }
    };
    let mut tmp = [[0.0f32; 8]; 8];
    // 行（垂直频率 v 固定，沿水平频率 u 求和）。
    for v in 0..8 {
        for x in 0..8 {
            let mut s = 0.0f32;
            for u in 0..8 {
                let f = f32::from(zz[v * 8 + u]);
                if f != 0.0 {
                    s += c(u) * f * cos[u][x];
                }
            }
            tmp[v][x] = s;
        }
    }
    // 列（水平位置 x 固定，沿垂直频率 v 求和）。
    for y in 0..8 {
        for x in 0..8 {
            let mut s = 0.0f32;
            for v in 0..8 {
                let f = tmp[v][x];
                if f != 0.0 {
                    s += c(v) * f * cos[v][y];
                }
            }
            let val = (s * 0.25 + 128.0).round().clamp(0.0, 255.0) as u8;
            out[y * stride + x] = val;
        }
    }
}

/// 解析一个基线 JPEG 数据流并重建各分量平面（8×8 块 IDCT 已做完）。
fn parse_jpeg(data: &[u8]) -> std::result::Result<Decoded, Fail> {
    let mut qt: Vec<Option<[u16; 64]>> = vec![None; 4];
    let mut dc_tables: Vec<Option<Huff>> = vec![None; 4];
    let mut ac_tables: Vec<Option<Huff>> = vec![None; 4];
    let mut frame: Option<(usize, usize, Vec<Comp>)> = None;
    let mut restart_interval = 0usize;
    let mut pos = 2usize;

    while pos < data.len() {
        if data[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        let Some(&marker) = data.get(pos) else {
            break;
        };
        pos += 1;
        match marker {
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            0xD9 => break,
            _ => {}
        }
        if pos + 2 > data.len() {
            return Err("jpeg: 段长度越界");
        }
        let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if len < 2 || pos + len > data.len() {
            return Err("jpeg: 段长度非法");
        }
        let seg = &data[pos + 2..pos + len];
        pos += len;
        match marker {
            0xDB => {
                // DQT：可含多张表。
                let mut p = 0usize;
                while p < seg.len() {
                    let pq = seg[p] >> 4;
                    let tq = (seg[p] & 0x0F) as usize;
                    p += 1;
                    if tq >= 4 {
                        return Err("jpeg: 量化表编号越界");
                    }
                    let mut table = [0u16; 64];
                    for k in 0..64 {
                        if pq == 0 {
                            table[k] = u16::from(*seg.get(p + k).ok_or("jpeg: DQT 截断")?);
                        } else {
                            let hi = *seg.get(p + k * 2).ok_or("jpeg: DQT 截断")?;
                            let lo = *seg.get(p + k * 2 + 1).ok_or("jpeg: DQT 截断")?;
                            table[k] = u16::from_be_bytes([hi, lo]);
                        }
                    }
                    p += if pq == 0 { 64 } else { 128 };
                    qt[tq] = Some(table);
                }
            }
            0xC0 | 0xC1 => {
                if seg.len() < 6 {
                    return Err("jpeg: SOF 太短");
                }
                if seg[0] != 8 {
                    return Err("jpeg: 只支持 8 bit 精度");
                }
                let h = u16::from_be_bytes([seg[1], seg[2]]) as usize;
                let w = u16::from_be_bytes([seg[3], seg[4]]) as usize;
                let n = seg[5] as usize;
                if w == 0 || h == 0 || !(n == 1 || n == 3) {
                    return Err("jpeg: 只支持 1 / 3 分量且尺寸非 0");
                }
                if seg.len() < 6 + n * 3 {
                    return Err("jpeg: SOF 截断");
                }
                let mut comps = Vec::with_capacity(n);
                for i in 0..n {
                    let b = &seg[6 + i * 3..9 + i * 3];
                    let hv = b[1];
                    let tq = b[2] as usize;
                    if tq >= 4 || hv == 0 {
                        return Err("jpeg: 分量参数非法");
                    }
                    comps.push(Comp {
                        id: b[0],
                        h: (hv >> 4).max(1) as usize,
                        v: (hv & 0x0F).max(1) as usize,
                        tq,
                    });
                }
                frame = Some((w, h, comps));
            }
            0xC2 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err("jpeg: 渐进式 / 无损 / 算术编码不支持");
            }
            0xC4 => {
                let mut p = 0usize;
                while p < seg.len() {
                    let tc = seg[p] >> 4;
                    let th = (seg[p] & 0x0F) as usize;
                    p += 1;
                    if th >= 4 || p + 16 > seg.len() {
                        return Err("jpeg: DHT 截断");
                    }
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&seg[p..p + 16]);
                    p += 16;
                    let total: usize = counts.iter().map(|&c| usize::from(c)).sum();
                    if p + total > seg.len() {
                        return Err("jpeg: DHT 符号截断");
                    }
                    let huff = Huff::from_counts(&counts, &seg[p..p + total])?;
                    p += total;
                    if tc == 0 {
                        dc_tables[th] = Some(huff);
                    } else {
                        ac_tables[th] = Some(huff);
                    }
                }
            }
            0xDD => {
                if seg.len() >= 2 {
                    restart_interval = u16::from_be_bytes([seg[0], seg[1]]) as usize;
                }
            }
            0xDA => {
                let (width, height, comps) = frame.clone().ok_or("jpeg: SOS 早于 SOF")?;
                if seg.is_empty() {
                    return Err("jpeg: SOS 太短");
                }
                let ns = seg[0] as usize;
                if ns != comps.len() || seg.len() < 1 + ns * 2 + 3 {
                    return Err("jpeg: 扫描分量数与帧不一致");
                }
                let mut scan: Vec<(usize, usize, usize)> = Vec::with_capacity(ns);
                for i in 0..ns {
                    let cs = seg[1 + i * 2];
                    let td = (seg[2 + i * 2] >> 4) as usize;
                    let ta = (seg[2 + i * 2] & 0x0F) as usize;
                    let ci = comps
                        .iter()
                        .position(|c| c.id == cs)
                        .ok_or("jpeg: 扫描分量 id 未定义")?;
                    if td >= 4 || ta >= 4 {
                        return Err("jpeg: 哈夫曼表编号越界");
                    }
                    scan.push((ci, td, ta));
                }
                let tail = &seg[1 + ns * 2..];
                if tail[0] != 0 || tail[1] != 63 || tail[2] != 0 {
                    return Err("jpeg: 仅支持基线顺序扫描（Ss=0/Se=63/Ah=Al=0）");
                }
                let mut br = Entropy::new(data, pos);
                let max_h = comps.iter().map(|c| c.h).max().unwrap_or(1);
                let max_v = comps.iter().map(|c| c.v).max().unwrap_or(1);
                let mcus_x = width.div_ceil(8 * max_h);
                let mcus_y = height.div_ceil(8 * max_v);
                let mut blocks: Vec<Vec<i16>> = Vec::with_capacity(comps.len());
                let mut planes: Vec<Plane> = Vec::with_capacity(comps.len());
                for c in &comps {
                    let bx = mcus_x * c.h;
                    let by = mcus_y * c.v;
                    let pw = (width * c.h).div_ceil(max_h).max(1);
                    let ph = (height * c.v).div_ceil(max_v).max(1);
                    blocks.push(vec![0i16; bx * by * 64]);
                    planes.push(Plane {
                        w: pw,
                        h: ph,
                        blocks_x: bx,
                        pix: vec![0u8; bx * 8 * by * 8],
                    });
                }
                let mut preds = vec![0i32; comps.len()];
                let mut mcu_index = 0usize;
                let mut rst_seq = 0u8;
                for my in 0..mcus_y {
                    for mx in 0..mcus_x {
                        if restart_interval > 0
                            && mcu_index > 0
                            && mcu_index % restart_interval == 0
                        {
                            br.align();
                            match br.next_marker() {
                                Some(code) if (0xD0..=0xD7).contains(&code) => {
                                    if code != 0xD0 + (rst_seq & 7) {
                                        return Err("jpeg: 复位标记序号错");
                                    }
                                    rst_seq = rst_seq.wrapping_add(1);
                                }
                                _ => return Err("jpeg: 缺复位标记"),
                            }
                            preds.fill(0);
                        }
                        for &(ci, td, ta) in &scan {
                            let c = comps[ci];
                            let dc = dc_tables[td].as_ref().ok_or("jpeg: 缺 DC 哈夫曼表")?;
                            let ac = ac_tables[ta].as_ref().ok_or("jpeg: 缺 AC 哈夫曼表")?;
                            let q = qt[c.tq].ok_or("jpeg: 缺量化表")?;
                            for by in 0..c.v {
                                for bx in 0..c.h {
                                    let bx_i = mx * c.h + bx;
                                    let by_i = my * c.v + by;
                                    let idx = (by_i * planes[ci].blocks_x + bx_i) * 64;
                                    let mut zz = [0i16; 64];
                                    decode_block(&mut br, dc, ac, &q, &mut preds[ci], &mut zz)?;
                                    blocks[ci][idx..idx + 64].copy_from_slice(&zz);
                                }
                            }
                        }
                        mcu_index += 1;
                    }
                }
                // 反量化已在 decode_block 完成；逐块 IDCT 写进平面。
                let mut cos = [[0.0f32; 8]; 8];
                for u in 0..8 {
                    for x in 0..8 {
                        cos[u][x] =
                            (((2 * x + 1) as f32) * u as f32 * std::f32::consts::PI / 16.0).cos();
                    }
                }
                for (ci, c) in comps.iter().enumerate() {
                    let bx_n = planes[ci].blocks_x;
                    let stride = bx_n * 8;
                    for by in 0..(mcus_y * c.v) {
                        for bx in 0..bx_n {
                            let start = (by * bx_n + bx) * 64;
                            let mut zz = [0i16; 64];
                            zz.copy_from_slice(&blocks[ci][start..start + 64]);
                            idct_block(
                                &zz,
                                &mut planes[ci].pix[by * 8 * stride + bx * 8..],
                                stride,
                                &cos,
                            );
                        }
                    }
                }
                let comps_out = comps.iter().zip(planes).map(|(c, p)| (*c, p)).collect();
                return Ok(Decoded {
                    width,
                    height,
                    comps: comps_out,
                });
            }
            _ => {} // APPn / COM / DRI 以外跳过
        }
    }
    Err("jpeg: 没有扫描数据")
}

/// 从平面按分量自身像素坐标取一个亮度/色度（最近邻）。
fn sample_plane(p: &Plane, x: usize, y: usize) -> f32 {
    let stride = p.blocks_x * 8;
    let ix = x.min(p.w.saturating_sub(1)).min(stride - 1);
    let iy = y.min(p.h.saturating_sub(1));
    f32::from(p.pix[iy * stride + ix])
}

/// 把整幅图坐标 (x, y) 映射到分量平面坐标。
fn comp_at(p: &Plane, x: usize, y: usize, width: usize, height: usize) -> f32 {
    let px = (x * p.w / width.max(1)).min(p.w.saturating_sub(1));
    let py = (y * p.h / height.max(1)).min(p.h.saturating_sub(1));
    sample_plane(p, px, py)
}

/// 解码基线 JPEG：返回 RGBA8（sRGB，未预乘）。
pub fn decode_jpeg(bytes: &[u8]) -> Result<JpegImage> {
    if !is_jpeg(bytes) {
        return Err(ImageError::Unsupported("jpeg: 不是 JPEG（SOI 魔数不符）"));
    }
    let d = parse_jpeg(bytes).map_err(ImageError::Unsupported)?;
    let mut out = vec![0u8; d.width * d.height * 4];
    let (w, h) = (d.width, d.height);
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            if d.comps.len() == 1 {
                let g = comp_at(&d.comps[0].1, x, y, w, h).clamp(0.0, 255.0) as u8;
                out[o..o + 4].copy_from_slice(&[g, g, g, 255]);
            } else {
                let yv = comp_at(&d.comps[0].1, x, y, w, h);
                let cbv = comp_at(&d.comps[1].1, x, y, w, h);
                let crv = comp_at(&d.comps[2].1, x, y, w, h);
                let r = (yv + 1.402 * (crv - 128.0)).clamp(0.0, 255.0) as u8;
                let g = (yv - 0.344136 * (cbv - 128.0) - 0.714136 * (crv - 128.0)).clamp(0.0, 255.0)
                    as u8;
                let b = (yv + 1.772 * (cbv - 128.0)).clamp(0.0, 255.0) as u8;
                out[o..o + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    Ok(JpegImage {
        width: d.width as u32,
        height: d.height as u32,
        rgba: out,
    })
}

/// JPEG 解出的 sRGB RGBA8 → 线性、非预乘 `ImageBuffer`（颜色贴图口径）。
pub fn jpeg_to_buffer_linear(image: &JpegImage) -> Result<ImageBuffer> {
    let desc = crate::buffer::ImageDesc::new(
        Extent2D {
            width: image.width,
            height: image.height,
        },
        ChannelLayout::Rgba,
        BitDepth::U8,
    );
    let data: Vec<f32> = image
        .rgba
        .iter()
        .map(|&sample| transfer::srgb_to_linear(f32::from(sample) / 255.0))
        .collect();
    ImageBuffer::from_pixels(desc, data)
}

/// JPEG 解出的 RGBA8 → raw、非预乘 `ImageBuffer`（数据贴图口径，不做 sRGB 解码）。
pub fn jpeg_to_buffer_raw(image: &JpegImage) -> Result<ImageBuffer> {
    let desc = crate::buffer::ImageDesc::new(
        Extent2D {
            width: image.width,
            height: image.height,
        },
        ChannelLayout::Rgba,
        BitDepth::U8,
    );
    let data: Vec<f32> = image
        .rgba
        .iter()
        .map(|&sample| f32::from(sample) / 255.0)
        .collect();
    ImageBuffer::from_pixels(desc, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 最小的 1×1 基线 JPEG（灰度），只含 SOI / APP0 之外的必要段：DQT + SOF0 + DHT + SOS + EOI。
    /// 手工拼出来验证「解析 → 熵解码 → IDCT」整条链在 1 个 8×8 块上跑通。
    fn tiny_gray_jpeg() -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        // DQT：表 0，8 位，64 个 1。
        out.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
        out.extend_from_slice(&[1u8; 64]);
        // SOF0：8 bit，8×8，1 分量，采样 1×1，量化表 0。
        out.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        // DHT（DC 表 0：符号 0 的码长 1）与 AC 表（符号 0x00 = EOB，码长 1）。
        out.extend_from_slice(&[
            0xFF, 0xC4, 0x00, 0x14, 0x00, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00,
        ]);
        out.extend_from_slice(&[
            0xFF, 0xC4, 0x00, 0x14, 0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00,
        ]);
        // SOS：1 分量，DC/AC 表 0。
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 1, 0x00, 0, 63, 0]);
        // 熵数据：DC 差分 0（码 0）+ AC EOB（码 0）→ 位 `00` 补 1 到整字节 → 0b00100000 = 0x20。
        out.push(0x20);
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    #[test]
    fn decodes_a_minimal_baseline_gray_jpeg_to_neutral_gray() {
        let bytes = tiny_gray_jpeg();
        assert!(is_jpeg(&bytes));
        let image = decode_jpeg(&bytes).expect("最小基线 JPEG 应能解出");
        assert_eq!((image.width, image.height), (8, 8));
        assert_eq!(image.rgba.len(), 8 * 8 * 4);
        // 全 DC=0 的块 IDCT 后是 128 的平坦灰。
        assert_eq!(&image.rgba[0..4], &[128, 128, 128, 255]);
    }

    #[test]
    fn rejects_non_jpeg_input() {
        assert!(!is_jpeg(b"\x89PNG\r\n\x1a\n"));
        assert!(decode_jpeg(b"\x89PNG\r\n\x1a\n").is_err());
    }
}
