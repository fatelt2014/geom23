// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OpenHarmony 后端入口：窗口缓冲（`native_window`）、2D 绘制（`drawing`）、NAPI 桥与系统信息。
//! 参数和返回：无导出函数；转发下面四个子模块。
//! 一般用法：鸿蒙侧只依赖 `geom23_platform::ohos`，案例不许自己写 `#[link]`、不许逐字段抄 `BufferHandle`。
//! 用在案例：`geom23-demo-ohos`（`cases/hello_window` 经本模块上屏）
//!
//! 门控：整个模块在 `platform/src/lib.rs` 里以 `#[cfg(target_env = "ohos")]` 挂载。
//! 原因是 `#[link(name = "native_drawing")]` 在 Windows/macOS 目标上会让链接器去找
//! `native_drawing.lib`，`cargo build --workspace` 直接失败。门控放在 crate 根，比每个文件写 `#![cfg]` 更难出错。

pub mod drawing;
pub mod info;
pub mod napi;
pub mod native_window;
