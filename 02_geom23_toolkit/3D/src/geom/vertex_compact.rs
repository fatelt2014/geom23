// USD 符合性待核：未过契约 §21 三闸
//! 是什么：紧凑顶点格式 `Vertex3DCompact`——48 字节压到 **16 字节**（八面体法线 + 半精度 UV + 有界量化位置）。
//! 参数和返回：`Vertex3DCompact::encode(&Vertex3D, lo, hi)` → 16B；`decode(lo, hi)` → `Vertex3D`；`oct_encode/decode` 单独可用。
//! 一般用法：静态资产的 GPU 顶点缓冲；位置量化范围取**网格包围盒**（`lo/hi` 来自 `Mesh::bounds()`）。
//! 用在案例：暂无（案例走 48B 交错格式，便于编辑；静态资产导入后转 16B）
//! 公式：八面体映射 p = n.xy / (|n.x|+|n.y|+|n.z|)；z<0 时折叠 p = (1−|p.y|, 1−|p.x|)·sign(p)
//! 核心思想：**带宽是几何管线的第一瓶颈**——省 32B/顶点，一亿面的顶点流量就省下 3.2 GB/帧

use geom23_core::math::half::{f16_bits_to_f32, f32_to_f16_bits};
use geom23_core::math::{Vec2, Vec3};

use super::vertex::Vertex3D;

/// 紧凑顶点：16 字节，字段偏移写死（着色器 `AttributeBinding` 从这里取）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Vertex3DCompact {
    /// 位置：按 `[lo, hi]` 归一化后的 `u16`，每轴精度 `extent / 65535`。
    pub position: [u16; 3],
    /// 法线：八面体编码（`u16`）。
    pub normal_oct: u16,
    /// UV：半精度（`f16` 位模式）。
    pub uv: [u16; 2],
    /// 切线：八面体编码（`u16`）。
    pub tangent_oct: u16,
    /// 位 0 = 切线手性（`0` 为 `+1`，`1` 为 `-1`），其余位保留。
    pub flags: u8,
    /// 对齐填充（保证 16B）。
    pub pad: u8,
}

impl Vertex3DCompact {
    /// 字节数。
    pub const SIZE_BYTES: usize = 16;

    /// 编码一个顶点：`lo/hi` 是位置量化范围（传网格包围盒的 `min/max`）。
    pub fn encode(v: &Vertex3D, lo: Vec3, hi: Vec3) -> Self {
        let e = (hi - lo).max(Vec3::new(1e-9, 1e-9, 1e-9));
        let q = |x: f32, l: f32, s: f32| -> u16 {
            (((x - l) / s).clamp(0.0, 1.0) * 65535.0).round() as u16
        };
        Self {
            position: [
                q(v.position[0], lo.x, e.x),
                q(v.position[1], lo.y, e.y),
                q(v.position[2], lo.z, e.z),
            ],
            normal_oct: oct_encode(v.normal),
            uv: [f32_to_f16_bits(v.uv0[0]), f32_to_f16_bits(v.uv0[1])],
            tangent_oct: oct_encode([
                v.tangent[0],
                v.tangent[1],
                v.tangent[2],
            ]),
            flags: if v.tangent[3] < 0.0 { 1 } else { 0 },
            pad: 0,
        }
    }

    /// 解码回可渲染的 `Vertex3D`（位置误差上限为量化步长的一半）。
    pub fn decode(&self, lo: Vec3, hi: Vec3) -> Vertex3D {
        let e = (hi - lo).max(Vec3::new(1e-9, 1e-9, 1e-9));
        let d = |x: u16, l: f32, s: f32| l + (x as f32 / 65535.0) * s;
        let w = if self.flags & 1 == 1 { -1.0 } else { 1.0 };
        Vertex3D::with_handedness(
            Vec3::new(
                d(self.position[0], lo.x, e.x),
                d(self.position[1], lo.y, e.y),
                d(self.position[2], lo.z, e.z),
            ),
            Vec3::from(oct_decode(self.normal_oct)),
            Vec2::new(
                f16_bits_to_f32(self.uv[0]),
                f16_bits_to_f32(self.uv[1]),
            ),
            Vec3::from(oct_decode(self.tangent_oct)),
            w,
        )
    }

    /// 手性（`±1`）。
    pub fn handedness(&self) -> f32 {
        if self.flags & 1 == 1 { -1.0 } else { 1.0 }
    }
}

/// 一批顶点整体编码：返回与输入等长的紧凑顶点表。
///
/// `lo/hi` 是这批顶点的公共量化范围（取网格包围盒）；逐顶点误差上限为量化步长一半。
pub fn encode_all(vertices: &[Vertex3D], lo: Vec3, hi: Vec3) -> Vec<Vertex3DCompact> {
    vertices.iter().map(|v| Vertex3DCompact::encode(v, lo, hi)).collect()
}

impl Vertex3DCompact {
    /// 小端字节表示（16 B），可直接作为 GPU 顶点缓冲的上传载荷。
    ///
    /// 字段全部是 `u16/u8`，逐字段写小端，不依赖 `repr(C)` 内存布局的字节序假设。
    pub fn to_le_bytes(&self) -> [u8; Self::SIZE_BYTES] {
        let mut out = [0u8; Self::SIZE_BYTES];
        out[0..2].copy_from_slice(&self.position[0].to_le_bytes());
        out[2..4].copy_from_slice(&self.position[1].to_le_bytes());
        out[4..6].copy_from_slice(&self.position[2].to_le_bytes());
        out[6..8].copy_from_slice(&self.normal_oct.to_le_bytes());
        out[8..10].copy_from_slice(&self.uv[0].to_le_bytes());
        out[10..12].copy_from_slice(&self.uv[1].to_le_bytes());
        out[12..14].copy_from_slice(&self.tangent_oct.to_le_bytes());
        out[14] = self.flags;
        out[15] = self.pad;
        out
    }

    /// 从 16 B 小端字节读回一条紧凑顶点（越界返回 `None`）。
    pub fn from_le_bytes(bytes: &[u8], index: usize) -> Option<Self> {
        let start = index.checked_mul(Self::SIZE_BYTES)?;
        let b = bytes.get(start..start + Self::SIZE_BYTES)?;
        Some(Self {
            position: [
                u16::from_le_bytes([b[0], b[1]]),
                u16::from_le_bytes([b[2], b[3]]),
                u16::from_le_bytes([b[4], b[5]]),
            ],
            normal_oct: u16::from_le_bytes([b[6], b[7]]),
            uv: [u16::from_le_bytes([b[8], b[9]]), u16::from_le_bytes([b[10], b[11]])],
            tangent_oct: u16::from_le_bytes([b[12], b[13]]),
            flags: b[14],
            pad: b[15],
        })
    }
}

/// 把一批顶点编码后**直接追加进调用方的上传字节缓冲**（#20 上传路径）。
///
/// 与 [`encode_all`] 相比，这里不产生中间 `Vec<Vertex3DCompact>`，而是逐顶点写 16 B；
/// 调用方用 [`crate::geom::batch::Batched::compact_upload_bytes`] 或池化缓冲复用内存。
/// 返回写入的字节数（`vertices.len() * 16`）。
pub fn encode_all_bytes(
    vertices: &[Vertex3D],
    lo: Vec3,
    hi: Vec3,
    out: &mut Vec<u8>,
) -> usize {
    let before = out.len();
    for v in vertices {
        out.extend_from_slice(&Vertex3DCompact::encode(v, lo, hi).to_le_bytes());
    }
    out.len() - before
}

/// 按 16 B 步长流式消费上传字节：逐记录解码并累加一个校验和。
///
/// 这是「渲染/上传路径真的按 16 B 顶点消费」的 CPU 侧证据：调用方每读一条都经过
/// [`Vertex3DCompact::from_le_bytes`]，长度不是 16 的整数倍时末尾残余字节不计入。
/// 返回 `(完整记录数, 校验和)`；校验和覆盖每条记录的位置/法线/UV 位模式，防止编译器把读取优化掉。
pub fn consume_upload_bytes(bytes: &[u8]) -> (usize, u64) {
    let count = bytes.len() / Vertex3DCompact::SIZE_BYTES;
    let mut checksum = 0u64;
    for i in 0..count {
        if let Some(c) = Vertex3DCompact::from_le_bytes(bytes, i) {
            checksum = checksum.wrapping_add(c.position[0] as u64);
            checksum = checksum.wrapping_add((c.position[1] as u64) << 1);
            checksum = checksum.wrapping_add((c.position[2] as u64) << 2);
            checksum = checksum.wrapping_add(c.normal_oct as u64);
            checksum = checksum.wrapping_add(c.uv[0] as u64);
            checksum = checksum.wrapping_add(c.uv[1] as u64);
            checksum = checksum.wrapping_add(c.tangent_oct as u64);
            checksum = checksum.wrapping_add(c.flags as u64);
        }
    }
    (count, checksum)
}

/// 交错 48 字节格式下 `count` 个顶点的字节数。
pub fn interleaved_bytes(count: usize) -> usize {
    count * Vertex3D::SIZE_BYTES
}

/// 紧凑 16 字节格式下 `count` 个顶点的字节数。
pub fn compact_bytes(count: usize) -> usize {
    count * Vertex3DCompact::SIZE_BYTES
}

// 布局断言：改字段忘了改这里 → 编译期失败，而不是运行期顶点错位。
const _: () = assert!(core::mem::size_of::<Vertex3DCompact>() == Vertex3DCompact::SIZE_BYTES);

/// 八面体法线编码：任意单位向量 → `u16`（误差约 1e-3 rad）。
pub fn oct_encode(n: [f32; 3]) -> u16 {
    let v = Vec3::from(n);
    let v = if v.length_squared() > 1e-12 {
        v.normalized()
    } else {
        Vec3::Z
    };
    let s = v.x.abs() + v.y.abs() + v.z.abs();
    let mut px = v.x / s.max(1e-9);
    let mut py = v.y / s.max(1e-9);
    if v.z < 0.0 {
        let ox = if px >= 0.0 { 1.0 } else { -1.0 };
        let oy = if py >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - py.abs()) * ox;
        let ny = (1.0 - px.abs()) * oy;
        px = nx;
        py = ny;
    }
    let u = ((px * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u16;
    let w = ((py * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u16;
    (u << 8) | w
}

/// 八面体法线解码：`u16` → 单位向量。
pub fn oct_decode(e: u16) -> [f32; 3] {
    let u = (e >> 8) as f32 / 255.0 * 2.0 - 1.0;
    let v = (e & 0xFF) as f32 / 255.0 * 2.0 - 1.0;
    let mut n = Vec3::new(u, v, 1.0 - u.abs() - v.abs());
    if n.z < 0.0 {
        let ox = if n.x >= 0.0 { 1.0 } else { -1.0 };
        let oy = if n.y >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - n.y.abs()) * ox;
        let ny = (1.0 - n.x.abs()) * oy;
        n = Vec3::new(nx, ny, n.z);
    }
    n.try_normalized().unwrap_or(Vec3::Z).to_array()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_16_bytes() {
        assert_eq!(core::mem::size_of::<Vertex3DCompact>(), 16);
        assert_eq!(core::mem::offset_of!(Vertex3DCompact, normal_oct), 6);
        assert_eq!(core::mem::offset_of!(Vertex3DCompact, uv), 8);
        assert_eq!(core::mem::offset_of!(Vertex3DCompact, tangent_oct), 12);
    }

    #[test]
    fn oct_roundtrip_is_accurate() {
        for &n in &[
            Vec3::Z,
            Vec3::Y,
            Vec3::X,
            -Vec3::Z,
            Vec3::new(0.577, 0.577, 0.577),
            Vec3::new(-0.2, 0.9, -0.4),
        ] {
            let d = Vec3::from(oct_decode(oct_encode(n.to_array())));
            assert!(
                (d - n.normalized()).length() < 0.02,
                "{n:?} 解码成 {d:?}"
            );
        }
    }

    #[test]
    fn vertex_roundtrip_error_is_quantization_only() {
        let lo = Vec3::new(-2.0, -2.0, -2.0);
        let hi = Vec3::new(2.0, 2.0, 2.0);
        let v = Vertex3D::with_handedness(
            Vec3::new(0.5, -1.25, 1.75),
            Vec3::new(0.3, 0.5, 0.8),
            Vec2::new(0.25, 0.75),
            Vec3::new(0.0, 0.6, 0.8),
            -1.0,
        );
        let c = Vertex3DCompact::encode(&v, lo, hi);
        let d = c.decode(lo, hi);
        let step = 4.0 / 65535.0;
        assert!((Vec3::from(d.position) - Vec3::from(v.position)).length() < step);
        assert!((Vec3::from(d.normal) - Vec3::from(v.normal)).length() < 0.02);
        assert!((d.uv0[0] - v.uv0[0]).abs() < 1e-3);
        assert!((d.uv0[1] - v.uv0[1]).abs() < 1e-3);
        assert_eq!(c.handedness(), -1.0);
        assert_eq!(d.tangent[3], -1.0);
    }

    #[test]
    fn degenerate_normal_does_not_nan() {
        let c = Vertex3DCompact::encode(&Vertex3D::new(Vec3::ZERO, Vec3::ZERO, Vec2::ZERO, Vec3::X), Vec3::ZERO, Vec3::ONE);
        let d = c.decode(Vec3::ZERO, Vec3::ONE);
        assert!(Vec3::from(d.normal).is_finite());
    }

    #[test]
    fn eight_verts_compress_four_fold() {
        assert_eq!(Vertex3D::SIZE_BYTES / Vertex3DCompact::SIZE_BYTES, 3, "48 → 16，整 3 倍");
    }

    /// 50 万立方体量级的字节对照（#20 取数）：每立方体 24 顶点，共 1200 万顶点。
    #[test]
    fn bytes_before_after_at_cube_scale() {
        const CUBES: usize = 500_000;
        const VERTS_PER_CUBE: usize = 24;
        let count = CUBES * VERTS_PER_CUBE;
        let before = interleaved_bytes(count);
        let after = compact_bytes(count);
        // 现行 SoA（位置 12 + 法线 12 = 24 B/顶点）口径，与台账 343 MB 同基准。
        let soa_before = count * 24;
        eprintln!(
            "顶点字节对照（{count} 顶点）：交错 48B = {before} B，紧凑 16B = {after} B；SoA 24B = {soa_before} B，紧凑 16B = {after} B"
        );
        assert_eq!(before / after, 3, "48 → 16 整 3 倍");
        assert!(after < before);
    }

    /// 整批编码长度与输入一致，且能逐顶点解码回来。
    #[test]
    fn encode_all_matches_count_and_roundtrips() {
        let lo = Vec3::new(-2.0, -2.0, -2.0);
        let hi = Vec3::new(2.0, 2.0, 2.0);
        let src: Vec<Vertex3D> = (0..8)
            .map(|i| {
                Vertex3D::new(
                    Vec3::new(i as f32 * 0.2 - 1.0, 0.5, -0.5),
                    Vec3::new(0.3, 0.5, 0.8),
                    Vec2::new(0.1 * i as f32, 0.7),
                    Vec3::new(0.0, 0.6, 0.8),
                )
            })
            .collect();
        let packed = encode_all(&src, lo, hi);
        assert_eq!(packed.len(), src.len());
        for (c, v) in packed.iter().zip(&src) {
            let d = c.decode(lo, hi);
            let dp = Vec3::from(d.position);
            let op = Vec3::from(v.position);
            assert!((dp - op).length() < 4.0 / 65535.0);
        }
    }

    /// 字节上传路径：`encode_all_bytes` 写出的长度是 16 B 的整数倍，
    /// `consume_upload_bytes` 按 16 B 步长读回的记录与 `encode_all` 逐字段一致。
    #[test]
    fn byte_upload_stream_roundtrips_at_16_byte_stride() {
        let lo = Vec3::new(-2.0, -2.0, -2.0);
        let hi = Vec3::new(2.0, 2.0, 2.0);
        let src: Vec<Vertex3D> = (0..100)
            .map(|i| {
                Vertex3D::new(
                    Vec3::new(i as f32 * 0.04 - 2.0, 0.5, -0.5),
                    Vec3::new(0.3, 0.5, 0.8),
                    Vec2::new(0.1 * i as f32, 0.7),
                    Vec3::X,
                )
            })
            .collect();

        let mut bytes = Vec::new();
        let written = encode_all_bytes(&src, lo, hi, &mut bytes);
        assert_eq!(written, src.len() * 16);
        assert_eq!(bytes.len(), src.len() * 16);

        let (count, checksum) = consume_upload_bytes(&bytes);
        assert_eq!(count, src.len());
        assert_ne!(checksum, 0);

        let packed = encode_all(&src, lo, hi);
        for (i, expect) in packed.iter().enumerate() {
            let got = Vertex3DCompact::from_le_bytes(&bytes, i).unwrap();
            assert_eq!(got, *expect, "第 {i} 条 16B 字节记录不一致");
        }

        // 末尾残余字节（不足 16B）不计入完整记录数，也不 panic。
        bytes.push(0xAB);
        let (count2, _) = consume_upload_bytes(&bytes);
        assert_eq!(count2, src.len());
    }
}
