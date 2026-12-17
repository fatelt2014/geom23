// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**加速结构的维护策略**——「这一帧要不要动树、动的话是 refit 还是 rebuild」。
//!   需求频率由**消费者声明**，不由树自己猜。
//!
//! 参数和返回：[`Needs`] 声明频率；[`Policy`] 是阈值；[`Maintainer::plan`] 给 [`Maint`]；
//!   `Maintainer::note` 记账；`report()` 给面板读数。
//! 一般用法：
//! ```no_run
//! use geom23_bvh::maintain::{Maint, Maintainer, Needs, Policy};
//! let mut m = Maintainer::new(Policy::new(Needs::EveryFrame));
//! let m0 = m.plan(true, false, 1.02);   // 脏、拓扑没变、盒还紧
//! ```
//! 用在：`3D::render::raytrace` 的 BVH（光追每帧要用）、将来的剔除（按需）。
//!
//! ## 为什么频率必须由消费者声明
//!
//! 「每帧 refit」写死在树里是错的：光追的阴影/反射每帧都要准确盒，而视口剔除在相机不动时
//! 一次都不用更新。把频率挂到消费者身上，同一棵树才能被两种用法共享；写死在树里，
//! 要么让剔除白付每帧的 O(n)，要么让光追读到过期盒（表现是漏光、鬼影 — 最难查的一类 bug）。
//!
//! ## refit 会退化，所以必须有阈值
//!
//! refit 只更新盒、不重排：图元散开后叶子盒互相重叠，遍历时「盒过了、三角形没过」的
//! 白测越来越多。退化没有上界，跑一晚上会让树慢一个量级。所以：
//!
//! - 用 [`Bvh::leaf_surface_ratio`](crate::Bvh::leaf_surface_ratio) 度量「叶子盒总表面积 /
//!   图元盒总表面积」，刚建好时接近 1.0，散开后上升；
//! - 超过 `baseline * degrade`（默认 1.6 倍）或连续 refit 次数到上限，就重建并刷新基准。
//!
//! 阈值是倍数不是绝对值：大场景的基准本来就大，绝对阈值会把「正常」判成「退化」。

use crate::{Bvh, surface};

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
    pub needs: Needs,
    /// 退化倍数：`ratio > baseline * degrade` 时改走重建。
    pub degrade: f32,
    /// 连续 refit 次数上限：到顶就重建一次，给树一次「重新长好」的机会。
    /// `0` = 不允许 refit（有脏就整棵重建），不是「无上限」。
    pub max_refits: u32,
}

impl Policy {
    pub fn new(needs: Needs) -> Self {
        Self {
            needs,
            degrade: 1.6,
            max_refits: 64,
        }
    }

    pub fn with_degrade(mut self, degrade: f32) -> Self {
        // 小于 1 的倍数等于「刚建好就算退化」，会把每帧都变成重建。
        self.degrade = degrade.max(1.0);
        self
    }

    pub fn with_max_refits(mut self, max_refits: u32) -> Self {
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
    pub fn rebuilds(self) -> bool {
        self == Self::Rebuild
    }

    pub fn touches(self) -> bool {
        self != Self::Skip
    }
}

/// 维护记账与决策。
#[derive(Clone, Debug)]
pub struct Maintainer {
    policy: Policy,
    /// 自上次重建以来连续 refit 的次数。
    refits: u32,
    /// 上一次重建时的退化度量（基准）。
    baseline: f32,
    /// 累计读数。
    stats: Stats,
}

/// 维护读数（面板「加速结构」那几行）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub refits: u64,
    pub rebuilds: u64,
    pub skips: u64,
    /// 因退化而重建的次数（与「拓扑变了」分开计，用来判断阈值定得对不对）。
    pub degrade_rebuilds: u64,
}

impl Maintainer {
    /// 建账：`baseline` 先按 1.0 算，第一次 `observe` 会校正。
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            refits: 0,
            baseline: 1.0,
            stats: Stats::default(),
        }
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    /// 换策略（面板改档）：把 refit 计数清零，让新策略从干净状态起算。
    pub fn set_policy(&mut self, policy: Policy) {
        self.policy = policy;
        self.refits = 0;
    }

    /// 记下「刚建好时的退化度量」。重建之后必须调，否则基准会一直是最老的。
    pub fn observe_build(&mut self, ratio: f32) {
        if ratio.is_finite() && ratio > 0.0 {
            self.baseline = ratio.max(1.0);
        }
        self.refits = 0;
    }

    pub fn baseline(&self) -> f32 {
        self.baseline
    }

    /// 决策：脏了要不要动、动的话 refit 还是 rebuild。
    ///
    /// `topology` 由调用方判断（图元个数/索引变了），树自己看不出来——refit 会静默返回 false，
    /// 但那时已经白花了一次遍历。
    pub fn plan(&mut self, dirty: bool, topology: bool, ratio: f32) -> Maint {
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

    /// 记账（执行完之后的实际结果）。
    ///
    /// `degraded` 为真表示这次重建是「退化」引起的，而不是拓扑变了。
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

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// 连续 refit 次数（面板「距上次重建」）。
    pub fn refits_since_build(&self) -> u32 {
        self.refits
    }
}

impl Bvh {
    /// 退化度量：叶子结点盒的总表面积 / 图元盒的总表面积。
    ///
    /// 刚建好时叶子盒就是图元盒的并集，比值接近 1（叶子里有几个图元时略大于 1）；
    /// refit 只能放大叶子盒，所以比值单调上升。**这是 refit 质量的唯一廉价指标**：
    /// 遍历代价约等于「盒测试次数 × 盒面积」，而盒测试次数由树形决定，树形不变。
    ///
    /// `bounds` 必须与建树时同序同长；不符时返回 1.0（等于「没退化」，让调用方走原逻辑）。
    pub fn leaf_surface_ratio(&self, bounds: &[geom23_core::math::Aabb3]) -> f32 {
        if self.nodes.is_empty() || bounds.len() != self.prims {
            return 1.0;
        }
        let mut leaf = 0.0f64;
        let mut prims = 0.0f64;
        for node in &self.nodes {
            if node.count > 0 {
                leaf += surface(node.min, node.max) as f64;
            }
        }
        for b in bounds {
            prims += surface(b.min, b.max) as f64;
        }
        if prims <= 0.0 || leaf <= 0.0 {
            return 1.0;
        }
        (leaf / prims) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Aabb3, Vec3};

    fn soup(n: usize) -> Vec<Aabb3> {
        let mut seed = 777u32;
        let mut rng = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        (0..n)
            .map(|_| {
                let c = Vec3::new(rng() * 10.0, rng() * 10.0, rng() * 10.0);
                Aabb3::from_center_extents(c, Vec3::splat(0.1))
            })
            .collect()
    }

    /// 刚建好的树给出一个**有限且 > 1** 的比值。
    ///
    /// 注意：这个比值的绝对值没有物理意义——叶子里有 4 个图元，叶子盒必然比单个图元盒大，
    /// 小图元散在大范围里时比值本来就能到 9。所以阈值必须是「相对基准的倍数」
    /// （`Policy::degrade`），而不是绝对数字。
    #[test]
    fn fresh_build_reports_a_finite_ratio() {
        let bounds = soup(500);
        let bvh = Bvh::build(&bounds, crate::Opts::default());
        let ratio = bvh.leaf_surface_ratio(&bounds);
        assert!(ratio.is_finite() && ratio > 1.0, "实测比值 {ratio}");
        // 同一份数据再建一次，比值必须可复现（否则基准不可用）。
        let again = Bvh::build(&bounds, crate::Opts::default()).leaf_surface_ratio(&bounds);
        assert!((again - ratio).abs() < 1e-4, "同数据同配置的度量必须可复现：{again} vs {ratio}");
    }

    /// 图元散开后 refit 会让比值上升：这是阈值能生效的前提。
    #[test]
    fn scattering_primitives_raises_the_ratio() {
        let bounds = soup(300);
        let mut bvh = Bvh::build(&bounds, crate::Opts::default());
        let fresh = bvh.leaf_surface_ratio(&bounds);

        // 每个图元朝各自方向飞出去（叶子盒互相重叠），树形不变但盒变大。
        let spread: Vec<Aabb3> = bounds
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let d = Vec3::new(i as f32 * 0.3, (i % 7) as f32 * 0.4, (i % 5) as f32 * 0.2);
                Aabb3::new(b.min + d, b.max + d)
            })
            .collect();
        assert!(bvh.refit(&spread));
        let after = bvh.leaf_surface_ratio(&spread);
        assert!(
            after > fresh,
            "refit 之后比值必须上升：新 {after} 旧 {fresh}"
        );
    }

    /// 频率由消费者声明：`OnChange` 不脏就一次都不动（视口静止时零开销）。
    #[test]
    fn on_change_skips_when_nothing_moved() {
        let mut m = Maintainer::new(Policy::new(Needs::OnChange));
        m.observe_build(1.1);
        assert_eq!(m.plan(false, false, 1.1), Maint::Skip);
        m.note(Maint::Skip, false);
        assert_eq!(m.plan(true, false, 1.1), Maint::Refit);
        assert_eq!(m.stats().skips, 1);
        assert_eq!(m.stats().refits, 0, "只在 note 之后才记账");
    }

    /// `EveryFrame` 的语义不是「每帧重建」，而是「脏了就 refit」。
    #[test]
    fn every_frame_still_refits_rather_than_rebuilds() {
        let mut m = Maintainer::new(Policy::new(Needs::EveryFrame));
        m.observe_build(1.05);
        for _ in 0..10 {
            assert_eq!(m.plan(true, false, 1.06), Maint::Refit);
            m.note(Maint::Refit, false);
        }
        assert_eq!(m.stats().refits, 10);
        assert_eq!(m.stats().rebuilds, 0, "盒还紧就不该重建");
    }

    /// `Manual` 只认拓扑变化：别的都不许它自作主张。
    #[test]
    fn manual_only_reacts_to_topology() {
        let mut m = Maintainer::new(Policy::new(Needs::Manual));
        m.observe_build(1.0);
        assert_eq!(m.plan(true, false, 1.02), Maint::Skip);
        assert_eq!(m.plan(true, false, 99.0), Maint::Skip, "退化也不许动，归调用方管");
        assert_eq!(m.plan(true, true, 1.02), Maint::Rebuild);
    }

    /// 退化超阈值 → 重建（并计入 degrade_rebuilds，与拓扑重建分开）。
    #[test]
    fn degradation_past_the_threshold_forces_a_rebuild() {
        let mut m = Maintainer::new(Policy::new(Needs::EveryFrame).with_degrade(1.6));
        m.observe_build(1.0);
        assert_eq!(m.plan(true, false, 1.5), Maint::Refit, "1.5 倍还在阈值内");
        assert_eq!(m.plan(true, false, 1.7), Maint::Rebuild, "1.7 倍必须重建");
        m.note(Maint::Rebuild, true);
        assert_eq!(m.stats().degrade_rebuilds, 1);
        assert_eq!(m.stats().rebuilds, 1);

        // 重建后基准要刷新，否则下一帧又立刻判退化（抖动）。
        m.observe_build(1.7);
        assert_eq!(m.plan(true, false, 1.72), Maint::Refit);
    }

    /// 连续 refit 到上限就重建一次：防「阈值永远够不到」的缓慢劣化。
    #[test]
    fn refit_cap_forces_a_periodic_rebuild() {
        let mut m = Maintainer::new(Policy::new(Needs::EveryFrame).with_max_refits(3));
        m.observe_build(1.0);
        for i in 0..3 {
            assert_eq!(m.plan(true, false, 1.0), Maint::Refit, "第 {i} 次仍可 refit");
            m.note(Maint::Refit, false);
        }
        assert_eq!(m.plan(true, false, 1.0), Maint::Rebuild, "到上限必须重建");
        assert_eq!(m.refits_since_build(), 3);
        m.note(Maint::Rebuild, false);
        assert_eq!(m.refits_since_build(), 0, "重建后计数归零");
    }

    /// 拓扑变化无条件重建，且不受 `Manual` 之外的策略影响。
    #[test]
    fn topology_change_always_rebuilds() {
        for needs in [Needs::EveryFrame, Needs::OnChange, Needs::Manual] {
            let mut m = Maintainer::new(Policy::new(needs));
            m.observe_build(1.0);
            assert_eq!(m.plan(false, true, 1.0), Maint::Rebuild, "{needs:?} 拓扑变了必须重建");
        }
    }

    /// `max_refits == 0` = 禁止 refit：有脏直接重建，不是「无上限」。
    #[test]
    fn zero_max_refits_rebuilds_instead_of_refitting() {
        let mut m = Maintainer::new(Policy::new(Needs::OnChange).with_max_refits(0));
        m.observe_build(1.0);
        assert_eq!(m.plan(true, false, 1.0), Maint::Rebuild);
        assert_eq!(m.plan(false, false, 1.0), Maint::Skip, "不脏仍然不动");
    }

    /// 阈值容错：小于 1 的倍数是配置错误，压回 1.0，不许变成「每帧重建」。
    #[test]
    fn degrade_below_one_is_clamped() {
        let p = Policy::new(Needs::OnChange).with_degrade(0.5);
        assert_eq!(p.degrade, 1.0);
        let mut m = Maintainer::new(p);
        m.observe_build(1.0);
        assert_eq!(m.plan(true, false, 1.0), Maint::Refit, "等于基准不算退化");
    }

    /// 非有限值 / 不匹配的 bounds 不许把状态搞坏（返回 1.0 = 没退化）。
    #[test]
    fn garbage_measurements_are_ignored() {
        let bounds = soup(10);
        let bvh = Bvh::build(&bounds, crate::Opts::default());
        assert_eq!(bvh.leaf_surface_ratio(&[]), 1.0, "长度不符按「没退化」处理");
        let mut m = Maintainer::new(Policy::default());
        m.observe_build(f32::NAN);
        assert_eq!(m.baseline(), 1.0);
        assert_eq!(m.plan(true, false, f32::NAN), Maint::Refit);
    }
}
