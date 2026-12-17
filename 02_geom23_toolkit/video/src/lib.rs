// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视频工具包：时间线、剪辑操作、转场、合成与封装编解码。
//! 参数和返回：无导出函数；对外是 timeline、track、clip、operation、container、decoder、encoder。
//! 一般用法：剪辑与导出相关功能从这里取。
//! 用在案例：暂无

pub mod clip;
pub mod composite;
pub mod container;
pub mod decoder;
pub mod encoder;
pub mod marker;
pub mod operation;
pub mod selection;
pub mod sync;
pub mod timeline;
pub mod track;
pub mod transition;