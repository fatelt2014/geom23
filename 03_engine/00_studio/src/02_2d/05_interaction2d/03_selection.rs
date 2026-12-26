// 代码风格鸿蒙化
// USD 未涉及：二维选中态（只认图形几何、2D 仿射与像素目标）。
//! 是什么：**二维选中态** [`Selection`]（迁自 V2 `02_engine/2d/handle/mod.rs`）——
//!   选中一张 [`Shape`] 后叠一层**蓝色包围框 + 8 个拉伸把手**；按指针「按下 → 拖动 → 松开」改图形几何：
//!   - `Handle::Move`：平移整张图形；
//!   - 8 个拉伸把手：被拖的边 / 角跟着指针走，对边 / 对角钉住逐轴缩放；
//!     （V3 [`Shape`] 是参数化几何：矩形 / 直线逐轴精确缩放；星 / 圆 / 多边形中心逐轴、半径按 `(sx+sy)/2` 等比折算。）
//!   - 蓝色包围框与把手按**屏幕像素**画（[`style::BOX_WIDTH`] / [`style::GRIP_SIDE`]），缩到 10% 也点得到；
//!     图形本身按舞台帧号动画求值，包围框取动画外接盒。
//!
//! 参数和返回：`Selection::new(shape)`；`bounds() -> Option<Rect2D>`；`handle_at(p) -> Option<Handle>`；
//!   `press(p) -> Option<Handle>`；`drag(p) -> bool`；`release()`；`shape() -> &Shape`；`draw(target, view)`。
//!
//! 用在：`06_studio` 二维运行时（点选 / 拖动 / 叠加层）与 `10_graphic_2d` 案例。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;
use geom23_image::buffer::ImageBuffer;

use crate::shape::{Geometry, Shape};
use crate::style::Vec2;

use super::handle::{self, Handle, Resize};
use super::hit;
use super::style;

/// 一次按下的快照：拖动全程都从它算，不累积（来回拖不会漂）。
#[derive(Clone, Debug)]
struct Grab {
    handle: Handle,
    press: Vec2,
    origin: Shape,
    frame: Rect2D,
    /// 指针越过拖动阈值之前不动图形（单纯点击不会把图形挪偏）。
    engaged: bool,
}

/// 选中态：持一张选中的图形；按指针「按下 → 拖动 → 松开」改它，`draw` 叠蓝色包围框与把手。
#[derive(Clone, Debug)]
pub struct Selection {
    shape: Shape,
    grab: Option<Grab>,
    /// 最近一次重绘用的舞台帧号（包围框按这一时刻的动画几何外扩）。
    frame: f64,
    /// 一个屏幕像素等于多少世界单位（`1 / 视图缩放`；拾取容差 / 拖动阈值按像素口径折算）。
    world_per_px: f64,
}

impl Selection {
    /// 选中一张图形（按下前，包围框就显示出来）。
    #[must_use]
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            grab: None,
            frame: 0.0,
            world_per_px: 1.0,
        }
    }

    /// 选中的图形（未叠加动画的基准几何）。
    #[must_use]
    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// 交出选中的图形（结束选中态）。
    #[must_use]
    pub fn into_shape(self) -> Shape {
        self.shape
    }

    /// 同步舞台帧号：包围框按这一时刻的动画几何求值。
    pub fn set_frame(&mut self, frame: f64) {
        self.frame = frame;
    }

    /// 当前舞台帧号。
    #[must_use]
    pub fn frame(&self) -> f64 {
        self.frame
    }

    /// 同步「一像素 = 多少世界单位」（`1 / 当前视图缩放`）。
    pub fn set_world_per_pixel(&mut self, world_per_px: f64) {
        if world_per_px.is_finite() && world_per_px > 0.0 {
            self.world_per_px = world_per_px;
        }
    }

    /// 当前像素 → 世界换算比。
    #[must_use]
    pub fn world_per_pixel(&self) -> f64 {
        self.world_per_px
    }

    /// 把选中态切到同一图形的更新版本（帧 / 像素折算不变；多选成组拖动回写用）。
    pub fn adopt(&mut self, shape: Shape) {
        self.shape = shape;
    }

    /// 图形的最外包围框（世界坐标，按当前帧的动画几何外扩）。
    #[must_use]
    pub fn bounds(&self) -> Option<Rect2D> {
        hit::shape_bounds(&self.shape, self.frame)
    }

    /// 这一刻正按着哪个把手（没在拖时是 `None`）。
    #[must_use]
    pub fn active(&self) -> Option<Handle> {
        self.grab.as_ref().map(|g| g.handle)
    }

    /// 指针压在哪：先比 8 个拉伸把手（像素容差折算世界单位），再判框内（`Move`）。
    #[must_use]
    pub fn handle_at(&self, pointer: Vec2) -> Option<Handle> {
        let frame = self.bounds()?;
        handle::pick(
            frame,
            pointer.to_point(),
            style::PICK_RADIUS * self.world_per_px,
        )
    }

    /// 按下：命中把手或框内就抓住它并拍一张起始快照；落在框外返回 `None`。
    pub fn press(&mut self, pointer: Vec2) -> Option<Handle> {
        let frame = self.bounds()?;
        let handle = handle::pick(
            frame,
            pointer.to_point(),
            style::PICK_RADIUS * self.world_per_px,
        )?;
        self.begin_grab(handle, pointer, frame);
        Some(handle)
    }

    /// 只按「移动」开始拖（刚点选中的图形一律先移动；8 个拉伸把手要下一次按才生效）。
    pub fn press_move(&mut self, pointer: Vec2) -> bool {
        let Some(frame) = self.bounds() else {
            return false;
        };
        if !handle::inside(frame, pointer.to_point()) {
            return false;
        }
        self.begin_grab(Handle::Move, pointer, frame);
        true
    }

    /// 拍下按下快照：起始基准几何、世界框、尚未越过拖动阈值。
    fn begin_grab(&mut self, handle: Handle, pointer: Vec2, frame: Rect2D) {
        self.grab = Some(Grab {
            handle,
            press: pointer,
            origin: self.shape.clone(),
            frame,
            engaged: false,
        });
    }

    /// 拖动到 `pointer`（世界坐标）：按按中的把手把起始快照折成新几何，重新写回 `self.shape`。
    /// 返回本次是否真的改了图形（没在拖、或还没越过拖动阈值时为 `false`）。
    pub fn drag(&mut self, pointer: Vec2) -> bool {
        if let Some(grab) = self.grab.as_mut() {
            if !grab.engaged {
                let limit = style::DRAG_THRESHOLD * self.world_per_px;
                if pointer.distance(grab.press) < limit {
                    return false;
                }
                grab.engaged = true;
            }
        }
        let Some(grab) = self.grab.as_ref() else {
            return false;
        };
        if grab.handle == Handle::Move {
            let dx = pointer.x - grab.press.x;
            let dy = pointer.y - grab.press.y;
            self.shape.geometry = translate_geometry(&grab.origin.geometry, dx, dy);
            return true;
        }
        let Some(resize) = handle::resize(
            grab.handle,
            grab.frame,
            grab.press.to_point(),
            pointer.to_point(),
        ) else {
            return false;
        };
        // 拉伸折进图形自带通用仿射（先已有变换、再绕锚点逐轴缩放）：
        // 星 / 圆 / 多边形也能非等比精确拉伸（参数化几何不改半径）。
        let scale_about =
            geom23_scene2d::transform::scale_about(resize.anchor, resize.sx, resize.sy);
        let base = self.shape.transform.unwrap_or(AffineTransform::IDENTITY);
        self.shape.transform = Some(geom23_scene2d::transform::multiply(&base, &scale_about));
        true
    }

    /// 松开：结束这次拖动（没在拖时无操作）。
    pub fn release(&mut self) {
        self.grab = None;
    }

    /// 把蓝色包围框与 8 个把手叠到像素目标上（图形本体请先落笔）。
    ///
    /// `view` 是当前视图（设计稿世界坐标 → 输出像素，取 `Backdrop::view()`）；框线与把手按屏幕像素画。
    pub fn draw(&self, target: &mut ImageBuffer, view: &AffineTransform) {
        let Some(frame) = self.bounds() else {
            return;
        };
        draw_bounds(target, frame, view);
    }
}

/// 把世界矩形 `frame` 经视图投成屏幕像素框，画蓝框 + 8 个把手方块（多选 / 框选复用）。
///
/// 叠加树与屏幕折算唯一真值是 `geom23_editor::overlay::OverlayTree`；
/// 本函数只把 SDK 给出的矩形逐项落像素。
pub fn draw_bounds(target: &mut ImageBuffer, frame: Rect2D, view: &AffineTransform) {
    let mut tree = geom23_editor::overlay::OverlayTree::new();
    tree.set_selection(Some(frame));
    draw_overlay(target, &tree, view);
}

/// 把一组世界坐标参考线（含显隐）叠到像素目标上；绘制口径同 `geom23_editor::overlay`。
pub fn draw_guides(
    target: &mut ImageBuffer,
    guides: &[geom23_editor::overlay::Guide],
    view: &AffineTransform,
) {
    let mut tree = geom23_editor::overlay::OverlayTree::new();
    tree.set_guides(guides.iter().copied());
    draw_overlay(target, &tree, view);
}

/// 按 SDK 叠加树给出的有序矩形落像素（参考线在前、包围框在后、把手最上）。
pub fn draw_overlay(
    target: &mut ImageBuffer,
    tree: &geom23_editor::overlay::OverlayTree,
    view: &AffineTransform,
) {
    let viewport = Rect2D {
        x: 0.0,
        y: 0.0,
        width: target.width() as f64,
        height: target.height() as f64,
    };
    let style = geom23_editor::overlay::OverlayStyle::default();
    for item in tree.build(view, viewport, &style) {
        let color = crate::style::Paint::from_hex(item.color).color();
        let x0 = item.rect.x;
        let y0 = item.rect.y;
        geom23_image::blend::fill_rect_px(
            target,
            x0,
            y0,
            x0 + item.rect.width,
            y0 + item.rect.height,
            [color.r, color.g, color.b],
            1.0,
        );
    }
}

/// 平移几何（世界坐标增量）。
#[must_use]
pub fn translate_geometry(geometry: &Geometry, dx: f64, dy: f64) -> Geometry {
    let shift = |point: Vec2| Vec2::new(point.x + dx, point.y + dy);
    match *geometry {
        Geometry::Star { center, radius } => Geometry::Star {
            center: shift(center),
            radius,
        },
        Geometry::Rect {
            x,
            y,
            width,
            height,
            corner_radius,
        } => Geometry::Rect {
            x: x + dx,
            y: y + dy,
            width,
            height,
            corner_radius,
        },
        Geometry::Circle { center, radius } => Geometry::Circle {
            center: shift(center),
            radius,
        },
        Geometry::Polygon {
            center,
            radius,
            sides,
            corner_radius,
        } => Geometry::Polygon {
            center: shift(center),
            radius,
            sides,
            corner_radius,
        },
        Geometry::Line { from, to } => Geometry::Line {
            from: shift(from),
            to: shift(to),
        },
    }
}

/// 缩放置换几何：`p' = anchor + (p − anchor) · (sx, sy)`。
///
/// 矩形 / 直线逐轴精确；星 / 圆 / 多边形中心逐轴、半径按 `(sx + sy) / 2` 等比折算
/// （V3 几何是参数化的，不展开成通用路径）。
#[must_use]
pub fn resize_geometry(geometry: &Geometry, resize: Resize) -> Geometry {
    let anchor = resize.anchor;
    let (sx, sy) = (resize.sx, resize.sy);
    let map = |point: Vec2| {
        Vec2::new(
            anchor.x + (point.x - anchor.x) * sx,
            anchor.y + (point.y - anchor.y) * sy,
        )
    };
    let radius_scale = ((sx + sy) * 0.5).max(handle::MIN_SCALE);
    match *geometry {
        Geometry::Star { center, radius } => Geometry::Star {
            center: map(center),
            radius: radius * radius_scale,
        },
        Geometry::Rect {
            x,
            y,
            width,
            height,
            corner_radius,
        } => {
            let mapped = map(Vec2::new(x, y));
            Geometry::Rect {
                x: mapped.x,
                y: mapped.y,
                width: width * sx,
                height: height * sy,
                corner_radius: corner_radius * radius_scale,
            }
        }
        Geometry::Circle { center, radius } => Geometry::Circle {
            center: map(center),
            radius: radius * radius_scale,
        },
        Geometry::Polygon {
            center,
            radius,
            sides,
            corner_radius,
        } => Geometry::Polygon {
            center: map(center),
            radius: radius * radius_scale,
            sides,
            corner_radius: corner_radius * radius_scale,
        },
        Geometry::Line { from, to } => Geometry::Line {
            from: map(from),
            to: map(to),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Shapes;
    use crate::style::{Paint, Stroke};

    fn rect_shape() -> Shape {
        Shapes.rect(
            100.0,
            100.0,
            200.0,
            100.0,
            0.0,
            Stroke::new(4.0),
            Paint::from_hex(0xFF_D2_4A),
        )
    }

    #[test]
    fn press_move_drag_translates_geometry() {
        let mut selection = Selection::new(rect_shape());
        let bounds = selection.bounds().expect("有包围框");
        let inside = Vec2::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        );
        assert_eq!(selection.handle_at(inside), Some(Handle::Move));
        assert!(selection.press_move(inside));
        assert_eq!(selection.active(), Some(Handle::Move));
        // 未越过拖动阈值不动
        assert!(!selection.drag(Vec2::new(inside.x + 1.0, inside.y)));
        assert!(selection.drag(Vec2::new(inside.x + 30.0, inside.y + 20.0)));
        match selection.shape().geometry {
            Geometry::Rect { x, y, .. } => {
                assert!((x - 130.0).abs() < 1e-9, "x = {x}");
                assert!((y - 120.0).abs() < 1e-9, "y = {y}");
            }
            other => panic!("应仍是矩形：{other:?}"),
        }
        selection.release();
        assert!(selection.active().is_none());
    }

    #[test]
    fn draw_stamps_blue_box_and_grips_into_pixels() {
        let selection = Selection::new(rect_shape());
        let desc = geom23_image::buffer::ImageDesc::new(
            geom23_contracts::base::Extent2D {
                width: 600,
                height: 420,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        );
        let mut image = ImageBuffer::new(desc);
        selection.draw(&mut image, &AffineTransform::IDENTITY);
        let frame = selection.bounds().expect("有包围框");
        let (x, y) = (frame.x.max(0.0) as u32 + 4, frame.y.max(0.0) as u32 + 4);
        let pixel = image.pixel(x, y).expect("框角有像素");
        assert!(pixel[2] > pixel[0] + 0.3, "框角应是蓝色叠加：{pixel:?}");
        let far = image.pixel(599, 419).expect("远角像素");
        assert_eq!(&far[..3], &[0.0, 0.0, 0.0], "框外不动");
    }

    #[test]
    fn draw_guides_uses_editor_overlay_tree_to_stamp_pixels() {
        let desc = geom23_image::buffer::ImageDesc::new(
            geom23_contracts::base::Extent2D {
                width: 200,
                height: 120,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        );
        let mut image = ImageBuffer::new(desc);
        draw_guides(
            &mut image,
            &[geom23_editor::overlay::Guide::vertical(60.0)],
            &AffineTransform::IDENTITY,
        );
        let pixel = image.pixel(60, 60).expect("参考线像素");
        assert!(pixel[2] > pixel[0] + 0.3, "参考线应叠成青色：{pixel:?}");
        let far = image.pixel(190, 110).expect("参考线外像素");
        assert_eq!(&far[..3], &[0.0, 0.0, 0.0], "参考线外不动");
    }

    #[test]
    fn resize_handle_scales_about_opposite_corner() {
        let mut selection = Selection::new(rect_shape());
        let frame = selection.bounds().expect("有包围框");
        // 包围框外扩了描边 + 框线，右下角把手在世界框 (x+w, y+h)。
        let se = Vec2::new(frame.x + frame.width, frame.y + frame.height);
        assert_eq!(selection.handle_at(se), Some(Handle::Se));
        assert_eq!(selection.press(se), Some(Handle::Se));
        assert!(selection.drag(Vec2::new(se.x + 50.0, se.y + 30.0)));
        let resized = selection.bounds().expect("有包围框");
        assert!(resized.width > frame.width + 30.0);
        assert!(resized.height > frame.height + 15.0);
    }
}
