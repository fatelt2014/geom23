// USD 符合性待核：未过契约 §21 三闸
//! 是什么：数据与界面分离的视图模型入口。
//! 参数和返回：无导出函数；转发 state 与 snapshot。
//! 一般用法：写操作先攒成命令，帧末统一提交。
//! 用在案例：暂无

pub mod snapshot;
pub mod state;
