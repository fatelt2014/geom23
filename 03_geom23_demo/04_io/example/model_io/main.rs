// USD 符合性待核：未过契约 §21 三闸
//! 是什么：模型导入导出案例的独立入口薄壳——壳在 `mod.rs`，面板数据在 `ui.rs`，
//!   扫目录 / 读写盘在 `files.rs`；本文件只转发 `geom23_demo_model_io::model_io::run()`。
//! 参数和返回：无。
//! 一般用法：`cargo run -p geom23-demo-model-io --bin geom23-demo-model-io --release`；
//!   `GEOM23_WINDOW=WxH` 改窗口（pt），`GEOM23_FRAMES=N` 跑够 N 帧自动退出（冒烟用）。
//!
//! 打包（在项目根 `D:\myproject\geom23_v2` 跑）：
//! `cargo build --offline --release -p geom23-demo-model-io --bin geom23-demo-model-io`
//! → 拷 `target\release\geom23-demo-model-io.exe` 到 `release\`。

fn main() {
    geom23_demo_model_io::model_io::run();
}
