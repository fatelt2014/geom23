// USD 符合性待核：未过契约 §21 三闸
//! `03_geom23_demo/usd` —— 段 crate `geom23-demo-usd` 的门面：本 crate 只装 `example/demo_usd/` 一个案例。
//!
//! 布局：目标目录 `03_geom23_demo/usd/` 下没有可挂 `[[bin]]` 的段 crate（`10_新增案例规范` §二
//! 「不新建 crate，挂进该段的库 crate」的前提在这条路径上不成立），因此照 `00_scene` 的同款写法
//! 建一个只做门面的 crate：`lib.rs` 把案例模块挂上来，`main.rs` 一行 `run()`，其余全在案例目录里。
//! 段实现不在这里长——案例目录里没有 `lib.rs`，任何 crate 也不许依赖这个 crate。
//!
//! 规范：`00_doc/00_必读/10_新增案例规范.md` §二 / §三。

#[path = "example/demo_usd/mod.rs"]
pub mod demo_usd;
