// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**拓扑视图**——把 `Mesh` 这份「带硬边法线的三角汤」按位置焊接成唯一顶点，
//!   再推出面表、边表、边→面邻接、点→面扇。点是点、线是线、面是面，先有这件事，
//!   才谈得上「对点/对线/对面做操作」。
//! 参数和返回：`Topology::from_mesh(&Mesh)`；`positions()`/`faces()`/`edges()`/`position(id)`；
//!   `EdgeId::new(a, b)` 是边的**规范 id**（无向，内部排序）；`Domain` 是点/线/面三域。
//! 一般用法：操作层内部先 `from_mesh` 拿邻接，再决定「这条边两侧是谁」，**不改 Mesh 本身**。
//! 用在案例：暂无（`extrude` / `bevel` 内部用）
//! 公式：焊接键 = round(p / EPS) 的三元组；面的外法线 = normalize((p1−p0) × (p2−p0))
//! 符号：p 顶点位置；EPS = 1e-5 米；a/b 边的两个端点 id；faces 边两侧的面 id
//! 核心思想：**面表是权威，边和点是推出来的**。`Mesh` 里一个立方体有 24 个顶点（硬边各面
//!   一份），可它其实只有 8 个「点」；按位置焊接后才有 8 个点、12 条边、6 个面这套
//!   「建模口径」。所有点/线操作都在这套口径上算，算完再回到 `Mesh` 的三角汤。
//!
//! ## 口径
//!
//! - **面 = 三角形**（渲染口径，`mesh.triangle_count()`）。四边面在 `Mesh` 里是「两块三角 +
//!   一条四边记录」，它不属于拓扑操作的基本单元；要按四边面加密走 `ops::subdivide`。
//! - **点 = 焊接后的唯一位置**。选点请给位置 id，不要给 `Mesh` 的顶点下标（那是「面的角」）。
//! - **边 = 两个端点 id 的无序对**，写入时排序，所以 `EdgeId(3,7) == EdgeId(7,3)`。
//! - 非流形（一条边挂 3 个以上面）与边界（只挂 1 个面）都保留原样记录，由各操作自己
//!   决定「不适用就原样返回」，这里不做裁剪。

use std::collections::{HashMap, HashSet};

use geom23_core::math::Vec3;

use crate::geom::mesh::Mesh;

/// 焊接容差（米）。小于它的两个位置算同一个点。
pub const WELD_EPS: f32 = 1e-5;

/// 拓扑三域。**操作的适用范围就是这三个域的子集**：
///
/// | 操作 | 点 | 线 | 面 |
/// | --- | --- | --- | --- |
/// | 挤出 `extrude` | ✓（只长出边） | ✓（长出面条） | ✓（长出侧壁 + 盖） |
/// | 倒角 `bevel`   | ✓（削掉角）   | ✓（削掉棱）   | ✗ **没有「倒角面」** |
/// | 细分/环切 `subdivide` | ✗ | ✗ | ✓（**环切只对面上**） |
///
/// 表里那两个 ✗ 不是「还没实现」，是**语义上不存在**：
///
/// - 「倒角面」会把一个面削掉一圈变成环——那不是倒角，那是 `inset`（内插面）。
///   倒角服务的对象是**棱**与**角**（法线是硬的、曲率是奇异的），面本来就有面积，
///   没有「棱」可倒。
/// - 「挤出物体」不是一种拓扑操作：整体拉长一个模型是**变换**（`transform` / 缩放矩阵），
///   而挤出是「在选中元素上长出新的一圈面」。`extrude::faces(mesh, 全部面, d)` 得到的是
///   「每个面各自鼓出来一块」，和把整个模型沿某轴拉长**不是一回事**。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Domain {
    Vertex,
    Edge,
    Face,
}

/// 一个操作支持的域（编译期常量，`ops::mod` 的表与它一一对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supports {
    pub vertex: bool,
    pub edge: bool,
    pub face: bool,
}

impl Supports {
    pub const fn new(vertex: bool, edge: bool, face: bool) -> Self {
        Self { vertex, edge, face }
    }

    pub const fn has(self, domain: Domain) -> bool {
        match domain {
            Domain::Vertex => self.vertex,
            Domain::Edge => self.edge,
            Domain::Face => self.face,
        }
    }
}

/// 边 id：两个端点，无向。`new` 会把小的放前面，所以同一对端点永远得到同一个 id。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId {
    pub a: u32,
    pub b: u32,
}

impl EdgeId {
    pub fn new(a: u32, b: u32) -> Self {
        if a <= b {
            Self { a, b }
        } else {
            Self { a: b, b: a }
        }
    }

    pub fn key(self) -> (u32, u32) {
        (self.a, self.b)
    }
}

/// 一条边：两个端点 + 挂着它的面（顺序即 `faces()` 里的顺序）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub id: EdgeId,
    pub faces: Vec<usize>,
}

/// 焊接后的拓扑视图。
#[derive(Clone, Debug, Default)]
pub struct Topology {
    positions: Vec<Vec3>,
    /// 面 = 三角形，索引指向 `positions`。
    faces: Vec<[u32; 3]>,
    /// `faces[i]` 来自原网格的第几个三角形（0 起，渲染口径）。
    source_tri: Vec<usize>,
    edges: Vec<Edge>,
    edge_of: HashMap<(u32, u32), usize>,
    /// 四边面内部的对角线：它们是三角化带来的**渲染假边**，不算建模口径的「棱」。
    synthetic: HashSet<(u32, u32)>,
    /// 点 → 挂在这个点上的面（点扇）。
    vertex_faces: Vec<Vec<usize>>,
}

impl Topology {
    /// 从网格焊接出拓扑。位置按 [`WELD_EPS`] 量化后取同一个点。
    ///
    /// 顶点越界的三角形（索引指向不存在的顶点）会被**跳过**并计数，不 panic：
    /// 半成品网格在编辑中途是常态。
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let mut positions: Vec<Vec3> = Vec::new();
        let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut remap: Vec<u32> = Vec::with_capacity(mesh.vertices().len());
        let inv = 1.0 / WELD_EPS;
        for v in mesh.vertices() {
            let p = v.position();
            let key = (
                (p.x * inv).round() as i64,
                (p.y * inv).round() as i64,
                (p.z * inv).round() as i64,
            );
            let id = *weld.entry(key).or_insert_with(|| {
                positions.push(p);
                (positions.len() - 1) as u32
            });
            remap.push(id);
        }

        let mut faces = Vec::with_capacity(mesh.triangle_count());
        let mut source_tri = Vec::with_capacity(mesh.triangle_count());
        for tri in 0..mesh.triangle_count() {
            let mut ids = [0u32; 3];
            let mut ok = true;
            for k in 0..3 {
                match mesh.indices().get(tri * 3 + k) {
                    Some(&raw) => match remap.get(raw as usize) {
                        Some(&id) => ids[k] = id,
                        None => ok = false,
                    },
                    None => ok = false,
                }
            }
            if !ok {
                continue;
            }
            // 焊接后三个点重合 = 退化面，丢掉（拓扑里留着只会污染边邻接）。
            if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
                continue;
            }
            faces.push(ids);
            source_tri.push(tri);
        }

        let mut topo = Self {
            positions,
            faces,
            source_tri,
            edges: Vec::new(),
            edge_of: HashMap::new(),
            synthetic: HashSet::new(),
            vertex_faces: Vec::new(),
        };
        // 四边面在 `indices` 里被拆成两个三角形，那条对角线不是棱：记下来，别进边表。
        // 不记的话，一个立方体会报 18 条边（12 棱 + 6 条面内对角线），所有「按棱倒角」的
        // 选区都会多出 6 个不存在的目标。
        for quad in mesh.quads() {
            let welded: Option<Vec<u32>> = quad
                .iter()
                .map(|&raw| remap.get(raw as usize).copied())
                .collect();
            if let Some(ids) = welded {
                for (i, j) in [(0usize, 2usize), (1, 3)] {
                    if ids[i] != ids[j] {
                        let id = EdgeId::new(ids[i], ids[j]);
                        topo.synthetic.insert(id.key());
                    }
                }
            }
        }
        topo.rebuild_adjacency();
        topo
    }

    fn rebuild_adjacency(&mut self) {
        self.vertex_faces = vec![Vec::new(); self.positions.len()];
        self.edges.clear();
        self.edge_of.clear();
        for face in 0..self.faces.len() {
            let ids = self.faces[face];
            // 点扇先全部登记，再建边：边表可能跳过多边形对角线，但「点挂着这个面」永远成立。
            for &v in ids.iter() {
                self.vertex_faces[v as usize].push(face);
            }
            for k in 0..3 {
                let a = ids[k];
                let b = ids[(k + 1) % 3];
                let id = EdgeId::new(a, b);
                if self.synthetic.contains(&id.key()) {
                    // 四边面对角线：只参与点扇，不进边表（见 `from_mesh` 的说明）。
                    continue;
                }
                let index = match self.edge_of.get(&id.key()) {
                    Some(&index) => index,
                    None => {
                        self.edges.push(Edge {
                            id,
                            faces: Vec::new(),
                        });
                        self.edge_of.insert(id.key(), self.edges.len() - 1);
                        self.edges.len() - 1
                    }
                };
                self.edges[index].faces.push(face);
            }
            // 同一个点在同一面上可能出现两次（退化四边面），去重保留一次。
            for &v in ids.iter() {
                self.vertex_faces[v as usize].dedup();
            }
        }
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    pub fn faces(&self) -> &[[u32; 3]] {
        &self.faces
    }

    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    pub fn source_triangles(&self) -> &[usize] {
        &self.source_tri
    }

    pub fn position(&self, id: u32) -> Vec3 {
        self.positions[id as usize]
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// 某点上的面（点扇）。越界返回空切片。
    pub fn faces_of_vertex(&self, id: u32) -> &[usize] {
        self.vertex_faces
            .get(id as usize)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 某条边；不存在返回 `None`。
    pub fn edge(&self, id: EdgeId) -> Option<&Edge> {
        self.edge_of.get(&id.key()).map(|&i| &self.edges[i])
    }

    /// 面 `face` 的第 `k` 条边（`k ∈ 0..3`，边是 `(ids[k], ids[k+1])`）。
    pub fn face_edge(&self, face: usize, k: usize) -> EdgeId {
        let ids = self.faces[face];
        EdgeId::new(ids[k % 3], ids[(k + 1) % 3])
    }

    /// 面的外法线（按当前绕序；退化面返回零向量）。
    pub fn face_normal(&self, face: usize) -> Vec3 {
        let [a, b, c] = self.faces[face];
        let p0 = self.position(a);
        (self.position(b) - p0)
            .cross(self.position(c) - p0)
            .normalized_or_zero()
    }

    /// 面的重心。
    pub fn face_centroid(&self, face: usize) -> Vec3 {
        let [a, b, c] = self.faces[face];
        (self.position(a) + self.position(b) + self.position(c)) * (1.0 / 3.0)
    }

    /// 面的第 `k` 个角相对的两点里，除 `a`、`b` 之外的那个点（三角形专用）。
    pub fn opposite(&self, face: usize, a: u32, b: u32) -> Option<u32> {
        self.faces[face].iter().copied().find(|&v| v != a && v != b)
    }

    /// 这条边是不是边界（只挂 1 个面）或非流形（挂 3 个以上面）。
    pub fn is_boundary(&self, id: EdgeId) -> bool {
        self.edge(id).map(|e| e.faces.len() != 2).unwrap_or(true)
    }

    /// 面的第 `k` 条边是否落在 `selected`（选中面集合）之外——也就是挤出时要长侧壁的那条边。
    /// 两个相邻面都被选中时它是「内部边」，不涨侧壁。
    pub fn is_border_of(&self, face: usize, k: usize, selected: &[bool]) -> bool {
        let id = self.face_edge(face, k);
        match self.edge(id) {
            Some(edge) => edge
                .faces
                .iter()
                .filter(|&&f| *selected.get(f).unwrap_or(&false))
                .count()
                < 2,
            None => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::primitive::{cube, plane};

    #[test]
    fn cube_welds_24_corners_into_8_points_12_edges_6_faces() {
        let mesh = cube(1.0);
        assert_eq!(mesh.vertices().len(), 24);
        let topo = Topology::from_mesh(&mesh);
        assert_eq!(topo.vertex_count(), 8, "立方体只有 8 个点");
        assert_eq!(topo.edge_count(), 12, "立方体只有 12 条棱");
        assert_eq!(topo.face_count(), 12, "面 = 三角形（硬边口径）");
        for edge in topo.edges() {
            assert_eq!(edge.faces.len(), 2, "立方体每条棱都挂两个面");
        }
        // 每个角挂在 3 个四边面 = 6 个三角形上。但四边面三角化后，一条对角线只让两个角
        // 同时落在两块三角形里；处在「非对角」位置的那个角只落在 1 块里。所以点扇是 4~6。
        for v in 0..topo.vertex_count() {
            let n = topo.faces_of_vertex(v as u32).len();
            assert!((4..=6).contains(&n), "点扇面数异常：{n}");
        }
    }

    #[test]
    fn plane_is_one_quad_with_four_boundary_edges() {
        let topo = Topology::from_mesh(&plane(2.0, 0.0));
        assert_eq!(topo.vertex_count(), 4);
        assert_eq!(topo.edge_count(), 4, "四边面 = 4 条边；三角化的对角线不算棱");
        let boundary: Vec<_> = topo
            .edges()
            .iter()
            .filter(|e| topo.is_boundary(e.id))
            .map(|e| e.id)
            .collect();
        assert_eq!(boundary.len(), 4, "只有一圈是边界");
    }

    #[test]
    fn edge_id_is_undirected() {
        assert_eq!(EdgeId::new(3, 7), EdgeId::new(7, 3));
        let topo = Topology::from_mesh(&plane(1.0, 0.0));
        let any = topo.edges()[0].id;
        assert!(topo.edge(EdgeId::new(any.b, any.a)).is_some());
    }

    #[test]
    fn supports_table_matches_the_documented_domains() {
        // 这三行就是 `ops::mod` 里那张表的机器可读版。
        assert_eq!(crate::geom::ops::extrude::DOMAINS, Supports::new(true, true, true));
        assert_eq!(crate::geom::ops::bevel::DOMAINS, Supports::new(true, true, false));
        assert_eq!(crate::geom::ops::subdivide::DOMAINS, Supports::new(false, false, true));
        assert!(!crate::geom::ops::bevel::DOMAINS.has(Domain::Face), "没有倒角面");
    }
}
