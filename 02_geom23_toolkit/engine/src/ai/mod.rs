// USD 符合性待核：未过契约 §21 三闸
//! 是什么：AI 接入入口：让外部能力安全读写文档。
//! 参数和返回：无导出函数；转发 mcp、tools、policy 与 provider、usage。
//! 一般用法：不做内置聊天窗口，只做接入。
//! 用在案例：暂无

pub mod mcp;
pub mod policy;
pub mod provider;
pub mod tools;
pub mod usage;