// USD 符合性待核：未过契约 §21 三闸
//! 是什么：增益包络。
//! 参数和返回：Keyframe{sample, gain_db, curve}；Curve；Envelope::gain_at/apply。
//! 一般用法：包络求值返回线性增益，界面显示分贝。
//! 用在案例：暂无