// USD 符合性待核：未过契约 §21 三闸
//! 是什么：时钟抽象 trait，供上层注入以便测试。
//! 参数和返回：trait Clock 提供 now/elapsed；另附固定时钟的测试实现。
//! 一般用法：函数参数收 &dyn Clock，测试时传固定时钟即可确定性运行。
//! 用在案例：暂无

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

/// 单调时钟。
pub trait Clock: Send + Sync {
    /// 自某个固定起点（进程启动/测试起点）以来的纳秒数。
    fn now_nanos(&self) -> u64;

    /// 便捷方法：返回秒（`f64`）。帧循环里逐帧调用即可。
    fn now_secs(&self) -> f64 {
        self.now_nanos() as f64 / 1.0e9
    }
}

/// 系统单调时钟：进程内第一次调用时记录起点。
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl SystemClock {
    /// 时钟起点（首次调用时确定）。两次调用之间的差值就是真实经过的时间。
    fn origin() -> Instant {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        *ORIGIN.get_or_init(Instant::now)
    }
}

impl Clock for SystemClock {
    fn now_nanos(&self) -> u64 {
        // `Instant` 的差值不会为负，转 u64 是安全的。
        Self::origin().elapsed().as_nanos() as u64
    }
}

/// 测试用时钟：时间只在你调用 [`MockClock::advance`] 时前进。
///
/// 单测里跑「30 秒后触发」这类逻辑时，用它比 `sleep` 快几个数量级，
/// 而且结果是确定的。
#[derive(Debug, Default)]
pub struct MockClock {
    nanos: AtomicU64,
}

impl MockClock {
    pub fn new() -> Self {
        Self {
            nanos: AtomicU64::new(0),
        }
    }

    /// 从指定时刻开始。
    pub fn starting_at(nanos: u64) -> Self {
        Self {
            nanos: AtomicU64::new(nanos),
        }
    }

    /// 前进 `nanos` 纳秒。
    pub fn advance(&self, nanos: u64) -> u64 {
        self.nanos.fetch_add(nanos, Ordering::Relaxed) + nanos
    }

    /// 前进 `secs` 秒。
    pub fn advance_secs(&self, secs: f64) -> u64 {
        self.advance((secs.max(0.0) * 1.0e9) as u64)
    }

    pub fn set_nanos(&self, nanos: u64) {
        self.nanos.store(nanos, Ordering::Relaxed);
    }
}

impl Clock for MockClock {
    fn now_nanos(&self) -> u64 {
        self.nanos.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_is_monotonic() {
        let clock = SystemClock;
        let a = clock.now_nanos();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = clock.now_nanos();
        assert!(b >= a);
        assert!(b - a >= 1_000_000, "expected at least 1ms, got {}", b - a);
    }

    #[test]
    fn mock_clock_only_moves_when_advanced() {
        let clock = MockClock::new();
        assert_eq!(clock.now_nanos(), 0);
        assert_eq!(clock.now_nanos(), 0);

        assert_eq!(clock.advance(1_500), 1_500);
        assert_eq!(clock.now_nanos(), 1_500);

        clock.advance_secs(0.5);
        assert_eq!(clock.now_nanos(), 500_001_500);
        assert!((clock.now_secs() - 0.500_001_5).abs() < 1e-9);
    }

    #[test]
    fn mock_clock_can_be_set_absolute() {
        let clock = MockClock::starting_at(42);
        assert_eq!(clock.now_nanos(), 42);
        clock.set_nanos(7);
        assert_eq!(clock.now_nanos(), 7);
    }

    #[test]
    fn clock_object_is_usable_behind_trait_object() {
        let clocks: Vec<Box<dyn Clock>> = vec![Box::new(SystemClock), Box::new(MockClock::new())];
        for c in &clocks {
            let _ = c.now_secs();
        }
    }
}