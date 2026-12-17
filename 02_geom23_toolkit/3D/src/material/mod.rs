// USD 符合性待核：未过契约 §21 三闸
//! 是什么：材质与贴图槽。
//! 参数和返回：Material；MaterialMaps。
//! 一般用法：贴图缺失时退回常量色并记告警。
//! 用在案例：3D 案例 的材质

pub mod pbr;
pub mod sampler;
pub mod texture;
pub mod instance;
pub mod npr;
pub mod splat;
pub mod volume;
