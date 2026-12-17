// USD 符合性待核：未过契约 §21 三闸
//! 遍历：最近命中 / 遮挡（命中即停）/ 盒重叠。
//!
//! 三个查询都只做「盒子筛 → 叶子交给闭包」，具体求交留在调用方（球、三角、网格、任意形状）。
//! 栈是栈上定长数组（`STACK`），热路径零分配；顺序遍历按子盒入口距离排序，先走更可能命中的那边。

use geom23_core::math::{Aabb3, Ray, Vec3};

use crate::{Bvh, Node, STACK};

impl Bvh {
    /// 最近命中：闭包 `(图元下标, 当前最优 t) -> Option<t>`，返回 `(图元下标, t)`。
    ///
    /// 闭包拿到的 `t_max` 是**当前最优**（不是调用方传的初值）：能早退就得早退，
    /// 这是 BVH 唯一能拿到「子线性」的原因。`t` 越大越远，`t < t_min` 的命中由闭包自己挡。
    pub fn nearest(
        &self,
        ray: &Ray,
        t_max: f32,
        mut hit: impl FnMut(u32, f32) -> Option<f32>,
    ) -> Option<(u32, f32)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = safe_inv(ray.direction);
        let mut best: Option<(u32, f32)> = None;
        let mut best_t = t_max;
        // 栈里存「结点下标 + 射线进入该结点盒子的距离」。
        //
        // 为什么存入口距离：**盒测试只做一次**。老实现是「压栈时测一遍盒、出栈时再测一遍」，
        // 每个内部结点白算两遍 slab。现在改成：压栈时测（顺带拿到入口距离），
        // 出栈时只比一次 `entry >= best_t`（盒里的命中点必然 `t >= entry`，比不过就不必下去）。
        let mut stack = [(0u32, 0.0f32); STACK];
        let mut top = 1usize;
        // 根盒先测一次：射线根本没进场景包围盒时直接收手。
        let Some(root_entry) = slab_entry(self.nodes[0], ray.origin, inv, best_t) else {
            return None;
        };
        stack[0] = (0, root_entry);
        while top > 0 {
            top -= 1;
            let (index, entry) = stack[top];
            if entry >= best_t {
                continue;
            }
            let node = self.nodes[index as usize];
            if node.is_leaf() {
                let start = node.left as usize;
                let end = start + node.count as usize;
                for &id in &self.order[start..end] {
                    if let Some(t) = hit(id, best_t)
                        && t < best_t
                    {
                        best_t = t;
                        best = Some((id, t));
                    }
                }
                continue;
            }
            let (a, b) = (node.left, node.right);
            if top + 2 > STACK {
                continue;
            }
            let na = self.nodes[a as usize];
            let nb = self.nodes[b as usize];
            let ta = slab_entry(na, ray.origin, inv, best_t);
            let tb = slab_entry(nb, ray.origin, inv, best_t);
            if self.opts.ordered {
                // 入口更近的先出栈：栈是后进先出，所以**先压远的、再压近的**。
                match (ta, tb) {
                    // b 更近（y < x）：先压 a（远），再压 b（近）→ b 先出栈。
                    (Some(x), Some(y)) if y < x => {
                        stack[top] = (a, x);
                        top += 1;
                        stack[top] = (b, y);
                        top += 1;
                    }
                    // a 不比 b 远：先压 b，再压 a → a 先出栈。
                    (Some(x), Some(y)) => {
                        stack[top] = (b, x);
                        top += 1;
                        stack[top] = (a, y);
                        top += 1;
                    }
                    (Some(x), None) => {
                        stack[top] = (a, x);
                        top += 1;
                    }
                    (None, Some(y)) => {
                        stack[top] = (b, y);
                        top += 1;
                    }
                    (None, None) => {}
                }
            } else {
                // 无序档：左边先出栈（面板 01 节的「有序遍历」开关关掉时的口径）。
                if let Some(x) = ta {
                    stack[top] = (a, x);
                    top += 1;
                }
                if let Some(y) = tb {
                    stack[top] = (b, y);
                    top += 1;
                }
            }
        }
        best
    }

    /// 遮挡查询：任一次命中就返回 `true`（不找最近，也不再往下走）。
    pub fn any(&self, ray: &Ray, t_max: f32, mut hit: impl FnMut(u32, f32) -> bool) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = safe_inv(ray.direction);
        // 同 `nearest`：栈里带入口距离，盒测试只做一次（压栈时做）。
        let mut stack = [(0u32, 0.0f32); STACK];
        let mut top = 1usize;
        let Some(root_entry) = slab_entry(self.nodes[0], ray.origin, inv, t_max) else {
            return false;
        };
        stack[0] = (0, root_entry);
        while top > 0 {
            top -= 1;
            let (index, entry) = stack[top];
            if entry >= t_max {
                continue;
            }
            let node = self.nodes[index as usize];
            if node.is_leaf() {
                let start = node.left as usize;
                let end = start + node.count as usize;
                for &id in &self.order[start..end] {
                    if hit(id, t_max) {
                        return true;
                    }
                }
                continue;
            }
            if top + 2 > STACK {
                continue;
            }
            let na = self.nodes[node.left as usize];
            let nb = self.nodes[node.right as usize];
            let ta = slab_entry(na, ray.origin, inv, t_max);
            let tb = slab_entry(nb, ray.origin, inv, t_max);
            if self.opts.ordered {
                // 近的先走：栈后进先出，所以**先压远的、再压近的**。
                match (ta, tb) {
                    // 右孩子更近：先压左，再压右 → 右先出栈。
                    (Some(x), Some(y)) if y < x => {
                        stack[top] = (node.left, x);
                        top += 1;
                        stack[top] = (node.right, y);
                        top += 1;
                    }
                    (Some(x), Some(y)) => {
                        stack[top] = (node.right, x);
                        top += 1;
                        stack[top] = (node.left, y);
                        top += 1;
                    }
                    (Some(x), None) => {
                        stack[top] = (node.left, x);
                        top += 1;
                    }
                    (None, Some(y)) => {
                        stack[top] = (node.right, y);
                        top += 1;
                    }
                    (None, None) => {}
                }
            } else {
                if let Some(x) = ta {
                    stack[top] = (node.left, x);
                    top += 1;
                }
                if let Some(y) = tb {
                    stack[top] = (node.right, y);
                    top += 1;
                }
            }
        }
        false
    }

    /// 盒重叠：把「盒子与查询盒可能相交」的叶子里的图元全报给闭包（**保守，可多报**）。
    ///
    /// 为什么允许粗：剔除的正确方向是「多报 = 多画一点」，而「漏报 = 画面缺东西」不可接受。
    /// 需要精确的调用方在闭包里再做一次逐图元判定。
    pub fn overlap(&self, query: &Aabb3, mut visit: impl FnMut(u32)) {
        if self.nodes.is_empty() || query.is_empty() {
            return;
        }
        let mut stack = [0u32; STACK];
        let mut top = 1usize;
        stack[0] = 0;
        while top > 0 {
            top -= 1;
            let node = self.nodes[stack[top] as usize];
            if !boxes_overlap(node.min, node.max, query) {
                continue;
            }
            if node.is_leaf() {
                let start = node.left as usize;
                let end = start + node.count as usize;
                for &id in &self.order[start..end] {
                    visit(id);
                }
                continue;
            }
            if top + 2 <= STACK {
                stack[top] = node.left;
                top += 1;
                stack[top] = node.right;
                top += 1;
            }
        }
    }

    /// 整棵树的盒（空树返回 `None`）；剔除统计与调试用。
    pub fn root_bounds(&self) -> Option<Aabb3> {
        self.nodes.first().map(|n| Aabb3::new(n.min, n.max))
    }
}

/// 1/x，0 附近夹成 ±1e9（slab 里 `0 * inf` 会出 NaN，直接毁掉整帧）。
pub(crate) fn safe_inv(v: Vec3) -> Vec3 {
    let one = |x: f32| {
        if x.abs() < 1.0e-9 {
            if x < 0.0 { -1.0e9 } else { 1.0e9 }
        } else {
            1.0 / x
        }
    };
    Vec3::new(one(v.x), one(v.y), one(v.z))
}

/// 逐分量相乘（`Vec3` 只实现了「向量 × 标量」，这里要的是「向量 × 向量」）。
fn mul(v: Vec3, inv: Vec3) -> Vec3 {
    Vec3::new(v.x * inv.x, v.y * inv.y, v.z * inv.z)
}

/// 盒的射线入口距离：盒与射线不相交（或整段都在 `t_max` 之后）时返回 `None`。
///
/// **一次算完**（老实现是「先 `slab()` 判相交、再把 t1/t2/lo/hi 重算一遍取入口」，
/// 同一个盒的 slab 数学做了两遍）。返回的入口距离让遍历栈能免掉出栈时的重复盒测试。
fn slab_entry(node: Node, origin: Vec3, inv: Vec3, t_max: f32) -> Option<f32> {
    let t1 = mul(node.min - origin, inv);
    let t2 = mul(node.max - origin, inv);
    let lo = t1.min(t2);
    let hi = t1.max(t2);
    let enter = lo.x.max(lo.y).max(lo.z).max(0.0);
    let exit = hi.x.min(hi.y).min(hi.z).min(t_max);
    (enter <= exit).then_some(enter)
}

fn boxes_overlap(min: Vec3, max: Vec3, q: &Aabb3) -> bool {
    min.x <= q.max.x
        && max.x >= q.min.x
        && min.y <= q.max.y
        && max.y >= q.min.y
        && min.z <= q.max.z
        && max.z >= q.min.z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Build, Opts};

    /// 确定性伪随机（不用外部 crate，单测结果不随机器变）。
    fn rng(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / 16_777_216.0
    }

    fn soup(n: usize, seed: u32) -> (Vec<Aabb3>, Vec<Vec3>) {
        let mut s = seed;
        let mut bounds = Vec::with_capacity(n);
        let mut cents = Vec::with_capacity(n);
        for _ in 0..n {
            let c = Vec3::new(
                rng(&mut s) * 20.0 - 10.0,
                rng(&mut s) * 20.0 - 10.0,
                rng(&mut s) * 20.0 - 10.0,
            );
            let h = Vec3::new(
                0.05 + rng(&mut s) * 0.6,
                0.05 + rng(&mut s) * 0.6,
                0.05 + rng(&mut s) * 0.6,
            );
            bounds.push(Aabb3::new(c - h, c + h));
            cents.push(c);
        }
        (bounds, cents)
    }

    /// 盒的射线入口距离（暴力口径：与遍历里用的同一套 slab）。
    fn enter(b: &Aabb3, ray: &Ray) -> Option<f32> {
        let inv = safe_inv(ray.direction);
        let t1 = mul(b.min - ray.origin, inv);
        let t2 = mul(b.max - ray.origin, inv);
        let lo = t1.min(t2);
        let hi = t1.max(t2);
        let e = lo.x.max(lo.y).max(lo.z).max(0.0);
        let x = hi.x.min(hi.y).min(hi.z);
        (e <= x).then_some(e)
    }

    /// 遍历改造后，最近命中必须仍与暴力一致（有序压栈顺序改过一次，这里是守卫）。
    #[test]
    fn nearest_matches_brute_force_on_random_rays() {
        let (bounds, cents) = soup(240, 4242);
        for build in [Build::Sah { bins: 16 }, Build::Median, Build::Lbvh] {
            let bvh = crate::Bvh::build_with(&bounds, &cents, Opts { build, ..Opts::default() });
            let mut s = 7u32;
            for _ in 0..3000 {
                let o = Vec3::new(
                    rng(&mut s) * 26.0 - 13.0,
                    rng(&mut s) * 26.0 - 13.0,
                    rng(&mut s) * 26.0 - 13.0,
                );
                let d = Vec3::new(rng(&mut s) - 0.5, rng(&mut s) - 0.5, rng(&mut s) - 0.5);
                if d.length() < 1.0e-3 {
                    continue;
                }
                let ray = Ray::new(o, d.normalized_or_zero());
                let mut brute: Option<f32> = None;
                for b in &bounds {
                    if let Some(t) = enter(b, &ray) {
                        brute = Some(brute.map_or(t, |b: f32| b.min(t)));
                    }
                }
                let fast = bvh.nearest(&ray, 1.0e3, |id, t_max| {
                    enter(&bounds[id as usize], &ray).filter(|t| *t <= t_max)
                });
                match (brute, fast) {
                    (None, None) => {}
                    (Some(b), Some((_, f))) => assert!(
                        (b - f).abs() < 1.0e-3,
                        "{build:?} 最近距离不一致：暴力 {b} vs 树 {f}"
                    ),
                    (x, y) => panic!("{build:?} 命中不一致：{x:?} vs {y:?}"),
                }
            }
        }
    }

    /// 遮挡查询必须与暴力一致（有遮挡就是有，不能漏）。
    #[test]
    fn any_matches_brute_force_on_random_rays() {
        let (bounds, cents) = soup(240, 99);
        let bvh = crate::Bvh::build_with(&bounds, &cents, Opts::default());
        let mut s = 31u32;
        for _ in 0..3000 {
            let o = Vec3::new(
                rng(&mut s) * 26.0 - 13.0,
                rng(&mut s) * 26.0 - 13.0,
                rng(&mut s) * 26.0 - 13.0,
            );
            let d = Vec3::new(rng(&mut s) - 0.5, rng(&mut s) - 0.5, rng(&mut s) - 0.5);
            if d.length() < 1.0e-3 {
                continue;
            }
            let ray = Ray::new(o, d.normalized_or_zero());
            let brute = bounds.iter().any(|b| enter(b, &ray).is_some());
            let fast = bvh.any(&ray, 1.0e3, |id, _| enter(&bounds[id as usize], &ray).is_some());
            assert_eq!(brute, fast, "遮挡结果与暴力不一致");
        }
    }
}
