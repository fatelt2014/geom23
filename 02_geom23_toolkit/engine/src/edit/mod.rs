// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑操作入口：撤销重做的命令契约。
//! 参数和返回：trait EditCommand 的 name/apply/revert/bytes。
//! 一般用法：所有文档修改都必须实现成命令。
//! 用在案例：暂无

pub mod clipboard;
pub mod coalesce;
pub mod command;
pub mod drop;
pub mod history;
pub mod transform;
pub mod undo;