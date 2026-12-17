// USD 符合性待核：未过契约 §21 三闸
//! 稳态零分配门禁自检。
//!
//! `unsafe impl GlobalAlloc` 只允许在 `tests/` / `tools/`，不进 `core`
//! （`core` 是 `forbid(unsafe_code)`）。本文件把门禁工具从 `tools/` 引入。
include!("../../../tools/steady_alloc/mod.rs");

/// 稳态零分配门禁自检，两段用例串行在同一个用例里跑：
///
/// - (a) 稳态循环零分配时，门禁必须通过；
/// - (b) 稳态里人为 `Vec::with_capacity(1)` 时，门禁必须报错——证明门禁真的能抓。
///
/// 全局分配器计数是进程级的，不能跨用例分片；两段顺序执行、段间 `start_warmup`
/// 清零，避免互相污染基线。
#[test]
fn steady_alloc_gate() {
    // ── (a) 稳态循环零分配，门禁必须通过 ──────────────────────────────
    start_warmup();

    // 冷路径：前 100 帧允许分配（模拟首帧惰性初始化、一次性缓冲）。
    for frame in 0..100 {
        let scratch: Vec<u8> = Vec::with_capacity(8);
        let _ = scratch.len();
        let _ = frame;
    }
    begin_steady(100);

    // 稳态循环：只用栈上缓冲，不产生堆分配。
    let mut buf = [0u8; 16];
    for frame in 100..300 {
        buf[0] = buf[0].wrapping_add(1);
        let _ = &buf[..];
        let report = Gate::check(frame).expect("稳态循环不应有堆分配");
        assert_eq!(report.alloc_delta, 0);
        assert_eq!(report.realloc_delta, 0);
    }

    // ── (b) 稳态里人为新开堆 Vec，门禁必须报错 ────────────────────────
    start_warmup();
    begin_steady(0);

    let mut holder: Vec<u8> = Vec::new();
    for frame in 0..5 {
        if frame == 3 {
            // 稳态里人为新开一个堆 Vec：门禁必须在这一帧抓到。
            let leaked: Vec<u8> = Vec::with_capacity(1);
            holder.push(7);
            let _ = leaked;
        }
        let outcome = Gate::check(frame);
        if frame >= 3 {
            let err = outcome.expect_err("稳态分配必须被门禁抓到");
            assert_eq!(err.first_alloc_frame, 3);
            assert!(err.alloc_delta > 0);
        } else {
            assert!(outcome.is_ok());
        }
    }
    let _ = holder;
}
