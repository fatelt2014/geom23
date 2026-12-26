// 代码风格鸿蒙化
// USD 未涉及：视图适配只算二维仿射矩阵，不碰 USD 场景。
//! 视图适配：把内容外接盒等比放进画幅（四周留边距、短边方向居中）。
//!
//! 口径与 `geom23_math::affine2d` 一致：返回行向量口径的仿射矩阵
//! `p' = p · 缩放(k) · 平移(ox, oy)`（即 `p' = (p.x·k + ox, p.y·k + oy)`），
//! 乘法与矩阵类型用契约 `AffineTransform::multiply`，本模块只做「算 k 与居中偏移」这一步。

use geom23_contracts::base::{Extent2D, Rect2D};
use geom23_contracts::space::AffineTransform;
use geom23_math::affine2d::{scaling, translation};

/// 把 `bounds` 等比适配进 `viewport` 画幅（四周留 `padding` 像素，短边方向居中）。
///
/// - `padding` 取非负有限数（负数按 0，非有限按 0）；
/// - 外接盒宽高为 0 时按 `1e-6` 兜底（不除零）；
/// - 可用区域至少留 1 像素（`padding` 超过半幅时不至于出负缩放）。
#[must_use]
pub fn fit_view(bounds: &Rect2D, viewport: Extent2D, padding: f64) -> AffineTransform {
    let w = f64::from(viewport.width.max(1));
    let h = f64::from(viewport.height.max(1));
    let padding = if padding.is_finite() {
        padding.max(0.0)
    } else {
        0.0
    };
    let available_w = (w - 2.0 * padding).max(1.0);
    let available_h = (h - 2.0 * padding).max(1.0);
    let bw = bounds.width.max(1e-6);
    let bh = bounds.height.max(1e-6);
    let k = (available_w / bw).min(available_h / bh);
    let ox = (w - bw * k) * 0.5 - bounds.x * k;
    let oy = (h - bh * k) * 0.5 - bounds.y * k;
    scaling(k, k).multiply(&translation(ox, oy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;

    fn map(view: &AffineTransform, x: f64, y: f64) -> (f64, f64) {
        let mapped = view.apply(Point2D { x, y });
        (mapped.x, mapped.y)
    }

    #[test]
    fn content_is_centered_and_fits_within_padding() {
        let bounds = Rect2D {
            x: 100.0,
            y: 50.0,
            width: 200.0,
            height: 100.0,
        };
        let viewport = Extent2D {
            width: 640,
            height: 360,
        };
        let view = fit_view(&bounds, viewport, 24.0);
        // 可用区 592×312 → k = min(2.96, 3.12) = 2.96，内容占 592×296，竖直居中。
        let (x0, y0) = map(&view, bounds.x, bounds.y);
        let (x1, y1) = map(&view, bounds.x + bounds.width, bounds.y + bounds.height);
        assert!((x0 - 24.0).abs() < 1e-9, "x0 = {x0}");
        assert!((x1 - 616.0).abs() < 1e-9, "x1 = {x1}");
        assert!((y0 - 32.0).abs() < 1e-9, "y0 = {y0}");
        assert!((y1 - 328.0).abs() < 1e-9, "y1 = {y1}");
    }

    #[test]
    fn degenerate_padding_and_bounds_do_not_divide_by_zero() {
        let bounds = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        let viewport = Extent2D {
            width: 10,
            height: 10,
        };
        let view = fit_view(&bounds, viewport, 999.0);
        let rows = view.rows();
        assert!(rows[0][0].is_finite() && rows[0][0] > 0.0);
        let view = fit_view(&bounds, viewport, f64::NAN);
        assert!(view.rows()[0][0].is_finite());
    }
}