// USD 符合性待核：未过契约 §21 三闸
//! 是什么：音频输出入口与设备 trait。
//! 参数和返回：trait AudioOutput 的 format/start/stop。
//! 一般用法：三平台实现同一 trait，上层只调 start/stop。
//! 用在案例：暂无

pub mod audiounit;
pub mod ohaudio;
pub mod wasapi;