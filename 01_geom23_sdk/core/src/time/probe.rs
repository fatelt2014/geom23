// USD 符合性待核：未过契约 §21 三闸
//! 是什么：分阶段探针，记录一帧内各阶段耗时。
//! 参数和返回：FrameSample::<N>::new(names)；set_enabled(bool)；begin/end(i)；report()。
//! 一般用法：在更新、渲染、界面各阶段边界打点，定位是哪一段慢。
//! 用在案例：暂无

use core::fmt;
use std::time::Duration;

use crate::time::framestat::{DEFAULT_WINDOW, FrameStats, FrameSummary};

/// 一帧的明细。`Copy`：只有数字，展示层随便传。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSample<const N: usize> {
    /// 本帧总耗时（`begin_frame` → `end_frame` 的墙钟差）。
    pub total: Duration,
    /// 各段耗时，顺序与 `StageProbe::names` 一致。
    pub stages: [Duration; N],
    /// 段耗时之和（段重叠时会大于 `total`）。
    pub accounted: Duration,
    /// `total - accounted`；段之和超过总耗时则为 0。
    pub unaccounted: Duration,
}

impl<const N: usize> Default for FrameSample<N> {
    // 手写而不 derive：`[Duration; N]` 在泛型下没有 `Default` 实现。
    fn default() -> Self {
        Self {
            total: Duration::ZERO,
            stages: [Duration::ZERO; N],
            accounted: Duration::ZERO,
            unaccounted: Duration::ZERO,
        }
    }
}

/// 阶段探针。`N` 是段数，编译期定长，热路径零分配。
///
/// 典型用法见模块文档；`N` 取 4～8 就够（超过 8 段的报表没人看得懂）。
#[derive(Debug)]
pub struct StageProbe<const N: usize> {
    names: [&'static str; N],
    /// 每段当前这一轮的起始时间戳；`None` = 没在计时。
    starts: [Option<u64>; N],
    /// 本帧已累计的段耗时。
    frame_stages: [u64; N],
    frame_begin: Option<u64>,
    /// 窗口内的历史分布：每段一份 + 总耗时一份。
    stage_stats: [FrameStats; N],
    total_stats: FrameStats,
    last: Option<FrameSample<N>>,
    unbalanced: u64,
    enabled: bool,
}

impl<const N: usize> StageProbe<N> {
    /// 建一个探针，采样窗口取默认值（120 帧，约 2 秒 @60fps）。
    pub fn new(names: [&'static str; N]) -> Self {
        Self::with_window(names, DEFAULT_WINDOW)
    }

    /// 指定采样窗口的帧数。窗口越小，报表跟手越快、越抖。
    pub fn with_window(names: [&'static str; N], window: usize) -> Self {
        Self {
            names,
            starts: std::array::from_fn(|_| None),
            frame_stages: [0; N],
            frame_begin: None,
            stage_stats: std::array::from_fn(|_| FrameStats::new(window)),
            total_stats: FrameStats::new(window),
            last: None,
            unbalanced: 0,
            enabled: true,
        }
    }

    /// 段名。报表与日志都用它，别在调用方另维护一份字符串。
    pub fn names(&self) -> &[&'static str; N] {
        &self.names
    }

    /// 总开关。关掉后所有接口是空操作，已采到的数据保留。
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            // 关掉时清掉半截的计时，重开后不会算进一段离谱的耗时。
            self.starts = std::array::from_fn(|_| None);
            self.frame_begin = None;
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// 只 `begin` 没 `end`（或反之）的次数。不为零基本就是插桩写错了。
    pub fn unbalanced(&self) -> u64 {
        self.unbalanced
    }

    /// 开一帧。
    pub fn begin_frame(&mut self, now_ns: u64) {
        if !self.enabled {
            return;
        }
        self.frame_begin = Some(now_ns);
        self.frame_stages = [0; N];
    }

    /// 开始计时某一段。
    pub fn begin(&mut self, stage: usize, now_ns: u64) {
        if !self.enabled || stage >= N {
            return;
        }
        if self.starts[stage].is_some() {
            // 同一段重复 begin：保留最早起点（不丢时间），记一次不平衡。
            self.unbalanced = self.unbalanced.wrapping_add(1);
            return;
        }
        self.starts[stage] = Some(now_ns);
    }

    /// 结束某一段的计时，把耗时累加进本帧。
    pub fn end(&mut self, stage: usize, now_ns: u64) {
        if !self.enabled || stage >= N {
            return;
        }
        let Some(start) = self.starts[stage].take() else {
            // 没有对应的 begin：忽略，但记一笔，免得插桩错误被静默。
            self.unbalanced = self.unbalanced.wrapping_add(1);
            return;
        };
        // 时钟回退时按 0 计：宁可少算，也不能溢出成天文数字。
        let elapsed = now_ns.saturating_sub(start);
        self.frame_stages[stage] = self.frame_stages[stage].saturating_add(elapsed);
    }

    /// 结束一帧：落一份明细、推进分布。探针关闭或没开帧时返回 `None`。
    pub fn end_frame(&mut self, now_ns: u64) -> Option<FrameSample<N>> {
        if !self.enabled {
            return None;
        }
        let Some(begin) = self.frame_begin.take() else {
            self.unbalanced = self.unbalanced.wrapping_add(1);
            return None;
        };
        let total = now_ns.saturating_sub(begin);

        let mut stages = [Duration::ZERO; N];
        let mut accounted = 0u64;
        for (index, nanos) in self.frame_stages.iter().enumerate() {
            accounted = accounted.saturating_add(*nanos);
            stages[index] = Duration::from_nanos(*nanos);
        }
        let unaccounted = total.saturating_sub(accounted);

        for (stats, nanos) in self.stage_stats.iter_mut().zip(self.frame_stages.iter()) {
            stats.push(Duration::from_nanos(*nanos));
        }
        self.total_stats.push(Duration::from_nanos(total));

        let sample = FrameSample {
            total: Duration::from_nanos(total),
            stages,
            accounted: Duration::from_nanos(accounted),
            unaccounted: Duration::from_nanos(unaccounted),
        };
        self.last = Some(sample);
        Some(sample)
    }

    /// 最近一次 `end_frame` 的明细。
    pub fn last_frame(&self) -> Option<FrameSample<N>> {
        self.last
    }

    /// 某一段的历史分布。段号越界、或该段还没数据时返回 `None`。
    ///
    /// **会排序**（`FrameStats::summary`），只在展示时调。
    pub fn summary(&mut self, stage: usize) -> Option<FrameSummary> {
        if stage >= N || self.stage_stats[stage].samples() == 0 {
            return None;
        }
        Some(self.stage_stats[stage].summary())
    }

    /// 整帧的历史分布（`begin_frame` → `end_frame`）。
    pub fn total_summary(&mut self) -> FrameSummary {
        self.total_stats.summary()
    }

    /// 平均耗时最大的那一段——「时间花在哪」的第一句话。
    pub fn hottest(&mut self) -> Option<(usize, FrameSummary)> {
        let mut best: Option<(usize, FrameSummary)> = None;
        for stage in 0..N {
            let Some(summary) = self.summary(stage) else {
                continue;
            };
            if best.is_none_or(|(_, current)| summary.avg > current.avg) {
                best = Some((stage, summary));
            }
        }
        best
    }

    /// 清空分布与明细，段名与开关保留。
    pub fn clear(&mut self) {
        for stats in &mut self.stage_stats {
            stats.clear();
        }
        self.total_stats.clear();
        self.last = None;
        self.unbalanced = 0;
    }

    /// 写成文本报表：一行汇总 + 每个段一行。
    ///
    /// 只往 `fmt::Write` 里写，**自己不分配**——传给 `String` 或固定缓冲都行
    /// （面板、日志、控制台摘要共用同一份输出，不会出现两种口径）。
    pub fn report(&mut self, out: &mut impl fmt::Write) -> fmt::Result {
        let total = self.total_summary();
        let fps = if total.avg.is_zero() {
            0.0
        } else {
            1.0e9 / total.avg.as_nanos() as f64
        };
        write!(
            out,
            "frame {:.2}ms ({:.1} fps) over {} samples",
            ms(total.avg),
            fps,
            total.samples
        )?;
        if let Some(last) = self.last {
            write!(
                out,
                " | last {:.2}ms unaccounted {:.2}ms",
                ms(last.total),
                ms(last.unaccounted)
            )?;
        }
        writeln!(out)?;

        for stage in 0..N {
            let Some(summary) = self.summary(stage) else {
                continue;
            };
            let name = self.names[stage];
            let share = if total.avg.is_zero() {
                0.0
            } else {
                summary.avg.as_nanos() as f64 * 100.0 / total.avg.as_nanos() as f64
            };
            writeln!(
                out,
                "  {name:<10} avg {:>7.2}  p50 {:>7.2}  p99 {:>7.2}  max {:>7.2}  {:>5.1}%",
                ms(summary.avg),
                ms(summary.p50),
                ms(summary.p99),
                ms(summary.worst),
                share
            )?;
        }

        if self.unbalanced != 0 {
            writeln!(out, "  unbalanced {:.0} 次（begin/end 没配对）", self.unbalanced)?;
        }
        Ok(())
    }
}

fn ms(value: Duration) -> f64 {
    value.as_nanos() as f64 / 1.0e6
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 3] = ["wait", "logic", "paint"];

    /// 模拟一帧：`begin_frame` → 依次跑 `(段号, 纳秒)` → `end_frame`。
    fn frame<const N: usize>(probe: &mut StageProbe<N>, at: &mut u64, segments: &[(usize, u64)]) {
        probe.begin_frame(*at);
        for (stage, nanos) in segments {
            probe.begin(*stage, *at);
            *at += nanos;
            probe.end(*stage, *at);
        }
        probe.end_frame(*at);
    }

    #[test]
    fn stages_accumulate_into_their_own_buckets() {
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 5_000_000), (1, 1_000_000), (2, 2_000_000)]);

        assert_eq!(probe.summary(0).unwrap().avg, Duration::from_millis(5));
        assert_eq!(probe.summary(1).unwrap().avg, Duration::from_millis(1));
        assert_eq!(probe.summary(2).unwrap().avg, Duration::from_millis(2));
        assert_eq!(probe.total_summary().avg, Duration::from_millis(8));
    }

    #[test]
    fn sample_exposes_each_stage_in_order() {
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 5_000_000), (1, 1_000_000), (2, 2_000_000)]);

        let sample = probe.last_frame().unwrap();
        assert_eq!(sample.stages[0], Duration::from_millis(5));
        assert_eq!(sample.stages[2], Duration::from_millis(2));
        assert_eq!(sample.unaccounted, Duration::ZERO);
    }

    #[test]
    fn unaccounted_is_total_minus_stages() {
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        probe.begin_frame(at);
        at += 4_000_000;
        probe.begin(1, at);
        at += 1_000_000;
        probe.end(1, at);
        at += 2_000_000; // 这段没打点
        let sample = probe.end_frame(at).unwrap();
        assert_eq!(sample.total, Duration::from_millis(7));
        assert_eq!(sample.accounted, Duration::from_millis(1));
        assert_eq!(sample.unaccounted, Duration::from_millis(6));
    }

    #[test]
    fn overlapping_stages_never_go_negative() {
        // 两段都覆盖整帧：段之和 2×total，unaccounted 必须是 0 而不是回绕。
        let mut probe = StageProbe::new(["a", "b"]);
        probe.begin_frame(0);
        probe.begin(0, 0);
        probe.begin(1, 0);
        probe.end(0, 10_000_000);
        probe.end(1, 10_000_000);
        let sample = probe.end_frame(10_000_000).unwrap();
        assert_eq!(sample.unaccounted, Duration::ZERO);
        assert_eq!(sample.accounted.as_millis(), 20);
    }

    #[test]
    fn unbalanced_calls_are_counted_not_panicked() {
        let mut probe = StageProbe::new(NAMES);
        // 没有 begin 就 end。
        probe.end(0, 10);
        // 同段重复 begin：保留最早起点，只记一次不平衡。
        probe.begin(1, 0);
        probe.begin(1, 5);
        probe.begin_frame(0);
        probe.end(1, 8);
        probe.end_frame(8);
        assert_eq!(probe.unbalanced(), 2);
        // 起点保留 0，所以这一段是 8 而不是 3。
        assert_eq!(probe.summary(1).unwrap().last, Duration::from_nanos(8));
    }

    #[test]
    fn clock_regression_counts_as_zero() {
        let mut probe = StageProbe::new(["a"]);
        probe.begin_frame(100);
        probe.begin(0, 50);
        probe.end(0, 10); // 回退：不能溢出成天文数字
        probe.end_frame(100);
        assert_eq!(probe.summary(0).unwrap().last, Duration::ZERO);
    }

    #[test]
    fn out_of_range_stage_is_ignored() {
        let mut probe = StageProbe::new(NAMES);
        probe.begin_frame(0);
        probe.begin(99, 0);
        probe.end(99, 1_000_000);
        let sample = probe.end_frame(1_000_000).unwrap();
        assert_eq!(sample.accounted, Duration::ZERO);
        assert_eq!(probe.unbalanced(), 0);
    }

    #[test]
    fn disabled_probe_records_nothing() {
        let mut probe = StageProbe::new(NAMES);
        probe.set_enabled(false);
        probe.begin_frame(0);
        probe.begin(0, 0);
        probe.end(0, 10_000_000);
        assert!(probe.end_frame(10_000_000).is_none());
        assert_eq!(probe.total_summary().samples, 0);
        assert!(probe.summary(0).is_none());

        // 重开后不会把关掉期间的半截计时算进来。
        probe.set_enabled(true);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 1_000_000)]);
        assert_eq!(probe.summary(0).unwrap().avg, Duration::from_millis(1));
    }

    #[test]
    fn window_keeps_only_the_latest_frames() {
        let mut probe = StageProbe::with_window(["a"], 4);
        let mut at = 0;
        for _ in 0..10 {
            frame(&mut probe, &mut at, &[(0, 1_000_000)]);
        }
        assert_eq!(probe.total_summary().samples, 4);
    }

    #[test]
    fn hottest_points_at_the_slowest_stage() {
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 1_000_000), (1, 9_000_000), (2, 2_000_000)]);
        let (stage, summary) = probe.hottest().unwrap();
        assert_eq!(stage, 1);
        assert_eq!(summary.avg, Duration::from_millis(9));
    }

    #[test]
    fn report_lists_every_stage_with_its_share() {
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 5_000_000), (1, 3_000_000), (2, 2_000_000)]);

        let mut out = String::new();
        probe.report(&mut out).unwrap();
        // 5 + 3 + 2 = 10ms → 100 fps；wait 占一半。
        assert!(out.contains("100.0 fps"), "report = {out}");
        assert!(out.contains("wait"), "report = {out}");
        assert!(out.contains("50.0%"), "report = {out}");
        // 段之和等于总耗时：不该报「不平衡」。
        assert!(!out.contains("不平衡"), "report = {out}");
    }

    #[test]
    fn report_fits_a_stack_buffer_without_allocating() {
        // 探针要嵌进日志与面板，报表得能写进固定缓冲（这里用 512 字节把长度钉住）。
        let mut probe = StageProbe::new(NAMES);
        let mut at = 0;
        frame(&mut probe, &mut at, &[(0, 1_000_000), (1, 2_000_000), (2, 3_000_000)]);

        struct Fixed {
            buf: [u8; 512],
            len: usize,
        }
        impl fmt::Write for Fixed {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                let end = self.len + s.len();
                if end > self.buf.len() {
                    return Err(fmt::Error);
                }
                self.buf[self.len..end].copy_from_slice(s.as_bytes());
                self.len = end;
                Ok(())
            }
        }

        let mut fixed = Fixed {
            buf: [0; 512],
            len: 0,
        };
        probe.report(&mut fixed).unwrap();
        let text = core::str::from_utf8(&fixed.buf[..fixed.len]).unwrap();
        assert!(text.contains("paint"), "text = {text}");
    }
}