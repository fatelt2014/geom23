//! `Rect2D` 的几何小工具。
//!
//! 契约 `base::Rect2D` 只有四个字段，没有方法（`00_doc/00_契约.md` §5 `base`），
//! 本层的落位、裁剪、命中判断都要用，故在此自留一组自由函数，**不改契约**。
//!
//! 坐标口径与契约一致：逻辑单位、Y 向下（`00_doc/00_契约.md` §5 `input`）。

use geom23_contracts::base::{Point2D, Rect2D};

/// 左上角。
pub fn origin(rect: Rect2D) -> Point2D {
    Point2D {
        x: rect.x,
        y: rect.y,
    }
}

/// 右下角。
pub fn corner(rect: Rect2D) -> Point2D {
    Point2D {
        x: rect.x + rect.width,
        y: rect.y + rect.height,
    }
}

/// 宽或高不为正即视为空（NaN 也算空，避免脏数据把命中判断带偏）。
pub fn is_empty(rect: Rect2D) -> bool {
    !is_positive(rect.width) || !is_positive(rect.height)
}

/// 严格大于 0；NaN 返回 false。
fn is_positive(value: f64) -> bool {
    value.partial_cmp(&0.0) == Some(core::cmp::Ordering::Greater)
}

/// 是否包含该点（左闭右开，与命中测试一致）。
pub fn contains(rect: Rect2D, point: Point2D) -> bool {
    !is_empty(rect)
        && point.x >= rect.x
        && point.y >= rect.y
        && point.x < rect.x + rect.width
        && point.y < rect.y + rect.height
}

/// 内缩；负值外扩。内缩超过一半时返回空矩形（宽高不小于 0）。
pub fn inset(rect: Rect2D, dx: f64, dy: f64) -> Rect2D {
    Rect2D {
        x: rect.x + dx,
        y: rect.y + dy,
        width: (rect.width - dx * 2.0).max(0.0),
        height: (rect.height - dy * 2.0).max(0.0),
    }
}

/// 求交；不相交或任一为空时返回 `None`。
pub fn intersect(a: Rect2D, b: Rect2D) -> Option<Rect2D> {
    if is_empty(a) || is_empty(b) {
        return None;
    }
    geom23_math::vec2::intersect_rect(a, b)
}

/// 求并；一方为空则返回另一方（非空情形转发 `geom23_math::vec2::union_rect`）。
pub fn union(a: Rect2D, b: Rect2D) -> Rect2D {
    if is_empty(a) {
        return b;
    }
    if is_empty(b) {
        return a;
    }
    geom23_math::vec2::union_rect(Some(a), b)
}

/// 多个矩形求并；全空时返回零矩形。
pub fn union_all(rects: impl IntoIterator<Item = Rect2D>) -> Rect2D {
    rects.into_iter().fold(Rect2D::default(), union)
}

/// 夹进外层矩形：返回交集；无交集时给一个贴着外层的零矩形（不越界）。
pub fn clamp_into(rect: Rect2D, outer: Rect2D) -> Rect2D {
    match intersect(rect, outer) {
        Some(inner) => inner,
        None => Rect2D {
            x: rect.x.clamp(outer.x, outer.x + outer.width),
            y: rect.y.clamp(outer.y, outer.y + outer.height),
            width: 0.0,
            height: 0.0,
        },
    }
}

/// 客户区坐标 → 矩形内局部坐标（只平移，不缩放）。
pub fn to_local(rect: Rect2D, point: Point2D) -> Point2D {
    Point2D {
        x: point.x - rect.x,
        y: point.y - rect.y,
    }
}

/// 矩形内局部坐标 → 客户区坐标。
pub fn to_client(rect: Rect2D, local: Point2D) -> Point2D {
    Point2D {
        x: rect.x + local.x,
        y: rect.y + local.y,
    }
}

/// 原点在左上角的局部矩形 `(0, 0, w, h)`，用作图层的裁剪矩形。
pub fn local_area(rect: Rect2D) -> Rect2D {
    Rect2D {
        x: 0.0,
        y: 0.0,
        width: rect.width,
        height: rect.height,
    }
}

/// 归一化到 0..1（左上为原点，Y 向下）；空矩形返回 `None`。
///
/// 点先被裁剪进矩形，因此结果必然落在 `[0, 1)`，不做二次判断。
pub fn normalized(rect: Rect2D, point: Point2D) -> Option<Point2D> {
    if is_empty(rect) {
        return None;
    }
    let local = to_local(rect, point);
    Some(Point2D {
        x: (local.x / rect.width).clamp(0.0, 1.0),
        y: (local.y / rect.height).clamp(0.0, 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn contains_is_half_open() {
        let r = rect(10.0, 20.0, 100.0, 50.0);
        assert!(contains(r, Point2D { x: 10.0, y: 20.0 }));
        assert!(contains(r, Point2D { x: 109.9, y: 69.9 }));
        assert!(!contains(r, Point2D { x: 110.0, y: 40.0 }));
        assert!(!contains(r, Point2D { x: 50.0, y: 70.0 }));
        // 空矩形什么都不含
        assert!(!contains(
            rect(0.0, 0.0, 0.0, 10.0),
            Point2D { x: 0.0, y: 0.0 }
        ));
    }

    #[test]
    fn inset_clamps_at_empty_instead_of_going_negative() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        let inner = inset(r, 2.0, 2.0);
        assert_eq!(
            (inner.x, inner.y, inner.width, inner.height),
            (2.0, 2.0, 6.0, 6.0)
        );
        let collapsed = inset(r, 8.0, 8.0);
        assert_eq!(collapsed.width, 0.0);
        assert!(is_empty(collapsed));
        // 负值外扩
        let outer = inset(r, -2.0, -2.0);
        assert_eq!((outer.x, outer.width), (-2.0, 14.0));
    }

    #[test]
    fn intersect_and_union_respect_empties() {
        let a = rect(0.0, 0.0, 100.0, 100.0);
        let b = rect(50.0, 50.0, 100.0, 100.0);
        let overlap = intersect(a, b).expect("应相交");
        assert_eq!(
            (overlap.x, overlap.y, overlap.width, overlap.height),
            (50.0, 50.0, 50.0, 50.0)
        );
        assert!(intersect(a, rect(200.0, 200.0, 10.0, 10.0)).is_none());
        assert!(intersect(a, rect(0.0, 0.0, 0.0, 0.0)).is_none());

        let merged = union(a, b);
        assert_eq!((merged.width, merged.height), (150.0, 150.0));
        assert_eq!(union(rect(0.0, 0.0, 0.0, 0.0), b), b);
        assert_eq!(union(a, rect(0.0, 0.0, 0.0, 0.0)), a);
    }

    #[test]
    fn union_all_starts_from_an_empty_rect() {
        let all = union_all([
            rect(10.0, 10.0, 20.0, 20.0),
            rect(0.0, 40.0, 5.0, 5.0),
            rect(0.0, 0.0, 0.0, 0.0),
        ]);
        assert_eq!(
            (all.x, all.y, all.width, all.height),
            (0.0, 10.0, 30.0, 35.0)
        );
        assert_eq!(union_all([]), Rect2D::default());
    }

    #[test]
    fn clamp_into_never_leaves_the_outer_rect() {
        let outer = rect(0.0, 0.0, 100.0, 100.0);
        let inside = clamp_into(rect(10.0, 10.0, 20.0, 20.0), outer);
        assert_eq!((inside.width, inside.height), (20.0, 20.0));

        let crossing = clamp_into(rect(90.0, 90.0, 50.0, 50.0), outer);
        assert_eq!(
            (crossing.x, crossing.y, crossing.width, crossing.height),
            (90.0, 90.0, 10.0, 10.0)
        );

        let outside = clamp_into(rect(200.0, 200.0, 10.0, 10.0), outer);
        assert!(is_empty(outside));
        assert_eq!(
            (outside.x, outside.y),
            (100.0, 100.0),
            "贴住外层右下角，不越界"
        );
    }

    #[test]
    fn local_area_puts_origin_at_top_left() {
        let area = local_area(rect(30.0, 40.0, 200.0, 100.0));
        assert_eq!(
            (area.x, area.y, area.width, area.height),
            (0.0, 0.0, 200.0, 100.0)
        );
    }

    #[test]
    fn local_and_client_round_trip() {
        let r = rect(30.0, 40.0, 200.0, 100.0);
        let client = Point2D { x: 80.0, y: 90.0 };
        let local = to_local(r, client);
        assert_eq!((local.x, local.y), (50.0, 50.0));
        let back = to_client(r, local);
        assert_eq!((back.x, back.y), (client.x, client.y));
    }

    #[test]
    fn normalized_clamps_inside_and_rejects_empty() {
        let r = rect(0.0, 0.0, 100.0, 200.0);
        let uv = normalized(r, Point2D { x: 25.0, y: 100.0 }).expect("非空矩形");
        assert_eq!((uv.x, uv.y), (0.25, 0.5));
        // 越界的点先被裁剪
        let outside = normalized(r, Point2D { x: -50.0, y: 500.0 }).expect("非空矩形");
        assert_eq!((outside.x, outside.y), (0.0, 1.0));
        assert!(normalized(rect(0.0, 0.0, 0.0, 0.0), Point2D { x: 0.0, y: 0.0 }).is_none());
    }
}
