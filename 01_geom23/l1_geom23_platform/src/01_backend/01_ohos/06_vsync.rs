//! 鸿蒙帧节拍后端：`OH_NativeVSync`（系统 Choreographer）。
//!
//! `OH_NativeVSync_RequestFrame` 注册一次回调，系统在下一个 vsync 点上带着**纳秒时间戳**回调；
//! 本文件用一对 `Mutex + Condvar` 把它转成阻塞的 [`VsyncBackend::wait`]。
//!
//! 时间语义统一由契约 `clock::Clock` 承担（§2 `vsync`、§6 帧节拍一行）：这里只交
//! 「开机以来的秒」与间隔。

use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use geom23_contracts::clock::WakeSource;

use crate::backend::{VsyncBackend, VsyncTick};

use super::ndk::{self, OH_NativeVSync};

/// 最近一次 vsync 回调的时间戳（纳秒）。
fn signal() -> &'static (Mutex<Option<i64>>, Condvar) {
    static SIGNAL: OnceLock<(Mutex<Option<i64>>, Condvar)> = OnceLock::new();
    SIGNAL.get_or_init(|| (Mutex::new(None), Condvar::new()))
}

/// 系统回调：记下时间戳并唤醒等待方。
unsafe extern "C" fn on_frame(timestamp: i64, _data: *mut core::ffi::c_void) {
    let (slot, condvar) = signal();
    let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(timestamp);
    condvar.notify_all();
}

/// 鸿蒙帧节拍后端。
#[derive(Debug)]
pub struct OhosVsync {
    /// `OHNativeVSync *` 原值；`0` 表示还没创建。
    handle_raw: usize,
    /// 期望帧间隔，秒；`0` 表示只跟系统节拍。
    interval: f64,
    /// 上一拍时间戳，秒。
    last: f64,
    /// 是否已有一拍。
    primed: bool,
}

impl Default for OhosVsync {
    fn default() -> Self {
        Self {
            handle_raw: 0,
            interval: 0.0,
            last: 0.0,
            primed: false,
        }
    }
}

impl OhosVsync {
    /// 懒创建 `OH_NativeVSync`（名字只在系统侧做标识，不需要 NUL 结尾）。
    fn ensure(&mut self) -> *mut OH_NativeVSync {
        if self.handle_raw != 0 {
            return self.handle_raw as *mut OH_NativeVSync;
        }
        let name = b"geom23-vsync";
        // SAFETY: 名字缓冲在调用期间有效，长度按字节给出。
        let handle = unsafe { ndk::OH_NativeVSync_Create(name.as_ptr().cast(), name.len() as u32) };
        self.handle_raw = handle as usize;
        handle
    }

    /// 系统刷新周期（秒）；取不到返回 `0`。
    pub fn period(&self) -> f64 {
        let handle = self.handle_raw as *mut OH_NativeVSync;
        if handle.is_null() {
            return 0.0;
        }
        let mut period = 0i64;
        // SAFETY: handle 由本对象创建且未销毁。
        let status = unsafe { ndk::OH_NativeVSync_GetPeriod(handle, &mut period) };
        if status != 0 || period <= 0 {
            0.0
        } else {
            ndk::nanos_to_seconds(period)
        }
    }
}

impl Drop for OhosVsync {
    fn drop(&mut self) {
        let handle = self.handle_raw as *mut OH_NativeVSync;
        if handle.is_null() {
            return;
        }
        // SAFETY: handle 由本对象创建，只销毁一次。
        unsafe {
            ndk::OH_NativeVSync_Destroy(handle);
        }
        self.handle_raw = 0;
    }
}

impl VsyncBackend for OhosVsync {
    fn wait(&mut self) -> VsyncTick {
        let handle = self.ensure();
        let (slot, condvar) = signal();
        {
            let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = None;
        }
        let mut stamp;
        if handle.is_null() {
            // 没有节拍源（模拟器 / 无合成器）：退回单调时钟按间隔补觉。
            stamp = ndk::monotonic_seconds();
            if self.interval > 0.0 && self.primed {
                let due = self.last + self.interval;
                if due > stamp {
                    std::thread::sleep(Duration::from_secs_f64(due - stamp));
                    stamp = ndk::monotonic_seconds();
                }
            }
        } else {
            // SAFETY: handle 有效；回调只碰静态槽。
            unsafe {
                ndk::OH_NativeVSync_RequestFrame(handle, Some(on_frame), core::ptr::null_mut());
            }
            let guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let (value, _timeout) = condvar
                .wait_timeout_while(guard, Duration::from_secs(1), |slot| slot.is_none())
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            stamp = value.map_or_else(ndk::monotonic_seconds, ndk::nanos_to_seconds);
            if value.is_none() && self.interval > 0.0 && self.primed {
                // 超时兜底：至少保证调用方按期望间隔被唤醒一次。
                let due = self.last + self.interval;
                if due > stamp {
                    std::thread::sleep(Duration::from_secs_f64(due - stamp));
                    stamp = ndk::monotonic_seconds();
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
