// USD 符合性待核：未过契约 §21 三闸
//! 是什么：音频工具包：格式、重采样、混音、时间线、编解码与设备输出。
//! 参数和返回：无导出函数；对外是 format、resample、mix、timeline、codec、edit、output。
//! 一般用法：播放与剪辑相关功能从这里取，不自己解析音频头。
//! 用在案例：暂无

pub mod codec;
pub mod edit;
pub mod effect;
pub mod format;
pub mod mix;
pub mod output;
pub mod resample;
pub mod timeline;