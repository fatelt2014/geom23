//! 终端输出：每拍一行，**每个数值都标明是什么数据、带单位**，不做裸列表格。
//!
//! 读数经契约 `Diagnostics` 上报后，表尾再用中文标注把上报口与最后一拍值/均值打出来。

use api_probe::sink::ProbeSink;

use crate::host::Report;

/// 帧率格：`60.6 FPS`；没接帧源给 `--`。
fn fps_text(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{v:.1} FPS"),
        None => "--".to_string(),
    }
}

/// 帧耗时格：`16.5 ms`；没接帧源或本拍 0 帧给 `--`。
fn ms_text(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{v:.1} ms"),
        None => "--".to_string(),
    }
}

/// 打整张读数表。
pub fn print(report: &Report) {
    println!("perf_monitor · 性能监视（每拍一行，每个数值都标注数据项与单位）");
    match &report.source_label {
        Some(label) => {
            let ended = if report.stdin_ended {
                "；stdin 已读到 EOF，之后窗口不再有新帧"
            } else {
                ""
            };
            println!("帧源：{label}{ended}（收到一次标记 = 被测应用画完一帧）");
        }
        None => {
            println!("帧源：无（帧率与帧耗时两列显示 --；用 --demo / --port / --stdin 接帧标记）")
        }
    }
    println!(
        "口径：CPU 使用率 = 系统总体（_Total）；GPU 使用率 = 各引擎按进程求和后的最高一路（同任务管理器「GPU」总利用率），夹到 100"
    );
    println!(
        "口径：帧率 = 本拍窗口内帧数 ÷ 窗口秒数；帧耗时 = 窗口毫秒 ÷ 帧数（本拍平均帧耗时；0 帧不装成 0 ms）"
    );
    println!();

    for (index, s) in report.samples.iter().enumerate() {
        println!(
            "第 {} 拍｜经过 {:.2} s｜CPU 使用率 {:.1}%｜GPU 使用率 {:.1}%｜帧率 {}｜帧耗时 {}",
            index + 1,
            s.elapsed_s,
            s.cpu_pct,
            s.gpu_pct,
            fps_text(s.fps),
            ms_text(s.frame_ms),
        );
    }

    println!();
    let m = &report.summary;
    println!(
        "汇总｜均值｜CPU 使用率 {:.1}%｜GPU 使用率 {:.1}%｜帧率 {}｜帧耗时 {}",
        m.cpu_avg,
        m.gpu_avg,
        fps_text(m.fps_avg),
        ms_text(m.frame_ms_avg),
    );
    // 最差：CPU / GPU 取最高、帧率取最低、帧耗时取最高（括号里直接写明是最高还是最低）。
    let worst_fps = match m.fps_min {
        Some(v) => format!("{v:.1} FPS（最低）"),
        None => "--".to_string(),
    };
    let worst_ms = match m.frame_ms_max {
        Some(v) => format!("{v:.1} ms（最高）"),
        None => "--".to_string(),
    };
    println!(
        "汇总｜最差｜CPU 使用率 {:.1}%（最高）｜GPU 使用率 {:.1}%（最高）｜帧率 {worst_fps}｜帧耗时 {worst_ms}",
        m.cpu_max, m.gpu_max,
    );
}

/// counter 名 → 给人看的数据项名（带上报口名）。
fn counter_title(name: &str) -> &str {
    match name {
        "perf::cpu_pct" => "CPU 使用率（counter perf::cpu_pct）",
        "perf::gpu_pct" => "GPU 使用率（counter perf::gpu_pct）",
        "perf::fps" => "帧率（counter perf::fps）",
        other => other,
    }
}

/// counter 名 → 单位后缀。
fn counter_unit(name: &str) -> &'static str {
    match name {
        "perf::cpu_pct" | "perf::gpu_pct" => "%",
        "perf::fps" => " FPS",
        _ => "",
    }
}

/// 打契约 `Diagnostics` 上报的读数（读数出口与性能面板 / step_log 同一个口）。
pub fn print_diagnostics(sink: &ProbeSink) {
    println!();
    println!("契约 Diagnostics 上报（与性能面板 / step_log 同一个读数口）：");
    for (name, value) in sink.counters() {
        println!(
            "  {}：最后一拍 {:.1}{}",
            counter_title(name),
            value,
            counter_unit(name),
        );
    }
    for row in sink.rows() {
        let title = if row.name == "perf::frame_ms" {
            "帧耗时（span perf::frame_ms）"
        } else {
            row.name
        };
        let mean = match row.mean_ms() {
            Some(ms) => format!("{ms:.2} ms"),
            None => "--".to_string(),
        };
        println!(
            "  {title}：平均 {mean}｜上报 {} 次｜成功 {} 次｜失败 {} 次",
            row.samples, row.ok, row.failed,
        );
    }
}
