// USD 符合性待核：未过契约 §21 三闸
//! 是什么：FBX 导入导出总入口（ASCII 7.x 与二进制 7.x：几何 + 全局轴/单位 + 材质/贴图/连接）。
//! 参数和返回：import(path)；export(mesh, path)；is_fbx_binary(bytes)。
//! 一般用法：导入按文件头分流 ASCII / 二进制，导出固定写 ASCII 7.x。
//! 用在案例：geom23-demo-model-io
// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `toolkit/` 收入 geom23-3d。

mod binary;
pub mod export;
pub mod import;
