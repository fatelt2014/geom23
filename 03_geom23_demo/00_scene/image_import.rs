// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::image_import` —— 图片导入：PNG / JPEG / SVG / PPM 解码成 `Image` → quad 模型 + 材质。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! 骨架：只钉文件位置与对外名字，条目实现留待「商讨完毕」，不进 `Cargo.toml`、不参与编译。
//!
//! TODO(实现)：`embedded()` / `decode()`，解码失败不静默。

