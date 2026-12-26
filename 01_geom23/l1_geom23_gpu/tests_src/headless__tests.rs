//! 本文件是 `01_geom23_sdk/gpu/src/headless.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/headless__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

/// 本机没有驱动时 `open` 必须**报错而不是崩**：这条路径不依赖本机装没装 Vulkan。
#[test]
fn open_never_panics_and_reports_cleanly() {
  match super::Headless::open("geom23-headless-test") {
    Ok(headless) => headless.destroy(),
    Err(_) => {}
  }
}
