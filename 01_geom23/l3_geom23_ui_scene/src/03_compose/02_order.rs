//! 合成顺序与根策略。
//!
//! 契约 `layer` 只给了 [`RootPolicy`] 两个变体，注释还挂着 TODO：
//! 「口径待与 `ui_scene` 的输入仲裁一起评审」。本模块先把语义落成可验证的最小形态：
//!
//! * [`RootPolicy::Shared`]：UI 覆盖层与视口层同树合成 → **一遍**，按 `z` 升序调 `render`；
//! * [`RootPolicy::Isolated`]：两棵根各自合成后再叠加 → **每根一遍**，遍内仍按 `z` 升序。
//!
//! 顺序相同、遍数不同：本层只排「先调谁、后调谁」，混合算子（`BlendMode`）在 render 里做。

use geom23_contracts::frame::FrameCtx;
use geom23_contracts::layer::RootPolicy;

use crate::host::LayerTree;

/// 一条合成条目：哪个图层、叠放次序、属于哪棵根。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComposeEntry {
    /// 图层号（[`LayerTree`] 分配）。
    pub layer: u64,
    /// 叠放次序，大的在上。
    pub z: i32,
    /// 所属根图层号。
    pub root: u64,
}

/// 合成遍数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passes {
    /// 一遍：所有条目一起排。
    Single,
    /// 每根一遍：根之间再叠加。
    PerRoot,
}

/// 该策略下要几遍。
pub fn passes(policy: RootPolicy, roots: usize) -> Passes {
    match policy {
        RootPolicy::Shared => Passes::Single,
        RootPolicy::Isolated if roots > 1 => Passes::PerRoot,
        // 只有一个根时隔离与共享没有区别，不必多跑一遍
        RootPolicy::Isolated => Passes::Single,
    }
}

/// 按 `z` 升序排（稳定：同 `z` 保持给定顺序，即挂载顺序）。
pub fn order(entries: &[ComposeEntry]) -> Vec<u64> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|entry| entry.z);
    sorted.into_iter().map(|entry| entry.layer).collect()
}

/// 生成合成计划：一遍或多遍，每遍都是按 `z` 升序的图层号。
pub fn plan(policy: RootPolicy, entries: &[ComposeEntry]) -> Vec<Vec<u64>> {
    let mut roots: Vec<u64> = Vec::new();
    for entry in entries {
        if !roots.contains(&entry.root) {
            roots.push(entry.root);
        }
    }

    match passes(policy, roots.len()) {
        Passes::Single => vec![order(entries)],
        Passes::PerRoot => roots
            .into_iter()
            .map(|root| {
                let group: Vec<ComposeEntry> = entries
                    .iter()
                    .copied()
                    .filter(|entry| entry.root == root)
                    .collect();
                order(&group)
            })
            .collect(),
    }
}

/// 一遍合成的记账：跑了几遍、问了几条、画了几个叶、跳了几棵子树。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComposeStats {
    /// 实际跑的遍数。
    pub passes: usize,
    /// 参与的条目数。
    pub entries: usize,
    /// 画出的叶数（累计）。
    pub rendered: usize,
    /// 因不可见 / 透明度为零被跳过的子树数（累计）。
    pub skipped: usize,
}

impl ComposeStats {
    /// 是否真的画出了东西。
    pub const fn painted(&self) -> bool {
        self.rendered > 0
    }
}

/// 按计划出图：一遍或多遍，每遍按 `z` 升序调各图层的 `render`。
///
/// 遍内的先后顺序就是 [`plan`] 给的顺序；遍与遍之间由策略决定（`Isolated` 时
/// 每棵根自成一遍，叠加交给后端）。本函数不混合像素，只负责「按什么次序调谁」。
pub fn run(
    frame: &mut FrameCtx,
    tree: &mut LayerTree,
    policy: RootPolicy,
    entries: &[ComposeEntry],
) -> ComposeStats {
    let plan = plan(policy, entries);
    let mut stats = ComposeStats {
        passes: plan.len(),
        entries: entries.len(),
        rendered: 0,
        skipped: 0,
    };
    for pass in plan {
        for layer in pass {
            let (rendered, skipped) = tree.render_visible(frame, layer);
            stats.rendered += rendered;
            stats.skipped += skipped;
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    use geom23_contracts::base::Rect2D;
    use geom23_contracts::layer::LayerHost;

    fn entry(layer: u64, z: i32, root: u64) -> ComposeEntry {
        ComposeEntry { layer, z, root }
    }

    #[test]
    fn order_is_stable_on_equal_z() {
        let entries = [entry(0, 2, 0), entry(1, 1, 0), entry(2, 2, 0)];
        assert_eq!(order(&entries), vec![1, 0, 2]);
        assert!(order(&[]).is_empty());
    }

    #[test]
    fn shared_composes_in_one_pass() {
        let entries = [entry(0, 0, 0), entry(1, 1, 10), entry(2, 2, 20)];
        assert_eq!(passes(RootPolicy::Shared, 3), Passes::Single);
        let plan = plan(RootPolicy::Shared, &entries);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0], vec![0, 1, 2]);
    }

    #[test]
    fn isolated_composes_root_by_root() {
        let entries = [entry(0, 5, 0), entry(1, 1, 10), entry(2, 3, 0)];
        assert_eq!(passes(RootPolicy::Isolated, 2), Passes::PerRoot);
        let plan = plan(RootPolicy::Isolated, &entries);
        assert_eq!(plan, vec![vec![2, 0], vec![1]]);
    }

    #[test]
    fn isolated_with_a_single_root_needs_no_extra_pass() {
        assert_eq!(passes(RootPolicy::Isolated, 1), Passes::Single);
        assert_eq!(passes(RootPolicy::Isolated, 0), Passes::Single);
        let plan = plan(RootPolicy::Isolated, &[entry(0, 0, 7)]);
        assert_eq!(plan, vec![vec![0]]);
    }

    /// 只记「被调了几次」的内容。
    struct Tally(Rc<Cell<usize>>);

    impl geom23_contracts::layer::LayerContent for Tally {
        fn tag(&self) -> &'static str {
            "tally"
        }

        fn bounds(&self) -> Rect2D {
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            }
        }

        fn poll(&mut self) -> geom23_contracts::layer::LayerPoll {
            geom23_contracts::layer::LayerPoll::Clean
        }

        fn render(&mut self, _frame: &mut FrameCtx) {
            self.0.set(self.0.get() + 1);
        }

        fn hit(
            &self,
            _at: geom23_contracts::hit::RayOrPoint,
        ) -> Option<geom23_contracts::hit::Hit> {
            None
        }
    }

    /// 挂一个带计数叶的根，返回根号与计数句柄。
    fn mount_tally(tree: &mut LayerTree) -> (u64, Rc<Cell<usize>>) {
        let count = Rc::new(Cell::new(0));
        let root = tree.mount(
            None,
            geom23_contracts::layer::LayerNode::Leaf(Box::new(Tally(Rc::clone(&count)))),
        );
        (root, count)
    }

    fn frame() -> FrameCtx {
        FrameCtx {
            frame_index: 0,
            time: 0.0,
            delta_time: 0.0,
            dirty: geom23_contracts::frame::DirtySet::empty(),
            ticket: None,
        }
    }

    #[test]
    fn run_walks_the_plan_and_reports_counts() {
        let mut tree = LayerTree::new();
        let (left, left_count) = mount_tally(&mut tree);
        let (right, right_count) = mount_tally(&mut tree);

        // 共享：一遍把两条都画掉
        let shared = [
            ComposeEntry {
                layer: left,
                z: 0,
                root: left,
            },
            ComposeEntry {
                layer: right,
                z: 1,
                root: right,
            },
        ];
        let mut ctx = frame();
        let stats = run(&mut ctx, &mut tree, RootPolicy::Shared, &shared);
        assert_eq!(stats.passes, 1);
        assert_eq!(stats.entries, 2);
        assert_eq!(stats.rendered, 2);
        assert_eq!(stats.skipped, 0);
        assert!(stats.painted());
        assert_eq!((left_count.get(), right_count.get()), (1, 1));

        // 隔离：每根一遍，各画一次
        let stats = run(&mut ctx, &mut tree, RootPolicy::Isolated, &shared);
        assert_eq!(stats.passes, 2);
        assert_eq!(stats.rendered, 2);
        assert_eq!((left_count.get(), right_count.get()), (2, 2));

        // 空条目：一遍都不画
        let stats = run(&mut ctx, &mut tree, RootPolicy::Shared, &[]);
        assert_eq!(stats.rendered, 0);
        assert!(!stats.painted());
    }
}
