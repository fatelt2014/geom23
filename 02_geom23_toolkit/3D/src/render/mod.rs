// USD 符合性待核：未过契约 §21 三闸
//! 是什么：三维渲染提交入口。
//! 参数和返回：collect(scene, camera, culling) -> DrawList；DrawList/RenderItem。
//! 一般用法：每帧收集一次，排序后交给渲染器。
//! 用在案例：`03` 的装配点取本文的阴影贴图与光照贴图（本文不认识渲染器名）

pub mod assemble;
pub mod bounds;
pub mod drawlist;
pub mod grid;
pub mod indirect;
pub mod outline;
pub mod raytrace;
pub mod shadow;
pub mod submit;
pub mod integrators;
