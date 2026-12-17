// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Meshlet（cluster）——把网格切成「≤64 顶点 / ≤126 三角形」的小簇，每簇带外接盒与法线锥。
//! 参数和返回：`build(mesh, 64, 126)` → `Vec<Meshlet>`；`Meshlet::backfacing(view)` 判断整簇背面。
//! 一般用法：一簇一次 draw（indirect），簇级做视锥 + 背面剔除；GPU-driven 只上传「活着的簇」。
//! 用在案例：暂无（案例球体一万面，一簇装得下，走了 object 级剔除 + LOD）
//! 公式：法线锥 cull 条件 dot(cone_axis, 指向相机) ≤ −sin(半角)；半角 = 簇内法线与轴的最大夹角。
//! 半角 ≥ 90°（`cone_cos <= 0`）时不存在可保证整簇背对的视角，直接不剔。
//! 核心思想：**126 三角刚好是 GPU 一个 wave 的量级**——簇是「剔除」和「并行」共同的最小单位

use geom23_core::math::{Aabb3, Vec3};

use super::mesh::Mesh;

/// 单簇上限：顶点 64（一个 half-wave）、三角形 126（顶点 64 时三角上限的经典取值）。
pub const MAX_VERTS: usize = 64;
/// 单簇三角形上限。
pub const MAX_TRIS: usize = 126;

/// 一簇：顶点用**全局顶点号**（不再复制顶点数据），三角形用**簇内局部号**（`u8` 存得下）。
#[derive(Clone, Debug, PartialEq)]
pub struct Meshlet {
    /// 本簇引用的全局顶点号，`len() <= MAX_VERTS`。
    pub vertices: Vec<u32>,
    /// 本簇三角形，局部顶点号，`len() = 3 × 三角形数`，每项 `< vertices.len()`。
    pub triangles: Vec<u8>,
    /// 本簇外接盒（网格空间）。
    pub aabb: Aabb3,
    /// 法线锥轴（单位向量，面积加权平均法线）。
    pub cone_axis: [f32; 3],
    /// 法线锥半角余弦（`1.0` = 全平行）。
    pub cone_cos: f32,
    /// 本簇三角形在**原始全局索引缓冲**中的起始索引（按索引顺序贪心切簇，
    /// 故每簇占一段连续的 `index_count` 个索引）。
    ///
    /// 用全量交错顶点缓冲 + `glDrawElements(first_index, index_count, …)`
    /// 即可只画本簇；`triangles` 里的局部号只在紧凑顶点（重排）路径下使用。
    /// 紧凑/重排后的索引布局由 G2 的 `batch.rs`/`vertex_compact.rs` 决定，
    /// 见 `temporary_files/round3/G1_to_G2.md` 第 2 条。
    pub index_start: u32,
}

impl Meshlet {
    /// 三角形数。
    pub fn triangle_count(&self) -> usize {
        self.triangles.len() / 3
    }

    /// 背面剔除：给定「从簇指向相机」的方向（单位向量），整簇是否完全背对相机。
    ///
    /// 用 `cone_cos` 推半角，判据是 `dot(axis, view) <= -sin(half_angle)`——
    /// **保守**：只要有一个三角形的法线朝着相机，就不剔除（宁多画，不误剔）。
    ///
    /// `cone_cos <= 0`（半角 ≥ 90°）时直接返回 `false`：此时 `90°+半角 >= 180°`，
    /// 不存在「整簇背对」的视角；旧式 `-sin` 判据在 `cos<0` 时会把
    /// `θ ∈ [180°-α, 180°]` 的簇错剔，正对相机的法线被丢掉。
    pub fn backfacing(&self, view: Vec3) -> bool {
        let axis = Vec3::new(self.cone_axis[0], self.cone_axis[1], self.cone_axis[2]);
        if axis.length_squared() < 1e-12 {
            return false;
        }
        let cos = self.cone_cos.clamp(-1.0, 1.0);
        // 半角 ≥ 90°：锥覆盖超过一个半球，任何方向都不能保证整簇背对，宁多画。
        if cos <= 0.0 {
            return false;
        }
        let sin = (1.0 - cos * cos).max(0.0).sqrt();
        axis.dot(view) <= -sin
    }

    /// 视锥剔除用的外接球（中心 + 半径）。
    pub fn bounding_sphere(&self) -> (Vec3, f32) {
        (self.aabb.center(), self.aabb.size().length() * 0.5)
    }

    /// 本簇在原始索引缓冲中的连续绘制区间 `(first_index, index_count)`。
    ///
    /// `index_count` 等于 `triangles.len()`（每三角形 3 个索引）。贪心切簇按
    /// 索引顺序进行，区间彼此相邻且覆盖全部索引；这是簇级 indexed draw /
    /// indirect 命令的最小接口（#50）。注意它只对**未重排的全量索引缓冲**成立；
    /// 若上游做了顶点/索引重排，需由重排方同步更新 `index_start`。
    pub fn index_range(&self) -> (u32, u32) {
        (self.index_start, self.triangles.len() as u32)
    }

    /// 把本簇重排成一份**独立的小网格**：顶点表只留本簇引用的那些，索引改簇内局部号。
    ///
    /// 参数：`mesh` 是切簇时的原始网格（`build()` 的入参）。
    /// 返回：簇自己的 `Mesh`，顶点数 = `self.vertices.len()`（≤ [`MAX_VERTS`]），
    ///   三角形数 = `self.triangles.len() / 3`。位置 / 法线 / UV / 切线原样搬，不做任何生成。
    ///
    /// 为什么需要它：执行层按「一条提交 = 一份顶点缓冲」摊平上传时，簇若共用整份大顶点表，
    /// 每条提交都会把整表复制一遍。一个 25 万顶点的网格切成 4000 簇，就是
    /// `4000 × 25 万 × 48 B ≈ 48 GB/帧`——实测首帧 19.5 秒、之后靠 GPU 侧缓存才回到 50 ms。
    /// 重排后上传量是 `4000 × 64 × 48 B ≈ 12 MB`，量级差三个数量级。
    ///
    /// 与 [`Self::index_range`] 的关系：那个方法给「共享顶点缓冲 + 簇区间索引」的执行层用；
    /// 这个方法给「每条提交自带顶点表」的执行层用。两者互斥，按执行层能力选一个。
    pub fn to_mesh(&self, mesh: &Mesh) -> Mesh {
        let src = mesh.vertices();
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for &g in &self.vertices {
            vertices.push(src[g as usize]);
        }
        let mut indices = Vec::with_capacity(self.triangles.len());
        for &local in &self.triangles {
            indices.push(local as u32);
        }
        Mesh::from_triangles(vertices, indices)
    }
}

/// 切簇：按索引顺序贪心装簇，装不下就开新簇。
///
/// 依赖上游**已经排过三角形顺序**（`optimize::reorder`）：顺序乱的话同一簇的顶点会很分散，
/// 簇包围盒虚大、剔除全失效——这是 meshlet 管线的第一个硬前提。
pub fn build(mesh: &Mesh, max_verts: usize, max_tris: usize) -> Vec<Meshlet> {
    let max_verts = max_verts.clamp(3, 255);
    let max_tris = max_tris.clamp(1, 255);
    let mut out: Vec<Meshlet> = Vec::new();
    let mut cur = Meshlet {
        vertices: Vec::new(),
        triangles: Vec::new(),
        aabb: Aabb3::EMPTY,
        cone_axis: [0.0; 3],
        cone_cos: 1.0,
        index_start: 0,
    };

    let flush = |m: Meshlet, out: &mut Vec<Meshlet>| {
        if !m.triangles.is_empty() {
            out.push(m);
        }
    };

    for (tri_index, tri) in mesh.indices().chunks_exact(3).enumerate() {
        // 本三角形在全局索引缓冲中的起始下标（每三角形 3 个索引）。
        let tri_first_index = (tri_index * 3) as u32;
        // 先算「加进来要多几个顶点」。
        let mut add = 0usize;
        for &g in tri {
            if !cur.vertices.contains(&g) {
                add += 1;
            }
        }
        if cur.triangle_count() + 1 > max_tris || cur.vertices.len() + add > max_verts {
            flush(std::mem::replace(&mut cur, Meshlet {
                vertices: Vec::new(),
                triangles: Vec::new(),
                aabb: Aabb3::EMPTY,
                cone_axis: [0.0; 3],
                cone_cos: 1.0,
                // 新簇从当前三角形开始；被 flush 的旧簇保留自己的起始值。
                index_start: tri_first_index,
            }), &mut out);
        }
        let mut local = [0u8; 3];
        for (k, &g) in tri.iter().enumerate() {
            let slot = match cur.vertices.iter().position(|&x| x == g) {
                Some(p) => p,
                None => {
                    cur.vertices.push(g);
                    let p = Vec3::from(mesh.vertices()[g as usize].position);
                    cur.aabb.expand(p);
                    cur.vertices.len() - 1
                }
            };
            local[k] = slot as u8;
        }
        cur.triangles.extend_from_slice(&local);
    }
    flush(cur, &mut out);

    // 每个簇补锥：轴 = 面积加权平均法线，cos = 簇内最小（最偏的）三角形法线与轴的点积。
    for m in &mut out {
        let mut sum = Vec3::ZERO;
        for t in m.triangles.chunks_exact(3) {
            let g = [
                m.vertices[t[0] as usize],
                m.vertices[t[1] as usize],
                m.vertices[t[2] as usize],
            ];
            let p0 = Vec3::from(mesh.vertices()[g[0] as usize].position);
            let p1 = Vec3::from(mesh.vertices()[g[1] as usize].position);
            let p2 = Vec3::from(mesh.vertices()[g[2] as usize].position);
            sum += (p1 - p0).cross(p2 - p0);
        }
        let axis = sum.try_normalized().unwrap_or(Vec3::ZERO);
        m.cone_axis = axis.to_array();
        let mut cos_min = 1.0f32;
        if axis.length_squared() > 1e-12 {
            for t in m.triangles.chunks_exact(3) {
                let g = [
                    m.vertices[t[0] as usize],
                    m.vertices[t[1] as usize],
                    m.vertices[t[2] as usize],
                ];
                let p0 = Vec3::from(mesh.vertices()[g[0] as usize].position);
                let p1 = Vec3::from(mesh.vertices()[g[1] as usize].position);
                let p2 = Vec3::from(mesh.vertices()[g[2] as usize].position);
                if let Some(n) = (p1 - p0).cross(p2 - p0).try_normalized() {
                    cos_min = cos_min.min(n.dot(axis));
                }
            }
        }
        m.cone_cos = cos_min.clamp(-1.0, 1.0);
    }
    out
}

/// 用默认上限切簇。
pub fn build_default(mesh: &Mesh) -> Vec<Meshlet> {
    build(mesh, MAX_VERTS, MAX_TRIS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    fn quad() -> Mesh {
        use crate::geom::vertex::Vertex3D;
        use geom23_core::math::Vec2;
        let v = |x: f32, y: f32| {
            Vertex3D::new(Vec3::new(x, y, 0.0), Vec3::Z, Vec2::ZERO, Vec3::X)
        };
        Mesh::from_triangles(
            vec![v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)],
            vec![0, 1, 2, 0, 2, 3],
        )
    }

    #[test]
    fn every_triangle_lands_in_exactly_one_meshlet() {
        let m = uv_sphere(32, 24);
        let mesh_vertex_count = m.vertices().len();
        let ms = build_default(&m);
        let total: usize = ms.iter().map(|m| m.triangle_count()).sum();
        assert_eq!(total, m.indices().len() / 3);
        for m in &ms {
            assert!(m.vertices.len() <= MAX_VERTS);
            assert!(m.triangle_count() <= MAX_TRIS);
            assert_eq!(m.triangles.len() % 3, 0);
            for &l in &m.triangles {
                assert!((l as usize) < m.vertices.len(), "局部号越界");
            }
            for &g in &m.vertices {
                assert!((g as usize) < mesh_vertex_count, "全局顶点号越界");
            }
        }
    }

    #[test]
    fn index_ranges_are_contiguous_and_partition_the_buffer() {
        let m = uv_sphere(20, 14);
        let total_indices = m.indices().len() as u32;
        let ms = build_default(&m);
        let mut cursor = 0u32;
        for cl in &ms {
            let (first, count) = cl.index_range();
            assert_eq!(first, cursor, "簇区间必须首尾相接且按索引顺序");
            assert_eq!(count, cl.triangles.len() as u32);
            assert_eq!(count, cl.triangle_count() as u32 * 3);
            cursor += count;
        }
        assert_eq!(cursor, total_indices, "所有索引恰好被覆盖一次");
        // 第一簇从 0 开始；非空网格的首簇 count>0。
        assert_eq!(ms[0].index_range().0, 0);
        assert!(ms[0].index_range().1 > 0);
    }

    #[test]
    fn meshlet_aabb_contains_its_vertices() {
        let m = uv_sphere(16, 12);
        for ms in build_default(&m) {
            for &g in &ms.vertices {
                let p = Vec3::from(m.vertices()[g as usize].position);
                assert!(ms.aabb.contains(p));
            }
        }
    }

    #[test]
    fn backfacing_culls_from_behind_and_keeps_from_front() {
        let m = quad();
        let ms = build_default(&m);
        assert_eq!(ms.len(), 1);
        assert!(!ms[0].backfacing(Vec3::Z), "从 +Z 看，法线朝我，不该剔");
        assert!(ms[0].backfacing(-Vec3::Z), "从 -Z 看应整簇背面剔除");
    }

    #[test]
    fn backfacing_never_culls_when_half_angle_over_90_degrees() {
        // cone_cos = -0.3 → 半角约 107.5°（>90°），锥覆盖超过一个半球，
        // 任何观察方向都不能保证整簇背对。旧实现的 `-sin` 判据在 view=-axis
        // （θ=180°）时仍会返回 true，把正对相机的法线丢掉。
        let m = Meshlet {
            vertices: vec![0, 1, 2, 3],
            triangles: vec![0, 1, 2, 2, 1, 3],
            aabb: Aabb3::new(Vec3::splat(-0.5), Vec3::splat(0.5)),
            cone_axis: [0.0, 0.0, 1.0],
            cone_cos: -0.3,
            index_start: 0,
        };
        let views = [
            Vec3::Z,
            -Vec3::Z,
            Vec3::X,
            -Vec3::X,
            Vec3::new(0.7, 0.0, 0.7).normalized_or_zero(),
            Vec3::new(-0.7, 0.0, -0.7).normalized_or_zero(),
        ];
        for view in views {
            assert!(
                !m.backfacing(view),
                "半角>90° 的簇不应被剔，view={:?}",
                view
            );
        }
    }

    #[test]
    fn cap_respected_for_small_limits() {
        let m = uv_sphere(16, 12);
        let ms = build(&m, 16, 20);
        assert!(ms.len() > 1);
        for x in &ms {
            assert!(x.vertices.len() <= 16);
            assert!(x.triangle_count() <= 20);
        }
    }

    #[test]
    fn cone_cos_in_range() {
        let m = uv_sphere(8, 6);
        for ms in build_default(&m) {
            assert!(ms.cone_cos >= -1.0 && ms.cone_cos <= 1.0);
        }
    }
}
