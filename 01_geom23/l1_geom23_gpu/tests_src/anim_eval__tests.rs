//! 本文件是 `01_geom23_sdk/gpu/src/anim_eval.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/anim_eval__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 输入长度公式：头 2 个 + 12 条通道数组，必须是整数关系（内核按元素号寻址）。
/// 逐通道的起点公式只写在打包方（`geom23::anim::EvalPack::channel_offset`），
/// 这里只管「总数对不对」——本模块不认识通道语义。
#[test]
fn input_length_covers_header_and_all_channels() {
  for nodes in [1usize, 7, 64, 65, 1000] {
    let want = HEADER + AXES * CHANNELS_PER_AXIS * nodes;
    assert_eq!(AnimEvalJob::inputFloats(nodes), want);
    assert_eq!(AnimEvalJob::outputFloats(nodes), AXES * nodes);
  }
}

/// 输出切片的边界：三轴刚好铺满，越界给 `None` 而不是 panic。
#[test]
fn unpack_axis_slices_are_exact() {
  let nodes = 3usize;
  let pos: Vec<f32> = (0..AnimEvalJob::outputFloats(nodes)).map(|i| i as f32).collect();
  assert_eq!(unpackAxis(&pos, nodes, 0).unwrap(), &[0.0, 1.0, 2.0]);
  assert_eq!(unpackAxis(&pos, nodes, 1).unwrap(), &[3.0, 4.0, 5.0]);
  assert_eq!(unpackAxis(&pos, nodes, 2).unwrap(), &[6.0, 7.0, 8.0]);
  assert!(unpackAxis(&pos, nodes, 3).is_none(), "轴越界");
  assert!(unpackAxis(&pos[..5], nodes, 1).is_none(), "长度不符");
}

/// 内核的本地工作组大小与派发用的常数必须一致（不一致 = 少算或越界）。
#[test]
fn local_size_matches_the_dispatch_constant() {
  assert_eq!(LOCAL_SIZE, 64);
  assert_eq!(groupsFor(1, LOCAL_SIZE), (1, 1, 1));
  assert_eq!(groupsFor(65, LOCAL_SIZE), (2, 1, 1), "尾巴必须多派一组");
}
