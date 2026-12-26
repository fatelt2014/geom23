//! Viewport3D：三维视口。
//!
//! 设计方案里「Canvas2D / Viewport3D」的后一半：一块矩形，内容是 scene3d 的视图
//! （挂在契约 `layer` 树上，以 [`LayerContent`](geom23_contracts::layer::LayerContent) 注入）。
//!
//! 本模块管两件与坐标有关的事：
//! 1. 客户区坐标 → **0..1 的视口 uv**（左上原点、Y 向下，与契约 `00_doc/00_契约.md`
//!    §5 `input` 的坐标口径一致）；
//! 2. uv + 契约 `camera::CameraParams` → **视图空间射线**（视点在原点、朝 −Z，
//!    与契约 `space` 的右手系、前向 −Z 一致）。
//!
//! 射线只在视图空间：相机位姿归 `geom23_scene3d`，由它把射线搬到世界空间再问场景。
//! 本层不持有相机，只借一份投影参数。

use geom23_contracts::base::{Point2D, Point3D, Ray3D, Rect2D, Vector3};
use geom23_contracts::camera::{CameraParams, Projection};
use geom23_math::mat::normalize;

use crate::rect;
use crate::region::RegionSource;
use crate::view::{SceneView, ViewDesc, ViewKind};

/// 三维视口。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport3D {
    /// 区域来源。
    pub region: RegionSource,
    /// 叠放次序，大的在上。三维视口通常在 UI 覆盖层之下、工具层之上。
    pub z: i32,
    /// 相机标识，由 scene3d 分配与解释。
    pub camera: u64,
    /// 是否裁剪到矩形。
    pub clip: bool,
}

impl Viewport3D {
    /// 默认 `z = 0`、裁剪、相机号 0。
    pub fn new(region: RegionSource) -> Self {
        Self {
            region,
            z: 0,
            camera: 0,
            clip: true,
        }
    }

    /// 改叠放次序。
    pub const fn with_z(mut self, z: i32) -> Self {
        self.z = z;
        self
    }

    /// 指定相机。
    pub const fn with_camera(mut self, camera: u64) -> Self {
        self.camera = camera;
        self
    }

    /// 改裁剪。
    pub const fn with_clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 客户区点 → 视口 uv（0..1）；点在矩形外返回 `None`。
    pub fn uv(rect_area: Rect2D, point: Point2D) -> Option<Point2D> {
        if !rect::contains(rect_area, point) {
            return None;
        }
        rect::normalized(rect_area, point)
    }

    /// 视口 uv → 客户区点。
    pub fn to_client(rect_area: Rect2D, uv: Point2D) -> Point2D {
        Point2D {
            x: rect_area.x + uv.x * rect_area.width,
            y: rect_area.y + uv.y * rect_area.height,
        }
    }

    /// 视口 uv → 视图空间射线；参数非法（视场角越界、矩形为空）返回 `None`。
    ///
    /// 透视：视点在原点，方向 `(nx, ny, -1)` 归一化，
    /// `nx = (2u-1) * tan(fov/2) * aspect`、`ny = (1-2v) * tan(fov/2)`
    /// （uv 的 Y 向下、视图的 Y 向上，故取反）。
    /// 正交：方向恒 `(0, 0, -1)`，视点落在近裁剪面的对应位置。
    pub fn ray(rect_area: Rect2D, point: Point2D, camera: &CameraParams) -> Option<Ray3D> {
        let uv = Self::uv(rect_area, point)?;
        if rect::is_empty(rect_area) {
            return None;
        }
        let fov = camera.horizontal_fov_deg;
        if !(fov > 0.0 && fov < 180.0) {
            return None;
        }
        let aspect = rect_area.width / rect_area.height;
        let half = (fov.to_radians() / 2.0).tan();
        let nx = (uv.x * 2.0 - 1.0) * half * aspect;
        let ny = (1.0 - uv.y * 2.0) * half;

        match camera.projection {
            Projection::Perspective => Some(Ray3D {
                origin: Point3D::default(),
                direction: normalize(Vector3 {
                    x: nx,
                    y: ny,
                    z: -1.0,
                })?,
            }),
            Projection::Orthographic => Some(Ray3D {
                origin: Point3D {
                    x: nx,
                    y: ny,
                    z: camera.clipping_range.0,
                },
                direction: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
            }),
        }
    }
}

impl SceneView for Viewport3D {
    fn kind(&self) -> ViewKind {
        ViewKind::Viewport3D
    }

    fn desc(&self) -> ViewDesc {
        ViewDesc::new(ViewKind::Viewport3D, self.region)
            .with_z(self.z)
            .with_clip(self.clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn camera(projection: Projection, fov: f64) -> CameraParams {
        CameraParams {
            projection,
            horizontal_fov_deg: fov,
            clipping_range: (0.1, 1000.0),
            focus_distance: 10.0,
            f_stop: 0.0,
        }
    }

    #[test]
    fn desc_carries_kind_and_camera_is_only_a_label() {
        let viewport = Viewport3D::new(RegionSource::PARENT)
            .with_z(1)
            .with_camera(42)
            .with_clip(false);
        assert_eq!(viewport.kind(), ViewKind::Viewport3D);
        assert_eq!(viewport.camera, 42);
        let desc = viewport.desc();
        assert_eq!(desc.kind, ViewKind::Viewport3D);
        assert_eq!(desc.z, 1);
        assert!(!desc.clip);
        assert_eq!(desc.region, RegionSource::PARENT);
    }

    #[test]
    fn uv_is_zero_to_one_with_y_down() {
        let r = area(40.0, 20.0, 400.0, 200.0);
        let top_left = Viewport3D::uv(r, Point2D { x: 40.0, y: 20.0 }).expect("在矩形内");
        assert_eq!((top_left.x, top_left.y), (0.0, 0.0));
        let center = Viewport3D::uv(r, Point2D { x: 240.0, y: 120.0 }).expect("在矩形内");
        assert_eq!((center.x, center.y), (0.5, 0.5));
        let bottom_right = Viewport3D::uv(r, Point2D { x: 439.0, y: 219.0 }).expect("在矩形内");
        assert!(bottom_right.x > 0.99 && bottom_right.y > 0.99);
        assert!(Viewport3D::uv(r, Point2D { x: 0.0, y: 0.0 }).is_none());
    }

    #[test]
    fn uv_round_trips_back_to_client() {
        let r = area(0.0, 0.0, 800.0, 600.0);
        let uv = Point2D { x: 0.25, y: 0.75 };
        let client = Viewport3D::to_client(r, uv);
        assert_eq!((client.x, client.y), (200.0, 450.0));
        assert_eq!(Viewport3D::uv(r, client), Some(uv));
    }

    #[test]
    fn perspective_ray_center_points_straight_ahead() {
        let r = area(0.0, 0.0, 800.0, 400.0);
        let params = camera(Projection::Perspective, 60.0);
        let ray = Viewport3D::ray(r, Point2D { x: 400.0, y: 200.0 }, &params).expect("参数合法");
        assert_eq!(ray.origin, Point3D::default());
        assert!(ray.direction.x.abs() < 1e-12);
        assert!(ray.direction.y.abs() < 1e-12);
        assert!((ray.direction.z + 1.0).abs() < 1e-12, "前向 -Z");
        let length =
            (ray.direction.x.powi(2) + ray.direction.y.powi(2) + ray.direction.z.powi(2)).sqrt();
        assert!((length - 1.0).abs() < 1e-12, "方向已归一");
    }

    #[test]
    fn perspective_ray_follows_uv_and_aspect() {
        let r = area(0.0, 0.0, 800.0, 400.0);
        let params = camera(Projection::Perspective, 90.0);
        let right = Viewport3D::ray(r, Point2D { x: 799.9, y: 200.0 }, &params).expect("合法");
        let scale = -right.direction.z;
        assert!(
            (right.direction.x / scale - 2.0).abs() < 1e-2,
            "右边界的 nx≈2"
        );
        assert!(right.direction.x > 0.0);
        let top = Viewport3D::ray(r, Point2D { x: 400.0, y: 0.0 }, &params).expect("合法");
        let scale = -top.direction.z;
        assert!((top.direction.y / scale - 1.0).abs() < 1e-9);
        assert!(top.direction.y > 0.0, "uv 的 Y 向下，视图 Y 向上");
    }

    #[test]
    fn orthographic_ray_is_parallel_and_offsets_origin() {
        let r = area(0.0, 0.0, 400.0, 400.0);
        let params = camera(Projection::Orthographic, 90.0);
        let left = Viewport3D::ray(r, Point2D { x: 0.0, y: 200.0 }, &params).expect("合法");
        assert_eq!(
            left.direction,
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0
            }
        );
        assert!(left.origin.x < 0.0, "左边界视点在原点左边");
        assert_eq!(left.origin.z, 0.1, "落在近裁剪面");
    }

    #[test]
    fn ray_rejects_bad_input() {
        let r = area(0.0, 0.0, 100.0, 100.0);
        let point = Point2D { x: 50.0, y: 50.0 };
        assert!(Viewport3D::ray(r, point, &camera(Projection::Perspective, 0.0)).is_none());
        assert!(Viewport3D::ray(r, point, &camera(Projection::Perspective, 180.0)).is_none());
        assert!(Viewport3D::ray(
            r,
            Point2D { x: -1.0, y: 50.0 },
            &camera(Projection::Perspective, 60.0)
        )
        .is_none());
        let empty = area(0.0, 0.0, 0.0, 0.0);
        assert!(Viewport3D::ray(
            empty,
            Point2D { x: 0.0, y: 0.0 },
            &camera(Projection::Perspective, 60.0)
        )
        .is_none());
    }
}
