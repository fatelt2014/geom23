// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**instanced 逐模型实例化直绘**——N 个模型、同一份几何、每模型一次提交。
//!   它展示的是「实例化之前」的基线：提交次数 = 模型数，面数不是问题。
//! 参数和返回：`Pipeline::Instanced`；参数走面板或 `GEOM23_CASE_MODELS` / `GEOM23_CASE_TRIS`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-instanced --release`。
//! 用在案例：六管线小案例之一（SDK：提交层）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Instanced);
}
