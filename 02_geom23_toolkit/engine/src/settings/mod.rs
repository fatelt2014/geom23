// USD 符合性待核：未过契约 §21 三闸
//! 是什么：用户参数体系入口。
//! 参数和返回：无导出函数；转发 schema、registry、override_store、apply、migrate。
//! 一般用法：重要参数不写死在代码里。
//! 用在案例：暂无

pub mod apply;
pub mod migrate;
pub mod registry;
pub mod override_store;
pub mod schema;