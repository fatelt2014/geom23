// USD 符合性待核：未过契约 §21 三闸
//! `02_post::denoise` —— 降噪：线性 HDR 整幅原地处理，可直通。
//!
//! 规范：06 `render::raytrace::denoise`。
//!
//! 骨架：只钉文件位置与对外名字，条目实现留待「商讨完毕」，不进 `Cargo.toml`、不参与编译。
//!
//! TODO(实现)：`Denoiser` 接线，`is_noop()` 时链跳过。

