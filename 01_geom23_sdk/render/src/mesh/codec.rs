// USD 符合性待核：未过契约 §21 三闸
//! 是什么：网格二进制资产编解码（GM2M，小端）：`magic(4) ver(4) npos(4) nidx(4)` + 顶点 + 索引。
//! 参数和返回：encode(&MeshData) -> Vec<u8>；decode(&[u8]) -> Option<MeshData>；MeshData::{to_bytes, from_bytes}。
//! 一般用法：资产落盘 / 编译期嵌入后读回；版本号不是 1 或长度不足返回 None。
//! 用在案例：geom23-pipeline 的 raytrace_v2 资产
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-render。

use super::generate::MeshData;

/// 编码成 GM2M 字节。
pub fn encode(mesh: &MeshData) -> Vec<u8> {
    let mut b = Vec::with_capacity(16 + mesh.pos.len() * 32 + mesh.idx.len() * 4);
    b.extend_from_slice(b"GM2M"); // geom23 mesh v2
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(mesh.pos.len() as u32).to_le_bytes());
    b.extend_from_slice(&(mesh.idx.len() as u32).to_le_bytes());
    for i in 0..mesh.pos.len() {
        for v in mesh.pos[i] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in mesh.nrm[i] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in mesh.uv[i] {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    for &i in &mesh.idx {
        b.extend_from_slice(&i.to_le_bytes());
    }
    b
}

/// 从 GM2M 字节读回。
pub fn decode(b: &[u8]) -> Option<MeshData> {
    if b.len() < 16 || &b[0..4] != b"GM2M" {
        return None;
    }
    let ver = u32::from_le_bytes(b[4..8].try_into().ok()?);
    if ver != 1 {
        return None;
    }
    let nv = u32::from_le_bytes(b[8..12].try_into().ok()?) as usize;
    let ni = u32::from_le_bytes(b[12..16].try_into().ok()?) as usize;
    let need = 16 + nv * 32 + ni * 4;
    if b.len() < need {
        return None;
    }
    let mut pos = vec![[0.0; 3]; nv];
    let mut nrm = vec![[0.0; 3]; nv];
    let mut uv = vec![[0.0; 2]; nv];
    let mut off = 16usize;
    let f = |o: usize| -> f32 { f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) };
    for i in 0..nv {
        pos[i] = [f(off), f(off + 4), f(off + 8)];
        nrm[i] = [f(off + 12), f(off + 16), f(off + 20)];
        uv[i] = [f(off + 24), f(off + 28)];
        off += 32;
    }
    let mut idx = Vec::with_capacity(ni);
    for _ in 0..ni {
        idx.push(u32::from_le_bytes(b[off..off + 4].try_into().ok()?));
        off += 4;
    }
    Some(MeshData { pos, nrm, uv, idx })
}

impl MeshData {
    /// 自定义二进制格式（小端）：`magic(4) ver(4) npos(4) nidx(4) [pos 3f32] [nrm 3f32] [uv 2f32] [idx u32]`。
    pub fn to_bytes(&self) -> Vec<u8> {
        encode(self)
    }

    /// 从 `to_bytes` 的格式读回。
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        decode(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_binary_roundtrip() {
        let m = super::super::generate::sphere_segments(16, 8);
        let b = m.to_bytes();
        let r = MeshData::from_bytes(&b).unwrap();
        assert_eq!(r.pos.len(), m.pos.len());
        assert_eq!(r.idx, m.idx);
        assert!((r.pos[5][0] - m.pos[5][0]).abs() < 1e-6);
    }
}
