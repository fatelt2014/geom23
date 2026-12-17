// USD 符合性待核：未过契约 §21 三闸
//! 是什么：音频时间线：片段与轨道。
//! 参数和返回：AudioClip{start_sample, source}；AudioTrack；render_at(track, pos, out)。
//! 一般用法：按采样位置渲染，不按毫秒。
//! 用在案例：暂无