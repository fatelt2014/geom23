// USD 符合性待核：未过契约 §21 三闸
//! 是什么：TLAS / BLAS 两层加速结构——一份顶层实例树挂若干份底层局部树，
//!   拾取（最近命中）、剔除（盒重叠）、光追（遮挡任意命中）、MCP（点查询）共读同一棵 TLAS。
//! 参数和返回：[`Blas::build`] 建局部树；[`Tlas::build`] 建实例树；[`Tlas::refit`] 只更新盒不重建；
//!   `nearest` / `any` / `overlap` / `point_query` 四条查询都遍历同一份 `Tlas`。
//! 一般用法：静态场景建一次 TLAS；实例平移只许 [`Tlas::refit`]，拓扑变了（增删实例 / 换 BLAS）才重建。
//! 用在：3D 视口拾取、视锥与遮挡剔除、CPU 光追、场景对象查询（MCP）。
//!
//! ## 为什么是两层而不是一棵大树
//!
//! 同一基础网格被实例化几万次时，把它的三角形全摊进一棵大树，每帧 refit 都要重复处理
//! 几万份相同的局部拓扑；两层结构下局部拓扑只在 BLAS 里建一次，TLAS 的图元是「实例 + 世界盒」，
//! 移动实例只动 TLAS 的盒，BLAS 一棵都不碰。
//!
//! ## 共享不变式
//!
//! 四条下游查询拿到的实例下标与 [`Tlas::instance`] 一一对应；树里不存几何本身，
//! 求交闭包由调用方按 BLAS 下标回自己的图元池取——与单层 [`crate::Bvh`] 同一套零拷贝口径。

use std::time::Instant;

use geom23_core::math::{Aabb3, Mat4, Ray, Vec3};

use crate::{Bvh, Opts};

/// 一份底层加速结构（BLAS）：装一份局部几何的树 + 局部紧盒。
///
/// BLAS 不认识实例：它只回答「局部空间里这棵树的盒 / 遍历」。实例变换留在 [`Instance`] 上。
#[derive(Clone, Debug)]
pub struct Blas {
    bvh: Bvh,
    bounds: Aabb3,
}

impl Blas {
    /// 按局部包围盒建树（质心可选给得不准，退化时退回盒中心）。
    pub fn build(bounds: &[Aabb3], centroids: &[Vec3], opts: Opts) -> Self {
        let bvh = Bvh::build_with(bounds, centroids, opts);
        let mut bounds_all = Aabb3::EMPTY;
        for b in bounds {
            bounds_all.union(b);
        }
        Self {
            bvh,
            bounds: bounds_all,
        }
    }

    /// 局部紧盒（未变换到世界）。
    pub fn bounds(&self) -> Aabb3 {
        self.bounds
    }

    /// 局部树（遍历闭包由调用方按局部图元池取几何）。
    pub fn bvh(&self) -> &Bvh {
        &self.bvh
    }

    pub fn primitives(&self) -> usize {
        self.bvh.primitives()
    }

    /// 树本体堆字节（面板读数用）。
    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }
}

/// 一个实例：引用哪份 BLAS、世界变换、世界紧盒。
///
/// `transform` 只供下游闭包把射线 / 点搬进 BLAS 局部空间；TLAS 遍历看的是 [`bounds`](Instance::bounds)。
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    /// BLAS 下标（进 [`Tlas::blases`] 取局部树）。
    pub blas: u32,
    /// 模型矩阵（局部 → 世界）。
    pub transform: Mat4,
    /// 世界空间紧盒。
    pub bounds: Aabb3,
}

/// 建树 / 重拟合耗时读数（台账 #17 取数入口：建树 ≤100 ms、refit ≤2 ms 的对照基准）。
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

/// 顶层加速结构（TLAS）：实例层 BVG，叶图元是 [`Instance`]。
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
    pub fn build(blases: Vec<Blas>, instances: Vec<Instance>, opts: Opts) -> Self {
        let world: Vec<Aabb3> = instances.iter().map(|i| i.bounds).collect();
        let centroids: Vec<Vec3> = world.iter().map(Aabb3::center).collect();
        let bvh = Bvh::build_with(&world, &centroids, opts);
        Self {
            bvh,
            instances,
            blases,
        }
    }

    /// 建树并记建树毫秒（#17 取数入口）：返回树与 [`TlasTiming`] 读数。
    pub fn build_timed(
        blases: Vec<Blas>,
        instances: Vec<Instance>,
        opts: Opts,
    ) -> (Self, TlasTiming) {
        let t = Instant::now();
        let tlas = Self::build(blases, instances, opts);
        let build_ms = t.elapsed().as_secs_f64() * 1000.0;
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
    pub fn refit_timed(&mut self, world_bounds: &[Aabb3], timing: &mut TlasTiming) -> bool {
        let t = Instant::now();
        let ok = self.refit(world_bounds);
        timing.refit_ms = t.elapsed().as_secs_f64() * 1000.0;
        ok
    }

    /// 重拟合：实例个数与顺序不变、只动了位置时，按新世界盒自底向上更新 TLAS 结点盒。
    ///
    /// 返回是否真的重拟合了（树为空或长度不符返回 `false`，调用方应改走重建）。
    /// 拓扑变了（增删实例、换 BLAS）必须 [`Tlas::build`] 重建——refit 不会分裂或合并结点。
    pub fn refit(&mut self, world_bounds: &[Aabb3]) -> bool {
        if !self.bvh.refit(world_bounds) {
            return false;
        }
        for (inst, b) in self.instances.iter_mut().zip(world_bounds.iter()) {
            inst.bounds = *b;
        }
        true
    }

    pub fn is_empty(&self) -> bool {
        self.bvh.is_empty()
    }

    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    pub fn blases(&self) -> &[Blas] {
        &self.blases
    }

    pub fn instance(&self, index: u32) -> Option<&Instance> {
        self.instances.get(index as usize)
    }

    /// 改写某个实例（变换 / 世界盒）。改完调 [`Tlas::refit`] 更新树的上层盒。
    ///
    /// deepseek发现问题-20261215：问题 16，旧版只有 `refit(&bounds)`，变换本身改不了——
    /// 实例移动后只能整棵重建，"refit 入口"等于没有。补这一条后：移动 = `set_instance` + `refit`。
    pub fn set_instance(&mut self, index: usize, instance: Instance) -> bool {
        match self.instances.get_mut(index) {
            Some(slot) => {
                *slot = instance;
                true
            }
            None => false,
        }
    }

    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// TLAS 树深（诊断 / 面板用）。
    pub fn depth(&self) -> u32 {
        self.bvh.depth()
    }

    pub fn nodes_count(&self) -> usize {
        self.bvh.nodes_count()
    }

    /// 树本体堆字节（TLAS 结点 + 顺序表；BLAS 另计 [`Blas::heap_bytes`]）。
    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }

    /// 下游一：拾取 / 光追最近命中。
    ///
    /// 闭包参数：`(实例下标, BLAS, 实例, 当前最优 t)`；局部求交由闭包做，返回命中距离。
    /// TLAS 只负责「盒筛到候选实例 → 交给闭包进 BLAS」，与单层树的 `nearest` 同口径。
    pub fn nearest(
        &self,
        ray: &Ray,
        t_max: f32,
        mut hit: impl FnMut(u32, &Blas, &Instance, f32) -> Option<f32>,
    ) -> Option<(u32, f32)> {
        self.bvh.nearest(ray, t_max, |inst, best| {
            let instance = self.instances.get(inst as usize)?;
            let blas = self.blases.get(instance.blas as usize)?;
            hit(inst, blas, instance, best)
        })
    }

    /// 下游二：光追遮挡（阴影 / 可见性）——任一实例局部命中即返回 `true`。
    pub fn any(
        &self,
        ray: &Ray,
        t_max: f32,
        mut hit: impl FnMut(u32, &Blas, &Instance) -> bool,
    ) -> bool {
        self.bvh.any(ray, t_max, |inst, _best| {
            let Some(instance) = self.instances.get(inst as usize) else {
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
    pub fn overlap(&self, probe: &Aabb3, mut visit: impl FnMut(u32, &Instance)) {
        self.bvh.overlap(probe, |inst| {
            if let Some(instance) = self.instances.get(inst as usize) {
                visit(inst, instance);
            }
        });
    }

    /// 下游四：MCP / 对象点查询——包含该点的实例全部报给闭包。
    ///
    /// 与 [`overlap`] 走同一份树，只是查询盒退化成一个点；粗筛在 TLAS，精确命中由调用方在闭包里做。
    pub fn point_query(&self, point: Vec3, mut visit: impl FnMut(u32, &Instance)) {
        let probe = Aabb3::from_center_extents(point, Vec3::ZERO);
        self.overlap(&probe, |inst, instance| {
            if instance.bounds.contains(point) {
                visit(inst, instance);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Build;

    /// 确定性伪随机（与 bvh 其余测试同一套，不用外部 crate）。
    fn rng(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / 16_777_216.0
    }

    /// 造 `count` 个散布在 [-20, 20] 的实例；每实例一份共用的单位盒 BLAS。
    fn scene(count: usize) -> Tlas {
        let mut seed = 42u32;
        let local = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(0.5));
        let blas = Blas::build(&[local], &[Vec3::ZERO], Opts::default());
        let instances: Vec<Instance> = (0..count)
            .map(|_| {
                let c = Vec3::new(
                    rng(&mut seed) * 40.0 - 20.0,
                    rng(&mut seed) * 40.0 - 20.0,
                    rng(&mut seed) * 40.0 - 20.0,
                );
                let h = Vec3::splat(0.5);
                Instance {
                    blas: 0,
                    transform: Mat4::translation(c),
                    bounds: Aabb3::from_center_extents(c, h),
                }
            })
            .collect();
        Tlas::build(vec![blas], instances, Opts {
            build: Build::Lbvh,
            ..Opts::default()
        })
    }

    fn boxes_overlap(a: &Aabb3, b: &Aabb3) -> bool {
        a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y && a.min.z <= b.max.z && a.max.z >= b.min.z
    }

    fn brute_force_overlap(tlas: &Tlas, probe: &Aabb3) -> Vec<usize> {
        tlas.instances()
            .iter()
            .enumerate()
            .filter(|(_, i)| {
                i.bounds.min.x <= probe.max.x
                    && i.bounds.max.x >= probe.min.x
                    && i.bounds.min.y <= probe.max.y
                    && i.bounds.max.y >= probe.min.y
                    && i.bounds.min.z <= probe.max.z
                    && i.bounds.max.z >= probe.min.z
            })
            .map(|(k, _)| k)
            .collect()
    }

    /// 同一份 TLAS 被两条下游真读：剔除（overlap）与 MCP（point_query）结果都与暴力一致。
    #[test]
    fn tlas_serves_culling_and_mcp_from_one_tree() {
        let tlas = scene(400);
        let probe = Aabb3::from_center_extents(Vec3::new(3.0, -2.0, 1.0), Vec3::splat(4.0));
        let mut tree_hits = Vec::new();
        tlas.overlap(&probe, |idx, i| {
            // 树在叶层是保守多报的，精确判定在闭包里再做一次（与单层树同一口径）。
            if boxes_overlap(&i.bounds, &probe) {
                tree_hits.push(idx as usize);
            }
        });
        let mut brute = brute_force_overlap(&tlas, &probe);
        tree_hits.sort_unstable();
        brute.sort_unstable();
        assert_eq!(tree_hits, brute, "剔除宽相必须与暴力一致（可多报，不许漏）");

        let point = Vec3::new(-7.0, 5.0, -3.0);
        let mut point_hits = Vec::new();
        tlas.point_query(point, |_, _| point_hits.push(()));
        let want = tlas
            .instances()
            .iter()
            .filter(|i| i.bounds.contains(point))
            .count();
        assert_eq!(point_hits.len(), want, "MCP 点查询共读同一棵树");
    }

    /// 第三条下游：光追遮挡 `any` 与暴力逐实例判定一致。
    #[test]
    fn any_matches_brute_force_occlusion() {
        let tlas = scene(300);
        let ray = Ray::new(Vec3::new(-30.0, 0.0, 0.0), Vec3::X);
        let tree_hit = tlas.any(&ray, 1.0e3, |_, _, _| true);
        let brute_hit = tlas.instances().iter().any(|i| {
            ray.intersects_aabb(&i.bounds).is_some()
        });
        assert_eq!(tree_hit, brute_hit);
    }

    /// 第四条下游：拾取 `nearest` 回传最近实例，距离与暴力一致。
    #[test]
    fn nearest_returns_the_closest_instance() {
        let tlas = scene(300);
        let ray = Ray::new(Vec3::new(-30.0, 1.0, 2.0), Vec3::X);
        let hit = tlas.nearest(&ray, 1.0e3, |_, _, inst, best| {
            ray.intersects_aabb(&inst.bounds)
                .filter(|&t| t <= best)
        });
        let brute = tlas
            .instances()
            .iter()
            .enumerate()
            .filter_map(|(k, i)| ray.intersects_aabb(&i.bounds).map(|t| (k as u32, t)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        match (hit, brute) {
            (Some((_, t)), Some((_, bt))) => assert!((t - bt).abs() < 1.0e-3),
            (None, None) => {}
            (x, y) => panic!("命中不一致：{x:?} vs {y:?}"),
        }
    }

    /// refit 只改盒不改拓扑：实例整体平移后查询仍正确，且拓扑计数不变。
    #[test]
    fn refit_moves_boxes_without_rebuilding_topology() {
        let mut tlas = scene(120);
        let nodes_before = tlas.nodes_count();
        let moved: Vec<Aabb3> = tlas
            .instances()
            .iter()
            .map(|i| Aabb3::new(i.bounds.min + Vec3::X * 5.0, i.bounds.max + Vec3::X * 5.0))
            .collect();
        assert!(tlas.refit(&moved));
        assert_eq!(tlas.nodes_count(), nodes_before, "refit 不许重建结点表");
        let probe = Aabb3::from_center_extents(Vec3::new(5.0, 0.0, 0.0), Vec3::splat(30.0));
        let mut hits = 0;
        tlas.overlap(&probe, |_, _| hits += 1);
        assert_eq!(hits, 120, "平移后的盒必须被新查询覆盖到");
    }

    /// 长度不符 / 空树 refit 返回 `false`，调用方应改走重建。
    #[test]
    fn refit_rejects_mismatched_length() {
        let mut tlas = scene(20);
        assert!(!tlas.refit(&[]));
        assert!(!tlas.refit(&[Aabb3::EMPTY; 5]));
    }

    /// 大数量级计时：50 万实例一棵 TLAS，建树 / refit 耗时打印出来供台账取数。
    ///
    ///  correctness 在小用例里覆盖；这里只度量量级，不卡死阈值（阈值随机器变）。
    #[test]
    fn tlas_build_and_refit_timing_500k() {
        const N: usize = 500_000;
        let mut seed = 7u32;
        let local = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(0.5));
        let blas = Blas::build(&[local], &[Vec3::ZERO], Opts::default());
        let instances: Vec<Instance> = (0..N)
            .map(|i| {
                let g = (i as f32).cbrt();
                let c = Vec3::new(
                    (i % 80) as f32 * 1.0 - 40.0,
                    ((i / 80) % 80) as f32 * 1.0 - 40.0,
                    (i / 6400) as f32 * 1.0 - 40.0,
                );
                let _ = g;
                let _ = rng(&mut seed);
                Instance {
                    blas: 0,
                    transform: Mat4::translation(c),
                    bounds: Aabb3::from_center_extents(c, Vec3::splat(0.5)),
                }
            })
            .collect();

        let start = std::time::Instant::now();
        let mut tlas = Tlas::build(vec![blas], instances, Opts {
            build: Build::Lbvh,
            ..Opts::default()
        });
        let build_ms = start.elapsed().as_secs_f64() * 1000.0;

        let moved: Vec<Aabb3> = tlas
            .instances()
            .iter()
            .map(|i| Aabb3::new(i.bounds.min + Vec3::X * 0.1, i.bounds.max + Vec3::X * 0.1))
            .collect();
        let start = std::time::Instant::now();
        let ok = tlas.refit(&moved);
        let refit_ms = start.elapsed().as_secs_f64() * 1000.0;

        eprintln!(
            "TLAS 500k: build {build_ms:.2} ms, refit {refit_ms:.2} ms, nodes {}, depth {}, instances {}",
            tlas.nodes_count(),
            tlas.depth(),
            tlas.instance_count()
        );
        assert!(ok);
        assert_eq!(tlas.instance_count(), N);
    }
}
