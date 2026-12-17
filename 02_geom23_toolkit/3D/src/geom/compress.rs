// USD 符合性待核：未过契约 §21 三闸
//! 是什么：几何压缩容器 `G23M`——网格序列化成「16B 紧凑顶点 + varint 索引」的字节流。
//! 参数和返回：`encode(mesh)` → `Vec<u8>`；`decode(bytes)` → `Option<Mesh>`；`ratio(mesh, len)` → 压缩比。
//! 一般用法：静态资产落盘/上行下载用它；运行期解码一次，之后走普通 `Mesh`。
//! 用在案例：暂无（案例网格由 `uv_sphere` 现算）；流式加载（`stream`）用它做块内格式
//! 公式：索引按「三角形内：首索引绝对值 + 两个 zigzag 增量」编码，常数体积 3–6 B/三角
//! 核心思想：**几何压缩的本质是「熵编码之前的量化」**——先把 48B 顶点量化掉，varint 才有意义

use geom23_core::math::Vec3;

use super::mesh::Mesh;
use super::vertex::Vertex3D;
use super::vertex_compact::Vertex3DCompact;

/// 文件魔数。
pub const MAGIC: [u8; 4] = *b"G23M";
/// 版本：改布局就加一，解码端拒绝不认识的版本。
pub const VERSION: u8 = 1;

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn get_u32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn get_u64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8).map(|s| {
        u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]])
    })
}

fn get_f32(b: &[u8], at: usize) -> Option<f32> {
    b.get(at..at + 4)
        .map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// 无符号 varint（LEB128）。
fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn get_varint(b: &[u8], at: &mut usize) -> Option<u32> {
    let mut v = 0u32;
    let mut shift = 0;
    loop {
        let byte = *b.get(*at)?;
        *at += 1;
        v |= ((byte & 0x7F) as u32) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
}

/// zigzag：有符号增量 → 无符号（`-1 → 1`、`1 → 2`）。
fn zigzag(v: i64) -> u32 {
    ((v << 1) ^ (v >> 63)) as u32
}

fn unzigzag(v: u32) -> i64 {
    ((v >> 1) as i64) ^ -((v & 1) as i64)
}

/// 编码：`头(4+1+1) + 计数(4+4) + 范围(24) + 顶点(16×n) + 索引(varint)`。
pub fn encode(mesh: &Mesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(mesh.vertices().len() * 16 + mesh.indices().len());
    out.extend_from_slice(&MAGIC);
    out.push(VERSION);
    out.push(0); // flags 保留
    put_u32(&mut out, mesh.vertices().len() as u32);
    put_u32(&mut out, mesh.indices().len() as u32);
    let b = mesh.bounds();
    let lo = if b.min.is_finite() { b.min } else { Vec3::ZERO };
    let hi = if b.max.is_finite() { b.max } else { Vec3::ONE };
    for v in [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z] {
        put_f32(&mut out, v);
    }
    for v in mesh.vertices() {
        let c = Vertex3DCompact::encode(v, lo, hi);
        for p in c.position {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out.extend_from_slice(&c.normal_oct.to_le_bytes());
        out.extend_from_slice(&c.uv[0].to_le_bytes());
        out.extend_from_slice(&c.uv[1].to_le_bytes());
        out.extend_from_slice(&c.tangent_oct.to_le_bytes());
        out.push(c.flags);
        out.push(c.pad);
    }
    // 索引：每个三角形首索引绝对值，后两个相对前一个的增量。
    for tri in mesh.indices().chunks_exact(3) {
        put_varint(&mut out, tri[0]);
        put_varint(&mut out, zigzag(tri[1] as i64 - tri[0] as i64));
        put_varint(&mut out, zigzag(tri[2] as i64 - tri[1] as i64));
    }
    out
}

/// 解码：魔数/版本/长度任一对不上就返回 `None`（**不猜**，宁可让上层报错）。
pub fn decode(bytes: &[u8]) -> Option<Mesh> {
    if bytes.len() < 10 || bytes[0..4] != MAGIC || bytes[4] != VERSION {
        return None;
    }
    let vcount = get_u32(bytes, 6)? as usize;
    let icount = get_u32(bytes, 10)? as usize;
    let lo = Vec3::new(get_f32(bytes, 14)?, get_f32(bytes, 18)?, get_f32(bytes, 22)?);
    let hi = Vec3::new(get_f32(bytes, 26)?, get_f32(bytes, 30)?, get_f32(bytes, 34)?);
    if icount % 3 != 0 {
        return None;
    }
    let mut at = 38usize;
    let mut vertices = Vec::with_capacity(vcount);
    for _ in 0..vcount {
        let s = bytes.get(at..at + 16)?;
        let rd16 = |i: usize| u16::from_le_bytes([s[i], s[i + 1]]);
        let c = Vertex3DCompact {
            position: [rd16(0), rd16(2), rd16(4)],
            normal_oct: rd16(6),
            uv: [rd16(8), rd16(10)],
            tangent_oct: rd16(12),
            flags: s[14],
            pad: s[15],
        };
        at += 16;
        vertices.push(c.decode(lo, hi));
    }
    let mut indices = Vec::with_capacity(icount);
    for _ in 0..icount / 3 {
        let a = get_varint(bytes, &mut at)?;
        let b = a as i64 + unzigzag(get_varint(bytes, &mut at)?);
        let c = b + unzigzag(get_varint(bytes, &mut at)?);
        if b < 0 || c < 0 || b as usize >= vcount.max(1) || c as usize >= vcount.max(1) {
            return None;
        }
        indices.extend_from_slice(&[a, b as u32, c as u32]);
    }
    Some(Mesh::from_triangles(vertices, indices))
}

/// 压缩比：`原始(48B/顶点 + 4B/索引) / 压缩后`。
pub fn ratio(mesh: &Mesh, encoded_len: usize) -> f32 {
    let raw = mesh.vertices().len() * Vertex3D::SIZE_BYTES + mesh.indices().len() * 4;
    if encoded_len == 0 {
        return 0.0;
    }
    raw as f32 / encoded_len as f32
}

/// 文件头长度（`stream` 的清单里用它算偏移）。
pub const HEADER_BYTES: usize = 38;

/// 把一组网格拼成一个「清单 + 负载」的文件布局（流式加载用）。
///
/// 布局：`u32 条数` + 每条 `u64 id / u64 偏移 / u32 长度` + 负载（每条是一个完整 `encode` 结果）。
pub fn pack(meshes: &[(u64, &Mesh)]) -> Vec<u8> {
    let payloads: Vec<Vec<u8>> = meshes.iter().map(|(_, m)| encode(m)).collect();
    let mut out = Vec::new();
    put_u32(&mut out, meshes.len() as u32);
    let mut offset = 4 + meshes.len() * 20;
    for ((id, _), p) in meshes.iter().zip(payloads.iter()) {
        put_u64(&mut out, *id);
        put_u64(&mut out, offset as u64);
        put_u32(&mut out, p.len() as u32);
        offset += p.len();
    }
    for p in payloads {
        out.extend_from_slice(&p);
    }
    out
}

/// 清单条目。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PackEntry {
    pub id: u64,
    pub offset: u64,
    pub len: u32,
}

/// 解析 `pack` 的清单部分（不含负载）。
pub fn unpack_manifest(bytes: &[u8]) -> Option<Vec<PackEntry>> {
    let n = get_u32(bytes, 0)? as usize;
    if n > 1 << 20 {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let at = 4 + i * 20;
        out.push(PackEntry {
            id: get_u64(bytes, at)?,
            offset: get_u64(bytes, at + 8)?,
            len: get_u32(bytes, at + 16)?,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    fn sphere() -> Mesh {
        uv_sphere(32, 24)
    }

    #[test]
    fn roundtrip_keeps_topology_and_shape() {
        let m = sphere();
        let bytes = encode(&m);
        let d = decode(&bytes).expect("能解回来");
        assert_eq!(d.vertices().len(), m.vertices().len());
        assert_eq!(d.indices().len(), m.indices().len());
        let step = (m.bounds().size().length() / 65535.0).max(1e-6);
        for (a, b) in m.vertices().iter().zip(d.vertices().iter()) {
            assert!((Vec3::from(a.position) - Vec3::from(b.position)).length() < step * 2.0);
        }
    }

    #[test]
    fn compresses_better_than_raw_vertex_format() {
        let m = sphere();
        let bytes = encode(&m);
        let r = ratio(&m, bytes.len());
        assert!(r > 2.0, "应至少 2 倍，实测 {r}");
        assert!(bytes.len() < m.vertices().len() * Vertex3D::SIZE_BYTES / 2);
    }

    #[test]
    fn rejects_bad_header_and_truncation() {
        assert!(decode(b"nope".repeat(8).as_slice()).is_none());
        let m = sphere();
        let bytes = encode(&m);
        assert!(decode(&bytes[..20]).is_none(), "截断必须失败而不是越界读");
        let mut bad = bytes.clone();
        bad[4] = 99;
        assert!(decode(&bad).is_none(), "版本不认识要拒绝");
    }

    #[test]
    fn empty_mesh_roundtrips() {
        let bytes = encode(&Mesh::empty());
        let d = decode(&bytes).expect("空网格也能解");
        assert_eq!(d.vertices().len(), 0);
        assert_eq!(d.indices().len(), 0);
    }

    #[test]
    fn pack_and_manifest_agree() {
        let a = sphere();
        let b = uv_sphere(8, 6);
        let packed = pack(&[(7, &a), (9, &b)]);
        let man = unpack_manifest(&packed).expect("清单能解");
        assert_eq!(man.len(), 2);
        assert_eq!(man[0].id, 7);
        assert_eq!(man[1].id, 9);
        let da = decode(&packed[man[0].offset as usize..(man[0].offset + man[0].len as u64) as usize])
            .expect("块能解");
        assert_eq!(da.indices().len(), a.indices().len());
    }
}
