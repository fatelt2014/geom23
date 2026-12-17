// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**stream 字节预算换入**——按距离排序累计「单模型几何字节」，超出 64 MB 预算的模型
//!   换成最粗档代理；面板报常驻个数、常驻 MB、代理个数。它展示的是「装不下」的处理方式。
//! 参数和返回：`Pipeline::Stream`。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-stream --release`。
//! 用在案例：六管线小案例之一（TOOLKIT `geom::lod` 代理 + 流式口径）。

fn main() {
    geom23_demo_geometry_pipeline::cases::run(geom23_demo_geometry_pipeline::cases::Pipeline::Stream);
}
