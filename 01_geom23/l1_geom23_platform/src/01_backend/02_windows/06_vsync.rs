//! Windows 帧节拍后端：DWM 合成节拍（`DwmFlush`）+ QPC 时间戳。
//!
//! 只交时间戳与间隔，时间语义由契约 `clock::Clock` 承担（§2 `vsync`、§6 帧节拍一行）。
//! 显式设置帧间隔时先按 QPC 补足剩余时间，再对齐一次 DWM 合成，避免空转。

use std::time::Duration;

use geom23_contracts::clock::WakeSource;

use crate::backend::{VsyncBackend, VsyncTick};

use super::win32::{qpc_seconds, DwmFlush};

/// Windows 帧节拍后端。
#[derive(Clone, Copy, Debug)]
pub struct WindowsVsync {
    /// 期望帧间隔，秒；`0` 表示只跟 DWM。
    pub interval: f64,
    /// 上一拍时间戳，秒。
    pub last: f64,
    /// 是否已经有过一拍。
    pub primed: bool,
}

impl Default for WindowsVsync {
    fn default() -> Self {
        Self {
            interval: 0.0,
            last: 0.0,
            primed: false,
        }
    }
}

impl VsyncBackend for WindowsVsync {
    fn wait(&mut self) -> VsyncTick {
        if self.interval > 0.0 && self.primed {
            let due = self.last + self.interval;
            let now = qpc_seconds();
            if due > now {
                std::thread::sleep(Duration::from_secs_f64(due - now));
            }
        }
        // SAFETY: DwmFlush 无参数、无副作用，只阻塞到下一次合成；无合成器时直接返回错误码。
        unsafe {
            DwmFlush();
        }
        let stamp = qpc_seconds();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_monotonic_and_positive_interval() {
        let mut vsync = WindowsVsync::default();
        let first = vsync.wait();
        let second = vsync.wait();
        assert!(second.stamp > first.stamp, "QPC 时间戳必须单调递增");
        assert!(second.interval > 0.0, "第二拍必须给出正间隔");
        assert_eq!(second.source, WakeSource::Timer);
    }
}
