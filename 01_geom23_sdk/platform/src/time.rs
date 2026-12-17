// USD 符合性待核：未过契约 §21 三闸
//! 是什么：单调时钟实现。
//! 参数和返回：now_ns() -> u64（单调纳秒）；now() -> Duration。
//! 一般用法：帧耗时统计用它，不要用系统墙上时间。
//! 用在案例：3D 案例 性能面板的帧耗时

use std::time::Duration;

/// 当前单调时间，单位纳秒。
pub fn now_ns() -> u64 {
    #[cfg(target_os = "windows")]
    {
        imp::now_ns()
    }
    #[cfg(not(target_os = "windows"))]
    {
        imp::now_ns()
    }
}

/// 当前单调时间。与 [`now_ns`] 同源，只是换成 `Duration`。
pub fn now() -> Duration {
    Duration::from_nanos(now_ns())
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    type LargeInteger = i64;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceCounter(out: *mut LargeInteger) -> i32;
        fn QueryPerformanceFrequency(out: *mut LargeInteger) -> i32;
    }

    /// QPC 频率，进程内只读一次：`QueryPerformanceFrequency` 是系统调用，
    /// 每帧调它等于每帧多一次内核切换。
    fn frequency() -> i64 {
        static FREQ: OnceLock<i64> = OnceLock::new();
        *FREQ.get_or_init(|| {
            let mut f: LargeInteger = 0;
            // SAFETY: 出参由本函数持有，句柄类参数不存在。
            let ok = unsafe { QueryPerformanceFrequency(&mut f) };
            if ok == 0 || f <= 0 {
                // 理论上不会发生（QPC 在 WinXP 起必存在）。真发生了就退化成 1GHz，
                // 时间刻度不准但不会除零、不会 panic。
                1_000_000_000
            } else {
                f
            }
        })
    }

    pub(super) fn now_ns() -> u64 {
        let mut counter: LargeInteger = 0;
        // SAFETY: 出参由本函数持有。
        let ok = unsafe { QueryPerformanceCounter(&mut counter) };
        if ok == 0 || counter < 0 {
            return 0;
        }
        let freq = frequency() as u128;
        // u128 中转：counter × 1e9 在 64 位下约 10 年后就会溢出。
        ((counter as u128 * 1_000_000_000u128) / freq) as u64
    }

    // 让「未使用 c_void」的告警不出现：Windows 侧只用 LargeInteger。
    #[allow(dead_code)]
    type _Unused = *mut c_void;
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::sync::OnceLock;
    use std::time::Instant;

    /// 起点：进程内第一次取时间时钉住。`Instant` 本身是单调的，
    /// 减去起点只为了让返回值是「从 0 开始」的纳秒数，与 Windows 侧语义一致。
    fn origin() -> Instant {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        *ORIGIN.get_or_init(Instant::now)
    }

    pub(super) fn now_ns() -> u64 {
        origin().elapsed().as_nanos() as u64
    }
}
