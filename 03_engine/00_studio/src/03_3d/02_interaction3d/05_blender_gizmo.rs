// 代码风格鸿蒙化
// USD 未涉及：Blender 口径三维变换把手（屏幕叠加层 + 射线变换增量），只认视口相机与变换枢轴。
//! 是什么：**Blender 风格三维变换把手**（参照 `D:\Blender\blender-5.3.1\source\blender\editors\transform\transform_gizmo_3d.cc`）——
//!   - 把手构成与 `transform_gizmo_3d.cc::gizmogroup_init` 对齐：
//!     - **移动**：X / Y / Z 轴箭头 + XY / YZ / ZX 平面方块 + 中心视向自由移动圆点；
//!     - **旋转**：X / Y / Z 三轴圆环 + 外侧视向旋转环（视线对齐的屏幕空间旋转）；
//!     - **缩放**：X / Y / Z 轴方块 + XY / YZ / ZX 平面方块 + 中心视向均匀缩放环；
//!   - 配色与 `gizmo_get_axis_color` 对齐：X 红 / Y 绿 / Z 蓝，平面块取法线轴色，视向把手浅灰；
//!     常规透明度 0.6、悬停或拖动中 1.0，朝向视线的轴按 `1 - |dot(view, axis)|` 渐变淡出；
//!   - 变换数学对齐 Blender 的 `TRANSFORM_OT_translate / rotate / resize` 约束口径：
//!     从按下那一刻的**相机射线**建立锚点，拖动时按「射线—轴最近点 / 射线—平面交点 / 绕枢轴转角」
//!     算出**相对初始状态的绝对增量**（不会逐帧累积漂移），因此斜视圆环、平面拖动也跟手。
//!
//! 参数和返回：[`GizmoFrame::new`] 由相机 + 世界枢轴 + 三根单位轴建把手标架；
//! [`pick_handle`] 返回命中的把手；[`XformDrag::begin`] / [`XformDrag::delta`] 返回 [`XformDelta`]；
//! [`draw_gizmo`] 把把手叠到线性 f32 帧缓冲上。
//!
//! 用在：`Selection3d`（物体模式）与 `ModelEditor`（编辑模式）共用这一套把手与射线变换。

use geom23_contracts::base::Point2D;
use geom23_image::blend::{fill_rect_px, stroke_line_px};
use geom23_image::buffer::ImageBuffer;
use geom23_math::vec2;
use geom23_scene2d::simplify::distance_to_segment;

use crate::stage::vec::{add, cross, dot, mul, normalize, sub, to_vec};

use super::gizmo::GizmoMode;
use super::pick::ViewCamera;

/// 把手整体放大倍数（用户口径「3D 把手放大三倍」）：下面所有屏幕像素尺寸（轴长 / 视向圆点 /
/// 视向环 / 拾取半径 / 箭头与方块的像素大小 / 线宽）都乘它，画出来与抓取命中一起等比放大。
const GIZMO_SCALE: f64 = 3.0;
/// 把手轴长（屏幕像素，Blender `WM_gizmo_set_scale` 的固定屏幕口径 × 放大倍数）。
pub const ARM_PX: f64 = 72.0 * GIZMO_SCALE;
/// 平面把手中心沿两轴偏移（占臂长比例，对应 `gizmo_3d_setup_default_matrix` 的 0.2）。
const PLANE_OFFSET: f64 = 0.22;
/// 平面把手半边长（占臂长比例）。
const PLANE_HALF: f64 = 0.13;
/// 中心视向把手半径（屏幕像素）。
const CENTER_RADIUS_PX: f64 = 8.0 * GIZMO_SCALE;
/// 旋转模式外侧视向环半径（屏幕像素，`MAN_AXIS_ROT_C` 的 1.2 倍）。
const VIEW_RING_RADIUS_PX: f64 = 86.0 * GIZMO_SCALE;
/// 把手拾取半径（屏幕像素）。
pub const PICK_RADIUS_PX: f64 = 9.0 * GIZMO_SCALE;
/// 圆环采样段数。
const RING_SEGMENTS: usize = 64;
/// 轴指向视线时隐藏圆环的阈值（`g_tw_axis_range[0].min`）。
const AXIS_VISIBLE_MIN: f64 = 0.02;
/// 轴淡出完成的阈值（`g_tw_axis_range[0].max`）。
const AXIS_VISIBLE_MAX: f64 = 0.10;
/// 平面块淡出阈值（`g_tw_axis_range[1]`）。
const PLANE_VISIBLE_MIN: f64 = 0.175;
const PLANE_VISIBLE_MAX: f64 = 0.25;
/// 常规透明度 / 激活透明度（`gizmo_get_axis_color`）。
const ALPHA_NORMAL: f32 = 0.6;
const ALPHA_ACTIVE: f32 = 1.0;

/// 一个可抓取的 Blender 把手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XformHandle {
    /// 单轴把手：0 = X、1 = Y、2 = Z。
    Axis(usize),
    /// 双轴平面把手：`(0,1)` = XY、`(1,2)` = YZ、`(2,0)` = ZX。
    Plane(usize, usize),
    /// 视向中心把手：移动 = 视平面自由移动、旋转 = 视向环、缩放 = 均匀缩放。
    View,
}

impl XformHandle {
    /// 把手对应的中文名（日志 / 调试用）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Axis(0) => "X 轴",
            Self::Axis(1) => "Y 轴",
            Self::Axis(2) => "Z 轴",
            Self::Axis(_) => "轴",
            Self::Plane(0, 1) | Self::Plane(1, 0) => "XY 平面",
            Self::Plane(1, 2) | Self::Plane(2, 1) => "YZ 平面",
            Self::Plane(2, 0) | Self::Plane(0, 2) => "ZX 平面",
            Self::Plane(_, _) => "平面",
            Self::View => "视向",
        }
    }
}

/// 把手的三维标架：世界枢轴 + 三根单位轴 + 固定屏幕臂长换算出的世界臂长。
#[derive(Clone, Copy, Debug)]
pub struct GizmoFrame {
    /// 枢轴世界坐标（物体模式 = 物体原点；编辑模式 = 选中元素中位）。
    pub origin: [f64; 3],
    /// 三根单位轴（全局或局部坐标系）。
    pub axes: [[f64; 3]; 3],
    /// 屏幕 [`ARM_PX`] 像素在枢轴深度处对应的世界长度。
    pub arm_world: f64,
    /// 枢轴指向相机视点的单位向量。
    pub view_dir: [f64; 3],
    /// 枢轴投影到屏幕的像素位置。
    pub screen_origin: [f64; 2],
}

impl GizmoFrame {
    /// 由相机、世界枢轴与三根单位轴建标架；枢轴在相机背后或深度退化返回 `None`。
    #[must_use]
    pub fn new(camera: &ViewCamera, origin: [f64; 3], axes: [[f64; 3]; 3]) -> Option<Self> {
        let depth = camera.depth(origin).max(0.1);
        let arm_world = ARM_PX * camera.world_per_pixel(depth)?;
        if !arm_world.is_finite() || arm_world <= 0.0 {
            return None;
        }
        let view_dir = normalize(sub(camera.eye, origin))?;
        let screen_origin = camera.project(origin)?;
        Some(Self {
            origin,
            axes,
            arm_world,
            view_dir,
            screen_origin,
        })
    }

    /// 第 `i` 根轴的屏幕端点。
    #[must_use]
    pub fn axis_tip_screen(&self, camera: &ViewCamera, axis: usize) -> Option<[f64; 2]> {
        camera.project(add(self.origin, mul(self.axes[axis], self.arm_world)))
    }

    /// 平面把手的四个世界角点（以法线轴 `3 - a - b` 定方向）。
    fn plane_corners(&self, a: usize, b: usize) -> [[f64; 3]; 4] {
        let center = add(
            self.origin,
            mul(
                add(self.axes[a], self.axes[b]),
                self.arm_world * PLANE_OFFSET,
            ),
        );
        let half = mul(sub(self.axes[a], self.axes[b]), self.arm_world * PLANE_HALF);
        [
            sub(center, half),
            add(center, mul(self.axes[a], self.arm_world * PLANE_HALF)),
            add(center, half),
            sub(center, mul(self.axes[a], self.arm_world * PLANE_HALF)),
        ]
    }
}

/// 一次拖动算出的**绝对增量**（相对按下瞬间的初始状态，可直接施加到快照上）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XformDelta {
    /// 世界平移增量（米）。
    pub translate: [f64; 3],
    /// 绕世界轴旋转 `(单位轴, 角度 / 度)`；无旋转为 `None`。
    pub rotate_axis: Option<([f64; 3], f64)>,
    /// 沿三根标架轴的世界倍率（1.0 = 不变）。
    pub scale: [f64; 3],
}

impl XformDelta {
    /// 是否完全没有变化。
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.translate.iter().all(|v| v.abs() < 1e-9)
            && self
                .rotate_axis
                .is_none_or(|(_, degrees)| degrees.abs() < 1e-6)
            && self.scale.iter().all(|v| (v - 1.0).abs() < 1e-6)
    }
}

/// 拖动开始时的射线锚点（按把手类型记录，避免逐帧累积误差）。
#[derive(Clone, Copy, Debug)]
enum DragAnchor {
    /// 射线与 3D 轴线的最近点参数（沿轴米数）。
    AxisLine { t: f64 },
    /// 射线与 3D 平面的交点（世界坐标）。
    PlaneHit { hit: [f64; 3] },
    /// 屏幕角度（绕把手中心，度）。
    ScreenAngle { degrees: f64 },
    /// 屏幕距离（到把手中心，像素）。
    ScreenDist { pixels: f64 },
}

/// 一次 Blender 口径的把手拖动会话。
#[derive(Clone, Debug)]
pub struct XformDrag {
    /// 变换模式（移动 / 旋转 / 缩放）。
    pub mode: GizmoMode,
    /// 抓到的把手。
    pub handle: XformHandle,
    /// 拖动期间固定的把手标架（枢轴与轴不随拖动漂移）。
    pub frame: GizmoFrame,
    anchor: DragAnchor,
    /// 按下时的指针屏幕位置（旋转平面退化时回退屏幕角度用）。
    start_pointer: [f64; 2],
}

impl XformDrag {
    /// 在 `pointer` 按下开始拖 `handle`；射线与轴 / 平面退化时返回 `None`。
    #[must_use]
    pub fn begin(
        camera: &ViewCamera,
        frame: &GizmoFrame,
        mode: GizmoMode,
        handle: XformHandle,
        pointer: [f64; 2],
    ) -> Option<Self> {
        let anchor = match (mode, handle) {
            (GizmoMode::Move, XformHandle::Axis(i)) => {
                let (_, t) = ray_line_closest(
                    camera.eye,
                    camera.screen_ray(pointer[0], pointer[1]).1,
                    frame.origin,
                    frame.axes[i],
                )?;
                DragAnchor::AxisLine { t }
            }
            (GizmoMode::Scale, XformHandle::Axis(i)) => {
                let (_, t) = ray_line_closest(
                    camera.eye,
                    camera.screen_ray(pointer[0], pointer[1]).1,
                    frame.origin,
                    frame.axes[i],
                )?;
                DragAnchor::AxisLine { t }
            }
            (GizmoMode::Move, XformHandle::Plane(a, b)) => {
                let hit = ray_plane(
                    camera.eye,
                    camera.screen_ray(pointer[0], pointer[1]).1,
                    frame.origin,
                    frame.axes[3 - a - b],
                )?;
                DragAnchor::PlaneHit { hit }
            }
            (GizmoMode::Scale, XformHandle::Plane(a, b)) => {
                let hit = ray_plane(
                    camera.eye,
                    camera.screen_ray(pointer[0], pointer[1]).1,
                    frame.origin,
                    frame.axes[3 - a - b],
                )?;
                DragAnchor::PlaneHit { hit }
            }
            (GizmoMode::Move, XformHandle::View) => {
                let hit = ray_plane(
                    camera.eye,
                    camera.screen_ray(pointer[0], pointer[1]).1,
                    frame.origin,
                    frame.view_dir,
                )?;
                DragAnchor::PlaneHit { hit }
            }
            (GizmoMode::Rotate, XformHandle::Axis(i)) => {
                let ray_dir = camera.screen_ray(pointer[0], pointer[1]).1;
                // 射线几乎平行于旋转平面时退回屏幕转角锚点（Blender dial 的屏幕投影口径）。
                match ray_plane(camera.eye, ray_dir, frame.origin, frame.axes[i]) {
                    Some(hit) => DragAnchor::PlaneHit { hit },
                    None => DragAnchor::ScreenAngle {
                        degrees: screen_angle(frame.screen_origin, pointer),
                    },
                }
            }
            (GizmoMode::Rotate, XformHandle::View) => DragAnchor::ScreenAngle {
                degrees: screen_angle(frame.screen_origin, pointer),
            },
            (GizmoMode::Rotate, XformHandle::Plane(_, _)) => return None,
            (GizmoMode::Scale, XformHandle::View) => DragAnchor::ScreenDist {
                pixels: screen_dist(frame.screen_origin, pointer).max(10.0),
            },
        };
        Some(Self {
            mode,
            handle,
            frame: *frame,
            anchor,
            start_pointer: pointer,
        })
    }

    /// 指针移到 `pointer` 时，算出相对拖动起点的绝对增量；射线退化返回 `None`。
    #[must_use]
    pub fn delta(&self, camera: &ViewCamera, pointer: [f64; 2]) -> Option<XformDelta> {
        let ray_dir = camera.screen_ray(pointer[0], pointer[1]).1;
        let mut out = XformDelta {
            scale: [1.0; 3],
            ..XformDelta::default()
        };
        match (self.mode, self.handle, self.anchor) {
            (GizmoMode::Move, XformHandle::Axis(i), DragAnchor::AxisLine { t: t0 }) => {
                let (_, t) =
                    ray_line_closest(camera.eye, ray_dir, self.frame.origin, self.frame.axes[i])?;
                out.translate = mul(self.frame.axes[i], t - t0);
            }
            (GizmoMode::Move, _, DragAnchor::PlaneHit { hit: h0 }) => {
                let normal = match self.handle {
                    XformHandle::Plane(a, b) => self.frame.axes[3 - a - b],
                    _ => self.frame.view_dir,
                };
                let hit = ray_plane(camera.eye, ray_dir, self.frame.origin, normal)?;
                out.translate = sub(hit, h0);
            }
            (GizmoMode::Rotate, XformHandle::Axis(i), DragAnchor::PlaneHit { hit: h0 }) => {
                let degrees =
                    match ray_plane(camera.eye, ray_dir, self.frame.origin, self.frame.axes[i]) {
                        Some(hit)
                            if dot(sub(hit, camera.eye), sub(hit, camera.eye))
                                < (self.frame.arm_world * 50.0).powi(2) =>
                        {
                            signed_angle_deg(
                                sub(h0, self.frame.origin),
                                sub(hit, self.frame.origin),
                                self.frame.axes[i],
                            )?
                        }
                        // 射线与旋转平面近乎平行：退回屏幕转角，避免交点飞到无穷远。
                        _ => {
                            let sign = if dot(self.frame.axes[i], self.frame.view_dir) >= 0.0 {
                                -1.0
                            } else {
                                1.0
                            };
                            sign * wrap_degrees(
                                screen_angle(self.frame.screen_origin, pointer)
                                    - screen_angle(self.frame.screen_origin, self.start_pointer),
                            )
                        }
                    };
                out.rotate_axis = Some((self.frame.axes[i], degrees));
            }
            (GizmoMode::Rotate, XformHandle::Axis(i), DragAnchor::ScreenAngle { degrees: a0 }) => {
                let sign = if dot(self.frame.axes[i], self.frame.view_dir) >= 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let degrees =
                    sign * wrap_degrees(screen_angle(self.frame.screen_origin, pointer) - a0);
                out.rotate_axis = Some((self.frame.axes[i], degrees));
            }
            (GizmoMode::Rotate, XformHandle::View, DragAnchor::ScreenAngle { degrees: a0 }) => {
                let degrees = screen_angle(self.frame.screen_origin, pointer) - a0;
                out.rotate_axis = Some((self.frame.view_dir, -wrap_degrees(degrees)));
            }
            (GizmoMode::Scale, XformHandle::Axis(i), DragAnchor::AxisLine { t: t0 }) => {
                let (_, t) =
                    ray_line_closest(camera.eye, ray_dir, self.frame.origin, self.frame.axes[i])?;
                let start = t0.abs().max(self.frame.arm_world * 0.05);
                let factor = (t.abs() / start).clamp(0.01, 100.0);
                out.scale[i] = factor;
            }
            (GizmoMode::Scale, XformHandle::Plane(a, b), DragAnchor::PlaneHit { hit: h0 }) => {
                let hit = ray_plane(
                    camera.eye,
                    ray_dir,
                    self.frame.origin,
                    self.frame.axes[3 - a - b],
                )?;
                let min = self.frame.arm_world * 0.05;
                let d0 = sub(h0, self.frame.origin);
                let d1 = sub(hit, self.frame.origin);
                for axis in [a, b] {
                    let before = dot(d0, self.frame.axes[axis]);
                    let after = dot(d1, self.frame.axes[axis]);
                    let denom =
                        before
                            .abs()
                            .max(min)
                            .copysign(if before == 0.0 { 1.0 } else { before });
                    out.scale[axis] = (after / denom).clamp(0.01, 100.0);
                }
            }
            (GizmoMode::Scale, XformHandle::View, DragAnchor::ScreenDist { pixels: d0 }) => {
                let factor =
                    (screen_dist(self.frame.screen_origin, pointer) / d0).clamp(0.01, 100.0);
                out.scale = [factor; 3];
            }
            _ => return None,
        }
        Some(out)
    }
}

/// 当前模式下所有可抓取的把手（顺序与 Blender 的创建顺序一致，视向把手最后）。
#[must_use]
pub fn handles_for_mode(mode: GizmoMode) -> Vec<XformHandle> {
    match mode {
        GizmoMode::Move | GizmoMode::Scale => vec![
            XformHandle::Axis(0),
            XformHandle::Axis(1),
            XformHandle::Axis(2),
            XformHandle::Plane(0, 1),
            XformHandle::Plane(1, 2),
            XformHandle::Plane(2, 0),
            XformHandle::View,
        ],
        GizmoMode::Rotate => vec![
            XformHandle::Axis(0),
            XformHandle::Axis(1),
            XformHandle::Axis(2),
            XformHandle::View,
        ],
    }
}

/// 拾取离指针最近的把手（按 Blender `select_bias` 给中心视向把手优先权）。
#[must_use]
pub fn pick_handle(
    camera: &ViewCamera,
    frame: &GizmoFrame,
    mode: GizmoMode,
    pointer: [f64; 2],
) -> Option<XformHandle> {
    let mut best: Option<(XformHandle, f64)> = None;
    for handle in handles_for_mode(mode) {
        let (distance, bias) = match handle {
            XformHandle::Axis(i) => {
                if mode == GizmoMode::Rotate {
                    if !axis_ring_visible(frame, i) {
                        continue;
                    }
                    let polylines = ring_polylines(camera, frame, i);
                    (polylines_distance(&polylines, pointer), 0.0)
                } else {
                    let Some(tip) = frame.axis_tip_screen(camera, i) else {
                        continue;
                    };
                    let start = add(frame.origin, mul(frame.axes[i], frame.arm_world * 0.2));
                    let Some(s) = camera.project(start) else {
                        continue;
                    };
                    (
                        distance_to_segment(to_point(pointer), to_point(s), to_point(tip)),
                        0.0,
                    )
                }
            }
            XformHandle::Plane(a, b) => {
                let corners = frame.plane_corners(a, b);
                let poly: Vec<[f64; 2]> =
                    corners.iter().filter_map(|p| camera.project(*p)).collect();
                if poly.len() < 4 {
                    continue;
                }
                (polygon_distance(&poly, pointer), 0.0)
            }
            XformHandle::View => match mode {
                GizmoMode::Rotate => {
                    let d = (screen_dist(frame.screen_origin, pointer) - VIEW_RING_RADIUS_PX).abs();
                    (d, 2.0)
                }
                GizmoMode::Move => {
                    let d = (screen_dist(frame.screen_origin, pointer) - CENTER_RADIUS_PX).max(0.0);
                    (d, 4.0)
                }
                GizmoMode::Scale => {
                    let d = (screen_dist(frame.screen_origin, pointer) - CENTER_RADIUS_PX).abs();
                    (d, 2.0)
                }
            },
        };
        let score = distance - bias;
        if distance <= PICK_RADIUS_PX + bias && best.is_none_or(|(_, b)| score < b) {
            best = Some((handle, score));
        }
    }
    best.map(|(handle, _)| handle)
}

/// 把 Blender 口径把手叠到线性 f32 帧缓冲上（在模型之后、面板之前落笔）。
pub fn draw_gizmo(
    target: &mut ImageBuffer,
    camera: &ViewCamera,
    frame: &GizmoFrame,
    mode: GizmoMode,
    active: Option<XformHandle>,
    hover: Option<XformHandle>,
) {
    let highlight = active.or(hover);
    // 先画平面方块，再按深度从远到近画轴 / 环，最后画视向把手（与 Blender 的叠放优先级一致）。
    let mut planes = handles_for_mode(mode);
    planes.retain(|handle| matches!(handle, XformHandle::Plane(_, _)));
    draw_planes_sorted(target, camera, frame, &planes, highlight);

    let mut axes = handles_for_mode(mode);
    axes.retain(|handle| matches!(handle, XformHandle::Axis(_)));
    axes.sort_by(|a, b| {
        handle_depth(camera, frame, *b).total_cmp(&handle_depth(camera, frame, *a))
    });
    for handle in axes {
        draw_axis(
            target,
            camera,
            frame,
            mode,
            handle,
            highlight == Some(handle),
        );
    }
    if let Some(handle) = highlight {
        if handle == XformHandle::View {
            draw_view(target, frame, mode, active == Some(handle));
        }
    } else {
        draw_view(target, frame, mode, false);
    }
}

/// 把手代表点的相机深度（用于从远到近排序，远端先落笔）。
fn handle_depth(camera: &ViewCamera, frame: &GizmoFrame, handle: XformHandle) -> f64 {
    let point = match handle {
        XformHandle::Axis(i) => add(frame.origin, mul(frame.axes[i], frame.arm_world * 0.6)),
        XformHandle::Plane(a, b) => add(
            frame.origin,
            mul(
                add(frame.axes[a], frame.axes[b]),
                frame.arm_world * PLANE_OFFSET,
            ),
        ),
        XformHandle::View => frame.origin,
    };
    camera.depth(point)
}

/// 按深度从远到近落笔平面方块。
fn draw_planes_sorted(
    target: &mut ImageBuffer,
    camera: &ViewCamera,
    frame: &GizmoFrame,
    planes: &[XformHandle],
    highlight: Option<XformHandle>,
) {
    let mut ordered = planes.to_vec();
    ordered.sort_by(|a, b| {
        handle_depth(camera, frame, *b).total_cmp(&handle_depth(camera, frame, *a))
    });
    for handle in ordered {
        draw_plane(target, camera, frame, handle, highlight == Some(handle));
    }
}

/// 轴箭头 / 轴方块 / 轴圆环。
fn draw_axis(
    target: &mut ImageBuffer,
    camera: &ViewCamera,
    frame: &GizmoFrame,
    mode: GizmoMode,
    handle: XformHandle,
    highlight: bool,
) {
    let XformHandle::Axis(i) = handle else {
        return;
    };
    let (rgb, alpha) = axis_style(frame, mode, i, highlight);
    let color = scale_rgb(rgb, alpha);
    let width = if highlight { 3.4 } else { 2.2 } * GIZMO_SCALE;
    match mode {
        GizmoMode::Rotate => {
            if !axis_ring_visible(frame, i) {
                return;
            }
            let rings = ring_polylines(camera, frame, i);
            for polyline in &rings {
                for segment in polyline.windows(2) {
                    stroke_line_px(target, segment[0], segment[1], color, width + 0.6 * GIZMO_SCALE);
                }
            }
        }
        GizmoMode::Move => {
            let Some(tip) = frame.axis_tip_screen(camera, i) else {
                return;
            };
            let Some(start) =
                camera.project(add(frame.origin, mul(frame.axes[i], frame.arm_world * 0.2)))
            else {
                return;
            };
            stroke_line_px(target, start, tip, color, width);
            // 箭头锥体：以屏幕垂向展开的实心三角形（Blender ED_GIZMO_ARROW_STYLE_NORMAL）。
            let d = [tip[0] - start[0], tip[1] - start[1]];
            let len = vec2::length(Point2D { x: d[0], y: d[1] });
            if len > 1e-6 {
                let dir = [d[0] / len, d[1] / len];
                let perp = [-dir[1], dir[0]];
                let base = [
                    tip[0] - dir[0] * 12.0 * GIZMO_SCALE,
                    tip[1] - dir[1] * 12.0 * GIZMO_SCALE,
                ];
                let half = 5.5 * GIZMO_SCALE;
                fill_triangle_px(
                    target,
                    tip,
                    [base[0] + perp[0] * half, base[1] + perp[1] * half],
                    [base[0] - perp[0] * half, base[1] - perp[1] * half],
                    color,
                    alpha,
                );
            }
        }
        GizmoMode::Scale => {
            let Some(tip) = frame.axis_tip_screen(camera, i) else {
                return;
            };
            let Some(start) =
                camera.project(add(frame.origin, mul(frame.axes[i], frame.arm_world * 0.2)))
            else {
                return;
            };
            stroke_line_px(target, start, tip, color, width);
            let half = if highlight { 6.0 } else { 5.0 } * GIZMO_SCALE;
            fill_rect_px(
                target,
                tip[0] - half,
                tip[1] - half,
                tip[0] + half,
                tip[1] + half,
                color,
                alpha,
            );
        }
    }
}

/// 平面把手方块（半透明填充 + 描边，颜色取法线轴）。
fn draw_plane(
    target: &mut ImageBuffer,
    camera: &ViewCamera,
    frame: &GizmoFrame,
    handle: XformHandle,
    highlight: bool,
) {
    let XformHandle::Plane(a, b) = handle else {
        return;
    };
    let normal = 3 - a - b;
    let (rgb, fade) = plane_style(frame, normal, highlight);
    let poly: Vec<[f64; 2]> = frame
        .plane_corners(a, b)
        .iter()
        .filter_map(|p| camera.project(*p))
        .collect();
    if poly.len() < 4 {
        return;
    }
    let alpha = fade * if highlight { 0.55 } else { 0.28 };
    let color = scale_rgb(rgb, fade * if highlight { 1.0 } else { ALPHA_NORMAL });
    fill_triangle_px(target, poly[0], poly[1], poly[2], rgb, alpha);
    fill_triangle_px(target, poly[0], poly[2], poly[3], rgb, alpha);
    let edge_width = 1.4 * GIZMO_SCALE;
    for segment in poly.windows(2) {
        stroke_line_px(target, segment[0], segment[1], color, edge_width);
    }
    stroke_line_px(target, poly[3], poly[0], color, edge_width);
}

/// 视向中心把手（移动圆点 / 旋转外侧视向环 / 缩放均匀环）。
fn draw_view(target: &mut ImageBuffer, frame: &GizmoFrame, mode: GizmoMode, active: bool) {
    let rgb = view_rgb();
    let alpha = if active { ALPHA_ACTIVE } else { ALPHA_NORMAL };
    let color = scale_rgb(rgb, alpha);
    let center = frame.screen_origin;
    match mode {
        GizmoMode::Move => {
            let radius = if active {
                CENTER_RADIUS_PX + 1.0 * GIZMO_SCALE
            } else {
                CENTER_RADIUS_PX
            };
            fill_circle_px(target, center, radius, color, alpha);
        }
        GizmoMode::Scale => {
            stroke_circle_px(
                target,
                center,
                CENTER_RADIUS_PX,
                color,
                if active { 3.2 } else { 2.2 } * GIZMO_SCALE,
            );
        }
        GizmoMode::Rotate => {
            // 外侧视向环（MAN_AXIS_ROT_C，1.2×）+ 内侧淡轨迹球圈（MAN_AXIS_ROT_T 的视觉提示）。
            stroke_circle_px(
                target,
                center,
                VIEW_RING_RADIUS_PX,
                color,
                if active { 3.4 } else { 2.4 } * GIZMO_SCALE,
            );
            stroke_circle_px(
                target,
                center,
                VIEW_RING_RADIUS_PX * 0.42,
                scale_rgb(rgb, 0.18),
                1.0 * GIZMO_SCALE,
            );
        }
    }
}

/// 轴颜色与淡入淡出（对齐 `gizmo_get_axis_color`）。
fn axis_style(
    frame: &GizmoFrame,
    mode: GizmoMode,
    axis: usize,
    highlight: bool,
) -> ([f32; 3], f32) {
    if mode == GizmoMode::Rotate {
        return (
            axis_rgb(axis),
            if highlight {
                ALPHA_ACTIVE
            } else {
                ALPHA_NORMAL
            },
        );
    }
    let idot = 1.0 - dot(frame.view_dir, frame.axes[axis]).abs();
    let fade = ((idot - AXIS_VISIBLE_MIN) / (AXIS_VISIBLE_MAX - AXIS_VISIBLE_MIN)).clamp(0.0, 1.0);
    (
        axis_rgb(axis),
        if highlight {
            ALPHA_ACTIVE
        } else {
            ALPHA_NORMAL * fade as f32
        },
    )
}

/// 平面颜色（法线轴色）与淡入淡出（`g_tw_axis_range[1]`）。
fn plane_style(frame: &GizmoFrame, normal_axis: usize, highlight: bool) -> ([f32; 3], f32) {
    let facing = dot(frame.view_dir, frame.axes[normal_axis]).abs();
    let fade =
        ((facing - PLANE_VISIBLE_MIN) / (PLANE_VISIBLE_MAX - PLANE_VISIBLE_MIN)).clamp(0.0, 1.0);
    (
        axis_rgb(normal_axis),
        if highlight {
            ALPHA_ACTIVE
        } else {
            ALPHA_NORMAL * fade as f32
        },
    )
}

/// Blender 默认主题的 X / Y / Z 轴色（sRGB → 线性）。
fn axis_rgb(axis: usize) -> [f32; 3] {
    let hex = match axis {
        0 => 0xF0_58_58,
        1 => 0x89_D6_5A,
        _ => 0x5F_A8_F5,
    };
    let c = crate::style::Rgba::from_hex(hex);
    [c.r, c.g, c.b]
}

/// 视向把手颜色（`TH_GIZMO_VIEW_ALIGN`）。
fn view_rgb() -> [f32; 3] {
    let c = crate::style::Rgba::from_hex(0xE6_E6_E6);
    [c.r, c.g, c.b]
}

/// 按透明度预乘线性色（把手叠在深色视口上，等效于常规 alpha 混色）。
fn scale_rgb(rgb: [f32; 3], alpha: f32) -> [f32; 3] {
    [rgb[0] * alpha, rgb[1] * alpha, rgb[2] * alpha]
}

/// 轴环是否可见：轴几乎指向视线时按 Blender 口径隐藏。
fn axis_ring_visible(frame: &GizmoFrame, axis: usize) -> bool {
    1.0 - dot(frame.view_dir, frame.axes[axis]).abs() >= AXIS_VISIBLE_MIN
}

/// 绕 `axis` 的圆环屏幕折线（相机背后的采样点断开）。
fn ring_polylines(camera: &ViewCamera, frame: &GizmoFrame, axis: usize) -> Vec<Vec<[f64; 2]>> {
    let n = frame.axes[axis];
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let Some(u) = normalize(cross(n, helper)) else {
        return Vec::new();
    };
    let v = cross(n, u);
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for step in 0..=RING_SEGMENTS {
        let angle = std::f64::consts::TAU * step as f64 / RING_SEGMENTS as f64;
        let point = add(
            frame.origin,
            mul(
                add(mul(u, angle.cos()), mul(v, angle.sin())),
                frame.arm_world,
            ),
        );
        if let Some(screen) = camera.project(point) {
            current.push(screen);
        } else if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// 屏幕角度（度，Y 向下；顺时针为正）。
fn screen_angle(origin: [f64; 2], pointer: [f64; 2]) -> f64 {
    (pointer[1] - origin[1])
        .atan2(pointer[0] - origin[0])
        .to_degrees()
}

/// 屏幕距离（像素）。
fn screen_dist(origin: [f64; 2], pointer: [f64; 2]) -> f64 {
    ((pointer[0] - origin[0]).powi(2) + (pointer[1] - origin[1]).powi(2)).sqrt()
}

/// 角度折到 `(-180, 180]`。
fn wrap_degrees(degrees: f64) -> f64 {
    let mut d = degrees % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d <= -180.0 {
        d += 360.0;
    }
    d
}

/// 折线集合到指针的最近距离（像素）。
fn polylines_distance(polylines: &[Vec<[f64; 2]>], pointer: [f64; 2]) -> f64 {
    polylines
        .iter()
        .flat_map(|line| line.windows(2))
        .map(|seg| distance_to_segment(to_point(pointer), to_point(seg[0]), to_point(seg[1])))
        .fold(f64::INFINITY, f64::min)
}

/// 凸多边形到指针的距离（内部为 0，外部取到各边最近距离）。
fn polygon_distance(poly: &[[f64; 2]], pointer: [f64; 2]) -> f64 {
    let mut inside = true;
    let mut sign = 0.0_f64;
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let cross = (b[0] - a[0]) * (pointer[1] - a[1]) - (b[1] - a[1]) * (pointer[0] - a[0]);
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross * sign < -1e-6 {
            inside = false;
        }
        best = best.min(distance_to_segment(
            to_point(pointer),
            to_point(a),
            to_point(b),
        ));
    }
    if inside {
        0.0
    } else {
        best
    }
}

/// 扫描线填充三角形（复用 SDK `fill_rect_px`，只做逐行水平区间）。
fn fill_triangle_px(
    target: &mut ImageBuffer,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    rgb: [f32; 3],
    alpha: f32,
) {
    let mut vertices = [a, b, c];
    vertices.sort_by(|p, q| p[1].total_cmp(&q[1]));
    let [top, mid, bottom] = vertices;
    let height = bottom[1] - top[1];
    if height < 1e-6 {
        return;
    }
    let rows = height.ceil() as i32;
    for row in 0..rows {
        let y = top[1] + (row as f64 + 0.5) * height / rows as f64;
        let mut left = f64::INFINITY;
        let mut right = f64::NEG_INFINITY;
        for x in [
            edge_x(top, mid, y),
            edge_x(mid, bottom, y),
            edge_x(top, bottom, y),
        ]
        .into_iter()
        .flatten()
        {
            left = left.min(x);
            right = right.max(x);
        }
        if right > left {
            fill_rect_px(target, left, y - 0.5, right, y + 0.5, rgb, alpha);
        }
    }
}

/// 三角形边在水平线 `y` 上的 x（扫描线不穿过该边时返回 `None`）。
fn edge_x(a: [f64; 2], b: [f64; 2], y: f64) -> Option<f64> {
    let dy = b[1] - a[1];
    if dy.abs() < 1e-9 {
        return None;
    }
    let t = (y - a[1]) / dy;
    (0.0..=1.0).contains(&t).then(|| a[0] + (b[0] - a[0]) * t)
}

/// 实心圆（逐行水平段，复用 `fill_rect_px`）。
fn fill_circle_px(
    target: &mut ImageBuffer,
    center: [f64; 2],
    radius: f64,
    rgb: [f32; 3],
    alpha: f32,
) {
    for i in -(radius.ceil() as i32)..=(radius.ceil() as i32) {
        let dy = i as f64 + 0.5;
        let half = (radius * radius - dy * dy).sqrt();
        if half > 0.0 {
            fill_rect_px(
                target,
                center[0] - half,
                center[1] + dy - 0.5,
                center[0] + half,
                center[1] + dy + 0.5,
                rgb,
                alpha,
            );
        }
    }
}

/// 圆环描边（48 段折线）。
fn stroke_circle_px(
    target: &mut ImageBuffer,
    center: [f64; 2],
    radius: f64,
    color: [f32; 3],
    width: f64,
) {
    const SEGMENTS: usize = 48;
    let mut last = [center[0] + radius, center[1]];
    for step in 1..=SEGMENTS {
        let angle = std::f64::consts::TAU * step as f64 / SEGMENTS as f64;
        let next = [
            center[0] + radius * angle.cos(),
            center[1] + radius * angle.sin(),
        ];
        stroke_line_px(target, last, next, color, width);
        last = next;
    }
}

/// 射线与 3D 轴线的最近点及轴线参数 `t`（对应 Blender `closest_point_on_line`）。
fn ray_line_closest(
    ray_o: [f64; 3],
    ray_d: [f64; 3],
    line_o: [f64; 3],
    line_d: [f64; 3],
) -> Option<([f64; 3], f64)> {
    let w0 = sub(ray_o, line_o);
    let a = dot(ray_d, ray_d);
    let b = dot(ray_d, line_d);
    let c = dot(line_d, line_d);
    let d = dot(ray_d, w0);
    let e = dot(line_d, w0);
    let denom = a * c - b * b;
    if denom.abs() < 1e-8 {
        return None;
    }
    let t = (a * e - b * d) / denom;
    Some((add(line_o, mul(line_d, t)), t))
}

/// 射线与平面交点（背面 / 平行返回 `None`）。
fn ray_plane(
    ray_o: [f64; 3],
    ray_d: [f64; 3],
    plane_o: [f64; 3],
    plane_n: [f64; 3],
) -> Option<[f64; 3]> {
    let denom = dot(ray_d, plane_n);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = dot(sub(plane_o, ray_o), plane_n) / denom;
    (t > 0.0).then(|| add(ray_o, mul(ray_d, t)))
}

/// 两个世界向量绕单位轴的有符号夹角（度，右手定则）。
fn signed_angle_deg(from: [f64; 3], to: [f64; 3], axis: [f64; 3]) -> Option<f64> {
    let a = normalize(from)?;
    let b = normalize(to)?;
    let cos = dot(a, b).clamp(-1.0, 1.0);
    let sin = dot(cross(a, b), axis);
    Some(sin.atan2(cos).to_degrees())
}

fn to_point(p: [f64; 2]) -> Point2D {
    Point2D { x: p[0], y: p[1] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point3D;
    use geom23_scene3d::orbit::Orbit;

    fn camera() -> ViewCamera {
        let orbit = Orbit::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            5.0,
            0.0,
            0.0,
            45.0,
        );
        ViewCamera::from_orbit(&orbit, 800.0, 600.0).expect("相机可建")
    }

    fn frame() -> GizmoFrame {
        GizmoFrame::new(
            &camera(),
            [0.0; 3],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        )
        .expect("标架可建")
    }

    #[test]
    fn move_axis_delta_tracks_ray_line() {
        let camera = camera();
        let frame = frame();
        let tip = frame.axis_tip_screen(&camera, 0).expect("X 端点可投影");
        let drag = XformDrag::begin(&camera, &frame, GizmoMode::Move, XformHandle::Axis(0), tip)
            .expect("拖动可建");
        let delta = drag
            .delta(&camera, [tip[0] + 60.0, tip[1]])
            .expect("增量可算");
        assert!(
            delta.translate[0] > 0.05,
            "沿 +X 拖应给正平移：{:?}",
            delta.translate
        );
        assert!(delta.translate[1].abs() < 1e-9);
        assert!(delta.translate[2].abs() < 1e-9);
    }

    #[test]
    fn rotate_view_ring_uses_screen_angle_and_scale_view_is_uniform() {
        let camera = camera();
        let frame = frame();
        let start = [
            frame.screen_origin[0] + VIEW_RING_RADIUS_PX,
            frame.screen_origin[1],
        ];
        let drag = XformDrag::begin(&camera, &frame, GizmoMode::Rotate, XformHandle::View, start)
            .expect("旋转拖动可建");
        let end = [
            frame.screen_origin[0],
            frame.screen_origin[1] + VIEW_RING_RADIUS_PX,
        ];
        let delta = drag.delta(&camera, end).expect("增量可算");
        assert!(delta.rotate_axis.is_some());
        assert!(
            (delta.rotate_axis.unwrap().1 + 90.0).abs() < 1e-6,
            "屏幕顺时针 90° = 绕视向 -90°"
        );

        let sdrag = XformDrag::begin(&camera, &frame, GizmoMode::Scale, XformHandle::View, start)
            .expect("缩放拖动可建");
        let sdelta = sdrag
            .delta(
                &camera,
                [
                    frame.screen_origin[0] + 2.0 * VIEW_RING_RADIUS_PX,
                    frame.screen_origin[1],
                ],
            )
            .expect("增量可算");
        assert!((sdelta.scale[0] - 2.0).abs() < 1e-6);
        assert_eq!(sdelta.scale, [2.0; 3], "视向缩放均匀");
    }

    #[test]
    fn pick_handle_prefers_center_and_detects_axes() {
        let camera = camera();
        let frame = frame();
        assert_eq!(
            pick_handle(&camera, &frame, GizmoMode::Move, frame.screen_origin),
            Some(XformHandle::View)
        );
        let tip = frame.axis_tip_screen(&camera, 0).expect("X 端点可投影");
        assert_eq!(
            pick_handle(&camera, &frame, GizmoMode::Move, tip),
            Some(XformHandle::Axis(0))
        );
        assert_eq!(
            pick_handle(&camera, &frame, GizmoMode::Scale, tip),
            Some(XformHandle::Axis(0))
        );
    }

    #[test]
    fn plane_handle_moves_in_two_axes_and_scale_axis_is_ratio() {
        let camera = camera();
        let frame = frame();
        let corners = frame.plane_corners(0, 1);
        let center = [
            corners.iter().map(|p| p[0]).sum::<f64>() / 4.0,
            corners.iter().map(|p| p[1]).sum::<f64>() / 4.0,
            corners.iter().map(|p| p[2]).sum::<f64>() / 4.0,
        ];
        let screen = camera.project(center).expect("平面块中心可投影");
        assert_eq!(
            pick_handle(&camera, &frame, GizmoMode::Move, screen),
            Some(XformHandle::Plane(0, 1))
        );
        let drag = XformDrag::begin(
            &camera,
            &frame,
            GizmoMode::Move,
            XformHandle::Plane(0, 1),
            screen,
        )
        .expect("平面拖动可建");
        let delta = drag
            .delta(&camera, [screen[0] + 40.0, screen[1] - 25.0])
            .expect("增量可算");
        assert!(delta.translate[0].abs() > 0.01, "XY 平面应沿 X 平移");
        assert!(delta.translate[1].abs() > 0.01, "XY 平面应沿 Y 平移");
        assert!(delta.translate[2].abs() < 1e-6, "XY 平面不改 Z");

        let tip = frame.axis_tip_screen(&camera, 0).expect("X 端点可投影");
        let sdrag = XformDrag::begin(&camera, &frame, GizmoMode::Scale, XformHandle::Axis(0), tip)
            .expect("缩放拖动可建");
        let sdelta = sdrag
            .delta(&camera, [tip[0] + 40.0, tip[1]])
            .expect("增量可算");
        assert!(sdelta.scale[0] > 1.0, "沿 +X 拖应放大 X");
        assert!((sdelta.scale[1] - 1.0).abs() < 1e-6);
        assert!((sdelta.scale[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn rotate_axis_ring_matches_drag_angle() {
        let camera = camera();
        let frame = frame();
        let start = [
            frame.screen_origin[0],
            frame.screen_origin[1] + VIEW_RING_RADIUS_PX,
        ];
        let drag = XformDrag::begin(
            &camera,
            &frame,
            GizmoMode::Rotate,
            XformHandle::Axis(2),
            start,
        )
        .expect("Z 轴环拖动可建");
        let end = [
            frame.screen_origin[0] + VIEW_RING_RADIUS_PX,
            frame.screen_origin[1],
        ];
        let delta = drag.delta(&camera, end).expect("增量可算");
        let (axis, degrees) = delta.rotate_axis.expect("应绕 Z 轴旋转");
        assert_eq!(axis, [0.0, 0.0, 1.0]);
        assert!(
            (degrees - 90.0).abs() < 1e-3,
            "绕 +Z 从下方转到右侧约 +90°：{degrees}"
        );
    }
}
