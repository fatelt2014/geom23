//! 一条探针的读数，与两种量法。
//!
//! 量法只有两种，别自创第三种：
//! - [`run_many`]：跑 N 次取均值。细粒度 API（math 的标量函数）只能这么量——
//!   `Instant::now()` 自身约 58 ns，单次打点会把 2.6 ns 的点积淹掉 22 倍。
//! - [`run_once`]：跑 1 次。毫秒级 API（渲染、布局、解析）用，读数就是真耗时。
//!
//! 成败口径（与契约 `Diagnostics::outcome` 一致，只取布尔）：
//! - 被测函数返回 `Ok` / `Some` → `ok`；
//! - 返回 `Err` / `None` → `!ok`，`note` 记一句为什么（文本只给人看，不进契约）；
//! - panic → `!ok`，`note` 记 `panic`，进程继续跑完剩下的条目。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

/// 被测调用的成败。错误文本只用来打 `note`。
pub type Case = Result<(), String>;

/// 一条探针的读数。
pub struct Probe {
    /// 归属的库，如 `math`。
    pub lib: &'static str,
    /// API 名（带模块前缀），与 `02_API` 清单里的写法一致。
    pub name: &'static str,
    /// 单次平均耗时，纳秒；`!ok` 时为 0，表格里打 `--`。
    pub ns: f64,
    /// 实际跑了多少次。
    pub repeat: u64,
    /// 是否成功。
    pub ok: bool,
    /// 失败原因（人读）。
    pub note: Option<String>,
}

impl Probe {
    /// 自适应单位下的耗时数值。
    pub fn value(&self) -> f64 {
        if self.ns >= 1e6 {
            self.ns / 1e6
        } else if self.ns >= 1e3 {
            self.ns / 1e3
        } else {
            self.ns
        }
    }

    /// 与 [`Probe::value`] 配套的单位。
    pub fn unit(&self) -> &'static str {
        if self.ns >= 1e6 {
            "ms"
        } else if self.ns >= 1e3 {
            "us"
        } else {
            "ns"
        }
    }

    /// 表格里的耗时列，如 `2.65 ns x1e7`。
    pub fn time_cell(&self) -> String {
        if !self.ok {
            return "--".to_string();
        }
        format!("{:.2} {} x{}", self.value(), self.unit(), self.repeat)
    }

    /// 表格里的结果列，如 `ok` / `err(NotFinite)`。
    pub fn result_cell(&self) -> String {
        match (&self.ok, &self.note) {
            (true, _) => "ok".to_string(),
            (false, Some(note)) => format!("err({note})"),
            (false, None) => "err".to_string(),
        }
    }
}

/// 跑 `repeat` 次取均值；第一次出错就停（失败不用跑满）。
pub fn run_many(
    lib: &'static str,
    name: &'static str,
    repeat: u64,
    mut body: impl FnMut() -> Case,
) -> Probe {
    let repeat = repeat.max(1);
    let start = Instant::now();
    // 整体包一次 `catch_unwind`：单次要它太贵，而「第几次崩的」对读数没意义。
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        for _ in 0..repeat {
            // `black_box` 是必须的：没有它，常量输入会被折叠、无副作用的结果会被删掉，
            // 读数会变成 0.00 ns（本项目实测踩过：`mat::dot` 就是这么「跑」出 0 ns 的）。
            match std::hint::black_box(body()) {
                Ok(()) => {}
                Err(why) => return Err(why),
            }
        }
        Ok(())
    }));
    let elapsed = start.elapsed();

    let (ok, note) = match outcome {
        Ok(Ok(())) => (true, None),
        Ok(Err(why)) => (false, Some(why)),
        Err(_) => (false, Some("panic".to_string())),
    };

    Probe {
        lib,
        name,
        ns: if ok {
            elapsed.as_nanos() as f64 / repeat as f64
        } else {
            0.0
        },
        repeat,
        ok,
        note,
    }
}

/// 只跑一次，给毫秒级 API 用。
///
/// 骨架阶段还没有毫秒级条目（要等渲染 / 布局 / 解析的探针进来），先留着。
#[allow(dead_code)]
pub fn run_once(lib: &'static str, name: &'static str, mut body: impl FnMut() -> Case) -> Probe {
    run_many(lib, name, 1, &mut body)
}

/// 把一个值交给编译器屏障，阻止常量折叠。
///
/// 每条探针的输入都要过它，否则「常量输入 + 纯函数」会被提前算完，读数归零。
#[inline]
pub fn keep<T>(value: T) -> T {
    std::hint::black_box(value)
}

/// 空循环的单次开销（纳秒）：耗时低于它的条目，测到的是循环本身。
///
/// 这是读表的前提，不是可选装饰——报告末尾必须给。
pub fn baseline_ns(repeat: u64) -> f64 {
    let repeat = repeat.max(1);
    let mut acc = 0u64;
    let start = Instant::now();
    for i in 0..repeat {
        acc = acc.wrapping_add(std::hint::black_box(i));
    }
    let elapsed = start.elapsed();
    std::hint::black_box(acc);
    elapsed.as_nanos() as f64 / repeat as f64
}

#[cfg(test)]
mod tests {
    use super::{baseline_ns, run_many, run_once};

    #[test]
    fn ok_probe_reports_average_not_total() {
        let p = run_many("t", "noop", 1000, || Ok(()));
        assert!(p.ok);
        assert_eq!(p.repeat, 1000);
        assert!(p.ns >= 0.0);
        assert!(p.note.is_none());
    }

    #[test]
    fn err_stops_at_first_failure_and_keeps_reason() {
        let mut calls = 0u32;
        let p = run_many("t", "boom", 1000, || {
            calls += 1;
            Err("Singular".to_string())
        });
        assert!(!p.ok);
        assert_eq!(p.note.as_deref(), Some("Singular"));
        assert_eq!(calls, 1, "出错就停，不许跑满");
        assert_eq!(p.ns, 0.0, "失败不给耗时，免得被当成 0 ns");
        assert_eq!(p.result_cell(), "err(Singular)");
        assert_eq!(p.time_cell(), "--");
    }

    #[test]
    fn panic_becomes_a_failed_probe_not_a_crash() {
        let p = run_many("t", "explode", 10, || -> super::Case { panic!("炸了") });
        assert!(!p.ok);
        assert_eq!(p.note.as_deref(), Some("panic"));
    }

    #[test]
    fn run_once_runs_exactly_once() {
        let mut calls = 0u32;
        let p = run_once("t", "once", || {
            calls += 1;
            Ok(())
        });
        assert_eq!(calls, 1);
        assert_eq!(p.repeat, 1);
        assert!(p.time_cell().ends_with("x1"));
    }

    #[test]
    fn baseline_is_a_small_positive_number() {
        let b = baseline_ns(100_000);
        assert!(b > 0.0, "基线必须可测：{b}");
        assert!(b < 1000.0, "空循环不该到微秒级：{b} ns");
    }

    #[test]
    fn unit_switches_at_1e3_and_1e6() {
        let mut p = run_many("t", "u", 1, || Ok(()));
        p.ns = 2.5;
        assert_eq!(p.unit(), "ns");
        p.ns = 2500.0;
        assert_eq!(p.unit(), "us");
        assert!((p.value() - 2.5).abs() < 1e-9);
        p.ns = 2_500_000.0;
        assert_eq!(p.unit(), "ms");
    }
}
