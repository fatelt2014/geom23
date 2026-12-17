// USD 符合性待核：未过契约 §21 三闸
//! 是什么：材质公共件：PBR 六通道贴图的采样与程序化生成（木 / 石 / 铁锈 / 铜锈）。
//! 参数和返回：无导出函数；转发 texture::{Image, TextureSet, SurfaceSample, MaterialKind}。
//! 一般用法：材质层统一走 TextureSet::sample(uv) 取五通道，sRGB 与数据图口径只此一份。
//! 用在案例：geom23-pipeline 的 raytrace_v2
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-render。

pub mod fold;
pub mod texture;

pub use fold::folded;
