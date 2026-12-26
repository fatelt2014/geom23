//! 3D 软光栅的两套着色方案（按方案分文件，命名区分）：
//!
//! - [`vertex_shaded`]：**逐顶点着色**（Gouraud 口径）——直接光在顶点算好、三角形内插顶点色，
//!   不含贴图 / 逐像素材质 / 阴影射线；
//! - [`pixel_shaded`]：**逐像素着色**（PBR 口径）——逐像素材质求值、贴图采样、阴影射线、
//!   近平面裁剪与遮挡剔除，输出 [`pixel_shaded::EmissiveMask`] 供光晕后处理。
//!
//! 两条链共用本层 `triangle` / `shade` 的基础光栅与混合算子，但入口、选项与适用场景不同；
//! 调用方按模块名显式选择，不再用含糊的 `raster` / `shaded_raster` 别名。

#[path = "common.rs"]
mod common;

#[path = "vertex_shaded.rs"]
pub mod vertex_shaded;

#[path = "pixel_shaded.rs"]
pub mod pixel_shaded;
