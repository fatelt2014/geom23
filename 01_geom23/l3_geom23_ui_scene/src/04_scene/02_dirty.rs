//! 本层占的脏位。
//!
//! 契约 `DirtySet` 是「位图 + 代次」，**位含义由使用方约定**（契约注释原话），
//! 本层占 8 / 9 / 10 三位，含义如下；与 kernel 的 DirtyBus 对齐时以
//! `00_doc/00_契约.md` §5 `frame` 为准。
//!
//! | 位 | 名 | 什么时候置 |
//! | --- | --- | --- |
//! | 8 | 布局 | 有视图/图层要求 `Relayout` |
//! | 9 | 重绘 | 有内容要求 `Relayout` 或 `Repaint` |
//! | 10 | 合成 | 同重绘：内容一变，合成树这一帧就要重走 |

use geom23_contracts::frame::DirtySet;
use geom23_contracts::layer::LayerPoll;

/// 视图 / 图层需要重新布局。
pub const LAYOUT: u8 = 8;
/// 视图 / 图层需要重绘。
pub const PAINT: u8 = 9;
/// 合成需要重走。
pub const COMPOSITE: u8 = 10;

/// 刷新诉求对应的位；`Clean` 不占位。
pub const fn bit_of(poll: LayerPoll) -> Option<u8> {
    match poll {
        LayerPoll::Clean => None,
        LayerPoll::Repaint => Some(PAINT),
        LayerPoll::Relayout => Some(LAYOUT),
    }
}

/// 把一次刷新诉求记进脏集，返回是否真的置了位。
///
/// `Relayout` 同时置布局、重绘、合成三位 —— 布局变了必然要重画、要重新合成。
pub fn record(set: &mut DirtySet, poll: LayerPoll) -> bool {
    match poll {
        LayerPoll::Clean => false,
        LayerPoll::Repaint => {
            set.mark(PAINT);
            set.mark(COMPOSITE);
            true
        }
        LayerPoll::Relayout => {
            set.mark(LAYOUT);
            set.mark(PAINT);
            set.mark(COMPOSITE);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_marks_nothing() {
        let mut set = DirtySet::empty();
        assert!(!record(&mut set, LayerPoll::Clean));
        assert!(set.is_empty());
        assert_eq!(bit_of(LayerPoll::Clean), None);
    }

    #[test]
    fn repaint_marks_paint_and_composite() {
        let mut set = DirtySet::empty();
        assert!(record(&mut set, LayerPoll::Repaint));
        assert!(set.contains(PAINT) && set.contains(COMPOSITE));
        assert!(!set.contains(LAYOUT));
        assert_eq!(bit_of(LayerPoll::Repaint), Some(PAINT));
    }

    #[test]
    fn relayout_marks_all_three() {
        let mut set = DirtySet::empty();
        assert!(record(&mut set, LayerPoll::Relayout));
        assert!(set.contains(LAYOUT) && set.contains(PAINT) && set.contains(COMPOSITE));
        assert_eq!(bit_of(LayerPoll::Relayout), Some(LAYOUT));
        // 本层三位不与他人重叠的检查：8/9/10 互不相同
        assert_ne!(LAYOUT, PAINT);
        assert_ne!(PAINT, COMPOSITE);
        assert_ne!(LAYOUT, COMPOSITE);
    }
}
