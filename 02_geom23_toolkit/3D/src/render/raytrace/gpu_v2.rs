// USD 符合性待核：未过契约 §21 三闸
//! 是什么：V2 GPU 参数表打包 + SPIR-V 内核产物（球 / 灯 / 四套贴图固定槽位）。
//! 参数和返回：GpuSphere；GpuInput；GpuTable::{new, as_slice, update}；KERNEL_NAME；spv_words()。
//! 一般用法：每帧用 GpuInput（只列本表需要的字段）调 GpuTable::update，再把表交 compute_image。
//! 用在案例：geom23-pipeline 的 raytrace_v2（Vulkan 档）
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d（与 engine 解耦：入参改 `GpuInput` / `GpuSphere`）。
//
// 命名：GpuTable / pack / KERNEL_NAME 为扩展；ImageKernel / GpuViewport::compute_image 来自 SDK（`12` 第一编 §四、`12` 第三编 §十四/§十八）；
// 参数表下标与 `shaders/gen_v2.py` 一一对应，改一边必须同步另一边；
// 公式：内核里的 BRDF / 采样 / 灯光公式与 CPU 积分器同源（SDK brdf.rs / pbr.rs，见 `12` 第三编 §二十五/§二十六）；
// 四套 256² 贴图打包与 256 球 / 8 灯固定槽位为扩展。

use std::sync::Arc;

use geom23_core::math::{Color, Mat4, Rgba, Vec3};
use geom23_render::Sky;
use geom23_render::light::Light;

use crate::render::raytrace::integrator::{ShadeV2, TraceParams};
use geom23_render::material::texture::TextureSet;

/// GPU 参数表所需的一颗解析球；由案例从自己的图元结构映射，toolkit 不依赖 engine。
#[derive(Clone, Copy, Debug)]
pub struct GpuSphere {
    pub center: Vec3,
    pub radius: f32,
    pub diffuse_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub refraction: f32,
    /// 由 SDK `pbr::Material::f0()` 派生好的占位反射率（GPU 只收参数不重算）。
    pub specular_color: [f32; 3],
    pub use_specular_workflow: bool,
    /// 场景声明的贴图集槽位：`-1` = 无贴图；`>= 0` = 贴图资产编号（0 木 / 1 石 / 2 铁锈 / 3 铜锈）。
    pub texture_kind: i32,
}

/// GPU 参数表所需的一只三角（**世界空间**，由调用方按模型阵变换好）。
///
/// 为什么单独一套：GPU 内核的求交是**暴力遍历**（不做 BVH），所以每个图元都得自带
/// 顶点位置与顶点法线；材质跟着图元走（不给「材质表 + 下标」的第二层间接）。
///
/// 口径与 CPU 的 `geometry::Triangle` 一致：法线按重心坐标插值，材质取 `UsdPreviewSurface`
/// 折过来的那几项。
#[derive(Clone, Copy, Debug)]
pub struct GpuTri {
    /// 三个顶点（世界空间）。
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
    /// 三个顶点法线（世界空间，逆转置变换过的）。
    pub na: Vec3,
    pub nb: Vec3,
    pub nc: Vec3,
    /// 线性反照率。
    pub diffuse_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub refraction: f32,
    /// 已派生的占位反射率 `F0`（[`geom23_render::pbr::Material::f0`]）。
    pub f0: [f32; 3],
}

/// GPU 参数表打包所需的帧输入：只取本表用到的字段，避免 toolkit 反向依赖 engine 的 `Input`。
pub struct GpuInput<'a> {
    /// 本帧视图投影矩阵（列主序）。
    pub view_projection: &'a Mat4,
    /// **相机自己的逆视图投影**（列主序）——与 CPU 档用的是**同一个值**
    /// （`Camera::inverse_view_projection()`）。
    ///
    /// 为什么必须共用：以前 GPU 侧另有一份手写的 `invert()`，两套求逆出来的
    /// 相机射线指向不同方向 → 同一场景两档画出**不同的天空**（背景亮度差好几倍，
    /// 而受光表面几乎一致）。一份真值，不搞两套。
    pub inv_view_projection: &'a Mat4,
    /// 天空两端色（场景唯一来源）。
    pub sky: Sky,
    /// 是否有承接面（true 才写地面参数）。
    pub has_ground: bool,
    /// 承接面高度 z。
    pub plane_z: f32,
    /// 承接面基色（sRGB 8bit）。
    pub ground_diffuse_color: Color,
    pub ground_metallic: f32,
    pub ground_roughness: f32,
    pub spheres: &'a [GpuSphere],
    /// 三角网格体（**世界空间**，调用方已按模型阵变换）。
    pub tris: &'a [GpuTri],
    /// 三角网格的 BVH 结点（逃逸索引，免栈遍历）；与 `tris` 同源。
    pub bvh: &'a [crate::render::raytrace::gpu_bvh::GpuBvhNode],
    pub lights: &'a [Light],
}

/// 内核名（管线缓存键）。
pub const KERNEL_NAME: &str = "geom23.raytrace_v2.path";
/// 本地工作组大小（与 `gen_v2.py::LOCAL` 同源）。
pub const LOCAL_SIZE: u32 = 64;

// ── 参数表下标（与 `shaders/gen_v2.py` 同源，改一边必须改另一边）──────────────
pub const P_W: usize = 0;
pub const P_H: usize = 1;
pub const P_INV_VP: usize = 2;
// 19..26 是头槽保留区：旧「太阳兜底」的方向 / 颜色 / 半径三个槽已废，太阳一律走灯表
// （`L_TYPE` / `L_DIR` / `L_COLOR` / `L_PARAM`，半径 = 角直径折半，见 `渲染基本公式.md` §16）。
pub const P_ENV_ON: usize = 26;
pub const P_ENV_STRENGTH: usize = 27;
pub const P_SKY_ZENITH: usize = 28;
pub const P_SKY_HORIZON: usize = 31;
pub const P_EPS: usize = 34;
pub const P_FAR: usize = 35;
pub const P_GROUND_ON: usize = 36;
pub const P_GROUND_Z: usize = 37;
pub const P_GROUND_METALLIC: usize = 38;
pub const P_GROUND_ROUGHNESS: usize = 39;
pub const P_GROUND_BASECOLOR: usize = 40;
pub const P_SEED: usize = 43;
pub const P_MAX_DEPTH: usize = 44;
pub const P_DIFFUSE_MAX: usize = 45;
pub const P_SPECULAR_MAX: usize = 46;
pub const P_RR_START: usize = 47;
pub const P_RR_MIN: usize = 48;
pub const P_RR_MAX: usize = 49;
pub const P_FIREFLY: usize = 50;
pub const P_CLIP: usize = 51;
pub const P_MIS: usize = 52;
pub const P_NEE: usize = 53;
pub const P_DIFFUSE_ON: usize = 54;
pub const P_SPECULAR_ON: usize = 55;
pub const P_TWO_SIDED: usize = 56;
pub const P_SMOOTH_NORMAL: usize = 57;
pub const P_SHADE: usize = 58;
pub const P_APERTURE: usize = 59;
pub const P_FOCUS_DIST: usize = 60;
pub const P_SPHERE_COUNT: usize = 61;
pub const P_LAMP_COUNT: usize = 62;
pub const P_LIGHT_SAMPLES: usize = 63;
pub const P_SHADOW_TAPS: usize = 64;
/// 三角网格体数（网格体进 GPU 内核的 BVH 遍历）。
pub const P_TRI_COUNT: usize = 65;
/// BVH 结点数（0 = 场景里没有网格体）。
pub const P_NODE_COUNT: usize = 66;
pub const HEAD: usize = 72;

pub const SPHERE_BASE: usize = 72;
pub const SPHERE_STRIDE: usize = 16;
pub const SPHERE_SLOTS: usize = 256;
const S_CENTER: usize = 0;
const S_RADIUS: usize = 3;
const S_BASECOLOR: usize = 4;
const S_METALLIC: usize = 7;
const S_ROUGHNESS: usize = 8;
const S_IOR: usize = 9;
const S_TRANSMIT: usize = 10;
const S_TEXKIND: usize = 11;
/// `F0` 占 12..14（第 15 槽空）。
const S_F0: usize = 12;

pub const LAMP_BASE: usize = 4168;
pub const LAMP_STRIDE: usize = 16;
pub const LAMP_SLOTS: usize = 8;
const L_TYPE: usize = 0;
const L_CENTER: usize = 1;
const L_DIR: usize = 4;
const L_COLOR: usize = 7;
const L_PARAM: usize = 10;
const L_PARAM2: usize = 11;
/// USD `inputs:diffuse` 权重（0..1，`L_DIFFUSE` 槽）；内核 NEE/BSDF 对漫反射瓣乘它。
const L_DIFFUSE: usize = 12;
/// USD `inputs:specular` 权重（0..1，`L_SPECULAR` 槽）；内核 NEE/BSDF 对镜面瓣乘它。
const L_SPECULAR: usize = 13;

pub const TEX_SIZE: usize = 256;
const MAP_BC_OFF: usize = 0;
const MAP_MR_OFF: usize = TEX_SIZE * TEX_SIZE * 3;
const MAP_N_OFF: usize = MAP_MR_OFF + TEX_SIZE * TEX_SIZE * 2;
const MAP_AO_OFF: usize = MAP_N_OFF + TEX_SIZE * TEX_SIZE * 3;
const SET_STRIDE: usize = MAP_AO_OFF + TEX_SIZE * TEX_SIZE;
/// GPU 内核固定的贴图槽位数：每槽一套 diffuse_color / metalrough / normal / ao。
pub const TEX_SETS: usize = 4;

/// 三角网格区（**每帧变**）：每只三角 28 个 f32。
///
/// 槽位排布：`a.xyz` / `b.xyz` / `c.xyz` / `na.xyz` / `nb.xyz` / `nc.xyz` /
/// 基色 rgb / metallic / roughness / ior / transmit / `F0` rgb。
pub const TRI_BASE: usize = LAMP_BASE + LAMP_SLOTS * LAMP_STRIDE;
pub const TRI_STRIDE: usize = 28;
pub const TRI_SLOTS: usize = 1024;
const T_A: usize = 0;
const T_B: usize = 3;
const T_C: usize = 6;
const T_NA: usize = 9;
const T_NB: usize = 12;
const T_NC: usize = 15;
const T_BASECOLOR: usize = 18;
const T_METALLIC: usize = 21;
const T_ROUGHNESS: usize = 22;
const T_IOR: usize = 23;
const T_TRANSMIT: usize = 24;
/// 已派生的占位反射率 `F0`（25..27）。
const T_F0: usize = 25;

/// BVH 结点区（贴在三角区之后）：每个结点 16 个 f32。
///
/// 槽位：`bmin.xyz` / `bmax.xyz` / `first`（叶子=第一个三角，内部=第一个孩子）/
/// `count`（叶子=三角个数）/ `escape`（被拒时下一个结点）。
pub const NODE_BASE: usize = TRI_BASE + TRI_SLOTS * TRI_STRIDE;
pub const NODE_STRIDE: usize = 16;
pub const NODE_SLOTS: usize = 1024;
const N_BMIN: usize = 0;
const N_BMAX: usize = 3;
const N_FIRST: usize = 6;
const N_COUNT: usize = 7;
const N_ESCAPE: usize = 8;

/// 贴图区（**不常变**，每帧只上传一次）：4 套 256² 贴图 ≈ 9.4 MB。
///
/// 布局为什么这样排：**每帧变的在前、常驻资产在后**——于是每帧只写前缀
/// （[`PER_FRAME_LEN`] 个 f32 ≈ 181 KB），贴图区留在输入缓冲里不动。
pub const TEX_BASE: usize = NODE_BASE + NODE_SLOTS * NODE_STRIDE;

/// 整张参数表的 f32 长度。
pub const TABLE_LEN: usize = TEX_BASE + TEX_SETS * SET_STRIDE;

/// **每帧要写进输入缓冲的前缀长度**（头槽 + 球 + 灯 + 三角 + 结点）。
///
/// 贴图区（[`TEX_BASE`] 之后那 9.4 MB）不在前缀里：它不常变，上传一次就够。
pub const PER_FRAME_LEN: usize = TEX_BASE;

/// Vulkan 内核（SPIR-V 字表），产物由 `shaders/gen_v2.py` 生成并入库。
pub fn spv_words() -> Vec<u32> {
    static WORDS: &[u8] = include_bytes!("shaders/raytrace_v2.spv");
    WORDS
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().expect("SPIR-V 长度是 4 的倍数")))
        .collect()
}

/// GLES 内核（GLSL ES 3.00 片元源码），与 [`spv_words`] 同源：同一个 `gen_v2.py`
/// 发射的模块经 `spirv.py::build_gles` 转译，参数表按 1024 宽折行读 `u_params` 纹理。
pub fn gles_source() -> &'static str {
    include_str!("shaders/raytrace_v2_gles.glsl")
}

/// 可复用的参数表：贴图块只装一次（构造时），每帧只改表头 / 图元 / 灯区。
pub struct GpuTable {
    buf: Vec<f32>,
}

impl GpuTable {
    /// 预装四套 256² 贴图（diffuse_color / metalrough / normal / ao）。
    pub fn new(textures: &[Arc<TextureSet>]) -> Self {
        let mut me = Self {
            buf: vec![0.0f32; TABLE_LEN],
        };
        me.pack_textures(textures);
        me
    }

    /// 重装贴图块（场景换了一套贴图时调；槽位不够的截断，多出来的槽位清零）。
    ///
    /// 只动贴图区，表头 / 图元 / 灯区保持原样——每帧 `update` 会重写那些。
    pub fn pack_textures(&mut self, textures: &[Arc<TextureSet>]) {
        let buf = &mut self.buf;
        buf[TEX_BASE..].fill(0.0);
        for (k, set) in textures.iter().enumerate().take(TEX_SETS) {
            let base = TEX_BASE + k * SET_STRIDE;
            pack_image(&set.diffuse_color, buf, base + MAP_BC_OFF, 3, |p| {
                [p[0], p[1], p[2]]
            });
            pack_image(&set.metal_rough, buf, base + MAP_MR_OFF, 2, |p| {
                [p[0], p[1]]
            });
            pack_image(&set.normal, buf, base + MAP_N_OFF, 3, |p| {
                [p[0], p[1], p[2]]
            });
            pack_image(&set.occlusion, buf, base + MAP_AO_OFF, 1, |p| [p[0]]);
        }
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.buf
    }

    /// 每帧更新表头 / 球 / 灯区（贴图块不动）。返回 `Err` = 超出固定槽位。
    pub fn update(
        &mut self,
        input: &GpuInput<'_>,
        params: &TraceParams,
        seed: u32,
        w: usize,
        h: usize,
    ) -> Result<(), String> {
        let t = &mut self.buf;
        t[P_W] = w as f32;
        t[P_H] = h as f32;
        // 逆矩阵：直接用相机那一份（与 CPU 档同源），不再自己求一次。
        // 摊成列主序的 16 个 f32（内核按列读 ✓）。
        let m = input.inv_view_projection;
        let mut flat = [0.0f32; 16];
        for (c, col) in m.cols.iter().enumerate() {
            for (r, v) in col.iter().enumerate() {
                flat[c * 4 + r] = *v;
            }
        }
        t[P_INV_VP..P_INV_VP + 16].copy_from_slice(&flat);
        // 环境：天空两端色 + 强度（场景唯一来源 `input.sky`）。
        t[P_ENV_ON] = 1.0;
        t[P_ENV_STRENGTH] = 1.0;
        t[P_SKY_ZENITH..P_SKY_ZENITH + 3].copy_from_slice(&input.sky.zenith);
        t[P_SKY_HORIZON..P_SKY_HORIZON + 3].copy_from_slice(&input.sky.horizon);
        t[P_EPS] = 1.0e-4;
        t[P_FAR] = 1.0e4;
        // 地面。
        let has_ground = input.has_ground;
        t[P_GROUND_ON] = if has_ground { 1.0 } else { 0.0 };
        t[P_GROUND_Z] = input.plane_z;
        t[P_GROUND_METALLIC] = input.ground_metallic.clamp(0.0, 1.0);
        t[P_GROUND_ROUGHNESS] = input.ground_roughness.clamp(0.04, 1.0);
        let lin = Rgba::from_srgb8(input.ground_diffuse_color);
        t[P_GROUND_BASECOLOR] = lin.r;
        t[P_GROUND_BASECOLOR + 1] = lin.g;
        t[P_GROUND_BASECOLOR + 2] = lin.b;
        // 参数。
        t[P_SEED] = seed as f32;
        t[P_MAX_DEPTH] = params.max_depth.max(1) as f32;
        t[P_DIFFUSE_MAX] = params.diffuse_max as f32;
        t[P_SPECULAR_MAX] = params.specular_max as f32;
        t[P_RR_START] = params.rr_start as f32;
        t[P_RR_MIN] = params.rr_min;
        t[P_RR_MAX] = params.rr_max;
        t[P_FIREFLY] = params.firefly;
        t[P_CLIP] = params.clip;
        t[P_MIS] = if params.mis { 1.0 } else { 0.0 };
        t[P_NEE] = if params.nee { 1.0 } else { 0.0 };
        t[P_DIFFUSE_ON] = if params.diffuse_on { 1.0 } else { 0.0 };
        t[P_SPECULAR_ON] = if params.specular_on { 1.0 } else { 0.0 };
        t[P_TWO_SIDED] = if params.two_sided { 1.0 } else { 0.0 };
        t[P_SMOOTH_NORMAL] = if params.smooth_normal { 1.0 } else { 0.0 };
        t[P_SHADE] = match params.shade {
            ShadeV2::Beauty => 0.0,
            ShadeV2::Direct => 1.0,
            ShadeV2::Indirect => 2.0,
            ShadeV2::Albedo => 3.0,
            ShadeV2::Normal => 4.0,
            ShadeV2::Depth => 5.0,
            ShadeV2::Shadow => 6.0,
        };
        t[P_APERTURE] = params.aperture;
        t[P_FOCUS_DIST] = params.focus_dist;
        t[P_LIGHT_SAMPLES] = params.light_samples.max(1) as f32;
        t[P_SHADOW_TAPS] = params.shadow_taps.max(1) as f32;

        // 球：一颗一个槽位（不使用实例）。
        if input.spheres.len() > SPHERE_SLOTS {
            return Err(format!(
                "球数 {} 超过 GPU 参数表槽位 {}",
                input.spheres.len(),
                SPHERE_SLOTS
            ));
        }
        t[P_SPHERE_COUNT] = input.spheres.len() as f32;
        for (i, o) in input.spheres.iter().enumerate() {
            let b = SPHERE_BASE + i * SPHERE_STRIDE;
            // 贴图球：基色/金属度/粗糙度由贴图给，槽位仍写占位（数值字段是兜底材质）。
            let is_tex = o.texture_kind >= 0;
            let material = if is_tex {
                geom23_render::pbr::Material::new([1.0; 3], 0.0, 0.5)
            } else {
                geom23_render::pbr::Material {
                    diffuse_color: o.diffuse_color,
                    metallic: o.metallic,
                    roughness: o.roughness,
                    ior: o.ior,
                    specular_color: o.specular_color,
                    use_specular_workflow: o.use_specular_workflow,
                    refraction: o.refraction,
                }
            }
            .clamped();
            t[b + S_CENTER] = o.center.x;
            t[b + S_CENTER + 1] = o.center.y;
            t[b + S_CENTER + 2] = o.center.z;
            t[b + S_RADIUS] = o.radius.max(0.0);
            t[b + S_BASECOLOR] = material.diffuse_color[0];
            t[b + S_BASECOLOR + 1] = material.diffuse_color[1];
            t[b + S_BASECOLOR + 2] = material.diffuse_color[2];
            t[b + S_METALLIC] = material.metallic;
            t[b + S_ROUGHNESS] = material.roughness.clamp(0.04, 1.0);
            t[b + S_TEXKIND] = if is_tex {
                (o.texture_kind as usize).min(TEX_SETS - 1) as f32
            } else {
                -1.0
            };
            t[b + S_IOR] = material.ior;
            t[b + S_TRANSMIT] = material.refraction;
            let f0 = material.f0();
            t[b + S_F0] = f0[0];
            t[b + S_F0 + 1] = f0[1];
            t[b + S_F0 + 2] = f0[2];
        }

        // 三角网格体：一只一个槽位（顶点位置 + 顶点法线 + 材质）。
        if input.tris.len() > TRI_SLOTS {
            return Err(format!(
                "三角网格数 {} 超过 GPU 参数表槽位 {}",
                input.tris.len(),
                TRI_SLOTS
            ));
        }
        t[P_TRI_COUNT] = input.tris.len() as f32;
        for (i, tri) in input.tris.iter().enumerate() {
            let b = TRI_BASE + i * TRI_STRIDE;
            t[b + T_A] = tri.a.x;
            t[b + T_A + 1] = tri.a.y;
            t[b + T_A + 2] = tri.a.z;
            t[b + T_B] = tri.b.x;
            t[b + T_B + 1] = tri.b.y;
            t[b + T_B + 2] = tri.b.z;
            t[b + T_C] = tri.c.x;
            t[b + T_C + 1] = tri.c.y;
            t[b + T_C + 2] = tri.c.z;
            t[b + T_NA] = tri.na.x;
            t[b + T_NA + 1] = tri.na.y;
            t[b + T_NA + 2] = tri.na.z;
            t[b + T_NB] = tri.nb.x;
            t[b + T_NB + 1] = tri.nb.y;
            t[b + T_NB + 2] = tri.nb.z;
            t[b + T_NC] = tri.nc.x;
            t[b + T_NC + 1] = tri.nc.y;
            t[b + T_NC + 2] = tri.nc.z;
            t[b + T_BASECOLOR] = tri.diffuse_color[0];
            t[b + T_BASECOLOR + 1] = tri.diffuse_color[1];
            t[b + T_BASECOLOR + 2] = tri.diffuse_color[2];
            t[b + T_METALLIC] = tri.metallic.clamp(0.0, 1.0);
            t[b + T_ROUGHNESS] = tri.roughness.clamp(0.04, 1.0);
            t[b + T_IOR] = if tri.ior.is_finite() { tri.ior.max(1.0) } else { 1.0 };
            t[b + T_TRANSMIT] = if tri.refraction.is_finite() { tri.refraction.clamp(0.0, 1.0) } else { 0.0 };
            t[b + T_F0] = tri.f0[0];
            t[b + T_F0 + 1] = tri.f0[1];
            t[b + T_F0 + 2] = tri.f0[2];
        }

        // BVH 结点：逃逸索引遍历（内核里不需要栈）。
        if input.bvh.len() > NODE_SLOTS {
            return Err(format!(
                "BVH 结点数 {} 超过 GPU 参数表槽位 {}",
                input.bvh.len(),
                NODE_SLOTS
            ));
        }
        t[P_NODE_COUNT] = input.bvh.len() as f32;
        for (i, n) in input.bvh.iter().enumerate() {
            let b = NODE_BASE + i * NODE_STRIDE;
            t[b + N_BMIN] = n.bmin[0];
            t[b + N_BMIN + 1] = n.bmin[1];
            t[b + N_BMIN + 2] = n.bmin[2];
            t[b + N_BMAX] = n.bmax[0];
            t[b + N_BMAX + 1] = n.bmax[1];
            t[b + N_BMAX + 2] = n.bmax[2];
            t[b + N_FIRST] = n.first as f32;
            t[b + N_COUNT] = n.count as f32;
            t[b + N_ESCAPE] = n.escape as f32;
        }

        // 灯：SDK Light 折成 4 类记录（与 CPU `Lamp` 同口径）。
        if input.lights.len() > LAMP_SLOTS {
            return Err(format!(
                "灯数 {} 超过 GPU 参数表槽位 {}",
                input.lights.len(),
                LAMP_SLOTS
            ));
        }
        t[P_LAMP_COUNT] = input.lights.len() as f32;
        for (i, light) in input.lights.iter().enumerate() {
            let b = LAMP_BASE + i * LAMP_STRIDE;
            // 灯的颜色 × 强度（与 CPU 侧 `Lamp` 的辐亮度口径一致：颜色线性化后再乘强度）。
            let c = light.color();
            let lin = Rgba::from_srgb8(c);
            let inten = light.intensity();
            let rgb = [lin.r * inten, lin.g * inten, lin.b * inten];
            t[b + L_COLOR] = rgb[0];
            t[b + L_COLOR + 1] = rgb[1];
            t[b + L_COLOR + 2] = rgb[2];
            // USD §10：每盏灯带 `inputs:diffuse` / `inputs:specular`（0..1，默认 1.0）；
            // 与光栅灯表 `GpuLight.diffuse_specular` 同一对权重，`L_DIFFUSE/`L_SPECULAR` 两槽。
            t[b + L_DIFFUSE] = light.diffuse();
            t[b + L_SPECULAR] = light.specular();
            match *light {
                Light::Distant(s) => {
                    let d = s.dir.normalized_or_zero();
                    t[b + L_TYPE] = 0.0;
                    t[b + L_DIR] = d.x;
                    t[b + L_DIR + 1] = d.y;
                    t[b + L_DIR + 2] = d.z;
                    // 太阳视半径走灯表 `L_PARAM`（内核 `sample_lamp`/`lamp_pdf` 读它），
                    // 来源是 `Distant::angle_deg` 折半（与 `Lamp::new` 同一表达式）。
                    t[b + L_PARAM] = s.sun_radius_rad();
                }
                Light::Sphere(s) => {
                    t[b + L_CENTER] = s.center.x;
                    t[b + L_CENTER + 1] = s.center.y;
                    t[b + L_CENTER + 2] = s.center.z;
                    if let Some(sh) = s.shaping {
                        // USD：聚光 = 任意灯 + Shaping（§10.2），核里用 type 2 + 外锥余弦。
                        let d = s.travel.normalized_or_zero();
                        t[b + L_TYPE] = 2.0;
                        t[b + L_DIR] = d.x;
                        t[b + L_DIR + 1] = d.y;
                        t[b + L_DIR + 2] = d.z;
                        t[b + L_PARAM] = sh.cone_angle_deg.max(0.01).to_radians().cos();
                    } else {
                        t[b + L_TYPE] = 1.0;
                    }
                }
                Light::Rect(a) => {
                    // USD：RectLight 沿局部 −Z 发射（`travel`），`width`/`height` 是全长（§10）；
                    // 核按半长参数化，这里各取一半。
                    let n = a.travel.normalized_or_zero();
                    t[b + L_TYPE] = 3.0;
                    t[b + L_CENTER] = a.center.x;
                    t[b + L_CENTER + 1] = a.center.y;
                    t[b + L_CENTER + 2] = a.center.z;
                    t[b + L_DIR] = n.x;
                    t[b + L_DIR + 1] = n.y;
                    t[b + L_DIR + 2] = n.z;
                    t[b + L_PARAM] = (a.width * 0.5).max(1.0e-4);
                    t[b + L_PARAM2] = (a.height * 0.5).max(1.0e-4);
                }
                Light::Disk(a) => {
                    // 核暂以方形面光近似圆盘面光。
                    let n = a.travel.normalized_or_zero();
                    t[b + L_TYPE] = 3.0;
                    t[b + L_CENTER] = a.center.x;
                    t[b + L_CENTER + 1] = a.center.y;
                    t[b + L_CENTER + 2] = a.center.z;
                    t[b + L_DIR] = n.x;
                    t[b + L_DIR + 1] = n.y;
                    t[b + L_DIR + 2] = n.z;
                    let r = a.radius.max(1.0e-4);
                    t[b + L_PARAM] = r;
                    t[b + L_PARAM2] = r;
                }
                Light::Cylinder(a) => {
                    // 柱面灯按**侧面面积**采样（台账「`Cylinder` 灯实为 delta 点光」）：
                    // `L_PARAM = 半径`、`L_PARAM2 = 全长`，轴向取 `travel`（局部 Z），与 CPU `light.rs` 同式。
                    let n = a.travel.normalized_or_zero();
                    t[b + L_TYPE] = 4.0;
                    t[b + L_CENTER] = a.center.x;
                    t[b + L_CENTER + 1] = a.center.y;
                    t[b + L_CENTER + 2] = a.center.z;
                    t[b + L_DIR] = n.x;
                    t[b + L_DIR + 1] = n.y;
                    t[b + L_DIR + 2] = n.z;
                    t[b + L_PARAM] = a.radius.max(1.0e-4);
                    t[b + L_PARAM2] = a.height.max(1.0e-4);
                }
                Light::Dome(_) => continue,
            }
        }
        Ok(())
    }
}

/// 把一张 `Image` 双线性重采样到 256² 并按通道数摊进参数表。
fn pack_image<const C: usize>(
    img: &geom23_render::material::texture::Image,
    buf: &mut [f32],
    base: usize,
    nch: usize,
    pick: impl Fn([f32; 4]) -> [f32; C],
) {
    let exact = img.w == TEX_SIZE && img.h == TEX_SIZE;
    for y in 0..TEX_SIZE {
        for x in 0..TEX_SIZE {
            let px = if exact {
                img.px[y * TEX_SIZE + x]
            } else {
                img.sample([
                    (x as f32 + 0.5) / TEX_SIZE as f32,
                    (y as f32 + 0.5) / TEX_SIZE as f32,
                ])
            };
            let vals = pick(px);
            let o = base + (y * TEX_SIZE + x) * nch;
            for c in 0..C {
                buf[o + c] = vals[c];
            }
        }
    }
}

/// 列主序 4×4 求逆（只给本文件测试里的单位矩阵与自由相机用）；
/// **生产路径不许再调它**：`inv_vp` 一律走 `Camera::inverse_view_projection()`（全仓唯一一份）。
#[cfg(test)]
fn invert(m: &Mat4) -> [f32; 16] {
    let a = &m.cols;
    let f = |r: usize, c: usize| a[c][r];
    let sub = |r0: usize, r1: usize, r2: usize, c0: usize, c1: usize, c2: usize| {
        f(r0, c0) * (f(r1, c1) * f(r2, c2) - f(r1, c2) * f(r2, c1))
            - f(r0, c1) * (f(r1, c0) * f(r2, c2) - f(r1, c2) * f(r2, c0))
            + f(r0, c2) * (f(r1, c0) * f(r2, c1) - f(r1, c1) * f(r2, c0))
    };
    let mut inv = [[0.0f32; 4]; 4];
    inv[0][0] = sub(1, 2, 3, 1, 2, 3);
    inv[0][1] = -sub(0, 2, 3, 1, 2, 3);
    inv[0][2] = sub(0, 1, 3, 1, 2, 3);
    inv[0][3] = -sub(0, 1, 2, 1, 2, 3);
    inv[1][0] = -sub(1, 2, 3, 0, 2, 3);
    inv[1][1] = sub(0, 2, 3, 0, 2, 3);
    inv[1][2] = -sub(0, 1, 3, 0, 2, 3);
    inv[1][3] = sub(0, 1, 2, 0, 2, 3);
    inv[2][0] = sub(1, 2, 3, 0, 1, 3);
    inv[2][1] = -sub(0, 2, 3, 0, 1, 3);
    inv[2][2] = sub(0, 1, 3, 0, 1, 3);
    inv[2][3] = -sub(0, 1, 2, 0, 1, 3);
    inv[3][0] = -sub(1, 2, 3, 0, 1, 2);
    inv[3][1] = sub(0, 2, 3, 0, 1, 2);
    inv[3][2] = -sub(0, 1, 3, 0, 1, 2);
    inv[3][3] = sub(0, 1, 2, 0, 1, 2);
    let det = f(0, 0) * inv[0][0] + f(0, 1) * inv[1][0] + f(0, 2) * inv[2][0] + f(0, 3) * inv[3][0];
    let mut out = [0.0f32; 16];
    if det.abs() < 1.0e-12 {
        out[0] = 1.0;
        out[5] = 1.0;
        out[10] = 1.0;
        out[15] = 1.0;
        return out;
    }
    let d = 1.0 / det;
    for r in 0..4 {
        for c in 0..4 {
            out[c * 4 + r] = inv[r][c] * d;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::raytrace::light::Lamp;

    #[test]
    fn table_length_matches_layout() {
        assert_eq!(TABLE_LEN, TEX_BASE + 4 * SET_STRIDE);
        assert!(SPHERE_BASE + SPHERE_SLOTS * SPHERE_STRIDE <= LAMP_BASE);
        assert!(LAMP_BASE + LAMP_SLOTS * LAMP_STRIDE <= TEX_BASE);
    }

    #[test]
    fn spv_words_are_nonempty_and_aligned() {
        let words = spv_words();
        assert!(words.len() > 100);
        assert_eq!(words[0], 0x0723_0203, "SPIR-V 魔数");
    }

    #[test]
    fn sun_radius_packs_angle_over_two() {
        // 打包入口 `GpuTable::update` 把 `Distant::angle_deg` 折半写进灯表 `L_PARAM`，
        // 内核 `sample_lamp`/`lamp_pdf` 读的就是这个槽；CPU 侧 `Lamp::new` 是同一表达式。
        for angle_deg in [0.53_f32, 2.0] {
            let d = geom23_render::light::Distant {
                angle_deg,
                ..geom23_render::light::Distant::new(
                    Vec3::Z,
                    geom23_core::math::Color::WHITE,
                    1.0,
                )
            };
            let lights = [Light::Distant(d)];
            let identity = Mat4::IDENTITY;
            let input = GpuInput {
                view_projection: &identity,
                inv_view_projection: &identity,
                sky: Sky::DEFAULT,
                has_ground: false,
                plane_z: 0.0,
                ground_diffuse_color: geom23_core::math::Color::WHITE,
                ground_metallic: 0.0,
                ground_roughness: 0.5,
                spheres: &[],
                tris: &[],
                bvh: &[],
                lights: &lights,
            };
            let mut table = GpuTable::new(&[]);
            table
                .update(&input, &TraceParams::default(), 0, 8, 8)
                .expect("只有一盏 Distant，不应超灯槽");
            let expected = angle_deg.to_radians() * 0.5;
            let packed = table.as_slice()[LAMP_BASE + L_PARAM];
            assert!(
                (packed - expected).abs() < 1e-7,
                "angle_deg={angle_deg}：灯表 L_PARAM={packed:.9} ≠ 折半值 {expected:.9}"
            );
            assert!(
                (Lamp::new(Light::Distant(d)).sun_radius - expected).abs() < 1e-7,
                "angle_deg={angle_deg}：Lamp 与打包处不是同一表达式"
            );
        }
    }

    /// 有 Vulkan 的机器上真的把 SPIR-V 内核编起来跑一遍（无 Vulkan 时跳过）。
    /// 8×8 空场景只有天空：验证「产物能过校验、能读回三通道、能出有限能量」。
    #[test]
    fn vulkan_kernel_compiles_and_runs_if_available() {
        use geom23_render::gpu::GpuApi;
        use geom23_render::{GpuViewport, ImageKernel};
        if !GpuViewport::available()[0] {
            return;
        }
        let mut table = GpuTable::new(&[]);
        let t = &mut table.buf;
        t[P_W] = 8.0;
        t[P_H] = 8.0;
        let inv = invert(&Mat4::IDENTITY);
        t[P_INV_VP..P_INV_VP + 16].copy_from_slice(&inv);
        t[P_ENV_ON] = 1.0;
        t[P_ENV_STRENGTH] = 1.0;
        t[P_SKY_ZENITH..P_SKY_ZENITH + 3].copy_from_slice(&[0.1, 0.2, 0.4]);
        t[P_SKY_HORIZON..P_SKY_HORIZON + 3].copy_from_slice(&[0.4, 0.5, 0.6]);
        t[P_EPS] = 1.0e-4;
        t[P_FAR] = 1.0e4;
        t[P_MAX_DEPTH] = 1.0;
        t[P_LIGHT_SAMPLES] = 1.0;
        t[P_SHADOW_TAPS] = 1.0;
        t[P_MIS] = 1.0;
        t[P_NEE] = 1.0;
        t[P_DIFFUSE_ON] = 1.0;
        t[P_SPECULAR_ON] = 1.0;
        t[P_SHADE] = 0.0;
        t[P_GROUND_ON] = 0.0;
        t[P_SPHERE_COUNT] = 0.0;
        t[P_LAMP_COUNT] = 0.0;
        let words = spv_words();
        let mut gpu = GpuViewport::new(8, 8);
        gpu.set_preferred(GpuApi::Vulkan);
        let kernel = ImageKernel {
            name: KERNEL_NAME,
            spv: Some(&words),
            gles: None,
            channels: 3,
        };
        let rgb = gpu
            .compute_image(kernel, table.as_slice(), (8, 8))
            .expect("V2 SPIR-V 内核应在 Vulkan 上编译并派发");
        assert_eq!(rgb.len(), 8 * 8 * 3);
        assert!(
            rgb.iter().all(|v| v.is_finite() && *v >= 0.0),
            "内核输出必须有限非负：{:?}",
            &rgb[..9]
        );
        assert!(
            rgb.iter().sum::<f32>() > 0.0,
            "空场景天空也应有能量"
        );
    }
}