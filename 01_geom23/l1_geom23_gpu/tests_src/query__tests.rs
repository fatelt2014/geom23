//! 本文件是 `01_geom23_sdk/gpu/src/query.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/query__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn ticks_to_ns_matches_period_and_rejects_bad_period() {
  assert_eq!(ticksToNs(12345, 1.0), Some(12345));
  assert_eq!(ticksToNs(2000, 0.5), Some(1000));
  assert_eq!(ticksToNs(0, 1.0), Some(0));
  // 非法周期必须是 None（三态降级），不能把 0 当真实耗时。
  assert_eq!(ticksToNs(100, 0.0), None);
  assert_eq!(ticksToNs(100, -1.0), None);
  assert_eq!(ticksToNs(100, f32::NAN), None);
  assert_eq!(ticksToNs(100, f32::INFINITY), None);
  // 溢出饱和到 u64::MAX，不回绕。
  assert_eq!(ticksToNs(u64::MAX, 1000.0), Some(u64::MAX));
}
