// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::frame` —— 帧与动画：`Frame { index, time, dt, rounds }`，离线渲染 `dt` 恒定。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! 骨架：只钉文件位置与对外名字，条目实现留待「商讨完毕」，不进 `Cargo.toml`、不参与编译。
//!
//! TODO(实现)：`Frame` 结构、`rounds` 跨帧清零、序列文件名 `frame_0001.png`。

