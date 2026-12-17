// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧阶段：把读与写在时间上分开。
//! 参数和返回：无导出函数；转发 commit、diff、dirty。
//! 一般用法：一帧固定四阶段，顺序不可换。
//! 用在案例：暂无

pub mod commit;
pub mod diff;
pub mod dirty;
