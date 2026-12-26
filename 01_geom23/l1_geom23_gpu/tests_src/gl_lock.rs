//! 真机 EGL/ANGLE 用例的**进程级串行锁**（`cargo test` 默认多线程跑用例，会抢同一个 display）。
//!
//! 挂法：`01_sdk/l1_geom23_3d/gpu/src/lib.rs` 里写着
//!   `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/gl_lock.rs"] pub(crate) mod glLock;`，
//!   所以 `crate::glLock::serialize()` 在任何测试模块里都能叫到。
//!
//! 为什么需要：`eglGetDisplay(EGL_DEFAULT_DISPLAY)` 全进程返回同一个 display，ANGLE 在
//!   多线程并发 `eglMakeCurrent`（尤其一个线程 `makeCurrent(NULL)` 解绑、另一线程正在绘制）
//!   时会原生访问违例（实测 `0xC0000005`，串行则稳定通过）。生产渲染是单线程逐帧提交，
//!   不存在该竞争；这里只把动 current 状态的真机用例串行化，不跳过、不放宽断言。
//!
//! 中毒处理：某条用例 panic 后锁会被标记中毒，用 `into_inner` 继续放行——一条失败不该
//!   把其余真机用例连带判失败（失败本身已由 panic 报告）。

static REAL_GL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 取到锁就独占真机 GL 上下文；返回的 guard 活到用例结束。
pub(crate) fn serialize() -> std::sync::MutexGuard<'static, ()> {
  REAL_GL_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
