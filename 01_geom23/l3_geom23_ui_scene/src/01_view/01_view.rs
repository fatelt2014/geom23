//! 视图：种类、描述、落位与它挂的那层。
//!
//! 一个视图 = 「哪一类（Canvas2D / Viewport3D）＋ 占哪块矩形 ＋ 内容挂在哪层」。
//! 内容本身不在这里：它是契约 `layer` 树上的一个叶（`Box<dyn LayerContent>`），
//! 视图只记下那一层的节点号。这样「合成树唯一」——
//! 视图、文档图层、工具覆盖层共用一棵树，先后次序由一个地方说清。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::camera::CameraParams;
use geom23_contracts::input_capture::OwnerId;

use crate::rect;
use crate::region::RegionSource;

/// 视图号：由 [`Views`](crate::registry::Views) 单调分配、**不复用**。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewId(pub u64);

impl ViewId {
    /// 取原始值（写日志、做映射用）。
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// 视图种类：设计方案里的 Canvas2D 与 Viewport3D。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    /// 二维画布：内容是 scene2d 的显示树。
    Canvas2D,
    /// 三维视口：内容是 scene3d 的视图。
    Viewport3D,
}

impl ViewKind {
    /// 标签，用于日志与 `LayerContent::tag` 对齐。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Canvas2D => "canvas2d",
            Self::Viewport3D => "viewport3d",
        }
    }

    /// 是否三维（拾取要射线、命中深度是沿射线距离）。
    pub const fn is_3d(self) -> bool {
        matches!(self, Self::Viewport3D)
    }
}

/// 视图描述：不含内容，可在挂载前先算好。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDesc {
    /// 种类。
    pub kind: ViewKind,
    /// 区域来源。
    pub region: RegionSource,
    /// 叠放次序，**大的在上**（与 z 序一致）。
    pub z: i32,
    /// 是否按矩形裁剪内容。
    pub clip: bool,
    /// 是否参与指针命中的视图选择（纯展示的预览可置 false）。
    pub interactive: bool,
}

impl ViewDesc {
    /// 默认：`z = 0`、裁剪、可交互。
    pub fn new(kind: ViewKind, region: RegionSource) -> Self {
        Self {
            kind,
            region,
            z: 0,
            clip: true,
            interactive: true,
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

    /// 改是否可交互。
    pub const fn with_interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// 按当帧的客户区与父区域算出矩形。
    pub fn region_rect(&self, viewport: Rect2D, parent: Rect2D) -> Rect2D {
        self.region.resolve(viewport, parent)
    }
}

/// 「这个视图长什么样」的统一接口：两个视图种类都实现它，
/// 上层只按 [`SceneView`] 装配，不关心具体类是哪一个。
pub trait SceneView {
    /// 种类。
    fn kind(&self) -> ViewKind;
    /// 描述（区域、z、裁剪、可交互）。
    fn desc(&self) -> ViewDesc;
}

/// 指针位置在一个视图里的采样结果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    /// 2D：已折成视图局部坐标的点，可直接送 `LayerContent::hit`。
    Point(Point2D),
    /// 3D：已折成 0..1 的视口 uv（左上原点、Y 向下），射线由
    /// [`Viewport3D::ray`](crate::viewport3d::Viewport3D::ray) 按相机参数给出。
    Uv(Point2D),
}

/// 视图节点：描述 + 当帧矩形 + 图层次序 + 内容所在层号。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewNode {
    /// 视图号。
    pub id: ViewId,
    /// 描述。
    pub desc: ViewDesc,
    /// 当帧矩形，由 [`ViewNode::layout`] 填；布局前为零矩形。
    pub rect: Rect2D,
    /// 输入归属编号（契约 `input_capture::OwnerId`），仲裁器按它判「谁拿事件」。
    pub owner: OwnerId,
    /// 内容挂在图层树上的节点号。
    pub layer: u64,
    /// 3D 投影参数快照；2D 为 `None`。真正的相机归 scene3d，
    /// 这里只存拾取要用的那份参数（见 `工作进度.md` 第 1 条缺口）。
    pub camera: Option<CameraParams>,
}

impl ViewNode {
    /// 按区域来源算出当帧矩形。
    pub fn layout(&mut self, viewport: Rect2D, parent: Rect2D) -> Rect2D {
        self.rect = self.desc.region_rect(viewport, parent);
        self.rect
    }

    /// 矩形是否包含该客户区点（空矩形不含）。
    pub fn contains(&self, point: Point2D) -> bool {
        rect::contains(self.rect, point)
    }

    /// 把客户区点折成视图自己坐标系里的位置；矩形为空或点越界返回 `None`。
    ///
    /// 2D 给局部坐标，3D 给 0..1 的 uv —— 两者都只是「落在视口的哪儿」，
    /// 真正的内容命中仍由 `LayerContent::hit` 判。
    pub fn sample(&self, point: Point2D) -> Option<Sample> {
        if !self.contains(point) {
            return None;
        }
        Some(match self.desc.kind {
            ViewKind::Canvas2D => Sample::Point(rect::to_local(self.rect, point)),
            ViewKind::Viewport3D => {
                Sample::Uv(rect::normalized(self.rect, point).unwrap_or_default())
            }
        })
    }

    /// 图层裁剪矩形（内容自己的局部坐标，原点在左上）。
    ///
    /// 视图不做变换，所以「客户区矩形」与「内容局部矩形」只差一个平移：
    /// 裁剪写成本地矩形后，图层命中与内容命中共用同一套坐标。
    pub fn local_clip(&self) -> Option<Rect2D> {
        self.desc
            .clip
            .then(|| rect::local_area(self.rect))
            .filter(|clip| !rect::is_empty(*clip))
    }

    /// 宽高比（3D 视锥用）；矩形为空返回 `None`。
    pub fn aspect(&self) -> Option<f64> {
        if rect::is_empty(self.rect) {
            return None;
        }
        Some(self.rect.width / self.rect.height)
    }

    /// 记下 3D 拾取要用的投影参数。
    pub fn set_camera(&mut self, camera: Option<CameraParams>) {
        self.camera = camera;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::camera::Projection;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn node(kind: ViewKind, region: RegionSource) -> ViewNode {
        ViewNode {
            id: ViewId(0),
            desc: ViewDesc::new(kind, region),
            rect: Rect2D::default(),
            owner: OwnerId(1),
            layer: 0,
            camera: None,
        }
    }

    #[test]
    fn desc_builder_keeps_defaults_and_overrides() {
        let desc = ViewDesc::new(ViewKind::Viewport3D, RegionSource::VIEWPORT);
        assert_eq!((desc.z, desc.clip, desc.interactive), (0, true, true));
        let desc = desc.with_z(7).with_clip(false).with_interactive(false);
        assert_eq!((desc.z, desc.clip, desc.interactive), (7, false, false));
        assert_eq!(ViewKind::Viewport3D.tag(), "viewport3d");
        assert!(ViewKind::Viewport3D.is_3d());
        assert!(!ViewKind::Canvas2D.is_3d());
    }

    #[test]
    fn layout_resolves_region_into_rect() {
        let viewport = area(0.0, 0.0, 800.0, 600.0);
        let parent = area(20.0, 30.0, 400.0, 300.0);

        let mut view = node(ViewKind::Canvas2D, RegionSource::VIEWPORT);
        assert_eq!(view.layout(viewport, parent), viewport);

        let mut view = node(ViewKind::Canvas2D, RegionSource::PARENT);
        assert_eq!(view.layout(viewport, parent), parent);

        let fixed = area(4.0, 4.0, 300.0, 200.0);
        let mut view = node(ViewKind::Viewport3D, RegionSource::fixed(fixed));
        assert_eq!(view.layout(viewport, parent), fixed);
    }

    #[test]
    fn sample_folds_point_by_kind() {
        let viewport = area(0.0, 0.0, 800.0, 600.0);
        let mut view = node(ViewKind::Canvas2D, RegionSource::Viewport);
        view.layout(viewport, viewport);
        assert_eq!(
            view.sample(Point2D { x: 100.0, y: 50.0 }),
            Some(Sample::Point(Point2D { x: 100.0, y: 50.0 }))
        );
        assert_eq!(view.sample(Point2D { x: -1.0, y: 50.0 }), None);

        let mut view = node(ViewKind::Viewport3D, RegionSource::Viewport);
        view.layout(viewport, viewport);
        let uv = view
            .sample(Point2D { x: 400.0, y: 300.0 })
            .expect("在矩形内");
        assert_eq!(uv, Sample::Uv(Point2D { x: 0.5, y: 0.5 }));
    }

    #[test]
    fn local_clip_is_the_content_space_rect() {
        let viewport = area(30.0, 40.0, 200.0, 100.0);
        let mut view = node(ViewKind::Canvas2D, RegionSource::fixed(viewport));
        view.layout(viewport, viewport);
        assert_eq!(view.local_clip(), Some(area(0.0, 0.0, 200.0, 100.0)));
        // 关掉裁剪就没有裁剪矩形
        view.desc = view.desc.with_clip(false);
        assert_eq!(view.local_clip(), None);
        // 空矩形也不产生裁剪
        view.desc = view.desc.with_clip(true);
        view.rect = area(0.0, 0.0, 0.0, 10.0);
        assert_eq!(view.local_clip(), None);
    }

    #[test]
    fn aspect_and_camera_snapshot() {
        let viewport = area(0.0, 0.0, 800.0, 400.0);
        let mut view = node(ViewKind::Viewport3D, RegionSource::Viewport);
        view.layout(viewport, viewport);
        assert_eq!(view.aspect(), Some(2.0));
        assert!(view.camera.is_none());

        let camera = CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 60.0,
            clipping_range: (0.1, 1000.0),
            focus_distance: 10.0,
            f_stop: 0.0,
        };
        view.set_camera(Some(camera));
        assert_eq!(view.camera, Some(camera));
        view.rect = area(0.0, 0.0, 0.0, 0.0);
        assert_eq!(view.aspect(), None);
    }
}
