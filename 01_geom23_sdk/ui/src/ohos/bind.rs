// USD 符合性待核：未过契约 §21 三闸
//! 是什么：ArkTS 状态批量推送。
//! 参数和返回：StatePatch 的 set_f32/set_str/set_flag 与 flush。
//! 一般用法：一帧只 flush 一次，避免跨桥调用过多。
//! 用在案例：暂无
