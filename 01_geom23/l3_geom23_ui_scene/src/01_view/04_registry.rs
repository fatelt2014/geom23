//! 视图表：客户区里所有视口的槽位表。
//!
//! 视图号单调分配、删了也不复用（与 `geom23_ui` 的节点号口径一致），
//! 这样上层手里的 `ViewId` 失效时能明确报错，而不是悄悄指向新视图。
//!
//! 表里只有「区域 + z + 归属 + 挂在哪层」，内容不在这 —— 它在契约图层树上，
//! 见 [`ViewNode`] 的说明。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::input_capture::OwnerId;

use crate::error::{Result, UiSceneError};
use crate::view::{ViewDesc, ViewId, ViewNode};

/// 视图表。
#[derive(Default)]
pub struct Views {
    slots: Vec<ViewNode>,
    next: u64,
}

impl Views {
    /// 空表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 视图个数。
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// 是否没有视图。
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// 挂一个视图（只登记区域与归属，内容在图层树上），返回分配到的视图号。
    ///
    /// 矩形要等 [`Views::layout`] 才算；调用方通常立刻 `layout` 一次。
    pub fn add(&mut self, desc: ViewDesc, owner: OwnerId, layer: u64) -> ViewId {
        let id = ViewId(self.next);
        self.next += 1;
        self.slots.push(ViewNode {
            id,
            desc,
            rect: Rect2D::default(),
            owner,
            layer,
            camera: None,
        });
        id
    }

    /// 按号取。
    pub fn get(&self, id: ViewId) -> Option<&ViewNode> {
        self.slots.iter().find(|node| node.id == id)
    }

    /// 按号取（可改）。
    pub fn get_mut(&mut self, id: ViewId) -> Option<&mut ViewNode> {
        self.slots.iter_mut().find(|node| node.id == id)
    }

    /// 是否挂着该视图。
    pub fn contains(&self, id: ViewId) -> bool {
        self.get(id).is_some()
    }

    /// 卸载；号不存在报 [`UiSceneError::UnknownView`]。
    pub fn remove(&mut self, id: ViewId) -> Result<()> {
        let before = self.slots.len();
        self.slots.retain(|node| node.id != id);
        if self.slots.len() == before {
            return Err(UiSceneError::UnknownView(id.raw()));
        }
        Ok(())
    }

    /// 按挂载顺序遍历。
    pub fn iter(&self) -> impl Iterator<Item = &ViewNode> {
        self.slots.iter()
    }

    /// 合成与命中的顺序：按 `z` 升序，同 `z` 保持挂载顺序（稳定排序）。
    ///
    /// 返回的序列里**后者在上**，命中与出图都从后往前用。
    pub fn z_order(&self) -> Vec<ViewId> {
        let mut order: Vec<ViewId> = self.slots.iter().map(|node| node.id).collect();
        order.sort_by_key(|id| self.get(*id).map_or(0, |node| node.desc.z));
        order
    }

    /// 改一个视图的叠放次序。
    pub fn set_z(&mut self, id: ViewId, z: i32) -> Result<()> {
        match self.get_mut(id) {
            Some(node) => {
                node.desc.z = z;
                Ok(())
            }
            None => Err(UiSceneError::UnknownView(id.raw())),
        }
    }

    /// 该点上是**所有**可交互视图（`z` 升序，后者在上），供优先级选择。
    pub fn stack_at(&self, point: Point2D) -> Vec<ViewId> {
        self.z_order()
            .into_iter()
            .filter(|id| {
                self.get(*id)
                    .is_some_and(|node| node.desc.interactive && node.contains(point))
            })
            .collect()
    }

    /// 该点上最上层的可交互视图。
    pub fn topmost(&self, point: Point2D) -> Option<ViewId> {
        self.stack_at(point).pop()
    }

    /// 重新算所有视图的矩形。
    ///
    /// 父区域骨架期一律取客户区：嵌入层级（视口放进 UI 覆盖层的某个盒子里）还没接，
    /// 见 `工作进度.md` 的缺口表。
    pub fn layout(&mut self, viewport: Rect2D) {
        for node in &mut self.slots {
            node.layout(viewport, viewport);
        }
    }

    /// 某个归属方还挂着几个视图（删视图时用它决定要不要清仲裁状态）。
    pub fn count_owner(&self, owner: OwnerId) -> usize {
        self.slots.iter().filter(|node| node.owner == owner).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Rect2D;

    use crate::region::RegionSource;
    use crate::view::ViewKind;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn views_with_two() -> (Views, ViewId, ViewId) {
        let mut views = Views::new();
        let lower = views.add(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(1),
            0,
        );
        let upper = views.add(
            ViewDesc::new(ViewKind::Viewport3D, RegionSource::Viewport).with_z(5),
            OwnerId(2),
            1,
        );
        (views, lower, upper)
    }

    #[test]
    fn z_order_is_ascending_and_stable() {
        let (views, lower, upper) = views_with_two();
        assert_eq!(views.z_order(), vec![lower, upper]);
        assert_eq!(views.len(), 2);
        assert!(!views.is_empty());
    }

    #[test]
    fn stack_lists_every_interactive_view_under_the_point() {
        let (mut views, lower, upper) = views_with_two();
        views.layout(area(0.0, 0.0, 100.0, 100.0));
        let point = Point2D { x: 10.0, y: 10.0 };
        assert_eq!(views.stack_at(point), vec![lower, upper]);
        assert_eq!(views.topmost(point), Some(upper));

        // 上层改成纯展示：仍出现在栈里？不 —— 纯展示视图不参与命中
        if let Some(node) = views.get_mut(upper) {
            node.desc = node.desc.with_interactive(false);
        }
        assert_eq!(views.stack_at(point), vec![lower]);
        assert_eq!(views.topmost(point), Some(lower));
        assert_eq!(views.topmost(Point2D { x: 500.0, y: 500.0 }), None);
    }

    #[test]
    fn set_z_reorders_and_reports_unknown() {
        let (mut views, lower, upper) = views_with_two();
        views.set_z(lower, 9).expect("视图存在");
        assert_eq!(views.z_order(), vec![upper, lower]);
        assert!(matches!(
            views.set_z(ViewId(99), 0),
            Err(UiSceneError::UnknownView(99))
        ));
    }

    #[test]
    fn remove_reports_unknown_id_and_never_reuses_it() {
        let (mut views, lower, _) = views_with_two();
        views.remove(lower).expect("第一次卸载成功");
        assert!(views.remove(lower).is_err());
        let fresh = views.add(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(3),
            2,
        );
        assert!(fresh.raw() > lower.raw());
    }

    #[test]
    fn count_owner_tells_whether_a_owner_still_has_views() {
        let (mut views, lower, upper) = views_with_two();
        assert_eq!(views.count_owner(OwnerId(1)), 1);
        views.remove(lower).expect("存在");
        assert_eq!(views.count_owner(OwnerId(1)), 0);
        assert_eq!(views.count_owner(OwnerId(2)), 1);
        assert_eq!(views.get(upper).map(|node| node.layer), Some(1));
    }
}
