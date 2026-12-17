// USD 符合性待核：未过契约 §21 三闸
//! 是什么：完整路径追踪积分器：NEE + MIS + 多弹射 + RR + firefly + DOF + 7 调试视图。
//! 参数和返回：ShadeV2；TraceParams；CameraV2::ray；trace(scene, camera, x, y, params) -> [f32; 3]。
//! 一般用法：累积器逐像素调用 trace；公式全走 SDK brdf / pbr，本模块只组织一条路径怎么接下去。
//! 用在案例：geom23-3d::render::raytrace::{accum, gpu_v2}；geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d（`ShadeV2::key` 随收编补入）。
//
// 命名：ShadeV2 七视图为扩展（`12` 第三编 §一 四小类之外加 diffuse_color/normal/depth 调试）；
// 公式：路径追踪 / NEE / MIS / RR / firefly → `12` 第三编 §八/§十/§二十六/§26.4/§26.5/§25.3；
// DOF 薄透镜与环境余弦半球采样为扩展；透射界面按 `12` 第三编 §二十五.4 反射 / 折射两支同时追并按 Fresnel 加权。

use geom23_core::math::{rand::Rand, Ray, Vec3};
use geom23_render::Camera;
use geom23_render::pbr::rr_probability;

use crate::render::raytrace::light::LightSample;
use crate::render::raytrace::scene::SceneV2;

/// 调试视图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadeV2 {
    Beauty,
    Direct,
    Indirect,
    Albedo,
    Normal,
    Depth,
    Shadow,
}

impl ShadeV2 {
    pub const ALL: [ShadeV2; 7] = [
        ShadeV2::Beauty,
        ShadeV2::Direct,
        ShadeV2::Indirect,
        ShadeV2::Albedo,
        ShadeV2::Normal,
        ShadeV2::Depth,
        ShadeV2::Shadow,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ShadeV2::Beauty => "Beauty",
            ShadeV2::Direct => "Direct",
            ShadeV2::Indirect => "Indirect",
            ShadeV2::Albedo => "Albedo",
            ShadeV2::Normal => "Normal",
            ShadeV2::Depth => "Depth",
            ShadeV2::Shadow => "Shadow",
        }
    }

    /// 面板小族键（与渲染器 `params()` 的 `family` 字符串一致）。
    pub fn key(self) -> &'static str {
        match self {
            ShadeV2::Beauty => "beauty",
            ShadeV2::Direct => "direct",
            ShadeV2::Indirect => "indirect",
            ShadeV2::Albedo => "diffuse_color",
            ShadeV2::Normal => "normal",
            ShadeV2::Depth => "depth",
            ShadeV2::Shadow => "shadow",
        }
    }
}

/// 完整积分器参数（表格各 P0/P1 项的开关都落这里）。
#[derive(Clone, Debug)]
pub struct TraceParams {
    /// 最大路径深度（首次命中算深度 0）。
    pub max_depth: u32,
    /// 漫反射弹射上限。
    pub diffuse_max: u32,
    /// 镜面弹射上限。
    pub specular_max: u32,
    /// 显式灯采样数（每个着色点多盏取平均）。
    pub light_samples: u32,
    /// 太阳软影 taps（每采样点）。
    pub shadow_taps: u32,
    /// 轮盘赌开始深度。
    pub rr_start: u32,
    /// RR 存活率上下限。
    pub rr_min: f32,
    pub rr_max: f32,
    /// firefly 抑制上限（0 = 关）。
    pub firefly: f32,
    /// 贡献剪枝阈值：**已废**，只作诊断留档。
    ///
    /// 终止判据已改成「三通道全零」——按阈值丢非零小贡献是有偏截断，能量的收尾由轮盘赌（无偏）
    /// 承担。见台账「`clip` 用来丢弃非零小权重，产生偏差」。
    pub clip: f32,
    /// 是否开 MIS（false = 只走灯采样 + 环境兜底）。
    pub mis: bool,
    /// NEE 开关。
    pub nee: bool,
    /// 漫反射 / 镜面支路开关。
    pub diffuse_on: bool,
    pub specular_on: bool,
    /// 双面 / 平滑法线。
    pub two_sided: bool,
    pub smooth_normal: bool,
    /// 调试视图。
    pub shade: ShadeV2,
    /// DOF：光圈半径（世界，0 = 针孔）。
    pub aperture: f32,
    /// DOF：对焦距离（米）。
    pub focus_dist: f32,
    /// 运动模糊：快门时间（0 = 关），本版给接口。
    pub shutter: f32,
    /// 环境光强度兜底（无环境采样时）。
    /// 环境辐照度（RGB）：来自 `DomeLight`（USD 规范 §10.4）。
    pub environment: [f32; 3],
}

impl Default for TraceParams {
    fn default() -> Self {
        Self {
            max_depth: 8,
            diffuse_max: 4,
            specular_max: 8,
            light_samples: 4,
            shadow_taps: 4,
            rr_start: 3,
            rr_min: 0.05,
            rr_max: 0.95,
            firefly: 8.0,
            clip: 0.0,
            mis: true,
            nee: true,
            diffuse_on: true,
            specular_on: true,
            two_sided: true,
            smooth_normal: true,
            shade: ShadeV2::Beauty,
            aperture: 0.0,
            focus_dist: 5.0,
            shutter: 0.0,
            environment: [0.08; 3],
        }
    }
}

/// 相机射线（含 DOF 薄透镜）：针孔时直接 `screen_ray`；开光圈时对焦平面抖动。
#[derive(Clone, Copy)]
pub struct CameraV2<'a> {
    pub camera: &'a Camera,
    pub aperture: f32,
    pub focus_dist: f32,
}

impl<'a> CameraV2<'a> {
    pub fn ray(&self, ndc: geom23_core::math::Vec2, rng: &mut Rand) -> Option<Ray> {
        let inv = self.camera.inverse_view_projection()?;
        self.ray_with_inv(&inv, ndc, rng)
    }

    /// 相机射线，**复用一份逆矩阵**（热路径用）。
    ///
    /// 与 [`Self::ray`] 口径完全一致：针孔时按 `inv` 反投影，开光圈时再叠薄透镜抖动。
    /// 为什么要有这一条：相机射线是**每像素每样本一条**，而 `screen_ray` 每次都要
    /// 求一次 4×4 逆矩阵——追一帧几十万条射线时，逐像素求逆比追射线本身还贵。
    pub fn ray_with_inv(
        &self,
        inv: &geom23_core::math::Mat4,
        ndc: geom23_core::math::Vec2,
        rng: &mut Rand,
    ) -> Option<Ray> {
        let base = self.camera.screen_ray_with_inv(inv, ndc)?;
        if self.aperture <= 0.0 {
            return Some(base);
        }
        let (t, b) = geom23_render::pbr::orthonormal_basis(base.direction);
        let p = geom23_render::pbr::disk_point([rng.unit(), rng.unit()]);
        let lens = t * (p[0] * self.aperture) + b * (p[1] * self.aperture);
        let focus = base.at(self.focus_dist);
        let dir = (focus - (base.origin + lens)).normalized_or_zero();
        Some(Ray::new(base.origin + lens, dir))
    }
}

/// 一条路径的结果 + 诊断。
#[derive(Clone, Copy, Debug, Default)]
pub struct PathResult {
    pub rgb: [f32; 3],
    /// 是否命中过几何。
    pub hit: bool,
    /// 首次命中距离（Depth 视图 / 统计）。
    pub depth: f32,
    /// 首次命中的法线（Normal 视图）。
    pub normal: Vec3,
    /// 首次命中的基色（Albedo 视图）。
    pub diffuse_color: [f32; 3],
    /// 直接 / 间接分量（调试视图）。
    pub direct: [f32; 3],
    pub indirect: [f32; 3],
    /// 这条路径一共追了几条射线（统计口径）。
    pub rays: u64,
}

/// 完整路径追踪：追一条相机路径（`12` 第三编 §二十六）。
///
/// 透射界面（`12` 第三编 §25.4）：不是第三种 BRDF 通道，而是「本侧没有漫反射 + 反射/折射两支」。
/// 本实现按规范**两支都追、按菲涅耳 F 加权**：
/// `L_o = F·L_reflect + (1−F)·T·diffuse_color·L_refract`（全内反射只有反射支），
/// 不做概率抽签——抽签会把反射与折射拆到不同像素上变成噪点。
pub fn trace(scene: &SceneV2, ray: Ray, params: &TraceParams, rng: &mut Rand) -> PathResult {
    let mut out = PathResult::default();
    // 调试视图 Albedo / Normal / Depth 只读首次命中，不进弹射。
    if matches!(
        params.shade,
        ShadeV2::Albedo | ShadeV2::Normal | ShadeV2::Depth
    ) {
        if let Some(h) = scene.hit(&ray, 1.0e-4, 1.0e4) {
            out.hit = true;
            out.depth = h.t;
            out.normal = h.n;
            let mat = scene.material(h.prim);
            let m = mat.params(h.uv);
            out.diffuse_color = m.diffuse_color;
            let n = if params.smooth_normal {
                mat.perturb_normal(h.sn, h.tangent, h.bitangent, h.uv)
            } else {
                h.n
            };
            let n = if n.dot(h.n) < 0.0 { -n } else { n };
            let n = if !h.front && params.two_sided { -n } else { n };
            out.rgb = match params.shade {
                ShadeV2::Albedo => m.diffuse_color,
                ShadeV2::Normal => [(n.x + 1.0) * 0.5, (n.y + 1.0) * 0.5, (n.z + 1.0) * 0.5],
                _ => {
                    let d = (h.t / 20.0).clamp(0.0, 1.0);
                    [d, d, d]
                }
            };
        }
        return out;
    }
    let rgb = trace_path(scene, ray, params, rng, 0, 0, 0, [1.0; 3], &mut out);
    out.rgb = match params.shade {
        ShadeV2::Direct => out.direct,
        ShadeV2::Indirect => out.indirect,
        ShadeV2::Shadow => {
            let lum = 0.2126 * out.direct[0] + 0.7152 * out.direct[1] + 0.0722 * out.direct[2];
            [lum, lum, lum]
        }
        _ => rgb,
    };
    out
}

/// 次级射线起点偏移（自写：与求交 `t_min` 同量级，避免自相交；`12` 第三编 §九 条文 8）。
const RAY_EPS: f32 = 1.0e-4;

/// 递归路径追踪：返回沿 `cur` 入射的辐射（已乘路径权重 `throughput`）。
///
/// `depth`：当前着色顶点深度（相机首次命中 = 0）；`n_diffuse/n_specular`：该子路径
/// 已用的漫反射/镜面弹射数（`12` 第三编 §九 条文 1：按材质分上限）。
/// 不透明表面仍是「循环推进」；只有透射界面的反射支递归一次（§25.4 两支加权）。
#[allow(clippy::too_many_arguments)]
fn trace_path(
    scene: &SceneV2,
    mut cur: Ray,
    params: &TraceParams,
    rng: &mut Rand,
    mut depth: u32,
    mut n_diffuse: u32,
    mut n_specular: u32,
    mut throughput: [f32; 3],
    out: &mut PathResult,
) -> [f32; 3] {
    let mut radiance = [0.0f32; 3];
    loop {
        out.rays += 1;
        let Some(h) = scene.hit(&cur, 1.0e-4, 1.0e4) else {
            let env = scene.env.sample(cur.direction);
            radiance = add(radiance, mul(env, throughput));
            break;
        };
        if depth == 0 {
            out.hit = true;
            out.depth = h.t;
            out.normal = h.n;
        }
        let mat = scene.material(h.prim);
        let m = mat.params(h.uv);
        if depth == 0 {
            out.diffuse_color = m.diffuse_color;
        }
        // 法线扰动（表格 P1「纹理 / 法线」）：可插拔材质在这里改写法线。
        let n = if params.smooth_normal {
            mat.perturb_normal(h.sn, h.tangent, h.bitangent, h.uv)
        } else {
            h.n
        };
        let n = if n.dot(h.n) < 0.0 { -n } else { n };
        let n = if !h.front && params.two_sided { -n } else { n };
        let v = -cur.direction;

        // 自发光：面积光贴片直接加。
        let emission = mat.emission(h.uv);
        if emission[0] > 0.0 || emission[1] > 0.0 || emission[2] > 0.0 {
            radiance = add(radiance, mul(emission, throughput));
            break;
        }

        // ── 透射界面（`12` 第三编 §25.4）：本侧无漫反射、无 NEE；反射/折射两支按 F 加权同时追 ──
        if mat.refractive(h.uv) {
            if depth >= params.max_depth {
                break;
            }
            n_specular += 1;
            if !params.specular_on || n_specular > params.specular_max {
                break;
            }
            // 法线朝向来光一侧；进入/离开由外向几何法线与射线方向判定（§25.4）。
            let n_face = if n.dot(cur.direction) > 0.0 { -n } else { n };
            let entering = h.n.dot(cur.direction) < 0.0;
            let diel = crate::render::raytrace::material::dielectric(
                &m,
                n_face,
                cur.direction,
                entering,
            );
            let f = diel.fresnel;
            let next_depth = depth + 1;

            // 反射支：权重 × F
            let wr = scale3(throughput, f);
            if depth == 0 {
                out.indirect = add(out.indirect, wr);
            }
            if let Some(w) = rr_weight(wr, next_depth, params, rng) {
                let child = trace_path(
                    scene,
                    Ray::new(h.p + n_face * RAY_EPS, diel.reflected),
                    params,
                    rng,
                    next_depth,
                    n_diffuse,
                    n_specular,
                    w,
                    out,
                );
                radiance = add(radiance, child);
            }
            // 折射支：权重 × (1−F) × (T·diffuse_color)；全内反射时不存在（只剩反射支）。
            let Some(refr_dir) = diel.refracted else {
                break;
            };
            let omf = 1.0 - f;
            let wt = [
                throughput[0] * omf * diel.tint[0],
                throughput[1] * omf * diel.tint[1],
                throughput[2] * omf * diel.tint[2],
            ];
            if depth == 0 {
                out.indirect = add(out.indirect, wt);
            }
            let Some(w) = rr_weight(wt, next_depth, params, rng) else {
                break;
            };
            // 折射支在当前栈帧里继续走（少一层递归）。
            throughput = w;
            depth = next_depth;
            cur = Ray::new(h.p - n_face * RAY_EPS, refr_dir);
            continue;
        }

        // ── 直接光：NEE + MIS ────────────────────────────────────────────
        if params.nee && !scene.lamps.is_empty() {
            let n_lamps = scene.lamps.len() as f32;
            for _ in 0..params.light_samples.max(1) {
                // 均匀选一盏灯。
                let pick = (rng.unit() * scene.lamps.len() as f32) as usize;
                let lamp = &scene.lamps[pick.min(scene.lamps.len() - 1)];
                let ls: Option<LightSample> = lamp.sample(h.p, [rng.unit(), rng.unit()], rng);
                let Some(ls) = ls else { continue };
                let nl = ls.dir.dot(n);
                if nl <= 0.0 {
                    continue;
                }
                out.rays += params.shadow_taps.max(1) as u64;
                let vis = shadow(scene, h.p, ls, params, rng);
                if vis <= 0.0 {
                    continue;
                }
                // USD §10：灯带 `inputs:diffuse` / `inputs:specular`，NEE 的 BRDF 值按灯的两权重
                // 分别压漫反射瓣与镜面瓣（与光栅/光追 GPU 同一对权重，SDK `Light::diffuse()/specular()`）。
                let f = mat.eval_scaled(
                    n,
                    v,
                    ls.dir,
                    h.uv,
                    lamp.diffuse(),
                    lamp.specular(),
                );
                // 均匀选一盏灯：选灯概率 1/n_lamps 折进立体角密度（原来误乘 n_lamps，多灯偏差 n²）。
                let light_pdf = (ls.pdf / n_lamps).max(1.0e-9);
                // MIS 三路同一分母：灯侧也把「环境 + BSDF」算进分母（以前只除灯 pdf）。
                let pdfs = strategy_pdfs(scene, mat, h.p, n, v, h.uv, ls.dir, params);
                let w = if params.mis && !ls.delta {
                    // 灯策略对这一方向的密度是「选中这盏灯」的条件密度 `ls.pdf/n`。
                    pdfs.share(light_pdf)
                } else {
                    1.0
                };
                // Lo = f·Le·cos/pdf_light · w · V（灯的采样数平均）。
                let k = w * vis * nl / (light_pdf * params.light_samples.max(1) as f32);
                let add_direct = [
                    f[0] * ls.radiance[0] * k,
                    f[1] * ls.radiance[1] * k,
                    f[2] * ls.radiance[2] * k,
                ];
                radiance = add(radiance, mul(add_direct, throughput));
                if depth == 0 {
                    out.direct = add(out.direct, mul(add_direct, throughput));
                }
            }
        }

        // 环境光（NEE 式：按余弦半球采样，MIS 权）——表格 P1「HDRI 重要性采样」。
        if params.nee && scene.env.strength > 0.0 {
            let (dir, env_pdf) = scene.env.sample_dir(n, [rng.unit(), rng.unit()]);
            let nl = dir.dot(n);
            if nl > 0.0 {
                let vis = if scene.occluded(&Ray::new(h.p + n * 1e-4, dir), 1.0e4) {
                    0.0
                } else {
                    1.0
                };
                out.rays += 1;
                if vis > 0.0 {
                    let le = scene.env.sample(dir);
                    // 环境光（Dome/环境闭包）的 `inputs:diffuse` / `inputs:specular`：
                    // 环境项分两瓣加权——漫反射瓣乘 `env_diff_w`、镜面瓣乘 `env_spec_w`
                    // （SDK `Dome::diffuse_irradiance/specular_irradiance` 同口径，默认各 1.0）。
                    let f = mat.eval_scaled(n, v, dir, h.uv, scene.env_diff_w, scene.env_spec_w);
                    // MIS 三路同一分母：环境侧也把「灯 + BSDF」算进分母（以前只除环境 pdf）。
                    let pdfs = strategy_pdfs(scene, mat, h.p, n, v, h.uv, dir, params);
                    let w = if params.mis { pdfs.share(env_pdf) } else { 1.0 };
                    let k = (w * nl / env_pdf.max(1e-4)).min(1.0e3);
                    let add_env = [
                        f[0] * le[0] * k,
                        f[1] * le[1] * k,
                        f[2] * le[2] * k,
                    ];
                    radiance = add(radiance, mul(add_env, throughput));
                    if depth == 0 {
                        out.direct = add(out.direct, mul(add_env, throughput));
                    }
                }
            }
        }

        // 调试视图 Direct / Shadow 只统计首顶点，不弹射。
        if depth == 0 && matches!(params.shade, ShadeV2::Direct | ShadeV2::Shadow) {
            break;
        }

        // ── 弹射：BSDF 采样续径 ─────────────────────────────────────────
        depth += 1;
        if depth > params.max_depth {
            break;
        }
        // USD §10：灯带 `inputs:diffuse` / `inputs:specular`——BSDF 采样续径的两瓣权重取
        // 「灯表里全部灯的平均权重」（与均匀选灯的 NEE 同分布；后续命中灯时按该灯自己的权重）。
        let (diff_avg, spec_avg) = lamp_weight_averages(scene);
        let Some(bsdf) = mat.sample_weighted(n, v, h.uv, [rng.unit(), rng.unit()], diff_avg, spec_avg)
        else {
            break;
        };
        // 弹射上限分别判（修 V1 的 AND 连接 bug；`12` 第三编 §九 条文 1）。
        if bsdf.lobe == 0 {
            n_diffuse += 1;
            if !params.diffuse_on || n_diffuse > params.diffuse_max {
                break;
            }
        } else {
            n_specular += 1;
            if !params.specular_on || n_specular > params.specular_max {
                break;
            }
        }
        if bsdf.dir.dot(n) <= 0.0 {
            break;
        }
        let cos = bsdf.dir.dot(n);

        // MIS 权：BSDF 采样也要除自身 pdf 之和（三路同一分母；对 delta / 无 NEE 走 1）。
        let bsdf_w = if params.mis && params.nee && !bsdf.delta {
            let pdfs = strategy_pdfs(scene, mat, h.p, n, v, h.uv, bsdf.dir, params);
            if pdfs.total() > 0.0 {
                pdfs.share(bsdf.pdf.max(1e-6))
            } else {
                1.0
            }
        } else {
            1.0
        };

        let mut contrib = [
            bsdf.f[0] * cos * bsdf_w / bsdf.pdf.max(1e-6),
            bsdf.f[1] * cos * bsdf_w / bsdf.pdf.max(1e-6),
            bsdf.f[2] * cos * bsdf_w / bsdf.pdf.max(1e-6),
        ];
        // firefly 抑制（表格 P1）：只裁高亮尖峰，不裁正常贡献。
        if params.firefly > 0.0 {
            for c in contrib.iter_mut() {
                if *c > params.firefly {
                    *c = params.firefly;
                }
            }
        }
        // 贡献剪枝**只判零贡献**：三通道全零或非有限才结束这条路径。
        //
        // 以前这里按 `clip` 阈值 `break`，把非零的小贡献整段丢掉——那是有偏截断（台账
        // 「`clip` 用来丢弃非零小权重，产生偏差」）。能量的收尾交给下面的轮盘赌（无偏），
        // `clip` 字段保留作诊断阈值，不再参与终止判断。
        if !(contrib[0] > 0.0 || contrib[1] > 0.0 || contrib[2] > 0.0) {
            break;
        }
        // Indirect 调试视图：首弹射的 BSDF 权重（原口径）；玻璃在支路处已累加。
        if depth == 1 {
            out.indirect = add(out.indirect, mul(throughput, contrib));
        }
        throughput = mul(throughput, contrib);
        if depth == 1 {
            out.indirect = mul(contrib, [1.0; 3]);
        }

        // 轮盘赌（表格 P1）：直接光已收，后面按存活率续。
        if params.rr_start > 0 && depth >= params.rr_start {
            let lum = 0.2126 * throughput[0] + 0.7152 * throughput[1] + 0.0722 * throughput[2];
            let q = rr_probability(lum, params.rr_min, params.rr_max)
                .clamp(params.rr_min, params.rr_max);
            if rng.unit() > q {
                break;
            }
            throughput = throughput.map(|c| c / q);
        }
        cur = Ray::new(h.p + n * RAY_EPS, bsdf.dir);
    }
    radiance
}

/// 一条方向的**三路混合密度**（`渲染基本公式.md` §16 / MIS）：灯策略、环境策略、BSDF 策略
/// 各自给出该方向的概率密度，三者之和就是 MIS 的分母。
///
/// 为什么要有这一处：MIS 权是 `w_i = p_i / (p_lamp + p_env + p_bsdf)`，三路必须是**同一个分母**。
/// 以前灯侧只除灯 pdf、环境侧只除环境 pdf，三路权重之和 > 1，两档一起偏亮（台账「三路 MIS
/// 权重之和不为 1」）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrategyPdfs {
    /// 灯策略：均匀选一盏灯的边际密度 `(1/N)·Σ_i pdf_i`（`delta` 灯的 `pdf` 为 0，自然不计）。
    pub lamp: f32,
    /// 环境策略：余弦半球采样的密度 `cos/π`（环境关时 0）。
    pub env: f32,
    /// BSDF 策略：材质自己的方向密度 `mat.pdf`。
    pub bsdf: f32,
}

impl StrategyPdfs {
    /// 三路密度之和（MIS 分母）。
    pub fn total(self) -> f32 {
        self.lamp + self.env + self.bsdf
    }

    /// 第 `p_i` 路的 MIS 权 `p_i / (p_lamp + p_env + p_bsdf)`。
    ///
    /// 分母为零（三路都没有这方向的密度）时给 0：那说明这条样本本来就不该被任何策略采到，
    /// 权重 0 比 `NaN` 诚实。
    pub fn share(self, p_i: f32) -> f32 {
        let total = self.total();
        if total > 0.0 {
            (p_i.max(0.0) / total).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// 求方向 `dir` 的三路混合密度（灯 / 环境 / BSDF），MIS 三处共用这一份。
///
/// 参数：`mat` 是该着色点的材质（BSDF pdf 从它取），`p` 是着色点（灯 pdf 要从它看过去）。
/// 三路都是「同一条方向」的密度——这点是三路权重和为 1 的前提，别在外面各算一套。
#[allow(clippy::too_many_arguments)]
fn strategy_pdfs(
    scene: &SceneV2,
    mat: &dyn crate::render::raytrace::material::Material,
    p: Vec3,
    n: Vec3,
    v: Vec3,
    uv: [f32; 2],
    dir: Vec3,
    params: &TraceParams,
) -> StrategyPdfs {
    let lamp = if params.nee && !scene.lamps.is_empty() {
        scene
            .lamps
            .iter()
            .map(|l| l.pdf(p, dir))
            .sum::<f32>()
            / scene.lamps.len() as f32
    } else {
        0.0
    };
    let env = if params.nee && scene.env.strength > 0.0 && n.dot(dir) > 0.0 {
        geom23_render::pbr::cosine_pdf(n.dot(dir))
    } else {
        0.0
    };
    StrategyPdfs {
        lamp,
        env,
        bsdf: mat.pdf(n, v, dir, uv).max(0.0),
    }
}

/// 灯表里全部灯的平均 `(inputs:diffuse, inputs:specular)` 权重；空表给 (1, 1)。
///
/// 用在 BSDF 采样的两瓣权重：灯是均匀抽取的，后续命中灯时的期望权重就是平均值。
fn lamp_weight_averages(scene: &SceneV2) -> (f32, f32) {
    let mut d = 0.0f32;
    let mut s = 0.0f32;
    let mut n = 0u32;
    for lamp in &scene.lamps {
        if let Some(l) = lamp.as_lamp() {
            d += l.diffuse();
            s += l.specular();
            n += 1;
        }
    }
    if n == 0 {
        (1.0, 1.0)
    } else {
        (d / n as f32, s / n as f32)
    }
}

/// RR 权重（`12` 第三编 §十/§26.5）：存活按 `1/q` 补偿能量，终止返回 `None`。
fn rr_weight(
    w: [f32; 3],
    depth: u32,
    params: &TraceParams,
    rng: &mut Rand,
) -> Option<[f32; 3]> {
    if params.rr_start > 0 && depth >= params.rr_start {
        let lum = 0.2126 * w[0] + 0.7152 * w[1] + 0.0722 * w[2];
        let q = rr_probability(lum, params.rr_min, params.rr_max)
            .clamp(params.rr_min, params.rr_max);
        if rng.unit() > q {
            return None;
        }
        let inv = 1.0 / q.max(1.0e-4);
        return Some([w[0] * inv, w[1] * inv, w[2] * inv]);
    }
    Some(w)
}

#[inline]
fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// 阴影：多 taps 抖动软影（表格 P1「面积光软影」）。太阳半径由灯的 `sample` 抖动给出。
fn shadow(
    scene: &SceneV2,
    p: Vec3,
    ls: LightSample,
    params: &TraceParams,
    rng: &mut Rand,
) -> f32 {
    let taps = params.shadow_taps.max(1);
    let mut vis = 0.0;
    for _ in 0..taps {
        let dir = if ls.delta {
            ls.dir
        } else {
            // 轻微抖动方向模拟有限面积光源的软影；灯本身已在 sample 里抖过一次。
            let (t, b) = geom23_render::pbr::orthonormal_basis(ls.dir);
            let j = [
                (rng.unit() - 0.5) * 0.01,
                (rng.unit() - 0.5) * 0.01,
            ];
            (ls.dir + t * j[0] + b * j[1]).normalized_or_zero()
        };
        let t_max = if ls.dist.is_finite() { ls.dist - 1e-3 } else { 1.0e4 };
        if t_max > 0.0 && !scene.occluded(&Ray::new(p + dir * 1e-4, dir), t_max) {
            vis += 1.0;
        }
    }
    vis / taps as f32
}

#[inline]
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn mul(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shade_views_have_labels() {
        for s in ShadeV2::ALL {
            assert!(!s.label().is_empty());
        }
    }

    #[test]
    fn params_defaults_are_complete() {
        let p = TraceParams::default();
        assert!(p.max_depth >= 4);
        assert!(p.mis && p.nee);
        assert!(p.rr_start > 0);
        assert_eq!(p.shade, ShadeV2::Beauty);
    }

    /// 依据：台账「三路 MIS 权重之和不为 1」——三路必须同一分母 `p_lamp + p_env + p_bsdf`，
    /// 任取一点、任一方向，灯 / 环境 / BSDF 三路权重之和恒为 1（±1e-5）。
    #[test]
    fn mis_weights_sum_to_one() {
        use crate::render::raytrace::geometry::Sphere;
        use crate::render::raytrace::light::{Environment, Lamp};
        use crate::render::raytrace::material::{Material, Surface};
        use crate::render::raytrace::scene::{Primitive, SceneV2};
        use std::sync::Arc;

        // 一灯（矩形面光，非 delta）+ 天光：灯 / 环境 / BSDF 三路密度在同一方向上都能非零。
        let mat = Arc::new(Surface::new(geom23_render::pbr::Material::new([0.4; 3], 0.0, 0.5)))
            as Arc<dyn Material>;
        let rect = geom23_render::light::Rect::new(
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::new(0.0, 0.0, -1.0),
            2.0,
            2.0,
            geom23_core::math::Color::WHITE,
            5.0,
        );
        let scene = SceneV2::new(
            vec![Primitive {
                geom: Box::new(Sphere::new(Vec3::ZERO, 1.0)),
                material: 0,
                visible: true,
            }],
            vec![mat],
            vec![Arc::new(Lamp::new(geom23_render::light::Light::Rect(rect)))],
            Environment {
                radiance: Box::new(|_| [0.5; 3]),
                strength: 1.0,
                importance: true,
            },
            0.0,
            0,
            false,
        );
        let h = scene
            .hit(&Ray::new(Vec3::new(0.0, 0.0, 3.0), -Vec3::Z), 1.0e-4, 1.0e4)
            .expect("射线要打到球");
        let n = h.n;
        let v = Vec3::Z;
        let params = TraceParams::default();

        // 朝灯、也朝环境（上半球）的一条方向：三路都非零。
        let dir = Vec3::new(0.1, 0.15, 0.98).normalized_or_zero();
        let p = strategy_pdfs(&scene, scene.material(h.prim), h.p, n, v, h.uv, dir, &params);
        assert!(p.lamp > 0.0 && p.env > 0.0 && p.bsdf > 0.0, "三路密度都要非零：{p:?}");
        let (w_lamp, w_env, w_bsdf) = (p.share(p.lamp), p.share(p.env), p.share(p.bsdf));
        assert!(
            ((w_lamp + w_env + w_bsdf) - 1.0).abs() < 1.0e-5,
            "三路权重之和应 = 1，实得 {}（{p:?}）",
            w_lamp + w_env + w_bsdf
        );
        for w in [w_lamp, w_env, w_bsdf] {
            assert!((0.0..=1.0).contains(&w), "权重越界：{w}");
        }
        // 旧口径灯侧只除灯 pdf + BSDF pdf（漏了环境一路）会更大——这一路必须被压下来。
        let two_way = p.lamp / (p.lamp + p.bsdf);
        assert!(
            w_lamp < two_way,
            "三路分母下的灯权 {w_lamp} 应小于两路的 {two_way}"
        );

        // 关 NEE：灯、环境两路密度都归零，只剩 BSDF 一路，权重仍是 1。
        let mut off = TraceParams::default();
        off.nee = false;
        let p = strategy_pdfs(&scene, scene.material(h.prim), h.p, n, v, h.uv, dir, &off);
        assert_eq!((p.lamp, p.env), (0.0, 0.0));
        assert!((p.share(p.bsdf) - 1.0).abs() < 1.0e-5, "{p:?}");

        // 三路全零不产生 NaN（权重 0）。
        let zero = StrategyPdfs::default();
        assert_eq!(zero.share(zero.lamp), 0.0);
        assert!(zero.share(0.0).is_finite());
    }

    #[test]
    fn trace_hits_textured_sphere_with_sun_and_sky() {
        use crate::render::raytrace::geometry::Sphere;
        use crate::render::raytrace::light::Lamp;
        use crate::render::raytrace::material::{Material, TexturedMaterial};
        use crate::render::raytrace::scene::{Primitive, SceneV2};
        use std::sync::Arc;

        let tex = Arc::new(geom23_render::material::texture::MaterialKind::Wood.textures());
        let ground = Arc::new(crate::render::raytrace::material::Surface::new(
            geom23_render::pbr::Material::new([0.3; 3], 0.0, 0.6),
        )) as Arc<dyn Material>;
        let sphere = Arc::new(TexturedMaterial::new(tex)) as Arc<dyn Material>;
        let sun = geom23_render::light::Light::Distant(geom23_render::light::Distant {
            dir: Vec3::Z,
            color: geom23_core::math::Color::WHITE,
            intensity: 2.0,
            ..geom23_render::light::Distant::default()
        });
        let scene = SceneV2::new(
            vec![Primitive {
                geom: Box::new(Sphere::new(Vec3::ZERO, 1.0)),
                material: 1,
                visible: true,
            }],
            vec![ground, sphere],
            vec![Arc::new(Lamp::new(sun))],
            crate::render::raytrace::light::Environment {
                radiance: Box::new(|_| [0.2, 0.2, 0.25]),
                strength: 1.0,
                importance: false,
            },
            0.0,
            0,
            false,
        );
        let ray = Ray::new(Vec3::new(0.0, 0.0, 3.0), -Vec3::Z);
        let mut rng = Rand::new(7);
        let p = TraceParams::default();
        let mut total = [0.0f32; 3];
        for _ in 0..8 {
            let r = trace(&scene, ray, &p, &mut rng);
            assert!(r.hit, "射线要打到球");
            for c in 0..3 {
                assert!(r.rgb[c].is_finite() && r.rgb[c] >= 0.0, "辐射必须有限非负：{:?}", r.rgb);
                total[c] += r.rgb[c];
            }
        }
        // 有太阳 + 天空，正面平均能量必须 > 0（贴图材质真的参与了着色，不是全黑）。
        assert!(total.iter().any(|v| *v > 0.01), "路径追踪没有能量：{total:?}");
    }
    /// 依据：`12` 第三编 §25.4——玻璃球不是漫反射球：正对球心看过去，应透出背后的环境
    /// `(1−F)²·tint²`，反射只占 `F`（前半球）；钻石 ior=2.42 的 F 更高，透射更暗、反射更亮。
    #[test]
    fn glass_sphere_transmits_back_environment_weighted_by_fresnel() {
        use crate::render::raytrace::geometry::Sphere;
        use crate::render::raytrace::light::Environment;
        use crate::render::raytrace::material::{Material, Surface};
        use crate::render::raytrace::scene::{Primitive, SceneV2};
        use std::sync::Arc;

        let run = |ior: f32| -> [f32; 3] {
            let mut m = geom23_render::pbr::Material::new([1.0, 1.0, 1.0], 0.0, 0.02);
            m.ior = ior;
            m.refraction = 1.0;
            let glass = Arc::new(Surface::new(m)) as Arc<dyn Material>;
            let scene = SceneV2::new(
                vec![Primitive {
                    geom: Box::new(Sphere::new(Vec3::ZERO, 1.0)),
                    material: 0,
                    visible: true,
                }],
                vec![glass],
                vec![],
                Environment {
                    // 前半球（+Z，相机/反射侧）纯蓝；后半球（−Z，透射侧）纯绿。
                    radiance: Box::new(|d: Vec3| {
                        if d.z > 0.0 {
                            [0.0, 0.0, 1.0]
                        } else {
                            [0.0, 1.0, 0.0]
                        }
                    }),
                    strength: 1.0,
                    importance: false,
                },
                0.0,
                0,
                false,
            );
            let ray = Ray::new(Vec3::new(0.0, 0.0, 3.0), -Vec3::Z);
            let mut rng = Rand::new(11);
            trace(&scene, ray, &TraceParams::default(), &mut rng).rgb
        };

        let g = run(1.5);
        let f0 = ((1.5_f32 - 1.0) / (1.5 + 1.0)).powi(2);
        let want_green = (1.0 - f0) * (1.0 - f0);
        assert!(
            (g[1] - want_green).abs() < 0.06,
            "玻璃透射绿应为 (1-F)^2≈{want_green:.3}，实得 {g:?}"
        );
        assert!(g[2] > 0.02 && g[2] < 0.12, "反射蓝只应占 F≈{f0:.3}：{:?}", g);
        assert!(g[0] < 0.02, "不该出现红色（不是漫反射球）：{:?}", g);

        let d = run(2.42);
        let f0d = ((2.42_f32 - 1.0) / (2.42 + 1.0)).powi(2);
        let want_green_d = (1.0 - f0d) * (1.0 - f0d);
        assert!(
            (d[1] - want_green_d).abs() < 0.08,
            "钻石透射绿应为 (1-F)^2≈{want_green_d:.3}，实得 {d:?}"
        );
        assert!(d[2] > 0.14, "钻石反射率更高（F0≈{f0d:.3}）：{:?}", d);
        assert!(d[1] < g[1], "钻石透射比玻璃暗：glass={:?} diamond={:?}", g, d);
    }
}