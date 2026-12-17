// USD 符合性待核：未过契约 §21 三闸
//! 是什么：加速结构 SDK——BVH 的构建、遍历与重拟合，只认「包围盒 + 求交闭包」，不认识场景与网格。
//! 参数和返回：`Bvh::build(bounds, Opts)` → 树；`nearest` / `any` / `overlap` 查询；`refit(bounds)` 改盒不重建。
//! 一般用法：静态几何建一次（`Sah`）；每帧变动的图元用 `Lbvh` 重建或 `refit`；查询时把求交写进闭包。
//! 用在几何：CPU 光追（`3D::render::raytrace`）、视口拾取（`3D::picking`）、后续的剔除与编辑层查询。
//!
//! ## 为什么单独成 crate
//!
//! 树本身的代码（分桶 SAH、Morton 排序、叶子布局、有序遍历、重拟合）与「树里装的是什么」无关。
//! 以前它长在 `raytrace/bvh.rs` 里，图元池是「球 + 三角」，于是拾取、剔除、将来的编辑层查询
//! 只能各自再写一遍遍历——同一套 slab 测试全库出现了三份。这里把它抽出来：**树归 SDK，图元归调用方**。
//!
//! ## 三种构建策略（`Build`）
//!
//! | 策略 | 核心方法 | 判断依据 | 用在哪 |
//! |---|---|---|---|
//! | `Sah { bins }` | 最长轴 + 分桶 SAH，前缀/后缀盒算代价 | 构建时间不在乎、查询质量优先；静态几何 | 光追场景（几十个图元，面板可调） |
//! | `Median` | 最长轴按质心中位切（`select_nth_unstable`） | 想要 SAH 八成质量、但要 O(N log N) 无前缀数组 | 中等网格（几万三角） |
//! | `Lbvh` | Morton 码排序 + 前缀中位切，无 SAH 代价 | 构建速度第一、质量可妥协（每帧重建/懒建） | 拾取（十万级三角懒建一次） |
//!
//! 未实现且**故意不实现**的两类：`Wide/MBVH`（要 SIMD 或 GPU 遍历单元才有收益，当前两条路都不吃它）、
//! `SBVH/TRBVH/PRBVH`（离线质量优化，构建贵一个量级，本项目没有离线管线）。
//!
//! ## 两条不变式
//!
//! 1. **构建必须收敛**：所有质心重合、退化三角形、重复盒都必须能建出一棵树（否则查询挂死）。
//! 2. **查询必须保守**：`overlap` 允许多报（错剔一个物体是画面少东西），`nearest` 不许漏。

pub mod accel;
mod build;
pub mod maintain;
mod query;
mod tri;

pub use build::{Build, Opts};
pub use maintain::{Maint, Maintainer, Needs, Policy, Stats};
pub use tri::{TriHit, TriSoup};
pub use accel::{Blas, Instance, Tlas, TlasTiming};

use geom23_core::math::{Aabb3, Vec3};

/// 叶子容量缺省值（叶内线性扫，4 是「盒测试省下的比叶内多扫的少」的经验点）。
pub const LEAF_MAX: usize = 4;
/// SAH 分桶数缺省值。
pub const BINS: usize = 16;
/// 最大树深（安全阀：防退化数据把递归拖到栈爆）。
pub const MAX_DEPTH: u32 = 32;
/// 遍历栈深上限。树深被 `max_depth` 夹住，留一倍余量即可。
pub(crate) const STACK: usize = 64;

/// 一个 BVH 结点。32 字节：6 个 `f32` 的盒 + 3 个 `u32`。
///
/// `count > 0` 是叶子：`order[left .. left + count]` 是图元下标；
/// `count == 0` 是内部结点：孩子是 `left` 与 `right`。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub min: Vec3,
    pub max: Vec3,
    pub left: u32,
    pub right: u32,
    pub count: u32,
}

impl Node {
    pub(crate) fn leaf(min: Vec3, max: Vec3, start: u32, count: u32) -> Self {
        Self {
            min,
            max,
            left: start,
            right: 0,
            count,
        }
    }

    pub(crate) fn inner(min: Vec3, max: Vec3, left: u32, right: u32) -> Self {
        Self {
            min,
            max,
            left,
            right,
            count: 0,
        }
    }

    pub(crate) fn is_leaf(&self) -> bool {
        self.count > 0
    }
}

/// 一棵建好的 BVH。
///
/// 只存「图元顺序表 + 结点表」，不存图元本身：图元留在调用方的数组里，查询用闭包取。
/// 这样拾取可以借 `Mesh` 的顶点数组、光追可以借 `Scene` 的球与三角，零拷贝。
#[derive(Clone, Debug, Default)]
pub struct Bvh {
    pub(crate) nodes: Vec<Node>,
    /// 图元下标（0..primitives），叶子内连续。
    pub(crate) order: Vec<u32>,
    pub(crate) depth: u32,
    pub(crate) prims: usize,
    pub(crate) opts: Opts,
}

impl Bvh {
    /// 按包围盒建树。图元下标 = 传入数组下标。
    pub fn build(bounds: &[Aabb3], opts: Opts) -> Self {
        let centroids: Vec<Vec3> = bounds.iter().map(Aabb3::center).collect();
        Self::build_with(bounds, &centroids, opts)
    }

    /// 按包围盒 + 显式质心建树。
    ///
    /// 球的质心是球心、三角的质心是三点平均——两者都不等于盒中心；分裂轴与排序用质心，
    /// 盒只用于「这一坨要不要测」。质心可以给得不准（退化时退回盒中心），但不许给 NaN。
    pub fn build_with(bounds: &[Aabb3], centroids: &[Vec3], opts: Opts) -> Self {
        assert_eq!(
            bounds.len(),
            centroids.len(),
            "包围盒与质心必须一一对应（少一个就有一片几何永远查不到）"
        );
        let n = bounds.len();
        if n == 0 {
            return Self {
                opts,
                ..Default::default()
            };
        }
        let (nodes, order, depth) = build::build(bounds, centroids, opts);
        Self {
            nodes,
            order,
            depth,
            prims: n,
            opts,
        }
    }

    /// 重拟合：拓扑不动，只按新包围盒自底向上更新结点盒（`bounds` 必须与建树时同序同长）。
    ///
    /// 用在「位置变、个数不变」：球在动、太阳在转、蒙皮顶点小幅位移。拓扑变了（增删图元）
    /// 必须重建——重拟合不会分裂也不会合并结点。
    ///
    /// 返回是否真的重拟合了（树为空或长度不符时返回 `false`，调用方应改走重建）。
    pub fn refit(&mut self, bounds: &[Aabb3]) -> bool {
        if self.nodes.is_empty() || bounds.len() != self.prims {
            return false;
        }
        // 结点按 DFS 前序压入，孩子下标恒大于父亲：倒序一趟就是「孩子先于父亲」的后序。
        for i in (0..self.nodes.len()).rev() {
            let node = self.nodes[i];
            if node.is_leaf() {
                let start = node.left as usize;
                let end = start + node.count as usize;
                let mut b = Aabb3::EMPTY;
                for &id in &self.order[start..end] {
                    if let Some(src) = bounds.get(id as usize) {
                        b.union(src);
                    }
                }
                if !b.is_empty() {
                    self.nodes[i].min = b.min;
                    self.nodes[i].max = b.max;
                }
                continue;
            }
            let a = self.nodes[node.left as usize];
            let c = self.nodes[node.right as usize];
            let mut b = Aabb3::new(a.min, a.max);
            b.union(&Aabb3::new(c.min, c.max));
            self.nodes[i].min = b.min;
            self.nodes[i].max = b.max;
        }
        true
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn nodes_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn leaves_count(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_leaf()).count()
    }

    pub fn depth(&self) -> u32 {
        self.depth
    }

    pub fn primitives(&self) -> usize {
        self.prims
    }

    pub fn build_kind(&self) -> Build {
        self.opts.build
    }

    /// 树本体占的堆内存（结点 32 B + 顺序 4 B/图元），面板读数用。
    pub fn heap_bytes(&self) -> usize {
        self.nodes.len() * 32 + self.order.len() * 4
    }

    /// 平均叶子占用（诊断用：明显小于 `leaf` 说明数据退化）。
    pub fn leaf_mean(&self) -> f32 {
        let leaves = self.leaves_count();
        if leaves == 0 {
            return 0.0;
        }
        self.prims as f32 / leaves as f32
    }
}

/// 盒的表面积（SAH 的代价单位）。退化盒返回 0。
pub(crate) fn surface(min: Vec3, max: Vec3) -> f32 {
    let d = max - min;
    if d.x < 0.0 || d.y < 0.0 || d.z < 0.0 {
        return 0.0;
    }
    d.x * d.y + d.y * d.z + d.z * d.x
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Ray;

    /// 确定性伪随机：不用外部 crate，也不让单测结果随机器变。
    fn rng(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / 16_777_216.0
    }

    fn soup(n: usize) -> (Vec<Aabb3>, Vec<Vec3>) {
        let mut seed = 12345u32;
        let mut bounds = Vec::with_capacity(n);
        let mut cents = Vec::with_capacity(n);
        for _ in 0..n {
            let c = Vec3::new(rng(&mut seed) * 20.0 - 10.0, rng(&mut seed) * 20.0 - 10.0, rng(&mut seed) * 20.0 - 10.0);
            let h = Vec3::new(0.05 + rng(&mut seed) * 0.3, 0.05 + rng(&mut seed) * 0.3, 0.05 + rng(&mut seed) * 0.3);
            bounds.push(Aabb3::new(c - h, c + h));
            cents.push(c);
        }
        (bounds, cents)
    }

    fn strategies() -> [Build; 3] {
        [Build::Sah { bins: 16 }, Build::Median, Build::Lbvh]
    }

    #[test]
    fn every_strategy_finds_the_same_nearest() {
        let (bounds, cents) = soup(500);
        let mut seed = 999u32;
        for build in strategies() {
            let bvh = Bvh::build_with(&bounds, &cents, Opts { build, ..Opts::default() });
            assert_eq!(bvh.primitives(), 500, "{build:?} 图元数");
            for _ in 0..200 {
                let o = Vec3::new(rng(&mut seed) * 24.0 - 12.0, rng(&mut seed) * 24.0 - 12.0, rng(&mut seed) * 24.0 - 12.0);
                let d = Vec3::new(rng(&mut seed) - 0.5, rng(&mut seed) - 0.5, rng(&mut seed) - 0.5);
                if d.length() < 1.0e-3 {
                    continue;
                }
                let d = d.normalized_or_zero();
                // 暴力：最近的非空盒入口
                let mut brute: Option<(u32, f32)> = None;
                for (i, b) in bounds.iter().enumerate() {
                    if let Some(t) = t_enter(b, o, d, 1.0e3)
                        && brute.is_none_or(|(_, bt)| t < bt)
                    {
                        brute = Some((i as u32, t));
                    }
                }
                let fast = bvh.nearest(&Ray::new(o, d), 1.0e3, |id, t_max| t_enter(&bounds[id as usize], o, d, t_max));
                match (brute, fast) {
                    (None, None) => {}
                    (Some((_, bt)), Some((_, ft))) => assert!(
                        (bt - ft).abs() < 1.0e-3,
                        "{build:?} 最近距离不一致：暴力 {bt} vs 树 {ft}"
                    ),
                    (b, f) => panic!("{build:?} 命中不一致：{b:?} vs {f:?}"),
                }
            }
        }
    }

    fn t_enter(b: &Aabb3, o: Vec3, d: Vec3, t_max: f32) -> Option<f32> {
        let ray = Ray::new(o, d);
        let t = ray.intersects_aabb(b)?;
        (t <= t_max).then_some(t)
    }

    #[test]
    fn overlap_reports_every_intersecting_box_and_nothing_else() {
        let (bounds, cents) = soup(300);
        let bvh = Bvh::build_with(&bounds, &cents, Opts::default());
        let probe = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(3.0));
        let mut hits = Vec::new();
        // 树只会报「叶子盒与查询盒相交」的整叶图元（保守），精确判定在闭包里再做一次。
        bvh.overlap(&probe, |id| {
            if overlap(&bounds[id as usize], &probe) {
                hits.push(id);
            }
        });
        let want: Vec<u32> = bounds
            .iter()
            .enumerate()
            .filter(|(_, b)| overlap(b, &probe))
            .map(|(i, _)| i as u32)
            .collect();
        hits.sort_unstable();
        assert_eq!(hits, want, "盒重叠结果必须与暴力一致（保守：可多报，不许漏）");
    }

    fn overlap(a: &Aabb3, b: &Aabb3) -> bool {
        a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y && a.min.z <= b.max.z && a.max.z >= b.min.z
    }

    #[test]
    fn refit_matches_a_fresh_build_after_moving_everything() {
        let (bounds, cents) = soup(200);
        let opts = Opts::default();
        let mut bvh = Bvh::build_with(&bounds, &cents, opts);
        let moved: Vec<Aabb3> = bounds.iter().map(|b| Aabb3::new(b.min + Vec3::X, b.max + Vec3::X)).collect();
        let moved_cents: Vec<Vec3> = cents.iter().map(|c| *c + Vec3::X).collect();
        assert!(bvh.refit(&moved));
        let fresh = Bvh::build_with(&moved, &moved_cents, opts);
        // 拓扑可以不同（refit 不重排），但每个图元都必须被「盒包含」且查询命中一致。
        let o = Vec3::new(-30.0, 0.0, 0.0);
        let d = Vec3::X;
        let a = bvh.nearest(&Ray::new(o, d), 1.0e3, |id, t_max| t_enter(&moved[id as usize], o, d, t_max));
        let b = fresh.nearest(&Ray::new(o, d), 1.0e3, |id, t_max| t_enter(&moved[id as usize], o, d, t_max));
        match (a, b) {
            (Some((_, ta)), Some((_, tb))) => assert!((ta - tb).abs() < 1.0e-3),
            (None, None) => {}
            (x, y) => panic!("重拟合后查询不一致：{x:?} vs {y:?}"),
        }
    }

    #[test]
    fn degenerate_input_still_builds_and_queries() {
        // 100 个完全重合的盒：质心全同 → 必须靠「flat」判据停在叶子，不能无限分裂。
        let b = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(1.0));
        let bounds = vec![b; 100];
        for build in strategies() {
            let bvh = Bvh::build(&bounds, Opts { leaf: 4, build, ..Opts::default() });
            assert_eq!(bvh.primitives(), 100);
            assert!(bvh.depth() <= MAX_DEPTH);
            let hit = bvh.nearest(&Ray::new(Vec3::new(-10.0, 0.0, 0.0), Vec3::X), 1.0e3, |_, t_max| Some(t_max.min(11.0)));
            assert!(hit.is_some(), "{build:?} 重合盒也要能命中");
        }
    }

    #[test]
    fn empty_and_single_primitive_are_safe() {
        let empty = Bvh::build(&[], Opts::default());
        assert!(empty.is_empty());
        assert!(empty.nearest(&Ray::new(Vec3::ZERO, Vec3::X), 10.0, |_, _| None).is_none());

        let one = [Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(1.0))];
        for build in strategies() {
            let bvh = Bvh::build(&one, Opts { build, ..Opts::default() });
            assert_eq!(bvh.nodes_count(), 1);
            assert_eq!(bvh.leaves_count(), 1);
            assert!(bvh.any(&Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X), 10.0, |_, _| true));
        }
    }

    #[test]
    fn any_stops_at_the_first_hit() {
        let bounds = [Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(1.0))];
        let bvh = Bvh::build(&bounds, Opts::default());
        let mut calls = 0;
        let hit = bvh.any(&Ray::new(Vec3::new(-5.0, 0.0, 0.0), Vec3::X), 1.0e3, |_, _| {
            calls += 1;
            true
        });
        assert!(hit, "射线必须命中这个盒");
        assert_eq!(calls, 1, "遮挡查询命中就该收手，不许把叶子扫完");
    }

    #[test]
    fn build_strategies_have_sane_shape() {
        let (bounds, cents) = soup(2000);
        for build in strategies() {
            let bvh = Bvh::build_with(&bounds, &cents, Opts { build, ..Opts::default() });
            assert!(bvh.depth() >= 5, "{build:?} 2000 图元的树不该这么浅：{}", bvh.depth());
            assert!(bvh.leaf_mean() <= LEAF_MAX as f32 + 0.5, "{build:?} 叶子平均占用 {}", bvh.leaf_mean());
            assert!(bvh.heap_bytes() > 0);
        }
    }
}
