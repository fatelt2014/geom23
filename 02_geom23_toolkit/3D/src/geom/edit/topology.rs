// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**草图拓扑索引 `PolygonTopology`**——面表（CSR）上的邻接表：边 → 两侧面，点 → 面/边。
//! 参数和返回：`build(&Sketch)`；`edges()`/`edge(EdgeId)`/`edge_index(EdgeId)`/`edge_between(a,b)`；
//!   `is_boundary(id)`/`is_non_manifold(id)`；`faces_of_vertex(v)`/`edges_of_vertex(v)`；`face(f)`。
//! 一般用法：`let topo = PolygonTopology::build(&sketch);` 之后一次操作内只建一次、到处查。
//! 用在案例：`geom23-demo-editmod`（每帧最多一次，只在 `sketch.revision()` 变时重建）
//! 复杂度：建 O(F + Σ角数)，查询全是 O(1) 桶查表
//!
//! ## 只存邻接，不存位置
//!
//! 位置的真值在 `Sketch`。这里如果再抄一份 `Vec<Vec3>`，拖动顶点时就得同步两份，
//! 迟早有一份是旧的。所以几何量（法线、重心）留在 `Sketch`，本结构只管「谁挨着谁」。
//! 拖动只改位置、不改面表 → `revision` 不变 → 这份缓存依然有效。
//!
//! ## 边 id 用无向端点对
//!
//! `EdgeId{a,b}` 在 `ops::topology` 里已经定义成无向（构造时排序），这里直接复用，
//! 不再发明一套。**四边形的对角线不是边**：面表里只有环序，`[u32;4]` 的四条边是
//! 相邻角组成的四条，对角线只在渲染三角化时出现，不进口径。
//!
//! ## 非流形
//!
//! 一条边被 3 个以上面共用时 `faces[1]` 存最后一个面，`non_manifold` 置真。
//! 第一版不清洗、不拆分（那是 `M5` 的活），只在 `is_non_manifold` 上如实回答。

use std::collections::HashMap;

use crate::geom::ops::topology::EdgeId;

use super::sketch::Sketch;

/// `faces[1]` 的哨兵：这条边只有一侧有面（边界）。
pub const NONE_FACE: u32 = u32::MAX;

/// 多边形边：无向端点 + 两侧面（`faces[1] == NONE_FACE` 表示边界）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolyEdge {
    pub id: EdgeId,
    pub faces: [u32; 2],
    /// 被 3 个以上面共用（`faces[1]` 只记最后一个）。
    pub non_manifold: bool,
}

/// 草图拓扑缓存（只存邻接）。
#[derive(Clone, Debug, Default)]
pub struct PolygonTopology {
    vertex_count: usize,
    face_start: Vec<u32>,
    face_verts: Vec<u32>,
    edges: Vec<PolyEdge>,
    edge_of: HashMap<(u32, u32), u32>,
    vert_faces: Vec<Vec<u32>>,
    vert_edges: Vec<Vec<EdgeId>>,
}

impl PolygonTopology {
    pub fn build(sketch: &Sketch) -> Self {
        let vertex_count = sketch.vertex_count();
        let face_count = sketch.face_count();
        let corners = sketch.corner_count();
        let mut topo = Self {
            vertex_count,
            face_start: Vec::with_capacity(face_count + 1),
            face_verts: Vec::with_capacity(corners),
            edges: Vec::with_capacity(corners / 2 + 1),
            edge_of: HashMap::with_capacity(corners / 2 + 1),
            vert_faces: vec![Vec::new(); vertex_count],
            vert_edges: vec![Vec::new(); vertex_count],
        };
        topo.face_start.push(0);
        for f in 0..face_count {
            let c = sketch.face(f);
            for &id in c {
                topo.face_verts.push(id);
            }
            topo.face_start.push(topo.face_verts.len() as u32);
            for (k, &a) in c.iter().enumerate() {
                let b = c[(k + 1) % c.len()];
                let id = EdgeId::new(a, b);
                let index = match topo.edge_of.get(&id.key()) {
                    Some(&index) => index,
                    None => {
                        let index = topo.edges.len() as u32;
                        topo.edge_of.insert(id.key(), index);
                        topo.edges.push(PolyEdge {
                            id,
                            faces: [NONE_FACE, NONE_FACE],
                            non_manifold: false,
                        });
                        topo.vert_edges[id.a as usize].push(id);
                        topo.vert_edges[id.b as usize].push(id);
                        index
                    }
                };
                let edge = &mut topo.edges[index as usize];
                if edge.faces[0] == NONE_FACE {
                    edge.faces[0] = f as u32;
                } else if edge.faces[0] != f as u32 {
                    if edge.faces[1] == NONE_FACE {
                        edge.faces[1] = f as u32;
                    } else if edge.faces[1] != f as u32 {
                        edge.non_manifold = true;
                        edge.faces[1] = f as u32;
                    }
                }
                if topo.vert_faces[a as usize].last() != Some(&(f as u32)) {
                    topo.vert_faces[a as usize].push(f as u32);
                }
            }
        }
        topo
    }

    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }

    pub fn face_count(&self) -> usize {
        self.face_start.len().saturating_sub(1)
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// 第 `f` 个面的角表（与 `Sketch::face` 同序）。
    pub fn face(&self, f: usize) -> &[u32] {
        let (Some(&start), Some(&end)) = (self.face_start.get(f), self.face_start.get(f + 1)) else {
            return &[];
        };
        &self.face_verts[start as usize..end as usize]
    }

    pub fn edges(&self) -> &[PolyEdge] {
        &self.edges
    }

    pub fn edge(&self, id: EdgeId) -> Option<&PolyEdge> {
        self.edge_index(id).map(|index| &self.edges[index])
    }

    /// 边 id → 稠密下标（`Sel` 的 bitset 用它做位号）。
    pub fn edge_index(&self, id: EdgeId) -> Option<usize> {
        self.edge_of.get(&id.key()).map(|&index| index as usize)
    }

    pub fn edge_between(&self, a: u32, b: u32) -> Option<EdgeId> {
        let id = EdgeId::new(a, b);
        self.edge_of.get(&id.key()).map(|_| id)
    }

    /// 边界边：只有一侧有面。
    pub fn is_boundary(&self, id: EdgeId) -> bool {
        self.edge(id).is_some_and(|e| e.faces[1] == NONE_FACE)
    }

    pub fn is_non_manifold(&self, id: EdgeId) -> bool {
        self.edge(id).is_some_and(|e| e.non_manifold)
    }

    /// 点 `v` 挨着的面（升序、去重）。
    pub fn faces_of_vertex(&self, v: u32) -> &[u32] {
        self.vert_faces.get(v as usize).map_or(&[], Vec::as_slice)
    }

    /// 点 `v` 挨着的边（去重，顺序即建表顺序）。
    pub fn edges_of_vertex(&self, v: u32) -> &[EdgeId] {
        self.vert_edges.get(v as usize).map_or(&[], Vec::as_slice)
    }

    /// 点 `v` 的**边界**边（只有一侧有面）：挤出侧壁、开口判据都用它。
    pub fn boundary_edges_of_vertex(&self, v: u32) -> Vec<EdgeId> {
        self.edges_of_vertex(v)
            .iter()
            .copied()
            .filter(|id| self.is_boundary(*id))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::edit::sketch::Sketch;

    #[test]
    fn cube_has_twelve_edges_each_with_two_faces() {
        let topo = PolygonTopology::build(&Sketch::cube(0.5));
        assert_eq!(topo.face_count(), 6);
        assert_eq!(topo.edge_count(), 12);
        for e in topo.edges() {
            assert_ne!(e.faces[0], NONE_FACE);
            assert_ne!(e.faces[1], NONE_FACE, "闭合立方体不该有边界边");
            assert!(!e.non_manifold);
        }
    }

    #[test]
    fn each_cube_vertex_touches_three_faces_and_three_edges() {
        let topo = PolygonTopology::build(&Sketch::cube(0.5));
        for v in 0..topo.vertex_count() as u32 {
            assert_eq!(topo.faces_of_vertex(v).len(), 3);
            assert_eq!(topo.edges_of_vertex(v).len(), 3);
        }
    }

    #[test]
    fn plane_is_one_quad_with_four_boundary_edges() {
        // `primitive::plane` 带四边面记录 → 这里是一块四边面（不是两个三角面）。
        let mesh = crate::geom::primitive::plane(1.0, 0.0);
        let sketch = Sketch::from_mesh(&mesh).unwrap();
        let topo = PolygonTopology::build(&sketch);
        assert_eq!(topo.face_count(), 1);
        assert_eq!(topo.edge_count(), 4);
        assert_eq!(
            topo.edges().iter().filter(|e| e.faces[1] == NONE_FACE).count(),
            4,
            "平面四边全是边界"
        );
    }

    #[test]
    fn edge_index_is_stable_and_roundtrips() {
        let topo = PolygonTopology::build(&Sketch::cube(0.5));
        for id in [EdgeId::new(0, 1), EdgeId::new(6, 7), EdgeId::new(4, 5)] {
            let index = topo.edge_index(id).expect("立方体上这条边必须存在");
            assert_eq!(topo.edges()[index].id, id);
            assert_eq!(topo.edge(id).map(|e| e.id), Some(id));
        }
        assert!(topo.edge_between(0, 6).is_none(), "对角线不是边");
    }
}
