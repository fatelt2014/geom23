// USD 符合性待核：未过契约 §21 三闸
//! 是什么：SSE 流式解析。
//! 参数和返回：SseParser 的 feed 与 next_event；SseEvent。
//! 一般用法：先拼字节再解码，不能按行切分后丢残片。
//! 用在案例：暂无