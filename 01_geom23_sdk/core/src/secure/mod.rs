// USD 符合性待核：未过契约 §21 三闸
//! 是什么：密钥与 API 安全的纯逻辑层：脱敏与常量时间比较，不含平台密钥库。
//! 参数和返回：无导出函数；转发 redact 与 constant_time。
//! 一般用法：日志与错误消息输出前过脱敏，比较令牌用常量时间比较。
//! 用在案例：暂无

pub mod constant_time;
pub mod redact;