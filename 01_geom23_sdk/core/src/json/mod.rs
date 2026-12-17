// USD 符合性待核：未过契约 §21 三闸
//! 是什么：自研 RFC 8259 JSON：解析、序列化、增量分帧、路径取值，零依赖。
//! 参数和返回：无导出函数；转发 value、parse、write、stream、query。
//! 一般用法：网络请求体与响应、云端与模型接口的编解码全部走这里。
//! 用在案例：暂无

pub mod parse;
pub mod query;
pub mod stream;
pub mod value;
pub mod write;