// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**草图 `Sketch`**——编辑视图：共享顶点 + 多边形面表（CSR），坐标在**对象空间**。
//! 参数和返回：`Sketch::{cube, from_parts, from_mesh}`；`to_mesh()`；`positions()`/`positions_mut()`；
//!   `face(f)`/`face_count()`/`face_normal(f)`/`face_centroid(f)`；`revision()`。
//! 一般用法：`Sketch::cube(0.7)` 或 `Sketch::from_mesh(&mesh)?` 得到草图 → 选择/操作 → `to_mesh()` 出渲染副本。
//! 用在案例：`geom23-demo-editmod`
//! 公式：面法线用 Newell 法 `n = Σ p_i × p_{i+1}`（对非平面多边形也稳）；焊接键 = `round(p / WELD_EPS)`
//! 符号：p 位置；WELD_EPS = 1e-5 米（与 `ops::topology::WELD_EPS` 同一口径，单测钉住）
//! 核心思想：**两套视角，一个真值**。`Mesh` 是渲染容器（顶点按面复制、法线写死在顶点上），
//!   `Sketch` 是编辑视图（8 个共享顶点、6 个多边形面）。两者只经 `to_mesh` / `from_mesh` 转换，
//!   别处不许各写一份。
//!
//! ## 面表为什么是变长多边形（CSR）
//!
//! `poke` / `triangulate` 的产物是三角形面，`inset` 的产物可能是 n 边形——用 `[u32; 4]`
//! 存不下，第一天就撞墙。所以面表是 `face_start: Vec<u32>`（长 F+1）+ `face_verts: Vec<u32>`
//! （角表）：第 `f` 个面 = `face_verts[start[f]..start[f+1]]`。零分配遍历、cache 友好。
//!
//! ## 往返的边界（写清楚，不假装）
//!
//! - `to_mesh()` 对面**逐个复制顶点**（硬边法线），三角形/四边面会留四边面记录；**5 边以上**
//!   的面对扇形三角化、不留记录，所以 `from_mesh(to_mesh(s))` 只对 3/4 边的面是恒等。
//! - `from_mesh()` **不猜**四边面：没有四边面记录的三角形就各自成一个三角面。它不会把两个
//!   三角形合成一个四边面——那是 `tris_to_quads`，是另一个操作。

use std::collections::HashMap;

use geom23_core::math::Vec3;

use crate::geom::mesh::Mesh;
use crate::geom::ops::build::MeshBuilder;

/// 焊接容差（米）。与 `ops::topology::WELD_EPS` 同一口径（单测 `weld_eps_matches_ops` 钉住）。
pub const WELD_EPS: f32 = 1e-5;

/// 多边形面 id：草图面表里的下标。**一个四边面算 1 个面**，不是三角形下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub usize);

impl FaceId {
    pub fn index(self) -> usize {
        self.0
    }
}

/// 编辑草图：共享顶点 + 多边形面表（CSR）。
#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    positions: Vec<Vec3>,
    /// 长 F+1：第 f 个面 = `face_verts[face_start[f]..face_start[f + 1]]`。
    face_start: Vec<u32>,
    face_verts: Vec<u32>,
    /// 拓扑版本号：面表一变就 +1；只动位置（拖动）不变。
    revision: u32,
}

impl Sketch {
    /// 空草图（0 点 0 面）。
    pub fn empty() -> Self {
        Self {
            positions: Vec::new(),
            face_start: vec![0],
            face_verts: Vec::new(),
            revision: 0,
        }
    }

    /// 从「位置 + 面表」构造并校验。任何一条不成立返回 `None`（不修、不猜）：
    /// 面至少 3 个角、角下标不越界、同一面里相邻角不重复。
    pub fn from_parts(positions: Vec<Vec3>, faces: &[Vec<u32>]) -> Option<Self> {
        let n = positions.len() as u32;
        let corners: usize = faces.iter().map(Vec::len).sum();
        let mut face_start = Vec::with_capacity(faces.len() + 1);
        let mut face_verts = Vec::with_capacity(corners);
        face_start.push(0);
        for face in faces {
            if face.len() < 3 {
                return None;
            }
            for (k, &id) in face.iter().enumerate() {
                if id >= n {
                    return None;
                }
                if face[k] == face[(k + 1) % face.len()] {
                    return None;
                }
                face_verts.push(id);
            }
            face_start.push(face_verts.len() as u32);
        }
        Some(Self {
            positions,
            face_start,
            face_verts,
            revision: 0,
        })
    }

    /// 内部用：已经校验过的 CSR 直接装配（操作层按 `Counts` 预算填完就交给它）。
    pub(crate) fn from_csr(
        positions: Vec<Vec3>,
        face_start: Vec<u32>,
        face_verts: Vec<u32>,
        revision: u32,
    ) -> Self {
        Self {
            positions,
            face_start,
            face_verts,
            revision,
        }
    }

    /// 轴对齐立方体：中心在局部原点，六个面各朝一个轴（绕序见 `06`：从外面看逆时针）。
    ///
    /// 与案例里那份 `EditMesh::cube` 逐位一致——8 个共享顶点、6 个四边面。
    pub fn cube(half: f32) -> Self {
        let h = if half.is_finite() && half > 0.0 {
            half
        } else {
            0.5
        };
        let positions = vec![
            Vec3::new(-h, -h, -h),
            Vec3::new(h, -h, -h),
            Vec3::new(h, h, -h),
            Vec3::new(-h, h, -h),
            Vec3::new(-h, -h, h),
            Vec3::new(h, -h, h),
            Vec3::new(h, h, h),
            Vec3::new(-h, h, h),
        ];
        // −Z / −X / −Y 三面按「从外面看」排，不能照抄 + 面。
        let faces: [Vec<u32>; 6] = [
            vec![4, 5, 6, 7], // +Z
            vec![3, 2, 1, 0], // −Z
            vec![1, 2, 6, 5], // +X
            vec![4, 7, 3, 0], // −X
            vec![2, 3, 7, 6], // +Y
            vec![0, 1, 5, 4], // −Y
        ];
        Self::from_parts(positions, &faces).expect("立方体面表必须合法")
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    /// 拖动写回位置用：**只动位置、不动面表**，所以 `revision` 不变、拓扑缓存仍然有效。
    pub fn positions_mut(&mut self) -> &mut [Vec3] {
        &mut self.positions
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn face_count(&self) -> usize {
        self.face_start.len().saturating_sub(1)
    }

    /// 角总数 = Σ 每个面的角数（立方体 24，不是顶点数 8）。
    pub fn corner_count(&self) -> usize {
        self.face_verts.len()
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// 下一个版本号（操作产出新草图时用）。
    pub fn next_revision(&self) -> u32 {
        self.revision.wrapping_add(1)
    }

    /// 第 `f` 个面的角表（环序）。越界返回空切片。
    pub fn face(&self, f: usize) -> &[u32] {
        let (Some(&start), Some(&end)) = (self.face_start.get(f), self.face_start.get(f + 1))
        else {
            return &[];
        };
        &self.face_verts[start as usize..end as usize]
    }

    pub fn faces(&self) -> impl Iterator<Item = &[u32]> + '_ {
        (0..self.face_count()).map(move |f| self.face(f))
    }

    /// 面的外法线（Newell 法，对非平面多边形也稳）。退化面给零向量。
    pub fn face_normal(&self, f: usize) -> Vec3 {
        let c = self.face(f);
        if c.len() < 3 {
            return Vec3::ZERO;
        }
        let mut n = Vec3::ZERO;
        for k in 0..c.len() {
            let a = self.positions[c[k] as usize];
            let b = self.positions[c[(k + 1) % c.len()] as usize];
            n += a.cross(b);
        }
        n.normalized_or_zero()
    }

    /// 面的重心（角的位置平均）。越界或空面返回零向量。
    pub fn face_centroid(&self, f: usize) -> Vec3 {
        let c = self.face(f);
        if c.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for &id in c {
            sum += self.positions[id as usize];
        }
        sum * (1.0 / c.len() as f32)
    }

    /// 整份草图的中心（所有顶点平均）：给「朝外」提示用。
    pub fn centroid(&self) -> Vec3 {
        if self.positions.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for p in &self.positions {
            sum += *p;
        }
        sum * (1.0 / self.positions.len() as f32)
    }

    /// 展开成渲染用 `Mesh`：每个面复制角顶点、写死面法线（硬边）。
    ///
    /// 3/4 边的面会带上四边面记录（`from_mesh` 才能还原）；5 边以上扇形三角化、不留记录。
    /// 退化面（法线为零）由 `MeshBuilder` 丢掉。
    pub fn to_mesh(&self) -> Mesh {
        let mut builder = MeshBuilder::new();
        let mut points: Vec<Vec3> = Vec::with_capacity(4);
        for f in 0..self.face_count() {
            let c = self.face(f);
            if c.len() < 3 {
                continue;
            }
            points.clear();
            for &id in c {
                points.push(self.positions[id as usize]);
            }
            builder.face(&points);
        }
        builder.finish()
    }

    /// 从渲染网格还原草图：按 [`WELD_EPS`] 焊接顶点，面表优先取四边面记录，剩余三角形各自成面。
    ///
    /// **不猜四边面**（没有记录就不合成）。网格为空、或所有面都退化时返回 `None`。
    pub fn from_mesh(mesh: &Mesh) -> Option<Self> {
        if mesh.vertices().is_empty() || mesh.triangle_count() == 0 {
            return None;
        }
        let inv = 1.0 / WELD_EPS;
        let mut positions: Vec<Vec3> = Vec::new();
        let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
        let mut remap: Vec<u32> = Vec::with_capacity(mesh.vertices().len());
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

        // 每个三角形焊接后的三个角（退化/越界的丢掉），并建「排序三元组 → 三角形号」的索引。
        let mut tri_ids: Vec<Option<[u32; 3]>> = vec![None; mesh.triangle_count()];
        let mut tri_index: HashMap<[u32; 3], usize> = HashMap::new();
        for (t, slot) in tri_ids.iter_mut().enumerate() {
            let Some(raw) = mesh.indices().get(t * 3..t * 3 + 3) else {
                continue;
            };
            let mut ids = [0u32; 3];
            let mut ok = true;
            for (k, id) in ids.iter_mut().enumerate() {
                match remap.get(raw[k] as usize) {
                    Some(&welded) => *id = welded,
                    None => ok = false,
                }
            }
            if !ok || ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
                continue;
            }
            let mut key = ids;
            key.sort_unstable();
            tri_index.insert(key, t);
            *slot = Some(ids);
        }

        let mut covered = vec![false; mesh.triangle_count()];
        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(mesh.quad_count() + mesh.triangle_count());
        for quad in mesh.quads() {
            let ids: Option<Vec<u32>> = quad.iter().map(|&raw| remap.get(raw as usize).copied()).collect();
            let Some(ids) = ids else { continue };
            // 焊接后出现重复角 = 退化四边面，退回「两个三角形各自成面」。
            let mut dup = false;
            for i in 0..4 {
                for j in (i + 1)..4 {
                    if ids[i] == ids[j] {
                        dup = true;
                    }
                }
            }
            if dup {
                continue;
            }
            // 它的两块三角形都在 `indices` 里才算「这块四边面被覆盖」。
            let mut hits = 0;
            for skip in 0..4 {
                let mut key: Vec<u32> = ids
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(k, _)| *k != skip)
                    .map(|(_, v)| v)
                    .collect();
                key.sort_unstable();
                if let Some(&t) = tri_index.get(&[key[0], key[1], key[2]]) {
                    covered[t] = true;
                    hits += 1;
                }
            }
            if hits < 2 {
                continue;
            }
            faces.push(ids);
        }
        for (t, ids) in tri_ids.iter().enumerate() {
            if covered[t] {
                continue;
            }
            if let Some(ids) = ids {
                faces.push(ids.to_vec());
            }
        }
        if faces.is_empty() {
            return None;
        }

        // 压掉没人用的焊接点：`vertex_count()` 必须是「真正被面用到的点数」。
        let mut used: Vec<u32> = faces.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        let mut compact: HashMap<u32, u32> = HashMap::with_capacity(used.len());
        let mut kept: Vec<Vec3> = Vec::with_capacity(used.len());
        for (new, old) in used.iter().enumerate() {
            compact.insert(*old, new as u32);
            kept.push(positions[*old as usize]);
        }
        for face in &mut faces {
            for id in face.iter_mut() {
                *id = compact[id];
            }
        }
        Self::from_parts(kept, &faces)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::topology::WELD_EPS as OPS_WELD_EPS;

    #[test]
    fn weld_eps_matches_ops() {
        assert_eq!(WELD_EPS, OPS_WELD_EPS, "两套视角的焊接口径必须是同一个数");
    }

    #[test]
    fn cube_is_eight_points_six_faces_and_faces_point_outward() {
        let s = Sketch::cube(1.0);
        assert_eq!(s.vertex_count(), 8);
        assert_eq!(s.face_count(), 6);
        assert_eq!(s.corner_count(), 24);
        for f in 0..s.face_count() {
            assert_eq!(s.face(f).len(), 4);
            assert!(
                s.face_normal(f).dot(s.face_centroid(f)) > 0.0,
                "第 {f} 个面的绕序反了（法线朝内）"
            );
        }
    }

    #[test]
    fn to_mesh_is_hard_edged_and_keeps_quad_records() {
        let mesh = Sketch::cube(1.0).to_mesh();
        assert_eq!(mesh.vertices().len(), 24, "硬边：每面各一份顶点");
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.quad_count(), 6);
        assert_eq!(mesh.face_count(), 6);
    }

    #[test]
    fn from_parts_rejects_broken_tables() {
        let p = vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
        assert!(Sketch::from_parts(p.clone(), &[vec![0, 1, 2]]).is_some());
        assert!(Sketch::from_parts(p.clone(), &[vec![0, 1]]).is_none(), "少于三角");
        assert!(Sketch::from_parts(p.clone(), &[vec![0, 1, 9]]).is_none(), "越界");
        assert!(Sketch::from_parts(p, &[vec![0, 0, 1]]).is_none(), "相邻重复");
    }

    /// 两张网格「看起来是同一个」：三角形索引、四边面记录、每个顶点的位置都一致。
    ///
    /// 不比顶点 id 顺序——`from_mesh` 按「面里第一次出现」重排顶点，编号本来就会变，
    /// 但面序与每面的角序保持不变，所以逐面比位置就够了。
    fn same_mesh(a: &Mesh, b: &Mesh) -> bool {
        a.indices() == b.indices()
            && a.quads() == b.quads()
            && a.vertices().len() == b.vertices().len()
            && a.vertices()
                .iter()
                .zip(b.vertices())
                .all(|(x, y)| x.position() == y.position())
    }

    #[test]
    fn round_trip_is_identity_for_quads_and_triangles() {
        let s = Sketch::cube(1.0);
        let back = Sketch::from_mesh(&s.to_mesh()).expect("立方体必须能还原");
        assert_eq!(back.vertex_count(), s.vertex_count());
        assert_eq!(back.face_count(), s.face_count());
        assert!(same_mesh(&back.to_mesh(), &s.to_mesh()), "往返之后几何必须一模一样");

        // 一块三角形面的草图：往返也必须是同一份几何（三角形面原样回来）。
        let tri = Sketch::from_parts(vec![Vec3::ZERO, Vec3::X, Vec3::Y], &[vec![0, 1, 2]]).unwrap();
        let back = Sketch::from_mesh(&tri.to_mesh()).unwrap();
        assert_eq!(back.face_count(), 1);
        assert!(same_mesh(&back.to_mesh(), &tri.to_mesh()));
    }

    #[test]
    fn from_mesh_prefers_quad_records() {
        // `primitive::plane` 带一块四边面记录：还原出来是 1 个四边面，不是 2 个三角形。
        let plane = crate::geom::primitive::plane(1.0, 0.0);
        let s = Sketch::from_mesh(&plane).unwrap();
        assert_eq!(s.face_count(), 1);
        assert_eq!(s.face(0).len(), 4);
        assert_eq!(s.vertex_count(), 4);
    }

    #[test]
    fn without_quad_records_each_triangle_is_a_face() {
        // 同样的几何，但把四边面记录抽掉（纯三角汤）：两个三角面各自成面，不许猜着合成四边面。
        let plane = crate::geom::primitive::plane(1.0, 0.0);
        let soup = Mesh::from_triangles(plane.vertices().to_vec(), plane.indices().to_vec());
        let s = Sketch::from_mesh(&soup).unwrap();
        assert_eq!(s.face_count(), 2, "没有四边面记录就是两个三角面");
        assert_eq!(s.vertex_count(), 4, "两个三角形共用 4 个点");
    }

    #[test]
    fn empty_mesh_has_no_sketch() {
        assert!(Sketch::from_mesh(&Mesh::empty()).is_none());
        assert_eq!(Sketch::empty().face_count(), 0);
    }
}
