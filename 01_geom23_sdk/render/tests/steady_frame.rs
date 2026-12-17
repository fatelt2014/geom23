// USD 符合性待核：未过契约 §21 三闸
//! 稳态零分配门禁测试（#27）：计数分配器来自 `tools/steady_alloc`，预热 100 帧后对照基线，
//! 报告稳态每帧 alloc / realloc 增量。单线程清屏路径先测——剔除与提交缓冲的复用是否真零分配，
//! 读数以这里的 `alloc_delta` 为准。

include!("../../../tools/steady_alloc/mod.rs");

use geom23_core::math::color::Color;
use geom23_render::soft::SoftRenderer;

#[test]
fn steady_clear_frame_allocations() {
    start_warmup();
    let mut renderer = SoftRenderer::new(320, 240);
    // 单线程清屏：先隔离「缓冲复用」这件事，不把线程启动开销算进分配读数。
    renderer.set_threads(1);

    // 冷路径：首帧惰性初始化允许分配。
    for _ in 0..100 {
        renderer.begin_frame(Color::BLACK);
    }
    begin_steady(100);

    let mut last_report: Option<Report> = None;
    let mut last_violation: Option<Violation> = None;
    for frame in 101..201 {
        renderer.begin_frame(Color::BLACK);
        match Gate::check(frame) {
            Ok(report) => last_report = Some(report),
            Err(violation) => last_violation = Some(violation),
        }
    }

    match (last_report, last_violation) {
        (Some(report), None) => eprintln!(
            "稳态清屏帧（帧 {}）：alloc_delta {}, realloc_delta {}, dealloc_delta {}, bytes_delta {}",
            report.frame, report.alloc_delta, report.realloc_delta, report.dealloc_delta, report.bytes_delta
        ),
        (None, Some(violation)) => eprintln!(
            "稳态清屏帧出现分配：alloc_delta {}, realloc_delta {}, bytes_delta {}（{}）",
            violation.alloc_delta, violation.realloc_delta, violation.bytes_delta, violation.suggestion()
        ),
        other => panic!("门禁返回异常：{other:?}"),
    }
}
