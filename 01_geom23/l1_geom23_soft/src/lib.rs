// 代码风格鸿蒙化：模块说明、目录顺序和公开 API 文档按鸿蒙 Rust 工程约定维护。
//! `geom23_soft`：CPU 确定性基线（能力层 `l1_`，设计见 `l1_geom23_soft/软光栅.md`）。
//!
//! # 定位
//!
//! 只回答「不靠 GPU，这一帧的像素是什么颜色」：tile 光栅化 + 路径追踪 + 分带并行。
//! 它是全家族**唯一确定性基准**——三端一致性靠它出的图做快照比对（契约 `image_diff`）。
//! **不负责**：后端协商与图调度（`geom23_render`）、帧循环（`l3_geom23_kernel`）、
//! 场景与图层树（`l2_`）、混合算子全集与滤镜（`geom23_image`）、矩阵与求交原语（`geom23_math`）。
//!
//! # 依赖口径
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `base` 通用量、`pixel` 句柄与描述、`render` 后端契约、`error` |
//! | `geom23_math` | `bvh::Bvh`（零分配 `nearest` / `any` 遍历，迁自 V2 `l0_geom23_core::bvh`）、`bbox::ray_triangle` 求交、`mat::{cross, dot, normalize}` 向量运算 |
//!
//! 零第三方：**不引 `rayon` / `rand`**，并行用 `std::thread::scope`、采样用 `geom23_math::rng::halton`
//! （`00_doc/需求与目标/02_安全性保障.md`）。
//!
//! 错误口径：`Result` 这一名词只在 `geom23_contracts::error` 定义一次，本库对外用
//! [`error::SoftResult`]；crate 内为省字有一条 `pub(crate) use SoftResult as Result`，
//! 不出 crate（看板 `## geom23_contracts` 的 Result 口径裁定）。
//!
//! # 目录（对应 `软光栅.md` 的模块格）
//!
//! 模块格以 `软光栅.md` 为准；设计方案中的「rayon 路径追踪」已修正为
//! `std::thread::scope` 行带并行，零第三方依赖。
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_target` | 颜色目标（线性非预乘 f32）、深度目标 | [`color`] [`depth`] |
//! | `02_tile` | 瓦片划分、三角形分箱 | [`tiling`] [`bin`] |
//! | `03_raster` | 三角形光栅（透视校正 + 背面剔除 + scissor）、覆盖混合、两套着色方案（逐顶点 [`shaded::vertex_shaded`] / 逐像素 [`shaded::pixel_shaded`]）、SSAA 超采样、自发光光晕 | [`triangle`] [`shade`] [`shaded`] [`ssaa`] [`bloom`] |
//! | `04_raytrace` | 光追参数（唯一真值）、采样序列、路径追踪内核、边缘感知降噪 | [`params`] [`sampling`] [`path`] [`denoise`] |
//! | `05_parallel` | 行带切分与作用域线程执行 | [`parallel`] |
//! | `06_device` | CPU 后端（`RenderBackend`）、像素缓冲表 | [`soft_backend`] [`buffers`] |
//!
//! # 实现状态（2026-12-25，第二轮「完成所有模块」后）
//!
//! | 模块 | 状态 | 说明 |
//! | --- | --- | --- |
//! | [`color`] [`depth`] | ✅ | 线性非预乘 f32、深度三档测试，带单测 |
//! | [`tiling`] [`bin`] | ✅ | 蛇形瓦片序、不漏不重、包围盒分箱 |
//! | [`triangle`] [`shade`] | ✅ | 重心光栅 + **透视校正（λ/w 归一）** + **背面剔除（CCW 正面）** + **scissor 裁剪** + 深度测试；`w <= 0` 报 `BehindCamera`，不静默降级 |
//! | [`params`] [`sampling`] [`path`] | ✅ | **材质十通道**、Cook-Torrance 直接光 + 阴影射线、**间接光 `f·cos/(p·pdf)` 解析权重**（GGX 方向 PDF 含 Jacobian、精确 Smith G1/G2、金属 F0 不重复乘 tint、清漆能量扣减）、**多次弹射 + 俄罗斯轮盘**、alpha 穿透、**BVH 加速结构（`geom23_math::bvh::Bvh`，SAH / Median / LBVH + 有序遍历 + 零分配 `nearest` / `any`，同 `t` 平局取最小下标）** + 精确三角求交、Halton 采样、分带并行；**逐顶点 UV/切线槽位 + 命中重心坐标与 UV 插值**（吃契约 `mesh::TriangleAttributes`）；六项渲染口径（辐照度 π / 采样 PDF / 阴影偏移 / 俄罗斯轮盘 / alpha 穿透 / 降噪顺序）冻结在 `软光栅.md` §5.7 |
//! | [`denoise`] | ✅ | 边缘感知双边降噪（空间 × 颜色高斯，alpha 原样保留，单线程确定性） |
//! | [`parallel`] | ✅ | `std::thread::scope` 分带，线程数不改输出（深度 4 也逐位一致） |
//! | [`soft_backend`] [`buffers`] | ✅ | 同步 fence 恒 `Ready`、句柄分配与原生格式导出 |
//!
//! 未接通的入口一律返回 [`error::SoftError::Unsupported`] 并写清口径，**禁止静默降级**。
//!
//! 已知边界（已登记 `00_doc/AI协作/01_协作看板.md` `## geom23_soft`）：逐顶点 UV / 切线槽位与命中
//! UV 插值已按契约 `mesh::TriangleAttributes` 接通（`软光栅.md` §5.1.1）；材质贴图由调用方经
//! `path::render_with_sampler` 注入 `&dyn TextureSampler` 逐像素采样（10 个可着色通道，法线贴图需逐顶点切线基）；`ColorTarget` → `geom23_image::ImageBuffer` 的交接已按看板裁定定为
//! 「本库交 `ColorTarget::texels()` 只读切片、调用方交给 `ImageBuffer::from_texels`」。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

/// crate 内简写：对外一律写 [`error::SoftResult`]，`Result` 这一名词的真值在
/// `geom23_contracts::error`，本条只在本 crate 内可见（看板 `## geom23_contracts` 裁定）。
pub(crate) use error::SoftResult as Result;

#[path = "01_target/01_color.rs"]
pub mod color;
#[path = "01_target/02_depth.rs"]
pub mod depth;

#[path = "02_tile/01_tiling.rs"]
pub mod tiling;
#[path = "02_tile/02_bin.rs"]
pub mod bin;

#[path = "03_raster/01_triangle.rs"]
pub mod triangle;
#[path = "03_raster/02_shade.rs"]
pub mod shade;
#[path = "03_raster/shaded/mod.rs"]
pub mod shaded;
#[path = "03_raster/05_ssaa.rs"]
pub mod ssaa;
#[path = "03_raster/06_bloom.rs"]
pub mod bloom;

#[path = "04_raytrace/01_params.rs"]
pub mod params;
#[path = "04_raytrace/02_sampling.rs"]
pub mod sampling;
#[path = "04_raytrace/03_path.rs"]
pub mod path;
#[path = "04_raytrace/06_lights.rs"]
pub mod lights;
#[path = "04_raytrace/04_denoise.rs"]
pub mod denoise;
#[path = "04_raytrace/05_accumulate.rs"]
pub mod accumulate;

#[path = "05_parallel/01_split.rs"]
pub mod parallel;

#[path = "06_device/01_soft_backend.rs"]
pub mod soft_backend;
#[path = "06_device/02_buffers.rs"]
pub mod buffers;

#[cfg(test)]
mod contract_wiring {
    //! 契约接线证据：CPU 基线必须能当契约的实现方用，签名不许各写一套。

    use geom23_contracts::render::RenderBackend;

    #[test]
    fn cpu_backend_implements_render_backend() {
        fn assert_backend<T: RenderBackend>(_value: &T) {}
        assert_backend(&crate::soft_backend::SoftBackend::new());
    }

    /// CPU 基线自检：一张 4×4 的图，光栅化与路径追踪都能出非空结果。
    #[test]
    fn both_engines_produce_pixels() {
        use crate::color::ColorTarget;
        use crate::depth::{DepthTarget, DepthTest};
        use crate::params::PathParams;
        use crate::path::{render, PinholeCamera, TraceScene};
        use crate::triangle::{rasterize, Triangle};
        use geom23_contracts::base::{Color4, Extent2D};

        let mut target = ColorTarget::new(4, 4).unwrap();
        let mut depth = DepthTarget::new(4, 4).unwrap();
        let white = Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let stats = rasterize(
            &Triangle::with_color([[-1.0, -1.0], [9.0, -1.0], [-1.0, 9.0]], 0.5, white),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        assert_eq!(stats.shaded, 16);

        let traced = render(
            &TraceScene::default(),
            &PinholeCamera::default(),
            &PathParams::default(),
            Extent2D {
                width: 4,
                height: 4,
            },
        )
        .unwrap();
        assert_eq!(traced.texels().len(), 4 * 4 * 4);
    }
}
