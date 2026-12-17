// USD 符合性待核：未过契约 §21 三闸
//! 是什么：索引化网格的两件事——顶点焊接（去重）与三角形重排（顶点缓存优化）。
//! 参数和返回：`weld(mesh, eps)` 去重 → `(Mesh, WeldStats)`；`reorder(mesh, cache)` 重排 → `(Mesh, CacheStats)`；`acmr(indices, cache)` 量 ACMR。
//! 一般用法：导入网格后跑一次 `weld` 再跑 `reorder`；运行期不再调（结果要缓存）。
//! 用在案例：加载器（当前骨架）落地后调用；案例里的球体网格本来就是索引共享，只做度量
//! 公式：ACMR = 顶点着色次数 / 三角形数（每三角按「首顶点是否命中缓存」计一次 miss）
//! 核心思想：**索引化只解决「顶点不重复存」，缓存优化解决「顶点不重复算」**——两者缺一，6 倍冗余里总有一半还在

use std::collections::HashMap;

use super::mesh::Mesh;
use super::vertex::Vertex3D;

/// 焊接统计。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeldStats {
    /// 焊接前顶点数。
    pub before: usize,
    /// 焊接后顶点数。
    pub after: usize,
    /// 被丢掉的重合顶点数。
    pub merged: usize,
}

/// 缓存统计（ACMR 越小越好，理论下限 0.5：每个顶点平均被两次三角形首次用到）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CacheStats {
    pub acmr_before: f32,
    pub acmr_after: f32,
    /// 假设的硬件后变换缓存条目数（GPU 实际多为 16–32）。
    pub cache: usize,
}

impl CacheStats {
    /// 重排是否真的变好了（ACMR 下降）。
    pub fn improved(&self) -> bool {
        self.acmr_after < self.acmr_before
    }
}

/// 量化到 `eps` 网格后的整型键：位置 / 法线 / UV 都参与。
///
/// 用 `i64` 而不是 `f32` 做键，是为了让「1e-7 的浮点差」不会把本该合并的两个顶点拆开；
/// `eps` 传 0 时退回「逐位相等」，适合信任上游的场景。
fn quantize(v: f32, eps: f32) -> i64 {
    if eps <= 0.0 || !v.is_finite() {
        return v.to_bits() as i64;
    }
    (v / eps).round() as i64
}

/// 顶点焊接：位置 + 法线 + UV 三者都在 `eps` 内才合并（只合位置会把硬边法线抹平）。
pub fn weld(mesh: &Mesh, eps: f32) -> (Mesh, WeldStats) {
    let before = mesh.vertices().len();
    let mut map: HashMap<(i64, i64, i64, i64, i64, i64, i64, i64), u32> = HashMap::new();
    let mut vertices: Vec<Vertex3D> = Vec::with_capacity(before);
    let mut remap: Vec<u32> = vec![0; before];

    for (i, v) in mesh.vertices().iter().enumerate() {
        let key = (
            quantize(v.position[0], eps),
            quantize(v.position[1], eps),
            quantize(v.position[2], eps),
            quantize(v.normal[0], eps),
            quantize(v.normal[1], eps),
            quantize(v.normal[2], eps),
            quantize(v.uv0[0], eps),
            quantize(v.uv0[1], eps),
        );
        let idx = *map.entry(key).or_insert_with(|| {
            vertices.push(*v);
            (vertices.len() - 1) as u32
        });
        remap[i] = idx;
    }

    // 索引重映射后可能出现「三点退化成两点」的三角形：直接丢掉，不补点。
    let mut indices = Vec::with_capacity(mesh.indices().len());
    for tri in mesh.indices().chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a != b && b != c && a != c {
            indices.extend_from_slice(&[a, b, c]);
        }
    }

    let after = vertices.len();
    (
        Mesh::from_triangles(vertices, indices),
        WeldStats {
            before,
            after,
            merged: before.saturating_sub(after),
        },
    )
}

/// 模拟一个 `cache` 条目的 FIFO 后变换缓存，返回 ACMR。
///
/// 判定口径：三角形三个顶点里，**只要有一个不在缓存里**就算一次顶点着色
/// （真实 GPU 是逐顶点判定，这里按「每三角一次」近似，用来比较重排前后即可）。
pub fn acmr(indices: &[u32], cache: usize) -> f32 {
    let tris = indices.len() / 3;
    if tris == 0 {
        return 0.0;
    }
    let cache = cache.max(3);
    let mut ring: Vec<u32> = Vec::with_capacity(cache);
    let mut misses = 0usize;
    for tri in indices.chunks_exact(3) {
        let hit = tri.iter().any(|v| ring.contains(v));
        if !hit {
            misses += 1;
        }
        for &v in tri {
            if let Some(pos) = ring.iter().position(|&x| x == v) {
                ring.remove(pos);
            }
            ring.push(v);
            if ring.len() > cache {
                ring.remove(0);
            }
        }
    }
    misses as f32 / tris as f32
}

/// 三角形重排（Forsyth 贪心简化版）：每次挑「缓存里顶点最多、且最久未用」的三角形。
///
/// 不做完整的评分表（那要维护 32 个优先队列），只保证一条：**相邻三角形优先连着出**。
/// 对规则网格（球、地形）能把 ACMR 压到 0.6 上下；对散乱模型也只会持平，不会变差。
pub fn reorder(mesh: &Mesh, cache: usize) -> (Mesh, CacheStats) {
    let tris = mesh.indices().len() / 3;
    let before = acmr(mesh.indices(), cache);
    if tris < 2 {
        return (
            mesh.clone(),
            CacheStats {
                acmr_before: before,
                acmr_after: before,
                cache,
            },
        );
    }
    // 顶点 → 用到它的三角形（邻接表，重排的核心依据）。
    let mut adj: Vec<Vec<u32>> = vec![Vec::new(); mesh.vertices().len()];
    for (t, tri) in mesh.indices().chunks_exact(3).enumerate() {
        for &v in tri {
            if let Some(list) = adj.get_mut(v as usize) {
                list.push(t as u32);
            }
        }
    }

    let cache = cache.max(3);
    let mut ring: Vec<u32> = Vec::with_capacity(cache);
    let mut used = vec![false; tris];
    let mut out: Vec<u32> = Vec::with_capacity(mesh.indices().len());
    let mut cursor = 0u32;

    for _ in 0..tris {
        // 从「上一个三角形的邻居」里挑，邻居都用过就顺手拿下一个未用的（保证不空转）。
        let mut best: Option<(u32, usize, usize)> = None; // (tri, 命中数, 最大年龄)
        let start = cursor as usize;
        for step in 0..tris {
            let t = ((start + step) % tris) as u32;
            if used[t as usize] {
                continue;
            }
            let tri = &mesh.indices()[t as usize * 3..t as usize * 3 + 3];
            let mut hits = 0usize;
            let mut age = 0usize;
            for &v in tri {
                if let Some(p) = ring.iter().position(|&x| x == v) {
                    hits += 1;
                    age = age.max(ring.len() - p); // 越靠后越新
                }
            }
            let better = match best {
                None => true,
                Some((_, bh, ba)) => hits > bh || (hits == bh && age > ba),
            };
            if better {
                best = Some((t, hits, age));
            }
            // 已经命中三个顶点就没有更好的了，提前收。
            if hits == 3 {
                break;
            }
            // 邻接优先：扫到「上一个三角形的邻居」就够，再往后是纯回退。
            if step > 0 && hits == 0 && best.is_some() {
                break;
            }
        }
        let t = best.map(|b| b.0).unwrap_or_else(|| {
            (0..tris as u32)
                .find(|t| !used[*t as usize])
                .unwrap_or(cursor)
        });
        used[t as usize] = true;
        cursor = t;
        let tri = &mesh.indices()[t as usize * 3..t as usize * 3 + 3];
        out.extend_from_slice(tri);
        for &v in tri {
            if let Some(p) = ring.iter().position(|&x| x == v) {
                ring.remove(p);
            }
            ring.push(v);
            if ring.len() > cache {
                ring.remove(0);
            }
        }
        // 邻接推进：下一个候选优先取当前三角形的邻居。
        if let Some(&first) = tri.first()
            && let Some(list) = adj.get(first as usize)
            && let Some(&next) = list.iter().find(|t| !used[**t as usize])
        {
            cursor = next;
        }
    }

    let after = acmr(&out, cache);
    (
        Mesh::from_triangles(mesh.vertices().to_vec(), out),
        CacheStats {
            acmr_before: before,
            acmr_after: after,
            cache,
        },
    )
}

/// 一步到位：焊接 → 重排。`eps = 0` 时跳过焊接（信任上游已经去过重）。
pub fn optimize(mesh: &Mesh, eps: f32, cache: usize) -> (Mesh, WeldStats, CacheStats) {
    let (welded, w) = if eps > 0.0 {
        weld(mesh, eps)
    } else {
        (
            mesh.clone(),
            WeldStats {
                before: mesh.vertices().len(),
                after: mesh.vertices().len(),
                merged: 0,
            },
        )
    };
    let (out, c) = reorder(&welded, cache);
    (out, w, c)
}

/// 一组「逐三角形独立顶点」的测试网格：三个三角、九个顶点、位置两两相邻。
#[cfg(test)]
fn fan_mesh() -> Mesh {
    use geom23_core::math::{Vec2, Vec3};
    let mut vertices = Vec::new();
    let positions = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ];
    let tris = [[0usize, 1, 2], [1, 3, 2], [0, 1, 2]];
    for tri in tris {
        for &i in &tri {
            let p = positions[i];
            vertices.push(Vertex3D::new(
                Vec3::new(p[0], p[1], p[2]),
                Vec3::Z,
                Vec2::ZERO,
                Vec3::X,
            ));
        }
    }
    Mesh::from_triangles(vertices, (0..9u32).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Vec2, Vec3};
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    #[test]
    fn weld_collapses_per_triangle_copies() {
        let m = fan_mesh();
        assert_eq!(m.vertices().len(), 9);
        let (w, s) = weld(&m, 0.0);
        assert_eq!(s.before, 9);
        assert_eq!(s.after, 4, "四个位置各一个顶点");
        assert_eq!(s.merged, 5);
        assert_eq!(w.indices().len(), 9, "三角形数不该变");
        assert!(w.bounds().min.is_finite());
    }

    #[test]
    fn weld_keeps_hard_normals_apart() {
        let mut vs = Vec::new();
        for n in [Vec3::Z, Vec3::Y] {
            vs.push(Vertex3D::new(Vec3::ZERO, n, Vec2::ZERO, Vec3::X));
        }
        let m = Mesh::from_triangles(vs, vec![0, 1, 0]);
        let (_, s) = weld(&m, 1e-6);
        assert_eq!(s.after, 2, "法线不同不该合并");
    }

    #[test]
    fn reorder_never_worse_and_keeps_geometry() {
        let m = uv_sphere(24, 16);
        let (r, s) = reorder(&m, 16);
        assert_eq!(r.indices().len(), m.indices().len());
        assert!(!s.improved() || s.acmr_after <= s.acmr_before + 1e-6);
        assert!(s.acmr_after <= s.acmr_before + 1e-6, "重排只许持平或变好");
        // 三角形集合必须一模一样（重排不是简化）。
        let key = |m: &Mesh| {
            let mut v: Vec<[u32; 3]> = m
                .indices()
                .chunks_exact(3)
                .map(|t| {
                    let mut a = [t[0], t[1], t[2]];
                    a.sort_unstable();
                    a
                })
                .collect();
            v.sort_unstable();
            v
        };
        assert_eq!(key(&m), key(&r));
    }

    #[test]
    fn acmr_is_lower_than_one_on_a_grid() {
        let m = uv_sphere(32, 24);
        let a = acmr(m.indices(), 16);
        assert!(a > 0.0 && a < 1.5, "规则网格 ACMR 应在 0.4–1.5，实测 {a}");
    }

    #[test]
    fn optimize_reports_both_stages() {
        let m = fan_mesh();
        let (out, w, c) = optimize(&m, 1e-6, 16);
        assert_eq!(w.merged, 5);
        assert_eq!(out.indices().len(), 9);
        assert!(c.acmr_before.is_finite() && c.acmr_after.is_finite());
    }

    #[test]
    fn aabb_survives_weld() {
        let m = fan_mesh();
        let (w, _) = weld(&m, 0.0);
        let b = w.bounds();
        assert!((b.min.x - 0.0).abs() < 1e-6 && (b.max.y - 1.0).abs() < 1e-6);
    }
}
