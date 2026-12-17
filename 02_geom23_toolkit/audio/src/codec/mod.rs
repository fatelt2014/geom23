// USD 符合性待核：未过契约 §21 三闸
//! 是什么：音频编解码入口：格式探测与解码器 trait。
//! 参数和返回：AudioCodec；AudioParams；probe(bytes)；trait AudioDecoder。
//! 一般用法：先 probe 再选解码器，不信任扩展名。
//! 用在案例：暂无

pub mod aac;
pub mod flac;
pub mod mp3;
pub mod wav;