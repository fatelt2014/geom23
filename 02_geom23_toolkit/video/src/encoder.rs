// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编码器 trait 与编码设置。
//! 参数和返回：EncodeSettings{codec, bitrate, fps, keyframe_interval}；push_video/push_audio/finish。
//! 一般用法：音视频必须交替推，否则内存爆。
//! 用在案例：暂无