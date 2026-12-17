// USD 符合性待核：未过契约 §21 三闸
//! 是什么：导出入口：逐帧合成、编码、写盘。
//! 参数和返回：无导出函数；转发 preset 与 segment。
//! 一般用法：导出走命令队列，可取消。
//! 用在案例：暂无

pub mod preset;
pub mod segment;