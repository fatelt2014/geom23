// USD 符合性待核：未过契约 §21 三闸
//! 是什么：WAV 解码。
//! 参数和返回：is_wav；probe；open -> WavDecoder；find_chunk。
//! 一般用法：按 data 块长度读完，不用文件长度当结束。
//! 用在案例：暂无