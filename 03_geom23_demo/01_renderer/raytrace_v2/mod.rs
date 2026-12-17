// USD 符合性待核：未过契约 §21 三闸
//! 光线追踪渲染器 V2 Vulcan（完整路径追踪）—— 案例侧适配层（2026-12-15 20:20 已收编核心）。
//!
//! 核心实现已移入 SDK / toolkit，本目录只保留案例适配：
//! - 可插拔几何 / 材质 / 灯光、场景、积分器、累积器、降噪接口、GPU 表与内核
//!   → `geom23_3d::render::raytrace::{geometry, material, light, scene, integrator, accum, denoise, gpu_v2, shaders}`；
//! - 贴图集与程序化材质 → `geom23_render::material::texture`；网格生成与 GM2M 编解码 → `geom23_render::mesh`；
//! - SPIR-V 生成器唯一一份 → `01_geom23_sdk/gpu/src/shader/spirv.py`。
//!
//! 贴图从哪来：**由案例注入**（`RaytraceV2::with_textures(TextureBank)`），
//!   接口只有一份，在 `crate::texture`（三台渲染器共用）；本目录不再带任何资产文件，
//!   也不再有自己的 `assets.rs` —— 贴图是渲染器的共同输入，不是 V2 的私产。
//!
//! 命名与公式出处：
//! - 材质六通道 diffuse_color / metallic / roughness / normal / ao：SDK pbr::Material.diffuse_color 仅调用处映射；
//! - 渲染器分层 / 契约（Renderer / Out::Takeover / image() / stats()）；
//! - 光传输公式（Cook-Torrance、NEE、MIS、RR、firefly）：唯一 `f_r` 在 SDK `brdf.rs`；
//! - 色彩与线性空间：依据 `10`（入口 `Rgba::from_srgb8`，出口 `to_srgb8`）。
//!
//! # 目录分区（各渲染器目录用同一套）
//!
//! | 文件 | 放什么 |
//! | --- | --- |
//! | `mod.rs` | 本文件：门面（说明 + 子模块声明 + 再导出），不写算法、不下参数 |
//! | `plugin.rs` | 渲染器代码：`Renderer` 契约的十一个方法、`frame`、缓存与降噪器 |
//! | `params.rs` | 暴露参数：`ROWS` + `GROUPS`（V2 自己的口径，不改 V1） |
//! | `bind.rs` | 接入其他 demo：`ID` / `LABEL` / `plugin()` / `describe()` / `keys()` |
//! | `overlay.rs` | 追图**整幅接管**后的 overlay 批次：把手层叠到已算好的图上 |
//!
//! 贴图不在上表：全库唯一入口是 `crate::texture::{TextureBank, read_ppm}`。

pub mod bind;
pub mod overlay;
pub mod params;
pub mod plugin;

pub use bind::{ID, LABEL};
pub use plugin::RaytraceV2;
