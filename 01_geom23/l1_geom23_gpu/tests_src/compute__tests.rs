//! 本文件是 `01_geom23_sdk/gpu/src/compute.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/compute__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

#[test]
fn groups_round_up_so_no_tail_is_left_behind() {
  assert_eq!(groupsFor(256, 64), (4, 1, 1));
  assert_eq!(groupsFor(257, 64), (5, 1, 1), "尾巴上那一个也要覆盖");
  assert_eq!(groupsFor(1, 64), (1, 1, 1));
  assert_eq!(groupsFor(0, 64), (1, 1, 1), "空作业也要给一次合法派发");
  assert_eq!(groupsFor(100, 0), (100, 1, 1), "工作组大小 0 按 1 兜底");
}

/// 一维组数一旦超过 `maxComputeWorkGroupCount[0]`（保证值 65535），派发就是未定义行为：
/// 本机在 2880×1779（80055 组）上实测围栏 5 秒不回来。`groupsFor2d` 必须把它折进 y 维，
/// 且**不许多派**（多派的组会拿越界像素号写越界——读回的那一截没人看，但屏障与时间白花）。
#[test]
fn groups_2d_stays_under_the_dispatch_limit_and_covers_exactly() {
  // 小作业不折：与一维版逐位相同。
  assert_eq!(groupsFor2d(256, 64), (4, 1, 1));
  assert_eq!(groupsFor2d(257, 64), (5, 1, 1));
  assert_eq!(groupsFor2d(0, 64), (1, 1, 1));
  // 1280×960：19200 组，仍在一维。
  assert_eq!(groupsFor2d(1280 * 960, 64), (19_200, 1, 1));
  // 2880×1779：80055 组 → (65535, 2)。这是那台机器上「GPU 档打不开」的画幅。
  assert_eq!(
    groupsFor2d(2880 * 1779, 64),
    (MAX_WORKGROUP_COUNT_X, 2, 1),
    "超限必须折进 y"
  );
  // 恰好压线：65535 组不比 65535 多派。
  assert_eq!(groupsFor2d(65535 * 64, 64), (MAX_WORKGROUP_COUNT_X, 1, 1));
  assert_eq!(groupsFor2d(65535 * 64 + 1, 64), (MAX_WORKGROUP_COUNT_X, 2, 1));
}

/// 分批派发靠这条切片：区间必须首尾相接、覆盖满、不重叠。
///
/// 少一格 = 图上一条黑线；重叠 = 同一像素被两批各画一次（累积口径下亮度翻倍）；
/// 尾巴必须落在最后一批里（`div_ceil` 口径，别丢）。
#[test]
fn tiles_cover_everything_exactly_once() {
  for (pixels, batch) in [
    (1280 * 960, 1 << 18),
    (2880 * 1879, 1 << 18),
    (256, 256),
    (257, 256),
    (1, 256),
  ] {
    let ranges: Vec<(usize, usize)> = tiles(pixels, batch).collect();
    let mut expect = 0usize;
    for (first, count) in &ranges {
      assert_eq!(*first, expect, "区间必须首尾相接");
      assert!(*count <= batch.max(1), "每批不许超过上限");
      assert!(*count > 0, "不许产出空批（空批等于原地打转）");
      expect += count;
    }
    assert_eq!(expect, pixels, "合起来必须正好覆盖 {pixels} 个元素");
  }
  // 批大小 0 按 1 兜底（否则迭代器永远不前进）。
  assert_eq!(tiles(3, 0).collect::<Vec<_>>(), vec![(0, 1), (1, 1), (2, 1)]);
  assert_eq!(tiles(0, 16).count(), 0, "空作业不产出任何批");
  // 1.2 Mpx / 0.26 Mpx = 5 批；5.4 Mpx / 0.26 Mpx = 21 批（实测每批 0.24–0.30 s）。
  assert_eq!(tiles(1280 * 960, 1 << 18).count(), 5);
  assert_eq!(tiles(2880 * 1879, 1 << 18).count(), 21);
}
