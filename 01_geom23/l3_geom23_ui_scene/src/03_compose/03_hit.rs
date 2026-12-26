//! 命中结果的折算：`Hit` → 谁拿事件。
//!
//! 契约 `hit` 给的是「命中了哪个实例」（`InstanceId`，实现方分配），
//! 契约 `input_capture` 要的是「谁拿事件」（`OwnerId`）。两套编号之间由本层折算：
//! 视图带着自己的 `OwnerId`，命中落在哪个视图里就归谁。
//!
//! 叠放次序与命中方向一致：**后者在上**。调用方按 `z` 升序往里推，最后一个就是最上层。

use geom23_contracts::hit::Hit;
use geom23_contracts::input_capture::OwnerId;

use crate::view::ViewId;

/// 带归属的命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnerHit {
    /// 命中所属的视图。
    pub view: ViewId,
    /// 承载这个视图的图层（[`LayerTree`](crate::host::LayerTree) 的节点号）。
    pub layer: u64,
    /// 输入归属方（送去仲裁器）。
    pub owner: OwnerId,
    /// 原始命中结果。
    pub hit: Hit,
}

impl OwnerHit {
    /// 折成「谁拿事件」这一点：仲裁器只认归属方。
    pub const fn owner(&self) -> OwnerId {
        self.owner
    }

    /// 命中的深度（2D 层内 z / 3D 沿射线距离）。
    pub const fn depth(&self) -> f64 {
        self.hit.depth
    }
}

/// 命中存在时折成带归属的结果；未命中返回 `None`。
pub fn owner_of(view: ViewId, owner: OwnerId, hit: Option<Hit>) -> Option<OwnerHit> {
    hit.map(|hit| OwnerHit {
        view,
        layer: 0,
        owner,
        hit,
    })
}

/// 同上，同时记下命中所在的图层号。
pub fn owner_of_layer(
    view: ViewId,
    layer: u64,
    owner: OwnerId,
    hit: Option<Hit>,
) -> Option<OwnerHit> {
    hit.map(|hit| OwnerHit {
        view,
        layer,
        owner,
        hit,
    })
}

/// 取最上层的一条：调用方按 `z` 升序推入，故取末位。
pub fn topmost(candidates: Vec<OwnerHit>) -> Option<OwnerHit> {
    candidates.into_iter().last()
}

/// 命中列表按深度升序（契约 `HitTest` 的返回口径：2D 是层内 z，3D 是沿射线距离）。
pub fn sort_by_depth(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::hit::InstanceId;

    fn hit(instance: u64, depth: f64) -> Hit {
        Hit {
            instance_id: InstanceId(instance),
            depth,
            uv: Point2D { x: 0.0, y: 0.0 },
            extra: 0,
        }
    }

    #[test]
    fn owner_of_keeps_view_and_owner() {
        let folded = owner_of(ViewId(3), OwnerId(9), Some(hit(1, 0.0))).expect("有命中");
        assert_eq!(folded.view, ViewId(3));
        assert_eq!(folded.owner, OwnerId(9));
        assert_eq!(folded.hit.instance_id, InstanceId(1));
        assert!(owner_of(ViewId(3), OwnerId(9), None).is_none());
    }

    #[test]
    fn owner_of_layer_remembers_the_layer_too() {
        let folded = owner_of_layer(ViewId(2), 42, OwnerId(5), Some(hit(1, 2.5))).expect("有命中");
        assert_eq!(folded.layer, 42);
        assert_eq!(folded.owner(), OwnerId(5));
        assert_eq!(folded.depth(), 2.5);
    }

    #[test]
    fn topmost_takes_the_last_pushed() {
        let lower = owner_of(ViewId(0), OwnerId(1), Some(hit(10, 0.0)));
        let upper = owner_of(ViewId(1), OwnerId(2), Some(hit(11, 0.0)));
        let candidates: Vec<OwnerHit> = [lower, upper].into_iter().flatten().collect();
        assert_eq!(topmost(candidates).map(|hit| hit.owner), Some(OwnerId(2)));
        assert!(topmost(Vec::new()).is_none());
    }

    #[test]
    fn depth_sort_is_ascending_and_nan_safe() {
        let sorted = sort_by_depth(vec![hit(1, 5.0), hit(2, 1.0), hit(3, f64::NAN)]);
        assert_eq!(sorted[0].instance_id, InstanceId(2));
        assert_eq!(sorted[1].instance_id, InstanceId(1));
        assert!(sorted[2].depth.is_nan());
    }
}
