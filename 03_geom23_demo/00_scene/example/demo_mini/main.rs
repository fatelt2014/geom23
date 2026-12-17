// USD 符合性待核：未过契约 §21 三闸
//! 是什么：最小场景的独立入口薄壳——窗口与画面本体在相邻的 `shell.rs` / `mod.rs`。
//! 参数和返回：无；只转发 `geom23_demo_light::demo_mini::run()`。
//! 一般用法：`cargo run -p geom23-demo-light --bin geom23-demo-mini --release`。
//!
//! 打包（在项目根 `D:\myproject\geom23_v2` 跑，PowerShell）：
//!
//! ```powershell
//! Get-Process geom23-demo-mini -ErrorAction SilentlyContinue | Stop-Process -Force
//! & 'C:\Users\李天\.cargo\bin\cargo.exe' build --offline --release -p geom23-demo-light --bin geom23-demo-mini --target-dir D:\g23_target
//! Copy-Item 'D:\g23_target\release\geom23-demo-mini.exe' release\ -Force
//! Copy-Item 'D:\g23_target\release\geom23-demo-mini.exe' target\release\ -Force
//! ```
//!
//! 产物：`release\geom23-demo-mini.exe`，单文件、不压缩、不签名。

fn main() {
    geom23_demo_light::demo_mini::run();
}
