// USD 符合性待核：未过契约 §21 三闸
//! 是什么：NAPI 绑定与模块注册：ArkTS `import` 到 Rust 导出入口的桥。
//! 参数和返回：模块注册（`napi_module_register`）与参数解析；目前只有约定，没有实现。
//! 一般用法：桥接层只做参数转换与线程切换，**不含业务**；业务在 `03_geom23_demo` 的案例里。
//! 用在案例：`geom23-demo-ohos`（`cases::hello_window::geom23_demo_hello_draw`）
//!
//! ## 为什么这一层必须存在
//!
//! ArkTS 只能 `import` NAPI 模块，不能直接调用 C 符号。`#[unsafe(no_mangle)] extern "C"`
//! 的导出函数再包一层 NAPI 之后，ArkTS 侧才能 `import demo from 'libgeom23_demo_ohos.so'`。
//!
//! ## 落地要点（写成规范，避免以后凭记忆踩坑）
//!
//! - `surfaceId` 是 64 位，而 JS 的 `number` 只有 53 位精度，**必须按 bigint 或字符串传**：
//!   用 `napi_get_value_bigint_uint64` / `napi_get_value_string_utf8`，不要用 `napi_get_value_int64`。
//! - 模块名必须与 `.so` 文件名一致（`geom23_demo_ohos`），否则 ArkTS 侧 import 对不上。
//! - 所有 NAPI 调用都返回 `napi_status`；非 `napi_ok` 时返回错误码，**不许 panic**——
//!   panic 穿过 FFI 边界会直接 abort 进程，ArkTS 侧连异常都收不到。
//! - 依赖库：`libace_napi.so`，链接时由 NDK sysroot 提供；头文件
//!   `...\native\sysroot\usr\include\napi\native_api.h`。
//! - 参数一律「宽高显式传入」：能在没有窗口的环境里直接渲染到内存，也便于单测。

// TODO(M2): `napi_module_register` + 参数解析，把案例的 `drawHello(surfaceId, w, h)` 暴露出去。
// 实现时不要在本文件写任何绘制逻辑：只做 `(JS 值) -> (u64, u32, u32)` 的转换与错误码返回。
