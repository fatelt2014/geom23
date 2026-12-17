// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OBJ 与 MTL 导入导出总入口。
//! 参数和返回：import(path)；export(mesh, path)。
//! 一般用法：OBJ 只描述几何，材质走占位 MTL；面索引按「位置/UV/法线」三元组去重。
//! 用在案例：geom23-demo-model-io
// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `toolkit/` 收入 geom23-3d。

pub mod export;
pub mod import;
