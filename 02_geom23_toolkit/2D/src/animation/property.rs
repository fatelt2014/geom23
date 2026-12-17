// USD 符合性待核：未过契约 §21 三闸
//! 是什么：关键帧与插值。
//! 参数和返回：Keyframe<T>；Interpolation；RepeatMode；Vec2Track 与 FloatTrack。
//! 一般用法：同一条轨道只允许一种插值方式。
//! 用在案例：暂无
//! 公式：t = (now − t0)/(t1 − t0)；v = lerp(v0, v1, ease(t))；循环 t' = t mod 1；往复 t' = 1 − abs(2t − 1) 取小数部分
//! 符号：t0、t1 相邻关键帧时间；now 当前时间；v0、v1 关键帧值；ease 缓动函数；t 归一化进度；abs 取绝对值
//! 核心思想：把时间归一化后再插值，轨道只存关键帧不存每帧值；超出首尾一律按 RepeatMode（保持/循环/往复）收敛到合法区间，绝不外插