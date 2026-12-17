// USD 符合性待核：未过契约 §21 三闸
//! 是什么：可插拔灯光接口：Emitter / Lamp（USD 六种灯：Distant/Sphere/Rect/Disk/Cylinder/Dome）/ Environment。
//! 参数和返回：Emitter::{sample, pdf, kind}；Lamp::new；Environment 可插拔 radiance 闭包。
//! 一般用法：NEE 通过 Emitter::sample 取方向与 pdf；太阳圆盘用精确立体角 pdf 1/(2π(1−cosθ))。
//! 用在案例：geom23-3d::render::raytrace::{integrator, scene}；geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 命名/语义：`Light` 为 USD 六种灯（`Distant/Sphere/Rect/Disk/Cylinder/Dome`）+ `Shaping`（规范 §10）；`dir`/`travel` 方向口径依据 `11` §二；
// 颜色 sRGB→线性走 Rgba::from_srgb8（`10` §一）；
// 公式：太阳圆盘方向用 SDK pbr::sun_disk_dir、立体角 pdf → 依据 `12` 第三编 §八；
// 球/矩形/圆盘/柱面灯的采样与衰减、环境余弦半球采样为近似（`12` 第三编 §八 只给太阳公式）。

use geom23_core::math::Vec3;
use geom23_core::math::rand::Rand;
use geom23_render::light::Light;
use geom23_render::pbr::sun_disk_dir;

/// 一次灯的采样（NEE 用）：从着色点朝 `dir` 走到灯，`dist` 为距离。
#[derive(Clone, Copy, Debug)]
pub struct LightSample {
    pub dir: Vec3,
    /// 这条采样方向的 pdf（按立体角）。
    pub pdf: f32,
    /// 灯的辐射亮度 `L_e`。
    pub radiance: [f32; 3],
    /// 到灯的距离（点/聚/面有限，太阳为无穷）。
    pub dist: f32,
    /// 是否 delta 灯（太阳/点：pdf 退化，MIS 里直接跳过灯的 pdf）。
    pub delta: bool,
}

/// 可插拔灯光。
pub trait Emitter: Send + Sync {
    /// 从点 `p` 采一盏灯的一条样本。
    fn sample(&self, p: Vec3, xi: [f32; 2], rng: &mut Rand) -> Option<LightSample>;
    /// 从 `p` 朝 `dir` 命中这盏灯的 pdf（NEE 的 MIS 用）。
    fn pdf(&self, p: Vec3, dir: Vec3) -> f32;
    /// 遮挡测试：`p` 到灯之间有没有挡。`shadow_ray` 由积分器发。
    fn occludes(&self, p: Vec3, dir: Vec3, dist: f32) -> bool;
    fn kind(&self) -> &'static str;
    /// USD `inputs:diffuse`（0..1，默认 1.0）：直接光漫反射瓣权重。
    fn diffuse(&self) -> f32 {
        1.0
    }
    /// USD `inputs:specular`（0..1，默认 1.0）：直接光镜面瓣权重。
    fn specular(&self) -> f32 {
        1.0
    }
    /// 向下转型到 `Lamp`（积分器按灯取权重用；自定义灯光不实现时保持默认 1.0）。
    fn as_lamp(&self) -> Option<&Lamp> {
        None
    }
}

/// SDK 几何灯的通用包装（USD 六种灯，`Shaping` 见 §10.2）。
#[derive(Clone, Debug)]
pub struct Lamp {
    pub light: Light,
    /// 太阳视半径（弧度）。
    pub sun_radius: f32,
}

impl Lamp {
    pub fn new(light: Light) -> Self {
        // 太阳视半径由 `Distant::angle_deg`（USD `inputs:angle`，角直径）折半得来，
        // 不再有写死的默认值；只有 `Distant` 分支读这个字段，其它灯种给 0.0。
        let sun_radius = match &light {
            Light::Distant(d) => d.sun_radius_rad(),
            _ => 0.0,
        };
        Self { light, sun_radius }
    }

    /// USD `inputs:diffuse`（0..1，默认 1.0）：直接光漫反射瓣权重。
    pub fn diffuse(&self) -> f32 {
        self.light.diffuse()
    }

    /// USD `inputs:specular`（0..1，默认 1.0）：直接光镜面瓣权重。
    pub fn specular(&self) -> f32 {
        self.light.specular()
    }

    /// 从 SDK 的平行光参数直接造灯：半径取 `Distant::sun_radius_rad`（与 [`Lamp::new`] 同一换算）。
    pub fn from_distant(d: &geom23_render::light::Distant) -> Self {
        Self {
            light: Light::Distant(*d),
            sun_radius: d.sun_radius_rad(),
        }
    }

    pub fn with_sun_radius(mut self, r: f32) -> Self {
        self.sun_radius = r;
        self
    }

    fn rgb(&self) -> [f32; 3] {
        let c = self.light.color();
        // 颜色是 sRGB 8bit；转线性（唯一入口 Rgba::from_srgb8）。
        let lin = geom23_core::math::Rgba::from_srgb8(c);
        [lin.r, lin.g, lin.b]
    }

    /// 矩形面光的两条边长（全长，USD `RectLight.inputs:width/height`，§10）。
    fn rect_size(&self) -> [f32; 2] {
        match self.light {
            Light::Rect(ar) => [ar.width.max(1e-4), ar.height.max(1e-4)],
            _ => [1.0, 1.0],
        }
    }
}

impl Emitter for Lamp {
    fn sample(&self, p: Vec3, xi: [f32; 2], _rng: &mut Rand) -> Option<LightSample> {
        let radiance = self.rgb().map(|c| c * self.light.intensity());
        match self.light {
            Light::Distant(s) => {
                // 太阳盘：用 SDK 的抖动方向（4-tap 软影在积分器里多次采样实现）。
                let (t, b) = basis_of(s.dir);
                let dir = sun_disk_dir(s.dir, t, b, self.sun_radius.tan(), xi);
                Some(LightSample {
                    dir,
                    pdf: 1.0 / (2.0 * std::f32::consts::PI * (1.0 - self.sun_radius.cos())).max(1e-9),
                    radiance,
                    dist: f32::INFINITY,
                    delta: false,
                })
            }
            Light::Sphere(sp) => {
                let d = sp.center - p;
                let dist2 = d.length_squared();
                if dist2 < 1e-8 {
                    return None;
                }
                let dist = dist2.sqrt();
                let dir = d / dist;
                // USD：聚光不是独立灯种，是任意灯 + `Shaping`（§10.2）；锥外直接拒。
                if let Some(sh) = sp.shaping {
                    let cos_outer = sh.cone_angle_deg.max(0.01).to_radians().cos();
                    if dir.dot(-sp.travel.normalized_or_zero()) < cos_outer {
                        return None;
                    }
                }
                Some(LightSample {
                    dir,
                    pdf: 1.0,
                    radiance: radiance.map(|c| c / dist2),
                    dist,
                    delta: true,
                })
            }
            Light::Rect(ar) => {
                let (t, b) = basis_of(ar.travel);
                let size = self.rect_size();
                let u = (xi[0] - 0.5) * size[0];
                let v = (xi[1] - 0.5) * size[1];
                let q = ar.center + t * u + b * v;
                let d = q - p;
                let dist2 = d.length_squared();
                if dist2 < 1e-8 {
                    return None;
                }
                let dist = dist2.sqrt();
                let dir = d / dist;
                let cos_l = (-ar.travel).dot(dir).max(0.0);
                if cos_l <= 0.0 {
                    return None;
                }
                let area = size[0] * size[1];
                let pdf = dist2 / (area * cos_l);
                Some(LightSample {
                    dir,
                    pdf,
                    radiance,
                    dist,
                    delta: false,
                })
            }
            Light::Disk(dk) => {
                let (t, b) = basis_of(dk.travel);
                let rho = xi[0].clamp(0.0, 1.0).sqrt() * dk.radius.max(1e-4);
                let phi = std::f32::consts::TAU * xi[1];
                let q = dk.center + t * (rho * phi.cos()) + b * (rho * phi.sin());
                let d = q - p;
                let dist2 = d.length_squared();
                if dist2 < 1e-8 {
                    return None;
                }
                let dist = dist2.sqrt();
                let dir = d / dist;
                let cos_l = (-dk.travel).dot(dir).max(0.0);
                if cos_l <= 0.0 {
                    return None;
                }
                let area = std::f32::consts::PI * dk.radius.max(1e-4).powi(2);
                let pdf = dist2 / (area * cos_l);
                Some(LightSample {
                    dir,
                    pdf,
                    radiance,
                    dist,
                    delta: false,
                })
            }
            Light::Cylinder(cy) => {
                // USD `CylinderLight`：灯管从**侧面**向外发射，不是点光（台账「`Cylinder` 灯实为
                // delta 点光，与其它面积光口径不同」）。口径与 `Rect` / `Disk` 一致：
                // `pdf(ω) = d² / (A·|cos_l|)`，法线取该点的径向。
                //
                // 只在**真正朝 `p` 的那段弧**上采（`|φ| < φ_max = arccos(r/D)`，`D` 是 `p` 到轴的
                // 垂距，`A = 2rφ_max·L`）：这一段恰好是「`cos_l > 0` 的可见面积」，于是
                // `∫pdf dω = A_vis/A = 1`。曾经按整半圈（`A = πrL`）采，可见面积只占半圈的
                // `2·arccos(r/D)/π`，数值积分只能积到那个分数（`r/D = 0.2` 时是 0.872）。
                let r = cy.radius.max(1e-4);
                let len = cy.height.max(1e-4);
                let (axis, u, w, d_perp) = cylinder_frame(cy.center, p, cy.travel);
                if d_perp <= r {
                    // `p` 在灯管横截面之内：灯管朝外发射，从管内看不到任何发光面。
                    return None;
                }
                let phi_max = (r / d_perp).clamp(-1.0, 1.0).acos();
                let phi = (xi[0] - 0.5) * 2.0 * phi_max;
                let radial = (u * phi.cos() + w * phi.sin()).normalized_or_zero();
                let along = (xi[1] - 0.5) * len;
                let q = cy.center + axis * along + radial * r;
                let d = q - p;
                let dist2 = d.length_squared();
                if dist2 < 1e-8 {
                    return None;
                }
                let dist = dist2.sqrt();
                let dir = d / dist;
                let cos_l = radial.dot(-dir).max(0.0);
                if cos_l <= 0.0 {
                    return None;
                }
                let area = 2.0 * r * phi_max * len;
                let pdf = dist2 / (area * cos_l);
                Some(LightSample {
                    dir,
                    pdf,
                    radiance,
                    dist,
                    delta: false,
                })
            }
            Light::Dome(_) => None,
        }
    }

    fn pdf(&self, p: Vec3, dir: Vec3) -> f32 {
        match self.light {
            Light::Distant(s) => {
                let theta = dir.dot(s.dir.normalized_or_zero()).clamp(-1.0, 1.0).acos();
                if theta > self.sun_radius {
                    0.0
                } else {
                    1.0 / (2.0 * std::f32::consts::PI * (1.0 - self.sun_radius.cos())).max(1e-9)
                }
            }
            Light::Sphere(_) | Light::Dome(_) => 0.0,
            Light::Cylinder(cy) => {
                // 与 `sample` 同一口径的反算式：射线 `p + dir·s` 与柱面（半径 r、全长 L）求交，
                // 取最近的正根，法线取径向；采样弧段是 `|φ| < φ_max = arccos(r/D)`（`D` = `p` 到轴的
                // 垂距），`A = 2rφ_max·L`，`pdf = s² / (A·cos_l)`。
                let r = cy.radius.max(1e-4);
                let len = cy.height.max(1e-4);
                let (axis, _, _, axis_dist) = cylinder_frame(cy.center, p, cy.travel);
                if axis_dist <= r {
                    return 0.0;
                }
                let phi_max = (r / axis_dist).clamp(-1.0, 1.0).acos();
                let o = p - cy.center;
                let o_ax = o.dot(axis);
                let o_perp = o - axis * o_ax;
                let d_ax = dir.dot(axis);
                let d_perp = dir - axis * d_ax;
                let aa = d_perp.length_squared();
                if aa < 1e-12 {
                    return 0.0;
                }
                let bb = 2.0 * o_perp.dot(d_perp);
                let cc = o_perp.length_squared() - r * r;
                let disc = bb * bb - 4.0 * aa * cc;
                if disc < 0.0 {
                    return 0.0;
                }
                let sq = disc.sqrt();
                let mut tt = f32::INFINITY;
                for s in [(-bb - sq) / (2.0 * aa), (-bb + sq) / (2.0 * aa)] {
                    if s <= 0.0 {
                        continue;
                    }
                    if (o_ax + s * d_ax).abs() > len * 0.5 {
                        continue;
                    }
                    tt = tt.min(s);
                }
                if !tt.is_finite() {
                    return 0.0;
                }
                let q = p + dir * tt;
                let dq = q - cy.center;
                let radial = (dq - axis * dq.dot(axis)).normalized_or_zero();
                // 只认采样弧段（`radial·o_perp > r`，等价于 `|φ| < arccos(r/D)` 且 `cos_l > 0`）：
                // 弧段外采不到，密度必须是 0，否则积分会超过 1。
                if radial.dot(o_perp) <= r {
                    return 0.0;
                }
                let cos_l = radial.dot(-dir);
                if cos_l <= 0.0 {
                    return 0.0;
                }
                let area = 2.0 * r * phi_max * len;
                tt * tt / (area * cos_l)
            }
            Light::Rect(ar) => {
                let (t, b) = basis_of(ar.travel);
                let size = self.rect_size();
                let area = size[0] * size[1];
                let cos_l = (-ar.travel).dot(dir);
                if cos_l <= 0.0 {
                    return 0.0;
                }
                let denom = dir.dot(ar.travel);
                if denom.abs() < 1e-6 {
                    return 0.0;
                }
                let tt = (ar.center - p).dot(ar.travel) / denom;
                if tt <= 0.0 {
                    return 0.0;
                }
                let q = p + dir * tt;
                let du = (q - ar.center).dot(t);
                let dv = (q - ar.center).dot(b);
                if du.abs() > size[0] * 0.5 || dv.abs() > size[1] * 0.5 {
                    return 0.0;
                }
                tt * tt / (area * cos_l)
            }
            Light::Disk(dk) => {
                let cos_l = (-dk.travel).dot(dir);
                if cos_l <= 0.0 {
                    return 0.0;
                }
                let denom = dir.dot(dk.travel);
                if denom.abs() < 1e-6 {
                    return 0.0;
                }
                let tt = (dk.center - p).dot(dk.travel) / denom;
                if tt <= 0.0 {
                    return 0.0;
                }
                let q = p + dir * tt;
                if (q - dk.center).length() > dk.radius.max(1e-4) {
                    return 0.0;
                }
                let area = std::f32::consts::PI * dk.radius.max(1e-4).powi(2);
                tt * tt / (area * cos_l)
            }
        }
    }

    fn occludes(&self, p: Vec3, dir: Vec3, dist: f32) -> bool {
        dist.is_finite() && dist > 1.0e-4 && dir.length_squared() > 0.0 && p.is_finite()
    }

    fn kind(&self) -> &'static str {
        match self.light {
            Light::Distant(_) => "distant",
            Light::Sphere(_) => "sphere",
            Light::Rect(_) => "rect",
            Light::Disk(_) => "disk",
            Light::Cylinder(_) => "cylinder",
            Light::Dome(_) => "dome",
        }
    }

    fn diffuse(&self) -> f32 {
        self.light.diffuse()
    }

    fn specular(&self) -> f32 {
        self.light.specular()
    }

    fn as_lamp(&self) -> Option<&Lamp> {
        Some(self)
    }
}

/// 柱面灯的局部基：`(axis, u, w)`。
///
/// `axis` 是灯的局部 Z（`travel` 是局部 −Z 的发射方向，柱面绕它转）；`u` 是「从柱心指向 `p`」
/// 在横截面上的单位投影，`w = axis × u`。采样只在 `u` 张成的半圈里取，见 `Light::Cylinder` 分支。
fn cylinder_frame(center: Vec3, p: Vec3, travel: Vec3) -> (Vec3, Vec3, Vec3, f32) {
    let axis = if travel.length_squared() > 0.0 {
        travel.normalized_or_zero()
    } else {
        Vec3::Z
    };
    let d = p - center;
    let perp = d - axis * d.dot(axis);
    let u = if perp.length_squared() > 1e-12 {
        perp.normalized_or_zero()
    } else {
        // `p` 落在轴线上：横截面朝向任意，取与轴正交的一组基。
        basis_of(axis).0
    };
    let w = axis.cross(u).normalized_or_zero();
    (axis, u, w, perp.length())
}

/// 正交基（太阳盘 / 面光用）。
fn basis_of(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = a.cross(n).normalized_or_zero();
    let b = n.cross(t).normalized_or_zero();
    (t, b)
}

/// 程序化 HDRI 环境：给一张 `latlon` 的粗采样函数 + 强度；表格 P1「HDRI + 重要性采样」。
///
/// 默认实现是天空梯度（`SkyGradient`），足够跑通；案例可换成真 HDRI 纹理的采样闭包。
pub struct Environment {
    /// 返回方向 `dir` 上的线性辐射。
    pub radiance: Box<dyn Fn(Vec3) -> [f32; 3] + Send + Sync>,
    /// 强度倍率。
    pub strength: f32,
    /// 是否做重要性采样（表格 P1；默认按余弦近似分布）。
    pub importance: bool,
}

impl Environment {
    /// 从场景天空两端色造一个梯度环境（默认实现，走 SDK `SkyGradient` 唯一公式）。
    pub fn from_sky(horizon: [f32; 3], zenith: [f32; 3], tint: f32, strength: f32) -> Self {
        let g = geom23_render::sky::SkyGradient {
            zenith,
            horizon,
            tint,
        };
        Self {
            radiance: Box::new(move |dir| g.color(dir)),
            strength,
            importance: true,
        }
    }

    pub fn sample(&self, dir: Vec3) -> [f32; 3] {
        let c = (self.radiance)(dir);
        c.map(|x| x * self.strength)
    }

    /// 环境采样：余弦半球采样 + pdf（表格 P1「环境光采样」）。
    pub fn sample_dir(&self, n: Vec3, xi: [f32; 2]) -> (Vec3, f32) {
        let dir = geom23_render::pbr::sample_cosine(n, xi);
        let pdf = geom23_render::pbr::cosine_pdf(n.dot(dir));
        (dir, pdf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_sample_points_toward_sun() {
        let sun = Light::Distant(geom23_render::light::Distant::new(
            Vec3::Z,
            geom23_core::math::Color::WHITE,
            1.0,
        ));
        let lamp = Lamp::new(sun).with_sun_radius(0.01);
        let s = lamp
            .sample(Vec3::ZERO, [0.5, 0.5], &mut Rand::new(1))
            .unwrap();
        assert!(s.dir.z > 0.99, "太阳采样方向要指向光源");
        assert!(s.pdf > 0.0);
    }

    /// 依据：台账「`Cylinder` 灯实为 delta 点光」的验收——柱面按面积采样后，pdf 在半球上积分应 ≈ 1。
    ///
    /// 恒等式：`∫_Ω pdf dω = ∫_{A_vis} [d²/(A·cos_l)]·(cos_l/d²) dA = A_vis / A`。
    /// 采样取「`cos_l > 0` 的可见弧段」（`|φ| < arccos(r/D)`，`A = 2r·arccos(r/D)·L`），
    /// 于是 `A_vis = A`、积分 = 1。按整半圈（`A = πrL`）采只能积到可见弧段占半圈的比
    /// `2·arccos(r/D)/π`（本例 `r/D = 0.2` 实得 0.872）。
    /// 用余弦半球做重要性采样（灯管在 `+Z` 一侧），方差比均匀半球小一两个量级。
    #[test]
    fn cylinder_pdf_integrates_to_one() {
        let cy = geom23_render::light::Cylinder::new(
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::X, // 轴 = X：灯管横躺，p 在正下方
            0.4,
            1.2,
            geom23_core::math::Color::WHITE,
            1.0,
        );
        let lamp = Lamp::new(Light::Cylinder(cy));
        assert_eq!(lamp.kind(), "cylinder");
        let p = Vec3::ZERO;
        let mut rng = Rand::new(2026);
        let n = 200_000;
        let mut sum = 0.0f64;
        for _ in 0..n {
            let dir = geom23_render::pbr::sample_cosine(Vec3::Z, [rng.unit(), rng.unit()]);
            let p_cos = geom23_render::pbr::cosine_pdf(dir.dot(Vec3::Z));
            if p_cos <= 0.0 {
                continue;
            }
            sum += (lamp.pdf(p, dir) / p_cos) as f64;
        }
        let integral = sum / n as f64;
        assert!(
            (integral - 1.0).abs() < 0.02,
            "柱面 pdf 半球积分应 ≈ 1（±2%），实得 {integral:.4}"
        );
        // 采样与反算必须是同一口径：`sample` 给的 pdf 与 `pdf(dir)` 一致（±1%）。
        //
        // 掠射样本（`cos_l → 0`，方向几乎贴着柱面相切）要跳过：那里 `cos_l` 是两个相近数相减，
        // 相对误差天然发散，`pdf ∝ 1/cos_l` 会把这点噪声放大成几十个百分点；口径本身由上面的
        // 积分断言守（掠射样本权重趋零，对积分没影响）。
        let axis = Vec3::X;
        let mut worst = 0.0f32;
        let mut seen = 0;
        let mut grazing = 0;
        for _ in 0..256 {
            let Some(s) = lamp.sample(p, [rng.unit(), rng.unit()], &mut rng) else {
                continue;
            };
            assert!(!s.delta, "柱面灯不是 delta 灯");
            seen += 1;
            let q = p + s.dir * s.dist;
            let dq = q - cy.center;
            let radial = (dq - axis * dq.dot(axis)).normalized_or_zero();
            let cos_l = radial.dot(-s.dir);
            if cos_l < 0.02 {
                grazing += 1;
                continue;
            }
            let back = lamp.pdf(p, s.dir);
            if s.pdf > 0.0 && back > 0.0 {
                worst = worst.max((back - s.pdf).abs() / s.pdf);
            }
        }
        assert!(seen > 0, "柱面灯采不到样本");
        assert!(
            grazing * 4 < seen,
            "掠射样本不该占多数（{grazing}/{seen}）"
        );
        assert!(worst < 0.01, "sample 的 pdf 与 pdf(dir) 不一致：相对差 {worst:.4}");
    }

    #[test]
    fn environment_scales_radiance() {        let e = Environment {
            radiance: Box::new(|_| [1.0, 1.0, 1.0]),
            strength: 2.0,
            importance: false,
        };
        assert_eq!(e.sample(Vec3::X), [2.0, 2.0, 2.0]);
    }

    #[test]
    fn lamp_takes_radius_from_distant() {
        for angle_deg in [0.53_f32, 2.0] {
            let d = geom23_render::light::Distant {
                angle_deg,
                ..geom23_render::light::Distant::new(
                    Vec3::Z,
                    geom23_core::math::Color::WHITE,
                    1.0,
                )
            };
            let expected = angle_deg.to_radians() * 0.5;
            let lamp = Lamp::new(Light::Distant(d));
            assert!(
                (lamp.sun_radius - expected).abs() < 1e-7,
                "angle_deg={angle_deg}：Lamp 半角 {:.9} ≠ 折半值 {expected:.9}",
                lamp.sun_radius
            );
            // `from_distant` 走同一换算。
            let via_from = Lamp::from_distant(&d);
            assert!(
                (via_from.sun_radius - expected).abs() < 1e-7,
                "angle_deg={angle_deg}：from_distant 半角 {:.9} ≠ {expected:.9}",
                via_from.sun_radius
            );
        }
        // 只有 `Distant` 读 `sun_radius`；其它灯种给 0.0。
        let sphere = Lamp::new(Light::Sphere(geom23_render::light::Sphere::new(
            Vec3::ZERO,
            1.0,
            geom23_core::math::Color::WHITE,
            1.0,
        )));
        assert_eq!(sphere.sun_radius, 0.0);
    }

    #[test]
    fn sun_solid_angle_matches_usd() {
        // 太阳圆盘立体角 Ω = 2π(1−cos r)，r 是角直径折半后的弧度；
        // 也等于 `Lamp::pdf` 的 `Distant` 分支（1/Ω）取倒数。
        for angle_deg in [0.53_f32, 2.0] {
            let d = geom23_render::light::Distant {
                angle_deg,
                ..geom23_render::light::Distant::new(
                    Vec3::Z,
                    geom23_core::math::Color::WHITE,
                    1.0,
                )
            };
            let r = angle_deg.to_radians() * 0.5;
            let omega = 2.0 * std::f32::consts::PI * (1.0 - r.cos());
            let lamp = Lamp::new(Light::Distant(d));
            // 方向取灯轴本身（theta = 0），落在圆盘内，pdf 非零。
            let pdf = lamp.pdf(Vec3::ZERO, d.dir);
            let omega_from_pdf = 1.0 / pdf;
            assert!(
                (omega_from_pdf - omega).abs() / omega < 1e-6,
                "angle_deg={angle_deg}：pdf 倒数 {omega_from_pdf:.6e} ≠ 公式 {omega:.6e}"
            );
        }
        // 真实太阳角直径 0.53°（r=0.265°≈4.6251e-3 rad）：Ω≈6.72e-5 sr。
        let r_sun = 0.53_f32.to_radians() * 0.5;
        let omega_sun = 2.0 * std::f32::consts::PI * (1.0 - r_sun.cos());
        assert!(
            (omega_sun - 6.72e-5).abs() / 6.72e-5 < 0.01,
            "0.53° 角直径立体角 {omega_sun:.6e} 偏离 6.72e-5 sr 超过 1%"
        );
        // 2.0° 角直径（r=1°）：Ω≈9.57e-4 sr。
        let r_two = 2.0_f32.to_radians() * 0.5;
        let omega_two = 2.0 * std::f32::consts::PI * (1.0 - r_two.cos());
        assert!(
            (omega_two - 9.57e-4).abs() / 9.57e-4 < 0.01,
            "2.0° 角直径立体角 {omega_two:.6e} 偏离 9.57e-4 sr 超过 1%"
        );
    }
}