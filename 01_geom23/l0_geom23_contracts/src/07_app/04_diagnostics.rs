//! 诊断契约（Provisional，`00_doc/00_契约.md` §6 应用）。
//!
//! 要点：性能计数器与内存统计。性能面板与 step_log 从这里取数。
//! GPU 侧耗时用 [`GpuTimer`]：与 CPU 阶段耗时并列上报，面板不区分来源。
//!
//! 三条上报口的分工（别混用）：
//! - [`Diagnostics::counter`]：瞬时量，同名覆盖，如「当前常驻网格数」。
//! - [`Diagnostics::sample`]：耗时，同名累加，如「一帧 12.3 ms」。
//! - [`Diagnostics::outcome`]：成败，同名累计次数，如「这个 API 调了 1e7 次、0 次失败」。
//!
//! 想「一次上报耗时 + 成败」用 [`Diagnostics::span`]，别自己连调两个口——
//! 两口的 `name` 写岔了，面板上就会出现「有耗时、没成败」的孤儿行。
//!
//! GPU 区间的成败不塞进 [`GpuSample`]：GPU 失败是后端错误（`ContractError::Backend`），
//! 该走错误回流，采样只记「读回来的耗时」。

/// 诊断上报口。
pub trait Diagnostics {
    /// 上报一个计数器读数（同名覆盖，不累加）。
    fn counter(&mut self, name: &'static str, value: f64);

    /// 上报一次采样，累加型指标用它。
    fn sample(&mut self, name: &'static str, elapsed_ms: f64);

    /// 上报一次调用的成败，`name` 与 [`Diagnostics::sample`] 用同一个。
    ///
    /// 只给布尔：契约层不做错误分类学（见 `error` 模块），错误文本归 `Logger`。
    fn outcome(&mut self, name: &'static str, ok: bool);

    /// 上报当前进程内存占用。
    fn memory(&mut self, bytes: u64);

    /// 一次上报「耗时 + 成败」，给探针与小工具用。
    ///
    /// 默认实现就是连调 [`Diagnostics::sample`] 与 [`Diagnostics::outcome`]；
    /// 实现方若本就是一张表，可以覆盖它少走一趟。
    fn span(&mut self, name: &'static str, elapsed_ms: f64, ok: bool) {
        self.sample(name, elapsed_ms);
        self.outcome(name, ok);
    }
}

/// GPU 计时区间句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GpuTimerId(pub u32);

/// 一次 GPU 耗时采样。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuSample {
    /// 区间标签，与 CPU 阶段名对齐（如 `12_gpu_submit`）。
    pub label: &'static str,
    /// 耗时，毫秒。
    pub elapsed_ms: f64,
}

/// GPU 计时：异步写时间戳、滞后读回，不阻塞提交。
pub trait GpuTimer {
    /// 在命令流中标记起点。
    fn begin(&mut self, label: &'static str) -> GpuTimerId;

    /// 在命令流中标记终点。
    fn end(&mut self, timer: GpuTimerId);

    /// 取回已完成的采样；未完成的区间留在内部，下次再取。
    fn read_back(&mut self) -> Vec<GpuSample>;
}

#[cfg(test)]
mod tests {
    use super::{Diagnostics, GpuSample, GpuTimer, GpuTimerId};

    /// 只记流水的假实现：验证默认 `span` 会同时落到两个口上。
    #[derive(Default)]
    struct Recorder {
        samples: Vec<(&'static str, f64)>,
        outcomes: Vec<(&'static str, bool)>,
        counters: Vec<(&'static str, f64)>,
        memory: u64,
    }

    impl Diagnostics for Recorder {
        fn counter(&mut self, name: &'static str, value: f64) {
            self.counters.push((name, value));
        }

        fn sample(&mut self, name: &'static str, elapsed_ms: f64) {
            self.samples.push((name, elapsed_ms));
        }

        fn outcome(&mut self, name: &'static str, ok: bool) {
            self.outcomes.push((name, ok));
        }

        fn memory(&mut self, bytes: u64) {
            self.memory = bytes;
        }
    }

    #[test]
    fn span_reports_time_and_outcome_together() {
        let mut rec = Recorder::default();
        rec.span("math::dot", 2.65e-6, true);
        rec.span("matrix::inverse", 0.412, false);

        assert_eq!(rec.samples.len(), 2);
        assert_eq!(rec.samples[0], ("math::dot", 2.65e-6));
        assert_eq!(rec.samples[1], ("matrix::inverse", 0.412));

        assert_eq!(
            rec.outcomes,
            vec![("math::dot", true), ("matrix::inverse", false)]
        );
        // 同名同序：面板靠这个对齐两列。
        for (s, o) in rec.samples.iter().zip(rec.outcomes.iter()) {
            assert_eq!(s.0, o.0, "耗时与成败必须同名");
        }
    }

    #[test]
    fn outcome_is_separate_from_sample() {
        let mut rec = Recorder::default();
        rec.sample("frame", 16.6);
        // 只报耗时、不报成败时，成败表必须还是空的（不替调用方编造成败）。
        assert_eq!(rec.outcomes.len(), 0);
        assert_eq!(rec.samples.len(), 1);
    }

    #[test]
    fn memory_and_counter_are_independent() {
        let mut rec = Recorder::default();
        rec.counter("mesh.live", 12.0);
        rec.memory(1024);
        assert_eq!(rec.counters, vec![("mesh.live", 12.0)]);
        assert_eq!(rec.memory, 1024);
        assert_eq!(rec.samples.len(), 0);
        assert_eq!(rec.outcomes.len(), 0);
    }

    /// 判据：GPU 采样的字段就是「标签 + 毫秒」，不许把成败塞进来。
    #[test]
    fn gpu_sample_carries_label_and_ms_only() {
        let s = GpuSample {
            label: "12_gpu_submit",
            elapsed_ms: 3.5,
        };
        assert_eq!(s.label, "12_gpu_submit");
        assert_eq!(s.elapsed_ms, 3.5);
    }

    struct FakeGpu {
        pending: Vec<GpuSample>,
        open: Vec<&'static str>,
    }

    impl GpuTimer for FakeGpu {
        fn begin(&mut self, label: &'static str) -> GpuTimerId {
            self.open.push(label);
            GpuTimerId((self.open.len() - 1) as u32)
        }

        fn end(&mut self, timer: GpuTimerId) {
            let _ = timer;
        }

        fn read_back(&mut self) -> Vec<GpuSample> {
            core::mem::take(&mut self.pending)
        }
    }

    #[test]
    fn gpu_timer_returns_only_completed_samples() {
        let mut gpu = FakeGpu {
            pending: vec![GpuSample {
                label: "a",
                elapsed_ms: 1.0,
            }],
            open: Vec::new(),
        };
        let _id = gpu.begin("b");
        let got = gpu.read_back();
        assert_eq!(got.len(), 1, "未完成的区间不许被读回");
        assert_eq!(got[0].label, "a");
        assert!(gpu.read_back().is_empty(), "读回后清空");
    }
}
