// USD 符合性待核：未过契约 §21 三闸
//! 是什么：时间模块：只定义值类型与抽象，不调用系统时钟。
//! 参数和返回：无导出函数；转发 clock、tick、rate、range、code、framestat、probe，
//!   并把最常用的四个值类型（`FrameRate` / `FrameRange` / `TimeCode` / `FrameTime`）提到本层。
//! 一般用法：要取当前时间走 platform，本模块只做换算与统计。
//! 用在案例：暂无

pub mod clock;
pub mod code;
pub mod framestat;
pub mod probe;
pub mod range;
pub mod rate;
pub mod tick;

pub use code::TimeCode;
pub use framestat::{
    BENCH_WARMUP, BENCH_WINDOW, FloorVerdict, FrameStats, FrameSummary, MS3_PRINT_FLOOR_NS,
    STUTTER_EVENT_LIMIT, STUTTER_RATIO, StutterEvent, StutterSnapshot, floor_verdict,
};
pub use range::FrameRange;
pub use rate::FrameRate;
pub use tick::{FrameClock, FrameTime};