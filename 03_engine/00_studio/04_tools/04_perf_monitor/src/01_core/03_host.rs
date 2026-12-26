//! 采样循环：拉起一个常驻 PowerShell 子进程，它每输出一行 `cpu;gpu` 就是一拍；
//! 每收到一行算一个采样窗口：读 CPU / GPU，取走本窗口的帧数，算 FPS 与 ms。
//!
//! 为什么常驻一个子进程而不是每拍新起：Windows 上一次 CIM 查询的进程冷启动要好几秒，
//! 常驻后每拍只要约 0.6 s（CPU 约 0.3 s + GPU 约 0.35 s）。
//!
//! Windows 侧读的是语言无关的 CIM 类（`Win32_PerfFormattedData_*`）：
//! - CPU：`Win32_PerfFormattedData_PerfOS_Processor` 的 `_Total` → `PercentProcessorTime`；
//! - GPU：`Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine`，按引擎类型
//!   （`engtype_3D` / `Copy` / …）把各进程的 `UtilizationPercentage` 求和，取最高一路
//!   （任务管理器「GPU」总利用率同口径），夹到 0..100；没有 GPU 引擎计数器（老系统 / 虚拟机）时记 0。

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::args::Args;
use crate::frames;
use crate::sample::{self, Sample, Summary};

/// 一次运行的产物：逐窗口样本 + 汇总 + 帧源说明。
pub struct Report {
    /// 逐窗口读数（表格行）。
    pub samples: Vec<Sample>,
    /// 整轮汇总。
    pub summary: Summary,
    /// 帧源说明；`None` = 未接帧源。
    pub source_label: Option<String>,
    /// stdin 帧源是否已读到 EOF。
    pub stdin_ended: bool,
}

/// 采样脚本（Windows PowerShell）。节拍由环境变量 `PERF_MONITOR_INTERVAL_MS` 传入。
/// 只用单引号，避免经由 `-Command` 传参时的引号转义问题。
#[cfg(target_os = "windows")]
const SAMPLER_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$interval = [int]$env:PERF_MONITOR_INTERVAL_MS
if ($interval -lt 200) { $interval = 1000 }
$sw = [Diagnostics.Stopwatch]::StartNew()
while ($true) {
  $tick = $sw.ElapsedMilliseconds
  $total = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Processor | Where-Object { $_.Name -eq '_Total' } | Select-Object -First 1
  $eng = @{}
  foreach ($e in (Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine)) {
    $u = [double]$e.UtilizationPercentage
    if ($u -le 0.0) { continue }
    if ($e.Name -match 'engtype_(.+)$') {
      $k = $Matches[1]
      if ($eng.ContainsKey($k)) { $eng[$k] = [double]$eng[$k] + $u } else { $eng[$k] = $u }
    }
  }
  $gpu = 0.0
  foreach ($v in $eng.Values) { if ($v -gt $gpu) { $gpu = $v } }
  if ($gpu -gt 100.0) { $gpu = 100.0 }
  if ($null -eq $total) {
    [Console]::Out.WriteLine('ERR;ERR')
  } else {
    [Console]::Out.WriteLine(('{0:F1};{1:F1}' -f [double]$total.PercentProcessorTime, $gpu))
  }
  [Console]::Out.Flush()
  $spent = $sw.ElapsedMilliseconds - $tick
  if ($spent -lt $interval) { Start-Sleep -Milliseconds ([int]($interval - $spent)) }
}
"#;

/// 跑一轮采样。
#[cfg(target_os = "windows")]
pub fn run(args: &Args) -> Result<Report, String> {
    use std::process::{Command, Stdio};

    let stop = Arc::new(AtomicBool::new(false));
    let running = match args.frame_source {
        Some(source) => Some(frames::start(source, Arc::clone(&stop))?),
        None => None,
    };

    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SAMPLER_SCRIPT])
        .env("PERF_MONITOR_INTERVAL_MS", args.interval_ms.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("拉不起 powershell（CPU/GPU 采样走 Windows CIM 性能计数器）：{e}"))?;
    let stdout = child.stdout.take().ok_or("powershell 没有 stdout 管道")?;

    let started = Instant::now();
    let mut last = started;
    let mut samples = Vec::new();
    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        let Some((cpu_pct, gpu_pct)) = sample::parse_line(&line) else {
            continue;
        };
        let now = Instant::now();
        let window_s = now.duration_since(last).as_secs_f64();
        last = now;
        let (fps, frame_ms) = match running.as_ref() {
            Some(src) => {
                let rate = sample::frame_rate(window_s, src.tally.take());
                (Some(rate.fps), rate.frame_ms)
            }
            None => (None, None),
        };
        samples.push(Sample {
            elapsed_s: now.duration_since(started).as_secs_f64(),
            window_s,
            cpu_pct,
            gpu_pct,
            fps,
            frame_ms,
        });
        if now.duration_since(started).as_secs_f64() >= args.seconds {
            break;
        }
    }

    stop.store(true, Ordering::Relaxed);
    let _ = child.kill();
    let _ = child.wait();

    if samples.is_empty() {
        return Err("采样进程一行读数都没给出（powershell 不可用，或 CIM 性能计数器缺失）".into());
    }
    let source_label = running.as_ref().map(|s| match s.bound_port {
        Some(port) => format!("UDP 127.0.0.1:{port}（一个数据报 = 一帧）"),
        None => s.label.clone(),
    });
    Ok(Report {
        summary: sample::summarize(&samples),
        source_label,
        stdin_ended: running
            .as_ref()
            .map(|s| s.ended.load(Ordering::Relaxed))
            .unwrap_or(false),
        samples,
    })
}

/// 非 Windows：CPU / GPU 采样还没铺到别的平台（FPS 帧源与统计算法本身跨平台）。
#[cfg(not(target_os = "windows"))]
pub fn run(_args: &Args) -> Result<Report, String> {
    Err("perf_monitor 的 CPU/GPU 采样目前只实现 Windows（CIM 性能计数器）；FPS 帧源与统计算法跨平台。".into())
}
