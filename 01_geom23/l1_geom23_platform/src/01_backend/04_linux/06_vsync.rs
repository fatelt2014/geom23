//! Linux 帧节拍后端：按 XRandR 的标称刷新率对齐，时间戳取进程单调时钟。
//!
//! 文档 §6 的 Linux 帧节拍：present 回执归 `geom23_render`（swapchain 在 render 手里，回执就是
//! 契约 `present::Presenter::present` 的 `PresentOutcome` 与 `Presenter::images_in_flight`，
//! 不由平台层转报）。平台层只做「XRandR 标称刷新率 + 单调时钟」的节拍，并经
//! `LinuxBackend::refresh_period()` 暴露标称周期供上层读取；不接 `VK_KHR_present_wait` /
//! `GLX_OML_sync_control`。
//!
//! 间隔语义与 Windows 一致：期望间隔优先，没设过就跟随标称刷新周期；命中后按单调时钟纠偏。

use std::time::{Duration, Instant};

use geom23_contracts::clock::WakeSource;

use crate::backend::{VsyncBackend, VsyncTick};

/// Linux 帧节拍后端。
#[derive(Debug)]
pub struct LinuxVsync {
    /// 标称刷新周期（秒），`0` 表示读不到。
    period: f64,
    /// 期望帧间隔（秒），`0` 表示跟随标称周期。
    interval: f64,
    /// 上一拍时间戳（秒）。
    last: f64,
    /// 是否已有一拍。
    primed: bool,
    /// 单调时钟锚点。
    origin: Instant,
}

impl Default for LinuxVsync {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl LinuxVsync {
    /// 用标称刷新周期（秒）建节拍源。
    pub fn new(period: f64) -> Self {
        Self {
            period: period.max(0.0),
            interval: 0.0,
            last: 0.0,
            primed: false,
            origin: Instant::now(),
        }
    }

    /// 标称刷新周期（秒）；`0` 表示读不到。
    pub fn period(&self) -> f64 {
        self.period
    }

    /// 换一个标称周期（显示器换了 / 切了刷新率）。
    pub fn set_period(&mut self, period: f64) {
        self.period = period.max(0.0);
    }

    /// 实际使用的间隔：期望间隔优先，否则标称周期。
    fn effective_interval(&self) -> f64 {
        if self.interval > 0.0 {
            self.interval
        } else {
            self.period
        }
    }
}

impl VsyncBackend for LinuxVsync {
    fn wait(&mut self) -> VsyncTick {
        let interval = self.effective_interval();
        let now = self.origin.elapsed().as_secs_f64();
        let mut stamp = now;
        if interval > 0.0 && self.primed {
            let due = self.last + interval;
            if due > now {
                std::thread::sleep(Duration::from_secs_f64(due - now));
                stamp = self.origin.elapsed().as_secs_f64();
            }
        }
        let measured = if self.primed { stamp - self.last } else { 0.0 };
        self.last = stamp;
        self.primed = true;
        VsyncTick {
            stamp,
            interval: measured,
            source: WakeSource::Timer,
        }
    }

    fn set_interval(&mut self, seconds: f64) {
        self.interval = seconds.max(0.0);
    }
}
