// USD 符合性待核：未过契约 §21 三闸
//! 鸿蒙 FFI：**只有转发**，实现全在 `01_geom23_sdk/platform/src/ohos`。
//!
//! 为什么留这一层而不是删掉：案例按 `crate::ffi::{drawing, window}` 引用，平台绑定搬家时
//! 案例一行都不用改。这一层也不许长出新代码——一旦这里出现 `#[link]` 或结构体定义，
//! 就说明绑定又被案例私藏了。
//!
//! - [`drawing`] → `geom23_platform::ohos::drawing`（`OH_Drawing_*`，2D 绘制与文字排版）
//! - [`window`] → `geom23_platform::ohos::native_window`（`OH_NativeWindow_*`，可写像素缓冲）
//!
//! 门控：本模块与 `cases` 只在 `target_env = "ohos"` 下编译（见 crate 根）；
//! `#[link(name = "native_drawing")]` 在 Windows/macOS 目标上会让链接器去找
//! `native_drawing.lib`，`cargo build --workspace` 直接失败。
//!
//! 符号名与签名都对照 `...\native\sysroot\usr\include` 下的头文件核对过，不是凭记忆写的；
//! 升级 SDK 后如果编译报「找不到符号」，先回头核对这些头文件，别改调用侧。

pub use geom23_platform::ohos::drawing;
pub use geom23_platform::ohos::native_window as window;
