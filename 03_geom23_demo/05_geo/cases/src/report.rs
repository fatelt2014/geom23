// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本 crate 所有案例共用的「终端打点 + 作用域计时」入口。
//!
//! 参数和返回：`tracing()` / `trace(msg)` 打点；`install_panic_hook()` 装崩溃钩子；
//!   `enable_profile()` 打开 `core::profile`（需 `GEOM23_PROFILE`）；`profile_line()` 取一行汇总。
//!
//! 一般用法：`run()` 开头两句 `install_panic_hook(); enable_profile();`，
//!   要量一段就 `let _g = geom23_core::profile::scope("cases.pick");`。
//!
//! 为什么要有这个文件：窗口案例从外面看只有「窗口出来 / 没出来」两种样子，**卡住和崩溃
//! 长得一模一样**。之前六个案例各写一份 `Instant::now()` 加 `% 30` 的 println，连变量名
//! 都不一样，横向没法对读；`core::profile` 早就备好了（模块头写着「用在案例：暂无」）
//! 却没人接。这里把两条通道收一处：打点看时间线，profile 看聚合。
//!
//! 用在案例：`geom23-demo-geometry-pipeline` 与六个 `geom23-mini-c*`。

use core::fmt;
use std::time::Instant;

// `core::profile` 的函数挂在子模块 `scope` 下（`profile/mod.rs` 只转发 `start_scope` 给宏）。
use geom23_core::profile::scope as prof;

/// 打点开关：`GEOM23_CASE_TRACE=1`。默认关，正常读数一行不多。
pub(crate) fn tracing() -> bool {
    std::env::var_os("GEOM23_CASE_TRACE").is_some()
}

/// 打一行点：`[trace  1234.5 ms] …`，时间从本进程第一次打点算起。
///
/// 走 stderr 且**不打缓冲**：进程被掐掉时最后一行也在。
pub(crate) fn trace(msg: impl fmt::Display) {
    if !tracing() {
        return;
    }
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let t0 = T0.get_or_init(Instant::now);
    eprintln!(
        "[trace {:>9.1} ms] {msg}",
        t0.elapsed().as_secs_f64() * 1000.0
    );
}

/// 装 panic 钩子：崩溃时打出 `!! PANIC @ 文件:行`，与打点通道同一条流。
pub(crate) fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "?".to_string());
        eprintln!("!! PANIC @ {loc} :: {info}");
    }));
}

/// 注入单调时钟，让 `core::profile::scope` 真正开始记账。
///
/// 只在 `GEOM23_PROFILE` 存在时开：不设时钟时 scope 恒为 `None`，一个 `Instant::now()`
/// 都不会多花。`profile` 是编译期 feature，关掉时这里的调用会被裁成空函数。
pub(crate) fn enable_profile() {
    if std::env::var_os("GEOM23_PROFILE").is_none() {
        return;
    }
    prof::set_clock(nanos_clock);
}

/// 进程内单调纳秒：`Instant` 相对第一次调用的偏移。
fn nanos_clock() -> u64 {
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// 取一行 profile 汇总（按累计耗时降序，最多四条）。没数据返回 `None`。
///
/// 读的是**累计值**，调用方打完之后应紧跟 [`reset_profile`]，否则下一行是全程平均。
/// `window` 只用于文案（本次统计覆盖多少帧），不参与计算。
pub(crate) fn profile_line(window: u32) -> Option<String> {
    let snap = prof::snapshot();
    if snap.is_empty() {
        return None;
    }
    let mut out = format!("  profile · 近 {window} 帧");
    for e in snap.iter().take(4) {
        out.push_str(&format!(
            " · {} 均 {:.3} ms（{} 次）",
            e.name,
            e.mean_nanos() as f64 / 1.0e6,
            e.calls
        ));
    }
    Some(out)
}

/// 清空累计表：配合「每 N 帧打一行」，读到的是这 N 帧的均值。
pub(crate) fn reset_profile() {
    prof::reset();
}


