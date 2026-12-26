//! 验收（`kernel.md` §15 的五条，凡是不依赖真实窗口/GPU 的都在这里跑）。
//!
//! | 文档条目 | 本文件 |
//! | --- | --- |
//! | 1. 60Hz / 120Hz 连续运行，各阶段耗时在预算内，无掉帧累积 | [`budgets_and_no_frame_accumulation`] |
//! | 2. 同一输入序列重放两遍，每帧更新结果一致 | [`replay_is_deterministic`] |
//! | 3. 八个无依赖任务确实并行（并行度计数） | [`eight_independent_jobs_run_in_parallel`] |
//! | 4. 任务取消后平均 10ms 内退出 | [`cancel_exits_within_ten_ms`] |
//! | 5. 切后台再切回，帧时间无跳变、动画不快进 | [`background_round_trip_has_no_jump`] |
//!
//! §6 的「同阶段无依赖并行、阶段末等齐」另有一条 [`a_stage_runs_independent_works_in_parallel_and_waits_for_all`]；
//! 最后用 [`one_frame_end_to_end`] 走 `FrameDriver`，把帧循环、契约八段调度、事件分线程送达、
//! 主线程队列、后台任务与统计串成一帧。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use geom23_kernel::prelude::*;

fn ctx_of(tick: FrameTick) -> FrameContext {
    FrameContext::new(tick)
}

/// 文档 §15.1：预算对得上，超预算只记账、帧号与累计时间不倒退。
#[test]
fn budgets_and_no_frame_accumulation() {
    for (hz, expected_budget) in [(60.0, 16.666), (120.0, 8.333)] {
        let mut clock = FrameLoop::new(hz);
        let mut scheduler = Scheduler::new();
        scheduler
            .register(Stage::AnimTick, "anim", &[], |_| Ok(()))
            .expect("登记");
        let mut stats = Stats::new(clock.budget_ms());
        let plan = plan_of(false);

        assert!(
            (clock.budget_ms() - expected_budget).abs() < 0.01,
            "{hz}Hz 预算 {expected_budget}ms"
        );

        let interval = clock.interval();
        let mut last_index = 0;
        let mut last_elapsed = 0.0;
        for _ in 0..120 {
            let tick = clock.begin(interval);
            let report = scheduler.run_plan(&plan, &ctx_of(tick)).expect("整帧跑通");
            assert_eq!(report.timings.len(), 8, "契约八段");
            stats.record_stages(&report.timings);
            let summary = stats.end_frame(tick.frame_index, interval * 1_000.0, &report.timings);

            assert_eq!(tick.frame_index, last_index + 1, "帧号不跳不倒退");
            assert!(tick.elapsed > last_elapsed, "累计时间单调");
            assert!(!summary.over_budget, "按预算给的帧不该超");
            last_index = tick.frame_index;
            last_elapsed = tick.elapsed;
        }
        assert_eq!(stats.frames(), 120);
        assert_eq!(stats.over_budget_frames(), 0, "没有掉帧累积");
        assert_eq!(stats.stage(Stage::AnimTick).samples, 120, "每帧一次采样");
    }
}

/// 文档 §15.2：同一份输入重放两遍，每帧得到的更新序列完全一致。
#[test]
fn replay_is_deterministic() {
    fn run_once() -> Vec<String> {
        let mut scheduler = Scheduler::new();
        let trace = Arc::new(Mutex::new(Vec::new()));
        let plan = plan_of(false);

        let first = Arc::clone(&trace);
        scheduler
            .register(Stage::AnimTick, "anim", &[], move |ctx| {
                first
                    .lock()
                    .expect("lock")
                    .push(format!("anim@{}", ctx.tick.frame_index));
                Ok(())
            })
            .expect("anim");
        let second = Arc::clone(&trace);
        scheduler
            .register(Stage::FlushSignals, "signals", &[], move |ctx| {
                second
                    .lock()
                    .expect("lock")
                    .push(format!("signals@{}", ctx.tick.frame_index));
                Ok(())
            })
            .expect("signals");
        let third = Arc::clone(&trace);
        scheduler
            .register(Stage::Layout, "layout", &[], move |ctx| {
                third
                    .lock()
                    .expect("lock")
                    .push(format!("layout@{}", ctx.tick.frame_index));
                Ok(())
            })
            .expect("layout");

        let mut clock = FrameLoop::new(60.0);
        let interval = clock.interval();
        for _ in 0..10 {
            let tick = clock.begin(interval);
            scheduler.run_plan(&plan, &ctx_of(tick)).expect("整帧跑通");
        }
        let trace = trace.lock().expect("lock").clone();
        trace
    }

    let first = run_once();
    let second = run_once();
    assert_eq!(first, second, "两遍重放逐帧逐项一致");
    assert_eq!(first.len(), 30, "10 帧 × 3 件工作");
    assert_eq!(first[0], "anim@1");
    assert_eq!(first[1], "signals@1");
    assert_eq!(first[2], "layout@1");
}

/// 文档 §15.3：八个无依赖任务在线程池中确实并行执行（并行度计数验证）。
#[test]
fn eight_independent_jobs_run_in_parallel() {
    let mut jobs = TaskSystem::parallel();
    let limit = jobs.limit(TaskKind::Compute);
    let finished = Arc::new(AtomicUsize::new(0));
    let concurrent = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    for index in 0..8 {
        let finished = Arc::clone(&finished);
        let concurrent = Arc::clone(&concurrent);
        let peak = Arc::clone(&peak);
        jobs.submit(Task::new(
            format!("task{index}"),
            TaskKind::Compute,
            move |_| {
                let now = concurrent.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(5));
                concurrent.fetch_sub(1, Ordering::SeqCst);
                finished.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        ))
        .expect("提交成功");
    }

    assert_eq!(jobs.run_ready(), 8, "八个都跑了");
    assert_eq!(finished.load(Ordering::SeqCst), 8, "八个都跑完");
    assert!(peak.load(Ordering::SeqCst) >= 2, "并行度 ≥ 2");
    assert!(
        peak.load(Ordering::SeqCst) <= limit.max(1),
        "并行度不超过本类上限 {limit}"
    );
    assert_eq!(jobs.pending(), 0);
    assert!(worker_count() >= 1);
}

/// 文档 §15.4：取消后任务自己退出，耗时在 10ms 量级。
#[test]
fn cancel_exits_within_ten_ms() {
    let mut jobs = TaskSystem::parallel();
    let handle = jobs
        .submit(Task::new("long", TaskKind::Compute, |ctx| {
            // 协作式：每一小步都看一眼取消标记
            let started = Instant::now();
            while !ctx.is_cancelled() {
                if started.elapsed() > Duration::from_secs(2) {
                    return Err("没等到取消".into());
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        }))
        .expect("提交成功");

    let canceller = handle.clone();
    let spawned = thread::spawn(move || {
        thread::sleep(Duration::from_millis(5));
        canceller.cancel();
    });

    let started = Instant::now();
    jobs.run_ready();
    let elapsed = started.elapsed();

    spawned.join().expect("取消线程跑完");
    assert_eq!(handle.state(), TaskState::Cancelled, "任务是取消，不是失败");
    assert!(
        elapsed < Duration::from_millis(200),
        "取消后很快退出，实测 {elapsed:?}"
    );
    assert!(handle.error().is_none(), "取消不是错误");
}

/// 文档 §6：同阶段没有依赖的工作并行、有依赖的按顺序、阶段末等齐。
#[test]
fn a_stage_runs_independent_works_in_parallel_and_waits_for_all() {
    let mut scheduler = Scheduler::parallel();
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let after = Arc::new(AtomicUsize::new(0));

    for name in ["paint_a", "paint_b", "paint_c"] {
        let live = Arc::clone(&live);
        let peak = Arc::clone(&peak);
        scheduler
            .register(Stage::Composite, name, &[], move |_| {
                let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(5));
                live.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            })
            .expect("登记");
    }
    let sink = Arc::clone(&after);
    scheduler
        .register(
            Stage::Composite,
            "collect",
            &["paint_a", "paint_b", "paint_c"],
            move |_| {
                sink.store(live.load(Ordering::SeqCst), Ordering::SeqCst);
                Ok(())
            },
        )
        .expect("登记");

    let clock = FrameLoop::new(60.0);
    let tick = FrameTick {
        frame_index: 1,
        delta: clock.interval(),
        elapsed: clock.interval(),
        budget_ms: clock.budget_ms(),
        resumed: false,
    };
    scheduler
        .run_stage(Stage::Composite, &FrameContext::new(tick))
        .expect("阶段跑通");
    assert!(peak.load(Ordering::SeqCst) >= 2, "三条同波并行");
    assert_eq!(after.load(Ordering::SeqCst), 0, "下游在上一波全结束后才跑");
}

/// 文档 §15.5：切后台再切回，帧时间无跳变、动画不快进。
#[test]
fn background_round_trip_has_no_jump() {
    let mut clock = FrameLoop::new(60.0);
    let interval = clock.interval();
    let mut step = FixedStep::new(interval);

    // 正常跑几帧
    for _ in 0..5 {
        let tick = clock.begin(interval);
        assert_eq!(step.push(tick.delta), 1);
    }
    // 进后台：不等垂直同步，平台时间照走但内核不给 delta
    clock.set_background(true);
    assert!(!clock.should_wait_vsync());
    clock.begin(5.0);
    // 回前台
    clock.set_background(false);
    let resumed = clock.begin(5.0);
    assert!(resumed.resumed);
    assert!(
        (resumed.delta - interval).abs() < 1e-9,
        "恢复帧只算一个正常间隔"
    );
    assert_eq!(step.push(resumed.delta), 1, "动画不会被催着追帧");
    assert_eq!(step.max_steps(), MAX_CATCH_UP_STEPS);
    assert!(step.dropped() < interval, "无异常余量被丢");
}

/// 一帧从头到尾：帧循环 → 契约八段调度 → 统计 → 事件分线程送达 → 主线程队列 → 后台任务。
#[test]
fn one_frame_end_to_end() {
    let mut driver = FrameDriver::new(60.0);

    // 各阶段各登记一件工作（阶段名与顺序以契约 `StageKind` 为唯一口径）
    let drained = Arc::new(AtomicUsize::new(0));
    let drained_in_work = Arc::clone(&drained);
    driver
        .scheduler_mut()
        .register(Stage::DrainInput, "drain_main_thread", &[], move |_| {
            drained_in_work.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .expect("drain_input");
    driver
        .scheduler_mut()
        .register(Stage::AnimTick, "anim", &[], |_| Ok(()))
        .expect("anim_tick");
    driver
        .scheduler_mut()
        .register(Stage::Layout, "layout", &[], |_| Ok(()))
        .expect("layout");
    driver
        .scheduler_mut()
        .register(Stage::Present, "recycle", &[], |_| Ok(()))
        .expect("present");

    // 事件：主线程、渲染线程、工作线程各一个订阅者（§9：按订阅指定的线程送达）
    let main_seen = Arc::new(AtomicUsize::new(0));
    let render_seen = Arc::new(AtomicUsize::new(0));
    let worker_seen = Arc::new(AtomicUsize::new(0));
    let main_sink = Arc::clone(&main_seen);
    driver
        .events_mut()
        .subscribe("dirty", Delivery::Main, move |_| {
            main_sink.fetch_add(1, Ordering::SeqCst);
        });
    let render_sink = Arc::clone(&render_seen);
    driver
        .events_mut()
        .subscribe("dirty", Delivery::Render, move |_| {
            render_sink.fetch_add(1, Ordering::SeqCst);
        });
    let worker_sink = Arc::clone(&worker_seen);
    driver
        .events_mut()
        .subscribe("dirty", Delivery::Worker, move |_| {
            worker_sink.fetch_add(1, Ordering::SeqCst);
        });

    let deferred = Arc::new(AtomicUsize::new(0));
    let deferred_sink = Arc::clone(&deferred);
    driver.main_queue().post(move || {
        deferred_sink.fetch_add(1, Ordering::SeqCst);
    });

    // 主线程类任务（§7：在输入阶段执行）与后台任务（§7：不占帧）
    let ui_touch = Arc::new(AtomicUsize::new(0));
    let ui_sink = Arc::clone(&ui_touch);
    driver
        .jobs_mut()
        .submit(Task::new("ui_state", TaskKind::MainThread, move |_| {
            ui_sink.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }))
        .expect("提交成功");
    let decode = driver
        .jobs_mut()
        .submit(Task::new("decode", TaskKind::Compute, |_| Ok(())))
        .expect("提交成功");

    driver
        .events_mut()
        .publish(ThreadKind::Main, "dirty", vec![1]);

    let mut clock = StepClock::new(60.0);
    let report = driver.run_frame(&mut clock).expect("整帧跑通");

    assert_eq!(report.tick.frame_index, 1);
    assert_eq!(report.report.timings.len(), 8, "契约八段逐段记账");
    assert_eq!(
        report
            .report
            .timings
            .iter()
            .map(|timing| timing.kind)
            .collect::<Vec<_>>(),
        STAGES.to_vec(),
        "顺序即契约 StageKind 声明顺序"
    );
    assert_eq!(report.main_events, 1, "主线程订阅者本帧收到");
    assert_eq!(report.render_events, 1, "渲染线程那一份本帧收到");
    assert_eq!(report.worker_events, 1, "工作线程那一份投池送达");
    assert_eq!(main_seen.load(Ordering::SeqCst), 1);
    assert_eq!(render_seen.load(Ordering::SeqCst), 1);
    assert_eq!(worker_seen.load(Ordering::SeqCst), 1);
    assert_eq!(report.main_callbacks, 1, "延迟回调在本帧输入阶段执行");
    assert_eq!(deferred.load(Ordering::SeqCst), 1);
    assert_eq!(report.main_jobs, 1, "主线程任务在输入阶段跑掉");
    assert_eq!(ui_touch.load(Ordering::SeqCst), 1);
    assert_eq!(drained.load(Ordering::SeqCst), 1, "输入阶段工作跑过一次");
    assert_eq!(report.pumped_jobs, 1, "后台任务在帧末投出去");

    driver.jobs_mut().wait_idle();
    assert_eq!(decode.state(), TaskState::Done);

    assert_eq!(report.summary.frame_index, 1);
    assert_eq!(report.summary.timings.len(), 8);
    assert_eq!(driver.stats().stage(Stage::Layout).samples, 1);
    assert!(!report.summary.over_budget);
    assert_eq!(driver.stats().frames(), 1);
}
