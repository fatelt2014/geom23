//! Canvas2D：二维画布视口。
//!
//! 这是设计方案里「Canvas2D / Viewport3D」的前一半：一块矩形，内容是 scene2d 的显示树
//! （以契约 [`LayerContent`](geom23_contracts::layer::LayerContent) 注入）。
//! 本模块只负责**坐标**：客户区的点 ↔ 画布局部坐标，以及叠放次序。

use geom23_contracts::base::{Point2D, Rect2D};

use crate::rect;
use crate::region::RegionSource;
use crate::view::{SceneView, ViewDesc, ViewKind};

/// 二维画布视口。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas2D {
    /// 区域来源。
    pub region: RegionSource,
    /// 叠放次序，大的在上。二维画布通常在 UI 覆盖层之下。
    pub z: i32,
    /// 是否裁剪到矩形。
    pub clip: bool,
}

impl Canvas2D {
    /// 默认裁剪、`z = 0`。
    pub fn new(region: RegionSource) -> Self {
        Self {
            region,
            z: 0,
            clip: true,
        }
    }

    /// 改叠放次序。
    pub const fn with_z(mut self, z: i32) -> Self {
        self.z = z;
        self
    }

    /// 改裁剪。
    pub const fn with_clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 客户区点 → 画布局部坐标；点在矩形外返回 `None`。
    pub fn to_local(rect_area: Rect2D, point: Point2D) -> Option<Point2D> {
        if !rect::contains(rect_area, point) {
            return None;
        }
        Some(rect::to_local(rect_area, point))
    }

    /// 画布局部坐标 → 客户区点。
    pub fn to_client(rect_area: Rect2D, local: Point2D) -> Point2D {
        rect::to_client(rect_area, local)
    }
}

impl SceneView for Canvas2D {
    fn kind(&self) -> ViewKind {
        ViewKind::Canvas2D
    }

    fn desc(&self) -> ViewDesc {
        ViewDesc::new(ViewKind::Canvas2D, self.region)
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

    #[test]
    fn desc_carries_kind_region_and_z() {
        let canvas = Canvas2D::new(RegionSource::fixed(area(0.0, 0.0, 10.0, 10.0)))
            .with_z(-2)
            .with_clip(false);
        assert_eq!(canvas.kind(), ViewKind::Canvas2D);
        let desc = canvas.desc();
        assert_eq!(desc.kind, ViewKind::Canvas2D);
        assert_eq!(desc.z, -2);
        assert!(!desc.clip);
        assert!(desc.interactive);
    }

    #[test]
    fn local_coordinates_are_offset_from_the_rect() {
        let r = area(100.0, 40.0, 300.0, 200.0);
        let local = Canvas2D::to_local(r, Point2D { x: 150.0, y: 60.0 }).expect("在矩形内");
        assert_eq!((local.x, local.y), (50.0, 20.0));
        let back = Canvas2D::to_client(r, local);
        assert_eq!((back.x, back.y), (150.0, 60.0));
        assert!(Canvas2D::to_local(r, Point2D { x: 99.0, y: 60.0 }).is_none());
    }
}
