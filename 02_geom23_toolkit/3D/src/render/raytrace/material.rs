// USD 符合性待核：未过契约 §21 三闸
//! 是什么：可插拔材质接口：Material / Surface / TexturedMaterial（四图五通道、TBN 扰动、透射拆支）。
//! 参数和返回：Material::{eval, eval_direct, pdf, sample, perturb_normal}；Surface::new；TexturedMaterial::new；dielectric。
//! 一般用法：BSDF 公式全调 SDK brdf / pbr；材质层只做按 uv 取参数、分支选择与透射拆支。
//! 用在案例：geom23-3d::render::raytrace::integrator；geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 命名：diffuse_color / metallic / roughness / normal / occlusion 按 `UsdPreviewSurface` 输入命名（规范 §8/§18）；
// `refraction` 是渲染器私有折射权重，**不是** USD `inputs:opacity`；
// 公式：f_r / fresnel / sample_ggx / sample_cosine / ggx_pdf / cosine_pdf / mis_weight → SDK brdf.rs / pbr.rs（`12` 第三编 §二十五/§二十八）；
// 分支概率 branch_split() 0.5 → 依据 `12` 第三编 §九 条文6；ROUGHNESS_MIN = 0.04 → 依据 `17` §五.5；
// occlusion 只压漫反射、eval_direct 不含 occlusion → 依据 `12` 第三编 §27.1/§27.4；TBN 法线贴图解码按 glTF 切线空间约定（扩展）；
// 透射界面（refraction > 0）→ 依据 `12` 第三编 §二十五.4，折射唯一实现取 `super::refract::refract`。

use geom23_core::math::Vec3;
use geom23_render::brdf::Brdf;
use geom23_render::pbr::{
    branch_split, cosine_pdf, ggx_pdf, mis_weight, sample_cosine, sample_ggx,
};

/// 粗糙度物理下限（`17` §五.5 `ROUGHNESS_MIN`）：GGX 在 r→0 处退化，低于它按 0.04 算。
pub const ROUGHNESS_MIN: f32 = 0.04;

/// BSDF 采样结果：`f·cos/pdf` 由积分器按 pdf 约定算。
#[derive(Clone, Copy, Debug)]
pub struct BsdfSample {
    /// 出射方向（世界，单位）。
    pub dir: Vec3,
    /// 该方向上的 BSDF 值 `f_r`。
    pub f: [f32; 3],
    /// 按立体角的 pdf。
    pub pdf: f32,
    /// 这一支是不是 delta（镜面 / 折射）：delta 支路不做 MIS。
    pub delta: bool,
    /// 支路类型：0 漫反射，1 镜面，2 透射。
    pub lobe: u8,
}

/// 可插拔表面材质。
pub trait Material: Send + Sync {
    /// 按命中点求 BSDF 值 `f_r(n→v, l)`（含 occlusion 对漫反射的遮蔽，用于间接光 / 环境项）。
    fn eval(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3];
    /// 直接光用 `f_r`：**不带 occlusion**（`12` 第三编 §27.1 直接光公式不含 occlusion；occlusion 只压间接漫反射，见 §27.4）。
    fn eval_direct(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3] {
        self.eval(n, v, l, uv)
    }
    /// 按灯权重求 `f_r`（USD `inputs:diffuse` / `inputs:specular`）：漫反射瓣乘 `diff_w`、
    /// 镜面瓣乘 `spec_w`；默认忽略权重，与 [`Self::eval`] 同口径。
    fn eval_scaled(
        &self,
        n: Vec3,
        v: Vec3,
        l: Vec3,
        uv: [f32; 2],
        _diff_w: f32,
        _spec_w: f32,
    ) -> [f32; 3] {
        self.eval(n, v, l, uv)
    }
    /// 按 `(xi0,xi1)` 采一个出射方向。
    fn sample(&self, n: Vec3, v: Vec3, uv: [f32; 2], xi: [f32; 2]) -> Option<BsdfSample>;
    /// 按灯权重采一个出射方向（USD `inputs:diffuse` / `inputs:specular`）：`diff_w` 压漫反射瓣、
    /// `spec_w` 压镜面瓣；默认忽略权重，与 [`Self::sample`] 同口径（光追积分器按灯调它）。
    fn sample_weighted(
        &self,
        n: Vec3,
        v: Vec3,
        uv: [f32; 2],
        xi: [f32; 2],
        _diff_w: f32,
        _spec_w: f32,
    ) -> Option<BsdfSample> {
        self.sample(n, v, uv, xi)
    }
    /// pdf（供 MIS）。
    fn pdf(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> f32;
    /// 自发光（面积光 / 发光材质；默认 0）。
    fn emission(&self, _uv: [f32; 2]) -> [f32; 3] {
        [0.0; 3]
    }
    /// 这一面是否是折射界面（`refraction > 0`，渲染器私有开关，不是 USD `inputs:opacity`）。
    fn refractive(&self, uv: [f32; 2]) -> bool {
        self.params(uv).refraction > 0.0
    }
    /// 取底层数值参数（默认材质用；程序化材质可返回代表性值）。
    fn params(&self, uv: [f32; 2]) -> geom23_render::pbr::Material;
    /// 法线扰动：默认返回传入的光滑法线；法线贴图材质在这里按切线基改写。
    /// `tangent` / `bitangent` 是命中点几何给的切线空间基（`12` 第三编 §七），由 `Hit` 携带。
    fn perturb_normal(&self, sn: Vec3, _tangent: Vec3, _bitangent: Vec3, _uv: [f32; 2]) -> Vec3 {
        sn
    }
    fn kind(&self) -> &'static str;
}

/// 默认材质：直接包 `pbr::Material`，公式走 SDK 唯一实现。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub m: geom23_render::pbr::Material,
    /// 程序化棋盘强度（0 = 纯色）；地面的明暗格在这里，不写进公式层。
    pub checker: f32,
    pub cell: f32,
}

impl Surface {
    pub fn new(m: geom23_render::pbr::Material) -> Self {
        Self {
            m,
            checker: 0.0,
            cell: 1.0,
        }
    }

    pub fn checker(m: geom23_render::pbr::Material, strength: f32, cell: f32) -> Self {
        Self {
            m,
            checker: strength.clamp(0.0, 1.0),
            cell: cell.max(0.01),
        }
    }

    fn diffuse_color_at(&self, uv: [f32; 2]) -> [f32; 3] {
        if self.checker <= 0.0 {
            return self.m.diffuse_color;
        }
        let cx = (uv[0] / self.cell).floor() as i32;
        let cy = (uv[1] / self.cell).floor() as i32;
        let k = if (cx ^ cy) & 1 == 0 { 1.0 } else { 1.0 - self.checker };
        [
            self.m.diffuse_color[0] * k,
            self.m.diffuse_color[1] * k,
            self.m.diffuse_color[2] * k,
        ]
    }

    /// 按 uv 取局部数值材质（把棋盘折进 diffuse_color）。
    fn local(&self, uv: [f32; 2]) -> geom23_render::pbr::Material {
        let mut m = self.m.clamped();
        m.diffuse_color = self.diffuse_color_at(uv);
        // 粗糙度下限 0.04（`17` §五.5；SDK 的 clamped() 只夹 0..1，不替场景补这个下限）。
        m.roughness = m.roughness.clamp(ROUGHNESS_MIN, 1.0);
        m
    }

    /// 弹射分支概率（`12` 第三编 §九 条文 6 / §二十五.3）：固定 `pbr::branch_split()`，不按 metallic/roughness 硬切。
    /// 透射界面不在这里：它由积分器按 §25.4 拆成反射/折射两支（见 [`dielectric`]）。
    fn split_probabilities() -> (f32, f32) {
        let p_spec = branch_split();
        (p_spec, 1.0 - p_spec)
    }
}

/// 透射界面的一次拆分结果（`12` 第三编 §25.4）：反射支 / 折射支方向 + 菲涅耳 + 透射染色。
///
/// 约定：`n_facing` 必须朝向来光一侧（`dot(n_facing, incident) < 0`）；
/// 进入/离开由积分器按 `Hit.exiting`（即 `!Hit.front`）判定后传进 `entering`。
#[derive(Clone, Copy, Debug)]
pub struct Dielectric {
    /// 镜面反射方向（单位，指向入射侧）。
    pub reflected: Vec3,
    /// 折射方向（单位，指向介质内部）；全内反射时为 `None`。
    pub refracted: Option<Vec3>,
    /// 界面反射率 `F`（Schlick；全内反射时恒为 1）。
    pub fresnel: f32,
    /// 透射支的基色染色 `T · diffuse_color`（`12` 第三编 §25.4：基色只对折射那一份按通道吸收）。
    pub tint: [f32; 3],
}

/// 透射界面：Snell 折射 + 全内反射 + Schlick 菲涅耳（`12` 第三编 §25.4）。
///
/// 依据：规范 §二十五.4 的 \(\eta=n_{from}/n_{to}\)、\(k=1-\eta^2(1-\cos^2\theta_i)\)、
/// \(F_0=((n_1-n_2)/(n_1+n_2))^2\) 与 `brdf::fresnel` 同式；实现直接调 toolkit 唯一实现
/// `crate::render::raytrace::refract::refract`（不复制公式）。
/// 自写：进入/离开两侧折射率的选取（`entering` → `1→ior`，离开 → `ior→1`）与透射染色。
pub fn dielectric(
    m: &geom23_render::pbr::Material,
    n_facing: Vec3,
    incident: Vec3,
    entering: bool,
) -> Dielectric {
    let ior = if m.ior.is_finite() { m.ior.max(1.0) } else { 1.0 };
    let (from, to) = if entering { (1.0, ior) } else { (ior, 1.0) };
    let r = crate::render::raytrace::refract::refract(incident, n_facing, from, to);
    let t = if m.refraction.is_finite() {
        m.refraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Dielectric {
        reflected: incident.reflect(n_facing).normalized_or_zero(),
        refracted: r.dir,
        fresnel: if r.fresnel.is_finite() {
            r.fresnel.clamp(0.0, 1.0)
        } else {
            1.0
        },
        tint: [m.diffuse_color[0] * t, m.diffuse_color[1] * t, m.diffuse_color[2] * t],
    }
}

impl Material for Surface {
    fn eval(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3] {
        let m = self.local(uv);
        let b: Brdf = m.brdf(n, v, l);
        if m.refraction > 0.0 {
            // 依据 `12` 第三编 §25.4：透射界面「这一侧没有漫反射」，只剩镜面那份。
            return b.specular;
        }
        b.sum()
    }

    fn eval_direct(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3] {
        // 透射界面在积分器里先走 §25.4 的反射/折射两支，不参与 NEE（镜面 delta 采样不到灯）；
        // 不透射时与 `eval` 同式（直接光不含 occlusion，`12` 第三编 §27.1）。
        self.eval(n, v, l, uv)
    }

    fn eval_scaled(
        &self,
        n: Vec3,
        v: Vec3,
        l: Vec3,
        uv: [f32; 2],
        diff_w: f32,
        spec_w: f32,
    ) -> [f32; 3] {
        let m = self.local(uv);
        let b: Brdf = m.brdf(n, v, l);
        let d = b.diffuse;
        let s = b.specular;
        if m.refraction > 0.0 {
            // 透射界面：这一侧没有漫反射，只有镜面那份（同样乘灯 specular 权重）。
            return [s[0] * spec_w, s[1] * spec_w, s[2] * spec_w];
        }
        [
            d[0] * diff_w + s[0] * spec_w,
            d[1] * diff_w + s[1] * spec_w,
            d[2] * diff_w + s[2] * spec_w,
        ]
    }

    fn sample(&self, n: Vec3, v: Vec3, uv: [f32; 2], xi: [f32; 2]) -> Option<BsdfSample> {
        let m = self.local(uv);
        if m.refraction > 0.0 {
            // 依据 `12` 第三编 §25.4：透射界面由积分器拆成反射/折射两支（[`dielectric`]），
            // 不走这里的单支 BSDF 采样。
            return None;
        }
        let (p_spec, p_diff) = Self::split_probabilities();
        let pick = xi[0];
        if pick < p_spec {
            // 抽签用掉的 `xi[0]` 不能原样再喂给采样器：分支内要把它重新归一到 `[0,1)`，
            // 否则镜面支只剩 `xi[0] ∈ [0, p_spec)`（半程向量半径被截到 `√p_spec`），
            // 采样分布与 pdf 不同口径 → CPU 档金属反射偏亮（GPU 档用独立随机数，无此偏差）。
            let u0 = (pick / p_spec).clamp(0.0, 1.0);
            let (dir, _) = sample_ggx(n, v, m.roughness, [u0, xi[1]]);
            if dir.dot(n) <= 0.0 {
                return None;
            }
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: b.sum(),
                pdf: p_spec * ggx_pdf(n, v, dir, m.alpha()),
                delta: false,
                lobe: 1,
            })
        } else {
            let u0 = ((pick - p_spec) / p_diff.max(1.0e-6)).clamp(0.0, 1.0);
            let dir = sample_cosine(n, [u0, xi[1]]);
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: b.sum(),
                pdf: p_diff * cosine_pdf(n.dot(dir)),
                delta: false,
                lobe: 0,
            })
        }
    }

    /// 按灯权重采样：镜面瓣的 `f` 乘 `spec_w`、漫反射瓣的 `f` 乘 `diff_w`（USD `inputs:diffuse`
    /// / `inputs:specular`，§10 六类灯；光追积分器在 NEE 处同样分别压两瓣）。
    fn sample_weighted(
        &self,
        n: Vec3,
        v: Vec3,
        uv: [f32; 2],
        xi: [f32; 2],
        diff_w: f32,
        spec_w: f32,
    ) -> Option<BsdfSample> {
        let m = self.local(uv);
        if m.refraction > 0.0 {
            return None;
        }
        let (p_spec, p_diff) = Self::split_probabilities();
        let pick = xi[0];
        if pick < p_spec {
            let u0 = (pick / p_spec).clamp(0.0, 1.0);
            let (dir, _) = sample_ggx(n, v, m.roughness, [u0, xi[1]]);
            if dir.dot(n) <= 0.0 {
                return None;
            }
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: b.specular.map(|c| c * spec_w),
                pdf: p_spec * ggx_pdf(n, v, dir, m.alpha()),
                delta: false,
                lobe: 1,
            })
        } else {
            let u0 = ((pick - p_spec) / p_diff.max(1.0e-6)).clamp(0.0, 1.0);
            let dir = sample_cosine(n, [u0, xi[1]]);
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: b.diffuse.map(|c| c * diff_w),
                pdf: p_diff * cosine_pdf(n.dot(dir)),
                delta: false,
                lobe: 0,
            })
        }
    }

    fn pdf(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> f32 {
        let m = self.local(uv);
        if m.refraction > 0.0 {
            // 透射界面是 delta 分布：MIS 里 pdf 记 0（不走 BSDF 采样）。
            return 0.0;
        }
        let (p_spec, p_diff) = Self::split_probabilities();
        let pd = p_diff * cosine_pdf(n.dot(l));
        let ps = p_spec * ggx_pdf(n, v, l, m.alpha());
        pd + ps
    }

    fn params(&self, uv: [f32; 2]) -> geom23_render::pbr::Material {
        self.local(uv)
    }

    fn kind(&self) -> &'static str {
        "surface"
    }
}

/// 发光材质：面积光贴片用，只发光不反射。
#[derive(Clone, Copy, Debug)]
pub struct Emissive {
    pub radiance: [f32; 3],
}

impl Material for Emissive {
    fn eval(&self, _n: Vec3, _v: Vec3, _l: Vec3, _uv: [f32; 2]) -> [f32; 3] {
        [0.0; 3]
    }
    fn sample(&self, _n: Vec3, _v: Vec3, _uv: [f32; 2], _xi: [f32; 2]) -> Option<BsdfSample> {
        None
    }
    fn pdf(&self, _n: Vec3, _v: Vec3, _l: Vec3, _uv: [f32; 2]) -> f32 {
        0.0
    }
    fn emission(&self, _uv: [f32; 2]) -> [f32; 3] {
        self.radiance
    }
    fn params(&self, _uv: [f32; 2]) -> geom23_render::pbr::Material {
        geom23_render::pbr::Material::default()
    }
    fn kind(&self) -> &'static str {
        "emissive"
    }
}


/// 贴图材质：把 [`geom23_render::material::texture::TextureSet`] 接到 Material 接口。
/// 基础色 / 金属度 / 粗糙度 / 法线 / occlusion 五张图都真正参与成像。
pub struct TexturedMaterial {
    pub tex: std::sync::Arc<geom23_render::material::texture::TextureSet>,
}

impl TexturedMaterial {
    pub fn new(tex: std::sync::Arc<geom23_render::material::texture::TextureSet>) -> Self {
        Self { tex }
    }
}

impl Material for TexturedMaterial {
    fn eval(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3] {
        let s = self.tex.sample(uv);
        // occlusion 只压漫反射那份，不压镜面（物理：遮蔽是漫反射项的事）。
        let ao = s.occlusion;
        // 贴图材质没有 ior / specular workflow 输入：取 SDK 默认（金属工作流、ior = 1.5 ⇒ F0 = 0.04）。
        let b: Brdf = geom23_render::pbr::Material::new(s.diffuse_color, s.metallic, s.roughness)
            .brdf(n, v, l);
        [
            b.diffuse[0] * ao + b.specular[0],
            b.diffuse[1] * ao + b.specular[1],
            b.diffuse[2] * ao + b.specular[2],
        ]
    }

    fn eval_direct(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> [f32; 3] {
        let s = self.tex.sample(uv);
        let b: Brdf = geom23_render::pbr::Material::new(s.diffuse_color, s.metallic, s.roughness)
            .brdf(n, v, l);
        b.sum()
    }

    fn sample(&self, n: Vec3, v: Vec3, uv: [f32; 2], xi: [f32; 2]) -> Option<BsdfSample> {
        let s = self.tex.sample(uv);
        let m = geom23_render::pbr::Material::new(
            s.diffuse_color,
            s.metallic.clamp(0.0, 1.0),
            s.roughness.clamp(ROUGHNESS_MIN, 1.0),
        );
        // 与 Surface 同一条规则：固定一半一半（`pbr::branch_split`），不按 metallic/roughness 硬切。
        let p_spec = branch_split();
        let p_diff = 1.0 - p_spec;
        if xi[0] < p_spec {
            // 同 `Surface::sample`：分支抽签用过的 `xi[0]` 在分支内重新归一，避免采样分布被截半。
            let u0 = (xi[0] / p_spec).clamp(0.0, 1.0);
            let (dir, _) = sample_ggx(n, v, m.roughness, [u0, xi[1]]);
            if dir.dot(n) <= 0.0 {
                return None;
            }
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: [
                    b.diffuse[0] * s.occlusion + b.specular[0],
                    b.diffuse[1] * s.occlusion + b.specular[1],
                    b.diffuse[2] * s.occlusion + b.specular[2],
                ],
                pdf: p_spec * ggx_pdf(n, v, dir, m.alpha()),
                delta: false,
                lobe: 1,
            })
        } else {
            let u0 = ((xi[0] - p_spec) / p_diff.max(1.0e-6)).clamp(0.0, 1.0);
            let dir = sample_cosine(n, [u0, xi[1]]);
            let b: Brdf = m.brdf(n, v, dir);
            Some(BsdfSample {
                dir,
                f: [
                    b.diffuse[0] * s.occlusion + b.specular[0],
                    b.diffuse[1] * s.occlusion + b.specular[1],
                    b.diffuse[2] * s.occlusion + b.specular[2],
                ],
                pdf: p_diff * cosine_pdf(n.dot(dir)),
                delta: false,
                lobe: 0,
            })
        }
    }

    fn pdf(&self, n: Vec3, v: Vec3, l: Vec3, uv: [f32; 2]) -> f32 {
        let s = self.tex.sample(uv);
        let p_spec = branch_split();
        let pd = (1.0 - p_spec) * cosine_pdf(n.dot(l));
        let ps = p_spec * ggx_pdf(n, v, l, (s.roughness * s.roughness).max(1.0e-3));
        pd + ps
    }

    fn params(&self, uv: [f32; 2]) -> geom23_render::pbr::Material {
        let s = self.tex.sample(uv);
        geom23_render::pbr::Material::new(
            s.diffuse_color,
            s.metallic,
            s.roughness.clamp(ROUGHNESS_MIN, 1.0),
        )
    }

    /// 法线扰动：把切线空间法线按命中点切线基（`+u` / `+v`）贴到世界空间（`12` 第三编 §七）。
    fn perturb_normal(&self, sn: Vec3, tangent: Vec3, bitangent: Vec3, uv: [f32; 2]) -> Vec3 {
        let s = self.tex.sample(uv);
        let tnormal = Vec3::new(s.normal[0], s.normal[1], s.normal[2]).normalized_or_zero();
        if tnormal.length_squared() <= 0.0 {
            return sn;
        }
        (tangent * tnormal.x + bitangent * tnormal.y + sn * tnormal.z).normalized_or_zero()
    }

    fn kind(&self) -> &'static str {
        "textured"
    }
}

/// MIS 权重转出（供积分器统一调用，公式来自 SDK）。
pub fn balance(pdf_a: f32, pdf_b: f32) -> f32 {
    if pdf_a <= 0.0 {
        return 0.0;
    }
    mis_weight(pdf_a, pdf_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_eval_is_positive() {
        let s = Surface::new(geom23_render::pbr::Material::new([0.8; 3], 0.0, 0.5));
        let f = s.eval(Vec3::Z, Vec3::Z, Vec3::Z, [0.0, 0.0]);
        assert!(f.iter().all(|x| *x >= 0.0 && x.is_finite()));
    }

    #[test]
    fn checker_darkens_alternating_cells() {
        let m = geom23_render::pbr::Material::new([1.0; 3], 0.0, 1.0);
        let s = Surface::checker(m, 0.5, 1.0);
        let a = s.diffuse_color_at([0.5, 0.5]);
        let b = s.diffuse_color_at([1.5, 0.5]);
        assert!(a[0] > b[0], "相邻格必须一亮一暗");
    }

    #[test]
    fn balance_zero_pdf_is_zero() {
        assert_eq!(balance(0.0, 1.0), 0.0);
        assert!(balance(1.0, 1.0) > 0.0);
    }

    #[test]
    fn roughness_floor_is_enforced_per_spec() {
        // 依据：`17` §五.5 粗糙度下限 0.04；SDK `clamped()` 只夹 0..1，本层补下限。
        let s = Surface::new(geom23_render::pbr::Material::new([0.5; 3], 0.0, 0.0));
        assert_eq!(s.params([0.0, 0.0]).roughness, 0.04);
        let m = geom23_render::pbr::Material::new([0.5; 3], 0.5, -3.0);
        assert_eq!(Surface::new(m).params([0.0, 0.0]).roughness, 0.04);
    }

    fn flat_tex(occlusion: f32) -> std::sync::Arc<geom23_render::material::texture::TextureSet> {
        use geom23_render::material::texture::{Image, TextureSet, WrapMode};
        let one = |v: [f32; 4]| Image { w: 1, h: 1, px: vec![v], wrap: WrapMode::Repeat.pair() };
        std::sync::Arc::new(TextureSet {
            diffuse_color: one([0.8, 0.8, 0.8, 1.0]),
            metal_rough: one([0.0, 0.5, 0.0, 1.0]),
            normal: one([0.5, 0.5, 1.0, 1.0]),
            occlusion: one([occlusion, 0.0, 0.0, 1.0]),
        })
    }

    #[test]
    fn occlusion_darkens_only_diffuse_and_spares_direct_light() {
        // 依据：`12` 第三编 §27.4（occlusion 只压间接漫反射）、§27.1（直接光公式不含 occlusion）。
        let n = Vec3::Z;
        let v = Vec3::Z;
        let l = Vec3::Z;
        let t0 = TexturedMaterial::new(flat_tex(0.0));
        let t1 = TexturedMaterial::new(flat_tex(1.0));
        let with_occlusion = t0.eval(n, v, l, [0.5, 0.5]);
        let direct_base = t0.eval_direct(n, v, l, [0.5, 0.5]);
        let full = t1.eval(n, v, l, [0.5, 0.5]);
        // occlusion=0：漫反射整项被压掉，只剩镜面那一份（正入射时 > 0）。
        let b = geom23_render::pbr::Material::new([0.8; 3], 0.0, 0.5).brdf(n, v, l);
        for i in 0..3 {
            assert!((with_occlusion[i] - b.specular[i]).abs() < 1.0e-5, "occlusion 不该压镜面");
            assert!(direct_base[i] > b.specular[i] + 1.0e-4, "直接光不该被 occlusion 压");
            assert!((full[i] - b.sum()[i]).abs() < 1.0e-5, "occlusion=1 等于全量");
        }
    }

    #[test]
    fn normal_map_perturbation_follows_hit_tangent_basis() {
        use geom23_render::material::texture::{Image, TextureSet, WrapMode};
        let one = |v: [f32; 4]| Image { w: 1, h: 1, px: vec![v], wrap: WrapMode::Repeat.pair() };
        // 切线空间法线向 +X 倾：编码 (0.8,0.5,0.9) ≈ (0.6,0,0.8) 归一。
        let tex = std::sync::Arc::new(TextureSet {
            diffuse_color: one([1.0; 4]),
            metal_rough: one([0.0, 0.5, 0.0, 1.0]),
            normal: one([0.8, 0.5, 0.9, 1.0]),
            occlusion: one([1.0, 0.0, 0.0, 1.0]),
        });
        let m = TexturedMaterial::new(tex);
        let n = Vec3::Z;
        let p = m.perturb_normal(n, Vec3::X, Vec3::Y, [0.5, 0.5]);
        assert!(p.x > 0.4, "法线贴图 +X 应沿命中点 tangent：{p:?}");
        assert!(p.y.abs() < 0.05);
        assert!(p.z > 0.5);
    }
    #[test]
    fn dielectric_enters_refracts_toward_normal_and_reflects() {
        // 依据：`12` 第三编 §25.4 Snell + 镜面反射；进入 n=1→1.5。
        let mut m = geom23_render::pbr::Material::new([0.9, 0.8, 0.7], 0.0, 0.02);
        m.ior = 1.5;
        m.refraction = 1.0;
        let n = Vec3::Z;
        let inc = Vec3::new(0.5, 0.0, -0.866_025_4).normalized();
        let d = dielectric(&m, n, inc, true);
        let t = d.refracted.expect("未过临界角必须有折射支");
        assert!(t.z < 0.0, "进入必须穿过表面：{t:?}");
        assert!(t.x < inc.x, "进入光密介质必须向法线偏折：{t:?}");
        let sin_i = inc.cross(n).length();
        let sin_t = t.cross(n).length();
        assert!((sin_t * 1.5 - sin_i).abs() < 1.0e-4, "违反 Snell");
        assert!(d.fresnel > 0.0 && d.fresnel < 0.2, "斜入射菲涅耳应很小：{}", d.fresnel);
        let r = d.reflected;
        assert!(r.z > 0.0 && (r.x - inc.x).abs() < 1.0e-5, "反射方向要关于法线镜像：{r:?}");
        assert!((d.tint[0] - 0.9).abs() < 1e-6 && (d.tint[2] - 0.7).abs() < 1e-6);
    }

    #[test]
    fn dielectric_exit_total_internal_reflection() {
        // 依据：`12` 第三编 §25.4：k<0 全内反射、F=1、没有折射支（玻璃→空气 60° > 临界角 41.8°）。
        let mut m = geom23_render::pbr::Material::new([1.0; 3], 0.0, 0.02);
        m.ior = 1.5;
        m.refraction = 1.0;
        let sin60 = 60.0_f32.to_radians().sin();
        let cos60 = 60.0_f32.to_radians().cos();
        let inc = Vec3::new(sin60, 0.0, cos60); // 从玻璃内部射向外表面（+Z 侧）
        let n_face = -Vec3::Z; // 朝来光侧（内部）
        let d = dielectric(&m, n_face, inc, false);
        assert!(d.refracted.is_none(), "超过临界角必须全内反射");
        assert!((d.fresnel - 1.0).abs() < 1e-6);
        assert!(d.reflected.z < 0.0 && (d.reflected.x - sin60).abs() < 1.0e-5, "全反射回玻璃内部：{:?}", d.reflected);
    }

    #[test]
    fn dielectric_exit_normal_incidence_goes_straight() {
        let mut m = geom23_render::pbr::Material::new([0.5; 3], 0.0, 0.02);
        m.ior = 1.5;
        m.refraction = 1.0;
        let d = dielectric(&m, -Vec3::Z, Vec3::Z, false);
        let t = d.refracted.expect("垂直出射不满足全反射");
        assert!(t.z > 0.999, "垂直出射方向不变：{t:?}");
        let f0 = ((1.5_f32 - 1.0) / (1.5 + 1.0)).powi(2);
        assert!((d.fresnel - f0).abs() < 1e-4, "F 应为 F0={f0} 实得 {}", d.fresnel);
    }
}

