// USD 符合性待核：未过契约 §21 三闸
//! NAPI 注册入口（待 M2 实现）。
//!
//! 现状：**只有约定，没有代码**；约定写在 SDK 那一份里 —— `geom23_platform::ohos::napi`。
//! 本文件存在的唯一理由：案例侧要有一个显式接入点。实现时在这里调 SDK 的注册入口，
//! 把 `cases::hello_window::geom23_demo_hello_draw` 包成 ArkTS 可 import 的 `drawHello(surfaceId, w, h)`。
//!
//! 为什么不在案例里写 NAPI 细节：64 位 `surfaceId` 的精度问题（JS number 只有 53 位，
//! 必须走 bigint / 字符串）、`napi_status` 不许 panic、模块名要与 `.so` 同名——这些是
//! **平台事实**，第二个鸿蒙案例照样会撞上。写在案例里等于让每个案例各写一遍，
//! 迟早有一份漏了 bigint，拿到截断的 id 还不报错。

// TODO(M2): 调 `geom23_platform::ohos::napi` 的注册入口，暴露 `drawHello(surfaceId, w, h)`。
// 本文件不许出现绘制逻辑：它只做 `(JS 值) -> (u64, u32, u32)` 的转换与错误码返回。
