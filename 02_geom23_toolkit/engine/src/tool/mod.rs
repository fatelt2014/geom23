// USD 符合性待核：未过契约 §21 三闸
//! 是什么：工具系统入口。
//! 参数和返回：ToolKind；trait Tool 的 on_down/on_move/on_up。
//! 一般用法：工具只产出命令，不直接改文档。
//! 用在案例：暂无

pub mod session;