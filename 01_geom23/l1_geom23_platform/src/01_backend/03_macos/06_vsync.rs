//! macOS 帧节拍后端：`CVDisplayLink`（CoreVideo 的显示链路回调）。
//!
//! 链路在独立线程按屏幕刷新回调，本文件用一对 `Mutex + Condvar` 把它转成阻塞的
//! [`VsyncBackend::wait`]，回调时间戳由 CoreAnimation 的 `CACurrentMediaTime` 给（开机基准）。
//!
//! 时间语义统一由契约 `clock::Clock` 承担（§2 `vsync`、§6 帧节拍一行）：这里只交
//! 「开机以来的秒」与间隔。
//!
//! 一个进程只需要一个节拍源：链路回调落静态槽，多个 [`MacosVsync`] 会抢同一拍。

use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use geom23_contracts::clock::WakeSource;

use crate::backend::{VsyncBackend, VsyncTick};

use super::objc::{self, CVTimeStamp};

/// 最近一次链路回调的时间戳（秒）。
fn signal() -> &'static (Mutex<Option<f64>>, Condvar) {
    static SIGNAL: OnceLock<(Mutex<Option<f64>>, Condvar)> = OnceLock::new();
    SIGNAL.get_or_init(|| (Mutex::new(None), Condvar::new()))
}

/// 链路回调：记下时间戳并唤醒等待方。
///
/// # Safety
///
/// CoreVideo 在链路线程调用，参数由系统给出；本函数只碰静态槽。
unsafe extern "C" fn on_frame(
    _link: *mut core::ffi::c_void,
    _now: *const CVTimeStamp,
    _output_time: *const CVTimeStamp,
    _flags_in: u64,
    _flags_out: *mut u64,
    _context: *mut core::ffi::c_void,
) -> i32 {
    let (slot, condvar) = signal();
    let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(objc::monotonic_seconds());
    condvar.notify_all();
    0
}

/// macOS 帧节拍后端。
#[derive(Debug)]
pub struct MacosVsync {
    /// `CVDisplayLink *` 原值；空表示还没建。
    link: *mut core::ffi::c_void,
    /// 期望帧间隔，秒；`0` 表示只跟系统节拍。
    interval: f64,
    /// 上一拍时间戳，秒。
    last: f64,
    /// 是否已有一拍。
    primed: bool,
}

// `CVDisplayLink` 是 CoreVideo 的不透明句柄，官方允许跨线程持有与启停（回调本身在链路线程），
// 所以这里把它标成 `Send`；`wait` 仍要求调用方自己串行（一个进程一个节拍源）。
unsafe impl Send for MacosVsync {}

impl Default for MacosVsync {
    fn default() -> Self {
        Self {
            link: core::ptr::null_mut(),
            interval: 0.0,
            last: 0.0,
            primed: false,
        }
    }
}

impl MacosVsync {
    /// 懒启动显示链路。
    fn ensure(&mut self) -> *mut core::ffi::c_void {
        if !self.link.is_null() {
            return self.link;
        }
        // SAFETY: 回调只碰静态槽，生命周期与进程一致。
        self.link = unsafe { objc::display_link_start(on_frame) };
        self.link
    }

    /// 显示器标称刷新周期（秒）；取不到返回 `0`。
    pub fn period(&self) -> f64 {
        // SAFETY: link 可能为空，函数内部已判空。
        unsafe { objc::display_link_period(self.link) }
    }
}

impl Drop for MacosVsync {
    fn drop(&mut self) {
        // SAFETY: link 由本对象创建，只释放一次。
        unsafe {
            objc::display_link_stop(self.link);
        }
        self.link = core::ptr::null_mut();
    }
}

impl VsyncBackend for MacosVsync {
    fn wait(&mut self) -> VsyncTick {
        let link = self.ensure();
        let (slot, condvar) = signal();
        {
            let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = None;
        }
        let mut stamp;
        if link.is_null() {
            // 无显示器链路（远程会话 / 无头）：按期望间隔用单调时钟兜底。
            stamp = objc::monotonic_seconds();
            if self.interval > 0.0 && self.primed {
                let due = self.last + self.interval;
                if due > stamp {
                    std::thread::sleep(Duration::from_secs_f64(due - stamp));
                    stamp = objc::monotonic_seconds();
                }
            }
        } else {
            let guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let (value, _timeout) = condvar
                .wait_timeout_while(guard, Duration::from_secs(1), |slot| slot.is_none())
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            stamp = value.unwrap_or_else(objc::monotonic_seconds);
            if value.is_none() && self.interval > 0.0 && self.primed {
                let due = self.last + self.interval;
                if due > stamp {
                    std::thread::sleep(Duration::from_secs_f64(due - stamp));
                    stamp = objc::monotonic_seconds();
                }
            }
        }
        let interval = if self.primed { stamp - self.last } else { 0.0 };
        self.last = stamp;
        self.primed = true;
        VsyncTick {
            stamp,
            interval,
            source: WakeSource::Timer,
        }
    }

    fn set_interval(&mut self, seconds: f64) {
        self.interval = seconds.max(0.0);
    }
}
