// USD 符合性待核：未过契约 §21 三闸
//! 是什么：网络传输门面：Windows 走 WinHTTP，鸿蒙走 OH_Http。
//! 参数和返回：无导出函数；转发 request、stream、error 与两平台实现。
//! 一般用法：上层只构造 Request 调发送，不关心后端。
//! 用在案例：暂无

pub mod error;
pub mod request;
pub mod stream;

#[cfg(target_os = "windows")]
pub mod win;

#[cfg(target_env = "ohos")]
pub mod ohos;
