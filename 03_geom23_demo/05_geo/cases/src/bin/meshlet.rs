// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**meshlet 簇级组织**——把共享几何切成 meshlet，按「背面锥 + 包围盒视锥」逐簇判断，
//!   存活的簇用「整份顶点表 + 本簇索引段」提交。默认 4 个 × 25 万面，簇只对首个模型生效，
//!   其余整份提交作对照（同几何的簇可见性乘上实例数会把提交次数抬到「簇 × 实例」）。
//! 参数和返回：`Pipeline::Meshlet`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-meshlet --release`。
//! 用在案例：六管线小案例之一（TOOLKIT `geom::meshlet`）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Meshlet);
}
