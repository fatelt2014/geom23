// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::snapshot` —— 快照：一帧一份 `SceneSnapshot`，同帧所有渲染器读到逐位相同的数据。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! 骨架：只钉文件位置与对外名字，条目实现留待「商讨完毕」，不进 `Cargo.toml`、不参与编译。
//!
//! TODO(实现)：`SceneSnapshot` 字段与 `Input` 一一对应，禁止渲染器口味字段。

