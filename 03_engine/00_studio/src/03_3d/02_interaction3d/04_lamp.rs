// 代码风格鸿蒙化
// USD 未涉及：三维灯光把手（UsdLux 六种灯的屏幕外观 + 拾取 + 拖动），只认舞台 Model 的灯与视口相机。
//! 是什么：三维**灯光把手**（迁自 V2 `02_engine/3d/handle/lamp.rs` 与 `handle/geometry.rs` 的灯用零件）——
//!   - [`LampShape`]：UsdLux 六种灯（`Distant / Sphere / Rect / Disk / Cylinder / Dome`）+ `Shaping` 锥；
//!   - [`LampHandles`]：按 V2 灯把手口径生成世界空间折线段（方向环 / 放射线 / 行进虚线 / 发射锥 /
//!     三正交圆 / 柱面母线 / 穹顶圆），由 [`LightHandles::draw`] 投影成屏幕像素叠加层；
//!   - [`LightHandles`]：全部非穹顶灯都可拾取并拖动光源点（屏幕射线落在过光源、正对相机的平面上），
//!     穹顶灯只画环境球标、不拾取（无位置）。
//!
//! 参数和返回：`LampHandles::new(origin, shape, size)` / `.travel(dir)` / `.build_segments()`；
//!   `LightHandles::{new, is_dragging, pick, begin_drag, drag, end_drag, draw}`。
//! 一般用法：`if lamps.begin_drag(model, &camera, pointer) { … }` → `Move` 时 `lamps.drag(model, &camera, pointer)`。
//! 尺寸口径：`size` 是**世界长度**（方向环 / 发射虚线 / 锥的角度基准），`LightHandles::draw` 按
//!   相机深度把它换成屏幕恒定像素（`ViewCamera::world_per_pixel`）；面光 / 圆盘 / 柱面的长宽本身
//!   就是世界尺寸，只在缩得太小时抬到最小可见像素。

use geom23_contracts::base::{Point2D, Point3D, Vector3};
use geom23_image::buffer::ImageBuffer;
use geom23_image::overlay::Painter;
use geom23_math::vec2;
use geom23_scene3d::pick::closest_point_on_ray;

use crate::interaction3d::pick::ViewCamera;
use crate::stage::model::{LightItem, Model};
use crate::stage::types::{LightKind, Shaping, Vec3, Vec3Ops};

/// 灯光图标拾取半径（屏幕像素）。
pub const LAMP_SIZE_PX: f64 = 14.0;
/// 图标颜色（暖黄，线性直通像素）。
const LAMP_COLOR: [f32; 3] = [1.0, 0.82, 0.25];
/// 选中颜色（橙）。
const LAMP_SELECTED_COLOR: [f32; 3] = [1.0, 0.55, 0.15];

// ───────────────────── 灯把手外观常量（迁自 V2 `handle/style.rs`）─────────────────────

/// 灯圈分段数（32 段看不出折角）。
const LAMP_RING_SEGS: usize = 32;
/// 零尺寸兜底（世界长度）：USD 允许 `radius = 0`，给 1 cm 免得退化成一条线。
const SIZE_FLOOR: f64 = 0.01;
/// 平行光朝向圆半径（相对 `size`）。
const LAMP_RING_SCALE: f64 = 0.6;
/// 放射短线根数。
const LAMP_RAY_COUNT: usize = 8;
/// 放射短线起点 / 终点半径（相对 `size`）。
const LAMP_RAY_INNER: f64 = 0.75;
const LAMP_RAY_OUTER: f64 = 1.0;
/// 平行光行进虚线长度（相对 `size`）。
const LAMP_TRAVEL_SCALE: f64 = 2.4;
/// 平行光行进虚线「(亮, 灭)」段数。
const LAMP_TRAVEL_DASH: (usize, usize) = (8, 6);
/// 发射虚线画到离灯心多远（相对 `size`）。
const LAMP_EMIT_AT: f64 = 1.6;
/// 发射虚线「(亮, 灭)」段数。
const LAMP_EMIT_DASH: (usize, usize) = (6, 4);
/// 发射小锥高 / 底半径（相对 `size`）与棱数。
const LAMP_EMIT_CONE_LEN: f64 = 0.12;
const LAMP_EMIT_CONE_R: f64 = 0.05;
const LAMP_EMIT_CONE_SEGS: usize = 8;
/// 母线 / 辐条根数。
const LAMP_SPOKES: usize = 4;
/// `Shaping` 锥角合法区间（度）。
const LAMP_SHAPING_ANGLE_DEG: (f32, f32) = (1.0, 89.0);
/// 内锥角下限（度）。
const LAMP_SHAPING_INNER_MIN_DEG: f32 = 0.5;
/// 内锥（虚线）「(亮, 灭)」段数。
const LAMP_SHAPING_INNER_DASH: (usize, usize) = (8, 8);
/// 球光发射虚线长度（相对 `size`）与「(亮, 灭)」段数。
const LAMP_SHAPING_TRAVEL: f64 = 0.8;
const LAMP_SHAPING_TRAVEL_DASH: (usize, usize) = (4, 4);

/// 灯型（USD 六种灯 + `Shaping`；与 V2 `LampShape` 同形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LampShape {
    /// 平行光。`dir` 是**指向光源**的方向 `L`；光沿 `−dir` 行进。
    Distant {
        /// 指向光源的单位方向。
        dir: Vec3,
    },
    /// 球光（USD `SphereLight`）；`shaping` 给出锥形整形，有则画锥。
    Sphere {
        /// 发光球半径（米）。
        radius: f64,
        /// 锥形整形。
        shaping: Option<Shaping>,
    },
    /// 矩形面光（USD `RectLight`）；`width` / `height` 是**全长**。
    Rect {
        /// 发射方向（灯局部 −Z）。
        travel: Vec3,
        /// 全宽（米）。
        width: f64,
        /// 全高（米）。
        height: f64,
    },
    /// 圆盘面光（USD `DiskLight`）；`radius` 是圆盘半径。
    Disk {
        /// 发射方向。
        travel: Vec3,
        /// 圆盘半径（米）。
        radius: f64,
    },
    /// 柱面光（USD `CylinderLight`）；`radius` 柱半径、`height` 全长。
    Cylinder {
        /// 柱轴方向（灯局部 −Z）。
        travel: Vec3,
        /// 柱半径（米）。
        radius: f64,
        /// 柱全长（米）。
        height: f64,
    },
    /// 穹顶环境光（USD `DomeLight`）。
    Dome,
}

/// 一盏灯的把手（世界空间折线段 + 配色 / 选中 / 压暗状态）。
#[derive(Clone, Copy, Debug)]
pub struct LampHandles {
    /// 灯在世界里的位置。
    pub origin: Vec3,
    /// 形状。
    pub shape: LampShape,
    /// 基准世界长度（方向环 / 发射虚线 / 锥的角度基准）。
    pub size: f64,
    /// 球光 `Shaping` 锥的发射方向（默认局部 −Z；由 `travel` 设置）。
    pub travel: Vec3,
    /// 是否被选中（选中用橙，未选中用暖黄）。
    pub selected: bool,
    /// 压暗系数：1.0 = 原色。
    pub dim: f32,
}

impl LampHandles {
    /// 新建把手：`origin` 世界位置、`shape` 灯型、`size` 基准世界长度。
    #[must_use]
    pub const fn new(origin: Vec3, shape: LampShape, size: f64) -> Self {
        Self {
            origin,
            shape,
            size,
            travel: Vec3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            selected: false,
            dim: 1.0,
        }
    }

    /// 设置球光 `Shaping` 锥 / 跟随灯的发射方向。
    #[must_use]
    pub const fn travel(mut self, travel: Vec3) -> Self {
        self.travel = travel;
        self
    }

    /// 选中态。
    #[must_use]
    pub const fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    /// 面板关灯压暗。
    #[must_use]
    pub fn dimmed(mut self, on: bool) -> Self {
        self.dim = if on { 0.45 } else { 1.0 };
        self
    }

    /// 把手颜色（线性 RGB）。
    #[must_use]
    pub fn color(&self) -> [f32; 3] {
        let base = if self.selected {
            LAMP_SELECTED_COLOR
        } else {
            LAMP_COLOR
        };
        let d = self.dim.clamp(0.0, 1.0);
        [base[0] * d, base[1] * d, base[2] * d]
    }

    /// 按灯模型 + 相机生成把手：基准尺寸按相机深度折成世界长度（屏幕恒定图标）。
    #[must_use]
    pub fn from_light(light: &LightItem, camera: &ViewCamera) -> Self {
        let origin = light.position();
        let depth = camera.depth([origin.x, origin.y, origin.z]);
        let px = camera.world_per_pixel(depth).unwrap_or(SIZE_FLOOR);
        let fallback_travel = Vec3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let travel = light.travel().unwrap_or(fallback_travel);
        let shape = match light.kind() {
            LightKind::Distant => LampShape::Distant {
                dir: light.to_light().unwrap_or(Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                }),
            },
            LightKind::Sphere => LampShape::Sphere {
                radius: light.radius(),
                shaping: light.shaping(),
            },
            LightKind::Rect => LampShape::Rect {
                travel,
                width: light.width(),
                height: light.height(),
            },
            LightKind::Disk => LampShape::Disk {
                travel,
                radius: light.radius(),
            },
            LightKind::Cylinder => LampShape::Cylinder {
                travel,
                radius: light.radius(),
                height: light.height(),
            },
            LightKind::Dome => LampShape::Dome,
        };
        let size = match light.kind() {
            LightKind::Distant => px * LAMP_SIZE_PX,
            LightKind::Sphere => light.radius().max(px * 6.0),
            LightKind::Rect => px * 18.0,
            LightKind::Disk => light.radius().max(px * 18.0),
            LightKind::Cylinder => px * 18.0,
            LightKind::Dome => px * 16.0,
        };
        Self::new(origin, shape, size).travel(travel)
    }

    /// 发射方向箭头末端的世界坐标（选中后可拖它转向）：平行光是反向虚线端点，
    /// 矩形 / 圆盘 / 柱面是发射锥端，带 Shaping 的球光是 shaping 虚线端；球光无 shaping 与穹顶无箭头。
    #[must_use]
    pub fn direction_tip(&self) -> Option<Vec3> {
        if !(self.size.is_finite() && self.size > 0.0) {
            return None;
        }
        let s = self.size;
        let fallback = Vec3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let travel = normalize_or(self.travel, fallback);
        match self.shape {
            LampShape::Distant { dir } => {
                let d = normalize_or(
                    dir,
                    Vec3 {
                        x: 0.0,
                        y: 1.0,
                        z: 0.0,
                    },
                );
                Some(sub(self.origin, scale(d, LAMP_TRAVEL_SCALE * self.size)))
            }
            LampShape::Rect { .. } | LampShape::Disk { .. } | LampShape::Cylinder { .. } => {
                Some(add(self.origin, scale(travel, LAMP_EMIT_AT * s)))
            }
            LampShape::Sphere {
                shaping: Some(_), ..
            } => Some(add(self.origin, scale(travel, LAMP_SHAPING_TRAVEL * s))),
            LampShape::Sphere { shaping: None, .. } | LampShape::Dome => None,
        }
    }

    /// 出世界空间线段（只出线：灯是标注，不是实体）。
    #[must_use]
    pub fn build_segments(&self) -> Vec<(Vec3, Vec3)> {
        if !(self.size.is_finite() && self.size > 0.0) {
            return Vec::new();
        }
        let s = self.size;
        let o = self.origin;
        let mut out: Vec<(Vec3, Vec3)> = Vec::new();
        match self.shape {
            LampShape::Sphere { shaping, .. } => {
                // 球光：三张正交圆；带 Shaping 时再画锥（USD 的「聚光」）。
                for axis in axes() {
                    out.extend(ring(o, axis, s, LAMP_RING_SEGS));
                }
                if let Some(sh) = shaping {
                    let d = normalize_or(
                        self.travel,
                        Vec3 {
                            x: 0.0,
                            y: 0.0,
                            z: -1.0,
                        },
                    );
                    let len = s;
                    let (min_deg, max_deg) = LAMP_SHAPING_ANGLE_DEG;
                    let outer = sh.cone_angle_deg.clamp(min_deg, max_deg).to_radians();
                    let inner = sh
                        .inner_angle_deg()
                        .clamp(LAMP_SHAPING_INNER_MIN_DEG, sh.cone_angle_deg.max(0.5))
                        .to_radians();
                    let base = add(o, scale(d, len));
                    let r_out = len * f64::from(outer).tan();
                    let r_in = len * f64::from(inner).tan();
                    let (on, off) = LAMP_SHAPING_INNER_DASH;
                    out.extend(ring(base, d, r_out, LAMP_RING_SEGS));
                    out.extend(dashed_ring(base, d, r_in, LAMP_RING_SEGS, on, off));
                    let (u, v) = basis(d);
                    for i in 0..LAMP_SPOKES {
                        let t = i as f64 / LAMP_SPOKES as f64 * std::f64::consts::TAU;
                        let radial = add(scale(u, t.cos()), scale(v, t.sin()));
                        out.push((o, add(base, scale(radial, r_out))));
                    }
                    let (on, off) = LAMP_SHAPING_TRAVEL_DASH;
                    out.extend(dashes(
                        o,
                        add(o, scale(d, LAMP_SHAPING_TRAVEL * s)),
                        on,
                        off,
                    ));
                }
            }
            LampShape::Distant { dir } => {
                let d = normalize_or(
                    dir,
                    Vec3 {
                        x: 0.0,
                        y: 1.0,
                        z: 0.0,
                    },
                );
                out.extend(ring(o, d, LAMP_RING_SCALE * s, LAMP_RING_SEGS));
                let (u, v) = basis(d);
                for i in 0..LAMP_RAY_COUNT {
                    let t = i as f64 / LAMP_RAY_COUNT as f64 * std::f64::consts::TAU;
                    let ray = add(scale(u, t.cos()), scale(v, t.sin()));
                    out.push((
                        add(o, scale(ray, LAMP_RAY_INNER * s)),
                        add(o, scale(ray, LAMP_RAY_OUTER * s)),
                    ));
                }
                let (on, off) = LAMP_TRAVEL_DASH;
                out.extend(dashes(o, sub(o, scale(d, LAMP_TRAVEL_SCALE * s)), on, off));
            }
            LampShape::Rect {
                travel,
                width,
                height,
            } => {
                // USD 规范要求：RectLight 沿局部 −Z 发射（`travel`），`width`/`height` 为全长。
                let d = normalize_or(
                    travel,
                    Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: -1.0,
                    },
                );
                let (u, v) = basis(d);
                let hu = (width * 0.5).max(SIZE_FLOOR);
                let hv = (height * 0.5).max(SIZE_FLOOR);
                let corners = [
                    sub(sub(o, scale(u, hu)), scale(v, hv)),
                    sub(add(o, scale(u, hu)), scale(v, hv)),
                    add(add(o, scale(u, hu)), scale(v, hv)),
                    add(sub(o, scale(u, hu)), scale(v, hv)),
                ];
                for i in 0..4 {
                    out.push((corners[i], corners[(i + 1) % 4]));
                }
                out.extend(emit_arrow(o, d, s));
            }
            LampShape::Disk { travel, radius } => {
                let d = normalize_or(
                    travel,
                    Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: -1.0,
                    },
                );
                let r = radius.max(SIZE_FLOOR);
                out.extend(ring(o, d, r, LAMP_RING_SEGS));
                out.extend(emit_arrow(o, d, s));
            }
            LampShape::Cylinder {
                travel,
                radius,
                height,
            } => {
                let d = normalize_or(
                    travel,
                    Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: -1.0,
                    },
                );
                let r = radius.max(SIZE_FLOOR);
                let h = height.max(SIZE_FLOOR);
                let a = sub(o, scale(d, h * 0.5));
                let b = add(o, scale(d, h * 0.5));
                out.extend(ring(a, d, r, LAMP_RING_SEGS));
                out.extend(ring(b, d, r, LAMP_RING_SEGS));
                let (u, v) = basis(d);
                for i in 0..LAMP_SPOKES {
                    let t = i as f64 / LAMP_SPOKES as f64 * std::f64::consts::TAU;
                    let offset = scale(add(scale(u, t.cos()), scale(v, t.sin())), r);
                    out.push((add(a, offset), add(b, offset)));
                }
            }
            LampShape::Dome => {
                // 环境穹顶：三张正交圆（与球光同一个读法）。
                for axis in axes() {
                    out.extend(ring(o, axis, s, LAMP_RING_SEGS));
                }
            }
        }
        out
    }
}

/// 三个世界轴（Y 上右手系）。
fn axes() -> [Vec3; 3] {
    [
        Vec3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        },
        Vec3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        },
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
    ]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    a.add(b)
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    a.sub(b)
}

fn scale(v: Vec3, s: f64) -> Vec3 {
    Vec3 {
        x: v.x * s,
        y: v.y * s,
        z: v.z * s,
    }
}

fn normalize_or(v: Vec3, fallback: Vec3) -> Vec3 {
    v.normalize().unwrap_or(fallback)
}

/// `[f64; 3]` 折返：点 / 向量在契约层都是三标量结构，只在 SDK 签名处转成 `Vector3`。
fn as_vector(v: Vec3) -> Vector3 {
    Vector3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

fn as_point(v: Vector3) -> Vec3 {
    Vec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// 与 `axis` 正交的一对单位向量（公式归 SDK `geom23_scene3d::gizmo::orthonormal_basis`）。
fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let (u, v) = geom23_scene3d::gizmo::orthonormal_basis(as_vector(axis));
    (as_point(u), as_point(v))
}

/// 绕 `axis` 的整圈折线（SDK `geom23_scene3d::gizmo::ring_segments`）。
fn ring(center: Vec3, axis: Vec3, radius: f64, segs: usize) -> Vec<(Vec3, Vec3)> {
    geom23_scene3d::gizmo::ring_segments(center, as_vector(axis), radius, segs, 1, 0)
}

/// 虚线环（`off = 0` 即实线；SDK `geom23_scene3d::gizmo::ring_segments`）。
fn dashed_ring(
    center: Vec3,
    axis: Vec3,
    radius: f64,
    segs: usize,
    on: usize,
    off: usize,
) -> Vec<(Vec3, Vec3)> {
    geom23_scene3d::gizmo::ring_segments(center, as_vector(axis), radius, segs, on, off)
}

/// 等距虚线（SDK `geom23_scene3d::gizmo::dashed_segment`）。
fn dashes(a: Vec3, b: Vec3, on: usize, off: usize) -> Vec<(Vec3, Vec3)> {
    geom23_scene3d::gizmo::dashed_segment(a, b, on, off)
}

/// 线锥（底面圆 + 母线；SDK `geom23_scene3d::gizmo::cone_segments`）。
fn cone(base: Vec3, dir: Vec3, len: f64, radius: f64, segs: usize) -> Vec<(Vec3, Vec3)> {
    geom23_scene3d::gizmo::cone_segments(base, as_vector(dir), len, radius, segs)
}

/// 发射方向：虚线 + 末端小锥（指向 `d`，尺寸随 `s` 走）。
fn emit_arrow(origin: Vec3, d: Vec3, s: f64) -> Vec<(Vec3, Vec3)> {
    let (on, off) = LAMP_EMIT_DASH;
    let emit = add(origin, scale(d, LAMP_EMIT_AT * s));
    let mut lines = dashes(origin, emit, on, off);
    let len = LAMP_EMIT_CONE_LEN * s;
    lines.extend(cone(
        sub(emit, scale(d, len)),
        d,
        len,
        LAMP_EMIT_CONE_R * s,
        LAMP_EMIT_CONE_SEGS,
    ));
    lines
}

/// 拖灯模式：拖光源点平移 / 拖发射方向箭头转向。
#[derive(Clone, Copy, Debug, PartialEq)]
enum LampDragKind {
    Position,
    Rotate,
}

/// 拖灯快照：灯下标、模式、起始光源点、起始屏幕射线命中点（过光源正对相机的平面）。
#[derive(Clone, Copy, Debug)]
struct LampDrag {
    index: usize,
    kind: LampDragKind,
    start_pos: Vec3,
    start_hit: [f64; 3],
    last: Vec3,
}

/// 三维灯光把手：画六种灯把手 + 拾取 + 拖动光源点 / 转向 + 选中态 / 关灯压暗。
#[derive(Clone, Debug, Default)]
pub struct LightHandles {
    drag: Option<LampDrag>,
    selected: Option<usize>,
    dimmed: Vec<bool>,
}

impl LightHandles {
    /// 新建（无拖动）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 是否正在拖灯。
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// 拾取：返回屏幕距离最近且在图标半径内的非穹顶灯下标（六种灯全部可点）。
    #[must_use]
    pub fn pick(model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (index, light) in model.lights().iter().enumerate() {
            if light.is_dome() {
                continue;
            }
            let position = light.position();
            let Some(screen) = camera.project([position.x, position.y, position.z]) else {
                continue;
            };
            let distance = vec2::distance(
                Point2D {
                    x: screen[0],
                    y: screen[1],
                },
                Point2D {
                    x: pointer[0],
                    y: pointer[1],
                },
            );
            if distance <= LAMP_SIZE_PX {
                let closer = match best {
                    None => true,
                    Some((_, d)) => distance < d,
                };
                if closer {
                    best = Some((index, distance));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    /// 射线 `origin + dir·t` 上离 `point` 最近的点：公式归 SDK `closest_point_on_ray`，这里只折数组。
    fn ray_plane_hit(origin: [f64; 3], dir: [f64; 3], point: Vec3) -> [f64; 3] {
        let hit = closest_point_on_ray(
            Point3D {
                x: origin[0],
                y: origin[1],
                z: origin[2],
            },
            Vector3 {
                x: dir[0],
                y: dir[1],
                z: dir[2],
            },
            Point3D {
                x: point.x,
                y: point.y,
                z: point.z,
            },
        );
        [hit.x, hit.y, hit.z]
    }

    /// 选中态（点击灯图标 / 点空白清除）。
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 设置选中灯（`None` = 取消选灯）。
    pub fn set_selected(&mut self, index: Option<usize>) {
        self.selected = index;
    }

    /// 这盏灯的把手是否压暗（关灯压暗：颜色乘 0.45；灯本身仍参与渲染）。
    #[must_use]
    pub fn is_dimmed(&self, index: usize) -> bool {
        self.dimmed.get(index).copied().unwrap_or(false)
    }

    /// 设置某盏灯的把手压暗开关。
    pub fn set_dimmed(&mut self, index: usize, on: bool) {
        if self.dimmed.len() <= index {
            self.dimmed.resize(index + 1, false);
        }
        self.dimmed[index] = on;
    }

    /// 切换某盏灯的把手压暗开关，返回切换后的状态（`true` = 已压暗）。
    pub fn toggle_dimmed(&mut self, index: usize) -> bool {
        let next = !self.is_dimmed(index);
        self.set_dimmed(index, next);
        next
    }

    /// 按下：已选中灯的方向箭头优先（进入转向拖动）；否则压中灯图标进入位置拖动并选中它。
    pub fn begin_drag(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool {
        // ① 已选中灯的发射方向箭头：拖动转向（只改朝向，保持光源点与照向距离）。
        if let Some(index) = self.selected {
            if let Some(light) = model.lights().get(index) {
                let lamp = LampHandles::from_light(light, camera)
                    .selected(true)
                    .dimmed(self.is_dimmed(index));
                if let Some(tip) = lamp.direction_tip() {
                    if let Some(screen) = camera.project([tip.x, tip.y, tip.z]) {
                        let distance = vec2::distance(
                            Point2D {
                                x: screen[0],
                                y: screen[1],
                            },
                            Point2D {
                                x: pointer[0],
                                y: pointer[1],
                            },
                        );
                        if distance <= LAMP_SIZE_PX {
                            let start_pos = light.position();
                            self.drag = Some(LampDrag {
                                index,
                                kind: LampDragKind::Rotate,
                                start_pos,
                                start_hit: [0.0; 3],
                                last: light.travel().unwrap_or(Vec3 {
                                    x: 0.0,
                                    y: 0.0,
                                    z: -1.0,
                                }),
                            });
                            return true;
                        }
                    }
                }
            }
        }
        // ② 灯图标：选中它并开始拖光源点。
        let Some(index) = Self::pick(model, camera, pointer) else {
            return false;
        };
        let Some(light) = model.lights().get(index) else {
            return false;
        };
        self.selected = Some(index);
        let start_pos = light.position();
        let (origin, dir) = camera.screen_ray(pointer[0], pointer[1]);
        let start_hit = Self::ray_plane_hit(origin, dir, start_pos);
        self.drag = Some(LampDrag {
            index,
            kind: LampDragKind::Position,
            start_pos,
            start_hit,
            last: start_pos,
        });
        true
    }

    /// 拖到 `pointer`：位置模式把屏幕射线平面位移加到起始光源点；转向模式把光源点指向屏幕射线
    /// 最近点的方向写回模型（照向距离不变）。返回本次是否改变了模型。
    pub fn drag(&mut self, model: &mut Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool {
        let Some(drag) = self.drag.as_ref().copied() else {
            return false;
        };
        let (origin, dir) = camera.screen_ray(pointer[0], pointer[1]);
        match drag.kind {
            LampDragKind::Position => {
                let hit = Self::ray_plane_hit(origin, dir, drag.start_pos);
                let next = Vec3::new(
                    drag.start_pos.x + (hit[0] - drag.start_hit[0]),
                    drag.start_pos.y + (hit[1] - drag.start_hit[1]),
                    drag.start_pos.z + (hit[2] - drag.start_hit[2]),
                );
                if drag.last == next {
                    return false;
                }
                if let Some(active) = self.drag.as_mut() {
                    active.last = next;
                }
                model.set_light_position(drag.index, next)
            }
            LampDragKind::Rotate => {
                let hit = Self::ray_plane_hit(origin, dir, drag.start_pos);
                let Some(unit) = Vec3::new(
                    hit[0] - drag.start_pos.x,
                    hit[1] - drag.start_pos.y,
                    hit[2] - drag.start_pos.z,
                )
                .normalize() else {
                    return false;
                };
                let travel = Vec3::new(unit.x, unit.y, unit.z);
                if drag.last == travel {
                    return false;
                }
                if !model.set_light_travel(drag.index, travel) {
                    return false;
                }
                if let Some(active) = self.drag.as_mut() {
                    active.last = travel;
                }
                true
            }
        }
    }

    /// 松开：结束拖灯。
    pub fn end_drag(&mut self) {
        self.drag = None;
    }

    /// 落笔：给每盏灯画屏幕像素把手（六种灯按 V2 灯把手外形投影；穹顶灯画三正交圆）。
    pub fn draw(&self, target: &mut ImageBuffer, camera: &ViewCamera, model: &Model) {
        let mut painter = Painter::new();
        for (index, light) in model.lights().iter().enumerate() {
            let lamp = LampHandles::from_light(light, camera)
                .selected(self.selected == Some(index))
                .dimmed(self.is_dimmed(index));
            let rgb = lamp.color();
            for (from, to) in lamp.build_segments() {
                let Some(a) = camera.project([from.x, from.y, from.z]) else {
                    continue;
                };
                let Some(b) = camera.project([to.x, to.y, to.z]) else {
                    continue;
                };
                painter.line(a, b, rgb);
            }
            // 中心小方块充当拾取锚点（面光 / 圆盘 / 柱面也有明确的“点得中”位置）。
            if !light.is_dome() {
                let origin = light.position();
                if let Some(center) = camera.project([origin.x, origin.y, origin.z]) {
                    painter.square(center, 3.0, rgb);
                }
            }
        }
        painter.flush(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview};
    use crate::stage::Stage;
    use geom23_scene3d::orbit::Orbit;

    #[test]
    fn ray_plane_hit_keeps_light_under_pointer_depth() {
        let origin = [0.0, 0.0, 0.0];
        let dir = [0.0, 0.0, -1.0];
        let point = Vec3::new(1.0, 2.0, -5.0);
        let hit = LightHandles::ray_plane_hit(origin, dir, point);
        // 过光源、正对相机的平面与射线交点在 z=-5（深度保持），x/y 取射线穿过该深度的位置。
        assert!((hit[0]).abs() < 1e-9 && (hit[1]).abs() < 1e-9 && (hit[2] + 5.0).abs() < 1e-9);
    }

    #[test]
    fn camera_projects_origin_center_and_lamp_icon_lands_in_buffer() {
        let orbit = Orbit::new(Vec3::new(0.0, 0.0, 0.0), 6.0, 0.0, 0.0, 60.0);
        let camera = ViewCamera::from_orbit(&orbit, 320.0, 240.0).expect("相机");
        let screen = camera.project([0.0, 0.0, 0.0]).expect("中心可投影");
        assert!((screen[0] - 160.0).abs() < 1e-6 && (screen[1] - 120.0).abs() < 1e-6);
        let model = six_light_model();
        let mut image = ImageBuffer::new(geom23_image::buffer::ImageDesc::new(
            geom23_contracts::base::Extent2D {
                width: 320,
                height: 240,
            },
            geom23_image::layout::ChannelLayout::Rgba,
            geom23_image::mode::BitDepth::F32,
        ));
        LightHandles::new().draw(&mut image, &camera, &model);
        let lit = (0..image.height())
            .flat_map(|y| (0..image.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| image.pixel(x, y).is_some_and(|p| p[0] > 0.5))
            .count();
        assert!(lit > 20, "六种灯把手应画出像素：{lit}");
    }

    fn six_light_model() -> Model {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        cube.material.bind("M");
        let key = stage.light("Key", Light::distant(0.53));
        key.edit.translate(3.0, 4.0, 5.0);
        key.edit.look_at(Vec3::ZERO);
        let bulb = stage.light(
            "Bulb",
            Light::sphere(0.25).shaping(Shaping {
                cone_angle_deg: 30.0,
                cone_softness: 0.2,
                focus: None,
            }),
        );
        bulb.edit.translate(-2.0, 1.5, 2.0);
        bulb.edit.look_at(Vec3::ZERO);
        let softbox = stage.light("Softbox", Light::rect(1.4, 1.0));
        softbox.edit.translate(-1.9, 1.5, 1.9);
        softbox.edit.look_at(Vec3::ZERO);
        let disk = stage.light("Disk", Light::disk(0.5));
        disk.edit.translate(1.5, 0.5, 2.0);
        disk.edit.look_at(Vec3::ZERO);
        let tube = stage.light("Tube", Light::cylinder(0.08, 1.2));
        tube.edit.translate(0.0, 2.2, 0.0);
        tube.edit.look_at(Vec3::ZERO);
        let _dome = stage.light("Dome", Light::dome());
        let cam = stage.camera("Cam", Camera::perspective(60.0, 0.1, 100.0));
        cam.edit.translate(0.0, 0.0, 8.0);
        cam.edit.look_at(Vec3::ZERO);
        stage.build().expect("六灯舞台可建")
    }

    #[test]
    fn all_six_lamp_shapes_emit_segments_and_sphere_shaping_adds_cone() {
        let origin = Vec3::ZERO;
        let plain = LampHandles::new(
            origin,
            LampShape::Sphere {
                radius: 0.4,
                shaping: None,
            },
            0.5,
        );
        let shaped = LampHandles::new(
            origin,
            LampShape::Sphere {
                radius: 0.4,
                shaping: Some(Shaping {
                    cone_angle_deg: 30.0,
                    cone_softness: 0.25,
                    focus: None,
                }),
            },
            0.5,
        );
        assert!(plain.build_segments().len() >= 96, "三张正交圆");
        assert!(
            shaped.build_segments().len() > plain.build_segments().len(),
            "带 Shaping 要额外画锥"
        );
        let shapes = [
            LampShape::Distant {
                dir: Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
            },
            LampShape::Rect {
                travel: Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                width: 1.0,
                height: 0.6,
            },
            LampShape::Disk {
                travel: Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                radius: 0.4,
            },
            LampShape::Cylinder {
                travel: Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                radius: 0.1,
                height: 1.0,
            },
            LampShape::Dome,
        ];
        for shape in shapes {
            let segments = LampHandles::new(origin, shape, 0.5).build_segments();
            assert!(!segments.is_empty(), "{shape:?} 应画出手柄线");
            assert!(segments
                .iter()
                .all(|(a, b)| { [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|v| v.is_finite()) }));
        }
    }

    #[test]
    fn pick_and_drag_reach_rect_and_sphere_lights() {
        let mut model = six_light_model();
        let orbit = Orbit::new(Vec3::ZERO, 8.0, 0.0, 0.0, 60.0);
        let camera = ViewCamera::from_orbit(&orbit, 640.0, 480.0).expect("相机");
        let rect_index = model
            .lights()
            .iter()
            .position(|light| light.kind() == LightKind::Rect)
            .expect("有矩形灯");
        let position = model.lights()[rect_index].position();
        let screen = camera
            .project([position.x, position.y, position.z])
            .expect("矩形灯可投影");
        assert_eq!(
            LightHandles::pick(&model, &camera, screen),
            Some(rect_index)
        );
        let mut handles = LightHandles::new();
        assert!(handles.begin_drag(&model, &camera, screen));
        assert!(handles.is_dragging());
        assert!(handles.drag(&mut model, &camera, [screen[0] + 20.0, screen[1]]));
        assert_ne!(model.lights()[rect_index].position(), position);
        handles.end_drag();
        assert!(!handles.is_dragging());

        let sphere_index = model
            .lights()
            .iter()
            .position(|light| light.kind() == LightKind::Sphere)
            .expect("有球灯");
        let position = model.lights()[sphere_index].position();
        let screen = camera
            .project([position.x, position.y, position.z])
            .expect("球灯可投影");
        assert_eq!(
            LightHandles::pick(&model, &camera, screen),
            Some(sphere_index)
        );
        let dome = model
            .lights()
            .iter()
            .position(|light| light.is_dome())
            .expect("有穹顶灯");
        assert!(model.lights()[dome].is_dome());
        assert!(!model.set_light_position(dome, Vec3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn selected_lamp_arrow_drag_rotates_keeps_distance_and_dims_handle() {
        let mut model = six_light_model();
        let orbit = Orbit::new(Vec3::ZERO, 8.0, 0.0, 0.0, 60.0);
        let camera = ViewCamera::from_orbit(&orbit, 640.0, 480.0).expect("相机");
        let rect_index = model
            .lights()
            .iter()
            .position(|light| light.kind() == LightKind::Rect)
            .expect("有矩形灯");
        let mut handles = LightHandles::new();
        handles.set_selected(Some(rect_index));
        assert_eq!(handles.selected(), Some(rect_index));

        let light = &model.lights()[rect_index];
        let before_pos = light.position();
        let before_dir = light.travel().expect("矩形灯有朝向");
        let before_dist = light.look_at.sub(before_pos).length();
        let arrow = LampHandles::from_light(light, &camera)
            .direction_tip()
            .expect("矩形灯有发射方向箭头");
        let screen = camera
            .project([arrow.x, arrow.y, arrow.z])
            .expect("箭头可投影");
        assert!(
            handles.begin_drag(&model, &camera, screen),
            "压中箭头开始转向拖动"
        );
        assert!(handles.is_dragging());
        assert!(
            handles.drag(&mut model, &camera, [screen[0] + 48.0, screen[1]]),
            "转向拖动应写回朝向"
        );
        handles.end_drag();
        let after = &model.lights()[rect_index];
        assert_eq!(after.position(), before_pos, "转向不改光源点");
        let after_dir = after.travel().expect("转向后仍可归一化");
        assert_ne!(after_dir, before_dir, "拖动箭头改变发射方向");
        let after_dist = after.look_at.sub(after.position()).length();
        assert!(
            (after_dist - before_dist).abs() < 1e-6,
            "照向距离保持不变：{after_dist} vs {before_dist}"
        );

        // 选中 + 压暗配色：压暗后 RGB 各通道都更暗。
        let lit = LampHandles::from_light(after, &camera).selected(true);
        assert!(!handles.is_dimmed(rect_index), "默认不压暗");
        assert!(handles.toggle_dimmed(rect_index), "切换后进入压暗");
        assert!(handles.is_dimmed(rect_index));
        let dimmed = lit.dimmed(true);
        for channel in 0..3 {
            assert!(dimmed.color()[channel] < lit.color()[channel]);
        }
        assert!(!handles.toggle_dimmed(rect_index), "再切回复原");
        assert!(!handles.is_dimmed(rect_index));
    }
}
