// USD 符合性待核：未过契约 §21 三闸
//! 是什么：纹理块压缩：格式语义、能力查询、容器解析与选哪一条。
//! 参数和返回：无导出函数；转发 format、support、ktx2。
//! 一般用法：导入 KTX2 时先解析再按设备能力挑条目。
//! 用在案例：暂无

pub mod format;
pub mod ktx2;
pub mod support;