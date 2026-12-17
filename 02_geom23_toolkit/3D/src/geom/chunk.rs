// USD 符合性待核：未过契约 §21 三闸
//! 是什么：三角形分块（spatial chunk）——把网格按空间网格切成若干连续索引段。
//! 参数和返回：`chunk(mesh, cells)` → `(Vec<u32> 重排后的索引, Vec<Chunk>)`；`Chunk { aabb, first, count }` 是索引段。
//! 一般用法：导入后切一次，之后**逐块做视锥/遮挡剔除与 LOD**，剔除粒度从「整个物体」降到「一格」。
//! 用在案例：案例里的球体只有一万面，用不上分块；上亿面资产（地形/建筑群）必须走这条
//! 公式：格子坐标 = floor((centroid - bounds.min) / (size / cells))，每格一个桶
//! 核心思想：**分块不是为了少画，而是为了让「不画」这件事有可比较的单位**——不分块就只剩物体级剔除

use geom23_core::math::Aabb3;

use super::mesh::Mesh;

/// 一个块：`indices[first*3 .. (first+count)*3]` 是它覆盖的三角形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chunk {
    /// 本块三角形索引并集的外接盒（世界空间，未变换）。
    pub aabb: Aabb3,
    /// 在本块序列里的起始三角形号（不是顶点号）。
    pub first: u32,
    /// 三角形个数。
    pub count: u32,
}

impl Chunk {
    /// 本块的三角形号区间（半开）。
    pub fn range(&self) -> std::ops::Range<usize> {
        self.first as usize..(self.first + self.count) as usize
    }
}

/// 按空间网格切块：**索引会被重排**（同一格的三角形连续），返回新索引与块表。
///
/// `cells` 是每个轴向上的格数（`cells = 1` 等价于整块，`cells = 8` 是最多 512 格）。
/// 空桶不产出块——块表里不会出现 `count = 0` 的条目（画空块纯属浪费 draw call）。
pub fn chunk(mesh: &Mesh, cells: u32) -> (Vec<u32>, Vec<Chunk>) {
    let tris = mesh.indices().len() / 3;
    if tris == 0 {
        return (Vec::new(), Vec::new());
    }
    let cells = cells.clamp(1, 64) as usize;
    let bounds = mesh.bounds();
    let size = bounds.size();
    // 退化轴（平面网格的某一轴厚 0）也要有格子，否则除零。
    let step = geom23_core::math::Vec3::new(
        (size.x / cells as f32).max(1e-6),
        (size.y / cells as f32).max(1e-6),
        (size.z / cells as f32).max(1e-6),
    );

    let cell_of = |p: [f32; 3]| -> usize {
        let ix = (((p[0] - bounds.min.x) / step.x) as usize).min(cells - 1);
        let iy = (((p[1] - bounds.min.y) / step.y) as usize).min(cells - 1);
        let iz = (((p[2] - bounds.min.z) / step.z) as usize).min(cells - 1);
        (iz * cells + iy) * cells + ix
    };

    // 一遍扫描：先算每个三角形的格号。
    let mut bucket = vec![usize::MAX; tris];
    for (t, tri) in mesh.indices().chunks_exact(3).enumerate() {
        let mut cx = 0.0;
        let mut cy = 0.0;
        let mut cz = 0.0;
        for &i in tri {
            let p = mesh.vertices()[i as usize].position;
            cx += p[0];
            cy += p[1];
            cz += p[2];
        }
        bucket[t] = cell_of([cx / 3.0, cy / 3.0, cz / 3.0]);
    }

    // 计数排序：按格号把三角形排成连续段（格号升序 = 空间局部性）。
    let n_cells = cells * cells * cells;
    let mut counts = vec![0u32; n_cells];
    for &b in &bucket {
        counts[b] += 1;
    }
    let mut starts = vec![0u32; n_cells + 1];
    for i in 0..n_cells {
        starts[i + 1] = starts[i] + counts[i];
    }
    let mut write = starts.clone();
    let mut out = vec![0u32; tris * 3];
    for (t, tri) in mesh.indices().chunks_exact(3).enumerate() {
        let b = bucket[t];
        let slot = write[b] as usize;
        write[b] += 1;
        out[slot * 3..slot * 3 + 3].copy_from_slice(tri);
    }

    // 块表 + 块包围盒（只算本块真正用到的顶点）。
    let mut chunks = Vec::new();
    let mut cursor = 0u32;
    for (b, &c) in counts.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let mut aabb = Aabb3::EMPTY;
        for t in cursor as usize..(cursor + c) as usize {
            for &i in &out[t * 3..t * 3 + 3] {
                aabb.expand(geom23_core::math::Vec3::from(mesh.vertices()[i as usize].position));
            }
        }
        chunks.push(Chunk {
            aabb,
            first: cursor,
            count: c,
        });
        let _ = b;
        cursor += c;
    }
    (out, chunks)
}

/// 只算块包围盒（不改索引）：**必须传 `chunk` 返回的重排后索引**，
/// 传原网格索引算出来的是「原始三角形顺序下的区间」，和块表对不上。
pub fn chunk_bounds(mesh: &Mesh, indices: &[u32], chunks: &[Chunk]) -> Vec<Aabb3> {
    chunks
        .iter()
        .map(|c| {
            let mut aabb = Aabb3::EMPTY;
            for t in c.range() {
                if t * 3 + 2 >= indices.len() {
                    continue;
                }
                for &i in &indices[t * 3..t * 3 + 3] {
                    aabb.expand(geom23_core::math::Vec3::from(mesh.vertices()[i as usize].position));
                }
            }
            aabb
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    #[test]
    fn chunk_covers_every_triangle_once() {
        let m = uv_sphere(24, 16);
        let tris = m.indices().len() / 3;
        let (idx, chunks) = chunk(&m, 4);
        assert_eq!(idx.len(), m.indices().len());
        let sum: u32 = chunks.iter().map(|c| c.count).sum();
        assert_eq!(sum, tris as u32, "块表必须刚好覆盖全部三角形");
        // 索引段连续性：第 i 块的 first 等于前一块的 first + count。
        let mut expect = 0;
        for c in &chunks {
            assert_eq!(c.first as usize, expect);
            expect += c.count as usize;
        }
        assert_eq!(expect, tris);
        assert!(chunks.len() > 1, "4×4×4 切球体应得到多块");
    }

    #[test]
    fn chunk_aabb_contains_its_triangles() {
        let m = uv_sphere(12, 8);
        let (idx, chunks) = chunk(&m, 3);
        for c in &chunks {
            for t in c.range() {
                for &i in &idx[t * 3..t * 3 + 3] {
                    let p = geom23_core::math::Vec3::from(m.vertices()[i as usize].position);
                    assert!(
                        c.aabb.contains(p),
                        "顶点 {p:?} 不在块盒 {:?} 里",
                        c.aabb
                    );
                }
            }
        }
    }

    #[test]
    fn single_chunk_equals_whole_mesh() {
        let m = uv_sphere(8, 6);
        let (_, chunks) = chunk(&m, 1);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].count as usize, m.indices().len() / 3);
    }

    #[test]
    fn empty_mesh_chunks_to_nothing() {
        let m = Mesh::empty();
        let (idx, chunks) = chunk(&m, 4);
        assert!(idx.is_empty() && chunks.is_empty());
    }

    #[test]
    fn chunk_bounds_matches_stored() {
        let m = uv_sphere(10, 8);
        let (idx, chunks) = chunk(&m, 2);
        let bs = chunk_bounds(&m, &idx, &chunks);
        assert_eq!(bs.len(), chunks.len());
        for (a, b) in bs.iter().zip(chunks.iter()) {
            assert!((a.min - b.aabb.min).length() < 1e-6);
            assert!((a.max - b.aabb.max).length() < 1e-6);
        }
    }
}
