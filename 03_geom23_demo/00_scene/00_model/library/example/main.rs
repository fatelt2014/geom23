// USD 符合性待核：未过契约 §21 三闸
//! 展示场景的可执行入口：一行转给壳（`cargo run -p geom23-demo-light --bin geom23-library-showcase`）。
//!
//! 管什么：只调 `model::library::run()`（`library` 就是本目录，`run` 由 `shell.rs` 出）。
//! 不管什么：窗口、输入、渲染、场景全在 `shell.rs` 与 `showcase.rs`。
//! 朝哪依赖：`geom23_demo_light`（本 crate 的 lib 名）。

fn main() {
    geom23_demo_light::model::library::run();
}
