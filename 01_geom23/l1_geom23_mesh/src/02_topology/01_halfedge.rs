//! 半边结构（`网格.md` §5 `topology`）。
//!
//! 从 USD 扁平数组（`faceVertexCounts` / `faceVertexIndices`）建出
//! 「半边 → 终点 / 所属面 / 下一条 / 对偶 / 边号」五张表，边界边补一条 `face = None`
//! 的边界半边并按顶点串成边界环。编号口径（全 crate 统一）：顶点 / 面 = USD 数组下标，
//! 边与半边 = 本结构内的紧凑编号，边界半边的 `face_of` 为 `None`。
//!
//! 非流形（同一条有向边被两个面同向使用）如实报 `Unsupported`：半边结构表达不了，
//! 也不把两个面合并成「看起来能用」的一张。

use std::collections::HashMap;

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 半边结构。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HalfedgeMesh {
    vertex_count: usize,
    face_count: usize,
    edge_count: usize,
    halfedge_count: usize,
    /// 每条半边的起点顶点。
    origin: Vec<u32>,
    /// 每条半边指向的终点顶点。
    destination: Vec<u32>,
    /// 每条半边所属的面；`None` 为边界半边。
    face: Vec<Option<u32>>,
    /// 每条半边的下一条（同环）。
    next: Vec<u32>,
    /// 每条半边的上一条（同环）。
    prev: Vec<u32>,
    /// 每条半边的对偶；单条半边（无对面）时为 `None`。
    twin: Vec<Option<u32>>,
    /// 每条半边所属的边号。
    edge: Vec<u32>,
    /// 每条边的一条半边（边的代表）。
    edge_halfedge: Vec<u32>,
    /// 每个顶点的一条出边；孤立顶点为 `None`。
    vertex_halfedge: Vec<Option<u32>>,
    /// 每个面的首条半边。
    face_halfedge: Vec<u32>,
    /// 建结构时的顶点坐标（`to_mesh` 用它回写 `points`）。
    points: Vec<[f64; 3]>,
}

impl HalfedgeMesh {
    /// 从扁平数组建半边结构（含邻接表、边界半边、边号映射）。
    pub fn build(mesh: &Mesh) -> Result<Self> {
        let vertex_count = mesh.vertex_count();
        let face_count = mesh.face_count();
        for (face, count) in mesh.face_vertex_counts.iter().enumerate() {
            if *count < 3 {
                return Err(MeshError::InvalidParam(
                    "topology::build：面至少要有 3 个顶点（线段 / 点云不是面网格）",
                ));
            }
            let _ = face;
        }
        if !mesh
            .face_vertex_indices
            .iter()
            .all(|i| (*i as usize) < vertex_count)
        {
            return Err(MeshError::InvalidParam(
                "topology::build：face_vertex_indices 越界",
            ));
        }

        let mut structure = Self {
            vertex_count,
            face_count,
            points: mesh.points.clone(),
            vertex_halfedge: vec![None; vertex_count],
            face_halfedge: Vec::with_capacity(face_count),
            ..Self::default()
        };

        // 第一遍：每个面按环顺序铺面内侧半边。
        let mut directed: HashMap<(u32, u32), u32> = HashMap::new();
        let mut corners: Vec<(u32, u32)> = Vec::new();
        for face in 0..face_count {
            let loop_indices = mesh
                .face(face as u32)
                .map_err(|_| MeshError::InvalidParam("topology::build：面索引不连续"))?
                .to_vec();
            let first = structure.halfedge_count as u32;
            structure.face_halfedge.push(first);
            let len = loop_indices.len();
            for slot in 0..len {
                let from = loop_indices[slot];
                let to = loop_indices[(slot + 1) % len];
                let halfedge = structure.push_halfedge(from, to, Some(face as u32));
                // 环内 next / prev 先按顺序串好，末条回指首条。
                if slot + 1 < len {
                    structure.next[halfedge as usize] = halfedge + 1;
                    corners.push((halfedge, halfedge + 1));
                } else {
                    structure.next[halfedge as usize] = first;
                    corners.push((halfedge, first));
                }
                if structure.vertex_halfedge[from as usize].is_none() {
                    structure.vertex_halfedge[from as usize] = Some(halfedge);
                }
                if directed.insert((from, to), halfedge).is_some() {
                    return Err(MeshError::Unsupported(
                        "topology::build：同一条有向边被两个面同向使用（非流形），半边结构表达不了",
                    ));
                }
            }
        }
        for (halfedge, next) in corners {
            structure.prev[next as usize] = halfedge;
        }

        // 第二遍：配对 + 补边界半边。
        for ((from, to), halfedge) in directed.clone() {
            if let Some(opposite) = directed.get(&(to, from)) {
                // 内部边：两条面内半边互为对偶。
                structure.twin[halfedge as usize] = Some(*opposite);
                structure.twin[*opposite as usize] = Some(halfedge);
                continue;
            }
            let boundary = structure.push_halfedge(to, from, None);
            structure.twin[halfedge as usize] = Some(boundary);
            structure.twin[boundary as usize] = Some(halfedge);
            if structure.vertex_halfedge[to as usize].is_none() {
                structure.vertex_halfedge[to as usize] = Some(boundary);
            }
        }
        structure.pair_edges();
        structure.chain_boundary();
        Ok(structure)
    }

    /// 追加一条半边，返回编号。
    fn push_halfedge(&mut self, from: u32, to: u32, face: Option<u32>) -> u32 {
        let index = self.halfedge_count as u32;
        self.origin.push(from);
        self.destination.push(to);
        self.face.push(face);
        self.next.push(index);
        self.prev.push(index);
        self.twin.push(None);
        self.edge.push(0);
        self.halfedge_count += 1;
        index
    }

    /// 按「无向边」把半边两两并号：每条边一条代表半边。
    fn pair_edges(&mut self) {
        let mut assigned: Vec<Option<u32>> = vec![None; self.halfedge_count];
        let mut edge_halfedge: Vec<u32> = Vec::new();
        for halfedge in 0..self.halfedge_count {
            if assigned[halfedge].is_some() {
                continue;
            }
            let edge = edge_halfedge.len() as u32;
            assigned[halfedge] = Some(edge);
            edge_halfedge.push(halfedge as u32);
            if let Some(twin) = self.twin[halfedge] {
                assigned[twin as usize] = Some(edge);
            }
        }
        self.edge_count = edge_halfedge.len();
        self.edge = assigned
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect();
        self.edge_halfedge = edge_halfedge;
    }

    /// 把边界半边按顶点串成边界环。
    fn chain_boundary(&mut self) {
        let mut boundary_of_origin: HashMap<u32, u32> = HashMap::new();
        for halfedge in 0..self.halfedge_count {
            if self.face[halfedge].is_none() {
                boundary_of_origin
                    .entry(self.origin[halfedge])
                    .or_insert(halfedge as u32);
            }
        }
        for halfedge in 0..self.halfedge_count {
            if self.face[halfedge].is_some() {
                continue;
            }
            if let Some(next) = boundary_of_origin.get(&self.destination[halfedge]) {
                self.next[halfedge] = *next;
                self.prev[*next as usize] = halfedge as u32;
            }
        }
    }

    /// 顶点数。
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }

    /// 面数。
    #[must_use]
    pub fn face_count(&self) -> usize {
        self.face_count
    }

    /// 边数。
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edge_count
    }

    /// 半边数。
    #[must_use]
    pub fn halfedge_count(&self) -> usize {
        self.halfedge_count
    }

    /// 半边指向的终点顶点。
    #[must_use]
    pub fn vertex_of(&self, halfedge: u32) -> Option<u32> {
        self.destination.get(halfedge as usize).copied()
    }

    /// 半边的起点顶点。
    #[must_use]
    pub fn origin_of(&self, halfedge: u32) -> Option<u32> {
        self.origin.get(halfedge as usize).copied()
    }

    /// 同一环上的下一条半边。
    #[must_use]
    pub fn next(&self, halfedge: u32) -> Option<u32> {
        self.next.get(halfedge as usize).copied()
    }

    /// 同一环上的上一条半边。
    #[must_use]
    pub fn prev(&self, halfedge: u32) -> Option<u32> {
        self.prev.get(halfedge as usize).copied()
    }

    /// 对偶半边。
    ///
    /// 面内半边一定有对偶（对面或边界半边）；边界半边本身没有对偶（`None`），
    /// 与 USD 里「没有对面」的语义一致。
    #[must_use]
    pub fn twin(&self, halfedge: u32) -> Option<u32> {
        self.twin.get(halfedge as usize).copied().flatten()
    }

    /// 半边所属的面；`None` 表示边界半边。
    #[must_use]
    pub fn face_of(&self, halfedge: u32) -> Option<u32> {
        self.face.get(halfedge as usize).copied().flatten()
    }

    /// 顶点出发的一条半边（绕一圈的入口）。
    #[must_use]
    pub fn halfedge_from(&self, vertex: u32) -> Option<u32> {
        self.vertex_halfedge.get(vertex as usize).copied().flatten()
    }

    /// 面的首条半边。
    #[must_use]
    pub fn halfedge_of_face(&self, face: u32) -> Option<u32> {
        self.face_halfedge.get(face as usize).copied()
    }

    /// 边号 → 代表半边（建结构时定的那条；邻接查询的入口）。
    #[must_use]
    pub fn halfedge_of_edge(&self, edge: u32) -> Option<u32> {
        self.edge_halfedge.get(edge as usize).copied()
    }

    /// 半边所属的边号。
    #[must_use]
    pub fn edge_of(&self, halfedge: u32) -> Option<u32> {
        self.edge.get(halfedge as usize).copied()
    }

    /// 边号 → 两个顶点（升序）。
    #[must_use]
    pub fn edge_vertices(&self, edge: u32) -> Option<(u32, u32)> {
        let halfedge = *self.edge_halfedge.get(edge as usize)?;
        let from = *self.origin.get(halfedge as usize)?;
        let to = *self.destination.get(halfedge as usize)?;
        Some(if from <= to { (from, to) } else { (to, from) })
    }

    /// 面的顶点环（按环顺序）。
    pub fn face_vertices(&self, face: u32) -> Vec<u32> {
        let mut vertices = Vec::new();
        let Some(first) = self.halfedge_of_face(face) else {
            return vertices;
        };
        let mut halfedge = first;
        loop {
            if let Some(origin) = self.origin_of(halfedge) {
                vertices.push(origin);
            }
            match self.next(halfedge) {
                Some(next) if next != first => halfedge = next,
                _ => break,
            }
        }
        vertices
    }

    /// 顶点的一环邻点（去重、升序）。
    #[must_use]
    pub fn one_ring(&self, vertex: u32) -> Vec<u32> {
        let mut neighbors = Vec::new();
        for halfedge in 0..self.halfedge_count as u32 {
            if self.origin_of(halfedge) == Some(vertex) {
                if let Some(to) = self.vertex_of(halfedge) {
                    if to != vertex && !neighbors.contains(&to) {
                        neighbors.push(to);
                    }
                }
            }
        }
        neighbors.sort_unstable();
        neighbors
    }

    /// 顶点是否在边界上（有一条出边落在边界半边环里）。
    #[must_use]
    pub fn is_boundary_vertex(&self, vertex: u32) -> bool {
        for halfedge in 0..self.halfedge_count as u32 {
            if self.origin_of(halfedge) != Some(vertex) {
                continue;
            }
            // 出边所在的面为空 = 边界半边；或它的对偶是边界半边。
            if self.face_of(halfedge).is_none() {
                return true;
            }
            if let Some(twin) = self.twin(halfedge) {
                if self.face_of(twin).is_none() {
                    return true;
                }
            }
        }
        false
    }

    /// 从结构读回顶点坐标（[`Self::build`] 时的快照）。
    #[must_use]
    pub fn points(&self) -> &[[f64; 3]] {
        &self.points
    }

    /// 转回 USD 扁平数组（面内顶点按环顺序排列，绕序朝向保持）。
    pub fn to_mesh(&self) -> Result<Mesh> {
        let mut mesh = Mesh {
            points: self.points.clone(),
            orientation: crate::mesh::Orientation::default(),
            ..Mesh::new()
        };
        for face in 0..self.face_count as u32 {
            let vertices = self.face_vertices(face);
            if vertices.len() < 3 {
                return Err(MeshError::InvalidParam(
                    "topology::to_mesh：面环顶点不足 3 个",
                ));
            }
            mesh.face_vertex_counts.push(vertices.len() as u32);
            mesh.face_vertex_indices.extend_from_slice(&vertices);
        }
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个正方形（一个四边面）。
    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        }
    }

    /// 两个面共享一条边（一条内部边 + 四条边界边）。
    fn two_triangles() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 2, 1, 1, 2, 3],
            ..Mesh::new()
        }
    }

    #[test]
    fn single_quad_has_four_edges_and_two_halfedges_each() {
        let structure = HalfedgeMesh::build(&quad()).unwrap();
        assert_eq!(structure.edge_count(), 4);
        // 4 条面内 + 4 条边界
        assert_eq!(structure.halfedge_count(), 8);
        assert_eq!(structure.face_of(0), Some(0));
        assert_eq!(structure.next(0), Some(1));
        assert_eq!(structure.prev(0), Some(3));
        let twin = structure.twin(0).unwrap();
        assert_eq!(structure.origin_of(twin), Some(1));
        assert_eq!(structure.vertex_of(twin), Some(0));
        assert_eq!(structure.face_of(twin), None);
        assert_eq!(structure.face_vertices(0), vec![0, 1, 2, 3]);
    }

    #[test]
    fn edge_numbers_are_compact_and_cover_both_vertices() {
        let structure = HalfedgeMesh::build(&quad()).unwrap();
        let mut edges: Vec<(u32, u32)> = (0..structure.edge_count() as u32)
            .map(|edge| structure.edge_vertices(edge).unwrap())
            .collect();
        edges.sort_unstable();
        assert_eq!(edges, vec![(0, 1), (0, 3), (1, 2), (2, 3)]);
        assert_eq!(structure.edge_vertices(99), None);
    }

    #[test]
    fn shared_edge_gets_one_edge_and_four_boundary_halfedges() {
        let structure = HalfedgeMesh::build(&two_triangles()).unwrap();
        // 顶点 4 个，面 2 个，边 5 条（3+3 半边里共享一条）
        assert_eq!(structure.edge_count(), 5);
        // 6 条面内 + 4 条边界
        assert_eq!(structure.halfedge_count(), 10);
    }

    #[test]
    fn one_ring_and_boundary_flags() {
        let structure = HalfedgeMesh::build(&two_triangles()).unwrap();
        assert_eq!(structure.one_ring(0), vec![1, 2]);
        assert_eq!(structure.one_ring(1), vec![0, 2, 3]);
        for vertex in 0..4 {
            assert!(
                structure.is_boundary_vertex(vertex),
                "顶点 {vertex} 应在边界上"
            );
        }
    }

    #[test]
    fn round_trip_keeps_the_winding() {
        let mesh = two_triangles();
        let structure = HalfedgeMesh::build(&mesh).unwrap();
        let back = structure.to_mesh().unwrap();
        assert_eq!(back.points, mesh.points);
        assert_eq!(back.face_vertex_counts, mesh.face_vertex_counts);
        assert_eq!(back.face_vertex_indices, mesh.face_vertex_indices);
    }

    #[test]
    fn non_manifold_same_direction_is_reported() {
        // 两个面用同一条有向边 0→1，半边结构表达不了。
        let mesh = Mesh {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]],
            face_vertex_counts: vec![3, 3],
            face_vertex_indices: vec![0, 1, 2, 0, 1, 3],
            ..Mesh::new()
        };
        assert!(matches!(
            HalfedgeMesh::build(&mesh),
            Err(MeshError::Unsupported(_))
        ));
    }

    #[test]
    fn degenerate_faces_are_rejected() {
        let mesh = Mesh {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0]],
            face_vertex_counts: vec![2],
            face_vertex_indices: vec![0, 1],
            ..Mesh::new()
        };
        assert!(matches!(
            HalfedgeMesh::build(&mesh),
            Err(MeshError::InvalidParam(_))
        ));
    }

    #[test]
    fn empty_structure_has_zero_counts() {
        let hmesh = HalfedgeMesh::default();
        assert_eq!(hmesh.vertex_count(), 0);
        assert_eq!(hmesh.face_count(), 0);
        assert_eq!(hmesh.edge_count(), 0);
        assert_eq!(hmesh.halfedge_count(), 0);
        assert_eq!(hmesh.twin(0), None);
        assert_eq!(hmesh.edge_vertices(0), None);
    }
}
