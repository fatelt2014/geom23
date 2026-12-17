// USD 符合性待核：未过契约 §21 三闸
//! 是什么：剪辑操作入口与统一应用。
//! 参数和返回：EditOp 枚举；apply_op(timeline, op)。
//! 一般用法：所有改写都走一次操作，便于撤销。
//! 用在案例：暂无

pub mod link;
pub mod retime;
pub mod slip;
pub mod split;
pub mod trim;