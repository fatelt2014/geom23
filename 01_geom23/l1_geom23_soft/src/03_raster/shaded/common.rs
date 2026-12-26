//! `vertex_shaded` 与 `pixel_shaded` 共用的针孔投影 / 屏幕边函数（公式只写这一处）。
//!
//! 近平面策略不同：逐顶点链对跨近平面三角形整块跳过，逐像素链做 Sutherland-Hodgman 裁剪，
//! 故 `clip_near` 只保留在 `pixel_shaded`；视图变换、屏幕映射与二维边函数共用本模块。

use geom23_contracts::base::{Point3D, Vector3};
use geom23_math::mat::dot;

use crate::path::PinholeCamera;

/// 世界点 → 相机视空间 `(x=right, y=up, z=forward)`。
pub(super) fn view_space(point: Point3D, camera: &PinholeCamera) -> [f64; 3] {
    let relative = Vector3 {
        x: point.x - camera.origin.x,
        y: point.y - camera.origin.y,
        z: point.z - camera.origin.z,
    };
    [
        dot(relative, camera.right),
        dot(relative, camera.up),
        dot(relative, camera.forward),
    ]
}

/// 视空间点 → 屏幕像素坐标（原点左上、Y 向下）；调用方保证 `view[2] > 0`。
pub(super) fn screen_from_view(
    view: [f64; 3],
    width: f64,
    height: f64,
    tan_half: f64,
    aspect: f64,
) -> (f64, f64) {
    let z = view[2];
    let ndc_x = view[0] / (z * tan_half);
    let ndc_y = view[1] / (z * tan_half / aspect);
    ((ndc_x * 0.5 + 0.5) * width, (0.5 - ndc_y * 0.5) * height)
}

/// 屏幕有向面积的两倍；屏幕系 Y 向下（CCW 正面为负）。
pub(super) fn edge2(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
