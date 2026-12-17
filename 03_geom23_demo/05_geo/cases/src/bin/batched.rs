// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**batched 空间合批**——N 个模型按空间格烘成若干大网格，提交次数从「模型数」降到「块数」。
//!   代价同样展示：合批把顶点烘进世界空间，件级动画必须换成块级动画。
//! 参数和返回：`Pipeline::Batched`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-batched --release`。
//! 用在案例：六管线小案例之一（SDK 提交层 + TOOLKIT `geom::batch`）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Batched);
}
