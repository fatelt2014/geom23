// USD 符合性待核：未过契约 §21 三闸
//! 构建策略：`Sah` / `Median` / `Lbvh` 三条路，产出同一份「结点表 + 图元顺序表」。
//!
//! 三者只差「怎么选切分点」，遍历代码完全共用；这是把树抽成 SDK 的直接好处——
//! 换策略不动查询，也不动调用方。

use geom23_core::math::{Aabb3, Vec3};

use crate::{BINS, LEAF_MAX, MAX_DEPTH, Node, surface};

/// 构建策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// 最长轴 + 分桶 SAH（等数量分桶，前缀/后缀盒算代价）。质量最好，构建最贵。
    Sah {
        /// 候选切分数（2..=32，实际按 `clamp` 夹）。
        bins: usize,
    },
    /// 最长轴按质心中位切：`select_nth_unstable` 线性选，整棵 O(N log N)，无前缀数组。
    Median,
    /// LBVH：Morton 码排序 + 按 Morton 前缀切分；构建最快（一次排序 + 每个内部结点一次二分）。
    Lbvh,
}

impl Default for Build {
    fn default() -> Self {
        Self::Sah { bins: BINS }
    }
}

impl Build {
    /// 简短名字（面板与日志用）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Sah { .. } => "sah",
            Self::Median => "median",
            Self::Lbvh => "lbvh",
        }
    }
}

/// 构建选项。
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// 叶子容量（叶内线性扫）。
    pub leaf: usize,
    /// 最大树深（安全阀）。
    pub max_depth: u32,
    /// 有序遍历：按子盒入口距离决定先走哪个。查询更快，代价是每个内部结点多比两次数值。
    pub ordered: bool,
    /// 构建策略。
    pub build: Build,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            leaf: LEAF_MAX,
            max_depth: MAX_DEPTH,
            ordered: true,
            build: Build::default(),
        }
    }
}

impl Opts {
    pub fn leaf_of(&self) -> usize {
        self.leaf.max(1)
    }

    pub fn depth_of(&self) -> u32 {
        self.max_depth.clamp(1, 64)
    }
}

/// 建树：返回 `(结点, 图元顺序, 树深)`。
pub(crate) fn build(
    bounds: &[Aabb3],
    centroids: &[Vec3],
    opts: Opts,
) -> (Vec<Node>, Vec<u32>, u32) {
    match opts.build {
        Build::Sah { bins } => {
            let mut b = Builder::new(bounds, centroids, opts, bins.clamp(2, 32));
            b.split(0, bounds.len() as u32, 0);
            (b.nodes, b.order, b.depth)
        }
        Build::Median => {
            let mut b = Builder::new(bounds, centroids, opts, 0);
            b.split(0, bounds.len() as u32, 0);
            (b.nodes, b.order, b.depth)
        }
        Build::Lbvh => lbvh(bounds, centroids, opts),
    }
}

struct Builder<'a> {
    bounds: &'a [Aabb3],
    centroids: &'a [Vec3],
    opts: Opts,
    /// `>= 2` 走 SAH 分桶；`0` 走中位切分。
    bins: usize,
    nodes: Vec<Node>,
    order: Vec<u32>,
    depth: u32,
    /// 前缀/后缀盒与面积（整棵构建只分配一次，逐层复用）。
    pre_min: Vec<Vec3>,
    pre_max: Vec<Vec3>,
    pre_area: Vec<f32>,
    suf_min: Vec<Vec3>,
    suf_max: Vec<Vec3>,
    suf_area: Vec<f32>,
}

impl<'a> Builder<'a> {
    fn new(bounds: &'a [Aabb3], centroids: &'a [Vec3], opts: Opts, bins: usize) -> Self {
        let n = bounds.len();
        Self {
            bounds,
            centroids,
            opts,
            bins,
            nodes: Vec::with_capacity(n * 2 + 1),
            order: (0..n as u32).collect(),
            depth: 0,
            pre_min: vec![Vec3::ZERO; n],
            pre_max: vec![Vec3::ZERO; n],
            pre_area: vec![0.0; n],
            suf_min: vec![Vec3::ZERO; n],
            suf_max: vec![Vec3::ZERO; n],
            suf_area: vec![0.0; n],
        }
    }

    /// 建一个结点（递归）。返回结点下标。
    fn split(&mut self, start: u32, count: u32, depth: u32) -> u32 {
        self.depth = self.depth.max(depth);
        let lo = start as usize;
        let hi = lo + count as usize;
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let (mut cmin, mut cmax) = (min, max);
        for i in lo..hi {
            let id = self.order[i] as usize;
            let b = self.bounds[id];
            min = min.min(b.min);
            max = max.max(b.max);
            let c = self.centroids[id];
            cmin = cmin.min(c);
            cmax = cmax.max(c);
        }
        let index = self.nodes.len() as u32;
        self.nodes.push(Node::leaf(min, max, start, count));

        let extent = cmax - cmin;
        let flat = extent.x < 1.0e-6 && extent.y < 1.0e-6 && extent.z < 1.0e-6;
        if count as usize <= self.opts.leaf_of() || flat || count < 2 || depth >= self.opts.depth_of()
        {
            return index;
        }

        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let n = count as usize;
        let cmp = |a: &u32, b: &u32| {
            let ca = self.centroids[*a as usize];
            let cb = self.centroids[*b as usize];
            let (va, vb) = match axis {
                0 => (ca.x, cb.x),
                1 => (ca.y, cb.y),
                _ => (ca.z, cb.z),
            };
            va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
        };
        let split = if self.bins >= 2 {
            // SAH：先沿最长轴排序（切分点从此数组位置取，数量天然精确），再按桶算代价。
            self.order[lo..hi].sort_unstable_by(cmp);
            self.sah_split(lo, n)
        } else {
            // 中位：`select_nth_unstable` 只排到中位，O(k) 一趟，整棵 O(N log N)。
            let mid = n / 2;
            self.order[lo..hi].select_nth_unstable_by(mid, cmp);
            mid
        }
        .clamp(1, n - 1);
        let left = self.split(start, split as u32, depth + 1);
        let right = self.split(start + split as u32, (n - split) as u32, depth + 1);
        debug_assert!(right != left, "两个子树不许共用结点");
        self.nodes[index as usize] = Node::inner(min, max, left, right);
        index
    }

    /// 全切点 SAH：前缀/后缀盒给出每个候选切点的代价，取表面积代价最小的一刀。
    ///
    /// 前缀/后缀数组本来就按每个下标算好了，所以这里不再只取等数量分桶的几个采样点——
    /// 大小面混杂时，最优切分常常落在两个等数量桶之间，采样切点会把大块都留在一边。
    /// `bins` 是候选切点上限：图元很多时间隔抽样（等数量桶），少时逐刀切。
    fn sah_split(&mut self, lo: usize, n: usize) -> usize {
        for i in 0..n {
            let id = self.order[lo + i] as usize;
            let b = self.bounds[id];
            let (mn, mx) = if i == 0 {
                (b.min, b.max)
            } else {
                (self.pre_min[i - 1].min(b.min), self.pre_max[i - 1].max(b.max))
            };
            self.pre_min[i] = mn;
            self.pre_max[i] = mx;
            self.pre_area[i] = surface(mn, mx);
        }
        for i in (0..n).rev() {
            let id = self.order[lo + i] as usize;
            let b = self.bounds[id];
            let (mn, mx) = if i == n - 1 {
                (b.min, b.max)
            } else {
                (self.suf_min[i + 1].min(b.min), self.suf_max[i + 1].max(b.max))
            };
            self.suf_min[i] = mn;
            self.suf_max[i] = mx;
            self.suf_area[i] = surface(mn, mx);
        }
        // 候选切点：`bins >= n` 时逐刀切；否则按等数量桶抽样，与旧口径兼容。
        let step = if self.bins >= n { 1 } else { (n / self.bins).max(1) };
        let mut best_cost = f32::INFINITY;
        let mut best_split = 0usize;
        let mut k = step;
        while k < n {
            let cost = self.pre_area[k - 1] * k as f32
                + self.suf_area[k] * (n - k) as f32;
            if cost < best_cost {
                best_cost = cost;
                best_split = k;
            }
            k += step;
        }
        if best_split == 0 { n / 2 } else { best_split }
    }
}

/// LBVH：Morton 码排序 + 按前缀切分。
///
/// 30 位 Morton（每轴 10 位）把质心量化到整棵树的包围盒里；排序后同前缀的图元天然相邻，
/// 于是「切在最高差异位」就是一次二分查找——整棵构建 = 一次排序 + 每个内部结点一次二分。
fn lbvh(bounds: &[Aabb3], centroids: &[Vec3], opts: Opts) -> (Vec<Node>, Vec<u32>, u32) {
    let n = bounds.len();
    let (mut cmin, mut cmax) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for c in centroids {
        if c.is_finite() {
            cmin = cmin.min(*c);
            cmax = cmax.max(*c);
        }
    }
    let span = cmax - cmin;
    let quant = |v: f32, lo: f32, s: f32| -> u32 {
        if !(s > 1.0e-9) || !v.is_finite() {
            return 0;
        }
        let t = ((v - lo) / s).clamp(0.0, 1.0);
        (t * 1023.0) as u32
    };
    let mut pairs: Vec<(u32, u32)> = (0..n)
        .map(|i| {
            let c = centroids[i];
            let x = quant(c.x, cmin.x, span.x);
            let y = quant(c.y, cmin.y, span.y);
            let z = quant(c.z, cmin.z, span.z);
            (morton(x, y, z), i as u32)
        })
        .collect();
    pairs.sort_unstable_by_key(|p| p.0);
    let keys: Vec<u32> = pairs.iter().map(|p| p.0).collect();
    let order: Vec<u32> = pairs.iter().map(|p| p.1).collect();

    struct Lb<'a> {
        bounds: &'a [Aabb3],
        order: &'a [u32],
        keys: &'a [u32],
        leaf: usize,
        max_depth: u32,
        nodes: Vec<Node>,
        depth: u32,
    }
    impl Lb<'_> {
        fn split(&mut self, start: usize, count: usize, depth: u32) -> u32 {
            self.depth = self.depth.max(depth);
            let mut b = Aabb3::EMPTY;
            for &id in &self.order[start..start + count] {
                b.union(&self.bounds[id as usize]);
            }
            if count <= self.leaf || count < 2 || depth >= self.max_depth {
                let index = self.nodes.len() as u32;
                self.nodes.push(Node::leaf(b.min, b.max, start as u32, count as u32));
                return index;
            }
            // 最高差异位 = 排序后首尾 Morton 码的公共前缀之后那一位。
            let diff = self.keys[start] ^ self.keys[start + count - 1];
            let split = if diff == 0 {
                count / 2
            } else {
                let bit = 31 - diff.leading_zeros();
                let probe = self.keys[start] | ((1u32 << bit) - 1);
                // 排序后该位为 0 的一段在前：二分找第一个大于 probe 的位置。
                let (mut lo, mut hi) = (start + 1, start + count);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if self.keys[mid] <= probe {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                (lo - start).clamp(1, count - 1)
            };
            let index = self.nodes.len() as u32;
            self.nodes.push(Node::inner(b.min, b.max, 0, 0));
            let left = self.split(start, split, depth + 1);
            let right = self.split(start + split, count - split, depth + 1);
            self.nodes[index as usize] = Node::inner(b.min, b.max, left, right);
            index
        }
    }

    let mut lb = Lb {
        bounds,
        order: &order,
        keys: &keys,
        leaf: opts.leaf_of(),
        max_depth: opts.depth_of(),
        nodes: Vec::with_capacity(n * 2 + 1),
        depth: 0,
    };
    lb.split(0, n, 0);
    let Lb { nodes, depth, .. } = lb;
    (nodes, order, depth)
}

/// Morton 码：每轴 10 位交错（x 最高位、z 最低位）。
fn morton(x: u32, y: u32, z: u32) -> u32 {
    fn part(v: u32) -> u32 {
        let mut v = v & 0x3FF;
        v = (v | (v << 16)) & 0x0300_00FF;
        v = (v | (v << 8)) & 0x0300_F00F;
        v = (v | (v << 4)) & 0x030C_30C3;
        v = (v | (v << 2)) & 0x0924_9249;
        v
    }
    (part(x) << 2) | (part(y) << 1) | part(z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bvh;

    fn rng(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / 16_777_216.0
    }

    #[test]
    fn morton_is_monotonic_per_axis() {
        assert_eq!(morton(0, 0, 0), 0);
        assert!(morton(1, 0, 0) < morton(2, 0, 0), "x 增大时 Morton 码必须单调");
        assert!(morton(0, 1, 0) < morton(0, 2, 0));
        assert!(morton(0, 0, 1) < morton(0, 0, 2));
        assert!(morton(1023, 1023, 1023) > morton(1023, 1023, 1022));
    }

    /// 大小面混杂场景：三种策略的树深 / 结点数 / 叶子占用对比（#18 取数用）。
    ///
    /// 一半图元是大盒（extent 2..6），一半是小盒（extent 0.05..0.3），散在同一空间里。
    #[test]
    fn mixed_size_soup_depth_comparison() {
        let mut seed = 20261214u32;
        let mut bounds = Vec::new();
        let mut cents = Vec::new();
        for i in 0..3000 {
            let c = Vec3::new(
                rng(&mut seed) * 40.0 - 20.0,
                rng(&mut seed) * 40.0 - 20.0,
                rng(&mut seed) * 40.0 - 20.0,
            );
            let big = i % 2 == 0;
            let h = if big {
                Vec3::new(2.0 + rng(&mut seed) * 4.0, 2.0 + rng(&mut seed) * 4.0, 2.0 + rng(&mut seed) * 4.0)
            } else {
                Vec3::splat(0.05 + rng(&mut seed) * 0.25)
            };
            bounds.push(Aabb3::from_center_extents(c, h));
            cents.push(c);
        }
        for build in [Build::Sah { bins: 16 }, Build::Median, Build::Lbvh] {
            let bvh = Bvh::build_with(&bounds, &cents, Opts { build, ..Opts::default() });
            eprintln!(
                "混合尺寸 {build:?}: depth {}, nodes {}, leaves {}, leaf_mean {:.2}, heap {} B",
                bvh.depth(),
                bvh.nodes_count(),
                bvh.leaves_count(),
                bvh.leaf_mean(),
                bvh.heap_bytes()
            );
            assert!(bvh.depth() <= MAX_DEPTH);
            assert_eq!(bvh.primitives(), 3000);
        }
    }

    #[test]
    fn lbvh_splits_four_quadrants_into_two_and_two() {
        let bounds: Vec<Aabb3> = [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)]
            .iter()
            .map(|(x, y)| Aabb3::from_center_extents(Vec3::new(*x, *y, 0.0), Vec3::splat(0.5)))
            .collect();
        let cents: Vec<Vec3> = bounds.iter().map(Aabb3::center).collect();
        let (nodes, order, _) = lbvh(
            &bounds,
            &cents,
            Opts {
                leaf: 1,
                build: Build::Lbvh,
                ..Opts::default()
            },
        );
        assert_eq!(order.len(), 4);
        let root = nodes[0];
        assert!(!root.is_leaf(), "4 个图元、叶容量 1，根必须是内部结点");
        fn cover(nodes: &[Node], idx: u32) -> usize {
            let n = nodes[idx as usize];
            if n.is_leaf() {
                return n.count as usize;
            }
            cover(nodes, n.left) + cover(nodes, n.right)
        }
        assert_eq!(cover(&nodes, root.left), 2, "左孩子必须拿两个象限");
        assert_eq!(cover(&nodes, root.right), 2, "右孩子必须拿两个象限");
    }
}
