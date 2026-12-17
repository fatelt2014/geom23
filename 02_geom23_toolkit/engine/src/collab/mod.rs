// USD 符合性待核：未过契约 §21 三闸
//! 是什么：网络协作入口。
//! 参数和返回：无导出函数；转发 session、sync、transport、presence、permission。
//! 一般用法：同步单位是命令不是文档。
//! 用在案例：暂无

pub mod permission;
pub mod presence;
pub mod session;
pub mod sync;
pub mod transport;