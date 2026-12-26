//! 采样的纯算术：由「窗口时长 + 帧数」算 FPS / 帧耗时，以及整轮汇总。
//!
//! 这里不碰系统、不碰线程、不碰时钟——只吃数、只出数，所以全部可单测。

/// 一个采样窗口的读数（表格一行）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// 自开始起累计经过的秒数。
    pub elapsed_s: f64,
    /// 本窗口实际长度（两次读数之间），秒。
    pub window_s: f64,
    /// CPU 使用率，0..=100。
    pub cpu_pct: f64,
    /// GPU 使用率，0..=100。
    pub gpu_pct: f64,
    /// 本窗口的 FPS；`None` = 没接帧源（不是 0 FPS）。
    pub fps: Option<f64>,
    /// 本窗口的平均帧耗时，毫秒；`None` = 没接帧源或本窗口 0 帧（不装成 0 ms）。
    pub frame_ms: Option<f64>,
}

/// 一个窗口的帧率与平均帧耗时。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRate {
    /// 每秒帧数：窗口帧数 ÷ 窗口秒数。
    pub fps: f64,
    /// 平均帧耗时（毫秒）：窗口毫秒 ÷ 帧数；0 帧给 `None`。
    pub frame_ms: Option<f64>,
}

/// 帧率口径：`FPS = 窗口帧数 ÷ 窗口秒数`；`ms = 窗口毫秒 ÷ 帧数`。
///
/// 窗口时长非法（0 / 负 / 非有限）时读数为 0 FPS、无帧耗时，不除出 NaN / inf。
pub fn frame_rate(window_s: f64, frames: u64) -> FrameRate {
    if !window_s.is_finite() || window_s <= 0.0 {
        return FrameRate {
            fps: 0.0,
            frame_ms: None,
        };
    }
    FrameRate {
        fps: frames as f64 / window_s,
        frame_ms: if frames == 0 {
            None
        } else {
            Some(window_s * 1000.0 / frames as f64)
        },
    }
}

/// 百分比读数归一：非有限值当 0，夹到 0..=100（多进程利用率叠加可能超过 100）。
pub fn clamp_pct(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// 解析采样进程给的一行 `cpu;gpu`；`ERR;ERR` 或坏行给 `None`（跳过，不编数）。
pub fn parse_line(line: &str) -> Option<(f64, f64)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed == "ERR;ERR" {
        return None;
    }
    let (cpu, gpu) = trimmed.split_once(';')?;
    let cpu: f64 = cpu.trim().parse().ok()?;
    let gpu: f64 = gpu.trim().parse().ok()?;
    if !cpu.is_finite() || !gpu.is_finite() {
        return None;
    }
    Some((clamp_pct(cpu), clamp_pct(gpu)))
}

/// 整轮汇总（表尾两行）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    /// CPU 均值。
    pub cpu_avg: f64,
    /// CPU 最高。
    pub cpu_max: f64,
    /// GPU 均值。
    pub gpu_avg: f64,
    /// GPU 最高。
    pub gpu_max: f64,
    /// FPS 均值（只算接了帧源的窗口）。
    pub fps_avg: Option<f64>,
    /// FPS 最低（最差窗口）。
    pub fps_min: Option<f64>,
    /// 帧耗时均值（只算有帧的窗口）。
    pub frame_ms_avg: Option<f64>,
    /// 帧耗时最高。
    pub frame_ms_max: Option<f64>,
}

/// 对整轮样本做汇总；样本为空时均值全 0、帧率类全 `None`。
pub fn summarize(samples: &[Sample]) -> Summary {
    let n = samples.len();
    let avg = |pick: fn(&Sample) -> f64| -> f64 {
        if n == 0 {
            0.0
        } else {
            samples.iter().map(pick).sum::<f64>() / n as f64
        }
    };
    let max = |pick: fn(&Sample) -> f64| -> f64 {
        samples.iter().map(pick).fold(0.0_f64, |acc, v| acc.max(v))
    };

    let fps: Vec<f64> = samples.iter().filter_map(|s| s.fps).collect();
    let fps_avg = if fps.is_empty() {
        None
    } else {
        Some(fps.iter().sum::<f64>() / fps.len() as f64)
    };
    let fps_min = fps.iter().copied().reduce(f64::min);

    let ms: Vec<f64> = samples.iter().filter_map(|s| s.frame_ms).collect();
    let frame_ms_avg = if ms.is_empty() {
        None
    } else {
        Some(ms.iter().sum::<f64>() / ms.len() as f64)
    };
    let frame_ms_max = ms.iter().copied().reduce(f64::max);

    Summary {
        cpu_avg: avg(|s| s.cpu_pct),
        cpu_max: max(|s| s.cpu_pct),
        gpu_avg: avg(|s| s.gpu_pct),
        gpu_max: max(|s| s.gpu_pct),
        fps_avg,
        fps_min,
        frame_ms_avg,
        frame_ms_max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(cpu: f64, gpu: f64, fps: Option<f64>, frame_ms: Option<f64>) -> Sample {
        Sample {
            elapsed_s: 1.0,
            window_s: 1.0,
            cpu_pct: cpu,
            gpu_pct: gpu,
            fps,
            frame_ms,
        }
    }

    #[test]
    fn sixty_frames_over_one_second_is_sixty_fps_and_16_67_ms() {
        let rate = frame_rate(1.0, 60);
        assert!((rate.fps - 60.0).abs() < 1e-9);
        let ms = rate.frame_ms.expect("有帧就有帧耗时");
        assert!((ms - 16.666_666).abs() < 1e-3, "ms = {ms}");
    }

    #[test]
    fn zero_frames_is_a_real_zero_fps_but_no_frame_time() {
        let rate = frame_rate(2.0, 0);
        assert_eq!(rate.fps, 0.0, "接了帧源却一帧没来 = 0 FPS");
        assert!(rate.frame_ms.is_none(), "0 帧不装成 0 ms");
    }

    #[test]
    fn bad_window_never_divides_by_zero() {
        for window in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let rate = frame_rate(window, 10);
            assert_eq!(rate.fps, 0.0);
            assert!(rate.frame_ms.is_none());
        }
    }

    #[test]
    fn parse_line_skips_err_and_bad_lines() {
        assert_eq!(parse_line("12.5;33.0"), Some((12.5, 33.0)));
        assert_eq!(parse_line("ERR;ERR"), None);
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("12.5"), None);
        assert_eq!(parse_line("12.5;abc"), None);
        assert_eq!(parse_line("NaN;1"), None);
    }

    #[test]
    fn parse_line_clamps_percentages_into_range() {
        assert_eq!(parse_line("150; -3"), Some((100.0, 0.0)));
        assert_eq!(clamp_pct(f64::NAN), 0.0);
    }

    #[test]
    fn summarize_averages_and_worst_cases() {
        let samples = [
            sample(10.0, 20.0, Some(60.0), Some(16.0)),
            sample(30.0, 40.0, Some(58.0), Some(17.0)),
            sample(20.0, 60.0, None, None),
        ];
        let s = summarize(&samples);
        assert!((s.cpu_avg - 20.0).abs() < 1e-9);
        assert_eq!(s.cpu_max, 30.0);
        assert!((s.gpu_avg - 40.0).abs() < 1e-9);
        assert_eq!(s.gpu_max, 60.0);
        assert!((s.fps_avg.expect("有帧率") - 59.0).abs() < 1e-9);
        assert_eq!(s.fps_min, Some(58.0), "最差看最低帧率");
        assert!((s.frame_ms_avg.expect("有帧耗时") - 16.5).abs() < 1e-9);
        assert_eq!(s.frame_ms_max, Some(17.0));
    }

    #[test]
    fn summarize_without_frame_source_has_no_frame_numbers() {
        let samples = [sample(5.0, 6.0, None, None)];
        let s = summarize(&samples);
        assert_eq!(s.fps_avg, None);
        assert_eq!(s.fps_min, None);
        assert_eq!(s.frame_ms_avg, None);
        assert_eq!(s.frame_ms_max, None);
        assert_eq!(s.cpu_max, 5.0);
        assert_eq!(s.gpu_max, 6.0);
    }

    #[test]
    fn summarize_empty_is_zero_not_nan() {
        let s = summarize(&[]);
        assert_eq!(s.cpu_avg, 0.0);
        assert_eq!(s.gpu_avg, 0.0);
        assert_eq!(s.fps_avg, None);
        assert_eq!(s.frame_ms_avg, None);
    }
}
