// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Windows 后端入口：egui 隔离层。
//! 参数和返回：无导出函数；转发 backend、bridge、input_bridge、session。
//! 一般用法：只有 backend 能见 egui，其余走 bridge 的自家类型。
//! 用在案例：所有 Windows 案例的面板

pub mod bridge;
pub mod input_bridge;

#[cfg(feature = "egui")]
pub mod backend;
#[cfg(feature = "egui")]
pub mod session;
