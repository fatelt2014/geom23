// USD 符合性待核：未过契约 §21 三闸
//! 是什么：大模型服务商接入入口。
//! 参数和返回：无导出函数；转发 registry、request、stream、error、native、openai_compat、capability。
//! 一般用法：做接入不做应用，不做聊天面板。
//! 用在案例：暂无

pub mod capability;
pub mod error;
pub mod native;
pub mod openai_compat;
pub mod registry;
pub mod request;
pub mod stream;