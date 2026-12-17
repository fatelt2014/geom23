// USD 符合性待核：未过契约 §21 三闸
//! 是什么：桌面拖入：接收文件与文本拖放。
//! 参数和返回：DropPayload；set_accept_drop(window, bool)；take_drop_events(window) 每帧拉取；set_drag_hover_style。
//! 一般用法：每帧调 take_drop_events 取空队列，事件不累积。
//! 用在案例：暂无
