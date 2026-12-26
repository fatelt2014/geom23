//! 绘制列表（`ui.md` §9）：每帧由发生变化的分支生成，交给 `render` 上屏。
//!
//! 本文件只是「一串有序指令 + 包围盒」的容器；顺序即绘制顺序（前序位置表的顺序，
//! 父在子前），所以后面的条目盖在前面的上面。

use geom23_contracts::base::Rect2D;

use crate::op::DrawOp;

/// 一帧的绘制列表。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    ops: Vec<DrawOp>,
}

impl DisplayList {
    /// 空列表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一条。
    pub fn push(&mut self, op: DrawOp) {
        self.ops.push(op);
    }

    /// 全部条目，顺序即绘制顺序。
    pub fn ops(&self) -> &[DrawOp] {
        &self.ops
    }

    /// 条目数。
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// 是否空列表。
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// 清空（每帧重建前调用）。
    pub fn clear(&mut self) {
        self.ops.clear();
    }

    /// 整体包围盒；空列表返回 `None`。
    pub fn bounds(&self) -> Option<Rect2D> {
        let mut iter = self.ops.iter().map(DrawOp::bounds);
        let first = iter.next()?;
        let (mut min_x, mut min_y) = (first.x, first.y);
        let (mut max_x, mut max_y) = (first.x + first.width, first.y + first.height);
        for rect in iter {
            min_x = min_x.min(rect.x);
            min_y = min_y.min(rect.y);
            max_x = max_x.max(rect.x + rect.width);
            max_y = max_y.max(rect.y + rect.height);
        }
        Some(Rect2D {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Color4;

    fn rect_op(x: f64, y: f64, width: f64, height: f64) -> DrawOp {
        DrawOp::Rect {
            rect: Rect2D {
                x,
                y,
                width,
                height,
            },
            color: Color4::default(),
        }
    }

    #[test]
    fn empty_list_has_no_bounds() {
        let list = DisplayList::new();
        assert!(list.is_empty());
        assert_eq!(list.bounds(), None);
    }

    #[test]
    fn bounds_union_all_ops() {
        let mut list = DisplayList::new();
        list.push(rect_op(10.0, 10.0, 20.0, 20.0));
        list.push(rect_op(0.0, 25.0, 5.0, 5.0));
        assert_eq!(list.len(), 2);
        let bounds = list.bounds().unwrap();
        assert_eq!(bounds.x, 0.0);
        assert_eq!(bounds.y, 10.0);
        assert_eq!(bounds.width, 30.0);
        assert_eq!(bounds.height, 20.0);

        list.clear();
        assert!(list.is_empty());
    }
}
