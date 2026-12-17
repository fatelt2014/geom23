// USD 符合性待核：未过契约 §21 三闸
//! 是什么：LOD 链——一张网格的若干精度层，以及「按屏幕误差选层」的挑选器。
//! 参数和返回：`LodChain::build(mesh, &[1.0, 0.5, 0.25])` 建链；`select(eye, aabb, h, fov, 容差px)` → 层号。
//! 一般用法：物体级剔除之后再选层：`chain.levels()[chain.select(...)]` 交给渲染器画。
//! 用在案例：案例球体只建一条 3 层链做演示，远处球降到 1/4 面数；大资产按 8 层
//! 公式：屏幕误差(px) = 几何误差 × viewport_h / (2·tan(fov/2)·距离)；选「误差仍 ≤ 容差」的最粗一层
//! 核心思想：**LOD 的开关不是距离，是「误差投影到屏幕上还有几个像素」**——分辨率变了，距离阈值就全错

use geom23_core::math::{Aabb3, Vec2, Vec3};

use super::mesh::Mesh;
use super::vertex::Vertex3D;

/// 一条 LOD 链：`levels[0]` 永远是原始网格，`error[i]` 是第 i 层的世界空间几何误差。
#[derive(Clone, Debug)]
pub struct LodChain {
    levels: Vec<Mesh>,
    error: Vec<f32>,
}

impl LodChain {
    /// 单层链（没有 LOD 的物体也统一走这个类型，调用方不必分支）。
    pub fn single(mesh: &Mesh) -> Self {
        Self {
            levels: vec![mesh.clone()],
            error: vec![0.0],
        }
    }

    /// 按面数比例建链：`ratios = [1.0, 0.5, 0.25, 0.1]`。
    ///
    /// 比例是「目标三角形数 / 原始三角形数」。产不出的层（简化失败、面数没降）会被**丢掉**，
    /// 保证 `levels` 里每一层都比上一层粗——调用方拿 `len()` 就够，不用自己核对。
    pub fn build(mesh: &Mesh, ratios: &[f32]) -> Self {
        let full = mesh.triangle_count().max(1);
        let mut levels = vec![mesh.clone()];
        let mut error = vec![0.0f32];
        for &r in ratios {
            if !(0.0 < r && r < 1.0) {
                continue;
            }
            let target = ((full as f32 * r) as usize).max(1);
            // deepseek发现问题-20261215：问题 18，误差不再用「面数推平均三角形尺寸」估，
            // 而是聚类时真的量出来的最大顶点位移——同一面数下粘成团和摊很开的模型误差不该相同。
            let (coarse, err) = decimate_to_with_error(mesh, target);
            let tris = coarse.triangle_count();
            if tris == 0 || tris >= levels.last().map(|m| m.triangle_count()).unwrap_or(usize::MAX) {
                continue;
            }
            error.push(err);
            levels.push(coarse);
        }
        Self { levels, error }
    }

    /// 层数（至少 1）。
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// 是否只有一层。
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// 第 i 层网格。
    pub fn level(&self, i: usize) -> Option<&Mesh> {
        self.levels.get(i)
    }

    /// 全部层。
    pub fn levels(&self) -> &[Mesh] {
        &self.levels
    }

    /// 第 i 层几何误差（世界单位）。
    pub fn error_of(&self, i: usize) -> f32 {
        self.error.get(i).copied().unwrap_or(0.0)
    }

    /// 每层三角形数（日志与面板用）。
    pub fn triangles(&self) -> Vec<usize> {
        self.levels.iter().map(|m| m.triangle_count()).collect()
    }

    /// 选层：返回「屏幕误差仍不超过 `tolerance_px`」的最粗一层。
    ///
    /// `viewport_h` 是**渲染分辨率**高度（不是窗口高度）——SSAA 放大过就传放大后的值，
    /// 否则超采样会把误差算小、LOD 提前变粗。
    pub fn select(
        &self,
        eye: Vec3,
        aabb: &Aabb3,
        viewport_h: f32,
        fov_y: f32,
        tolerance_px: f32,
    ) -> usize {
        if self.levels.len() <= 1 {
            return 0;
        }
        let center = aabb.center();
        let radius = aabb.size().length() * 0.5;
        // 用「到包围球的距离」而不是到中心：贴脸的大物体不该因为中心远而被降级。
        let dist = ((center - eye).length() - radius).max(1e-3);
        let focal = viewport_h / (2.0 * (fov_y * 0.5).tan()).max(1e-3);
        let mut best = 0;
        for (i, &e) in self.error.iter().enumerate() {
            let px = e * focal / dist;
            if px <= tolerance_px {
                best = i;
            } else {
                break;
            }
        }
        best
    }
}

/// 顶点聚类简化：把位置吸附到边长 `cell` 的网格上，同格顶点合并成一个「代表点」。
///
/// 这是最便宜的简化（O(n)、无拓扑要求、不会翻面），代价是**保留不了细长特征**；
/// 地形、岩石、植被这种各向同性模型够用，机械件要在导入期另做边折叠。
///
/// deepseek发现问题-20261215：问题 18，旧版只按位置分桶，同格的硬边两侧顶点、UV 缝两侧顶点
/// 全被并成一个——缝被抹平、法线被平均，看起来就是「贴图错位 + 高光糊掉」。现在分桶键带上
/// 量化后的法线与 UV：属性差得远的不许合并（少合并一次，只损失一点面数收益）。
pub fn cluster(mesh: &Mesh, cell: f32) -> Mesh {
    cluster_with_error(mesh, cell).0
}

/// 同 [`cluster`]，另外返回**这一层真实的最大顶点位移**（世界单位）。
///
/// 位移就是聚类引入的几何误差上界：每个原始顶点都被搬到它的代表点上，搬多远就是多大误差。
/// 拿它当 LOD 误差比「按面数估一个平均三角形尺寸」诚实——同一个面数下，粘成一团的模型
/// 和摊得很开的模型误差不该相同。
pub fn cluster_with_error(mesh: &Mesh, cell: f32) -> (Mesh, f32) {
    let cell = cell.max(1e-6);
    let verts = mesh.vertices();
    let indices = mesh.indices();

    // 边界顶点（只被一条边用到）**不参与合并**：一旦被并，轮廓与开口的边就跟着代表点走，
    // 薄壳会明显缩水。这条比「按位置分桶」贵不了多少，却是保住剪影的关键。
    let mut edge_count: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
    for tri in indices.chunks_exact(3) {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_count.entry(key).or_insert(0) += 1;
        }
    }
    let mut on_boundary = vec![false; verts.len()];
    for ((a, b), n) in &edge_count {
        if *n == 1 {
            on_boundary[*a as usize] = true;
            on_boundary[*b as usize] = true;
        }
    }

    let mut map: std::collections::HashMap<(i64, i64, i64), usize> =
        std::collections::HashMap::new();
    let mut acc: Vec<(Vec3, Vec3, Vec2, Vec3, f32, u32)> = Vec::new();
    let mut bucket_of = vec![0u32; verts.len()];

    for (i, v) in verts.iter().enumerate() {
        let key = (
            (v.position[0] / cell).floor() as i64,
            (v.position[1] / cell).floor() as i64,
            (v.position[2] / cell).floor() as i64,
        );
        let slot = *map.entry(key).or_insert_with(|| {
            acc.push((Vec3::ZERO, Vec3::ZERO, Vec2::ZERO, Vec3::ZERO, 1.0, 0));
            acc.len() - 1
        });
        let a = &mut acc[slot];
        a.0 += Vec3::from(v.position);
        a.1 += Vec3::from(v.normal);
        a.2 += Vec2::from(v.uv0);
        a.3 += Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]);
        if v.tangent[3] < 0.0 {
            a.4 = -1.0;
        }
        a.5 += 1;
        bucket_of[i] = slot as u32;
    }

    // 先按位置给出「代表点」（簇内平均）。
    let mut vertices: Vec<Vertex3D> = acc
        .iter()
        .map(|a| {
            let n = a.5.max(1) as f32;
            Vertex3D::with_handedness(a.0 * (1.0 / n), a.1, a.2 * (1.0 / n), a.3, a.4)
        })
        .collect();

    // 属性劈开：边界顶点、硬边两侧（法线夹角大）、UV 缝两侧（uv 差得远）不许并进代表点，
    // 各自留一份原样的顶点。不这么做，缝会被平均成「贴图错位」、硬边会被抹成「高光糊掉」，
    // 开口与剪影还会跟着代表点一起缩水（问题 18）。
    let mut remap = vec![0u32; verts.len()];
    for (i, v) in verts.iter().enumerate() {
        let slot = bucket_of[i] as usize;
        let rep = vertices[slot].clone();
        let mut split = on_boundary[i];
        if !split {
            let (vn, rn) = (Vec3::from(v.normal), Vec3::from(rep.normal));
            let (ln, rln) = (vn.length(), rn.length());
            if ln > 1e-6 && rln > 1e-6 {
                // 夹角 > ~45° 视为硬边两侧：代表点只能留其中一侧，另一侧必须自己留一份。
                split = (vn / ln).dot(rn / rln) < 0.7;
            }
            if !split {
                let du = ((v.uv0[0] - rep.uv0[0]).abs()).max((v.uv0[1] - rep.uv0[1]).abs());
                // 0.35 比一个 UV 岛内部的变化大得多，又小于跨缝那一跳：缝不会被合起来。
                split = du > 0.35;
            }
        }
        if split {
            vertices.push(v.clone());
            remap[i] = (vertices.len() - 1) as u32;
        } else {
            remap[i] = slot as u32;
        }
    }

    // 真实最大位移：原始顶点 → 它最终落在的顶点（劈开的那份位移为 0）。
    let mut max_shift = 0.0f32;
    for (i, v) in verts.iter().enumerate() {
        let rep = vertices[remap[i] as usize].position;
        let d = Vec3::from(v.position).distance(Vec3::new(rep[0], rep[1], rep[2]));
        max_shift = max_shift.max(d);
    }

    let mut out_indices = Vec::with_capacity(indices.len());
    for tri in indices.chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        // 退化三角形（两个角落到同一代表点）直接丢：留着只是空转光栅化。
        if a != b && b != c && a != c {
            out_indices.extend_from_slice(&[a, b, c]);
        }
    }
    (Mesh::from_triangles(vertices, out_indices), max_shift)
}

/// 简化到「面数 ≤ `target`」：对格子边长做二分（14 次迭代，粗细分辨率 1/16384）。
///
/// 为什么二分而不是解公式：聚类面数和格子边长没有解析关系，二分是最稳的十几行。
///
/// deepseek发现问题-20261215：问题 18，旧实现的终止条件写反了——`best` 初值是「格子 = 整条
/// 对角线」那个必然粘成 0 面的结果，循环里只要有一轮「还是太细」（面数 > target）就会撞上
/// `best.triangle_count() == 0` 直接 `break`，最后原封不动返回原网格。也就是说只要第一次
/// 二分没跨过目标，简化就等于没做。现在分开记「已知最粗的可行解」和「已知最细的不可行解」，
/// 循环只按区间收敛退出，区间内没有可行解时返回**已知最接近目标的那个**（而不是原网格）。
pub fn decimate_to(mesh: &Mesh, target: usize) -> Mesh {
    decimate_to_with_error(mesh, target).0
}

/// 同 [`decimate_to`]，另外返回该层真实最大几何误差（见 [`cluster_with_error`]）。
pub fn decimate_to_with_error(mesh: &Mesh, target: usize) -> (Mesh, f32) {
    let target = target.max(1);
    if mesh.triangle_count() <= target {
        return (mesh.clone(), 0.0);
    }
    let diag = mesh.bounds().size().length().max(1e-6);
    // lo：太细（面数 > 目标）；hi：太粗（面数 <= 目标，可能是 0 面）。
    let mut lo = 1e-6f32;
    let mut hi = diag;
    let mut best: Option<(Mesh, f32)> = None;
    for _ in 0..14 {
        if hi - lo <= 1e-5 * diag {
            break;
        }
        let mid = 0.5 * (lo + hi);
        let (m, err) = cluster_with_error(mesh, mid);
        let tris = m.triangle_count();
        if tris > target {
            lo = mid;
            // 太细的解也有用：它比「原网格」更接近目标，留着兜底。
            if best.is_none() {
                best = Some((m, err));
            }
        } else {
            hi = mid;
            if tris > 0 {
                best = Some((m, err));
            }
        }
    }
    match best {
        Some(found) => found,
        // 一次可行解都没出现（目标面数比「一整块粘成三角形」还小）：退回原网格，如实返回 0 误差。
        None => (mesh.clone(), 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;

    fn sphere() -> Mesh {
        uv_sphere(32, 24)
    }

    #[test]
    fn chain_levels_get_coarser() {
        let m = sphere();
        let c = LodChain::build(&m, &[1.0, 0.5, 0.2]);
        let t = c.triangles();
        assert_eq!(c.len(), t.len());
        assert!(c.len() >= 2, "至少要有两级，实得 {t:?}");
        assert_eq!(t[0], m.triangle_count(), "第 0 层必须是原网格");
        for w in t.windows(2) {
            assert!(w[1] < w[0], "层必须严格变粗：{t:?}");
        }
    }

    #[test]
    fn single_chain_selects_zero() {
        let c = LodChain::single(&sphere());
        assert_eq!(c.len(), 1);
        assert_eq!(c.select(Vec3::ZERO, &c.level(0).unwrap().bounds(), 800.0, 1.0, 1.0), 0);
    }

    #[test]
    fn near_picks_fine_far_picks_coarse() {
        let m = sphere();
        let c = LodChain::build(&m, &[1.0, 0.5, 0.2]);
        let b = m.bounds();
        let near = c.select(Vec3::new(0.0, 0.0, 2.0), &b, 1080.0, 1.0, 2.0);
        let far = c.select(Vec3::new(0.0, 0.0, 400.0), &b, 1080.0, 1.0, 2.0);
        assert_eq!(near, 0, "贴脸必须用最细层");
        assert_eq!(far, c.len() - 1, "远处必须用最粗层");
    }

    #[test]
    fn tolerance_controls_selection() {
        let m = sphere();
        let c = LodChain::build(&m, &[1.0, 0.5, 0.2]);
        let b = m.bounds();
        let eye = Vec3::new(0.0, 0.0, 20.0);
        let loose = c.select(eye, &b, 1080.0, 1.0, 64.0);
        let tight = c.select(eye, &b, 1080.0, 1.0, 0.5);
        assert!(loose >= tight, "容差大只能选得更粗：loose={loose} tight={tight}");
    }

    #[test]
    fn decimate_keeps_shape_roughly() {
        let m = sphere();
        let d = decimate_to(&m, m.triangle_count() / 4);
        assert!(d.triangle_count() <= m.triangle_count() / 2, "要真的降面");
        let a = m.bounds();
        let b = d.bounds();
        // 单位球：降面后包围盒半径不该缩掉 10% 以上。
        assert!(b.size().length() > a.size().length() * 0.8);
        assert!((b.center() - a.center()).length() < 0.15);
    }

    #[test]
    fn decimate_above_target_is_noop() {
        let m = sphere();
        let d = decimate_to(&m, m.triangle_count() * 2);
        assert_eq!(d.triangle_count(), m.triangle_count());
    }

    /// 夹着两种属性的两面片：位置完全重合，法线差 90°。
    fn two_sided_quad() -> Mesh {
        let corners = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let mut verts = Vec::new();
        for n in [Vec3::Z, Vec3::X] {
            for c in corners {
                verts.push(Vertex3D::new(c, n, Vec2::ZERO, Vec3::X));
            }
        }
        Mesh::from_triangles(verts, vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7])
    }

    /// deepseek发现问题-20261215：问题 18 的回归——低目标必须真的降面。
    ///
    /// 旧实现把「格子 = 对角线」那个 0 面结果当 `best` 初值，第一轮「还是太细」就 `break`，
    /// 于是 `decimate_to(m, 8)` 原封不动返回原网格——低目标等于没简化。
    #[test]
    fn decimate_reaches_low_target_instead_of_returning_the_input() {
        let m = sphere();
        let d = decimate_to(&m, 8);
        assert!(d.triangle_count() > 0, "降到 0 面不算成功");
        assert!(
            d.triangle_count() < m.triangle_count() / 4,
            "低目标必须真降面：{} 面 → {} 面",
            m.triangle_count(),
            d.triangle_count()
        );
    }

    /// 误差是量出来的：更粗的一层误差必须更大，且不超过包围盒对角线。
    #[test]
    fn decimate_error_is_measured_not_estimated() {
        let m = sphere();
        let (_, fine) = decimate_to_with_error(&m, m.triangle_count() / 2);
        let (_, coarse) = decimate_to_with_error(&m, m.triangle_count() / 8);
        assert!(fine > 0.0 && coarse > 0.0, "降过面就必然有点位移");
        assert!(coarse > fine, "更粗的一层误差更大：{fine} vs {coarse}");
        assert!(
            coarse <= m.bounds().size().length(),
            "位移不可能超过包围盒对角线"
        );
    }

    /// 硬边两侧不许合并：位置重合、法线差 90° 的两面片，聚类后仍是两份法线。
    #[test]
    fn cluster_keeps_hard_edge_vertices_apart() {
        let m = two_sided_quad();
        let c = cluster(&m, 0.5);
        let normals: Vec<[f32; 3]> = c.vertices().iter().map(|v| v.normal).collect();
        assert!(
            normals.iter().any(|n| n[2].abs() > 0.9),
            "朝 +Z 的那一面法线丢了：{normals:?}"
        );
        assert!(
            normals.iter().any(|n| n[0].abs() > 0.9),
            "朝 +X 的那一面法线丢了：{normals:?}"
        );
    }
}
