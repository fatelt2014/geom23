// 代码风格鸿蒙化
// USD 未涉及：本模块只吃已折好的几何灯参数（中心 / 发射方向 / 尺寸 / 颜色），不读写 USD。
//! 物理灯 NEE 采样（迁自 V2 `03_product/renderer/raytrace/render/raytrace/light.rs`）：
//! - `SphereLight` 按 V2 口径作发光球心处的 delta 点光（`L_e / d²` 衰减，delta 阴影单射线），
//!   可挂 `LightCone`（USD `Shaping` 锥外直接拒，与 V2 `Lamp::sample` 的 `Sphere` 分支同式）；
//! - `RectLight` / `DiskLight` / `CylinderLight` 按面积均匀采样，返回立体角 pdf
//!   `d² / (A·cos_l)`，`radiance / pdf` 即该样本的辐照度系数（积分归一到 `1`）；
//!   `CylinderLight` 只在朝向着色点的可见弧 `|φ| < arccos(r / D)` 上采样（与 V2 同口径）。
//!
//! 方向约定：`travel` 是灯的发射方向（局部 −Z，由引擎 `(照向点 − 位置)` 归一给出）；
//! 颜色与强度已由引擎按 V3 光色刻度预乘进 `color`（线性、非预乘）。

use geom23_contracts::base::{Color4, Point3D, Vector3};
use geom23_math::mat::{cross, dot, length, normalize};

/// 数值容差（与 V2 `light.rs` 中的最小尺寸 / 距离阈值同量级）。
const EPSILON: f64 = 1.0e-4;
/// 距离平方过小判为退化（与 V2 `dist2 < 1e-8` 同口径）。
const MIN_DIST2: f64 = 1.0e-8;

/// 锥形整形（USD `Shaping`；迁自 V2 `Lamp::sample` 的锥外拒光口径）：只要外锥半角余弦。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightCone {
    /// 外锥半角（度）；V2 取 `max(0.01°)` 再求余弦。
    pub cone_angle_deg: f64,
}

impl LightCone {
    /// 由外锥半角（度）构造。
    #[must_use]
    pub const fn new(cone_angle_deg: f64) -> Self {
        Self { cone_angle_deg }
    }

    /// 外锥半角余弦（角度夹到 `0.01°..=180°`）。
    #[must_use]
    pub fn outer_cos(&self) -> f64 {
        self.cone_angle_deg.clamp(0.01, 180.0).to_radians().cos()
    }
}

/// 物理灯的形状与位姿（只列需要采样的几何量；穹顶灯与平行光不进本表）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AreaLightKind {
    /// 球光：`center` 为球心，`radius` 仅作元数据（按 V2 口径作 delta 点光），`travel` 供 Shaping 锥。
    Sphere {
        /// 发光球心。
        center: Point3D,
        /// 发光球半径（米）。
        radius: f64,
        /// 灯的发射方向（局部 −Z，已归一）。
        travel: Vector3,
    },
    /// 矩形面光：`center` 中心、`travel` 发射方向（面法线）、`width`/`height` 为两条全长（米）。
    Rect {
        /// 面光中心。
        center: Point3D,
        /// 灯面法线 / 发射方向（已归一）。
        travel: Vector3,
        /// 全宽（米）。
        width: f64,
        /// 全高（米）。
        height: f64,
    },
    /// 圆盘面光：`center` 中心、`travel` 发射方向（盘法线）、`radius` 圆盘半径（米）。
    Disk {
        /// 圆盘中心。
        center: Point3D,
        /// 圆盘法线 / 发射方向（已归一）。
        travel: Vector3,
        /// 圆盘半径（米）。
        radius: f64,
    },
    /// 柱面光：`center` 中心、`travel` 柱轴方向、`radius` 半径、`height` 全长（米），从侧面发射。
    Cylinder {
        /// 柱中心。
        center: Point3D,
        /// 柱轴方向（已归一）。
        travel: Vector3,
        /// 柱半径（米）。
        radius: f64,
        /// 柱全长（米）。
        height: f64,
    },
}

/// 一盏物理灯（颜色 / 强度已折进 `color`；`diffuse`/`specular` 为 USD 两瓣权重，默认 1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaLight {
    /// 形状与位姿。
    pub kind: AreaLightKind,
    /// 线性光色 × 有效强度 × 引擎光色刻度（非预乘）。
    pub color: Color4,
    /// USD `inputs:diffuse` 直接光漫反射瓣权重。
    pub diffuse: f64,
    /// USD `inputs:specular` 直接光镜面瓣权重。
    pub specular: f64,
    /// USD `Shaping` 锥（仅球光按 V2 口径硬拒锥外方向；`None` = 不收缩）。
    pub shaping: Option<LightCone>,
}

/// 一次灯采样（NEE 用）：从着色点朝 `direction` 走到灯。
///
/// - 面光：`radiance` 是灯面辐射亮度 `L_e`，`pdf` 是立体角密度 `d² / (A·cos_l)`，直接光系数取
///   `radiance / pdf`；
/// - 球光（delta 点光）：`radiance` 已含 `1/d²` 衰减，`pdf = 1`、`delta = true`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaLightSample {
    /// 从着色点指向灯的单位方向。
    pub direction: Vector3,
    /// 到灯（采样点 / 球心）的距离（米）。
    pub distance: f64,
    /// 是否 delta 灯（球光：无立体角 pdf，阴影单射线）。
    pub delta: bool,
    /// 立体角 pdf（面光 `d² / (A·cos_l)`；球光为 1）。
    pub pdf: f64,
    /// 灯的辐射亮度（球光已除 `d²`；面光为 `L_e`）。
    pub radiance: [f64; 3],
}

impl AreaLight {
    /// 由灯色（已乘强度与光色刻度）取 RGB 数组。
    fn rgb(&self) -> [f64; 3] {
        [
            f64::from(self.color.r),
            f64::from(self.color.g),
            f64::from(self.color.b),
        ]
    }

    /// 从着色点 `origin` 按随机数 `xi∈[0,1)²` 采一次灯。
    ///
    /// 返回 `None`：灯与着色点退化重合、灯背面（`cos_l ≤ 0`）、球光在 Shaping 锥外、
    /// 或（柱面光）着色点在柱截面内 / 落在不可见弧段。
    #[must_use]
    pub fn sample(&self, origin: Point3D, xi: [f64; 2]) -> Option<AreaLightSample> {
        let radiance = self.rgb();
        match self.kind {
            AreaLightKind::Sphere {
                center,
                radius: _,
                travel,
            } => {
                let (to_light, dist2) = direction_and_dist2(origin, center)?;
                let dir = normalize(to_light)?;
                if let Some(cone) = self.shaping {
                    let axis = normalize(negate(travel))?;
                    if dot(dir, axis) < cone.outer_cos() {
                        return None;
                    }
                }
                let atten = 1.0 / dist2;
                Some(AreaLightSample {
                    direction: dir,
                    distance: dist2.sqrt(),
                    delta: true,
                    pdf: 1.0,
                    radiance: radiance.map(|channel| channel * atten),
                })
            }
            AreaLightKind::Rect {
                center,
                travel,
                width,
                height,
            } => {
                let axis = normalize(travel)?;
                let (tangent, bitangent) = orthonormal_basis(axis)?;
                let w = width.max(EPSILON);
                let h = height.max(EPSILON);
                let point = add_vec(
                    center,
                    add(
                        scale(tangent, (xi[0].clamp(0.0, 1.0) - 0.5) * w),
                        scale(bitangent, (xi[1].clamp(0.0, 1.0) - 0.5) * h),
                    ),
                );
                area_sample(origin, point, negate(axis), w * h, radiance)
            }
            AreaLightKind::Disk {
                center,
                travel,
                radius,
            } => {
                let axis = normalize(travel)?;
                let (tangent, bitangent) = orthonormal_basis(axis)?;
                let r = radius.max(EPSILON);
                let rho = xi[0].clamp(0.0, 1.0).sqrt() * r;
                let phi = core::f64::consts::TAU * xi[1];
                let point = add_vec(
                    center,
                    add(
                        scale(tangent, rho * phi.cos()),
                        scale(bitangent, rho * phi.sin()),
                    ),
                );
                area_sample(
                    origin,
                    point,
                    negate(axis),
                    core::f64::consts::PI * r * r,
                    radiance,
                )
            }
            AreaLightKind::Cylinder {
                center,
                travel,
                radius,
                height,
            } => {
                let axis = normalize(travel)?;
                let r = radius.max(EPSILON);
                let h = height.max(EPSILON);
                let (axis, u, w, axis_dist) = cylinder_frame(center, origin, axis);
                if axis_dist <= r {
                    return None;
                }
                let phi_max = (r / axis_dist).clamp(-1.0, 1.0).acos();
                let phi = (xi[0].clamp(0.0, 1.0) - 0.5) * 2.0 * phi_max;
                let radial = normalize(add(
                    scale(u, phi.cos()),
                    scale(w, phi.sin()),
                ))?;
                let along = (xi[1].clamp(0.0, 1.0) - 0.5) * h;
                let point = add_vec(center, add(scale(axis, along), scale(radial, r)));
                area_sample(origin, point, negate(radial), 2.0 * r * phi_max * h, radiance)
            }
        }
    }

    /// 从着色点 `origin` 朝 `direction` 命中灯的立体角 pdf（面光同式反算；球光为 0）。
    #[must_use]
    pub fn pdf(&self, origin: Point3D, direction: Vector3) -> f64 {
        let dir = match normalize(direction) {
            Some(dir) => dir,
            None => return 0.0,
        };
        match self.kind {
            AreaLightKind::Sphere { .. } => 0.0,
            AreaLightKind::Rect {
                center,
                travel,
                width,
                height,
            } => {
                let Some(axis) = normalize(travel) else {
                    return 0.0;
                };
                let (tangent, bitangent) = match orthonormal_basis(axis) {
                    Some(basis) => basis,
                    None => return 0.0,
                };
                let cos_l = dot(negate(axis), dir);
                if cos_l <= 0.0 {
                    return 0.0;
                }
                let denom = dot(dir, axis);
                if denom.abs() < 1.0e-6 {
                    return 0.0;
                }
                let t = dot(sub_point(center, origin), axis) / denom;
                if t <= 0.0 {
                    return 0.0;
                }
                let hit = add_vec(origin, scale(dir, t));
                let du = dot(sub_point(hit, center), tangent);
                let dv = dot(sub_point(hit, center), bitangent);
                let w = width.max(EPSILON);
                let h = height.max(EPSILON);
                if du.abs() > w * 0.5 || dv.abs() > h * 0.5 {
                    return 0.0;
                }
                t * t / ((w * h) * cos_l)
            }
            AreaLightKind::Disk {
                center,
                travel,
                radius,
            } => {
                let Some(axis) = normalize(travel) else {
                    return 0.0;
                };
                let cos_l = dot(negate(axis), dir);
                if cos_l <= 0.0 {
                    return 0.0;
                }
                let denom = dot(dir, axis);
                if denom.abs() < 1.0e-6 {
                    return 0.0;
                }
                let t = dot(sub_point(center, origin), axis) / denom;
                if t <= 0.0 {
                    return 0.0;
                }
                let hit = add_vec(origin, scale(dir, t));
                let r = radius.max(EPSILON);
                if length(sub_point(hit, center)) > r {
                    return 0.0;
                }
                t * t / ((core::f64::consts::PI * r * r) * cos_l)
            }
            AreaLightKind::Cylinder {
                center,
                travel,
                radius,
                height,
            } => {
                let Some(axis_raw) = normalize(travel) else {
                    return 0.0;
                };
                let r = radius.max(EPSILON);
                let h = height.max(EPSILON);
                let (axis, _, _, axis_dist) = cylinder_frame(center, origin, axis_raw);
                if axis_dist <= r {
                    return 0.0;
                }
                let phi_max = (r / axis_dist).clamp(-1.0, 1.0).acos();
                let offset = sub_point(origin, center);
                let origin_axial = dot(offset, axis);
                let origin_perp = sub(offset, scale(axis, origin_axial));
                let dir_axial = dot(dir, axis);
                let dir_perp = sub(dir, scale(axis, dir_axial));
                let aa = dot(dir_perp, dir_perp);
                if aa < 1.0e-12 {
                    return 0.0;
                }
                let bb = 2.0 * dot(origin_perp, dir_perp);
                let cc = dot(origin_perp, origin_perp) - r * r;
                let disc = bb * bb - 4.0 * aa * cc;
                if disc < 0.0 {
                    return 0.0;
                }
                let sq = disc.sqrt();
                let mut t = f64::INFINITY;
                for root in [(-bb - sq) / (2.0 * aa), (-bb + sq) / (2.0 * aa)] {
                    if root <= 0.0 || (origin_axial + root * dir_axial).abs() > h * 0.5 {
                        continue;
                    }
                    t = t.min(root);
                }
                if !t.is_finite() {
                    return 0.0;
                }
                let hit = add_vec(origin, scale(dir, t));
                let hit_offset = sub_point(hit, center);
                let radial = sub(hit_offset, scale(axis, dot(hit_offset, axis)));
                let Some(radial) = normalize(radial) else {
                    return 0.0;
                };
                // 只认采样弧段（`radial·o_perp > r` ↔ `|φ| < arccos(r/D)` 且 `cos_l > 0`）。
                if dot(radial, origin_perp) <= r {
                    return 0.0;
                }
                let cos_l = dot(radial, negate(dir));
                if cos_l <= 0.0 {
                    return 0.0;
                }
                t * t / ((2.0 * r * phi_max * h) * cos_l)
            }
        }
    }

    /// 确定性代表采样（软光栅逐像素近似用）：矩形取面心、圆盘取盘心、柱面取正对着色点的最近侧点、
    /// 球光取球心；与 [`Self::sample`] 同一套衰减与 Shaping 口径。
    #[must_use]
    pub fn representative(&self, origin: Point3D) -> Option<AreaLightSample> {
        let xi = if matches!(self.kind, AreaLightKind::Disk { .. }) {
            [0.0, 0.5]
        } else {
            [0.5, 0.5]
        };
        self.sample(origin, xi)
    }
}

/// 面光一次采样（`emit_normal` 为灯面朝外的法线；`cos_l = emit_normal · dir`）。
fn area_sample(
    origin: Point3D,
    point: Point3D,
    emit_normal: Vector3,
    area: f64,
    radiance: [f64; 3],
) -> Option<AreaLightSample> {
    let (to_light, dist2) = direction_and_dist2(origin, point)?;
    let direction = normalize(to_light)?;
    let cos_l = dot(emit_normal, direction);
    if cos_l <= 0.0 {
        return None;
    }
    let dist = dist2.sqrt();
    let area = area.max(1.0e-12);
    Some(AreaLightSample {
        direction,
        distance: dist,
        delta: false,
        pdf: dist2 / (area * cos_l),
        radiance,
    })
}

/// 从 `origin` 指向 `point` 的向量与距离平方（退化重合返回 `None`）。
fn direction_and_dist2(origin: Point3D, point: Point3D) -> Option<(Vector3, f64)> {
    let delta = sub_point(point, origin);
    let dist2 = dot(delta, delta);
    if dist2 < MIN_DIST2 || !dist2.is_finite() {
        return None;
    }
    Some((delta, dist2))
}

/// 正交基（与 V2 `basisOf` 同式：`n` 接近 Z 轴时取 X 当参考轴）。
fn orthonormal_basis(normal: Vector3) -> Option<(Vector3, Vector3)> {
    let reference = if normal.z.abs() < 0.9 {
        Vector3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        }
    } else {
        Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    };
    let tangent = normalize(cross(reference, normal))?;
    let bitangent = normalize(cross(normal, tangent))?;
    Some((tangent, bitangent))
}

/// 柱面灯局部基 `(axis, u, w, 到轴垂距)`（与 V2 `cylinderFrame` 同式）。
fn cylinder_frame(center: Point3D, origin: Point3D, axis: Vector3) -> (Vector3, Vector3, Vector3, f64) {
    let delta = sub_point(origin, center);
    let along = dot(delta, axis);
    let perpendicular = sub(delta, scale(axis, along));
    let dist = length(perpendicular);
    let u = normalize(perpendicular).unwrap_or_else(|| {
        orthonormal_basis(axis)
            .map(|(tangent, _)| tangent)
            .unwrap_or(Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            })
    });
    let w = normalize(cross(axis, u)).unwrap_or(Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });
    (axis, u, w, dist)
}

fn sub_point(lhs: Point3D, rhs: Point3D) -> Vector3 {
    Vector3 {
        x: lhs.x - rhs.x,
        y: lhs.y - rhs.y,
        z: lhs.z - rhs.z,
    }
}

fn add_vec(point: Point3D, vector: Vector3) -> Point3D {
    geom23_math::mat::add_point(point, vector)
}

fn add(a: Vector3, b: Vector3) -> Vector3 {
    geom23_math::mat::add(a, b)
}

fn sub(a: Vector3, b: Vector3) -> Vector3 {
    geom23_math::mat::sub(a, b)
}

fn scale(vector: Vector3, factor: f64) -> Vector3 {
    geom23_math::mat::scale(vector, factor)
}

fn negate(vector: Vector3) -> Vector3 {
    scale(vector, -1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color4 = Color4 {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    fn point(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    fn vector(x: f64, y: f64, z: f64) -> Vector3 {
        Vector3 { x, y, z }
    }

    fn origin() -> Point3D {
        point(0.0, 0.0, 0.0)
    }

    #[test]
    fn rect_sample_matches_area_pdf_and_rejects_backside() {
        let light = AreaLight {
            kind: AreaLightKind::Rect {
                center: point(0.0, 0.0, -2.0),
                travel: vector(0.0, 0.0, 1.0),
                width: 1.0,
                height: 1.0,
            },
            color: WHITE,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let sample = light.sample(origin(), [0.5, 0.5]).expect("正面采得到");
        assert!(!sample.delta);
        assert!((sample.distance - 2.0).abs() < 1.0e-9);
        assert!((sample.direction.z + 1.0).abs() < 1.0e-9);
        // d²/(A·cos_l) = 4 / (1·1) = 4；radiance/pdf = 1/4。
        assert!((sample.pdf - 4.0).abs() < 1.0e-9, "pdf={}", sample.pdf);
        assert!((sample.radiance[0] / sample.pdf - 0.25).abs() < 1.0e-9);
        let back_pdf = light.pdf(origin(), vector(0.0, 0.0, -1.0));
        assert!((back_pdf - 4.0).abs() < 1.0e-9, "反算 pdf={back_pdf}");
        // 从灯背面看：cos_l ≤ 0 采样不到。
        assert!(light
            .sample(point(0.0, 0.0, -4.0), [0.5, 0.5])
            .is_none());
    }

    #[test]
    fn disk_sample_matches_pdf_and_radius() {
        let light = AreaLight {
            kind: AreaLightKind::Disk {
                center: point(0.0, 0.0, -2.0),
                travel: vector(0.0, 0.0, 1.0),
                radius: 1.0,
            },
            color: WHITE,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let sample = light.representative(origin()).expect("盘心采样");
        let expected = 4.0 / core::f64::consts::PI;
        assert!((sample.pdf - expected).abs() < 1.0e-9, "pdf={}", sample.pdf);
        assert!((light.pdf(origin(), sample.direction) - expected).abs() < 1.0e-9);
        // 采样点必在盘内：pdf 有限正数。
        let edge = light.sample(origin(), [1.0, 0.25]).expect("边缘样本");
        assert!(edge.pdf.is_finite() && edge.pdf > 0.0);
    }

    #[test]
    fn cylinder_samples_visible_arc_and_matches_pdf() {
        let light = AreaLight {
            kind: AreaLightKind::Cylinder {
                center: point(0.0, 0.0, -2.0),
                travel: vector(0.0, 0.0, 1.0),
                radius: 0.5,
                height: 2.0,
            },
            color: WHITE,
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let p = point(2.0, 0.0, 0.0);
        // 轴上点落在柱截面内：采样不到。
        assert!(light.sample(origin(), [0.5, 0.5]).is_none());
        let sample = light.sample(p, [0.5, 0.5]).expect("侧面最近点");
        assert!(!sample.delta);
        let r = 0.5;
        let phi_max = (r / 2.0_f64).acos();
        let area = 2.0 * r * phi_max * 2.0;
        let cos_l = 0.6;
        let expected = sample.distance * sample.distance / (area * cos_l);
        assert!((sample.pdf - expected).abs() < 1.0e-9, "pdf={}", sample.pdf);
        let back_pdf = light.pdf(p, sample.direction);
        assert!((back_pdf - expected).abs() < 1.0e-9, "反算 pdf={back_pdf}");
        // 采样点全在可见弧内 → 任意样本 pdf 都等于反算值。
        for xi in [[0.1, 0.2], [0.9, 0.8], [0.5, 0.5]] {
            if let Some(other) = light.sample(p, xi) {
                let back = light.pdf(p, other.direction);
                assert!((back - other.pdf).abs() / other.pdf.max(1.0) < 1.0e-6);
            }
        }
    }

    #[test]
    fn sphere_is_delta_point_light_with_inverse_square_and_shaping_cone() {
        let light = AreaLight {
            kind: AreaLightKind::Sphere {
                center: point(0.0, 0.0, -2.0),
                radius: 0.35,
                travel: vector(0.0, 0.0, 1.0),
            },
            color: WHITE,
            diffuse: 1.0,
            specular: 1.0,
            shaping: Some(LightCone::new(30.0)),
        };
        let on_axis = light.sample(origin(), [0.3, 0.7]).expect("轴向在锥内");
        assert!(on_axis.delta);
        assert_eq!(on_axis.pdf, 1.0);
        assert!((on_axis.distance - 2.0).abs() < 1.0e-9);
        assert!(
            (on_axis.radiance[0] - 0.25).abs() < 1.0e-9,
            "1/d² 衰减：{:?}",
            on_axis.radiance
        );
        // 偏轴 45° 在 30° 外锥之外：直接拒。
        assert!(light
            .sample(point(2.0, 0.0, -2.0), [0.5, 0.5])
            .is_none());
        // 球光无反算 pdf（delta）。
        assert_eq!(light.pdf(origin(), vector(0.0, 0.0, -1.0)), 0.0);
    }
}