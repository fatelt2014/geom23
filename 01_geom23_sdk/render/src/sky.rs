// USD 符合性待核：未过契约 §21 三闸
//! 是什么：天空光照系统（`SunState` / `SunLight` / `Atmosphere` / `Ambient`）的**唯一实现**，
//! 规范见 `00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! 参数和返回：`SunState::compute(hour, lat, day)` 出太阳位置；`SunDesc::evaluate` 出方向/照度/色温/色；
//! `AtmosphereDesc::sky_radiance(view, sun)` 出单次散射天空辐射；`DomeDesc::evaluate(state)` 出三图权重/强度/色调/旋转；
//! `SkyLight` 把三者串成 `FrameLighting`，并 `apply_scene` 写回场景（天空色、环境光、可选太阳灯）。
//!
//! 光栅档的天空：`fill_soft`（逐像素反解 VP，主体色）/ `SkyGradient::fill_soft_rows`（按行铺大气梯度）；
//! 环境光方向色：`SoftRenderer::set_sky_tint(zenith, horizon)`；主太阳：`Scene::primary_sun()`（强度最大那盏）。
//! 一般用法：世界每帧（或每次改太阳参数后）调 `SkyLight::from_sun_angles(..).apply_scene(&mut scene)`；
//! 渲染器只读 `scene` 里的 `DistantLight` 太阳、`DomeLight` 环境灯与 `scene.sky`（Dome 纹理），**不许自己写天空、太阳、环境光的公式**。
//!
//! 用在案例：`03` 的装配点（CPU / Vulkan / GLES 三档同源；本文不认识任何渲染器名，`12` 第一编 §8.1）。
//!
//! 公式：见 `16` §三–§六。坐标一律按 `11` §二：`+Z` 为上，方位角从 `+X` 绕 `+Z` 转向 `+Y`。
//!
//! 符号：`e` 高度角（度）、`a` 方位角（度）、`D` 太阳方向（`L`，指向光源）、`E` 照度（相对满值 120000 lux 归一）。
//!
//! 核心思想：三层并联、只共享太阳位置；`Ambient` **只读 `SunState`**，绝不读大气输出。

use crate::scene::{Scene, Sky};
use geom23_core::math::{Color, Vec3};

// ── 曲线 ────────────────────────────────────────────────────────────────

/// 线性插值曲线：`points` 必须按 `x` 升序。越界取端点值（照度曲线两端本来就是 0 / 满值）。
pub fn curve_at(points: &[(f32, f32)], x: f32) -> f32 {
    if points.is_empty() || !x.is_finite() {
        return 0.0;
    }
    if x <= points[0].0 {
        return points[0].1;
    }
    let last = points[points.len() - 1];
    if x >= last.0 {
        return last.1;
    }
    for w in points.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        if x <= x1 {
            let t = (x - x0) / (x1 - x0).max(1e-6);
            return y0 + (y1 - y0) * t;
        }
    }
    last.1
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let den = (b - a).abs().max(1e-6);
    let t = ((x - a) / den).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// 线性 RGB → 8 位 sRGB 颜色（场景里的灯色是 sRGB 8 位存的）。
fn linear_to_color(lin: [f32; 3]) -> Color {
    let enc = |c: f32| -> u8 {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
    };
    Color::rgb(enc(lin[0]), enc(lin[1]), enc(lin[2]))
}

// ── SunState：唯一共享输入 ───────────────────────────────────────────────

/// 是什么：太阳位置。三个模块**唯一**共享的输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunState {
    /// 高度角（度）：`-90..=90`，`90` = 天顶。
    pub elevation_deg: f32,
    /// 方位角（度）：从 `+X` 绕 `+Z` 转向 `+Y`，`0..360`（`16` §三 与 `11` §二 的换算已做）。
    pub azimuth_deg: f32,
    /// 单位方向（`L`，指向光源）：`(cos e cos a, cos e sin a, sin e)`。
    pub direction: Vec3,
}

impl SunState {
    /// 是什么：由高度角/方位角直接构造（面板手调太阳时用这一条）。
    pub fn from_angles(elevation_deg: f32, azimuth_deg: f32) -> Self {
        let e = elevation_deg.clamp(-90.0, 90.0).to_radians();
        let a = azimuth_deg.rem_euclid(360.0).to_radians();
        Self {
            elevation_deg: elevation_deg.clamp(-90.0, 90.0),
            azimuth_deg: azimuth_deg.rem_euclid(360.0),
            direction: Vec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin())
                .normalized_or_zero(),
        }
    }

    /// 是什么：由时间、纬度、日期推太阳位置（`16` §三）。
    ///
    /// 公式：赤纬 \(\delta\)（Cooper 近似）、时角 \(H=15°(hour-12)\)、
    /// \(\sin e=\sin\varphi\sin\delta+\cos\varphi\cos\delta\cos H\)、
    /// 罗盘方位 \(a_c=\operatorname{atan2}(\sin H,\ \cos H\sin\varphi-\tan\delta\cos\varphi)\)，再转本项目方位角 `a = 90° − a_c`。
    pub fn compute(hour: f32, latitude_deg: f32, day_of_year: u32) -> Self {
        let n = day_of_year.clamp(1, 365) as f32;
        let phi = latitude_deg.clamp(-90.0, 90.0).to_radians();
        let delta = (23.45_f32.to_radians()) * ((360.0 / 365.0) * (284.0 + n)).to_radians().sin();
        let h = (15.0 * (hour.clamp(0.0, 24.0) - 12.0)).to_radians();
        let sin_e = (phi.sin() * delta.sin() + phi.cos() * delta.cos() * h.cos()).clamp(-1.0, 1.0);
        let e = sin_e.asin();
        let ac = (h.sin()).atan2(h.cos() * phi.sin() - delta.tan() * phi.cos());
        let a = (90.0 - ac.to_degrees()).rem_euclid(360.0);
        Self::from_angles(e.to_degrees(), a)
    }
}

// ── 模块 A：太阳光 ──────────────────────────────────────────────────────

/// 默认照度曲线（度 → lux，`16` §4.1）。
pub const E_CURVE: &[(f32, f32)] = &[
    (-6.0, 0.0),
    (-1.0, 500.0),
    (0.0, 3_000.0),
    (5.0, 15_000.0),
    (15.0, 45_000.0),
    (30.0, 85_000.0),
    (60.0, 120_000.0),
];

/// 默认色温曲线（度 → K，`16` §4.1）。
pub const T_CURVE: &[(f32, f32)] = &[
    (-6.0, 1800.0),
    (0.0, 2200.0),
    (5.0, 3000.0),
    (15.0, 4500.0),
    (30.0, 5500.0),
    (60.0, 6200.0),
];

/// 是什么：太阳光的参数与求值（`16` §四）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunDesc {
    pub e_min: f32,
    pub e_moon: f32,
    pub t_moon: f32,
}

impl Default for SunDesc {
    fn default() -> Self {
        Self {
            e_min: -0.833,
            e_moon: 0.05,
            t_moon: 9000.0,
        }
    }
}

/// 是什么：太阳光的求值结果（直接光要用的全部量）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunSample {
    /// 方向（`L`，指向光源）；月光档已取反。
    pub direction: Vec3,
    /// 照度（lux）。
    pub illuminance: f32,
    /// 色温（K）。
    pub color_temp: f32,
    /// 线性 RGB（已按色温转、按最大通道归一）。
    pub color: [f32; 3],
    pub cast_shadow: bool,
    /// 高度角（度），给大气与环境光复用（不再从方向反解）。
    pub elevation_deg: f32,
}

impl SunDesc {
    /// 是什么：按 `16` §4.2 求太阳光。`e < e_min` 时切月光档（方向取反、不投影）。
    pub fn evaluate(&self, state: &SunState) -> SunSample {
        let e = state.elevation_deg;
        if e >= self.e_min {
            let lux = curve_at(E_CURVE, e).max(0.0);
            let t = curve_at(T_CURVE, e);
            SunSample {
                direction: state.direction,
                illuminance: lux,
                color_temp: t,
                color: kelvin_to_rgb(t),
                cast_shadow: true,
                elevation_deg: e,
            }
        } else {
            SunSample {
                direction: -state.direction,
                illuminance: self.e_moon,
                color_temp: self.t_moon,
                color: kelvin_to_rgb(self.t_moon),
                cast_shadow: false,
                elevation_deg: e,
            }
        }
    }
}

/// 是什么：色温 → 线性 RGB（Planck 黑体近似，Tanner Helland 拟合；`16` §4.3）。
/// 返回：按最大通道归一的线性 RGB（不夹 0..1 之外的温度，超出范围按端点算）。
pub fn kelvin_to_rgb(kelvin: f32) -> [f32; 3] {
    let t = (kelvin.clamp(1000.0, 40000.0)) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };
    let g = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_16 * (t - 60.0).powf(-0.075_514_846)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };
    let srgb = [
        (r / 255.0).clamp(0.0, 1.0),
        (g / 255.0).clamp(0.0, 1.0),
        (b / 255.0).clamp(0.0, 1.0),
    ];
    // sRGB 编码 → 线性（ε 兜底，避免 0 处除零）
    let lin = srgb.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let m = lin[0].max(lin[1]).max(lin[2]).max(1e-4);
    [lin[0] / m, lin[1] / m, lin[2] / m]
}

// ── 模块 B：大气 ────────────────────────────────────────────────────────

const R_PLANET: f32 = 6_360_000.0;
const R_ATMO: f32 = 6_460_000.0;
const H_R: f32 = 8_000.0;
const H_M: f32 = 1_200.0;
/// 瑞利散射系数（1/m，R/G/B），对应 \(\beta_{R,0}\lambda^{-4}\)。
const BETA_R: [f32; 3] = [5.8e-6, 13.5e-6, 33.1e-6];
/// 米氏散射系数（1/m，灰）。
const BETA_M: f32 = 21e-6;
/// 结果缩放：把物理量级折到渲染用的线性亮度。
///
/// 标定口径（`16` §五）：太阳高度角 35° 时天顶约 `0.03`、地平约 `0.07`，
/// 与旧版场景常量（`0.030/0.058/0.125` 与 `0.255/0.300/0.380`）同一量级；
/// 正午天顶到 `~1`（接近过曝白），日落侧仍留得住细节。
const SKY_SCALE: f32 = 8.0;

/// 是什么：大气参数（`16` §4.1 的表格在这里落成字段）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereDesc {
    pub enabled: bool,
    pub turbidity: f32,
    pub beta_r_scale: f32,
    pub beta_m_scale: f32,
    pub ozone: f32,
    pub ground_diffuse_color: f32,
    pub sun_disk: bool,
}

impl Default for AtmosphereDesc {
    fn default() -> Self {
        Self {
            enabled: true,
            turbidity: 3.0,
            beta_r_scale: 1.0,
            beta_m_scale: 1.0,
            ozone: 1.0,
            ground_diffuse_color: 0.25,
            sun_disk: true,
        }
    }
}

fn beta_r(d: &AtmosphereDesc) -> [f32; 3] {
    [
        BETA_R[0] * d.beta_r_scale,
        BETA_R[1] * d.beta_r_scale,
        BETA_R[2] * d.beta_r_scale,
    ]
}

fn beta_m(d: &AtmosphereDesc) -> f32 {
    BETA_M * d.turbidity * d.beta_m_scale
}

/// 臭氧吸收（只吃短波，`16` §5.2 的 \(\beta_{O_3}\)）。
fn beta_o3(d: &AtmosphereDesc) -> [f32; 3] {
    [0.65e-6 * d.ozone, 1.88e-6 * d.ozone, 0.085e-6 * d.ozone]
}

/// 视线与大气外球壳的交点距离；不相交返回 0。
fn ray_exit_distance(origin: Vec3, dir: Vec3) -> f32 {
    let b = origin.dot(dir);
    let c = origin.length_squared() - R_ATMO * R_ATMO;
    let disc = b * b - c;
    if disc <= 0.0 {
        return 0.0;
    }
    let t = -b + disc.sqrt();
    t.max(0.0)
}

/// 沿射线积光学深度（瑞利 + 米氏 + 臭氧），返回逐通道 OD。
fn optical_depth(origin: Vec3, dir: Vec3, t_max: f32, steps: u32, d: &AtmosphereDesc) -> [f32; 3] {
    let br = beta_r(d);
    let bm = beta_m(d);
    let bo = beta_o3(d);
    let ds = t_max / steps as f32;
    let mut od = [0.0f32; 3];
    for i in 0..steps {
        let t = ds * (i as f32 + 0.5);
        let p = origin + dir * t;
        let h = (p.length() - R_PLANET).max(0.0);
        let dr = (-h / H_R).exp() * ds;
        let dm = (-h / H_M).exp() * ds;
        for c in 0..3 {
            od[c] += br[c] * dr + bm * dm + bo[c] * ds;
        }
    }
    od
}

/// 太阳到某点的透射率（逐通道）；该点被行星挡住时全 0。
fn sun_transmittance(p: Vec3, sun: Vec3, d: &AtmosphereDesc) -> [f32; 3] {
    // 太阳在地平线下：整段被行星遮住
    let b = p.dot(sun);
    let c = p.length_squared() - R_PLANET * R_PLANET;
    let disc = b * b - c;
    if disc > 0.0 && (-b - disc.sqrt()) > 0.0 {
        return [0.0; 3];
    }
    let t = ray_exit_distance(p, sun);
    let od = optical_depth(p, sun, t.max(1.0), 8, d);
    [(-od[0]).exp(), (-od[1]).exp(), (-od[2]).exp()]
}

fn phase_r(cost: f32) -> f32 {
    (3.0 / (16.0 * core::f32::consts::PI)) * (1.0 + cost * cost)
}

fn phase_m(cost: f32, g: f32) -> f32 {
    let g2 = g * g;
    (1.0 - g2) / (4.0 * core::f32::consts::PI * (1.0 + g2 - 2.0 * g * cost).powf(1.5))
}

impl AtmosphereDesc {
    /// 是什么：沿 `view` 方向做单次散射积分，返回线性 RGB 天空辐射（`16` §5.2–§5.3）。
    /// 参数：`view` 单位方向（世界，`+Z` 上）；`sun` 太阳光样本（取方向、照度、色）。
    /// 返回：线性 RGB，已乘 `SKY_SCALE`，非负有限。
    pub fn sky_radiance(&self, view: Vec3, sun: &SunSample) -> [f32; 3] {
        if !self.enabled {
            return [0.0; 3];
        }
        let view = view.normalized_or_zero();
        let sun_dir = sun.direction.normalized_or_zero();
        let origin = Vec3::new(0.0, 0.0, R_PLANET + 1.0); // 相机贴地 1 m
        let t_max = ray_exit_distance(origin, view);
        if t_max <= 0.0 {
            return [0.0; 3];
        }
        let steps = 32u32;
        let ds = t_max / steps as f32;
        let br = beta_r(self);
        let bm = beta_m(self);
        let bo = beta_o3(self);
        let g = 0.76;
        // 太阳辐照度：照度归一 + 色温色（满照度 = 1）
        let sun_e = (sun.illuminance / 120_000.0).clamp(0.0, 2.0);
        let i_sun = [
            sun.color[0] * sun_e,
            sun.color[1] * sun_e,
            sun.color[2] * sun_e,
        ];
        let cost = view.dot(sun_dir).clamp(-1.0, 1.0);
        let pr = phase_r(cost);
        let pm = phase_m(cost, g);
        let mut od = [0.0f32; 3];
        let mut out = [0.0f32; 3];
        for i in 0..steps {
            let t = ds * (i as f32 + 0.5);
            let p = origin + view * t;
            let h = (p.length() - R_PLANET).max(0.0);
            let dr = (-h / H_R).exp();
            let dm = (-h / H_M).exp();
            for c in 0..3 {
                od[c] += (br[c] * dr + bm * dm + bo[c]) * ds;
            }
            let tv = [(-od[0]).exp(), (-od[1]).exp(), (-od[2]).exp()];
            let ts = sun_transmittance(p, sun_dir, self);
            for c in 0..3 {
                let scatter = br[c] * dr * pr + bm * dm * pm;
                out[c] += tv[c] * scatter * i_sun[c] * ts[c] * ds;
            }
        }
        // 地面反照率的浅浅一次反弹（避免地平线以下是纯黑）
        let ground = if view.z < 0.0 {
            self.ground_diffuse_color * sun_e * 0.02
        } else {
            0.0
        };
        [
            (out[0] * SKY_SCALE + ground).max(0.0),
            (out[1] * SKY_SCALE + ground).max(0.0),
            (out[2] * SKY_SCALE + ground).max(0.0),
        ]
    }
}

// ── 天空梯度（写回 `Scene::sky` 的三色）────────────────────────────────

/// 是什么：天空两端色（天顶 / 地平）+ 暖调权重。
/// 说明：GPU 侧只能复刻 `color` 的插值（`12` 第一编 号清单已接受「GPU 只复刻 Rust」）；
/// 颜色本身一律由本模块算好，渲染器不许自己调 `sky_radiance`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyGradient {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    /// 暖调权重（`12` 第三编 §十一 的 `sky_tint`）：0 = 中性，1 = 最暖。
    pub tint: f32,
}

impl SkyGradient {
    /// 是什么：用大气在三个方向上的辐射拼出梯度（`enabled=false` 时退回 `Sky::default`）。
    pub fn from_atmosphere(atmo: &AtmosphereDesc, sun: &SunSample) -> Self {
        if !atmo.enabled {
            let s = Sky::default();
            return Self {
                zenith: s.zenith,
                horizon: s.horizon,
                tint: 0.0,
            };
        }
        Self {
            zenith: atmo.sky_radiance(Vec3::Z, sun),
            horizon: atmo.sky_radiance(Vec3::new(1.0, 0.0, 0.06).normalized_or_zero(), sun),
            tint: 0.0,
        }
    }

    /// 是什么：从**场景已有的三色**构造梯度（渲染器读场景用这条，不再碰大气）。
    pub fn from_scene(sky: Sky, tint: f32) -> Self {
        Self {
            zenith: sky.zenith,
            horizon: sky.horizon,
            tint: tint.clamp(0.0, 1.0),
        }
    }

    /// 是什么：按 `12` 第三编 §十一 的权重给天空加暖调（只改色，不改亮度量级）。
    pub fn with_tint(mut self, tint: f32) -> Self {
        let t = tint.clamp(0.0, 1.0);
        self.tint = t;
        self
    }

    /// 是什么：把梯度两色交成**渲染器的环境光方向色**（`Plan.sky_tint` 那对
    /// `(天顶, 地平)` 的 `[f32; 3]`）。
    ///
    /// 为什么要有它：同一份天空既画背景（`sky`）又当环境光方向色（`sky_tint`），
    /// 形状却是两种。转换写在拥有字段的这一侧，调用方就不必知道「天顶是数组还是向量」，
    /// 也不用把 `(sky.zenith, sky.horizon)` 这种拆字段的写法散到每个案例里。
    pub fn tint(&self) -> ([f32; 3], [f32; 3]) {
        (self.zenith, self.horizon)
    }

    /// 暖调权重：\((1+0.35\tau,\ 1+0.08\tau,\ 1-0.20\tau)\)。
    fn warm(&self) -> [f32; 3] {
        let t = self.tint;
        [1.0 + 0.35 * t, 1.0 + 0.08 * t, 1.0 - 0.20 * t]
    }

    /// 是什么：某个视线方向的天空颜色（`12` 第三编 §十一 的渐变，唯一实现）。
    /// 公式：`t = max(up,0)^0.45`，`zenith` 与 `horizon` 线性插值，再乘暖调权重。
    /// 只有两端色是**故意的**：GPU 内核（`raytrace_v2.spv`）的参数表只为两端色各留三个槽，
    /// 第三端色无处可放；这里不许多算一端，否则 CPU 与 GPU 出两种天空。
    pub fn color(&self, dir: Vec3) -> [f32; 3] {
        let w = self.warm();
        let t = dir.z.max(0.0).powf(0.45);
        let mut o = [0.0; 3];
        for c in 0..3 {
            o[c] = (self.horizon[c] + (self.zenith[c] - self.horizon[c]) * t) * w[c];
        }
        o
    }

    /// 是什么：写回场景的 `Sky`（渲染器只读这里，不再调大气）。
    pub fn to_scene_sky(&self) -> Sky {
        Sky {
            horizon: self.horizon,
            zenith: self.zenith,
        }
    }
}

// ── 模块 C：环境光（IBL 贴图集 + 权重，只读 SunState）──────────────────

/// 默认强度曲线（度 → 强度，`16` §5.1）。
pub const DOME_I_CURVE: &[(f32, f32)] = &[
    (-20.0, 0.03),
    (-6.0, 0.08),
    (0.0, 0.25),
    (10.0, 0.60),
    (30.0, 0.90),
    (60.0, 1.00),
];

/// 是什么：环境光结果（三图权重 / 强度 / 色调 / 旋转 / 辐照度）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomeLighting {
    /// `[night, dusk, day]`，已归一（和为 1）。
    pub weights: [f32; 3],
    pub intensity: f32,
    /// 线性 RGB 色调（三图色调加权）。
    pub tint: [f32; 3],
    /// HDRI 绕 `+Z` 的旋转角（度）。
    pub rotation_deg: f32,
    /// 给 `pbr::dome_diffuse_term` 的辐照度（三图加权后的等价标量色）。没有贴图时这就是环境项。
    pub irradiance: [f32; 3],
}

/// 是什么：环境光参数（`16` §6.1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomeDesc {
    pub tint_night: [f32; 3],
    pub tint_dusk: [f32; 3],
    pub tint_day: [f32; 3],
    /// HDRI 内置太阳方位参考角（度）。
    pub a_ref_deg: f32,
    pub rotate_with_sun: bool,
}

impl Default for DomeDesc {
    fn default() -> Self {
        Self {
            tint_night: [0.035, 0.045, 0.075],
            tint_dusk: [0.16, 0.12, 0.10],
            tint_day: [0.16, 0.20, 0.26],
            a_ref_deg: 180.0,
            rotate_with_sun: true,
        }
    }
}

impl DomeDesc {
    /// 是什么：三段 smoothstep 权重（`16` §6.2），返回已归一化的 `[night, dusk, day]`。
    pub fn weights(&self, elevation_deg: f32) -> [f32; 3] {
        let e = elevation_deg;
        let wn = 1.0 - smoothstep(-10.0, -2.0, e);
        let wd = smoothstep(5.0, 25.0, e);
        let wdu = (1.0 - wn - wd).max(0.0);
        let sum = (wn + wdu + wd).max(1e-6);
        [wn / sum, wdu / sum, wd / sum]
    }

    /// 是什么：求环境光。**输入只有 `SunState`**（`16` §6.6 的硬约束）。
    pub fn evaluate(&self, state: &SunState) -> DomeLighting {
        let e = state.elevation_deg;
        let w = self.weights(e);
        let intensity = curve_at(DOME_I_CURVE, e).clamp(0.0, 4.0);
        let mut tint = [0.0f32; 3];
        for c in 0..3 {
            tint[c] =
                w[0] * self.tint_night[c] + w[1] * self.tint_dusk[c] + w[2] * self.tint_day[c];
        }
        let rotation_deg = if self.rotate_with_sun {
            (state.azimuth_deg - self.a_ref_deg).rem_euclid(360.0)
        } else {
            0.0
        };
        let irradiance = [
            tint[0] * intensity,
            tint[1] * intensity,
            tint[2] * intensity,
        ];
        DomeLighting {
            weights: w,
            intensity,
            tint,
            rotation_deg,
            irradiance,
        }
    }
}

impl SkyGradient {
    /// 是什么：把大气天空**按行**铺到软光栅目标上（光栅档背景，带 \(z^{0.45}\) 渐变）。
    /// 参数：`target` 软目标；`inverse_view_projection` 相机 VP 的逆（`Camera::inverse_view_projection`）。
    /// 返回：写入的行数；逆矩阵不可用时返回 0（调用方照旧用清屏色兜底）。
    /// 用在哪：`demo_min` 这类只有一块软光栅、没有天空通道的装配点。公式仍在本模块：
    ///   案例只负责「像素 → 视线方向 → 问颜色 → 填一行」，一个颜色都不自己调。
    /// 为什么按行：`color` 里有一次 \(z^{0.45}\)，2560×1600 逐像素就是 400 万次 `powf`；
    ///   相机没有侧滚时天空沿行方向只随 `dir.z` 变，行内差不到一个色阶，看不出接缝。
    /// 视线方向：NDC `(0, y, 1)` 与 `(0, y, 0)` 是近/远平面上的两点（reverse-Z），连线就是该行中心视线。
    pub fn fill_soft_rows(
        &self,
        target: &mut crate::soft::SoftTarget,
        inverse_view_projection: &geom23_core::math::Mat4,
    ) -> u32 {
        let (w, h) = (target.width(), target.height());
        if w == 0 || h == 0 {
            return 0;
        }
        let mut rows = 0u32;
        for y in 0..h {
            // 行中心，不取行边界：取边界会让整幅天空上下各偏半个像素。
            let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / h as f32;
            let (Some(near), Some(far)) = (
                inverse_view_projection.mul_point(Vec3::new(0.0, ndc_y, 1.0)),
                inverse_view_projection.mul_point(Vec3::new(0.0, ndc_y, 0.0)),
            ) else {
                continue;
            };
            let dir = (far - near).normalized_or_zero();
            let c = self.color(dir);
            target.fill_rect(linear_to_color(c), 0, y, w, y + 1);
            rows += 1;
        }
        rows
    }
}

// ── 光栅档的天空填充（P0）────────────────────────────────────────────

/// 是什么：把 `scene.sky` 铺满软光栅的颜色缓冲（天空 = 背景）。
/// 参数：`target` 软目标（尺寸即渲染分辨率）；`view_projection` 相机 VP；`eye` 相机位置；`sky` 场景天空两色。
/// 返回：写入的像素数。
/// 用在哪：光栅档清屏之后、画任何几何之前；**只写颜色不写深度**，几何照常按 reverse-Z 通过。
/// 公式：`t = dot(dir, +Z)`（`dir` 为该像素视线方向，归一化）→ `sky.color_at(t)` → sRGB 编码。
/// 为什么逐像素反解 VP：天空是**方向**的渐变，按屏幕 y 线性插值只在相机水平时才对；
///   相机一俯仰，地平线位置就错（这种错只有和光追档对比才看得出来）。
/// 核心思想：天空只在这里画一次，光追档读同一个 `Sky`——两条渲染器的天空是同一份数据。
pub fn fill_soft(
    target: &mut crate::soft::SoftTarget,
    view_projection: &geom23_core::math::Mat4,
    eye: Vec3,
    sky: Sky,
) -> u32 {
    let Some(inv) = view_projection.inverse() else {
        return 0;
    };
    let (w, h) = (target.width(), target.height());
    if w == 0 || h == 0 {
        return 0;
    }
    // 单个像素的「视线上扬量」：`dir.z / |dir|`，`None` 表示这个像素没有可用方向。
    let up_at = |ndc_x: f32, ndc_y: f32| -> Option<f32> {
        let p = inv.mul_vec4(geom23_core::math::Vec4::new(ndc_x, ndc_y, 1.0, 1.0));
        if p.w.abs() < 1e-9 {
            return None;
        }
        let dir = Vec3::new(p.x / p.w - eye.x, p.y / p.w - eye.y, p.z / p.w - eye.z);
        let len = dir.length();
        if !len.is_finite() || len < 1e-9 {
            return None;
        }
        Some(dir.z / len)
    };
    // 快速路径：相机没有侧滚时 `up` 只随行变化（天空只有两端色，横向本来就是常量）。
    // 用中间一行左右两端判一次；差够小就「一行算一次 + 整行 fill」，与逐像素结果同值、成本低两个数量级。
    // 有侧滚（`up` 横向真的不同）才退回逐像素——公式仍然是同一条。
    let mid_ndc_y = 1.0 - 2.0 * (h as f32 * 0.5 + 0.5) / h as f32;
    let no_roll = match (up_at(-0.999, mid_ndc_y), up_at(0.999, mid_ndc_y)) {
        (Some(l), Some(r)) => (l - r).abs() < 1.0e-5,
        _ => false,
    };
    let mut written = 0u32;
    for y in 0..h {
        // NDC：屏幕 y 向下、NDC y 向上，取远平面 z = 1。
        let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / h as f32;
        if no_roll {
            let Some(up) = up_at(0.0, ndc_y) else {
                continue;
            };
            target.fill_rect(linear_to_color(sky.color_at(up)), 0, y, w, y + 1);
            written += w;
            continue;
        }
        for x in 0..w {
            let ndc_x = 2.0 * (x as f32 + 0.5) / w as f32 - 1.0;
            let Some(up) = up_at(ndc_x, ndc_y) else {
                continue;
            };
            let index = (y as usize) * (w as usize) + (x as usize);
            target.write_color(index, linear_to_color(sky.color_at(up)));
            written += 1;
        }
    }
    written
}

// ── 总装：SkyLight ─────────────────────────────────────────────────────

/// 是什么：一帧的天空光照结果，供渲染器只读。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameLighting {
    pub sun_state: SunState,
    pub sun: SunSample,
    pub atmosphere: SkyGradient,
    pub dome: DomeLighting,
}

/// 是什么：天空光照系统的总入口（`16` §七）。一个场景一份。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyLight {
    pub state: SunState,
    pub sun: SunDesc,
    pub atmosphere: AtmosphereDesc,
    pub dome: DomeDesc,
    /// 是否用曲线接管场景太阳灯的方向/颜色/强度（`false` 时只写天空与环境光）。
    pub drive_sun: bool,
}

impl Default for SkyLight {
    fn default() -> Self {
        Self::from_sun_angles(45.0, 305.0)
    }
}

impl SkyLight {
    /// 是什么：按「面板上的太阳角度」构造（手调太阳的路径）。
    pub fn from_sun_angles(elevation_deg: f32, azimuth_deg: f32) -> Self {
        Self {
            state: SunState::from_angles(elevation_deg, azimuth_deg),
            sun: SunDesc::default(),
            atmosphere: AtmosphereDesc::default(),
            dome: DomeDesc::default(),
            drive_sun: false,
        }
    }

    /// 是什么：按时间/纬度/日期构造（时间系统的路径，`16` §三）。
    pub fn from_time(hour: f32, latitude_deg: f32, day_of_year: u32) -> Self {
        Self {
            state: SunState::compute(hour, latitude_deg, day_of_year),
            ..Self::default()
        }
    }

    /// 是什么：算一帧。顺序固定：太阳 → 大气（可读太阳照度）→ 环境光（只读 SunState）。
    pub fn frame(&self) -> FrameLighting {
        let sun = self.sun.evaluate(&self.state);
        let atmosphere = SkyGradient::from_atmosphere(&self.atmosphere, &sun);
        let dome = self.dome.evaluate(&self.state);
        FrameLighting {
            sun_state: self.state,
            sun,
            atmosphere,
            dome,
        }
    }

    /// 是什么：把结果写回场景——天空写进 `DomeLight` 的 sidecar（`Dome::sky`）、一盏 `DomeLight`
    /// 环境灯，以及（`drive_sun` 时）第一盏 `DistantLight` 太阳灯。
    /// USD规范要求：环境照明与天空只能是 `DomeLight`（规范 §10.4），不再有场景级天空 / 环境光标量。
    pub fn apply_scene(&self, scene: &mut Scene) -> FrameLighting {
        let frame = self.frame();
        // 天空两色**必须挂在新建的 Dome 上**（`with_sky`）：旧写法先 `scene.set_sky(..)`
        // 再整个替换成 `Dome::new(..)`，新 Dome 自带 `Sky::DEFAULT` 会把刚写进去的天空
        // 冲回默认色——场景 `sky()` 永远读到出厂默认，`apply_scene` 两条断言就都挂了。
        let dome = crate::light::Light::Dome(
            crate::light::Dome::new(linear_to_color(frame.dome.irradiance), 1.0)
                .with_sky(frame.atmosphere.to_scene_sky()),
        );
        if let Some(slot) = scene
            .lights
            .iter_mut()
            .find(|l| matches!(l, crate::light::Light::Dome(_)))
        {
            *slot = dome;
        } else {
            scene.lights.push(dome);
        }
        if self.drive_sun {
            for light in scene.lights.iter_mut() {
                if let crate::light::Light::Distant(s) = light {
                    s.dir = frame.sun.direction;
                    s.color = linear_to_color(frame.sun.color);
                    s.intensity = (frame.sun.illuminance / 120_000.0).clamp(0.0, 1.0);
                    break;
                }
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_state_at_equinox_noon_is_near_zenith_at_equator() {
        let s = SunState::compute(12.0, 0.0, 80);
        assert!(
            (s.elevation_deg - 90.0).abs() < 2.0,
            "赤道春分正午应接近天顶，实际 {}",
            s.elevation_deg
        );
    }

    #[test]
    fn sun_state_respects_latitude() {
        let s = SunState::compute(12.0, 32.0, 172);
        assert!(
            (s.elevation_deg - (90.0 - 32.0 + 23.45)).abs() < 3.0,
            "北纬 32 夏至正午应约 81.4°，实际 {}",
            s.elevation_deg
        );
    }

    #[test]
    fn polar_night_sun_is_below_horizon_and_moon_has_no_shadow() {
        let s = SunState::compute(0.0, 78.0, 355);
        assert!(s.elevation_deg < 0.0, "极夜太阳应在地平线下");
        let sample = SunDesc::default().evaluate(&s);
        assert!(!sample.cast_shadow, "月光档不许投影");
        assert!((sample.illuminance - 0.05).abs() < 1e-6);
    }

    #[test]
    fn kelvin_is_monotonic_in_blue_and_warm_at_sunset() {
        let warm = kelvin_to_rgb(2200.0);
        let noon = kelvin_to_rgb(6200.0);
        assert!(warm[0] >= warm[2], "低色温应偏暖");
        assert!(noon[2] > warm[2], "高色温蓝通道应更高");
        assert!(noon.iter().all(|c| *c >= 0.0));
    }

    #[test]
    fn dome_weights_are_normalized_and_never_read_atmosphere() {
        let a = DomeDesc::default();
        for e in [-30.0, -6.0, 0.0, 10.0, 45.0, 90.0] {
            let s = SunState::from_angles(e, 120.0);
            let w = a.evaluate(&s).weights;
            let sum = w[0] + w[1] + w[2];
            assert!((sum - 1.0).abs() < 1e-5, "权重应归一，e={e} sum={sum}");
        }
        // 同一 SunState 下，开关大气不影响环境光（签名层就不存在入口）
        let s = SunState::from_angles(20.0, 90.0);
        let on = SkyLight {
            state: s,
            ..SkyLight::default()
        };
        let off = SkyLight {
            state: s,
            atmosphere: AtmosphereDesc {
                enabled: false,
                ..AtmosphereDesc::default()
            },
            ..SkyLight::default()
        };
        assert_eq!(on.frame().dome, off.frame().dome);
        assert_ne!(on.frame().atmosphere, off.frame().atmosphere);
    }

    #[test]
    fn day_sky_is_brighter_than_night_sky() {
        let day = SunState::from_angles(45.0, 180.0);
        let night = SunState::from_angles(-20.0, 180.0);
        let desc = AtmosphereDesc::default();
        let day_sky = desc.sky_radiance(Vec3::Z, &SunDesc::default().evaluate(&day));
        let night_sky = desc.sky_radiance(Vec3::Z, &SunDesc::default().evaluate(&night));
        assert!(
            lum(day_sky) > lum(night_sky),
            "白天天顶应比夜里亮：{day_sky:?} vs {night_sky:?}"
        );
        assert!(
            day_sky
                .iter()
                .chain(night_sky.iter())
                .all(|c| c.is_finite() && *c >= 0.0)
        );
    }

    #[test]
    fn atmosphere_off_falls_back_to_default_sky() {
        let g = SkyGradient::from_atmosphere(
            &AtmosphereDesc {
                enabled: false,
                ..AtmosphereDesc::default()
            },
            &SunDesc::default().evaluate(&SunState::from_angles(30.0, 0.0)),
        );
        let d = Sky::default();
        assert_eq!(g.zenith, d.zenith);
        assert_eq!(g.horizon, d.horizon);
    }

    #[test]
    fn gradient_is_between_horizon_and_zenith() {
        let g = SkyGradient {
            zenith: [0.1, 0.2, 0.4],
            horizon: [0.5, 0.4, 0.3],

            tint: 0.0,
        };
        let up = g.color(Vec3::Z);
        let side = g.color(Vec3::new(1.0, 0.0, 0.04).normalized_or_zero());
        let down = g.color(-Vec3::Z);
        assert!((up[0] - 0.1).abs() < 1e-4);
        assert!(side[0] > 0.4 && side[0] <= 0.5);
        // 地平以下夹到地平色（与 GPU 内核同口径，没有第三端色）。
        assert!((down[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn apply_scene_writes_sky_and_dome_only() {
        let mut scene = Scene::default();
        let light = SkyLight::from_sun_angles(30.0, 200.0);
        let frame = light.apply_scene(&mut scene);
        assert_eq!(
            scene.lights.iter().filter(|l| matches!(l, crate::light::Light::Distant(_))).count(),
            0,
            "drive_sun=false 不许写太阳灯"
        );
        let dome = scene.dome().expect("场景应有 DomeLight");
        let want = lum(frame.dome.irradiance).clamp(0.0, 1.0);
        let got = lum(dome.irradiance());
        assert!((got - want).abs() < 0.03, "Dome 环境照明 {got} ≈ {want}");
        assert_eq!(scene.sky().zenith, frame.atmosphere.zenith, "天空只能从穹顶灯取回");
    }

    #[test]
    fn curve_interpolates_and_clamps() {
        assert!((curve_at(E_CURVE, 30.0) - 85_000.0).abs() < 1e-3);
        assert!(curve_at(E_CURVE, -30.0) == 0.0);
        assert!((curve_at(T_CURVE, 32.5) - 5558.333).abs() < 5.0);
        assert_eq!(curve_at(&[], 1.0), 0.0);
    }

    #[test]
    fn fill_soft_paints_a_vertical_gradient_not_a_flat_color() {
        use geom23_core::math::Perspective;
        let mut target = crate::soft::SoftTarget::new(64, 64);
        let sky = Sky {
            horizon: [0.6, 0.4, 0.2],
            zenith: [0.02, 0.05, 0.12],
        };
        let cam = crate::camera::Camera::from_look_at(
            Vec3::new(0.0, -3.0, 1.5),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &Perspective::new(60.0_f32.to_radians(), 1.0, 0.1, 100.0),
        );
        let written = fill_soft(&mut target, cam.view_projection(), cam.eye(), sky);
        assert_eq!(written, 64 * 64, "整屏都该被天空写满");
        let top = target.pixel(32, 0).expect("有像素");
        let bottom = target.pixel(32, 63).expect("有像素");
        assert_ne!(top, bottom, "天顶/地平不同色，上下必须不一样");
        // 顶部更暗（天顶色），底部更亮更暖（地平色）：用红通道判断，天顶红分量远低于地平。
        let ch = |p: u32, shift: u32| ((p >> shift) & 0xFF) as i32;
        assert!(ch(top, 16) < ch(bottom, 16), "顶部应更接近天顶色（更暗）");
        // 两端都必须落在地平色与天顶色围出的区间里（没有第三端色）。
        let (lo, hi) = (
            crate::soft::pack(linear_to_color(sky.zenith)),
            crate::soft::pack(linear_to_color(sky.horizon)),
        );
        for p in [top, bottom] {
            assert!(p == lo || p == hi || (ch(p, 16) >= ch(lo, 16).min(ch(hi, 16))));
        }
    }

    #[test]
    fn gradient_rows_paint_top_to_bottom_in_order() {
        use geom23_core::math::Perspective;
        let mut target = crate::soft::SoftTarget::new(32, 32);
        let grad = SkyGradient {
            zenith: [0.05, 0.10, 0.25],
            horizon: [0.70, 0.55, 0.35],
            tint: 0.0,
        };
        let cam = crate::camera::Camera::from_look_at(
            Vec3::new(0.0, -3.0, 1.5),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::Z,
            &Perspective::new(60.0_f32.to_radians(), 1.0, 0.1, 100.0),
        );
        let inv = cam.view_projection().inverse().expect("可逆");
        assert_eq!(grad.fill_soft_rows(&mut target, &inv), 32);
        let top = target.pixel(16, 0).expect("有像素");
        let bottom = target.pixel(16, 31).expect("有像素");
        assert_ne!(top, bottom);
    }
}
