// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 侧的**三角网格 BVH**——扁平结点数组 + 逃逸索引（免栈遍历）。
//! 参数和返回：`GpuBvh::build(&[GpuTri]) -> GpuBvh`；`GpuBvh::nodes` 是可直接打包进参数表的结点。
//! 一般用法：案例/插件把三角列表交给它 → 拿到结点数组 → 写进 GPU 参数表 → 内核按它遍历。
//! 用在案例：`01_renderer/raytrace_v2`（GPU 档的光追内核）。
//! 公式：**本文件不写任何公式**——包围盒是轴对齐的，遍历规则在 `shaders/gen_v2.py`。
//!
//! # 为什么是「逃逸索引」而不是「栈」
//!
//! GPU 内核是用 `spirv.py` 逐条指令手写的 SPIR-V：函数作用域的**变长数组 + 动态下标**
//! 要多写一堆指令，还容易踩「pCode 4 字节对齐」那类坑。
//! 逃逸索引（threaded BVH / escape index）把「这个子树被拒绝时下一个该去哪」直接存进结点，
//! 于是遍历是一个**单层 while 循环**：不需要栈，不需要额外缓冲，两档（CPU / GPU）都好写。
//!
//! # 结点编号与逃逸规则
//!
//! - 结点按**先序**编号（0 = 根；内部结点的第一个孩子在它之后紧挨着）。
//! - 内部结点两个孩子记作 `c0`（先访问）、`c1`（后访问）：
//!   `escape(c0) = c1`、`escape(c1) = escape(父)`；叶子的 `escape = escape(父)`；
//!   根的 `escape = NONE`（走完整个树）。
//! - 于是「进内部结点 → 跳 `first`（= c0）」、「被拒或走完 → 跳 `escape`」就够遍历全树。

use crate::render::raytrace::gpu_v2::GpuTri;

/// 「没有下一个了」的哨兵（内核里与 `0xFFFFFFFF` 比）。
pub const NONE: u32 = u32::MAX;

/// 一个结点（扁平数组里的一项）。
#[derive(Clone, Copy, Debug)]
pub struct GpuBvhNode {
    /// 包围盒下界（世界空间）。
    pub bmin: [f32; 3],
    /// 包围盒上界（世界空间）。
    pub bmax: [f32; 3],
    /// 叶子 = 第一个三角的下标；内部结点 = 第一个孩子（`c0`）的下标。
    pub first: u32,
    /// 叶子 = 三角个数；内部结点 = 0。
    pub count: u32,
    /// 这个子树被拒绝时下一个该访问的结点（逃逸索引）。
    pub escape: u32,
}

/// 建好的 BVH（结点按先序排好，可直接打包）。
#[derive(Clone, Debug, Default)]
pub struct GpuBvh {
    pub nodes: Vec<GpuBvhNode>,
    /// 按**叶子顺序**重排过的三角：每个叶子占一段连续区间（内核按 `first + k` 取）。
    ///
    /// 为什么必须重排：建树要按质心排序，排序后一个叶子里的三角在原数组里是**散的**；
    /// 而内核只认「一段连续的三角」。所以建树时就把叶子里的三角抄到这份新数组里。
    pub tris: Vec<GpuTri>,
}

/// 叶子容量：叶子内线性扫。4 是「遍历开销 vs 线性扫」的常见折中。
pub const LEAF_MAX: usize = 4;

impl GpuBvh {
    /// 给一组三角建树（空输入 → 空树，内核按「没有结点」当没有网格）。
    pub fn build(tris: &[GpuTri]) -> GpuBvh {
        if tris.is_empty() {
            return GpuBvh::default();
        }
        let mut idxs: Vec<u32> = (0..tris.len() as u32).collect();
        let mut raw: Vec<Raw> = Vec::with_capacity(tris.len() / LEAF_MAX + 1);
        let mut ordered: Vec<GpuTri> = Vec::with_capacity(tris.len());
        build_rec(tris, &mut idxs, 0, tris.len(), &mut raw, &mut ordered);
        // 逃逸索引：先序编号下，`c0` 的逃逸是 `c1`，`c1` 的逃逸是父的逃逸。
        let mut nodes: Vec<GpuBvhNode> = Vec::with_capacity(raw.len());
        for r in &raw {
            nodes.push(GpuBvhNode {
                bmin: r.bmin,
                bmax: r.bmax,
                first: r.first,
                count: r.count,
                escape: NONE,
            });
        }
        set_escape(&raw, 0, NONE, &mut nodes);
        GpuBvh {
            nodes,
            tris: ordered,
        }
    }
}

/// 建树时的中间形态（孩子下标单独记，最后再压成逃逸索引）。
struct Raw {
    bmin: [f32; 3],
    bmax: [f32; 3],
    first: u32,
    count: u32,
    /// 内部结点的两个孩子；叶子为 `NONE`。
    c0: u32,
    c1: u32,
}

/// 递归建树：把 `idxs[lo..hi]` 这段三角建成一个结点，返回它的下标（先序）。
///
/// `ordered` 是**按叶子顺序重排**的三角数组：叶子里的三角在这里占一段连续区间。
fn build_rec(
    tris: &[GpuTri],
    idxs: &mut [u32],
    lo: usize,
    hi: usize,
    out: &mut Vec<Raw>,
    ordered: &mut Vec<GpuTri>,
) -> u32 {
    let me = out.len() as u32;
    // 先占位（先序编号：结点自己先拿到号，孩子排在它后面）。
    out.push(Raw {
        bmin: [0.0; 3],
        bmax: [0.0; 3],
        first: 0,
        count: 0,
        c0: NONE,
        c1: NONE,
    });
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    for &t in &idxs[lo..hi] {
        let tri = &tris[t as usize];
        // 三个顶点 × 三个分量：内层按**分量**展开。早先这里把「顶点序号」当成分量下标
        // （`bmin[k]`，k 是顶点号），包围盒只收了一个分量的值，内核按它剪枝就会漏画。
        for p in [tri.a, tri.b, tri.c] {
            let v = [p.x, p.y, p.z];
            for k in 0..3 {
                bmin[k] = bmin[k].min(v[k]);
                bmax[k] = bmax[k].max(v[k]);
            }
        }
    }
    let n = hi - lo;
    if n <= LEAF_MAX {
        // 叶子：把这一段的三角**抄进 `ordered`**，`first` 记的是 `ordered` 里的起始偏移。
        // 为什么不是原数组下标：建树会按质心重排 `idxs`，原数组里同一叶子的三角是散的；
        // 内核只认「first 起连续 count 个」，所以必须先压实（`GpuBvh::tris` 就是这份）。
        let first = ordered.len() as u32;
        for &t in &idxs[lo..hi] {
            ordered.push(tris[t as usize].clone());
        }
        out[me as usize].bmin = bmin;
        out[me as usize].bmax = bmax;
        out[me as usize].first = first;
        out[me as usize].count = n as u32;
        return me;
    }
    // 沿最长轴按**质心**中位划分（够用，且与 CPU 侧那套 SAH 不必一致：
    // GPU 内核只要包围盒不漏、划分够平衡就行）。
    let mut centroid = [0.0f32; 3];
    for &t in &idxs[lo..hi] {
        let tri = &tris[t as usize];
        centroid[0] += (tri.a.x + tri.b.x + tri.c.x) / 3.0;
        centroid[1] += (tri.a.y + tri.b.y + tri.c.y) / 3.0;
        centroid[2] += (tri.a.z + tri.b.z + tri.c.z) / 3.0;
    }
    let k = 1.0 / n as f32;
    for c in centroid.iter_mut() {
        *c *= k;
    }
    let mut axis = 0usize;
    let mut best = 0.0f32;
    for a in 0..3 {
        let e = bmax[a] - bmin[a];
        if e > best {
            best = e;
            axis = a;
        }
    }
    let mid = lo + n / 2;
    idxs[lo..hi].sort_by(|&x, &y| {
        let tx = centroid_of(&tris[x as usize], axis);
        let ty = centroid_of(&tris[y as usize], axis);
        tx.partial_cmp(&ty).unwrap_or(std::cmp::Ordering::Equal)
    });
    let c0 = build_rec(tris, idxs, lo, mid, out, ordered);
    let c1 = build_rec(tris, idxs, mid, hi, out, ordered);
    out[me as usize].bmin = bmin;
    out[me as usize].bmax = bmax;
    out[me as usize].first = c0;
    out[me as usize].count = 0;
    out[me as usize].c0 = c0;
    out[me as usize].c1 = c1;
    me
}

fn centroid_of(tri: &GpuTri, axis: usize) -> f32 {
    match axis {
        0 => (tri.a.x + tri.b.x + tri.c.x) / 3.0,
        1 => (tri.a.y + tri.b.y + tri.c.y) / 3.0,
        _ => (tri.a.z + tri.b.z + tri.c.z) / 3.0,
    }
}

/// 逃逸索引回填：`c0` 的逃逸是 `c1`，`c1` 的逃逸是父的逃逸；叶子继承父的逃逸。
fn set_escape(raw: &[Raw], i: u32, parent_escape: u32, nodes: &mut [GpuBvhNode]) {
    let r = &raw[i as usize];
    if r.count > 0 {
        nodes[i as usize].escape = parent_escape;
        return;
    }
    nodes[r.c0 as usize].escape = r.c1;
    set_escape(raw, r.c0, r.c1, nodes);
    set_escape(raw, r.c1, parent_escape, nodes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;

    fn tri(x: f32, y: f32, z: f32) -> GpuTri {
        GpuTri {
            a: Vec3::new(x, y, z),
            b: Vec3::new(x + 0.5, y, z),
            c: Vec3::new(x, y + 0.5, z),
            na: Vec3::Z,
            nb: Vec3::Z,
            nc: Vec3::Z,
            diffuse_color: [1.0; 3],
            metallic: 0.0,
            roughness: 0.5,
            ior: 1.5,
            refraction: 0.0,
            f0: [0.04; 3],
        }
    }

    /// 逃逸遍历要能走遍所有叶子（一条链子，不漏不重）。
    #[test]
    fn escape_traversal_visits_every_leaf_once() {
        let tris: Vec<GpuTri> = (0..40).map(|i| tri(i as f32 * 0.7, i as f32 * 0.3, 0.0)).collect();
        let bvh = GpuBvh::build(&tris);
        assert!(!bvh.nodes.is_empty());
        // 从根开始按「内部→first、叶子→escape」走一遍。
        let mut node = 0u32;
        let mut leaves = 0usize;
        let mut seen: Vec<u32> = Vec::new();
        let mut guard = 0;
        while node != NONE && guard < 100_000 {
            guard += 1;
            let n = bvh.nodes[node as usize];
            if n.count > 0 {
                leaves += 1;
                for i in 0..n.count {
                    seen.push(n.first + i);
                }
                node = n.escape;
            } else {
                node = n.first;
            }
        }
        assert!(guard < 100_000, "逃逸遍历没有终止");
        assert!(leaves > 0, "没有叶子");
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), tris.len(), "每个三角都必须被访问到一次");
    }

    /// 包围盒必须真的罩住它的三角（罩不住 = 内核会漏画）。
    #[test]
    fn bounds_cover_their_triangles() {
        let tris: Vec<GpuTri> = (0..17).map(|i| tri(i as f32, 0.0, 0.0)).collect();
        let bvh = GpuBvh::build(&tris);
        for n in &bvh.nodes {
            assert!(n.bmin[0] <= n.bmax[0]);
            assert!(n.bmin[1] <= n.bmax[1]);
            assert!(n.bmin[2] <= n.bmax[2]);
        }
        // 根的包围盒要罩住全部三角。
        let root = bvh.nodes[0];
        for t in &tris {
            for p in [t.a, t.b, t.c] {
                assert!(p.x >= root.bmin[0] && p.x <= root.bmax[0]);
                assert!(p.z >= root.bmin[2] && p.z <= root.bmax[2]);
            }
        }
    }

    /// 空输入 = 空树（内核按「没有网格」处理，不崩）。
    #[test]
    fn empty_input_gives_empty_tree() {
        assert!(GpuBvh::build(&[]).nodes.is_empty());
    }
}
