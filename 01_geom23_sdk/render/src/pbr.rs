// USD 符合性待核：未过契约 §21 三闸
//! 是什么：`00_doc/00_必读/03_geom23 USD 规范.md` §二十四–§三十 的 **SDK 落地层**——参数语义（材质 / 入射光 / 环境）、
//! 公式实现（Cook-Torrance \(f_r=f_d+f_s\)）、采样算法（余弦 / GGX / 太阳盘 / MIS / 轮盘赌）三件东西放一处。
//! 参数和返回：纯函数 + 两个参数结构体；不收 RNG，随机数由调用方以 `xi: [f32; 2]` 传进来，所以 GPU 侧能逐行复刻同一串乘加。
//! 一般用法：光追组装 [`LightSample`] 调 [`direct`]（或直接调 [`direct_from_irradiance`]）；光栅已有辐照度就直接乘 [`Material::brdf`]；
//! 弹射用 [`sample_ggx`] / [`sample_cosine`]，分支概率用 [`Brdf::spec_share`]，存活率用 [`rr_probability`]。
//! 用在案例：`03` 的装配点（两个渲染器共用本处唯一实现；本文不认识任何渲染器名）。
//!
//! 纪律（`05_AI代理规则契约`）：**这里没有第二份公式**。`brdf.rs` 是唯一实现，本模块只做
//! 「参数语义 + 算法」的归口；工具侧（`02_geom23_toolkit`）不许再复制采样函数，只能 `pub use` 转发。

use geom23_core::math::Vec3;

pub use crate::brdf::{Brdf, brdf, f0_from_ior, f0_of, fresnel, ggx_d, smith_g1};

/// 材质参数：**语义归属场景的物体**，不是渲染器的。面板上不许有同名可调项。
///
/// USD规范要求：材质输入一律按 `UsdPreviewSurface` 命名（规范 §8 / §18），
/// `diffuse_color` = `inputs:diffuseColor`、`metallic`、`roughness`、`ior`、
/// `specular_color` = `inputs:specularColor`、`use_specular_workflow` = `inputs:useSpecularWorkflow`。
/// 两个工作流（规范 §8 / §10 表）：金属工作流 \(F_0\) 由 `ior` 派生并随 `metallic` 混向基色；
/// 镜面工作流 \(F_0 = 0.08\cdot\text{specularColor}\)。唯一派生式在 [`brdf::f0_of`]。
/// `refraction` 是**渲染器私有**的折射界面权重（不是 USD `inputs:opacity`，§8 禁止用透射冒充 `opacity`）：
/// `refraction > 0` 表示这一侧视为**折射界面**（没有漫反射，直接光只走 \(f_s\)，
/// 体内那一份由折射支追回，实现见 `02_geom23_toolkit/3D/src/render/raytrace/refract.rs`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// USD `inputs:diffuseColor`（线性、0..1）。
    pub diffuse_color: [f32; 3],
    /// 金属度 \(m\)：0 = 电介质，1 = 纯金属；只通过 \(F_0\) 与 \((1-m)\) 起作用。
    pub metallic: f32,
    /// 粗糙度 \(r\)：0 = 镜面，1 = 全漫；\(\alpha=\max(r^2,10^{-3})\)。
    pub roughness: f32,
    /// USD `inputs:ior`：折射率 \(n\)（`refraction > 0` 时进 Snell；同时是金属工作流 \(F_0\) 的来源）。
    pub ior: f32,
    /// USD `inputs:specularColor`（线性；默认 0.5 灰 ⇒ 镜面工作流 \(F_0=0.04\)）。
    pub specular_color: [f32; 3],
    /// USD `inputs:useSpecularWorkflow`（`false` = metallic workflow，默认）。
    pub use_specular_workflow: bool,
    /// 渲染器私有：折射界面权重（0 不折射，1 全折射）。**不是** USD `inputs:opacity`。
    pub refraction: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            diffuse_color: [0.8; 3],
            metallic: 0.0,
            roughness: 0.5,
            ior: crate::scene::IOR_GLASS,
            specular_color: [0.5; 3],
            use_specular_workflow: false,
            refraction: 0.0,
        }
    }
}

impl Material {
    /// 三个真正参与成像的参数（其余取默认）。
    pub fn new(diffuse_color: [f32; 3], metallic: f32, roughness: f32) -> Self {
        Self {
            diffuse_color,
            metallic,
            roughness,
            ..Self::default()
        }
    }

    /// 夹到物理范围：`diffuse_color` / `specular_color` 0..1、金属度/粗糙度/折射权重 0..1、折射率 ≥ 1。
    pub fn clamped(&self) -> Self {
        let c = |x: f32| {
            if x.is_finite() {
                x.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            diffuse_color: [
                c(self.diffuse_color[0]),
                c(self.diffuse_color[1]),
                c(self.diffuse_color[2]),
            ],
            metallic: c(self.metallic),
            roughness: c(self.roughness),
            ior: if self.ior.is_finite() {
                self.ior.max(1.0)
            } else {
                1.0
            },
            specular_color: [
                c(self.specular_color[0]),
                c(self.specular_color[1]),
                c(self.specular_color[2]),
            ],
            use_specular_workflow: self.use_specular_workflow,
            refraction: c(self.refraction),
        }
    }

    /// \(\alpha=\max(r^2,10^{-3})\)：GGX 的宽度参数，粗糙度平方。
    pub fn alpha(&self) -> f32 {
        let r = self.roughness.clamp(0.0, 1.0);
        (r * r).max(1.0e-3)
    }

    /// \(F_0\)（逐通道）：金属工作流由 `ior` 派生、随 `metallic` 混向基色；镜面工作流 \(0.08\cdot\text{specularColor}\)。
    pub fn f0(&self) -> [f32; 3] {
        f0_of(
            self.ior,
            self.use_specular_workflow,
            self.specular_color,
            self.metallic,
            self.diffuse_color,
        )
    }

    /// 这条材质在 \((n,v,l)\) 上的 \(f_r=f_d+f_s\)；背面自动返回 0。
    pub fn brdf(&self, n: Vec3, v: Vec3, l: Vec3) -> Brdf {
        brdf(self.f0(), self.diffuse_color, self.metallic, self.roughness, n, v, l)
    }

    /// 镜面项占多少能量（弹射分支概率用）。
    pub fn spec_share(&self, n: Vec3, v: Vec3, l: Vec3) -> f32 {
        self.brdf(n, v, l).spec_share()
    }

    /// `f_r` 拆成 `(漫反射, 镜面)` 两路（逐通道），同一条 Cook-Torrance 式子。
    ///
    /// 为什么要有这个拆分：USD 灯的 `inputs:diffuse` / `inputs:specular` 是**两路各收各的**
    /// （§10 / §18），直接光、环境项都按 `L_o = f_d·E_d + f_s·E_s` 收；两者都等于 1 时和
    /// `brdf().sum()` 逐项一致。唯一实现仍在本函数（`brdf.rs` 的 `f_d` / `f_s` 两式）。
    pub fn lobes(&self, n: Vec3, v: Vec3, l: Vec3) -> ([f32; 3], [f32; 3]) {
        let m = self.clamped();
        let nl = n.dot(l);
        let nv = n.dot(v);
        if nl <= 0.0 || nv <= 0.0 {
            return ([0.0; 3], [0.0; 3]);
        }
        let h = (v + l).normalized_or_zero();
        let nh = n.dot(h).max(0.0);
        let vh = v.dot(h).clamp(0.0, 1.0);
        let alpha = m.alpha();
        let d = ggx_d(nh, alpha);
        let g = smith_g1(nv, alpha) * smith_g1(nl, alpha);
        let common = d * g / (4.0 * nv * nl).max(1.0e-6);
        let f0 = m.f0();
        let mut fs = [0.0f32; 3];
        let mut f_avg = 0.0f32;
        for c in 0..3 {
            let f = fresnel(f0[c], vh);
            fs[c] = f * common;
            f_avg += f;
        }
        f_avg /= 3.0;
        let kd = (1.0 - f_avg) * (1.0 - m.metallic);
        let inv_pi = core::f32::consts::FRAC_1_PI;
        let fd = [
            kd * m.diffuse_color[0] * inv_pi,
            kd * m.diffuse_color[1] * inv_pi,
            kd * m.diffuse_color[2] * inv_pi,
        ];
        (fd, fs)
    }
}

/// 一个入射光样本：解析光（太阳/平行光）与采样的光源共用这一种结构。
///
/// `wi` 指向光源（单位向量）、`radiance` 是入射辐亮度 \(L_i\)、
/// `pdf` 是抽到这个方向的概率密度（解析光取 1）、`visibility` 是可见性 \(V\in[0,1]\)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightSample {
    /// 指向光源的单位向量 \(l\)。
    pub wi: Vec3,
    /// 入射辐亮度 \(L_i\)（逐通道）。
    pub radiance: [f32; 3],
    /// 方向采样 pdf（解析光 = 1）。
    pub pdf: f32,
    /// 可见性 \(V\)（Shadow Map / 遮挡测试的结果）。
    pub visibility: f32,
}

impl Default for LightSample {
    fn default() -> Self {
        Self {
            wi: Vec3::Z,
            radiance: [0.0; 3],
            pdf: 1.0,
            visibility: 1.0,
        }
    }
}

impl LightSample {
    /// 平行光/太阳：方向已知、pdf = 1。
    pub fn sun(dir: Vec3, radiance: [f32; 3], visibility: f32) -> Self {
        Self {
            wi: dir.normalized_or_zero(),
            radiance,
            pdf: 1.0,
            visibility: if visibility.is_finite() {
                visibility.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// 把 `L_i·cosθ·V/pdf` 折成等效辐照度 \(E\)（光栅侧已有 `light::diffuse_irradiance` 时直接用那个）。
    pub fn irradiance(&self, n: Vec3) -> [f32; 3] {
        let cos = n.dot(self.wi).max(0.0);
        let k = cos * self.visibility / self.pdf.max(1.0e-6);
        [
            self.radiance[0] * k,
            self.radiance[1] * k,
            self.radiance[2] * k,
        ]
    }
}

/// 直接光：\(L_o=f_r\cdot E\)，`E` 由 [`LightSample::irradiance`] 得到（含 \(\cos\theta\)、\(V\)、\(1/pdf\)）。
pub fn direct(m: &Material, n: Vec3, v: Vec3, s: &LightSample) -> [f32; 3] {
    direct_from_irradiance(m, n, v, s.wi, s.irradiance(n))
}

/// 已知辐照度时的直接光：\(L_o=f_r\cdot E\)。光栅（`light::diffuse_irradiance`）与光追（太阳）都走这里。
pub fn direct_from_irradiance(
    m: &Material,
    n: Vec3,
    v: Vec3,
    wi: Vec3,
    irradiance: [f32; 3],
) -> [f32; 3] {
    let f = m.brdf(n, v, wi).sum();
    [
        f[0] * irradiance[0],
        f[1] * irradiance[1],
        f[2] * irradiance[2],
    ]
}

/// 已知辐照度、带灯的两路权重（USD `inputs:diffuse` / `inputs:specular`）的直接光：
/// `L_o = f_d·E·diffuse + f_s·E·specular`。两权重都为 1 时与 [`direct_from_irradiance`] 逐项一致。
pub fn direct_from_irradiance_weighted(
    m: &Material,
    n: Vec3,
    v: Vec3,
    wi: Vec3,
    irradiance: [f32; 3],
    diffuse_weight: f32,
    specular_weight: f32,
) -> [f32; 3] {
    let (fd, fs) = m.lobes(n, v, wi);
    let dw = diffuse_weight.clamp(0.0, 1.0);
    let sw = specular_weight.clamp(0.0, 1.0);
    [
        (fd[0] * dw + fs[0] * sw) * irradiance[0],
        (fd[1] * dw + fs[1] * sw) * irradiance[1],
        (fd[2] * dw + fs[2] * sw) * irradiance[2],
    ]
}


/// 间接**漫反射**项：\(L_{ind}=\text{diffuseColor}\,(1-m)\,E_{\text{env}}\)。
///
/// `irradiance` 是 `DomeLight` 给的环境辐照度（§10.4），视作**已含 \(1/\pi\)**（与光追同口径），所以这里不再除 \(\pi\)；
/// 等 Irradiance Map / AO 落地后，`E_amb` 换成 \(\text{Irradiance}(n)\cdot AO\)，本函数签名不变。
///
/// 为什么乘 \((1-m)\)：金属的漫反射是 0（`brdf.rs` 的 \(k_d=(1-F)(1-m)\)）。这里不乘，
/// 等于给金属再补一份「基色 × 环境光」的哑光照明——纯金属球会因此永远看不出金属，
/// 与 \(f_d\) 的定义自相矛盾（这是 2026-12 修掉的实际缺陷）。
///
/// 金属的环境反射不在这里给：走弹射支路的渲染器由**真实弹射**采到环境，
/// 没有弹射支路、或弹射用不上的（光栅）用 [`dome_specular_term`] 兜底。
/// GPU 光追内核 2026-12 起也追一条真反射射线：不透明面按 \(w_{\text{mir}}=F\cdot(1-r)^2\)
/// 用它替掉这里的 \(F_0\cdot E_{\text{amb}}\)，只有「反射方向没打进东西 / 面很糙」才退回常量环境。
pub fn dome_diffuse_term(m: &Material, irradiance: [f32; 3]) -> [f32; 3] {
    let kd = (1.0 - m.metallic.clamp(0.0, 1.0)).max(0.0);
    [
        m.diffuse_color[0] * kd * irradiance[0],
        m.diffuse_color[1] * kd * irradiance[1],
        m.diffuse_color[2] * kd * irradiance[2],
    ]
}

/// 弹射分支的**选中概率**：两支各一半。
///
/// 为什么不用「能量占比」当概率：占比一旦饱和到 0.99（掠射时 \(F\approx1\)、或纯金属 \(f_d\equiv0\)），
/// 另一支的补偿权重 \(1/(1-p)\) 就没有上界——寥寥几个样本各放大上百倍，画面上就是
/// 撒满地面的单像素白点（firefly）。均衡抽签把两支权重都封在 2 倍以内，
/// 代价只是纯金属那一半样本空跑，换来确定性干净的成像。
pub fn branch_split() -> f32 {
    0.5
}

/// 间接**镜面**项（常量环境兜底）：\(L_{spec}=F_0\cdot E_{\text{env}}\)，`irradiance` 来自 `DomeLight`。
///
/// 只在「没有环境贴图、也没有弹射支路」的路径上用：光栅（CPU / GPU 视口）与内核里很糙的面。
/// 没有它，纯金属（\(k_d=0\)）在只有一盏太阳的场里只剩一颗高光点、其余全黑，
/// 看起来像坏图；有了它，金属至少拿到一份**带基色**的环境项（\(F_0\) 逐通道取基色）。
///
/// 有弹射支路的光追**不要**调它：那里的环境反射由弹射射线真实采到，
/// 再加一份常量环境就是同一份能量算两次。
pub fn dome_specular_term(m: &Material, irradiance: [f32; 3]) -> [f32; 3] {
    let f0 = m.f0();
    [f0[0] * irradiance[0], f0[1] * irradiance[1], f0[2] * irradiance[2]]
}

/// 以法线为轴的右手正交基：`(t, b, n)` 正交，用于半球采样。
pub fn orthonormal_basis(n: Vec3) -> (Vec3, Vec3) {
    let d = n.normalized_or_zero();
    let helper = if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = helper.cross(d).normalized_or_zero();
    let b = d.cross(t);
    (t, b)
}

/// 单位圆盘上的点（均匀面积），`xi` 两个分量都在 0..1。
pub fn disk_point(xi: [f32; 2]) -> [f32; 2] {
    let rho = xi[0].clamp(0.0, 1.0).sqrt();
    let phi = std::f32::consts::TAU * xi[1];
    [rho * phi.cos(), rho * phi.sin()]
}

/// 太阳圆盘内的一个方向（`sun` 已归一，`tan_r = tan(视半径)`）：\(N_k\) 采样。
pub fn sun_disk_dir(sun: Vec3, tangent: Vec3, bitangent: Vec3, tan_r: f32, xi: [f32; 2]) -> Vec3 {
    let p = disk_point(xi);
    (sun + tangent * (p[0] * tan_r) + bitangent * (p[1] * tan_r)).normalized_or_zero()
}

/// 余弦加权半球采样：\(p=\cos\theta/\pi\)。
pub fn sample_cosine(n: Vec3, xi: [f32; 2]) -> Vec3 {
    let (t, b) = orthonormal_basis(n);
    let r = xi[0].clamp(0.0, 1.0).sqrt();
    let phi = std::f32::consts::TAU * xi[1];
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - xi[0]).max(0.0).sqrt())
        .normalized_or_zero()
}

/// 余弦采样的 pdf：\(p(l)=\cos\theta/\pi\)（背面为 0）。
pub fn cosine_pdf(n_dot_l: f32) -> f32 {
    n_dot_l.max(0.0) / std::f32::consts::PI
}

/// GGX **可见法线**（VNDF）采样：返回 `(l, pdf)`，pdf 是方向的密度
/// \(p(l)=\dfrac{D(h)\,G_1(v)}{4\,(n\cdot v)}\)。
///
/// 为什么不是「直接按 \(D(h)\) 采半程向量」：那样在**掠射**（\(n\cdot v\to 0\)，也就是球的
/// 轮廓边）会采出 `v·h < 0` 的半程向量，折算出的 \(l\) 落在表面以下，权重被算成 0——
/// 于是金属球的轮廓变成一圈死黑（材质球阵案例里一眼可见）。可见法线分布
/// （Heitz 2018）只采「从 \(v\) 真看得见的那一半」，掠射处也一定给出 `v·h > 0`，
/// 权重与 pdf 同口径（不再靠丢弃样本兜底）。
pub fn sample_ggx(n: Vec3, v: Vec3, roughness: f32, xi: [f32; 2]) -> (Vec3, f32) {
    let alpha = (roughness.clamp(0.0, 1.0).powi(2)).max(1.0e-3);
    let nv = n.dot(v);
    if nv <= 1.0e-4 {
        // 背面或正切：没有可采的半程向量，退回镜面方向（这一支正常不会被调到）。
        let mirror = (n * (2.0 * nv) - v).normalized_or_zero();
        return (mirror, 1.0);
    }
    let (t, b) = orthonormal_basis(n);
    let v_local = Vec3::new(v.dot(t), v.dot(b), nv);
    let h_local = vndf_local(v_local, alpha, xi);
    let h = (t * h_local.x + b * h_local.y + n * h_local.z).normalized_or_zero();
    let l = (h * (2.0 * v.dot(h)) - v).normalized_or_zero();
    (l, ggx_pdf(n, v, l, alpha))
}

/// 在局部坐标（`n = +Z`）里按可见法线分布采一个半程向量（Heitz 2018，各向同性）。
///
/// 三步：把 `v` 按 \(\alpha\) 拉伸 → 在以拉伸后的 `v` 为轴的半球里采一个方向
/// （球冠解剖法，`s` 那一行就是「把半球拧到 `v` 附近」）→ 再按 \(\alpha\) 反拉伸回原空间。
fn vndf_local(v: Vec3, alpha: f32, xi: [f32; 2]) -> Vec3 {
    let vh = Vec3::new(alpha * v.x, alpha * v.y, v.z).normalized_or_zero();
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let t1 = if lensq > 1.0e-12 {
        Vec3::new(-vh.y, vh.x, 0.0) * (1.0 / lensq.sqrt())
    } else {
        Vec3::X
    };
    let t2 = vh.cross(t1);
    let r = xi[0].clamp(0.0, 1.0).sqrt();
    let phi = std::f32::consts::TAU * xi[1];
    let p1 = r * phi.cos();
    let s = 0.5 * (1.0 + vh.z);
    let p2 = (1.0 - s) * (1.0 - p1 * p1).max(0.0).sqrt() + s * (r * phi.sin());
    let nh = t1 * p1 + t2 * p2 + vh * (1.0 - p1 * p1 - p2 * p2).max(0.0).sqrt();
    // 反拉伸：`h = normalize(alpha·nh.x, alpha·nh.y, nh.z)`。
    Vec3::new(alpha * nh.x, alpha * nh.y, nh.z.max(1.0e-6)).normalized_or_zero()
}

/// 给定方向的 GGX pdf（**可见法线**口径）：\(p(l)=\dfrac{D(h)\,G_1(v)}{4\,(n\cdot v)}\)。
///
/// 与 [`sample_ggx`] 必须同口径：采样用可见法线分布、权重却按 \(D(h)(n\cdot h)/(4v\cdot h)\)
/// 除回去，就成了「采样分布与 pdf 不一致」的静默偏差（低粗糙度整体偏亮或偏暗）。
pub fn ggx_pdf(n: Vec3, v: Vec3, l: Vec3, alpha: f32) -> f32 {
    let h = (v + l).normalized_or_zero();
    let nh = n.dot(h).max(0.0);
    let nv = n.dot(v).max(1.0e-4);
    let g1 = smith_g1(nv, alpha);
    (ggx_d(nh, alpha) * g1 / (4.0 * nv)).max(1.0e-6)
}

/// 多重重要性权：\(w=\dfrac{p_a}{p_a+p_b}\)。
pub fn mis_weight(pdf_a: f32, pdf_b: f32) -> f32 {
    let a = pdf_a.max(0.0);
    let b = pdf_b.max(0.0);
    if a + b <= 0.0 {
        0.0
    } else {
        (a / (a + b)).clamp(0.0, 1.0)
    }
}

/// 轮盘赌存活率：\(q=\text{clamp}(\text{lum}(f_r),q_{\min},q_{\max})\)。
pub fn rr_probability(luminance: f32, min: f32, max: f32) -> f32 {
    let (lo, hi) = (min.clamp(0.0, 1.0), max.clamp(0.0, 1.0));
    let q = if luminance.is_finite() {
        luminance
    } else {
        0.0
    };
    q.clamp(lo.min(hi), hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 材质夹取：越界的金属度/粗糙度会被夹住，`alpha` 有下限。
    #[test]
    fn material_clamps_to_physical_range() {
        let m = Material {
            diffuse_color: [1.7, -0.2, 0.5],
            metallic: 3.0,
            roughness: 0.0,
            ior: 0.2,
            specular_color: [-1.0, 0.5, 2.0],
            use_specular_workflow: false,
            refraction: -1.0,
        }
        .clamped();
        assert_eq!(m.diffuse_color, [1.0, 0.0, 0.5]);
        assert_eq!(m.metallic, 1.0);
        assert!((m.ior - 1.0).abs() < 1.0e-6);
        assert_eq!(m.specular_color, [0.0, 0.5, 1.0]);
        assert!(m.alpha() >= 1.0e-3);
        // ior 被夹到 1 ⇒ 金属工作流 F0 退回基色（无 NaN、无负值）。
        assert_eq!(m.f0(), [1.0, 0.0, 0.5]);
    }

    /// `Material::f0` 走 `f0_of`：金属工作流看 `ior`，镜面工作流看 `specular_color`。
    #[test]
    fn material_f0_uses_ior_or_specular_color() {
        let mut m = Material::new([1.0; 3], 0.0, 0.5);
        m.ior = 1.33;
        assert!((m.f0()[0] - 0.0201).abs() < 1.0e-4);
        m.ior = 2.0;
        assert!((m.f0()[0] - 0.1111).abs() < 1.0e-4);
        m.use_specular_workflow = true;
        m.specular_color = [0.25, 0.5, 1.0];
        assert_eq!(m.f0(), [0.02, 0.04, 0.08]);
        // 镜面工作流下 metallic 不改变 F0，但仍有 (1-m) 的能量分配。
        m.metallic = 1.0;
        assert_eq!(m.f0(), [0.02, 0.04, 0.08]);
    }

    /// `direct` 与手工 \(f_r\cdot E\) 必须一致：`f_r` 只算一次，不许在调用方再乘基色。
    #[test]
    fn direct_is_brdf_times_irradiance() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let l = Vec3::new(0.0, 0.0, 1.0);
        let m = Material::new([0.5; 3], 0.0, 0.8);
        let s = LightSample::sun(l, [2.0; 3], 1.0);
        let got = direct(&m, n, v, &s);
        let want = m.brdf(n, v, l).sum()[0] * 2.0;
        assert!((got[0] - want).abs() < 1.0e-5, "got {got:?} want {want}");
    }

    /// 可见性 0 时直接光必须为 0（\(V\) 只缩放、不改方向）。
    #[test]
    fn shadowed_light_contributes_nothing() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let m = Material::new([0.5; 3], 0.0, 0.8);
        let s = LightSample::sun(Vec3::Z, [2.0; 3], 0.0);
        assert_eq!(direct(&m, n, v, &s), [0.0; 3]);
    }

    /// 余弦采样的方向都落在上半球，且 `cosine_pdf` 与其一致。
    #[test]
    fn cosine_sampling_stays_on_upper_hemisphere() {
        for i in 0..32 {
            let l = sample_cosine(Vec3::Z, [i as f32 / 32.0, (i * 7 % 32) as f32 / 32.0]);
            assert!(l.z >= -1.0e-5, "穿到背面: {l:?}");
        }
        assert!((cosine_pdf(1.0) - 1.0 / std::f32::consts::PI).abs() < 1.0e-6);
        assert_eq!(cosine_pdf(-0.5), 0.0);
    }

    /// GGX 采样返回的方向与 pdf 都必须有限、非负，pdf 与 `ggx_pdf` 同一口径。
    #[test]
    fn ggx_sampling_returns_finite_pdf() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        for r in [0.05_f32, 0.4, 0.9] {
            for i in 0..8 {
                let (l, pdf) = sample_ggx(n, v, r, [i as f32 / 8.0, (i * 3 % 8) as f32 / 8.0]);
                assert!(
                    l.is_finite() && pdf.is_finite() && pdf > 0.0,
                    "r={r} l={l:?} pdf={pdf}"
                );
                let again = ggx_pdf(n, v, l, (r * r).max(1.0e-3));
                assert!((again - pdf).abs() < 1.0e-4, "两条 pdf 口径不一致");
            }
        }
    }

    /// 太阳盘采样的结果必须在 `tan(视半径)` 的锥内。
    #[test]
    fn sun_disk_stays_inside_cone() {
        let sun = Vec3::Z;
        let (t, b) = orthonormal_basis(sun);
        for i in 0..16 {
            let d = sun_disk_dir(
                sun,
                t,
                b,
                0.1,
                [i as f32 / 16.0, (i * 5 % 16) as f32 / 16.0],
            );
            assert!(d.z > 0.98, "偏出锥: {d:?}");
        }
    }

    #[test]
    fn mis_and_rr_are_bounded() {
        assert!((mis_weight(1.0, 3.0) - 0.25).abs() < 1.0e-6);
        assert_eq!(mis_weight(0.0, 0.0), 0.0);
        assert!((rr_probability(0.7, 0.1, 0.9) - 0.7).abs() < 1.0e-6);
        assert!((rr_probability(5.0, 0.1, 0.9) - 0.9).abs() < 1.0e-6);
    }

    /// 金属没有漫反射环境项，只有 \(F_0\) 那份镜面环境（基色逐通道取）。
    ///
    /// 这条防的是「金属球看起来是哑光球」：`dome_diffuse_term` 曾经无条件乘基色，
    /// 于是 `f_d = 0` 的纯金属照样拿到一整份漫反射环境光。
    #[test]
    fn metal_has_dome_specular_term_only() {
        let m = Material::new([0.9, 0.4, 0.1], 1.0, 0.2);
        let e = [0.5, 0.5, 0.5];
        assert_eq!(dome_diffuse_term(&m, e), [0.0; 3], "金属不许有漫反射环境项");
        let s = dome_specular_term(&m, e);
        for c in 0..3 {
            assert!((s[c] - m.diffuse_color[c] * 0.5).abs() < 1.0e-6, "镜面环境必须取 F0");
        }
    }

    /// 电介质：漫反射环境项按 \((1-m)\) 全额给，镜面环境项只有 4%。
    #[test]
    fn dielectric_keeps_diffuse_and_gets_four_percent() {
        let m = Material::new([1.0; 3], 0.0, 0.8);
        let e = [1.0; 3];
        assert!((dome_diffuse_term(&m, e)[0] - 1.0).abs() < 1.0e-6);
        assert!((dome_specular_term(&m, e)[0] - 0.04).abs() < 1.0e-6);
    }

    /// USD `inputs:specular = 0` 时直接光的镜面瓣必须整瓣归零（只剩漫反射那份）；
    /// `inputs:diffuse = 0` 时漫反射瓣归零（只剩镜面那份）；两权重 1 时与 `direct_from_irradiance` 逐项相同。
    #[test]
    fn zero_specular_kills_specular_term() {
        let m = Material::new([0.7, 0.5, 0.3], 0.0, 0.25);
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let wi = Vec3::new(0.3, 0.4, 0.866_025_4);
        let e = [0.8, 0.6, 0.4];
        let (fd, fs) = m.lobes(n, v, wi);
        assert!(fs.iter().all(|c| *c > 0.0), "镜面瓣不能为 0，否则这条测不出东西");

        let with_spec = direct_from_irradiance_weighted(&m, n, v, wi, e, 1.0, 1.0);
        let no_spec = direct_from_irradiance_weighted(&m, n, v, wi, e, 1.0, 0.0);
        let all_zero_spec = direct_from_irradiance_weighted(&m, n, v, wi, e, 1.0, 0.0);
        for ch in 0..3 {
            // specular=0：只剩 f_d·E，镜面瓣被整瓣杀掉。
            let want = fd[ch] * e[ch];
            assert!(
                (no_spec[ch] - want).abs() < 1.0e-6,
                "specular=0 通道 {ch}: {:.6} ≠ f_d·E {want:.6}",
                no_spec[ch]
            );
            assert!(
                (no_spec[ch] - all_zero_spec[ch]).abs() < 1.0e-9,
                "determinism"
            );
            // 两权重都 1：与不带权重的 `direct_from_irradiance` 同值。
            let plain = direct_from_irradiance(&m, n, v, wi, e);
            assert!(
                (with_spec[ch] - plain[ch]).abs() < 1.0e-6,
                "两权重 1 应与 direct_from_irradiance 同值，通道 {ch}: {:.6} vs {:.6}",
                with_spec[ch],
                plain[ch]
            );
            // 且「带镜面」严格大于「去掉镜面」（镜面瓣有正贡献）。
            assert!(
                with_spec[ch] > no_spec[ch] + 1.0e-6,
                "镜面瓣必须贡献正量：{:.6} vs {:.6}",
                with_spec[ch],
                no_spec[ch]
            );
        }

        // diffuse=0：漫反射瓣归零，只剩 f_s·E。
        let no_diff = direct_from_irradiance_weighted(&m, n, v, wi, e, 0.0, 1.0);
        for ch in 0..3 {
            assert!(
                (no_diff[ch] - fs[ch] * e[ch]).abs() < 1.0e-6,
                "diffuse=0 通道 {ch}: {:.6} ≠ f_s·E {:.6}",
                no_diff[ch],
                fs[ch] * e[ch]
            );
        }

        // 全金属（f_d≡0）且 specular=0：整条直接光归零。
        let metal = Material::new([0.9, 0.9, 0.9], 1.0, 0.1);
        let dark = direct_from_irradiance_weighted(&metal, n, v, wi, e, 1.0, 0.0);
        assert!(
            dark.iter().all(|c| *c < 1.0e-6),
            "镜面权重为 0 时纯金属直接光应为 0，实得 {dark:?}"
        );
    }
}
