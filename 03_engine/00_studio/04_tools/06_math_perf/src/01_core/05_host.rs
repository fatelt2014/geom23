// 代码风格鸿蒙化
// USD 未涉及：只跑基准并收集环境信息
//! 宿主：读机器信息（CPU / 逻辑核 / 指令集 / 库后端标签），跑全部用例，拼一份 [`Report`]。

use geom23_math::ufunc;

use crate::args::{Args, Suite};
use crate::cases::{self, CaseReport, ParallelReport, Ref32Report};
use crate::cases_f32;

/// 预热轮数（不计时，只把缓存 / 分支预测预热）。
const WARMUP_ROUNDS: usize = 1;

/// 机器与运行口径信息。
#[derive(Clone, Debug)]
pub struct HostInfo {
    /// CPU 型号名（Windows 读注册表，失败回退环境变量）。
    pub cpu: String,
    /// 逻辑核数（`std::thread::available_parallelism`）。
    pub logical_cores: usize,
    /// 运行时指令集能力（x86_64：sse4.2 / avx2 / fma / avx512f）。
    pub isa: Vec<(&'static str, bool)>,
    /// `geom23_math::ufunc::backend_label()`（"scalar" / "simd"）。
    pub backend_label: &'static str,
}

/// 一次运行的全部读数。
pub struct Report {
    /// 顶点数。
    pub vertices: usize,
    /// 计时轮数。
    pub rounds: usize,
    /// 单核流式实测带宽基线（GB/s）。
    pub bandwidth_gbs: f64,
    /// 机器信息。
    pub host: HostInfo,
    /// 被测套件标签。
    pub suite: &'static str,
    /// 8 条库 API 用例。
    pub cases: Vec<CaseReport>,
    /// f32 标量参照内核。
    pub f32_refs: Ref32Report,
    /// 多核加速比（单线程运行或 `--threads 1` 时为 `None`）。
    pub parallel: Option<ParallelReport>,
}

/// 跑一轮完整基准。
pub fn run(args: &Args) -> Result<Report, String> {
    let logical_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let host = HostInfo {
        cpu: cpu_name(),
        logical_cores,
        isa: isa_flags(),
        backend_label: ufunc::backend_label(),
    };
    let wl = cases::build_workload(args.vertices);
    let case_reports = match args.suite {
        Suite::F32 => cases_f32::run_all_f32(&wl, args.rounds, WARMUP_ROUNDS)?,
        Suite::F64 => cases::run_all_f64(&wl, args.rounds, WARMUP_ROUNDS)?,
    };
    let f32_refs = cases::run_f32_refs(&wl, args.rounds, WARMUP_ROUNDS);
    let single_ms = case_reports.first().map(|c| c.ms).unwrap_or(0.0);
    let threads = args.threads.unwrap_or(logical_cores).max(1);
    let parallel = if threads > 1 {
        let mut p = match args.suite {
            Suite::F32 => cases_f32::run_parallel_f32(&wl, threads, args.rounds, WARMUP_ROUNDS)?,
            Suite::F64 => cases::run_parallel(&wl, threads, args.rounds, WARMUP_ROUNDS)?,
        };
        p.single_ms = single_ms;
        Some(p)
    } else {
        None
    };
    Ok(Report {
        vertices: args.vertices,
        rounds: args.rounds,
        bandwidth_gbs: args.bandwidth_gbs,
        host,
        suite: args.suite.label(),
        cases: case_reports,
        f32_refs,
        parallel,
    })
}

#[cfg(target_os = "windows")]
fn cpu_name() -> String {
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "/v",
            "ProcessorNameString",
        ])
        .output();
    if let Ok(out) = out {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pos) = text.find("REG_SZ") {
            let name = text[pos + "REG_SZ".len()..].trim();
            if !name.is_empty() {
                return name.to_string();
            }
        }
    }
    fallback_cpu()
}

#[cfg(not(target_os = "windows"))]
fn cpu_name() -> String {
    fallback_cpu()
}

fn fallback_cpu() -> String {
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "未知 CPU".to_string())
}

#[cfg(target_arch = "x86_64")]
fn isa_flags() -> Vec<(&'static str, bool)> {
    vec![
        ("sse4.2", std::arch::is_x86_feature_detected!("sse4.2")),
        ("avx2", std::arch::is_x86_feature_detected!("avx2")),
        ("fma", std::arch::is_x86_feature_detected!("fma")),
        ("avx512f", std::arch::is_x86_feature_detected!("avx512f")),
    ]
}

#[cfg(not(target_arch = "x86_64"))]
fn isa_flags() -> Vec<(&'static str, bool)> {
    Vec::new()
}
