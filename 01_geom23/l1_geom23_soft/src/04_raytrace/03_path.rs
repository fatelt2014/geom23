// 代码风格鸿蒙化：模块注释、命名和错误口径按鸿蒙 Rust 工程约定维护。
//! 路径追踪内核：场景求交、材质 BSDF、多次弹射、俄罗斯轮盘、整帧渲染（`软光栅.md` §6）。
//!
//! # 能力口径（与 `geom23_render` 的材质七通道同源同义）
//!
//! - **求交**：三角形 Möller–Trumbore（`geom23_math::bbox::ray_triangle`），最近命中即返回；
//!   由数学库 `geom23_math::bvh::Bvh`（迁自 V2 `l0_geom23_core::bvh`）做零分配遍历：
//!   `nearest` 传精确求交闭包做近端剪枝，同 `t` 平局恒取最小下标；`any` 命中即早退用于遮挡；
//! - **材质**：[`SurfaceMaterial`] 覆盖 baseColor / metallic / roughness / normal / occlusion /
//!   emissive / clearcoat / clearcoatRoughness / opacity / opacityThreshold 十项，
//!   direct 光按 Cook-Torrance（GGX + Smith + Schlick），indirect 按「漫反射瓣 + 镜面瓣」两瓣权重拆分；
//! - **多次弹射**：最多 `max_depth` 次；漫反射/镜面各有独立上限与开关（`diffuse_max/specular_max`、
//!   `diffuse_on/specular_on`）；从 `russian_roulette_start` 次起做俄罗斯轮盘终止
//!   （存活率取亮度并夹在 `rr_min..=rr_max`，被裁则整条路径归零，估计量无偏）；
//! - **直接光**：方向光（主光 [`Lighting::direction`] + [`Lighting::extra_lights`] 里的附加
//!   平行光）做显式光源采样（`nee` 开关、每灯 `light_samples` 次、阴影 `shadow_taps` 抖动 taps）
//!   + 常量环境；BSDF 续径支持 `firefly` 尖峰抑制与三路 MIS 权（`mis` 开关）、`clip` 仅留档；
//! - **相机**：契约 §2.1 的针孔口径（看 −Z、+Y 上、+X 右、水平视场角、角度制）+ 薄透镜景深
//!   （`aperture` / `focus_dist`，迁自 V2 `CameraV2::rayWithInv`）；`shutter` 按 V2 同语义贯穿全链保留接口；
//! - **alpha**：`opacity < opacityThreshold` 视为穿透，射线沿原方向继续（计一次弹射）；
//!   `0 < opacity < 1` 且过得了 alpha 测试的，按**随机透明**（随机穿透概率 `1 − opacity`，
//!   样本平均的期望与 alpha 混合一致，不透明材质不消耗随机数）。
//!
//! # 两个刻意的口径（写清楚，不假装）
//!
//! 1. **光色不除 π，而是把光源辐照度取作 π**：`Lighting::color` 定义为「面法线正对光源、
//!    反照率 1 时的完全照亮强度」，于是漫反射项是 `base × (1 − metallic) × NdotL × color`，
//!    镜面项是 `π × f_spec × NdotL × color`（`f_spec` = `D·G·F / (4·NdotV·NdotL)`）。
//!    这样单灯白色即可把白墙照到 1.0，CPU 基线才有可读的验收锚点。
//! 2. **间接光按 `f·cosθ / (p·pdf)` 出权重**（协作看板 `## geom23_soft · 镜面瓣解析权重` 裁定）：
//!    镜面瓣按 GGX 半向量抽样，`pdf_ω = D(NdotH)·NdotH / (4·VdotH)`（含半向量 PDF 到方向 PDF
//!    的 Jacobian），几何项用精确 Smith（`G1 = 2·NdotX / (NdotX + √(a² + (1−a²)·NdotX²))`
//!    相乘），金属的 `F0` 直接取基础色、**不再额外乘 tint**；漫反射瓣按余弦抽样，
//!    `f = base·(1−metallic)/π`、`pdf = NdotL/π`，权重正好是 `base·(1−metallic)`。
//!    三瓣（清漆 / 基底镜面 / 基底漫反射）先按固定概率选一瓣，权重再除该瓣概率，
//!    所以估计量对求和后的积分仍无偏；清漆反射掉的能量按 `1 − clearcoat·F` 从基底层扣掉。
//!
//! 微面反射落到宏观面以下的抽样贡献为 0（该方向的 BRDF 值为 0），直接终止路径——这是
//! 该瓣自身的零贡献，不是丢能量。
//!
//! # 已知缺口
//!
//! 无求交侧缺口。BVH 已按 V2 规范契约移植到共享数学内核 `geom23_math::bvh`（SAH / Median /
//! LBVH 构建 + 零分配 `nearest` / `any` / `overlap` + `refit` + `TriSoup` / `Maintainer` /
//! `Tlas`），本模块不复制 BVH；精确交点 / 重心 / 法线仍在本模块算。

use geom23_contracts::base::{BBox3D, Color4, Extent2D, Point3D, Ray3D, Vector3};
use geom23_contracts::material::{PreviewSurfaceInputs, TextureBinding, TextureSampler};
use geom23_contracts::mesh::TriangleAttributes;
use geom23_math::bbox::{from_points, ray_triangle};
use geom23_math::bvh::{Bvh, Opts};
use geom23_math::mat::{cross, dot, length, normalize};

use crate::color::ColorTarget;
use crate::error::SoftError;
use crate::lights::AreaLight;
use crate::parallel::map_bands;
use crate::params::PathParams;
use crate::sampling::SampleStream;
use crate::Result;

/// 圆周率（`core::f64::consts::PI` 的短别名，算式里出现十余次）。
const PI: f64 = core::f64::consts::PI;

/// 软影方向抖动幅度（面积光近似；与 V2 `SHADOW_DIR_JITTER = 0.01` 同值）。
const SHADOW_DIR_JITTER: f64 = 0.01;
/// 阴影射线到灯距离的回退余量（与 V2 `SHADOW_TMAX_MARGIN = 1e-3` 同值）。
const SHADOW_TMAX_MARGIN: f64 = 1.0e-3;

/// 表面材质：与 `geom23_render::material` 的 `PreviewSurface` 同一组通道。
///
/// 各通道含义照 USD `UsdPreviewSurface`：`base_color` 是反照率（线性、非预乘），
/// `metallic`/`roughness` 在 0..=1，`occlusion` 是环境光可见度（1 = 完全可见，默认），
/// `opacity` 与 `opacity_threshold` 决定 alpha 测试穿透。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMaterial {
    /// 基础色（线性、非预乘；alpha 通道不参与，透明度一律走 `opacity`）。
    pub base_color: Color4,
    /// 金属度，0 = 介质、1 = 纯金属。
    pub metallic: f32,
    /// 粗糙度（感知粗糙度，内部取平方当 GGX 的 `alpha`）。
    pub roughness: f32,
    /// 着色法线覆盖；`None` 用几何法线。
    pub normal: Option<Vector3>,
    /// 环境光可见度，1 = 完全可见。
    pub occlusion: f32,
    /// 自发光（线性、非预乘）。
    pub emissive: Color4,
    /// 清漆层强度，0 = 无清漆。
    pub clearcoat: f32,
    /// 清漆层粗糙度。
    pub clearcoat_roughness: f32,
    /// 不透明度，1 = 完全不透明。
    pub opacity: f32,
    /// alpha 测试阈值：`opacity < opacity_threshold` 的像素被穿透。
    pub opacity_threshold: f32,
    /// 镜面反射色（`specularColor`；`use_specular_workflow` 为真时直接当基底 F0）。
    pub specular_color: Color4,
    /// 是否走旧式「镜面色 + 漫反射色」工作流（`useSpecularWorkflow`）。
    pub use_specular_workflow: bool,
    /// 折射率（`ior`，默认 1.5 → 介质正入射 F0 = 0.04）。
    pub ior: f32,
    /// 置换（`displacement` 常量向量，局部空间单位与场景一致；贴图槽 12 采样解码
    /// `(r,g,b)·2−1` 后叠加进来，命中点按它沿局部轴向平移后再着色）。
    pub displacement: [f32; 3],
    /// 13 个纹理位的绑定（顺序同契约 `PreviewSurfaceInputs::texture_slots()`）；
    /// 全 `None` = 只吃常量通道。逐像素采样发生在命中点（[`Self::resolve_at`]），
    /// 采样器由调用方以 `&dyn TextureSampler` 注入（本库不依赖 `geom23_image`）。
    pub textures: [Option<TextureBinding>; 13],
}

impl Default for SurfaceMaterial {
    fn default() -> Self {
        Self {
            base_color: Color4 {
                r: 0.18,
                g: 0.18,
                b: 0.18,
                a: 1.0,
            },
            metallic: 0.0,
            roughness: 0.5,
            normal: None,
            occlusion: 1.0,
            // 与契约 `PreviewSurfaceInputs::default()` 同值：emissiveColor 的 alpha 也是 1，
            // 本库不用 emissive 的 alpha 着色，但默认值不许与契约漂移。
            emissive: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            clearcoat: 0.0,
            clearcoat_roughness: 0.01,
            opacity: 1.0,
            opacity_threshold: 0.0,
            specular_color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            use_specular_workflow: false,
            ior: 1.5,
            displacement: [0.0; 3],
            textures: [None; 13],
        }
    }
}

impl SurfaceMaterial {
    /// 执行期适配：从契约 [`PreviewSurfaceInputs`] 单向转成着色用材质。
    ///
    /// 为什么是单向适配而不是共用类型：契约放 USD 规范输入的**数据**（含每通道的可选纹理覆写），
    /// 本库执行期只吃常量色 + 一个着色法线覆盖；两者语义不同，硬合并会把「纹理绑定」塞进着色核。
    ///
    /// 口径（看板裁定）：本库还没实现的通道**显式报 `Unsupported`，不静默改色**——
    ///
    /// - 12 个可着色通道的贴图绑定（基础色 / 自发光 / 金属度 / 粗糙度 / 清漆 / 清漆粗糙度 /
    ///   不透明度 / 阈值 / 遮蔽 / 法线 / 镜面色 / 折射率）收进 [`Self::textures`]，由调用方注入
    ///   `&dyn TextureSampler` 在命中点逐像素采样（[`Self::resolve_at`]）；未注入时 `render`
    ///   入口显式报 `Unsupported`；槽 12 置换贴图同样逐像素采样并解码成位移向量；
    /// - `ior` 参与介质 F0：`((ior−1)/(ior+1))²`（默认 1.5 → 0.04）；`use_specular_workflow`
    ///   为真时基底 F0 直接取 `specular_color`、基底漫反射取 `base_color`（不再按金属度混）；
    /// - `displacement`（置换）逐命中点生效：常量向量 + 槽 12 贴图采样 `(r,g,b)·2−1`
    ///   叠加进 [`Self::displacement`]；路径追踪 / 光栅着色把命中点平移后再着色。
    pub fn from_preview_inputs(inputs: &PreviewSurfaceInputs) -> Result<Self> {
        let mut textures: [Option<TextureBinding>; 13] = [None; 13];
        for (slot, (_, binding)) in inputs.texture_slots().into_iter().enumerate() {
            textures[slot] = binding;
        }
        Ok(Self {
            base_color: inputs.base_color,
            metallic: inputs.metallic as f32,
            roughness: inputs.roughness as f32,
            // `(0,0,1)` 表示「不扰动法线」，落到本库就是 `None`（用几何法线），不是伪造一个覆盖。
            normal: if inputs.normal == [0.0, 0.0, 1.0] {
                None
            } else {
                Some(Vector3 {
                    x: inputs.normal[0],
                    y: inputs.normal[1],
                    z: inputs.normal[2],
                })
            },
            occlusion: inputs.occlusion as f32,
            emissive: inputs.emissive_color,
            clearcoat: inputs.clearcoat as f32,
            clearcoat_roughness: inputs.clearcoat_roughness as f32,
            opacity: inputs.opacity as f32,
            opacity_threshold: inputs.opacity_threshold as f32,
            specular_color: inputs.specular_color,
            use_specular_workflow: inputs.use_specular_workflow,
            ior: inputs.ior as f32,
            displacement: [
                inputs.displacement[0] as f32,
                inputs.displacement[1] as f32,
                inputs.displacement[2] as f32,
            ],
            textures,
        })
    }

    /// 这份材质是否接了任何贴图（`false` = 只吃常量通道，不需要 `TextureSampler`）。
    #[must_use]
    pub fn has_textures(&self) -> bool {
        self.textures.iter().any(Option::is_some)
    }

    /// 命中点逐像素采样：把 [`Self::textures`] 里已接的绑定按 `uv` 采样成一份执行期材质。
    ///
    /// 色彩空间解码与通道取路由 [`TextureSampler`] 完成（出参线性、非预乘）；标量通道取
    /// 采样值的 `.r`，颜色通道取 `.r/.g/.b`。法线贴图按切线空间 `(r,g,b)·2−1` 解码后
    /// 用逐顶点切线基（该面没有切线基 → `Unsupported`，不伪造）转到世界空间写进 `normal`。
    /// 句柄未登记 / 已驱逐（采样返回 `None`）显式报 `Unsupported`，不静默回退常量色。
    pub fn resolve_at(
        &self,
        shading_normal: Vector3,
        tangent: Option<Vector3>,
        uv: [f32; 2],
        sampler: &dyn TextureSampler,
    ) -> Result<Self> {
        let mut out = *self;
        out.resolve_in_place(shading_normal, tangent, uv, sampler)?;
        Ok(out)
    }

    /// 同 [`Self::resolve_at`]，但直接写回 `self`（光栅着色热路径逐像素调用，省掉整份
    /// `SurfaceMaterial`（含 13 个纹理位）的二次复制；语义与 [`Self::resolve_at`] 完全一致）。
    pub fn resolve_in_place(
        &mut self,
        shading_normal: Vector3,
        tangent: Option<Vector3>,
        uv: [f32; 2],
        sampler: &dyn TextureSampler,
    ) -> Result<()> {
        for slot in 0..13_usize {
            let Some(binding) = self.textures[slot] else {
                continue;
            };
            let c = sampler
                .sample_binding(&binding, uv)
                .ok_or(SoftError::Unsupported(
                    "soft: 贴图句柄未登记或已驱逐（TextureSampler 取不到像素）",
                ))?;
            match slot {
                0 => {
                    self.base_color = Color4 {
                        r: c.r,
                        g: c.g,
                        b: c.b,
                        a: self.base_color.a,
                    };
                }
                1 => {
                    self.emissive = Color4 {
                        r: c.r,
                        g: c.g,
                        b: c.b,
                        a: self.emissive.a,
                    };
                }
                2 => self.metallic = c.r.clamp(0.0, 1.0),
                3 => self.roughness = c.r.clamp(0.0, 1.0),
                4 => self.clearcoat = c.r.clamp(0.0, 1.0),
                5 => self.clearcoat_roughness = c.r.clamp(0.0, 1.0),
                6 => self.opacity = c.r.clamp(0.0, 1.0),
                7 => self.opacity_threshold = c.r.clamp(0.0, 1.0),
                8 => self.occlusion = c.r.clamp(0.0, 1.0),
                9 => {
                    let Some(tangent) = tangent else {
                        return Err(SoftError::Unsupported(
                            "soft: 法线贴图需要逐顶点切线基，该面没有 tangents（不伪造切线基）",
                        ));
                    };
                    let n = normalize(shading_normal)
                        .ok_or(SoftError::Unsupported("soft: 法线贴图需要非退化的着色法线"))?;
                    let t = normalize(tangent)
                        .ok_or(SoftError::Unsupported("soft: 切线基退化（零向量）"))?;
                    // 正交化切线，副切线 B = N × T。
                    let t = normalize(Vector3 {
                        x: t.x - n.x * dot(n, t),
                        y: t.y - n.y * dot(n, t),
                        z: t.z - n.z * dot(n, t),
                    })
                    .ok_or(SoftError::Unsupported("soft: 切线基与法线共线"))?;
                    let b = cross(n, t);
                    let local = [
                        f64::from(c.r) * 2.0 - 1.0,
                        f64::from(c.g) * 2.0 - 1.0,
                        f64::from(c.b) * 2.0 - 1.0,
                    ];
                    let world = normalize(Vector3 {
                        x: t.x * local[0] + b.x * local[1] + n.x * local[2],
                        y: t.y * local[0] + b.y * local[1] + n.y * local[2],
                        z: t.z * local[0] + b.z * local[1] + n.z * local[2],
                    })
                    .ok_or(SoftError::Unsupported("soft: 法线贴图解出零向量"))?;
                    self.normal = Some(world);
                }
                10 => {
                    self.specular_color = Color4 {
                        r: c.r.clamp(0.0, 1.0),
                        g: c.g.clamp(0.0, 1.0),
                        b: c.b.clamp(0.0, 1.0),
                        a: self.specular_color.a,
                    };
                }
                11 => self.ior = c.r.clamp(1.0, 4.0),
                12 => {
                    self.displacement[0] += c.r * 2.0 - 1.0;
                    self.displacement[1] += c.g * 2.0 - 1.0;
                    self.displacement[2] += c.b * 2.0 - 1.0;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// 三瓣的选择概率：清漆 / 基底镜面 / 基底漫反射（之和恒为 1，逐瓣抽样时权重再除本瓣概率）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LobeProbabilities {
    /// 清漆层 GGX 瓣。
    pub coat: f64,
    /// 基底镜面 GGX 瓣。
    pub specular: f64,
    /// 基底漫反射瓣。
    pub diffuse: f64,
}

impl SurfaceMaterial {
    /// 纯漫反射材质（`color` 当基础色，粗糙度 0.9）。
    #[must_use]
    pub fn diffuse(color: Color4) -> Self {
        Self {
            base_color: color,
            roughness: 0.9,
            ..Self::default()
        }
    }

    /// 纯金属材质。
    #[must_use]
    pub fn metal(color: Color4, roughness: f32) -> Self {
        Self {
            base_color: color,
            metallic: 1.0,
            roughness,
            ..Self::default()
        }
    }

    /// 自发光材质（不参与光照）。
    #[must_use]
    pub fn emissive(color: Color4) -> Self {
        Self {
            emissive: color,
            base_color: Color4::default(),
            ..Self::default()
        }
    }

    /// 是否被 alpha 测试穿透（`opacity` 低于阈值即不可见）。
    #[must_use]
    pub fn is_alpha_tested(&self) -> bool {
        self.opacity < self.opacity_threshold
    }

    /// 介质正入射菲涅耳 F0（由 `ior` 推：`((ior−1)/(ior+1))²`；默认 1.5 → 0.04）。
    fn dielectric_f0(&self) -> f64 {
        let ior = f64::from(self.ior.max(1.0));
        let ratio = (ior - 1.0) / (ior + 1.0);
        (ratio * ratio).clamp(0.0, 1.0)
    }

    /// 基底漫反射权重：金属工作流 = `1 − metallic`；旧式镜面工作流恒为 1（基色不分配给镜面）。
    pub(crate) fn diffuse_weight(&self) -> f64 {
        if self.use_specular_workflow {
            1.0
        } else {
            1.0 - f64::from(self.metallic.clamp(0.0, 1.0))
        }
    }

    /// 基底菲涅耳 F0：旧式镜面工作流直接取 `specular_color`（RGB 夹到 0..=1）；
    /// 金属工作流按 `ior` 推介质 F0，再按 `metallic` 与基础色线性插值。
    pub(crate) fn f0(&self) -> [f64; 3] {
        if self.use_specular_workflow {
            return [
                f64::from(self.specular_color.r.clamp(0.0, 1.0)),
                f64::from(self.specular_color.g.clamp(0.0, 1.0)),
                f64::from(self.specular_color.b.clamp(0.0, 1.0)),
            ];
        }
        let metallic = f64::from(self.metallic.clamp(0.0, 1.0));
        let dielectric = self.dielectric_f0();
        let mix = |channel: f32| dielectric * (1.0 - metallic) + f64::from(channel) * metallic;
        [
            mix(self.base_color.r),
            mix(self.base_color.g),
            mix(self.base_color.b),
        ]
    }

    /// 基底 GGX 的 `alpha`（感知粗糙度的平方，下限 `1e-3` 防退化）。
    fn base_alpha(&self) -> f64 {
        alpha_of(self.roughness)
    }

    /// 清漆层 GGX 的 `alpha`。
    fn coat_alpha(&self) -> f64 {
        alpha_of(self.clearcoat_roughness)
    }

    /// 三瓣（清漆 / 基底镜面 / 基底漫反射）的选择概率，三者之和恒为 1。
    #[must_use]
    pub fn lobe_probabilities(&self) -> LobeProbabilities {
        let coat = f64::from(self.clearcoat.clamp(0.0, 1.0));
        let remaining = 1.0 - coat;
        let specular = remaining * {
            if self.use_specular_workflow {
                f64::from(self.specular_color.r)
                    .max(f64::from(self.specular_color.g))
                    .max(f64::from(self.specular_color.b))
                    .clamp(0.0, 1.0)
            } else {
                // 金属工作流：基底镜面份额取 F0 均值（介质按 ior 推的 F0、金属按 1.0，按金属度插值）。
                let metallic = f64::from(self.metallic.clamp(0.0, 1.0));
                self.dielectric_f0() * (1.0 - metallic) + metallic
            }
        };
        LobeProbabilities {
            coat,
            specular,
            diffuse: remaining - specular,
        }
    }

    /// 清漆层的透射率：反射掉 `clearcoat × F(θ)` 之后剩下的能量才归基底层。
    #[must_use]
    pub fn coat_transmission(&self, n_dot_v: f64) -> f64 {
        let coat = f64::from(self.clearcoat.clamp(0.0, 1.0));
        if coat <= 0.0 {
            return 1.0;
        }
        // 清漆层的 F0 固定 0.04（IOR 1.5 的电介质）。
        let reflected = 0.04 + 0.96 * (1.0 - n_dot_v.clamp(0.0, 1.0)).powi(5);
        (1.0 - coat * reflected).clamp(0.0, 1.0)
    }
}

/// 一个三角形表面（几何 + 逐顶点属性 + 材质）。
///
/// 逐顶点 UV / 切线按契约 `mesh::TriangleAttributes` 的口径收（A/B/C 顺序、`Option` 表达
/// 「这项数据本来就没有」）；执行期**不得**在没有数据时伪造 UV 或切线基。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// 顶点 A。
    pub a: Point3D,
    /// 顶点 B。
    pub b: Point3D,
    /// 顶点 C。
    pub c: Point3D,
    /// 材质。
    pub material: SurfaceMaterial,
    /// 逐顶点 UV；`None` = 该面没有 UV 数据（贴图采样前必须显式报缺，不许编造）。
    pub uvs: Option<[[f32; 2]; 3]>,
    /// 逐顶点切线（`xyz` + 手性 `w`）；`None` = 没有切线基。
    pub tangents: Option<[[f32; 4]; 3]>,
    /// 逐顶点着色法线（与 `a / b / c` 一一对应）；`None` = 没有顶点法线，走几何面法线（平面着色）。
    pub normals: Option<[[f32; 3]; 3]>,
    /// 逐顶点颜色（线性 RGB，与 `a / b / c` 一一对应，如可视化映射出的标量色）；
    /// `None` = 不用顶点色。给了就按重心坐标插值后**乘到材质基色上**（材质基色白 = 原样出顶点色）。
    pub vertex_colors: Option<[[f32; 3]; 3]>,
}

impl Surface {
    /// 只带几何与材质的表面（没有 UV / 切线 / 顶点法线 / 顶点色）。
    #[must_use]
    pub const fn new(a: Point3D, b: Point3D, c: Point3D, material: SurfaceMaterial) -> Self {
        Self {
            a,
            b,
            c,
            material,
            uvs: None,
            tangents: None,
            normals: None,
            vertex_colors: None,
        }
    }

    /// 吃契约交接的逐三角形属性（[`TriangleAttributes`]）与逐三角材质，展开成本层表面表。
    ///
    /// 契约已保证三个数组内部长度一致，但「属性表」与「材质表」是一对调用方给的并列数组，
    /// 长度不符时显式报 `Unsupported`（不按较短的那边截断，也不补默认材质）；
    /// `uvs` / `tangents` 缺席的三角形对应项保持 `None`，消费方不得伪造。
    pub fn from_triangle_attributes(
        attributes: &TriangleAttributes,
        materials: &[SurfaceMaterial],
    ) -> Result<Vec<Self>> {
        if attributes.positions.len() != materials.len() {
            return Err(SoftError::Unsupported(
                "soft: 三角形属性数与材质数不一致（拒绝截断或补默认材质）",
            ));
        }
        let to_point = |position: [f64; 3]| Point3D {
            x: position[0],
            y: position[1],
            z: position[2],
        };
        Ok(attributes
            .positions
            .iter()
            .enumerate()
            .map(|(index, positions)| Self {
                a: to_point(positions[0]),
                b: to_point(positions[1]),
                c: to_point(positions[2]),
                material: materials[index],
                uvs: attributes.uvs.as_ref().map(|set| set[index]),
                tangents: attributes.tangents.as_ref().map(|set| set[index]),
                normals: None,
                vertex_colors: None,
            })
            .collect())
    }

    /// 挂上逐顶点 UV（链式构造用）。
    #[must_use]
    pub const fn with_uvs(mut self, uvs: [[f32; 2]; 3]) -> Self {
        self.uvs = Some(uvs);
        self
    }

    /// 挂上逐顶点切线（链式构造用）。
    #[must_use]
    pub const fn with_tangents(mut self, tangents: [[f32; 4]; 3]) -> Self {
        self.tangents = Some(tangents);
        self
    }

    /// 挂上逐顶点着色法线（链式构造用；三个顶点各一条，朝向应与面绕序一致）。
    #[must_use]
    pub const fn with_normals(mut self, normals: [[f32; 3]; 3]) -> Self {
        self.normals = Some(normals);
        self
    }

    /// 挂上逐顶点颜色（链式构造用；线性 RGB，三个顶点各一份，渲染时乘到材质基色上）。
    #[must_use]
    pub const fn with_vertex_colors(mut self, colors: [[f32; 3]; 3]) -> Self {
        self.vertex_colors = Some(colors);
        self
    }

    /// 按重心坐标插值顶点色（线性 RGB）；该面没有顶点色时返回 `None`（不伪造白色）。
    #[must_use]
    pub fn vertex_color_at(&self, bary: [f64; 3]) -> Option<[f32; 3]> {
        let colors = self.vertex_colors?;
        let [wa, wb, wc] = bary;
        let mut out = [0.0_f32; 3];
        for channel in 0..3 {
            let value = wa * f64::from(colors[0][channel])
                + wb * f64::from(colors[1][channel])
                + wc * f64::from(colors[2][channel]);
            out[channel] = value.clamp(0.0, 1.0) as f32;
        }
        Some(out)
    }

    /// 漫反射三角形（常用捷径）。
    #[must_use]
    pub fn diffuse(a: Point3D, b: Point3D, c: Point3D, color: Color4) -> Self {
        Self::new(a, b, c, SurfaceMaterial::diffuse(color))
    }

    /// 按重心坐标插值 UV；该面没有 UV 时返回 `None`（不编造 `(0,0)`）。
    #[must_use]
    pub fn uv_at(&self, bary: [f64; 3]) -> Option<[f32; 2]> {
        let uvs = self.uvs?;
        let [wa, wb, wc] = bary;
        let u = wa * f64::from(uvs[0][0]) + wb * f64::from(uvs[1][0]) + wc * f64::from(uvs[2][0]);
        let v = wa * f64::from(uvs[0][1]) + wb * f64::from(uvs[1][1]) + wc * f64::from(uvs[2][1]);
        Some([u as f32, v as f32])
    }

    /// 按重心坐标插值切线；该面没有切线基时返回 `None`。
    #[must_use]
    pub fn tangent_at(&self, bary: [f64; 3]) -> Option<[f32; 4]> {
        let tangents = self.tangents?;
        let [wa, wb, wc] = bary;
        let mut out = [0.0_f32; 4];
        for axis in 0..4 {
            out[axis] = (wa * f64::from(tangents[0][axis])
                + wb * f64::from(tangents[1][axis])
                + wc * f64::from(tangents[2][axis])) as f32;
        }
        Some(out)
    }

    /// 几何法线（未定向）；退化三角形返回 `None`。
    #[must_use]
    pub fn normal(&self) -> Option<Vector3> {
        normalize(cross(sub(self.b, self.a), sub(self.c, self.a)))
    }

    /// 着色法线：材质给了就用材质的，否则用几何的。
    #[must_use]
    pub fn shading_normal(&self) -> Option<Vector3> {
        match self.material.normal {
            Some(normal) => normalize(normal).or_else(|| self.normal()),
            None => self.normal(),
        }
    }

    /// 命中点着色法线（带重心插值）：有逐顶点法线就按 `bary` 加权归一化（光滑着色，如球面），
    /// 没有（或插值退化）退回几何面法线（平面着色）。
    #[must_use]
    pub fn normal_at(&self, bary: [f64; 3]) -> Option<Vector3> {
        if let Some(normals) = self.normals {
            let [wa, wb, wc] = bary;
            let axis = |k: usize| -> f64 {
                wa * f64::from(normals[0][k])
                    + wb * f64::from(normals[1][k])
                    + wc * f64::from(normals[2][k])
            };
            let interpolated = Vector3 {
                x: axis(0),
                y: axis(1),
                z: axis(2),
            };
            if let Some(normal) = normalize(interpolated) {
                return Some(normal);
            }
        }
        self.normal()
    }

    /// 命中点着色法线（材质常量法线优先，其次逐顶点法线插值，最后几何面法线）。
    #[must_use]
    pub fn shading_normal_at(&self, bary: [f64; 3]) -> Option<Vector3> {
        match self.material.normal {
            Some(normal) => normalize(normal).or_else(|| self.normal_at(bary)),
            None => self.normal_at(bary),
        }
    }

    /// 三角形自身的包围盒（求交预筛用）。
    #[must_use]
    pub fn bounds(&self) -> Option<BBox3D> {
        from_points(&[self.a, self.b, self.c])
    }
}

/// 一盏附加的平行光（[`Lighting::extra_lights`] 的条目，口径与主光相同）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight {
    /// 指向光源的方向（世界空间；零向量视作关灯，内部再归一）。
    pub direction: Vector3,
    /// 光色（线性、非预乘；口径同 [`Lighting::color`]）。
    pub color: Color4,
}

/// 光照与背景：主方向光 + 附加方向光表 + 常量环境 + 天空色。
#[derive(Clone, Debug, PartialEq)]
pub struct Lighting {
    /// 主光：指向光源的方向（世界空间，已归一）。
    pub direction: Vector3,
    /// 主光光色（线性、非预乘；口径见模块注释「光色不除 π」）。
    pub color: Color4,
    /// 附加平行光（各带独立阴影射线）；空表 = 只有主光。
    pub extra_lights: Vec<DirectionalLight>,
    /// 常量环境项，直接加在着色结果上（乘材质基础色与 `occlusion`）。
    pub ambient: f32,
    /// 未命中任何表面的背景色。
    pub background: Color4,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            direction: Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            color: Color4 {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            extra_lights: Vec::new(),
            ambient: 0.1,
            background: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        }
    }
}

/// 一次命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    /// 命中的表面下标。
    pub surface: usize,
    /// 沿射线的距离。
    pub t: f64,
    /// 命中点的重心坐标 `[wA, wB, wC]`（和为 1，由交点面积法算出）。
    ///
    /// 退化三角形算不出重心坐标时三项为 `NAN`——调用方先用 `is_finite()` 判。
    pub bary: [f64; 3],
    /// 命中点的 UV：该面有逐顶点 UV 时按重心坐标插值，否则 `None`。
    pub uv: Option<[f32; 2]>,
}

/// 交点重心坐标（面积法）：`P` 必须落在三角形所在平面上。
///
/// 退化三角形（面积为 0）返回 `None`。
fn barycentric(a: Point3D, b: Point3D, c: Point3D, p: Point3D) -> Option<[f64; 3]> {
    let area = |x: Point3D, y: Point3D, z: Point3D| length(cross(sub(y, x), sub(z, x))) * 0.5;
    let total = area(a, b, c);
    if total <= f64::EPSILON {
        return None;
    }
    Some([
        area(p, b, c) / total,
        area(p, c, a) / total,
        area(p, a, b) / total,
    ])
}

/// 阴影射线专用的紧凑三角形（只保留求交需要的三个量，f32 布局）。
///
/// [`Surface`] 内联了约 300 字节材质（含 13 个纹理绑定）与 UV/切线/法线，逐三角形阴影
/// 求交时真正读取的只有顶点与两条边。每帧把边预计算并收窄成这份 **36 字节**紧凑表，避免
/// 阴影射线在 ~448 字节步长的 `Surface` 上做缓存不友好的随机读；阴影只做布尔遮挡，
/// 自交偏置（`t_min ≈ 1e-4`）远大于 f32 在场景尺度（~1）下的求交误差（~1e-7），因此
/// `t_min` 不小于 [`Self::FAST_T_MIN`] 且距离有限时用 f32 求交。需要更高数值口径的调用
/// （极小 `t_min` / 极远 `t_max`）仍走 f64 的 [`geom23_math::bbox::ray_triangle`] 精确路径。
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct ShadowTri {
    /// 顶点 A（求交的平移基准）。
    a: [f32; 3],
    /// 边 `B − A`（先在 f64 下相减再收窄，与精确路径的减法舍入一致）。
    edge1: [f32; 3],
    /// 边 `C − A`。
    edge2: [f32; 3],
}

impl ShadowTri {
    /// f32 快速阴影路径启用的最小自交偏置；低于它的查询退回 f64 精确求交。
    const FAST_T_MIN: f64 = 1e-5;
    /// f32 快速路径覆盖的最大距离（场景尺度下远小于此值；更远的有限灯距退回 f64）。
    const FAST_T_MAX: f64 = 1e3;

    /// 从完整表面折出求交边（f64 减法后收窄）。
    #[must_use]
    fn from_surface(surface: &Surface) -> Self {
        let e1 = sub(surface.b, surface.a);
        let e2 = sub(surface.c, surface.a);
        Self {
            a: [surface.a.x as f32, surface.a.y as f32, surface.a.z as f32],
            edge1: [e1.x as f32, e1.y as f32, e1.z as f32],
            edge2: [e2.x as f32, e2.y as f32, e2.z as f32],
        }
    }

    /// 原地刷新（刚体变换后）。
    fn update(&mut self, surface: &Surface) {
        *self = Self::from_surface(surface);
    }

    /// 该查询是否适合 f32 快速阴影求交（偏置足够大、距离不过远）。
    #[inline]
    fn fast_range(t_min: f64, t_max: f64) -> bool {
        t_min >= Self::FAST_T_MIN
            && (t_max.is_infinite() || (t_max.is_finite() && t_max <= Self::FAST_T_MAX))
    }
}

/// 已转成 f32 的阴影射线（原点/方向/区间一次性转换，避免逐三角形重复收窄）。
#[derive(Clone, Copy, Debug)]
struct ShadowRayF32 {
    origin: [f32; 3],
    direction: [f32; 3],
    t_min: f32,
    t_max: f32,
}

impl ShadowRayF32 {
    #[inline]
    fn new(ray: &Ray3D, t_min: f64, t_max: f64) -> Self {
        Self {
            origin: [
                ray.origin.x as f32,
                ray.origin.y as f32,
                ray.origin.z as f32,
            ],
            direction: [
                ray.direction.x as f32,
                ray.direction.y as f32,
                ray.direction.z as f32,
            ],
            t_min: t_min as f32,
            t_max: t_max as f32,
        }
    }

    /// Möller–Trumbore 布尔遮挡；阈值与区间判定和 f64 版一致（`det` 退化 1e-12、
    /// 自交 `t > 1e-9`，再叠加调用方的 `t_min/t_max`）。
    #[inline]
    fn blocks(&self, tri: &ShadowTri) -> bool {
        let d = self.direction;
        let e1 = tri.edge1;
        let e2 = tri.edge2;
        // pvec = d × e2
        let px = d[1] * e2[2] - d[2] * e2[1];
        let py = d[2] * e2[0] - d[0] * e2[2];
        let pz = d[0] * e2[1] - d[1] * e2[0];
        // det = e1 · pvec
        let det = e1[0] * px + e1[1] * py + e1[2] * pz;
        if det.abs() < 1e-12 {
            return false;
        }
        let inv_det = 1.0 / det;
        // tvec = o − a
        let tx = self.origin[0] - tri.a[0];
        let ty = self.origin[1] - tri.a[1];
        let tz = self.origin[2] - tri.a[2];
        let u = (tx * px + ty * py + tz * pz) * inv_det;
        if u < 0.0 || u > 1.0 {
            return false;
        }
        // qvec = tvec × e1
        let qx = ty * e1[2] - tz * e1[1];
        let qy = tz * e1[0] - tx * e1[2];
        let qz = tx * e1[1] - ty * e1[0];
        let v = (d[0] * qx + d[1] * qy + d[2] * qz) * inv_det;
        if v < 0.0 || u + v > 1.0 {
            return false;
        }
        let t = (e2[0] * qx + e2[1] * qy + e2[2] * qz) * inv_det;
        t > 1e-9 && t > self.t_min && t <= self.t_max
    }
}

/// 一个待追踪的场景。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TraceScene {
    surfaces: Vec<Surface>,
    bounds: Vec<BBox3D>,
    /// 与 `surfaces` 同序的紧凑阴影求交数据（派生缓存；长度不一致时退回完整 `Surface` 求交）。
    shadow: Vec<ShadowTri>,
    /// 由 `bounds` 建出的 BVH 候选加速结构（派生缓存；`Default` 为空树）。
    bvh: Bvh,
    /// 内部节点是否与当前 `bounds` 一致。刚体顶点原地更新但未 `refit_bvh` 时为 `false`；
    /// 此时所有依赖 BVH 的查询改走线性精确求交，避免沿过期节点漏检。
    bvh_valid: bool,
    lighting: Lighting,
    /// 物理灯表（球 / 矩形 / 圆盘 / 柱面灯；NEE 按 V2 口径逐盏采样，空表 = 只有方向光）。
    area_lights: Vec<AreaLight>,
}

impl TraceScene {
    /// 由表面与光照建场景（同时预算每颗三角形的包围盒并按缺省 [`Opts`] 建 BVH）。
    #[must_use]
    pub fn new(surfaces: Vec<Surface>, lighting: Lighting) -> Self {
        Self::new_with_bvh(surfaces, lighting, Opts::default())
    }

    /// 同 [`Self::new`]，但由调用方指定 BVH 构建选项（引擎参数表 `09_renderer/01_parameter.rs`
    /// 的 `BVH_*` 常量经此接通 `geom23_math::bvh::Opts`，不在这里另存一份默认值）。
    #[must_use]
    pub fn new_with_bvh(surfaces: Vec<Surface>, lighting: Lighting, bvh_opts: Opts) -> Self {
        let bounds: Vec<BBox3D> = surfaces
            .iter()
            .map(|surface| surface.bounds().unwrap_or(geom23_math::bbox::empty()))
            .collect();
        let shadow: Vec<ShadowTri> = surfaces.iter().map(ShadowTri::from_surface).collect();
        let bvh = Bvh::build(&bounds, bvh_opts);
        Self {
            surfaces,
            bounds,
            shadow,
            bvh,
            bvh_valid: true,
            lighting,
            area_lights: Vec::new(),
        }
    }

    /// 附加物理灯表（球 / 矩形 / 圆盘 / 柱面灯；NEE 与阴影采样用）；空表表示只有方向光。
    #[must_use]
    pub fn with_area_lights(mut self, area_lights: Vec<AreaLight>) -> Self {
        self.area_lights = area_lights;
        self
    }

    /// 物理灯表。
    #[must_use]
    pub fn area_lights(&self) -> &[AreaLight] {
        &self.area_lights
    }

    /// 表面表。
    #[must_use]
    pub fn surfaces(&self) -> &[Surface] {
        &self.surfaces
    }

    /// 可变表面表：动画刚体帧只改顶点与面角法线时使用。
    ///
    /// 改完必须调用 [`Self::refresh_geometry`] 同步包围盒、阴影边表并做 BVH 重拟合；
    /// 增删三角形、改材质或 UV/切线（拓扑/属性布局变化）时不应走这条路径，应整体重建
    /// [`TraceScene`]（`Bvh::refit` 只在拓扑不变时有效）。
    #[must_use]
    pub fn surfaces_mut(&mut self) -> &mut [Surface] {
        &mut self.surfaces
    }

    /// 顶点/法线原地更新时，同步刷新该三角形的包围盒与 f32 阴影边（一次遍历内完成，
    /// 避免更新后再回头重读整个 `Surface`）。
    ///
    /// 调用方需按三角形顺序、且在 `surfaces()` 长度不变（刚体变换）时使用；全部更新完后
    /// 调用 [`Self::refit_bvh`]。若三角形数量或拓扑变化，请整体重建场景。
    #[inline]
    pub fn update_rigid_triangle(
        &mut self,
        index: usize,
        a: Point3D,
        b: Point3D,
        c: Point3D,
        normals: Option<[[f32; 3]; 3]>,
    ) {
        let surface = &mut self.surfaces[index];
        surface.a = a;
        surface.b = b;
        surface.c = c;
        surface.normals = normals;
        self.bounds[index] = surface.bounds().unwrap_or_else(geom23_math::bbox::empty);
        self.shadow[index].update(surface);
        // 叶子包围盒已更新，但内部 BVH 节点仍为旧值；在 `refit_bvh` 成功前禁止沿树遍历。
        self.bvh_valid = false;
    }

    /// 只原地更新世界顶点与面角法线，不重算包围盒 / 紧凑阴影边 / BVH。
    ///
    /// 适用于调用方另有与当前光照方向绑定的候选网格（如光栅方向光光空间网格），或
    /// 随后会立即做完整派生刷新的场景。调用后 [`Self::bvh_valid`] 为 `false`：
    /// [`Self::occluded`] / [`Self::occluded_until`] / [`Self::hit_from`] 会改走线性精确求交；
    /// 若仍需 BVH 加速，请在更新后调用 [`Self::refit_bvh`]（或
    /// [`Self::refresh_geometry`]）。
    #[inline]
    pub fn update_rigid_vertices(
        &mut self,
        index: usize,
        a: Point3D,
        b: Point3D,
        c: Point3D,
        normals: Option<[[f32; 3]; 3]>,
    ) {
        let surface = &mut self.surfaces[index];
        surface.a = a;
        surface.b = b;
        surface.c = c;
        surface.normals = normals;
        self.bvh_valid = false;
    }

    /// 标记几何派生结构（包围盒、阴影边、BVH）已过期。
    ///
    /// 并行只写 `surfaces` 顶点时使用：写入结束后调用一次，避免逐三角形置位。
    #[inline]
    pub fn mark_geometry_dirty(&mut self) {
        self.bvh_valid = false;
    }

    /// 刚体顶点更新完成后，按新包围盒自底向上重拟合 BVH（拓扑不变）。
    ///
    /// 返回 `true` 表示成功；返回 `false` 表示树为空或图元数与建树时不一致，调用方必须
    /// 整体重建。逐三角形包围盒/阴影边已由 [`Self::update_rigid_triangle`] 同步。
    #[must_use]
    pub fn refit_bvh(&mut self) -> bool {
        let ok = self.bvh.refit(&self.bounds);
        self.bvh_valid = ok;
        ok
    }

    /// 顶点/法线原地更新后，重算全部包围盒与阴影紧凑边，并按新包围盒做 BVH 重拟合。
    ///
    /// 适用于无法逐三角形同步派生数据的调用方；热路径（动画每帧）优先用
    /// [`Self::update_rigid_triangle`] + [`Self::refit_bvh`]，少一遍表面遍历。
    /// 返回 `false` 表示三角形数量与建树时不一致（或树为空），调用方必须整体重建场景。
    pub fn refresh_geometry(&mut self) -> bool {
        for (bounds, surface) in self.bounds.iter_mut().zip(self.surfaces.iter()) {
            *bounds = surface.bounds().unwrap_or_else(geom23_math::bbox::empty);
        }
        if self.bounds.len() < self.surfaces.len() {
            self.bounds.extend(
                self.surfaces[self.bounds.len()..]
                    .iter()
                    .map(|surface| surface.bounds().unwrap_or_else(geom23_math::bbox::empty)),
            );
        }
        for (shadow, surface) in self.shadow.iter_mut().zip(self.surfaces.iter()) {
            shadow.update(surface);
        }
        // 数量变化时阴影边可能短于表面：补齐缺失项，避免下一轮查询误用旧长度。
        if self.shadow.len() < self.surfaces.len() {
            self.shadow.extend(
                self.surfaces[self.shadow.len()..]
                    .iter()
                    .map(ShadowTri::from_surface),
            );
        }
        let ok = self.bvh.refit(&self.bounds);
        self.bvh_valid = ok;
        ok
    }

    /// 每颗三角形的包围盒（与 `surfaces` 同序）。
    #[must_use]
    pub fn surface_bounds(&self) -> &[BBox3D] {
        &self.bounds
    }

    /// 光照参数。
    #[must_use]
    pub const fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    /// 最近命中；全部不相交返回 `None`。
    #[must_use]
    pub fn hit(&self, ray: &Ray3D) -> Option<RayHit> {
        self.hit_from(ray, 1.0e-9)
    }

    /// 最近命中，`t` 必须大于 `t_min`（自交规避）。
    ///
    /// 走 [`Bvh::nearest`] 的无分配近端剪枝遍历（栈上定长栈，不再为每条射线收集并排序
    /// 候选 `Vec`）；同 `t` 平局恒取最小下标（快照可复现），闭包拿到当前最优 `t` 剪枝。
    #[must_use]
    pub fn hit_from(&self, ray: &Ray3D, t_min: f64) -> Option<RayHit> {
        let (index, t) = if self.bvh_valid {
            self.bvh.nearest(ray, f64::INFINITY, |index, best_t| {
                let surface = &self.surfaces[index];
                ray_triangle(ray, surface.a, surface.b, surface.c)
                    .filter(|t| *t > t_min && *t <= best_t)
            })?
        } else {
            // 刚体顶点已更新但 BVH 尚未 refit：线性精确扫描，保证不沿过期节点漏命中。
            // 严格小于才更新，与 BVH 平局取最小图元下标的口径一致。
            let mut best: Option<(usize, f64)> = None;
            for (index, surface) in self.surfaces.iter().enumerate() {
                if let Some(t) = ray_triangle(ray, surface.a, surface.b, surface.c) {
                    if t > t_min && best.map_or(true, |(_, best_t)| t < best_t) {
                        best = Some((index, t));
                    }
                }
            }
            best?
        };
        // 重心坐标只用来插值逐顶点属性，不影响命中判定本身。
        let surface = &self.surfaces[index];
        let point = add_vec(ray.origin, scale(ray.direction, t));
        let bary = barycentric(surface.a, surface.b, surface.c, point).unwrap_or([f64::NAN; 3]);
        let uv = surface.uv_at(bary);
        Some(RayHit {
            surface: index,
            t,
            bary,
            uv,
        })
    }

    /// 这条射线是否被任何表面挡住（阴影射线用）。
    ///
    /// 走 [`Bvh::any`] 的无分配遍历：命中任意一颗三角形即早退（不再收集并排序整个
    /// 候选集合）；命中判定仍是精确三角形求交，不拿包围盒命中冒充遮挡。
    #[must_use]
    pub fn occluded(&self, ray: &Ray3D, t_min: f64) -> bool {
        self.occluded_until(ray, t_min, f64::INFINITY)
    }

    /// 同 [`Self::occluded`]，但只认 `t_min < t ≤ t_max` 区间的遮挡（有限距离灯：到灯之前
    /// 有面挡住才算，越过灯面不算；与 V2 `shadow` 的 `tMax = dist − margin` 同口径）。
    #[must_use]
    pub fn occluded_until(&self, ray: &Ray3D, t_min: f64, t_max: f64) -> bool {
        if t_max <= t_min || t_max.is_nan() {
            return false;
        }
        if !self.bvh_valid {
            // 增量刚体更新跳过了 BVH/阴影边重建时的正确性兜底：直接用当前世界顶点做
            // 精确求交。常规方向光阴影由光栅侧光空间网格处理，不会走到这里。
            return self.surfaces.iter().any(|surface| {
                ray_triangle(ray, surface.a, surface.b, surface.c)
                    .is_some_and(|t| t > t_min && t <= t_max)
            });
        }
        // 阴影射线是热路径：偏置足够大、距离不过远且紧凑表等长时，用 36 字节 f32 三角形
        // 求交（不触碰材质/UV/切线，分量误差远小于自交偏置）。其余情形（极小 t_min、
        // 极远灯距、派生表缺失）走与历史完全一致的 f64 精确求交。
        if self.shadow.len() == self.surfaces.len() && ShadowTri::fast_range(t_min, t_max) {
            let fast_ray = ShadowRayF32::new(ray, t_min, t_max);
            return self.bvh.any(ray, t_max, |index, _| {
                self.shadow
                    .get(index)
                    .is_some_and(|tri| fast_ray.blocks(tri))
            });
        }
        self.bvh.any(ray, t_max, |index, _| {
            let surface = &self.surfaces[index];
            ray_triangle(ray, surface.a, surface.b, surface.c)
                .is_some_and(|t| t > t_min && t <= t_max)
        })
    }
}

/// 针孔相机：契约 §2.1 的「看 −Z、+Y 上、+X 右、水平视场角」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinholeCamera {
    /// 相机位置。
    pub origin: Point3D,
    /// 前向（已归一的看的方向）。
    pub forward: Vector3,
    /// 右向。
    pub right: Vector3,
    /// 上向。
    pub up: Vector3,
    /// 水平视场角，角度制。
    pub horizontal_fov_deg: f64,
}

impl Default for PinholeCamera {
    fn default() -> Self {
        Self::new(
            Point3D::default(),
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            45.0,
        )
    }
}

impl PinholeCamera {
    /// 由位置、前向、上向与水平视场角构造（内部正交归一化）。
    #[must_use]
    pub fn new(origin: Point3D, forward: Vector3, up: Vector3, horizontal_fov_deg: f64) -> Self {
        let forward = normalize(forward).unwrap_or(Vector3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        });
        let up_hint = normalize(up).unwrap_or(Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        });
        let right = normalize(cross(forward, up_hint)).unwrap_or(Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        });
        let up = cross(right, forward);
        Self {
            origin,
            forward,
            right,
            up,
            horizontal_fov_deg,
        }
    }

    /// 由像素坐标（可带亚像素抖动）生成射线。
    ///
    /// `x / y` 是像素坐标，`y` 向下（§2.6）；亚像素位置直接落在 `[0, 1)` 内即可。
    #[must_use]
    pub fn ray(&self, extent: Extent2D, x: f64, y: f64) -> Ray3D {
        let width = f64::from(extent.width.max(1));
        let height = f64::from(extent.height.max(1));
        let ndc_x = (x / width) * 2.0 - 1.0;
        let ndc_y = 1.0 - (y / height) * 2.0;
        let tan_half = (self.horizontal_fov_deg.to_radians() * 0.5).tan();
        let aspect = width / height;
        let direction = add(
            self.forward,
            add(
                scale(self.right, ndc_x * tan_half),
                scale(self.up, ndc_y * tan_half / aspect),
            ),
        );
        Ray3D {
            origin: self.origin,
            direction: normalize(direction).unwrap_or(self.forward),
        }
    }

    /// 带薄透镜景深的像素射线（迁自 V2 `CameraV2::rayWithInv` 的 DOF 口径）。
    ///
    /// `aperture <= 0` 时直接退化为 [`Self::ray`]；开光圈时在单位圆盘上取一点作镜头偏移，
    /// 射线从 `origin + lens` 指向对焦平面上同一条针孔射线对应的点（`focus_dist` 米）。
    /// 每次调用消耗一组 2D 采样（`stream.next_2d()`），与路径采样流同源可复现。
    #[must_use]
    pub fn ray_with_dof(
        &self,
        extent: Extent2D,
        x: f64,
        y: f64,
        aperture: f64,
        focus_dist: f64,
        stream: &mut SampleStream,
    ) -> Ray3D {
        let base = self.ray(extent, x, y);
        if aperture <= 0.0 || !aperture.is_finite() || !focus_dist.is_finite() || focus_dist <= 0.0
        {
            return base;
        }
        let [u1, u2] = stream.next_2d();
        let rho = u1.clamp(0.0, 1.0).sqrt();
        let phi = 2.0 * PI * u2;
        let (tangent, bitangent) = basis(base.direction, 0);
        let lens = add(
            scale(tangent, rho * phi.cos() * aperture),
            scale(bitangent, rho * phi.sin() * aperture),
        );
        let origin = add_vec(base.origin, lens);
        let focus = add_vec(base.origin, scale(base.direction, focus_dist));
        let direction = normalize(sub(focus, origin)).unwrap_or(base.direction);
        Ray3D { origin, direction }
    }
}

/// 单条射线的着色结果（自带一条采样流，`seed` 取自参数）。
#[must_use]
pub fn trace_ray(scene: &TraceScene, ray: &Ray3D, params: &PathParams) -> Color4 {
    let mut stream = SampleStream::new(params.seed(), 0);
    trace_ray_with(scene, ray, params, &mut stream)
}

/// 单条射线的着色结果，采样流由调用方给（逐像素/逐样本/逐弹射唯一）。
#[must_use]
pub fn trace_ray_with(
    scene: &TraceScene,
    ray: &Ray3D,
    params: &PathParams,
    stream: &mut SampleStream,
) -> Color4 {
    trace_ray_with_sampler(scene, ray, params, stream, None)
}

/// 同 [`trace_ray_with`]，另收调用方注入的 [`TextureSampler`]（命中点逐像素采样材质贴图）。
///
/// `sampler` 为 `None` 时只吃常量通道；带贴图的材质在 `None` 下路径零贡献（`render` /
/// `render_with_sampler` 这类返回 `Result` 的入口会先在入口显式报 `Unsupported`）。
#[must_use]
pub fn trace_ray_with_sampler(
    scene: &TraceScene,
    ray: &Ray3D,
    params: &PathParams,
    stream: &mut SampleStream,
    sampler: Option<&dyn TextureSampler>,
) -> Color4 {
    let lighting = scene.lighting();
    if params.max_depth() == 0 {
        // 关掉着色：只看几何覆盖时用得着。
        return lighting.background;
    }

    let mut radiance = [0.0f64; 3];
    let mut throughput = [1.0f64; 3];
    let mut current = *ray;
    let bounces = params.max_depth().max(1);
    let mut n_diffuse = 0u32;
    let mut n_specular = 0u32;
    let _clip_diagnostic = params.clip();
    let _shutter_interface = params.shutter();

    for bounce in 0..bounces {
        let Some(hit) = scene.hit_from(&current, params.t_min()) else {
            // 逃逸：吃背景（按累计环境光可见度衰减）。
            for channel in 0..3 {
                radiance[channel] +=
                    throughput[channel] * f64::from(background_channel(lighting, channel));
            }
            break;
        };

        let surface = &scene.surfaces[hit.surface];
        let mut material = surface.material;
        let mut point = add_vec(current.origin, scale(current.direction, hit.t));

        // 平滑法线开关（迁自 V2 `smooth_normal`）：关掉就用几何面法线，不吃顶点插值/材质法线。
        let mut base_normal = if params.smooth_normal() {
            let Some(normal) = surface.shading_normal_at(hit.bary) else {
                break;
            };
            normal
        } else {
            let Some(normal) = surface.normal() else {
                break;
            };
            normal
        };
        // 命中点逐像素采样：材质接了贴图就必须有采样器 + UV（法线贴图还要切线基），
        // 缺任一项该路径零贡献（入口侧由 `render_with_sampler` 预先显式报 `Unsupported`）。
        if material.has_textures() {
            let (Some(injected), Some(uv)) = (sampler, hit.uv) else {
                break;
            };
            let tangent = surface.tangent_at(hit.bary).map(|t| Vector3 {
                x: f64::from(t[0]),
                y: f64::from(t[1]),
                z: f64::from(t[2]),
            });
            match material.resolve_at(base_normal, tangent, uv, injected) {
                Ok(resolved) => material = resolved,
                Err(_) => break,
            }
            if params.smooth_normal() && material.normal != surface.material.normal {
                base_normal =
                    normalize(material.normal.unwrap_or(base_normal)).unwrap_or(base_normal);
            }
        }
        // 顶点色（如可视化映射出的标量色）：按命中重心坐标插值后乘到基色上（材质基色白 = 原样出顶点色）。
        if let Some(colors) = surface.vertex_color_at(hit.bary) {
            material.base_color = Color4 {
                r: material.base_color.r * colors[0],
                g: material.base_color.g * colors[1],
                b: material.base_color.b * colors[2],
                a: material.base_color.a,
            };
        }
        // 置换：命中点按材质位移向量平移（常量 + 置换贴图解码 `(r,g,b)·2−1` 已在采样里叠加）。
        let displacement = material.displacement;
        if displacement != [0.0; 3] {
            point = add_vec(
                point,
                Vector3 {
                    x: f64::from(displacement[0]),
                    y: f64::from(displacement[1]),
                    z: f64::from(displacement[2]),
                },
            );
        }

        // alpha 测试：穿透，沿原方向继续（不改吞吐）。贴图 opacity / threshold 已在上面采样完。
        let hit_offset = add_vec(point, scale(current.direction, params.t_min().max(1.0e-6)));
        if material.is_alpha_tested() {
            current = Ray3D {
                origin: hit_offset,
                direction: current.direction,
            };
            continue;
        }
        // 部分不透明：随机透明。穿透概率 `1 − opacity`（过得了 alpha 测试后才掷，不透明材质
        // 不消耗随机数，既有不透明路径逐位不变）；多样本平均后的期望就是 alpha 混合。
        // 取 2D 样本的 y 通道（基数 3）：样本步长由 `sample_stride` 保证与 2、3 都互素时，
        // 逐样本的 y 才铺得开（x 通道基数 2 在步长含因子 2 时会塌到同一位段）。
        let opacity = f64::from(material.opacity.clamp(0.0, 1.0));
        if opacity < 1.0 {
            let [_, pick] = stream.next_2d();
            if pick >= opacity {
                current = Ray3D {
                    origin: hit_offset,
                    direction: current.direction,
                };
                continue;
            }
        }
        // 几何法线按射线定向（双面几何）；材质显式给了法线就照用，不擅自翻面——
        // 法线贴图/法线覆盖的朝向是作者的责任，这里翻面会把作者的意图抹掉。
        let normal = if material.normal.is_some() && params.smooth_normal() {
            base_normal
        } else if dot(base_normal, current.direction) > 0.0 {
            negate(base_normal)
        } else {
            base_normal
        };

        // 自发光先记账。
        for channel in 0..3 {
            radiance[channel] +=
                throughput[channel] * f64::from(color_channel(&material.emissive, channel));
        }

        let offset = add_vec(point, scale(normal, params.t_min().max(1.0e-6)));
        let visibility = f64::from(material.occlusion.clamp(0.0, 1.0));
        let diffuse_weight = material.diffuse_weight();
        let view = negate(current.direction);
        let n_dot_v = dot(normal, view).clamp(0.0, 1.0);
        let transmission = material.coat_transmission(n_dot_v);
        let coat = f64::from(material.clearcoat.clamp(0.0, 1.0));

        // 直接光（显式光源采样 NEE，迁自 V2 `integrator.rs`）：主方向光 + 附加平行光逐盏采，
        // 每盏灯做 `light_samples` 次采样、每次阴影射线做 `shadow_taps` 个抖动 tap（软影）。
        // 能量口径见模块注释：光源辐照度取 π，于是漫反射项是 `base×(1−metallic)×NdotL`、
        // 镜面项是 `π×f_spec×NdotL`；清漆层再单独加一瓣镜面（F0 = 0.04），基底层按透射率收能量。
        if params.nee() {
            let lamp_count = 1 + lighting.extra_lights.len();
            let light_samples = params.light_samples().max(1);
            for lamp in 0..lamp_count {
                let (direction, light_color) = if lamp == 0 {
                    (lighting.direction, lighting.color)
                } else {
                    let extra = &lighting.extra_lights[lamp - 1];
                    (extra.direction, extra.color)
                };
                let Some(light_dir) = normalize(direction) else {
                    continue;
                };
                let n_dot_l = dot(normal, light_dir);
                if n_dot_l <= 0.0 {
                    continue;
                }
                let base_spec = specular_term(&material, normal, view, light_dir);
                let coat_spec =
                    specular_term_with([0.04; 3], material.coat_alpha(), normal, view, light_dir);
                let mut lamp_sum = [0.0f64; 3];
                for _ in 0..light_samples {
                    let vis = shadow_visibility(
                        scene,
                        offset,
                        light_dir,
                        f64::INFINITY,
                        true,
                        params,
                        stream,
                    );
                    if vis <= 0.0 {
                        continue;
                    }
                    for channel in 0..3 {
                        let albedo = f64::from(color_channel(&material.base_color, channel));
                        let lambert = albedo * diffuse_weight * n_dot_l * transmission;
                        let glossy = PI
                            * (base_spec[channel] * transmission + coat * coat_spec[channel])
                            * n_dot_l;
                        lamp_sum[channel] += (lambert + glossy)
                            * f64::from(color_channel(&light_color, channel))
                            * vis;
                    }
                }
                let inv = 1.0 / light_samples as f64;
                for channel in 0..3 {
                    radiance[channel] += throughput[channel] * lamp_sum[channel] * inv;
                }
            }
            // 物理灯 NEE（迁自 V2 `integrator.rs` 直接光 + `light.rs::sample/pdf`）：
            // 球光按 delta 点光（1/d²、Shaping 锥外拒），矩形 / 圆盘 / 柱面按面积采样
            // `pdf = d²/(A·cos_l)`，系数 `L_e / pdf`；每次灯采样再做 `shadow_taps` 条软影射线
            // （非 delta 才抖方向，射线只认到灯距离 `dist − 1e-3` 之前有遮挡）。
            for light in scene.area_lights() {
                let mut lamp_sum = [0.0f64; 3];
                for _ in 0..light_samples {
                    let xi = stream.next_2d();
                    let Some(sample) = light.sample(point, xi) else {
                        continue;
                    };
                    let light_dir = sample.direction;
                    let n_dot_l = dot(normal, light_dir);
                    if n_dot_l <= 0.0 {
                        continue;
                    }
                    let vis = shadow_visibility(
                        scene,
                        offset,
                        light_dir,
                        sample.distance,
                        !sample.delta,
                        params,
                        stream,
                    );
                    if vis <= 0.0 {
                        continue;
                    }
                    let base_spec = specular_term(&material, normal, view, light_dir);
                    let coat_spec = specular_term_with(
                        [0.04; 3],
                        material.coat_alpha(),
                        normal,
                        view,
                        light_dir,
                    );
                    let divisor = if sample.delta {
                        1.0
                    } else {
                        sample.pdf.max(1.0e-9)
                    };
                    let diffuse_lobe = light.diffuse;
                    let specular_lobe = light.specular;
                    for channel in 0..3 {
                        let albedo = f64::from(color_channel(&material.base_color, channel));
                        let lambert =
                            albedo * diffuse_weight * n_dot_l * transmission * diffuse_lobe;
                        let glossy = PI
                            * (base_spec[channel] * transmission + coat * coat_spec[channel])
                            * n_dot_l
                            * specular_lobe;
                        lamp_sum[channel] +=
                            (lambert + glossy) * (sample.radiance[channel] / divisor) * vis;
                    }
                }
                let inv = 1.0 / light_samples as f64;
                for channel in 0..3 {
                    radiance[channel] += throughput[channel] * lamp_sum[channel] * inv;
                }
            }
        }

        // 常量环境（乘基础色 × 漫反射占比 × 环境光可见度；金属没有漫反射环境项）。
        if lighting.ambient > 0.0 {
            for channel in 0..3 {
                let albedo = f64::from(color_channel(&material.base_color, channel));
                radiance[channel] += throughput[channel]
                    * f64::from(lighting.ambient)
                    * albedo
                    * diffuse_weight
                    * visibility;
            }
        }

        // 弹完了就收工（最后一跳不再采样新方向）。
        if bounce + 1 == bounces {
            break;
        }

        // 选瓣：清漆 → 基底镜面 → 基底漫反射，按固定概率各占一份；
        // 权重里除掉本瓣概率，估计量对三瓣积分之和仍无偏。
        // 分瓣开关 / 分瓣上限（迁自 V2 `diffuse_on/specular_on/diffuse_max/specular_max`）：
        // 选中某瓣就计数，关掉或超上限则终止该子路径（与 V2 同语义）。
        let probabilities = material.lobe_probabilities();
        let pick = stream.next_2d()[0];
        let mut hint = 0u32;
        let (next_dir, mut weight) = if pick < probabilities.coat {
            n_specular += 1;
            if !params.specular_on() || n_specular > params.specular_max() {
                break;
            }
            let alpha = material.coat_alpha();
            let Some(sample) = sample_specular(alpha, normal, current.direction, stream, &mut hint)
            else {
                break;
            };
            let mut weight = specular_scatter_weight(
                [0.04; 3],
                alpha,
                n_dot_v,
                sample.n_dot_l,
                sample.n_dot_h,
                sample.v_dot_h,
                probabilities.coat,
            );
            for slot in &mut weight {
                *slot *= coat;
            }
            (sample.direction, weight)
        } else if pick < probabilities.coat + probabilities.specular {
            n_specular += 1;
            if !params.specular_on() || n_specular > params.specular_max() {
                break;
            }
            let alpha = material.base_alpha();
            let Some(sample) = sample_specular(alpha, normal, current.direction, stream, &mut hint)
            else {
                break;
            };
            let mut weight = specular_scatter_weight(
                material.f0(),
                alpha,
                n_dot_v,
                sample.n_dot_l,
                sample.n_dot_h,
                sample.v_dot_h,
                probabilities.specular,
            );
            for slot in &mut weight {
                *slot *= transmission;
            }
            (sample.direction, weight)
        } else {
            n_diffuse += 1;
            if !params.diffuse_on() || n_diffuse > params.diffuse_max() {
                break;
            }
            if probabilities.diffuse <= 0.0 {
                break;
            }
            let Some(direction) = sample_cosine(normal, stream, &mut hint) else {
                break;
            };
            // 余弦抽样下 `f·cos/pdf = 反照率`，只除瓣概率与清漆透射率。
            let mut weight = [0.0f64; 3];
            for (channel, slot) in weight.iter_mut().enumerate() {
                let albedo = f64::from(color_channel(&material.base_color, channel));
                *slot = albedo * diffuse_weight * transmission / probabilities.diffuse;
            }
            (direction, weight)
        };

        // MIS 权（迁自 V2 `strategyPdfs` 三路同一分母）：方向光可视为 delta 灯（灯路密度 0），
        // 环境路密度取余弦半球 `cos/π`（只在有常量环境时参与），BSDF 路取三瓣混合密度。
        // `w = p_bsdf / (p_lamp + p_env + p_bsdf)`，开关关闭时恒为 1。
        if params.mis() && params.nee() {
            let bsdf_pdf = bsdf_mixture_pdf(&material, normal, view, next_dir);
            let env_pdf = if lighting.ambient > 0.0 {
                dot(normal, next_dir).max(0.0) / PI
            } else {
                0.0
            };
            let total = bsdf_pdf + env_pdf;
            if total > 0.0 {
                let mis_weight = (bsdf_pdf / total).clamp(0.0, 1.0);
                for value in &mut weight {
                    *value *= mis_weight;
                }
            }
        }

        // firefly 抑制（迁自 V2）：只裁 BSDF 续径的高亮尖峰，`0` = 关闭。
        let firefly = f64::from(params.firefly());
        if firefly > 0.0 {
            for value in &mut weight {
                if *value > firefly {
                    *value = firefly;
                }
            }
        }
        // 贡献裁剪只判零贡献/非有限（与 V2 同口径）：`clip` 阈值保留诊断留档，不做有偏截断。
        if !weight.iter().all(|value| value.is_finite())
            || !(weight[0] > 0.0 || weight[1] > 0.0 || weight[2] > 0.0)
        {
            break;
        }
        for (channel, value) in throughput.iter_mut().enumerate() {
            *value *= weight[channel];
        }

        current = Ray3D {
            origin: offset,
            direction: next_dir,
        };

        // 俄罗斯轮盘（迁自 V2 `rrProbability`）：从指定弹射次起按亮度存活，存活率夹在
        // `[rr_min, rr_max]`；`rr_start = 0` 关闭轮盘。
        let rr_start = params.russian_roulette_start();
        if rr_start > 0 && bounce + 1 >= rr_start {
            let luminance = geom23_math::color::linear_luminance(throughput);
            let rr_min = f64::from(params.rr_min());
            let rr_max = f64::from(params.rr_max());
            let survival = rr_probability(luminance, rr_min, rr_max).clamp(rr_min, rr_max);
            if survival <= 0.0 {
                break;
            }
            if stream.next_2d()[0] >= survival {
                break;
            }
            for value in &mut throughput {
                *value /= survival;
            }
        }
    }

    Color4 {
        r: radiance[0].clamp(0.0, 1.0) as f32,
        g: radiance[1].clamp(0.0, 1.0) as f32,
        b: radiance[2].clamp(0.0, 1.0) as f32,
        a: 1.0,
    }
}

/// 软影可见度（迁自 V2 `integrator.rs::shadow`）：`shadow_taps` 个方向抖动阴影射线取平均。
///
/// - `max_distance` 有限时只测到灯距离前 `SHADOW_TMAX_MARGIN` 的遮挡（面积光 / 球光；
///   与 V2 `tMax = ls.dist − 1e-3` 同口径），无限时就是平行光；
/// - `jitter = true` 且 `taps > 1` 时在灯光方向周围按 [`SHADOW_DIR_JITTER`] 抖动（面积光 /
///   平行光软影）；`taps = 1` 或 `jitter = false`（delta 球光）只打一条射线、不消耗采样流。
fn shadow_visibility(
    scene: &TraceScene,
    origin: Point3D,
    light_dir: Vector3,
    max_distance: f64,
    jitter: bool,
    params: &PathParams,
    stream: &mut SampleStream,
) -> f64 {
    let taps = params.shadow_taps().max(1);
    let t_min = params.t_min();
    let epsilon = t_min.max(1.0e-6);
    let t_max = if max_distance.is_finite() {
        max_distance - SHADOW_TMAX_MARGIN
    } else {
        f64::INFINITY
    };
    if t_max <= t_min {
        return 0.0;
    }
    if taps == 1 || !jitter {
        let ray = Ray3D {
            origin: add_vec(origin, scale(light_dir, epsilon)),
            direction: light_dir,
        };
        return if scene.occluded_until(&ray, t_min, t_max) {
            0.0
        } else {
            1.0
        };
    }
    let (tangent, bitangent) = basis(light_dir, 0);
    let mut visible = 0.0;
    for _ in 0..taps {
        let [u1, u2] = stream.next_2d();
        let jitter = add(
            scale(tangent, (u1 - 0.5) * SHADOW_DIR_JITTER),
            scale(bitangent, (u2 - 0.5) * SHADOW_DIR_JITTER),
        );
        let direction = normalize(add(light_dir, jitter)).unwrap_or(light_dir);
        let ray = Ray3D {
            origin: add_vec(origin, scale(direction, epsilon)),
            direction,
        };
        if !scene.occluded_until(&ray, t_min, t_max) {
            visible += 1.0;
        }
    }
    visible / f64::from(taps)
}

/// BSDF 三瓣混合密度（迁自 V2 `material.pdf` 口径）：该方向被 BSDF 策略采到的总立体角密度。
fn bsdf_mixture_pdf(
    material: &SurfaceMaterial,
    normal: Vector3,
    view: Vector3,
    direction: Vector3,
) -> f64 {
    let n_dot_l = dot(normal, direction);
    if n_dot_l <= 0.0 {
        return 0.0;
    }
    let probabilities = material.lobe_probabilities();
    let mut pdf = probabilities.diffuse * (n_dot_l / PI);
    if let Some(half) = normalize(add(view, direction)) {
        let n_dot_h = dot(normal, half).clamp(0.0, 1.0);
        let v_dot_h = dot(view, half).clamp(0.0, 1.0);
        if probabilities.specular > 0.0 {
            pdf += probabilities.specular * ggx_pdf(n_dot_h, v_dot_h, material.base_alpha());
        }
        if probabilities.coat > 0.0 {
            pdf += probabilities.coat * ggx_pdf(n_dot_h, v_dot_h, material.coat_alpha());
        }
    }
    pdf.max(0.0)
}

/// 轮盘赌存活率（迁自 V2 `pbr::rrProbability`）：亮度夹到 `[min, max]`，非有限按 0。
fn rr_probability(luminance: f64, min: f64, max: f64) -> f64 {
    let lo = min.clamp(0.0, 1.0);
    let hi = max.clamp(0.0, 1.0);
    let (low, high) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    let q = if luminance.is_finite() {
        luminance
    } else {
        0.0
    };
    q.clamp(low, high)
}

/// 感知粗糙度 → GGX 的 `alpha`（感知值平方，下限 `1e-3` 防退化）。
fn alpha_of(roughness: f32) -> f64 {
    let value = f64::from(roughness.clamp(0.0, 1.0));
    (value * value).max(1.0e-3)
}

/// GGX 法线分布 `D(NdotH)`。
fn ggx_distribution(n_dot_h: f64, alpha: f64) -> f64 {
    let alpha2 = alpha * alpha;
    let denom = n_dot_h * n_dot_h * (alpha2 - 1.0) + 1.0;
    alpha2 / (PI * denom * denom)
}

/// 精确 Smith 掩蔽 `G1`（GGX，不是 Schlick 的 `k` 近似）。
fn smith_g1(n_dot_x: f64, alpha: f64) -> f64 {
    if n_dot_x <= 0.0 {
        return 0.0;
    }
    let alpha2 = alpha * alpha;
    let root = (alpha2 + (1.0 - alpha2) * n_dot_x * n_dot_x)
        .max(0.0)
        .sqrt();
    2.0 * n_dot_x / (n_dot_x + root)
}

/// 可分离 Smith：`G = G1(V)·G1(L)`。
fn smith_g2(n_dot_v: f64, n_dot_l: f64, alpha: f64) -> f64 {
    smith_g1(n_dot_v, alpha) * smith_g1(n_dot_l, alpha)
}

/// Schlick 菲涅耳（逐通道）。
fn schlick(f0: [f64; 3], v_dot_h: f64) -> [f64; 3] {
    let factor = (1.0 - v_dot_h.clamp(0.0, 1.0)).powi(5);
    let mut out = [0.0f64; 3];
    for (channel, slot) in out.iter_mut().enumerate() {
        *slot = f0[channel] + (1.0 - f0[channel]) * factor;
    }
    out
}

/// GGX 半向量 PDF 换算到出射方向的 PDF：`D(NdotH)·NdotH / (4·VdotH)`。
fn ggx_pdf(n_dot_h: f64, v_dot_h: f64, alpha: f64) -> f64 {
    if v_dot_h <= 0.0 {
        return 0.0;
    }
    ggx_distribution(n_dot_h, alpha) * n_dot_h / (4.0 * v_dot_h)
}

/// 镜面瓣抽样权重 `f·cosθ / (p·pdf)`（`p` 是本瓣的选择概率）。
///
/// 按定义式算，便于和 [`specular_term_with`] 的 `f` 逐项对照；代数上 `D` 与 `4` 会约掉，
/// 只剩 `G·F·VdotH / (p·NdotV·NdotH)`——这就是 GGX 半向量 PDF 到方向 PDF 的 Jacobian。
fn specular_scatter_weight(
    f0: [f64; 3],
    alpha: f64,
    n_dot_v: f64,
    n_dot_l: f64,
    n_dot_h: f64,
    v_dot_h: f64,
    probability: f64,
) -> [f64; 3] {
    let pdf = ggx_pdf(n_dot_h, v_dot_h, alpha);
    if pdf <= 0.0 || probability <= 0.0 || n_dot_v <= 0.0 || n_dot_l <= 0.0 {
        return [0.0; 3];
    }
    let distribution = ggx_distribution(n_dot_h, alpha);
    let geometry = smith_g2(n_dot_v, n_dot_l, alpha);
    let fresnel = schlick(f0, v_dot_h);
    let mut out = [0.0f64; 3];
    for (channel, slot) in out.iter_mut().enumerate() {
        let brdf = distribution * geometry * fresnel[channel] / (4.0 * n_dot_v * n_dot_l);
        *slot = brdf * n_dot_l / (probability * pdf);
    }
    out
}

/// Cook-Torrance 镜面 BRDF（基底层的 `F0`）：`f = D·G·F / (4·NdotV·NdotL)`。
///
/// 直接光贡献还要乘辐照度（π）与 `NdotL`，乘法在调用处做，方便和漫反射项口径对齐。
fn specular_term(
    material: &SurfaceMaterial,
    normal: Vector3,
    view: Vector3,
    light: Vector3,
) -> [f64; 3] {
    specular_term_with(material.f0(), material.base_alpha(), normal, view, light)
}

/// 同一支 Cook-Torrance（清漆层用 `F0 = 0.04`、自己的粗糙度）。
fn specular_term_with(
    f0: [f64; 3],
    alpha: f64,
    normal: Vector3,
    view: Vector3,
    light: Vector3,
) -> [f64; 3] {
    let n_dot_l = dot(normal, light);
    let n_dot_v = dot(normal, view);
    if n_dot_l <= 0.0 || n_dot_v <= 0.0 {
        return [0.0; 3];
    }
    let Some(half) = normalize(add(view, light)) else {
        return [0.0; 3];
    };
    let n_dot_h = dot(normal, half).clamp(0.0, 1.0);
    let v_dot_h = dot(view, half).clamp(0.0, 1.0);

    let distribution = ggx_distribution(n_dot_h, alpha);
    let geometry = smith_g2(n_dot_v, n_dot_l, alpha);
    let fresnel = schlick(f0, v_dot_h);
    let mut out = [0.0f64; 3];
    for (channel, slot) in out.iter_mut().enumerate() {
        *slot = distribution * geometry * fresnel[channel] / (4.0 * n_dot_v * n_dot_l);
    }
    out
}

/// 在法线周围建一组正交基，返回 `(切线, 副切线)`。
fn basis(normal: Vector3, hint: u32) -> (Vector3, Vector3) {
    let axis = if hint % 2 == 0 {
        Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        }
    } else {
        Vector3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        }
    };
    let tangent = normalize(cross(axis, normal)).unwrap_or(Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    });
    let bitangent = cross(normal, tangent);
    (tangent, bitangent)
}

/// 余弦半球采样（漫反射瓣）。
fn sample_cosine(normal: Vector3, stream: &mut SampleStream, hint: &mut u32) -> Option<Vector3> {
    let [u1, u2] = stream.next_2d();
    let radius = u1.sqrt();
    let phi = 2.0 * PI * u2;
    let (tangent, bitangent) = basis(normal, *hint);
    *hint = hint.wrapping_add(1);
    let local_x = radius * phi.cos();
    let local_y = radius * phi.sin();
    let local_z = (1.0 - u1).max(0.0).sqrt();
    normalize(add(
        add(scale(tangent, local_x), scale(bitangent, local_y)),
        scale(normal, local_z),
    ))
}

/// 一次镜面瓣抽样：反射方向 + 求权重要用的几何量。
#[derive(Clone, Copy, Debug)]
struct SpecularSample {
    /// 反射方向（已归一）。
    direction: Vector3,
    /// `NdotL`。
    n_dot_l: f64,
    /// `NdotH`。
    n_dot_h: f64,
    /// `VdotH`（`V` 是朝外的那侧视线）。
    v_dot_h: f64,
}

/// GGX 半向量抽样后反射（基底镜面瓣 / 清漆瓣共用，`alpha` 由调用方给）。
///
/// 反射方向落到宏观面以下时返回 `None`：该方向上 BSDF 值为 0，路径到此为止（零贡献，
/// 不是丢能量）。
fn sample_specular(
    alpha: f64,
    normal: Vector3,
    incident: Vector3,
    stream: &mut SampleStream,
    hint: &mut u32,
) -> Option<SpecularSample> {
    let [u1, u2] = stream.next_2d();
    let alpha2 = alpha * alpha;
    let phi = 2.0 * PI * u1;
    let cos_theta = ((1.0 - u2) / (1.0 + (alpha2 - 1.0) * u2)).max(0.0).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let (tangent, bitangent) = basis(normal, *hint);
    *hint = hint.wrapping_add(1);
    let half = normalize(add(
        add(
            scale(tangent, sin_theta * phi.cos()),
            scale(bitangent, sin_theta * phi.sin()),
        ),
        scale(normal, cos_theta),
    ))?;
    // 反射：d' = d − 2(d·h)h。
    let reflected = normalize(add(incident, scale(half, -2.0 * dot(incident, half))))?;
    let n_dot_l = dot(normal, reflected);
    if n_dot_l <= 0.0 {
        return None;
    }
    Some(SpecularSample {
        direction: reflected,
        n_dot_l,
        n_dot_h: dot(normal, half).clamp(0.0, 1.0),
        v_dot_h: dot(negate(incident), half).clamp(0.0, 1.0),
    })
}

/// 每个 `(像素, 样本)` 在低差异序列里占用的下标步长（整帧与样本层切片共用同一口径）。
///
/// 单条路径每次弹射最多消耗：选瓣/偏振 2 次、灯采样 `light_samples × (1 + 2 × shadow_taps)`、
/// 透明与轮盘留 4 次余量；样本起点间隔取上界，避免相邻样本的采样流下标重叠。
fn sample_stride(params: &PathParams) -> u64 {
    let bounces = u64::from(params.max_depth().max(1));
    let light_samples = u64::from(params.light_samples().max(1));
    let shadow_taps = u64::from(params.shadow_taps().max(1));
    let per_bounce = 4 + light_samples * (1 + shadow_taps * 2);
    let mut stride = bounces * per_bounce + 2;
    // 采样流是 Halton(base 2, 3)：步长必须与 2、3 都互素，逐样本的 x/y 才铺得开
    // （步长被 3 整除时 y 通道会塌到同一个位段，半透明/轮盘判定失去随机性）。
    while stride % 2 == 0 || stride % 3 == 0 {
        stride += 1;
    }
    stride
}

/// 渲染整帧到一张颜色目标（只吃常量材质通道；场景带贴图 → 显式 `Unsupported`）。
///
/// 分带并行，按带序拼回；同 `(seed, params)` 下线程数不改变任何像素值。
pub fn render(
    scene: &TraceScene,
    camera: &PinholeCamera,
    params: &PathParams,
    extent: Extent2D,
) -> Result<ColorTarget> {
    render_with_sampler(scene, camera, params, extent, None)
}

/// 同 [`render`]，另收调用方注入的 [`TextureSampler`]（材质贴图逐像素采样）。
///
/// 缺注入 / 句柄未登记 / 带贴图的面缺 UV / 法线贴图缺切线基 → 入口显式报 `Unsupported`，
/// 不静默回退常量色。
pub fn render_with_sampler(
    scene: &TraceScene,
    camera: &PinholeCamera,
    params: &PathParams,
    extent: Extent2D,
    sampler: Option<&dyn TextureSampler>,
) -> Result<ColorTarget> {
    params.validate()?;
    validate_textures(scene, sampler)?;
    let mut target = ColorTarget::from_extent(extent)?;
    let width = extent.width as usize;
    let samples = u64::from(params.samples_per_pixel());
    // 每个 (像素, 样本) 分到上界步长个连续下标，弹射之间不重叠，
    // 也不依赖线程切片方式——这是 CPU 基线可被快照比对的前提。
    let stride = sample_stride(params);
    let image_bands = crate::parallel::bands(extent.height, params.band_rows)?;
    let threads = params.worker_count();

    let parts = map_bands(&image_bands, threads, |_, band| {
        let rows = band.len();
        let mut out = vec![0.0f32; rows * width * crate::color::CHANNELS];
        for (offset, y) in band.enumerate() {
            for x in 0..width {
                let pixel = u64::from(y) * u64::from(extent.width) + x as u64;
                let mut sum = [0.0f64; 4];
                for sample in 0..samples {
                    let start = (pixel * samples + sample) * stride;
                    let mut stream = SampleStream::new(params.seed(), start);
                    let [jitter_x, jitter_y] = stream.next_2d();
                    let ray = camera.ray_with_dof(
                        extent,
                        x as f64 + jitter_x,
                        y as f64 + jitter_y,
                        f64::from(params.aperture()),
                        f64::from(params.focus_dist()),
                        &mut stream,
                    );
                    let color = trace_ray_with_sampler(scene, &ray, params, &mut stream, sampler);
                    sum[0] += f64::from(color.r);
                    sum[1] += f64::from(color.g);
                    sum[2] += f64::from(color.b);
                    sum[3] += f64::from(color.a);
                }
                let inverse = 1.0 / samples as f64;
                let at = (offset * width + x) * crate::color::CHANNELS;
                out[at] = (sum[0] * inverse) as f32;
                out[at + 1] = (sum[1] * inverse) as f32;
                out[at + 2] = (sum[2] * inverse) as f32;
                out[at + 3] = (sum[3] * inverse) as f32;
            }
        }
        out
    })?;

    let stitched: Vec<f32> = parts.into_iter().flatten().collect();
    target.replace_rows(&stitched)?;
    Ok(target)
}

/// 只追**一个样本层**的一段行（`rows` 为全局行号 `[start, end)`）：返回该段原始样本颜色 `f32 RGBA`
///（长度 `(end - start) × width × 4`，未除以样本数，由调用方累加 / 求均值）。
///
/// 采样点与 [`render_with_sampler`] 逐位一致：`pixel = y × width + x`，
/// 样本流起点 `(pixel × samples_per_pixel + sample) × (bounces × 2 + 2)`；因此按样本层 / 行片累加
/// 到同一组样本后求均值，与整帧 `render_with_sampler` 同图（仅浮点累加顺序不同）。
/// `params.band_rows` 是片内并行行带高度（切片逐帧调度时传 `1`，让每行都能分到一条线程）。
pub fn render_sample_rows_with_sampler(
    scene: &TraceScene,
    camera: &PinholeCamera,
    params: &PathParams,
    extent: Extent2D,
    sample: u32,
    rows: std::ops::Range<u32>,
    sampler: Option<&dyn TextureSampler>,
) -> Result<Vec<f32>> {
    params.validate()?;
    let samples = params.samples_per_pixel();
    if sample >= samples {
        return Err(SoftError::Unsupported(
            "soft: sample 下标越界（必须 < samples_per_pixel）",
        ));
    }
    if rows.start >= rows.end || rows.end > extent.height {
        return Err(SoftError::Unsupported("soft: 采样行范围越界"));
    }
    validate_textures(scene, sampler)?;
    let width = extent.width as usize;
    let stride = sample_stride(params);
    let relative = crate::parallel::bands(rows.end - rows.start, params.band_rows)?;
    let bands: Vec<std::ops::Range<u32>> = relative
        .into_iter()
        .map(|band| (rows.start + band.start)..(rows.start + band.end))
        .collect();
    let threads = params.worker_count();
    let parts = map_bands(&bands, threads, |_, band| {
        let count = band.len();
        let mut out = vec![0.0f32; count * width * crate::color::CHANNELS];
        for (offset, y) in band.enumerate() {
            for x in 0..width {
                let pixel = u64::from(y) * u64::from(extent.width) + x as u64;
                let start = (pixel * u64::from(samples) + u64::from(sample)) * stride;
                let mut stream = SampleStream::new(params.seed(), start);
                let [jitter_x, jitter_y] = stream.next_2d();
                let ray = camera.ray_with_dof(
                    extent,
                    x as f64 + jitter_x,
                    y as f64 + jitter_y,
                    f64::from(params.aperture()),
                    f64::from(params.focus_dist()),
                    &mut stream,
                );
                let color = trace_ray_with_sampler(scene, &ray, params, &mut stream, sampler);
                let at = (offset * width + x) * crate::color::CHANNELS;
                out[at] = color.r as f32;
                out[at + 1] = color.g as f32;
                out[at + 2] = color.b as f32;
                out[at + 3] = color.a as f32;
            }
        }
        out
    })?;
    let mut stitched =
        Vec::with_capacity((rows.end - rows.start) as usize * width * crate::color::CHANNELS);
    for part in parts {
        stitched.extend_from_slice(&part);
    }
    Ok(stitched)
}

/// 入口校验：场景里存在带贴图的材质时，采样器与所需逐顶点属性必须齐备且句柄可查。
fn validate_textures(scene: &TraceScene, sampler: Option<&dyn TextureSampler>) -> Result<()> {
    for surface in &scene.surfaces {
        let material = &surface.material;
        if !material.has_textures() {
            continue;
        }
        let Some(injected) = sampler else {
            return Err(SoftError::Unsupported(
                "soft: 材质带贴图，需经 render_with_sampler 注入 &dyn TextureSampler（缺注入显式报错）",
            ));
        };
        if surface.uvs.is_none() {
            return Err(SoftError::Unsupported(
                "soft: 带贴图材质的面缺少逐顶点 UV（不伪造 UV）",
            ));
        }
        if material.textures[9].is_some() && surface.tangents.is_none() {
            return Err(SoftError::Unsupported(
                "soft: 法线贴图需要逐顶点切线基，该面没有 tangents（不伪造切线基）",
            ));
        }
        for binding in material.textures.iter().flatten() {
            if !injected.is_bound(binding) {
                return Err(SoftError::Unsupported(
                    "soft: 贴图句柄未登记或已驱逐（TextureSampler 查不到该句柄）",
                ));
            }
        }
    }
    Ok(())
}

fn color_channel(color: &Color4, channel: usize) -> f32 {
    match channel {
        0 => color.r,
        1 => color.g,
        _ => color.b,
    }
}

fn background_channel(lighting: &Lighting, channel: usize) -> f32 {
    color_channel(&lighting.background, channel)
}

fn sub(lhs: Point3D, rhs: Point3D) -> Vector3 {
    geom23_math::mat::sub_point(lhs, rhs)
}

fn add(lhs: Vector3, rhs: Vector3) -> Vector3 {
    geom23_math::mat::add(lhs, rhs)
}

fn add_vec(lhs: Point3D, rhs: Vector3) -> Point3D {
    geom23_math::mat::add_point(lhs, rhs)
}

fn scale(vector: Vector3, factor: f64) -> Vector3 {
    geom23_math::mat::scale(vector, factor)
}

fn negate(vector: Vector3) -> Vector3 {
    Vector3 {
        x: -vector.x,
        y: -vector.y,
        z: -vector.z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lights::{AreaLightKind, LightCone};

    fn extent(width: u32, height: u32) -> Extent2D {
        Extent2D { width, height }
    }

    fn white() -> Color4 {
        Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        }
    }

    fn point(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    /// 正对相机的白色平面（z = −2），覆盖整个 45° 视锥，光从相机方向打过去。
    fn lit_wall() -> TraceScene {
        let wall = Surface::diffuse(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            // 第三点拉到远处的正上方，斜边落在视锥之外，保证任何像素都被这张面盖住。
            point(0.0, 20.0, -2.0),
            white(),
        );
        TraceScene::new(
            vec![wall],
            Lighting {
                direction: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
                ambient: 0.0,
                ..Lighting::default()
            },
        )
    }

    #[test]
    fn default_camera_looks_down_negative_z() {
        let camera = PinholeCamera::default();
        assert!((camera.forward.z + 1.0).abs() < 1e-9);
        assert!((camera.up.y - 1.0).abs() < 1e-9, "+Y 上");
        assert!((camera.right.x - 1.0).abs() < 1e-9, "+X 右");
        let center = camera.ray(extent(1, 1), 0.5, 0.5);
        assert!(center.direction.z < -0.9, "中心射线指向 −Z");
    }

    #[test]
    fn nearest_surface_wins() {
        let mut scene = lit_wall();
        scene.surfaces.push(Surface::new(
            point(-5.0, -5.0, -1.0),
            point(5.0, -5.0, -1.0),
            point(-5.0, 5.0, -1.0),
            SurfaceMaterial::diffuse(Color4::default()),
        ));
        scene.bounds = scene
            .surfaces
            .iter()
            .map(|surface| surface.bounds().unwrap())
            .collect();
        // 派生加速结构必须跟着图元表一起重建（`new` 之后手工塞面只在本测试出现）。
        scene.bvh = Bvh::build(&scene.bounds, Opts::default());
        let ray = Ray3D {
            origin: Point3D::default(),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        };
        let hit = scene.hit(&ray).unwrap();
        assert_eq!(hit.surface, 1, "更近的那张先命中");
        assert!((hit.t - 1.0).abs() < 1e-9);
    }

    #[test]
    fn missing_everything_returns_the_background() {
        let scene = TraceScene::default();
        let ray = Ray3D {
            origin: Point3D::default(),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        };
        assert_eq!(
            trace_ray(&scene, &ray, &PathParams::default()),
            scene.lighting().background
        );
        assert_eq!(scene.hit(&ray), None);
    }

    #[test]
    fn lit_surface_is_brighter_than_the_background() {
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let image = render(&scene, &camera, &PathParams::default(), extent(4, 4)).unwrap();
        let center = image.pixel(2, 2).unwrap();
        assert!(
            (center.r - 1.0).abs() < 1e-6,
            "方向光辐照度取 π 时，白漫反射正对光应为 1.0：{center:?}"
        );
        assert!(
            (center.g - 1.0).abs() < 1e-6 && (center.b - 1.0).abs() < 1e-6,
            "白色材质的 RGB 应同时达到能量锚点：{center:?}"
        );
        assert_eq!(center.a, 1.0);
    }

    #[test]
    fn threading_does_not_change_a_single_pixel() {
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let single = PathParams::default()
            .with_samples(4)
            .with_band_rows(2)
            .with_threads(1);
        let parallel = single.with_threads(4);
        let a = render(&scene, &camera, &single, extent(8, 6)).unwrap();
        let b = render(&scene, &camera, &parallel, extent(8, 6)).unwrap();
        assert_eq!(a.texels(), b.texels(), "CPU 基线必须确定性");
    }

    #[test]
    fn zero_depth_renders_pure_background() {
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let params = PathParams::default().with_max_depth(0);
        let image = render(&scene, &camera, &params, extent(2, 2)).unwrap();
        for texel in image.texels().chunks_exact(4) {
            assert_eq!(texel, &[0.0, 0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn invalid_params_are_rejected_before_any_work() {
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let params = PathParams::default().with_samples(0);
        assert!(render(&scene, &camera, &params, extent(2, 2)).is_err());
        assert!(render(&scene, &camera, &PathParams::default(), extent(0, 2)).is_err());
    }

    // ---- 全量能力新增 ----

    /// 面向相机（+Z）的平面，`material` 可控；光照由调用方给。
    fn wall_with_lighting(material: SurfaceMaterial, lighting: Lighting) -> TraceScene {
        TraceScene::new(
            vec![Surface::new(
                point(-10.0, -10.0, -2.0),
                point(10.0, -10.0, -2.0),
                point(0.0, 20.0, -2.0),
                material,
            )],
            lighting,
        )
    }

    /// 单盏白方向光从相机方向打过来、无环境光。
    fn front_light() -> Lighting {
        Lighting {
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            ambient: 0.0,
            ..Lighting::default()
        }
    }

    /// 只有环境光、没有方向光。
    fn ambient_only(ambient: f32) -> Lighting {
        Lighting {
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            color: Color4::default(),
            ambient,
            ..Lighting::default()
        }
    }

    fn wall_with(material: SurfaceMaterial) -> TraceScene {
        wall_with_lighting(material, front_light())
    }

    /// 中心像素的颜色（单样本、无抖动影响）。
    fn center_pixel(scene: &TraceScene, params: &PathParams) -> Color4 {
        let camera = PinholeCamera::default();
        let image = render(scene, &camera, params, extent(1, 1)).unwrap();
        image.pixel(0, 0).unwrap()
    }

    #[test]
    fn material_defaults_match_the_usd_preview_surface() {
        let material = SurfaceMaterial::default();
        assert!(
            (material.base_color.r - 0.18).abs() < 1e-6,
            "USD 默认 0.18 灰"
        );
        assert!((material.roughness - 0.5).abs() < 1e-6);
        assert!((material.clearcoat_roughness - 0.01).abs() < 1e-6);
        assert!(
            (material.occlusion - 1.0).abs() < 1e-6,
            "1 = 环境光完全可见"
        );
        assert!(!material.is_alpha_tested(), "默认不透明不穿透");
    }

    #[test]
    fn material_is_adapted_from_the_contract_preview_inputs() {
        // 注释锚点：谓「规范输入与默认值」的真值在契约，本库只做执行期单向适配。
        let adapted = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs::default())
            .expect("契约默认值必须能被本库适配");
        let ours = SurfaceMaterial::default();
        assert_eq!(adapted, ours, "适配契约默认值必须等于本库默认材质");

        let changed = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs {
            metallic: 0.9,
            roughness: 0.25,
            clearcoat: 0.7,
            opacity: 0.1,
            opacity_threshold: 0.2,
            normal: [0.0, 1.0, 0.0],
            ..PreviewSurfaceInputs::default()
        })
        .unwrap();
        assert!((changed.metallic - 0.9).abs() < 1e-6);
        assert!((changed.roughness - 0.25).abs() < 1e-6);
        assert!((changed.clearcoat - 0.7).abs() < 1e-6);
        assert!(changed.is_alpha_tested(), "opacity 低于阈值即被穿透");
        assert_eq!(changed.normal.map(|n| n.y), Some(1.0), "常量法线要过到着色");
    }

    #[test]
    fn specular_color_and_ior_textures_are_sampled_per_hit() {
        use geom23_contracts::gpu_resource::TextureHandle;
        use geom23_contracts::material::{TextureBinding, TextureChannel};

        struct MirrorSampler;
        impl TextureSampler for MirrorSampler {
            fn sample_binding(&self, binding: &TextureBinding, _uv: [f32; 2]) -> Option<Color4> {
                match binding.texture {
                    TextureHandle(8) => Some(Color4 {
                        r: 0.5,
                        g: 0.25,
                        b: 0.125,
                        a: 1.0,
                    }),
                    TextureHandle(9) => Some(Color4 {
                        r: 1.33,
                        g: 1.33,
                        b: 1.33,
                        a: 1.0,
                    }),
                    _ => None,
                }
            }
            fn is_bound(&self, binding: &TextureBinding) -> bool {
                matches!(binding.texture, TextureHandle(8) | TextureHandle(9))
            }
        }

        let material = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs {
            use_specular_workflow: true,
            specular_color_texture: Some(TextureBinding::rgb(TextureHandle(8))),
            ior_texture: Some(TextureBinding::raw(TextureHandle(9), TextureChannel::R)),
            ..PreviewSurfaceInputs::default()
        })
        .expect("镜面色 / 折射率贴图可适配");
        let resolved = material
            .resolve_at(
                Vector3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                None,
                [0.5, 0.5],
                &MirrorSampler,
            )
            .expect("命中点采样成功");
        assert!((resolved.specular_color.r - 0.5).abs() < 1e-6);
        assert!((resolved.specular_color.g - 0.25).abs() < 1e-6);
        assert!((resolved.ior - 1.33).abs() < 1e-5);
        assert!((resolved.f0()[0] - 0.5).abs() < 1e-6, "逐像素镜面色进入 F0");
    }

    #[test]
    fn specular_ior_and_displacement_channels_shade_and_decode() {
        use geom23_contracts::gpu_resource::TextureHandle;
        use geom23_contracts::material::{TextureBinding, TextureChannel};

        // 12 个可着色通道的贴图绑定收进 `SurfaceMaterial::textures`（逐像素采样）。
        let binding = TextureBinding::raw(TextureHandle(7), TextureChannel::G);
        let textured = PreviewSurfaceInputs {
            roughness_texture: Some(binding),
            specular_color_texture: Some(TextureBinding::rgb(TextureHandle(8))),
            ior_texture: Some(TextureBinding::raw(TextureHandle(9), TextureChannel::R)),
            ..PreviewSurfaceInputs::default()
        };
        let adapted =
            SurfaceMaterial::from_preview_inputs(&textured).expect("镜面色 / 折射率贴图可被适配");
        assert!(adapted.has_textures());
        assert_eq!(adapted.textures[3], Some(binding));
        assert!(adapted.textures[10].is_some() && adapted.textures[11].is_some());

        // 置换（displacement）：常量向量 + 槽 12 贴图可适配；命中时贴图解码 (r,g,b)·2−1 叠加进常量。
        let displaced = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs {
            displacement_texture: Some(TextureBinding::raw(TextureHandle(10), TextureChannel::R)),
            displacement: [0.0, 0.5, -0.25],
            ..PreviewSurfaceInputs::default()
        })
        .expect("置换常量与贴图可被适配，不再报 Unsupported");
        assert_eq!(displaced.displacement, [0.0, 0.5, -0.25]);
        assert_eq!(
            displaced.textures[12],
            Some(TextureBinding::raw(TextureHandle(10), TextureChannel::R))
        );

        struct DisplacementSampler;
        impl TextureSampler for DisplacementSampler {
            fn sample_binding(&self, _: &TextureBinding, _: [f32; 2]) -> Option<Color4> {
                Some(Color4 {
                    r: 0.75,
                    g: 0.5,
                    b: 0.25,
                    a: 1.0,
                })
            }
            fn is_bound(&self, _: &TextureBinding) -> bool {
                true
            }
        }
        let up = normalize(Vector3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        })
        .unwrap();
        let resolved = displaced
            .resolve_at(up, None, [0.25, 0.75], &DisplacementSampler)
            .expect("置换贴图逐像素采样成功");
        // 贴图 (0.75,0.5,0.25) → (0.5,0,-0.5)；叠加常量 (0,0.5,-0.25) → (0.5,0.5,-0.75)。
        for (got, want) in resolved.displacement.iter().zip([0.5, 0.5, -0.75]) {
            assert!((got - want).abs() < 1e-6, "置换解码：{got} != {want}");
        }

        // ior 参与介质 F0：1.5 → 0.04，1.33 → 0.020。
        let water = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs {
            ior: 1.33,
            ..PreviewSurfaceInputs::default()
        })
        .expect("任意 ior >= 1 可适配");
        assert!((water.f0()[0] - 0.02).abs() < 1e-3, "ior 1.33 的 F0 ≈ 0.02");
        // 旧式镜面工作流：F0 直接取 specularColor，漫反射权重恒为 1。
        let legacy = SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs {
            use_specular_workflow: true,
            specular_color: Color4 {
                r: 0.5,
                g: 0.25,
                b: 0.0,
                a: 1.0,
            },
            metallic: 1.0,
            ..PreviewSurfaceInputs::default()
        })
        .expect("旧式镜面工作流可适配");
        assert!((legacy.f0()[0] - 0.5).abs() < 1e-6 && (legacy.f0()[1] - 0.25).abs() < 1e-6);
        assert!(
            (legacy.diffuse_weight() - 1.0).abs() < 1e-6,
            "镜面工作流不按金属度扣漫反射"
        );
        assert!(
            SurfaceMaterial::from_preview_inputs(&PreviewSurfaceInputs::default())
                .unwrap()
                .f0()
                .iter()
                .all(|f| (f - 0.04).abs() < 1e-6),
            "默认 ior 1.5 仍是 0.04（既有图不变）"
        );
    }

    /// 测试用采样器：句柄 7 固定出纯红（线性），其余句柄查不到。
    struct SolidRedSampler;

    impl TextureSampler for SolidRedSampler {
        fn sample_binding(&self, binding: &TextureBinding, _uv: [f32; 2]) -> Option<Color4> {
            if binding.texture == geom23_contracts::gpu_resource::TextureHandle(7) {
                Some(Color4 {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                })
            } else {
                None
            }
        }

        fn is_bound(&self, binding: &TextureBinding) -> bool {
            binding.texture == geom23_contracts::gpu_resource::TextureHandle(7)
        }
    }

    #[test]
    fn textured_material_needs_an_injected_sampler_and_samples_per_pixel() {
        use geom23_contracts::gpu_resource::TextureHandle;

        let mut material = SurfaceMaterial::diffuse(white());
        material.textures[0] = Some(TextureBinding::rgb(TextureHandle(7)));
        // 挂一张覆盖整个视野的带 UV 的墙。
        let wall = Surface::new(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            material,
        )
        .with_uvs([[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
        let scene = TraceScene::new(vec![wall], front_light());
        let camera = PinholeCamera::default();
        let params = PathParams::default();

        // 不注入采样器 → 显式 Unsupported（不静默回退常量白）。
        assert!(matches!(
            render(&scene, &camera, &params, extent(1, 1)),
            Err(SoftError::Unsupported(_))
        ));
        // 句柄查不到 → 显式 Unsupported。
        struct EmptySampler;
        impl TextureSampler for EmptySampler {
            fn sample_binding(&self, _: &TextureBinding, _: [f32; 2]) -> Option<Color4> {
                None
            }
            fn is_bound(&self, _: &TextureBinding) -> bool {
                false
            }
        }
        assert!(matches!(
            render_with_sampler(&scene, &camera, &params, extent(1, 1), Some(&EmptySampler)),
            Err(SoftError::Unsupported(_))
        ));

        // 注入红贴图 → 像素变红（基础色被逐像素采样替换成贴图值）。
        let image = render_with_sampler(
            &scene,
            &camera,
            &params,
            extent(1, 1),
            Some(&SolidRedSampler),
        )
        .expect("注入采样器后可出图");
        let pixel = image.pixel(0, 0).unwrap();
        assert!(pixel.r > 0.9, "贴图红通道应照到接近 1：{pixel:?}");
        // 漫反射项被贴图替换成纯红；绿蓝只剩介质 F0=0.04 的镜面高光（很小，不是常量白 0.18 灰）。
        assert!(
            pixel.g < 0.05 && pixel.b < 0.05,
            "白色漫反射被贴图替换，仅余镜面项：{pixel:?}"
        );
    }

    #[test]
    fn normal_map_without_tangents_is_rejected_not_faked() {
        use geom23_contracts::gpu_resource::TextureHandle;

        let mut material = SurfaceMaterial::diffuse(white());
        material.textures[9] = Some(TextureBinding::rgb(TextureHandle(7)));
        // 有 UV 但没有逐顶点切线基。
        let wall = Surface::new(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            material,
        )
        .with_uvs([[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
        let scene = TraceScene::new(vec![wall], front_light());
        assert!(matches!(
            render_with_sampler(
                &scene,
                &PinholeCamera::default(),
                &PathParams::default(),
                extent(1, 1),
                Some(&SolidRedSampler)
            ),
            Err(SoftError::Unsupported(_))
        ));
    }

    #[test]
    fn alpha_threshold_makes_the_surface_see_through() {
        // 半透 → 阈值以上被穿透，露出黑色背景（而不是被照亮）。
        let material = SurfaceMaterial {
            base_color: white(),
            opacity: 0.4,
            opacity_threshold: 0.5,
            ..SurfaceMaterial::default()
        };
        let scene = wall_with(material);
        let pixel = center_pixel(&scene, &PathParams::default());
        assert!(pixel.r < 1e-6, "被穿透的像素只剩背景：{pixel:?}");

        // 关掉阈值（置 0）后同一材质重新被照亮。
        let opaque = SurfaceMaterial {
            opacity_threshold: 0.0,
            ..material
        };
        let pixel = center_pixel(&wall_with(opaque), &PathParams::default());
        assert!(pixel.r > 0.5, "阈值关掉后正常着色：{pixel:?}");
    }

    #[test]
    fn emissive_material_lights_up_without_any_light() {
        let material = SurfaceMaterial::emissive(Color4 {
            r: 0.4,
            g: 0.1,
            b: 0.0,
            a: 1.0,
        });
        // 关掉方向光与环境项，剩下的只能是自发光。
        let scene = wall_with_lighting(material, ambient_only(0.0));
        let pixel = center_pixel(&scene, &PathParams::default());
        assert!((pixel.r - 0.4).abs() < 1e-5, "自发光直接进结果：{pixel:?}");
        assert!(pixel.g < pixel.r);
    }

    #[test]
    fn occlusion_dims_the_ambient_term_only() {
        let params = PathParams::default().with_max_depth(1);
        let open = SurfaceMaterial {
            base_color: white(),
            occlusion: 1.0,
            ..SurfaceMaterial::default()
        };
        let closed = SurfaceMaterial {
            occlusion: 0.0,
            ..open
        };
        let lit = center_pixel(&wall_with_lighting(open, ambient_only(0.5)), &params);
        let dark = center_pixel(&wall_with_lighting(closed, ambient_only(0.5)), &params);
        assert!(lit.r > dark.r, "遮蔽后环境项必须变暗：{lit:?} vs {dark:?}");
        assert!((lit.r - 0.5).abs() < 1e-5, "ambient 0.5 × 白面 = 0.5");
        assert!(dark.r < 1e-6);
    }

    #[test]
    fn metallic_surface_loses_the_diffuse_lobe() {
        let params = PathParams::default().with_max_depth(1);
        // 只看环境项：金属没有漫反射环境项，介质有。
        let diffuse = center_pixel(
            &wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.5)),
            &params,
        );
        let metal = center_pixel(
            &wall_with_lighting(SurfaceMaterial::metal(white(), 0.4), ambient_only(0.5)),
            &params,
        );
        assert!(
            (diffuse.r - 0.5).abs() < 1e-5,
            "白漫反射吃满环境项：{diffuse:?}"
        );
        assert!(metal.r < 1e-6, "纯金属没有漫反射瓣：{metal:?}");
    }

    #[test]
    fn occluded_detects_a_blocker_and_clears_without_one() {
        // 射线朝 +Z 打：墙在 z = −2（背后），所以「只有墙」时不应判遮挡。
        let wall = wall_surface(SurfaceMaterial::default());
        let ray = Ray3D {
            origin: point(0.0, 0.0, 0.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        };
        let open = TraceScene::new(vec![wall], Lighting::default());
        assert!(!open.occluded(&ray, 1.0e-4), "背后那面墙挡不到这条射线");

        let blocker = Surface::diffuse(
            point(-1.0, -1.0, 1.0),
            point(1.0, -1.0, 1.0),
            point(-1.0, 1.0, 1.0),
            white(),
        );
        let blocked = TraceScene::new(vec![wall, blocker], Lighting::default());
        assert!(blocked.occluded(&ray, 1.0e-4), "中间的板必须挡住");
        // 墙本身在自己方向上当然也挡：换 −Z 方向即可验到。
        let into_wall = Ray3D {
            origin: point(0.0, 0.0, 0.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        };
        assert!(open.occluded(&into_wall, 1.0e-4));
    }

    fn wall_surface(material: SurfaceMaterial) -> Surface {
        Surface::new(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            material,
        )
    }

    #[test]
    fn shadow_ray_blocks_the_direct_term() {
        let params = PathParams::default().with_max_depth(1);
        // 光从左前方打来；墙面法线 +Z，中间挡一块贴在墙前的板。
        let lighting = Lighting {
            direction: Vector3 {
                x: -1.0,
                y: 0.0,
                z: 1.0,
            },
            ambient: 0.0,
            ..Lighting::default()
        };
        let wall = Surface::diffuse(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            white(),
        );
        let open = TraceScene::new(vec![wall], lighting.clone());
        // 光路起点在墙上，沿 (−1,0,1) 走；把板放在光路「后方」（z 更大），不挡相机但挡光。
        let blocker = Surface::diffuse(
            point(-9.0, -9.0, 1.0),
            point(-1.0, -9.0, 1.0),
            point(-9.0, 9.0, 1.0),
            white(),
        );
        let blocked = TraceScene::new(vec![wall, blocker], lighting);
        let a = center_pixel(&open, &params);
        let b = center_pixel(&blocked, &params);
        assert!(a.r > 0.5, "无遮挡时墙被照亮：{a:?}");
        assert!(b.r < a.r * 1.001, "遮挡后不能更亮：{b:?} vs {a:?}");
    }

    #[test]
    fn multi_bounce_carries_light_around_a_corner() {
        // 相机从上方俯视白色地板（y = 0，法线朝上），发光顶棚在 y = 6。
        // 深度 1 时地板拿不到任何直射光（方向光关掉），深度 3 时弹射一次就能吃到顶棚自发光。
        let emitter = SurfaceMaterial::emissive(Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        });
        let scene = TraceScene::new(
            vec![
                Surface::diffuse(
                    point(-10.0, 0.0, -10.0),
                    point(10.0, 0.0, -10.0),
                    point(0.0, 0.0, 10.0),
                    white(),
                ),
                Surface::new(
                    point(-10.0, 6.0, -10.0),
                    point(10.0, 6.0, -10.0),
                    point(0.0, 6.0, 10.0),
                    emitter,
                ),
            ],
            Lighting {
                direction: Vector3 {
                    x: 0.0,
                    y: -1.0,
                    z: 0.0,
                },
                ambient: 0.0,
                color: Color4::default(), // 只有自发光，没有方向光
                ..Lighting::default()
            },
        );
        let camera = PinholeCamera::new(
            point(0.0, 3.0, 0.0),
            Vector3 {
                x: 0.0,
                y: -1.0,
                z: 0.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            45.0,
        );
        let single = PathParams::default().with_samples(16).with_max_depth(1);
        let deep = single.with_max_depth(3);
        let a = render(&scene, &camera, &single, extent(1, 1))
            .unwrap()
            .pixel(0, 0)
            .unwrap();
        let b = render(&scene, &camera, &deep, extent(1, 1))
            .unwrap()
            .pixel(0, 0)
            .unwrap();
        assert!(a.r < 1e-6, "深度 1 时地板没有任何光源：{a:?}");
        assert!(
            b.r > 0.1,
            "深度 3 必须把顶棚的光弹过来（实测约 0.375 = 6/16 条路径命中顶棚）：{b:?}"
        );
    }

    #[test]
    fn russian_roulette_keeps_the_image_deterministic() {
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let params = PathParams::default()
            .with_samples(2)
            .with_max_depth(4)
            .with_roulette_start(1)
            .with_band_rows(2)
            .with_threads(2);
        let a = render(&scene, &camera, &params, extent(4, 4)).unwrap();
        let b = render(&scene, &camera, &params, extent(4, 4)).unwrap();
        assert_eq!(a.texels(), b.texels(), "轮盘必须是确定性的");
    }

    #[test]
    fn batches_of_samples_have_distinct_streams() {
        // 同像素的多个样本必须用不同起点：拿两条起点不同的流，抖动与弹射方向都得不一样。
        let mut first = SampleStream::new(0, 0);
        let mut second = SampleStream::new(0, 8);
        let a = first.next_2d();
        let b = second.next_2d();
        assert_ne!(a, b, "不同样本号必须给出不同点");
    }

    #[test]
    fn deep_paths_are_thread_invariant() {
        // 多次弹射 + 俄罗斯轮盘下，线程切片方式仍不得影响任何像素值。
        let scene = lit_wall();
        let camera = PinholeCamera::default();
        let base = PathParams::default()
            .with_samples(4)
            .with_max_depth(4)
            .with_roulette_start(2)
            .with_band_rows(1)
            .with_threads(1);
        let parallel = base.with_threads(3);
        let a = render(&scene, &camera, &base, extent(4, 4)).unwrap();
        let b = render(&scene, &camera, &parallel, extent(4, 4)).unwrap();
        assert_eq!(a.texels(), b.texels(), "深度 4 的路径也必须逐位一致");
    }

    #[test]
    fn material_normal_overrides_the_geometric_one() {
        let geometric = Surface::diffuse(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            white(),
        );
        assert!(
            (geometric.normal().unwrap().z - 1.0).abs() < 1e-6,
            "几何法线 +Z"
        );

        let mut flipped = geometric;
        flipped.material.normal = Some(Vector3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        });
        assert!((flipped.shading_normal().unwrap().z + 1.0).abs() < 1e-6);
        // 光从 +Z 打来，法线朝 −Z 后 NdotL <= 0，直接光应当归零。
        let params = PathParams::default().with_max_depth(1);
        let scene = TraceScene::new(vec![flipped], lit_wall().lighting);
        let pixel = center_pixel(&scene, &params);
        assert!(pixel.r < 1e-6, "背面不吃直接光：{pixel:?}");
    }

    #[test]
    fn vertex_normals_are_interpolated_by_barycentric_weights() {
        let flat = Surface::diffuse(
            point(-10.0, -10.0, -2.0),
            point(10.0, -10.0, -2.0),
            point(0.0, 20.0, -2.0),
            white(),
        );
        let smooth = flat.with_normals([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        // 重心 (0.5, 0.5, 0)：两条法线等权加权 → (0.5, 0, 0.5) 归一化 → (√½, 0, √½)。
        let normal = smooth.normal_at([0.5, 0.5, 0.0]).expect("有顶点法线");
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert!((normal.x - half).abs() < 1e-9, "{normal:?}");
        assert!(normal.y.abs() < 1e-9);
        assert!((normal.z - half).abs() < 1e-9);
        // 材质给常量法线时仍以材质为准（顶点法线不覆盖作者意图）。
        let mut overridden = smooth;
        overridden.material.normal = Some(Vector3 {
            x: 0.0,
            y: -1.0,
            z: 0.0,
        });
        let normal = overridden.shading_normal_at([0.5, 0.5, 0.0]).unwrap();
        assert!((normal.y + 1.0).abs() < 1e-9, "{normal:?}");
        // 没有顶点法线 → 几何面法线（平面着色）。
        let normal = flat.normal_at([0.5, 0.5, 0.0]).expect("几何法线");
        assert!((normal.z - 1.0).abs() < 1e-9);
        // 顶点法线等权相消（退化）→ 退回几何面法线，不返回 NaN。
        let degenerate = flat.with_normals([[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, 0.0, 1.0]]);
        let normal = degenerate.normal_at([0.5, 0.5, 0.0]).expect("退回几何法线");
        assert!((normal.z - 1.0).abs() < 1e-9);
    }

    #[test]
    fn surface_bounds_match_the_triangle() {
        let surface = wall_surface(SurfaceMaterial::default());
        let bounds = surface.bounds().unwrap();
        assert!((bounds.min.z + 2.0).abs() < 1e-9);
        assert!((bounds.max.z + 2.0).abs() < 1e-9);
        assert!((bounds.min.x + 10.0).abs() < 1e-9);
        let scene = TraceScene::new(vec![surface], Lighting::default());
        assert_eq!(scene.surface_bounds().len(), 1);
    }

    // ---- BVH 候选集接入（看板 `## geom23_soft · Bvh 候选查询` 裁定落地） ----

    /// 朝向 −Z 取最近命中的射线（从 z = 0 上的 `(-0.25, -0.25)` 出发）。
    fn forward_ray() -> Ray3D {
        Ray3D {
            origin: point(-0.25, -0.25, 0.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        }
    }

    /// z = 给定平面的 2×2 三角形（x/y ∈ [−1, 1]，覆盖上面那条射线的交点）。
    fn slab(z: f64) -> Surface {
        Surface::diffuse(
            point(-1.0, -1.0, z),
            point(1.0, -1.0, z),
            point(-1.0, 1.0, z),
            white(),
        )
    }

    #[test]
    fn hit_from_walks_bvh_candidates_and_respects_t_min() {
        // 近墙 z = −2（t = 2）、远墙 z = −4（t = 4），下标 0 是远墙、1 是近墙：
        // 最近命中不能靠下标顺序，必须靠候选集给出的距离。
        let scene = TraceScene::new(vec![slab(-4.0), slab(-2.0)], Lighting::default());
        let ray = forward_ray();
        let hit = scene.hit(&ray).unwrap();
        assert_eq!(hit.surface, 1, "最近的是下标 1 的近墙");
        assert!((hit.t - 2.0).abs() < 1e-9);

        // t_min 把近墙的区间剪掉后只剩远墙。
        let behind = scene.hit_from(&ray, 3.0).unwrap();
        assert_eq!(behind.surface, 0);
        assert!((behind.t - 4.0).abs() < 1e-9);

        // t_min 越过两面墙即无候选。
        assert!(scene.hit_from(&ray, 5.0).is_none());
    }

    #[test]
    fn hit_from_breaks_equal_distance_ties_by_lowest_surface_index() {
        // 同一位置叠两颗三角形：候选集按下标升序，平局取最小下标（快照可复现）。
        let scene = TraceScene::new(vec![slab(-2.0), slab(-2.0)], Lighting::default());
        let hit = scene.hit(&forward_ray()).unwrap();
        assert_eq!(hit.surface, 0);
        assert!((hit.t - 2.0).abs() < 1e-9);
    }

    #[test]
    fn occluded_uses_the_same_candidate_range() {
        // 挡板在 z = 1（t = 1）；墙在背后。
        let wall = slab(-2.0);
        let blocker = slab(1.0);
        let scene = TraceScene::new(vec![wall, blocker], Lighting::default());
        let ray = Ray3D {
            origin: point(-0.25, -0.25, 0.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        };
        assert!(scene.occluded(&ray, 0.5), "挡板落在 [0.5, +∞) 内");
        assert!(!scene.occluded(&ray, 1.5), "t_min 越过挡板后必须放行");
        // 只有墙时背面挡不到。
        let open = TraceScene::new(vec![wall], Lighting::default());
        assert!(!open.occluded(&ray, 1.0e-4));
    }

    // ---- 镜面瓣解析权重（看板 `## geom23_soft · 镜面瓣` 裁定落地） ----

    /// 均匀白色环境：背景为白、无方向光、无环境常量。
    fn white_furnace() -> Lighting {
        Lighting {
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            color: Color4::default(),
            ambient: 0.0,
            background: white(),
            ..Lighting::default()
        }
    }

    #[test]
    fn smith_g1_is_one_at_normal_incidence_and_zero_at_the_horizon() {
        for alpha in [0.001, 0.1, 0.5, 1.0] {
            assert!(
                (smith_g1(1.0, alpha) - 1.0).abs() < 1e-12,
                "G1(1) 必须为 1，alpha={alpha}"
            );
            assert_eq!(smith_g1(0.0, alpha), 0.0, "掠射端为 0");
            assert!(smith_g1(0.5, alpha) < 1.0 && smith_g1(0.5, alpha) > 0.0);
        }
    }

    #[test]
    fn scatter_weight_equals_brdf_times_cosine_over_probability_times_pdf() {
        // 一般角度：n = +Z、视线偏 40°、光偏 −25°，半向量按两向量和算。
        let normal = Vector3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        };
        let view = normalize(Vector3 {
            x: 0.643,
            y: 0.0,
            z: 0.766,
        })
        .unwrap();
        let light = normalize(Vector3 {
            x: -0.423,
            y: 0.0,
            z: 0.906,
        })
        .unwrap();
        let half = normalize(add(view, light)).unwrap();
        let alpha = alpha_of(0.4);
        let f0 = [0.04, 0.04, 0.04];
        let probability = 0.37;

        let n_dot_v = dot(normal, view);
        let n_dot_l = dot(normal, light);
        let n_dot_h = dot(normal, half);
        let v_dot_h = dot(view, half);

        let brdf = specular_term_with(f0, alpha, normal, view, light);
        let pdf = ggx_pdf(n_dot_h, v_dot_h, alpha);
        assert!(pdf > 0.0, "该角度下 PDF 必须为正");
        let weight =
            specular_scatter_weight(f0, alpha, n_dot_v, n_dot_l, n_dot_h, v_dot_h, probability);
        for channel in 0..3 {
            let expected = brdf[channel] * n_dot_l / (probability * pdf);
            assert!(
                (weight[channel] - expected).abs() < 1e-12,
                "权重必须等于 f·cosθ/(p·pdf)：{} vs {}",
                weight[channel],
                expected
            );
        }
    }

    #[test]
    fn metal_scatter_weight_uses_base_color_once() {
        // 白炉里 0.5 灰的纯金属：镜面反照率就是 F0 = 0.5，不能变成 0.5² = 0.25。
        let scene = wall_with_lighting(
            SurfaceMaterial::metal(
                Color4 {
                    r: 0.5,
                    g: 0.5,
                    b: 0.5,
                    a: 1.0,
                },
                0.1,
            ),
            white_furnace(),
        );
        let params = PathParams::default().with_samples(64).with_max_depth(2);
        let pixel = center_pixel(&scene, &params);
        assert!(
            (pixel.r - 0.5).abs() < 1e-2,
            "纯金属在均匀环境下的反射必须等于基础色（不是它的平方）：{pixel:?}"
        );
    }

    #[test]
    fn white_metal_reflects_the_furnace_without_gaining_energy() {
        let scene = wall_with_lighting(SurfaceMaterial::metal(white(), 0.2), white_furnace());
        let params = PathParams::default().with_samples(64).with_max_depth(2);
        let pixel = center_pixel(&scene, &params);
        assert!(
            pixel.r <= 1.0 + 1e-6 && pixel.r > 0.9,
            "白色金属的白炉结果须落在 1.0 之内且接近 1：{pixel:?}"
        );
    }

    #[test]
    fn lobe_probabilities_partition_the_unit_interval() {
        let dielectric = SurfaceMaterial::default();
        let p = dielectric.lobe_probabilities();
        assert_eq!(p.coat, 0.0);
        assert!((p.coat + p.specular + p.diffuse - 1.0).abs() < 1e-12);
        assert!((p.specular - 0.04).abs() < 1e-12, "介质按平均菲涅耳取 4%");

        let metal = SurfaceMaterial::metal(white(), 0.3).lobe_probabilities();
        assert!((metal.specular - 1.0).abs() < 1e-12, "纯金属只有镜面瓣");
        assert_eq!(metal.diffuse, 0.0, "金属没有漫反射瓣");

        let coated = SurfaceMaterial {
            clearcoat: 1.0,
            ..SurfaceMaterial::default()
        }
        .lobe_probabilities();
        assert_eq!(coated.coat, 1.0, "清漆拉满时只抽清漆瓣");
        assert_eq!(coated.specular + coated.diffuse, 0.0);
    }

    #[test]
    fn clearcoat_transmission_keeps_energy_for_the_base_layer() {
        let uncoated = SurfaceMaterial::default();
        assert!((uncoated.coat_transmission(1.0) - 1.0).abs() < 1e-12);

        let coated = SurfaceMaterial {
            clearcoat: 1.0,
            ..SurfaceMaterial::default()
        };
        // 正入射：清漆反射 0.04，基底层拿到 0.96；掠射端反射更多。
        assert!((coated.coat_transmission(1.0) - 0.96).abs() < 1e-12);
        assert!(coated.coat_transmission(0.0) < coated.coat_transmission(1.0));
    }

    #[test]
    fn clearcoat_takes_direct_energy_from_the_base_diffuse_term() {
        let params = PathParams::default().with_max_depth(1);
        let bare = SurfaceMaterial {
            base_color: Color4 {
                r: 0.5,
                g: 0.5,
                b: 0.5,
                a: 1.0,
            },
            roughness: 1.0,
            ..SurfaceMaterial::default()
        };
        // 清漆粗糙度拉满，让清漆镜面摊开成小量，直射项只剩被扣过的漫反射。
        let coated = SurfaceMaterial {
            clearcoat: 1.0,
            clearcoat_roughness: 1.0,
            ..bare
        };
        let plain = center_pixel(&wall_with(bare), &params);
        let with_coat = center_pixel(&wall_with(coated), &params);
        assert!(
            with_coat.r < plain.r,
            "清漆反射掉的那份能量不能再算给基底层：{with_coat:?} vs {plain:?}"
        );
        assert!(
            with_coat.r > 0.49 && with_coat.r < 0.505,
            "正入射时基底层该拿到 0.5×0.96 再叠一点清漆镜面：{with_coat:?}"
        );
    }

    #[test]
    fn reference_snapshot_is_stable() {
        // 参考快照：俯视地板 + 自发光顶棚（同 multi_bounce 场景），8 spp、6×6、单线程。
        // GPU 内核对齐同一套权重后必须逐位复现这个摘要（看板「镜面瓣」裁定的回归要求）。
        let scene = multi_bounce_scene();
        let camera = floor_camera();
        let params = PathParams::default()
            .with_samples(8)
            .with_max_depth(3)
            .with_band_rows(1)
            .with_threads(1);
        let image = render(&scene, &camera, &params, extent(6, 6)).unwrap();
        assert_eq!(digest(image.texels()), DIGEST, "CPU 基线快照被改动");
    }

    #[test]
    fn oblique_light_is_not_self_shadowed() {
        // 口径冻结（`软光栅.md` §5.7）里「阴影偏移」这一项的可观测判据：斜射时若偏移不够，
        // 阴影射线在出发面上自交，直接光会被自己挡掉（中心像素掉到接近 0，只剩镜面项）。
        let scene = wall_with_lighting(
            SurfaceMaterial {
                base_color: white(),
                roughness: 1.0,
                ..SurfaceMaterial::default()
            },
            Lighting {
                // 朝光方向偏 37°：`NdotL = 0.8`，白色漫反射面该拿 0.8 左右。
                direction: Vector3 {
                    x: 0.6,
                    y: 0.0,
                    z: 0.8,
                },
                ambient: 0.0,
                ..Lighting::default()
            },
        );
        let params = PathParams::default().with_max_depth(1);
        let pixel = center_pixel(&scene, &params);
        assert!(
            pixel.r > 0.7 && pixel.r < 0.95,
            "斜射 0.8 的入射余弦不该被自阴影吃掉：{pixel:?}"
        );
    }

    #[test]
    fn russian_roulette_keeps_the_mean_unbiased() {
        // 同一场景、同一参数，只切换轮盘起点：终止概率与「吞吐除存活率」必须互相抵消，
        // 均值不许漂（口径冻结 §5.4 / §5.7）；漏掉除法会让开轮盘的一侧整体偏暗。
        let scene = multi_bounce_scene();
        let camera = floor_camera();
        let base = PathParams::default()
            .with_samples(512)
            .with_max_depth(4)
            .with_band_rows(1)
            .with_threads(1);
        let with_roulette = base.with_roulette_start(1);
        let without = base.with_roulette_start(1_000);
        let a = render(&scene, &camera, &with_roulette, extent(3, 3)).unwrap();
        let b = render(&scene, &camera, &without, extent(3, 3)).unwrap();
        let lit = a.pixel(1, 1).unwrap();
        let reference = b.pixel(1, 1).unwrap();
        assert!(
            reference.r > 0.05,
            "对照组必须有光，否则这条断言没意义：{reference:?}"
        );
        assert!(
            (lit.r - reference.r).abs() < 0.05,
            "轮盘不许改变均值：{} vs {}",
            lit.r,
            reference.r
        );
    }

    fn multi_bounce_scene() -> TraceScene {
        let emitter = SurfaceMaterial::emissive(white());
        TraceScene::new(
            vec![
                Surface::diffuse(
                    point(-10.0, 0.0, -10.0),
                    point(10.0, 0.0, -10.0),
                    point(0.0, 0.0, 10.0),
                    white(),
                ),
                Surface::new(
                    point(-10.0, 6.0, -10.0),
                    point(10.0, 6.0, -10.0),
                    point(0.0, 6.0, 10.0),
                    emitter,
                ),
            ],
            Lighting {
                direction: Vector3 {
                    x: 0.0,
                    y: -1.0,
                    z: 0.0,
                },
                ambient: 0.0,
                color: Color4::default(),
                background: Color4::default(),
                ..Lighting::default()
            },
        )
    }

    fn floor_camera() -> PinholeCamera {
        PinholeCamera::new(
            point(0.0, 3.0, 0.0),
            Vector3 {
                x: 0.0,
                y: -1.0,
                z: 0.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            45.0,
        )
    }

    /// 逐位摘要（FNV-1a over 像素位模式）：锁 CPU 基线回归用。
    fn digest(texels: &[f32]) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for value in texels {
            for byte in value.to_bits().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    /// FNV-1a 逐位摘要（`软光栅.md` §5.5 的参考快照常量）。
    const DIGEST: u64 = 0xD5B2_10B5_2884_BEF2;

    /// z = −1 上的直角三角形，UV 按 A(0,0) / B(1,0) / C(0,1) 给。
    fn uv_triangle(uvs: bool) -> Surface {
        let surface = Surface::new(
            point(0.0, 0.0, -1.0),
            point(1.0, 0.0, -1.0),
            point(0.0, 1.0, -1.0),
            SurfaceMaterial::diffuse(white()),
        );
        if uvs {
            surface.with_uvs([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])
        } else {
            surface
        }
    }

    fn toward_negative_z(x: f64, y: f64) -> Ray3D {
        Ray3D {
            origin: point(x, y, 0.0),
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
        }
    }

    #[test]
    fn uv_is_interpolated_with_the_barycentric_weights_of_the_hit() {
        // 重心处命中：三个顶点等权，UV 必然是三个顶点 UV 的平均（A(0,0)+B(1,0)+C(0,1)）/3。
        let scene = TraceScene::new(vec![uv_triangle(true)], Lighting::default());
        let hit = scene
            .hit(&toward_negative_z(1.0 / 3.0, 1.0 / 3.0))
            .expect("打得中");
        assert!(
            (hit.bary[0] + hit.bary[1] + hit.bary[2] - 1.0).abs() < 1e-9,
            "重心坐标之和必须为 1：{:?}",
            hit.bary
        );
        let uv = hit.uv.expect("有 UV 的面必须给出命中 UV");
        assert!(
            (f64::from(uv[0]) - 1.0 / 3.0).abs() < 1e-6,
            "u = 1/3：{uv:?}"
        );
        assert!(
            (f64::from(uv[1]) - 1.0 / 3.0).abs() < 1e-6,
            "v = 1/3：{uv:?}"
        );

        // 靠近 B 顶点（u=1,v=0）再打一发：插值必须真的跟着重心走。
        let near_b = scene
            .hit(&toward_negative_z(0.9, 0.05))
            .expect("B 附近也打得中");
        let uv_b = near_b.uv.expect("有 UV");
        assert!(f64::from(uv_b[0]) > 0.85, "靠近 B 时 u 接近 1：{uv_b:?}");
        assert!(f64::from(uv_b[1]) < 0.1, "靠近 B 时 v 接近 0：{uv_b:?}");
    }

    #[test]
    fn a_surface_without_uvs_reports_no_uv_instead_of_faking_one() {
        let scene = TraceScene::new(vec![uv_triangle(false)], Lighting::default());
        let hit = scene.hit(&toward_negative_z(0.2, 0.2)).expect("打得中");
        assert_eq!(hit.uv, None, "没有 UV 数据就不许编造 (0,0)");
        assert!(hit.bary.iter().all(|weight| weight.is_finite()));
    }

    #[test]
    fn surface_takes_uvs_and_tangents_from_the_contract_triangle_attributes() {
        let attributes = TriangleAttributes {
            positions: vec![
                [[0.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]],
                [[0.0, 0.0, -1.0], [0.0, 1.0, -1.0], [-1.0, 0.0, -1.0]],
            ],
            uvs: Some(vec![
                [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]],
            ]),
            tangents: Some(vec![[[1.0, 0.0, 0.0, 1.0]; 3]; 2]),
        };
        let materials = [SurfaceMaterial::diffuse(white()); 2];
        let surfaces =
            Surface::from_triangle_attributes(&attributes, &materials).expect("数量一致");
        assert_eq!(surfaces.len(), 2, "一颗三角形一个表面");
        assert_eq!(surfaces[0].a, point(0.0, 0.0, -1.0), "位置按 A/B/C 顺序搬");
        assert_eq!(surfaces[0].uvs, Some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]));
        assert_eq!(surfaces[1].uvs, Some([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]]));
        assert_eq!(surfaces[1].tangents, Some([[1.0, 0.0, 0.0, 1.0]; 3]));

        // 属性表与材质表长度不符：显式报错，不截断也不补默认材质。
        let error = Surface::from_triangle_attributes(&attributes, &materials[..1]).unwrap_err();
        assert_eq!(
            error,
            SoftError::Unsupported("soft: 三角形属性数与材质数不一致（拒绝截断或补默认材质）")
        );

        // 契约给 `None` 的通道，到了本层仍是 `None`。
        let plain = TriangleAttributes {
            positions: vec![[[0.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]]],
            uvs: None,
            tangents: None,
        };
        let bare = Surface::from_triangle_attributes(&plain, &materials[..1]).expect("数量一致");
        assert_eq!(bare[0].uvs, None);
        assert_eq!(bare[0].tangents, None);
    }

    #[test]
    fn tangent_interpolation_follows_the_same_barycentric_weights() {
        let surface = Surface::new(
            point(0.0, 0.0, -1.0),
            point(1.0, 0.0, -1.0),
            point(0.0, 1.0, -1.0),
            SurfaceMaterial::diffuse(white()),
        )
        .with_uvs([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])
        .with_tangents([
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, -1.0],
        ]);
        let centroid = [1.0 / 3.0; 3];
        let tangent = surface.tangent_at(centroid).expect("有切线基");
        for axis in 0..3 {
            assert!(
                (f64::from(tangent[axis]) - 1.0 / 3.0).abs() < 1e-6,
                "重心处切线 = 三个顶点切线的平均：{tangent:?}"
            );
        }
        // 手性 w 也按同一组权重插值：1/3 + 1/3 − 1/3 = 1/3。
        assert!((f64::from(tangent[3]) - 1.0 / 3.0).abs() < 1e-6);

        // 没有切线数据的面不编造切线基。
        let bare = Surface::new(
            point(0.0, 0.0, -1.0),
            point(1.0, 0.0, -1.0),
            point(0.0, 1.0, -1.0),
            SurfaceMaterial::diffuse(white()),
        );
        assert_eq!(bare.tangent_at(centroid), None);
    }

    #[test]
    fn extra_directional_lights_add_their_own_contribution() {
        // 主光纯红 0.5 + 附加光纯蓝 0.5，同方向正照白墙：各算各的，相加得红 0.5 / 蓝 0.5。
        let lighting = Lighting {
            direction: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            color: Color4 {
                r: 0.5,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            extra_lights: vec![DirectionalLight {
                direction: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
                color: Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.5,
                    a: 1.0,
                },
            }],
            ambient: 0.0,
            ..Lighting::default()
        };
        let scene = wall_with_lighting(SurfaceMaterial::diffuse(white()), lighting.clone());
        let pixel = center_pixel(&scene, &PathParams::default());
        // 漫反射 + 一点介质镜面（roughness 0.9 的 F0=0.04 高光，约 0.008）：0.5 ± 0.02。
        assert!((pixel.r - 0.5).abs() < 0.02, "主光红：{pixel:?}");
        assert!(pixel.g.abs() < 1e-6);
        assert!((pixel.b - 0.5).abs() < 0.02, "附加光蓝：{pixel:?}");

        // 附加光被背面挡掉（方向朝 −Z，墙法线朝 +Z）：只剩主光。
        let mut blocked = lighting.clone();
        blocked.extra_lights[0].direction = Vector3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let shadowed = wall_with_lighting(SurfaceMaterial::diffuse(white()), blocked);
        let dark = center_pixel(&shadowed, &PathParams::default());
        assert!((dark.r - 0.5).abs() < 0.02);
        assert!(
            dark.b < 0.02,
            "背光附加光不该照到墙上（只剩主光的微小镜面项）：{dark:?}"
        );
    }

    #[test]
    fn partial_opacity_is_stochastically_transparent() {
        // 白墙 opacity 0.5、全正面光、黑背景：不透明是 1.0，半透平均应落在 0.5 附近。
        let mut material = SurfaceMaterial::diffuse(white());
        material.opacity = 0.5;
        assert!(
            !material.is_alpha_tested(),
            "0.5 不低于默认阈值 0，不算 alpha 测试"
        );
        let scene = wall_with_lighting(material, front_light());
        let params = PathParams::default().with_samples(64);
        let pixel = center_pixel(&scene, &params);
        assert!(
            (pixel.r - 0.5).abs() < 0.1,
            "半透 0.5 平均 ≈ 0.5（一半样本命中外壳、一半穿透到黑背景）：{pixel:?}"
        );
        assert!(
            (pixel.g - pixel.r).abs() < 1e-6,
            "同一像素的 RGB 走同一个穿透判定：{pixel:?}"
        );

        // opacity 恒 1：不掷随机、结果与不透明材质一致（仍是 1.0）。
        let opaque = wall_with_lighting(SurfaceMaterial::diffuse(white()), front_light());
        let solid = center_pixel(&opaque, &params);
        assert!(
            (solid.r - 1.0).abs() < 1e-6,
            "不透明不受随机透明影响：{solid:?}"
        );
    }

    #[test]
    fn nee_switch_removes_explicit_direct_light() {
        let scene = wall_with(SurfaceMaterial::diffuse(white()));
        let lit = center_pixel(&scene, &PathParams::default());
        assert!(lit.r > 0.9, "默认 NEE 开：白墙被正面光照亮：{lit:?}");
        let mut off = PathParams::default();
        off.settings.nee = false;
        let dark = center_pixel(&scene, &off);
        assert!(dark.r < 1e-6, "NEE 关掉后方向光直接光为 0：{dark:?}");
    }

    #[test]
    fn diffuse_max_zero_blocks_bounce_paths() {
        let scene = multi_bounce_scene();
        let camera = floor_camera();
        let base = PathParams::default()
            .with_samples(16)
            .with_max_depth(3)
            .with_band_rows(1)
            .with_threads(1);
        let lit = render(&scene, &camera, &base, extent(1, 1))
            .unwrap()
            .pixel(0, 0)
            .unwrap();
        assert!(lit.r > 0.1, "默认允许漫反射续径，顶棚光能弹到地板：{lit:?}");
        let mut blocked = base;
        blocked.settings.diffuse_max = 0;
        let dark = render(&scene, &camera, &blocked, extent(1, 1))
            .unwrap()
            .pixel(0, 0)
            .unwrap();
        assert!(dark.r < 1e-6, "漫反射上限 0 必须切断续径：{dark:?}");
    }

    #[test]
    fn light_samples_and_shadow_taps_keep_direct_light_energy() {
        let scene = wall_with(SurfaceMaterial::diffuse(white()));
        let mut params = PathParams::default();
        params.settings.light_samples = 4;
        params.settings.shadow_taps = 4;
        let pixel = center_pixel(&scene, &params);
        assert!(
            pixel.r > 0.8,
            "多灯光采样 + 多软影 tap 平均后仍应被照亮：{pixel:?}"
        );
    }

    #[test]
    fn aperture_dof_changes_camera_ray_only_when_enabled() {
        let camera = PinholeCamera::default();
        let mut pinhole_stream = SampleStream::new(0, 0);
        let pinhole = camera.ray_with_dof(extent(1, 1), 0.5, 0.5, 0.0, 2.0, &mut pinhole_stream);
        let mut dof_stream = SampleStream::new(0, 0);
        let dof = camera.ray_with_dof(extent(1, 1), 0.5, 0.5, 0.2, 2.0, &mut dof_stream);
        assert!(
            (dof.origin.x - pinhole.origin.x).abs() > 1e-6
                || (dof.origin.y - pinhole.origin.y).abs() > 1e-6,
            "开光圈后镜头原点必须偏移"
        );
        assert!(
            (dof.direction.x - pinhole.direction.x).abs() > 1e-6
                || (dof.direction.y - pinhole.direction.y).abs() > 1e-6,
            "开光圈后射线方向必须朝对焦平面收拢"
        );
        assert_eq!(pinhole_stream.index(), 0, "针孔不消耗景深采样");
        assert_eq!(dof_stream.index(), 1, "开光圈消耗一组 2D 采样");
    }

    fn white_area_color() -> Color4 {
        white()
    }

    #[test]
    fn area_lights_sample_surface_for_nee_and_reject_backside() {
        // 4×4 矩形面光放在墙前 4 m（z=2），发射方向 −Z 正对墙面；墙体漫反射白：
        // 中心辐照度 ≈ A·cosL/d² = 16·1/16 = 1（灯面各采样点 0.54..1），像素被照亮到接近 1。
        let rect = AreaLight {
            kind: AreaLightKind::Rect {
                center: point(0.0, 0.0, 2.0),
                travel: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                width: 4.0,
                height: 4.0,
            },
            color: white_area_color(),
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let params = PathParams::default();
        let lit = wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.0))
            .with_area_lights(vec![rect]);
        let pixel = center_pixel(&lit, &params);
        assert!(pixel.r > 0.5, "矩形面光 NEE 应照亮墙面：{pixel:?}");
        assert!((pixel.g - pixel.r).abs() < 1.0e-6);

        // 圆盘 / 柱面 / 球光同样能作为 NEE 光源照到墙上（形状各自按 V2 口径采样）。
        let disk = AreaLight {
            kind: AreaLightKind::Disk {
                center: point(0.0, 0.0, 2.0),
                travel: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                radius: 2.0,
            },
            color: white_area_color(),
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let disk_scene = wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.0))
            .with_area_lights(vec![disk]);
        assert!(
            center_pixel(&disk_scene, &params).r > 0.3,
            "圆盘面光应照亮墙面"
        );

        let sphere = AreaLight {
            kind: AreaLightKind::Sphere {
                center: point(0.0, 0.0, 2.0),
                radius: 0.35,
                travel: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
            },
            color: white_area_color(),
            diffuse: 1.0,
            specular: 1.0,
            shaping: Some(LightCone::new(60.0)),
        };
        let sphere_scene = wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.0))
            .with_area_lights(vec![sphere]);
        let sphere_pixel = center_pixel(&sphere_scene, &params);
        // 球光 delta 点光：1/d² = 1/16 = 0.0625，加一点镜面。
        assert!(
            (sphere_pixel.r - 0.0625).abs() < 0.02,
            "球光 1/d² 衰减：{sphere_pixel:?}"
        );

        // 矩形面光翻到背面（发射 +Z，背离墙面）：cos_l < 0 采样全部拒绝 → 不亮。
        let back = AreaLight {
            kind: AreaLightKind::Rect {
                center: point(0.0, 0.0, 2.0),
                travel: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
                width: 4.0,
                height: 4.0,
            },
            color: white_area_color(),
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let dark = wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.0))
            .with_area_lights(vec![back]);
        let dark_pixel = center_pixel(&dark, &params);
        assert!(
            dark_pixel.r < 1.0e-6,
            "背面朝墙的面光不该发光：{dark_pixel:?}"
        );
    }

    #[test]
    fn area_light_shadow_ray_stops_at_the_light_distance() {
        // 墙在 z=−2，小矩形灯在 (1,0,2) 发射 −Z；从墙心到灯的连线在 z=−0.5 处 x≈0.375。
        let rect = AreaLight {
            kind: AreaLightKind::Rect {
                center: point(1.0, 0.0, 2.0),
                travel: Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: -1.0,
                },
                width: 0.4,
                height: 0.4,
            },
            color: white_area_color(),
            diffuse: 1.0,
            specular: 1.0,
            shaping: None,
        };
        let params = PathParams::default();
        let mut scene = wall_with_lighting(SurfaceMaterial::diffuse(white()), ambient_only(0.0))
            .with_area_lights(vec![rect]);
        // 遮挡面放在灯与墙之间（z=−0.5），只遮住墙心到灯的连线，不挡相机中心射线（x=0）。
        let blocker = Surface::new(
            point(0.1, -0.6, -0.5),
            point(1.2, -0.6, -0.5),
            point(0.1, 0.6, -0.5),
            SurfaceMaterial::diffuse(Color4::default()),
        );
        scene = TraceScene::new(
            {
                let mut surfaces = scene.surfaces().to_vec();
                surfaces.push(blocker);
                surfaces
            },
            ambient_only(0.0),
        )
        .with_area_lights(vec![rect]);
        let blocked = center_pixel(&scene, &params);
        assert!(
            blocked.r < 1.0e-6,
            "挡在墙与灯之间的面必须投下阴影：{blocked:?}"
        );

        // 遮挡面挪到灯后（z=3）：超出 `dist − 1e-3`，不应算遮挡，墙仍被照亮。
        let behind = Surface::new(
            point(0.0, -3.0, 3.0),
            point(3.0, -3.0, 3.0),
            point(0.0, 3.0, 3.0),
            SurfaceMaterial::diffuse(Color4::default()),
        );
        let beyond = TraceScene::new(
            vec![
                Surface::diffuse(
                    point(-10.0, -10.0, -2.0),
                    point(10.0, -10.0, -2.0),
                    point(0.0, 20.0, -2.0),
                    white(),
                ),
                behind,
            ],
            ambient_only(0.0),
        )
        .with_area_lights(vec![rect]);
        let lit = center_pixel(&beyond, &params);
        // 0.4×0.4 灯面在 ~4.1 m 外的辐照度 ≈ A/d² = 0.16/17 ≈ 0.0094。
        assert!(lit.r > 0.005, "灯后面的遮挡面不该挡住光：{lit:?}");
    }

    #[test]
    fn vertex_colours_interpolate_by_barycentric_and_are_optional() {
        let base = Surface::diffuse(
            point(0.0, 0.0, 0.0),
            point(1.0, 0.0, 0.0),
            point(0.0, 1.0, 0.0),
            white(),
        );
        assert_eq!(
            base.vertex_color_at([1.0, 0.0, 0.0]),
            None,
            "没有顶点色不得伪造"
        );
        let coloured = base.with_vertex_colors([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(
            coloured.vertex_color_at([1.0, 0.0, 0.0]),
            Some([1.0, 0.0, 0.0])
        );
        let mid = coloured.vertex_color_at([0.5, 0.5, 0.0]).unwrap();
        assert!((mid[0] - 0.5).abs() < 1e-6 && (mid[1] - 0.5).abs() < 1e-6 && mid[2].abs() < 1e-6);
        // 重心权重之和 > 1 时结果夹到 0..=1，不把越界颜色带进着色
        let clamped = coloured.vertex_color_at([2.0, 0.0, 0.0]).unwrap();
        assert_eq!(clamped, [1.0, 0.0, 0.0]);
    }
}
