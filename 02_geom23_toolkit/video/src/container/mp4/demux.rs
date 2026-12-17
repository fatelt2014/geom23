// USD 符合性待核：未过契约 §21 三闸
//! 是什么：MP4 解封装。
//! 参数和返回：is_mp4；open；BoxHeader；read_box；walk。
//! 一般用法：先定位 moov 再读样本表。
//! 用在案例：暂无