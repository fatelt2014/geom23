//! 日志契约（Stable）。
//!
//! 契约只给「能记」与「能打标记」两件事；后端、格式化、落盘都在实现方。

/// 日志级别，与 `tracing` 的常用 5 档对齐。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// 细粒度跟踪。
    Trace,
    /// 调试信息。
    Debug,
    /// 常规信息。
    Info,
    /// 可恢复异常。
    Warn,
    /// 错误。
    Error,
}

/// 日志接收方。
pub trait Logger {
    /// 记录一条日志，`target` 为模块路径。
    fn log(&self, level: Level, target: &str, msg: &str);

    /// 打一个性能标记，供 step_log 一类工具对齐；不参与日志过滤。
    fn mark(&self, name: &str);
}
