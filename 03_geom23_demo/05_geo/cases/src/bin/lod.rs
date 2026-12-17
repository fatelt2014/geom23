// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**lod 屏幕误差选档**——所有模型共享一条 LOD 链，每帧按 `px = r·focal/dist`
//!   为每个模型单独选档；面板报 0/1/2 档各几个、各档面数。
//! 参数和返回：`Pipeline::Lod`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-lod --release`。
//! 用在案例：六管线小案例之一（TOOLKIT `geom::lod` + SDK 选档）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Lod);
}
