// USD 符合性待核：未过契约 §21 三闸
//! `01_renderer::generative::params` —— 生成式参数集：模型、强度、种子、条件图开关。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! 骨架：只钉文件位置与对外名字，条目实现留待「商讨完毕」，不进 `Cargo.toml`、不参与编译。
//!
//! TODO(实现)：`strength = 0` 直通，种子 = `hash(index, round)`。

