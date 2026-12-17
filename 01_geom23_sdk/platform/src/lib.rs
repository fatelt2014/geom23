// USD 符合性待核：未过契约 §21 三闸
//! 是什么：平台抽象层：把 Win32、Cocoa、OpenHarmony 的窗口、事件、输入、文件、线程统一成一套接口。
//! 参数和返回：无导出函数；对外是若干顶层模块加 win、mac、ohos 三个后端子树。
//! 一般用法：上层只依赖本 crate，不直接调用任何系统 API；平台差异在这一层收口。
//! 用在案例：所有案例（窗口与呈现经此层）

#![deny(unsafe_op_in_unsafe_fn)]

pub mod clipboard;
pub mod dialogs;
pub mod dnd;
pub mod dpi;
pub mod dynamic_lib;
pub mod event;
pub mod fs;
pub mod info;
pub mod input;
pub mod monitor;
pub mod net;
pub mod secure;
pub mod thread;
pub mod time;
pub mod window;

#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_env = "ohos")]
pub mod ohos;
#[cfg(target_os = "windows")]
pub mod win;
