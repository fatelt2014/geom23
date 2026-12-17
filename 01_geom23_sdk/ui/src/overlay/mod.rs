// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 侧 UI 合成通路：把 egui 通路产出的 [`crate::win::bridge::FrameOutput`] 光栅成像素缓冲。
//! 参数和返回：[`Rasterizer`]、[`RgbaBuffer`]、[`TextureRegistry`]。
//! 一般用法：平台层在每帧把 `FrameOutput` 交给光栅器，再把缓冲送上屏；本模块不认识 egui。
//! 约束：UI 像素永远在 CPU 上产生；GPU 命令流里不出现任何 UI 顶点（见 00_doc/00_必读/04_架构与依赖规则.md）。
//! 平台：当前只挂 Windows 后端类型；鸿蒙换 ArkUI 时另接一条中性光栅后端。

pub mod raster;

pub(crate) mod buffer;
pub(crate) mod registry;

pub use buffer::RgbaBuffer;
pub use raster::Rasterizer;
pub use registry::TextureRegistry;
