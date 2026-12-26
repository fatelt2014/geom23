// 代码风格鸿蒙化
// USD 未涉及：BVH 是纯几何加速结构，只认包围盒与求交闭包，不读写 USD。
//! 是什么：加速结构——BVH 的构建、遍历与重拟合，只认「包围盒 + 求交闭包」，不认识场景与网格。
//! 参数和返回：`Bvh::build(bounds, Opts)` → 树；`nearest` / `any` / `overlap` 查询；`refit(bounds)` 改盒不重建。
//! 一般用法：静态几何建一次（`Build::Sah`）；每帧变动的图元用 `Build::Lbvh` 重建或 `refit`；查询时把求交写进闭包。
//! 用在几何：CPU 光追（`geom23_soft::path`）、视口拾取、后续的剔除与编辑层查询。
//!
//! 迁自 V2 `01_sdk/l0_geom23_core/bvh`（SAH 分桶 / Morton LBVH / 叶子布局 / 有序遍历 / 重拟合 /
//! 维护策略 / 三角形汤适配器 / BLAS-TLAS），按 V3 契约口径落地：
//!
//! - **数值**：V2 是 f32 内部口径；V3 按 `00_doc/00_契约.md` §2.2「存储与交换 f64」全部用 f64，
//!   包围盒 / 射线 / 点向量复用 `geom23_contracts::base::{BBox3D, Ray3D, Point3D, Vector3}`（§10-12 不另造类型）；
//! - **命名**：按 V3 鸿蒙风格统一 snake_case（V2 的 `buildWith` / `nodesCount` / `leafMean` 等改
//!   `build_with` / `nodes_count` / `leaf_mean`）；
//! - **归属**：V2 是独立 crate `l0_geom23_core::bvh`；V3 由 `01_设计方案.md` 规定 BVH 归共享数学内核
//!   `geom23_math`，故落在 `geom23_math::bvh`，能力层彼此零依赖不另开 crate。
//!
//! ## 三种构建策略（`Build`）
//!
//! | 策略 | 核心方法 | 判断依据 | 用在哪 |
//! |---|---|---|---|
//! | `Sah { bins }` | 最长轴 + 分桶 SAH，前缀/后缀盒算代价 | 构建时间不在乎、查询质量优先；静态几何 | 光追场景 |
//! | `Median` | 最长轴按质心中位切（`select_nth_unstable_by`） | 想要 SAH 八成质量、但要 O(N log N) 无前缀数组 | 中等网格 |
//! | `Lbvh` | Morton 码排序 + 前缀中位切，无 SAH 代价 | 构建速度第一、质量可妥协（每帧重建/懒建） | 拾取、动态场景 |
//!
//! 未实现且**故意不实现**的两类：`Wide/MBVH`（要 SIMD 或 GPU 遍历单元才有收益）、
//! `SBVH/TRBVH/PRBVH`（离线质量优化，构建贵一个量级，本项目没有离线管线）。
//!
//! ## 两条不变式
//!
//! 1. **构建必须收敛**：所有质心重合、退化三角形、重复盒都必须能建出一棵树（否则查询挂死）；
//! 2. **查询必须保守**：`overlap` 允许多报（错剔一个物体是画面少东西），`nearest` 不许漏。
//!
//! 热路径约定：`nearest` / `any` 的遍历栈是栈上定长数组（`STACK`），**零堆分配**；`ordered = true`
//! 时按子盒入口距离决定先走哪一个；`nearest` 的闭包拿到的 `t_max` 是**当前最优**（越小越早剪枝）。

use crate::bbox::{
    center, empty, intersects, is_empty as box_is_empty, ray_hit as ray_box_hit, ray_triangle,
    surface_area, union,
};
use crate::mat::Mat4;
use geom23_contracts::base::{BBox3D, Point3D, Ray3D, Vector3};

/// 叶子容量缺省值（叶内线性扫，4 是「盒测试省下的比叶内多扫的少」的经验点）。
pub const LEAF_MAX: usize = 4;
/// SAH 分桶数缺省值。
pub const BINS: usize = 16;
/// 最大树深（安全阀：防退化数据把递归拖到栈爆）。
pub const MAX_DEPTH: u32 = 32;
/// 遍历栈深上限。树深被 `max_depth` 夹在 64 以内，最坏每层留一个兄弟结点，128 足够。
const STACK: usize = 128;

// ═══════════════════════════════════════════════════════════════════════════
// 一、构建策略与选项
// ═══════════════════════════════════════════════════════════════════════════

/// 构建策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// 最长轴 + 分桶 SAH（等数量分桶，前缀/后缀盒算代价）。质量最好，构建最贵。
    Sah {
        /// 候选切分数（2..=32，实际按 `clamp` 夹）。
        bins: usize,
    },
    /// 最长轴按质心中位切：`select_nth_unstable_by` 线性选，整棵 O(N log N)，无前缀数组。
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
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sah { .. } => "sah",
            Self::Median => "median",
            Self::Lbvh => "lbvh",
        }
    }
}

/// 构建选项。
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// 改叶子容量（`0` 按 1 算，见 [`Self::leaf_count`]）。
    #[must_use]
    pub const fn with_leaf(mut self, leaf: usize) -> Self {
        self.leaf = leaf;
        self
    }

    /// 改最大树深（生效值夹在 `1..=64`，见 [`Self::depth_limit`]）。
    #[must_use]
    pub const fn with_max_depth(mut self, max_depth: u32) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// 开关有序遍历。
    #[must_use]
    pub const fn with_ordered(mut self, ordered: bool) -> Self {
        self.ordered = ordered;
        self
    }

    /// 换构建策略。
    #[must_use]
    pub const fn with_build(mut self, build: Build) -> Self {
        self.build = build;
        self
    }

    /// 生效叶子容量（至少 1）。
    #[must_use]
    pub const fn leaf_count(&self) -> usize {
        if self.leaf == 0 {
            1
        } else {
            self.leaf
        }
    }

    /// 生效最大树深（夹到 `1..=64`）。
    #[must_use]
    pub const fn depth_limit(&self) -> u32 {
        if self.max_depth < 1 {
            1
        } else if self.max_depth > 64 {
            64
        } else {
            self.max_depth
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 二、树本体
// ═══════════════════════════════════════════════════════════════════════════

/// 一个 BVH 结点：`Leaf` 存 `order[start..start + count]` 图元下标，`Inner` 存左右孩子下标。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Node {
    /// 叶子：`order[start..start + count]` 是图元下标。
    Leaf {
        bounds: BBox3D,
        start: usize,
        count: usize,
    },
    /// 内部结点。
    Inner {
        bounds: BBox3D,
        left: usize,
        right: usize,
    },
}

impl Node {
    fn bounds(&self) -> &BBox3D {
        match self {
            Self::Leaf { bounds, .. } | Self::Inner { bounds, .. } => bounds,
        }
    }

    const fn is_leaf(&self) -> bool {
        matches!(self, Self::Leaf { .. })
    }
}

/// 一棵建好的 BVH。
///
/// 只存「图元顺序表 + 结点表 + 图元包围盒镜像」，不存图元本身：图元留在调用方的数组里，
/// 查询用闭包取。这样拾取可以借 `Mesh` 的顶点数组、光追可以借 `Scene` 的三角，零拷贝。
/// `prims` 镜像只用于 `prim_bounds` / `leaf_surface_ratio` / `refit` 长度校验与 `PartialEq`。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bvh {
    nodes: Vec<Node>,
    /// 图元下标（`0..primitives`），叶子内连续。
    order: Vec<usize>,
    /// 按建树输入同序保存的图元包围盒（与 `order` 里的下标对应）。
    prims: Vec<BBox3D>,
    /// 树深（根为第 0 层，空树为 0）。
    depth: u32,
    /// 建树选项。
    opts: Opts,
}

impl Bvh {
    /// 按包围盒建树（质心取盒中心）。图元下标 = 传入数组下标；空输入得到空树。
    #[must_use]
    pub fn build(bounds: &[BBox3D], opts: Opts) -> Self {
        let centroids: Vec<Point3D> = bounds.iter().map(center).collect();
        Self::build_with(bounds, &centroids, opts)
    }

    /// 按包围盒 + 显式质心建树。
    ///
    /// 球的质心是球心、三角的质心是三点平均——两者都不等于盒中心；分裂轴与排序用质心，
    /// 盒只用于「这一坨要不要测」。质心可以给得不准（退化时退回盒中心），但不许给 NaN；
    /// 包围盒与质心长度必须一一对应（少一个就有一片几何永远查不到）。
    #[must_use]
    pub fn build_with(bounds: &[BBox3D], centroids: &[Point3D], opts: Opts) -> Self {
        assert_eq!(
            bounds.len(),
            centroids.len(),
            "包围盒与质心必须一一对应（少一个就有一片几何永远查不到）"
        );
        let n = bounds.len();
        if n == 0 {
            return Self {
                opts,
                ..Self::default()
            };
        }
        let (nodes, order, depth) = build_tree(bounds, centroids, opts);
        Self {
            nodes,
            order,
            prims: bounds.to_vec(),
            depth,
            opts,
        }
    }

    /// 重拟合：拓扑不动，只按新包围盒自底向上更新结点盒（`bounds` 必须与建树时同序同长）。
    ///
    /// 用在「位置变、个数不变」：球在动、太阳在转、蒙皮顶点小幅位移。拓扑变了（增删图元）
    /// 必须重建——重拟合不会分裂也不会合并结点。
    ///
    /// 返回是否真的重拟合了（树为空或长度不符时返回 `false`，调用方应改走重建）。
    pub fn refit(&mut self, bounds: &[BBox3D]) -> bool {
        if self.nodes.is_empty() || bounds.len() != self.prims.len() {
            return false;
        }
        // 结点按 DFS 前序压入，孩子下标恒大于父亲：倒序一趟就是「孩子先于父亲」的后序。
        for i in (0..self.nodes.len()).rev() {
            let node = self.nodes[i];
            match node {
                Node::Leaf { start, count, .. } => {
                    let end = start + count;
                    let mut box_ = empty();
                    for &id in &self.order[start..end] {
                        if let Some(src) = bounds.get(id) {
                            box_ = union(&box_, src);
                        }
                    }
                    if !box_is_empty(&box_) {
                        self.nodes[i] = Node::Leaf {
                            bounds: box_,
                            start,
                            count,
                        };
                    }
                }
                Node::Inner { left, right, .. } => {
                    let merged = union(self.nodes[left].bounds(), self.nodes[right].bounds());
                    self.nodes[i] = Node::Inner {
                        bounds: merged,
                        left,
                        right,
                    };
                }
            }
        }
        // 长度已在入口校验相等；原地复制，避免每帧 `to_vec()` 分配/释放一份图元包围盒。
        self.prims.as_mut_slice().copy_from_slice(bounds);
        true
    }

    /// 是否空树。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// 图元包围盒（与建树输入同序）。
    #[must_use]
    pub fn prim_bounds(&self, index: usize) -> Option<BBox3D> {
        self.prims.get(index).copied()
    }

    /// 结点数（面板 / 诊断用）。
    #[must_use]
    pub fn nodes_count(&self) -> usize {
        self.nodes.len()
    }

    /// 叶子结点数。
    #[must_use]
    pub fn leaves_count(&self) -> usize {
        self.nodes.iter().filter(|node| node.is_leaf()).count()
    }

    /// 树深。
    #[must_use]
    pub const fn depth(&self) -> u32 {
        self.depth
    }

    /// 图元数。
    #[must_use]
    pub fn primitives(&self) -> usize {
        self.prims.len()
    }

    /// 建树策略。
    #[must_use]
    pub const fn build_kind(&self) -> Build {
        self.opts.build
    }

    /// 建树选项。
    #[must_use]
    pub const fn opts(&self) -> Opts {
        self.opts
    }

    /// 整棵树的盒（空树返回 `None`）；剔除统计与调试用。
    #[must_use]
    pub fn root_bounds(&self) -> Option<BBox3D> {
        self.nodes.first().map(|node| *node.bounds())
    }

    /// 树本体占的堆内存（结点 + 顺序表 + 图元盒镜像），面板读数用。
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        self.nodes.len() * core::mem::size_of::<Node>()
            + self.order.len() * core::mem::size_of::<usize>()
            + self.prims.len() * core::mem::size_of::<BBox3D>()
    }

    /// 平均叶子占用（诊断用：明显小于 `leaf` 说明数据退化）。
    #[must_use]
    pub fn leaf_mean(&self) -> f64 {
        let leaves = self.leaves_count();
        if leaves == 0 {
            return 0.0;
        }
        self.prims.len() as f64 / leaves as f64
    }

    /// 退化度量：叶子结点盒的总表面积 / 图元盒的总表面积。
    ///
    /// 刚建好时叶子盒就是图元盒的并集，比值接近 1（叶子里有几个图元时略大于 1）；
    /// `refit` 只能放大叶子盒，所以比值单调上升。这是 refit 质量的唯一廉价指标：
    /// 遍历代价约等于「盒测试次数 × 盒面积」，而盒测试次数由树形决定，树形不变。
    ///
    /// `bounds` 必须与建树时同序同长；不符时返回 1.0（等于「没退化」，让调用方走原逻辑）。
    #[must_use]
    pub fn leaf_surface_ratio(&self, bounds: &[BBox3D]) -> f64 {
        if self.nodes.is_empty() || bounds.len() != self.prims.len() {
            return 1.0;
        }
        let mut leaf = 0.0f64;
        for node in &self.nodes {
            if node.is_leaf() {
                leaf += surface_area(node.bounds());
            }
        }
        let mut prims = 0.0f64;
        for bounds in bounds {
            prims += surface_area(bounds);
        }
        if prims <= 0.0 || leaf <= 0.0 {
            return 1.0;
        }
        leaf / prims
    }

    /// 盒最近命中（只看图元包围盒入口距离，不做精确求交）：返图元下标与 `t`。
    ///
    /// 精确求交用 [`Self::nearest`] 把求交闭包传进来；这条留给「盒级粗筛」口径。
    #[must_use]
    pub fn ray_hit(&self, ray: &Ray3D) -> Option<(usize, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        self.nearest(ray, f64::INFINITY, |id, t_max| {
            ray_box_hit(&self.prims[id], ray).filter(|t| *t <= t_max)
        })
    }

    /// 最近命中：闭包 `(图元下标, 当前最优 t) -> Option<t>`，返回 `(图元下标, t)`。
    ///
    /// 闭包拿到的 `t_max` 是**当前最优**（不是调用方传的初值）：能早退就得早退，
    /// 这是 BVH 唯一能拿到「子线性」的原因。`t` 越大越远，`t < t_min` 的命中由闭包自己挡。
    ///
    /// 平局稳定：同 `t` 取最小图元下标（与 V2 的「先到先得」不同，V3 快照基线要求同输入
    /// 同输出与遍历次序无关）；返回的 `t` 严格小于初值 `t_max` 或等于已命中的更优值。
    /// 热路径零分配（栈上定长栈 `STACK`）。
    pub fn nearest(
        &self,
        ray: &Ray3D,
        t_max: f64,
        mut hit: impl FnMut(usize, f64) -> Option<f64>,
    ) -> Option<(usize, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = safe_inv(ray.direction);
        let mut best: Option<(usize, f64)> = None;
        let mut best_t = t_max;
        let mut stack = [(0usize, 0.0f64); STACK];
        let mut top = 1usize;
        let root_entry = slab_entry(self.nodes[0].bounds(), ray.origin, inv, best_t)?;
        stack[0] = (0, root_entry);
        while top > 0 {
            top -= 1;
            let (index, entry) = stack[top];
            if entry > best_t {
                continue;
            }
            let node = &self.nodes[index];
            match *node {
                Node::Leaf { start, count, .. } => {
                    for &id in &self.order[start..start + count] {
                        let Some(t) = hit(id, best_t) else {
                            continue;
                        };
                        if t < 0.0 || t > t_max {
                            continue;
                        }
                        let accept = match best {
                            None => t < best_t,
                            Some((best_id, best_d)) => t < best_d || (t == best_d && id < best_id),
                        };
                        if accept {
                            best = Some((id, t));
                            best_t = t;
                        }
                    }
                }
                Node::Inner { left, right, .. } => {
                    if top + 2 > STACK {
                        continue;
                    }
                    let left_entry = slab_entry(self.nodes[left].bounds(), ray.origin, inv, best_t);
                    let right_entry =
                        slab_entry(self.nodes[right].bounds(), ray.origin, inv, best_t);
                    push_children(
                        &mut stack,
                        &mut top,
                        self.opts.ordered,
                        (left, left_entry),
                        (right, right_entry),
                    );
                }
            }
        }
        best
    }

    /// 遮挡查询：任一次命中就返回 `true`（不找最近，也不再往下走）。
    ///
    /// 闭包 `(图元下标, t_max) -> bool` 返回 `true` 表示「这一颗挡住了」；命中即收手。
    /// 热路径零分配（栈上定长栈 `STACK`）。
    pub fn any(&self, ray: &Ray3D, t_max: f64, mut hit: impl FnMut(usize, f64) -> bool) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = safe_inv(ray.direction);
        let mut stack = [(0usize, 0.0f64); STACK];
        let mut top = 1usize;
        let Some(root_entry) = slab_entry(self.nodes[0].bounds(), ray.origin, inv, t_max) else {
            return false;
        };
        stack[0] = (0, root_entry);
        while top > 0 {
            top -= 1;
            let (index, entry) = stack[top];
            if entry > t_max {
                continue;
            }
            let node = &self.nodes[index];
            match *node {
                Node::Leaf { start, count, .. } => {
                    for &id in &self.order[start..start + count] {
                        if hit(id, t_max) {
                            return true;
                        }
                    }
                }
                Node::Inner { left, right, .. } => {
                    if top + 2 > STACK {
                        continue;
                    }
                    let left_entry = slab_entry(self.nodes[left].bounds(), ray.origin, inv, t_max);
                    let right_entry =
                        slab_entry(self.nodes[right].bounds(), ray.origin, inv, t_max);
                    push_children(
                        &mut stack,
                        &mut top,
                        self.opts.ordered,
                        (left, left_entry),
                        (right, right_entry),
                    );
                }
            }
        }
        false
    }

    /// 盒重叠：把「盒子与查询盒可能相交」的叶子里的图元全报给闭包（**保守，可多报**）。
    ///
    /// 为什么允许粗：剔除的正确方向是「多报 = 多画一点」，而「漏报 = 画面缺东西」不可接受。
    /// 需要精确的调用方在闭包里再做一次逐图元判定。
    pub fn overlap(&self, query: &BBox3D, mut visit: impl FnMut(usize)) {
        if self.nodes.is_empty() || box_is_empty(query) {
            return;
        }
        let mut stack = [0usize; STACK];
        let mut top = 1usize;
        stack[0] = 0;
        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top]];
            if !intersects(node.bounds(), query) {
                continue;
            }
            match *node {
                Node::Leaf { start, count, .. } => {
                    for &id in &self.order[start..start + count] {
                        visit(id);
                    }
                }
                Node::Inner { left, right, .. } => {
                    if top + 2 <= STACK {
                        stack[top] = left;
                        top += 1;
                        stack[top] = right;
                        top += 1;
                    }
                }
            }
        }
    }

    /// 区间内的**全部**候选：返回与射线在 `[t_min, t_max]` 内相交的图元下标，按升序。
    ///
    /// 与 [`Self::nearest`] 的分工：那条给「最近一个」，这条给「候选集合」——
    /// 碰撞、遮挡剔除、拾取优先级这类需要多候选的场合用本方法，别在调用侧遍历所有图元。
    /// 平局稳定：结果按图元下标升序（不看树遍历次序）。会分配 `Vec`，热路径优先用
    /// `nearest` / `any`（零分配）。
    #[must_use]
    pub fn candidate_indices(&self, ray: &Ray3D, t_min: f64, t_max: f64) -> Vec<usize> {
        if self.nodes.is_empty() || t_max < t_min {
            return Vec::new();
        }
        let inv = safe_inv(ray.direction);
        let mut hits = Vec::new();
        let mut stack = [0usize; STACK];
        let mut top = 1usize;
        stack[0] = 0;
        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top]];
            if !slab_overlaps(node.bounds(), ray.origin, inv, t_min, t_max) {
                continue;
            }
            match *node {
                Node::Leaf { start, count, .. } => {
                    for &id in &self.order[start..start + count] {
                        if slab_overlaps(&self.prims[id], ray.origin, inv, t_min, t_max) {
                            hits.push(id);
                        }
                    }
                }
                Node::Inner { left, right, .. } => {
                    if top + 2 <= STACK {
                        stack[top] = left;
                        top += 1;
                        stack[top] = right;
                        top += 1;
                    }
                }
            }
        }
        hits.sort_unstable();
        hits
    }
}

/// 按入口距离把两个孩子压栈（栈后进先出：先压远的、再压近的，近的先出栈）。
fn push_children(
    stack: &mut [(usize, f64); STACK],
    top: &mut usize,
    ordered: bool,
    (left, left_entry): (usize, Option<f64>),
    (right, right_entry): (usize, Option<f64>),
) {
    if ordered {
        match (left_entry, right_entry) {
            // 右孩子更近：先压左，再压右 → 右先出栈。
            (Some(x), Some(y)) if y < x => {
                stack[*top] = (left, x);
                *top += 1;
                stack[*top] = (right, y);
                *top += 1;
            }
            // 左不更远：先压右，再压左 → 左先出栈。
            (Some(x), Some(y)) => {
                stack[*top] = (right, y);
                *top += 1;
                stack[*top] = (left, x);
                *top += 1;
            }
            (Some(x), None) => {
                stack[*top] = (left, x);
                *top += 1;
            }
            (None, Some(y)) => {
                stack[*top] = (right, y);
                *top += 1;
            }
            (None, None) => {}
        }
    } else {
        if let Some(x) = left_entry {
            stack[*top] = (left, x);
            *top += 1;
        }
        if let Some(y) = right_entry {
            stack[*top] = (right, y);
            *top += 1;
        }
    }
}

/// 1/x，0 附近夹成 ±1e12（slab 里 `0 * inf` 会出 NaN，直接毁掉整帧）。
fn safe_inv(v: Vector3) -> Vector3 {
    let one = |x: f64| {
        if x.abs() < 1.0e-12 {
            if x < 0.0 {
                -1.0e12
            } else {
                1.0e12
            }
        } else {
            1.0 / x
        }
    };
    Vector3 {
        x: one(v.x),
        y: one(v.y),
        z: one(v.z),
    }
}

/// 盒的射线入口距离：盒与射线不相交（或整段都在 `t_max` 之后）时返回 `None`。
///
/// 一次算完 slab 数学并返回入口距离：遍历栈里存「结点下标 + 入口距离」，
/// 出栈时只比一次 `entry > best_t` 就能剪枝，盒测试只做一次。
fn slab_entry(bounds: &BBox3D, origin: Point3D, inv: Vector3, t_max: f64) -> Option<f64> {
    let t1 = [
        (bounds.min.x - origin.x) * inv.x,
        (bounds.min.y - origin.y) * inv.y,
        (bounds.min.z - origin.z) * inv.z,
    ];
    let t2 = [
        (bounds.max.x - origin.x) * inv.x,
        (bounds.max.y - origin.y) * inv.y,
        (bounds.max.z - origin.z) * inv.z,
    ];
    let lo = [t1[0].min(t2[0]), t1[1].min(t2[1]), t1[2].min(t2[2])];
    let hi = [t1[0].max(t2[0]), t1[1].max(t2[1]), t1[2].max(t2[2])];
    let enter = lo[0].max(lo[1]).max(lo[2]).max(0.0);
    let exit = hi[0].min(hi[1]).min(hi[2]).min(t_max);
    (enter <= exit).then_some(enter)
}

/// 射线与盒在 `[t_min, t_max]` 区间内是否相交（slab 法，返回区间是否非空）。
fn slab_overlaps(bounds: &BBox3D, origin: Point3D, inv: Vector3, t_min: f64, t_max: f64) -> bool {
    if t_max < t_min {
        return false;
    }
    let t1 = [
        (bounds.min.x - origin.x) * inv.x,
        (bounds.min.y - origin.y) * inv.y,
        (bounds.min.z - origin.z) * inv.z,
    ];
    let t2 = [
        (bounds.max.x - origin.x) * inv.x,
        (bounds.max.y - origin.y) * inv.y,
        (bounds.max.z - origin.z) * inv.z,
    ];
    let near = t1[0].min(t2[0]).max(t1[1].min(t2[1])).max(t1[2].min(t2[2]));
    let far = t1[0].max(t2[0]).min(t1[1].max(t2[1])).min(t1[2].max(t2[2]));
    near <= t_max && far >= t_min
}

// ═══════════════════════════════════════════════════════════════════════════
// 三、构建（SAH / Median / LBVH）
// ═══════════════════════════════════════════════════════════════════════════

/// 建树：返回 `(结点, 图元顺序, 树深)`。
fn build_tree(
    bounds: &[BBox3D],
    centroids: &[Point3D],
    opts: Opts,
) -> (Vec<Node>, Vec<usize>, u32) {
    match opts.build {
        Build::Sah { bins } => {
            let mut builder = Builder::new(bounds, centroids, opts, bins.clamp(2, 32));
            builder.split(0, bounds.len(), 0);
            (builder.nodes, builder.order, builder.depth)
        }
        Build::Median => {
            let mut builder = Builder::new(bounds, centroids, opts, 0);
            builder.split(0, bounds.len(), 0);
            (builder.nodes, builder.order, builder.depth)
        }
        Build::Lbvh => lbvh(bounds, centroids, opts),
    }
}

struct Builder<'a> {
    bounds: &'a [BBox3D],
    centroids: &'a [Point3D],
    opts: Opts,
    /// `>= 2` 走 SAH 分桶；`0` 走中位切分。
    bins: usize,
    nodes: Vec<Node>,
    order: Vec<usize>,
    depth: u32,
    /// 前缀/后缀盒与面积（整棵构建只分配一次，逐层复用）。
    pre_min: Vec<Point3D>,
    pre_max: Vec<Point3D>,
    pre_area: Vec<f64>,
    suf_min: Vec<Point3D>,
    suf_max: Vec<Point3D>,
    suf_area: Vec<f64>,
}

impl<'a> Builder<'a> {
    fn new(bounds: &'a [BBox3D], centroids: &'a [Point3D], opts: Opts, bins: usize) -> Self {
        let n = bounds.len();
        Self {
            bounds,
            centroids,
            opts,
            bins,
            nodes: Vec::with_capacity(n * 2 + 1),
            order: (0..n).collect(),
            depth: 0,
            pre_min: vec![Point3D::default(); n],
            pre_max: vec![Point3D::default(); n],
            pre_area: vec![0.0; n],
            suf_min: vec![Point3D::default(); n],
            suf_max: vec![Point3D::default(); n],
            suf_area: vec![0.0; n],
        }
    }

    /// 建一个结点（递归）。返回结点下标。
    fn split(&mut self, start: usize, count: usize, depth: u32) -> usize {
        self.depth = self.depth.max(depth);
        let end = start + count;
        let mut bounds = empty();
        let mut cmin = Point3D {
            x: f64::INFINITY,
            y: f64::INFINITY,
            z: f64::INFINITY,
        };
        let mut cmax = Point3D {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
            z: f64::NEG_INFINITY,
        };
        for &id in &self.order[start..end] {
            bounds = union(&bounds, &self.bounds[id]);
            let c = self.centroids[id];
            cmin.x = cmin.x.min(c.x);
            cmin.y = cmin.y.min(c.y);
            cmin.z = cmin.z.min(c.z);
            cmax.x = cmax.x.max(c.x);
            cmax.y = cmax.y.max(c.y);
            cmax.z = cmax.z.max(c.z);
        }
        let index = self.nodes.len();
        self.nodes.push(Node::Leaf {
            bounds,
            start,
            count,
        });

        let extent = Vector3 {
            x: cmax.x - cmin.x,
            y: cmax.y - cmin.y,
            z: cmax.z - cmin.z,
        };
        let flat = extent.x < 1.0e-6 && extent.y < 1.0e-6 && extent.z < 1.0e-6;
        if count <= self.opts.leaf_count() || flat || count < 2 || depth >= self.opts.depth_limit()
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
        let centroids = self.centroids;
        let cmp = |a: &usize, b: &usize| {
            let ca = centroids[*a];
            let cb = centroids[*b];
            let ord = match axis {
                0 => ca.x.total_cmp(&cb.x),
                1 => ca.y.total_cmp(&cb.y),
                _ => ca.z.total_cmp(&cb.z),
            };
            ord.then_with(|| a.cmp(b))
        };
        let split = if self.bins >= 2 {
            // SAH：先沿最长轴排序（切分点从此数组位置取，数量天然精确），再按桶算代价。
            self.order[start..end].sort_unstable_by(cmp);
            self.sah_split(start, count)
        } else {
            // 中位：`select_nth_unstable_by` 只排到中位，O(k) 一趟，整棵 O(N log N)。
            let mid = count / 2;
            self.order[start..end].select_nth_unstable_by(mid, cmp);
            mid
        }
        .clamp(1, count - 1);
        let left = self.split(start, split, depth + 1);
        let right = self.split(start + split, count - split, depth + 1);
        debug_assert!(right != left, "两个子树不许共用结点");
        self.nodes[index] = Node::Inner {
            bounds,
            left,
            right,
        };
        index
    }

    /// 全切点 SAH：前缀/后缀盒给出每个候选切点的代价，取表面积代价最小的一刀。
    ///
    /// 前缀/后缀数组本来就按每个下标算好了，所以这里不再只取等数量分桶的几个采样点——
    /// 大小面混杂时，最优切分常常落在两个等数量桶之间，采样切点会把大块都留在一边。
    /// `bins` 是候选切点上限：图元很多时间隔抽样（等数量桶），少时逐刀切。
    fn sah_split(&mut self, start: usize, count: usize) -> usize {
        for i in 0..count {
            let b = self.bounds[self.order[start + i]];
            let (min, max) = if i == 0 {
                (b.min, b.max)
            } else {
                (
                    Point3D {
                        x: self.pre_min[i - 1].x.min(b.min.x),
                        y: self.pre_min[i - 1].y.min(b.min.y),
                        z: self.pre_min[i - 1].z.min(b.min.z),
                    },
                    Point3D {
                        x: self.pre_max[i - 1].x.max(b.max.x),
                        y: self.pre_max[i - 1].y.max(b.max.y),
                        z: self.pre_max[i - 1].z.max(b.max.z),
                    },
                )
            };
            self.pre_min[i] = min;
            self.pre_max[i] = max;
            self.pre_area[i] = surface_area(&BBox3D { min, max });
        }
        for i in (0..count).rev() {
            let b = self.bounds[self.order[start + i]];
            let (min, max) = if i == count - 1 {
                (b.min, b.max)
            } else {
                (
                    Point3D {
                        x: self.suf_min[i + 1].x.min(b.min.x),
                        y: self.suf_min[i + 1].y.min(b.min.y),
                        z: self.suf_min[i + 1].z.min(b.min.z),
                    },
                    Point3D {
                        x: self.suf_max[i + 1].x.max(b.max.x),
                        y: self.suf_max[i + 1].y.max(b.max.y),
                        z: self.suf_max[i + 1].z.max(b.max.z),
                    },
                )
            };
            self.suf_min[i] = min;
            self.suf_max[i] = max;
            self.suf_area[i] = surface_area(&BBox3D { min, max });
        }
        // 候选切点：`bins >= count` 时逐刀切；否则按等数量桶抽样。
        let step = if self.bins >= count {
            1
        } else {
            (count / self.bins).max(1)
        };
        let mut best_cost = f64::INFINITY;
        let mut best_split = 0usize;
        let mut k = step;
        while k < count {
            let cost = self.pre_area[k - 1] * k as f64 + self.suf_area[k] * (count - k) as f64;
            if cost < best_cost {
                best_cost = cost;
                best_split = k;
            }
            k += step;
        }
        if best_split == 0 {
            count / 2
        } else {
            best_split
        }
    }
}

/// LBVH：Morton 码排序 + 按前缀切分。
///
/// 30 位 Morton（每轴 10 位）把质心量化到整棵树的包围盒里；排序后同前缀的图元天然相邻，
/// 于是「切在最高差异位」就是一次二分查找——整棵构建 = 一次排序 + 每个内部结点一次二分。
fn lbvh(bounds: &[BBox3D], centroids: &[Point3D], opts: Opts) -> (Vec<Node>, Vec<usize>, u32) {
    let n = bounds.len();
    let mut cmin = [f64::INFINITY; 3];
    let mut cmax = [f64::NEG_INFINITY; 3];
    for c in centroids {
        let values = [c.x, c.y, c.z];
        for axis in 0..3 {
            if values[axis].is_finite() {
                cmin[axis] = cmin[axis].min(values[axis]);
                cmax[axis] = cmax[axis].max(values[axis]);
            }
        }
    }
    let quant = |v: f64, lo: f64, span: f64| -> u32 {
        if !(span.is_finite() && span > 1.0e-9) || !v.is_finite() {
            return 0;
        }
        let t = ((v - lo) / span).clamp(0.0, 1.0);
        (t * 1023.0) as u32
    };
    let mut pairs: Vec<(u32, usize)> = (0..n)
        .map(|i| {
            let c = centroids[i];
            let x = quant(c.x, cmin[0], cmax[0] - cmin[0]);
            let y = quant(c.y, cmin[1], cmax[1] - cmin[1]);
            let z = quant(c.z, cmin[2], cmax[2] - cmin[2]);
            (morton(x, y, z), i)
        })
        .collect();
    pairs.sort_unstable_by_key(|pair| (pair.0, pair.1));
    let keys: Vec<u32> = pairs.iter().map(|pair| pair.0).collect();
    let order: Vec<usize> = pairs.iter().map(|pair| pair.1).collect();
    let mut nodes = Vec::with_capacity(n * 2 + 1);
    let mut depth = 0u32;
    lbvh_split(
        &mut LbvhCtx {
            bounds,
            order: &order,
            keys: &keys,
            leaf: opts.leaf_count(),
            max_depth: opts.depth_limit(),
            nodes: &mut nodes,
            depth: &mut depth,
        },
        0,
        n,
        0,
    );
    (nodes, order, depth)
}

struct LbvhCtx<'a> {
    bounds: &'a [BBox3D],
    order: &'a [usize],
    keys: &'a [u32],
    leaf: usize,
    max_depth: u32,
    nodes: &'a mut Vec<Node>,
    depth: &'a mut u32,
}

fn lbvh_split(ctx: &mut LbvhCtx<'_>, start: usize, count: usize, depth: u32) -> usize {
    *ctx.depth = (*ctx.depth).max(depth);
    let mut bounds = empty();
    for &id in &ctx.order[start..start + count] {
        bounds = union(&bounds, &ctx.bounds[id]);
    }
    if count <= ctx.leaf || count < 2 || depth >= ctx.max_depth {
        let index = ctx.nodes.len();
        ctx.nodes.push(Node::Leaf {
            bounds,
            start,
            count,
        });
        return index;
    }
    // 最高差异位 = 排序后首尾 Morton 码的公共前缀之后那一位。
    let diff = ctx.keys[start] ^ ctx.keys[start + count - 1];
    let split = if diff == 0 {
        count / 2
    } else {
        let bit = 31 - diff.leading_zeros();
        let probe = ctx.keys[start] | ((1u32 << bit) - 1);
        // 排序后该位为 0 的一段在前：二分找第一个大于 probe 的位置。
        let (mut lo, mut hi) = (start + 1, start + count);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ctx.keys[mid] <= probe {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo - start).clamp(1, count - 1)
    };
    let index = ctx.nodes.len();
    ctx.nodes.push(Node::Inner {
        bounds,
        left: 0,
        right: 0,
    });
    let left = lbvh_split(ctx, start, split, depth + 1);
    let right = lbvh_split(ctx, start + split, count - split, depth + 1);
    ctx.nodes[index] = Node::Inner {
        bounds,
        left,
        right,
    };
    index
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

// ═══════════════════════════════════════════════════════════════════════════
// 四、三角形汤适配器（TriSoup）
// ═══════════════════════════════════════════════════════════════════════════

/// 一次三角形命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriHit {
    /// 三角形序号（`indices[i * 3 .. i * 3 + 3]`）。
    pub tri: u32,
    /// 沿射线的距离。射线的 `direction` **未归一化时 `t` 与它同尺度**（对象空间拾取就靠这条）。
    pub t: f64,
}

/// 一份三角形索引（树本体）。
///
/// **不持有几何**：位置 / 索引留在调用方（`Mesh` 的 SoA 镜像、场景三角池），这里只存树。
/// 命中时把同一份几何传回来即可——零拷贝，也不会出现「索引与树脱同步」。
#[derive(Clone, Debug, Default)]
pub struct TriSoup {
    bvh: Bvh,
    /// 有效三角形数（跳过越界索引的坏三角后的数量；`bvh.prims` 按真实三角形序号排布，
    /// 长度等于 `indices.len() / 3`，因此不能直接用 `bvh.primitives()` 当有效数）。
    valid_tris: usize,
}

impl TriSoup {
    /// 按三角形汤建树：`positions` 是顶点位置（`[x, y, z]`），`indices` 每三个一组。
    ///
    /// 越界索引与退化三角形（面积近 0）参与的盒会退化成一条线 / 一个点：仍然能建、能查，
    /// 只是不会命中——**不许因为一个坏三角形让整次拾取失效**。
    #[must_use]
    pub fn build(positions: &[[f64; 3]], indices: &[u32], opts: Opts) -> Self {
        let total_tris = indices.len() / 3;
        let mut bounds = Vec::with_capacity(total_tris);
        let mut cents = Vec::with_capacity(total_tris);
        let mut map: Vec<usize> = Vec::with_capacity(total_tris);
        for tri in 0..total_tris {
            let Some((a, b, c)) = corners(positions, indices, tri) else {
                // 索引越界：这一片不进入树（宁可少拾一个坏三角形，也不让整次拾取失效）。
                continue;
            };
            bounds.push(box_of(&[a, b, c]));
            // 质心用三点平均，不用盒中心：细长三角形的盒中心会跑到几何外面，分裂轴就选歪了。
            cents.push(Point3D {
                x: (a.x + b.x + c.x) / 3.0,
                y: (a.y + b.y + c.y) / 3.0,
                z: (a.z + b.z + c.z) / 3.0,
            });
            map.push(tri);
        }
        let valid_tris = bounds.len();
        let mut bvh = remapped(Bvh::build_with(&bounds, &cents, opts), &map);
        if valid_tris != total_tris {
            // `order` 已换成真实三角形序号，`prims` 也要按同一索引口径展开：
            // 否则经 `as_bvh()` 的 ray_hit / candidate_indices / refit 会用真实序号越界访问。
            let mut full_prims = vec![empty(); total_tris];
            for (compact, &real) in map.iter().enumerate() {
                if let Some(source) = bvh.prims.get(compact) {
                    if let Some(slot) = full_prims.get_mut(real) {
                        *slot = *source;
                    }
                }
            }
            bvh.prims = full_prims;
        }
        Self { bvh, valid_tris }
    }

    /// 是否空树。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bvh.is_empty()
    }

    /// 有效三角形数（跳过越界索引的坏三角）。
    #[must_use]
    pub fn triangles(&self) -> usize {
        self.valid_tris
    }

    /// 结点数。
    #[must_use]
    pub fn nodes(&self) -> usize {
        self.bvh.nodes_count()
    }

    /// 树深。
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.bvh.depth()
    }

    /// 树本体堆字节。
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }

    /// 底层树（需要 `overlap` / `refit` 时用）。
    #[must_use]
    pub fn as_bvh(&self) -> &Bvh {
        &self.bvh
    }

    /// 最近命中（双面：不做背面剔除，薄片与翻错面的模型也要能选中）。
    #[must_use]
    pub fn nearest(
        &self,
        ray: &Ray3D,
        positions: &[[f64; 3]],
        indices: &[u32],
        t_max: f64,
    ) -> Option<TriHit> {
        let (tri, t) = self.bvh.nearest(ray, t_max, |id, best| {
            let (a, b, c) = corners(positions, indices, id)?;
            ray_triangle(ray, a, b, c).filter(|t| *t <= best)
        })?;
        Some(TriHit { tri: tri as u32, t })
    }

    /// 遮挡查询：任意一个三角形挡住就是 `true`（阴影 / 可见性用）。
    #[must_use]
    pub fn any(&self, ray: &Ray3D, positions: &[[f64; 3]], indices: &[u32], t_max: f64) -> bool {
        self.bvh.any(ray, t_max, |id, best| {
            let Some((a, b, c)) = corners(positions, indices, id) else {
                return false;
            };
            ray_triangle(ray, a, b, c).is_some_and(|t| t <= best)
        })
    }
}

/// 由三个点取轴对齐盒。
fn box_of(points: &[Point3D; 3]) -> BBox3D {
    let mut bounds = empty();
    for &point in points {
        bounds = union(
            &bounds,
            &BBox3D {
                min: point,
                max: point,
            },
        );
    }
    bounds
}

/// 第 `tri` 个三角形的三个顶点（对象空间）。索引越界返回 `None`。
fn corners(
    positions: &[[f64; 3]],
    indices: &[u32],
    tri: usize,
) -> Option<(Point3D, Point3D, Point3D)> {
    let at = |k: usize| -> Option<Point3D> {
        let p = positions.get(*indices.get(tri * 3 + k)? as usize)?;
        Some(Point3D {
            x: p[0],
            y: p[1],
            z: p[2],
        })
    };
    Some((at(0)?, at(1)?, at(2)?))
}

/// 把树的图元下标从「紧凑数组下标」换回「三角形序号」（升序保平局仍成立）。
///
/// 只改 `order`；`TriSoup::build` 随后会把 `prims` 也展开到真实三角形序号（见调用处）。
fn remapped(mut bvh: Bvh, map: &[usize]) -> Bvh {
    if map.len() == bvh.prims.len() && map.iter().enumerate().all(|(i, &v)| i == v) {
        return bvh;
    }
    for id in &mut bvh.order {
        if let Some(&real) = map.get(*id) {
            *id = real;
        }
    }
    bvh
}

// ═══════════════════════════════════════════════════════════════════════════
// 五、维护策略（refit 还是 rebuild）
// ═══════════════════════════════════════════════════════════════════════════

/// 维护频率：由消费者声明。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Needs {
    /// 每帧都要准（光追的阴影与反射）。脏就 refit，退化就 rebuild。
    EveryFrame,
    /// 有变化才要准（视口剔除、拾取）。不脏就完全不动。
    #[default]
    OnChange,
    /// 只由调用方手动维护（一次性烘好的静态加速结构、导出前的临时树）。
    Manual,
}

/// 维护阈值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// 维护频率（由消费者声明）。
    pub needs: Needs,
    /// 退化倍数：`ratio > baseline * degrade` 时改走重建。
    pub degrade: f64,
    /// 连续 refit 次数上限：到顶就重建一次，给树一次「重新长好」的机会。
    /// `0` = 不允许 refit（有脏就整棵重建），不是「无上限」。
    pub max_refits: u32,
}

impl Policy {
    /// 按频率建默认阈值（`degrade = 1.6`、`max_refits = 64`）。
    #[must_use]
    pub const fn new(needs: Needs) -> Self {
        Self {
            needs,
            degrade: 1.6,
            max_refits: 64,
        }
    }

    /// 改退化倍数（小于 1 夹到 1：等于「刚建好就算退化」，会把每帧都变成重建）。
    #[must_use]
    pub fn with_degrade(mut self, degrade: f64) -> Self {
        self.degrade = if degrade < 1.0 { 1.0 } else { degrade };
        self
    }

    /// 改连续 refit 次数上限。
    #[must_use]
    pub const fn with_max_refits(mut self, max_refits: u32) -> Self {
        self.max_refits = max_refits;
        self
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self::new(Needs::OnChange)
    }
}

/// 这一帧对加速结构的处置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Maint {
    /// 什么都不做（不脏、或 `Manual`）。
    Skip,
    /// 拓扑没变：只更新盒。
    Refit,
    /// 拓扑变了，或退化超阈值：整棵重建。
    Rebuild,
}

impl Maint {
    /// 是否要整棵重建。
    #[must_use]
    pub const fn rebuilds(self) -> bool {
        matches!(self, Self::Rebuild)
    }

    /// 是否要动树（`Skip` 之外都算）。
    #[must_use]
    pub const fn touches(self) -> bool {
        !matches!(self, Self::Skip)
    }
}

/// 维护读数（面板「加速结构」那几行）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// 累计 refit 次数。
    pub refits: u64,
    /// 累计重建次数。
    pub rebuilds: u64,
    /// 累计跳过次数。
    pub skips: u64,
    /// 因退化而重建的次数（与「拓扑变了」分开计，用来判断阈值定得对不对）。
    pub degrade_rebuilds: u64,
}

/// 维护记账与决策。
#[derive(Clone, Debug)]
pub struct Maintainer {
    policy: Policy,
    /// 自上次重建以来连续 refit 的次数。
    refits: u32,
    /// 上一次重建时的退化度量（基准）。
    baseline: f64,
    /// 累计读数。
    stats: Stats,
}

impl Maintainer {
    /// 建账：`baseline` 先按 1.0 算，第一次 `observe_build` 会校正。
    #[must_use]
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            refits: 0,
            baseline: 1.0,
            stats: Stats::default(),
        }
    }

    /// 当前策略。
    #[must_use]
    pub const fn policy(&self) -> Policy {
        self.policy
    }

    /// 换策略（面板改档）：把 refit 计数清零，让新策略从干净状态起算。
    pub fn set_policy(&mut self, policy: Policy) {
        self.policy = policy;
        self.refits = 0;
    }

    /// 记下「刚建好时的退化度量」。重建之后必须调，否则基准会一直是最老的。
    pub fn observe_build(&mut self, ratio: f64) {
        if ratio.is_finite() && ratio > 0.0 {
            self.baseline = ratio.max(1.0);
        }
        self.refits = 0;
    }

    /// 当前退化基准。
    #[must_use]
    pub const fn baseline(&self) -> f64 {
        self.baseline
    }

    /// 决策：脏了要不要动、动的话 refit 还是 rebuild。
    ///
    /// `topology` 由调用方判断（图元个数 / 索引变了），树自己看不出来——refit 会静默返回
    /// `false`，但那时已经白花了一次遍历。
    pub fn plan(&mut self, dirty: bool, topology: bool, ratio: f64) -> Maint {
        if topology {
            return Maint::Rebuild;
        }
        if !dirty || self.policy.needs == Needs::Manual {
            return Maint::Skip;
        }
        // 退化优先于「省一次重建」：树一旦散开，后面每帧都在付白测的钱。
        if ratio.is_finite() && ratio > self.baseline * self.policy.degrade {
            return Maint::Rebuild;
        }
        // 到上限就重建；`max_refits == 0` 表示一次 refit 都不给（有脏直接重建）。
        if self.refits >= self.policy.max_refits {
            return Maint::Rebuild;
        }
        Maint::Refit
    }

    /// 记账（执行完之后的实际结果）。`degraded` 为真表示这次重建是「退化」引起的。
    pub fn note(&mut self, done: Maint, degraded: bool) {
        match done {
            Maint::Skip => self.stats.skips += 1,
            Maint::Refit => {
                self.stats.refits += 1;
                self.refits = self.refits.saturating_add(1);
            }
            Maint::Rebuild => {
                self.stats.rebuilds += 1;
                if degraded {
                    self.stats.degrade_rebuilds += 1;
                }
                self.refits = 0;
            }
        }
    }

    /// 累计读数。
    #[must_use]
    pub const fn stats(&self) -> Stats {
        self.stats
    }

    /// 连续 refit 次数（面板「距上次重建」）。
    #[must_use]
    pub const fn refits_since_build(&self) -> u32 {
        self.refits
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 六、两层加速结构（BLAS / TLAS）
// ═══════════════════════════════════════════════════════════════════════════

/// 一份底层加速结构（BLAS）：装一份局部几何的树 + 局部紧盒。
///
/// BLAS 不认识实例：它只回答「局部空间里这棵树的盒 / 遍历」。实例变换留在 [`Instance`] 上。
#[derive(Clone, Debug)]
pub struct Blas {
    bvh: Bvh,
    bounds: BBox3D,
}

impl Blas {
    /// 按局部包围盒建树（质心可显式给；退化时用盒中心）。
    #[must_use]
    pub fn build(bounds: &[BBox3D], centroids: &[Point3D], opts: Opts) -> Self {
        let bvh = Bvh::build_with(bounds, centroids, opts);
        let mut bounds_all = empty();
        for bounds in bounds {
            bounds_all = union(&bounds_all, bounds);
        }
        Self {
            bvh,
            bounds: bounds_all,
        }
    }

    /// 局部紧盒（未变换到世界）。
    #[must_use]
    pub const fn bounds(&self) -> &BBox3D {
        &self.bounds
    }

    /// 局部树（遍历闭包由调用方按局部图元池取几何）。
    #[must_use]
    pub const fn bvh(&self) -> &Bvh {
        &self.bvh
    }

    /// 局部图元数。
    #[must_use]
    pub fn primitives(&self) -> usize {
        self.bvh.primitives()
    }

    /// 树本体堆字节（面板读数用）。
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }
}

/// 一个实例：引用哪份 BLAS、世界变换、世界紧盒。
///
/// `transform` 只供下游闭包把射线 / 点搬进 BLAS 局部空间；TLAS 遍历看的是 [`Self::bounds`]。
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    /// BLAS 下标（进 [`Tlas::blases`] 取局部树）。
    pub blas: u32,
    /// 模型矩阵（局部 → 世界）。
    pub transform: Mat4,
    /// 世界空间紧盒。
    pub bounds: BBox3D,
}

/// 建树 / 重拟合耗时读数（台账取数入口：建树 ≤100 ms、refit ≤2 ms 的对照基准）。
///
/// 只记耗时与树形态，不存几何；阈值随机器变，案例侧只报实测毫秒，不在这里卡死线。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TlasTiming {
    /// 建树耗时（毫秒，串行 `build`）。
    pub build_ms: f64,
    /// 最近一次 refit 耗时（毫秒）。
    pub refit_ms: f64,
    /// 实例数。
    pub instances: usize,
    /// TLAS 结点数。
    pub nodes: usize,
    /// TLAS 树深。
    pub depth: u32,
}

/// 顶层加速结构（TLAS）：实例层 BVH，叶图元是 [`Instance`]。
#[derive(Clone, Debug)]
pub struct Tlas {
    bvh: Bvh,
    instances: Vec<Instance>,
    blases: Vec<Blas>,
}

impl Tlas {
    /// 建树：`blases` 是全部局部树，`instances` 按世界盒排进顶层树。
    ///
    /// 实例个数为 0 时返回空树；查询全部早退，不许 panic。
    #[must_use]
    pub fn build(blases: Vec<Blas>, instances: Vec<Instance>, opts: Opts) -> Self {
        let scene: Vec<BBox3D> = instances.iter().map(|instance| instance.bounds).collect();
        let centroids: Vec<Point3D> = scene.iter().map(center).collect();
        let bvh = Bvh::build_with(&scene, &centroids, opts);
        Self {
            bvh,
            instances,
            blases,
        }
    }

    /// 建树并记建树毫秒：返回树与 [`TlasTiming`] 读数。
    #[must_use]
    pub fn build_timed(
        blases: Vec<Blas>,
        instances: Vec<Instance>,
        opts: Opts,
    ) -> (Self, TlasTiming) {
        let started = std::time::Instant::now();
        let tlas = Self::build(blases, instances, opts);
        let build_ms = started.elapsed().as_secs_f64() * 1000.0;
        let timing = TlasTiming {
            build_ms,
            refit_ms: 0.0,
            instances: tlas.instance_count(),
            nodes: tlas.nodes_count(),
            depth: tlas.depth(),
        };
        (tlas, timing)
    }

    /// 重拟合并记毫秒；结果写回 `timing.refit_ms`，返回值语义与 [`Self::refit`] 相同。
    pub fn refit_timed(&mut self, world_bounds: &[BBox3D], timing: &mut TlasTiming) -> bool {
        let started = std::time::Instant::now();
        let ok = self.refit(world_bounds);
        timing.refit_ms = started.elapsed().as_secs_f64() * 1000.0;
        ok
    }

    /// 重拟合：实例个数与顺序不变、只动了位置时，按新世界盒自底向上更新 TLAS 结点盒。
    ///
    /// 返回是否真的重拟合了（树为空或长度不符返回 `false`，调用方应改走重建）。
    /// 拓扑变了（增删实例、换 BLAS）必须 [`Tlas::build`] 重建——refit 不会分裂或合并结点。
    pub fn refit(&mut self, world_bounds: &[BBox3D]) -> bool {
        if !self.bvh.refit(world_bounds) {
            return false;
        }
        for (instance, bounds) in self.instances.iter_mut().zip(world_bounds.iter()) {
            instance.bounds = *bounds;
        }
        true
    }

    /// 是否空树。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bvh.is_empty()
    }

    /// 实例表。
    #[must_use]
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// 局部树表。
    #[must_use]
    pub fn blases(&self) -> &[Blas] {
        &self.blases
    }

    /// 取某个实例。
    #[must_use]
    pub fn instance(&self, index: u32) -> Option<&Instance> {
        self.instances.get(index as usize)
    }

    /// 改写某个实例（变换 / 世界盒）。改完调 [`Self::refit`] 更新树的上层盒。
    pub fn set_instance(&mut self, index: usize, instance: Instance) -> bool {
        match self.instances.get_mut(index) {
            Some(slot) => {
                *slot = instance;
                true
            }
            None => false,
        }
    }

    /// 实例数。
    #[must_use]
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// TLAS 树深（诊断 / 面板用）。
    #[must_use]
    pub const fn depth(&self) -> u32 {
        self.bvh.depth()
    }

    /// TLAS 结点数。
    #[must_use]
    pub fn nodes_count(&self) -> usize {
        self.bvh.nodes_count()
    }

    /// 树本体堆字节（TLAS 结点 + 顺序表；BLAS 另计 [`Blas::heap_bytes`]）。
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }

    /// 下游一：拾取 / 光追最近命中。
    ///
    /// 闭包参数：`(实例下标, BLAS, 实例, 当前最优 t)`；局部求交由闭包做，返回命中距离。
    /// TLAS 只负责「盒筛到候选实例 → 交给闭包进 BLAS」，与单层树的 [`Bvh::nearest`] 同口径。
    pub fn nearest(
        &self,
        ray: &Ray3D,
        t_max: f64,
        mut hit: impl FnMut(usize, &Blas, &Instance, f64) -> Option<f64>,
    ) -> Option<(usize, f64)> {
        self.bvh.nearest(ray, t_max, |inst, best| {
            let instance = self.instances.get(inst)?;
            let blas = self.blases.get(instance.blas as usize)?;
            hit(inst, blas, instance, best)
        })
    }

    /// 下游二：光追遮挡（阴影 / 可见性）——任一实例局部命中即返回 `true`。
    pub fn any(
        &self,
        ray: &Ray3D,
        t_max: f64,
        mut hit: impl FnMut(usize, &Blas, &Instance) -> bool,
    ) -> bool {
        self.bvh.any(ray, t_max, |inst, _best| {
            let Some(instance) = self.instances.get(inst) else {
                return false;
            };
            let Some(blas) = self.blases.get(instance.blas as usize) else {
                return false;
            };
            hit(inst, blas, instance)
        })
    }

    /// 下游三：剔除宽相——盒子与查询盒相交的实例全部报给闭包（保守，可多报）。
    ///
    /// 闭包参数：`(实例下标, 实例)`。
    pub fn overlap(&self, probe: &BBox3D, mut visit: impl FnMut(usize, &Instance)) {
        self.bvh.overlap(probe, |inst| {
            if let Some(instance) = self.instances.get(inst) {
                if intersects(&instance.bounds, probe) {
                    visit(inst, instance);
                }
            }
        });
    }

    /// 下游四：对象点查询——包含该点的实例全部报给闭包。
    ///
    /// 与 [`Self::overlap`] 走同一份树，只是查询盒退化成一个点；粗筛在 TLAS，精确命中由调用方在闭包里做。
    pub fn point_query(&self, point: Point3D, mut visit: impl FnMut(usize, &Instance)) {
        let probe = BBox3D {
            min: point,
            max: point,
        };
        self.overlap(&probe, |inst, instance| {
            let bounds = instance.bounds;
            if point.x >= bounds.min.x
                && point.x <= bounds.max.x
                && point.y >= bounds.min.y
                && point.y <= bounds.max.y
                && point.z >= bounds.min.z
                && point.z <= bounds.max.z
            {
                visit(inst, instance);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    fn unit_box(offset: f64) -> BBox3D {
        BBox3D {
            min: p(offset, 0.0, 0.0),
            max: p(offset + 1.0, 1.0, 1.0),
        }
    }

    fn axis_ray(origin: (f64, f64, f64), direction: (f64, f64, f64)) -> Ray3D {
        Ray3D {
            origin: p(origin.0, origin.1, origin.2),
            direction: Vector3 {
                x: direction.0,
                y: direction.1,
                z: direction.2,
            },
        }
    }

    /// 确定性伪随机（不用外部 crate，单测结果不随机器变）。
    fn rng(seed: &mut u32) -> f64 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(*seed >> 8) / 16_777_216.0
    }

    fn soup(n: usize, seed: u32) -> (Vec<BBox3D>, Vec<Point3D>) {
        let mut s = seed;
        let mut bounds = Vec::with_capacity(n);
        let mut cents = Vec::with_capacity(n);
        for _ in 0..n {
            let c = p(
                rng(&mut s) * 20.0 - 10.0,
                rng(&mut s) * 20.0 - 10.0,
                rng(&mut s) * 20.0 - 10.0,
            );
            let h = [
                0.05 + rng(&mut s) * 0.6,
                0.05 + rng(&mut s) * 0.6,
                0.05 + rng(&mut s) * 0.6,
            ];
            bounds.push(BBox3D {
                min: p(c.x - h[0], c.y - h[1], c.z - h[2]),
                max: p(c.x + h[0], c.y + h[1], c.z + h[2]),
            });
            cents.push(c);
        }
        (bounds, cents)
    }

    fn strategies() -> [Build; 3] {
        [Build::Sah { bins: 16 }, Build::Median, Build::Lbvh]
    }

    /// 暴力盒入口距离（与遍历用的同一套 slab 口径）。
    fn enter(bounds: &BBox3D, ray: &Ray3D) -> Option<f64> {
        let inv = safe_inv(ray.direction);
        slab_entry(bounds, ray.origin, inv, f64::INFINITY)
    }

    fn overlap_by_box(a: &BBox3D, b: &BBox3D) -> bool {
        intersects(a, b)
    }

    #[test]
    fn every_strategy_finds_the_same_nearest() {
        let (bounds, cents) = soup(300, 12345);
        let mut seed = 999u32;
        for build in strategies() {
            let bvh = Bvh::build_with(
                &bounds,
                &cents,
                Opts {
                    build,
                    ..Opts::default()
                },
            );
            assert_eq!(bvh.primitives(), 300, "{build:?} 图元数");
            for _ in 0..200 {
                let o = p(
                    rng(&mut seed) * 26.0 - 13.0,
                    rng(&mut seed) * 26.0 - 13.0,
                    rng(&mut seed) * 26.0 - 13.0,
                );
                let d = Vector3 {
                    x: rng(&mut seed) - 0.5,
                    y: rng(&mut seed) - 0.5,
                    z: rng(&mut seed) - 0.5,
                };
                if d.x * d.x + d.y * d.y + d.z * d.z < 1.0e-6 {
                    continue;
                }
                let ray = Ray3D {
                    origin: o,
                    direction: d,
                };
                let mut brute: Option<f64> = None;
                for bounds in &bounds {
                    if let Some(t) = enter(bounds, &ray).filter(|t| *t < 1.0e3) {
                        brute = Some(brute.map_or(t, |b: f64| b.min(t)));
                    }
                }
                let fast = bvh.nearest(&ray, 1.0e3, |id, t_max| {
                    enter(&bounds[id], &ray).filter(|t| *t <= t_max)
                });
                match (brute, fast) {
                    (None, None) => {}
                    (Some(b), Some((_, f))) => assert!(
                        (b - f).abs() < 1.0e-9,
                        "{build:?} 最近距离不一致：暴力 {b} vs 树 {f}"
                    ),
                    (x, y) => panic!("{build:?} 命中不一致：{x:?} vs {y:?}"),
                }
            }
        }
    }

    #[test]
    fn any_matches_brute_force_on_random_rays() {
        let (bounds, cents) = soup(240, 99);
        let bvh = Bvh::build_with(&bounds, &cents, Opts::default());
        let mut s = 31u32;
        for _ in 0..1500 {
            let o = p(
                rng(&mut s) * 26.0 - 13.0,
                rng(&mut s) * 26.0 - 13.0,
                rng(&mut s) * 26.0 - 13.0,
            );
            let d = Vector3 {
                x: rng(&mut s) - 0.5,
                y: rng(&mut s) - 0.5,
                z: rng(&mut s) - 0.5,
            };
            if d.x * d.x + d.y * d.y + d.z * d.z < 1.0e-6 {
                continue;
            }
            let ray = Ray3D {
                origin: o,
                direction: d,
            };
            let brute = bounds.iter().any(|b| enter(b, &ray).is_some());
            let fast = bvh.any(&ray, 1.0e3, |id, _| enter(&bounds[id], &ray).is_some());
            assert_eq!(brute, fast, "遮挡结果与暴力不一致");
        }
    }

    #[test]
    fn overlap_reports_every_intersecting_box_and_nothing_else() {
        let (bounds, cents) = soup(300, 777);
        let bvh = Bvh::build_with(&bounds, &cents, Opts::default());
        let probe = BBox3D {
            min: p(-3.0, -3.0, -3.0),
            max: p(3.0, 3.0, 3.0),
        };
        let mut hits = Vec::new();
        // 树只会报「叶子盒与查询盒相交」的整叶图元（保守），精确判定在闭包里再做一次。
        bvh.overlap(&probe, |id| {
            if overlap_by_box(&bounds[id], &probe) {
                hits.push(id);
            }
        });
        let mut want: Vec<usize> = bounds
            .iter()
            .enumerate()
            .filter(|(_, b)| overlap_by_box(b, &probe))
            .map(|(i, _)| i)
            .collect();
        hits.sort_unstable();
        want.sort_unstable();
        assert_eq!(
            hits, want,
            "盒重叠结果必须与暴力一致（保守：可多报，不许漏）"
        );
    }

    #[test]
    fn refit_matches_a_fresh_build_after_moving_everything() {
        let (bounds, cents) = soup(200, 4242);
        let opts = Opts::default();
        let mut bvh = Bvh::build_with(&bounds, &cents, opts);
        let moved: Vec<BBox3D> = bounds
            .iter()
            .map(|b| BBox3D {
                min: p(b.min.x + 1.0, b.min.y, b.min.z),
                max: p(b.max.x + 1.0, b.max.y, b.max.z),
            })
            .collect();
        let moved_cents: Vec<Point3D> = cents.iter().map(|c| p(c.x + 1.0, c.y, c.z)).collect();
        assert!(bvh.refit(&moved));
        let fresh = Bvh::build_with(&moved, &moved_cents, opts);
        // 拓扑可以不同（refit 不重排），但查询命中必须一致。
        let ray = axis_ray((-30.0, 0.0, 0.0), (1.0, 0.0, 0.0));
        let a = bvh.nearest(&ray, 1.0e3, |id, t_max| {
            enter(&moved[id], &ray).filter(|t| *t <= t_max)
        });
        let b = fresh.nearest(&ray, 1.0e3, |id, t_max| {
            enter(&moved[id], &ray).filter(|t| *t <= t_max)
        });
        match (a, b) {
            (Some((_, ta)), Some((_, tb))) => assert!((ta - tb).abs() < 1.0e-9),
            (None, None) => {}
            (x, y) => panic!("重拟合后查询不一致：{x:?} vs {y:?}"),
        }
        assert!(!bvh.refit(&moved[..10]), "长度不符必须拒绝并让调用方重建");
    }

    #[test]
    fn degenerate_input_still_builds_and_queries() {
        // 100 个完全重合的盒：质心全同 → 必须靠「flat」判据停在叶子，不能无限分裂。
        let bounds = vec![unit_box(0.0); 100];
        for build in strategies() {
            let bvh = Bvh::build(
                &bounds,
                Opts {
                    leaf: 4,
                    build,
                    ..Opts::default()
                },
            );
            assert_eq!(bvh.primitives(), 100);
            assert!(bvh.depth() <= MAX_DEPTH);
            let hit = bvh.nearest(
                &axis_ray((-10.0, 0.5, 0.5), (1.0, 0.0, 0.0)),
                1.0e3,
                |_, t_max| Some(t_max.min(11.0)),
            );
            assert!(hit.is_some(), "{build:?} 重合盒也要能命中");
        }
    }

    #[test]
    fn empty_and_single_primitive_are_safe() {
        let empty = Bvh::build(&[], Opts::default());
        assert!(empty.is_empty());
        assert!(empty
            .nearest(&axis_ray((0.0, 0.0, 0.0), (1.0, 0.0, 0.0)), 10.0, |_, _| {
                None
            })
            .is_none());
        assert!(empty
            .ray_hit(&axis_ray((0.0, 0.0, 0.0), (1.0, 0.0, 0.0)))
            .is_none());

        let one = [unit_box(0.0)];
        for build in strategies() {
            let bvh = Bvh::build(
                &one,
                Opts {
                    build,
                    ..Opts::default()
                },
            );
            assert_eq!(bvh.nodes_count(), 1);
            assert_eq!(bvh.leaves_count(), 1);
            assert!(bvh.any(
                &axis_ray((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0)),
                10.0,
                |_, _| true
            ));
        }
    }

    #[test]
    fn any_stops_at_the_first_hit() {
        let bounds = [unit_box(0.0)];
        let bvh = Bvh::build(&bounds, Opts::default());
        let mut calls = 0;
        let hit = bvh.any(
            &axis_ray((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0)),
            1.0e3,
            |_, _| {
                calls += 1;
                true
            },
        );
        assert!(hit, "射线必须命中这个盒");
        assert_eq!(calls, 1, "遮挡查询命中就该收手，不许把叶子扫完");
    }

    #[test]
    fn nearest_ties_take_the_smallest_primitive_index() {
        // 四个重合盒：入口距离同为 5.0，无论遍历次序先碰到谁，结果都必须是下标 0。
        let bounds = vec![unit_box(0.0); 4];
        for ordered in [true, false] {
            for build in strategies() {
                let bvh = Bvh::build(
                    &bounds,
                    Opts {
                        leaf: 1,
                        ordered,
                        build,
                        ..Opts::default()
                    },
                );
                let ray = axis_ray((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0));
                let hit = bvh.nearest(&ray, 1.0e3, |id, t_max| {
                    enter(&bounds[id], &ray).filter(|t| *t <= t_max)
                });
                assert_eq!(hit, Some((0, 5.0)), "{build:?} ordered={ordered}");
            }
        }
        // 最近命中严格小于 t_max：恰好等于初值的命中不算。
        let bvh = Bvh::build(&bounds[..1], Opts::default());
        let ray = axis_ray((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0));
        assert_eq!(bvh.nearest(&ray, 5.0, |_, _| Some(5.0)), None);
        assert!(bvh.nearest(&ray, 6.0, |_, _| Some(5.0)).is_some());
    }

    #[test]
    fn build_strategies_have_sane_shape() {
        let (bounds, cents) = soup(2000, 31415);
        for build in strategies() {
            let bvh = Bvh::build_with(
                &bounds,
                &cents,
                Opts {
                    build,
                    ..Opts::default()
                },
            );
            assert!(
                bvh.depth() >= 5,
                "{build:?} 2000 图元的树不该这么浅：{}",
                bvh.depth()
            );
            assert!(
                bvh.leaf_mean() <= LEAF_MAX as f64 + 0.5,
                "{build:?} 叶子平均占用 {}",
                bvh.leaf_mean()
            );
            assert!(bvh.heap_bytes() > 0);
            assert!(bvh.root_bounds().is_some());
            assert_eq!(bvh.opts().build, build);
        }
    }

    #[test]
    fn ray_hit_and_candidates_keep_box_contract() {
        // 16 个盒子沿 x 排开，各占 [2i, 2i+1]；y/z 都是 [0,1]。
        let prims: Vec<BBox3D> = (0..16).map(|i| unit_box(i as f64 * 2.0)).collect();
        let bvh = Bvh::build(&prims, Opts::default());
        let ray = axis_ray((-1.0, 0.5, 0.5), (1.0, 0.0, 0.0));
        let (index, _t) = bvh.ray_hit(&ray).expect("应命中");
        assert_eq!(index, 0, "最近的盒是最左边 0 号");

        // 全区间：16 个全中，且按下标升序。
        assert_eq!(
            bvh.candidate_indices(&ray, 0.0, f64::INFINITY),
            (0..16).collect::<Vec<_>>()
        );
        // 截到 t <= 5.5：只覆盖 x ∈ [-1,4.5]，即 0/1/2 三个盒（盒 2 起点 x=4，t=5）。
        assert_eq!(bvh.candidate_indices(&ray, 0.0, 5.5), vec![0, 1, 2]);
        // t_min 把前面全排掉，只剩 x >= 3 的盒（t >= 4）。
        assert_eq!(
            bvh.candidate_indices(&ray, 27.0, f64::INFINITY),
            vec![13, 14, 15]
        );
        assert!(Bvh::build(&[], Opts::default())
            .candidate_indices(&ray, 0.0, f64::INFINITY)
            .is_empty());
        assert_eq!(bvh.prim_bounds(15), Some(prims[15]));
        assert_eq!(
            bvh.leaf_surface_ratio(&prims),
            bvh.leaf_surface_ratio(&prims),
            "退化度量对同一份输入稳定"
        );
        // 同一份输入建出的树逐项相等（下游场景结构体可继续 derive(PartialEq)）。
        assert_eq!(bvh, Bvh::build(&prims, Opts::default()));
    }

    #[test]
    fn tri_soup_nearest_and_any_match_geometry() {
        let positions = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 3.0],
            [2.0, 0.0, 3.0],
            [0.0, 2.0, 3.0],
        ];
        let indices = [0u32, 1, 2, 3, 4, 5, 99, 100, 101];
        let soup = TriSoup::build(&positions, &indices, Opts::default());
        assert_eq!(soup.triangles(), 2, "越界索引的坏三角不进树");
        assert_eq!(soup.nodes(), 1);
        assert_eq!(soup.depth(), 0);
        assert!(soup.heap_bytes() > 0);
        assert!(!soup.is_empty());
        let ray = axis_ray((0.5, 0.5, -1.0), (0.0, 0.0, 1.0));
        let hit = soup
            .nearest(&ray, &positions, &indices, f64::INFINITY)
            .expect("应命中 z=0 的三角");
        assert_eq!(hit.tri, 0);
        assert!((hit.t - 1.0).abs() < 1.0e-9);
        assert!(soup.any(&ray, &positions, &indices, f64::INFINITY));
        let miss = axis_ray((5.0, 5.0, -1.0), (0.0, 0.0, 1.0));
        assert!(!soup.any(&miss, &positions, &indices, f64::INFINITY));
        assert!(TriSoup::default().is_empty());
    }

    #[test]
    fn tri_soup_as_bvh_queries_survive_skipped_bad_triangles() {
        let positions = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 3.0],
            [2.0, 0.0, 3.0],
            [0.0, 2.0, 3.0],
        ];
        // 第 0 个三角形索引越界被跳过：有效三角形的真实序号是 1、2，不是 0、1。
        let indices = [99u32, 100, 101, 0, 1, 2, 3, 4, 5];
        let soup = TriSoup::build(&positions, &indices, Opts::default());
        assert_eq!(soup.triangles(), 2);
        let ray = axis_ray((0.5, 0.5, -1.0), (0.0, 0.0, 1.0));
        let hit = soup
            .nearest(&ray, &positions, &indices, f64::INFINITY)
            .expect("应命中真实序号 1 的三角形");
        assert_eq!(hit.tri, 1);
        // 经底层 Bvh 查询不能因为 prims 还是压缩下标而越界。
        let (id, t) = soup.as_bvh().ray_hit(&ray).expect("as_bvh ray_hit 应命中");
        assert_eq!(id, 1);
        assert!((t - 1.0).abs() < 1e-9);
        assert_eq!(
            soup.as_bvh().candidate_indices(&ray, 0.0, f64::INFINITY),
            vec![1, 2]
        );
    }

    #[test]
    fn maintainer_plans_refit_rebuild_and_skip() {
        let mut m = Maintainer::new(Policy::new(Needs::EveryFrame));
        assert_eq!(m.plan(false, false, 1.0), Maint::Skip);
        m.note(Maint::Skip, false);
        assert_eq!(m.plan(true, false, 1.0), Maint::Refit);
        m.observe_build(1.0);
        let ratio = m.baseline() + 0.1;
        assert_eq!(m.plan(true, false, ratio), Maint::Refit);
        m.note(Maint::Refit, false);
        assert_eq!(m.refits_since_build(), 1);
        assert_eq!(m.plan(true, false, 1.7), Maint::Rebuild, "退化超阈值重建");
        assert_eq!(m.plan(true, true, 1.0), Maint::Rebuild, "拓扑变了重建");
        m.note(Maint::Rebuild, true);
        assert_eq!(m.refits_since_build(), 0);
        let stats = m.stats();
        assert_eq!((stats.refits, stats.rebuilds, stats.skips), (1, 1, 1));
        assert_eq!(stats.degrade_rebuilds, 1);
        assert!(Maint::Rebuild.rebuilds() && Maint::Refit.touches());

        let mut manual = Maintainer::new(Policy::new(Needs::Manual));
        assert_eq!(manual.plan(true, false, 1.0), Maint::Skip);
        manual.set_policy(Policy::new(Needs::OnChange).with_max_refits(0));
        assert_eq!(manual.plan(true, false, 1.0), Maint::Rebuild);
        assert!(Policy::default().with_degrade(0.5).degrade >= 1.0);
        assert_eq!(manual.policy().max_refits, 0);
    }

    #[test]
    fn tlas_and_blas_query_and_refit_instances() {
        let local = vec![unit_box(0.0)];
        let blas = Blas::build(&local, &[center(&local[0])], Opts::default());
        assert_eq!(blas.primitives(), 1);
        assert!(blas.heap_bytes() > 0);
        let shift = |dx: f64| BBox3D {
            min: p(dx, 0.0, 0.0),
            max: p(dx + 1.0, 1.0, 1.0),
        };
        let instances: Vec<Instance> = [0.0, 5.0, 10.0]
            .iter()
            .map(|&dx| Instance {
                blas: 0,
                transform: Mat4::identity(),
                bounds: shift(dx),
            })
            .collect();
        let (mut tlas, timing) = Tlas::build_timed(vec![blas.clone()], instances, Opts::default());
        assert_eq!(tlas.instance_count(), 3);
        assert_eq!(timing.instances, 3);
        assert!(timing.build_ms >= 0.0);
        assert!(tlas.nodes_count() >= 1);
        assert!(tlas.heap_bytes() > 0);
        assert!(tlas.instance(0).is_some());
        assert_eq!(tlas.blases().len(), 1);
        assert_eq!(tlas.instances().len(), 3);

        let ray = axis_ray((-5.0, 0.5, 0.5), (1.0, 0.0, 0.0));
        let hit = tlas
            .nearest(&ray, 1.0e3, |_, blas, _, best| {
                blas.bvh()
                    .nearest(&ray, best, |id, t_max| {
                        enter(&local[id], &ray).filter(|t| *t <= t_max)
                    })
                    .map(|(_, t)| t)
            })
            .expect("应命中实例 0");
        assert_eq!(hit.0, 0);
        assert!(tlas.any(&ray, 1.0e3, |_, _, _| true));
        let mut seen = Vec::new();
        tlas.overlap(
            &BBox3D {
                min: p(-1.0, -1.0, -1.0),
                max: p(2.0, 2.0, 2.0),
            },
            |id, _| seen.push(id),
        );
        assert_eq!(seen, vec![0]);
        let mut pointed = Vec::new();
        tlas.point_query(p(5.5, 0.5, 0.5), |id, _| pointed.push(id));
        assert_eq!(pointed, vec![1]);

        // 移动实例 → set_instance + refit 即可，不重建。
        assert!(tlas.set_instance(
            1,
            Instance {
                blas: 0,
                transform: Mat4::identity(),
                bounds: shift(20.0),
            }
        ));
        let sample = tlas.instances()[0];
        assert!(!tlas.set_instance(99, sample));
        let moved: Vec<BBox3D> = tlas
            .instances()
            .iter()
            .map(|instance| instance.bounds)
            .collect();
        let mut timing = timing;
        assert!(tlas.refit_timed(&moved, &mut timing));
        assert!(timing.refit_ms >= 0.0);
        let mut pointed = Vec::new();
        tlas.point_query(p(5.5, 0.5, 0.5), |id, _| pointed.push(id));
        assert!(pointed.is_empty(), "实例 1 已移走");
        assert!(Tlas::build(vec![blas], Vec::new(), Opts::default()).is_empty());
    }
}
