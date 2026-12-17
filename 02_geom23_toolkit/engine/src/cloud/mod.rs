// USD 符合性待核：未过契约 §21 三闸
//! 是什么：云端后端请求入口。
//! 参数和返回：无导出函数；转发 endpoint、client、cache、sync、asset、telemetry。
//! 一般用法：默认不外发任何字节。
//! 用在案例：暂无

pub mod asset;
pub mod cache;
pub mod client;
pub mod endpoint;
pub mod sync;
pub mod telemetry;