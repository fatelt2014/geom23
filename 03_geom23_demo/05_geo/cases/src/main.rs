// USD 符合性待核：未过契约 §21 三闸
//! 是什么：独立入口的薄壳——真正的实现在 `lib.rs`（各案例复用同一个 `app()`）。
//! 参数和返回：无；只转发。
//! 一般用法：`cargo run -p geom23-demo-geometry-pipeline --release`。
//! 用在案例：本 crate 自己的快捷方式，逻辑一行都不在这里。

fn main() {
    geom23_demo_geometry_pipeline::run();
}
