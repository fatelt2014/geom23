// USD 符合性待核：未过契约 §21 三闸
//! geom23 鸿蒙最小案例（`cdylib`）。
//!
//! 目录结构：
//!
//! ```text
//! src/
//!   lib.rs                      crate 根：模块地图
//!   ffi/mod.rs                  只转发：`geom23_platform::ohos::{drawing, native_window}`
//!   cases/hello_window/mod.rs   案例：黑底白字 hello, world（40 pt）
//!   napi.rs                     NAPI 模块注册（待 M2）
//! ```
//!
//! 绑定**不在这里**：`OH_Drawing_*` / `OH_NativeWindow_*` 的声明与封装都在
//! `01_geom23_sdk/platform/src/ohos`。案例只描述「画什么、什么时候上屏」。
//! 这条边界是为了让第二个鸿蒙案例不必再抄一遍 `BufferHandle` 与 `mmap`。
//!
//! 每个案例一个文件夹，和 Windows 侧 `examples/<案例>/` 的组织方式对齐；
//! 区别是鸿蒙产物没有 `main`，案例以「模块 + 导出函数」的形式存在。
//!
//! 产物：`cargo build -p geom23-demo-ohos --target aarch64-unknown-linux-ohos`
//! 得到 `libgeom23_demo_ohos.so`，放进 DevEco 工程的 `libs/arm64-v8a/`。
//!
//! 当前可用入口：`cases::hello_window::geom23_demo_hello_draw(surface_id, w, h)`。
//! ArkTS 侧调用需要一层 NAPI 包装，见 `napi.rs`（尚未实现）。
//!
//! 注意：`ffi` 与 `cases` 只在 `target_env = "ohos"` 下编译。
//! 原因是里面的 `#[link(name = "native_drawing")]` 在 Windows/macOS 目标上
//! 会让链接器去找 `native_drawing.lib`，`cargo build --workspace` 直接失败。
//! 门控放在 crate 根，比在每个文件里写 `#![cfg]` 更难出错。

/// 同构取数双列口径表（条目 #37）：纯数据与排版，不依赖 OHOS 后端，两目标都编译。
pub mod bench;
#[cfg(target_env = "ohos")]
pub mod cases;
#[cfg(target_env = "ohos")]
pub mod ffi;
pub mod napi;