// USD 符合性待核：未过契约 §21 三闸
//! 是什么：异常处置入口：分类、重试、崩溃恢复。
//! 参数和返回：无导出函数；转发 classify、retry、panic、recover。
//! 一般用法：三层防线从便宜到昂贵。
//! 用在案例：暂无

pub mod classify;
pub mod panic;
pub mod recover;
pub mod retry;