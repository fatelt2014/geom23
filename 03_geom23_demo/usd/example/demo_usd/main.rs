// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范小案例的独立入口薄壳——场景真值（USD `Stage`）在相邻的 `mod.rs`，
//!   壳在 `shell.rs`，按键表在 `keys.rs`；本文件只转发 `geom23_demo_usd::demo_usd::run()`。
//! 参数和返回：无。
//! 一般用法：`cargo run -p geom23-demo-usd --bin geom23-demo-usd --release`；
//!   `GEOM23_WINDOW=WxH` 改窗口，`GEOM23_FRAMES=N` 跑够 N 帧自动退出（冒烟用），
//!   `GEOM23_USD_OUT=<路径>` 改启动时导出的 `.usda` 路径。
//!
//! 打包（在项目根 `D:\myproject\geom23_v2` 跑）：
//! `cargo build --offline --release -p geom23-demo-usd --bin geom23-demo-usd --target-dir D:\g23_target`
//! → 拷 `D:\g23_target\release\geom23-demo-usd.exe` 到 `release\`。

fn main() {
    geom23_demo_usd::demo_usd::run();
}
