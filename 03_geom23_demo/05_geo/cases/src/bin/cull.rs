// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**cull 实例级剔除 + 预算**——先视锥剔（喂本帧动画后的世界盒），再按距离累计面数截断；
//!   面板把「视锥剔除」「预算截断」「保留」三项分列，不合并成一句「剔除 N」。
//! 参数和返回：`Pipeline::Cull`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-cull --release`。
//! 用在案例：六管线小案例之一（TOOLKIT `culling` + SDK 决策层）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Cull);
}
