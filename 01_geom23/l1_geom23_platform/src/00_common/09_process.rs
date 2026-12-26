//! 进程遥测：本进程的 CPU 时间与常驻内存（性能面板「CPU / 内存（CPU）」两行的读数来源）。
//!
//! # 口径
//!
//! - [`process_cpu_time_ns`]：本进程累计 CPU 时间（user + kernel，纳秒）。调用方按两次采样的
//!   增量 ÷ 墙钟增量折算占用率（单核满载 = 100%，多线程可超过 100%），本模块不存历史。
//! - [`process_resident_bytes`]：本进程工作集（常驻内存 RSS，字节）。
//! - 取不到（非 Windows 后端 / 系统调用失败）一律返回 `None`，由面板印 `--`，不拿 0 冒充实测。
//!
//! # 后端落点
//!
//! | 平台 | 实现 | 状态 |
//! | --- | --- | --- |
//! | Windows | `01_backend/02_windows/07_win32.rs`：`GetProcessTimes` + `GetProcessMemoryInfo` | ✅ |
//! | 鸿蒙 / macOS / Linux | 暂无（不伪造读数） | 返回 `None`，缺口记协作看板 `geom23_platform` 小节 |

/// 本进程累计 CPU 时间（user + kernel，纳秒）；取不到返回 `None`。
///
/// 占用率 =（本次 CPU 时间 − 上次 CPU 时间）÷（本次墙钟 − 上次墙钟）× 100%。
#[must_use]
pub fn process_cpu_time_ns() -> Option<u64> {
    #[cfg(any(target_os = "windows", feature = "windows"))]
    {
        crate::windows::process_cpu_time_ns()
    }
    #[cfg(not(any(target_os = "windows", feature = "windows")))]
    {
        None
    }
}

/// 本进程常驻内存（工作集，字节）；取不到返回 `None`。
#[must_use]
pub fn process_resident_bytes() -> Option<u64> {
    #[cfg(any(target_os = "windows", feature = "windows"))]
    {
        crate::windows::process_resident_bytes()
    }
    #[cfg(not(any(target_os = "windows", feature = "windows")))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "windows", feature = "windows"))]
    #[test]
    fn windows_reports_cpu_time_and_working_set() {
        let rss = process_resident_bytes().expect("Windows 应能取到工作集");
        assert!(rss > 0, "工作集应大于 0，实测 {rss} 字节");
        let first = process_cpu_time_ns().expect("Windows 应能取到 CPU 时间");
        // 忙等一小会儿：累计 CPU 时间只增不减（同进程内单调）。
        let mut spin = 0_u64;
        for i in 0..2_000_000_u64 {
            spin = spin.wrapping_add(i.wrapping_mul(3));
        }
        assert!(spin != u64::MAX);
        let second = process_cpu_time_ns().expect("Windows 应能取到 CPU 时间");
        assert!(second >= first, "CPU 时间应单调：{first} → {second}");
    }
}
