// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Cook-Torrance BRDF 的**唯一实现**（`00_doc/00_必读/03_geom23 USD 规范.md` §二十五）。
//! 参数和返回：纯函数，输入基色/金属度/粗糙度/几何与方向，输出「漫反射 + 镜面」两个逐通道项，未乘 \(L_i\)、未乘余弦。
//! 一般用法：CPU 光追、CPU 光栅、烘焙都只调这里；GPU 侧（GLES / Vulkan 内核）按同一串乘加逐行复刻，参数由 `raytrace::gpu_v2` 打包。
//! 用在案例：`03` 的装配点（两个渲染器共用本处唯一实现；本文不认识任何渲染器名）。

use geom23_core::math::Vec3;

/// \(f_r=f_d+f_s\) 的两个加项（逐通道）。
///
/// 全库只有这一份 BRDF：三处（光追 / 光栅 / 烘焙）各写一遍必然漂移，
/// 曾经就是「光栅没除 π、光追多乘一次 diffuse_color」的来源。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Brdf {
    /// \(f_d=\dfrac{(1-F)(1-m)\,\text{diffuse_color}}{\pi}\)
    pub diffuse: [f32; 3],
    /// \(f_s=\dfrac{F\,D\,G}{4(n\cdot l)(n\cdot v)}\)
    pub specular: [f32; 3],
}

impl Brdf {
    /// \(f_r=f_d+f_s\)。
    pub fn sum(&self) -> [f32; 3] {
        [
            self.diffuse[0] + self.specular[0],
            self.diffuse[1] + self.specular[1],
            self.diffuse[2] + self.specular[2],
        ]
    }

    /// 亮度（Rec.709 权重）。只用于「镜面占多少」这类比例判断，不参与成像。
    pub fn lum(&self) -> (f32, f32) {
        let l = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        (l(self.diffuse).max(0.0), l(self.specular).max(0.0))
    }

    /// 镜面项在一次弹射里被选中的概率；两项都为 0 时退 0（全走漫反射）。
    pub fn spec_share(&self) -> f32 {
        let (d, s) = self.lum();
        let t = d + s;
        if !t.is_finite() || t <= 0.0 {
            0.0
        } else {
            (s / t).clamp(0.0, 1.0)
        }
    }
}

/// Schlick 菲涅耳：\(F=F_0+(1-F_0)(1-v\cdot h)^5\)。
pub fn fresnel(f0: f32, cos_theta: f32) -> f32 {
    let c = (1.0 - cos_theta).clamp(0.0, 1.0);
    f0 + (1.0 - f0) * c.powi(5)
}

/// 电介质在正入射下的镜面反射率：\(F_0=\left(\dfrac{n-1}{n+1}\right)^2\)。
///
/// `ior` 先夹到 `[1, ∞)`：`ior < 1`（或 NaN）按 1 算 ⇒ \(F_0=0\)，与 [`crate::pbr::Material::clamped`] 同口径。
pub fn f0_from_ior(ior: f32) -> f32 {
    let n = if ior.is_finite() { ior.max(1.0) } else { 1.0 };
    let r = (n - 1.0) / (n + 1.0);
    r * r
}

/// \(F_0\) 的**唯一派生式**（逐通道）：
///
/// - 镜面工作流（`use_specular_workflow`，USD `inputs:useSpecularWorkflow = 1`）：\(F_0 = 0.08\cdot\text{specularColor}\)；
/// - 金属工作流（默认）：\(F_0 = (1-m)\,F_0(n) + m\cdot\text{diffuseColor}\)，
///   其中 \(F_0(n)=((\text{ior}-1)/(\text{ior}+1))^2\)；`ior` 夹到 ≥ 1（`ior = 1.5` ⇒ 0.04）。
///
/// 注意别退回旧写法 `0.04 + 0.96m`：那样金属球的高光永远是白的，丢掉基色；
/// 也别把 0.04 写死：那样 `inputs:ior` 对镜面反射形同摆设（问题清单「材质与 BRDF」）。
pub fn f0_of(ior: f32, use_specular_workflow: bool, specular_color: [f32; 3], metallic: f32, diffuse_color: [f32; 3]) -> [f32; 3] {
    let m = if metallic.is_finite() { metallic.clamp(0.0, 1.0) } else { 0.0 };
    if use_specular_workflow {
        return [
            0.08 * specular_color[0],
            0.08 * specular_color[1],
            0.08 * specular_color[2],
        ];
    }
    let d = f0_from_ior(ior);
    [
        d + (diffuse_color[0] - d) * m,
        d + (diffuse_color[1] - d) * m,
        d + (diffuse_color[2] - d) * m,
    ]
}

/// GGX 法线分布 \(D_{\text{GGX}}(h)=\dfrac{\alpha^2}{\pi((n\cdot h)^2(\alpha^2-1)+1)^2}\)。
pub fn ggx_d(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    a2 / (std::f32::consts::PI * d * d).max(1.0e-8)
}

/// Smith 遮蔽单方向 \(G_1(x)=\dfrac{2x}{x+\sqrt{\alpha^2+(1-\alpha^2)x^2}}\)。
pub fn smith_g1(n_dot_x: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let c = n_dot_x.clamp(0.0, 1.0);
    2.0 * c / (c + (a2 + (1.0 - a2) * c * c).sqrt()).max(1.0e-6)
}

/// 完整 Cook-Torrance BRDF。`v` 指向观察者、`l` 指向光源，均已归一。
///
/// `f0` 由调用方从材质参数派生（[`f0_of`] / [`f0_from_ior`]）后传进来：GPU 内核只收打包好的占位反射率，
/// 不再自行重算 `0.04` 之类的常数。需要按 USD 材质一步算的用 [`crate::pbr::Material::brdf`]。
pub fn brdf(f0: [f32; 3], diffuse_color: [f32; 3], metallic: f32, roughness: f32, n: Vec3, v: Vec3, l: Vec3) -> Brdf {
    let nl = n.dot(l);
    let nv = n.dot(v);
    if nl <= 0.0 || nv <= 0.0 {
        return Brdf::default();
    }
    let m = metallic.clamp(0.0, 1.0);
    let r = roughness.clamp(0.0, 1.0);
    let h = (v + l).normalized_or_zero();
    let nh = n.dot(h).max(0.0);
    let vh = v.dot(h).clamp(0.0, 1.0);
    let alpha = (r * r).max(1.0e-3);
    let d = ggx_d(nh, alpha);
    let g = smith_g1(nv, alpha) * smith_g1(nl, alpha);
    let spec_common = d * g / (4.0 * nv * nl).max(1.0e-6);
    let c5 = (1.0 - vh).powi(5);
    let mut out = Brdf::default();
    let mut f_avg = 0.0;
    for i in 0..3 {
        let f = f0[i] + (1.0 - f0[i]) * c5;
        f_avg += f;
        out.specular[i] = f * spec_common;
    }
    f_avg /= 3.0;
    // 能量分配：镜面拿走的能量不再给漫反射。
    let kd = (1.0 - f_avg) * (1.0 - m);
    for i in 0..3 {
        out.diffuse[i] = kd * diffuse_color[i] / std::f32::consts::PI;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 默认电介质（金属度 0）：\(F_0 = ((ior-1)/(ior+1))^2\)。
    fn f0_dielectric(ior: f32) -> [f32; 3] {
        let f = f0_from_ior(ior);
        [f; 3]
    }

    /// 白电介质正对着：\(f_d=(1-F_0)\cdot1/\pi\)（\(F_0=0.04\)、\(m=0\)）。
    #[test]
    fn white_diffuse_is_energy_split_over_pi() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let l = Vec3::new(0.0, 0.0, 1.0);
        let b = brdf(f0_dielectric(1.5), [1.0; 3], 0.0, 1.0, n, v, l);
        let want = 0.96 / std::f32::consts::PI;
        assert!((b.diffuse[0] - want).abs() < 1.0e-4, "f_d={}", b.diffuse[0]);
    }

    /// 问题清单「材质与 BRDF」验收：\(F_0\) 从 `ior` 派生（1.5→0.04、1.33→0.0201、2.0→0.1111，容差 1e-4）。
    #[test]
    fn f0_from_ior_matches_fresnel_at_normal() {
        for (ior, want) in [(1.5_f32, 0.04_f32), (1.33, 0.0201), (2.0, 0.1111)] {
            let got = f0_from_ior(ior);
            assert!((got - want).abs() < 1.0e-4, "ior={ior}: F0={got} 应为 {want}");
            let f0 = f0_of(ior, false, [0.5; 3], 0.0, [1.0; 3]);
            assert!(
                f0.iter().all(|c| (c - want).abs() < 1.0e-4),
                "ior={ior} 金属度 0 时 f0_of 应等于 F0(ior)：{f0:?}"
            );
        }
        // ior < 1 夹到 1 ⇒ F0 = 0，不出 NaN / 负值。
        assert_eq!(f0_from_ior(0.2), 0.0);
        assert_eq!(f0_from_ior(f32::NAN), 0.0);
    }

    /// 镜面工作流：\(F_0 = 0.08\cdot\text{specularColor}\)，与 `ior`/`metallic` 无关。
    #[test]
    fn specular_workflow_uses_specular_color() {
        let f0 = f0_of(1.5, true, [0.25, 0.5, 1.0], 0.0, [0.9, 0.1, 0.1]);
        for (got, want) in f0.iter().zip([0.02_f32, 0.04, 0.08]) {
            assert!((got - want).abs() < 1.0e-6, "f0={f0:?}");
        }
        // 默认 0.5 灰 ⇒ F0 = 0.04，与 ior=1.5 的金属工作流默认值一致。
        let d = f0_of(1.0, true, [0.5; 3], 0.0, [1.0; 3]);
        assert!(d.iter().all(|c| (c - 0.04).abs() < 1.0e-6));
    }

    /// 金属：漫反射为零、\(F_0\) 取基色（高光带色），这正是 §八 第 2 条的目的。
    #[test]
    fn metal_has_no_diffuse_and_colored_f0() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let l = Vec3::new(0.0, 0.0, 1.0);
        let f0 = f0_of(1.5, false, [0.5; 3], 1.0, [0.9, 0.4, 0.1]);
        let b = brdf(f0, [0.9, 0.4, 0.1], 1.0, 0.2, n, v, l);
        assert_eq!(b.diffuse, [0.0; 3]);
        assert!(b.specular[0] > b.specular[2], "金属高光必须带基色");
    }

    /// 镜面项必须有限非负（粗糙度从清晰到极糙扫一遍）。
    #[test]
    fn specular_is_finite_across_roughness() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.2, 1.0).normalized();
        let f0 = f0_of(1.5, false, [0.5; 3], 0.5, [0.5; 3]);
        for r in [0.05_f32, 0.3, 0.7, 1.0] {
            let l = Vec3::new(0.3, 0.1, 0.9).normalized();
            let s = brdf(f0, [0.5; 3], 0.5, r, n, v, l).specular;
            assert!(
                s.iter().all(|c| c.is_finite() && *c >= 0.0),
                "粗糙度 {r}: {s:?}"
            );
        }
    }

    #[test]
    fn back_facing_light_gives_nothing() {
        let n = Vec3::Z;
        let v = Vec3::new(0.0, 0.0, 1.0);
        let l = Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(
            brdf(f0_dielectric(1.5), [0.5; 3], 0.0, 0.5, n, v, l),
            Brdf::default()
        );
    }

    #[test]
    fn fresnel_grows_at_grazing() {
        assert!(fresnel(0.04, 0.1) > fresnel(0.04, 0.9));
    }

    /// 粗糙度不影响 \(F_0\) 本身：正入射、半程向量 = 法线时 \(f_s = F_0\cdot D\cdot G/(4 n_v n_l)\)，
    /// 用 `ior = 2.0` 的高折射率电介质检查镜面项确实随 `ior` 变（旧的 0.04 常数不会动）。
    #[test]
    fn specular_term_follows_ior() {
        let n = Vec3::Z;
        let v = Vec3::Z;
        let l = Vec3::Z;
        let s15 = brdf(f0_dielectric(1.5), [1.0; 3], 0.0, 0.5, n, v, l).specular[0];
        let s20 = brdf(f0_dielectric(2.0), [1.0; 3], 0.0, 0.5, n, v, l).specular[0];
        let ratio = s20 / s15;
        assert!(
            (ratio - 0.1111 / 0.04).abs() < 0.01,
            "高光应随 F0 线性缩放：比值 {ratio}"
        );
    }
}
