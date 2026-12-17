// USD 符合性待核：未过契约 §21 三闸
//! 是什么：音频剪辑入口。
//! 参数和返回：无导出函数；转发 envelope 与 waveform。
//! 一般用法：音频不允许有空隙，剪辑要自动补齐。
//! 用在案例：暂无

pub mod envelope;
pub mod waveform;