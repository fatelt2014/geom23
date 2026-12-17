// USD 符合性待核：未过契约 §21 三闸
//! 是什么：作用域计时守卫，离开作用域自动累加耗时。
//! 参数和返回：scope(name) -> Option<ScopeGuard>；结果统一从采样表读取。
//! 一般用法：包住一段代码就能计时，不要手动记开始与结束时间。
//! 用在案例：暂无

use core::fmt;

/// 一次剖析统计的聚合结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileEntry {
    pub name: &'static str,
    /// 累计耗时（纳秒）。
    pub total_nanos: u64,
    /// 调用次数。
    pub calls: u64,
    /// 单次最大耗时（纳秒）。
    pub max_nanos: u64,
}

impl ProfileEntry {
    /// 平均耗时（纳秒）。`calls == 0` 时返回 0。
    pub fn mean_nanos(&self) -> u64 {
        self.total_nanos.checked_div(self.calls).unwrap_or(0)
    }
}

impl fmt::Display for ProfileEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:<24} {:>8.3} ms  x{:<6} max {:>7.3} ms",
            self.name,
            self.total_nanos as f64 / 1.0e6,
            self.calls,
            self.max_nanos as f64 / 1.0e6
        )
    }
}

#[cfg(feature = "profile")]
mod imp {

    use super::ProfileEntry;
    use std::sync::{Mutex, OnceLock};

    /// 注入的时钟：返回纳秒。
    static CLOCK: OnceLock<fn() -> u64> = OnceLock::new();

    struct Slot {
        name: &'static str,
        total_nanos: u64,
        calls: u64,
        max_nanos: u64,
    }

    fn slots() -> &'static Mutex<Vec<Slot>> {
        static SLOTS: OnceLock<Mutex<Vec<Slot>>> = OnceLock::new();
        SLOTS.get_or_init(|| Mutex::new(Vec::with_capacity(32)))
    }

    fn lock() -> std::sync::MutexGuard<'static, Vec<Slot>> {
        match slots().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 注入单调时钟。重复调用只有第一次生效。
    pub fn set_clock(clock: fn() -> u64) {
        let _ = CLOCK.set(clock);
    }

    pub fn is_enabled() -> bool {
        CLOCK.get().is_some()
    }

    fn now() -> Option<u64> {
        CLOCK.get().map(|f| f())
    }

    fn index_of(name: &'static str) -> usize {
        let mut guard = lock();
        if let Some(i) = guard.iter().position(|s| s.name == name) {
            return i;
        }
        guard.push(Slot {
            name,
            total_nanos: 0,
            calls: 0,
            max_nanos: 0,
        });
        guard.len() - 1
    }

    fn record(index: usize, elapsed: u64) {
        let mut guard = lock();
        if let Some(slot) = guard.get_mut(index) {
            slot.total_nanos = slot.total_nanos.saturating_add(elapsed);
            slot.calls += 1;
            slot.max_nanos = slot.max_nanos.max(elapsed);
        }
    }

    pub struct ScopeGuard {
        index: usize,
        start: u64,
    }

    impl ScopeGuard {
        pub fn new(name: &'static str) -> Option<Self> {
            let start = now()?;
            Some(Self {
                index: index_of(name),
                start,
            })
        }

        /// 从构造到现在经过的纳秒（不影响 Drop 时写入的统计）。
        pub fn nanos(&self) -> u64 {
            now().map(|n| n.saturating_sub(self.start)).unwrap_or(0)
        }
    }

    impl Drop for ScopeGuard {
        fn drop(&mut self) {
            if let Some(end) = now() {
                record(self.index, end.saturating_sub(self.start));
            }
        }
    }

    pub fn snapshot() -> Vec<ProfileEntry> {
        let guard = lock();
        let mut out: Vec<ProfileEntry> = guard
            .iter()
            .map(|s| ProfileEntry {
                name: s.name,
                total_nanos: s.total_nanos,
                calls: s.calls,
                max_nanos: s.max_nanos,
            })
            .collect();
        out.sort_by(|a, b| b.total_nanos.cmp(&a.total_nanos));
        out
    }

    pub fn reset() {
        lock().clear();
    }
}

#[cfg(not(feature = "profile"))]
mod imp {

    use super::ProfileEntry;

    /// 未开启 feature 时是空函数：不注入时钟，也就永远是关闭状态。
    pub fn set_clock(_clock: fn() -> u64) {}

    pub fn is_enabled() -> bool {
        false
    }

    /// 零大小守卫，`Drop` 为空。
    pub struct ScopeGuard;

    impl ScopeGuard {
        pub fn new(_name: &'static str) -> Option<Self> {
            None
        }

        pub fn nanos(&self) -> u64 {
            0
        }
    }

    pub fn snapshot() -> Vec<ProfileEntry> {
        Vec::new()
    }

    pub fn reset() {}
}

pub use imp::{ScopeGuard, is_enabled, reset, set_clock, snapshot};

/// 开启一个计时作用域，守卫在作用域结束时 drop。
///
/// **未开启 `profile` feature 时返回 `None`**，不要 `unwrap()`。
pub fn scope(name: &'static str) -> Option<ScopeGuard> {
    ScopeGuard::new(name)
}

/// 宏形式：`scope!("render.batch_flush")`。
///
/// 只在当前作用域内绑定一个以 `_` 开头的守卫，避免与其他变量重名。
#[macro_export]
macro_rules! scope {
    ($name:expr) => {
        let _scope_guard = $crate::profile::start_scope($name);
    };
}

#[cfg(all(test, feature = "profile"))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TICKS: AtomicU64 = AtomicU64::new(0);

    fn fake_clock() -> u64 {
        TICKS.fetch_add(1_000, Ordering::Relaxed)
    }

    #[test]
    fn records_elapsed_time_and_calls() {
        set_clock(fake_clock);
        assert!(is_enabled());

        {
            let _g = scope("test_pass");
        }
        {
            let _g = scope("test_pass");
        }

        let snap = snapshot();
        let entry = snap
            .iter()
            .find(|e| e.name == "test_pass")
            .expect("entry must exist");
        assert_eq!(entry.calls, 2);
        assert_eq!(entry.max_nanos, 1_000);
        assert!(entry.total_nanos >= 2_000);
        assert!(format!("{entry}").contains("test_pass"));
    }

    #[test]
    fn scope_macro_compiles() {
        set_clock(fake_clock);
        {
            scope!("macro_pass");
        }
        assert!(snapshot().iter().any(|e| e.name == "macro_pass"));
    }

    #[test]
    fn reset_clears_entries() {
        set_clock(fake_clock);
        {
            let _g = scope("reset_pass");
        }
        reset();
        assert!(!snapshot().iter().any(|e| e.name == "reset_pass"));
    }

    #[test]
    fn nanos_is_readable_mid_scope() {
        set_clock(fake_clock);
        let guard = scope("mid").expect("enabled");
        let _ = guard.nanos();
    }
}

#[cfg(all(test, not(feature = "profile")))]
mod tests {
    use super::*;

    #[test]
    fn disabled_profile_is_a_no_op() {
        assert!(!is_enabled());
        assert!(scope("anything").is_none());
        assert!(snapshot().is_empty());
        // 注入时钟也不会开启统计（编译期已裁掉）。
        set_clock(|| 0);
        assert!(!is_enabled());
    }
}