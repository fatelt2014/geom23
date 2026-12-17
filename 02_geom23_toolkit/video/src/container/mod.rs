// USD 符合性待核：未过契约 §21 三闸
//! 是什么：封装入口：四种容器的共同模型。
//! 参数和返回：Container 枚举；TrackMeta；Packet；trait Demuxer。
//! 一般用法：解封装产出 Packet，编码交给解码器。
//! 用在案例：暂无

pub mod avi;
pub mod mkv;
pub mod mov;
pub mod mp4;