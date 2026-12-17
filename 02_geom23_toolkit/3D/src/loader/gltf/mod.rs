// USD 符合性待核：未过契约 §21 三闸
//! 是什么：glTF 2.0 导入导出总入口。
//! 参数和返回：import(path)；export(mesh, path)。
//! 一般用法：glTF 与 GLB 共用一套解析；只覆盖首个 primitive 的三角几何。
//! 用在案例：geom23-demo-model-io
// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `toolkit/` 收入 geom23-3d。

pub mod export;
pub mod import;
