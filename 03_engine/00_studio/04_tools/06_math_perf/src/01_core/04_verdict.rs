// 代码风格鸿蒙化
// USD 未涉及：只按方案门槛判「合格 / 优秀 / 未达合格」
//! 判定门槛：逐字对应《数学库优化方案》的验收门槛（百万顶点变换为例）。

use crate::cases::CaseReport;

/// 判定等级（越小越差）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    /// 未达合格线。
    Fail,
    /// 达合格线，未达优秀线。
    Pass,
    /// 达优秀线。
    Excellent,
}

impl Grade {
    /// 中文标签。
    pub fn label(self) -> &'static str {
        match self {
            Grade::Fail => "未达合格",
            Grade::Pass => "合格",
            Grade::Excellent => "优秀",
        }
    }
}

/// 单核耗时门槛（ms / 百万顶点）：合格 ≤3 ms，优秀 ≤1.5 ms。
pub const TIME_PASS_MS_PER_MILLION: f64 = 3.0;
/// 单核耗时优秀线（ms / 百万顶点）。
pub const TIME_GOOD_MS_PER_MILLION: f64 = 1.5;
/// 有效带宽合格线（占单核流式实测带宽基线，≥85%）。
pub const BW_PASS: f64 = 0.85;
/// 有效带宽优秀线（占单核流式实测带宽基线，≥95%）。
pub const BW_GOOD: f64 = 0.95;
/// 浮点误差合格线（渲染容忍）。
pub const ERR_PASS: f64 = 1e-4;
/// 浮点误差优秀线。
pub const ERR_GOOD: f64 = 1e-5;
/// 多核加速比合格线（× 线程数）。
pub const SPEEDUP_PASS: f64 = 0.70;
/// 多核加速比优秀线（× 线程数）。
pub const SPEEDUP_GOOD: f64 = 0.85;

/// 一次判定所用的门槛（按顶点数、实测带宽基线与线程数折算）。
#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    /// 顶点数（耗时门槛按 N / 100 万折算）。
    pub vertices: usize,
    /// 单核流式实测带宽基线（GB/s）。
    pub theory_gbs: f64,
    /// 多核加速比的线程数。
    pub threads: usize,
}

/// 一条用例的判定结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 综合等级（取最差的一项）。
    pub grade: Grade,
    /// 未达合格线的项（中文：耗时 / 带宽 / 分配 / 误差）。
    pub failed: Vec<&'static str>,
}

impl Thresholds {
    /// 单核耗时合格线（ms），按顶点数折算。
    pub fn time_pass_ms(&self) -> f64 {
        TIME_PASS_MS_PER_MILLION * self.vertices as f64 / 1_000_000.0
    }

    /// 单核耗时优秀线（ms），按顶点数折算。
    pub fn time_good_ms(&self) -> f64 {
        TIME_GOOD_MS_PER_MILLION * self.vertices as f64 / 1_000_000.0
    }

    fn note(g: Grade, name: &'static str, grade: &mut Grade, failed: &mut Vec<&'static str>) {
        if g == Grade::Fail {
            failed.push(name);
        }
        if g < *grade {
            *grade = g;
        }
    }

    /// 判一条用例：耗时（仅顶点变换）/ 有效带宽 / 每帧分配 / 浮点误差。
    pub fn judge_case(&self, c: &CaseReport) -> Verdict {
        let mut grade = Grade::Excellent;
        let mut failed: Vec<&'static str> = Vec::new();
        if c.time_gated {
            let g = if c.ms <= self.time_good_ms() {
                Grade::Excellent
            } else if c.ms <= self.time_pass_ms() {
                Grade::Pass
            } else {
                Grade::Fail
            };
            Self::note(g, "耗时", &mut grade, &mut failed);
        }
        let pct = if self.theory_gbs > 0.0 {
            c.gbps() / self.theory_gbs
        } else {
            0.0
        };
        let g = if pct >= BW_GOOD {
            Grade::Excellent
        } else if pct >= BW_PASS {
            Grade::Pass
        } else {
            Grade::Fail
        };
        Self::note(g, "带宽", &mut grade, &mut failed);
        if c.alloc_gated {
            let g = if c.allocs == 0 {
                Grade::Excellent
            } else {
                Grade::Fail
            };
            Self::note(g, "分配", &mut grade, &mut failed);
        }
        let g = if c.max_err <= ERR_GOOD {
            Grade::Excellent
        } else if c.max_err <= ERR_PASS {
            Grade::Pass
        } else {
            Grade::Fail
        };
        Self::note(g, "误差", &mut grade, &mut failed);
        Verdict { grade, failed }
    }

    /// 判多核加速比：合格 ≥0.7×线程数，优秀 ≥0.85×线程数。
    pub fn judge_speedup(&self, speedup: f64) -> Grade {
        let threads = self.threads.max(1) as f64;
        if speedup >= SPEEDUP_GOOD * threads {
            Grade::Excellent
        } else if speedup >= SPEEDUP_PASS * threads {
            Grade::Pass
        } else {
            Grade::Fail
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(ms: f64, bytes: u64, allocs: u64, max_err: f64, time_gated: bool) -> CaseReport {
        CaseReport {
            title: "t",
            ms,
            bytes,
            allocs,
            alloc_bytes: allocs * 64,
            max_err,
            time_gated,
            alloc_gated: true,
        }
    }

    /// 1,000,000 顶点、25 GB/s 本地测试基线（默认运行基线为 27 GB/s）：100 万顶点变换的 64 B/顶点 = 64 MB。
    fn thresholds() -> Thresholds {
        Thresholds {
            vertices: 1_000_000,
            theory_gbs: 25.0,
            threads: 8,
        }
    }

    #[test]
    fn time_thresholds_scale_with_vertices() {
        let t = thresholds();
        assert!((t.time_pass_ms() - 3.0).abs() < 1e-12);
        assert!((t.time_good_ms() - 1.5).abs() < 1e-12);
        let half = Thresholds {
            vertices: 500_000,
            ..t
        };
        assert!((half.time_pass_ms() - 1.5).abs() < 1e-12);
    }

    #[test]
    fn perfect_case_is_excellent() {
        // 1.5 ms + 64 MB → 约 42.7 GB/s（171% 基线）；0 分配；误差 1e-15
        let c = report(1.5, 64_000_000, 0, 1e-15, true);
        let v = thresholds().judge_case(&c);
        assert_eq!(v.grade, Grade::Excellent);
        assert!(v.failed.is_empty());
    }

    #[test]
    fn slow_bandwidth_and_alloc_fail_are_reported() {
        // 10 ms → 6.4 GB/s（25.6% 基线）；2 次分配
        let c = report(10.0, 64_000_000, 2, 1e-15, true);
        let v = thresholds().judge_case(&c);
        assert_eq!(v.grade, Grade::Fail);
        assert_eq!(v.failed, vec!["耗时", "带宽", "分配"]);
    }

    #[test]
    fn error_and_speedup_grades_work() {
        let c = report(10.0, 64_000_000, 0, 1e-3, false);
        let v = thresholds().judge_case(&c);
        assert_eq!(v.grade, Grade::Fail);
        assert_eq!(v.failed, vec!["带宽", "误差"]);
        let t = thresholds();
        assert_eq!(t.judge_speedup(8.0), Grade::Excellent);
        assert_eq!(t.judge_speedup(6.0), Grade::Pass);
        assert_eq!(t.judge_speedup(5.0), Grade::Fail);
    }
}
