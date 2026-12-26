// 代码风格鸿蒙化
// USD 未涉及：二维选中把手拾取与拖动折算（只认 2D 包围盒与指针坐标）。
//! 是什么：**二维选中把手**（几何层唯一真值，迁自 V2 `02_engine/2d/handle/{pick,edit}.rs`）——
//!   - [`Handle`]：8 个拉伸方向（NW / N / NE / E / SE / S / SW / W）+ 框内移动 [`Handle::Move`]；
//!   - [`anchors`]：8 个把手在世界坐标下的中心点；
//!   - [`pick`]：先比 8 个拉伸把手（方形容差），再判框内 = `Move`；
//!   - [`resize`]：按下点 → 当前指针按按中的把手折成逐轴缩放（被拖边 / 角跟手，对边 / 对角钉住）。
//!
//! 参数和返回：`pick(frame, pointer, radius) -> Option<Handle>`；`resize(handle, frame, press, pointer) -> Option<Resize>`。
//!
//! 一般用法：产品侧选中态调 [`pick`] / [`inside`] / [`resize`]，蓝框与把手落笔留在产品叠加层。

use geom23_contracts::base::{Point2D, Rect2D};

/// 最小缩放比例：拖过对边 / 对角时把倍率钉在这，不把图形压成零或翻面。
pub const MIN_SCALE: f64 = 0.01;

/// 选中把手：8 个拉伸方向 + 框内移动。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    /// 框内按住 = 移动整张图形。
    Move,
    /// 左上角。
    Nw,
    /// 上边中点。
    N,
    /// 右上角。
    Ne,
    /// 右边中点。
    E,
    /// 右下角。
    Se,
    /// 下边中点。
    S,
    /// 左下角。
    Sw,
    /// 左边中点。
    W,
}

impl Handle {
    /// 是不是拉伸把手（8 个方向之一；`Move` 不算）。
    #[must_use]
    pub fn is_resize(self) -> bool {
        self != Self::Move
    }
}

/// 一次拉伸折算的结果：`p' = anchor + (p − anchor) · (sx, sy)`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    /// 横轴缩放倍率（≥ [`MIN_SCALE`]）。
    pub sx: f64,
    /// 纵轴缩放倍率（≥ [`MIN_SCALE`]）。
    pub sy: f64,
    /// 钉住不动的对边 / 对角锚点（世界坐标）。
    pub anchor: Point2D,
}

/// 8 个拉伸把手的中心点（四角：NW / NE / SE / SW；四边：N / E / S / W）。
#[must_use]
pub fn anchors(frame: Rect2D) -> [(Handle, Point2D); 8] {
    let (x0, y0) = (frame.x, frame.y);
    let (x1, y1) = (frame.x + frame.width, frame.y + frame.height);
    let (mx, my) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    [
        (Handle::Nw, Point2D { x: x0, y: y0 }),
        (Handle::N, Point2D { x: mx, y: y0 }),
        (Handle::Ne, Point2D { x: x1, y: y0 }),
        (Handle::E, Point2D { x: x1, y: my }),
        (Handle::Se, Point2D { x: x1, y: y1 }),
        (Handle::S, Point2D { x: mx, y: y1 }),
        (Handle::Sw, Point2D { x: x0, y: y1 }),
        (Handle::W, Point2D { x: x0, y: my }),
    ]
}

/// 指针是否在包围框内（含边界）。
#[must_use]
pub fn inside(frame: Rect2D, pointer: Point2D) -> bool {
    pointer.x >= frame.x
        && pointer.x <= frame.x + frame.width
        && pointer.y >= frame.y
        && pointer.y <= frame.y + frame.height
}

/// 拾取：先看 8 个把手（方形容差 `radius`），再看是不是在框内（`Handle::Move`）。
#[must_use]
pub fn pick(frame: Rect2D, pointer: Point2D, radius: f64) -> Option<Handle> {
    let r = radius.max(0.0);
    for (handle, anchor) in anchors(frame) {
        if (pointer.x - anchor.x).abs() <= r && (pointer.y - anchor.y).abs() <= r {
            return Some(handle);
        }
    }
    if inside(frame, pointer) {
        return Some(Handle::Move);
    }
    None
}

/// 把一次拖动折成缩放：`Move` 返回 `None`（由调用方按平移处理）；8 个拉伸把手绕对边 / 对角缩放。
#[must_use]
pub fn resize(handle: Handle, frame: Rect2D, press: Point2D, pointer: Point2D) -> Option<Resize> {
    let (x0, y0) = (frame.x, frame.y);
    let (x1, y1) = (frame.x + frame.width, frame.y + frame.height);
    // (sx, sy, 锚点 x, 锚点 y)：锚点在对边 / 对角上，缩放时它不动。
    let (sx, sy, ax, ay) = match handle {
        Handle::Nw => (ratio(pointer.x, x1, x0), ratio(pointer.y, y1, y0), x1, y1),
        Handle::N => (1.0, ratio(pointer.y, y1, y0), x0, y1),
        Handle::Ne => (ratio(pointer.x, x0, x1), ratio(pointer.y, y1, y0), x0, y1),
        Handle::E => (ratio(pointer.x, x0, x1), 1.0, x0, y0),
        Handle::Se => (ratio(pointer.x, x0, x1), ratio(pointer.y, y0, y1), x0, y0),
        Handle::S => (1.0, ratio(pointer.y, y0, y1), x0, y0),
        Handle::Sw => (ratio(pointer.x, x1, x0), ratio(pointer.y, y0, y1), x1, y0),
        Handle::W => (ratio(pointer.x, x1, x0), 1.0, x1, y0),
        Handle::Move => return None,
    };
    let _ = press;
    Some(Resize {
        sx,
        sy,
        anchor: Point2D { x: ax, y: ay },
    })
}

/// 单轴倍率：`(被拖的边坐标 − 锚点) / (起始边坐标 − 锚点)`；跨过锚点或压成零时钉在 [`MIN_SCALE`]。
fn ratio(drag: f64, anchor: f64, origin: f64) -> f64 {
    let span = origin - anchor;
    if span.abs() < 1e-4 {
        1.0
    } else {
        ((drag - anchor) / span).max(MIN_SCALE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Rect2D {
        Rect2D {
            x: 100.0,
            y: 50.0,
            width: 200.0,
            height: 100.0,
        }
    }

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn anchors_and_pick_cover_eight_handles_and_move() {
        let frame = frame();
        assert_eq!(anchors(frame).len(), 8);
        assert_eq!(pick(frame, point(100.0, 50.0), 6.0), Some(Handle::Nw));
        assert_eq!(pick(frame, point(300.0, 100.0), 6.0), Some(Handle::E));
        assert_eq!(pick(frame, point(200.0, 100.0), 6.0), Some(Handle::Move));
        assert_eq!(pick(frame, point(10.0, 10.0), 6.0), None);
        assert!(!Handle::Move.is_resize());
        assert!(Handle::Se.is_resize());
    }

    #[test]
    fn resize_dragging_se_scales_about_nw() {
        let frame = frame();
        let r = resize(
            Handle::Se,
            frame,
            point(300.0, 150.0),
            point(500.0, 250.0),
        )
        .expect("Se 是拉伸把手");
        assert!((r.sx - 2.0).abs() < 1e-9);
        assert!((r.sy - 2.0).abs() < 1e-9);
        assert_eq!(r.anchor, point(100.0, 50.0));
        let nw = resize(
            Handle::Nw,
            frame,
            point(100.0, 50.0),
            point(0.0, 0.0),
        )
        .expect("Nw 是拉伸把手");
        assert_eq!(nw.anchor, point(300.0, 150.0));
        assert!((nw.sx - 1.5).abs() < 1e-9);
        assert!(resize(Handle::Move, frame, point(0.0, 0.0), point(0.0, 0.0)).is_none());
    }
}