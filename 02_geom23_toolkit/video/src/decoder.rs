// USD 符合性待核：未过契约 §21 三闸
//! 是什么：解码器 trait 与打开入口。
//! 参数和返回：Decoder 的 info/seek/next_frame；open(path)。
//! 一般用法：seek 到关键帧后要往前解到目标帧。
//! 用在案例：暂无