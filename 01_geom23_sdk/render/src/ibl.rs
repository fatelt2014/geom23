// USD 符合性待核：未过契约 §21 三闸
//! 是什么：IBL 间接光的纯函数口径——9 阶球谐漫反射辐照度、Split-Sum BRDF LUT 近似、漫/镜两条积分。
//! 参数和返回：`ShIrradiance`（RGB 各 9 系数）；`irradiance(sh, n) -> [f32;3]`；`brdf_lut(rough, n_dot_v) -> (scale, bias)`。
//! 一般用法：光栅侧间接光的唯一入口：漫反射查 SH / 辐照度图 / Lightmap，镜面走 Split-Sum（预过滤图 × LUT）。
//! 用在案例：暂无（环境图烘焙与纹理查表在视口 / gpu 侧接进来）
//! 公式：漫反射 `Ld = diffuse_color · E(n) · ao`；镜面 `Ls = env · (F0·scale + bias)`，`(scale, bias)` 来自 BRDF LUT 近似
//! 符号：E(n) 球谐辐照度；rough 粗糙度；n_dot_v 法线视线点积；F0 镜面反射率；ao 遮挡系数
//! 核心思想：先把「球谐求值 / Split-Sum 拆项」这套数学口径定死、可单测；环境图烘焙成纹理是后端的事，
//!   两侧后端与软光栅共用同一份积分公式，避免间接光各算一套
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §27.2（方向契约）与 §10（光）的 IBL 节
//!
//! 待接（需要后端纹理与烘焙，不在本模块范围）：BRDF LUT 纹理、辐照度图、预过滤环境图生成与采样、
//!   反射探针查表。清单条目：`08_API清单.md` A4 `GenerateBRDFLUT` / `GenerateIrradianceMap` /
//!   `GeneratePrefilteredEnvMap` / `ProjectSH` / `SampleIrradianceMap` / `SampleLightmap` /
//!   `SampleReflectionProbe`；A5 `IntegrateIBLDiffuse` / `IntegrateIBLSpecular`。

/// 9 阶球谐（l=0..2）辐照度系数，RGB 各 9 个。
///
/// 系数顺序固定为：`[Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22]`。
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ShIrradiance {
    /// `[通道][9 系数]`，通道顺序 R / G / B。
    pub rgb: [[f32; 9]; 3],
}

/// 球谐基函数（9 项）。方向未归一化时内部归一化，零向量退化成 `+Z`。
fn sh_basis(dir: [f32; 3]) -> [f32; 9] {
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    let (x, y, z) = if len > 1e-8 {
        (dir[0] / len, dir[1] / len, dir[2] / len)
    } else {
        (0.0, 0.0, 1.0)
    };
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

/// 单通道球谐求值：`Σ cᵢ · Yᵢ(n)`。
pub fn eval_sh_scalar(coef: &[f32; 9], dir: [f32; 3]) -> f32 {
    let b = sh_basis(dir);
    coef.iter().zip(b.iter()).map(|(c, k)| c * k).sum()
}

/// 按法线方向取球谐辐照度（RGB）。
pub fn irradiance(sh: &ShIrradiance, n: [f32; 3]) -> [f32; 3] {
    [
        eval_sh_scalar(&sh.rgb[0], n),
        eval_sh_scalar(&sh.rgb[1], n),
        eval_sh_scalar(&sh.rgb[2], n),
    ]
}

/// Split-Sum BRDF LUT 近似：返回 `(scale, bias)`，镜面项 `Ls = env · (F0·scale + bias)`。
///
/// 这是解析拟合占位（真实 LUT 要按粗糙度 × n_dot_v 采样烘焙表，落在后端纹理）：
/// - `rough = 0`（镜面）：bias ≈ 0，scale ≈ 1；
/// - `rough` 越大：scale 越小、bias 把 F0 往上抬；
/// - `n_dot_v` 越小（掠射）：F0 菲涅耳越明显，bias 越大。
///
/// 两个返回值都夹到 `0..=1`，坏输入（NaN / 越界）按 `rough=0, n_dot_v=1` 处理。
pub fn brdf_lut(roughness: f32, n_dot_v: f32) -> (f32, f32) {
    let r = if roughness.is_finite() {
        roughness.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ndv = if n_dot_v.is_finite() {
        n_dot_v.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fresnel = (1.0 - ndv).powi(2);
    let scale = (1.0 - r).clamp(0.0, 1.0);
    let bias = (r * fresnel * 0.5).clamp(0.0, 1.0);
    (scale, bias)
}

/// 漫反射环境积分：`Ld = diffuse_color · E(n) · occlusion`（USD `inputs:diffuseColor` 与 `inputs:occlusion`）。
///
/// USD规范要求：`E(n)` 来自 `DomeLight` 的环境辐照（规范 §10.4），不再有场景级 ambient 标量。
pub fn dome_diffuse(
    diffuse_color: [f32; 3],
    irradiance: [f32; 3],
    occlusion: Option<f32>,
) -> [f32; 3] {
    let occ = occlusion.unwrap_or(1.0).clamp(0.0, 1.0);
    [
        diffuse_color[0] * irradiance[0] * occ,
        diffuse_color[1] * irradiance[1] * occ,
        diffuse_color[2] * irradiance[2] * occ,
    ]
}

/// 镜面环境积分（`DomeLight` 环境图）：`Ls = env_spec · (F0·scale + bias)`。
///
/// `env_spec` 是预过滤环境图在反射方向上、对应粗糙度的颜色；`(scale, bias)` 由 [`brdf_lut`] 给出。
pub fn dome_specular(
    f0: [f32; 3],
    roughness: f32,
    n_dot_v: f32,
    env_spec: [f32; 3],
) -> [f32; 3] {
    let (scale, bias) = brdf_lut(roughness, n_dot_v);
    [
        env_spec[0] * (f0[0] * scale + bias),
        env_spec[1] * (f0[1] * scale + bias),
        env_spec[2] * (f0[2] * scale + bias),
    ]
}

/// 环境光一次性像素合成（台账 #32）：`DomeLight` 漫反射（球谐辐照度）+ 可选镜面（Split-Sum 近似）。
///
/// 视口对每个着色像素调一次，返回线性 RGB；`env_spec` 是预过滤环境图在反射方向、对应
/// 粗糙度的颜色，传 `None` 时只出漫反射（没有环境贴图时的兜底，等价于只调
/// [`dome_diffuse`]）。`view_dir` 是从表面指向相机的单位方向，`n_dot_v` 由本函数点积并夹取。
/// `occlusion` 为遮挡系数（USD `inputs:occlusion`），`None` 视作 1。
///
/// 这是 CPU 参考实现的像素口径；GPU 侧的环境贴图采样、BRDF LUT 纹理与预过滤烘焙仍在
/// 后端 / 资源层，本函数不持有任何纹理。
pub fn environment_shade(
    diffuse_color: [f32; 3],
    normal: [f32; 3],
    view_dir: [f32; 3],
    roughness: f32,
    f0: [f32; 3],
    sh: &ShIrradiance,
    env_spec: Option<[f32; 3]>,
    occlusion: Option<f32>,
) -> [f32; 3] {
    let irradiance = irradiance(sh, normal);
    let mut color = dome_diffuse(diffuse_color, irradiance, occlusion);
    if let Some(env) = env_spec {
        let ndv = normal[0] * view_dir[0] + normal[1] * view_dir[1] + normal[2] * view_dir[2];
        let spec = dome_specular(f0, roughness, ndv, env);
        color[0] += spec[0];
        color[1] += spec[1];
        color[2] += spec[2];
    }
    color
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_sh_is_dir_invariant() {
        let mut sh = ShIrradiance::default();
        sh.rgb[0][0] = 0.5;
        sh.rgb[1][0] = 0.4;
        sh.rgb[2][0] = 0.3;
        let a = irradiance(&sh, [1.0, 0.0, 0.0]);
        let b = irradiance(&sh, [0.0, 1.0, 0.0]);
        let c = irradiance(&sh, [0.0, 0.0, 1.0]);
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[0] - c[0]).abs() < 1e-6);
        assert!((a[1] - 0.4 * 0.282_095).abs() < 1e-5);
    }

    #[test]
    fn eval_sh_is_finite_for_any_dir() {
        let sh = ShIrradiance {
            rgb: [[0.1; 9]; 3],
        };
        for d in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, -1.0, -1.0]] {
            let e = irradiance(&sh, d);
            assert!(e.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn lut_bounds_and_monotonic() {
        for rough in [0.0f32, 0.25, 0.5, 1.0] {
            for ndv in [0.0f32, 0.5, 1.0] {
                let (scale, bias) = brdf_lut(rough, ndv);
                assert!((0.0..=1.0).contains(&scale));
                assert!((0.0..=1.0).contains(&bias));
            }
        }
        let (s0, b0) = brdf_lut(0.0, 1.0);
        assert_eq!(s0, 1.0);
        assert_eq!(b0, 0.0);
        let (s1, _) = brdf_lut(1.0, 1.0);
        assert_eq!(s1, 0.0);
    }

    #[test]
    fn diffuse_respects_ao() {
        let full = dome_diffuse([0.8, 0.8, 0.8], [1.0, 1.0, 1.0], Some(1.0));
        let none = dome_diffuse([0.8, 0.8, 0.8], [1.0, 1.0, 1.0], Some(0.0));
        assert_eq!(none, [0.0; 3]);
        assert_eq!(full[0], 0.8);
    }

    #[test]
    fn specular_uses_f0_and_env() {
        let l = dome_specular([0.04, 0.04, 0.04], 0.0, 1.0, [2.0, 2.0, 2.0]);
        assert!(l[0] > 0.0 && l[0].is_finite());
    }

    #[test]
    fn environment_shade_diffuse_only_without_env() {
        let mut sh = ShIrradiance::default();
        sh.rgb[0][0] = 0.5;
        let diffuse_color = [0.8, 0.7, 0.6];
        let diffuse = dome_diffuse(diffuse_color, irradiance(&sh, [0.0, 0.0, 1.0]), Some(1.0));
        let composed = environment_shade(
            diffuse_color,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            0.5,
            [0.04, 0.04, 0.04],
            &sh,
            None,
            Some(1.0),
        );
        for i in 0..3 {
            assert!((composed[i] - diffuse[i]).abs() < 1e-6);
        }
    }

    #[test]
    fn environment_shade_adds_specular_when_env_given() {
        let sh = ShIrradiance::default();
        let no_env = environment_shade(
            [0.8; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 0.1, [0.04; 3], &sh, None, None,
        );
        let with_env = environment_shade(
            [0.8; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            0.1,
            [0.04; 3],
            &sh,
            Some([1.5, 1.5, 1.5]),
            None,
        );
        for i in 0..3 {
            assert!(with_env[i] > no_env[i], "镜面环境光应叠加：{i}");
            assert!(with_env[i].is_finite());
        }
    }

    #[test]
    fn environment_shade_ao_zero_darkens_diffuse_but_keeps_spec() {
        let mut sh = ShIrradiance::default();
        sh.rgb[0][0] = 0.5;
        let dark = environment_shade(
            [0.8; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 0.1, [0.04; 3], &sh,
            Some([1.0; 3]), Some(0.0),
        );
        // AO=0 只压漫反射；镜面项不被 AO 乘掉（SSR/IBL 镜面由反射探针单独负责）。
        assert!(dark[0] > 0.0, "镜面项仍应存在：{:?}", dark);
    }
}
